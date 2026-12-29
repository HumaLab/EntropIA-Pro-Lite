use super::*;
use crate::settings::set_setting;

fn archive() -> (Connection, Scope) {
    let mut db = Connection::open_in_memory().unwrap();
    crate::db::repairs::migrate_archive(&mut db).unwrap();
    crate::alias_revisions::install(&mut db).unwrap();
    db.execute_batch(
        "INSERT INTO collections(id,name,created_at,updated_at) VALUES ('c','C',1,1);
         INSERT INTO items(id,title,collection_id,created_at,updated_at) VALUES ('i','I','c',1,1);
         INSERT INTO assets(id,item_id,path,type,created_at)
           VALUES ('a','i','a','image',1),('b','i','b','image',2);
         INSERT INTO extractions(id,asset_id,text_content,method,created_at)
           VALUES ('x','a','😀 Ana visita Lima','ocr',1);
         INSERT INTO triples(id,item_id,asset_id,subject,predicate,object) VALUES
           ('old','i','a','old','is','old'),('sibling','i','b','Ana','visita','Lima');",
    )
    .unwrap();
    set_setting(
        &db,
        "openai_compatible_base_url",
        "https://example.test/private",
    )
    .unwrap();
    set_setting(&db, "openrouter_model_custom_server", "custom-model").unwrap();
    let scope =
        serde_json::from_str(r#"{"itemId":"i","assetId":"a","changeId":1,"stream":"triples"}"#)
            .unwrap();
    (db, scope)
}

#[test]
fn consent_binds_scope_route_and_input_without_disclosing_paths() {
    let (mut db, mut scope) = archive();
    let confirmed = preview(&mut db, &scope).unwrap();
    let json = serde_json::to_value(&confirmed).unwrap();
    assert_eq!(json["endpoint"], "https://example.test");
    assert!(json["endpointId"].is_string());
    assert!(!json.to_string().contains("private"));
    // Never poll the transport future.
    assert!(prepare(&mut db, &scope, &confirmed).is_some());
    scope.stream = Kind::Entities;
    assert!(prepare(&mut db, &scope, &confirmed).is_none());
    scope.stream = Kind::Triples;
    set_setting(
        &db,
        "openai_compatible_base_url",
        "https://example.test/other",
    )
    .unwrap();
    assert!(prepare(&mut db, &scope, &confirmed).is_none());
    set_setting(
        &db,
        "openai_compatible_base_url",
        "https://example.test/private",
    )
    .unwrap();
    db.execute_batch("UPDATE extractions SET text_content='changed'")
        .unwrap();
    assert!(prepare(&mut db, &scope, &confirmed).is_none());
    assert!(!finish(
        &mut db,
        &scope,
        &confirmed,
        Output::Triples(vec![])
    ));
    assert_eq!(
        db.query_row("SELECT count(*) FROM triples", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
}

#[test]
fn keeper_requires_fresh_consent_and_refresh_respects_moved_decisions() {
    use crate::alias_revisions::{current_revision, move_package_page};
    let (mut db, mut scope) = archive();
    db.execute_batch(
        "INSERT INTO items(id,title,collection_id,created_at,updated_at) VALUES ('j','J','c',1,1);
         INSERT INTO alias_manual_writes(id,item_id,asset_id,subject,predicate,object,created_at)
           VALUES ('manual','i','a','Ana','visita','Roma',1);
         INSERT INTO entities(id,item_id,asset_id,entity_type,value,source,start_offset,end_offset)
           VALUES ('deleted','i','a','place','Lima','manual_deleted',13,17);",
    )
    .unwrap();
    let old = preview(&mut db, &scope).unwrap();
    let mut queue = refresh::Queue::default();
    assert!(queue.poll(&db).unwrap().is_empty());
    let tx = db.transaction().unwrap();
    move_package_page(&tx, "i", "j", "a").unwrap();
    tx.execute("UPDATE assets SET item_id='j' WHERE id='a'", [])
        .unwrap();
    tx.commit().unwrap();
    assert!(prepare(&mut db, &scope, &old).is_none());
    assert!(!finish(&mut db, &scope, &old, Output::Triples(vec![])));
    scope.item_id = "j".into();
    scope.change_id = current_revision(&db, "j", Some("a")).unwrap();
    assert!(prepare(&mut db, &scope, &old).is_none());
    let fresh = preview(&mut db, &scope).unwrap();
    assert!(finish(&mut db, &scope, &fresh, Output::Triples(vec![])));
    let remaining: String = db
        .query_row("SELECT id FROM triples WHERE asset_id='a'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(remaining, "manual");
    for job in queue.poll(&db).unwrap() {
        assert!(refresh::snapshot(&mut db, &job).unwrap().is_none());
    }
    let jobs = queue.poll(&db).unwrap();
    let page = jobs.iter().find(|job| job.asset.is_some()).unwrap();
    let text = refresh::snapshot(&mut db, page).unwrap().unwrap();
    let mentions = ner::openrouter::parse_alias_entities(
        &text,
        r#"[{"type":"LOC","value":"Lima","start_offset":13,"end_offset":17}]"#,
        "test",
    )
    .unwrap();
    assert!(!refresh::finish(&mut db, page, &text, mentions).unwrap());
    scope.stream = Kind::Entities;
    assert!(preview(&mut db, &scope).is_ok());
}

#[test]
fn replacement_keeps_manual_ids_and_siblings_with_utf16_highlighting() {
    let (mut db, scope) = archive();
    let confirmed = preview(&mut db, &scope).unwrap();
    db.execute_batch(
        "INSERT INTO alias_manual_writes(id,item_id,asset_id,subject,predicate,object,created_at)
           VALUES ('manual','i','a','Ana','visita','Roma',1);",
    )
    .unwrap();
    let triple = |object: &str| LlmTriple {
        subject: "Ana".into(),
        predicate: "visita".into(),
        object: object.into(),
        evidence: Some("Ana visita Lima".into()),
    };
    let output = Output::Triples(vec![triple("Roma"), triple("Lima"), triple("Lima")]);
    assert!(finish(&mut db, &scope, &confirmed, output));
    assert!(prepare(&mut db, &scope, &confirmed).is_none());
    assert!(!finish(
        &mut db,
        &scope,
        &confirmed,
        Output::Triples(vec![])
    ));
    let state: (i64, String, i64, i64) = db
        .query_row(
            "SELECT (SELECT count(*) FROM triples), (SELECT triple_id FROM alias_manual_triples),
                evidence_start, evidence_end FROM triples WHERE asset_id='a' AND object='Lima'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(state, (3, "manual".into(), 3, 18));
}

#[test]
fn aggregate_consent_requires_a_fresh_scope_after_reordering() {
    let (mut db, mut scope) = archive();
    db.execute_batch(
        "UPDATE triples SET asset_id=NULL;
         INSERT INTO extractions(id,asset_id,text_content,method,created_at)
           VALUES ('y','b','other','ocr',2);",
    )
    .unwrap();
    assert!(preview(&mut db, &scope).is_err());
    scope.asset_id = None;
    scope.change_id = 2;
    let confirmed = preview(&mut db, &scope).unwrap();
    db.execute_batch("UPDATE assets SET sort_index=1 WHERE id='b'")
        .unwrap();
    assert!(prepare(&mut db, &scope, &confirmed).is_some());
    db.execute_batch("UPDATE assets SET sort_index=5 WHERE id='a'")
        .unwrap();
    assert!(prepare(&mut db, &scope, &confirmed).is_none());
    assert!(!finish(
        &mut db,
        &scope,
        &confirmed,
        Output::Triples(vec![])
    ));
    assert!(preview(&mut db, &scope).is_err());
    scope.change_id = crate::alias_revisions::current_revision(&db, &scope.item_id, None).unwrap();
    assert!(!finish(
        &mut db,
        &scope,
        &confirmed,
        Output::Triples(vec![])
    ));
    let updated = preview(&mut db, &scope).unwrap();
    assert!(finish(&mut db, &scope, &updated, Output::Triples(vec![])));
}

#[test]
fn confirmed_replacements_do_not_sync_but_manual_writes_still_do() {
    let (mut db, mut scope) = archive();
    db.execute_batch(
        "INSERT INTO entities(id,item_id,asset_id,entity_type,value,source)
         VALUES ('old','i','a','person','Old','llm');",
    )
    .unwrap();
    crate::sync::capture::ensure_capture(&db).unwrap();
    db.execute_batch(
        "INSERT OR REPLACE INTO sync_meta(key,value) VALUES ('capture_enabled','1');
         DELETE FROM sync_meta WHERE key='applying';
         DELETE FROM sync_oplog;",
    )
    .unwrap();
    let state = |db: &Connection| -> (i64, i64, bool) {
        db.query_row(
            "SELECT (SELECT count(*) FROM sync_oplog WHERE table_name='triples'),
                    (SELECT count(*) FROM sync_oplog WHERE table_name='entities'),
                    EXISTS(SELECT 1 FROM sync_meta WHERE key='applying')",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap()
    };
    let confirmed = preview(&mut db, &scope).unwrap();
    let output = Output::Triples(vec![LlmTriple {
        subject: "Ana".into(),
        predicate: "visita".into(),
        object: "Lima".into(),
        evidence: None,
    }]);
    assert!(finish(&mut db, &scope, &confirmed, output));
    let after_triples = state(&db);
    scope.stream = Kind::Entities;
    let confirmed = preview(&mut db, &scope).unwrap();
    assert!(finish(
        &mut db,
        &scope,
        &confirmed,
        Output::Entities(vec![])
    ));
    assert_eq!((after_triples, state(&db)), ((0, 0, false), (0, 0, false)));
    db.execute_batch(
        "INSERT INTO alias_manual_writes(id,item_id,asset_id,subject,predicate,object,created_at)
           VALUES ('manual','i','a','Ana','visita','Roma',1);
         INSERT INTO entities(id,item_id,asset_id,entity_type,value,source)
           VALUES ('manual','i','a','person','Ana','manual');",
    )
    .unwrap();
    assert_eq!(state(&db), (1, 1, false));
}

#[test]
fn confirmed_ner_protects_occurrences_before_dedup_and_never_clears_on_suppression() {
    let (mut db, mut scope) = archive();
    scope.stream = Kind::Entities;
    let text = "Lima Norte y Lima";
    db.execute("UPDATE extractions SET text_content=?1", [text])
        .unwrap();
    scope.change_id = crate::alias_revisions::current_revision(&db, "i", Some("a")).unwrap();
    let confirmed = preview(&mut db, &scope).unwrap();
    let parse = |raw: &str| {
        Output::Entities(ner::openrouter::parse_alias_entities(text, raw, "test").unwrap())
    };
    let first = r#"{"type":"LOC","value":"Lima","start_offset":0,"end_offset":4}"#;
    let second = r#"{"type":"LOC","value":"Lima","start_offset":13,"end_offset":17}"#;
    let protected = parse(&format!("[{first}]"));
    let both = parse(&format!("[{first},{second},{second}]"));
    db.execute_batch(
        "INSERT INTO entities(id,item_id,asset_id,entity_type,value,source,start_offset,end_offset)
         VALUES ('m','i','a','place','Lima Norte','manual',0,10),
                ('old','i','a','place','Old','llm',0,3);",
    )
    .unwrap();
    let state = |db: &Connection| -> (String, i64) {
        db.query_row(
            "SELECT group_concat(value || ':' || start_offset || '-' || end_offset),
          (SELECT count(*) FROM alias_revision_completions)
          FROM (SELECT * FROM entities ORDER BY start_offset,id)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    };
    assert!(!finish(&mut db, &scope, &confirmed, protected));
    assert_eq!(state(&db), ("Lima Norte:0-10,Old:0-3".into(), 0));
    assert!(finish(&mut db, &scope, &confirmed, both));
    assert_eq!(state(&db), ("Lima Norte:0-10,Lima:13-17".into(), 1));
}

#[test]
fn remote_entities_preserve_decisions_without_certifying_pins() {
    let (mut db, mut scope) = archive();
    scope.stream = Kind::Entities;
    let confirmed = preview(&mut db, &scope).unwrap();
    db.execute_batch(
        "INSERT INTO entities(id,item_id,asset_id,entity_type,value,source,manual_lat) VALUES
           ('pin','i','a','place','Pin','llm',1),('m','i','a','person','M','manual',NULL),
           ('n','i','a','person','N','manual_deleted',NULL),('old','i','a','person','Old','llm',NULL);",
    ).unwrap();
    assert!(finish(
        &mut db,
        &scope,
        &confirmed,
        Output::Entities(vec![])
    ));
    let state: (String, String) = db
        .query_row(
            "SELECT (SELECT group_concat(id) FROM (SELECT id FROM entities ORDER BY id)),
                status FROM alias_evidence_status WHERE evidence_id='pin'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(state, ("m,n,pin".into(), "stale".into()));
}
