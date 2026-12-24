//! Sync scope ("Solo escritos" / "Todo") through the public cycle: what moves,
//! what is held back, what comes back after switching, and what the status
//! says meanwhile. The choice belongs to the account: here it starts as writings
//! on the server and unset on the device.

use std::path::Path;

use rusqlite::Connection;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::capture::ensure_capture;
use super::engine::{build_status, run_cycle, CycleError, SyncState};
use super::http::{
    HealthLimits, PullResponse, PullRow, PushResponse, PushResult, WRITING_ENVELOPE_V1_CAPABILITY,
};
use super::pull::{forget_library, reset_for_reconciliation};
use super::push::{coalesce_ops, compact_oplog, snapshot_oplog};
use super::schema::ensure_sync_schema;
use super::session::{
    clear_sync_state, meta_delete, meta_get, meta_get_i64, meta_set, write_sync_session,
};
use super::test_support::{
    new_synced_test_db, oplog_count, oplog_count_for, set_session_with_capture, MockBlobFailure,
    MockSyncApi, SCHEMA_FIXTURE,
};
use crate::writing::repository::rename_document;
use crate::writing::sync_capture::{
    enqueue_document, enqueue_document_at_for_test, outbox_entries, ENVELOPE_TABLE,
};
use crate::writing::sync_envelope::snapshot_document;

const EPOCH: &str = "mock-epoch";
const CURSOR: i64 = 7;

/// A logged-in archive with no scope chosen and an account never seeded.
fn log_in(conn: &Connection) {
    ensure_capture(conn).expect("capture");
    log_in_session(conn);
    meta_delete(conn, "sync_scope").expect("unset scope");
    conn.execute_batch(
        "INSERT INTO _migrations(name, applied_at) VALUES('0035_writing_workspace', 1);
         INSERT INTO _migrations(name, applied_at) VALUES('0036_writing_journal', 2);",
    )
    .expect("migration head");
}

fn log_in_session(conn: &Connection) {
    set_session_with_capture(conn);
    for (key, value) in [
        ("account_id", "acc"),
        ("server_url", "https://sync.test"),
        ("server_epoch", EPOCH),
        ("last_pull_seq", "7"),
    ] {
        meta_set(conn, key, value).expect("session");
    }
}

/// The same archive in a file, so a second connection can act during a cycle.
fn file_db(path: &Path) -> Connection {
    let conn = Connection::open(path).expect("open");
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")
        .expect("pragmas");
    conn.execute_batch(SCHEMA_FIXTURE).expect("schema");
    ensure_sync_schema(&conn).expect("sync schema");
    log_in(&conn);
    conn
}

fn session_db() -> Connection {
    let conn = new_synced_test_db();
    log_in(&conn);
    conn
}

fn app_dir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    for name in ["assets", "writing-images"] {
        std::fs::create_dir_all(dir.path().join(name)).expect("data dir");
    }
    dir
}

fn capable_api() -> MockSyncApi {
    let api = MockSyncApi::default();
    *api.account_scope.lock().unwrap() = "writings".to_string();
    *api.server_capabilities.lock().unwrap() = vec![WRITING_ENVELOPE_V1_CAPABILITY.to_string()];
    *api.health_limits.lock().unwrap() = HealthLimits {
        max_push_bytes: 1_000_000,
        max_blob_mb: 1,
    };
    api
}

async fn cycle(api: &MockSyncApi, conn: &Connection, dir: &Path) -> Result<(), CycleError> {
    run_cycle(api, "tok", conn, dir, &|_| {}).await
}

fn page(rows: Vec<PullRow>, next_since: i64, has_more: bool) -> PullResponse {
    PullResponse {
        rows,
        next_since,
        has_more,
        schema_tag: String::new(),
        server_epoch: EPOCH.to_string(),
        server_now_ms: 1_700_000_000_000,
        capabilities: vec![WRITING_ENVELOPE_V1_CAPABILITY.to_string()],
    }
}

fn row(table: &str, row_id: &str, server_seq: i64, payload: Value) -> PullRow {
    PullRow {
        table: table.to_string(),
        row_id: row_id.to_string(),
        server_seq,
        deleted: false,
        changed_at: server_seq,
        device_id: "device-remote".to_string(),
        payload: Some(payload),
    }
}

fn collection_row(id: &str, server_seq: i64) -> PullRow {
    let payload = json!({ "id": id, "name": "Remota", "created_at": 1, "updated_at": 1 });
    row("collections", id, server_seq, payload)
}

fn document_row(id: &str, server_seq: i64, collections: &[&str]) -> PullRow {
    let associations: Vec<Value> = collections
        .iter()
        .map(|id| json!({ "collection_id": id, "is_primary": true }))
        .collect();
    let payload = json!({
        "id": id,
        "envelope_version": 1,
        "content_json": content(&[]),
        "title": "Remoto",
        "type": "article",
        "status": "active",
        "schema_version": 1,
        "settings": {
            "citation_style_id": null,
            "citation_locale": null,
            "bibliography_enabled": true
        },
        "collection_associations": associations,
        "citation_projections": { "corpus": [], "zotero": [] },
        "attachments_manifest": { "state": "validated", "files": [] }
    });
    row(ENVELOPE_TABLE, id, server_seq, payload)
}

fn content(images: &[&str]) -> Value {
    let nodes: Vec<Value> = images
        .iter()
        .map(|src| json!({ "type": "writingImage", "attrs": { "src": src } }))
        .collect();
    json!({ "schemaVersion": 1, "doc": { "type": "doc", "content": nodes } })
}

fn insert_document(conn: &Connection, id: &str, images: &[&str]) {
    conn.execute(
        "INSERT INTO writing_documents
           (id, title, document_type, status, schema_version, current_content_json,
            revision, plain_text_cache, created_at, updated_at)
         VALUES (?1, 'Local', 'article', 'active', 1, ?2, 0, '', 1, 1)",
        rusqlite::params![id, content(images).to_string()],
    )
    .expect("document");
}

fn insert_collection(conn: &Connection, id: &str) {
    conn.execute(
        "INSERT INTO collections(id, name, created_at, updated_at) VALUES (?1, 'C', 1, 1)",
        [id],
    )
    .expect("collection");
}

/// One item with one asset file per name, all of them dirty.
fn insert_assets(conn: &Connection, dir: &Path, names: &[&str]) {
    insert_collection(conn, "c1");
    conn.execute(
        "INSERT INTO items(id, title, collection_id, created_at, updated_at)
         VALUES ('i1', 'T', 'c1', 1, 1)",
        [],
    )
    .expect("item");
    for name in names {
        let path = dir.join("assets").join(format!("{name}.pdf"));
        std::fs::write(&path, name).expect("asset file");
        conn.execute(
            "INSERT INTO assets(id, item_id, path, type, size, created_at)
             VALUES (?1, 'i1', ?2, 'document', ?3, 1)",
            rusqlite::params![name, path.to_string_lossy(), name.len() as i64],
        )
        .expect("asset");
    }
}

fn exists(conn: &Connection, table: &str, id: &str) -> bool {
    conn.query_row(
        &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE id = ?1)"),
        [id],
        |row| row.get(0),
    )
    .expect("exists")
}

fn linked_collections(conn: &Connection, document_id: &str) -> Vec<String> {
    conn.prepare(
        "SELECT collection_id FROM writing_document_collections
          WHERE document_id = ?1 ORDER BY collection_id",
    )
    .expect("links")
    .query_map([document_id], |row| row.get(0))
    .expect("links")
    .collect::<Result<_, _>>()
    .expect("links")
}

fn pushed_tables(api: &MockSyncApi) -> Vec<String> {
    let pushed = api.pushed.lock().unwrap();
    pushed.iter().map(|change| change.table.clone()).collect()
}

#[tokio::test]
async fn unset_scope_moves_only_writings() {
    let conn = session_db();
    let dir = app_dir();
    insert_assets(&conn, dir.path(), &["a1"]);
    conn.execute("UPDATE items SET title = 'T2' WHERE id = 'i1'", [])
        .expect("second edit");
    insert_document(&conn, "doc-local", &[]);
    super::derived::request_incremental_pull(&conn).expect("derived request");

    let api = capable_api();
    // The capability sample and the writing page both carry corpus rows.
    api.queue_pull_page(page(vec![collection_row("c-sample", 8)], 8, true));
    api.queue_pull_page(page(
        vec![
            collection_row("c-page", 9),
            document_row("doc-remote", 10, &[]),
        ],
        10,
        false,
    ));
    cycle(&api, &conn, dir.path()).await.expect("cycle");

    assert_eq!(pushed_tables(&api), [ENVELOPE_TABLE]);
    assert_eq!(api.pushed.lock().unwrap()[0].row_id, "doc-local");
    assert!(api.blob_events.lock().unwrap().is_empty(), "no asset file");
    assert!(exists(&conn, "writing_documents", "doc-remote"));
    assert!(!exists(&conn, "collections", "c-sample"));
    assert!(!exists(&conn, "collections", "c-page"));

    assert_eq!(meta_get_i64(&conn, "last_pull_seq").unwrap(), CURSOR);
    assert_eq!(meta_get(&conn, "seeded_account").unwrap(), None);
    assert!(meta_get_i64(&conn, "last_sync_at").unwrap() > 0);
    assert!(!super::derived::pull_requested(&conn).unwrap());
    assert_eq!(
        oplog_count(&conn),
        3,
        "one held entry per row: collection, item, asset"
    );
}

#[tokio::test]
async fn switching_to_all_sends_the_held_rows_and_brings_the_remote_ones() {
    let conn = session_db();
    meta_set(&conn, "seeded_account", "acc").unwrap();
    let dir = app_dir();
    insert_assets(&conn, dir.path(), &["a1"]);
    let api = capable_api();
    cycle(&api, &conn, dir.path()).await.expect("writings");
    assert_eq!(api.pushed_count(), 0);

    *api.account_scope.lock().unwrap() = "all".to_string();
    api.queue_pull_page(page(vec![collection_row("c-remote", 20)], 20, false));
    cycle(&api, &conn, dir.path()).await.expect("all");

    assert_eq!(pushed_tables(&api), ["assets", "collections", "items"]);
    assert_eq!(api.put_blobs.lock().unwrap().len(), 1);
    assert_eq!(oplog_count(&conn), 0);
    assert!(exists(&conn, "collections", "c-remote"));
    assert_eq!(meta_get_i64(&conn, "last_pull_seq").unwrap(), 20);
}

#[tokio::test]
async fn a_missing_collection_never_holds_a_document_and_relinks_later() {
    let conn = session_db();
    meta_set(&conn, "seeded_account", "acc").unwrap();
    let dir = app_dir();
    let api = capable_api();
    api.queue_pull_page(page(Vec::new(), 0, true));
    api.queue_pull_page(page(
        vec![document_row("doc", 1, &["c-first", "c-second"])],
        10,
        false,
    ));
    cycle(&api, &conn, dir.path()).await.expect("cycle");
    assert!(exists(&conn, "writing_documents", "doc"), "not deferred");
    assert!(linked_collections(&conn, "doc").is_empty());

    // The next push still carries both links.
    enqueue_document(&conn, "doc").expect("local edit");
    cycle(&api, &conn, dir.path()).await.expect("cycle");
    {
        let pushed = api.pushed.lock().unwrap();
        let payload = pushed[0].payload.as_ref().expect("payload");
        assert_eq!(
            payload["collection_associations"],
            json!([
                { "collection_id": "c-first", "is_primary": true },
                { "collection_id": "c-second", "is_primary": true }
            ])
        );
    }

    // Relinked in "Solo escritos" once the collection exists...
    let fingerprint = || {
        let snapshot = snapshot_document(&conn, "doc").expect("snapshot");
        snapshot.fingerprint_sha256().expect("fingerprint")
    };
    let before = fingerprint();
    insert_collection(&conn, "c-first");
    cycle(&api, &conn, dir.path()).await.expect("cycle");
    assert_eq!(linked_collections(&conn, "doc"), ["c-first"]);
    assert!(meta_get(&conn, "writing_foreign_collections:doc")
        .unwrap()
        .is_some_and(|parked| !parked.contains("c-first") && parked.contains("c-second")));

    // ...and in "Todo", where the corpus pull brings it.
    *api.account_scope.lock().unwrap() = "all".to_string();
    api.queue_pull_page(page(vec![collection_row("c-second", 20)], 20, false));
    cycle(&api, &conn, dir.path()).await.expect("cycle");
    assert_eq!(linked_collections(&conn, "doc"), ["c-first", "c-second"]);
    assert_eq!(
        meta_get(&conn, "writing_foreign_collections:doc").unwrap(),
        None
    );

    assert_eq!(
        fingerprint(),
        before,
        "relinking changes nothing on the wire"
    );
    assert!(outbox_entries(&conn).expect("outbox").is_empty());
    let writing_pushes = pushed_tables(&api)
        .iter()
        .filter(|table| *table == ENVELOPE_TABLE)
        .count();
    assert_eq!(writing_pushes, 1, "relinking pushes nothing");
}

#[test]
fn the_status_describes_only_writings() {
    let conn = session_db();
    insert_collection(&conn, "c1");
    conn.execute_batch(
        "INSERT INTO sync_meta(key, value) VALUES
           ('writing_outbox:d1', '{}'), ('writing_outbox:d2', '{}'),
           ('writing_receive:d3', '{}'), ('research_outbox:j1', '{}');
         INSERT INTO sync_pending_blobs(asset_id, sha256, rel_path, size)
           VALUES ('a1', 'h', 'assets/x', 1);
         INSERT INTO sync_blob_index(asset_id, sha256, size, file_mtime_ms, uploaded)
           VALUES ('b1', 'h1', 100, 1, 0);",
    )
    .expect("pending work");
    super::blobs::record_blob_rejected(&conn, "a1", "h", 10, Some(1), "x.pdf").expect("rejected");

    let status = build_status(&conn, SyncState::Idle, None);
    assert_eq!(status.pending, 3, "two outbox entries and one receive");
    assert_eq!(status.blobs_pending, 0);
    assert_eq!(status.pending_blob_bytes, 0);
    assert!(status.oversized_blob.is_none());

    meta_set(&conn, "sync_scope", "all").unwrap();
    let status = build_status(&conn, SyncState::Idle, None);
    assert_eq!(status.pending, 2, "one corpus row and one research entry");
    assert_eq!(status.blobs_pending, 1);
    assert_eq!(status.pending_blob_bytes, 100);
    assert!(status.oversized_blob.is_some());
}

fn api_failure(status: u16, code: &str) -> MockBlobFailure {
    MockBlobFailure::Api {
        status,
        code: code.to_string(),
        message: "m".to_string(),
    }
}

/// A manuscript image: its managed path and its bytes.
fn image() -> (String, Vec<u8>) {
    let mut bytes = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
    bytes.extend_from_slice(b"image");
    let sha = hex::encode(Sha256::digest(&bytes));
    (format!("writing-images/{sha}.png"), bytes)
}

/// A document with one image, and an API where `fail` breaks one endpoint: the
/// error of a cycle with writings only. With everything the same cycle succeeds.
async fn failing_cycle(fail: impl Fn(&MockSyncApi)) -> CycleError {
    let conn = session_db();
    meta_set(&conn, "seeded_account", "acc").unwrap();
    let dir = app_dir();
    let (src, bytes) = image();
    std::fs::write(dir.path().join(&src), &bytes).expect("image");
    insert_document(&conn, "doc", &[&src]);
    let api = capable_api();
    fail(&api);

    let error = cycle(&api, &conn, dir.path())
        .await
        .expect_err("the failure reaches the status");
    assert_eq!(meta_get(&conn, "last_sync_at").unwrap(), None);

    *api.account_scope.lock().unwrap() = "all".to_string();
    cycle(&api, &conn, dir.path())
        .await
        .expect("with everything, writing failures never fail the cycle");
    error
}

#[tokio::test]
async fn writing_failures_reach_the_status() {
    let message = |error: CycleError| match error {
        CycleError::Fatal { message } => message,
        other => panic!("expected a fatal error, got {other:?}"),
    };

    let error = failing_cycle(|api| {
        *api.writing_pull_failure.lock().unwrap() =
            Some(api_failure(426, "schema_upgrade_required"))
    })
    .await;
    assert!(message(error).starts_with("Actualizá la app"));

    let error = failing_cycle(|api| {
        *api.writing_push_failure.lock().unwrap() = Some(api_failure(403, "subscription_expired"))
    })
    .await;
    assert!(message(error).starts_with("Tu suscripción venció"));

    // The image of a manuscript, on a full server.
    let error = failing_cycle(|api| {
        *api.blob_put_failure.lock().unwrap() = Some(api_failure(507, "insufficient_storage"))
    })
    .await;
    assert_eq!(message(error), "El almacenamiento del servidor está lleno.");

    let error = failing_cycle(|api| {
        *api.writing_push_failure.lock().unwrap() =
            Some(MockBlobFailure::Network("reset".to_string()))
    })
    .await;
    assert!(matches!(error, CycleError::Offline(_)), "got {error:?}");
}

/// An open document (pending journal) is a local deferral, not a failure.
#[tokio::test]
async fn a_local_deferral_is_not_a_failure() {
    let conn = session_db();
    let dir = app_dir();
    insert_document(&conn, "doc", &[]);
    conn.execute(
        "INSERT INTO writing_journal
           (document_id, seq, base_revision, schema_version, delta_json, checksum, created_at)
         VALUES ('doc', 1, 0, 1, '[]', 'checksum', 1)",
        [],
    )
    .expect("journal");
    let api = capable_api();
    api.queue_pull_page(page(Vec::new(), 0, true));
    api.queue_pull_page(page(vec![document_row("doc", 10, &[])], 10, false));
    cycle(&api, &conn, dir.path()).await.expect("cycle");
    assert!(meta_get_i64(&conn, "last_sync_at").unwrap() > 0);
    assert_eq!(build_status(&conn, SyncState::Idle, None).pending, 1);
}

#[tokio::test]
async fn a_long_catchup_finishes_in_one_cycle() {
    let conn = session_db();
    let dir = app_dir();
    let api = capable_api();
    api.queue_pull_page(page(Vec::new(), 0, true));
    for seq in 1..=70 {
        api.queue_pull_page(page(vec![collection_row("c", seq)], seq, true));
    }
    api.queue_pull_page(page(vec![document_row("doc", 71, &[])], 71, false));
    cycle(&api, &conn, dir.path()).await.expect("cycle");

    assert!(exists(&conn, "writing_documents", "doc"));
    assert_eq!(
        meta_get(&conn, "writing_catchup_epoch").unwrap().as_deref(),
        Some(EPOCH)
    );
}

#[test]
fn compacting_the_oplog_keeps_what_a_push_would_send() {
    let conn = session_db();
    conn.execute_batch(
        "INSERT INTO sync_oplog(table_name, row_id, op, changed_at) VALUES
           ('items', 'i1', 'I', 50), ('items', 'i2', 'I', 10), ('assets', 'i1', 'U', 5),
           ('items', 'i1', 'U', 90), ('items', 'i2', 'D', 30), ('items', 'i1', 'U', 70);",
    )
    .expect("oplog");
    let snapshot = snapshot_oplog(&conn).unwrap();
    let before = coalesce_ops(&conn, snapshot).unwrap();

    compact_oplog(&conn).expect("compact");

    assert_eq!(oplog_count(&conn), 3);
    assert_eq!(snapshot_oplog(&conn).unwrap(), snapshot);
    assert_eq!(coalesce_ops(&conn, snapshot).unwrap(), before);
}

#[tokio::test]
async fn switching_to_writings_stops_the_upload_between_files() {
    let dir = app_dir();
    let db_path = dir.path().join("archive.sqlite");
    let conn = file_db(&db_path);
    meta_set(&conn, "seeded_account", "acc").unwrap();
    meta_set(&conn, "sync_scope", "all").unwrap();
    insert_assets(&conn, dir.path(), &["a1", "a2"]);

    let api = capable_api();
    *api.account_scope.lock().unwrap() = "all".to_string();
    api.queue_pull_page(page(vec![collection_row("c-remote", 20)], 20, false));
    *api.on_blob_put.lock().unwrap() = Some(Box::new(move || {
        let settings = Connection::open(&db_path).expect("settings connection");
        meta_set(&settings, "sync_scope", "writings").expect("switch");
    }));
    cycle(&api, &conn, dir.path()).await.expect("cycle");

    assert_eq!(
        api.put_blobs.lock().unwrap().len(),
        1,
        "the second file waits"
    );
    assert_eq!(api.pushed_count(), 0, "no corpus row goes out");
    assert_eq!(oplog_count_for(&conn, "assets"), 2);
    assert_eq!(oplog_count_for(&conn, "items"), 1);
    assert_eq!(meta_get_i64(&conn, "last_pull_seq").unwrap(), CURSOR);
    assert!(!exists(&conn, "collections", "c-remote"));
}

#[tokio::test]
async fn a_change_on_another_device_applies_before_anything_is_pushed() {
    let conn = session_db();
    meta_set(&conn, "seeded_account", "acc").unwrap();
    let dir = app_dir();
    insert_collection(&conn, "c1");
    let api = capable_api();

    // This device still believes "all"; the account no longer does.
    meta_set(&conn, "sync_scope", "all").unwrap();
    cycle(&api, &conn, dir.path()).await.expect("writings");
    assert_eq!(meta_get(&conn, "sync_scope").unwrap().unwrap(), "writings");
    assert_eq!(api.pushed_count(), 0);
    assert_eq!(oplog_count(&conn), 1);

    *api.account_scope.lock().unwrap() = "all".to_string();
    cycle(&api, &conn, dir.path()).await.expect("all");
    assert_eq!(meta_get(&conn, "sync_scope").unwrap().unwrap(), "all");
    assert_eq!(pushed_tables(&api), ["collections"]);

    // A value this version does not know moves the least.
    *api.account_scope.lock().unwrap() = "future".to_string();
    insert_collection(&conn, "c2");
    cycle(&api, &conn, dir.path()).await.expect("unknown");
    assert_eq!(meta_get(&conn, "sync_scope").unwrap().unwrap(), "writings");
    assert_eq!(pushed_tables(&api), ["collections"]);
}

#[tokio::test]
async fn a_server_without_the_endpoint_keeps_the_local_copy() {
    let conn = session_db();
    meta_set(&conn, "seeded_account", "acc").unwrap();
    let dir = app_dir();
    insert_collection(&conn, "c1");
    let api = capable_api();
    *api.scope_failure.lock().unwrap() = Some(api_failure(404, "not_found"));

    cycle(&api, &conn, dir.path()).await.expect("unset");
    assert_eq!(meta_get(&conn, "sync_scope").unwrap(), None);
    assert_eq!(api.pushed_count(), 0);

    meta_set(&conn, "sync_scope", "all").unwrap();
    cycle(&api, &conn, dir.path()).await.expect("all");
    assert_eq!(meta_get(&conn, "sync_scope").unwrap().unwrap(), "all");
    assert_eq!(pushed_tables(&api), ["collections"]);
}

#[tokio::test]
async fn a_failed_scope_read_ends_the_cycle_before_any_push() {
    let conn = session_db();
    meta_set(&conn, "seeded_account", "acc").unwrap();
    meta_set(&conn, "sync_scope", "all").unwrap();
    let dir = app_dir();
    insert_collection(&conn, "c1");
    insert_document(&conn, "doc", &[]);
    let api = capable_api();

    *api.scope_failure.lock().unwrap() = Some(MockBlobFailure::Network("reset".to_string()));
    let error = cycle(&api, &conn, dir.path()).await.expect_err("offline");
    assert!(matches!(error, CycleError::Offline(_)), "got {error:?}");

    *api.scope_failure.lock().unwrap() = Some(api_failure(403, "account_suspended"));
    let error = cycle(&api, &conn, dir.path()).await.expect_err("suspended");
    assert!(
        matches!(&error, CycleError::Fatal { message } if message.starts_with("Tu cuenta está suspendida")),
        "got {error:?}"
    );

    assert_eq!(api.pushed_count(), 0);
    assert_eq!(*api.plain_pull_calls.lock().unwrap(), 0);
    assert_eq!(meta_get(&conn, "sync_scope").unwrap().unwrap(), "all");
    assert_eq!(meta_get(&conn, "last_sync_at").unwrap(), None);
}

/// The user picks "Solo escritos" here while a cycle is reading the old choice:
/// the stale answer must not bring "Todo" back.
#[tokio::test]
async fn a_choice_made_during_the_scope_read_wins() {
    let dir = app_dir();
    let db_path = dir.path().join("archive.sqlite");
    let conn = file_db(&db_path);
    meta_set(&conn, "seeded_account", "acc").unwrap();
    meta_set(&conn, "sync_scope", "all").unwrap();
    insert_collection(&conn, "c1");
    let api = capable_api();
    *api.account_scope.lock().unwrap() = "all".to_string();
    *api.on_scope_get.lock().unwrap() = Some(Box::new(move || {
        let settings = Connection::open(&db_path).expect("settings connection");
        meta_set(&settings, "sync_scope", "writings").expect("switch");
    }));
    cycle(&api, &conn, dir.path()).await.expect("cycle");
    assert_eq!(meta_get(&conn, "sync_scope").unwrap().unwrap(), "writings");
    assert_eq!(api.pushed_count(), 0);
}

#[tokio::test]
async fn logout_forgets_the_copy_and_the_next_cycle_brings_the_accounts_choice() {
    let conn = session_db();
    let dir = app_dir();
    let api = capable_api();
    *api.account_scope.lock().unwrap() = "all".to_string();
    cycle(&api, &conn, dir.path()).await.expect("cycle");
    assert_eq!(meta_get(&conn, "sync_scope").unwrap().unwrap(), "all");

    clear_sync_state(&conn).expect("logout");
    assert_eq!(meta_get(&conn, "sync_scope").unwrap(), None);

    log_in_session(&conn);
    cycle(&api, &conn, dir.path()).await.expect("cycle");
    assert_eq!(meta_get(&conn, "sync_scope").unwrap().unwrap(), "all");
}

/// What the cycles pushed since the last call.
fn take_pushed(api: &MockSyncApi) -> Vec<super::http::PushChange> {
    std::mem::take(&mut *api.pushed.lock().unwrap())
}

/// c1 and c2 synced with everything; then, with writings only, c1 renamed at
/// 1_000 and c2 deleted at 5_000. Neither has gone out.
async fn held_changes(api: &MockSyncApi, dir: &Path) -> Connection {
    let conn = session_db();
    meta_set(&conn, "seeded_account", "acc").unwrap();
    *api.account_scope.lock().unwrap() = "all".to_string();
    insert_collection(&conn, "c1");
    insert_collection(&conn, "c2");
    cycle(api, &conn, dir).await.expect("all");
    assert_eq!(take_pushed(api).len(), 2);

    *api.account_scope.lock().unwrap() = "writings".to_string();
    conn.execute_batch(
        "UPDATE collections SET name = 'Renamed' WHERE id = 'c1';
         DELETE FROM collections WHERE id = 'c2';
         UPDATE sync_oplog SET changed_at = 1000 WHERE row_id = 'c1';
         UPDATE sync_oplog SET changed_at = 5000 WHERE row_id = 'c2';",
    )
    .expect("held changes");
    cycle(api, &conn, dir).await.expect("writings");
    assert!(take_pushed(api).is_empty());
    conn
}

fn write_session(conn: &Connection, account: &str) {
    write_sync_session(
        conn,
        "https://sync.test",
        account,
        "r@example.test",
        "dev-2",
    )
    .expect("login");
}

/// L5: the same account logs out, restarts the app and logs back in. What it
/// changed meanwhile is protected from the full pull and goes out with the time
/// of the change, not of the login.
#[tokio::test]
async fn held_changes_survive_a_logout_of_the_same_account() {
    let dir = app_dir();
    let api = capable_api();
    let conn = held_changes(&api, dir.path()).await;

    clear_sync_state(&conn).expect("logout");
    clear_sync_state(&conn).expect("a second logout keeps the owner");
    ensure_capture(&conn).expect("restart without a session");
    write_session(&conn, "acc");
    assert_eq!(meta_get(&conn, "oplog_account").unwrap(), None);

    *api.account_scope.lock().unwrap() = "all".to_string();
    api.queue_pull_page(page(
        vec![collection_row("c1", 1), collection_row("c2", 2)],
        2,
        false,
    ));
    cycle(&api, &conn, dir.path()).await.expect("all");

    let name: String = conn
        .query_row("SELECT name FROM collections WHERE id = 'c1'", [], |r| {
            r.get(0)
        })
        .expect("c1");
    assert_eq!(name, "Renamed", "the pull does not revert the rename");
    assert!(!exists(&conn, "collections", "c2"), "nor the delete");

    let pushed = take_pushed(&api);
    let summary: Vec<_> = pushed
        .iter()
        .map(|change| (change.row_id.as_str(), change.op.as_str(), change.base_seq))
        .collect();
    assert_eq!(summary, [("c1", "upsert", 0), ("c2", "delete", 0)]);
    assert_eq!(pushed[0].payload.as_ref().unwrap()["name"], "Renamed");
    assert_eq!(
        pushed[1].changed_at - pushed[0].changed_at,
        4_000,
        "seeding keeps the time of each change"
    );
    assert_eq!(oplog_count(&conn), 0);
}

/// Another account never receives what the first one left pending, whether the
/// first one logged out or not.
#[tokio::test]
async fn held_changes_never_reach_another_account() {
    for logout in [true, false] {
        let dir = app_dir();
        let api = capable_api();
        let conn = held_changes(&api, dir.path()).await;
        meta_set(
            &conn,
            "research_outbox:job-1",
            r#"{"op":"D","changed_at":1,"generation":"3f0c2f84-7b27-4f64-8f2e-6f3a61a2b1c9"}"#,
        )
        .unwrap();
        insert_document(&conn, "doc", &[]);
        enqueue_document(&conn, "doc").expect("held writing");
        if logout {
            clear_sync_state(&conn).expect("logout");
            conn.execute("UPDATE collections SET name = 'Later' WHERE id = 'c1'", [])
                .expect("edit while logged out");
            assert_eq!(oplog_count(&conn), 3, "captured");
        }
        write_session(&conn, "other");
        assert_eq!(oplog_count(&conn), 0, "logout: {logout}");
        assert_eq!(meta_get(&conn, "oplog_account").unwrap(), None);
        assert_eq!(meta_get(&conn, "research_outbox:job-1").unwrap(), None);
        assert!(outbox_entries(&conn).expect("outbox").is_empty());

        *api.account_scope.lock().unwrap() = "all".to_string();
        cycle(&api, &conn, dir.path()).await.expect("all");
        assert!(
            take_pushed(&api).iter().all(|change| change.op != "delete"),
            "logout: {logout}"
        );
    }
}

/// "Rehacer sincronización completa" with writings only: documents come again
/// from zero, and an edit not pushed yet keeps its text and still goes out.
#[tokio::test]
async fn a_full_resync_restarts_the_writings_without_losing_a_pending_edit() {
    let conn = session_db();
    let dir = app_dir();
    let api = capable_api();
    api.queue_pull_page(page(Vec::new(), 0, true));
    api.queue_pull_page(page(
        vec![
            document_row("doc-a", 9, &[]),
            document_row("doc-b", 10, &[]),
        ],
        10,
        false,
    ));
    cycle(&api, &conn, dir.path()).await.expect("first");
    let cursor = || {
        let raw = meta_get(&conn, "writing_pull_cursor").unwrap().unwrap();
        serde_json::from_str::<Value>(&raw).unwrap()["since"].clone()
    };
    assert_eq!(cursor(), 10);

    // The server went back in time: the cursor is ahead of it.
    api.set_cursor_ahead(1);
    cycle(&api, &conn, dir.path())
        .await
        .expect_err("409 cursor_ahead");

    conn.execute_batch(
        "DELETE FROM writing_documents WHERE id = 'doc-a';
         UPDATE writing_documents SET title = 'Mine' WHERE id = 'doc-b';",
    )
    .expect("local state");
    enqueue_document(&conn, "doc-b").expect("pending edit");
    take_pushed(&api);

    reset_for_reconciliation(&conn, "").expect("full resync");
    api.queue_pull_page(page(
        vec![document_row("doc-a", 4, &[]), document_row("doc-b", 5, &[])],
        5,
        false,
    ));
    cycle(&api, &conn, dir.path()).await.expect("resync");

    assert_eq!(cursor(), 5, "restarted from zero");
    assert!(exists(&conn, "writing_documents", "doc-a"), "pulled again");
    let title: String = conn
        .query_row(
            "SELECT title FROM writing_documents WHERE id = 'doc-b'",
            [],
            |row| row.get(0),
        )
        .expect("doc-b");
    assert_eq!(title, "Mine");
    let pushed = take_pushed(&api);
    assert_eq!(pushed.len(), 1, "only the pending edit goes out");
    assert_eq!(
        (pushed[0].row_id.as_str(), pushed[0].base_seq),
        ("doc-b", 0)
    );
    assert_eq!(pushed[0].payload.as_ref().unwrap()["title"], "Mine");
    assert!(outbox_entries(&conn).expect("outbox").is_empty());
}

fn title(conn: &Connection, id: &str) -> String {
    conn.query_row(
        "SELECT title FROM writing_documents WHERE id = ?1",
        [id],
        |row| row.get(0),
    )
    .expect("title")
}

/// A manuscript edit that never went out, then a logout, a restart and a login
/// of the same account while the server holds another version. `lost` is what
/// the server decides about the edit.
async fn unsent_edit_after_a_relogin(lost: bool) -> (Connection, MockSyncApi) {
    let conn = session_db();
    let dir = app_dir();
    let api = capable_api();
    api.queue_pull_page(page(Vec::new(), 0, true));
    api.queue_pull_page(page(vec![document_row("doc", 5, &[])], 5, false));
    cycle(&api, &conn, dir.path()).await.expect("synced");
    assert_eq!(title(&conn, "doc"), "Remoto");

    rename_document(&conn, "doc", "Mine").expect("edit");
    clear_sync_state(&conn).expect("logout");
    ensure_capture(&conn).expect("restart");
    write_session(&conn, "acc");
    assert_eq!(meta_get(&conn, "oplog_account").unwrap(), None);

    api.queue_pull_page(page(Vec::new(), 0, true));
    api.queue_pull_page(page(vec![document_row("doc", 9, &[])], 9, false));
    if lost {
        *api.writing_push_response.lock().unwrap() = Some(PushResponse {
            results: vec![PushResult {
                table: ENVELOPE_TABLE.to_string(),
                row_id: "doc".to_string(),
                status: "lww_lost".to_string(),
                server_seq: 9,
                winner: Some(document_row("doc", 9, &[])),
            }],
            max_server_seq: 9,
            server_epoch: EPOCH.to_string(),
            server_now_ms: 1_700_000_000_000,
            capabilities: vec![WRITING_ENVELOPE_V1_CAPABILITY.to_string()],
        });
    }
    cycle(&api, &conn, dir.path()).await.expect("relogin");
    (conn, api)
}

#[tokio::test]
async fn an_unsent_writing_edit_survives_a_logout_when_it_wins() {
    let (conn, api) = unsent_edit_after_a_relogin(false).await;
    assert_eq!(title(&conn, "doc"), "Mine");
    let pushed = take_pushed(&api);
    assert_eq!(pushed.len(), 1);
    assert_eq!((pushed[0].row_id.as_str(), pushed[0].base_seq), ("doc", 0));
    assert_eq!(pushed[0].payload.as_ref().unwrap()["title"], "Mine");
    assert!(outbox_entries(&conn).expect("outbox").is_empty());
}

#[tokio::test]
async fn an_unsent_writing_edit_survives_a_logout_as_a_copy_when_it_loses() {
    let (conn, _api) = unsent_edit_after_a_relogin(true).await;
    assert_eq!(title(&conn, "doc"), "Remoto");
    let copy: String = conn
        .query_row(
            "SELECT title FROM writing_documents WHERE id <> 'doc'",
            [],
            |row| row.get(0),
        )
        .expect("one visible copy");
    assert!(copy.starts_with("Mine (Conflict copy"), "{copy}");
}

/// S2: what the person does between the logout and the next login of the same
/// account is captured, bounded to one entry per row, and goes out.
#[tokio::test]
async fn changes_made_while_logged_out_go_out_at_the_next_login() {
    let conn = session_db();
    meta_set(&conn, "seeded_account", "acc").unwrap();
    let dir = app_dir();
    let api = capable_api();
    *api.account_scope.lock().unwrap() = "all".to_string();
    insert_collection(&conn, "c1");
    insert_collection(&conn, "c2");
    insert_document(&conn, "doc", &[]);
    cycle(&api, &conn, dir.path()).await.expect("synced");
    take_pushed(&api);

    clear_sync_state(&conn).expect("logout");
    conn.execute_batch(
        "UPDATE collections SET name = 'One' WHERE id = 'c1';
         UPDATE collections SET name = 'Two' WHERE id = 'c1';
         DELETE FROM collections WHERE id = 'c2';",
    )
    .expect("edits");
    rename_document(&conn, "doc", "Mine").expect("writing edit");
    ensure_capture(&conn).expect("restart");
    assert_eq!(oplog_count(&conn), 2, "one entry per row");
    conn.execute_batch(
        "UPDATE sync_oplog SET changed_at = 1000 WHERE row_id = 'c1';
         UPDATE sync_oplog SET changed_at = 5000 WHERE row_id = 'c2';",
    )
    .expect("age the changes");

    write_session(&conn, "acc");
    api.queue_pull_page(page(
        vec![collection_row("c1", 1), collection_row("c2", 2)],
        2,
        false,
    ));
    // The writing catch-up, after the empty pages of the corpus phases.
    cycle(&api, &conn, dir.path()).await.expect("relogin");

    let pushed = take_pushed(&api);
    let summary: Vec<_> = pushed
        .iter()
        .map(|change| (change.row_id.as_str(), change.op.as_str(), change.base_seq))
        .collect();
    assert_eq!(
        summary,
        [
            ("c1", "upsert", 0),
            ("c2", "delete", 0),
            ("doc", "upsert", 0)
        ]
    );
    assert_eq!(pushed[0].payload.as_ref().unwrap()["name"], "Two");
    assert_eq!(pushed[1].changed_at - pushed[0].changed_at, 4_000);
    assert_eq!(pushed[2].payload.as_ref().unwrap()["title"], "Mine");
}

/// Three pending documents, the oldest with an image: a cycle where uploading
/// it fails with `failure`. Returns the result and which documents went out.
async fn cycle_with_a_failing_image(
    failure: MockBlobFailure,
) -> (Result<(), CycleError>, Vec<String>, Connection) {
    let conn = session_db();
    let dir = app_dir();
    let (src, bytes) = image();
    std::fs::write(dir.path().join(&src), &bytes).expect("image");
    insert_document(&conn, "with-image", &[&src]);
    insert_document(&conn, "too-long", &[]);
    conn.execute(
        "UPDATE writing_documents SET title = ?1 WHERE id = 'too-long'",
        ["x".repeat(1_100_000)],
    )
    .expect("long title");
    insert_document(&conn, "plain", &[]);
    for (at, id) in [(1, "with-image"), (2, "too-long"), (3, "plain")] {
        enqueue_document_at_for_test(&conn, id, at).expect("outbox");
    }
    let api = capable_api();
    *api.blob_put_failure.lock().unwrap() = Some(failure);
    let result = cycle(&api, &conn, dir.path()).await;
    let sent = take_pushed(&api).into_iter().map(|c| c.row_id).collect();
    (result, sent, conn)
}

#[tokio::test]
async fn one_document_that_cannot_go_out_does_not_stop_the_others() {
    let (result, sent, conn) = cycle_with_a_failing_image(api_failure(413, "blob_too_large")).await;
    result.expect("the account and the connection are fine");
    assert_eq!(sent, ["plain"]);
    assert!(meta_get_i64(&conn, "last_sync_at").unwrap() > 0);
    assert_eq!(build_status(&conn, SyncState::Idle, None).pending, 2);

    // Storage full is shown, but what needs no upload still goes out.
    let (result, sent, _conn) =
        cycle_with_a_failing_image(api_failure(507, "insufficient_storage")).await;
    assert!(
        matches!(&result, Err(CycleError::Fatal { message }) if message.contains("lleno")),
        "{result:?}"
    );
    assert_eq!(sent, ["plain"]);

    // No connection: nothing else is tried.
    let (result, sent, _conn) =
        cycle_with_a_failing_image(MockBlobFailure::Network("reset".to_string())).await;
    assert!(matches!(result, Err(CycleError::Offline(_))), "{result:?}");
    assert!(sent.is_empty());
}

#[tokio::test]
async fn a_missing_image_does_not_block_the_first_catchup() {
    let conn = session_db();
    let dir = app_dir();
    let (src, bytes) = image();
    // An older copy of the remote document, never known to this account.
    insert_document(&conn, "remote", &[]);
    insert_document(&conn, "mine", &[]);
    let mut remote = document_row("remote", 9, &[]);
    let payload = remote.payload.as_mut().unwrap();
    let sha = hex::encode(Sha256::digest(&bytes));
    payload["content_json"] = content(&[&src]);
    payload["attachments_manifest"] = json!({ "state": "validated", "files": [
        { "sha256": sha, "rel_path": src, "size": bytes.len(), "media_type": "image/png" }
    ] });
    let api = capable_api();
    api.queue_pull_page(page(Vec::new(), 0, true));
    api.queue_pull_page(page(vec![remote], 9, false));

    cycle(&api, &conn, dir.path()).await.expect("cycle");
    let sent: Vec<_> = take_pushed(&api).into_iter().map(|c| c.row_id).collect();
    assert_eq!(sent, ["mine"], "the remote one is not overwritten");
    assert_eq!(build_status(&conn, SyncState::Idle, None).pending, 1);

    // Still so on later cycles, until the image is there.
    cycle(&api, &conn, dir.path()).await.expect("cycle");
    assert!(take_pushed(&api).is_empty());
    assert_eq!(title(&conn, "remote"), "Local");
    api.put_blob_bytes(&sha, bytes);
    cycle(&api, &conn, dir.path()).await.expect("cycle");
    assert_eq!(title(&conn, "remote"), "Remoto");
    assert_eq!(build_status(&conn, SyncState::Idle, None).pending, 0);
}

/// The stored server version of a row, 0 when this device believes none.
fn version(conn: &Connection, table: &str, id: &str) -> i64 {
    super::push::base_seq(conn, table, id).expect("version")
}

fn conflicts(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM sync_conflicts", [], |row| row.get(0))
        .expect("conflicts")
}

/// S7: freed by any device, the library goes up again, files included and only
/// once, when everything syncs again. Writings and unsent changes keep theirs.
#[tokio::test]
async fn a_freed_library_goes_up_again_with_everything() {
    let conn = session_db();
    let dir = app_dir();
    let api = capable_api();
    *api.account_scope.lock().unwrap() = "all".to_string();
    insert_assets(&conn, dir.path(), &["a1"]);
    insert_document(&conn, "doc", &[]);
    cycle(&api, &conn, dir.path()).await.expect("synced");
    let first = take_pushed(&api);
    assert_eq!(first.len(), 4);
    let document = version(&conn, ENVELOPE_TABLE, "doc");
    assert!(document > 0 && version(&conn, "items", "i1") > 0);

    // Freed while only writings sync: noticed at once, nothing goes out.
    *api.account_scope.lock().unwrap() = "writings".to_string();
    *api.library_generation.lock().unwrap() = 1;
    api.existing_blobs.lock().unwrap().clear();
    api.put_blobs.lock().unwrap().clear();
    conn.execute("UPDATE items SET title = 'Edited' WHERE id = 'i1'", [])
        .expect("unsent edit");
    // The mock server's clock stands still, so the wire times of two changes can
    // coincide: this one happened a minute later.
    conn.execute("UPDATE sync_oplog SET changed_at = changed_at + 60000", [])
        .expect("later");
    cycle(&api, &conn, dir.path()).await.expect("writings");
    assert!(take_pushed(&api).is_empty());
    assert_eq!(version(&conn, "items", "i1"), 0);
    assert_eq!(version(&conn, ENVELOPE_TABLE, "doc"), document);
    assert_eq!(meta_get_i64(&conn, "last_pull_seq").unwrap(), 0);
    assert_eq!(meta_get(&conn, "seeded_account").unwrap(), None);

    *api.account_scope.lock().unwrap() = "all".to_string();
    cycle(&api, &conn, dir.path()).await.expect("all");
    let pushed = take_pushed(&api);
    let ids: Vec<_> = pushed
        .iter()
        .map(|c| (c.row_id.as_str(), c.base_seq))
        .collect();
    assert_eq!(ids, [("a1", 0), ("c1", 0), ("i1", 0)]);
    assert_eq!(api.put_blobs.lock().unwrap().len(), 1, "the file too");
    // The edit also touched its collection (`updated_at`).
    assert_eq!(first[0].row_id, "a1");
    assert_eq!(
        pushed[0].changed_at, first[0].changed_at,
        "what nobody changed since keeps the time the server had"
    );
    assert_ne!(pushed[2].changed_at, first[2].changed_at, "a real edit");

    cycle(&api, &conn, dir.path()).await.expect("again");
    assert!(take_pushed(&api).is_empty(), "only once");
    assert_eq!(conflicts(&conn), 0);

    // A restored server can go back to a lower generation: different is enough.
    *api.library_generation.lock().unwrap() = 0;
    cycle(&api, &conn, dir.path()).await.expect("rewound");
    assert_eq!(take_pushed(&api).len(), 3);
}

/// An archive from before the times were kept: only the order of its versions is
/// known, and it decides. Equal ones are not sent again.
#[tokio::test]
async fn an_upgraded_archive_without_times_keeps_its_newest_versions() {
    let conn = session_db();
    let dir = app_dir();
    let api = capable_api();
    *api.account_scope.lock().unwrap() = "all".to_string();
    for id in ["older-there", "same", "newer-there"] {
        insert_collection(&conn, id);
    }
    cycle(&api, &conn, dir.path()).await.expect("synced");
    take_pushed(&api);
    conn.execute_batch("DROP TABLE sync_row_times; ALTER TABLE sync_oplog DROP COLUMN reupload;")
        .expect("older schema");
    ensure_capture(&conn).expect("upgrade");
    ensure_capture(&conn).expect("again");

    // What another device would send for each: its last known version of the row.
    let claim = |id: &str, by: i64| {
        let mut row = collection_row(id, 100);
        row.changed_at = super::push::UNDATED_MS + version(&conn, "collections", id) + by;
        row
    };
    let rows = vec![
        claim("older-there", -1),
        claim("same", 0),
        claim("newer-there", 1),
    ];
    *api.library_generation.lock().unwrap() = 1;
    api.queue_pull_page(page(rows, 100, false));
    cycle(&api, &conn, dir.path())
        .await
        .expect("after the free");

    let name = |id: &str| -> String {
        conn.query_row("SELECT name FROM collections WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .expect("name")
    };
    assert_eq!(name("older-there"), "C", "ours is newer");
    assert_eq!(name("newer-there"), "Remota");
    let sent: Vec<_> = take_pushed(&api).into_iter().map(|c| c.row_id).collect();
    assert_eq!(sent, ["older-there"]);
    assert_eq!(oplog_count(&conn), 0);
}

/// A file that was still to be downloaded when the library was freed waits for
/// another device to send it again; it is not an error.
#[tokio::test]
async fn a_download_pending_at_the_free_waits_without_an_error() {
    let conn = session_db();
    meta_set(&conn, "seeded_account", "acc").unwrap();
    let dir = app_dir();
    let api = capable_api();
    *api.account_scope.lock().unwrap() = "all".to_string();
    let bytes = b"remote file".to_vec();
    let sha = hex::encode(Sha256::digest(&bytes));
    insert_collection(&conn, "c1");
    conn.execute_batch(
        "INSERT INTO items(id, title, collection_id, created_at, updated_at)
           VALUES ('i1', 'T', 'c1', 1, 1);
         INSERT INTO assets(id, item_id, path, type, size, created_at)
           VALUES ('a1', 'i1', 'assets/remote.pdf', 'document', 11, 1);
         DELETE FROM sync_oplog;
         INSERT INTO sync_row_versions(table_name, row_id, server_seq)
           VALUES ('assets', 'a1', 5), ('items', 'i1', 4), ('collections', 'c1', 3);",
    )
    .expect("synced rows");
    conn.execute(
        "INSERT INTO sync_pending_blobs(asset_id, sha256, rel_path, size, retry_count)
         VALUES ('a1', ?1, 'assets/remote.pdf', 11, 50)",
        [&sha],
    )
    .expect("pending download");

    *api.library_generation.lock().unwrap() = 1;
    for _ in 0..3 {
        cycle(&api, &conn, dir.path()).await.expect("cycle");
    }
    assert_eq!(conflicts(&conn), 0);
    let sent: Vec<_> = take_pushed(&api).into_iter().map(|c| c.row_id).collect();
    assert_eq!(sent, ["c1", "i1"], "the row waits for its file");

    api.put_blob_bytes(&sha, bytes);
    cycle(&api, &conn, dir.path()).await.expect("cycle");
    assert!(dir.path().join("assets/remote.pdf").is_file());
    let sent: Vec<_> = take_pushed(&api).into_iter().map(|c| c.row_id).collect();
    assert_eq!(sent, ["a1"]);
}

/// Everything else that says "the server has it" goes; what is ours stays.
#[test]
fn forgetting_the_library_keeps_what_is_local() {
    let conn = session_db();
    conn.execute_batch(
        r#"INSERT INTO sync_meta(key, value) VALUES
             ('research_catchup_epoch', 'mock-epoch'), ('research_pull_cursor', '{}'),
             ('research_receive:up', '{"deleted":false}'),
             ('research_receive:gone', '{"deleted":true}'),
             ('research_outbox:job', '{}'), ('writing_outbox:doc', '{}'),
             ('writing_pull_cursor', '{}'), ('writing_foreign_collections:doc', '[]'),
             ('derived_catchup_epoch', 'mock-epoch');
           INSERT INTO sync_pending_rows(table_name, row_id, server_seq, deleted, changed_at, device_id)
             VALUES ('items', 'parked', 1, 0, 1, 'd'), ('items', 'dead', 2, 1, 1, 'd');
           INSERT INTO sync_topic_aliases(remote_id, local_id) VALUES ('r', 'l');
           INSERT INTO sync_blob_index(asset_id, sha256, size, file_mtime_ms, uploaded)
             VALUES ('a', 'h', 1, 1, 1);
           INSERT INTO sync_oplog(table_name, row_id, op, changed_at) VALUES ('items', 'i', 'D', 9);"#,
    )
    .expect("state");

    forget_library(&conn).expect("forget");

    for key in [
        "research_catchup_epoch",
        "research_pull_cursor",
        "research_receive:up",
        "derived_catchup_epoch",
    ] {
        assert_eq!(meta_get(&conn, key).unwrap(), None, "{key}");
    }
    for key in [
        "research_receive:gone",
        "research_outbox:job",
        "writing_outbox:doc",
        "writing_pull_cursor",
        "writing_foreign_collections:doc",
    ] {
        assert!(meta_get(&conn, key).unwrap().is_some(), "{key}");
    }
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).expect("count") };
    assert_eq!(
        count("SELECT COUNT(*) FROM sync_pending_rows WHERE deleted = 0"),
        0
    );
    assert_eq!(
        count("SELECT COUNT(*) FROM sync_pending_rows WHERE deleted = 1"),
        1
    );
    assert_eq!(count("SELECT COUNT(*) FROM sync_topic_aliases"), 0);
    assert_eq!(count("SELECT SUM(uploaded) FROM sync_blob_index"), 0);
    assert_eq!(
        count("SELECT COUNT(*) FROM sync_oplog WHERE changed_at = 9"),
        1
    );
}

/// S5: only "Solo escritos" asks for writings alone. The cursor it leaves says
/// nothing about the library, which arrives whole after switching.
#[tokio::test]
async fn the_cheap_pull_never_hides_the_library() {
    let conn = session_db();
    meta_set(&conn, "seeded_account", "acc").unwrap();
    let dir = app_dir();
    let api = capable_api();
    api.queue_pull_page(page(Vec::new(), 0, true));
    api.queue_pull_page(page(vec![document_row("doc", 9, &[])], 50, false));
    cycle(&api, &conn, dir.path()).await.expect("writings");
    let cheap = *api.writings_only_pull_calls.lock().unwrap();
    assert!(cheap > 0);
    assert_eq!(cheap, *api.writing_capability_pull_calls.lock().unwrap());
    assert!(exists(&conn, "writing_documents", "doc"));
    assert_eq!(meta_get_i64(&conn, "last_pull_seq").unwrap(), CURSOR);

    *api.account_scope.lock().unwrap() = "all".to_string();
    api.queue_pull_page(page(vec![collection_row("c-remote", 20)], 50, false));
    cycle(&api, &conn, dir.path()).await.expect("all");
    assert!(
        exists(&conn, "collections", "c-remote"),
        "below that cursor"
    );
    assert_eq!(*api.writings_only_pull_calls.lock().unwrap(), cheap);
}

/// A device whose c1, c2... synced with everything. Returns the time the server
/// has for c1.
async fn synced_collections(api: &MockSyncApi, dir: &Path, ids: &[&str]) -> (Connection, i64) {
    let conn = session_db();
    *api.account_scope.lock().unwrap() = "all".to_string();
    for id in ids {
        insert_collection(&conn, id);
    }
    cycle(api, &conn, dir).await.expect("synced");
    let time = take_pushed(api)[0].changed_at;
    (conn, time)
}

/// c1 as another device would send it, `by` milliseconds from `time`.
fn c1_at(time: i64, by: i64) -> PullRow {
    let mut row = collection_row("c1", 100);
    row.changed_at = time + by;
    row
}

fn c1_name(conn: &Connection) -> Option<String> {
    use rusqlite::OptionalExtension;
    conn.query_row("SELECT name FROM collections WHERE id = 'c1'", [], |row| {
        row.get(0)
    })
    .optional()
    .expect("c1")
}

/// B1: the newest version is here, but this device forgot what the server had
/// before the library was freed. A device that was behind sent its old c1 first.
#[tokio::test]
async fn b1_the_newest_version_survives_a_relogin_a_resync_or_a_new_epoch() {
    for case in ["relogin", "resync", "epoch"] {
        let dir = app_dir();
        let mut api = capable_api();
        let (conn, time) = synced_collections(&api, dir.path(), &["c1"]).await;
        let mut older = page(vec![c1_at(time, -1)], 100, false);
        match case {
            "relogin" => {
                clear_sync_state(&conn).expect("logout");
                write_session(&conn, "acc");
            }
            "resync" => reset_for_reconciliation(&conn, "").expect("resync"),
            _ => {
                api.server_epoch = "epoch-2".to_string();
                older.server_epoch = "epoch-2".to_string();
            }
        }
        *api.library_generation.lock().unwrap() = 1;
        api.queue_pull_page(older);
        cycle(&api, &conn, dir.path()).await.expect(case);

        assert_eq!(c1_name(&conn).as_deref(), Some("C"), "{case}");
        let pushed = take_pushed(&api);
        assert_eq!(pushed.len(), 1, "{case}");
        assert_eq!(pushed[0].changed_at, time, "{case}: with its own time");
        assert_eq!(conflicts(&conn), 0, "{case}");
    }
}

/// Without a free too: a server restored to an older copy gets the newer version
/// back instead of overwriting it.
#[tokio::test]
async fn an_older_server_copy_does_not_overwrite_after_a_resync() {
    let dir = app_dir();
    let api = capable_api();
    let (conn, time) = synced_collections(&api, dir.path(), &["c1"]).await;
    reset_for_reconciliation(&conn, "").expect("resync");
    api.queue_pull_page(page(vec![c1_at(time, -1)], 100, false));
    for _ in 0..2 {
        cycle(&api, &conn, dir.path()).await.expect("cycle");
    }
    assert_eq!(c1_name(&conn).as_deref(), Some("C"));
    let pushed = take_pushed(&api);
    assert_eq!(pushed.len(), 1);
    assert_eq!(pushed[0].changed_at, time);
}

/// B2: a change another device made earlier and sent only after the free loses
/// against the version synced later, be it an edit or a delete.
#[tokio::test]
async fn b2_an_older_unsent_change_does_not_beat_a_newer_synced_version() {
    for deleted in [false, true] {
        let dir = app_dir();
        let api = capable_api();
        let (conn, time) = synced_collections(&api, dir.path(), &["c1"]).await;
        let mut january = c1_at(time, -1000);
        january.deleted = deleted;
        if deleted {
            january.payload = None;
        }
        *api.library_generation.lock().unwrap() = 1;
        api.queue_pull_page(page(vec![january], 100, false));
        cycle(&api, &conn, dir.path())
            .await
            .expect("after the free");
        assert_eq!(c1_name(&conn).as_deref(), Some("C"), "deleted: {deleted}");
        assert_eq!(take_pushed(&api)[0].changed_at, time);
    }
}

/// The server keeps deletes after a free: a device that was behind learns them
/// instead of sending the row again. A newer version is adopted too.
#[tokio::test]
async fn a_newer_delete_or_version_beats_what_this_device_would_send_again() {
    for deleted in [false, true] {
        let dir = app_dir();
        let api = capable_api();
        let (conn, time) = synced_collections(&api, dir.path(), &["c1"]).await;
        let mut newer = c1_at(time, 1);
        newer.deleted = deleted;
        if deleted {
            newer.payload = None;
        }
        *api.library_generation.lock().unwrap() = 1;
        api.queue_pull_page(page(vec![newer], 100, false));
        cycle(&api, &conn, dir.path())
            .await
            .expect("after the free");
        let expected = (!deleted).then_some("Remota");
        assert_eq!(c1_name(&conn).as_deref(), expected);
        assert!(take_pushed(&api).is_empty());
        assert_eq!(oplog_count(&conn), 0);
    }
}

/// The times belong to the account, like the changes it never pushed.
#[tokio::test]
async fn another_account_does_not_inherit_the_times() {
    let dir = app_dir();
    let api = capable_api();
    let (conn, time) = synced_collections(&api, dir.path(), &["c1"]).await;
    clear_sync_state(&conn).expect("logout");
    write_session(&conn, "other");
    cycle(&api, &conn, dir.path()).await.expect("other account");
    let pushed = take_pushed(&api);
    assert_eq!(pushed.len(), 1);
    assert_ne!(pushed[0].changed_at, time);
    assert!(pushed[0].changed_at < 0, "undated");
}

/// B3: the server has the rows but lost the files (they were freed while the
/// first upload was still going). They go up alone, once.
#[tokio::test]
async fn b3_files_the_server_lost_go_up_without_their_rows() {
    let conn = session_db();
    let dir = app_dir();
    let api = capable_api();
    *api.account_scope.lock().unwrap() = "all".to_string();
    insert_assets(&conn, dir.path(), &["a1", "a2"]);
    cycle(&api, &conn, dir.path()).await.expect("synced");
    take_pushed(&api);
    let events = |api: &MockSyncApi| std::mem::take(&mut *api.blob_events.lock().unwrap()).len();
    events(&api);
    cycle(&api, &conn, dir.path()).await.expect("quiet");
    assert_eq!(events(&api), 0, "nothing to confirm costs nothing");

    // What a full pull after the free leaves: rows known, uploads unconfirmed.
    // "Re-verificar archivos" leaves the same.
    super::blobs::reverify_all_blobs(&conn).expect("unconfirmed");
    api.existing_blobs.lock().unwrap().clear();
    api.put_blobs.lock().unwrap().clear();
    cycle(&api, &conn, dir.path()).await.expect("files");
    assert_eq!(api.put_blobs.lock().unwrap().len(), 2);
    assert!(take_pushed(&api).is_empty(), "no row goes again");
    events(&api);
    cycle(&api, &conn, dir.path()).await.expect("quiet");
    assert_eq!(events(&api), 0);

    // Never with writings only.
    super::blobs::reverify_all_blobs(&conn).expect("unconfirmed");
    *api.account_scope.lock().unwrap() = "writings".to_string();
    cycle(&api, &conn, dir.path()).await.expect("writings");
    assert_eq!(events(&api), 0);
}

/// One file the server refuses does not stop the check of the others nor the cycle.
#[tokio::test]
async fn a_refused_file_does_not_stop_the_file_check() {
    let conn = session_db();
    let dir = app_dir();
    let api = capable_api();
    *api.account_scope.lock().unwrap() = "all".to_string();
    insert_assets(&conn, dir.path(), &["a1", "a2"]);
    cycle(&api, &conn, dir.path()).await.expect("synced");
    super::blobs::reverify_all_blobs(&conn).expect("unconfirmed");
    api.existing_blobs.lock().unwrap().clear();
    api.blob_events.lock().unwrap().clear();
    *api.blob_put_failure.lock().unwrap() = Some(api_failure(422, "hash_mismatch"));

    cycle(&api, &conn, dir.path()).await.expect("still synced");
    let puts = |api: &MockSyncApi| {
        let events = std::mem::take(&mut *api.blob_events.lock().unwrap());
        events
            .iter()
            .filter(|e| format!("{e:?}").to_lowercase().contains("put"))
            .count()
    };
    assert_eq!(puts(&api), 2, "both were tried");

    // They are tried again, and go up once the server takes them.
    *api.blob_put_failure.lock().unwrap() = None;
    cycle(&api, &conn, dir.path()).await.expect("again");
    assert_eq!(puts(&api), 2);
}

#[tokio::test]
async fn a_downloaded_file_counts_as_confirmed() {
    let conn = session_db();
    meta_set(&conn, "seeded_account", "acc").unwrap();
    let dir = app_dir();
    let api = capable_api();
    *api.account_scope.lock().unwrap() = "all".to_string();
    let bytes = b"remote file".to_vec();
    let sha = hex::encode(Sha256::digest(&bytes));
    let item = json!({ "id": "i1", "title": "T", "collection_id": "c1",
        "created_at": 1, "updated_at": 1 });
    let asset = json!({ "id": "a1", "item_id": "i1", "type": "document", "created_at": 1,
        "rel_path": "assets/remote.pdf", "sha256": sha, "size": bytes.len() });
    api.put_blob_bytes(&sha, bytes);
    api.queue_pull_page(page(
        vec![
            collection_row("c1", 11),
            row("items", "i1", 12, item),
            row("assets", "a1", 13, asset),
        ],
        13,
        false,
    ));
    cycle(&api, &conn, dir.path()).await.expect("download");
    assert!(dir.path().join("assets/remote.pdf").is_file());
    api.blob_events.lock().unwrap().clear();
    cycle(&api, &conn, dir.path()).await.expect("quiet");
    assert!(api.blob_events.lock().unwrap().is_empty());
}

/// M1: an older server answers `lww_lost` when two devices send the same library
/// again. That is no conflict; a real edit that loses still is.
#[tokio::test]
async fn m1_sending_the_library_again_logs_no_conflicts() {
    let dir = app_dir();
    let mut api = capable_api();
    let (conn, _) = synced_collections(&api, dir.path(), &["c1", "c2"]).await;
    conn.execute("UPDATE collections SET name = 'Mine' WHERE id = 'c2'", [])
        .expect("real edit");
    *api.library_generation.lock().unwrap() = 1;
    api.result_status = "lww_lost".to_string();
    cycle(&api, &conn, dir.path()).await.expect("again");
    assert_eq!(take_pushed(&api).len(), 2);
    let lost: String = conn
        .query_row("SELECT row_id FROM sync_conflicts", [], |row| row.get(0))
        .expect("exactly the edit");
    assert_eq!(lost, "c2");
}

/// The texts of an asset wait with it: another device drops a text whose asset
/// it never saw.
#[tokio::test]
async fn the_texts_of_an_asset_wait_for_its_file_too() {
    let conn = session_db();
    let dir = app_dir();
    let api = capable_api();
    *api.account_scope.lock().unwrap() = "all".to_string();
    insert_assets(&conn, dir.path(), &["a1", "a2"]);
    conn.execute_batch(
        "UPDATE assets SET parent_asset_id = 'a1', page_number = 1 WHERE id = 'a2';
         INSERT INTO extractions(id, asset_id, text_content, method, created_at)
           VALUES ('e1', 'a1', 'uno', 'ocr', 1), ('e2', 'a2', 'dos', 'ocr', 1);",
    )
    .expect("texts");
    let bytes = std::fs::read(dir.path().join("assets/a1.pdf")).expect("file");
    let sha = hex::encode(Sha256::digest(&bytes));
    std::fs::remove_file(dir.path().join("assets/a1.pdf")).expect("not here yet");
    conn.execute(
        "INSERT INTO sync_pending_blobs(asset_id, sha256, rel_path, size)
         VALUES ('a1', ?1, 'assets/a1.pdf', ?2)",
        rusqlite::params![sha, bytes.len() as i64],
    )
    .expect("pending download");

    cycle(&api, &conn, dir.path()).await.expect("waiting");
    let sent: Vec<_> = take_pushed(&api).into_iter().map(|c| c.row_id).collect();
    assert_eq!(sent, ["c1", "i1"]);

    api.put_blob_bytes(&sha, bytes);
    cycle(&api, &conn, dir.path()).await.expect("arrived");
    let mut sent: Vec<_> = take_pushed(&api).into_iter().map(|c| c.row_id).collect();
    sent.sort();
    assert_eq!(sent, ["a1", "a2", "e1", "e2"]);
}

/// S11: what the free dialog asks before removing the cloud copy.
#[tokio::test]
async fn the_missing_part_of_the_library_is_known_before_freeing() {
    use super::commands::library_missing;
    let dir = app_dir();
    let db_path = dir.path().join("archive.sqlite");
    let conn = file_db(&db_path);
    let api = capable_api();
    let missing = |answer: super::commands::MissingLibrary| (answer.files, answer.complete);

    // Never downloaded here, and the server has rows: incomplete. Only deletes,
    // or nothing: there is nothing to miss.
    api.queue_pull_page(page(vec![collection_row("c1", 5)], 5, false));
    assert_eq!(
        missing(library_missing(&api, "tok", db_path.clone()).await.unwrap()),
        (0, false)
    );
    let mut gone = collection_row("c1", 5);
    gone.deleted = true;
    gone.payload = None;
    api.queue_pull_page(page(vec![gone], 5, false));
    assert_eq!(
        missing(library_missing(&api, "tok", db_path.clone()).await.unwrap()),
        (0, true)
    );

    // A complete cycle, then writings only.
    *api.account_scope.lock().unwrap() = "all".to_string();
    cycle(&api, &conn, dir.path()).await.expect("all");
    *api.account_scope.lock().unwrap() = "writings".to_string();
    cycle(&api, &conn, dir.path()).await.expect("writings");
    conn.execute_batch(
        "INSERT INTO sync_pending_blobs(asset_id, sha256, rel_path, size)
           VALUES ('a', 'h', 'assets/x', 1);
         INSERT INTO sync_web_pending_blobs(capture_id, role, sha256, rel_path, size)
           VALUES ('w', 'file', 'h', 'web/x', 1);",
    )
    .expect("pending files");
    assert_eq!(
        missing(library_missing(&api, "tok", db_path.clone()).await.unwrap()),
        (2, true)
    );

    // Parked rows, or a cycle stopped halfway by the scope: incomplete.
    conn.execute_batch(
        "INSERT INTO sync_pending_rows(table_name, row_id, server_seq, deleted, changed_at, device_id)
           VALUES ('items', 'i', 1, 0, 1, 'd');",
    )
    .expect("parked");
    api.queue_pull_page(page(vec![collection_row("c1", 5)], 5, false));
    assert_eq!(
        missing(library_missing(&api, "tok", db_path.clone()).await.unwrap()),
        (2, false)
    );
    conn.execute_batch("DELETE FROM sync_pending_rows; DELETE FROM sync_pending_blobs; DELETE FROM sync_web_pending_blobs;")
        .expect("settled");

    insert_assets(&conn, dir.path(), &["a1"]);
    *api.account_scope.lock().unwrap() = "all".to_string();
    let switch_path = db_path.clone();
    *api.on_blob_put.lock().unwrap() = Some(Box::new(move || {
        let settings = Connection::open(&switch_path).expect("settings connection");
        meta_set(&settings, "sync_scope", "writings").expect("switch");
    }));
    cycle(&api, &conn, dir.path()).await.expect("stopped");
    api.queue_pull_page(page(vec![collection_row("c1", 5)], 5, false));
    assert_eq!(
        missing(library_missing(&api, "tok", db_path.clone()).await.unwrap()),
        (0, false)
    );
}

/// The engine never works on tables of an older version: it upgrades them itself,
/// and while it cannot, no cycle runs and the server's rows wait.
#[tokio::test]
async fn a_cycle_upgrades_the_schema_or_does_not_run() {
    let conn = session_db();
    let dir = app_dir();
    let api = capable_api();
    *api.account_scope.lock().unwrap() = "all".to_string();
    conn.execute_batch(
        "DROP TABLE sync_row_times;
         DROP TABLE sync_oplog;
         CREATE VIEW sync_oplog AS SELECT 1 AS seq;",
    )
    .expect("a table that cannot be upgraded");
    api.queue_pull_page(page(vec![collection_row("c1", 20)], 20, false));
    for _ in 0..2 {
        let error = cycle(&api, &conn, dir.path()).await.expect_err("no cycle");
        assert!(matches!(error, CycleError::Fatal { .. }), "got {error:?}");
    }
    assert_eq!(*api.plain_pull_calls.lock().unwrap(), 0);
    assert_eq!(meta_get_i64(&conn, "last_pull_seq").unwrap(), CURSOR);

    conn.execute_batch("DROP VIEW sync_oplog;").expect("fixed");
    cycle(&api, &conn, dir.path()).await.expect("upgraded");
    assert!(exists(&conn, "collections", "c1"));
    assert_eq!(conflicts(&conn), 0);
}

/// Whatever the cause, a missing sync table fails the page: its rows stay on the
/// server's side of the cursor instead of being skipped.
#[test]
fn a_missing_table_never_moves_the_cursor() {
    let conn = session_db();
    conn.execute_batch("DROP TABLE sync_row_times;")
        .expect("old");
    let dir = app_dir();
    let mut ctx = super::apply::ApplyContext::new(dir.path());
    super::apply::apply_page(&conn, &mut ctx, &[collection_row("c1", 20)], 20)
        .expect_err("the page fails");
    assert_eq!(meta_get_i64(&conn, "last_pull_seq").unwrap(), CURSOR);
    assert_eq!(conflicts(&conn), 0);
}

/// The previous app version synced in between and wrote no times: a time that is
/// not the one of the held version is not used.
#[tokio::test]
async fn a_time_of_another_version_is_ignored() {
    let dir = app_dir();
    let api = capable_api();
    let (conn, time) = synced_collections(&api, dir.path(), &["c1"]).await;
    conn.execute(
        "UPDATE sync_row_versions SET server_seq = 40 WHERE row_id = 'c1'",
        [],
    )
    .expect("a version without its time");
    // Another device that knows an older version, also without its time.
    let older = c1_at(super::push::UNDATED_MS, 39);
    *api.library_generation.lock().unwrap() = 1;
    api.queue_pull_page(page(vec![older], 100, false));
    cycle(&api, &conn, dir.path())
        .await
        .expect("after the free");
    assert_eq!(c1_name(&conn).as_deref(), Some("C"));
    let pushed = take_pushed(&api);
    assert_eq!(pushed[0].changed_at, super::push::UNDATED_MS + 40);
    assert_ne!(pushed[0].changed_at, time);
}

/// S11: a finished download gets old. What other devices sent since counts; what
/// this one sent does not.
#[tokio::test]
async fn rows_sent_by_others_since_the_last_sync_count_as_missing() {
    use super::commands::library_missing;
    let dir = app_dir();
    let db_path = dir.path().join("archive.sqlite");
    let conn = file_db(&db_path);
    let api = capable_api();
    *api.account_scope.lock().unwrap() = "all".to_string();
    insert_collection(&conn, "c1");
    cycle(&api, &conn, dir.path()).await.expect("all");
    let complete = || async {
        let answer = library_missing(&api, "tok", db_path.clone()).await;
        answer.expect("answer").complete
    };
    assert!(complete().await);

    let echo = collection_row("c1", version(&conn, "collections", "c1"));
    api.queue_pull_page(page(vec![echo.clone()], 100, false));
    assert!(complete().await, "our own row");
    api.queue_pull_page(page(vec![echo, collection_row("c2", 90)], 100, false));
    assert!(!complete().await);

    api.set_cursor_ahead(1);
    assert!(!complete().await, "the server did not answer");
}

/// A full account is shown as such, not as a missing connection, both when a file
/// goes up with its row and when it goes up alone.
#[tokio::test]
async fn a_full_server_is_not_a_missing_connection() {
    let conn = session_db();
    let dir = app_dir();
    let api = capable_api();
    *api.account_scope.lock().unwrap() = "all".to_string();
    insert_assets(&conn, dir.path(), &["a1"]);
    let full = || Some(api_failure(507, "insufficient_storage"));
    *api.blob_put_failure.lock().unwrap() = full();
    cycle(&api, &conn, dir.path()).await.expect("with its row");
    assert_eq!(left_out(&conn), Some((1, 2)));
    *api.blob_put_failure.lock().unwrap() = None;
    cycle(&api, &conn, dir.path()).await.expect("synced");
    assert_eq!(left_out(&conn), None);

    super::blobs::reverify_all_blobs(&conn).expect("unconfirmed");
    api.existing_blobs.lock().unwrap().clear();
    *api.blob_put_failure.lock().unwrap() = full();
    cycle(&api, &conn, dir.path()).await.expect("alone");
    assert_eq!(left_out(&conn), Some((1, 2)));
    *api.blob_put_failure.lock().unwrap() = Some(MockBlobFailure::Network("reset".to_string()));
    let result = cycle(&api, &conn, dir.path()).await;
    assert!(matches!(result, Err(CycleError::Offline(_))), "{result:?}");
}

/// The files and bytes the status says did not fit.
fn left_out(conn: &Connection) -> Option<(i64, i64)> {
    let status = build_status(conn, SyncState::Idle, None);
    status
        .storage_full
        .map(|notice| (notice.files, notice.bytes))
}

/// One notice for the whole cycle: the pushes (here two, the second one because
/// the server shows it takes web captures) and the check of files without a row
/// to send. A file the server already has is not counted, whatever its size.
#[tokio::test]
async fn the_full_account_notice_covers_the_pushes_and_the_file_check() {
    let conn = session_db();
    let dir = app_dir();
    let api = capable_api();
    *api.account_scope.lock().unwrap() = "all".to_string();
    insert_assets(&conn, dir.path(), &["lost", "there-already"]);
    cycle(&api, &conn, dir.path()).await.expect("synced");
    take_pushed(&api);
    super::blobs::reverify_all_blobs(&conn).expect("unconfirmed");
    let lost = hex::encode(Sha256::digest(b"lost"));
    api.existing_blobs.lock().unwrap().remove(&lost);

    std::fs::write(dir.path().join("assets/new.pdf"), b"new").expect("file");
    conn.execute_batch(
        "INSERT INTO assets(id, item_id, path, type, size, created_at)
           VALUES ('new', 'i1', 'assets/new.pdf', 'document', 3, 1);
         INSERT INTO extractions(id, asset_id, text_content, method, created_at)
           VALUES ('text', 'new', 'uno', 'ocr', 1);",
    )
    .expect("new asset");
    api.server_capabilities
        .lock()
        .unwrap()
        .push("web-capture-v1".to_string());
    api.blob_events.lock().unwrap().clear();
    *api.blob_put_failure.lock().unwrap() = Some(api_failure(507, "insufficient_storage"));
    cycle(&api, &conn, dir.path()).await.expect("goes on");

    assert_eq!(left_out(&conn), Some((2, 7)), "new and lost, once each");
    let events = std::mem::take(&mut *api.blob_events.lock().unwrap());
    let puts = events
        .iter()
        .filter(|event| matches!(event, super::test_support::MockBlobEvent::Put(..)))
        .count();
    assert_eq!(puts, 1, "a file at least as big is not tried");
    assert!(
        take_pushed(&api).iter().all(|c| c.row_id != "text"),
        "a text waits with its asset"
    );

    *api.blob_put_failure.lock().unwrap() = None;
    cycle(&api, &conn, dir.path()).await.expect("room again");
    assert_eq!(left_out(&conn), None);
    let mut sent: Vec<_> = take_pushed(&api).into_iter().map(|c| c.row_id).collect();
    sent.sort();
    assert!(sent.contains(&"new".to_string()) && sent.contains(&"text".to_string()));
}

/// With writings only the library's files are nobody's concern, and the notice
/// does not come back as it was.
#[tokio::test]
async fn the_full_account_notice_belongs_to_the_library() {
    let conn = session_db();
    let dir = app_dir();
    let api = capable_api();
    *api.account_scope.lock().unwrap() = "all".to_string();
    insert_assets(&conn, dir.path(), &["a1"]);
    *api.blob_put_failure.lock().unwrap() = Some(api_failure(507, "insufficient_storage"));
    cycle(&api, &conn, dir.path()).await.expect("full");
    assert_eq!(left_out(&conn), Some((1, 2)));

    meta_set(&conn, "sync_scope", "writings").unwrap();
    assert_eq!(left_out(&conn), None, "hidden at once");
    *api.account_scope.lock().unwrap() = "writings".to_string();
    cycle(&api, &conn, dir.path()).await.expect("writings");
    meta_set(&conn, "sync_scope", "all").unwrap();
    assert_eq!(left_out(&conn), None, "nothing old after switching");

    *api.account_scope.lock().unwrap() = "all".to_string();
    cycle(&api, &conn, dir.path()).await.expect("full");
    assert_eq!(left_out(&conn), Some((1, 2)));
    forget_library(&conn).expect("freed");
    assert_eq!(left_out(&conn), None);
}
