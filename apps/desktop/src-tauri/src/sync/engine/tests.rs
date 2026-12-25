//! Engine tests (DESIGN §3.1, §11, PROTOCOL flow): the gate, single-flight
//! coalescing, fresh schema_tag reads, the state-machine error mapping, the
//! status payload shape, and an end-to-end cycle against the in-memory mock.
//!
//! These exercise the engine's PURE pieces and the `run_cycle` orchestration
//! without an `AppHandle` (the cycle takes a logging sink, not a handle) and
//! without the OS keyring (the token is a plain argument), so they run in CI with
//! no server and no credential store.

use super::*;
use crate::sync::capture::ensure_capture;
use crate::sync::http::{HealthLimits, PullResponse, PullRow};
use crate::sync::session::{meta_get_i64, meta_set};
use crate::sync::test_support::{new_synced_test_db, MockBlobEvent, MockBlobFailure, MockSyncApi};

use rusqlite::Connection;
use serde_json::json;

const TEST_ACCOUNT: &str = "mock-account";

/// A captured, logged-in session DB ready for the engine: triggers installed,
/// capture on, session meta populated. Capture/session opens the engine gate.
fn engine_session_db() -> Connection {
    let conn = new_synced_test_db();
    ensure_capture(&conn).expect("ensure capture");
    crate::sync::test_support::set_session_with_capture(&conn);
    meta_set(&conn, "account_id", TEST_ACCOUNT).unwrap();
    meta_set(&conn, "server_url", "https://sync.test").unwrap();
    // Pretend a previous account was already seeded so the cycle does not run the
    // up-front full pull (tests that want seeding clear this).
    meta_set(&conn, "seeded_account", TEST_ACCOUNT).unwrap();
    conn
}

fn tmp_app_dir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("assets")).expect("assets dir");
    dir
}

/// A no-op warn sink for the cycle.
fn no_warn() -> impl Fn(String) + Sync {
    |_| {}
}

fn seed_collection(conn: &Connection) {
    conn.execute(
        "INSERT INTO collections(id,name,created_at,updated_at) VALUES('c1','C',1,1)",
        [],
    )
    .expect("seed collection");
    conn.execute_batch("DELETE FROM sync_oplog;")
        .expect("clear oplog after seed");
}

// --------------------------------------------------------------------------
// Gate (DESIGN §3.1)
// --------------------------------------------------------------------------

#[test]
fn gate_closed_without_capture_or_session() {
    // Fresh sync schema, NO triggers_version and NO device_id → gate closed.
    let conn = new_synced_test_db();
    assert!(
        !is_gated_open(&conn),
        "gate must be closed before capture/session"
    );

    // Capture only (triggers_version set by ensure_capture) but no session.
    ensure_capture(&conn).expect("ensure capture");
    assert!(
        !is_gated_open(&conn),
        "capture alone must not open the gate (no session)"
    );

    // Session only, no capture.
    let conn2 = new_synced_test_db();
    meta_set(&conn2, "device_id", "dev-1").unwrap();
    assert!(
        !is_gated_open(&conn2),
        "session alone must not open the gate (no capture)"
    );
}

#[test]
fn gate_open_with_capture_and_session() {
    let conn = engine_session_db();
    assert!(is_gated_open(&conn), "capture + session opens the gate");
}

#[test]
fn decide_token_branch_present_token_returns_token_without_side_effects() {
    let conn = engine_session_db();
    let original_device = meta_get(&conn, "device_id").unwrap();
    let original_account = meta_get(&conn, "account_id").unwrap();

    let branch = decide_token_branch(
        Ok(Some("device-token".to_string())),
        &conn,
        |state, message| panic!("present token must not publish status: {state:?} {message:?}"),
        |msg| panic!("present token must not warn: {msg}"),
    );

    match branch {
        TokenBranch::UseToken(token) => assert_eq!(token, "device-token"),
        TokenBranch::Handled => panic!("present token must proceed to the sync cycle"),
    }
    assert_eq!(meta_get(&conn, "device_id").unwrap(), original_device);
    assert_eq!(meta_get(&conn, "account_id").unwrap(), original_account);
}

/// Drives the engine_loop branch seam (`decide_token_branch`) directly with a
/// controlled `Ok(None)` read result. This locks the missing-token contract at
/// the same helper used by `engine_loop`: local state stays intact and a visible
/// reauthentication error is published.
#[test]
fn decide_token_branch_missing_token_preserves_session_and_reports_reauthentication_error() {
    let conn = engine_session_db();
    seed_collection(&conn);
    conn.execute(
        "UPDATE collections SET name = 'Updated' WHERE id = 'c1'",
        [],
    )
    .expect("queue pending change");
    let pending_oplog: i64 = conn
        .query_row("SELECT COUNT(*) FROM sync_oplog", [], |row| row.get(0))
        .expect("count pending oplog entries");
    assert!(is_gated_open(&conn), "session starts with the gate open");

    let mut published = None;
    let branch = decide_token_branch(
        Ok(None),
        &conn,
        |state, message| published = Some((state, message)),
        |_| {},
    );

    assert!(
        matches!(branch, TokenBranch::Handled),
        "Ok(None) must be reported as Handled so engine_loop continues"
    );
    assert!(
        is_gated_open(&conn),
        "missing token must preserve the session gate"
    );
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM sync_oplog", [], |row| row
            .get::<_, i64>(0))
            .expect("count preserved oplog entries"),
        pending_oplog,
        "missing token must not clear pending sync data"
    );

    let (state, message) = published.expect("reauthentication error is published");
    assert_eq!(state, SyncState::Error);
    assert_eq!(
        message.as_deref(),
        Some("Falta el token del dispositivo. Volvé a iniciar sesión.")
    );
}

/// Companion test: a keyring read error (`Err(error)`) must publish
/// `SyncState::Error` with the error message AND leave the existing session
/// state alone — a transient read failure is distinct from a missing token and
/// must not wipe local sync state.
#[test]
fn decide_token_branch_keyring_error_publishes_error_and_preserves_session() {
    let conn = engine_session_db();
    let original_device = meta_get(&conn, "device_id").unwrap();
    let original_account = meta_get(&conn, "account_id").unwrap();
    assert!(
        original_device.is_some() && original_account.is_some(),
        "test setup must start with a populated session"
    );

    let mut published = None;
    let branch = decide_token_branch(
        Err("[sync] failed to read device token: os error".to_string()),
        &conn,
        |state, message| published = Some((state, message)),
        |msg| panic!("warn must NOT be called on Err branch: {msg}"),
    );

    assert!(
        matches!(branch, TokenBranch::Handled),
        "Err must be reported as Handled so engine_loop continues"
    );

    let (state, message) = published.expect("error status is published");
    assert_eq!(state, SyncState::Error);
    assert!(
        message
            .as_deref()
            .map(|m| m.contains("failed to read device token"))
            .unwrap_or(false),
        "error message is forwarded verbatim, got: {message:?}"
    );

    // The Err branch must NOT clear session state — that's the missing-token
    // path; an Err here is a keyring failure, and clearing would lose data on
    // every transient read error.
    assert_eq!(
        meta_get(&conn, "device_id").unwrap(),
        original_device,
        "keyring error leaves existing session state untouched"
    );
    assert_eq!(
        meta_get(&conn, "account_id").unwrap(),
        original_account,
        "keyring error leaves the account metadata untouched"
    );
}

#[tokio::test]
async fn no_cycle_runs_before_gate_opens() {
    // A run_cycle against a DB with NO session must fail fast (no account_id) and
    // never push — proving the engine has nothing to do before the gate opens.
    // (The engine loop itself short-circuits on the gate; here we assert the cycle
    // refuses to proceed without a configured session.)
    let conn = new_synced_test_db();
    ensure_capture(&conn).unwrap();
    assert!(!is_gated_open(&conn));

    let api = MockSyncApi::default();
    let dir = tmp_app_dir();
    let warn = no_warn();
    let result = run_cycle(&api, "tok", &conn, dir.path(), &warn).await;
    assert!(result.is_err(), "cycle must not proceed without a session");
    assert_eq!(
        api.pushed_count(),
        0,
        "nothing pushed before the gate opens"
    );
}

// --------------------------------------------------------------------------
// Fresh schema_tag (DESIGN §3.1)
// --------------------------------------------------------------------------

#[test]
fn read_schema_tag_returns_empty_when_no_migrations() {
    // The fixture concatenates DDL but inserts no _migrations rows.
    let conn = engine_session_db();
    assert_eq!(read_schema_tag(&conn).unwrap(), "");
}

#[test]
fn read_schema_tag_tracks_migrations_head_freshly() {
    let conn = engine_session_db();
    conn.execute(
        "INSERT INTO _migrations(name, applied_at) VALUES('0022_topics', 1)",
        [],
    )
    .unwrap();
    assert_eq!(read_schema_tag(&conn).unwrap(), "0022_topics");

    // Simulate a migration applied while the engine runs: the head moves and a
    // FRESH read reflects it (the engine reads per cycle, never caches).
    conn.execute(
        "INSERT INTO _migrations(name, applied_at) VALUES('0023_sync_ids', 2)",
        [],
    )
    .unwrap();
    assert_eq!(
        read_schema_tag(&conn).unwrap(),
        "0023_sync_ids",
        "schema_tag must reflect the new head on a fresh read"
    );
}

#[test]
fn read_schema_tag_is_the_highest_name_not_the_last_applied() {
    // Branches merged in different orders can apply a lower-numbered migration
    // after a higher one. The server keeps the lexicographic max and answers 426
    // to anything lower, so the client must report the max too, or a device
    // that applied the same set in another order locks itself out.
    let conn = engine_session_db();
    conn.execute(
        "INSERT INTO _migrations(name, applied_at) VALUES('0043_later_number', 1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO _migrations(name, applied_at) VALUES('0039_applied_after', 2)",
        [],
    )
    .unwrap();
    assert_eq!(read_schema_tag(&conn).unwrap(), "0043_later_number");
}

// --------------------------------------------------------------------------
// State-machine error mapping (DESIGN §11)
// --------------------------------------------------------------------------

#[test]
fn classify_network_error_is_offline() {
    match classify_error(SyncError::Network("dns".into())) {
        CycleError::Offline(_) => {}
        other => panic!("network error must map to Offline, got {other:?}"),
    }
}

#[test]
fn classify_426_507_clock_skew_are_fatal_with_specific_messages() {
    let m426 = match classify_error(SyncError::Api {
        status: 426,
        code: "schema_upgrade_required".into(),
        message: "x".into(),
    }) {
        CycleError::Fatal { message } => message,
        other => panic!("426 must be Fatal, got {other:?}"),
    };
    assert!(m426.contains("Actualizá"), "426 → update message: {m426}");

    let m507 = match classify_error(SyncError::Api {
        status: 507,
        code: "insufficient_storage".into(),
        message: "x".into(),
    }) {
        CycleError::Fatal { message } => message,
        other => panic!("507 must be Fatal, got {other:?}"),
    };
    assert!(m507.contains("lleno"), "507 → storage full message: {m507}");

    let skew = match classify_error(SyncError::Api {
        status: 400,
        code: "clock_skew".into(),
        message: "x".into(),
    }) {
        CycleError::Fatal { message } => message,
        other => panic!("clock_skew must be Fatal, got {other:?}"),
    };
    assert!(skew.contains("reloj"), "clock_skew → clock message: {skew}");
}

#[test]
fn classify_account_suspended_and_subscription_expired_are_fatal_with_specific_messages() {
    let suspended = match classify_error(SyncError::Api {
        status: 403,
        code: "account_suspended".into(),
        message: "suspended".into(),
    }) {
        CycleError::Fatal { message } => message,
        other => panic!("account_suspended must be Fatal, got {other:?}"),
    };
    assert!(
        suspended.contains("suspendida"),
        "account_suspended → suspended message: {suspended}"
    );

    let expired = match classify_error(SyncError::Api {
        status: 403,
        code: "subscription_expired".into(),
        message: "expired".into(),
    }) {
        CycleError::Fatal { message } => message,
        other => panic!("subscription_expired must be Fatal, got {other:?}"),
    };
    assert!(
        expired.contains("venció"),
        "subscription_expired → expired message: {expired}"
    );
}

// --------------------------------------------------------------------------
// Status payload shape (DESIGN §11)
// --------------------------------------------------------------------------

#[test]
fn build_status_reports_pending_blobs_and_conflicts() {
    let conn = engine_session_db();
    seed_collection(&conn);
    // Two dirty rows for the same id coalesce to ONE pending; a third distinct id
    // adds another → pending = 2.
    conn.execute_batch(
        "INSERT INTO sync_oplog(table_name,row_id,op,changed_at) VALUES('items','i1','I',1);
         INSERT INTO sync_oplog(table_name,row_id,op,changed_at) VALUES('items','i1','U',2);
         INSERT INTO sync_oplog(table_name,row_id,op,changed_at) VALUES('items','i2','I',3);
         INSERT INTO sync_pending_blobs(asset_id,sha256,rel_path,size) VALUES('a1','h','assets/x',1);
         INSERT INTO sync_conflicts(id,table_name,row_id,reason,created_at,acknowledged)
           VALUES('cf1','items','i1','lww_lost',1,0);
         INSERT INTO sync_conflicts(id,table_name,row_id,reason,created_at,acknowledged)
           VALUES('cf2','items','i2','lww_lost',1,1);
         -- Two own blobs not yet uploaded (100 + 200) and one already uploaded (999):
         -- the preflight estimate must sum only the un-uploaded sizes.
         INSERT INTO sync_blob_index(asset_id,sha256,size,file_mtime_ms,uploaded)
           VALUES('b1','h1',100,1,0);
         INSERT INTO sync_blob_index(asset_id,sha256,size,file_mtime_ms,uploaded)
           VALUES('b2','h2',200,1,0);
         INSERT INTO sync_blob_index(asset_id,sha256,size,file_mtime_ms,uploaded)
           VALUES('b3','h3',999,1,1);",
    )
    .unwrap();
    meta_set(&conn, "last_sync_at", "1700000000000").unwrap();

    let status = build_status(&conn, SyncState::Idle, None);
    assert_eq!(status.state, SyncState::Idle);
    assert_eq!(status.pending, 2, "coalesced distinct (table,row) count");
    assert_eq!(status.blobs_pending, 1);
    assert_eq!(
        status.pending_blob_bytes, 300,
        "only un-uploaded blob sizes (100 + 200) feed the preflight estimate"
    );
    assert_eq!(status.conflicts, 1, "only unacknowledged conflicts counted");
    assert_eq!(status.last_sync_at, Some(1_700_000_000_000));
    assert!(!status.clock_warning, "no offset stored → no warning");

    // Serialized payload shape: lowercase state, omitted message when None.
    let json = serde_json::to_value(&status).unwrap();
    assert_eq!(json["state"], "idle");
    assert!(json.get("message").is_none(), "message omitted when None");
    assert!(json.get("blobs_pending").is_some());
    assert!(json.get("pending_blob_bytes").is_some());
}

#[test]
fn build_status_flags_clock_warning_over_5_min() {
    let conn = engine_session_db();
    meta_set(&conn, "clock_offset_ms", &(6 * 60 * 1000).to_string()).unwrap();
    let status = build_status(&conn, SyncState::Idle, None);
    assert!(
        status.clock_warning,
        "offset > 5 min raises the clock warning"
    );
}

#[test]
fn disabled_status_serializes_lowercase() {
    let json = serde_json::to_value(SyncStatus::disabled()).unwrap();
    assert_eq!(json["state"], "disabled");
}

// --------------------------------------------------------------------------
// Single-flight coalescing (DESIGN §3.1)
// --------------------------------------------------------------------------

#[tokio::test]
async fn two_concurrent_sync_now_coalesce_to_one_pending() {
    // The capacity-1 channel models the single-flight contract: with a run
    // "in flight" (the receiver not yet draining), a burst of SyncNow leaves at
    // most ONE queued — the rest are dropped as redundant.
    let (sender, mut receiver) = mpsc::channel::<SyncRequest>(1);
    let engine = SyncEngine {
        sender: sender.clone(),
        status: Arc::new(Mutex::new(SyncStatus::disabled())),
    };

    // Fire several requests back to back without draining.
    for _ in 0..5 {
        engine.request(SyncRequest::SyncNow);
    }

    // Exactly one is queued (capacity 1); the rest coalesced away.
    let mut received = 0;
    while receiver.try_recv().is_ok() {
        received += 1;
    }
    assert_eq!(
        received, 1,
        "a burst of SyncNow coalesces to one pending run"
    );
}

#[tokio::test]
async fn request_on_closed_channel_is_a_noop() {
    let (sender, receiver) = mpsc::channel::<SyncRequest>(1);
    let engine = SyncEngine {
        sender,
        status: Arc::new(Mutex::new(SyncStatus::disabled())),
    };
    drop(receiver); // Engine task gone.
                    // Must not panic.
    engine.request(SyncRequest::SyncNow);
    engine.shutdown(); // Also a no-op on a closed channel.
}

#[tokio::test]
async fn shutdown_enqueues_a_shutdown_request() {
    let (sender, mut receiver) = mpsc::channel::<SyncRequest>(1);
    let engine = SyncEngine {
        sender,
        status: Arc::new(Mutex::new(SyncStatus::disabled())),
    };
    engine.shutdown();
    assert!(
        matches!(receiver.try_recv(), Ok(SyncRequest::Shutdown)),
        "shutdown() must enqueue a Shutdown request"
    );
}

// --------------------------------------------------------------------------
// End-to-end cycle against the mock (PROTOCOL flow)
// --------------------------------------------------------------------------

#[tokio::test]
async fn cycle_pushes_dirty_rows_and_advances_versions() {
    let conn = engine_session_db();
    seed_collection(&conn);
    // A dirty item to push.
    conn.execute(
        "INSERT INTO items(id,title,collection_id,created_at,updated_at) VALUES('i1','A','c1',1,1)",
        [],
    )
    .unwrap();
    assert!(snapshot_oplog(&conn).unwrap() > 0, "row is dirty");

    let api = MockSyncApi::default();
    let dir = tmp_app_dir();
    let warn = no_warn();
    run_cycle(&api, "tok", &conn, dir.path(), &warn)
        .await
        .expect("cycle ok");

    // The item was pushed and its oplog purged; a row version recorded.
    assert!(api.pushed_count() >= 1, "dirty row pushed");
    let remaining: i64 = conn
        .query_row("SELECT COUNT(*) FROM sync_oplog", [], |r| r.get(0))
        .unwrap();
    assert_eq!(remaining, 0, "pushed oplog purged after a successful cycle");
    let versioned: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sync_row_versions WHERE table_name='items' AND row_id='i1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(versioned, 1, "row version recorded from the push result");

    // last_sync_at stamped.
    assert!(
        meta_get_i64(&conn, "last_sync_at").unwrap() > 0,
        "last_sync_at set"
    );
}

#[tokio::test]
async fn cycle_applies_pulled_rows() {
    let conn = engine_session_db();
    // No local dirty rows; a remote collection arrives via a pull page.
    let api = MockSyncApi::default();
    api.queue_pull_page(PullResponse {
        rows: vec![PullRow {
            table: "collections".to_string(),
            row_id: "cr1".to_string(),
            server_seq: 10,
            deleted: false,
            changed_at: 1,
            device_id: "remote".to_string(),
            payload: Some(json!({"id":"cr1","name":"Remote","created_at":1,"updated_at":1})),
        }],
        next_since: 10,
        has_more: false,
        schema_tag: String::new(),
        server_epoch: "mock-epoch".to_string(),
        server_now_ms: 1_700_000_000_000,
        capabilities: Vec::new(),
    });

    let dir = tmp_app_dir();
    let warn = no_warn();
    run_cycle(&api, "tok", &conn, dir.path(), &warn)
        .await
        .expect("cycle ok");

    let applied: i64 = conn
        .query_row("SELECT COUNT(*) FROM collections WHERE id='cr1'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(applied, 1, "remote collection applied locally");
    assert_eq!(
        meta_get_i64(&conn, "last_pull_seq").unwrap(),
        10,
        "cursor advanced"
    );
}

#[tokio::test]
async fn cycle_runs_seeding_for_a_new_account() {
    let conn = engine_session_db();
    // Force the "new account" path: no seeded_account yet.
    conn.execute("DELETE FROM sync_meta WHERE key='seeded_account'", [])
        .unwrap();
    // Pre-existing local row the server has never seen → must be seeded.
    seed_collection(&conn);
    conn.execute(
        "INSERT INTO items(id,title,collection_id,created_at,updated_at) VALUES('i9','Old','c1',1,1)",
        [],
    )
    .unwrap();
    conn.execute_batch("DELETE FROM sync_oplog;").unwrap(); // simulate pre-trigger rows

    let api = MockSyncApi::default();
    let dir = tmp_app_dir();
    let warn = no_warn();
    run_cycle(&api, "tok", &conn, dir.path(), &warn)
        .await
        .expect("cycle ok");

    // seeded_account marked, and the pre-existing rows got pushed (seeded → oplog
    // → push), so the server saw them.
    assert_eq!(
        meta_get(&conn, "seeded_account").unwrap().as_deref(),
        Some(TEST_ACCOUNT),
        "account marked seeded"
    );
    assert!(
        api.pushed_count() >= 1,
        "seeded pre-existing rows were pushed"
    );
}

// --------------------------------------------------------------------------
// FullResync request (DESIGN §4.9)
// --------------------------------------------------------------------------

#[tokio::test]
async fn drain_batch_classifies_full_resync_as_manual_and_full_resync() {
    let (_sender, mut receiver) = mpsc::channel::<SyncRequest>(4);
    let batch = drain_batch(SyncRequest::FullResync, &mut receiver);
    assert!(
        batch.manual,
        "FullResync must run ignoring the auto-sync interval gate"
    );
    assert!(
        batch.full_resync,
        "FullResync must be flagged for the reconciliation reset"
    );
    assert!(!batch.shutdown);
}

#[tokio::test]
async fn drain_batch_coalesces_a_full_resync_queued_behind_other_requests() {
    let (sender, mut receiver) = mpsc::channel::<SyncRequest>(4);
    sender.try_send(SyncRequest::Tick).unwrap();
    sender.try_send(SyncRequest::FullResync).unwrap();
    let batch = drain_batch(SyncRequest::SyncNow, &mut receiver);
    assert!(batch.manual);
    assert!(
        batch.full_resync,
        "a FullResync anywhere in the drained batch is honored"
    );
}

#[tokio::test]
async fn drain_batch_plain_sync_now_does_not_request_a_reset() {
    let (_sender, mut receiver) = mpsc::channel::<SyncRequest>(4);
    let batch = drain_batch(SyncRequest::SyncNow, &mut receiver);
    assert!(batch.manual);
    assert!(
        !batch.full_resync,
        "a plain SyncNow must not reset anything"
    );
}

/// Mirrors what `engine_loop` does for a `FullResync` batch: reset BEFORE the
/// cycle runs. Exercises `reset_for_reconciliation` (the only non-pure part of
/// the wiring) directly, then proves the reset survives into a real cycle
/// against the mock — the cursor and row-versions a stale device claimed are
/// gone, and an empty terminal pull page (no server changes queued) leaves
/// them at their reset values.
#[tokio::test]
async fn full_resync_reset_runs_before_the_cycle_and_versions_stay_cleared() {
    let conn = engine_session_db();
    meta_set_i64(&conn, "last_pull_seq", 42).unwrap();
    conn.execute(
        "INSERT INTO sync_row_versions(table_name,row_id,server_seq) VALUES('items','i1',5)",
        [],
    )
    .unwrap();

    let (_sender, mut receiver) = mpsc::channel::<SyncRequest>(4);
    let batch = drain_batch(SyncRequest::FullResync, &mut receiver);
    assert!(batch.full_resync, "batch must carry the reset flag");

    if batch.full_resync {
        crate::sync::pull::reset_for_reconciliation(&conn, "").expect("reset ok");
    }

    assert_eq!(
        meta_get_i64(&conn, "last_pull_seq").unwrap(),
        0,
        "cursor reset before the cycle runs"
    );
    let versions_after_reset: i64 = conn
        .query_row("SELECT COUNT(*) FROM sync_row_versions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        versions_after_reset, 0,
        "row versions cleared before the cycle runs"
    );

    let api = MockSyncApi::default();
    let dir = tmp_app_dir();
    let warn = no_warn();
    run_cycle(&api, "tok", &conn, dir.path(), &warn)
        .await
        .expect("cycle ok");

    assert_eq!(
        meta_get_i64(&conn, "last_pull_seq").unwrap(),
        0,
        "an empty terminal pull page keeps the reset cursor at 0"
    );
    let versions_after_cycle: i64 = conn
        .query_row("SELECT COUNT(*) FROM sync_row_versions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        versions_after_cycle, 0,
        "no rows re-versioned without any server changes queued"
    );
}

#[tokio::test]
async fn network_error_in_cycle_surfaces_as_offline() {
    // A mock that fails health with a network error → the cycle must classify it
    // as Offline (backoff), not Fatal.
    struct OfflineApi;
    impl SyncApi for OfflineApi {
        async fn register(
            &self,
            _r: crate::sync::http::RegisterRequest,
        ) -> Result<crate::sync::http::RegisterResponse, SyncError> {
            unreachable!()
        }
        async fn login(
            &self,
            _r: crate::sync::http::LoginRequest,
        ) -> Result<crate::sync::http::LoginResponse, SyncError> {
            unreachable!()
        }
        async fn logout(&self, _t: &str) -> Result<(), SyncError> {
            unreachable!()
        }
        async fn devices(&self, _t: &str) -> Result<crate::sync::http::DevicesResponse, SyncError> {
            unreachable!()
        }
        async fn revoke(&self, _t: &str, _d: &str) -> Result<(), SyncError> {
            unreachable!()
        }
        async fn delete_account(
            &self,
            _t: &str,
            _r: crate::sync::http::DeleteAccountRequest,
        ) -> Result<(), SyncError> {
            unreachable!()
        }
        async fn usage(&self, _t: &str) -> Result<crate::sync::http::UsageResponse, SyncError> {
            unreachable!()
        }
        async fn list_plans(
            &self,
            _t: &str,
        ) -> Result<Vec<crate::sync::http::PlanCatalogItem>, SyncError> {
            unreachable!()
        }
        async fn request_plan_change(
            &self,
            _t: &str,
            _requested_plan_id: &str,
            _note: Option<&str>,
        ) -> Result<crate::sync::http::PlanChangeRequestResponse, SyncError> {
            unreachable!()
        }
        async fn list_notifications(
            &self,
            _t: &str,
            _since: Option<&str>,
            _limit: Option<i64>,
        ) -> Result<Vec<crate::sync::http::NotificationItem>, SyncError> {
            unreachable!()
        }
        async fn mark_notification_read(&self, _t: &str, _id: &str) -> Result<(), SyncError> {
            unreachable!()
        }
        async fn delete_notification(&self, _t: &str, _id: &str) -> Result<(), SyncError> {
            unreachable!()
        }
        async fn free_library(
            &self,
            _t: &str,
            _r: crate::sync::http::DeleteAccountRequest,
        ) -> Result<crate::sync::http::FreedLibrary, SyncError> {
            unreachable!()
        }
        async fn get_sync_scope(
            &self,
            _t: &str,
        ) -> Result<crate::sync::http::AccountScope, SyncError> {
            unreachable!()
        }
        async fn put_sync_scope(&self, _t: &str, _scope: &str) -> Result<(), SyncError> {
            unreachable!()
        }
        async fn health(&self) -> Result<crate::sync::http::HealthResponse, SyncError> {
            Err(SyncError::Network("connection refused".into()))
        }
        async fn push(
            &self,
            _t: &str,
            _s: &str,
            _r: crate::sync::http::PushRequest,
        ) -> Result<crate::sync::http::PushResponse, SyncError> {
            unreachable!()
        }
        async fn pull(
            &self,
            _t: &str,
            _s: &str,
            _since: i64,
            _l: i64,
        ) -> Result<PullResponse, SyncError> {
            unreachable!()
        }
        async fn blob_head(&self, _t: &str, _s: &str) -> Result<bool, SyncError> {
            unreachable!()
        }
        async fn blob_put(&self, _t: &str, _s: &str, _b: Vec<u8>) -> Result<(), SyncError> {
            unreachable!()
        }
        async fn blob_get(&self, _t: &str, _s: &str) -> Result<reqwest::Response, SyncError> {
            unreachable!()
        }
    }

    let conn = engine_session_db();
    let dir = tmp_app_dir();
    let warn = no_warn();
    let result = run_cycle(&OfflineApi, "tok", &conn, dir.path(), &warn).await;
    match result {
        Err(CycleError::Offline(_)) => {}
        other => panic!("network failure must surface as Offline, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// The dormant engine (dev profile: no cycle, no keyring, no network)
// ---------------------------------------------------------------------------

#[test]
fn a_dormant_engine_reports_disabled_with_a_reason_and_ignores_every_request() {
    let engine = dormant_engine();

    let snapshot = engine.snapshot();
    assert_eq!(snapshot.state, SyncState::Disabled);
    assert!(snapshot
        .message
        .as_deref()
        .is_some_and(|m| m.starts_with("sync_disabled_in_dev_profile")));

    for request in [
        SyncRequest::SyncNow,
        SyncRequest::FullResync,
        SyncRequest::Tick,
        SyncRequest::Shutdown,
    ] {
        engine.request(request);
    }
    engine.shutdown();
    assert_eq!(engine.snapshot().state, SyncState::Disabled);
}

// ---------------------------------------------------------------------------
// Oversized blob set-aside (S1-S3): a 413 `blob_too_large` is a permanent
// per-file rejection, never an offline failure.
// ---------------------------------------------------------------------------

/// Seeds `items/{item_id}` + `assets/{asset_id}` with a real file under the
/// temp app-data dir, so the push path hashes and uploads it like a real import.
fn seed_item_with_asset_file(
    conn: &Connection,
    dir: &tempfile::TempDir,
    item_id: &str,
    asset_id: &str,
    file_name: &str,
    bytes: &[u8],
) -> std::path::PathBuf {
    conn.execute(
        "INSERT INTO items(id,title,collection_id,created_at,updated_at) VALUES(?1,'T','c1',1,1)",
        [item_id],
    )
    .expect("seed item");
    let path = dir.path().join("assets").join(file_name);
    std::fs::write(&path, bytes).expect("write asset file");
    conn.execute(
        "INSERT INTO assets(id,item_id,path,type,size,created_at) VALUES(?1,?2,?3,'document',?4,1)",
        rusqlite::params![
            asset_id,
            item_id,
            path.to_string_lossy(),
            bytes.len() as i64
        ],
    )
    .expect("seed asset");
    path
}

fn blob_too_large_failure() -> MockBlobFailure {
    MockBlobFailure::Api {
        status: 413,
        code: "blob_too_large".to_string(),
        message: "el blob supera el tamaño máximo permitido".to_string(),
    }
}

fn put_attempts(api: &MockSyncApi) -> usize {
    api.blob_events
        .lock()
        .unwrap()
        .iter()
        .filter(|event| matches!(event, MockBlobEvent::Put(..)))
        .count()
}

fn oplog_for(conn: &Connection, table: &str, row_id: &str) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM sync_oplog WHERE table_name = ?1 AND row_id = ?2",
        rusqlite::params![table, row_id],
        |row| row.get(0),
    )
    .unwrap()
}

#[tokio::test]
async fn oversized_blob_is_set_aside_without_failing_the_cycle() {
    let conn = engine_session_db();
    seed_collection(&conn);
    let dir = tmp_app_dir();
    // A plain row (must keep syncing) plus a row whose file the server refuses.
    conn.execute(
        "INSERT INTO items(id,title,collection_id,created_at,updated_at) VALUES('i1','A','c1',1,1)",
        [],
    )
    .expect("seed plain item");
    seed_item_with_asset_file(&conn, &dir, "i2", "a2", "huge.pdf", b"0123456789");
    let api = MockSyncApi::default();
    *api.blob_put_failure.lock().unwrap() = Some(blob_too_large_failure());
    let warn = no_warn();

    // S1: the rejection must NOT surface as Offline (no backoff, no "Sin conexión").
    run_cycle(&api, "tok", &conn, dir.path(), &warn)
        .await
        .expect("an oversized blob must not fail the cycle");

    // S2: everything else still pushes; only the row referencing the rejected
    // blob waits, with its oplog entries intact (blob-before-row: the row goes
    // out only once its blob is accepted).
    let pushed: Vec<(String, String)> = api
        .pushed
        .lock()
        .unwrap()
        .iter()
        .map(|change| (change.table.clone(), change.row_id.clone()))
        .collect();
    assert!(
        pushed.contains(&("items".to_string(), "i1".to_string())),
        "plain rows keep syncing, pushed: {pushed:?}"
    );
    assert!(
        pushed.contains(&("items".to_string(), "i2".to_string())),
        "the item row itself still pushes, pushed: {pushed:?}"
    );
    assert!(
        !pushed.iter().any(|(t, r)| t == "assets" && r == "a2"),
        "the row referencing the rejected blob waits, pushed: {pushed:?}"
    );
    assert_eq!(
        oplog_for(&conn, "assets", "a2"),
        1,
        "the waiting row keeps its oplog entry — it is skipped, not purged"
    );

    // S1: journaled as a per-file rejection naming the file — never apply_error.
    let reason: String = conn
        .query_row(
            "SELECT reason FROM sync_conflicts WHERE id = 'blob_too_large-assets-a2'",
            [],
            |row| row.get(0),
        )
        .expect("a blob_too_large conflict is journaled");
    assert_eq!(reason, "blob_too_large");

    // S1: the status carries the notice for the frontend (file + limit) while
    // the cycle itself reports success, so the badge never says "Sin conexión".
    let status = build_status(&conn, SyncState::Idle, None);
    assert_eq!(status.conflicts, 1);
    let notice = status
        .oversized_blob
        .expect("the frontend notice names the file and the limit");
    assert_eq!(notice.file_name, "huge.pdf");
    assert_eq!(notice.size_bytes, 10);
}

#[tokio::test]
async fn a_full_account_keeps_syncing_and_reports_the_files_left_out() {
    let conn = engine_session_db();
    seed_collection(&conn);
    let dir = tmp_app_dir();
    seed_item_with_asset_file(&conn, &dir, "i1", "a1", "one.pdf", b"0123456789");
    seed_item_with_asset_file(&conn, &dir, "i2", "a2", "two.pdf", b"0123456789ab");
    let api = MockSyncApi::default();
    *api.blob_put_failure.lock().unwrap() = Some(MockBlobFailure::Api {
        status: 507,
        code: "insufficient_storage".to_string(),
        message: "se alcanzó la cuota de almacenamiento de la cuenta".to_string(),
    });
    let warn = no_warn();

    // Not Offline: the cycle completes, so the pull still runs.
    run_cycle(&api, "tok", &conn, dir.path(), &warn)
        .await
        .expect("a full account must not fail the cycle");

    assert_eq!(put_attempts(&api), 1, "a file at least as big is not tried");
    assert!(api
        .pushed
        .lock()
        .unwrap()
        .iter()
        .all(|change| change.table != "assets"));
    assert_eq!(oplog_for(&conn, "assets", "a1"), 1);
    assert_eq!(oplog_for(&conn, "assets", "a2"), 1);
    let status = build_status(&conn, SyncState::Idle, None);
    assert_eq!(status.conflicts, 0);
    assert_eq!(
        status.storage_full,
        Some(StorageFullNotice {
            files: 2,
            bytes: 22
        })
    );

    // Once there is room both files go up and the notice disappears.
    *api.blob_put_failure.lock().unwrap() = None;
    run_cycle(&api, "tok", &conn, dir.path(), &warn)
        .await
        .expect("cycle with room");
    assert_eq!(oplog_for(&conn, "assets", "a1"), 0);
    assert_eq!(oplog_for(&conn, "assets", "a2"), 0);
    assert_eq!(
        build_status(&conn, SyncState::Idle, None).storage_full,
        None
    );
}

/// With either scope: the writings also fill the account.
#[tokio::test]
async fn the_status_carries_the_space_of_the_account_after_a_cycle() {
    for scope in ["all", "writings"] {
        let conn = engine_session_db();
        let dir = tmp_app_dir();
        let api = MockSyncApi::default();
        *api.account_scope.lock().unwrap() = scope.to_string();
        let space = || build_status(&conn, SyncState::Idle, None).account_space;
        let account = |used, quota| {
            let mut usage = api.usage.lock().unwrap();
            usage.blobs_bytes = used;
            usage.quota_bytes = quota;
        };
        assert_eq!(space(), None);

        account(80, 100);
        run_cycle(&api, "tok", &conn, dir.path(), &no_warn())
            .await
            .expect("cycle");
        let known = Some(AccountSpace {
            used_bytes: 80,
            quota_bytes: 100,
        });
        assert_eq!(space(), known, "{scope}");

        // A plan without a limit has nothing to warn about.
        account(80, 0);
        run_cycle(&api, "tok", &conn, dir.path(), &no_warn())
            .await
            .expect("cycle");
        assert_eq!(space(), None, "{scope}");
    }
}

#[tokio::test]
async fn set_aside_blob_is_not_retried_while_nothing_changed() {
    let conn = engine_session_db();
    seed_collection(&conn);
    let dir = tmp_app_dir();
    seed_item_with_asset_file(&conn, &dir, "i2", "a2", "huge.pdf", b"0123456789");
    let api = MockSyncApi::default();
    *api.blob_put_failure.lock().unwrap() = Some(blob_too_large_failure());
    let warn = no_warn();
    run_cycle(&api, "tok", &conn, dir.path(), &warn)
        .await
        .expect("first cycle sets the file aside");
    assert_eq!(put_attempts(&api), 1, "one upload attempt, then set aside");

    // S3: every later trigger (ticker, manual sync, editor auto-sync) runs a
    // cheap cycle that skips the file silently — no re-upload, no warning, no
    // backoff. The log line that used to repeat is gone.
    for _ in 0..3 {
        run_cycle(&api, "tok", &conn, dir.path(), &warn)
            .await
            .expect("later cycles stay successful");
    }
    assert_eq!(
        put_attempts(&api),
        1,
        "no re-upload while the limit and the file are unchanged"
    );
    let conflicts: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sync_conflicts WHERE id = 'blob_too_large-assets-a2'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        conflicts, 1,
        "the rejection is recorded once, not once per cycle"
    );
}

#[tokio::test]
async fn set_aside_blob_retries_once_the_advertised_limit_grows() {
    let conn = engine_session_db();
    seed_collection(&conn);
    let dir = tmp_app_dir();
    seed_item_with_asset_file(&conn, &dir, "i2", "a2", "huge.pdf", b"0123456789");
    let api = MockSyncApi::default();
    *api.blob_put_failure.lock().unwrap() = Some(blob_too_large_failure());
    let warn = no_warn();
    run_cycle(&api, "tok", &conn, dir.path(), &warn)
        .await
        .expect("first cycle sets the file aside");

    // The server admin raises the cap (the Cloud-side fix): the next advertised
    // limit is bigger, so the file gets exactly one more chance.
    *api.health_limits.lock().unwrap() = HealthLimits {
        max_push_bytes: 8 * 1024 * 1024,
        max_blob_mb: 200,
    };
    *api.blob_put_failure.lock().unwrap() = None;
    run_cycle(&api, "tok", &conn, dir.path(), &warn)
        .await
        .expect("retry after the limit grows");
    assert_eq!(
        put_attempts(&api),
        2,
        "exactly one retry after the limit grows"
    );
    let pushed: Vec<(String, String)> = api
        .pushed
        .lock()
        .unwrap()
        .iter()
        .map(|change| (change.table.clone(), change.row_id.clone()))
        .collect();
    assert!(
        pushed.iter().any(|(t, r)| t == "assets" && r == "a2"),
        "the row goes out once its blob is accepted, pushed: {pushed:?}"
    );
    assert_eq!(oplog_for(&conn, "assets", "a2"), 0);
    assert_eq!(
        crate::sync::blobs::blob_rejected(&conn, "a2").expect("read"),
        None,
        "an accepted file leaves the set-aside"
    );
    let conflicts: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sync_conflicts WHERE id = 'blob_too_large-assets-a2'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(conflicts, 0, "resolving the file clears its conflict");
}

#[tokio::test]
async fn set_aside_blob_retries_when_the_file_changes() {
    let conn = engine_session_db();
    seed_collection(&conn);
    let dir = tmp_app_dir();
    let path = seed_item_with_asset_file(&conn, &dir, "i2", "a2", "huge.pdf", b"0123456789");
    let api = MockSyncApi::default();
    *api.blob_put_failure.lock().unwrap() = Some(blob_too_large_failure());
    let warn = no_warn();
    run_cycle(&api, "tok", &conn, dir.path(), &warn)
        .await
        .expect("first cycle sets the file aside");
    assert_eq!(put_attempts(&api), 1);

    // The user replaces the file with a smaller one: new bytes, new mtime.
    std::fs::write(&path, b"tiny").expect("replace the file");
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .expect("open")
        .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(60))
        .expect("bump mtime");
    *api.blob_put_failure.lock().unwrap() = None;
    run_cycle(&api, "tok", &conn, dir.path(), &warn)
        .await
        .expect("a changed file is retried");
    assert_eq!(put_attempts(&api), 2, "a changed file gets a fresh upload");
    assert!(
        api.pushed
            .lock()
            .unwrap()
            .iter()
            .any(|change| change.table == "assets" && change.row_id == "a2"),
        "the row goes out once the smaller file is accepted"
    );
}

#[tokio::test]
async fn file_over_the_advertised_limit_never_reaches_the_server() {
    let conn = engine_session_db();
    seed_collection(&conn);
    let dir = tmp_app_dir();
    // 2 MiB file against a 1 MiB advertised cap: the pre-check refuses it
    // before any HEAD/PUT, so the 249 MB production file never even starts.
    seed_item_with_asset_file(
        &conn,
        &dir,
        "i2",
        "a2",
        "big.pdf",
        &vec![0u8; 2 * 1024 * 1024],
    );
    let api = MockSyncApi::default();
    *api.health_limits.lock().unwrap() = HealthLimits {
        max_push_bytes: 8 * 1024 * 1024,
        max_blob_mb: 1,
    };
    let warn = no_warn();
    run_cycle(&api, "tok", &conn, dir.path(), &warn)
        .await
        .expect("pre-check refusal must not fail the cycle");
    assert_eq!(
        put_attempts(&api),
        0,
        "a file over the advertised limit is never uploaded"
    );
    let stored = crate::sync::blobs::blob_rejected(&conn, "a2")
        .expect("read")
        .expect("set aside by the pre-check");
    assert_eq!(stored.limit_mb, Some(1));
    assert_eq!(stored.size, 2 * 1024 * 1024);
}

// R4-001: a blob the server already holds ignores the cap (uploaded before it
// was lowered), so the row pushes with no PUT.
#[tokio::test]
async fn blob_already_on_server_pushes_despite_a_lower_advertised_cap() {
    let conn = engine_session_db();
    seed_collection(&conn);
    let dir = tmp_app_dir();
    let path = seed_item_with_asset_file(
        &conn,
        &dir,
        "i2",
        "a2",
        "big.pdf",
        &vec![0u8; 2 * 1024 * 1024],
    );
    let digest = crate::sync::blobs::resolve_blob_digest(&conn, "a2", &path).expect("hash");
    let api = MockSyncApi::default();
    api.existing_blobs.lock().unwrap().insert(digest.sha256);
    *api.health_limits.lock().unwrap() = HealthLimits {
        max_push_bytes: 8 * 1024 * 1024,
        max_blob_mb: 1,
    };
    run_cycle(&api, "tok", &conn, dir.path(), &no_warn())
        .await
        .expect("present blob pushes");
    assert_eq!(
        put_attempts(&api),
        0,
        "no PUT when the server holds the blob"
    );
    let pushed = api.pushed.lock().unwrap();
    assert!(pushed
        .iter()
        .any(|c| c.table == "assets" && c.row_id == "a2"));
    assert_eq!(
        crate::sync::blobs::blob_rejected(&conn, "a2").expect("read"),
        None
    );
    assert_eq!(oplog_for(&conn, "assets", "a2"), 0);
}
fn tombstone(table: &str, row_id: &str, server_seq: i64) -> PullRow {
    PullRow {
        table: table.to_string(),
        row_id: row_id.to_string(),
        server_seq,
        deleted: true,
        changed_at: 1,
        device_id: "other".to_string(),
        payload: None,
    }
}
fn rejected_conflicts(conn: &Connection) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM sync_conflicts WHERE id = 'blob_too_large-assets-a2'",
        [],
        |row| row.get(0),
    )
    .unwrap()
}

// Deleting a rejected asset resolves its notice + conflict at push time: the
// own-tombstone echo is apply-skipped, so the pull side never sees the delete.
#[tokio::test]
async fn deleting_a_rejected_asset_resolves_its_notice_and_conflict() {
    let conn = engine_session_db();
    seed_collection(&conn);
    let dir = tmp_app_dir();
    seed_item_with_asset_file(&conn, &dir, "i2", "a2", "huge.pdf", b"0123456789");
    let api = MockSyncApi::default();
    *api.blob_put_failure.lock().unwrap() = Some(blob_too_large_failure());
    run_cycle(&api, "tok", &conn, dir.path(), &no_warn())
        .await
        .expect("set aside");
    assert!(crate::sync::blobs::blob_rejected(&conn, "a2")
        .expect("read")
        .is_some());
    conn.execute("DELETE FROM assets WHERE id = 'a2'", [])
        .expect("delete asset");
    conn.execute("DELETE FROM items WHERE id = 'i2'", [])
        .expect("delete item");
    run_cycle(&api, "tok", &conn, dir.path(), &no_warn())
        .await
        .expect("tombstones push");
    api.queue_pull_page(PullResponse {
        rows: vec![tombstone("assets", "a2", 1), tombstone("items", "i2", 2)],
        next_since: 100,
        has_more: false,
        schema_tag: String::new(),
        server_epoch: api.server_epoch.clone(),
        server_now_ms: api.server_now_ms,
        capabilities: Vec::new(),
    });
    run_cycle(&api, "tok", &conn, dir.path(), &no_warn())
        .await
        .expect("echo cycle");
    assert_eq!(
        crate::sync::blobs::blob_rejected(&conn, "a2").expect("read"),
        None
    );
    assert_eq!(rejected_conflicts(&conn), 0);
    let status = build_status(&conn, SyncState::Idle, None);
    assert!(status.oversized_blob.is_none());
}
// Pull-side removal of a rejected asset clears its set-aside and its conflict.
#[test]
fn pull_side_removal_of_a_rejected_asset_clears_both() {
    let conn = engine_session_db();
    seed_collection(&conn);
    let dir = tmp_app_dir();
    seed_item_with_asset_file(&conn, &dir, "i2", "a2", "huge.pdf", b"0123456789");
    crate::sync::blobs::record_blob_rejected(&conn, "a2", "abc", 10, Some(200), "huge.pdf")
        .expect("record");
    crate::sync::asset_files::queue_removal(&conn, "a2").expect("queue removal");
    assert_eq!(
        crate::sync::blobs::blob_rejected(&conn, "a2").expect("read"),
        None
    );
    assert_eq!(rejected_conflicts(&conn), 0);
}
