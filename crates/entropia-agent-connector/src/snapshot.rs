//! The last successful server answers, kept on disk so the connector can answer
//! `initialize` and `tools/list` while EntropIA is closed (S10).
//!
//! An assistant marks an MCP server as failed when `initialize` fails, and does
//! not try again during that session. The connector therefore never fails those
//! two requests because the app is closed: it answers from this snapshot, or
//! with a minimal answer when there is none. Nothing here is a credential: the
//! file holds only what the server itself published (name, version,
//! capabilities, instructions, tool definitions).
//!
//! The file lives next to the discovery file, so every data directory and dev
//! profile has its own, and is written whole through a temporary file and a
//! rename. A file that cannot be read or understood is the same as no file.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// The MCP versions with an `initialize` handshake that the app's server
/// (rmcp, `ProtocolVersion::KNOWN_VERSIONS` of the locked 3.x) accepts. With no
/// snapshot to learn from, only these are echoed back to a client: answering a
/// version the server does not speak would make the agent talk a protocol the
/// app then rejects. `2026-07-28` is left out on purpose: it has no
/// `initialize` at all.
const SERVER_VERSIONS: &[&str] = &["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];

/// What a client that asked for no version, or one the server does not speak,
/// is answered when there is nothing to answer from: the newest of
/// [`SERVER_VERSIONS`] (rmcp's `LATEST_WITH_INITIALIZE`).
const FALLBACK_PROTOCOL_VERSION: &str = "2025-11-25";

/// File name of one client's snapshot, next to the discovery file. The client
/// id is the validated `cl_…` name (letters, digits, `-`, `_`), so it is
/// already a safe file name part; anything else is replaced.
pub fn file_name(client_id: &str) -> String {
    let safe: String = client_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("agent-connector-snapshot-{safe}.json")
}

/// What the server answered to `initialize`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InitializeSnapshot {
    /// The version of the last answer.
    protocol_version: String,
    /// Every version the server has answered: it only answers a version it
    /// supports, so each one is known to be supported.
    supported_versions: Vec<String>,
    capabilities: Map<String, Value>,
    server_info: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    instructions: Option<String>,
}

/// Everything remembered about the server. Each part is read on its own: a
/// damaged part is dropped without losing the other.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    initialize: Option<InitializeSnapshot>,
    tools: Option<Vec<Value>>,
}

impl Snapshot {
    /// Read the snapshot at `path`; whatever cannot be read is absent.
    pub fn load(path: &Path) -> Self {
        let Ok(bytes) = read_snapshot_bytes(path) else {
            return Self::default();
        };
        Self::from_bytes(&bytes)
    }

    fn from_bytes(bytes: &[u8]) -> Self {
        let Ok(Value::Object(root)) = serde_json::from_slice::<Value>(bytes) else {
            return Self::default();
        };
        let initialize = root
            .get("initialize")
            .and_then(|value| serde_json::from_value::<InitializeSnapshot>(value.clone()).ok())
            .filter(|init| !init.protocol_version.is_empty());
        let tools = root.get("tools").and_then(Value::as_array).filter(|tools| {
            tools
                .iter()
                .all(|tool| tool.get("name").is_some_and(Value::is_string))
        });
        Self {
            initialize,
            tools: tools.cloned(),
        }
    }

    /// The tool list to serve: the last one known, or an empty one.
    pub fn tools(&self) -> Vec<Value> {
        self.tools.clone().unwrap_or_default()
    }

    /// An `initialize` result built from what the server last said.
    ///
    /// The version follows MCP: the one the client asked for when the server
    /// has supported it, else the server's own last version. With no snapshot
    /// there is no server to ask, so the client's version is accepted only when
    /// the connector knows the server supports it (else the fallback version)
    /// and the answer is minimal. Either way tools advertise `listChanged`, because the
    /// connector announces the list once the app is back.
    pub fn initialize_result(&self, requested: Option<&str>) -> Value {
        match &self.initialize {
            Some(init) => {
                let version = requested
                    .filter(|version| init.supported_versions.iter().any(|v| v == version))
                    .unwrap_or(&init.protocol_version);
                let mut result = Map::new();
                result.insert("protocolVersion".into(), json!(version));
                result.insert(
                    "capabilities".into(),
                    Value::Object(init.capabilities.clone()),
                );
                result.insert("serverInfo".into(), Value::Object(init.server_info.clone()));
                if let Some(instructions) = &init.instructions {
                    result.insert("instructions".into(), json!(instructions));
                }
                let mut result = Value::Object(result);
                advertise_list_changed(&mut result);
                result
            }
            None => {
                let mut result = json!({
                    "protocolVersion": requested
                        .filter(|version| SERVER_VERSIONS.contains(version))
                        .unwrap_or(FALLBACK_PROTOCOL_VERSION),
                    "capabilities": {},
                    "serverInfo": {
                        "name": env!("CARGO_PKG_NAME"),
                        "version": env!("CARGO_PKG_VERSION"),
                    },
                });
                advertise_list_changed(&mut result);
                result
            }
        }
    }
}

/// Make an `initialize` result say that the tool list may change, keeping every
/// other capability. A result without capabilities gets them.
pub fn advertise_list_changed(result: &mut Value) {
    let Some(result) = result.as_object_mut() else {
        return;
    };
    let capabilities = result
        .entry("capabilities")
        .or_insert_with(|| Value::Object(Map::new()));
    if !capabilities.is_object() {
        *capabilities = Value::Object(Map::new());
    }
    let tools = capabilities
        .as_object_mut()
        .expect("capabilities is an object")
        .entry("tools")
        .or_insert_with(|| Value::Object(Map::new()));
    if !tools.is_object() {
        *tools = Value::Object(Map::new());
    }
    tools
        .as_object_mut()
        .expect("tools is an object")
        .insert("listChanged".into(), Value::Bool(true));
}

/// Remember a successful `initialize` result. A result that does not carry a
/// version is not a server answer and is not stored.
pub fn store_initialize(path: &Path, result: &Value) -> std::io::Result<()> {
    let Some(version) = result["protocolVersion"].as_str().filter(|v| !v.is_empty()) else {
        return Ok(());
    };
    let mut supported = Snapshot::load(path)
        .initialize
        .map(|init| init.supported_versions)
        .unwrap_or_default();
    if !supported.iter().any(|v| v == version) {
        supported.push(version.to_string());
    }
    let init = InitializeSnapshot {
        protocol_version: version.to_string(),
        supported_versions: supported,
        capabilities: result["capabilities"]
            .as_object()
            .cloned()
            .unwrap_or_default(),
        server_info: result["serverInfo"]
            .as_object()
            .cloned()
            .unwrap_or_default(),
        instructions: result["instructions"].as_str().map(str::to_string),
    };
    update(path, |root| {
        root.insert("initialize".into(), json!(init));
    })
}

/// Remember a successful, complete `tools/list`.
pub fn store_tools(path: &Path, tools: &[Value]) -> std::io::Result<()> {
    update(path, |root| {
        root.insert("tools".into(), Value::Array(tools.to_vec()));
    })
}

/// Rewrite the snapshot with one section changed and the other kept.
fn update(path: &Path, change: impl FnOnce(&mut Map<String, Value>)) -> std::io::Result<()> {
    let current = match read_snapshot_bytes(path) {
        Ok(bytes) => Snapshot::from_bytes(&bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Snapshot::default(),
        Err(error) => return Err(error),
    };
    let mut root = Map::new();
    if let Some(init) = &current.initialize {
        root.insert("initialize".into(), json!(init));
    }
    if let Some(tools) = &current.tools {
        root.insert("tools".into(), Value::Array(tools.clone()));
    }
    change(&mut root);
    write_atomically(path, Value::Object(root).to_string().as_bytes())
}

fn is_transient_fs_lock(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::PermissionDenied || matches!(error.raw_os_error(), Some(32))
}

fn read_snapshot_bytes(path: &Path) -> std::io::Result<Vec<u8>> {
    for attempt in 0..16 {
        match std::fs::read(path) {
            Ok(bytes) => return Ok(bytes),
            Err(error) if cfg!(windows) && is_transient_fs_lock(&error) && attempt < 15 => {
                std::thread::sleep(std::time::Duration::from_millis(1 + attempt));
            }
            Err(error) => return Err(error),
        }
    }
    std::fs::read(path)
}

/// Write a temporary file next to `path` and rename it over: a reader sees the
/// old file or the new one, never half of one.
fn write_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let temp: PathBuf = path.with_file_name(name);
    let written = std::fs::write(&temp, bytes).and_then(|()| {
        for attempt in 0..16 {
            match std::fs::rename(&temp, path) {
                Ok(()) => return Ok(()),
                Err(error) if cfg!(windows) && is_transient_fs_lock(&error) && attempt < 15 => {
                    std::thread::sleep(std::time::Duration::from_millis(1 + attempt));
                }
                Err(error) => return Err(error),
            }
        }
        std::fs::rename(&temp, path)
    });
    if written.is_err() {
        // Best effort: a leftover temp file would only be clutter.
        let _ = std::fs::remove_file(&temp);
    }
    written
}
