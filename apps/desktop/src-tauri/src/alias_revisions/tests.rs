use super::*;

fn seed(db: &mut Connection) -> Result<()> {
    crate::db::repairs::migrate_archive(db).unwrap();
    db.execute_batch(
        "INSERT INTO collections(id,name,created_at,updated_at) VALUES ('c','C',1,1);
         INSERT INTO items(id,title,collection_id,created_at,updated_at)
           VALUES ('i','I','c',1,1),('j','J','c',1,1);
         INSERT INTO assets(id,item_id,path,type,created_at)
           VALUES ('a','i','a','image',1),('b','i','b','image',1),('d','j','d','audio',1);
         INSERT INTO extractions(id,asset_id,text_content,method,created_at)
           VALUES ('x','a','original','ocr',1);
         INSERT INTO entities(id,item_id,asset_id,entity_type,value,source) VALUES
           ('a','i','a','person','A','llm'),('b','i','b','person','B',NULL),
           ('i','i',NULL,'person','I',NULL),('j','j',NULL,'person','J',NULL),
           ('m','i','a','person','M','manual'),('n','i','a','person','N','manual_deleted');
         INSERT INTO triples(id,item_id,asset_id,subject,predicate,object) VALUES
           ('ta','i','a','a','is','A'),('ti','i',NULL,'i','is','I'),
           ('tb','i','b','b','is','B');",
    )
}

fn ids(db: &Connection, status: &str) -> Result<String> {
    db.query_row(
        "SELECT coalesce(group_concat(evidence_id), '') FROM
           (SELECT evidence_id FROM alias_evidence_status WHERE status=? ORDER BY evidence_id)",
        [status],
        |r| r.get(0),
    )
}

fn token(db: &Connection, asset: Option<&str>) -> Result<i64> {
    db.query_row(
        "SELECT change_id FROM alias_revision_scopes WHERE item_id='i' AND asset_id IS ?",
        [asset],
        |r| r.get(0),
    )
}

#[test]
fn keep_reorder_invalidates_only_completed_item_evidence() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    seed(&mut db)?;
    db.execute_batch(
        "INSERT INTO extractions(id,asset_id,text_content,method,created_at)
         VALUES ('y','b','second','ocr',2);",
    )?;
    install(&mut db)?;
    for scope in [None, Some("a"), Some("b")] {
        for stream in [Stream::Entities, Stream::Triples] {
            assert!(publish(&mut db, "i", scope, 0, stream, |_| Ok(()))?);
        }
    }
    db.execute_batch("UPDATE assets SET sort_index=sort_index WHERE id='a'")?;
    assert_eq!(token(&db, None)?, 0);
    db.execute_batch("UPDATE assets SET sort_index=2 WHERE id='a'")?;
    assert!(token(&db, None)? > 0);
    assert_eq!(ids(&db, "stale")?, "i,ti");
    assert_eq!(ids(&db, "current")?, "a,b,ta,tb");
    Ok(())
}

#[test]
fn renumbering_without_crossings_keeps_completed_scopes() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    seed(&mut db)?;
    db.execute_batch(
        "UPDATE assets SET sort_index=CASE id WHEN 'a' THEN 1 ELSE 2 END;
         INSERT INTO extractions(id,asset_id,text_content,method,created_at)
         VALUES ('y','b','second','ocr',2);",
    )?;
    install(&mut db)?;
    for scope in [None, Some("a"), Some("b")] {
        for stream in [Stream::Entities, Stream::Triples] {
            assert!(publish(&mut db, "i", scope, 0, stream, |_| Ok(()))?);
        }
    }
    // Move the upper bound first so no intermediate layout crosses a sibling.
    db.execute_batch(
        "BEGIN;
         UPDATE assets SET sort_index=20 WHERE id='b';
         UPDATE assets SET sort_index=10 WHERE id='a';
         COMMIT;",
    )?;
    assert_eq!(token(&db, None)?, 0);
    assert_eq!(ids(&db, "current")?, "a,b,i,ta,tb,ti");
    Ok(())
}

#[test]
fn layout_crossings_include_ties_at_both_ends_in_each_text_stream() -> Result<()> {
    for transcription in [false, true] {
        for sibling_time in [0, 1] {
            let mut db = Connection::open_in_memory()?;
            seed(&mut db)?;
            db.execute_batch("UPDATE assets SET sort_index=2 WHERE item_id='i'")?;
            if transcription {
                db.execute(
                    "INSERT INTO transcriptions(id,asset_id,text_content,model,created_at)
                     VALUES ('u','a','one','model',1),('t','b','two','model',?)",
                    [sibling_time],
                )?;
            } else {
                db.execute(
                    "INSERT INTO extractions(id,asset_id,text_content,method,created_at)
                     VALUES ('y','b','second','ocr',?)",
                    [sibling_time],
                )?;
            }
            install(&mut db)?;
            // At index 2, 'a' precedes 'b' by id only when timestamps tie.
            // Leave and re-enter that tie from each side.
            let a_first = sibling_time == 1;
            for (index, crosses) in [(3, a_first), (2, a_first), (1, !a_first), (2, !a_first)] {
                let before = token(&db, None)?;
                db.execute("UPDATE assets SET sort_index=? WHERE id='a'", [index])?;
                assert_eq!(token(&db, None)?, before + i64::from(crosses));
                assert_eq!(token(&db, Some("a"))?, 0);
            }
        }
    }
    Ok(())
}

#[test]
fn only_siblings_in_the_same_text_stream_can_cross() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    seed(&mut db)?;
    db.execute_batch(
        "INSERT INTO transcriptions(id,asset_id,text_content,model,created_at)
         VALUES ('t','b','speech','model',1);",
    )?;
    install(&mut db)?;
    db.execute_batch("UPDATE assets SET sort_index=3 WHERE id='a'")?;
    assert_eq!(token(&db, None)?, 0);
    db.execute_batch(
        "INSERT INTO transcriptions(id,asset_id,text_content,model,created_at)
         VALUES ('u','a','','model',1);",
    )?;
    let previous = token(&db, None)?;
    db.execute_batch("UPDATE assets SET sort_index=0 WHERE id='a'")?;
    assert!(token(&db, None)? > previous);
    assert_eq!(token(&db, Some("a"))?, previous);
    Ok(())
}

#[test]
fn timestamp_only_crossings_change_the_item_but_not_page_tokens() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    seed(&mut db)?;
    db.execute_batch(
        "INSERT INTO extractions(id,asset_id,text_content,method,created_at)
         VALUES ('y','b','second','ocr',2);
         INSERT INTO transcriptions(id,asset_id,text_content,model,created_at)
         VALUES ('u','a','one','model',1),('t','b','two','model',2);",
    )?;
    install(&mut db)?;
    db.execute_batch("UPDATE extractions SET created_at=2 WHERE asset_id='a'")?;
    assert_eq!(token(&db, None)?, 0);
    db.execute_batch("UPDATE extractions SET created_at=3 WHERE asset_id='a'")?;
    let first = token(&db, None)?;
    assert!(first > 0);
    db.execute_batch("UPDATE transcriptions SET created_at=3 WHERE asset_id='a'")?;
    assert!(token(&db, None)? > first);
    assert_eq!(token(&db, Some("a"))?, 0);
    Ok(())
}

#[test]
fn installed_mixed_offsets_follow_tied_sources_and_empty_separators() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    seed(&mut db)?;
    install(&mut db)?;
    db.execute_batch(
        "DROP VIEW alias_page_positions;
         CREATE VIEW alias_page_positions AS SELECT 1 AS shift;
         DROP TRIGGER alias_text_asset_layout;
         CREATE TRIGGER alias_text_asset_layout AFTER UPDATE ON assets BEGIN SELECT 1; END;
         INSERT INTO assets(id,item_id,path,type,created_at) VALUES ('0','i','0','image',3);
         INSERT INTO extractions(id,asset_id,text_content,method,created_at)
         VALUES ('y','b','B','ocr',1),('z','0','','ocr',1);
         INSERT INTO transcriptions(id,asset_id,text_content,model,created_at)
         VALUES ('v','b','T','model',1),('u','a','A','model',1),('t','0','Z','model',1);",
    )?;
    install(&mut db)?;
    let offsets: String = db.query_row(
        "SELECT group_concat(asset_id || ':' || page_start || ':' || shift) FROM
          (SELECT * FROM alias_page_positions WHERE size>0 ORDER BY page_start+shift)",
        [],
        |r| r.get(0),
    )?;
    // Aggregate: ' original B Z A T'; page texts: 'Z', 'original A', 'B T'.
    assert_eq!(offsets, "a:0:1,b:0:10,0:0:12,a:9:5,b:2:14");
    let previous = token(&db, None)?;
    db.execute_batch("UPDATE assets SET sort_index=1 WHERE id='0'")?;
    assert!(token(&db, None)? > previous);
    Ok(())
}

#[test]
fn moving_a_page_invalidates_both_completed_items() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    seed(&mut db)?;
    install(&mut db)?;
    for item in ["i", "j"] {
        assert!(publish(&mut db, item, None, 0, Stream::Entities, |_| Ok(
            ()
        ))?);
    }
    db.execute_batch("UPDATE assets SET item_id='j', path='moved', sort_index=1 WHERE id='a'")?;
    assert_eq!(ids(&db, "stale")?, "a,i,j,ta,ti");
    assert_eq!(current_revision(&db, "j", Some("a"))?, 0);
    Ok(())
}

#[test]
fn keeper_preserves_baseline_proofs_without_scheduling_legacy_text() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    seed(&mut db)?;
    install(&mut db)?;
    assert!(publish(
        &mut db,
        "i",
        Some("a"),
        0,
        Stream::Entities,
        |_| Ok(())
    )?);
    let tx = db.transaction()?;
    move_package_page(&tx, "i", "j", "a")?;
    tx.execute("UPDATE assets SET item_id='j' WHERE id='a'", [])?;
    tx.commit()?;
    assert_eq!(current_revision(&db, "j", Some("a"))?, 0);
    assert_eq!(ids(&db, "current")?, "a");
    assert_eq!(ids(&db, "unverified")?, "b,ta,tb");
    assert_eq!(ids(&db, "stale")?, "i,j,ti");
    let mut queue = refresh::Queue::default();
    assert!(queue.poll(&db)?.is_empty());
    assert!(queue.poll(&db)?.iter().all(|job| job.asset.is_none()));
    Ok(())
}

#[test]
fn legacy_survives_install_and_rollback_but_not_a_committed_edit() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("archive.sqlite");
    let mut db = crate::db::open::open_archive_connection(&path).unwrap();
    seed(&mut db)?;
    install(&mut db)?;
    db.execute_batch(
        "UPDATE extractions SET text_content=text_content;
         UPDATE processing_asset_revisions SET embedding_completed_revision=source_revision;
         BEGIN; UPDATE extractions SET text_content='discard'; ROLLBACK;",
    )?;
    assert_eq!(ids(&db, "unverified")?, "a,b,i,j,ta,tb,ti");
    assert_eq!(token(&db, Some("a"))?, 0);
    db.execute_batch("UPDATE extractions SET text_content='OCRC';")?;
    assert_eq!(ids(&db, "stale")?, "a,i,ta,ti");
    drop(db);
    let mut db = crate::db::open::open_archive_connection(&path).unwrap();
    crate::db::repairs::migrate_archive(&mut db).unwrap();
    install(&mut db)?;
    assert_eq!(ids(&db, "stale")?, "a,i,ta,ti");
    assert_eq!(ids(&db, "unverified")?, "b,j,tb");
    let rows: i64 = db.query_row("SELECT count(*) FROM entities", [], |r| r.get(0))?;
    assert_eq!(rows, 6);
    Ok(())
}

#[test]
fn startup_retires_legacy_tied_aggregates_once_after_audit() -> Result<()> {
    for legacy_alias in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("archive.sqlite");
        let mut db = crate::db::open::open_archive_connection(&path).unwrap();
        crate::db::repairs::migrate_archive(&mut db).unwrap();
        db.execute_batch(
            "INSERT INTO collections(id,name,created_at,updated_at) VALUES ('c','C',1,1);
             INSERT INTO items(id,title,collection_id,created_at,updated_at)
               VALUES ('k','K','c',1,1),('l','L','c',1,1),('i','I','c',1,1);
             INSERT INTO assets(id,item_id,path,type,created_at) VALUES
               ('z','k','z','image',1),('a','k','a','image',1),
               ('v','l','v','audio',1),('u','l','u','audio',1);
             INSERT INTO extractions(id,asset_id,text_content,method,created_at)
               VALUES ('xz','z','Zoe','ocr',5),('xa','a','Ana','ocr',5);
             INSERT INTO transcriptions(id,asset_id,text_content,model,created_at) VALUES
               ('tz','z','ZZ','m',4),('ta','a','AA','m',4),
               ('tv','v','V','m',4),('tu','u','U','m',4);
             INSERT INTO entities(id,item_id,asset_id,entity_type,value,start_offset,end_offset,source)
               VALUES ('page','k','z','person','Zoe',0,3,'llm'),
                      ('whole','k',NULL,'person','Zoe',0,3,'llm'),
                      ('human','k',NULL,'person','Zoe',0,3,'manual');
             INSERT INTO triples(id,item_id,asset_id,subject,predicate,object)
               VALUES ('speech','l',NULL,'V','is','U'),('both','k',NULL,'Zoe','is','ZZ'),
                      ('ti','i',NULL,'I','is','untied');",
        )?;
        // Pin the legacy insertion-order outcome rather than relying on the query plan.
        let old_text: String = db.query_row(
            "SELECT group_concat(text_content,' ') FROM (
                SELECT x.text_content,0 AS kind,a.sort_index,x.created_at,x.rowid
                FROM extractions x JOIN assets a ON a.id=x.asset_id WHERE a.item_id='k'
                UNION ALL
                SELECT t.text_content,1,a.sort_index,t.created_at,t.rowid
                FROM transcriptions t JOIN assets a ON a.id=t.asset_id WHERE a.item_id='k'
                ORDER BY 2,3,4,5)",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(old_text, "Zoe Ana ZZ AA");
        if legacy_alias {
            install(&mut db)?;
            db.execute_batch(
                "DROP TABLE IF EXISTS alias_layout_upgrade;
                 DROP VIEW alias_page_positions;
                 CREATE VIEW alias_page_positions AS SELECT 1 AS shift;
                 INSERT INTO alias_manual_writes(id,item_id,subject,predicate,object,created_at)
                   VALUES ('kept','k','Zoe','is','human',1);",
            )?;
            for asset in [None, Some("z")] {
                assert!(publish(&mut db, "k", asset, 0, Stream::Entities, |_| Ok(
                    ()
                ))?);
            }
            for item in ["k", "l", "i"] {
                assert!(publish(
                    &mut db,
                    item,
                    None,
                    0,
                    Stream::Triples,
                    |_| Ok(())
                )?);
            }
            assert_eq!(ids(&db, "current")?, "both,page,speech,ti,whole");
            db.execute_batch(
                "CREATE TRIGGER planted BEFORE INSERT ON alias_revision_changes
                 BEGIN SELECT raise(ABORT,'unaudited write'); END;",
            )?;
        }
        let startup = || -> Result<Connection> {
            let mut db = crate::db::open::open_archive_connection(&path).unwrap();
            crate::db::repairs::migrate_archive(&mut db).unwrap();
            install(&mut db)?;
            crate::db::schema_audit::audit_and_repair(&mut db, dir.path()).unwrap();
            Ok(db)
        };
        drop(db);
        let mut db = startup()?;
        assert_eq!(
            crate::nlp::text_provider::get_item_text(&db, "k").unwrap(),
            "Ana Zoe AA ZZ"
        );
        assert_eq!(ids(&db, "stale")?, "both,speech,whole");
        assert_eq!(current_revision(&db, "k", Some("z"))?, 0);
        assert_eq!(token(&db, None)?, 0);
        if legacy_alias {
            assert_eq!(ids(&db, "current")?, "page,ti");
        }
        let revision = current_revision(&db, "k", None)?;
        let speech = current_revision(&db, "l", None)?;
        assert!(publish(
            &mut db,
            "k",
            None,
            revision,
            Stream::Entities,
            |tx| {
                tx.execute(
                    "UPDATE entities SET start_offset=4,end_offset=7 WHERE id='whole'",
                    [],
                )?;
                Ok(())
            }
        )?);
        drop(db);
        let db = startup()?;
        assert_eq!(current_revision(&db, "k", None)?, revision);
        assert_eq!(current_revision(&db, "l", None)?, speech);
        assert_eq!(ids(&db, "stale")?, "both,speech");
    }
    Ok(())
}

#[test]
fn startup_audit_preserves_revision_tracking_and_repairs_manual_writes() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("archive.sqlite");
    let audit =
        |db: &mut Connection| crate::db::schema_audit::audit_and_repair(db, dir.path()).unwrap();
    let mut db = crate::db::open::open_archive_connection(&path).unwrap();
    seed(&mut db)?;
    install(&mut db)?;
    audit(&mut db);
    db.execute_batch("UPDATE extractions SET text_content='changed';")?;
    assert_eq!(ids(&db, "stale")?, "a,i,ta,ti");
    drop(db);
    let mut db = crate::db::open::open_archive_connection(&path).unwrap();
    crate::db::repairs::migrate_archive(&mut db).unwrap();
    install(&mut db)?;
    assert!(audit(&mut db).is_clean());
    assert_eq!(ids(&db, "stale")?, "a,i,ta,ti");
    let edit: String = db.query_row(
        "SELECT sql FROM sqlite_master WHERE type='trigger' AND name='alias_manual_edit'",
        [],
        |row| row.get(0),
    )?;
    db.execute_batch(
        "DROP VIEW alias_manual_writes;
         CREATE VIEW alias_manual_writes AS SELECT * FROM triples WHERE 0;
         CREATE TRIGGER alias_manual_create INSTEAD OF INSERT ON alias_manual_writes
         BEGIN SELECT 1; END;",
    )?;
    // A canonical trigger must also be restored when its parent view is dropped.
    db.execute_batch(&edit)?;
    assert!(!audit(&mut db).is_clean());
    assert!(audit(&mut db).is_clean());
    db.execute_batch(
        "INSERT INTO alias_manual_writes(id,item_id,subject,predicate,object,created_at)
         VALUES ('human','i','A','is','B',1);
         UPDATE alias_manual_writes SET object='C' WHERE id='human';",
    )?;
    let value: String = db.query_row(
        "SELECT object FROM triples JOIN alias_manual_triples ON triple_id=id WHERE id='human'",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(value, "C");
    Ok(())
}

#[test]
fn tracks_first_revision_and_reprocessing_without_duplicate_history() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    seed(&mut db)?;
    install(&mut db)?;
    install(&mut db)?;
    db.execute_batch(
        "INSERT INTO transcriptions(id,asset_id,text_content,model,created_at)
           VALUES ('t','d','first','model',1);
         UPDATE transcriptions SET text_content='manual';
         DELETE FROM transcriptions;
         UPDATE extractions SET method='reprocessed';
         DELETE FROM extractions;
         INSERT INTO extractions(id,asset_id,text_content,method,created_at)
           VALUES ('y','a','new','ocr',2);",
    )?;
    assert_eq!(ids(&db, "stale")?, "a,i,j,ta,ti");
    let trace: String = db.query_row(
        "SELECT group_concat(entry) FROM (SELECT asset_id || source_revision || ':' || reason AS entry
         FROM alias_revision_changes ORDER BY change_id)",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(
        trace,
        "d1:transcription_insert,d2:transcription_update,d3:transcription_delete,\
         a2:extraction_update,a3:extraction_delete,a4:extraction_insert"
    );
    Ok(())
}

#[test]
fn cascading_text_removal_rejects_late_item_results_but_preserves_siblings() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    seed(&mut db)?;
    install(&mut db)?;
    db.execute_batch("PRAGMA foreign_keys=ON; UPDATE extractions SET text_content='edit';")?;
    let item = token(&db, None)?;
    assert!(publish(
        &mut db,
        "i",
        None,
        item,
        Stream::Entities,
        |_| Ok(())
    )?);
    assert!(publish(
        &mut db,
        "i",
        Some("b"),
        0,
        Stream::Triples,
        |_| Ok(())
    )?);
    db.execute_batch("DELETE FROM assets WHERE id='a';")?;
    assert!(token(&db, None)? > item);
    assert!(!publish(
        &mut db,
        "i",
        None,
        item,
        Stream::Entities,
        |_| panic!()
    )?);
    assert_eq!(ids(&db, "current")?, "tb");
    assert_eq!(ids(&db, "stale")?, "a,i,ta,ti");
    assert_eq!(token(&db, Some("b"))?, 0);
    Ok(())
}

#[test]
fn only_published_evidence_is_current_after_ungated_inserts_and_rewrites() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    seed(&mut db)?;
    install(&mut db)?;
    db.execute_batch("UPDATE extractions SET text_content='edit';")?;
    let item = token(&db, None)?;
    for stream in [Stream::Entities, Stream::Triples] {
        assert!(publish(&mut db, "i", None, item, stream, |_| Ok(()))?);
    }
    db.execute_batch(
        "INSERT INTO entities(id,item_id,entity_type,value) VALUES ('late','i','person','old');
         INSERT INTO triples(id,item_id,subject,predicate,object) VALUES ('lt','i','x','is','y');
         UPDATE entities SET latitude=1, manual_lon=2, geo_status='pending' WHERE id='i';",
    )?;
    assert_eq!(ids(&db, "current")?, "i,ti");
    assert_eq!(ids(&db, "stale")?, "a,late,lt,ta");
    db.execute_batch(
        "UPDATE entities SET value='obsolete' WHERE id='i';
         UPDATE triples SET object='obsolete' WHERE id='ti';",
    )?;
    assert_eq!(ids(&db, "current")?, "");
    assert!(publish(&mut db, "i", None, item, Stream::Entities, |tx| {
        tx.execute_batch(
            "UPDATE entities SET value='validated' WHERE item_id='i' AND asset_id IS NULL",
        )
    })?);
    assert_eq!(ids(&db, "current")?, "i,late");
    db.execute_batch(
        "INSERT OR REPLACE INTO entities(id,item_id,entity_type,value)
         VALUES ('i','i','person','other');",
    )?;
    assert_eq!(ids(&db, "current")?, "late");
    Ok(())
}

#[test]
fn publish_is_atomic_and_checks_the_whole_scope_and_stream() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    seed(&mut db)?;
    install(&mut db)?;
    let a = Some("a");
    db.execute_batch("UPDATE extractions SET text_content='edit';")?;
    let first = token(&db, a)?;
    assert!(publish(&mut db, "i", a, first, Stream::Entities, |tx| {
        tx.execute_batch("UPDATE entities SET value='updated' WHERE id='a'")
    })?);
    assert_eq!(ids(&db, "current")?, "a");
    assert_eq!(ids(&db, "stale")?, "i,ta,ti");
    db.execute_batch(
        "INSERT INTO extractions(id,asset_id,text_content,method,created_at)
         VALUES ('z','b','text','ocr',1);",
    )?;
    assert!(!publish(
        &mut db,
        "i",
        None,
        first,
        Stream::Triples,
        |_| panic!()
    )?);
    assert!(publish(
        &mut db,
        "i",
        a,
        first,
        Stream::Triples,
        |_| Ok(())
    )?);
    let item = token(&db, None)?;
    assert!(publish(
        &mut db,
        "i",
        None,
        item,
        Stream::Entities,
        |_| Ok(())
    )?);
    assert_eq!(ids(&db, "current")?, "a,i,ta");
    db.execute_batch("UPDATE extractions SET text_content='later' WHERE asset_id='a';")?;
    assert!(!publish(
        &mut db,
        "i",
        a,
        first,
        Stream::Entities,
        |_| panic!()
    )?);
    let latest = token(&db, a)?;
    assert!(publish(&mut db, "i", a, latest, Stream::Entities, |tx| {
        tx.execute_batch("UPDATE entities SET value='failed' WHERE id='a'")?;
        Err(rusqlite::Error::InvalidQuery)
    })
    .is_err());
    assert_eq!(ids(&db, "current")?, "");
    let value: String =
        db.query_row("SELECT value FROM entities WHERE id='a'", [], |r| r.get(0))?;
    assert_eq!(value, "updated");
    Ok(())
}
