//! Pro microphone sessions only. Neither decoder goes through the file router.
#[cfg(feature = "local-ml")]
use std::path::PathBuf;
#[cfg(feature = "local-ml")]
use std::process::Stdio;
#[cfg(feature = "local-ml")]
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
#[cfg(feature = "local-ml")]
use tokio::process::{Child, ChildStdout, Command};
use tokio::sync::{mpsc, oneshot};

#[cfg(feature = "local-ml")]
use super::{
    parakeet_installed, parakeet_model_dir, ParakeetConfig, ParakeetEngine, RuntimeManager,
    PARAKEET_ENGINE, STT_LOCAL_ENGINE_PARAKEET, STT_LOCAL_ENGINE_WHISPER, TRANSCRIPTION_LANGUAGE,
};

const FRAME: usize = 1600;
const STEP: usize = 15 * FRAME;
const WINDOW: usize = 200 * FRAME;
const FAILED: &str = "No se pudo completar el dictado local en vivo.";

fn whisper_model_dir(cache: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let installed = |dir: &std::path::Path| {
        ["model.bin", "config.json", "tokenizer.json"]
            .iter()
            .all(|file| dir.join(file).is_file())
    };
    let flat = cache.join("Systran--faster-whisper-base");
    if installed(&flat) {
        return Ok(flat);
    }

    // Runtime packs can contain the snapshots without the Hugging Face refs.
    let repo = cache.join("models--Systran--faster-whisper-base");
    let main = std::fs::read_to_string(repo.join("refs/main")).unwrap_or_default();
    std::fs::read_dir(repo.join("snapshots"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|dir| installed(dir))
        .max_by_key(|dir| (dir.file_name() == Some(main.trim().as_ref()), dir.clone()))
        .ok_or_else(|| "Whisper no está instalado.".to_string())
}

#[cfg(feature = "local-ml")]
pub(super) async fn stream(
    app: tauri::AppHandle,
    db_path: PathBuf,
    engine: String,
    input: mpsc::Receiver<Vec<i16>>,
    stop: oneshot::Receiver<bool>,
    preview: impl Fn(String),
) -> Result<String, String> {
    // Dropping a spawn_blocking handle does not cancel a queued decode.
    let cancelled = tokio_util::sync::CancellationToken::new();
    let _cancel_on_drop = cancelled.clone().drop_guard();
    let mut whisper = None;
    run(input, stop, preview, async move |pcm: Vec<i16>| {
        let path = db_path.clone();
        let cancelled = cancelled.clone();
        match engine.as_str() {
            STT_LOCAL_ENGINE_PARAKEET => tokio::task::spawn_blocking(move || {
                let mut guard = PARAKEET_ENGINE.lock().map_err(|_| FAILED)?;
                if cancelled.is_cancelled() {
                    return Err(FAILED.into());
                }
                let model_dir = parakeet_model_dir(&path);
                if !parakeet_installed(&model_dir) {
                    return Err(super::parakeet::PARAKEET_NOT_DOWNLOADED.to_string());
                }
                if guard.is_none() {
                    let config = ParakeetConfig {
                        model_dir,
                        language: TRANSCRIPTION_LANGUAGE.into(),
                    };
                    *guard = Some(ParakeetEngine::init(config, |_, _| {})?);
                }
                if cancelled.is_cancelled() {
                    return Err(FAILED.into());
                }
                let samples = pcm.into_iter().map(|x| x as f32 / 32768.0).collect();
                guard.as_mut().ok_or(FAILED)?.transcribe_pcm(samples)
            })
            .await
            .map_err(|_| FAILED)?,
            STT_LOCAL_ENGINE_WHISPER => {
                if whisper.is_none() {
                    let handle = app.clone();
                    let (python, model) = tokio::task::spawn_blocking(move || {
                        // Unlike the batch setup, never bootstrap a runtime or fetch weights.
                        let root = RuntimeManager::new().hydrated_runtime_root(&handle)?;
                        let cache = crate::path_utils::cache_dir(&handle).map_err(|_| FAILED)?;
                        let models =
                            super::resolve_transcription_model_cache_dir(root.as_deref(), &cache)?;
                        let model = whisper_model_dir(&models)?;
                        let python = super::which_python(Some(&path)).ok_or(FAILED)?;
                        Ok::<_, String>((python, model))
                    })
                    .await
                    .map_err(|_| FAILED)??;
                    whisper = Some(Whisper::start(python, model)?);
                }
                whisper.as_mut().ok_or(FAILED)?.decode(pcm).await
            }
            _ => Err(FAILED.into()),
        }
    })
    .await
}

// The file script can download missing model files. Instead, keep one offline
// faster-whisper process per microphone session, sending length-prefixed PCM
// through stdin. No audio files, global environment changes or shell command.
#[cfg(feature = "local-ml")]
const WHISPER: &str = r#"
import json, sys
import numpy as np
from faster_whisper import WhisperModel
model = WhisperModel(sys.argv[1], device='cpu', compute_type='int8', local_files_only=True)
stream = sys.stdin.buffer
while header := stream.read(4):
    data = stream.read(int.from_bytes(header, 'little'))
    audio = np.frombuffer(data, dtype='<i2').astype(np.float32) / 32768.0
    segments, _ = model.transcribe(audio, language=sys.argv[2], vad_filter=True)
    print(json.dumps(''.join(s.text for s in segments).strip()), flush=True)
"#;

#[cfg(feature = "local-ml")]
struct Whisper {
    child: Child,
    lines: Lines<BufReader<ChildStdout>>,
}

#[cfg(feature = "local-ml")]
impl Whisper {
    fn start(python: PathBuf, model: PathBuf) -> Result<Self, String> {
        let mut cmd = Command::new(python);
        crate::python_discovery::apply_windows_no_window(cmd.as_std_mut());
        let mut child = cmd
            .args(["-c", WHISPER])
            .arg(model)
            .arg(TRANSCRIPTION_LANGUAGE)
            .env("HF_HUB_OFFLINE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| FAILED)?;
        let lines = BufReader::new(child.stdout.take().ok_or(FAILED)?).lines();
        Ok(Self { child, lines })
    }

    async fn decode(&mut self, pcm: Vec<i16>) -> Result<String, String> {
        let stdin = self.child.stdin.as_mut().ok_or(FAILED)?;
        let bytes: Vec<_> = pcm.into_iter().flat_map(i16::to_le_bytes).collect();
        stdin
            .write_u32_le(bytes.len() as u32)
            .await
            .map_err(|_| FAILED)?;
        stdin.write_all(&bytes).await.map_err(|_| FAILED)?;
        let line = self
            .lines
            .next_line()
            .await
            .map_err(|_| FAILED)?
            .ok_or(FAILED)?;
        serde_json::from_str(&line).map_err(|_| FAILED.into())
    }
}

async fn run(
    mut input: mpsc::Receiver<Vec<i16>>,
    mut stop: oneshot::Receiver<bool>,
    preview: impl Fn(String),
    mut decode: impl AsyncFnMut(Vec<i16>) -> Result<String, String>,
) -> Result<String, String> {
    let mut pcm = Vec::new();
    let mut committed = String::new();
    let mut partial = String::new();
    let mut seen = 0;
    let mut stopping = false;
    loop {
        if !stopping && pcm.len() < seen + STEP && pcm.len() < WINDOW {
            tokio::select! {
                biased;
                signal = &mut stop => {
                    if signal != Ok(false) {
                        return Ok(String::new());
                    }
                    stopping = true;
                }
                frame = input.recv() => pcm.extend(frame.ok_or(FAILED)?),
            }
            continue;
        }
        // Stop closes admission; include every frame already accepted by IPC.
        if stopping {
            input.close();
            while let Some(frame) = input.recv().await {
                pcm.extend(frame);
            }
            if pcm.len() == seen {
                return Ok(join(&committed, &partial));
            }
        }
        // Commit only complete windows, cutting near a pause rather than mid-word.
        let commit = pcm.len() >= WINDOW;
        seen = if commit {
            (WINDOW - 30 * FRAME..WINDOW)
                .step_by(FRAME)
                .min_by_key(|&i| {
                    pcm[i..i + FRAME]
                        .iter()
                        .map(|&x| i64::from(x).pow(2))
                        .sum::<i64>()
                })
                .unwrap_or(WINDOW)
        } else {
            pcm.len()
        };
        let task = decode(pcm[..seen].to_vec());
        tokio::pin!(task);
        // Keep draining capture during inference, never queue stale decode jobs.
        partial = loop {
            tokio::select! {
                biased;
                signal = &mut stop, if !stopping => {
                    if signal != Ok(false) {
                        return Ok(String::new());
                    }
                    stopping = true;
                }
                result = &mut task => break result?,
                frame = input.recv(), if !stopping => {
                    if pcm.len() >= 3 * WINDOW {
                        return Err(FAILED.into());
                    }
                    pcm.extend(frame.ok_or(FAILED)?);
                }
            }
        };
        if commit {
            committed = join(&committed, &partial);
            partial.clear();
            pcm.drain(..seen);
            seen = 0;
        }
        if !stopping {
            preview(join(&committed, &partial));
        }
    }
}

fn join(prefix: &str, tail: &str) -> String {
    format!("{} {}", prefix.trim(), tail.trim())
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    #[test]
    fn whisper_accepts_flat_and_snapshot_installations_offline() {
        let cache = tempfile::tempdir().unwrap();
        let repo = cache.path().join("models--Systran--faster-whisper-base");
        let revision = "0123456789abcdef0123456789abcdef01234567";
        std::fs::create_dir_all(repo.join("refs")).unwrap();
        std::fs::write(repo.join("refs/main"), revision).unwrap();
        for dir in [
            repo.join("snapshots").join(revision),
            cache.path().join("Systran--faster-whisper-base"),
        ] {
            std::fs::create_dir_all(&dir).unwrap();
            for file in ["model.bin", "config.json", "tokenizer.json"] {
                std::fs::write(dir.join(file), file).unwrap();
            }
            assert_eq!(super::whisper_model_dir(cache.path()).unwrap(), dir);
            if dir.starts_with(&repo) {
                std::fs::remove_file(repo.join("refs/main")).unwrap();
                assert_eq!(super::whisper_model_dir(cache.path()).unwrap(), dir);
            }
        }
    }

    use super::*;
    use std::cell::RefCell;

    /// Offline check with installed weights and synthesized Spanish speech.
    /// Set PARAKEET_BENCH_MODELS to the model directory and PARAKEET_TEST_PCM
    /// to mono 16 kHz signed little-endian PCM (at least two preview intervals).
    #[cfg(feature = "local-ml")]
    #[test]
    #[ignore = "requires local Parakeet weights and synthetic speech"]
    fn live_parakeet_pcm() {
        let config = ParakeetConfig {
            model_dir: std::env::var_os("PARAKEET_BENCH_MODELS").unwrap().into(),
            language: TRANSCRIPTION_LANGUAGE.into(),
        };
        let bytes = std::fs::read(std::env::var_os("PARAKEET_TEST_PCM").unwrap()).unwrap();
        assert_eq!(bytes.len() % 2, 0);
        let samples: Vec<_> = bytes
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
            .collect();
        assert!(samples.len() > 2 * STEP);
        let mut engine = ParakeetEngine::init(config, |_, _| {}).unwrap();
        let partial = engine.transcribe_pcm(samples[..2 * STEP].to_vec()).unwrap();
        let final_text = engine.transcribe_pcm(samples).unwrap();
        assert!(!partial.trim().is_empty());
        assert!(!final_text.trim().is_empty());
        eprintln!("partial: {partial}\nfinal: {final_text}");
    }

    #[tokio::test]
    async fn coalesces_while_busy_and_replaces_the_preview_with_the_final_tail() {
        let (tx, rx) = mpsc::channel(1);
        let (stop, stopped) = oneshot::channel();
        let mut stop = Some(stop);
        let previews = RefCell::new(Vec::new());
        let mut lengths = Vec::new();
        let producer = async {
            for _ in 0..STEP / FRAME {
                tx.send(vec![1; FRAME]).await.unwrap();
            }
        };
        let worker = run(
            rx,
            stopped,
            |text| previews.borrow_mut().push(text),
            async |pcm: Vec<i16>| {
                lengths.push(pcm.len());
                if lengths.len() == 1 {
                    // More than one preview interval arrives while the decoder is busy.
                    for _ in 0..2 * STEP / FRAME {
                        tx.send(vec![2; FRAME]).await.unwrap();
                    }
                    Ok("hola".into())
                } else if lengths.len() == 2 {
                    tx.send(vec![3; FRAME]).await.unwrap();
                    stop.take().unwrap().send(false).unwrap();
                    tokio::task::yield_now().await;
                    Ok("intermedio".into())
                } else {
                    Ok("hola mundo".into())
                }
            },
        );
        let (_, result) = tokio::join!(producer, worker);
        assert_eq!(result.unwrap(), "hola mundo");
        assert_eq!(lengths.len(), 3);
        assert_eq!(lengths[0], STEP);
        assert_eq!(lengths[2], 3 * STEP + FRAME);
        assert_eq!(previews.into_inner(), ["hola"]);
    }

    #[tokio::test]
    async fn cancel_drops_in_flight_decode_without_publishing() {
        let (tx, rx) = mpsc::channel(STEP / FRAME);
        for _ in 0..STEP / FRAME {
            tx.try_send(vec![1; FRAME]).unwrap();
        }
        let (stop, stopped) = oneshot::channel();
        let mut stop = Some(stop);
        let result = run(
            rx,
            stopped,
            |_| panic!("cancelled preview"),
            async |_| {
                stop.take().unwrap().send(true).unwrap();
                std::future::pending().await
            },
        )
        .await;
        assert_eq!(result.unwrap(), "");
    }

    #[tokio::test]
    async fn stop_drains_accepted_audio_in_bounded_windows_without_repeating_the_prefix() {
        let (tx, rx) = mpsc::channel(WINDOW / FRAME + 1);
        for _ in 0..=WINDOW / FRAME {
            tx.try_send(vec![1; FRAME]).unwrap();
        }
        let (stop, stopped) = oneshot::channel();
        stop.send(false).unwrap();
        let mut total = 0;
        let result = run(
            rx,
            stopped,
            |_| panic!("preview after stop"),
            async |pcm: Vec<i16>| {
                assert!(pcm.len() <= WINDOW);
                total += pcm.len();
                Ok(if total <= WINDOW { "uno" } else { "dos" }.into())
            },
        )
        .await;
        assert_eq!(total, WINDOW + FRAME);
        assert_eq!(result.unwrap(), "uno dos");
    }
}
