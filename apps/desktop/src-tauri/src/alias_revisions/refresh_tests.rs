use super::refresh::*;
use super::*;
use crate::nlp::ner::types::{Entity, EntitySource, EntityType};

fn archive() -> Result<Connection> {
    seed(Connection::open_in_memory()?)
}

fn seed(mut db: Connection) -> Result<Connection> {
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

#[cfg(feature = "local-ml")]
#[test]
fn watcher_notifies_second_edit_while_inference_is_held() -> Result<()> {
    use std::sync::mpsc::{channel, RecvTimeoutError};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.sqlite");
    let db = seed(crate::db::open::open_archive_connection(&path).unwrap())?;
    let (events, event) = channel();
    let (inputs, input) = channel();
    let (release, held) = channel();
    let (stop, stopped) = channel();
    let timeout = Duration::from_secs(5);
    let watcher = std::thread::spawn(move || {
        watch(
            &path,
            || events.send(()).unwrap(),
            || {
                matches!(
                    stopped.recv_timeout(Duration::from_millis(20)),
                    Err(RecvTimeoutError::Timeout)
                )
            },
            crate::db::open::open_archive_connection,
            move |text| {
                inputs.send(text.to_owned()).unwrap();
                if text == "edit" {
                    held.recv_timeout(timeout * 3).unwrap();
                }
                Ok(vec![place(text)])
            },
        );
    });
    event.recv_timeout(timeout).expect("startup notification");
    assert_eq!(input.recv_timeout(timeout).unwrap(), "edit");
    db.execute_batch("UPDATE extractions SET text_content='Roma' WHERE id='x'")?;
    let second = event.recv_timeout(timeout);
    let before_release = values(&db)?;
    release.send(()).unwrap();
    if second.is_ok() {
        assert_eq!(input.recv_timeout(timeout).unwrap(), "Roma");
        event
            .recv_timeout(timeout)
            .expect("postcommit notification");
        assert_eq!(values(&db)?, "M,N,Roma,other");
    }
    stop.send(()).unwrap();
    assert_eq!(
        event.recv_timeout(timeout),
        Err(RecvTimeoutError::Disconnected)
    );
    watcher.join().unwrap();
    second.expect("second edit must notify before inference is released");
    assert_eq!(before_release, "M,N,old,other");
    assert!(input.try_recv().is_err());
    Ok(())
}

#[cfg(feature = "local-ml")]
#[test]
fn watcher_retries_worker_open_on_ticks_and_settles_latest_edit() -> Result<()> {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.sqlite");
    let db = seed(crate::db::open::open_archive_connection(&path).unwrap())?;
    let (events, event) = channel();
    let (opens, opened) = channel();
    let timeout = Duration::from_secs(5);
    let mut tick = 0;
    let mut attempts = 0;
    let mut inputs = Vec::new();
    watch(
        &path,
        || events.send(()).unwrap(),
        || {
            tick += 1;
            if tick <= 2 {
                event.recv_timeout(timeout).expect("edit notification");
            }
            if tick <= 3 {
                assert_eq!(opened.recv_timeout(timeout).expect("worker open"), tick);
                assert_eq!(values(&db).unwrap(), "M,N,old,other");
                if tick == 1 {
                    db.execute_batch("UPDATE extractions SET text_content='Roma' WHERE id='x'")
                        .unwrap();
                }
                return true;
            }
            event
                .recv_timeout(timeout)
                .expect("postcommit notification");
            false
        },
        |path| {
            attempts += 1;
            opens.send(attempts).unwrap();
            if attempts <= 2 {
                return Err("temporarily unavailable".into());
            }
            crate::db::open::open_archive_connection(path)
        },
        |text| {
            inputs.push(text.to_owned());
            Ok(vec![place(text)])
        },
    );
    assert_eq!(attempts, 3);
    assert_eq!(inputs, ["Roma"]);
    assert_eq!(values(&db)?, "M,N,Roma,other");
    assert!(event.try_recv().is_err());
    Ok(())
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
    assert!(finish(&mut db, job, "edit", vec![])?);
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
    assert!(finish(&mut db, job, "Roma", vec![place("Roma")]).is_err());
    assert_eq!(state(&db)?, (0, Some("0".into())));
    assert_eq!(values(&db)?, "M,N,other");
    db.execute_batch("DROP TRIGGER reject_refresh")?;
    assert!(finish(&mut db, job, "Roma", vec![place("Roma")])?);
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
            Ok(vec![place("Roma"), place("Roma"), place("M"), place("N")])
        })
        .unwrap();
    }
    assert_eq!(values(&db)?, "Lima,M,N,Roma");
    Ok(())
}

#[cfg(feature = "local-ml")]
#[test]
fn watcher_keeps_first_unprotected_spacy_mention() -> Result<()> {
    let mut db = archive()?;
    db.execute_batch(
        "UPDATE extractions SET text_content='Lima Norte y Lima' WHERE id='x';
         UPDATE entities SET value='Lima Norte',start_offset=0,end_offset=10 WHERE id='m'",
    )?;
    let mut queue = Queue::default();
    queue.poll(&db)?;
    let jobs = queue.poll(&db)?;
    let job = jobs.iter().find(|j| j.asset.is_some()).unwrap();
    let raw = r#"===SPACY_NER_JSON_BEGIN===
        [{"value":"Lima","type":"place","start_offset":0,"end_offset":4},
         {"value":"Lima","type":"place","start_offset":13,"end_offset":17}]
        ===SPACY_NER_JSON_END==="#;
    assert!(run(&mut db, job, |text| {
        crate::nlp::ner::spacy::parse_spacy_mentions(text, &[], raw)
    })
    .unwrap());
    assert_eq!(values(&db)?, "Lima,Lima Norte,N,other");
    let span: (i64, i64) = db.query_row(
        "SELECT start_offset,end_offset FROM entities JOIN alias_evidence_status ON id=evidence_id
         WHERE value='Lima' AND status='current' AND geo_status='skipped'",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    assert_eq!(span, (13, 17));
    Ok(())
}

#[test]
fn protected_only_refresh_does_not_clear_or_certify() -> Result<()> {
    let mut db = archive()?;
    let mut queue = Queue::default();
    queue.poll(&db)?;
    let jobs = queue.poll(&db)?;
    let job = jobs.iter().find(|j| j.asset.is_some()).unwrap();
    let published = run(&mut db, job, |_| Ok(vec![place("M")])).unwrap();
    assert_eq!(values(&db)?, "M,N,old,other");
    assert!(!published);
    assert!(snapshot(&mut db, job).unwrap().is_some());
    Ok(())
}

#[test]
fn reordered_item_does_not_replace_clear_or_certify() -> Result<()> {
    for output in [vec![place("edit")], vec![]] {
        let mut db = archive()?;
        db.execute_batch(
            "DELETE FROM entities WHERE id IN ('a','b');
            INSERT INTO entities(id,item_id,entity_type,value) VALUES ('i','i','place','whole')",
        )?;
        let mut queue = Queue::default();
        queue.poll(&db)?;
        let jobs = queue.poll(&db)?;
        let job = jobs.iter().find(|j| j.asset.is_none()).unwrap();
        let text = snapshot(&mut db, job).unwrap().unwrap();
        assert_eq!(text, "edit other");
        db.execute_batch("UPDATE assets SET sort_index=2 WHERE id='a'")?;
        assert!(snapshot(&mut db, job).unwrap().is_none());
        let published = finish(&mut db, job, &text, output)?;
        assert_eq!(values(&db)?, "M,N,whole");
        assert!(!published);
        assert!(queue.poll(&db)?.is_empty());
        let reordered = queue.poll(&db)?;
        assert_eq!(reordered.len(), 1);
        assert!(reordered[0].asset.is_none());
        assert_eq!(
            snapshot(&mut db, &reordered[0]).unwrap().unwrap(),
            "other edit"
        );
    }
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
fn delayed_wake_cannot_start_the_quiet_interval_for_later_edits() -> Result<()> {
    let mut db = archive()?;
    let mut queue = Queue::default();
    let queued = high_water(&db)?;
    assert!(queue.poll_through(&db, queued)?.is_empty());

    // This tick was queued before the burst, but consumed after it.
    db.execute_batch(
        "UPDATE extractions SET text_content='Lima' WHERE id='x';
         UPDATE extractions SET text_content='Roma' WHERE id='x';",
    )?;
    for job in queue.poll_through(&db, queued)? {
        assert!(!run(&mut db, &job, |_| panic!("obsolete input")).unwrap());
    }
    let latest = high_water(&db)?;
    assert!(queue.poll_through(&db, latest)?.is_empty());
    assert_eq!(values(&db)?, "M,N,old,other");

    let mut inputs = Vec::new();
    for job in queue.poll_through(&db, latest)? {
        run(&mut db, &job, |text| {
            inputs.push(text.to_owned());
            Ok(vec![place(text)])
        })
        .unwrap();
    }
    assert_eq!(inputs, ["Roma"]);
    assert_eq!(values(&db)?, "M,N,Roma,other");
    assert!(queue.poll_through(&db, latest)?.is_empty());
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
    assert!(!finish(&mut db, item, "edit other", vec![])?);
    db.execute_batch(
        "INSERT INTO entities(id,item_id,asset_id,entity_type,value,source) VALUES
                      ('a','i','a','person','old','llm'),('b','i','b','person','other',NULL)",
    )?;
    assert_eq!(snapshot(&mut db, asset).unwrap().unwrap(), "edit");
    db.execute_batch("UPDATE entities SET manual_lat=1,manual_lon=2 WHERE id='a'")?;
    let entities = ["M", "N", "Paris"].map(place);
    assert!(finish(&mut db, asset, "edit", entities.into())?);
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
