//! The relay: newline-delimited JSON-RPC on stdin, one POST per message to the
//! running app, and one line per answer on stdout.
//!
//! Nothing else ever reaches stdout, because every line goes through a single
//! writer task: the app's JSON body, one line per SSE `data:` event, or a
//! JSON-RPC error explaining why there is no answer (S5, S7). Diagnostics take
//! the [`Diagnostics`] channel, which is stderr in production.
//!
//! The discovery file is read again for every message, so an app restart on a
//! new port is followed without restarting the agent; the credential is read
//! from the keyring for every message too, so revocation applies to the next
//! request and nothing is cached in the process. The D12 instance proof is not
//! cached either: every request that carries `Authorization` is preceded by its
//! own challenge, so an earlier verification never vouches for a later request.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

use crate::discovery::{self, Discovery};
use crate::error::{self, ConnectorError};
use crate::proof;
use crate::snapshot::{self, Snapshot};

#[cfg(windows)]
#[path = "pipe.rs"]
mod pipe;

/// Keep status handling and reply classification identical for both transports.
enum Response {
    Http(reqwest::Response),
    #[cfg(windows)]
    Pipe(hyper::Response<hyper::body::Incoming>),
}

impl Response {
    fn status(&self) -> reqwest::StatusCode {
        match self {
            Self::Http(response) => response.status(),
            #[cfg(windows)]
            Self::Pipe(response) => response.status(),
        }
    }

    fn headers(&self) -> &reqwest::header::HeaderMap {
        match self {
            Self::Http(response) => response.headers(),
            #[cfg(windows)]
            Self::Pipe(response) => response.headers(),
        }
    }

    async fn chunk(&mut self) -> Result<Option<Vec<u8>>, String> {
        match self {
            Self::Http(response) => response
                .chunk()
                .await
                .map(|chunk| chunk.map(|bytes| bytes.to_vec()))
                .map_err(|error| error.to_string()),
            #[cfg(windows)]
            Self::Pipe(response) => pipe::chunk(response.body_mut())
                .await
                .map(|chunk| chunk.map(|bytes| bytes.to_vec()))
                .map_err(|error| error.to_string()),
        }
    }
}

#[derive(Default)]
struct Transport {
    #[cfg(windows)]
    pipe: Option<pipe::Pipe>,
}

impl Transport {
    async fn select(discovery: &Discovery) -> Result<Self, ConnectorError> {
        #[cfg(windows)]
        if let Some(name) = &discovery.pipe {
            return Ok(Self {
                pipe: pipe::Pipe::select(name).await.map_err(|error| {
                    ConnectorError::app_absent(format!(
                        "no pude conectar con {}: {error}",
                        discovery.endpoint()
                    ))
                })?,
            });
        }
        let _ = discovery;
        Ok(Self::default())
    }

    async fn send(
        &mut self,
        request: reqwest::RequestBuilder,
        url: &str,
    ) -> Result<Response, ConnectorError> {
        #[cfg(windows)]
        if let Some(pipe) = &mut self.pipe {
            let request = request.build().map_err(|error| {
                ConnectorError::app_absent(format!("no pude conectar con {url}: {error}"))
            })?;
            return pipe.send(request).await.map(Response::Pipe);
        }
        request.send().await.map(Response::Http).map_err(|error| {
            ConnectorError::app_absent(format!("no pude conectar con {url}: {error}"))
        })
    }
}

/// Where the relay gets its credential and its endpoint from. Production reads
/// the OS keyring and the app's data directory; tests implement it directly, so
/// no test touches either.
pub trait ConnectorSource: Send + Sync {
    /// The discovery file to read for the next message.
    fn discovery_path(&self) -> PathBuf;
    /// The client's token, or why there is none.
    fn token(&self, client_id: &str) -> Result<String, TokenError>;
    /// Where this client's snapshot of the server's last answers lives: next to
    /// the discovery file, so every data directory and profile has its own.
    fn snapshot_path(&self, client_id: &str) -> PathBuf {
        self.discovery_path()
            .with_file_name(snapshot::file_name(client_id))
    }
}

/// Why a token could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenError {
    /// No token anywhere: the store has no entry for this client (it was never
    /// paired, or it was revoked) and no fallback file exists.
    Missing,
    /// The fallback token file is readable by group or others, so it cannot be
    /// trusted as a credential (D14).
    Insecure(String),
    /// The credential store itself failed in a way that is not "unavailable".
    Failed(String),
    /// The credential store cannot be reached from this process and there is
    /// no fallback file, so whether the client is paired is unknown.
    StoreUnavailable(String),
}

/// The MCP Streamable HTTP routing headers (SEP-2243) of one message:
/// `Mcp-Method` always, and `Mcp-Name` for the methods that name a target. The
/// endpoint refuses a 2026-07-28 request whose headers do not repeat its body;
/// older protocol versions ignore them.
pub fn routing_headers(body: &str) -> Vec<(&'static str, String)> {
    let Ok(message) = serde_json::from_str::<Value>(body) else {
        return Vec::new();
    };
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        return Vec::new();
    };
    let mut headers = Vec::new();
    if is_header_token(method) {
        headers.push(("Mcp-Method", method.to_string()));
    }
    let key = match method {
        "tools/call" | "prompts/get" => Some("name"),
        "resources/read" | "resources/subscribe" | "resources/unsubscribe" => Some("uri"),
        "tasks/get" | "tasks/update" | "tasks/cancel" => Some("taskId"),
        _ => None,
    };
    let name = key.and_then(|key| message.get("params")?.get(key)?.as_str());
    if let Some(name) = name {
        headers.push(("Mcp-Name", encode_header_value(name)));
    }
    headers
}

/// A value as it may travel in an `Mcp-*` header: itself when it is visible
/// ASCII without edge whitespace, else wrapped as `=?base64?...?=` (the same
/// rule as the endpoint's rmcp).
fn encode_header_value(value: &str) -> String {
    use base64::Engine as _;
    let edge_space = value.starts_with([' ', '\t']) || value.ends_with([' ', '\t']);
    let invisible = value
        .chars()
        .any(|c| (c as u32) < 0x20 || (c as u32) > 0x7E);
    let looks_encoded = value.starts_with("=?base64?") && value.ends_with("?=");
    if !value.is_empty() && (edge_space || invisible || looks_encoded) {
        format!(
            "=?base64?{}?=",
            base64::engine::general_purpose::STANDARD.encode(value)
        )
    } else {
        value.to_string()
    }
}

/// Whether a method name can be a header value as is (it always is for MCP's
/// own methods; a malformed one is simply not promoted to a header).
fn is_header_token(value: &str) -> bool {
    !value.is_empty() && value.chars().all(|c| c.is_ascii_graphic())
}

/// The protocol version an MCP 2026-07-28 request carries in
/// `params._meta["io.modelcontextprotocol/protocolVersion"]`, if any.
fn request_protocol_version(body: &str) -> Option<String> {
    let message: Value = serde_json::from_str(body).ok()?;
    message
        .get("params")?
        .get("_meta")?
        .get("io.modelcontextprotocol/protocolVersion")?
        .as_str()
        .filter(|version| !version.is_empty())
        .map(str::to_string)
}

/// Where diagnostics go. Never stdout: that channel belongs to the protocol.
pub trait Diagnostics: Send + Sync {
    fn warn(&self, message: &str);
}

/// The production sink: one line per diagnostic on stderr.
pub struct StderrDiagnostics;

impl Diagnostics for StderrDiagnostics {
    fn warn(&self, message: &str) {
        eprintln!("entropia-agent-connector: {message}");
    }
}

/// Everything the relay needs that is not the streams themselves.
pub struct RelayConfig {
    /// The client id paired in EntropIA.
    pub client_id: String,
    /// Where diagnostics go.
    pub diagnostics: Arc<dyn Diagnostics>,
    /// How often to look for the app after a stale tool list was served.
    pub watch_interval: std::time::Duration,
}

impl RelayConfig {
    pub fn new(client_id: impl Into<String>) -> Self {
        Self {
            client_id: client_id.into(),
            diagnostics: Arc::new(StderrDiagnostics),
            watch_interval: std::time::Duration::from_secs(5),
        }
    }

    pub fn with_watch_interval(mut self, interval: std::time::Duration) -> Self {
        self.watch_interval = interval;
        self
    }

    pub fn with_diagnostics(mut self, diagnostics: Arc<dyn Diagnostics>) -> Self {
        self.diagnostics = diagnostics;
        self
    }
}

/// What the endpoint answered to one message.
enum Reply {
    /// 202 (or an empty 2xx body): nothing goes to stdout for a notification.
    Empty,
    /// One JSON document.
    Json(String),
    /// A `text/event-stream` body, one or more `data:` events.
    Sse(String),
}

struct Connector {
    client_id: String,
    source: Arc<dyn ConnectorSource>,
    http: reqwest::Client,
    /// The version `initialize` negotiated, sent on every later request.
    negotiated: Mutex<Option<String>>,
    /// The `initialize` request answered offline, kept so the connector can
    /// renegotiate once if the returning app rejects that protocol version.
    offline_init: Mutex<Option<Value>>,
    diagnostics: Arc<dyn Diagnostics>,
    /// The one channel every stdout line goes through.
    lines: mpsc::Sender<String>,
    /// Serializes snapshot read-modify-write cycles inside this process.
    snapshot_lock: Mutex<()>,
    /// The tool list the agent was last given from the snapshot (or empty)
    /// instead of from the app; `None` once a live list has replaced it.
    stale_tools: Mutex<Option<Vec<Value>>>,
    /// The task waiting for the app to come back, at most one.
    watcher: Mutex<Option<tokio::task::JoinHandle<()>>>,
    watch_interval: std::time::Duration,
}

impl Connector {
    fn new(
        config: RelayConfig,
        source: Arc<dyn ConnectorSource>,
        http: reqwest::Client,
        lines: mpsc::Sender<String>,
    ) -> Self {
        Self {
            client_id: config.client_id,
            source,
            http,
            negotiated: Mutex::new(None),
            offline_init: Mutex::new(None),
            diagnostics: config.diagnostics,
            lines,
            snapshot_lock: Mutex::new(()),
            stale_tools: Mutex::new(None),
            watcher: Mutex::new(None),
            watch_interval: config.watch_interval,
        }
    }
}

/// Relay stdin to the app until stdin closes, then wait for every request that
/// was already in flight.
///
/// Responses may overlap (a slow tool call does not block a later message) but
/// each line is written whole by [`write_lines`], so two answers never
/// interleave.
pub async fn run<R, W>(
    reader: R,
    writer: W,
    config: RelayConfig,
    source: Arc<dyn ConnectorSource>,
) -> std::io::Result<()>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let http = reqwest::Client::builder()
        .no_proxy()
        .build()
        .map_err(|error| {
            std::io::Error::other(format!("no pude preparar el cliente HTTP: {error}"))
        })?;
    let (lines, pending) = mpsc::channel::<String>(64);
    let writer_task = tokio::spawn(write_lines(writer, pending));
    let connector = Arc::new(Connector::new(config, source, http, lines));

    let mut reader = BufReader::new(reader);
    let mut input = String::new();
    let mut in_flight = tokio::task::JoinSet::new();
    loop {
        input.clear();
        if reader.read_line(&mut input).await? == 0 {
            break;
        }
        // A byte order mark is encoding noise, not message: Windows PowerShell
        // 5.1 adds one to what it pipes once `$OutputEncoding` is UTF-8.
        let message = input
            .trim_end_matches(['\n', '\r'])
            .trim_start_matches('\u{feff}')
            .to_string();
        if message.trim().is_empty() {
            continue;
        }
        let connector = Arc::clone(&connector);
        in_flight.spawn(async move { connector.handle(&message).await });
        // Keep the set bounded: a long session must not accumulate tasks.
        if in_flight.len() > 64 {
            let _ = in_flight.join_next().await;
        }
    }
    while in_flight.join_next().await.is_some() {}
    // The watcher holds the connector too: stdin closing ends it.
    connector.stop_watching().await;
    // Every task held a clone of the connector, which holds the channel
    // sender; the writer ends once the last one is gone.
    drop(connector);
    writer_task
        .await
        .map_err(|error| std::io::Error::other(format!("el escritor terminó mal: {error}")))?;
    Ok(())
}

/// Diagnose a connection using the relay's own discovery, proof, credential,
/// transport and response handling. No diagnostic detail or remote error body
/// is printed: callers receive one safe line and the process exit code.
pub async fn check(config: RelayConfig, source: Arc<dyn ConnectorSource>) -> (u8, String) {
    check_with_timeout(config, source, std::time::Duration::from_secs(15)).await
}

/// Deadline injection for behavioral tests; production always uses 15 seconds.
/// A dedicated thread isolates synchronous credential-store calls. Unlike a
/// Tokio blocking task, it cannot hold up the caller's runtime shutdown.
#[doc(hidden)]
pub async fn check_with_timeout(
    config: RelayConfig,
    source: Arc<dyn ConnectorSource>,
    deadline: std::time::Duration,
) -> (u8, String) {
    let (mut sender, receiver) = tokio::sync::oneshot::channel();
    let worker = std::thread::Builder::new()
        .name("connector-check".into())
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let result = match runtime {
                Ok(runtime) => runtime.block_on(async {
                    tokio::select! {
                        result = check_round_trip(config, source) => Some(result),
                        _ = sender.closed() => None,
                    }
                }),
                Err(error) => Some(Err(ConnectorError::invalid_reply(error))),
            };
            if let Some(result) = result {
                let _ = sender.send(result);
            }
        });
    if worker.is_err() {
        let error = ConnectorError::invalid_reply("could not start check thread");
        return (1, format!("{}: {}", error.code, error.message));
    }
    match tokio::time::timeout(deadline, receiver).await {
        Ok(Ok(Ok(line))) => (0, line),
        Ok(Ok(Err(error))) => (1, format!("{}: {}", error.code, error.message)),
        Ok(Err(_)) => {
            let error = ConnectorError::invalid_reply("check thread stopped");
            (1, format!("{}: {}", error.code, error.message))
        }
        Err(_) => (
            1,
            "timeout: EntropIA no respondió a tiempo: abrí la aplicación y volvé a intentarlo."
                .to_string(),
        ),
    }
}

async fn check_round_trip(
    config: RelayConfig,
    source: Arc<dyn ConnectorSource>,
) -> Result<String, ConnectorError> {
    async {
        let http = reqwest::Client::builder()
            .no_proxy()
            .build()
            .map_err(ConnectorError::invalid_reply)?;
        let (lines, _pending) = mpsc::channel(1);
        let connector = Connector::new(config, source, http, lines);
        let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-03-26","capabilities":{},
            "clientInfo":{"name":"entropia-agent-connector","version":env!("CARGO_PKG_VERSION")}
        }})
        .to_string();
        let initialized = connector.check_request("initialize", &init, 1).await?;
        let version = initialized["result"]["serverInfo"]["version"]
            .as_str()
            .filter(|v| !v.is_empty() && !v.chars().any(char::is_control))
            .ok_or_else(|| ConnectorError::invalid_reply("missing server version"))?;
        connector
            .forward(
                "notifications/initialized",
                &json!({
                    "jsonrpc":"2.0","method":"notifications/initialized"
                })
                .to_string(),
            )
            .await?;
        let tools = connector
            .check_request(
                "tools/list",
                &json!({
                    "jsonrpc":"2.0","id":2,"method":"tools/list","params":{}
                })
                .to_string(),
                2,
            )
            .await?;
        let count = tools["result"]["tools"]
            .as_array()
            .ok_or_else(|| ConnectorError::invalid_reply("missing tools"))?
            .len();
        Ok::<_, ConnectorError>(format!("ok: EntropIA {version} · {count} herramientas"))
    }
    .await
}

/// The one writer: a whole line at a time, flushed before the next.
async fn write_lines<W>(mut writer: W, mut pending: mpsc::Receiver<String>)
where
    W: AsyncWrite + Unpin,
{
    let mut broken = false;
    while let Some(line) = pending.recv().await {
        if broken {
            continue;
        }
        let written = async {
            writer.write_all(line.as_bytes()).await?;
            writer.write_all(b"\n").await?;
            writer.flush().await
        }
        .await;
        if written.is_err() {
            // The agent stopped reading; keep draining so the senders finish
            // instead of blocking forever.
            broken = true;
        }
    }
    let _ = writer.flush().await;
}

impl Connector {
    async fn check_request(
        &self,
        method: &str,
        body: &str,
        id: u64,
    ) -> Result<Value, ConnectorError> {
        let request: Value = serde_json::from_str(body).unwrap_or(Value::Null);
        let bodies = match self.forward(method, body).await? {
            Reply::Empty => return Err(ConnectorError::empty_reply()),
            Reply::Json(body) => vec![body],
            Reply::Sse(body) => parse_sse(&body),
        };
        for body in bodies {
            let value: Value =
                serde_json::from_str(&body).map_err(ConnectorError::invalid_reply)?;
            if value["id"] != json!(id) {
                continue;
            }
            if value.get("error").is_some() || !value["result"].is_object() {
                return Err(ConnectorError::invalid_reply("unsuccessful JSON-RPC reply"));
            }
            self.remember_version(method, &body);
            self.observe(method, &request, &value);
            return Ok(value);
        }
        Err(ConnectorError::empty_stream())
    }

    async fn handle(self: &Arc<Self>, raw: &str) {
        let message: Value = match serde_json::from_str(raw) {
            Ok(message) => message,
            Err(error) => {
                self.emit(Value::Null, &ConnectorError::parse_error(error))
                    .await;
                return;
            }
        };
        let id = message.get("id").cloned();
        let method = message
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();

        let outcome = self.forward(&method, raw).await;

        // A notification never gets a response: its failure is a diagnostic.
        let Some(id) = id else {
            match outcome {
                Err(error) => self.diagnostics.warn(&error.describe()),
                Ok(Reply::Json(body)) => {
                    if let Err(error) = Self::check_body(&body) {
                        self.diagnostics
                            .warn(&ConnectorError::invalid_reply(error).describe());
                    }
                }
                Ok(Reply::Empty) | Ok(Reply::Sse(_)) => {}
            }
            return;
        };

        match outcome {
            Ok(Reply::Empty) => self.emit(id, &ConnectorError::empty_reply()).await,
            Ok(Reply::Json(body)) => match serde_json::from_str::<Value>(&body) {
                Ok(mut value) => {
                    self.remember_version(&method, &body);
                    self.observe(&method, &message, &value);
                    advertise_on_initialize(&method, &mut value);
                    let _ = self.lines.send(value.to_string()).await;
                }
                Err(error) => self.emit(id, &ConnectorError::invalid_reply(error)).await,
            },
            Ok(Reply::Sse(body)) => {
                let mut forwarded = 0usize;
                for event in parse_sse(&body) {
                    match serde_json::from_str::<Value>(&event) {
                        Ok(mut value) => {
                            self.remember_version(&method, &event);
                            self.observe(&method, &message, &value);
                            advertise_on_initialize(&method, &mut value);
                            let _ = self.lines.send(value.to_string()).await;
                            forwarded += 1;
                        }
                        Err(error) => self.diagnostics.warn(&format!(
                            "EntropIA envió un evento SSE que no es JSON ({error})"
                        )),
                    }
                }
                // A stream with no JSON event leaves the agent waiting for this
                // id for good, so the silence becomes an error like W2's.
                if forwarded == 0 {
                    self.emit(id, &ConnectorError::empty_stream()).await;
                }
            }
            Err(error) => self.answer_without_app(&method, &message, id, error).await,
        }
    }

    /// The app could not be reached for a request. `initialize`, `tools/list`
    /// and `ping` never fail for that (S10): an agent marks the server as
    /// failed for the whole session when they do, so the first two are answered
    /// from the last snapshot, or minimally, and the app is awaited; a ping, the
    /// agent's liveness probe, gets its empty result. Everything else, a tool
    /// call included, still says the app is absent. A refusal that is not
    /// absence (401, 403, no credential, another protocol version) is never
    /// softened.
    async fn answer_without_app(
        self: &Arc<Self>,
        method: &str,
        request: &Value,
        id: Value,
        error: ConnectorError,
    ) {
        if error.rpc_code != error::APP_ABSENT {
            return self.emit(id, &error).await;
        }
        if method == "ping" {
            // Periodic and silent: nothing to log, and nothing to remember.
            let line = json!({ "jsonrpc": "2.0", "id": id, "result": {} });
            let _ = self.lines.send(line.to_string()).await;
            return;
        }
        let snapshot = Snapshot::load(&self.source.snapshot_path(&self.client_id));
        let result = match method {
            "initialize" => {
                let requested = request["params"]["protocolVersion"].as_str();
                let result = snapshot.initialize_result(requested);
                if let Some(version) = result["protocolVersion"].as_str() {
                    if let Ok(mut negotiated) = self.negotiated.lock() {
                        *negotiated = Some(version.to_string());
                    }
                }
                if let Ok(mut offline) = self.offline_init.lock() {
                    *offline = Some(request.clone());
                }
                result
            }
            "tools/list" if request["params"].get("cursor").is_none_or(Value::is_null) => {
                let tools = snapshot.tools();
                self.watch_for_the_app(tools.clone());
                json!({ "tools": tools })
            }
            _ => return self.emit(id, &error).await,
        };
        self.diagnostics.warn(&format!(
            "EntropIA no está abierta: respondí {method} con lo último que conozco ({})",
            error.describe()
        ));
        let line = json!({ "jsonrpc": "2.0", "id": id, "result": result });
        let _ = self.lines.send(line.to_string()).await;
    }

    /// Keep what a live answer taught: the `initialize` result and the
    /// complete tool list go to the snapshot, and a live list replaces any
    /// stale one the agent was given. A failure to write is a diagnostic: the
    /// relay itself is not affected.
    fn observe(&self, method: &str, request: &Value, reply: &Value) {
        let result = &reply["result"];
        if !result.is_object() || reply.get("error").is_some() {
            return;
        }
        let path = self.source.snapshot_path(&self.client_id);
        let _guard = self.snapshot_lock.lock();
        let stored = match method {
            "initialize" => {
                if let Ok(mut offline) = self.offline_init.lock() {
                    *offline = None;
                }
                let mut result = result.clone();
                snapshot::advertise_list_changed(&mut result);
                snapshot::store_initialize(&path, &result)
            }
            // A page of a paginated list is not the whole list: neither one
            // asked with a cursor nor one that advertises a nextCursor.
            "tools/list"
                if request["params"].get("cursor").is_none_or(Value::is_null)
                    && result.get("nextCursor").is_none_or(Value::is_null) =>
            {
                let Some(tools) = result["tools"].as_array() else {
                    return;
                };
                if let Ok(mut stale) = self.stale_tools.lock() {
                    *stale = None;
                }
                snapshot::store_tools(&path, tools)
            }
            _ => return,
        };
        if let Err(error) = stored {
            self.diagnostics
                .warn(&format!("no pude guardar {}: {error}", path.display()));
        }
    }

    /// Wait for the app after a tool list was served without it, and tell the
    /// agent once if the live list differs. At most one watcher runs; a newer
    /// stale answer just replaces what it compares against.
    fn watch_for_the_app(self: &Arc<Self>, served: Vec<Value>) {
        // Lock watcher before stale_tools (same order as finish_watch_if_clean)
        // so an exiting watcher cannot miss a newly recorded stale answer.
        let Ok(mut watcher) = self.watcher.lock() else {
            return;
        };
        if let Ok(mut stale) = self.stale_tools.lock() {
            *stale = Some(served);
        }
        if watcher.as_ref().is_some_and(|task| !task.is_finished()) {
            return;
        }
        let connector = Arc::clone(self);
        *watcher = Some(tokio::spawn(async move { connector.watch().await }));
    }

    async fn watch(&self) {
        loop {
            tokio::time::sleep(self.watch_interval).await;
            if self.finish_watch_if_clean() {
                return;
            }
            // Cheap first: no discovery file means no app, and no keyring read.
            if tokio::fs::metadata(self.source.discovery_path())
                .await
                .is_err()
            {
                continue;
            }
            // Read before asking: a live list clears it as it is observed.
            let served = self.stale_tools.lock().ok().and_then(|stale| stale.clone());
            let live = match self.live_tools().await {
                Ok(Some(live)) => live,
                Ok(None) => continue,
                // Waiting does not fix a refusal: the person has to act (pair
                // again, update). A later stale answer starts a new watch.
                Err(error) if is_final_for_the_watch(&error) => {
                    self.diagnostics
                        .warn(&format!("dejo de esperar a EntropIA: {}", error.describe()));
                    return;
                }
                Err(_) => continue,
            };
            if served.is_some_and(|served| served != live) {
                let notice = json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/tools/list_changed",
                });
                let _ = self.lines.send(notice.to_string()).await;
            }
            if self.finish_watch_if_clean() {
                return;
            }
        }
    }

    fn finish_watch_if_clean(&self) -> bool {
        let Ok(mut watcher) = self.watcher.lock() else {
            return true;
        };
        if self.stale_tools.lock().is_ok_and(|stale| stale.is_some()) {
            return false;
        }
        *watcher = None;
        true
    }

    /// A real `tools/list` against the app: `Ok(None)` when it gave no usable
    /// list (the watcher tries again later), `Err` for a failed attempt.
    async fn live_tools(&self) -> Result<Option<Vec<Value>>, ConnectorError> {
        let body = json!({
            "jsonrpc": "2.0", "id": "entropia-connector-watch",
            "method": "tools/list", "params": {}
        });
        let reply = self.forward("tools/list", &body.to_string()).await?;
        let bodies = match reply {
            Reply::Json(body) => vec![body],
            Reply::Sse(body) => parse_sse(&body),
            Reply::Empty => return Ok(None),
        };
        for text in bodies {
            let Ok(value) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            let result = &value["result"];
            if value.get("error").is_none()
                && result.get("nextCursor").is_none_or(Value::is_null)
            {
                if let Some(tools) = result["tools"].as_array() {
                    self.observe("tools/list", &body, &value);
                    return Ok(Some(tools.clone()));
                }
            }
        }
        Ok(None)
    }

    /// End the watcher, if any, and wait until it has let go of the connector.
    async fn stop_watching(&self) {
        let task = self.watcher.lock().ok().and_then(|mut task| task.take());
        if let Some(task) = task {
            task.abort();
            let _ = task.await;
        }
    }

    /// Read the endpoint, prove the instance, read the credential, and POST one
    /// message. The order matters: no token leaves the connector towards a
    /// process that has not just proved it holds this discovery file (D12).
    async fn forward(&self, method: &str, body: &str) -> Result<Reply, ConnectorError> {
        match self.forward_once(method, body).await {
            Err(error)
                if method != "initialize"
                    && error.rpc_code == error::UNEXPECTED_STATUS
                    && self.renegotiate_offline_init().await =>
            {
                self.forward_once(method, body).await
            }
            other => other,
        }
    }

    async fn renegotiate_offline_init(&self) -> bool {
        let init_req = self.offline_init.lock().ok().and_then(|slot| slot.clone());
        let Some(init_req) = init_req else {
            return false;
        };
        let Ok(reply) = self
            .forward_once("initialize", &init_req.to_string())
            .await
        else {
            return false;
        };
        let bodies = match reply {
            Reply::Json(body) => vec![body],
            Reply::Sse(body) => parse_sse(&body),
            Reply::Empty => return false,
        };
        for text in bodies {
            if let Ok(value) = serde_json::from_str::<Value>(&text) {
                if value["result"].is_object() && value.get("error").is_none() {
                    self.remember_version("initialize", &text);
                    self.observe("initialize", &init_req, &value);
                    return true;
                }
            }
        }
        false
    }

    async fn forward_once(&self, method: &str, body: &str) -> Result<Reply, ConnectorError> {
        let discovery = self.discovery().await?;
        let mut transport = Transport::select(&discovery).await?;
        self.verify_instance(&discovery, &mut transport).await?;
        let token = self
            .source
            .token(&self.client_id)
            .map_err(ConnectorError::credential)?;
        let url = discovery.endpoint();

        let mut request = self
            .http
            .post(&url)
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("authorization", format!("Bearer {token}"))
            .body(body.to_string());
        // An MCP 2026-07-28 request names its own version in `_meta`, and the
        // endpoint refuses it unless the header agrees, so that version wins.
        // Otherwise the header describes the negotiated session, which cannot
        // be on the request that negotiates it.
        let version = request_protocol_version(body).or_else(|| {
            if method == "initialize" {
                return None;
            }
            self.negotiated
                .lock()
                .ok()
                .and_then(|negotiated| negotiated.clone())
        });
        if let Some(version) = version {
            request = request.header("MCP-Protocol-Version", version);
        }
        for (name, value) in routing_headers(body) {
            request = request.header(name, value);
        }

        let response = transport.send(request, &url).await?;
        let status = response.status().as_u16();
        match status {
            401 => Err(ConnectorError::unauthorized()),
            403 => Err(ConnectorError::forbidden()),
            200..=299 => self.read_reply(response, &url).await,
            other => Err(ConnectorError::unexpected_status(other)),
        }
    }

    async fn discovery(&self) -> Result<Discovery, ConnectorError> {
        let path = self.source.discovery_path();
        let bytes = tokio::fs::read(&path).await.map_err(|error| {
            ConnectorError::app_absent(format!("no pude leer {}: {error}", path.display()))
        })?;
        discovery::parse(&bytes, &path)
    }

    /// Prove, before every token, that the process holding the advertised port
    /// read the same discovery file (D12). Nothing is remembered between calls:
    /// a port verified a moment ago may belong to another process now.
    ///
    /// The challenge is a POST to `/mcp` with no `Authorization`: the guard
    /// answers it with the usual 401 plus the HMAC of the challenge under the
    /// instance key. A missing or wrong proof is `app_absent` and the token is
    /// never sent.
    async fn verify_instance(
        &self,
        discovery: &Discovery,
        transport: &mut Transport,
    ) -> Result<(), ConnectorError> {
        let url = discovery.endpoint();
        let challenge = proof::challenge().map_err(|error| {
            ConnectorError::instance_unverified(format!("no pude generar el desafío: {error}"))
        })?;
        let response = transport
            .send(
                self.http
                    .post(&url)
                    .header(proof::CHALLENGE_HEADER, &challenge),
                &url,
            )
            .await?;
        let status = response.status().as_u16();
        let answer = response
            .headers()
            .get(proof::PROOF_HEADER)
            .and_then(|value| value.to_str().ok())
            .map(|value| value.trim().to_string());
        let expected = proof::proof_for(&discovery.instance_key, &challenge);
        let proven = status == 401
            && answer.is_some_and(|answer| {
                proof::constant_time_eq(answer.as_bytes(), expected.as_bytes())
            });
        if !proven {
            return Err(ConnectorError::instance_unverified(format!(
                "no pude verificar que {url} sea la instancia anunciada por {} (HTTP {status})",
                self.source.discovery_path().display()
            )));
        }
        Ok(())
    }

    async fn read_reply(&self, mut response: Response, url: &str) -> Result<Reply, ConnectorError> {
        let streamed = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| {
                value
                    .trim_start()
                    .to_ascii_lowercase()
                    .starts_with("text/event-stream")
            });

        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|error| {
            ConnectorError::app_absent(format!("se cortó la respuesta de {url}: {error}"))
        })? {
            body.extend_from_slice(&chunk);
        }
        let text = String::from_utf8_lossy(&body).to_string();

        if streamed {
            Ok(Reply::Sse(text))
        } else if text.trim().is_empty() {
            Ok(Reply::Empty)
        } else {
            Ok(Reply::Json(text))
        }
    }

    /// Whether a body the endpoint sent is JSON at all, without writing it: a
    /// notification's body is never forwarded, but an unusable one is still a
    /// diagnostic.
    fn check_body(body: &str) -> Result<(), serde_json::Error> {
        serde_json::from_str::<Value>(body).map(|_| ())
    }

    /// A JSON-RPC error response for a request that could not be answered.
    ///
    /// The same refusal also leaves one line on the diagnostic channel (S1):
    /// assistants show only `error.message`, never `data.detail`, and keep the
    /// server's stderr, so the detail the person needs is only visible there.
    async fn emit(&self, id: Value, error: &ConnectorError) {
        self.diagnostics.warn(&error.describe());
        let mut data = serde_json::Map::new();
        data.insert("code".to_string(), json!(error.code));
        if let Some(detail) = &error.detail {
            data.insert("detail".to_string(), json!(detail));
        }
        let value = json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {
                "code": error.rpc_code,
                "message": error.message,
                "data": Value::Object(data),
            }
        });
        let _ = self.lines.send(value.to_string()).await;
    }

    /// Keep the version `initialize` negotiated, to send on later requests.
    fn remember_version(&self, method: &str, body: &str) {
        if method != "initialize" {
            return;
        }
        let Ok(value) = serde_json::from_str::<Value>(body) else {
            return;
        };
        let Some(version) = value["result"]["protocolVersion"].as_str() else {
            return;
        };
        if let Ok(mut negotiated) = self.negotiated.lock() {
            *negotiated = Some(version.to_string());
        }
    }
}

/// Whether a failed watch attempt will fail the same way every time until the
/// person acts: a refused credential (401/403) or a missing or unusable one.
/// Absence and server trouble are not: the app may still come back.
fn is_final_for_the_watch(error: &ConnectorError) -> bool {
    matches!(
        error.rpc_code,
        error::UNAUTHORIZED
            | error::FORBIDDEN
            | error::CREDENTIAL_MISSING
            | error::CREDENTIAL_INSECURE
            | error::CREDENTIAL_STORE_UNAVAILABLE
    )
}

/// Every `initialize` result that reaches the agent says the tool list can
/// change, whether the app wrote it or the connector did.
fn advertise_on_initialize(method: &str, reply: &mut Value) {
    if method == "initialize" && reply["result"].is_object() {
        snapshot::advertise_list_changed(&mut reply["result"]);
    }
}

/// The `data` payloads of an SSE body, in order.
///
/// A blank line ends an event, `:` starts a comment, and several `data:` lines
/// in one event are joined with a newline, exactly as the event stream format
/// says.
pub fn parse_sse(body: &str) -> Vec<String> {
    let mut events = Vec::new();
    let mut data: Vec<String> = Vec::new();
    for line in body.lines() {
        if line.is_empty() {
            if !data.is_empty() {
                events.push(data.join("\n"));
                data.clear();
            }
            continue;
        }
        if line.starts_with(':') {
            continue;
        }
        let Some((field, value)) = line.split_once(':') else {
            continue;
        };
        if field != "data" {
            continue;
        }
        let value = value.strip_prefix(' ').unwrap_or(value);
        data.push(value.to_string());
    }
    if !data.is_empty() {
        events.push(data.join("\n"));
    }
    events
}
