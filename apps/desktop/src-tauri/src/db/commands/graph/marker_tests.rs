use super::{read_graph, AppDbState};
use crate::db::commands::{
    describe_db_browser_table, execute_batch_on, execute_on, execute_transaction_on,
    list_db_browser_tables, select_on, select_rows_on, ParameterizedStatement,
};
use rusqlite::Connection;
use serde_json::{json, Value};

fn fixture() -> (tempfile::TempDir, AppDbState) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA recursive_triggers=OFF;
         CREATE TABLE collections(id TEXT PRIMARY KEY);
         CREATE TABLE items(id TEXT PRIMARY KEY, title, collection_id, updated_at);
         CREATE TABLE triples(id TEXT PRIMARY KEY, item_id, asset_id, subject, predicate, object,
                               evidence_text, evidence_start, evidence_end);
         CREATE TABLE entities(id TEXT PRIMARY KEY, item_id, asset_id, entity_type, value,
                               start_offset, end_offset, created_at, source);
         INSERT INTO collections VALUES ('A'), ('B');
         INSERT INTO items VALUES ('a','Alpha','A',0), ('b','Beta','B',0);
         INSERT INTO triples(id,item_id,subject,evidence_text) VALUES ('t','a','A','first');
         INSERT INTO entities(id,item_id,value) VALUES ('e','a','X');
         WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<500)
         INSERT INTO triples(id,item_id) SELECT x,'a' FROM n;",
    )
    .unwrap();
    let db = AppDbState::new(conn, Connection::open(&path).unwrap(), path);
    (dir, db)
}

fn read(db: &AppDbState, known: Option<&str>) -> Value {
    serde_json::from_slice(&read_graph(db, "A", known).unwrap()).unwrap()
}

// A marker lookup fits this VM budget; traversing 500 triples cannot.
fn assert_hit(db: &AppDbState, known: &str) {
    db.ui_conn
        .lock()
        .unwrap()
        .progress_handler(1000, Some(|| true))
        .unwrap();
    let hit = read_graph(db, "A", Some(known));
    db.ui_conn
        .lock()
        .unwrap()
        .progress_handler(0, None::<fn() -> bool>)
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&hit.unwrap()).unwrap(),
        json!({"revision":known})
    );
}

#[test]
fn unchanged_collection_skips_projection_but_not_foreign_or_unknown_revisions() {
    let (_dir, db) = fixture();
    let first = read(&db, None);
    let known = first["revision"].as_str().unwrap();
    db.worker_conn
        .lock()
        .unwrap()
        .execute_batch("UPDATE items SET title='new' WHERE id='b'")
        .unwrap();
    execute_on(&db, "UPDATE items SET updated_at=1 WHERE id='a'", &[]).unwrap();
    assert_hit(&db.clone(), known);
    assert_eq!(read(&db, Some("unknown")), first);
    let other: Value = serde_json::from_slice(&read_graph(&db, "B", Some(known)).unwrap()).unwrap();
    assert_eq!(other["rows"]["items"][0]["title"], "new");
}

#[test]
fn committed_changes_refresh_and_rollback_never_publishes_dirty_passages() {
    let (_dir, db) = fixture();
    let first = read(&db, None);
    let known = first["revision"].as_str().unwrap();
    execute_batch_on(
        &db,
        "BEGIN; UPDATE triples SET evidence_text='dirty' WHERE id='t'",
    )
    .unwrap();
    let dirty = read(&db, Some(known));
    assert_eq!(dirty["rows"]["triples"][0]["evidenceText"], "dirty");
    execute_batch_on(&db, "ROLLBACK").unwrap();
    assert_eq!(read(&db, dirty["revision"].as_str()), first);
    for sql in [
        "UPDATE triples SET evidence_text='new' WHERE id='t'",
        "UPDATE entities SET source='manual_deleted' WHERE id='e'",
        "UPDATE entities SET source=NULL, end_offset=3 WHERE id='e'",
        "UPDATE triples SET rowid=900 WHERE id='t'",
        "INSERT OR REPLACE INTO triples(id,item_id) VALUES('t','b')",
        "INSERT OR REPLACE INTO entities(rowid,id,item_id) VALUES(1,'f','b')",
        "UPDATE items SET collection_id='A' WHERE id='b'",
        "DELETE FROM entities WHERE id='f'",
        "DELETE FROM items WHERE id='a'",
    ] {
        let old = read(&db, None);
        db.worker_conn.lock().unwrap().execute_batch(sql).unwrap();
        let fresh = read(&db, old["revision"].as_str());
        assert_ne!(fresh["revision"], old["revision"], "{sql}");
        assert_eq!(fresh, read(&db, None), "{sql}");
    }
}

#[test]
fn renderer_cannot_read_or_forge_marks_but_ordinary_writes_still_invalidate() {
    let (_dir, db) = fixture();
    let first = read(&db, None);
    let known = first["revision"].as_str().unwrap();
    let read_mark = "SELECT stamp FROM dev_graph_marks";
    let forge = "UPDATE main.Dev_Graph_Marks SET stamp=zeroblob(16)";
    assert!(select_on(&db, read_mark, &[]).is_err());
    assert!(select_rows_on(&db, &format!("{forge} RETURNING stamp"), &[]).is_err());
    assert!(execute_on(&db, forge, &[]).is_err());
    assert!(execute_batch_on(&db, "DELETE FROM dev_graph_marks").is_err());
    assert!(execute_transaction_on(
        &db,
        &[ParameterizedStatement {
            sql: forge.into(),
            params: vec![]
        }]
    )
    .is_err());
    {
        let mut c = db.ui_conn.lock().unwrap();
        assert!(list_db_browser_tables(&c)
            .unwrap()
            .iter()
            .all(|t| t.name != "dev_graph_marks"));
        assert!(describe_db_browser_table(&c, "dev_graph_marks").is_err());
        let guarded = crate::db::authorizer::RendererSqlAuthorizer::install(&mut c).unwrap();
        assert!(guarded.execute(forge, []).is_err());
        assert!(guarded.prepare(read_mark).is_err());
    }
    assert_hit(&db, known);
    execute_on(
        &db,
        "UPDATE OR IGNORE triples SET evidence_text='edited' WHERE id='t'",
        &[],
    )
    .unwrap();
    assert_eq!(
        read(&db, Some(known))["rows"]["triples"][0]["evidenceText"],
        "edited"
    );
}

#[test]
fn losing_a_trigger_disables_reuse_and_preserves_projection_errors() {
    let (_dir, db) = fixture();
    let first = read(&db, None);
    let known = first["revision"].as_str().unwrap();
    db.worker_conn.lock().unwrap().execute_batch("DROP TRIGGER dev_graph_triples_update; UPDATE triples SET evidence_text='changed' WHERE id='t'").unwrap();
    let refreshed = read(&db, Some(known));
    assert_eq!(refreshed["rows"]["triples"][0]["evidenceText"], "changed");
    db.worker_conn
        .lock()
        .unwrap()
        .execute_batch("DROP TABLE triples")
        .unwrap();
    assert!(read_graph(&db, "A", refreshed["revision"].as_str()).is_err());
}

fn synced_archive() -> (tempfile::TempDir, AppDbState) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("archive.sqlite");
    let mut conn = Connection::open(&path).unwrap();
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")
        .unwrap();
    crate::db::repairs::migrate_archive(&mut conn).unwrap();
    crate::db::schema_audit::audit_and_repair(&mut conn, dir.path()).unwrap();
    conn.execute_batch(
        "INSERT INTO collections(id,name,created_at,updated_at) VALUES('A','Collection',1,1);
         WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<120)
         INSERT INTO items(id,title,collection_id,created_at,updated_at)
         SELECT 'i'||x,'Title','A',1,1 FROM n;",
    )
    .unwrap();
    crate::sync::test_support::set_session_with_capture(&conn);
    let worker = Connection::open(&path).unwrap();
    worker.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    (dir, AppDbState::new(conn, worker, path))
}

#[test]
fn local_marks_follow_pull_and_tombstones_without_echo_or_tag_changes() {
    use crate::sync::{
        apply::{apply_page, ApplyContext},
        engine::read_schema_tag,
        http::PullRow,
        test_support::{oplog_count, oplog_count_for, trg_sync_count},
    };
    let (dir, db) = synced_archive();
    let worker = db.worker_conn.lock().unwrap();
    let tag = read_schema_tag(&worker).unwrap();
    assert!(!tag.is_empty());
    let first = read(&db, None);
    let known = first["revision"].as_str().unwrap();
    assert_hit(&db, known);
    let mut ctx = ApplyContext::new(dir.path());
    let mut change = PullRow {
        table: "items".into(),
        row_id: "i1".into(),
        server_seq: 1,
        deleted: false,
        changed_at: 2,
        device_id: "other".into(),
        payload: Some(
            json!({"id":"i1","title":"Changed","collection_id":"A","created_at":1,"updated_at":2}),
        ),
    };
    assert_eq!(
        apply_page(&worker, &mut ctx, std::slice::from_ref(&change), 1)
            .unwrap()
            .applied,
        1
    );
    let updated = read(&db, Some(known));
    assert_eq!(
        updated["rows"]["items"][0],
        json!({"id":"i1","title":"Changed"})
    );
    let known = updated["revision"].as_str().unwrap();
    assert_hit(&db, known);
    change.deleted = true;
    change.payload = None;
    change.server_seq = 2;
    assert_eq!(
        apply_page(&worker, &mut ctx, &[change], 2).unwrap().applied,
        1
    );
    let deleted = read(&db, Some(known));
    assert_eq!(deleted["rows"]["items"].as_array().unwrap().len(), 119);
    assert_eq!(oplog_count(&worker), 0);
    execute_on(&db, "UPDATE items SET title='Local' WHERE id='i2'", &[]).unwrap();
    assert_eq!(oplog_count_for(&worker, "items"), 1);
    assert_eq!(oplog_count_for(&worker, "dev_graph_marks"), 0);
    assert_eq!(trg_sync_count(&worker), 57);
    assert_eq!(read_schema_tag(&worker).unwrap(), tag);
}

#[test]
fn audit_restores_only_canonical_triggers_and_reopening_starts_cold() {
    use crate::db::schema_audit::audit_and_repair;
    let (dir, db) = synced_archive();
    let first = read(&db, None);
    let known = first["revision"].as_str().unwrap();
    let path = db.db_path.clone();
    drop(db);
    let mut conn = Connection::open(&path).unwrap();
    assert!(audit_and_repair(&mut conn, dir.path()).unwrap().is_clean());
    conn.execute_batch(
        "DROP TRIGGER dev_graph_items_update;
         UPDATE items SET title='Earlier build' WHERE id='i1';
         CREATE TRIGGER dev_graph_items_update BEFORE UPDATE ON items BEGIN SELECT 1; END;
         DROP TRIGGER dev_graph_entities_delete;",
    )
    .unwrap();
    let report = audit_and_repair(&mut conn, dir.path()).unwrap();
    assert_eq!(
        report.recreated,
        ["dev_graph_entities_delete", "dev_graph_items_update"]
    );
    assert!(audit_and_repair(&mut conn, dir.path()).unwrap().is_clean());
    let db = AppDbState::new(conn, Connection::open(&path).unwrap(), path);
    let fresh = read(&db, Some(known));
    assert_eq!(fresh["rows"]["items"][0]["title"], "Earlier build");
    assert_hit(&db, fresh["revision"].as_str().unwrap());
    let mut conn = db.worker_conn.lock().unwrap();
    conn.execute_batch("DROP TABLE dev_graph_marks; CREATE TABLE dev_graph_marks(unrelated TEXT)")
        .unwrap();
    audit_and_repair(&mut conn, dir.path()).unwrap();
    conn.execute_batch("UPDATE items SET title='Fallback' WHERE id='i1'")
        .unwrap();
    assert_eq!(
        read(&db, fresh["revision"].as_str())["rows"]["items"][0]["title"],
        "Fallback"
    );
}

#[test]
fn collections_created_after_first_read_can_reuse_verified_rows() {
    let (_dir, db) = fixture();
    db.worker_conn
        .lock()
        .unwrap()
        .execute_batch("DELETE FROM collections WHERE id='A'")
        .unwrap();
    read_graph(&db, "B", None).unwrap();
    db.worker_conn
        .lock()
        .unwrap()
        .execute_batch("INSERT INTO collections VALUES('A')")
        .unwrap();
    let fresh = read(&db, None);
    assert_hit(&db, fresh["revision"].as_str().unwrap());
}

#[test]
fn replace_through_an_extra_unique_index_cannot_hide_a_displaced_owner() {
    let (_dir, db) = fixture();
    let worker = db.worker_conn.lock().unwrap();
    worker
        .execute_batch("CREATE UNIQUE INDEX legacy_key ON triples(evidence_text)")
        .unwrap();
    let first = read(&db, None);
    worker
        .execute_batch(
            "INSERT OR REPLACE INTO triples(id,item_id,evidence_text) VALUES('moved','b','first')",
        )
        .unwrap();
    let fresh = read(&db, first["revision"].as_str());
    assert_eq!(fresh["rows"]["triples"].as_array().unwrap().len(), 500);
}
