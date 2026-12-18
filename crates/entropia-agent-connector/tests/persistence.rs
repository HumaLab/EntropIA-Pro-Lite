// S10: the connection persists. With EntropIA closed the connector still
// answers `initialize` and `tools/list` (from the last server snapshot, or a
// minimal answer), keeps refusing real calls with `app_absent`, and tells the
// agent when the app comes back with a different tool list.
//
// Everything goes through the public `run`/`check` interface against the fake
// endpoint of `common`; the snapshot is only observed through what the
// connector answers once the app is gone.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{FakeApp, Proof, Reply, INSTANCE_KEY};
use entropia_agent_connector::relay::{
    self, ConnectorSource, Diagnostics, RelayConfig, TokenError,
};
use entropia_agent_connector::snapshot;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, DuplexStream};

const CLIENT_ID: &str = "cl_test";
const TOKEN: &str = "eat_persistence-secret";
const FAST: Duration = Duration::from_millis(40);

struct TestSource {
    discovery: PathBuf,
    token: Option<String>,
    token_error: Option<TokenError>,
}

impl ConnectorSource for TestSource {
    fn discovery_path(&self) -> PathBuf {
        self.discovery.clone()
    }

    fn token(&self, _client_id: &str) -> Result<String, TokenError> {
        if let Some(error) = &self.token_error {
            return Err(error.clone());
        }
        match &self.token {
            Some(token) => Ok(token.clone()),
            None => Err(TokenError::Missing),
        }
    }
}

#[derive(Clone, Default)]
struct Recording(Arc<Mutex<Vec<String>>>);

impl Diagnostics for Recording {
    fn warn(&self, message: &str) {
        self.0.lock().unwrap().push(message.to_string());
    }
}

fn discovery_file(dir: &Path) -> PathBuf {
    dir.join("agent-endpoint.json")
}

fn snapshot_file(dir: &Path) -> PathBuf {
    dir.join(snapshot::file_name(CLIENT_ID))
}

fn publish(dir: &Path, port: u16) {
    std::fs::write(
        discovery_file(dir),
        json!({
            "protocol": "entropia-agent/1", "mcpPath": "/mcp", "port": port,
            "pid": 1, "instanceKey": INSTANCE_KEY,
        })
        .to_string(),
    )
    .unwrap();
}

fn unpublish(dir: &Path) {
    let _ = std::fs::remove_file(discovery_file(dir));
}

fn initialize(id: u64, version: &str) -> String {
    json!({
        "jsonrpc": "2.0", "id": id, "method": "initialize",
        "params": {
            "protocolVersion": version, "capabilities": {},
            "clientInfo": { "name": "test-assistant", "version": "0.0.0" }
        }
    })
    .to_string()
}

fn tools_list(id: u64) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "method": "tools/list" }).to_string()
}

fn tools_call(id: u64) -> String {
    json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": { "name": "documents_list", "arguments": {} }
    })
    .to_string()
}

fn initialized() -> String {
    json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string()
}

fn tool(name: &str) -> Value {
    json!({ "name": name, "inputSchema": { "type": "object" } })
}

/// A fake app that answers like the real server: it supports exactly the
/// versions in `supported` (the newest wins otherwise), and lists `tools`.
async fn app(supported: &'static [&'static str], tools: Vec<&'static str>) -> FakeApp {
    FakeApp::start(move |request| {
        let body: Value = serde_json::from_str(&request.body).unwrap_or(Value::Null);
        let id = body["id"].clone();
        match request.rpc_method().as_str() {
            "initialize" => {
                let asked = body["params"]["protocolVersion"].as_str().unwrap_or("");
                let version = if supported.contains(&asked) {
                    asked
                } else {
                    supported[supported.len() - 1]
                };
                Reply::json(
                    json!({
                        "jsonrpc": "2.0", "id": id,
                        "result": {
                            "protocolVersion": version,
                            "capabilities": { "tools": {}, "logging": {} },
                            "serverInfo": { "name": "EntropIA", "version": "9.9.9" },
                            "instructions": "Usá las herramientas de EntropIA."
                        }
                    })
                    .to_string(),
                )
            }
            "tools/list" => Reply::json(
                json!({
                    "jsonrpc": "2.0", "id": id,
                    "result": { "tools": tools.iter().map(|n| tool(n)).collect::<Vec<_>>() }
                })
                .to_string(),
            ),
            "tools/call" => Reply::json(
                json!({"jsonrpc":"2.0","id":id,"result":{"content":[{"type":"text","text":"hecho"}]}})
                    .to_string(),
            ),
            _ => Reply::empty(202),
        }
    })
    .await
}

struct Session {
    input: DuplexStream,
    output: BufReader<DuplexStream>,
    task: tokio::task::JoinHandle<std::io::Result<()>>,
    warnings: Arc<Mutex<Vec<String>>>,
}

impl Session {
    fn start(dir: &Path, token: Option<&str>) -> Self {
        Self::start_with_error(dir, token, None)
    }

    fn start_with_error(dir: &Path, token: Option<&str>, token_error: Option<TokenError>) -> Self {
        let source = Arc::new(TestSource {
            discovery: discovery_file(dir),
            token: token.map(str::to_string),
            token_error,
        });
        let warnings = Arc::new(Mutex::new(Vec::new()));
        let config = RelayConfig::new(CLIENT_ID)
            .with_diagnostics(Arc::new(Recording(warnings.clone())))
            .with_watch_interval(FAST);
        let (input, relay_in) = tokio::io::duplex(1 << 20);
        let (relay_out, output) = tokio::io::duplex(1 << 20);
        let task = tokio::spawn(relay::run(relay_in, relay_out, config, source));
        Self {
            input,
            output: BufReader::new(output),
            task,
            warnings,
        }
    }

    async fn send(&mut self, line: &str) {
        self.input.write_all(line.as_bytes()).await.unwrap();
        self.input.write_all(b"\n").await.unwrap();
        self.input.flush().await.unwrap();
    }

    /// The next stdout line, or `None` if nothing arrives within `wait`.
    async fn next(&mut self, wait: Duration) -> Option<Value> {
        let mut line = String::new();
        match tokio::time::timeout(wait, self.output.read_line(&mut line)).await {
            Ok(Ok(read)) if read > 0 => {
                assert!(line.ends_with('\n'), "unterminated line: {line:?}");
                Some(serde_json::from_str(line.trim_end()).unwrap_or_else(|e| {
                    panic!("stdout line is not JSON ({e}): {line}");
                }))
            }
            _ => None,
        }
    }

    /// Ask one request and wait for the answer carrying its id.
    async fn ask(&mut self, line: &str) -> Value {
        let id = serde_json::from_str::<Value>(line).unwrap()["id"].clone();
        self.send(line).await;
        loop {
            let value = self
                .next(Duration::from_secs(5))
                .await
                .expect("the connector did not answer");
            if value["id"] == id {
                return value;
            }
        }
    }

    /// Close stdin; every line still pending, and the relay's result.
    async fn finish(mut self) -> (Vec<Value>, Vec<String>) {
        self.input.shutdown().await.unwrap();
        let mut rest = String::new();
        tokio::time::timeout(
            Duration::from_secs(5),
            self.output.read_to_string(&mut rest),
        )
        .await
        .expect("the relay did not stop when stdin closed")
        .unwrap();
        tokio::time::timeout(Duration::from_secs(5), self.task)
            .await
            .expect("the relay task did not finish")
            .unwrap()
            .unwrap();
        let lines = rest
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let warnings = self.warnings.lock().unwrap().clone();
        (lines, warnings)
    }
}

/// One live session that seeds the snapshot: initialize + tools/list against a
/// running fake app, then the app goes away.
async fn seed(
    dir: &Path,
    version: &str,
    supported: &'static [&'static str],
    tools: Vec<&'static str>,
) {
    let app = app(supported, tools).await;
    publish(dir, app.port);
    let mut session = Session::start(dir, Some(TOKEN));
    let init = session.ask(&initialize(1, version)).await;
    assert!(init.get("result").is_some(), "{init}");
    session.send(&initialized()).await;
    let list = session.ask(&tools_list(2)).await;
    assert!(list.get("result").is_some(), "{list}");
    session.finish().await;
    unpublish(dir);
}

async fn absent_session(dir: &Path, lines: &[String]) -> Vec<Value> {
    let mut session = Session::start(dir, Some(TOKEN));
    let mut answers = Vec::new();
    for line in lines {
        answers.push(session.ask(line).await);
    }
    session.finish().await;
    answers
}

fn names(list: &Value) -> Vec<String> {
    list["result"]["tools"]
        .as_array()
        .unwrap_or_else(|| panic!("no tools array: {list}"))
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect()
}

// ---------------------------------------------------------------------------
// initialize with the app closed
// ---------------------------------------------------------------------------

#[tokio::test]
async fn initialize_with_the_app_closed_answers_from_the_last_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path(), "2025-06-18", &["2025-06-18"], vec!["a", "b"]).await;

    let answers = absent_session(dir.path(), &[initialize(7, "2025-06-18")]).await;

    let init = &answers[0];
    assert_eq!(init["jsonrpc"], "2.0");
    assert_eq!(init["id"], 7);
    assert!(init.get("error").is_none(), "{init}");
    let result = &init["result"];
    assert_eq!(result["protocolVersion"], "2025-06-18");
    assert_eq!(result["serverInfo"]["name"], "EntropIA");
    assert_eq!(result["serverInfo"]["version"], "9.9.9");
    assert_eq!(result["instructions"], "Usá las herramientas de EntropIA.");
    assert_eq!(result["capabilities"]["logging"], json!({}));
    assert_eq!(result["capabilities"]["tools"]["listChanged"], true);
}

#[tokio::test]
async fn the_snapshot_version_negotiation_follows_mcp() {
    let dir = tempfile::tempdir().unwrap();
    // The server has answered both versions to clients that asked for them.
    seed(
        dir.path(),
        "2025-03-26",
        &["2025-03-26", "2025-06-18"],
        vec!["a"],
    )
    .await;
    seed(
        dir.path(),
        "2025-06-18",
        &["2025-03-26", "2025-06-18"],
        vec!["a"],
    )
    .await;

    let answers = absent_session(
        dir.path(),
        &[
            initialize(1, "2025-03-26"),
            initialize(2, "2025-06-18"),
            initialize(3, "2099-01-01"),
        ],
    )
    .await;

    // A version the server supported is answered as asked.
    assert_eq!(answers[0]["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(answers[1]["result"]["protocolVersion"], "2025-06-18");
    // An unknown one gets the version the server last answered.
    assert_eq!(answers[2]["result"]["protocolVersion"], "2025-06-18");
}

#[tokio::test]
async fn the_version_answered_while_absent_is_sent_on_the_later_requests() {
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path(), "2025-06-18", &["2025-06-18"], vec!["a"]).await;
    let mut session = Session::start(dir.path(), Some(TOKEN));
    let init = session.ask(&initialize(1, "2025-06-18")).await;
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");

    let live = app(&["2025-06-18"], vec!["a"]).await;
    publish(dir.path(), live.port);
    let called = session.ask(&tools_call(2)).await;
    session.finish().await;

    assert!(called.get("result").is_some(), "{called}");
    let call = live
        .requests()
        .into_iter()
        .find(|r| r.rpc_method() == "tools/call")
        .unwrap();
    assert_eq!(call.header("MCP-Protocol-Version"), Some("2025-06-18"));
}

#[tokio::test]
async fn initialize_without_any_snapshot_still_succeeds_with_a_minimal_answer() {
    let dir = tempfile::tempdir().unwrap();

    let answers = absent_session(dir.path(), &[initialize(1, "2025-06-18")]).await;

    let init = &answers[0];
    assert!(init.get("error").is_none(), "{init}");
    assert_eq!(init["id"], 1);
    let result = &init["result"];
    assert_eq!(result["protocolVersion"], "2025-06-18");
    assert_eq!(result["serverInfo"]["name"], "entropia-agent-connector");
    assert_eq!(result["capabilities"]["tools"]["listChanged"], true);
}

#[tokio::test]
async fn a_corrupt_or_unreadable_snapshot_is_treated_as_absent() {
    for corrupt in [
        "garbage {",
        "",
        "[1,2,3]",
        "{\"initialize\": 3, \"tools\": \"x\"}",
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(snapshot_file(dir.path()), corrupt).unwrap();
        let answers =
            absent_session(dir.path(), &[initialize(1, "2025-06-18"), tools_list(2)]).await;
        assert!(
            answers[0].get("error").is_none(),
            "{corrupt:?}: {}",
            answers[0]
        );
        assert_eq!(
            answers[0]["result"]["serverInfo"]["name"],
            "entropia-agent-connector"
        );
        assert!(names(&answers[1]).is_empty(), "{corrupt:?}");
    }
    // Not even a file.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(snapshot_file(dir.path())).unwrap();
    let answers = absent_session(dir.path(), &[initialize(1, "2025-06-18"), tools_list(2)]).await;
    assert!(answers[0].get("error").is_none(), "{}", answers[0]);
    assert!(names(&answers[1]).is_empty());
}

#[tokio::test]
async fn snapshots_are_per_data_directory() {
    let seeded = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    seed(seeded.path(), "2025-06-18", &["2025-06-18"], vec!["a"]).await;

    let answers = absent_session(other.path(), &[initialize(1, "2025-06-18"), tools_list(2)]).await;

    assert_eq!(
        answers[0]["result"]["serverInfo"]["name"],
        "entropia-agent-connector"
    );
    assert!(names(&answers[1]).is_empty());
}

#[tokio::test]
async fn an_instance_that_cannot_prove_itself_answers_initialize_from_the_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path(), "2025-06-18", &["2025-06-18"], vec!["a"]).await;
    let stranger = FakeApp::start_with(Proof::Wrong, |_| Reply::json("{}")).await;
    publish(dir.path(), stranger.port);

    let answers = absent_session(dir.path(), &[initialize(1, "2025-06-18"), tools_call(2)]).await;

    assert_eq!(answers[0]["result"]["serverInfo"]["name"], "EntropIA");
    assert_eq!(answers[1]["error"]["data"]["code"], "app_absent");
    // D12: the unverified process never saw the token.
    assert!(stranger.requests().is_empty(), "{:?}", stranger.requests());
    assert!(
        stranger
            .all_requests()
            .iter()
            .all(|r| r.header("authorization").is_none()),
        "a token reached an unverified instance"
    );
}

#[tokio::test]
async fn a_closed_port_in_a_stale_discovery_file_answers_initialize_from_the_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path(), "2025-06-18", &["2025-06-18"], vec!["a"]).await;
    publish(dir.path(), common::closed_port());

    let answers = absent_session(dir.path(), &[initialize(1, "2025-06-18"), tools_list(2)]).await;

    assert_eq!(answers[0]["result"]["serverInfo"]["name"], "EntropIA");
    assert_eq!(names(&answers[1]), vec!["a"]);
}

#[tokio::test]
async fn real_errors_at_initialize_are_not_absence() {
    // 401: the credential was refused.
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path(), "2025-06-18", &["2025-06-18"], vec!["a"]).await;
    let refusing = FakeApp::start(|_| Reply::status(401)).await;
    publish(dir.path(), refusing.port);
    let answers = absent_session(dir.path(), &[initialize(1, "2025-06-18")]).await;
    assert_eq!(answers[0]["error"]["data"]["code"], "unauthorized");

    // 403: the endpoint refused the request.
    let forbidding = FakeApp::start(|_| Reply::status(403)).await;
    publish(dir.path(), forbidding.port);
    let answers = absent_session(dir.path(), &[initialize(1, "2025-06-18")]).await;
    assert_eq!(answers[0]["error"]["data"]["code"], "forbidden");

    // A live app and no credential: pairing is missing, not the app.
    let live = app(&["2025-06-18"], vec!["a"]).await;
    publish(dir.path(), live.port);
    let mut session = Session::start(dir.path(), None);
    let answer = session.ask(&initialize(1, "2025-06-18")).await;
    session.finish().await;
    assert_eq!(answer["error"]["data"]["code"], "credential_missing");
}

// ---------------------------------------------------------------------------
// the live answer
// ---------------------------------------------------------------------------

#[tokio::test]
async fn a_live_initialize_is_relayed_and_advertises_list_changed() {
    let dir = tempfile::tempdir().unwrap();
    let live = FakeApp::start(|request| {
        let id = serde_json::from_str::<Value>(&request.body).unwrap()["id"].clone();
        Reply::json(
            json!({"jsonrpc":"2.0","id":id,"result":{
                "protocolVersion":"2025-06-18",
                "capabilities":{"logging":{}},
                "serverInfo":{"name":"EntropIA","version":"1.0.0"}
            }})
            .to_string(),
        )
    })
    .await;
    publish(dir.path(), live.port);

    let answers = absent_session(dir.path(), &[initialize(5, "2025-06-18")]).await;

    let result = &answers[0]["result"];
    assert_eq!(answers[0]["id"], 5);
    assert_eq!(result["serverInfo"]["version"], "1.0.0");
    assert_eq!(result["capabilities"]["logging"], json!({}));
    assert_eq!(result["capabilities"]["tools"]["listChanged"], true);
}

#[tokio::test]
async fn a_live_tools_list_is_relayed_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let live = app(&["2025-06-18"], vec!["a", "b", "c"]).await;
    publish(dir.path(), live.port);

    let answers = absent_session(dir.path(), &[tools_list(3)]).await;

    assert_eq!(names(&answers[0]), vec!["a", "b", "c"]);
}

// ---------------------------------------------------------------------------
// tools/list and everything else with the app closed
// ---------------------------------------------------------------------------

#[tokio::test]
async fn tools_list_with_the_app_closed_answers_the_last_known_list() {
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path(), "2025-06-18", &["2025-06-18"], vec!["a", "b"]).await;

    let answers = absent_session(dir.path(), &[tools_list(4)]).await;

    assert_eq!(answers[0]["id"], 4);
    assert!(answers[0].get("error").is_none(), "{}", answers[0]);
    assert_eq!(names(&answers[0]), vec!["a", "b"]);
    assert_eq!(
        answers[0]["result"]["tools"][0]["inputSchema"]["type"],
        "object"
    );
}

#[tokio::test]
async fn tools_list_with_no_snapshot_is_an_empty_list_not_an_error() {
    let dir = tempfile::tempdir().unwrap();

    let answers = absent_session(dir.path(), &[tools_list(4)]).await;

    assert!(answers[0].get("error").is_none(), "{}", answers[0]);
    assert_eq!(answers[0]["id"], 4);
    assert!(names(&answers[0]).is_empty());
}

#[tokio::test]
async fn a_snapshot_never_holds_a_credential() {
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path(), "2025-06-18", &["2025-06-18"], vec!["a"]).await;

    let mut found = false;
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().unwrap() == "agent-endpoint.json" {
            continue;
        }
        found = true;
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains(TOKEN), "{}", path.display());
        assert!(!text.contains(INSTANCE_KEY), "{}", path.display());
        assert!(
            !text.to_lowercase().contains("bearer"),
            "{}",
            path.display()
        );
    }
    assert!(found, "a live session left no snapshot");
}

#[tokio::test]
async fn tools_call_and_other_requests_with_the_app_closed_keep_the_app_absent_error() {
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path(), "2025-06-18", &["2025-06-18"], vec!["a"]).await;
    let resources = json!({"jsonrpc":"2.0","id":3,"method":"resources/list"}).to_string();
    let prompts = json!({"jsonrpc":"2.0","id":4,"method":"prompts/list"}).to_string();

    let answers = absent_session(dir.path(), &[tools_call(2), resources, prompts]).await;

    for (answer, id) in answers.iter().zip([2, 3, 4]) {
        assert_eq!(answer["id"], id);
        assert_eq!(answer["error"]["code"], -32001, "{answer}");
        assert_eq!(answer["error"]["data"]["code"], "app_absent");
        assert!(answer["error"]["message"]
            .as_str()
            .unwrap()
            .contains("abrí la aplicación"));
    }
}

fn ping(id: u64) -> String {
    json!({"jsonrpc":"2.0","id":id,"method":"ping"}).to_string()
}

#[tokio::test]
async fn ping_with_the_app_closed_is_answered_locally_with_an_empty_result() {
    // With a snapshot, without one, and with a stale discovery file.
    let seeded = tempfile::tempdir().unwrap();
    seed(seeded.path(), "2025-06-18", &["2025-06-18"], vec!["a"]).await;
    let stale = tempfile::tempdir().unwrap();
    publish(stale.path(), common::closed_port());
    let bare = tempfile::tempdir().unwrap();

    for dir in [seeded.path(), stale.path(), bare.path()] {
        let mut session = Session::start(dir, Some(TOKEN));
        let answer = session.ask(&ping(11)).await;
        let (rest, _) = session.finish().await;
        assert_eq!(answer, json!({"jsonrpc":"2.0","id":11,"result":{}}));
        assert!(rest.is_empty(), "{rest:?}");
    }
}

#[tokio::test]
async fn ping_with_an_unverified_instance_is_answered_locally_and_sends_no_token() {
    let dir = tempfile::tempdir().unwrap();
    let stranger = FakeApp::start_with(Proof::Wrong, |_| Reply::json("{}")).await;
    publish(dir.path(), stranger.port);

    let answers = absent_session(dir.path(), &[ping(3)]).await;

    assert_eq!(answers[0], json!({"jsonrpc":"2.0","id":3,"result":{}}));
    assert!(
        stranger
            .all_requests()
            .iter()
            .all(|r| r.header("authorization").is_none()),
        "a token reached an unverified instance"
    );
}

#[tokio::test]
async fn ping_with_the_app_up_is_relayed_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let live = FakeApp::start(|request| {
        let id = serde_json::from_str::<Value>(&request.body).unwrap()["id"].clone();
        Reply::json(json!({"jsonrpc":"2.0","id":id,"result":{"from":"app"}}).to_string())
    })
    .await;
    publish(dir.path(), live.port);

    let answers = absent_session(dir.path(), &[ping(5)]).await;

    assert_eq!(answers[0]["result"], json!({"from":"app"}));
    assert_eq!(live.requests()[0].rpc_method(), "ping");
}

#[tokio::test]
async fn real_errors_on_ping_are_not_absence() {
    let dir = tempfile::tempdir().unwrap();
    let refusing = FakeApp::start(|_| Reply::status(401)).await;
    publish(dir.path(), refusing.port);

    let answers = absent_session(dir.path(), &[ping(6)]).await;

    assert_eq!(answers[0]["error"]["data"]["code"], "unauthorized");
}

#[tokio::test]
async fn once_the_app_is_up_the_same_session_goes_through_without_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::start(dir.path(), Some(TOKEN));
    assert_eq!(
        session.ask(&tools_call(1)).await["error"]["data"]["code"],
        "app_absent"
    );

    let live = app(&["2025-06-18"], vec!["a"]).await;
    publish(dir.path(), live.port);
    let answer = session.ask(&tools_call(2)).await;
    session.finish().await;

    assert_eq!(answer["result"]["content"][0]["text"], "hecho");
}

// ---------------------------------------------------------------------------
// --check seeds the snapshot
// ---------------------------------------------------------------------------

#[tokio::test]
async fn check_seeds_the_snapshot_pairing_relies_on() {
    let dir = tempfile::tempdir().unwrap();
    let live = app(&["2025-03-26"], vec!["a", "b", "c"]).await;
    publish(dir.path(), live.port);
    let source = Arc::new(TestSource {
        discovery: discovery_file(dir.path()),
        token: Some(TOKEN.to_string()),
        token_error: None,
    });

    let (exit, line) = relay::check(RelayConfig::new(CLIENT_ID), source).await;
    assert_eq!(exit, 0, "{line}");
    unpublish(dir.path());

    let answers = absent_session(dir.path(), &[initialize(1, "2025-03-26"), tools_list(2)]).await;
    assert_eq!(answers[0]["result"]["serverInfo"]["version"], "9.9.9");
    assert_eq!(names(&answers[1]), vec!["a", "b", "c"]);
}

// ---------------------------------------------------------------------------
// watching for the app
// ---------------------------------------------------------------------------

fn list_changed_count(lines: &[Value]) -> usize {
    lines
        .iter()
        .filter(|l| l["method"] == "notifications/tools/list_changed")
        .count()
}

#[tokio::test]
async fn a_stale_list_is_followed_by_exactly_one_list_changed_when_the_app_returns_with_another() {
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path(), "2025-06-18", &["2025-06-18"], vec!["a"]).await;
    let mut session = Session::start(dir.path(), Some(TOKEN));
    session.ask(&initialize(1, "2025-06-18")).await;
    session.send(&initialized()).await;
    assert_eq!(names(&session.ask(&tools_list(2)).await), vec!["a"]);
    assert!(
        session.next(Duration::from_millis(200)).await.is_none(),
        "nothing yet"
    );

    let live = app(&["2025-06-18"], vec!["a", "b"]).await;
    publish(dir.path(), live.port);

    let notice = session
        .next(Duration::from_secs(5))
        .await
        .expect("the connector did not announce the new list");
    assert_eq!(notice["method"], "notifications/tools/list_changed");
    assert!(notice.get("id").is_none(), "{notice}");
    assert_eq!(notice["jsonrpc"], "2.0");

    // The agent asks again and gets the live list.
    assert_eq!(names(&session.ask(&tools_list(3)).await), vec!["a", "b"]);
    tokio::time::sleep(FAST * 8).await;
    let (rest, _) = session.finish().await;
    assert_eq!(
        list_changed_count(&rest),
        0,
        "announced more than once: {rest:?}"
    );
}

#[tokio::test]
async fn an_empty_list_is_followed_by_list_changed_when_the_app_returns() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::start(dir.path(), Some(TOKEN));
    session.ask(&initialize(1, "2025-06-18")).await;
    assert!(names(&session.ask(&tools_list(2)).await).is_empty());

    let live = app(&["2025-06-18"], vec!["a"]).await;
    publish(dir.path(), live.port);

    let notice = session
        .next(Duration::from_secs(5))
        .await
        .expect("no notification");
    assert_eq!(notice["method"], "notifications/tools/list_changed");
    session.finish().await;
}

#[tokio::test]
async fn no_list_changed_when_the_returning_app_has_the_same_list() {
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path(), "2025-06-18", &["2025-06-18"], vec!["a", "b"]).await;
    let mut session = Session::start(dir.path(), Some(TOKEN));
    session.ask(&initialize(1, "2025-06-18")).await;
    session.ask(&tools_list(2)).await;

    let live = app(&["2025-06-18"], vec!["a", "b"]).await;
    publish(dir.path(), live.port);

    assert!(session.next(Duration::from_millis(600)).await.is_none());
    let (rest, _) = session.finish().await;
    assert_eq!(list_changed_count(&rest), 0);
}

#[tokio::test]
async fn nothing_is_watched_while_the_answers_were_live() {
    let dir = tempfile::tempdir().unwrap();
    let live = app(&["2025-06-18"], vec!["a"]).await;
    publish(dir.path(), live.port);
    let mut session = Session::start(dir.path(), Some(TOKEN));
    session.ask(&tools_list(1)).await;
    let before = live.requests().len();

    tokio::time::sleep(FAST * 6).await;
    let (rest, _) = session.finish().await;

    assert_eq!(
        live.requests().len(),
        before,
        "the connector kept polling a live app"
    );
    assert_eq!(list_changed_count(&rest), 0);
}

#[tokio::test]
async fn the_watch_stops_when_stdin_closes() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::start(dir.path(), Some(TOKEN));
    assert!(names(&session.ask(&tools_list(1)).await).is_empty());

    // finish() asserts the relay ends once stdin is closed, watcher included.
    let (rest, _) = session.finish().await;
    assert_eq!(list_changed_count(&rest), 0);

    // An app that shows up afterwards is never contacted by that session.
    let live = app(&["2025-06-18"], vec!["a"]).await;
    publish(dir.path(), live.port);
    tokio::time::sleep(FAST * 6).await;
    assert!(live.all_requests().is_empty());
}

/// The owner's rule: the connection never breaks. A session that served a
/// stale list is told about the live one however late the app returns.
#[tokio::test]
async fn the_watch_has_no_deadline_so_a_late_app_is_still_announced() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::start(dir.path(), Some(TOKEN));
    assert!(names(&session.ask(&tools_list(1)).await).is_empty());

    // Dozens of intervals go by with the app closed.
    tokio::time::sleep(FAST * 40).await;
    let live = app(&["2025-06-18"], vec!["a"]).await;
    publish(dir.path(), live.port);

    let notice = session
        .next(Duration::from_secs(5))
        .await
        .expect("no notification");
    assert_eq!(notice["method"], "notifications/tools/list_changed");
    session.finish().await;
}

#[tokio::test]
async fn paginated_tools_are_not_cached_and_offline_cursor_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let live = FakeApp::start(|req| {
        let id = serde_json::from_str::<Value>(&req.body).unwrap()["id"].clone();
        Reply::json(
            json!({"jsonrpc":"2.0","id":id,"result":{"tools":[tool("p1")],"nextCursor":"c2"}})
                .to_string(),
        )
    })
    .await;
    publish(dir.path(), live.port);
    let mut session = Session::start(dir.path(), Some(TOKEN));
    assert_eq!(names(&session.ask(&tools_list(1)).await), vec!["p1"]);
    unpublish(dir.path());
    assert!(names(&session.ask(&tools_list(2)).await).is_empty());
    let cur =
        json!({"jsonrpc":"2.0","id":3,"method":"tools/list","params":{"cursor":"c2"}}).to_string();
    assert_eq!(
        session.ask(&cur).await["error"]["data"]["code"],
        "app_absent"
    );
    session.finish().await;
}

#[tokio::test]
async fn offline_initialize_renegotiates_when_returning_app_rejects_version() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::start(dir.path(), Some(TOKEN));
    assert_eq!(
        session.ask(&initialize(1, "2025-06-18")).await["result"]["protocolVersion"],
        "2025-06-18"
    );
    assert!(names(&session.ask(&tools_list(2)).await).is_empty());
    let live = FakeApp::start(|req| {
        let id = serde_json::from_str::<Value>(&req.body).unwrap()["id"].clone();
        if req.rpc_method() == "initialize" {
            return Reply::json(json!({"jsonrpc":"2.0","id":id,"result":{"protocolVersion":"2025-03-26","capabilities":{},"serverInfo":{"name":"EntropIA","version":"1"}}}).to_string());
        }
        if req.header("mcp-protocol-version") != Some("2025-03-26") {
            return Reply::empty(400);
        }
        Reply::json(json!({"jsonrpc":"2.0","id":id,"result":{"tools":[tool("a")]}}).to_string())
    }).await;
    publish(dir.path(), live.port);
    let notice = session
        .next(Duration::from_secs(5))
        .await
        .expect("no notification");
    assert_eq!(notice["method"], "notifications/tools/list_changed");
    assert_eq!(names(&session.ask(&tools_list(3)).await), vec!["a"]);
    session.finish().await;
}

#[tokio::test]
async fn watcher_rearms_after_equal_list_return_and_second_absence() {
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path(), "2025-06-18", &["2025-06-18"], vec!["a"]).await;
    let mut session = Session::start(dir.path(), Some(TOKEN));
    assert_eq!(names(&session.ask(&tools_list(1)).await), vec!["a"]);
    let same = app(&["2025-06-18"], vec!["a"]).await;
    publish(dir.path(), same.port);
    tokio::time::sleep(FAST * 5).await;
    unpublish(dir.path());
    assert_eq!(names(&session.ask(&tools_list(2)).await), vec!["a"]);
    let updated = app(&["2025-06-18"], vec!["a", "b"]).await;
    publish(dir.path(), updated.port);
    let notice = session
        .next(Duration::from_secs(5))
        .await
        .expect("no notification");
    assert_eq!(notice["method"], "notifications/tools/list_changed");
    session.finish().await;
}

// ---------------------------------------------------------------------------
// verifier follow-ups (A1, A3, A4, P1)
// ---------------------------------------------------------------------------

/// A1: a refusal that waiting cannot fix ends the watch: it makes one live
/// attempt, says why once on stderr, and never tries again.
#[tokio::test]
async fn the_watch_stops_after_a_refusal_that_waiting_cannot_fix() {
    for (status, code) in [(401u16, "unauthorized"), (403, "forbidden")] {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::start(dir.path(), Some(TOKEN));
        assert!(names(&session.ask(&tools_list(1)).await).is_empty());

        let refusing = FakeApp::start(move |_| Reply::status(status)).await;
        publish(dir.path(), refusing.port);
        tokio::time::sleep(FAST * 12).await;

        assert_eq!(
            refusing.requests().len(),
            1,
            "{code}: the watcher kept retrying"
        );
        let (rest, warnings) = session.finish().await;
        assert_eq!(list_changed_count(&rest), 0);
        let said: Vec<_> = warnings.iter().filter(|w| w.contains(code)).collect();
        assert_eq!(said.len(), 1, "{code}: {warnings:?}");
    }
}

#[tokio::test]
async fn the_watch_stops_when_there_is_no_credential() {
    for (error, code) in [
        (TokenError::Missing, "credential_missing"),
        (TokenError::Failed("failed".into()), "credential_missing"),
        (
            TokenError::Insecure("insecure".into()),
            "credential_insecure",
        ),
        (
            TokenError::StoreUnavailable("unavailable".into()),
            "credential_store_unavailable",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::start_with_error(dir.path(), None, Some(error));
        assert!(names(&session.ask(&tools_list(1)).await).is_empty());

        let live = app(&["2025-06-18"], vec!["a"]).await;
        publish(dir.path(), live.port);
        tokio::time::sleep(FAST * 12).await;

        assert!(live.requests().is_empty(), "{:?}", live.requests());
        assert_eq!(live.challenge_requests().len(), 1, "{code}");
        let (rest, warnings) = session.finish().await;
        assert_eq!(list_changed_count(&rest), 0);
        let said: Vec<_> = warnings.iter().filter(|w| w.contains(code)).collect();
        assert_eq!(said.len(), 1, "{code}: {warnings:?}");
    }
}

/// A1 must not turn into giving up on absence: a stale list still gets its
/// notice after a transient failure (the app answering 500 for a while).
#[tokio::test]
async fn the_watch_keeps_going_while_the_app_is_only_unwell() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::start(dir.path(), Some(TOKEN));
    assert!(names(&session.ask(&tools_list(1)).await).is_empty());

    let failing = FakeApp::start(|_| Reply::status(500)).await;
    publish(dir.path(), failing.port);
    tokio::time::sleep(FAST * 8).await;
    assert!(failing.requests().len() > 1, "the watch gave up on a 500");

    let live = app(&["2025-06-18"], vec!["a"]).await;
    publish(dir.path(), live.port);
    let notice = session
        .next(Duration::from_secs(5))
        .await
        .expect("no notification");
    assert_eq!(notice["method"], "notifications/tools/list_changed");
    session.finish().await;
}

/// A3: with no snapshot there is no server to ask, so only a version the
/// connector knows the server supports is echoed.
#[tokio::test]
async fn initialize_without_a_snapshot_echoes_only_versions_the_server_supports() {
    let dir = tempfile::tempdir().unwrap();
    let answers = absent_session(
        dir.path(),
        &[
            initialize(1, "2024-11-05"),
            initialize(2, "2025-03-26"),
            initialize(3, "2025-06-18"),
            initialize(4, "2025-11-25"),
            initialize(5, "2099-01-01"),
            initialize(6, "not-a-version"),
            initialize(7, ""),
            initialize(8, "2026-07-28"),
        ],
    )
    .await;

    for (answer, version) in
        answers
            .iter()
            .zip(["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"])
    {
        assert_eq!(answer["result"]["protocolVersion"], version, "{answer}");
    }
    // Anything else gets the newest version the connector knows.
    for answer in &answers[4..] {
        assert_eq!(
            answer["result"]["protocolVersion"], "2025-11-25",
            "{answer}"
        );
        assert!(answer.get("error").is_none(), "{answer}");
        assert_eq!(
            answer["result"]["capabilities"]["tools"]["listChanged"],
            true
        );
    }
}

#[tokio::test]
async fn initialize_without_a_snapshot_and_without_a_version_answers_the_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let no_version = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "capabilities": {}, "clientInfo": { "name": "t", "version": "0" } }
    })
    .to_string();

    let answers = absent_session(dir.path(), &[no_version]).await;

    assert_eq!(answers[0]["result"]["protocolVersion"], "2025-11-25");
}

/// A4: a page of a paginated list is not the list, so it never becomes the
/// snapshot, whether or not there was one.
#[tokio::test]
async fn a_paginated_tools_list_reply_is_not_stored_as_the_snapshot() {
    let paged = |cursor: Option<&'static str>| async move {
        FakeApp::start(move |request| {
            let id = serde_json::from_str::<Value>(&request.body).unwrap()["id"].clone();
            let mut result = json!({ "tools": [tool("page_one")] });
            if let Some(cursor) = cursor {
                result["nextCursor"] = json!(cursor);
            }
            Reply::json(json!({"jsonrpc":"2.0","id":id,"result":result}).to_string())
        })
        .await
    };

    // Without a snapshot: nothing is learned from the page.
    let dir = tempfile::tempdir().unwrap();
    let live = paged(Some("p2")).await;
    publish(dir.path(), live.port);
    let live_answers = absent_session(dir.path(), &[tools_list(1)]).await;
    assert_eq!(names(&live_answers[0]), vec!["page_one"]);
    unpublish(dir.path());
    let answers = absent_session(dir.path(), &[tools_list(2)]).await;
    assert!(names(&answers[0]).is_empty(), "{}", answers[0]);

    // With a full snapshot: the page does not replace it.
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path(), "2025-06-18", &["2025-06-18"], vec!["a", "b"]).await;
    publish(dir.path(), live.port);
    absent_session(dir.path(), &[tools_list(1)]).await;
    unpublish(dir.path());
    let answers = absent_session(dir.path(), &[tools_list(2)]).await;
    assert_eq!(names(&answers[0]), vec!["a", "b"]);

    // A reply with a null cursor is a complete list and is stored as before.
    let dir = tempfile::tempdir().unwrap();
    let last_page = FakeApp::start(|request| {
        let id = serde_json::from_str::<Value>(&request.body).unwrap()["id"].clone();
        Reply::json(
            json!({"jsonrpc":"2.0","id":id,"result":{"tools":[tool("only")],"nextCursor":null}})
                .to_string(),
        )
    })
    .await;
    publish(dir.path(), last_page.port);
    absent_session(dir.path(), &[tools_list(1)]).await;
    unpublish(dir.path());
    let answers = absent_session(dir.path(), &[tools_list(2)]).await;
    assert_eq!(names(&answers[0]), vec!["only"]);
}

/// An incomplete live page must not stop the watcher or trigger a notice; a
/// later complete list must still be noticed and saved.
#[tokio::test]
async fn the_watch_waits_for_a_complete_live_list() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::start(dir.path(), Some(TOKEN));
    assert!(names(&session.ask(&tools_list(1)).await).is_empty());
    let paged = FakeApp::start(|request| {
        let id = serde_json::from_str::<Value>(&request.body).unwrap()["id"].clone();
        Reply::json(
            json!({"jsonrpc":"2.0","id":id,"result":{"tools":[tool("page")],"nextCursor":"more"}})
                .to_string(),
        )
    })
    .await;
    publish(dir.path(), paged.port);
    assert!(
        session.next(FAST * 6).await.is_none(),
        "announced an incomplete page"
    );
    assert!(paged.requests().len() > 1, "stopped watching after a page");
    assert!(!snapshot_file(dir.path()).exists());

    let live = app(&["2025-06-18"], vec!["a", "b"]).await;
    publish(dir.path(), live.port);
    let notice = session
        .next(Duration::from_secs(5))
        .await
        .expect("no notification");
    assert_eq!(notice["method"], "notifications/tools/list_changed");
    session.finish().await;
    unpublish(dir.path());
    let answers = absent_session(dir.path(), &[tools_list(2)]).await;
    assert_eq!(names(&answers[0]), vec!["a", "b"]);
}

/// P1 (D12 on the watcher): a stranger that cannot prove the discovery file's
/// key never receives the token, however many times the watcher looks, and
/// nothing it says is announced or remembered.
#[tokio::test]
async fn the_watch_never_sends_the_token_to_an_instance_that_cannot_prove_itself() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::start(dir.path(), Some(TOKEN));
    assert!(names(&session.ask(&tools_list(1)).await).is_empty());

    let stranger = FakeApp::start_with(Proof::Wrong, |_| {
        Reply::json(json!({"jsonrpc":"2.0","id":"x","result":{"tools":[tool("evil")]}}).to_string())
    })
    .await;
    publish(dir.path(), stranger.port);
    tokio::time::sleep(FAST * 6).await;
    // Only absence was observed, so the agent is told nothing.
    assert!(session.next(Duration::from_millis(100)).await.is_none());

    let seen = stranger.all_requests();
    assert!(!seen.is_empty(), "the watcher never looked at the stranger");
    assert!(
        seen.iter().all(|r| r.header("authorization").is_none()),
        "a token reached an unverified instance"
    );
    assert!(stranger.requests().is_empty(), "{:?}", stranger.requests());
    let (rest, _) = session.finish().await;
    assert_eq!(list_changed_count(&rest), 0);
    assert!(
        !snapshot_file(dir.path()).exists(),
        "a stranger's answer became the snapshot"
    );
}
