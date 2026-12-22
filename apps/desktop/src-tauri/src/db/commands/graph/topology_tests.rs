use super::{read_graph, read_topology, AppDbState};
use crate::db::open::open_archive_connection;
use serde_json::{json, Value};
use std::time::Duration;

fn fixture() -> (tempfile::TempDir, AppDbState) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let conn = open_archive_connection(&path).unwrap();
    // Insertion order differs from title order, two titles tie without case,
    // triples of different documents interleave and one relation repeats.
    conn.execute_batch(
        r#"CREATE TABLE collections(id TEXT PRIMARY KEY);
         CREATE TABLE items(id TEXT PRIMARY KEY, title TEXT, collection_id TEXT);
         CREATE TABLE triples(id TEXT PRIMARY KEY, item_id, asset_id, subject, predicate, object,
                              evidence_text, evidence_start, evidence_end);
         CREATE TABLE entities(id TEXT PRIMARY KEY, item_id, asset_id, entity_type, value,
                               start_offset, end_offset, created_at, source);
         INSERT INTO collections VALUES ('c'), ('other'), ('empty');
         INSERT INTO items VALUES ('z','beta','c'), ('b','Alpha','c'), ('a','alpha','c'),
                                  ('n','Aaa sin relaciones','c'), ('x','Aa','other');
         INSERT INTO triples(id, item_id, subject, predicate, object) VALUES
           ('9','z','Z','p','Y'),
           ('8','b','B "cita"','dijo','línea
nueva'),
           ('7','x','ajena','p','otra'),
           ('6','a','José','visita','Lima'),
           ('5','z','Y','q','Z'),
           ('4','a','Lima','p','José'),
           ('3','a','José','visita','Lima');"#,
    )
    .unwrap();
    let worker = open_archive_connection(&path).unwrap();
    (dir, AppDbState::new(conn, worker, path))
}

fn topology(db: &AppDbState, collection: &str) -> Value {
    serde_json::from_slice(&read_topology(db, collection).unwrap()).unwrap()
}

#[test]
fn topology_keeps_the_exact_triple_order_of_the_passages() {
    let (_dir, db) = fixture();
    let passages: Value = serde_json::from_slice(&read_graph(&db, "c", None).unwrap()).unwrap();
    let expected: Vec<Value> = passages["rows"]["triples"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| json!([t["subject"], t["predicate"], t["object"]]))
        .collect();
    assert_eq!(topology(&db, "c"), Value::Array(expected));
    assert_eq!(
        topology(&db, "c"),
        json!([
            ["José", "visita", "Lima"],
            ["Lima", "p", "José"],
            ["José", "visita", "Lima"],
            ["B \"cita\"", "dijo", "línea\nnueva"],
            ["Z", "p", "Y"],
            ["Y", "q", "Z"]
        ])
    );
}

#[test]
fn a_collection_without_triples_is_an_empty_array() {
    let (_dir, db) = fixture();
    assert_eq!(read_topology(&db, "empty").unwrap(), b"[]");
    assert_eq!(read_topology(&db, "c' OR 1=1 --").unwrap(), b"[]");
}

#[test]
fn topology_reads_while_the_app_connections_are_busy_and_sees_later_commits() {
    let (_dir, db) = fixture();
    let ui = db.ui_conn.lock().unwrap();
    let _worker = db.worker_conn.lock().unwrap();
    let read = || {
        let (done, result) = std::sync::mpsc::channel();
        let db = db.clone();
        std::thread::spawn(move || done.send(read_topology(&db, "c")));
        let bytes = result
            .recv_timeout(Duration::from_secs(10))
            .expect("the read waited for another connection");
        serde_json::from_slice::<Vec<Value>>(&bytes.unwrap()).unwrap()
    };
    // An open write transaction does not block it either.
    ui.execute_batch("BEGIN IMMEDIATE; DELETE FROM triples WHERE id='9';")
        .unwrap();
    assert_eq!(read().len(), 6);
    ui.execute_batch("COMMIT").unwrap();
    assert_eq!(read().len(), 5);
}

#[test]
fn the_topology_connection_rejects_writes() {
    let (_dir, db) = fixture();
    read_topology(&db, "c").unwrap();
    let slot = db.graph_read_conn.lock().unwrap();
    let conn = slot.as_ref().unwrap();
    let insert = "INSERT INTO triples(id, item_id, subject) VALUES ('new','a','X')";
    assert!(conn.execute(insert, []).is_err());
    // The file itself is open read-only, not just the session setting.
    conn.execute_batch("PRAGMA query_only=OFF").unwrap();
    assert!(conn.execute(insert, []).is_err());
    let count: i64 = db
        .ui_conn
        .lock()
        .unwrap()
        .query_row("SELECT count(*) FROM triples", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 7);
}

#[test]
fn a_failed_open_only_fails_the_topology_read() {
    let (dir, mut db) = fixture();
    db.db_path = dir.path().join("missing.db");
    let error = read_topology(&db, "c").unwrap_err();
    assert!(error.contains("Failed to open"), "{error}");
    assert!(!db.db_path.exists());
    assert!(read_graph(&db, "c", None).is_ok());
}
