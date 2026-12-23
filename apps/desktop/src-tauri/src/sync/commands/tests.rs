//! `acknowledge_all_conflicts` (DESIGN §11): the "Marcar vistos" action must
//! clear every unacknowledged conflict, not just the page the UI happened to
//! have loaded (bug: only the newest 50 were acknowledged, leaving older
//! entries stuck unacknowledged until the app restarted).

use super::*;
use crate::sync::test_support::{new_synced_test_db, MockBlobFailure, MockSyncApi};

fn insert_conflict(conn: &Connection, id: &str, acknowledged: i64) {
    conn.execute(
        "INSERT INTO sync_conflicts(id, table_name, row_id, reason, created_at, acknowledged)
         VALUES (?1, 'items', ?1, 'lww_lost', 1, ?2)",
        rusqlite::params![id, acknowledged],
    )
    .expect("insert conflict");
}

fn count_unacknowledged(conn: &Connection) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM sync_conflicts WHERE acknowledged = 0",
        [],
        |r| r.get(0),
    )
    .expect("count unacknowledged")
}

#[test]
fn acknowledge_all_conflicts_clears_more_than_a_single_page() {
    let conn = new_synced_test_db();
    // More than the 50-row page the card's list view loads.
    for i in 0..87 {
        insert_conflict(&conn, &format!("cf{i}"), 0);
    }
    // A couple already acknowledged: must stay untouched (and not be recounted).
    insert_conflict(&conn, "already-1", 1);
    insert_conflict(&conn, "already-2", 1);

    let changed = acknowledge_all_conflicts(&conn).expect("acknowledge all");

    assert_eq!(changed, 87, "every unacknowledged conflict was updated");
    assert_eq!(count_unacknowledged(&conn), 0, "none remain unacknowledged");
}

#[test]
fn acknowledge_all_conflicts_is_a_noop_with_nothing_pending() {
    let conn = new_synced_test_db();
    insert_conflict(&conn, "already-1", 1);

    let changed = acknowledge_all_conflicts(&conn).expect("acknowledge all");

    assert_eq!(changed, 0);
}

#[tokio::test]
async fn changing_the_scope_goes_to_the_account_before_the_local_copy() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("archive.sqlite");
    let conn = open_sync_connection(&db_path).expect("open");
    crate::sync::schema::ensure_sync_schema(&conn).expect("sync schema");
    assert_eq!(scope(&conn), "writings", "unset means writings");
    let api = MockSyncApi::default();
    *api.account_scope.lock().unwrap() = "writings".to_string();

    // Rejected by the server or unknown: nothing changes on either side.
    *api.scope_failure.lock().unwrap() = Some(MockBlobFailure::Network("reset".to_string()));
    change_scope(&api, "tok", db_path.clone(), "all")
        .await
        .expect_err("offline");
    assert_eq!(scope(&conn), "writings");
    *api.scope_failure.lock().unwrap() = None;
    let error = change_scope(&api, "tok", db_path.clone(), "todo")
        .await
        .expect_err("unknown scope");
    assert!(error.contains("todo"), "{error}");
    assert_eq!(scope(&conn), "writings");
    assert_eq!(*api.account_scope.lock().unwrap(), "writings");

    let auto = change_scope(&api, "tok", db_path.clone(), "all")
        .await
        .expect("all");
    assert!(auto, "auto-sync is on by default");
    assert_eq!(scope(&conn), "all");
    assert_eq!(*api.account_scope.lock().unwrap(), "all");

    meta_set(&conn, "auto_sync_enabled", "0").expect("auto off");
    let auto = change_scope(&api, "tok", db_path, "writings")
        .await
        .expect("writings");
    assert!(!auto);
    assert_eq!(scope(&conn), "writings");
}

/// A server without the endpoint must not lock the device out of "all".
#[tokio::test]
async fn an_older_server_keeps_the_choice_on_this_device() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("archive.sqlite");
    let conn = open_sync_connection(&db_path).expect("open");
    crate::sync::schema::ensure_sync_schema(&conn).expect("sync schema");
    let api = MockSyncApi::default();
    *api.scope_failure.lock().unwrap() = Some(MockBlobFailure::Api {
        status: 404,
        code: "not_found".to_string(),
        message: "no such route".to_string(),
    });

    change_scope(&api, "tok", db_path, "all")
        .await
        .expect("stored here");
    assert_eq!(scope(&conn), "all");
}
