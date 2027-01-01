//! Endpoint-level tests for the read-only tools (T3, D10).
//!
//! They drive the real loopback endpoint with reqwest against a fixture archive
//! built by the real migrations, so what they assert is what an assistant gets:
//! HTTP status, `isError`, the structured payload, the audit file on disk.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use super::access::{tests::MemorySecrets, AgentAccess, Grants, Scope};
use super::audit::AUDIT_FILE;
use super::mcp::{
    ERROR_FORBIDDEN_SCOPE, ERROR_INVALID_ARGUMENT, ERROR_NOT_FOUND, ERROR_UNAVAILABLE,
};
use super::server::{app_version, variant_name, AgentEndpointState, LOOPBACK, MCP_PATH, PROTOCOL};
use super::test_archive::{self, ALFA, ALFA_ITEMS, BETA, BETA_ITEMS};

struct Harness {
    root: tempfile::TempDir,
    #[allow(dead_code)]
    secrets: Arc<MemorySecrets>,
    access: Arc<AgentAccess>,
    endpoint: Arc<AgentEndpointState>,
    client: reqwest::Client,
    port: u16,
}

impl Drop for Harness {
    fn drop(&mut self) {
        self.endpoint.stop();
    }
}

impl Harness {
    fn cache(&self) -> PathBuf {
        self.root.path().join("cache")
    }

    fn audit_path(&self) -> PathBuf {
        self.cache().join("logs").join(AUDIT_FILE)
    }

    /// Pair a client and return its id and its token, which only the secret
    /// store holds in production.
    fn pair(&self, name: &str) -> (String, String) {
        let client = self.access.create_client(name).unwrap();
        let token = self.secrets.token(&client.id).expect("stored token");
        (client.id, token)
    }

    async fn rpc(&self, token: &str, body: Value) -> Value {
        let response = self
            .client
            .post(format!("http://{LOOPBACK}:{}{MCP_PATH}", self.port))
            .header("accept", "application/json, text/event-stream")
            .header("content-type", "application/json")
            .header("authorization", format!("Bearer {token}"))
            .json(&body)
            .send()
            .await
            .expect("the endpoint answers");
        assert_eq!(
            response.status(),
            reqwest::StatusCode::OK,
            "the guard let the paired client through"
        );
        let body: Value = response.json().await.expect("a JSON-RPC response");
        assert!(
            body.get("error").is_none(),
            "a tool never fails at the protocol level: {body}"
        );
        body
    }

    /// `tools/call` for a paired client, returning the whole JSON-RPC response.
    async fn call(&self, token: &str, tool: &str, arguments: Value) -> Value {
        self.rpc(
            token,
            json!({
                "jsonrpc": "2.0",
                "id": 7,
                "method": "tools/call",
                "params": { "name": tool, "arguments": arguments }
            }),
        )
        .await
    }

    /// `tools/call` that must have answered normally, returning the structured
    /// payload.
    async fn payload(&self, token: &str, tool: &str, arguments: Value) -> Value {
        let body = self.call(token, tool, arguments).await;
        assert_eq!(
            body["result"]["isError"], false,
            "{tool} was expected to succeed: {body}"
        );
        body["result"]["structuredContent"].clone()
    }

    /// `tools/call` that must have been refused, returning the structured error.
    async fn refusal(&self, token: &str, tool: &str, arguments: Value) -> Value {
        let body = self.call(token, tool, arguments).await;
        assert_eq!(
            body["result"]["isError"], true,
            "{tool} was expected to be refused: {body}"
        );
        body["result"]["structuredContent"].clone()
    }

    fn db_path(&self) -> PathBuf {
        self.root.path().join("entropia.sqlite")
    }

    /// Prepare an OCR draft over one collection through the same service the
    /// Procesamiento tab uses, returning its batch id.
    fn prepare(&self, request_id: &str, collection: &str) -> String {
        let conn = crate::processing::commands::open_ready(&self.db_path()).unwrap();
        crate::processing::commands::prepare_batch(
            &conn,
            request_id,
            &[collection.to_string()],
            &[],
            &["ocr".to_string()],
        )
        .unwrap()
        .batch_id
    }

    /// Move a prepared job to `ready`, the state planning leaves it in, and
    /// return its revision.
    fn mark_ready(&self, job_id: &str) -> i64 {
        let conn = crate::processing::commands::open_ready(&self.db_path()).unwrap();
        conn.execute(
            "UPDATE processing_batches SET state = 'ready', planning_done = 1 WHERE id = ?1",
            [job_id],
        )
        .unwrap();
        crate::processing::commands::batch_snapshot(&conn, job_id)
            .unwrap()
            .revision
    }

    /// A job the owner started and the scheduler picked up.
    fn mark_running(&self, job_id: &str) {
        let conn = crate::processing::commands::open_ready(&self.db_path()).unwrap();
        conn.execute(
            "UPDATE processing_batches SET state = 'running', desired_state = 'run', planning_done = 1 WHERE id = ?1",
            [job_id],
        )
        .unwrap();
    }

    fn desired_state(&self, job_id: &str) -> String {
        let conn = crate::processing::commands::open_ready(&self.db_path()).unwrap();
        crate::processing::commands::batch_snapshot(&conn, job_id)
            .unwrap()
            .desired_state
    }

    /// The owner's answer in the app.
    fn owner_decides(&self, approval_id: &str, approve: bool) {
        let conn = crate::processing::commands::open_ready(&self.db_path()).unwrap();
        self.endpoint
            .approvals()
            .decide(&conn, approval_id, approve)
            .unwrap();
    }

    /// Give a paired client the processing grants the owner sets in Asistentes.
    fn grant(&self, client_id: &str, local_write: bool, remote_spend: bool) {
        self.access
            .set_grants(
                client_id,
                Grants {
                    local_write,
                    remote_spend,
                    web: false,
                },
            )
            .unwrap();
    }

    /// Give a paired client the `web` scope the owner ticks as «Navegar la web».
    fn grant_web(&self, client_id: &str) {
        self.access
            .set_grants(
                client_id,
                Grants {
                    web: true,
                    ..Grants::default()
                },
            )
            .unwrap();
    }

    fn grant_remote_spend(&self, client_id: &str) {
        self.grant(client_id, false, true);
    }

    fn grant_local_write(&self, client_id: &str) {
        self.grant(client_id, true, false);
    }

    fn audit_lines(&self) -> Vec<Value> {
        std::fs::read_to_string(self.audit_path())
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).expect("every audit line is JSON"))
            .collect()
    }
}

async fn harness() -> Harness {
    let root = tempfile::tempdir().unwrap();
    let db_path = test_archive::seeded_archive(root.path());
    let secrets = Arc::new(MemorySecrets::default());
    let access = Arc::new(AgentAccess::load(root.path(), secrets.clone()));
    access.set_enabled(true).unwrap();
    let endpoint = Arc::new(AgentEndpointState::new(
        root.path().to_path_buf(),
        db_path,
        root.path().join("cache"),
        None,
        None,
    ));
    endpoint.sync(&access).await.unwrap();
    let port = endpoint.port().expect("the endpoint is running");
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    Harness {
        root,
        secrets,
        access,
        endpoint,
        client,
        port,
    }
}

/// The keys of a JSON object, sorted, so a test can assert an exact field set.
fn keys(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value
        .as_object()
        .unwrap_or_else(|| panic!("expected an object, got {value}"))
        .keys()
        .cloned()
        .collect();
    keys.sort();
    keys
}

fn sorted(names: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = names.iter().map(|name| (*name).to_string()).collect();
    names.sort();
    names
}

fn records(payload: &Value) -> Vec<Value> {
    payload["records"]
        .as_array()
        .unwrap_or_else(|| panic!("expected a records array: {payload}"))
        .clone()
}

fn ids(payload: &Value) -> Vec<String> {
    records(payload)
        .iter()
        .map(|record| {
            record["id"]
                .as_str()
                .expect("every record has an id")
                .to_string()
        })
        .collect()
}

#[tokio::test]
async fn entropia_status_reports_the_archive_counts_and_the_tool_list() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    let status = harness.payload(&token, "entropia_status", json!({})).await;

    assert_eq!(
        keys(&status),
        sorted(&[
            "protocol",
            "appVersion",
            "variant",
            "profile",
            "client",
            "archive",
            "tools"
        ])
    );
    assert_eq!(status["protocol"], PROTOCOL);
    assert_eq!(status["appVersion"], app_version());
    assert_eq!(status["variant"], variant_name());
    assert_eq!(status["client"]["id"], id);
    assert_eq!(status["client"]["name"], "Claude Code");
    assert_eq!(status["client"]["scopes"], json!(["read"]));
    assert_eq!(
        status["archive"],
        json!({ "collections": 2, "items": ALFA_ITEMS + BETA_ITEMS })
    );
    assert_eq!(
        status["tools"],
        json!([
            "approvals_status",
            "collections_create",
            "collections_delete",
            "collections_list",
            "collections_update",
            "documents_delete",
            "documents_get_text",
            "documents_import",
            "documents_index",
            "documents_process",
            "documents_text_update",
            "engines_setup",
            "entropia_status",
            "extraction_schemas_create",
            "import_sources_list",
            "items_get",
            "items_list",
            "items_update",
            "jobs_get",
            "jobs_list",
            "library_status",
            "library_works_get",
            "library_works_list",
            "manual_search",
            "models_setup",
            "navegador_open",
            "processing_control",
            "processing_prepare",
            "processing_set_priority",
            "processing_start",
            "research_cancel",
            "research_export",
            "research_get",
            "research_start",
            "search_items",
            "search_passages"
        ])
    );
}

#[tokio::test]
async fn manual_search_is_published_read_only_and_requires_read_scope() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    let listed = harness
        .rpc(
            &token,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        )
        .await;
    let tools = listed["result"]["tools"].as_array().expect("tools");
    let manual = tools
        .iter()
        .find(|tool| tool["name"] == "manual_search")
        .expect("manual_search is published for external agents");
    assert_eq!(manual["annotations"]["readOnlyHint"], true);
    assert_eq!(manual["annotations"]["openWorldHint"], false);
    assert_eq!(manual["inputSchema"]["required"], json!(["query"]));

    harness.access.set_scopes(&id, Vec::<Scope>::new()).unwrap();
    let denied = harness
        .refusal(&token, "manual_search", json!({ "query": "importar" }))
        .await;
    assert_eq!(denied["error"], ERROR_FORBIDDEN_SCOPE);
    assert!(!denied["message"].as_str().unwrap_or_default().is_empty());
}

#[tokio::test]
async fn manual_search_returns_ranked_excerpts_and_refuses_missing_or_empty_query() {
    let harness = harness().await;
    let (_id, token) = harness.pair("OpenCode");

    let result = harness
        .payload(
            &token,
            "manual_search",
            json!({ "query": "importar archivos pdf" }),
        )
        .await;
    let excerpts = result["excerpts"]
        .as_str()
        .expect("manual excerpts are returned as text");
    let manual_hit = excerpts
        .find("## Capítulo 1. Inicio rápido › 1.1. Importar archivos")
        .expect("the relevant manual section is returned");
    let screen_hit = excerpts
        .find("## Mapa de pantallas")
        .expect("the matching screen-map excerpt is included");
    assert!(
        manual_hit < screen_hit,
        "manual hits rank before screen map: {excerpts}"
    );
    assert!(
        excerpts.contains("Arrastrá los PDF"),
        "excerpt body is returned: {excerpts}"
    );

    for arguments in [json!({}), json!({ "query": "   " })] {
        let refused = harness.refusal(&token, "manual_search", arguments).await;
        assert_eq!(refused["error"], ERROR_INVALID_ARGUMENT);
        assert!(!refused["message"].as_str().unwrap_or_default().is_empty());
    }
}

#[tokio::test]
async fn collections_list_reports_every_field_of_a_record() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Codex");
    let page = harness.payload(&token, "collections_list", json!({})).await;

    assert_eq!(keys(&page), sorted(&["records", "nextCursor"]));
    assert_eq!(page["nextCursor"], Value::Null);
    let records = records(&page);
    assert_eq!(records.len(), 2, "the fixture has two collections");
    assert_eq!(
        records[0],
        json!({
            "id": ALFA,
            "name": "Alfa",
            "description": "Primera colección",
            "itemCount": ALFA_ITEMS,
            "createdAt": 1_000,
            "updatedAt": 2_000,
        })
    );
    assert_eq!(
        keys(&records[0]),
        sorted(&[
            "id",
            "name",
            "description",
            "itemCount",
            "createdAt",
            "updatedAt"
        ])
    );
    assert_eq!(records[1]["id"], BETA);
    assert_eq!(records[1]["description"], Value::Null);
    assert_eq!(records[1]["itemCount"], BETA_ITEMS);
}

#[tokio::test]
async fn items_list_reports_scoped_records_with_their_revision() {
    let harness = harness().await;
    let (_id, token) = harness.pair("OpenCode");

    let every = harness.payload(&token, "items_list", json!({})).await;
    assert_eq!(keys(&every), sorted(&["records", "nextCursor"]));
    assert_eq!(every["nextCursor"], Value::Null);
    assert_eq!(
        ids(&every),
        vec![
            test_archive::item_id(ALFA, 1),
            test_archive::item_id(ALFA, 2),
            test_archive::item_id(ALFA, 3),
            test_archive::item_id(ALFA, 4),
            test_archive::item_id(ALFA, 5),
            test_archive::item_id(BETA, 1),
            test_archive::item_id(BETA, 2),
        ],
        "ordered by title, then id"
    );
    assert_eq!(
        records(&every)[0],
        json!({
            "id": test_archive::item_id(ALFA, 1),
            "title": "Documento 1",
            "collectionId": ALFA,
            "updatedAt": 3_001,
        })
    );
    assert_eq!(
        keys(&records(&every)[0]),
        sorted(&["id", "title", "collectionId", "updatedAt"])
    );

    let scoped = harness
        .payload(&token, "items_list", json!({ "collectionId": BETA }))
        .await;
    assert_eq!(
        ids(&scoped),
        vec![
            test_archive::item_id(BETA, 1),
            test_archive::item_id(BETA, 2)
        ]
    );
    assert!(records(&scoped)
        .iter()
        .all(|record| record["collectionId"] == BETA));
}

#[tokio::test]
async fn pagination_walks_every_record_once_and_ends_with_a_null_cursor() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Pi");

    let mut seen: Vec<String> = Vec::new();
    let mut cursor = Value::Null;
    let mut pages = 0;
    loop {
        pages += 1;
        assert!(pages < 10, "the walk must terminate");
        let arguments = if cursor.is_null() {
            json!({ "limit": 2 })
        } else {
            json!({ "limit": 2, "cursor": cursor })
        };
        let page = harness.payload(&token, "items_list", arguments).await;
        let page_ids = ids(&page);
        assert!(page_ids.len() <= 2, "the page honours the limit");
        seen.extend(page_ids);
        cursor = page["nextCursor"].clone();
        if cursor.is_null() {
            break;
        }
    }
    assert_eq!(pages, 4, "seven items at two per page");
    let mut unique = seen.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), seen.len(), "no record repeats: {seen:?}");
    assert_eq!(seen.len(), ALFA_ITEMS + BETA_ITEMS, "no record is skipped");

    let first = harness
        .payload(&token, "collections_list", json!({ "limit": 1 }))
        .await;
    assert_eq!(ids(&first), vec![ALFA]);
    let cursor = first["nextCursor"].as_str().expect("a next page exists");
    let second = harness
        .payload(
            &token,
            "collections_list",
            json!({ "limit": 1, "cursor": cursor }),
        )
        .await;
    assert_eq!(ids(&second), vec![BETA]);
    assert_eq!(
        second["nextCursor"],
        Value::Null,
        "the last page ends the walk"
    );
}

#[tokio::test]
async fn a_limit_outside_the_documented_range_is_refused_as_invalid_argument() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");

    for arguments in [json!({ "limit": 0 }), json!({ "limit": 201 })] {
        let error = harness
            .refusal(&token, "items_list", arguments.clone())
            .await;
        assert_eq!(
            keys(&error),
            sorted(&["error", "message"]),
            "every refusal is an error and a message: {error}"
        );
        assert_eq!(error["error"], ERROR_INVALID_ARGUMENT, "{arguments}");
        assert!(
            error["message"]
                .as_str()
                .is_some_and(|message| message.contains("entre 1 y 200")),
            "{error}"
        );
    }

    let malformed = harness
        .refusal(&token, "items_list", json!({ "cursor": "no-es-un-cursor" }))
        .await;
    assert_eq!(malformed["error"], ERROR_INVALID_ARGUMENT);

    let at_the_maximum = harness
        .payload(&token, "items_list", json!({ "limit": 200 }))
        .await;
    assert_eq!(at_the_maximum["nextCursor"], Value::Null);
}

#[tokio::test]
async fn an_unknown_input_field_is_refused_as_invalid_argument() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Codex");

    let error = harness
        .refusal(&token, "items_list", json!({ "collectionID": BETA }))
        .await;
    assert_eq!(error["error"], ERROR_INVALID_ARGUMENT);
    assert!(
        error["message"]
            .as_str()
            .is_some_and(|message| message.contains("collectionID")),
        "the message names the field: {error}"
    );
    assert!(
        error.get("records").is_none(),
        "a refused call returns no data: {error}"
    );

    let status = harness
        .refusal(&token, "entropia_status", json!({ "verbose": true }))
        .await;
    assert_eq!(status["error"], ERROR_INVALID_ARGUMENT);
}

#[tokio::test]
async fn a_client_without_read_scope_is_refused_and_gets_no_data() {
    let harness = harness().await;
    let (id, token) = harness.pair("Pi");
    harness.access.set_scopes(&id, Vec::<Scope>::new()).unwrap();

    for (tool, arguments) in [
        ("entropia_status", json!({})),
        ("collections_list", json!({})),
        ("items_list", json!({})),
        (
            "items_get",
            json!({ "itemId": test_archive::item_id(ALFA, 1) }),
        ),
        ("search_items", json!({ "query": "revista" })),
    ] {
        let error = harness.refusal(&token, tool, arguments).await;
        assert_eq!(error["error"], ERROR_FORBIDDEN_SCOPE, "{tool}");
        assert_eq!(keys(&error), sorted(&["error", "message"]));
        assert!(
            error.get("records").is_none() && error.get("archive").is_none(),
            "{tool} leaked data: {error}"
        );
    }
    let lines = harness.audit_lines();
    assert_eq!(lines.len(), 5, "every refusal is audited: {lines:?}");
    assert!(
        lines
            .iter()
            .all(|line| line["status"] == "error" && line["errorCode"] == ERROR_FORBIDDEN_SCOPE),
        "and audited as a refusal, with no object ids: {lines:?}"
    );
}

#[tokio::test]
async fn an_unknown_item_id_is_not_found() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");

    let error = harness
        .refusal(&token, "items_get", json!({ "itemId": "ite_no_existe" }))
        .await;
    assert_eq!(error["error"], ERROR_NOT_FOUND);
    assert!(
        error["message"]
            .as_str()
            .is_some_and(|message| message.contains("ite_no_existe")),
        "{error}"
    );
    assert!(error.get("assets").is_none(), "no record, no data: {error}");
}

#[tokio::test]
async fn items_get_returns_metadata_and_assets_but_never_the_extracted_text() {
    let harness = harness().await;
    let (_id, token) = harness.pair("OpenCode");
    let item = test_archive::item_id(ALFA, 1);

    let detail = harness
        .payload(&token, "items_get", json!({ "itemId": item }))
        .await;
    assert_eq!(
        keys(&detail),
        sorted(&[
            "id",
            "title",
            "collectionId",
            "metadata",
            "createdAt",
            "updatedAt",
            "assets"
        ])
    );
    assert_eq!(detail["id"], item);
    assert_eq!(detail["title"], "Documento 1");
    assert_eq!(detail["collectionId"], ALFA);
    assert_eq!(detail["metadata"], json!({ "fuente": "prueba" }));
    assert_eq!(detail["updatedAt"], 3_001);
    assert_eq!(
        detail["assets"],
        json!([
            {
                "id": "ast_alfa_1",
                "type": "pdf",
                "path": "assets/alfa-1.pdf",
                "sortIndex": 0,
                "size": 1_234,
                "pageNumber": null,
                "createdAt": 1_500,
            },
            {
                "id": "ast_alfa_2",
                "type": "image",
                "path": "assets/alfa-1-cover.jpg",
                "sortIndex": 1,
                "size": 99,
                "pageNumber": null,
                "createdAt": 1_501,
            }
        ])
    );
    let serialized = detail.to_string();
    for forbidden in ["documento de prueba", "textContent", "extractedText"] {
        assert!(
            !serialized.contains(forbidden),
            "items_get must not return the text ({forbidden}): {serialized}"
        );
    }
}

#[tokio::test]
async fn search_items_is_scoped_to_a_collection_and_reports_the_total() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Pi");

    let every = harness
        .payload(&token, "search_items", json!({ "query": "prueba" }))
        .await;
    assert_eq!(keys(&every), sorted(&["records", "matches"]));
    assert_eq!(every["matches"], ALFA_ITEMS + BETA_ITEMS);
    assert_eq!(records(&every).len(), ALFA_ITEMS + BETA_ITEMS);
    assert_eq!(
        keys(&records(&every)[0]),
        sorted(&["id", "title", "collectionId", "updatedAt", "rank"])
    );

    let scoped = harness
        .payload(
            &token,
            "search_items",
            json!({ "query": "prueba", "collectionId": BETA }),
        )
        .await;
    assert_eq!(scoped["matches"], BETA_ITEMS);
    assert!(
        records(&scoped)
            .iter()
            .all(|record| record["collectionId"] == BETA),
        "a scoped search returns only that collection: {scoped}"
    );

    let keyword = harness
        .payload(&token, "search_items", json!({ "query": "revista" }))
        .await;
    assert_eq!(
        ids(&keyword),
        vec![
            test_archive::item_id(BETA, 1),
            test_archive::item_id(BETA, 2)
        ]
    );

    let truncated = harness
        .payload(
            &token,
            "search_items",
            json!({ "query": "prueba", "limit": 3 }),
        )
        .await;
    assert_eq!(records(&truncated).len(), 3);
    assert_eq!(
        truncated["matches"],
        ALFA_ITEMS + BETA_ITEMS,
        "the caller learns how much it did not see"
    );

    let blank = harness
        .refusal(&token, "search_items", json!({ "query": "   " }))
        .await;
    assert_eq!(blank["error"], ERROR_INVALID_ARGUMENT);
}

#[tokio::test]
async fn every_call_appends_one_audit_line_without_the_query_or_the_token() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    let item = test_archive::item_id(ALFA, 1);

    harness
        .payload(
            &token,
            "search_items",
            json!({ "query": "revista secreta" }),
        )
        .await;
    harness
        .payload(&token, "items_get", json!({ "itemId": item }))
        .await;
    harness
        .refusal(&token, "items_list", json!({ "limit": 201 }))
        .await;

    let lines = harness.audit_lines();
    assert_eq!(lines.len(), 3, "one line per call: {lines:?}");

    assert_eq!(
        keys(&lines[0]),
        sorted(&[
            "ts",
            "clientId",
            "clientName",
            "tool",
            "status",
            "objectIds",
            "queryChars"
        ])
    );
    assert_eq!(lines[0]["clientId"], id);
    assert_eq!(lines[0]["clientName"], "Claude Code");
    assert_eq!(lines[0]["tool"], "search_items");
    assert_eq!(lines[0]["status"], "ok");
    assert_eq!(
        lines[0]["objectIds"],
        json!([
            test_archive::item_id(BETA, 1),
            test_archive::item_id(BETA, 2)
        ])
    );
    assert_eq!(lines[0]["queryChars"], "revista secreta".chars().count());
    assert!(lines[0]["ts"].as_i64().is_some_and(|ts| ts > 0));

    assert_eq!(lines[1]["tool"], "items_get");
    assert_eq!(lines[1]["objectIds"], json!([item]));
    assert!(lines[1].get("queryChars").is_none(), "absent, not null");

    assert_eq!(lines[2]["tool"], "items_list");
    assert_eq!(lines[2]["status"], "error");
    assert_eq!(lines[2]["errorCode"], ERROR_INVALID_ARGUMENT);
    assert_eq!(lines[2]["objectIds"], json!([]));

    let raw = std::fs::read_to_string(harness.audit_path()).expect("the audit file exists");
    assert!(
        !raw.contains("revista secreta"),
        "the query never reaches the audit file"
    );
    assert!(!raw.contains(&token), "the token never reaches it either");
}

/// The audit trail is written under the cache the endpoint was built with, next
/// to (not inside) the archive directory.
#[tokio::test]
async fn the_audit_trail_lives_under_the_cache_directory() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Codex");
    harness.payload(&token, "collections_list", json!({})).await;

    let path = harness.audit_path();
    assert!(path.starts_with(harness.cache()));
    assert_eq!(
        path.parent().and_then(Path::file_name),
        Some(std::ffi::OsStr::new("logs"))
    );
}

/// Every tool says it only reads and touches nothing outside this machine.
/// Clients act on this: Codex cancels a non-interactive call to a tool that
/// does not declare itself read-only, because it cannot ask for approval. So
/// every reading tool says it is read-only, and a tool that changes the archive
/// says it does, without claiming to destroy anything.
#[tokio::test]
async fn every_tool_declares_whether_it_changes_the_archive_and_stays_closed_world() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Codex");
    let body = harness
        .rpc(
            &token,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        )
        .await;
    let tools = body["result"]["tools"].as_array().expect("tools").clone();
    assert_eq!(tools.len(), 36);
    let writes = [
        "processing_prepare",
        "processing_set_priority",
        "documents_process",
        "processing_start",
        "processing_control",
        "research_start",
        "research_cancel",
        "collections_create",
        "extraction_schemas_create",
        "collections_delete",
        "collections_update",
        "items_update",
        "documents_text_update",
        "documents_index",
        "documents_delete",
        "documents_import",
        "models_setup",
        "engines_setup",
    ];
    // Deleting is the only thing an assistant may ask for that destroys data.
    let destructive = ["collections_delete", "documents_delete"];
    for tool in tools {
        let name = tool["name"].as_str().unwrap_or_default().to_string();
        let annotations = &tool["annotations"];
        if name == "navegador_open" {
            // It writes nothing, but it acts on the owner's screen and opens
            // the web, so it is neither read-only nor closed-world.
            assert_eq!(annotations["readOnlyHint"], false, "{name}");
            assert_eq!(annotations["destructiveHint"], false, "{name}");
            assert_eq!(annotations["openWorldHint"], true, "{name}");
            continue;
        }
        let writes_archive = writes.contains(&name.as_str());
        assert_eq!(annotations["readOnlyHint"], !writes_archive, "{name}");
        if writes_archive {
            assert_eq!(
                annotations["destructiveHint"],
                destructive.contains(&name.as_str()),
                "{name}"
            );
        }
        assert_eq!(annotations["openWorldHint"], false, "{name}");
    }
}

#[tokio::test]
async fn every_tool_publishes_a_strict_input_schema() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Pi");
    let body = harness
        .rpc(
            &token,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        )
        .await;
    let tools = body["result"]["tools"]
        .as_array()
        .expect("tools/list answers with an array")
        .clone();

    let expected: [(&str, &[&str]); 36] = [
        ("approvals_status", &["approvalId"]),
        ("collections_create", &["description", "name", "requestId"]),
        ("collections_delete", &["collectionId"]),
        ("collections_list", &["cursor", "limit"]),
        (
            "collections_update",
            &["collectionId", "description", "name", "revision"],
        ),
        ("documents_delete", &["itemIds"]),
        (
            "documents_get_text",
            &["assetId", "cursor", "itemId", "maxChars"],
        ),
        ("documents_import", &["collectionId", "files", "folder"]),
        ("documents_index", &["itemId"]),
        ("documents_process", &["itemId", "operation", "requestId"]),
        (
            "documents_text_update",
            &["assetId", "itemId", "text", "textHash"],
        ),
        ("engines_setup", &["action", "apis", "engines"]),
        ("entropia_status", &[]),
        (
            "extraction_schemas_create",
            &["fields", "name", "requestId"],
        ),
        (
            "import_sources_list",
            &["cursor", "folder", "limit", "subfolder"],
        ),
        ("items_get", &["itemId"]),
        ("items_list", &["collectionId", "cursor", "limit"]),
        ("items_update", &["itemId", "metadata", "revision", "title"]),
        (
            "jobs_get",
            &[
                "jobId",
                "taskKind",
                "taskState",
                "tasksCursor",
                "tasksLimit",
            ],
        ),
        ("jobs_list", &["cursor", "limit", "states"]),
        ("library_status", &[]),
        ("library_works_get", &["itemId"]),
        (
            "library_works_list",
            &[
                "limit",
                "offset",
                "query",
                "sort",
                "zoteroLibraryId",
                "zoteroLibraryType",
            ],
        ),
        ("manual_search", &["limit", "query"]),
        ("models_setup", &["action", "components"]),
        ("navegador_open", &["newTab", "query", "url"]),
        (
            "processing_control",
            &["action", "failedOnly", "jobId", "revision", "taskId"],
        ),
        (
            "processing_prepare",
            &["collectionIds", "itemIds", "operations", "requestId"],
        ),
        (
            "processing_set_priority",
            &["jobId", "priority", "revision"],
        ),
        ("processing_start", &["jobId", "revision"]),
        ("research_cancel", &["jobId"]),
        ("research_export", &["format", "jobId"]),
        ("research_get", &["includeReport", "jobId"]),
        (
            "research_start",
            &[
                "alcance",
                "bibliotecas",
                "collectionIds",
                "maxCost",
                "maxLlmCalls",
                "modalidad",
                "modelo",
                "question",
                "title",
            ],
        ),
        ("search_items", &["collectionId", "limit", "query"]),
        (
            "search_passages",
            &[
                "collectionId",
                "includeLibrary",
                "itemId",
                "limit",
                "query",
                "zoteroLibraryId",
                "zoteroLibraryType",
            ],
        ),
    ];
    assert_eq!(tools.len(), expected.len(), "no tool beyond D10's list");
    for (tool, properties) in expected {
        let published = tools
            .iter()
            .find(|candidate| candidate["name"] == tool)
            .unwrap_or_else(|| panic!("{tool} is published"));
        let schema = &published["inputSchema"];
        if tool == "extraction_schemas_create" {
            let description = published["description"].as_str().unwrap();
            assert!(description.contains("preguntá al usuario qué campos extraer"));
            assert!(description.contains("Nunca los inventes"));
            assert_eq!(schema["properties"]["fields"]["minItems"], 1);
        }
        assert_eq!(schema["type"], "object", "{tool}");
        assert_eq!(
            schema["additionalProperties"], false,
            "{tool}: the schema itself refuses unknown fields (S6)"
        );
        let mut names: Vec<&str> = schema
            .get("properties")
            .and_then(Value::as_object)
            .map(|properties| properties.keys().map(String::as_str).collect())
            .unwrap_or_default();
        names.sort_unstable();
        let mut expected_names = properties.to_vec();
        expected_names.sort_unstable();
        assert_eq!(names, expected_names, "{tool}");
    }
}

#[tokio::test]
async fn jobs_list_pages_the_users_batches_with_every_field_once() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    let first = harness.prepare("req-a", ALFA);
    let second = harness.prepare("req-b", BETA);

    let page = harness
        .payload(&token, "jobs_list", json!({ "limit": 1 }))
        .await;
    assert_eq!(keys(&page), sorted(&["records", "nextCursor"]));
    let record = &records(&page)[0];
    assert_eq!(
        keys(record),
        sorted(&[
            "id",
            "state",
            "desiredState",
            "operations",
            "revision",
            "priority",
            "createdAt",
            "updatedAt",
            "activeUnits",
            "failedUnits",
            "succeededUnits",
        ])
    );
    assert_eq!(record["state"], "preparing");
    assert_eq!(record["operations"], json!(["ocr"]));
    let cursor = page["nextCursor"]
        .as_str()
        .expect("one more page")
        .to_string();

    let rest = harness
        .payload(&token, "jobs_list", json!({ "limit": 1, "cursor": cursor }))
        .await;
    assert_eq!(rest["nextCursor"], Value::Null, "two batches, two pages");
    let mut seen = vec![ids(&page)[0].clone(), ids(&rest)[0].clone()];
    seen.sort();
    let mut expected = vec![first, second];
    expected.sort();
    assert_eq!(seen, expected, "each batch exactly once");
}

#[tokio::test]
async fn jobs_get_reports_the_batch_its_scope_and_its_tasks() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    let batch = harness.prepare("req-a", ALFA);

    let detail = harness
        .payload(&token, "jobs_get", json!({ "jobId": batch }))
        .await;
    assert_eq!(keys(&detail), sorted(&["job", "tasks", "nextTasksCursor"]));
    let job = &detail["job"];
    assert_eq!(job["id"], batch);
    assert_eq!(job["state"], "preparing");
    assert_eq!(job["desiredState"], "pause");
    assert_eq!(job["operations"], json!(["ocr"]));
    assert_eq!(job["membersTotal"], 2);
    assert_eq!(job["collections"], json!([{ "id": ALFA, "name": "Alfa" }]));
    assert_eq!(detail["tasks"], json!([]), "no task exists before planning");
    assert_eq!(detail["nextTasksCursor"], Value::Null);

    let last = harness.audit_lines().last().cloned().expect("audited");
    assert_eq!(last["tool"], "jobs_get");
    assert_eq!(last["status"], "ok");
    assert_eq!(last["objectIds"], json!([batch]));
}

#[tokio::test]
async fn jobs_get_names_an_unknown_job_not_found() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    let refusal = harness
        .refusal(&token, "jobs_get", json!({ "jobId": "batch-missing" }))
        .await;
    assert_eq!(refusal["error"], ERROR_NOT_FOUND);
}

#[tokio::test]
async fn jobs_tools_refuse_unknown_states_and_out_of_range_limits() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    let batch = harness.prepare("req-a", ALFA);
    for (tool, arguments) in [
        ("jobs_list", json!({ "states": ["exploded"] })),
        ("jobs_list", json!({ "limit": 0 })),
        ("jobs_list", json!({ "cursor": "not-a-cursor" })),
        ("jobs_get", json!({ "jobId": batch, "tasksLimit": 201 })),
        (
            "jobs_get",
            json!({ "jobId": batch, "taskState": "exploded" }),
        ),
    ] {
        let refusal = harness.refusal(&token, tool, arguments.clone()).await;
        assert_eq!(
            refusal["error"], ERROR_INVALID_ARGUMENT,
            "{tool} {arguments}"
        );
    }
}

#[tokio::test]
async fn jobs_tools_need_the_read_scope() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.access.set_scopes(&id, vec![]).unwrap();
    let refusal = harness.refusal(&token, "jobs_list", json!({})).await;
    assert_eq!(refusal["error"], ERROR_FORBIDDEN_SCOPE);
}

fn prepare_args(request_id: &str) -> Value {
    json!({ "requestId": request_id, "collectionIds": [ALFA], "operations": ["ocr"] })
}

#[tokio::test]
async fn processing_prepare_needs_the_local_write_grant_and_creates_nothing_without_it() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    let refusal = harness
        .refusal(&token, "processing_prepare", prepare_args("r1"))
        .await;
    assert_eq!(refusal["error"], ERROR_FORBIDDEN_SCOPE);
    let jobs = harness.payload(&token, "jobs_list", json!({})).await;
    assert!(records(&jobs).is_empty(), "nothing was prepared");
    let last = harness
        .audit_lines()
        .into_iter()
        .rev()
        .find(|line| line["tool"] == "processing_prepare")
        .expect("audited");
    assert_eq!(last["status"], "error");
    assert_eq!(last["errorCode"], ERROR_FORBIDDEN_SCOPE);
}

#[tokio::test]
async fn processing_prepare_creates_a_paused_draft_and_a_replay_returns_it() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);

    let first = harness
        .payload(&token, "processing_prepare", prepare_args("r1"))
        .await;
    assert_eq!(
        keys(&first),
        sorted(&[
            "jobId",
            "created",
            "files",
            "operations",
            "state",
            "revision",
            "costNote",
            "nextStep",
        ])
    );
    assert_eq!(first["created"], true);
    assert_eq!(first["files"], 2);
    assert_eq!(first["operations"], json!(["ocr"]));
    assert_eq!(first["state"], "preparing");
    let job_id = first["jobId"].as_str().expect("a job id").to_string();

    let replay = harness
        .payload(&token, "processing_prepare", prepare_args("r1"))
        .await;
    assert_eq!(
        replay["jobId"], job_id,
        "a retried request returns the same job"
    );
    assert_eq!(replay["created"], false);
    let jobs = harness.payload(&token, "jobs_list", json!({})).await;
    assert_eq!(ids(&jobs), vec![job_id.clone()], "never a second batch");

    let conn = crate::processing::commands::open_ready(&harness.db_path()).unwrap();
    assert!(
        crate::processing::repository::find_request(&conn, &format!("agent:{id}:r1"))
            .unwrap()
            .is_some(),
        "the request id is stored under the client that sent it"
    );
    let last = harness
        .audit_lines()
        .into_iter()
        .rev()
        .find(|line| line["tool"] == "processing_prepare")
        .expect("audited");
    assert_eq!(last["objectIds"], json!([job_id]));
}

#[tokio::test]
async fn two_assistants_with_the_same_request_id_get_separate_jobs() {
    let harness = harness().await;
    let (first_id, first_token) = harness.pair("Claude Code");
    let (second_id, second_token) = harness.pair("Codex");
    harness.grant(&first_id, true, false);
    harness.grant(&second_id, true, false);
    let first = harness
        .payload(&first_token, "processing_prepare", prepare_args("r1"))
        .await;
    let second = harness
        .payload(&second_token, "processing_prepare", prepare_args("r1"))
        .await;
    assert_ne!(first["jobId"], second["jobId"]);
    assert_eq!(second["created"], true);
}

#[tokio::test]
async fn processing_prepare_takes_items_and_refuses_bad_requests() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    let by_item = harness
        .payload(
            &token,
            "processing_prepare",
            json!({
                "requestId": "r-items",
                "itemIds": [test_archive::item_id(ALFA, 1)],
                "operations": ["ocr"]
            }),
        )
        .await;
    assert_eq!(by_item["files"], 2);

    let long_id = "x".repeat(129);
    for arguments in [
        json!({ "requestId": "r-items", "collectionIds": [BETA], "operations": ["ocr"] }),
        json!({ "requestId": "r2", "collectionIds": [ALFA], "operations": ["shell"] }),
        json!({ "requestId": "r3", "operations": ["ocr"] }),
        json!({ "requestId": "", "collectionIds": [ALFA], "operations": ["ocr"] }),
        json!({ "requestId": long_id, "collectionIds": [ALFA], "operations": ["ocr"] }),
        json!({ "requestId": "r4", "collectionIds": ["col_missing"], "operations": ["ocr"] }),
    ] {
        let refusal = harness
            .refusal(&token, "processing_prepare", arguments.clone())
            .await;
        assert_eq!(refusal["error"], ERROR_INVALID_ARGUMENT, "{arguments}");
    }
    let jobs = harness.payload(&token, "jobs_list", json!({})).await;
    assert_eq!(
        records(&jobs).len(),
        1,
        "no refused request created a batch"
    );
}

/// S9: the two operations the Lotes tab gained after Tripletes reach the tools
/// under the same names, and `processing_prepare` says they cost money and
/// need the owner's approval like entities and triples.
#[tokio::test]
async fn processing_prepare_takes_correction_and_summaries_and_documents_them() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    // The key is what the prepare gate asks for in every variant: it treats
    // correction as remote (`is_always_remote`). `app_settings` lives outside
    // the migrated schema, as the app creates it.
    let conn = crate::db::open::open_archive_connection(&harness.db_path()).unwrap();
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);",
    )
    .unwrap();
    crate::settings::set_setting(&conn, crate::settings::OPENROUTER_API_KEY, "sk-or-test").unwrap();

    let prepared = harness
        .payload(
            &token,
            "processing_prepare",
            json!({
                "requestId": "r-batch-text",
                "collectionIds": [ALFA],
                "operations": ["ocr_correction", "summary"]
            }),
        )
        .await;
    assert_eq!(prepared["created"], true);
    assert_eq!(
        prepared["operations"],
        json!(["ocr_correction", "summary"]),
        "both operations reach the job instead of being dropped"
    );
    assert_eq!(prepared["state"], "preparing");

    let body = harness
        .rpc(
            &token,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        )
        .await;
    let description = body["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .find(|tool| tool["name"] == "processing_prepare")
        .and_then(|tool| tool["description"].as_str())
        .expect("processing_prepare has a description")
        .to_string();
    for operation in ["ocr_correction", "summary"] {
        assert!(
            description.contains(&format!("`{operation}`")),
            "the tool names {operation}: {description}"
        );
    }
    for claim in ["paga", "aprueba"] {
        assert!(
            description.contains(claim),
            "the tool says the work is paid and approved by the person: {description}"
        );
    }
}

/// Lite calls OpenRouter for every text operation; the Procesamiento tab
/// blocks them without the key, and so does the tool (S7).
#[cfg(not(feature = "local-ml"))]
#[tokio::test]
async fn lite_refuses_paid_text_operations_without_the_openrouter_key() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    for operation in ["embeddings", "ner", "triples"] {
        let refusal = harness
            .refusal(
                &token,
                "processing_prepare",
                json!({ "requestId": operation, "collectionIds": [ALFA], "operations": [operation] }),
            )
            .await;
        assert_eq!(refusal["error"], "provider_not_configured", "{operation}");
    }
    let jobs = harness.payload(&token, "jobs_list", json!({})).await;
    assert!(records(&jobs).is_empty());
    harness
        .payload(&token, "processing_prepare", prepare_args("ocr-only"))
        .await;
}

/// S9: correction and summaries are paid remote work too, so Lite refuses them
/// at prepare time exactly as it refuses entities and triples.
#[cfg(not(feature = "local-ml"))]
#[tokio::test]
async fn lite_refuses_correction_and_summaries_without_the_openrouter_key() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    for operation in ["ocr_correction", "summary"] {
        let refusal = harness
            .refusal(
                &token,
                "processing_prepare",
                json!({ "requestId": operation, "collectionIds": [ALFA], "operations": [operation] }),
            )
            .await;
        assert_eq!(refusal["error"], "provider_not_configured", "{operation}");
    }
    let jobs = harness.payload(&token, "jobs_list", json!({})).await;
    assert!(
        records(&jobs).is_empty(),
        "no refused request created a batch"
    );
}

#[tokio::test]
async fn prepare_refuses_correction_without_the_openrouter_key_in_every_variant() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    // Correction has no local path, so Pro must not plan it without the key
    // either (T4 finding 1). Pro coverage of the gate lives in
    // `jobs::tests::correction_needs_the_key_before_planning_in_pro_as_well`,
    // which runs in this Lite test build; the endpoint check runs in both.
    let refusal = harness
        .refusal(
            &token,
            "processing_prepare",
            json!({ "requestId": "r-correction", "collectionIds": [ALFA], "operations": ["ocr_correction"] }),
        )
        .await;
    assert_eq!(refusal["error"], "provider_not_configured");
    let jobs = harness.payload(&token, "jobs_list", json!({})).await;
    assert!(
        records(&jobs).is_empty(),
        "the refused request created no batch"
    );
}

#[tokio::test]
async fn processing_set_priority_updates_a_job_through_jobs_get() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant_local_write(&id);
    let job_id = harness.prepare("priority-success", ALFA);
    let before = harness
        .payload(&token, "jobs_get", json!({ "jobId": job_id }))
        .await;
    let before_revision = before["job"]["revision"].as_i64().unwrap();

    let changed = harness
        .payload(
            &token,
            "processing_set_priority",
            json!({ "jobId": job_id, "priority": "interactive", "revision": before_revision }),
        )
        .await;
    assert_eq!(keys(&changed), sorted(&["job", "tasks", "nextTasksCursor"]));
    assert_eq!(changed["job"]["priority"], 2);
    assert_eq!(changed["job"]["revision"], before_revision + 1);
    assert_eq!(changed["job"]["id"], job_id);

    let observed = harness
        .payload(&token, "jobs_get", json!({ "jobId": job_id }))
        .await;
    assert_eq!(observed["job"]["priority"], 2);
    assert_eq!(observed["job"]["revision"], before_revision + 1);
}

#[tokio::test]
async fn processing_set_priority_refuses_invalid_targets_without_changing_the_job() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant_local_write(&id);
    let job_id = harness.prepare("priority-invalid", ALFA);
    let before = harness
        .payload(&token, "jobs_get", json!({ "jobId": job_id }))
        .await["job"]
        .clone();
    let revision = before["revision"].as_i64().unwrap();

    let unknown = harness
        .refusal(
            &token,
            "processing_set_priority",
            json!({ "jobId": "batch-missing", "priority": "high" }),
        )
        .await;
    assert_eq!(unknown["error"], ERROR_NOT_FOUND);

    let stale = harness
        .refusal(
            &token,
            "processing_set_priority",
            json!({ "jobId": job_id, "priority": "high", "revision": revision + 1 }),
        )
        .await;
    assert_eq!(stale["error"], "revision_conflict");
    let unchanged = harness
        .payload(&token, "jobs_get", json!({ "jobId": job_id }))
        .await;
    assert_eq!(unchanged["job"]["priority"], before["priority"]);
    assert_eq!(unchanged["job"]["revision"], before["revision"]);

    let conn = crate::processing::commands::open_ready(&harness.db_path()).unwrap();
    conn.execute(
        "UPDATE processing_batches SET state = 'completed' WHERE id = ?1",
        [&job_id],
    )
    .unwrap();
    let terminal_before = harness
        .payload(&token, "jobs_get", json!({ "jobId": job_id }))
        .await["job"]
        .clone();
    let terminal = harness
        .refusal(
            &token,
            "processing_set_priority",
            json!({ "jobId": job_id, "priority": "background" }),
        )
        .await;
    assert_eq!(terminal["error"], "invalid_state");
    let terminal_after = harness
        .payload(&token, "jobs_get", json!({ "jobId": job_id }))
        .await["job"]
        .clone();
    assert_eq!(terminal_after["priority"], terminal_before["priority"]);
    assert_eq!(terminal_after["revision"], terminal_before["revision"]);

    for priority in [json!("urgent"), json!(3)] {
        let refusal = harness
            .refusal(
                &token,
                "processing_set_priority",
                json!({ "jobId": job_id, "priority": priority }),
            )
            .await;
        assert_eq!(refusal["error"], ERROR_INVALID_ARGUMENT);
    }
    let after_bad_values = harness
        .payload(&token, "jobs_get", json!({ "jobId": job_id }))
        .await;
    assert_eq!(
        after_bad_values["job"]["priority"],
        terminal_before["priority"]
    );
    assert_eq!(
        after_bad_values["job"]["revision"],
        terminal_before["revision"]
    );
}

#[tokio::test]
async fn processing_set_priority_needs_local_write_and_changes_nothing_without_it() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    let job_id = harness.prepare("priority-scope", ALFA);
    let before = harness
        .payload(&token, "jobs_get", json!({ "jobId": job_id }))
        .await["job"]
        .clone();

    let refusal = harness
        .refusal(
            &token,
            "processing_set_priority",
            json!({ "jobId": job_id, "priority": "interactive", "revision": before["revision"] }),
        )
        .await;
    assert_eq!(refusal["error"], ERROR_FORBIDDEN_SCOPE);
    let after = harness
        .payload(&token, "jobs_get", json!({ "jobId": job_id }))
        .await;
    assert_eq!(after["job"]["priority"], before["priority"]);
    assert_eq!(after["job"]["revision"], before["revision"]);
}

fn document_process_args(request_id: &str, item_id: &str, operation: &str) -> Value {
    json!({ "requestId": request_id, "itemId": item_id, "operation": operation })
}

#[tokio::test]
async fn documents_process_creates_one_paused_document_job_and_reuses_its_approval() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, true);
    let item_id = test_archive::item_id(ALFA, 1);
    let args = document_process_args("doc-ocr", &item_id, "ocr");

    let asked = harness
        .payload(&token, "documents_process", args.clone())
        .await;
    assert_eq!(asked["status"], "pending");
    assert_eq!(asked["action"], json!({ "kind": "start" }));
    let job_id = asked["jobId"].as_str().expect("job id").to_string();
    assert_eq!(asked["files"], 2);
    assert_eq!(
        harness.desired_state(&job_id),
        "pause",
        "nothing starts before approval"
    );
    assert_eq!(harness.endpoint.approvals().pending().len(), 1);

    let job = harness
        .payload(&token, "jobs_get", json!({ "jobId": job_id }))
        .await;
    assert_eq!(job["job"]["state"], "ready");
    assert_eq!(job["job"]["desiredState"], "pause");
    assert_eq!(job["job"]["planningDone"], true);
    assert_eq!(job["job"]["priority"], 2);
    assert_eq!(job["job"]["operations"], json!(["ocr"]));
    assert_eq!(job["job"]["membersTotal"], 2);
    assert_eq!(
        job["job"]["collections"],
        json!([{ "id": ALFA, "name": "Alfa" }])
    );
    assert!(job["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .all(|task| task["state"] != "running"));
    let jobs = harness.payload(&token, "jobs_list", json!({})).await;
    assert_eq!(ids(&jobs), vec![job_id.clone()], "one item, one job");

    let replay = harness.payload(&token, "documents_process", args).await;
    assert_eq!(replay["id"], asked["id"], "same requestId reuses approval");
    assert_eq!(replay["jobId"], job_id);
    assert_eq!(harness.endpoint.approvals().pending().len(), 1);
}

#[tokio::test]
async fn documents_process_rejects_missing_items_and_operations_without_creating_jobs() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, true);

    let missing = harness
        .refusal(
            &token,
            "documents_process",
            document_process_args("missing-item", "ite_missing", "ocr"),
        )
        .await;
    assert_eq!(missing["error"], ERROR_NOT_FOUND);
    let unknown_operation = harness
        .refusal(
            &token,
            "documents_process",
            document_process_args("unknown-op", &test_archive::item_id(ALFA, 1), "shell"),
        )
        .await;
    assert_eq!(unknown_operation["error"], ERROR_INVALID_ARGUMENT);
    let jobs = harness.payload(&token, "jobs_list", json!({})).await;
    assert!(records(&jobs).is_empty());
    assert!(harness.endpoint.approvals().pending().is_empty());
}

#[tokio::test]
async fn documents_process_checks_both_scopes_before_creating_a_batch() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    let item_id = test_archive::item_id(ALFA, 1);

    let local_refusal = harness
        .refusal(
            &token,
            "documents_process",
            document_process_args("no-local", &item_id, "ocr"),
        )
        .await;
    assert_eq!(local_refusal["error"], ERROR_FORBIDDEN_SCOPE);

    harness.grant_local_write(&id);
    let spend_refusal = harness
        .refusal(
            &token,
            "documents_process",
            document_process_args("no-spend", &item_id, "ocr_correction"),
        )
        .await;
    assert_eq!(spend_refusal["error"], ERROR_FORBIDDEN_SCOPE);
    let jobs = harness.payload(&token, "jobs_list", json!({})).await;
    assert!(records(&jobs).is_empty());
    assert!(harness.endpoint.approvals().pending().is_empty());
}

#[cfg(not(feature = "local-ml"))]
#[tokio::test]
async fn documents_process_keeps_lite_provider_preflight_before_creating_a_batch() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, true);
    let refusal = harness
        .refusal(
            &token,
            "documents_process",
            document_process_args("no-key", &test_archive::item_id(ALFA, 1), "summary"),
        )
        .await;
    assert_eq!(refusal["error"], "provider_not_configured");
    let jobs = harness.payload(&token, "jobs_list", json!({})).await;
    assert!(records(&jobs).is_empty());
    assert!(harness.endpoint.approvals().pending().is_empty());
}

#[tokio::test]
async fn processing_start_needs_the_spend_grant_and_asks_nothing_without_it() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    let job = harness.prepare("req-a", ALFA);
    let revision = harness.mark_ready(&job);
    let refusal = harness
        .refusal(
            &token,
            "processing_start",
            json!({ "jobId": job, "revision": revision }),
        )
        .await;
    assert_eq!(refusal["error"], ERROR_FORBIDDEN_SCOPE);
    assert!(harness.endpoint.approvals().pending().is_empty());
    assert_eq!(harness.desired_state(&job), "pause");
}

#[tokio::test]
async fn processing_start_asks_the_owner_once_and_runs_only_after_approval() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, true);
    let job = harness.prepare("req-a", ALFA);
    let revision = harness.mark_ready(&job);
    let arguments = json!({ "jobId": job, "revision": revision });

    let asked = harness
        .payload(&token, "processing_start", arguments.clone())
        .await;
    assert_eq!(asked["status"], "pending");
    assert_eq!(asked["jobId"], job);
    assert_eq!(asked["revision"], revision);
    assert_eq!(asked["action"], json!({ "kind": "start" }));
    assert_eq!(asked["clientName"], "Claude Code");
    assert_eq!(asked["files"], 2);
    assert_eq!(harness.desired_state(&job), "pause", "nothing runs yet");
    let approval_id = asked["id"].as_str().expect("an approval id").to_string();

    let again = harness.payload(&token, "processing_start", arguments).await;
    assert_eq!(again["id"], approval_id, "one request, one dialog");
    assert_eq!(harness.endpoint.approvals().pending().len(), 1);

    let status = harness
        .payload(
            &token,
            "approvals_status",
            json!({ "approvalId": approval_id }),
        )
        .await;
    assert_eq!(status["status"], "pending");

    harness.owner_decides(&approval_id, true);
    let status = harness
        .payload(
            &token,
            "approvals_status",
            json!({ "approvalId": approval_id }),
        )
        .await;
    assert_eq!(status["status"], "approved");
    assert_eq!(harness.desired_state(&job), "run");
}

#[tokio::test]
async fn processing_start_refuses_a_stale_revision_an_unready_job_and_an_unknown_one() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, true);
    let drafting = harness.prepare("req-a", ALFA);
    let ready = harness.prepare("req-b", ALFA);
    let revision = harness.mark_ready(&ready);
    let draft_revision = {
        let detail = harness
            .payload(&token, "jobs_get", json!({ "jobId": drafting }))
            .await;
        detail["job"]["revision"].as_i64().unwrap()
    };
    for (arguments, code) in [
        (
            json!({ "jobId": ready, "revision": revision + 5 }),
            "revision_conflict",
        ),
        (
            json!({ "jobId": drafting, "revision": draft_revision }),
            "invalid_state",
        ),
        (
            json!({ "jobId": "batch-missing", "revision": 0 }),
            ERROR_NOT_FOUND,
        ),
    ] {
        let refusal = harness
            .refusal(&token, "processing_start", arguments.clone())
            .await;
        assert_eq!(refusal["error"], code, "{arguments}");
    }
    assert!(harness.endpoint.approvals().pending().is_empty());
}

#[tokio::test]
async fn approvals_status_never_shows_another_assistants_request() {
    let harness = harness().await;
    let (first_id, first_token) = harness.pair("Claude Code");
    let (_second_id, second_token) = harness.pair("Codex");
    harness.grant(&first_id, true, true);
    let job = harness.prepare("req-a", ALFA);
    let revision = harness.mark_ready(&job);
    let asked = harness
        .payload(
            &first_token,
            "processing_start",
            json!({ "jobId": job, "revision": revision }),
        )
        .await;
    let refusal = harness
        .refusal(
            &second_token,
            "approvals_status",
            json!({ "approvalId": asked["id"] }),
        )
        .await;
    assert_eq!(refusal["error"], ERROR_NOT_FOUND);
}

#[tokio::test]
async fn pause_and_cancel_need_the_local_grant_and_apply_at_once() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    let job = harness.prepare("req-a", ALFA);
    let refusal = harness
        .refusal(
            &token,
            "processing_control",
            json!({ "jobId": job, "action": "cancel" }),
        )
        .await;
    assert_eq!(refusal["error"], ERROR_FORBIDDEN_SCOPE);
    assert_eq!(harness.desired_state(&job), "pause");

    harness.grant(&id, true, false);
    let cancelled = harness
        .payload(
            &token,
            "processing_control",
            json!({ "jobId": job, "action": "cancel" }),
        )
        .await;
    assert_eq!(cancelled["outcome"], "done");
    assert_eq!(cancelled["job"]["desiredState"], "cancel");
    assert_eq!(cancelled["approval"], Value::Null);
    assert_eq!(harness.desired_state(&job), "cancel");
    assert!(
        harness.endpoint.approvals().pending().is_empty(),
        "no dialog"
    );
}

#[tokio::test]
async fn resume_and_retry_need_the_spend_grant_and_wait_for_the_owner() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    let job = harness.prepare("req-a", ALFA);
    harness.mark_running(&job);
    let paused = harness
        .payload(
            &token,
            "processing_control",
            json!({ "jobId": job, "action": "pause" }),
        )
        .await;
    let revision = paused["job"]["revision"].as_i64().unwrap();
    let resume = json!({ "jobId": job, "action": "resume", "revision": revision });
    let refusal = harness
        .refusal(&token, "processing_control", resume.clone())
        .await;
    assert_eq!(refusal["error"], ERROR_FORBIDDEN_SCOPE, "resuming spends");

    harness.grant(&id, true, true);
    let asked = harness.payload(&token, "processing_control", resume).await;
    assert_eq!(asked["outcome"], "approval_pending");
    assert_eq!(asked["approval"]["action"], json!({ "kind": "resume" }));
    assert_eq!(harness.desired_state(&job), "pause", "nothing resumed yet");

    let retry = harness
        .payload(
            &token,
            "processing_control",
            json!({ "jobId": job, "action": "retry", "revision": revision, "failedOnly": true }),
        )
        .await;
    assert_eq!(retry["outcome"], "approval_pending");
    assert_eq!(
        retry["approval"]["action"],
        json!({ "kind": "retry", "task_id": null, "failed_only": true })
    );
    assert_eq!(harness.endpoint.approvals().pending().len(), 2);
}

#[tokio::test]
async fn resume_is_refused_on_a_job_that_never_started() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, true);
    let draft = harness.prepare("req-a", ALFA);
    let ready = harness.prepare("req-b", ALFA);
    let ready_revision = harness.mark_ready(&ready);
    let draft_revision = harness
        .payload(&token, "jobs_get", json!({ "jobId": draft }))
        .await["job"]["revision"]
        .as_i64()
        .unwrap();
    for (job, revision) in [(draft, draft_revision), (ready, ready_revision)] {
        let refusal = harness
            .refusal(
                &token,
                "processing_control",
                json!({ "jobId": job, "action": "resume", "revision": revision }),
            )
            .await;
        assert_eq!(refusal["error"], "invalid_state", "{job}");
        assert!(
            refusal["message"]
                .as_str()
                .unwrap()
                .contains("processing_start"),
            "the refusal names the right tool: {refusal}"
        );
    }
    assert!(harness.endpoint.approvals().pending().is_empty());
}

#[tokio::test]
async fn processing_prepare_refuses_an_unknown_operation_instead_of_dropping_it() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    let refusal = harness
        .refusal(
            &token,
            "processing_prepare",
            json!({ "requestId": "r1", "collectionIds": [ALFA], "operations": ["ocr", "shell"] }),
        )
        .await;
    assert_eq!(refusal["error"], ERROR_INVALID_ARGUMENT);
    assert!(refusal["message"].as_str().unwrap().contains("shell"));
    let jobs = harness.payload(&token, "jobs_list", json!({})).await;
    assert!(records(&jobs).is_empty());
}

#[tokio::test]
async fn processing_control_refuses_unknown_actions_and_unfenced_spending() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, true);
    let job = harness.prepare("req-a", ALFA);
    for arguments in [
        json!({ "jobId": job, "action": "explode" }),
        json!({ "jobId": job, "action": "resume" }),
        json!({ "jobId": job, "action": "retry", "revision": 1 }),
    ] {
        let refusal = harness
            .refusal(&token, "processing_control", arguments.clone())
            .await;
        assert_eq!(refusal["error"], ERROR_INVALID_ARGUMENT, "{arguments}");
    }
    assert!(harness.endpoint.approvals().pending().is_empty());
}

/// Page texts for the first Alfa item: the PDF page has OCR text with
/// characters outside ASCII, the cover image only a transcription (the
/// extraction row is empty), so both sources and the fallback are covered.
const PAGE_ONE: &str = "Página uno: café, ñandú y acción.\nSegunda línea del documento.";
const COVER: &str = "Lectura en voz alta de la tapa.";

fn sha256_hex(text: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(text.as_bytes()))
}

impl Harness {
    fn seed_page_texts(&self) {
        let conn = crate::db::open::open_archive_connection(&self.db_path()).unwrap();
        conn.execute(
            "INSERT INTO extractions (id, asset_id, text_content, method, confidence, created_at)
             VALUES ('ext_1', 'ast_alfa_1', ?1, 'ocr', 0.9, 5000)",
            [PAGE_ONE],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO extractions (id, asset_id, text_content, method, confidence, created_at)
             VALUES ('ext_2', 'ast_alfa_2', '', 'native', NULL, 5001)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO transcriptions (id, asset_id, text_content, language, duration_ms, model, segments, confidence, created_at)
             VALUES ('trn_1', 'ast_alfa_2', ?1, 'es', 4200, 'test', ?2, NULL, 5002)",
            rusqlite::params![
                COVER,
                r#"[{"start_ms":0,"end_ms":4200,"text":"Lectura en voz alta de la tapa."}]"#
            ],
        )
        .unwrap();
    }
}

#[tokio::test]
async fn documents_get_text_returns_every_page_with_its_source_and_hash() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    harness.seed_page_texts();
    let item = test_archive::item_id(ALFA, 1);
    let text = harness
        .payload(&token, "documents_get_text", json!({ "itemId": item }))
        .await;

    assert_eq!(keys(&text), sorted(&["item", "pages", "nextCursor"]));
    assert_eq!(text["item"], json!({ "id": item, "title": "Documento 1" }));
    assert_eq!(
        text["nextCursor"],
        Value::Null,
        "everything fit in one call"
    );
    let pages = text["pages"].as_array().expect("pages").clone();
    assert_eq!(pages.len(), 2);

    let first = &pages[0];
    assert_eq!(
        keys(first),
        sorted(&[
            "assetId",
            "type",
            "pageNumber",
            "source",
            "method",
            "textHash",
            "totalChars",
            "startChar",
            "endChar",
            "text",
            "segments",
        ])
    );
    assert_eq!(first["assetId"], "ast_alfa_1");
    assert_eq!(first["source"], "extraction");
    assert_eq!(first["method"], "ocr");
    assert_eq!(first["text"], PAGE_ONE);
    assert_eq!(first["textHash"], sha256_hex(PAGE_ONE));
    assert_eq!(first["totalChars"], PAGE_ONE.chars().count());
    assert_eq!(first["startChar"], 0);
    assert_eq!(first["endChar"], PAGE_ONE.chars().count());
    assert_eq!(first["segments"], Value::Null);

    let cover = &pages[1];
    assert_eq!(cover["assetId"], "ast_alfa_2");
    assert_eq!(
        cover["source"], "transcription",
        "an empty extraction falls back"
    );
    assert_eq!(cover["text"], COVER);
    assert_eq!(cover["textHash"], sha256_hex(COVER));
    assert_eq!(
        cover["segments"],
        json!([{ "startMs": 0, "endMs": 4200, "text": COVER }])
    );

    let last = harness.audit_lines().last().cloned().expect("audited");
    assert_eq!(last["tool"], "documents_get_text");
    assert_eq!(last["objectIds"], json!([item]));
}

#[tokio::test]
async fn documents_get_text_pages_by_characters_and_never_splits_a_character() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    harness.seed_page_texts();
    let item = test_archive::item_id(ALFA, 1);
    let mut cursor: Option<String> = None;
    let mut collected: std::collections::BTreeMap<String, String> = Default::default();
    let mut calls = 0;
    loop {
        let mut arguments = json!({ "itemId": item, "maxChars": 7 });
        if let Some(cursor) = &cursor {
            arguments["cursor"] = json!(cursor);
        }
        let page = harness
            .payload(&token, "documents_get_text", arguments)
            .await;
        for window in page["pages"].as_array().unwrap() {
            let text = window["text"].as_str().unwrap();
            assert!(text.chars().count() <= 7, "a window respects maxChars");
            let asset = window["assetId"].as_str().unwrap().to_string();
            let entry = collected.entry(asset).or_default();
            assert_eq!(
                window["startChar"].as_u64().unwrap() as usize,
                entry.chars().count(),
                "windows are contiguous"
            );
            entry.push_str(text);
        }
        calls += 1;
        match page["nextCursor"].as_str() {
            Some(next) => cursor = Some(next.to_string()),
            None => break,
        }
        assert!(calls < 100, "the cursor always advances");
    }
    assert_eq!(collected["ast_alfa_1"], PAGE_ONE);
    assert_eq!(collected["ast_alfa_2"], COVER);
}

#[tokio::test]
async fn documents_get_text_reads_one_asset_and_refuses_bad_requests() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.seed_page_texts();
    let item = test_archive::item_id(ALFA, 1);
    let one = harness
        .payload(
            &token,
            "documents_get_text",
            json!({ "itemId": item, "assetId": "ast_alfa_2" }),
        )
        .await;
    let pages = one["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0]["assetId"], "ast_alfa_2");

    let empty = harness
        .payload(
            &token,
            "documents_get_text",
            json!({ "itemId": test_archive::item_id(ALFA, 2) }),
        )
        .await;
    assert_eq!(
        empty["pages"],
        json!([]),
        "an item without files has no pages"
    );

    for (arguments, code) in [
        (json!({ "itemId": "ite_missing" }), ERROR_NOT_FOUND),
        (
            json!({ "itemId": test_archive::item_id(BETA, 1), "assetId": "ast_alfa_1" }),
            ERROR_NOT_FOUND,
        ),
        (
            json!({ "itemId": item, "maxChars": 0 }),
            ERROR_INVALID_ARGUMENT,
        ),
        (
            json!({ "itemId": item, "maxChars": 20001 }),
            ERROR_INVALID_ARGUMENT,
        ),
        (
            json!({ "itemId": item, "cursor": "nope" }),
            ERROR_INVALID_ARGUMENT,
        ),
    ] {
        let refusal = harness
            .refusal(&token, "documents_get_text", arguments.clone())
            .await;
        assert_eq!(refusal["error"], code, "{arguments}");
    }

    harness.access.set_scopes(&id, vec![]).unwrap();
    let refusal = harness
        .refusal(&token, "documents_get_text", json!({ "itemId": item }))
        .await;
    assert_eq!(refusal["error"], ERROR_FORBIDDEN_SCOPE);
}

impl Harness {
    /// Two passages of the first Alfa item: one cut from the current page
    /// text, one left over from a transcription that has since been replaced.
    fn seed_passages(&self) {
        self.seed_page_texts();
        let conn = crate::db::open::open_archive_connection(&self.db_path()).unwrap();
        let current: String = PAGE_ONE.chars().take(33).collect();
        for (id, asset, kind, source, ordinal, text, start, end, hash) in [
            (
                "chk_1",
                "ast_alfa_1",
                "extraction",
                "ext_1",
                0_i64,
                current.clone(),
                0_i64,
                33_i64,
                sha256_hex(PAGE_ONE),
            ),
            (
                "chk_2",
                "ast_alfa_2",
                "transcription",
                "trn_old",
                0,
                "Tapa antigua: acción descartada.".to_string(),
                0,
                32,
                sha256_hex("texto que ya no existe"),
            ),
        ] {
            conn.execute(
                "INSERT INTO rag_chunks (id, asset_id, item_id, source_kind, source_id, chunk_ordinal, text_content, start_char, end_char, source_text_hash, chunking_contract, embedding, embedding_model, embedding_contract, dimensions)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'chunks-v1', x'00000000', 'test', 'test', 1)",
                rusqlite::params![
                    id,
                    asset,
                    test_archive::item_id(ALFA, 1),
                    kind,
                    source,
                    ordinal,
                    text,
                    start,
                    end,
                    hash
                ],
            )
            .unwrap();
        }
    }
}

#[tokio::test]
async fn search_passages_returns_citable_passages_and_flags_stale_ones() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    harness.seed_passages();
    let found = harness
        .payload(&token, "search_passages", json!({ "query": "acción" }))
        .await;
    assert_eq!(keys(&found), sorted(&["records", "matches", "coverage"]));
    assert_eq!(found["matches"], 2);
    assert_eq!(
        found["coverage"],
        json!({ "itemsInScope": ALFA_ITEMS + BETA_ITEMS, "itemsWithPassages": 1 })
    );
    let records = records(&found);
    let current = records
        .iter()
        .find(|record| record["assetId"] == "ast_alfa_1")
        .expect("the current passage");
    assert_eq!(
        keys(current),
        sorted(&[
            "itemId",
            "title",
            "collectionId",
            "assetId",
            "pageNumber",
            "source",
            "startChar",
            "endChar",
            "textHash",
            "current",
            "text",
            "rank",
        ])
    );
    assert_eq!(current["itemId"], test_archive::item_id(ALFA, 1));
    assert_eq!(current["title"], "Documento 1");
    assert_eq!(current["collectionId"], ALFA);
    assert_eq!(current["source"], "extraction");
    assert_eq!(current["startChar"], 0);
    assert_eq!(current["endChar"], 33);
    assert_eq!(current["textHash"], sha256_hex(PAGE_ONE));
    assert_eq!(
        current["current"], true,
        "the page text it indexes is the current one"
    );
    let text: String = PAGE_ONE.chars().take(33).collect();
    assert_eq!(current["text"], text);

    // The same window read through documents_get_text is the same text.
    let page = harness
        .payload(
            &token,
            "documents_get_text",
            json!({ "itemId": test_archive::item_id(ALFA, 1), "assetId": "ast_alfa_1", "maxChars": 33 }),
        )
        .await;
    assert_eq!(page["pages"][0]["text"], current["text"]);
    assert_eq!(page["pages"][0]["textHash"], current["textHash"]);

    let stale = records
        .iter()
        .find(|record| record["assetId"] == "ast_alfa_2")
        .expect("the stale passage");
    assert_eq!(stale["current"], false, "its page text has changed since");
}

#[tokio::test]
async fn search_passages_is_scoped_and_refuses_bad_requests() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.seed_passages();
    let in_beta = harness
        .payload(
            &token,
            "search_passages",
            json!({ "query": "acción", "collectionId": BETA }),
        )
        .await;
    assert_eq!(in_beta["matches"], 0);
    assert_eq!(
        in_beta["coverage"],
        json!({ "itemsInScope": BETA_ITEMS, "itemsWithPassages": 0 })
    );
    let in_item = harness
        .payload(
            &token,
            "search_passages",
            json!({ "query": "acción", "itemId": test_archive::item_id(ALFA, 1), "limit": 1 }),
        )
        .await;
    assert_eq!(records(&in_item).len(), 1, "limit applies");
    assert_eq!(in_item["matches"], 2, "matches counts before the limit");
    assert_eq!(
        in_item["coverage"],
        json!({ "itemsInScope": 1, "itemsWithPassages": 1 })
    );

    for arguments in [
        json!({ "query": "   " }),
        json!({ "query": "acción", "limit": 0 }),
        json!({ "query": "acción", "limit": 201 }),
    ] {
        let refusal = harness
            .refusal(&token, "search_passages", arguments.clone())
            .await;
        assert_eq!(refusal["error"], ERROR_INVALID_ARGUMENT, "{arguments}");
    }
    let last = harness
        .audit_lines()
        .into_iter()
        .rev()
        .find(|line| line["tool"] == "search_passages" && line["status"] == "ok")
        .expect("audited");
    assert!(
        last.get("queryChars").is_some(),
        "only the query length is audited"
    );

    harness.access.set_scopes(&id, vec![]).unwrap();
    let refusal = harness
        .refusal(&token, "search_passages", json!({ "query": "acción" }))
        .await;
    assert_eq!(refusal["error"], ERROR_FORBIDDEN_SCOPE);
}

#[tokio::test]
async fn library_status_reports_synced_work_and_passage_counts() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    let mut conn = crate::db::open::open_archive_connection(&harness.db_path()).unwrap();
    let works = test_archive::seed_bibliographic_works(&mut conn);
    test_archive::seed_bibliographic_chunk(&conn, &works[0]);

    let status = harness.payload(&token, "library_status", json!({})).await;
    assert_eq!(keys(&status), sorted(&["libraries", "vectorReady"]));
    assert_eq!(status["vectorReady"], false);
    assert_eq!(
        status["libraries"],
        json!([{
            "libraryType": "user",
            "libraryId": "0",
            "name": "Mi biblioteca",
            "works": 3,
            "passages": 1,
        }])
    );
}

#[tokio::test]
async fn library_works_list_pages_sorts_filters_and_rejects_invalid_sort() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    let mut conn = crate::db::open::open_archive_connection(&harness.db_path()).unwrap();
    test_archive::seed_bibliographic_works(&mut conn);

    let first = harness
        .payload(&token, "library_works_list", json!({ "limit": 2 }))
        .await;
    assert_eq!(first["total"], 3);
    assert_eq!(
        first["works"]
            .as_array()
            .unwrap()
            .iter()
            .map(|work| work["title"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Alpha", "Beta"]
    );
    let next = harness
        .payload(
            &token,
            "library_works_list",
            json!({ "offset": 2, "limit": 2, "zoteroLibraryType": "user", "zoteroLibraryId": "0" }),
        )
        .await;
    assert_eq!(next["total"], 3);
    assert_eq!(next["works"][0]["title"], "Gamma");

    let recent = harness
        .payload(&token, "library_works_list", json!({ "sort": "recent" }))
        .await;
    assert_eq!(
        recent["works"]
            .as_array()
            .unwrap()
            .iter()
            .map(|work| work["title"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Alpha", "Gamma", "Beta"]
    );
    let filtered = harness
        .payload(&token, "library_works_list", json!({ "query": "amm" }))
        .await;
    assert_eq!(filtered["total"], 1);
    assert_eq!(filtered["works"][0]["title"], "Gamma");

    for arguments in [
        json!({ "sort": "oldest" }),
        json!({ "limit": 0 }),
        json!({ "limit": 201 }),
        json!({ "zoteroLibraryType": "user" }),
    ] {
        let refusal = harness
            .refusal(&token, "library_works_list", arguments.clone())
            .await;
        assert_eq!(refusal["error"], ERROR_INVALID_ARGUMENT, "{arguments}");
    }
}

#[tokio::test]
async fn library_works_get_is_read_only_and_never_returns_paths_or_annotations() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    let mut conn = crate::db::open::open_archive_connection(&harness.db_path()).unwrap();
    let works = test_archive::seed_bibliographic_works(&mut conn);
    test_archive::seed_bibliographic_attachment(&mut conn, &works[0]);
    let before = crate::settings::get_setting(&conn, crate::settings::RECENTLY_OPENED_SETTING_KEY);
    drop(conn);

    let detail = harness
        .payload(&token, "library_works_get", json!({ "itemId": works[0] }))
        .await;
    assert_eq!(detail["title"], "Alpha");
    assert_eq!(detail["item"]["attachments"][0]["filename"], "lectura.pdf");
    fn contains_key(value: &Value, key: &str) -> bool {
        match value {
            Value::Object(object) => {
                object.contains_key(key) || object.values().any(|value| contains_key(value, key))
            }
            Value::Array(values) => values.iter().any(|value| contains_key(value, key)),
            _ => false,
        }
    }
    assert!(!contains_key(&detail, "path"));
    assert!(!contains_key(&detail, "nativePath"));
    assert!(!contains_key(&detail, "annotations"));

    let missing = harness
        .refusal(
            &token,
            "library_works_get",
            json!({ "itemId": "not-a-work" }),
        )
        .await;
    assert_eq!(missing["error"], ERROR_NOT_FOUND);
    let conn = crate::db::open::open_archive_connection(&harness.db_path()).unwrap();
    assert_eq!(
        crate::settings::get_setting(&conn, crate::settings::RECENTLY_OPENED_SETTING_KEY),
        before,
        "a metadata read never records an open"
    );
}

#[tokio::test]
async fn search_passages_can_include_library_and_rejects_half_a_library_scope() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    let found = harness
        .payload(
            &token,
            "search_passages",
            json!({ "query": "acción", "includeLibrary": true }),
        )
        .await;
    assert_eq!(found["library"]["passages"], json!([]));
    assert_eq!(found["library"]["notice"], "no_library_synced");

    let refusal = harness
        .refusal(
            &token,
            "search_passages",
            json!({
                "query": "acción",
                "includeLibrary": true,
                "zoteroLibraryType": "user",
            }),
        )
        .await;
    assert_eq!(refusal["error"], ERROR_INVALID_ARGUMENT);
}

#[tokio::test]
async fn search_passages_does_not_embed_for_read_only_api_provider() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    let mut conn = crate::db::open::open_archive_connection(&harness.db_path()).unwrap();
    crate::settings::set_setting(&conn, "embedding_provider", "api").unwrap();
    test_archive::seed_bibliographic_works(&mut conn);
    test_archive::activate_bibliographic_generation(&mut conn);

    let found = harness
        .payload(
            &token,
            "search_passages",
            json!({ "query": "unmatched phrase", "includeLibrary": true }),
        )
        .await;
    assert_eq!(
        found["library"]["notice"], "embedding_unavailable",
        "the active vector leg reached the no-remote-spend policy closure"
    );
    assert_eq!(
        found["library"]["noticeDetail"],
        "Failed to embed passage query: Se necesita remote_spend para consultar embeddings de un proveedor remoto."
    );
}

#[tokio::test]
async fn library_tools_require_read_scope() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.access.set_scopes(&id, Vec::<Scope>::new()).unwrap();

    for (tool, arguments) in [
        ("library_status", json!({})),
        ("library_works_list", json!({})),
        ("library_works_get", json!({ "itemId": "not-a-work" })),
    ] {
        let refusal = harness.refusal(&token, tool, arguments).await;
        assert_eq!(refusal["error"], ERROR_FORBIDDEN_SCOPE, "{tool}");
    }
}

impl Harness {
    /// Count the corpus changes the endpoint announces to the app.
    fn watch_corpus(&self) -> Arc<std::sync::Mutex<Vec<String>>> {
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = seen.clone();
        self.endpoint.corpus_events().set_notifier(Arc::new(
            move |change: super::corpus_tools::CorpusChange| {
                sink.lock()
                    .unwrap()
                    .push(format!("{}:{}", change.kind, change.id));
            },
        ));
        seen
    }

    fn collection_count(&self) -> i64 {
        let conn = crate::db::open::open_archive_connection(&self.db_path()).unwrap();
        conn.query_row("SELECT count(*) FROM collections", [], |row| row.get(0))
            .unwrap()
    }
}

#[tokio::test]
async fn extraction_schemas_create_requires_fields_and_creates_one_version_once() {
    let harness = harness().await;
    let (client, token) = harness.pair("OpenCode");
    let tool = "extraction_schemas_create";
    let args = json!({
        "requestId": "schema1", "name": " PortADa-Extract ",
        "fields": [
            {"name": " barco "},
            {"name": "cargas", "type": "group", "repeatable": true, "children": [
                {"name": " clase ", "required": true, "allowedValues": [" A ", "B"]}
            ]}
        ]
    });
    let count = || {
        let conn = crate::db::open::open_archive_connection(&harness.db_path()).unwrap();
        conn.query_row("SELECT count(*) FROM extraction_schemas", [], |row| {
            row.get::<_, i64>(0)
        })
        .unwrap()
    };
    let before = count();
    let denied = harness.refusal(&token, tool, args.clone()).await;
    assert_eq!(denied["error"], ERROR_FORBIDDEN_SCOPE);
    assert_eq!(count(), before);
    harness.grant(&client, true, false);
    for fields in [
        json!([]),
        json!([{"name":"barco"}, {"name":" BARCO "}]),
        json!([{"name":"barco", "allowed_values":[]}]),
    ] {
        let mut invalid = args.clone();
        invalid["fields"] = fields;
        let error = harness.refusal(&token, tool, invalid).await;
        assert_eq!(error["error"], ERROR_INVALID_ARGUMENT);
    }
    let mut supplied_id = args.clone();
    supplied_id["id"] = json!("existing");
    let missing_fields = json!({"requestId": "schema1", "name": "PortADa-Extract"});
    for invalid in [missing_fields, supplied_id] {
        let error = harness.refusal(&token, tool, invalid).await;
        assert_eq!(error["error"], ERROR_INVALID_ARGUMENT);
    }
    assert_eq!(count(), before);

    let created = harness.payload(&token, tool, args.clone()).await;
    assert_eq!(created["name"], "PortADa-Extract");
    assert_eq!(created["created"], true);
    let replay = harness.payload(&token, tool, args.clone()).await;
    assert_eq!(replay["id"], created["id"]);
    assert_eq!(replay["created"], false);
    let mut changed = args;
    changed["fields"][0]["name"] = json!("puerto");
    let conflict = harness.refusal(&token, tool, changed).await;
    assert_eq!(conflict["error"], ERROR_INVALID_ARGUMENT);
    assert_eq!(count(), before + 1);

    let conn = crate::db::open::open_archive_connection(&harness.db_path()).unwrap();
    let version = crate::processing::schema_extract::latest_schema_version(
        &conn,
        created["id"].as_str().unwrap(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(version.version_no, 1);
    let fields: Value = serde_json::from_str(&version.fields_json).unwrap();
    assert_eq!(fields[0]["name"], "barco");
    assert_eq!(fields[0]["type"], "text");
    assert_eq!(fields[1]["repeatable"], true);
    let child = &fields[1]["children"][0];
    assert_eq!(child["name"], "clase");
    assert_eq!(child["required"], true);
    assert_eq!(child["allowed_values"], json!(["A", "B"]));
}

#[tokio::test]
async fn collections_create_needs_the_local_grant_and_a_retry_never_duplicates() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    let seen = harness.watch_corpus();
    let before = harness.collection_count();
    let arguments =
        json!({ "requestId": "c1", "name": "  Cartas  ", "description": "Epistolario" });
    let refusal = harness
        .refusal(&token, "collections_create", arguments.clone())
        .await;
    assert_eq!(refusal["error"], ERROR_FORBIDDEN_SCOPE);
    assert_eq!(harness.collection_count(), before);

    harness.grant(&id, true, false);
    let created = harness
        .payload(&token, "collections_create", arguments.clone())
        .await;
    assert_eq!(
        keys(&created),
        sorted(&[
            "id",
            "name",
            "description",
            "createdAt",
            "updatedAt",
            "created"
        ])
    );
    assert_eq!(created["name"], "Cartas");
    assert_eq!(created["description"], "Epistolario");
    assert_eq!(created["created"], true);
    let replay = harness
        .payload(&token, "collections_create", arguments)
        .await;
    assert_eq!(
        replay["id"], created["id"],
        "a retry returns the same collection"
    );
    assert_eq!(replay["created"], false);
    assert_eq!(harness.collection_count(), before + 1, "never a second one");

    let reused = harness
        .refusal(
            &token,
            "collections_create",
            json!({ "requestId": "c1", "name": "Otra" }),
        )
        .await;
    assert_eq!(reused["error"], ERROR_INVALID_ARGUMENT);
    let blank = harness
        .refusal(
            &token,
            "collections_create",
            json!({ "requestId": "c2", "name": "   " }),
        )
        .await;
    assert_eq!(blank["error"], ERROR_INVALID_ARGUMENT);
    assert_eq!(
        *seen.lock().unwrap(),
        vec![format!("collection:{}", created["id"].as_str().unwrap())],
        "the app hears about the one real change"
    );
}

#[tokio::test]
async fn collections_update_is_fenced_by_the_revision_the_assistant_read() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    let seen = harness.watch_corpus();
    let revision = 2_000; // the fixture's ALFA revision
    let stale = harness
        .refusal(
            &token,
            "collections_update",
            json!({ "collectionId": ALFA, "revision": revision - 1, "name": "X" }),
        )
        .await;
    assert_eq!(stale["error"], "revision_conflict");
    let missing = harness
        .refusal(
            &token,
            "collections_update",
            json!({ "collectionId": "col_missing", "revision": 1, "name": "X" }),
        )
        .await;
    assert_eq!(missing["error"], ERROR_NOT_FOUND);
    let renamed = harness
        .payload(
            &token,
            "collections_update",
            json!({ "collectionId": ALFA, "revision": revision, "name": "Alfa nueva", "description": null }),
        )
        .await;
    assert_eq!(renamed["name"], "Alfa nueva");
    assert_eq!(renamed["description"], Value::Null);
    assert!(renamed["updatedAt"].as_i64().unwrap() > revision);
    assert_eq!(*seen.lock().unwrap(), vec![format!("collection:{ALFA}")]);
}

#[tokio::test]
async fn items_update_edits_fields_keeps_what_the_app_reserves_and_is_searchable() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    let seen = harness.watch_corpus();
    let item = test_archive::item_id(ALFA, 1);
    let current = harness
        .payload(&token, "items_get", json!({ "itemId": item }))
        .await;
    let revision = current["updatedAt"].as_i64().unwrap();

    let reserved = harness
        .refusal(
            &token,
            "items_update",
            json!({ "itemId": item, "revision": revision, "metadata": { "__entropia_file_metadata": "x" } }),
        )
        .await;
    assert_eq!(reserved["error"], ERROR_INVALID_ARGUMENT);

    let updated = harness
        .payload(
            &token,
            "items_update",
            json!({ "itemId": item, "revision": revision, "title": "Carta de Sarmiento", "metadata": { "autor": "Sarmiento" } }),
        )
        .await;
    assert_eq!(
        keys(&updated),
        sorted(&[
            "id",
            "title",
            "collectionId",
            "metadata",
            "createdAt",
            "updatedAt"
        ])
    );
    assert_eq!(updated["title"], "Carta de Sarmiento");
    assert_eq!(updated["metadata"], json!({ "autor": "Sarmiento" }));
    let again = harness
        .refusal(
            &token,
            "items_update",
            json!({ "itemId": item, "revision": revision, "title": "Otra vez" }),
        )
        .await;
    assert_eq!(
        again["error"], "revision_conflict",
        "the old revision is spent"
    );

    let found = harness
        .payload(&token, "search_items", json!({ "query": "Sarmiento" }))
        .await;
    assert_eq!(
        ids(&found),
        vec![item.clone()],
        "the edit is searchable at once"
    );
    assert_eq!(*seen.lock().unwrap(), vec![format!("item:{item}")]);
}

#[tokio::test]
async fn documents_text_update_asks_the_owner_and_applies_only_after_approval() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.seed_page_texts();
    let seen = harness.watch_corpus();
    let item = test_archive::item_id(ALFA, 1);
    let arguments = json!({
        "itemId": item,
        "assetId": "ast_alfa_1",
        "textHash": sha256_hex(PAGE_ONE),
        "text": "Página uno corregida por Sarmiento."
    });
    let refusal = harness
        .refusal(&token, "documents_text_update", arguments.clone())
        .await;
    assert_eq!(refusal["error"], ERROR_FORBIDDEN_SCOPE);

    harness.grant(&id, true, false);
    let asked = harness
        .payload(&token, "documents_text_update", arguments)
        .await;
    assert_eq!(asked["status"], "pending");
    assert_eq!(asked["action"]["kind"], "replace_text");
    assert_eq!(asked["action"]["asset_id"], "ast_alfa_1");
    assert_eq!(asked["jobId"], "");
    assert_eq!(asked["collections"], json!(["Alfa"]));
    assert!(asked["preview"]
        .as_str()
        .unwrap()
        .starts_with("Página uno corregida"));
    assert!(
        asked.get("text").is_none(),
        "the proposal never comes back whole"
    );
    let before = harness
        .payload(
            &token,
            "documents_get_text",
            json!({ "itemId": item, "assetId": "ast_alfa_1" }),
        )
        .await;
    assert_eq!(
        before["pages"][0]["text"], PAGE_ONE,
        "nothing changes before the answer"
    );

    let approval_id = asked["id"].as_str().unwrap().to_string();
    crate::automation::commands::decide_approval(
        &harness.endpoint,
        &harness.access,
        &harness.db_path(),
        &approval_id,
        true,
    )
    .unwrap();
    let after = harness
        .payload(
            &token,
            "documents_get_text",
            json!({ "itemId": item, "assetId": "ast_alfa_1" }),
        )
        .await;
    assert_eq!(
        after["pages"][0]["text"],
        "Página uno corregida por Sarmiento."
    );
    assert_eq!(
        after["pages"][0]["textHash"],
        sha256_hex("Página uno corregida por Sarmiento.")
    );
    let found = harness
        .payload(&token, "search_items", json!({ "query": "Sarmiento" }))
        .await;
    assert_eq!(ids(&found), vec![item.clone()]);
    let conn = crate::db::open::open_archive_connection(&harness.db_path()).unwrap();
    assert!(
        crate::llm::ocr_correction::can_restore_original(&conn, "ast_alfa_1").unwrap(),
        "«Restaurar original» can undo it"
    );
    assert_eq!(*seen.lock().unwrap(), vec![format!("item:{item}")]);
}

#[tokio::test]
async fn documents_text_update_refuses_what_it_cannot_safely_replace() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    harness.seed_page_texts();
    let item = test_archive::item_id(ALFA, 1);
    for (arguments, code) in [
        (
            json!({ "itemId": item, "assetId": "ast_alfa_1", "textHash": sha256_hex("otro"), "text": "x" }),
            "revision_conflict",
        ),
        (
            json!({ "itemId": item, "assetId": "ast_alfa_1", "textHash": sha256_hex(PAGE_ONE), "text": PAGE_ONE }),
            ERROR_INVALID_ARGUMENT,
        ),
        (
            json!({ "itemId": item, "assetId": "ast_alfa_2", "textHash": sha256_hex(COVER), "text": "otra" }),
            ERROR_INVALID_ARGUMENT,
        ),
        (
            json!({ "itemId": test_archive::item_id(BETA, 1), "assetId": "ast_alfa_1", "textHash": sha256_hex(PAGE_ONE), "text": "x" }),
            ERROR_NOT_FOUND,
        ),
        (
            json!({ "itemId": item, "assetId": "ast_alfa_1", "textHash": sha256_hex(PAGE_ONE), "text": "   " }),
            ERROR_INVALID_ARGUMENT,
        ),
    ] {
        let refusal = harness
            .refusal(&token, "documents_text_update", arguments.clone())
            .await;
        assert_eq!(refusal["error"], code, "{arguments}");
    }
    assert!(
        harness.endpoint.approvals().pending().is_empty(),
        "no dialog for a refusal"
    );
}

#[tokio::test]
async fn documents_index_refreshes_an_items_search_entry() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    let item = test_archive::item_id(ALFA, 2);
    let refusal = harness
        .refusal(&token, "documents_index", json!({ "itemId": item }))
        .await;
    assert_eq!(refusal["error"], ERROR_FORBIDDEN_SCOPE);
    harness.grant(&id, true, false);
    // A title written behind the index's back is not searchable yet.
    let conn = crate::db::open::open_archive_connection(&harness.db_path()).unwrap();
    conn.execute(
        "UPDATE items SET title = 'Memorias de Belgrano' WHERE id = ?1",
        [&item],
    )
    .unwrap();
    let before = harness
        .payload(&token, "search_items", json!({ "query": "Belgrano" }))
        .await;
    assert!(ids(&before).is_empty());
    let indexed = harness
        .payload(&token, "documents_index", json!({ "itemId": item }))
        .await;
    assert_eq!(indexed, json!({ "itemId": item, "indexed": true }));
    let after = harness
        .payload(&token, "search_items", json!({ "query": "Belgrano" }))
        .await;
    assert_eq!(ids(&after), vec![item.clone()]);
    let missing = harness
        .refusal(
            &token,
            "documents_index",
            json!({ "itemId": "ite_missing" }),
        )
        .await;
    assert_eq!(missing["error"], ERROR_NOT_FOUND);
}

impl Harness {
    /// A folder outside the archive, enabled by the owner, holding `files`.
    fn enabled_inbox(&self, files: &[(&str, &[u8])]) -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        for (name, bytes) in files {
            std::fs::write(dir.path().join(name), bytes).unwrap();
        }
        let folders = self
            .access
            .add_import_folder(&dir.path().to_string_lossy())
            .unwrap();
        let real = crate::bibliography::attachment::plain_canonical(dir.path()).unwrap();
        let real = real.to_string_lossy().to_string();
        assert!(folders.contains(&real));
        (dir, real)
    }

    fn items_titled(&self, title: &str) -> i64 {
        let conn = crate::db::open::open_archive_connection(&self.db_path()).unwrap();
        conn.query_row(
            "SELECT count(*) FROM items WHERE title = ?1",
            [title],
            |row| row.get(0),
        )
        .unwrap()
    }
}

#[tokio::test]
async fn import_sources_list_shows_the_supported_files_of_the_enabled_folders() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    let refusal = harness
        .refusal(&token, "import_sources_list", json!({}))
        .await;
    assert_eq!(refusal["error"], ERROR_FORBIDDEN_SCOPE);
    harness.grant(&id, true, false);
    let empty = harness
        .payload(&token, "import_sources_list", json!({}))
        .await;
    assert_eq!(empty, json!({ "folders": [] }));

    let (_inbox, folder) = harness.enabled_inbox(&[
        ("Carta.jpg", b"jpg"),
        ("notas.txt", b"no"),
        ("Actas.pdf", b"%PDF"),
    ]);
    let listed = harness
        .payload(&token, "import_sources_list", json!({}))
        .await;
    let folders = listed["folders"].as_array().unwrap();
    assert_eq!(folders.len(), 1);
    assert_eq!(folders[0]["path"], folder);
    assert_eq!(folders[0]["truncated"], false);
    let files = folders[0]["files"].as_array().unwrap();
    let names: Vec<&str> = files.iter().map(|f| f["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        vec!["Actas.pdf", "Carta.jpg"],
        "supported files only, by name"
    );
    assert_eq!(
        keys(&files[0]),
        sorted(&["name", "relativePath", "kind", "sizeBytes", "modifiedAt"])
    );
    assert_eq!(files[0]["kind"], "pdf");
}

/// The listing with the subfolders option on: relative paths, paging and the
/// per-subfolder counts (S2, S5, D3).
#[tokio::test]
async fn import_sources_list_pages_a_recursive_folder_by_relative_path() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    let (inbox, folder) = harness.enabled_inbox(&[("directa.jpg", b"jpg")]);
    std::fs::create_dir_all(inbox.path().join("Fondo/Caja 2")).unwrap();
    for name in ["f1.jpg", "f2.jpg", "f3.jpg"] {
        std::fs::write(inbox.path().join("Fondo/Caja 2").join(name), b"jpg").unwrap();
    }
    std::fs::write(inbox.path().join("Fondo").join("cumbia.mp3"), b"mp3").unwrap();
    harness
        .access
        .set_import_folder_recursive(&folder, true)
        .unwrap();

    // Without arguments: every folder answers its first page, nested files
    // named by their relative path.
    let listed = harness
        .payload(&token, "import_sources_list", json!({}))
        .await;
    let one = &listed["folders"][0];
    assert_eq!(one["path"], folder);
    assert_eq!(one["recursive"], true);
    assert_eq!(one["total"], 5);
    assert_eq!(one["truncated"], false);
    assert_eq!(one["nestedOutside"], 0);
    let relatives: Vec<&str> = one["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file["relativePath"].as_str().unwrap())
        .collect();
    assert_eq!(
        relatives,
        vec![
            "directa.jpg",
            "Fondo/cumbia.mp3",
            "Fondo/Caja 2/f1.jpg",
            "Fondo/Caja 2/f2.jpg",
            "Fondo/Caja 2/f3.jpg",
        ]
    );
    let subfolders = one["subfolders"].as_array().unwrap();
    assert_eq!(
        subfolders
            .iter()
            .map(|sub| (
                sub["path"].as_str().unwrap(),
                sub["files"].as_i64().unwrap()
            ))
            .collect::<Vec<_>>(),
        vec![("Fondo", 4)],
        "per-subfolder counts"
    );

    // Paging: `limit` sizes the page and `nextCursor` asks for the next one.
    let first = harness
        .payload(
            &token,
            "import_sources_list",
            json!({ "folder": folder, "limit": 2 }),
        )
        .await;
    let first_page = &first["folders"][0];
    assert_eq!(first_page["files"].as_array().unwrap().len(), 2);
    assert_eq!(first_page["total"], 5);
    let cursor = first_page["nextCursor"].as_str().unwrap().to_string();
    let second = harness
        .payload(
            &token,
            "import_sources_list",
            json!({ "folder": folder, "limit": 2, "cursor": cursor.clone() }),
        )
        .await;
    let relatives: Vec<&str> = second["folders"][0]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file["relativePath"].as_str().unwrap())
        .collect();
    assert_eq!(
        relatives,
        vec!["Fondo/Caja 2/f1.jpg", "Fondo/Caja 2/f2.jpg"]
    );
    let cursor2 = second["folders"][0]["nextCursor"]
        .as_str()
        .unwrap()
        .to_string();
    let last = harness
        .payload(
            &token,
            "import_sources_list",
            json!({ "folder": folder, "limit": 2, "cursor": cursor2 }),
        )
        .await;
    let last_page = &last["folders"][0];
    assert_eq!(last_page["files"].as_array().unwrap().len(), 1);
    assert!(
        last_page["nextCursor"].is_null(),
        "the last page asks for no more"
    );

    // A subfolder restricts the view; `total` covers the subtree and the
    // relative paths still name files from the folder root down.
    let sub = harness
        .payload(
            &token,
            "import_sources_list",
            json!({ "folder": folder, "subfolder": "Fondo/Caja 2" }),
        )
        .await;
    let sub_page = &sub["folders"][0];
    assert_eq!(sub_page["total"], 3);
    assert_eq!(sub_page["nestedOutside"], 0);

    // Refusals: an unknown folder, a subfolder without a folder, a cursor or
    // limit that is not usable.
    for arguments in [
        json!({ "folder": "C:/no/existe" }),
        json!({ "subfolder": "Fondo" }),
        json!({ "folder": folder, "cursor": "basura" }),
        json!({ "folder": folder, "limit": 501 }),
        json!({ "folder": folder, "limit": 0 }),
    ] {
        let refusal = harness
            .refusal(&token, "import_sources_list", arguments.clone())
            .await;
        assert_eq!(refusal["error"], ERROR_INVALID_ARGUMENT, "{arguments}");
    }

    // A stale cursor — the folder changed since the answer — is refused.
    std::fs::write(inbox.path().join("nueva.jpg"), b"jpg").unwrap();
    let refusal = harness
        .refusal(
            &token,
            "import_sources_list",
            json!({ "folder": folder, "cursor": cursor }),
        )
        .await;
    assert_eq!(refusal["error"], ERROR_INVALID_ARGUMENT);

    // A direct-only folder refuses the subfolder view.
    harness
        .access
        .set_import_folder_recursive(&folder, false)
        .unwrap();
    let refusal = harness
        .refusal(
            &token,
            "import_sources_list",
            json!({ "folder": folder, "subfolder": "Fondo" }),
        )
        .await;
    assert_eq!(refusal["error"], ERROR_INVALID_ARGUMENT);
}

#[tokio::test]
async fn documents_import_waits_for_the_owner_and_imports_only_what_was_listed() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    let seen = harness.watch_corpus();
    let (_inbox, folder) = harness.enabled_inbox(&[("Carta.jpg", b"jpg"), ("Retrato.png", b"png")]);
    let asked = harness
        .payload(
            &token,
            "documents_import",
            json!({ "collectionId": ALFA, "folder": folder, "files": ["Carta.jpg", "Retrato.png"] }),
        )
        .await;
    assert_eq!(asked["status"], "pending");
    assert_eq!(asked["action"]["kind"], "import_files");
    assert_eq!(asked["action"]["collection_id"], ALFA);
    assert_eq!(asked["collections"], json!(["Alfa"]));
    assert_eq!(asked["files"], 2);
    assert_eq!(
        asked["importFiles"],
        json!([
            { "name": "Carta.jpg", "kind": "image", "sizeBytes": 3 },
            { "name": "Retrato.png", "kind": "image", "sizeBytes": 3 }
        ])
    );
    assert!(
        asked.get("importPlan").is_none(),
        "paths never leave the app"
    );
    assert_eq!(
        harness.items_titled("Carta"),
        0,
        "nothing before the answer"
    );

    let again = harness
        .payload(
            &token,
            "documents_import",
            json!({ "collectionId": ALFA, "folder": folder, "files": ["Retrato.png", "Carta.jpg"] }),
        )
        .await;
    assert_eq!(
        again["id"], asked["id"],
        "the same files are the same request"
    );

    let approval_id = asked["id"].as_str().unwrap().to_string();
    crate::automation::commands::decide_approval(
        &harness.endpoint,
        &harness.access,
        &harness.db_path(),
        &approval_id,
        true,
    )
    .unwrap();
    let status = harness
        .payload(
            &token,
            "approvals_status",
            json!({ "approvalId": approval_id }),
        )
        .await;
    assert_eq!(status["status"], "approved");
    assert_eq!(
        status["importResult"]["imported"].as_array().unwrap().len(),
        2
    );
    assert_eq!(status["importResult"]["skipped"], json!([]));
    assert_eq!(harness.items_titled("Carta"), 1);
    assert_eq!(harness.items_titled("Retrato"), 1);
    assert_eq!(seen.lock().unwrap().len(), 2, "each new item is announced");
    let decision = harness
        .audit_lines()
        .into_iter()
        .rfind(|line| line["tool"] == "owner_decision")
        .expect("the answer is audited");
    assert_eq!(
        decision["objectIds"],
        json!([approval_id, ALFA]),
        "an import's decision names its collection"
    );
}

#[tokio::test]
async fn documents_import_refuses_anything_outside_the_enabled_folders() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    let (inbox, folder) = harness.enabled_inbox(&[("Carta.jpg", b"jpg"), ("notas.txt", b"x")]);
    std::fs::create_dir(inbox.path().join("sub")).unwrap();
    std::fs::write(inbox.path().join("sub").join("a.jpg"), b"x").unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    std::fs::write(elsewhere.path().join("b.jpg"), b"x").unwrap();
    for (arguments, code) in [
        (
            json!({ "collectionId": ALFA, "folder": elsewhere.path().to_string_lossy(), "files": ["b.jpg"] }),
            ERROR_INVALID_ARGUMENT,
        ),
        (
            json!({ "collectionId": ALFA, "folder": folder, "files": ["../b.jpg"] }),
            ERROR_INVALID_ARGUMENT,
        ),
        (
            json!({ "collectionId": ALFA, "folder": folder, "files": ["sub/a.jpg"] }),
            ERROR_INVALID_ARGUMENT,
        ),
        (
            json!({ "collectionId": ALFA, "folder": folder, "files": ["notas.txt"] }),
            ERROR_INVALID_ARGUMENT,
        ),
        (
            json!({ "collectionId": ALFA, "folder": folder, "files": ["falta.jpg"] }),
            ERROR_INVALID_ARGUMENT,
        ),
        (
            json!({ "collectionId": ALFA, "folder": folder, "files": [] }),
            ERROR_INVALID_ARGUMENT,
        ),
        (
            json!({ "collectionId": "col_missing", "folder": folder, "files": ["Carta.jpg"] }),
            ERROR_NOT_FOUND,
        ),
    ] {
        let refusal = harness
            .refusal(&token, "documents_import", arguments.clone())
            .await;
        assert_eq!(refusal["error"], code, "{arguments}");
    }
    assert!(
        harness.endpoint.approvals().pending().is_empty(),
        "no dialog for a refusal"
    );
}

/// A relative `files` entry (S3, D2) works only below a recursive enabled
/// root, and every escape is refused before any dialog opens (S6).
#[tokio::test]
async fn documents_import_accepts_relative_paths_only_below_a_recursive_root() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    let (inbox, folder) = harness.enabled_inbox(&[("Carta.jpg", b"jpg")]);
    std::fs::create_dir_all(inbox.path().join("Fondo/Caja 2")).unwrap();
    let nested = inbox.path().join("Fondo").join("Caja 2").join("f2.jpg");
    std::fs::write(&nested, b"jpg").unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secreto.jpg"), b"jpg").unwrap();
    let link = inbox.path().join("atajo");
    let linked = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(&link)
        .arg(outside.path())
        .output()
        .is_ok_and(|output| output.status.success());

    // Direct-only: the nested file stays refused, no dialog opens.
    let refusal = harness
        .refusal(
            &token,
            "documents_import",
            json!({ "collectionId": ALFA, "folder": folder, "files": ["Fondo/Caja 2/f2.jpg"] }),
        )
        .await;
    assert_eq!(refusal["error"], ERROR_INVALID_ARGUMENT);
    assert!(harness.endpoint.approvals().pending().is_empty());

    harness
        .access
        .set_import_folder_recursive(&folder, true)
        .unwrap();

    // With the option on, the nested relative path is asked and answered like
    // any other, and the dialog names the path below the root.
    let asked = harness
        .payload(
            &token,
            "documents_import",
            json!({ "collectionId": ALFA, "folder": folder, "files": ["Fondo/Caja 2/f2.jpg"] }),
        )
        .await;
    assert_eq!(asked["importFiles"][0]["name"], "f2.jpg");
    assert_eq!(
        asked["importFiles"][0]["relativePath"],
        "Fondo/Caja 2/f2.jpg"
    );
    let approval_id = asked["id"].as_str().unwrap().to_string();
    crate::automation::commands::decide_approval(
        &harness.endpoint,
        &harness.access,
        &harness.db_path(),
        &approval_id,
        true,
    )
    .unwrap();
    assert_eq!(harness.items_titled("f2"), 1);

    // S6: no escape leaves the enabled root, and nothing opens a dialog.
    for files in [
        vec!["../secreto.jpg"],
        vec!["Fondo/../Carta.jpg"],
        vec!["C:/Windows/acta.jpg"],
        vec!["a/C:x.jpg"],
        vec!["\\\\servidor\\recurso\\Carta.jpg"],
        vec!["Fondo/Caja 2/f2.jpg", "../otro.jpg"],
    ] {
        let refusal = harness
            .refusal(
                &token,
                "documents_import",
                json!({ "collectionId": ALFA, "folder": folder, "files": files }),
            )
            .await;
        assert_eq!(refusal["error"], ERROR_INVALID_ARGUMENT, "{files:?}");
    }
    // A junction that resolves outside the root is refused too.
    if linked {
        let refusal = harness
            .refusal(
                &token,
                "documents_import",
                json!({ "collectionId": ALFA, "folder": folder, "files": ["atajo/secreto.jpg"] }),
            )
            .await;
        assert_eq!(refusal["error"], ERROR_INVALID_ARGUMENT);
    }
    assert!(
        harness.endpoint.approvals().pending().is_empty(),
        "no dialog for a refusal"
    );
}

/// The codes a refusal carries are the ones the tool contract publishes; a read
/// failure is `unavailable` (S7's "capacidad no disponible").
#[test]
fn the_read_errors_report_the_codes_the_tool_contract_publishes() {
    use super::read::ReadError;
    assert_eq!(
        ReadError::InvalidArgument(String::new()).code(),
        ERROR_INVALID_ARGUMENT
    );
    assert_eq!(ReadError::NotFound(String::new()).code(), ERROR_NOT_FOUND);
    assert_eq!(
        ReadError::Unavailable(String::new()).code(),
        ERROR_UNAVAILABLE
    );
}

/// What a delete asks the owner to approve (D11 e): the exact set, hashed, the
/// impact and the first titles, never a path.
impl Harness {
    fn item_count(&self) -> i64 {
        let conn = crate::db::open::open_archive_connection(&self.db_path()).unwrap();
        conn.query_row("SELECT count(*) FROM items", [], |row| row.get(0))
            .unwrap()
    }

    fn asset_count(&self, item_id: &str) -> i64 {
        let conn = crate::db::open::open_archive_connection(&self.db_path()).unwrap();
        conn.query_row(
            "SELECT count(*) FROM assets WHERE item_id = ?1",
            [item_id],
            |row| row.get(0),
        )
        .unwrap()
    }

    fn collection_exists(&self, collection_id: &str) -> bool {
        let conn = crate::db::open::open_archive_connection(&self.db_path()).unwrap();
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM collections WHERE id = ?1)",
            [collection_id],
            |row| row.get::<_, bool>(0),
        )
        .unwrap()
    }

    /// A file inside the archive's data directory, at the path the fixture's
    /// asset rows store.
    fn write_archive_file(&self, relative: &str, bytes: &[u8]) {
        let path = self.root.path().join(relative);
        std::fs::create_dir_all(path.parent().expect("a parent folder")).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn archive_file(&self, relative: &str) -> std::path::PathBuf {
        self.root.path().join(relative)
    }

    fn add_item(&self, collection: &str, item: &str, title: &str) {
        let conn = crate::db::open::open_archive_connection(&self.db_path()).unwrap();
        conn.execute(
            "INSERT INTO items (id, title, collection_id, metadata, created_at, updated_at)
             VALUES (?1, ?2, ?3, NULL, 9000, 9000)",
            rusqlite::params![item, title, collection],
        )
        .unwrap();
    }

    fn item_count_with_id(&self, item: &str) -> i64 {
        let conn = crate::db::open::open_archive_connection(&self.db_path()).unwrap();
        conn.query_row("SELECT count(*) FROM items WHERE id = ?1", [item], |row| {
            row.get(0)
        })
        .unwrap()
    }

    fn retitle_item(&self, item: &str, title: &str) {
        let conn = crate::db::open::open_archive_connection(&self.db_path()).unwrap();
        conn.execute(
            "UPDATE items SET title = ?2, updated_at = updated_at + 1 WHERE id = ?1",
            rusqlite::params![item, title],
        )
        .unwrap();
    }

    fn last_owner_decision(&self) -> Value {
        self.audit_lines()
            .into_iter()
            .rfind(|line| line["tool"] == "owner_decision")
            .expect("the owner's answer is audited")
    }
}

#[tokio::test]
async fn documents_delete_waits_for_the_owner_and_shows_what_would_be_lost() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    let seen = harness.watch_corpus();
    let (first, second) = (
        test_archive::item_id(ALFA, 1),
        test_archive::item_id(ALFA, 2),
    );
    // The first item has two assets, the second none.
    harness.write_archive_file("assets/alfa-1.pdf", b"pdf");
    harness.write_archive_file("assets/alfa-1-cover.jpg", b"jpg");
    harness.write_archive_file("assets/col_alfa/ite_alfa_1/extra.txt", b"x");

    let asked = harness
        .payload(
            &token,
            "documents_delete",
            json!({ "itemIds": [second, first] }),
        )
        .await;
    assert_eq!(asked["status"], "pending");
    // The exact shape the dialog reads: no path, and the skipped fields
    // (`deleteTargets`, `importPlan`) never leave the app.
    assert_eq!(
        keys(&asked),
        sorted(&[
            "action",
            "clientId",
            "clientName",
            "collections",
            "createdAt",
            "decidedAt",
            "deleteImpact",
            "documentTitles",
            "expiresAt",
            "failure",
            "files",
            "id",
            "importFiles",
            "importResult",
            "jobId",
            "operations",
            "preview",
            "revision",
            "status",
        ])
    );
    assert_eq!(asked["action"]["kind"], "delete_items");
    assert_eq!(
        asked["action"]["item_ids"],
        json!([first, second]),
        "the set is canonical, so any order is the same request"
    );
    assert_eq!(
        asked["action"]["set_hash"].as_str().unwrap().len(),
        64,
        "the fence is a sha256"
    );
    assert_eq!(asked["collections"], json!(["Alfa"]));
    assert_eq!(asked["files"], 2, "files is the number of documents");
    assert_eq!(
        asked["deleteImpact"],
        json!({
            "documents": 2,
            "pages": 2,
            "notes": 0,
            "annotations": 0,
            "documentsWithText": 0
        })
    );
    assert_eq!(
        asked["documentTitles"],
        json!(["Documento 1", "Documento 2"])
    );
    let raw = serde_json::to_string(&asked).unwrap();
    assert!(!raw.contains("assets/"), "an approval never carries a path");
    assert!(!raw.contains("\"path\""), "nor a path field: {raw}");
    assert_eq!(
        harness.items_titled("Documento 1"),
        1,
        "nothing is deleted before the answer"
    );

    let again = harness
        .payload(
            &token,
            "documents_delete",
            json!({ "itemIds": [first, second] }),
        )
        .await;
    assert_eq!(again["id"], asked["id"], "the same set is the same request");

    let approval_id = asked["id"].as_str().unwrap().to_string();
    crate::automation::commands::decide_approval(
        &harness.endpoint,
        &harness.access,
        &harness.db_path(),
        &approval_id,
        true,
    )
    .unwrap();
    let status = harness
        .payload(
            &token,
            "approvals_status",
            json!({ "approvalId": approval_id }),
        )
        .await;
    assert_eq!(status["status"], "approved");
    assert_eq!(harness.items_titled("Documento 1"), 0);
    assert_eq!(harness.items_titled("Documento 2"), 0);
    assert_eq!(harness.asset_count(&first), 0);
    assert!(
        !harness.archive_file("assets/alfa-1.pdf").exists(),
        "the deleted asset's file is gone"
    );
    assert!(
        !harness.archive_file("assets/alfa-1-cover.jpg").exists(),
        "the deleted image is gone"
    );
    assert!(
        !harness.archive_file("assets/col_alfa/ite_alfa_1").exists(),
        "the item folder is gone"
    );
    assert_eq!(
        *seen.lock().unwrap(),
        vec![format!("item_deleted:{first}")],
        "the sidebar forgets the deleted document and refreshes its collection"
    );
    let decision = harness.last_owner_decision();
    assert_eq!(decision["decision"], "approved");
    assert_eq!(
        decision["objectIds"],
        json!([approval_id, ALFA]),
        "a delete's decision names its first collection"
    );
}

#[tokio::test]
async fn documents_delete_refuses_before_any_dialog() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    let (_, read_only) = harness.pair("Codex");
    let first = test_archive::item_id(ALFA, 1);
    let too_many: Vec<String> = (0..201).map(|index| format!("ite_bulk_{index}")).collect();
    let refused = harness
        .refusal(
            &read_only,
            "documents_delete",
            json!({ "itemIds": [first] }),
        )
        .await;
    assert_eq!(refused["error"], ERROR_FORBIDDEN_SCOPE);
    for (arguments, code) in [
        (json!({ "itemIds": [] }), ERROR_INVALID_ARGUMENT),
        (json!({ "itemIds": too_many }), ERROR_INVALID_ARGUMENT),
        (json!({ "itemIds": [""] }), ERROR_INVALID_ARGUMENT),
        (json!({ "itemIds": first }), ERROR_INVALID_ARGUMENT),
        (
            json!({ "itemIds": [first, "ite_missing"] }),
            ERROR_NOT_FOUND,
        ),
    ] {
        let refusal = harness
            .refusal(&token, "documents_delete", arguments.clone())
            .await;
        assert_eq!(refusal["error"], code, "{arguments}");
    }
    let refused = harness
        .refusal(
            &token,
            "collections_delete",
            json!({ "collectionId": "col_missing" }),
        )
        .await;
    assert_eq!(refused["error"], ERROR_NOT_FOUND);
    assert!(
        harness.endpoint.approvals().pending().is_empty(),
        "a refusal opens no dialog"
    );

    // A repeated id is one document, normalized as the delete service does.
    let asked = harness
        .payload(
            &token,
            "documents_delete",
            json!({ "itemIds": [first, first] }),
        )
        .await;
    assert_eq!(asked["action"]["item_ids"], json!([first]));
    assert_eq!(asked["files"], 1);
    assert_eq!(harness.endpoint.approvals().pending().len(), 1);
    assert_eq!(
        harness.items_titled("Documento 1"),
        1,
        "a refusal deletes nothing"
    );
}

#[tokio::test]
async fn a_rejected_delete_deletes_nothing() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    let first = test_archive::item_id(ALFA, 1);
    harness.write_archive_file("assets/alfa-1.pdf", b"pdf");
    let asked = harness
        .payload(&token, "documents_delete", json!({ "itemIds": [first] }))
        .await;
    let approval_id = asked["id"].as_str().unwrap().to_string();
    let decided = crate::automation::commands::decide_approval(
        &harness.endpoint,
        &harness.access,
        &harness.db_path(),
        &approval_id,
        false,
    )
    .unwrap();
    assert_eq!(
        decided.status,
        crate::automation::approvals::ApprovalStatus::Rejected
    );
    assert_eq!(harness.items_titled("Documento 1"), 1);
    assert_eq!(harness.asset_count(&first), 2);
    assert!(harness.archive_file("assets/alfa-1.pdf").exists());
    assert!(harness.endpoint.approvals().pending().is_empty());
    assert_eq!(harness.last_owner_decision()["decision"], "rejected");
}

#[tokio::test]
async fn a_note_added_after_the_request_stops_the_delete() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    let first = test_archive::item_id(ALFA, 1);
    let asked = harness
        .payload(&token, "documents_delete", json!({ "itemIds": [first] }))
        .await;
    assert_eq!(asked["deleteImpact"]["notes"], 0);
    let approval_id = asked["id"].as_str().unwrap().to_string();
    // A note the dialog did not count appears before the answer; nothing on
    // the item itself changes.
    {
        let conn = crate::db::open::open_archive_connection(&harness.db_path()).unwrap();
        conn.execute(
            "INSERT INTO notes (id, item_id, content, created_at, updated_at)
             VALUES ('note-late', ?1, 'nota', 1, 1)",
            [&first],
        )
        .unwrap();
    }
    let decided = crate::automation::commands::decide_approval(
        &harness.endpoint,
        &harness.access,
        &harness.db_path(),
        &approval_id,
        true,
    )
    .unwrap();
    assert_eq!(
        decided.status,
        crate::automation::approvals::ApprovalStatus::Failed,
        "the owner approved losing no notes"
    );
    assert_eq!(harness.item_count_with_id(&first), 1, "nothing deleted");
}

#[tokio::test]
async fn a_document_that_changed_after_the_request_is_not_deleted() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    let seen = harness.watch_corpus();
    let (first, second) = (
        test_archive::item_id(ALFA, 1),
        test_archive::item_id(ALFA, 2),
    );
    harness.write_archive_file("assets/alfa-1.pdf", b"pdf");
    let asked = harness
        .payload(
            &token,
            "documents_delete",
            json!({ "itemIds": [first, second] }),
        )
        .await;
    let approval_id = asked["id"].as_str().unwrap().to_string();
    // The owner retitles one of them in the app before answering.
    harness.retitle_item(&first, "Renombrado");

    let decided = crate::automation::commands::decide_approval(
        &harness.endpoint,
        &harness.access,
        &harness.db_path(),
        &approval_id,
        true,
    )
    .unwrap();
    assert_eq!(
        decided.status,
        crate::automation::approvals::ApprovalStatus::Failed
    );
    assert!(
        decided
            .failure
            .as_deref()
            .unwrap_or_default()
            .contains("cambió"),
        "{:?}",
        decided.failure
    );
    assert_eq!(harness.items_titled("Renombrado"), 1);
    assert_eq!(harness.items_titled("Documento 2"), 1);
    assert_eq!(harness.asset_count(&first), 2);
    assert!(harness.archive_file("assets/alfa-1.pdf").exists());
    assert!(
        seen.lock().unwrap().is_empty(),
        "a failed delete changes nothing"
    );
    let status = harness
        .payload(
            &token,
            "approvals_status",
            json!({ "approvalId": approval_id }),
        )
        .await;
    assert_eq!(status["status"], "failed");
    assert_eq!(harness.last_owner_decision()["decision"], "failed");
}

#[tokio::test]
async fn collections_delete_asks_the_owner_and_deletes_the_whole_collection() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    let seen = harness.watch_corpus();
    harness.write_archive_file("assets/col_beta/orphan.txt", b"x");

    let asked = harness
        .payload(
            &token,
            "collections_delete",
            json!({ "collectionId": BETA }),
        )
        .await;
    assert_eq!(asked["status"], "pending");
    assert_eq!(asked["action"]["kind"], "delete_collection");
    assert_eq!(asked["action"]["collection_id"], BETA);
    assert_eq!(asked["action"]["set_hash"].as_str().unwrap().len(), 64);
    assert_eq!(asked["collections"], json!(["Beta"]));
    assert_eq!(asked["files"], BETA_ITEMS, "the documents it holds");
    assert_eq!(asked["deleteImpact"]["documents"], BETA_ITEMS as i64);
    assert_eq!(asked["documentTitles"], json!(["Revista 1", "Revista 2"]));
    assert_eq!(harness.collection_count(), 2, "nothing before the answer");

    let approval_id = asked["id"].as_str().unwrap().to_string();
    crate::automation::commands::decide_approval(
        &harness.endpoint,
        &harness.access,
        &harness.db_path(),
        &approval_id,
        true,
    )
    .unwrap();
    let status = harness
        .payload(
            &token,
            "approvals_status",
            json!({ "approvalId": approval_id }),
        )
        .await;
    assert_eq!(status["status"], "approved");
    assert!(!harness.collection_exists(BETA));
    assert_eq!(harness.collection_count(), 1);
    assert_eq!(harness.item_count(), ALFA_ITEMS as i64);
    assert!(
        !harness.archive_file("assets/col_beta").exists(),
        "the collection folder is gone"
    );
    assert_eq!(
        *seen.lock().unwrap(),
        vec![format!("collection_deleted:{BETA}")],
        "a collection deleted whole refreshes the lists and is forgotten"
    );
    let decision = harness.last_owner_decision();
    assert_eq!(decision["decision"], "approved");
    assert_eq!(decision["objectIds"], json!([approval_id, BETA]));
}

#[tokio::test]
async fn a_collection_that_gained_a_document_after_the_request_is_not_deleted() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    let asked = harness
        .payload(
            &token,
            "collections_delete",
            json!({ "collectionId": BETA }),
        )
        .await;
    let approval_id = asked["id"].as_str().unwrap().to_string();
    harness.add_item(BETA, "ite_beta_3", "Revista 3");

    let decided = crate::automation::commands::decide_approval(
        &harness.endpoint,
        &harness.access,
        &harness.db_path(),
        &approval_id,
        true,
    )
    .unwrap();
    assert_eq!(
        decided.status,
        crate::automation::approvals::ApprovalStatus::Failed
    );
    assert!(harness.collection_exists(BETA));
    assert_eq!(harness.item_count(), (ALFA_ITEMS + BETA_ITEMS + 1) as i64);
    assert_eq!(harness.items_titled("Revista 3"), 1);
}

#[tokio::test]
async fn models_setup_status_is_readable_without_write_scope() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    let report = harness
        .payload(&token, "models_setup", json!({ "action": "status" }))
        .await;
    assert_eq!(report["action"], "status");
    #[cfg(feature = "local-ml")]
    {
        assert_eq!(report["localMl"], true);
        let ids: Vec<&str> = report["components"]
            .as_array()
            .expect("components array")
            .iter()
            .map(|c| c["id"].as_str().expect("component id"))
            .collect();
        for expected in [
            "runtime",
            "llm",
            "glm_ocr",
            "paddle_vl",
            "qwen_correct",
            "embeddings",
            "reranker",
        ] {
            assert!(
                ids.contains(&expected),
                "missing component {expected}: {ids:?}"
            );
        }
        // The temp archive ships no models, so nothing is ready.
        assert!(
            report["components"]
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["ready"] == false),
            "fresh temp dir must report every component missing: {report}"
        );
        assert_eq!(report["started"].as_array().unwrap().len(), 0);
    }
    #[cfg(not(feature = "local-ml"))]
    {
        assert_eq!(report["localMl"], false);
        assert_eq!(report["components"].as_array().unwrap().len(), 0);
    }
}

#[tokio::test]
async fn models_setup_rejects_unknown_actions() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    let refused = harness
        .refusal(&token, "models_setup", json!({ "action": "reboot" }))
        .await;
    assert_eq!(refused["error"], "invalid_argument");
}

#[tokio::test]
async fn models_setup_install_needs_the_write_scope() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    let refused = harness
        .refusal(&token, "models_setup", json!({ "action": "install" }))
        .await;
    assert_eq!(refused["error"], "forbidden_scope");
}

#[tokio::test]
async fn models_setup_install_without_app_context_is_unavailable() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant(&id, true, false);
    // The test harness builds the endpoint without an AppHandle, so installs
    // cannot emit progress: the tool must say so instead of hanging.
    let refused = harness
        .refusal(&token, "models_setup", json!({ "action": "install" }))
        .await;
    assert_eq!(refused["error"], "unavailable");
}

#[tokio::test]
async fn engines_setup_reads_freely_and_set_needs_the_write_scope() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    let report = harness
        .payload(&token, "engines_setup", json!({ "action": "status" }))
        .await;
    let openrouter = report["apis"]
        .as_array()
        .expect("apis array")
        .iter()
        .find(|api| api["id"] == "openrouter")
        .expect("openrouter listed");
    assert_eq!(openrouter["enabled"], true);

    let switch_off = json!({ "action": "set", "apis": { "openrouter": false } });
    let refused = harness
        .refusal(&token, "engines_setup", switch_off.clone())
        .await;
    assert_eq!(refused["error"], "forbidden_scope");

    harness.grant(&id, true, false);
    let report = harness.payload(&token, "engines_setup", switch_off).await;
    assert_eq!(report["changed"], json!(["openrouter_api_key_disabled=1"]));
    let report = harness
        .payload(&token, "engines_setup", json!({ "action": "status" }))
        .await;
    let openrouter = report["apis"]
        .as_array()
        .unwrap()
        .iter()
        .find(|api| api["id"] == "openrouter")
        .unwrap();
    assert_eq!(openrouter["enabled"], false, "set must persist: {report}");

    let refused = harness
        .refusal(
            &token,
            "engines_setup",
            json!({ "action": "set", "apis": { "dropbox": true } }),
        )
        .await;
    assert_eq!(refused["error"], "invalid_argument");
}

#[tokio::test]
async fn navegador_open_without_the_web_scope_is_refused_before_any_approval() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    // Read is not enough, and neither are the processing grants.
    harness.grant(&id, true, true);
    let refused = harness
        .refusal(&token, "navegador_open", json!({ "url": "hlab.com.ar" }))
        .await;
    assert_eq!(refused["error"], "forbidden_scope");
    assert!(
        refused["message"]
            .as_str()
            .unwrap()
            .contains("Navegar la web"),
        "the refusal names the box the owner ticks: {refused}"
    );
    assert!(
        harness.endpoint.approvals().pending().is_empty(),
        "no approval dialog appears for a client without web"
    );
    let audit = harness.audit_lines();
    let line = audit
        .iter()
        .find(|line| line["tool"] == "navegador_open")
        .expect("the refusal is audited");
    assert_eq!(line["status"], "error");
    assert_eq!(line["errorCode"], "forbidden_scope");
}

#[tokio::test]
async fn navegador_open_refuses_without_web_even_when_the_arguments_are_invalid() {
    let harness = harness().await;
    let (_id, token) = harness.pair("Claude Code");
    let refused = harness.refusal(&token, "navegador_open", json!({})).await;
    assert_eq!(refused["error"], "forbidden_scope", "scope comes first");
    assert!(harness.endpoint.approvals().pending().is_empty());
}

#[tokio::test]
async fn navegador_open_asks_the_owner_and_opens_only_once_approved() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant_web(&id);
    let asked = harness
        .payload(
            &token,
            "navegador_open",
            json!({ "url": "hlab.com.ar", "newTab": true }),
        )
        .await;
    assert_eq!(asked["status"], "pending");
    assert_eq!(asked["action"]["kind"], "open_page");
    assert_eq!(asked["action"]["url"], "https://hlab.com.ar/");
    assert_eq!(asked["action"]["new_tab"], true);
    assert_eq!(asked["clientName"], "Claude Code");

    let approval_id = asked["id"].as_str().unwrap().to_string();
    let pending = harness.endpoint.approvals().pending();
    assert_eq!(pending.len(), 1);
    assert_eq!(
        crate::automation::approvals::approved_open_request(&pending[0]),
        None,
        "nothing opens while the owner has not answered"
    );

    let decided = crate::automation::commands::decide_approval(
        &harness.endpoint,
        &harness.access,
        &harness.db_path(),
        &approval_id,
        true,
    )
    .unwrap();
    assert_eq!(
        decided.status,
        crate::automation::approvals::ApprovalStatus::Approved
    );
    assert_eq!(
        crate::automation::approvals::approved_open_request(&decided),
        Some(crate::navegador::agent_open::OpenRequest {
            url: Some("https://hlab.com.ar/".to_string()),
            query: None,
            new_tab: true,
        })
    );
    let status = harness
        .payload(
            &token,
            "approvals_status",
            json!({ "approvalId": approval_id }),
        )
        .await;
    assert_eq!(status["status"], "approved");
}

#[tokio::test]
async fn a_rejected_navegador_open_opens_nothing() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant_web(&id);
    let asked = harness
        .payload(
            &token,
            "navegador_open",
            json!({ "query": "archivos obreros" }),
        )
        .await;
    assert_eq!(asked["action"]["query"], "archivos obreros");
    let decided = crate::automation::commands::decide_approval(
        &harness.endpoint,
        &harness.access,
        &harness.db_path(),
        asked["id"].as_str().unwrap(),
        false,
    )
    .unwrap();
    assert_eq!(
        crate::automation::approvals::approved_open_request(&decided),
        None
    );
}

#[tokio::test]
async fn navegador_open_refuses_local_addresses_and_two_targets_without_asking() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");
    harness.grant_web(&id);
    for arguments in [
        json!({ "url": "http://127.0.0.1:8787" }),
        json!({ "url": "file:///C:/Windows" }),
        json!({ "url": "hlab.com.ar", "query": "hlab" }),
        json!({}),
    ] {
        let refused = harness
            .refusal(&token, "navegador_open", arguments.clone())
            .await;
        assert_eq!(refused["error"], "invalid_argument", "{arguments}");
    }
    assert!(harness.endpoint.approvals().pending().is_empty());
}

#[tokio::test]
async fn research_start_requires_remote_spend_and_creates_deduplicated_approval() {
    let harness = harness().await;
    {
        let conn = crate::db::open::open_archive_connection(&harness.db_path()).unwrap();
        conn.execute(
            "INSERT INTO rag_chunks (id, asset_id, item_id, source_kind, source_id, chunk_ordinal, text_content, start_char, end_char, source_text_hash, chunking_contract, embedding, embedding_model, embedding_contract, dimensions)
             VALUES ('chk_1', 'ast_alfa_1', 'ite_alfa_1', 'extraction', 'ast_alfa_1', 0, 'texto alfa', 0, 10, 'h', 'v1', X'00000000', 'm', 'v1', 1)",
            [],
        )
        .unwrap();
    }
    let (id, token) = harness.pair("Claude Code");

    // Without remote_spend -> forbidden_scope before touching the archive.
    let refused = harness
        .refusal(
            &token,
            "research_start",
            json!({
                "question": "¿Qué ocurrió en Alfa?",
                "collectionIds": [test_archive::ALFA]
            }),
        )
        .await;
    assert_eq!(refused["error"], "forbidden_scope");
    assert!(harness.endpoint.approvals().pending().is_empty());

    // Grant remote_spend -> pre-validates and opens a single pending approval.
    harness.grant_remote_spend(&id);
    let args = json!({
        "question": "¿Qué ocurrió en Alfa?",
        "collectionIds": [test_archive::ALFA],
        "maxLlmCalls": 15,
        "maxCost": 1.25,
        "modalidad": "cronologia"
    });
    let first = harness
        .payload(&token, "research_start", args.clone())
        .await;
    assert_eq!(first["status"], "pending");
    assert_eq!(first["action"]["kind"], "research_start");
    assert_eq!(first["action"]["question"], "¿Qué ocurrió en Alfa?");
    assert_eq!(first["action"]["alcance"], "corpus");
    assert_eq!(first["action"]["max_llm_calls"], 15);
    assert_eq!(first["action"]["max_cost_cents"], 125);
    assert_eq!(first["action"]["modalidad"], "cronologia");
    assert_eq!(first["collections"], json!(["Alfa"]));
    assert!(
        first.get("researchRequest").is_none(),
        "raw engine payload is never serialized"
    );

    // Repeating the same request returns the same pending approval.
    let second = harness.payload(&token, "research_start", args).await;
    assert_eq!(second["id"], first["id"]);

    // Approving + finishing records the job id on approvals_status.
    let approval_id = first["id"].as_str().unwrap();
    let decided = crate::automation::commands::decide_approval(
        &harness.endpoint,
        &harness.access,
        &harness.db_path(),
        approval_id,
        true,
    )
    .unwrap();
    assert_eq!(
        decided.status,
        crate::automation::approvals::ApprovalStatus::Approved
    );
    let finished = harness
        .endpoint
        .approvals()
        .finish_research_start(approval_id, Ok("job-res-42".to_string()))
        .unwrap();
    assert_eq!(finished.job_id, "job-res-42");

    let polled = harness
        .payload(
            &token,
            "approvals_status",
            json!({ "approvalId": approval_id }),
        )
        .await;
    assert_eq!(polled["status"], "approved");
    assert_eq!(polled["jobId"], "job-res-42");
}

#[tokio::test]
async fn research_get_and_cancel_reflect_engine_state_and_idempotency() {
    let harness = harness().await;
    let (id, token) = harness.pair("Claude Code");

    // Seed two jobs directly in the research state db under root/research/estado.sqlite.
    let state_path = harness.root.path().join("research").join("estado.sqlite");
    let conn = rusqlite::Connection::open(&state_path).expect("research state db");
    conn.execute(
        "INSERT INTO jobs (id, modo, pregunta, status, close_reason, config_snapshot,
                           corpus_snapshot_id, project, corpus, plan_json, created_at, updated_at)
         VALUES ('job-paused', 'research', '¿Qué pasó?', 'paused', NULL, '{}',
                 'snap-1', 'desktop', 'desktop', '{\"step\":2,\"collections\":[\"col_alfa\"],\"model\":null}',
                 100, 200)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO jobs (id, modo, pregunta, status, close_reason, config_snapshot,
                           corpus_snapshot_id, project, corpus, plan_json, created_at, updated_at)
         VALUES ('job-done', 'research', '¿Qué pasó?', 'done', 'completed', '{}',
                 'snap-1', 'desktop', 'desktop', '{\"step\":9,\"collections\":[\"col_alfa\"],\"model\":null}',
                 100, 200)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO artifacts (id, job_id, tipo, path, padre, version, created_at, content_json)
         VALUES ('art-done', 'job-done', 'report', '', NULL, 1, 200,
                 '{\"markdown\":\"# Informe final\\n\\nHallazgo verificado.\"}')",
        [],
    )
    .unwrap();
    drop(conn);

    // research_get works with Scope::Read and maps paused -> input_required.
    let got = harness
        .payload(&token, "research_get", json!({ "jobId": "job-paused" }))
        .await;
    assert_eq!(got["jobId"], "job-paused");
    assert_eq!(got["state"], "input_required");
    assert_eq!(got["engineStatus"], "paused");

    // Unknown job -> not_found.
    let missing = harness
        .refusal(&token, "research_get", json!({ "jobId": "job-nope" }))
        .await;
    assert_eq!(missing["error"], "not_found");

    // research_cancel requires LocalWrite.
    let refused = harness
        .refusal(&token, "research_cancel", json!({ "jobId": "job-paused" }))
        .await;
    assert_eq!(refused["error"], "forbidden_scope");

    // With LocalWrite: cancelling a paused job succeeds and a second cancel is idempotent.
    harness.grant_local_write(&id);
    let cancelled = harness
        .payload(&token, "research_cancel", json!({ "jobId": "job-paused" }))
        .await;
    assert_eq!(cancelled["jobId"], "job-paused");
    assert_eq!(cancelled["state"], "cancelled");
    assert_eq!(cancelled["engineStatus"], "done");

    let cancelled_again = harness
        .payload(&token, "research_cancel", json!({ "jobId": "job-paused" }))
        .await;
    assert_eq!(cancelled_again["state"], "cancelled");
    assert_eq!(cancelled_again["cancelRequested"], false);

    // Cancelling an already completed job returns invalid_argument.
    let refused_done = harness
        .refusal(&token, "research_cancel", json!({ "jobId": "job-done" }))
        .await;
    assert_eq!(refused_done["error"], "invalid_argument");

    // research_export exports the completed job in markdown, html and docx.
    let md = harness
        .payload(
            &token,
            "research_export",
            json!({ "jobId": "job-done", "format": "markdown" }),
        )
        .await;
    assert_eq!(md["format"], "markdown");
    assert_eq!(md["encoding"], "utf-8");
    assert!(md["suggestedFileName"].as_str().unwrap().ends_with(".md"));
    assert!(md["content"].as_str().unwrap().contains("Informe final"));

    let html = harness
        .payload(
            &token,
            "research_export",
            json!({ "jobId": "job-done", "format": "html" }),
        )
        .await;
    assert_eq!(html["format"], "html");
    assert!(html["content"]
        .as_str()
        .unwrap()
        .contains("<!DOCTYPE html>"));

    let docx = harness
        .payload(
            &token,
            "research_export",
            json!({ "jobId": "job-done", "format": "docx" }),
        )
        .await;
    assert_eq!(docx["format"], "docx");
    assert_eq!(docx["encoding"], "base64");
    assert!(docx["byteLength"].as_u64().unwrap() > 100);

    // Invalid format -> invalid_argument; job without report -> invalid_state.
    let bad_fmt = harness
        .refusal(
            &token,
            "research_export",
            json!({ "jobId": "job-done", "format": "pdf" }),
        )
        .await;
    assert_eq!(bad_fmt["error"], "invalid_argument");

    let no_report = harness
        .refusal(
            &token,
            "research_export",
            json!({ "jobId": "job-paused", "format": "markdown" }),
        )
        .await;
    assert_eq!(no_report["error"], "invalid_state");
}
