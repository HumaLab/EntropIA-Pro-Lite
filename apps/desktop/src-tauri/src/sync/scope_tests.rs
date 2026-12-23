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
use super::http::{HealthLimits, PullResponse, PullRow, WRITING_ENVELOPE_V1_CAPABILITY};
use super::pull::reset_for_reconciliation;
use super::push::{coalesce_ops, compact_oplog, snapshot_oplog};
use super::schema::ensure_sync_schema;
use super::session::{
    clear_sync_state, meta_delete, meta_get, meta_get_i64, meta_set, write_sync_session,
};
use super::test_support::{
    new_synced_test_db, oplog_count, oplog_count_for, set_session_with_capture, MockBlobFailure,
    MockSyncApi, SCHEMA_FIXTURE,
};
use crate::writing::sync_capture::{enqueue_document, outbox_entries, ENVELOPE_TABLE};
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

/// A document with one image, and an API where `fail` breaks one endpoint: the
/// error of a cycle with writings only. With everything the same cycle succeeds.
async fn failing_cycle(fail: impl Fn(&MockSyncApi)) -> CycleError {
    let conn = session_db();
    meta_set(&conn, "seeded_account", "acc").unwrap();
    let dir = app_dir();
    let mut bytes = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
    bytes.extend_from_slice(b"image");
    let src = format!("writing-images/{}.png", hex::encode(Sha256::digest(&bytes)));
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
        if logout {
            clear_sync_state(&conn).expect("logout");
        }
        write_session(&conn, "other");
        assert_eq!(oplog_count(&conn), 0, "logout: {logout}");
        assert_eq!(meta_get(&conn, "oplog_account").unwrap(), None);
        assert_eq!(meta_get(&conn, "research_outbox:job-1").unwrap(), None);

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
