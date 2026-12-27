use super::*;
use rusqlite::Connection;

const REPLY: &str = r#"[{"subject":"M","predicate":"is","object":"X"},
    {"subject":"New","predicate":"is","object":"Y"}]"#;

fn archive() -> Connection {
    let mut db = Connection::open_in_memory().unwrap();
    crate::db::repairs::migrate_archive(&mut db).unwrap();
    crate::alias_revisions::install(&mut db).unwrap();
    ensure_llm_results_schema(&db).unwrap();
    db.execute_batch(
        "INSERT INTO collections(id,name,created_at,updated_at) VALUES ('c','C',1,1);
         INSERT INTO items(id,title,collection_id,created_at,updated_at) VALUES ('i','I','c',1,1);
         INSERT INTO assets(id,item_id,path,type,created_at) VALUES ('a','i','a','image',1);
         INSERT INTO extractions(id,asset_id,text_content,method,created_at)
           VALUES ('x','a','original','ocr',1);
         INSERT INTO triples(id,item_id,asset_id,subject,predicate,object) VALUES
           ('asset','i','a','Page','is','A'),('item','i',NULL,'Item','is','I');
         INSERT INTO alias_manual_writes(id,item_id,asset_id,subject,predicate,object,created_at)
           VALUES ('m','i',NULL,'M','is','X',1),('ma','i','a','M','is','X',1);",
    )
    .unwrap();
    db
}

fn subjects(db: &Connection) -> String {
    db.query_row(
        "SELECT group_concat(subject) FROM (SELECT subject FROM triples ORDER BY subject)",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

#[test]
fn direct_replacement_keeps_manual_and_sibling_rows() {
    for (job, expected) in [
        (
            LlmJob::ExtractTriples {
                item_id: "i".into(),
            },
            "M,M,New,Page",
        ),
        (
            LlmJob::ExtractTriplesAsset {
                asset_id: "a".into(),
            },
            "Item,M,M,New",
        ),
    ] {
        let db = archive();
        assert_eq!(
            persist_completed_job_output(&db, &job, REPLY).unwrap(),
            REPLY
        );
        assert_eq!(subjects(&db), expected);
        let current: String = db
            .query_row(
                "SELECT group_concat(t.subject) FROM triples t JOIN alias_evidence_status s
                 ON s.evidence_id=t.id WHERE s.stream='triples' AND s.status='current'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(current, "New");
    }
}

fn assert_unchanged(db: &Connection) {
    assert_eq!(subjects(db), "Item,M,M,Page");
    let counts: (i64, i64) = db
        .query_row(
            "SELECT (SELECT count(*) FROM llm_results), (SELECT count(*) FROM alias_revision_completions)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(counts, (0, 0));
}

#[test]
fn incomplete_output_and_failed_inserts_do_not_publish_results() {
    let db = archive();
    let job = LlmJob::ExtractTriples {
        item_id: "i".into(),
    };
    for reply in [
        "not JSON",
        &REPLY[..REPLY.len() - 1],
        &REPLY.replace("]", ",{}]"),
    ] {
        assert!(persist_completed_job_output(&db, &job, reply).is_err());
        assert_unchanged(&db);
    }
    db.execute_batch(
        "CREATE TRIGGER reject BEFORE INSERT ON triples BEGIN SELECT RAISE(ABORT,'reject'); END;",
    )
    .unwrap();
    assert!(persist_completed_job_output(&db, &job, REPLY).is_err());
    assert_unchanged(&db);
}

#[test]
fn stale_or_budget_limited_direct_output_cannot_publish_valid_json() {
    for job in [
        LlmJob::ExtractTriples {
            item_id: "i".into(),
        },
        LlmJob::ExtractTriplesAsset {
            asset_id: "a".into(),
        },
    ] {
        let db = archive();
        let (snapshot, _) = triple_input(&db, &job).unwrap();
        let mut generated = JobExecutionOutput {
            output: REPLY.into(),
            triple_snapshot: None,
            ocr_extraction_snapshot: None,
            correction_engine: None,
            notice: None,
        };
        assert!(persist_generated_job_output(&db, &job, &generated).is_err());
        assert_unchanged(&db);

        generated.triple_snapshot = Some(snapshot);
        db.execute(
            "UPDATE extractions SET text_content='edited' WHERE id='x'",
            [],
        )
        .unwrap();
        assert!(persist_generated_job_output(&db, &job, &generated).is_err());
        assert_unchanged(&db);
    }
}

#[test]
fn reordered_pages_cannot_certify_an_old_item_prompt() {
    let db = archive();
    db.execute_batch(
        "UPDATE extractions SET text_content='Ana' WHERE id='x';
         INSERT INTO assets(id,item_id,path,type,sort_index,created_at)
           VALUES ('b','i','b','image',1,2);
         INSERT INTO extractions(id,asset_id,text_content,method,created_at)
           VALUES ('y','b','Bob','ocr',2);",
    )
    .unwrap();
    let job = LlmJob::ExtractTriples {
        item_id: "i".into(),
    };
    let (snapshot, text) = triple_input(&db, &job).unwrap();
    assert_eq!(text, "Ana Bob");
    db.execute("UPDATE assets SET sort_index=2 WHERE id='a'", [])
        .unwrap();
    assert_eq!(text_provider::get_item_text(&db, "i").unwrap(), "Bob Ana");
    assert_eq!(
        crate::alias_revisions::current_revision(&db, "i", None).unwrap(),
        snapshot.change_id
    );
    let generated = JobExecutionOutput {
        output: REPLY.into(),
        triple_snapshot: Some(snapshot),
        ocr_extraction_snapshot: None,
        correction_engine: None,
        notice: None,
    };
    assert!(persist_generated_job_output(&db, &job, &generated).is_err());
    assert_unchanged(&db);
}

#[test]
fn failed_result_storage_rolls_back_replacement_and_certification() {
    let db = archive();
    let job = LlmJob::ExtractTriples {
        item_id: "i".into(),
    };
    db.execute_batch(
        "CREATE TRIGGER reject BEFORE INSERT ON llm_results BEGIN SELECT RAISE(ABORT,'reject'); END;",
    )
    .unwrap();
    assert!(persist_completed_job_output(&db, &job, REPLY).is_err());
    assert_unchanged(&db);
}

#[test]
fn empty_text_reports_the_requested_triple_scope() {
    let db = archive();
    db.execute_batch("UPDATE extractions SET text_content=' '")
        .unwrap();
    let item = LlmJob::ExtractTriples {
        item_id: "i".into(),
    };
    let asset = LlmJob::ExtractTriplesAsset {
        asset_id: "a".into(),
    };
    assert_eq!(
        triple_input(&db, &item).err().unwrap(),
        "No text available for triple extraction"
    );
    assert_eq!(
        triple_input(&db, &asset).err().unwrap(),
        "No text available for triple extraction on this asset"
    );
}
