use super::*;

pub(super) fn archive() -> Connection {
    seed_archive(Connection::open_in_memory().unwrap())
}

fn seed_archive(mut db: Connection) -> Connection {
    crate::db::repairs::migrate_archive(&mut db).unwrap();
    db.execute_batch(
        "INSERT INTO collections(id,name,created_at,updated_at) VALUES ('c','C',1,1);
         INSERT INTO items(id,title,collection_id,created_at,updated_at) VALUES ('i','I','c',1,1);
         INSERT INTO assets(id,item_id,path,type,created_at)
           VALUES ('a','i','a','image',1),('b','i','b','image',1);
         INSERT INTO extractions(id,asset_id,text_content,method,created_at)
           VALUES ('x','a','old','ocr',1),('y','b','other','ocr',2);",
    )
    .unwrap();
    crate::alias_revisions::install(&mut db).unwrap();
    db
}

fn candidate(value: &str) -> Entity {
    Entity {
        entity_type: EntityType::Place,
        value: value.into(),
        start_offset: 0,
        end_offset: 0,
        confidence: 0.9,
        source: EntitySource::RuleBased,
        model_name: None,
    }
}

fn values(db: &Connection) -> String {
    db.query_row(
        "SELECT group_concat(value) FROM (SELECT value FROM entities ORDER BY value)",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

#[test]
fn direct_item_replaces_only_aggregate_automatic_rows() {
    let db = archive();
    db.execute_batch(
        "INSERT INTO entities(id,item_id,asset_id,entity_type,value,source) VALUES
           ('a','i','a','place','page','llm'),('w','i',NULL,'place','whole','llm'),
           ('p','i',NULL,'place','pin','llm'),('m','i',NULL,'place','manual','manual'),
           ('d','i',NULL,'place','deleted','manual_deleted');
         UPDATE entities SET manual_lat=1,manual_lon=2 WHERE id='p';
         UPDATE extractions SET text_content='fresh' WHERE id='x';",
    )
    .unwrap();
    let rows = ["pin", "manual", "deleted", "fresh"].map(candidate);
    let input = prepare_ner_candidates(&db, "i", None).unwrap();
    persist_entities(&db, "i", None, &input, &rows).unwrap();
    assert_eq!(values(&db), "deleted,fresh,manual,page,pin");
    assert_proof(&db);
}

#[test]
fn direct_item_rejects_page_reordering_without_a_revision_change() {
    let db = archive();
    db.execute_batch(
        "INSERT INTO entities(id,item_id,asset_id,entity_type,value,source)
         VALUES ('w','i',NULL,'place','whole','llm');",
    )
    .unwrap();
    let input = prepare_ner_candidates(&db, "i", None).unwrap();
    let rows = [Entity {
        end_offset: 3,
        ..candidate("old")
    }];
    db.execute_batch("UPDATE assets SET sort_index=5 WHERE id='a'")
        .unwrap();
    let reordered = prepare_ner_candidates(&db, "i", None).unwrap();
    assert_eq!(input.change_id, reordered.change_id);
    assert_eq!(input.text, "old other");
    assert_eq!(reordered.text, "other old");
    assert!(persist_entities(&db, "i", None, &input, &rows).is_err());
    assert_eq!(values(&db), "whole");
    assert_eq!(completions(&db), 0);
}

#[test]
fn direct_asset_honors_decisions_made_during_inference() {
    let db = archive();
    db.execute_batch(
        "INSERT INTO entities(id,item_id,asset_id,entity_type,value,source) VALUES
           ('a','i','a','place','old','llm'),('b','i','b','place','fresh','manual'),
           ('w','i',NULL,'place','whole','llm'),('p','i','a','place','pin','llm');
         UPDATE extractions SET text_content='fresh' WHERE id='x';",
    )
    .unwrap();
    let input = prepare_ner_candidates(&db, "i", Some("a")).unwrap();
    db.execute_batch(
        "UPDATE entities SET manual_lat=1,manual_lon=2 WHERE id='p';
         INSERT INTO entities(id,item_id,asset_id,entity_type,value,source) VALUES
           ('m','i','a','place','manual','manual'),('d','i','a','place','deleted','manual_deleted');",
    ).unwrap();
    let rows = ["pin", "manual", "deleted", "fresh"].map(candidate);
    persist_entities(&db, "i", Some("a"), &input, &rows).unwrap();
    assert_eq!(values(&db), "deleted,fresh,fresh,manual,pin,whole");
    assert_proof(&db);
}

#[test]
fn stale_direct_results_and_failed_writes_leave_rows_and_proofs_untouched() {
    let db = archive();
    db.execute_batch(
        "INSERT INTO entities(id,item_id,asset_id,entity_type,value,source) VALUES
           ('a','i','a','place','old','llm'),('w','i',NULL,'place','whole','llm');",
    )
    .unwrap();
    let item = prepare_ner_candidates(&db, "i", None).unwrap();
    let page = prepare_ner_candidates(&db, "i", Some("a")).unwrap();
    db.execute_batch("UPDATE extractions SET text_content='edited' WHERE id='x'")
        .unwrap();
    let rows = [candidate("obsolete")];
    assert!(persist_entities(&db, "i", None, &item, &rows).is_err());
    assert!(persist_entities(&db, "i", Some("a"), &page, &rows).is_err());
    let fresh = prepare_ner_candidates(&db, "i", Some("a")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER fail_insert BEFORE INSERT ON entities
         WHEN NEW.value='fail' BEGIN SELECT RAISE(ABORT,'failed insert'); END;",
    )
    .unwrap();
    let rows = [candidate("first"), candidate("fail")];
    assert!(persist_entities(&db, "i", Some("a"), &fresh, &rows).is_err());
    assert_eq!(values(&db), "old,whole");
    assert_eq!(completions(&db), 0);
}

#[test]
fn batch_preserves_empty_result_and_certifies_replacement_with_normal_sync() {
    use crate::processing::ner::{publish_ner_output, NerComputeOutput};
    let mut db = archive();
    db.execute_batch(
        "INSERT INTO entities(id,item_id,asset_id,entity_type,value,source) VALUES
           ('a','i','a','place','old','llm'),('p','i','a','place','pin','llm');
         UPDATE entities SET manual_lat=1,manual_lon=2 WHERE id='p';
         UPDATE extractions SET text_content='fresh' WHERE id='x';",
    )
    .unwrap();
    crate::sync::capture::ensure_capture(&db).unwrap();
    db.execute_batch(
        "INSERT OR REPLACE INTO sync_meta(key,value) VALUES ('capture_enabled','1');
         DELETE FROM sync_meta WHERE key='applying';",
    )
    .unwrap();
    let input = prepare_ner_candidates(&db, "i", Some("a")).unwrap();
    let mut output = NerComputeOutput {
        item_id: "i".into(),
        change_id: input.change_id,
        entities: vec![],
    };
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .unwrap();
    publish_ner_output(&tx, "a", &mut output).unwrap();
    assert_eq!(values(&tx), "old,pin");
    assert_eq!(completions(&tx), 0);
    output.entities = vec![candidate("pin")];
    publish_ner_output(&tx, "a", &mut output).unwrap();
    assert_eq!(values(&tx), "old,pin");
    assert_eq!(completions(&tx), 0);
    output.entities = vec![candidate("fresh"), candidate("pin")];
    publish_ner_output(&tx, "a", &mut output).unwrap();
    tx.commit().unwrap();
    assert_eq!(values(&db), "fresh,pin");
    assert_eq!(completions(&db), 1);
    assert_proof(&db);
    let captured: i64 = db
        .query_row(
            "SELECT count(*) FROM sync_oplog WHERE table_name='entities'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(captured, 2);
}

#[test]
fn local_ner_windows_restore_unicode_spans_before_protection_and_dedup() {
    use crate::nlp::local_ner_mentions;

    let db = archive();
    db.execute_batch(
        "UPDATE extractions SET text_content='🙂é Lima abc Lima Norte. Lima Perú。' WHERE id='x';
         INSERT INTO entities(id,item_id,asset_id,entity_type,value,source,start_offset,end_offset)
         VALUES ('m','i','a','place','Lima Norte','manual',12,22),
                ('o','i','a','place','old','llm',0,3);",
    )
    .unwrap();
    let input = prepare_ner_candidates(&db, "i", Some("a")).unwrap();
    let context = 12;
    let lima = r#"[{"type":"place","value":"Lima"}]"#;
    let failed = local_ner_mentions(&input.text, context, |chunk| {
        if chunk.contains("Perú") {
            return Err("last window failed".into());
        }
        Ok(Some(lima.into()))
    });
    assert_eq!(failed.unwrap_err(), "last window failed");
    assert_eq!(values(&db), "Lima Norte,old");
    assert_eq!(completions(&db), 0);

    let mut windows = Vec::new();
    let mentions = local_ner_mentions(&input.text, context, |chunk| {
        windows.push(chunk.to_owned());
        if chunk.contains("Perú") {
            let raw = r#"[{"type":"place","value":"Lima"},
                {"type":"place","value":"Perú","start_offset":5,"end_offset":9}]"#;
            return Ok(Some(raw.into()));
        }
        if chunk.contains("Norte") {
            return Ok(Some(r#"[{"type":"place","value":"Norte"}]"#.into()));
        }
        Ok(Some(lima.into()))
    })
    .unwrap();
    assert_eq!(windows, ["🙂é Lima abc ", "Lima Norte. ", "Lima Perú。"]);
    assert_eq!(mentions[1].start_offset, 17);
    let count = persist_entities(&db, "i", Some("a"), &input, &mentions).unwrap();
    assert_eq!(count, 2);
    let spans: String = db
        .query_row(
            "SELECT group_concat(value || ':' || start_offset || '-' || end_offset) FROM
             (SELECT * FROM entities WHERE asset_id='a' ORDER BY start_offset)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(spans, "Lima:3-7,Lima Norte:12-22,Perú:29-33");
    assert_eq!(completions(&db), 1);
}

#[test]
fn protected_first_occurrence_does_not_hide_a_later_lima() {
    let db = archive();
    db.execute_batch(
        "UPDATE extractions SET text_content='Lima Norte y Lima' WHERE id='x';
         INSERT INTO entities(id,item_id,asset_id,entity_type,value,source,start_offset,end_offset)
         VALUES ('m','i','a','place','Lima Norte','manual',0,10),
                ('b','i','b','place','Lima','manual',13,17);",
    )
    .unwrap();
    let input = prepare_ner_candidates(&db, "i", Some("a")).unwrap();
    let raw = r#"[{"type":"place","value":"Lima","start_offset":0,"end_offset":4},
                  {"type":"place","value":"Lima","start_offset":13,"end_offset":17}]"#;
    let entities =
        openrouter::parse_openrouter_entities(&input.text, &input.protected_entities, raw, "test")
            .unwrap();
    persist_entities(&db, "i", Some("a"), &input, &entities).unwrap();
    let spans: String = db
        .query_row(
            "SELECT group_concat(value || ':' || start_offset || '-' || end_offset) FROM
           (SELECT * FROM entities WHERE asset_id='a' ORDER BY start_offset)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(spans, "Lima Norte:0-10,Lima:13-17");
}

#[test]
fn late_protection_keeps_the_second_lima_after_parsing() {
    let db = archive();
    db.execute_batch("UPDATE extractions SET text_content='Lima Norte y Lima' WHERE id='x'")
        .unwrap();
    let input = prepare_ner_candidates(&db, "i", Some("a")).unwrap();
    let raw = r#"[{"type":"place","value":"Lima","start_offset":0,"end_offset":4},
                  {"type":"place","value":"Lima","start_offset":13,"end_offset":17}]"#;
    let representative =
        openrouter::parse_openrouter_entities(&input.text, &[], raw, "test").unwrap();
    assert_eq!(representative.len(), 1);
    assert_eq!(representative[0].start_offset, 0);
    let entities =
        openrouter::parse_openrouter_mentions(&input.text, &input.protected_entities, raw, "test")
            .unwrap();
    db.execute_batch(
        "INSERT INTO entities(id,item_id,asset_id,entity_type,value,source,start_offset,end_offset)
         VALUES ('m','i','a','place','Lima Norte','manual',0,10);",
    )
    .unwrap();
    let count = persist_entities(&db, "i", Some("a"), &input, &entities).unwrap();
    assert_eq!(count, 1);
    assert_eq!(values(&db), "Lima,Lima Norte");
    let span: (i64, i64) = db
        .query_row(
            "SELECT start_offset,end_offset FROM entities WHERE asset_id='a' AND value='Lima'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(span, (13, 17));
}

#[test]
fn batch_ner_receipt_counts_only_published_entities() {
    use crate::processing::{ner::NerComputeOutput, repository::now_ms, scheduler::*};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    struct Inference(Vec<Entity>);
    impl Executor for Inference {
        fn kinds(&self) -> &[&str] {
            &["ner"]
        }

        fn run(&self, ctx: &ExecCtx, task: &ClaimedTask, _: &StopFlag) -> ExecResult {
            let db = crate::db::open::open_archive_connection(&ctx.db_path).unwrap();
            let input = prepare_ner_candidates(&db, "i", Some(&task.asset_id)).unwrap();
            // Another extraction and a manual decision arrive while inference runs.
            db.execute_batch(
                "INSERT INTO entities(id,item_id,asset_id,entity_type,value,source) VALUES
                   ('o','i','a','place','old','llm'),('p','i','a','place','pin','manual');",
            )
            .unwrap();
            ExecResult {
                checkpoints: vec![],
                progress_total: None,
                engine_output: Some(EngineOutput::Ner(NerComputeOutput {
                    item_id: "i".into(),
                    change_id: input.change_id,
                    entities: self.0.clone(),
                })),
                output: ExecOutput::Success {
                    outcome: "entities".into(),
                    receipt: format!(r#"{{"entities":{}}}"#, self.0.len()),
                },
            }
        }
    }

    for (count, outcome, values_after) in
        [(0, "no_entities", "old,pin"), (1, "entities", "fresh,pin")]
    {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ExecCtx {
            db_path: dir.path().join("archive.sqlite"),
        };
        let db = seed_archive(crate::db::open::open_archive_connection(&ctx.db_path).unwrap());
        let mut entities = vec![candidate("pin")];
        if count == 1 {
            entities.push(candidate("fresh"));
        }
        db.execute_batch(
            r#"INSERT INTO processing_batches(id,request_id,origin,state,desired_state,operations,planning_done,created_at,updated_at)
                 VALUES ('b','req','user','running','run','["ner"]',1,1,1);
               INSERT INTO processing_batch_collections(batch_id,collection_id_snapshot,name_snapshot)
                 VALUES ('b','c','C');
               INSERT INTO processing_tasks(id,kind,asset_id_snapshot,subject_id,state,input_revision,created_at,updated_at)
                 VALUES ('n','ner','a','a','pending',coalesce((SELECT source_revision FROM processing_asset_revisions WHERE asset_id='a'),0),1,1);
               INSERT INTO processing_batch_tasks(batch_id,task_id,kind,asset_id_snapshot,subject_id,request_state)
                 VALUES ('b','n','ner','a','a','active');"#,
        ).unwrap();
        let mut registry = ExecutorRegistry::new();
        registry.register(Arc::new(Inference(entities)));
        let notified = AtomicBool::new(false);
        let result = run_one(
            &db,
            &ctx,
            &registry,
            "session",
            now_ms(),
            &|_, output| {
                let EngineOutput::Ner(ner) = output else {
                    panic!("expected a NER completion");
                };
                assert_eq!(ner.entities.len(), count);
                assert!(ner.entities.iter().all(|entity| entity.value == "fresh"));
                notified.store(true, Ordering::Relaxed);
            },
            &|_, _, _, _| {},
        )
        .unwrap();
        assert!(
            matches!(result, RunOneOutcome::Succeeded { .. }),
            "{result:?}"
        );
        assert!(notified.load(Ordering::Relaxed));
        assert_eq!(values(&db), values_after);
        let actual: (String, String, String) = db
            .query_row(
                "SELECT t.outcome,a.outcome,t.result_receipt_json FROM processing_tasks t
             JOIN processing_attempts a ON a.task_id=t.id WHERE t.id='n'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            actual,
            (
                outcome.into(),
                "succeeded".into(),
                format!(r#"{{"entities":{count}}}"#)
            )
        );
    }
}

fn completions(db: &Connection) -> i64 {
    db.query_row("SELECT count(*) FROM alias_revision_completions", [], |r| {
        r.get(0)
    })
    .unwrap()
}

fn assert_proof(db: &Connection) {
    let proof: String = db
        .query_row(
            "SELECT group_concat(value || ':' || status) FROM (
           SELECT value,status FROM alias_evidence_status JOIN entities ON id=evidence_id
           WHERE value IN ('fresh','pin') ORDER BY value)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(proof, "fresh:current,pin:stale");
}

#[test]
fn local_ner_rejects_malformed_late_window() {
    let result = crate::nlp::local_ner_mentions("Lima Perú", 5, |chunk| {
        Ok(Some(if chunk.contains("Lima") {
            r#"[{"type":"place","value":"Lima"}]"#.into()
        } else {
            r#"[{"type":"unknown","value":"Perú"}]"#.into()
        }))
    });
    assert!(result.is_err());
}
