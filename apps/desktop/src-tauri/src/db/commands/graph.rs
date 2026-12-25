use super::{run_blocking_db_task, select_rows_on, AppDbState};
use crate::db::open::BUSY_TIMEOUT_MS;
use rusqlite::{Connection, OpenFlags};
use sha2::{Digest, Sha256};

pub(crate) mod marks;

// Match TripleRepo.findGraphPassages, including document and first-seen order.
// Read documents in index order within one snapshot. Each correlated lookup
// can follow its item_id index, sorting only the mentions of that document.
const GRAPH_SQL: &str = r#"
SELECT json_object('id', i.id, 'title', i.title),
    (SELECT coalesce(group_concat(json_object(
        'id', id, 'itemId', item_id, 'assetId', asset_id,
        'subject', subject, 'predicate', predicate, 'object', object,
        'evidenceText', evidence_text, 'evidenceStart', evidence_start, 'evidenceEnd', evidence_end
    )), '') FROM (
        SELECT t.id, t.item_id, t.asset_id, t.subject, t.predicate, t.object,
               t.evidence_text, t.evidence_start, t.evidence_end
        FROM triples t WHERE t.item_id = i.id
        ORDER BY t.rowid
    )),
    (SELECT coalesce(group_concat(json_object(
        'itemId', item_id, 'assetId', asset_id, 'entityType', entity_type,
        'value', value, 'startOffset', start_offset, 'endOffset', end_offset
    )), '') FROM (
        SELECT e.item_id, e.asset_id, e.entity_type, e.value, e.start_offset, e.end_offset
        FROM entities e WHERE e.item_id = i.id AND (e.source IS NULL OR e.source <> 'manual_deleted')
        ORDER BY e.created_at, e.start_offset, e.value, e.rowid
    ))
FROM items i WHERE i.collection_id = ?1
ORDER BY i.title COLLATE NOCASE, i.id
"#;

fn read_graph(
    db: &AppDbState,
    collection_id: &str,
    known: Option<&str>,
) -> Result<Vec<u8>, String> {
    let marks = &db.graph_marks;
    let pending = marks.sample(db, collection_id);
    if let Some(sample) = pending {
        if let Some(revision) = marks.hit(&sample, collection_id, known) {
            return Ok(confirmed(&revision));
        }
    }
    // Reuse both renderer SQL guards and release the connection before hashing.
    let rows = select_rows_on(db, GRAPH_SQL, &[collection_id.into()])?;
    // Join SQLite's JSON fragments without parsing or re-escaping them. The
    // three arrays must remain byte-identical to the collection projection.
    let mut arrays = [String::from("["), String::from("["), String::from("[")];
    for row in rows {
        use serde_json::Value::String as Text;
        let [Text(item), Text(triples), Text(entities)] = row.as_slice() else {
            return Err("Expected three graph projections".into());
        };
        for (array, part) in arrays.iter_mut().zip([item, triples, entities]) {
            if part.is_empty() {
                continue;
            }
            if array.len() > 1 {
                array.push(',');
            }
            array.push_str(part);
        }
    }
    for array in &mut arrays {
        array.push(']');
    }
    let [items, triples, entities] = &arrays;
    let mut hash = Sha256::new();
    for array in [items, triples, entities] {
        hash.update((array.len() as u64).to_le_bytes());
        hash.update(array.as_bytes());
    }
    let revision = hex::encode(hash.finalize());
    if let Some(sample) = pending {
        marks.remember(db, collection_id, sample, &revision);
    }
    // Only the native hex digest and SQLite-generated JSON enter this response.
    // Never interpolate the caller's revision or collection ID.
    if known == Some(&revision) {
        return Ok(confirmed(&revision));
    }
    Ok(format!(
        r#"{{"revision":"{revision}","rows":{{"items":{items},"triples":{triples},"entities":{entities}}}}}"#
    ).into_bytes())
}

fn confirmed(revision: &str) -> Vec<u8> {
    format!(r#"{{"revision":"{revision}"}}"#).into_bytes()
}

#[tauri::command]
pub async fn db_graph_passages(
    db: tauri::State<'_, AppDbState>,
    collection_id: String,
    known: Option<String>,
) -> Result<tauri::ipc::Response, String> {
    let db = db.inner().clone();
    run_blocking_db_task(move || read_graph(&db, &collection_id, known.as_deref()))
        .await
        .map(tauri::ipc::Response::new)
}

// Same documents and triples as GRAPH_SQL, in the same order: the renderer
// compares both reads position by position.
const TOPOLOGY_SQL: &str = r#"
SELECT (SELECT coalesce(group_concat(json_array(subject, predicate, object)), '') FROM (
        SELECT t.subject, t.predicate, t.object
        FROM triples t WHERE t.item_id = i.id
        ORDER BY t.rowid
    ))
FROM items i WHERE i.collection_id = ?1
ORDER BY i.title COLLATE NOCASE, i.id
"#;

/// Unlike `open_archive_connection`, the file is opened read-only: this
/// connection cannot write even if a statement tried to.
fn open_read_only(path: &std::path::Path) -> Result<Connection, String> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("Failed to open {} read-only: {e}", path.display()))?;
    conn.execute_batch(&format!(
        "PRAGMA query_only=ON; PRAGMA busy_timeout={BUSY_TIMEOUT_MS};"
    ))
    .map_err(|e| format!("Failed to configure {}: {e}", path.display()))?;
    Ok(conn)
}

fn read_topology(db: &AppDbState, collection_id: &str) -> Result<Vec<u8>, String> {
    let mut slot = db.graph_read_conn.lock().map_err(|e| e.to_string())?;
    let conn = match &mut *slot {
        Some(conn) => conn,
        empty => empty.insert(open_read_only(&db.db_path)?),
    };
    let mut stmt = conn.prepare(TOPOLOGY_SQL).map_err(|e| e.to_string())?;
    let mut rows = stmt.query([collection_id]).map_err(|e| e.to_string())?;
    let mut array = String::from("[");
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let part: String = row.get(0).map_err(|e| e.to_string())?;
        if part.is_empty() {
            continue;
        }
        if array.len() > 1 {
            array.push(',');
        }
        array.push_str(&part);
    }
    array.push(']');
    Ok(array.into_bytes())
}

/// Endpoints only, to draw while `db_graph_passages` is still reading. They
/// carry no revision: that command stays the only source of evidence.
#[tauri::command]
pub async fn db_graph_topology(
    db: tauri::State<'_, AppDbState>,
    collection_id: String,
) -> Result<tauri::ipc::Response, String> {
    let db = db.inner().clone();
    run_blocking_db_task(move || read_topology(&db, &collection_id))
        .await
        .map(tauri::ipc::Response::new)
}

#[cfg(test)]
mod topology_tests;

#[cfg(test)]
mod marker_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use serde_json::{json, Value};

    fn archive() -> AppDbState {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE items(id TEXT PRIMARY KEY, title TEXT, collection_id TEXT);
             CREATE TABLE triples(id, item_id, asset_id, subject, predicate, object,
                                  evidence_text, evidence_start, evidence_end);
             CREATE TABLE entities(item_id, asset_id, entity_type, value, start_offset,
                                   end_offset, created_at, source);
             INSERT INTO items VALUES ('z','beta','c'), ('b','Alpha','c'), ('a','alpha','c'), ('x','X','other');
             INSERT INTO triples VALUES
               ('x','x',NULL,'X','p','Y',NULL,NULL,NULL),
               ('z','z',NULL,'Z','p','Y',NULL,NULL,NULL),
               ('2','a','asset','José','visita','Lima','José visita Lima',0,16),
               ('1','a',NULL,'Lima','p','José',NULL,NULL,NULL);
             INSERT INTO entities VALUES
               ('x',NULL,'place','X',0,1,0,NULL),
               ('a','asset','place','Lima',12,16,2,'auto'),
               ('a','asset','person','José',0,4,2,NULL),
               ('a','asset','person','old',0,3,1,'manual_deleted');",
        )
        .unwrap();
        AppDbState::new(
            conn,
            Connection::open_in_memory().unwrap(),
            ":memory:".into(),
        )
    }

    fn snapshot(db: &AppDbState, collection: &str, known: Option<&str>) -> Value {
        serde_json::from_slice(&read_graph(db, collection, known).unwrap()).unwrap()
    }

    #[test]
    fn projects_ordered_passages_and_only_omits_identical_rows() {
        let db = archive();
        let first = snapshot(&db, "c", None);
        let revision = first["revision"].as_str().unwrap();
        // Revisions from the original collection-wide projection, including
        // a document with no triples and a collection with no documents.
        assert_eq!(
            revision,
            "e19ef7f3a4a9e4c4954d4be7981af8c947dfc2c3c9f2b8d70a359db05128ee69"
        );
        assert_eq!(
            snapshot(&db, "empty", None)["revision"],
            "a671620725d6d70e48f2c7dd7e31598f49ad979617af694e7600fecf863bd9dd"
        );
        assert_eq!(
            first["rows"]["items"],
            json!([
                {"id":"a","title":"alpha"}, {"id":"b","title":"Alpha"}, {"id":"z","title":"beta"}
            ])
        );
        assert_eq!(
            first["rows"]["triples"],
            json!([
                {"id":"2","itemId":"a","assetId":"asset","subject":"José","predicate":"visita",
                 "object":"Lima","evidenceText":"José visita Lima","evidenceStart":0,"evidenceEnd":16},
                {"id":"1","itemId":"a","assetId":null,"subject":"Lima","predicate":"p",
                 "object":"José","evidenceText":null,"evidenceStart":null,"evidenceEnd":null},
                {"id":"z","itemId":"z","assetId":null,"subject":"Z","predicate":"p",
                 "object":"Y","evidenceText":null,"evidenceStart":null,"evidenceEnd":null}
            ])
        );
        assert_eq!(
            first["rows"]["entities"],
            json!([
                {"itemId":"a","assetId":"asset","entityType":"person","value":"José","startOffset":0,"endOffset":4},
                {"itemId":"a","assetId":"asset","entityType":"place","value":"Lima","startOffset":12,"endOffset":16}
            ])
        );
        assert_eq!(
            snapshot(&db, "c", Some(revision)),
            json!({"revision":revision})
        );
        assert_eq!(
            snapshot(&db, "c' OR 1=1 --", Some(revision))["rows"],
            json!({"items":[],"triples":[],"entities":[]})
        );
    }

    #[test]
    fn mention_order_uses_creation_time_then_offset_value_and_rowid() {
        let db = archive();
        db.ui_conn
            .lock()
            .unwrap()
            .execute_batch(
                "INSERT INTO entities VALUES
               ('a','second','person','Ada',0,3,2,NULL),
               ('a','first','person','Ada',0,3,2,NULL),
               ('a','early','place','Zulu',5,9,1,NULL),
               ('a','later','person','Abel',7,11,2,NULL);",
            )
            .unwrap();
        let data = snapshot(&db, "c", None);
        let assets: Vec<_> = data["rows"]["entities"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["assetId"].as_str().unwrap())
            .collect();
        assert_eq!(
            assets,
            ["early", "second", "first", "asset", "later", "asset"]
        );
    }

    #[test]
    fn same_topology_edits_always_return_fresh_evidence() {
        let db = archive();
        let mut previous = snapshot(&db, "c", None);
        for (sql, pointer, expected) in [
            (
                "UPDATE triples SET evidence_text='Otra cita' WHERE id='2'",
                "/rows/triples/0/evidenceText",
                json!("Otra cita"),
            ),
            (
                "UPDATE triples SET evidence_end=9 WHERE id='2'",
                "/rows/triples/0/evidenceEnd",
                json!(9),
            ),
            (
                "UPDATE triples SET evidence_text='' WHERE id='1'",
                "/rows/triples/1/evidenceText",
                json!(""),
            ),
            (
                "UPDATE entities SET end_offset=5 WHERE value='José'",
                "/rows/entities/0/endOffset",
                json!(5),
            ),
            (
                "UPDATE items SET title='beta 2' WHERE id='z'",
                "/rows/items/2/title",
                json!("beta 2"),
            ),
        ] {
            db.ui_conn.lock().unwrap().execute(sql, []).unwrap();
            let fresh = snapshot(&db, "c", previous["revision"].as_str());
            assert_ne!(fresh["revision"], previous["revision"]);
            assert_eq!(fresh.pointer(pointer), Some(&expected));
            previous = fresh;
        }
        db.ui_conn
            .lock()
            .unwrap()
            .execute("DROP TABLE triples", [])
            .unwrap();
        assert!(read_graph(&db, "c", previous["revision"].as_str()).is_err());
    }
}
