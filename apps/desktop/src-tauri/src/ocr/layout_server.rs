//! The long-lived layout process (`scripts/layout_server.py`).
//!
//! `layout_v3.py` imports Python and Paddle and loads PP-DocLayoutV3 for every
//! page, about 10 s before it looks at the image. This keeps one process with
//! the model loaded and sends it one page at a time over stdin/stdout, one
//! JSON line each way. On a newspaper page that takes the layout from ~12 s to
//! ~3 s; the first page still pays the load once.
//!
//! The process is started on first use, replaced when it dies or when the
//! Python setup it was started with changes, and stopped after
//! [`IDLE_TIMEOUT`] without pages. It also exits on its own when the app does:
//! its stdin closes and its request loop ends.
//!
//! Callers fall back to the per-page script on [`ServedError::Unavailable`],
//! so the served process is a speed-up, never a new way for layout to fail.

use super::paddle_vl_types::LayoutV3Output;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long the process stays alive without a page. It holds the layout
/// model in memory (several hundred MB), so it does not linger after a batch.
pub(crate) const IDLE_TIMEOUT: Duration = Duration::from_secs(300);

/// How often the idle check runs.
const IDLE_CHECK_INTERVAL: Duration = Duration::from_secs(15);

/// Stderr lines kept for error messages.
const STDERR_TAIL_LINES: usize = 20;

/// What a process was started with. A page that needs a different setup
/// (another interpreter, script or cache) gets a new process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServerKey {
    pub python: PathBuf,
    pub script: PathBuf,
    pub hf_cache_dir: Option<PathBuf>,
    pub paddlex_cache_dir: Option<PathBuf>,
    pub offline_mode: bool,
    /// "gpu" or "cpu": a process started for one device is not reused for
    /// the other.
    pub device: String,
}

/// Why a served layout did not come back.
#[derive(Debug, PartialEq)]
pub(crate) enum ServedError {
    /// The process could not start, died, or did not answer in time. The
    /// caller runs the per-page script instead.
    Unavailable(String),
    /// The process answered, with an error for this page (bad image, a
    /// failed prediction). The per-page script would fail the same way.
    Page(String),
}

struct Running {
    key: ServerKey,
    /// Tells this process apart from a later one in the idle check.
    generation: u64,
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    stderr_tail: Arc<Mutex<VecDeque<String>>>,
    last_used: Instant,
}

impl Running {
    fn stop(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// The next protocol message, within `timeout`. Lines that are not a
    /// JSON object are not from the script: native libraries can write to the
    /// same stdout. They are kept with the stderr tail for error messages.
    fn next_message(&mut self, timeout: Duration) -> Result<serde_json::Value, RecvTimeoutError> {
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self.lines.recv_timeout(left)?;
            match serde_json::from_str::<serde_json::Value>(&line) {
                Ok(value) if value.is_object() => return Ok(value),
                _ => {
                    log::debug!(target: "layout_server", "stdout: {line}");
                    push_tail(&self.stderr_tail, format!("stdout: {line}"));
                }
            }
        }
    }

    /// How the process ended, once its stdout has closed.
    fn exit_status(&mut self) -> String {
        let deadline = Instant::now() + Duration::from_secs(2);
        let status = loop {
            match self.child.try_wait() {
                Ok(Some(status)) => break status.to_string(),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20))
                }
                Ok(None) => break "still running with its stdout closed".to_string(),
                Err(error) => break format!("status unknown: {error}"),
            }
        };
        // Let the stderr reader catch the last lines before they are read.
        std::thread::sleep(Duration::from_millis(50));
        status
    }

    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn stderr_tail(&self) -> String {
        let tail = lock(&self.stderr_tail);
        if tail.is_empty() {
            String::new()
        } else {
            format!(
                "\nStderr tail:\n{}",
                tail.iter().cloned().collect::<Vec<_>>().join("\n")
            )
        }
    }
}

/// Calls `each` with every line of `pipe`, decoded lossily: a line that is
/// not UTF-8 must not end the reading. Stops when `each` returns false.
fn for_each_line(pipe: impl Read, mut each: impl FnMut(String) -> bool) {
    let mut reader = BufReader::new(pipe);
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        match reader.read_until(b'\n', &mut buffer) {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                let line = String::from_utf8_lossy(&buffer).trim_end().to_string();
                if !each(line) {
                    return;
                }
            }
        }
    }
}

fn push_tail(tail: &Mutex<VecDeque<String>>, line: String) {
    let mut tail = lock(tail);
    if tail.len() == STDERR_TAIL_LINES {
        tail.pop_front();
    }
    tail.push_back(line);
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// One served layout process at a time. Pages are sent one after another:
/// the process reads one page at a time, and each page already uses every
/// CPU thread it is given.
pub(crate) struct LayoutServer {
    slot: Mutex<Option<Running>>,
    idle_timeout: Duration,
    idle_check: Duration,
    generations: Mutex<u64>,
}

/// The app's layout process.
pub(crate) static SHARED: LayoutServer = LayoutServer::new(IDLE_TIMEOUT, IDLE_CHECK_INTERVAL);

impl LayoutServer {
    pub(crate) const fn new(idle_timeout: Duration, idle_check: Duration) -> Self {
        Self {
            slot: Mutex::new(None),
            idle_timeout,
            idle_check,
            generations: Mutex::new(0),
        }
    }

    /// The layout of `image_path` with `threshold`, from the running process
    /// or from one started now with `command`. `timeout` bounds the start
    /// (the model load) and the page, each on its own.
    pub(crate) fn detect(
        &'static self,
        key: &ServerKey,
        command: impl FnOnce() -> Result<Command, String>,
        image_path: &str,
        threshold: f64,
        timeout: Duration,
    ) -> Result<LayoutV3Output, ServedError> {
        let mut slot = lock(&self.slot);
        if let Some(mut running) = slot.take() {
            if running.key == *key && running.is_alive() {
                *slot = Some(running);
            } else {
                log::info!(target: "layout_server", "Replacing the layout process");
                running.stop();
            }
        }
        if slot.is_none() {
            *slot = Some(self.start(key, command, timeout)?);
        }
        let running = slot.as_mut().expect("a running process");

        let request = serde_json::json!({ "image_path": image_path, "threshold": threshold });
        let sent = writeln!(running.stdin, "{request}").and_then(|()| running.stdin.flush());
        let answer = match sent {
            Ok(()) => running.next_message(timeout),
            Err(error) => {
                let message = format!("Could not send the page to the layout process: {error}");
                return Err(self.fail(slot, message));
            }
        };
        let value = match answer {
            Ok(value) => value,
            Err(RecvTimeoutError::Timeout) => {
                let message = format!(
                    "The layout process did not answer in {}s",
                    timeout.as_secs()
                );
                return Err(self.fail(slot, message));
            }
            Err(RecvTimeoutError::Disconnected) => {
                let message = format!("The layout process exited ({})", running.exit_status());
                return Err(self.fail(slot, message));
            }
        };
        running.last_used = Instant::now();
        parse_answer(value)
    }

    /// Stops the running process, if any, and turns `message` into an
    /// `Unavailable` error carrying the process's last stderr lines.
    fn fail(&self, mut slot: MutexGuard<'_, Option<Running>>, message: String) -> ServedError {
        let tail = slot.as_ref().map(Running::stderr_tail).unwrap_or_default();
        if let Some(running) = slot.take() {
            running.stop();
        }
        ServedError::Unavailable(format!("{message}{tail}"))
    }

    fn start(
        &'static self,
        key: &ServerKey,
        command: impl FnOnce() -> Result<Command, String>,
        timeout: Duration,
    ) -> Result<Running, ServedError> {
        let mut command = command().map_err(ServedError::Unavailable)?;
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|error| {
            ServedError::Unavailable(format!(
                "Could not start the layout process ({}): {error}",
                key.python.display()
            ))
        })?;
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");

        let (sender, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for_each_line(stdout, |line| sender.send(line).is_ok());
        });
        let stderr_tail = Arc::new(Mutex::new(VecDeque::new()));
        let tail = Arc::clone(&stderr_tail);
        std::thread::spawn(move || {
            for_each_line(stderr, |line| {
                log::debug!(target: "layout_server", "{line}");
                push_tail(&tail, line);
                true
            });
        });

        let generation = {
            let mut generations = lock(&self.generations);
            *generations += 1;
            *generations
        };
        let mut running = Running {
            key: key.clone(),
            generation,
            child,
            stdin,
            lines,
            stderr_tail,
            last_used: Instant::now(),
        };

        let started = Instant::now();
        let failure = match running.next_message(timeout) {
            Ok(value) if value.get("ready").and_then(|v| v.as_bool()) == Some(true) => None,
            Ok(value) if value.get("error").is_some() => Some(format!(
                "The layout process could not load the model: {}",
                value["error"].as_str().unwrap_or("unknown error")
            )),
            Ok(value) => Some(format!(
                "The layout process did not say it was ready: {value}"
            )),
            Err(RecvTimeoutError::Timeout) => Some(format!(
                "The layout process did not load the model in {}s",
                timeout.as_secs()
            )),
            Err(RecvTimeoutError::Disconnected) => Some(format!(
                "The layout process exited while loading the model ({})",
                running.exit_status()
            )),
        };
        if let Some(message) = failure {
            let tail = running.stderr_tail();
            running.stop();
            return Err(ServedError::Unavailable(format!("{message}{tail}")));
        }
        log::info!(
            target: "layout_server",
            "Layout process ready in {:.1}s",
            started.elapsed().as_secs_f64()
        );
        self.watch_idle(generation);
        Ok(running)
    }

    /// Stops process `generation` once it has gone `idle_timeout` without a
    /// page. Ends when that process is gone for any reason.
    fn watch_idle(&'static self, generation: u64) {
        std::thread::spawn(move || loop {
            std::thread::sleep(self.idle_check);
            let mut slot = lock(&self.slot);
            match slot.as_ref() {
                Some(running) if running.generation == generation => {
                    if running.last_used.elapsed() >= self.idle_timeout {
                        log::info!(target: "layout_server", "Stopping the idle layout process");
                        if let Some(running) = slot.take() {
                            running.stop();
                        }
                        return;
                    }
                }
                _ => return,
            }
        });
    }

    /// Whether a process is running now.
    #[cfg(test)]
    fn is_running(&self) -> bool {
        lock(&self.slot).as_mut().is_some_and(Running::is_alive)
    }
}

fn parse_answer(value: serde_json::Value) -> Result<LayoutV3Output, ServedError> {
    if let Some(error) = value.get("error") {
        return Err(ServedError::Page(
            error.as_str().unwrap_or("unknown error").to_string(),
        ));
    }
    let result = value
        .get("result")
        .cloned()
        .ok_or_else(|| ServedError::Unavailable(format!("Answer without a result: {value}")))?;
    serde_json::from_value(result).map_err(|error| {
        ServedError::Unavailable(format!(
            "Unreadable layout from the layout process: {error}"
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for `layout_server.py` with the same protocol. The image
    /// path picks the behaviour; every answer reports the threshold it got
    /// and the process id, so a test can tell whether the process changed.
    const FAKE_SERVER: &str = r#"
import json, os, sys, time
if os.environ.get("FAKE_LOAD") == "fail":
    sys.stderr.write("model missing\n")
    print(json.dumps({"error": "OSError: model missing"}), flush=True)
    sys.exit(1)
if os.environ.get("FAKE_NOISE"):
    sys.stdout.flush()
    sys.stdout.buffer.write(b"\xe9rror de una DLL en cp1252\n")
    sys.stdout.buffer.write(b"oneDNN v3.6.2\n")
    sys.stdout.buffer.flush()
print(json.dumps({"ready": True}), flush=True)
for line in sys.stdin:
    request = json.loads(line)
    path = request["image_path"]
    if path == "crash":
        sys.stderr.write("segfault in predict\n")
        sys.stderr.flush()
        sys.exit(3)
    if path == "noisy":
        sys.stdout.buffer.write(b"\xff\xfe not json\n")
        sys.stdout.buffer.flush()
    if path == "slow":
        time.sleep(5)
    if path == "bad":
        print(json.dumps({"error": "UnidentifiedImageError: bad"}), flush=True)
        continue
    print(json.dumps({"result": {
        "method": "layout_v3", "image_width": 10, "image_height": 20,
        "actual_device": str(os.getpid()),
        "boxes": [{"label": "text", "category": "plain_text",
                   "bbox": {"x": 1, "y": 2, "width": 3, "height": 4},
                   "confidence": request["threshold"], "order": 1}]}}), flush=True)
"#;

    fn python() -> PathBuf {
        for name in ["python3", "python"] {
            let found = std::process::Command::new(name)
                .arg("--version")
                .output()
                .is_ok_and(|out| out.status.success());
            if found {
                return PathBuf::from(name);
            }
        }
        panic!("these tests need python3 or python on PATH");
    }

    struct Fixture {
        server: &'static LayoutServer,
        key: ServerKey,
        _dir: tempfile::TempDir,
    }

    fn fixture(idle: Duration) -> Fixture {
        let dir = tempfile::tempdir().expect("tempdir");
        let script = dir.path().join("fake_layout_server.py");
        std::fs::write(&script, FAKE_SERVER).expect("write script");
        let server = Box::leak(Box::new(LayoutServer::new(idle, Duration::from_millis(50))));
        let key = ServerKey {
            python: python(),
            script,
            hf_cache_dir: None,
            paddlex_cache_dir: None,
            offline_mode: true,
            device: "cpu".to_string(),
        };
        Fixture {
            server,
            key,
            _dir: dir,
        }
    }

    impl Fixture {
        fn detect_env(
            &self,
            key: &ServerKey,
            image: &str,
            env: Option<(&str, &str)>,
        ) -> Result<LayoutV3Output, ServedError> {
            let key_for_command = key.clone();
            self.server.detect(
                key,
                move || {
                    let mut command = Command::new(&key_for_command.python);
                    command.arg(&key_for_command.script);
                    if let Some((name, value)) = env {
                        command.env(name, value);
                    }
                    Ok(command)
                },
                image,
                0.35,
                Duration::from_secs(2),
            )
        }

        fn detect(&self, image: &str) -> Result<LayoutV3Output, ServedError> {
            self.detect_env(&self.key, image, None)
        }
    }

    fn pid(output: &LayoutV3Output) -> String {
        output.actual_device.clone().expect("pid")
    }

    #[test]
    fn pages_go_to_one_process_with_the_threshold_asked_for() {
        let f = fixture(IDLE_TIMEOUT);
        let first = f.detect("a.png").expect("first page");
        let second = f.detect("b.png").expect("second page");

        assert_eq!(pid(&first), pid(&second));
        assert_eq!(first.boxes.len(), 1);
        assert_eq!(first.boxes[0].confidence, 0.35);
        assert_eq!(first.image_width, 10);
    }

    #[test]
    fn a_page_error_keeps_the_process_and_is_not_a_fallback() {
        let f = fixture(IDLE_TIMEOUT);
        let before = f.detect("a.png").expect("page");

        let error = f.detect("bad").unwrap_err();
        let after = f.detect("b.png").expect("page after the error");

        assert_eq!(
            error,
            ServedError::Page("UnidentifiedImageError: bad".to_string())
        );
        assert_eq!(pid(&before), pid(&after));
    }

    #[test]
    fn a_crash_is_unavailable_with_its_stderr_and_the_next_page_starts_a_new_process() {
        let f = fixture(IDLE_TIMEOUT);
        let before = f.detect("a.png").expect("page");

        let error = f.detect("crash").unwrap_err();
        let after = f.detect("b.png").expect("page after the crash");

        match error {
            ServedError::Unavailable(message) => {
                assert!(message.contains("exited"), "{message}");
                assert!(message.contains('3'), "the exit code: {message}");
                assert!(message.contains("segfault in predict"), "{message}");
            }
            other => panic!("expected Unavailable, got {other:?}"),
        }
        assert_ne!(pid(&before), pid(&after));
    }

    #[test]
    fn stdout_lines_that_are_not_the_protocol_are_skipped_even_when_not_utf8() {
        let f = fixture(IDLE_TIMEOUT);

        let first = f
            .detect_env(&f.key, "a.png", Some(("FAKE_NOISE", "1")))
            .expect("a page after a noisy start");
        let second = f
            .detect("noisy")
            .expect("a page with noise before its answer");

        assert_eq!(pid(&first), pid(&second));
    }

    #[test]
    fn a_page_that_takes_too_long_stops_the_process() {
        let f = fixture(IDLE_TIMEOUT);
        f.detect("a.png").expect("page");

        let error = f.detect("slow").unwrap_err();

        assert!(
            matches!(&error, ServedError::Unavailable(m) if m.contains("did not answer in 2s")),
            "{error:?}"
        );
        assert!(!f.server.is_running());
    }

    #[test]
    fn a_model_that_does_not_load_is_unavailable_with_the_reason() {
        let f = fixture(IDLE_TIMEOUT);

        let error = f
            .detect_env(&f.key, "a.png", Some(("FAKE_LOAD", "fail")))
            .unwrap_err();

        match error {
            ServedError::Unavailable(message) => {
                assert!(
                    message.contains("could not load the model: OSError: model missing"),
                    "{message}"
                );
                assert!(message.contains("model missing"), "{message}");
            }
            other => panic!("expected Unavailable, got {other:?}"),
        }
        assert!(!f.server.is_running());
    }

    #[test]
    fn another_python_setup_gets_its_own_process() {
        let f = fixture(IDLE_TIMEOUT);
        let first = f.detect("a.png").expect("page");
        let other_cache = ServerKey {
            paddlex_cache_dir: Some(PathBuf::from("other-cache")),
            ..f.key.clone()
        };

        let second = f.detect_env(&other_cache, "b.png", None).expect("page");

        assert_ne!(pid(&first), pid(&second));
    }

    #[test]
    fn an_idle_process_is_stopped_and_the_next_page_starts_again() {
        let f = fixture(Duration::from_millis(200));
        let first = f.detect("a.png").expect("page");
        assert!(f.server.is_running());

        std::thread::sleep(Duration::from_millis(600));
        assert!(!f.server.is_running());

        let second = f.detect("b.png").expect("page after the idle stop");
        assert_ne!(pid(&first), pid(&second));
    }

    #[test]
    fn a_process_that_exits_when_its_stdin_closes_is_what_the_script_does() {
        // The app relies on this to never leave the process behind: the
        // script's request loop ends at EOF. Checked here on the fake, which
        // shares the loop shape; `layout_server.py` is covered in Python.
        let f = fixture(IDLE_TIMEOUT);
        f.detect("a.png").expect("page");
        let mut running = lock(&f.server.slot).take().expect("running");
        drop(running.stdin);
        let status = running.child.wait().expect("wait");
        assert!(status.success());
    }
}
