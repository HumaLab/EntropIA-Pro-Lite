//! The consent an imported interview carries is enforced: no transcription
//! service when refused, and no sync push of its audio without cloud storage.

use std::path::{Path, PathBuf};

use rusqlite::{params, Connection};
use serde_json::Value;

use super::consent::{cloud_storage_refused, transcription_service_refused};
use super::import::{import, inspect, PACKAGE_KEY};
use super::validate::Limits;
use crate::sync::blobs::{prepare_asset_push, AssetPushOutcome};
use crate::sync::test_support::MockSyncApi;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/app-package")
        .join(name)
}

fn archive() -> (tempfile::TempDir, Connection) {
    let dir = tempfile::tempdir().unwrap();
    let mut conn =
        crate::db::open::open_archive_connection(&dir.path().join("entropia.sqlite")).unwrap();
    crate::db::repairs::migrate_archive(&mut conn).unwrap();
    (dir, conn)
}

/// Imports `name` and returns `(item id, first asset id)` of its first item.
fn imported(conn: &Connection, dir: &Path, name: &str) -> (String, String) {
    let fingerprint = inspect(conn, &fixture(name), &Limits::default())
        .unwrap()
        .fingerprint;
    let summary = import(
        conn,
        dir,
        &fixture(name),
        &Limits::default(),
        fingerprint.as_deref(),
    )
    .unwrap();
    let item_id = summary.items[0].item_id.clone().unwrap();
    let asset_id = conn
        .query_row(
            "SELECT id FROM assets WHERE item_id = ?1 ORDER BY sort_index LIMIT 1",
            [&item_id],
            |row| row.get(0),
        )
        .unwrap();
    (item_id, asset_id)
}

fn set_consent(conn: &Connection, item_id: &str, flag: &str, value: bool) {
    let metadata: String = conn
        .query_row(
            "SELECT metadata FROM items WHERE id = ?1",
            [item_id],
            |row| row.get(0),
        )
        .unwrap();
    let mut metadata: Value = serde_json::from_str(&metadata).unwrap();
    metadata[PACKAGE_KEY]["consent"][flag] = Value::Bool(value);
    conn.execute(
        "UPDATE items SET metadata = ?1 WHERE id = ?2",
        params![metadata.to_string(), item_id],
    )
    .unwrap();
}

#[test]
fn the_imported_consent_decides_each_service() {
    let (dir, conn) = archive();
    // This interview allows cloud storage and refuses transcription services.
    let summary = inspect(
        &conn,
        &fixture("valid/interview-granted.entropia.zip"),
        &Limits::default(),
    )
    .unwrap();
    // The summary carries them, so the interface can say what they mean.
    assert_eq!(summary.items[0].allow_cloud_storage, Some(true));
    assert_eq!(summary.items[0].allow_transcription_service, Some(false));
    let (_, audio) = imported(&conn, dir.path(), "valid/interview-granted.entropia.zip");
    assert!(transcription_service_refused(&conn, &audio).unwrap());
    assert!(!cloud_storage_refused(&conn, &audio).unwrap());
}

#[test]
fn assets_without_a_package_consent_are_never_refused() {
    let (dir, conn) = archive();
    let (_, photo) = imported(&conn, dir.path(), "valid/photo.entropia.zip");
    assert!(!transcription_service_refused(&conn, &photo).unwrap());
    assert!(!cloud_storage_refused(&conn, &photo).unwrap());
    assert!(!cloud_storage_refused(&conn, "no-such-asset").unwrap());
}

#[tokio::test]
async fn sync_never_pushes_an_audio_without_cloud_consent() {
    let (dir, conn) = archive();
    let (item_id, audio) = imported(&conn, dir.path(), "valid/interview-granted.entropia.zip");
    set_consent(&conn, &item_id, "allow_cloud_storage", false);
    let path: String = conn
        .query_row("SELECT path FROM assets WHERE id = ?1", [&audio], |row| {
            row.get(0)
        })
        .unwrap();
    let api = MockSyncApi::default();
    let mut change = crate::sync::http::PushChange {
        table: "assets".into(),
        row_id: audio.clone(),
        op: "upsert".into(),
        changed_at: 0,
        base_seq: 0,
        payload: Some(serde_json::json!({ "id": audio, "path": path })),
    };
    let outcome = prepare_asset_push(
        &api,
        "tok",
        &conn,
        dir.path(),
        &mut change,
        &crate::sync::http::HealthLimits::default(),
        None,
    )
    .await
    .unwrap();
    assert!(matches!(outcome, AssetPushOutcome::Skip(_)));
    assert!(
        api.blob_events.lock().unwrap().is_empty(),
        "no HEAD, no PUT"
    );
    assert!(api.put_blobs.lock().unwrap().is_empty());
}
