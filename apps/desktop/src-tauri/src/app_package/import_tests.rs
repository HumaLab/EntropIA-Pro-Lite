//! Import into a real migrated archive: the contract's valid examples go in
//! whole, reimport is idempotent, a newer revision updates, an older one is
//! skipped, conflicts carry the contract's codes, and a package-scope error
//! writes nothing.

use std::io::Read;
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::import::{import, inspect, Outcome, Summary, PACKAGE_KEY, REMOVED_KEY};
use super::validate::Limits;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/app-package")
        .join(name)
}

fn expected(name: &str) -> Value {
    let text = std::fs::read_to_string(fixture("expected.json")).unwrap();
    serde_json::from_str::<Value>(&text).unwrap()["files"][name].clone()
}

fn archive() -> (tempfile::TempDir, Connection) {
    let dir = tempfile::tempdir().unwrap();
    let mut conn =
        crate::db::open::open_archive_connection(&dir.path().join("entropia.sqlite")).unwrap();
    crate::db::repairs::migrate_archive(&mut conn).unwrap();
    (dir, conn)
}

fn run(conn: &Connection, dir: &Path, name: &str) -> Summary {
    let fingerprint = inspect(conn, &fixture(name), &Limits::default())
        .unwrap()
        .fingerprint;
    import(
        conn,
        dir,
        &fixture(name),
        &Limits::default(),
        fingerprint.as_deref(),
    )
    .unwrap()
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn outcomes(summary: &Summary) -> Vec<(String, Outcome, Option<String>)> {
    summary
        .items
        .iter()
        .map(|line| (line.id.clone(), line.outcome, line.code.clone()))
        .collect()
}

fn entry_bytes(package: &str, rel: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(fixture(package)).unwrap()).unwrap();
    let mut bytes = Vec::new();
    archive
        .by_name(&format!("data/{rel}"))
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    bytes
}

fn package_of(conn: &Connection, item_id: &str) -> Value {
    let metadata: String = conn
        .query_row(
            "SELECT metadata FROM items WHERE id = ?1",
            [item_id],
            |row| row.get(0),
        )
        .unwrap();
    serde_json::from_str::<Value>(&metadata).unwrap()
}

/// `(path, type)` of an item's assets in their order.
fn assets(conn: &Connection, item_id: &str) -> Vec<(String, String)> {
    let mut statement = conn
        .prepare("SELECT path, type FROM assets WHERE item_id = ?1 ORDER BY sort_index")
        .unwrap();
    statement
        .query_map([item_id], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn every_valid_example_imports_with_its_ack() {
    for name in [
        "valid/photo.entropia.zip",
        "valid/doc-multipage.entropia.zip",
        "valid/interview-granted.entropia.zip",
        "valid/mixed-pending.entropia.zip",
        "valid/doc-revision2.entropia.zip",
    ] {
        let (dir, conn) = archive();
        let summary = run(&conn, dir.path(), name);
        assert!(summary.package_errors.is_empty(), "{name}");
        assert_eq!(
            summary.ack.as_deref(),
            expected(name)["ack"].as_str(),
            "{name}"
        );
        for line in &summary.items {
            let skipped = line.outcome == Outcome::Skipped;
            assert!(line.outcome == Outcome::New || skipped, "{name}: {line:?}");
            assert_eq!(line.item_id.is_some(), !skipped, "{name}: {line:?}");
        }
        let collection: String = conn
            .query_row("SELECT name FROM collections", [], |row| row.get(0))
            .unwrap();
        assert_eq!(
            Some(collection.as_str()),
            summary.batch_name.as_deref(),
            "{name}"
        );
    }
}

#[test]
fn originals_are_stored_byte_for_byte_and_the_edited_page_is_current() {
    let (dir, conn) = archive();
    let summary = run(&conn, dir.path(), "valid/doc-multipage.entropia.zip");
    let item_id = summary.items[0].item_id.clone().unwrap();
    let package = &package_of(&conn, &item_id)[PACKAGE_KEY];
    let pages = package["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 2);
    let stored = assets(&conn, &item_id);
    // Page 1 carries an edited version: it is the current file, `_v1`, and
    // the original sits beside it untouched.
    assert!(stored[0].0.ends_with("_page-001_v1.jpg"), "{stored:?}");
    let original = dir.path().join(pages[0]["originalPath"].as_str().unwrap());
    assert_eq!(
        std::fs::read(&original).unwrap(),
        entry_bytes(
            "valid/doc-multipage.entropia.zip",
            "items/doc01/page-001.jpg"
        )
    );
    assert_eq!(
        std::fs::read(dir.path().join(&stored[0].0)).unwrap(),
        entry_bytes(
            "valid/doc-multipage.entropia.zip",
            "items/doc01/page-001-edited.jpg"
        )
    );
    // Page 2 has no edited version: its original is the current file.
    assert_eq!(stored[1].0, pages[1]["originalPath"].as_str().unwrap());
    assert_eq!(
        stored.iter().map(|a| a.1.as_str()).collect::<Vec<_>>(),
        ["image", "image"]
    );
    let hash = hex::encode(Sha256::digest(std::fs::read(&original).unwrap()));
    assert_eq!(pages[0]["originalSha256"], hash);
}

#[test]
fn an_interview_keeps_its_audio_consent_and_markers() {
    let (dir, conn) = archive();
    let summary = run(&conn, dir.path(), "valid/interview-granted.entropia.zip");
    let item_id = summary.items[0].item_id.clone().unwrap();
    let metadata = package_of(&conn, &item_id);
    let package = &metadata[PACKAGE_KEY];
    assert_eq!(package["consent"]["status"], "granted");
    assert!(package["consent"]["allow_cloud_storage"].is_boolean());
    assert!(package["markers"].is_array());
    let stored = assets(&conn, &item_id);
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].1, "audio");
    assert_eq!(
        std::fs::read(dir.path().join(&stored[0].0)).unwrap(),
        entry_bytes(
            "valid/interview-granted.entropia.zip",
            "items/ent01/interview.aac"
        )
    );
    // Dublin Core sits in the app's own metadata fields, as text.
    assert!(metadata["language"].is_string());
    assert!(metadata.get("creator").is_none());
}

#[test]
fn a_pending_interview_is_skipped_and_the_rest_imports() {
    let (dir, conn) = archive();
    let summary = run(&conn, dir.path(), "valid/mixed-pending.entropia.zip");
    assert_eq!(
        outcomes(&summary),
        vec![
            ("doc10".into(), Outcome::New, None),
            ("ent10".into(), Outcome::New, None),
            ("ent11".into(), Outcome::Skipped, Some("no_consent".into())),
        ]
    );
    assert_eq!(summary.items[2].consent.as_deref(), Some("pending"));
    assert_eq!(count(&conn, "SELECT count(*) FROM items"), 2);
}

#[test]
fn reimporting_the_same_package_changes_nothing() {
    let (dir, conn) = archive();
    let first = run(&conn, dir.path(), "valid/mixed-pending.entropia.zip");
    let before = (
        count(&conn, "SELECT count(*) FROM items"),
        count(&conn, "SELECT count(*) FROM assets"),
        count(&conn, "SELECT count(*) FROM collections"),
        count(&conn, "SELECT max(updated_at) FROM items"),
    );
    let second = run(&conn, dir.path(), "valid/mixed-pending.entropia.zip");
    let after = (
        count(&conn, "SELECT count(*) FROM items"),
        count(&conn, "SELECT count(*) FROM assets"),
        count(&conn, "SELECT count(*) FROM collections"),
        count(&conn, "SELECT max(updated_at) FROM items"),
    );
    assert_eq!(before, after);
    assert_eq!(second.items[0].outcome, Outcome::Unchanged);
    assert_eq!(second.items[1].outcome, Outcome::Unchanged);
    // The items already there at this revision still count: same ack.
    assert_eq!(first.ack, second.ack);
}

#[test]
fn a_new_revision_reorders_adds_and_keeps_removed_pages_apart() {
    let (dir, conn) = archive();
    let first = run(&conn, dir.path(), "valid/doc-multipage.entropia.zip");
    let item_id = first.items[0].item_id.clone().unwrap();
    let removed_asset: String = conn
        .query_row(
            "SELECT id FROM assets WHERE item_id = ?1 ORDER BY sort_index LIMIT 1",
            [&item_id],
            |row| row.get(0),
        )
        .unwrap();

    let second = run(&conn, dir.path(), "valid/doc-revision2.entropia.zip");
    assert_eq!(second.items[0].outcome, Outcome::Update);
    assert_eq!(second.items[0].removed_pages, 1);
    assert_eq!(second.items[0].item_id.as_deref(), Some(item_id.as_str()));
    assert_eq!(
        second.ack.as_deref(),
        expected("valid/doc-revision2.entropia.zip")["ack"].as_str()
    );
    let package = &package_of(&conn, &item_id)[PACKAGE_KEY];
    assert_eq!(package["revision"], 2);
    let ids: Vec<&str> = package["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["pageId"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["doc01-p2", "doc01-p3"]);
    // p2 gained an edited version: it shows `_v1` now.
    let stored = assets(&conn, &item_id);
    assert_eq!(stored.len(), 2);
    assert!(stored[0].0.contains("_v1."), "{stored:?}");

    // p1 left the document but not the archive: same asset row, new item.
    let (keeper, title, metadata): (String, String, String) = conn
        .query_row(
            "SELECT i.id, i.title, i.metadata FROM assets a JOIN items i ON i.id = a.item_id
             WHERE a.id = ?1",
            [&removed_asset],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_ne!(keeper, item_id);
    assert!(title.starts_with("Páginas quitadas — "), "{title}");
    let keeper_meta: Value = serde_json::from_str(&metadata).unwrap();
    assert_eq!(keeper_meta[REMOVED_KEY]["itemId"], "doc01");
    let moved = assets(&conn, &keeper);
    assert!(dir.path().join(&moved[0].0).is_file());
    // Its whole file family came along: the original and the edited `_v1`.
    let keeper_dir = dir.path().join(&moved[0].0);
    let mut family: Vec<Vec<u8>> = std::fs::read_dir(keeper_dir.parent().unwrap())
        .unwrap()
        .map(|entry| std::fs::read(entry.unwrap().path()).unwrap())
        .collect();
    family.sort();
    let mut expected_family = vec![
        entry_bytes(
            "valid/doc-multipage.entropia.zip",
            "items/doc01/page-001.jpg",
        ),
        entry_bytes(
            "valid/doc-multipage.entropia.zip",
            "items/doc01/page-001-edited.jpg",
        ),
    ];
    expected_family.sort();
    assert_eq!(family, expected_family);

    // Importing revision 1 again is older: skipped, nothing touched.
    let third = run(&conn, dir.path(), "valid/doc-multipage.entropia.zip");
    assert_eq!(third.items[0].outcome, Outcome::Skipped);
    assert_eq!(third.items[0].code.as_deref(), Some("older_revision"));
    assert_eq!(package_of(&conn, &item_id)[PACKAGE_KEY]["revision"], 2);
    assert_eq!(third.ack.as_deref(), Some(super::digest::ack([]).as_str()));
}

#[test]
fn removed_page_keeps_decisions_and_only_existing_stream_proofs() {
    use crate::alias_revisions::{current_revision, install, publish, Stream};
    let (dir, mut db) = archive();
    install(&mut db).unwrap();
    let first = run(&db, dir.path(), "valid/doc-multipage.entropia.zip");
    let item = first.items[0].item_id.as_deref().unwrap();
    let metadata = package_of(&db, item);
    let page = metadata[PACKAGE_KEY]["pages"][0]["assetId"]
        .as_str()
        .unwrap();
    db.execute(
        "INSERT INTO extractions(id,asset_id,text_content,method,created_at) VALUES ('x',?1,'Ana','ocr',1)",
        [page],
    )
    .unwrap();
    let old = current_revision(&db, item, Some(page)).unwrap();
    db.execute(
        "INSERT INTO entities(id,item_id,asset_id,entity_type,value,source,manual_lat) VALUES
         ('pin',?1,?2,'place','Pin','llm',1),('m',?1,?2,'person','M','manual',NULL),
         ('n',?1,?2,'person','N','manual_deleted',NULL),('auto',?1,?2,'person','Ana','llm',NULL)",
        params![item, page],
    )
    .unwrap();
    db.execute(
        "INSERT INTO alias_manual_writes(id,item_id,asset_id,subject,predicate,object,created_at)
         VALUES ('manual',?1,?2,'Ana','is','here',1)",
        params![item, page],
    )
    .unwrap();
    db.execute(
        "INSERT INTO triples(id,item_id,asset_id,subject,predicate,object) VALUES
         ('auto',?1,?2,'Ana','is','there'),('aggregate',?1,NULL,'A','is','B')",
        params![item, page],
    )
    .unwrap();
    assert!(publish(&mut db, item, Some(page), old, Stream::Triples, |_| Ok(())).unwrap());
    // An ungated insert after completion must not inherit the stream proof.
    db.execute(
        "INSERT INTO triples(id,item_id,asset_id,subject,predicate,object)
         VALUES ('late',?1,?2,'Ana','is','late')",
        params![item, page],
    )
    .unwrap();
    crate::sync::capture::ensure_capture(&db).unwrap();
    db.execute_batch(
        "INSERT OR REPLACE INTO sync_meta(key,value) VALUES ('capture_enabled','1');
         CREATE TEMP TRIGGER reject_move BEFORE UPDATE OF metadata ON items
         BEGIN SELECT raise(ABORT,'reject after move'); END;",
    )
    .unwrap();
    let update = || run(&db, dir.path(), "valid/doc-revision2.entropia.zip").items[0].outcome;
    assert_eq!(update(), Outcome::Rejected);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM sync_meta WHERE key='capture_enabled' AND value='1'
             AND NOT EXISTS (SELECT 1 FROM sync_meta WHERE key='applying' AND value='1')"
        ),
        1
    );
    assert_eq!(current_revision(&db, item, Some(page)).unwrap(), old);
    assert_eq!(count(&db, "SELECT count(*) FROM alias_revision_changes"), 1);
    assert_eq!(count(&db, "SELECT count(*) FROM alias_manual_triples"), 1);
    db.execute_batch("DROP TRIGGER reject_move").unwrap();
    assert_eq!(update(), Outcome::Update);
    assert!(db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sync_oplog
             WHERE table_name='assets' AND row_id=?1 AND op='U')",
            [page],
            |r| r.get::<_, bool>(0),
        )
        .unwrap());
    let keeper: String = db
        .query_row("SELECT item_id FROM assets WHERE id=?1", [page], |r| {
            r.get(0)
        })
        .unwrap();
    assert_ne!(item, keeper);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM entities e
             JOIN assets a ON a.id=e.asset_id AND a.item_id=e.item_id"
        ),
        4
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM triples t
             JOIN assets a ON a.id=t.asset_id AND a.item_id=t.item_id"
        ),
        3
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM alias_manual_triples
             WHERE triple_id='manual'"
        ),
        1
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM entities
             WHERE (id='pin' AND manual_lat=1)
             OR (id='m' AND source='manual')
             OR (id='n' AND source='manual_deleted')"
        ),
        3
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM sync_oplog
             WHERE table_name IN ('entities','triples')"
        ),
        0
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM alias_revision_changes
             WHERE reason='asset_layout'"
        ),
        2
    );
    let new = current_revision(&db, &keeper, Some(page)).unwrap();
    assert!(new > old);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM alias_evidence_status
             WHERE status='current'
             AND stream='triples' AND evidence_id='auto'"
        ),
        1
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM alias_evidence_status WHERE status='stale'"
        ),
        4
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM alias_revision_completions
             WHERE stream='triples'"
        ),
        2
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM alias_revision_completions
             WHERE stream='entities'"
        ),
        0
    );
    assert!(!publish(
        &mut db,
        item,
        Some(page),
        old,
        Stream::LocalEntities,
        |_| { unreachable!() }
    )
    .unwrap());
}

fn tamper(conn: &Connection, item_id: &str, pointer: &str, value: Value) {
    let mut metadata = package_of(conn, item_id);
    *metadata.pointer_mut(pointer).unwrap() = value;
    conn.execute(
        "UPDATE items SET metadata = ?1 WHERE id = ?2",
        params![metadata.to_string(), item_id],
    )
    .unwrap();
}

#[test]
fn conflicts_use_the_contract_codes_and_write_nothing() {
    let (dir, conn) = archive();
    let first = run(&conn, dir.path(), "valid/doc-multipage.entropia.zip");
    let item_id = first.items[0].item_id.clone().unwrap();

    // Same revision, other content.
    tamper(
        &conn,
        &item_id,
        &format!("/{PACKAGE_KEY}/digest"),
        Value::from("0".repeat(64)),
    );
    let summary = run(&conn, dir.path(), "valid/doc-multipage.entropia.zip");
    assert_eq!(summary.items[0].outcome, Outcome::Rejected);
    assert_eq!(
        summary.items[0].code.as_deref(),
        Some("revision_content_conflict")
    );

    // A newer revision whose kept page has another original.
    tamper(
        &conn,
        &item_id,
        &format!("/{PACKAGE_KEY}/pages/1/originalSha256"),
        Value::from("f".repeat(64)),
    );
    let assets_before = count(&conn, "SELECT count(*) FROM assets");
    let summary = run(&conn, dir.path(), "valid/doc-revision2.entropia.zip");
    assert_eq!(summary.items[0].code.as_deref(), Some("original_changed"));
    assert_eq!(count(&conn, "SELECT count(*) FROM assets"), assets_before);
    assert_eq!(package_of(&conn, &item_id)[PACKAGE_KEY]["revision"], 1);
}

#[test]
fn a_new_revision_with_another_audio_is_audio_changed() {
    let (dir, conn) = archive();
    let first = run(&conn, dir.path(), "valid/interview-granted.entropia.zip");
    let item_id = first.items[0].item_id.clone().unwrap();
    // The stored copy claims revision 0 and another audio: the package's
    // revision 1 is then newer and its audio differs.
    tamper(
        &conn,
        &item_id,
        &format!("/{PACKAGE_KEY}/revision"),
        Value::from(0),
    );
    tamper(
        &conn,
        &item_id,
        &format!("/{PACKAGE_KEY}/audio/sha256"),
        Value::from("e".repeat(64)),
    );
    let summary = run(&conn, dir.path(), "valid/interview-granted.entropia.zip");
    assert_eq!(summary.items[0].code.as_deref(), Some("audio_changed"));
}

#[test]
fn a_package_scope_error_writes_nothing() {
    let (dir, conn) = archive();
    let path = fixture("invalid/checksum-mismatch.entropia.zip");
    let summary = import(&conn, dir.path(), &path, &Limits::default(), None).unwrap();
    assert_eq!(summary.package_errors[0].code, "checksum_mismatch");
    assert!(summary.ack.is_none());
    assert_eq!(count(&conn, "SELECT count(*) FROM items"), 0);
    assert_eq!(count(&conn, "SELECT count(*) FROM collections"), 0);
    assert!(!dir.path().join("assets").exists());
}

#[test]
fn an_item_scope_error_rejects_that_item_only() {
    let (dir, conn) = archive();
    let path = fixture("invalid/byte-count-mismatch.entropia.zip");
    let summary = import(&conn, dir.path(), &path, &Limits::default(), None).unwrap();
    assert!(summary.package_errors.is_empty());
    let rejected: Vec<_> = summary
        .items
        .iter()
        .filter(|line| line.outcome == Outcome::Rejected)
        .collect();
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].code.as_deref(), Some("byte_count_mismatch"));
    let imported = summary.items.len() - 1;
    assert_eq!(
        count(&conn, "SELECT count(*) FROM items") as usize,
        imported
    );
}

#[test]
fn a_package_that_changed_since_it_was_inspected_is_refused() {
    let (dir, conn) = archive();
    let error = import(
        &conn,
        dir.path(),
        &fixture("valid/photo.entropia.zip"),
        &Limits::default(),
        Some("00000000"),
    )
    .unwrap_err();
    assert!(error.starts_with("package_changed"), "{error}");
    assert_eq!(count(&conn, "SELECT count(*) FROM items"), 0);
}

#[test]
fn an_item_the_package_no_longer_carries_is_listed_and_kept() {
    let (dir, conn) = archive();
    let first = run(&conn, dir.path(), "valid/mixed-pending.entropia.zip");
    let item_id = first.items[0].item_id.clone().unwrap();
    // Pretend the archive holds one more item of this batch.
    tamper(
        &conn,
        &item_id,
        &format!("/{PACKAGE_KEY}/itemId"),
        Value::from("gone01"),
    );
    let summary = inspect(
        &conn,
        &fixture("valid/mixed-pending.entropia.zip"),
        &Limits::default(),
    )
    .unwrap();
    assert_eq!(summary.missing.len(), 1);
    assert_eq!(summary.missing[0].id, "gone01");
    assert_eq!(
        count(
            &conn,
            &format!("SELECT count(*) FROM items WHERE id = '{item_id}'")
        ),
        1
    );
}
