use super::refresh::*;
use super::*;
use crate::nlp::ner::types::{Entity, EntitySource, EntityType};

fn archive() -> Result<Connection> {
    let mut db = Connection::open_in_memory()?;
    crate::db::repairs::migrate_archive(&mut db).unwrap();
    db.execute_batch(
        "INSERT INTO collections(id,name,created_at,updated_at) VALUES ('c','C',1,1);
         INSERT INTO items(id,title,collection_id,created_at,updated_at) VALUES ('i','I','c',1,1);
         INSERT INTO assets(id,item_id,path,type,created_at)
           VALUES ('a','i','a','image',1),('b','i','b','image',1);
         INSERT INTO extractions(id,asset_id,text_content,method,created_at)
           VALUES ('x','a','old','ocr',1),('y','b','other','ocr',2);
         INSERT INTO entities(id,item_id,asset_id,entity_type,value,source) VALUES
           ('a','i','a','person','old','llm'),('b','i','b','person','other',NULL),
           ('m','i','a','place','M','manual'),('n','i','a','place','N','manual_deleted');",
    )?;
    install(&mut db)?;
    db.execute_batch("UPDATE extractions SET text_content='edit' WHERE id='x'")?;
    Ok(db)
}

fn values(db: &Connection) -> Result<String> {
    db.query_row(
        "SELECT group_concat(value) FROM (SELECT value FROM entities ORDER BY value)",
        [],
        |r| r.get(0),
    )
}

fn place(value: &str) -> Entity {
    Entity {
        entity_type: EntityType::Place,
        value: value.into(),
        start_offset: 0,
        end_offset: 4,
        confidence: 0.9,
        source: EntitySource::RuleBased,
        model_name: None,
    }
}

#[test]
fn refresh_does_not_capture_changes_and_restores_applying() -> Result<()> {
    let mut db = archive()?;
    crate::sync::capture::ensure_capture(&db).unwrap();
    db.execute_batch(
        "INSERT OR REPLACE INTO sync_meta(key,value) VALUES ('capture_enabled','1');
                      DELETE FROM sync_meta WHERE key='applying';",
    )?;
    let mut queue = Queue::default();
    queue.poll(&db)?;
    let jobs = queue.poll(&db)?;
    let job = jobs.iter().find(|j| j.asset.is_some()).unwrap();
    let state = |db: &Connection| -> Result<(i64, Option<String>)> {
        db.query_row(
            "SELECT count(*),(SELECT value FROM sync_meta WHERE key='applying')
                      FROM sync_oplog WHERE table_name='entities'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    };
    assert!(finish(&mut db, job, vec![])?);
    assert_eq!(state(&db)?, (0, None));
    db.execute_batch(
        "INSERT INTO sync_meta(key,value) VALUES ('applying','0');
                      UPDATE extractions SET text_content='Roma' WHERE id='x';
                      CREATE TRIGGER reject_refresh BEFORE INSERT ON entities
                      BEGIN SELECT raise(ABORT,'reject'); END;",
    )?;
    queue.poll(&db)?;
    let jobs = queue.poll(&db)?;
    let job = jobs.iter().find(|j| j.asset.is_some()).unwrap();
    assert!(finish(&mut db, job, vec![place("Roma")]).is_err());
    assert_eq!(state(&db)?, (0, Some("0".into())));
    assert_eq!(values(&db)?, "M,N,other");
    db.execute_batch("DROP TRIGGER reject_refresh")?;
    assert!(finish(&mut db, job, vec![place("Roma")])?);
    assert_eq!(state(&db)?, (0, Some("0".into())));
    db.execute_batch("UPDATE entities SET value='manual edit' WHERE id='m'")?;
    assert_eq!(state(&db)?, (1, Some("0".into())));
    Ok(())
}

#[test]
fn sibling_pin_does_not_suppress_same_offsets_on_another_page() -> Result<()> {
    let mut db = archive()?;
    db.execute_batch(
        "UPDATE entities SET manual_lat=1, manual_lon=2, value='Lima',
                      entity_type='place', start_offset=0, end_offset=4 WHERE id='b'",
    )?;
    let mut queue = Queue::default();
    queue.poll(&db)?;
    for job in queue.poll(&db)? {
        run(&mut db, &job, |_| {
            Ok(vec![place("Roma"), place("M"), place("N")])
        })
        .unwrap();
    }
    assert_eq!(values(&db)?, "Lima,M,N,Roma");
    Ok(())
}

#[test]
fn mixed_evidence_extracts_changed_page_only_once() -> Result<()> {
    let mut db = archive()?;
    db.execute_batch(
        "INSERT INTO entities(id,item_id,entity_type,value) VALUES ('i','i','place','whole')",
    )?;
    let mut queue = Queue::default();
    queue.poll(&db)?;
    let mut inputs = vec![];
    for job in queue.poll(&db)? {
        run(&mut db, &job, |text| {
            inputs.push(text.to_owned());
            Ok(vec![place("Roma")])
        })
        .unwrap();
    }
    assert_eq!(inputs, ["edit"]);
    let count: i64 = db.query_row(
        "SELECT count(*) FROM alias_evidence_status WHERE status='current'",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(count, 1);
    Ok(())
}

#[test]
fn startup_and_live_edits_settle_once_and_failure_is_not_empty() -> Result<()> {
    let mut db = archive()?;
    let mut queue = Queue::default();
    assert!(queue.poll(&db)?.is_empty());
    db.execute_batch("UPDATE extractions SET text_content='final' WHERE id='x'")?;
    assert!(queue.poll(&db)?.is_empty());
    let jobs = queue.poll(&db)?;
    let job = jobs.iter().find(|j| j.asset.is_some()).unwrap();
    assert!(run(&mut db, job, |text| {
        assert_eq!(text, "final");
        Err("model missing".into())
    })
    .is_err());
    assert_eq!(values(&db)?, "M,N,old,other");
    assert!(queue.poll(&db)?.is_empty());
    assert!(run(&mut db, job, |_| Ok(vec![])).unwrap());
    assert_eq!(values(&db)?, "M,N,other");
    assert!(!run(&mut db, job, |_| panic!("already complete")).unwrap());
    Ok(())
}

#[test]
fn sibling_edit_invalidates_item_and_decisions_during_inference_survive() -> Result<()> {
    let mut db = archive()?;
    db.execute_batch("DELETE FROM entities WHERE id IN ('a','b');
                      INSERT INTO entities(id,item_id,entity_type,value) VALUES ('i','i','place','whole')")?;
    let mut queue = Queue::default();
    queue.poll(&db)?;
    let jobs = queue.poll(&db)?;
    let item = jobs.iter().find(|j| j.asset.is_none()).unwrap();
    let asset = jobs.iter().find(|j| j.asset.is_some()).unwrap();
    assert_eq!(snapshot(&mut db, item).unwrap().unwrap(), "edit other");
    assert!(snapshot(&mut db, asset).unwrap().is_none());
    db.execute_batch("UPDATE extractions SET text_content='new' WHERE id='y'")?;
    assert!(!finish(&mut db, item, vec![])?);
    db.execute_batch(
        "INSERT INTO entities(id,item_id,asset_id,entity_type,value,source) VALUES
                      ('a','i','a','person','old','llm'),('b','i','b','person','other',NULL)",
    )?;
    assert_eq!(snapshot(&mut db, asset).unwrap().unwrap(), "edit");
    db.execute_batch("UPDATE entities SET manual_lat=1,manual_lon=2 WHERE id='a'")?;
    let entities = ["M", "N", "Paris"].map(place);
    assert!(finish(&mut db, asset, entities.into())?);
    assert_eq!(values(&db)?, "M,N,Paris,old,other,whole");
    let status: String = db.query_row(
        "SELECT status FROM alias_evidence_status JOIN entities ON id=evidence_id
         WHERE manual_lat=1 AND manual_lon=2",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(status, "stale");
    let current: String = db.query_row(
        "SELECT value FROM alias_evidence_status JOIN entities ON id=evidence_id
         WHERE status='current' AND geo_status='skipped'",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(current, "Paris");
    Ok(())
}
