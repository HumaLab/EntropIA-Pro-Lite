//! Trial runs of a schema on a small random sample, before the full batch.
//!
//! A trial bypasses the queue: the UI asks for one asset at a time and can
//! stop between assets. Results live in their own `extraction_trial_*` tables
//! and never reach `extraction_records` or `extraction_runs`, so the batch
//! still finds every sampled asset eligible.

use super::*;
use crate::llm::generation::{generation_config_from_settings, GenerationFlow};

const MAX_SAMPLE_SIZE: i64 = 10;

/// The generation parameters a run used, stored with its result so runs of
/// the same sample compare.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrialParams {
    pub max_tokens: i32,
    /// None on the local engine, which generates greedily.
    pub temperature: Option<f32>,
    pub top_p: Option<f32>,
    pub reasoning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TrialResult {
    pub asset_id: String,
    pub run_no: i64,
    pub schema_version_no: Option<i64>,
    pub provider: Option<String>,
    pub model_id: Option<String>,
    pub params: Option<TrialParams>,
    /// `Some` (possibly empty) when the model answered; `error` otherwise.
    pub records: Option<Vec<Value>>,
    pub error: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TrialAsset {
    pub asset_id: String,
    pub item_id: String,
    pub item_title: String,
    /// 1-based page inside its PDF; `None` for a loose file.
    pub page_number: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TrialSample {
    pub id: String,
    pub schema_id: String,
    pub created_at: i64,
    pub assets: Vec<TrialAsset>,
    pub results: Vec<TrialResult>,
}

/// Draws up to `size` random assets with text from the chosen collections,
/// taking first the ones no earlier sample of this schema used.
fn create_sample(
    conn: &Connection,
    schema_id: &str,
    collection_ids: &[String],
    size: i64,
) -> Result<TrialSample, String> {
    if !(1..=MAX_SAMPLE_SIZE).contains(&size) {
        return Err("invalid_trial_size".into());
    }
    let failed = |e: rusqlite::Error| format!("Failed to create trial sample: {e}");
    let collections = serde_json::to_string(collection_ids).map_err(|e| e.to_string())?;
    let id = uuid::Uuid::new_v4().to_string();
    let tx = conn.unchecked_transaction().map_err(failed)?;
    let schema_exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM extraction_schemas WHERE id = ?1)",
            [schema_id],
            |row| row.get(0),
        )
        .map_err(failed)?;
    if !schema_exists {
        return Err("schema_deleted".into());
    }
    tx.execute(
        "INSERT INTO extraction_trial_samples (id, schema_id, created_at) VALUES (?1, ?2, ?3)",
        params![id, schema_id, crate::processing::repository::now_ms()],
    )
    .map_err(failed)?;
    // "With text" is the rule of `eligibility::text_sources`.
    let drawn = tx
        .execute(
            "INSERT INTO extraction_trial_assets (sample_id, asset_id, position)
             SELECT ?1, id, ROW_NUMBER() OVER () - 1 FROM (
               SELECT a.id FROM assets a
                 JOIN items i ON i.id = a.item_id
                WHERE i.collection_id IN (SELECT value FROM json_each(?2))
                  AND (EXISTS(SELECT 1 FROM extractions e WHERE e.asset_id = a.id
                                AND LENGTH(TRIM(COALESCE(e.text_content, ''))) > 0)
                    OR EXISTS(SELECT 1 FROM transcriptions t WHERE t.asset_id = a.id
                                AND LENGTH(TRIM(COALESCE(t.text_content, ''))) > 0))
                ORDER BY EXISTS(SELECT 1 FROM extraction_trial_assets used
                                  JOIN extraction_trial_samples s ON s.id = used.sample_id
                                 WHERE used.asset_id = a.id AND s.schema_id = ?3),
                         RANDOM()
                LIMIT ?4)",
            params![id, collections, schema_id, size],
        )
        .map_err(failed)?;
    if drawn == 0 {
        // Dropping the transaction rolls the empty sample back.
        return Err("trial_no_text_assets".into());
    }
    let sample = load_sample(&tx, &id)?;
    tx.commit().map_err(failed)?;
    Ok(sample)
}

fn load_sample(conn: &Connection, id: &str) -> Result<TrialSample, String> {
    let failed = |e: rusqlite::Error| format!("Failed to read trial sample {id}: {e}");
    let (schema_id, created_at) = conn
        .query_row(
            "SELECT schema_id, created_at FROM extraction_trial_samples WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(failed)?;
    let assets = conn
        .prepare(
            "SELECT ta.asset_id, a.item_id, COALESCE(i.title, ''), a.page_number
               FROM extraction_trial_assets ta
               JOIN assets a ON a.id = ta.asset_id
               LEFT JOIN items i ON i.id = a.item_id
              WHERE ta.sample_id = ?1 ORDER BY ta.position",
        )
        .and_then(|mut stmt| {
            stmt.query_map([id], |row| {
                Ok(TrialAsset {
                    asset_id: row.get(0)?,
                    item_id: row.get(1)?,
                    item_title: row.get(2)?,
                    page_number: row.get(3)?,
                })
            })?
            .collect()
        })
        .map_err(failed)?;
    let results = conn
        .prepare(
            "SELECT r.asset_id, r.run_no, r.schema_version_no, r.provider, r.model_id,
                    r.params_json, r.records_json, r.error, r.created_at
               FROM extraction_trial_results r
               JOIN extraction_trial_assets ta
                 ON ta.sample_id = r.sample_id AND ta.asset_id = r.asset_id
              WHERE r.sample_id = ?1 ORDER BY r.run_no, ta.position",
        )
        .and_then(|mut stmt| {
            stmt.query_map([id], |row| {
                Ok(TrialResult {
                    asset_id: row.get(0)?,
                    run_no: row.get(1)?,
                    schema_version_no: row.get(2)?,
                    provider: row.get(3)?,
                    model_id: row.get(4)?,
                    params: json_column(row, 5)?,
                    records: json_column(row, 6)?,
                    error: row.get(7)?,
                    created_at: row.get(8)?,
                })
            })?
            .collect()
        })
        .map_err(failed)?;
    Ok(TrialSample {
        id: id.to_string(),
        schema_id,
        created_at,
        assets,
        results,
    })
}

fn json_column<T: serde::de::DeserializeOwned>(
    row: &rusqlite::Row,
    index: usize,
) -> rusqlite::Result<Option<T>> {
    row.get::<_, Option<String>>(index)?
        .map(|json| serde_json::from_str(&json))
        .transpose()
        .map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(
                index,
                rusqlite::types::Type::Text,
                Box::new(e),
            )
        })
}

/// The schema's samples, newest first, without the ones whose assets were
/// all deleted since.
fn list_samples(conn: &Connection, schema_id: &str) -> Result<Vec<TrialSample>, String> {
    let ids: Vec<String> = conn
        .prepare(
            "SELECT id FROM extraction_trial_samples s
              WHERE schema_id = ?1
                AND EXISTS(SELECT 1 FROM extraction_trial_assets WHERE sample_id = s.id)
              ORDER BY created_at DESC, rowid DESC",
        )
        .and_then(|mut stmt| stmt.query_map([schema_id], |row| row.get(0))?.collect())
        .map_err(|e| format!("Failed to list trial samples: {e}"))?;
    ids.iter().map(|id| load_sample(conn, id)).collect()
}

/// The sample's schema when this asset can still take this run.
fn check_run(
    conn: &Connection,
    sample_id: &str,
    asset_id: &str,
    run_no: i64,
) -> Result<String, String> {
    let (schema_id, done): (String, bool) = conn
        .query_row(
            "SELECT s.schema_id, EXISTS(SELECT 1 FROM extraction_trial_results
                      WHERE sample_id = ?1 AND asset_id = ?2 AND run_no = ?3)
               FROM extraction_trial_samples s
               JOIN extraction_trial_assets ta ON ta.sample_id = s.id
              WHERE s.id = ?1 AND ta.asset_id = ?2",
            params![sample_id, asset_id, run_no],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|e| format!("Failed to read trial sample {sample_id}: {e}"))?
        .ok_or("trial_not_found")?;
    if done {
        return Err("trial_already_run".into());
    }
    Ok(schema_id)
}

/// Runs one asset of a sample and stores its result, a failed call included.
/// `call` is the model call; no transaction is open while it runs. The
/// result names the engine that answered or failed, not the one the schema
/// asks for, and none when no engine ran.
fn run_asset(
    conn: &Connection,
    sample_id: &str,
    asset_id: &str,
    run_no: i64,
    call: impl FnOnce(&PreparedExtraction) -> Result<Extracted, String>,
) -> Result<TrialResult, String> {
    if run_no < 1 {
        return Err("invalid_trial_run".into());
    }
    let schema_id = check_run(conn, sample_id, asset_id, run_no)?;
    let prepared = prepare(conn, &schema_id, asset_id)
        .map_err(|(code, message)| format!("{code}: {message}"))?;
    let generation = generation_config_from_settings(conn, GenerationFlow::Schema).params;
    let params = TrialParams {
        max_tokens: generation.max_tokens,
        temperature: Some(generation.temperature),
        top_p: generation.top_p,
        reasoning: generation.reasoning.map(|r| r.effort.to_string()),
    };
    // The local engine takes only the token limit.
    let local_params = TrialParams {
        max_tokens: generation.max_tokens,
        temperature: None,
        top_p: None,
        reasoning: None,
    };
    let (records, error, provider, model_id, params) = if prepared.text.trim().is_empty() {
        (None, Some("no_source_text".to_string()), None, None, None)
    } else {
        let outcome = call(&prepared);
        let local_model = match &outcome {
            Ok(extracted) => extracted.local_model.clone().map(Some),
            // No model name: the one in the settings may not be the loaded one.
            Err(error) => error
                .starts_with(crate::llm::LOCAL_LLM_UNAVAILABLE)
                .then_some(None),
        };
        let (provider, model_id, params) = match local_model {
            Some(model) => (Some("local".to_string()), model, local_params),
            None => (prepared.provider, prepared.model_id, params),
        };
        let (records, error) = match outcome.map(|extracted| extracted.records) {
            Ok(Some(records)) => (Some(records), None),
            Ok(None) => (None, Some("unreadable_reply".to_string())),
            Err(error) => (None, Some(error)),
        };
        (records, error, provider, model_id, Some(params))
    };
    let result = TrialResult {
        asset_id: asset_id.to_string(),
        run_no,
        schema_version_no: prepared.version.map(|version| version.version_no),
        provider,
        model_id,
        params,
        records,
        error,
        created_at: crate::processing::repository::now_ms(),
    };
    let json = |e: serde_json::Error| format!("Failed to encode trial result: {e}");
    let params_json = result
        .params
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(json)?;
    let records_json = result
        .records
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(json)?;
    conn.execute(
        "INSERT INTO extraction_trial_results
           (sample_id, asset_id, run_no, schema_version_no, provider, model_id,
            params_json, records_json, error, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            sample_id,
            result.asset_id,
            result.run_no,
            result.schema_version_no,
            result.provider,
            result.model_id,
            params_json,
            records_json,
            result.error,
            result.created_at
        ],
    )
    .map_err(|e| {
        // The sample may have been deleted, or the run stored by another
        // window, while the model was answering.
        check_run(conn, sample_id, asset_id, run_no)
            .err()
            .unwrap_or_else(|| format!("Failed to store trial result: {e}"))
    })?;
    Ok(result)
}

fn delete_sample(conn: &Connection, sample_id: &str) -> Result<(), String> {
    conn.execute(
        "DELETE FROM extraction_trial_samples WHERE id = ?1",
        [sample_id],
    )
    .map(|_| ())
    .map_err(|e| format!("Failed to delete trial sample: {e}"))
}

#[tauri::command]
pub async fn extraction_trial_sample_create(
    schema_id: String,
    collection_ids: Vec<String>,
    size: i64,
    db: State<'_, AppDbState>,
) -> Result<TrialSample, String> {
    create_sample(&open(&db)?, &schema_id, &collection_ids, size)
}

#[tauri::command]
pub async fn extraction_trial_samples_list(
    schema_id: String,
    db: State<'_, AppDbState>,
) -> Result<Vec<TrialSample>, String> {
    list_samples(&open(&db)?, &schema_id)
}

#[tauri::command]
pub async fn extraction_trial_run_asset(
    sample_id: String,
    asset_id: String,
    run_no: i64,
    app: AppHandle,
    db: State<'_, AppDbState>,
) -> Result<TrialResult, String> {
    let db_path = db.db_path.clone();
    // The model call blocks on its own async work, so it needs a blocking thread.
    tokio::task::spawn_blocking(move || {
        let conn = open_archive_connection(&db_path)?;
        run_asset(&conn, &sample_id, &asset_id, run_no, |prepared| {
            execute(&app, &db_path, &asset_id, prepared)
        })
    })
    .await
    .map_err(|e| format!("Trial run failed: {e}"))?
}

#[tauri::command]
pub async fn extraction_trial_sample_delete(
    sample_id: String,
    db: State<'_, AppDbState>,
) -> Result<(), String> {
    delete_sample(&open(&db)?, &sample_id)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{migrated_conn, nested_schema};
    use super::*;
    use crate::processing::eligibility::{schema_decision, ExtractionDecision};
    use serde_json::json;
    use std::collections::BTreeSet;

    const SCHEMA: &str = "nested";

    /// A run the remote engine answers, as the schema's route asks.
    fn run_asset(
        conn: &Connection,
        sample_id: &str,
        asset_id: &str,
        run_no: i64,
        call: impl FnOnce(&PreparedExtraction) -> Result<Vec<Value>, String>,
    ) -> Result<TrialResult, String> {
        super::run_asset(conn, sample_id, asset_id, run_no, |prepared| {
            call(prepared).map(|records| Extracted {
                records: Some(records),
                local_model: None,
            })
        })
    }

    /// `migrated_conn` (collection c1, asset a1 without text) plus a saved
    /// schema with its own model and a key, without which no route resolves.
    fn fixture() -> Connection {
        let conn = migrated_conn();
        set(&conn, "openrouter_api_key", "test-key");
        save_schema(&conn, "vendor/one", 1);
        conn
    }

    fn save_schema(conn: &Connection, model: &str, now: i64) {
        let mut schema = nested_schema();
        schema.model = model.into();
        store_schema_versioned(conn, &schema, now).unwrap();
    }

    fn add_collection(conn: &Connection, id: &str) {
        conn.execute(
            "INSERT INTO collections (id, name, created_at, updated_at) VALUES (?1, ?1, 1, 1)",
            [id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO items (id, title, collection_id, created_at, updated_at)
             VALUES ('item-' || ?1, 'Title ' || ?1, ?1, 1, 1)",
            [id],
        )
        .unwrap();
    }

    fn add_asset(conn: &Connection, collection: &str, id: &str, table: &str, text: &str) {
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, created_at)
             VALUES (?1, 'item-' || ?2, ?1, 'image', 1)",
            [id, collection],
        )
        .unwrap();
        let sql = match table {
            "transcriptions" => {
                "INSERT INTO transcriptions (id, asset_id, text_content, model, created_at)
                 VALUES ('t-' || ?1, ?1, ?2, 'm', 1)"
            }
            _ => {
                "INSERT INTO extractions (id, asset_id, text_content, method, created_at)
                 VALUES ('e-' || ?1, ?1, ?2, 'ocr', 1)"
            }
        };
        conn.execute(sql, [id, text]).unwrap();
    }

    fn pool(conn: &Connection, collection: &str, count: usize) {
        add_collection(conn, collection);
        for n in 0..count {
            add_asset(
                conn,
                collection,
                &format!("{collection}-{n}"),
                "extractions",
                "texto",
            );
        }
    }

    fn sample(conn: &Connection, collections: &[&str], size: i64) -> Result<TrialSample, String> {
        let ids: Vec<String> = collections.iter().map(|id| id.to_string()).collect();
        create_sample(conn, SCHEMA, &ids, size)
    }

    fn asset_ids(sample: &TrialSample) -> BTreeSet<String> {
        sample.assets.iter().map(|a| a.asset_id.clone()).collect()
    }

    fn count(conn: &Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .unwrap()
    }

    fn counts(conn: &Connection) -> [i64; 3] {
        [
            "extraction_trial_samples",
            "extraction_trial_assets",
            "extraction_trial_results",
        ]
        .map(|table| count(conn, table))
    }

    fn set(conn: &Connection, key: &str, value: &str) {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
        )
        .unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO app_settings (key, value) VALUES (?1, ?2)",
            [key, value],
        )
        .unwrap();
    }

    fn no_call(_: &PreparedExtraction) -> Result<Vec<Value>, String> {
        panic!("the model must not be called")
    }

    #[test]
    fn sample_size_is_limited_to_one_through_ten() {
        let conn = fixture();
        pool(&conn, "c2", 12);
        for size in [i64::MIN, 0, 11] {
            assert_eq!(
                sample(&conn, &["c2"], size).unwrap_err(),
                "invalid_trial_size"
            );
            assert_eq!(counts(&conn), [0, 0, 0]);
        }
        assert_eq!(sample(&conn, &["c2"], 1).unwrap().assets.len(), 1);
        assert_eq!(asset_ids(&sample(&conn, &["c2"], 10).unwrap()).len(), 10);
        assert_eq!(counts(&conn), [2, 11, 0]);
    }

    #[test]
    fn an_unknown_schema_or_a_pool_without_text_writes_nothing() {
        let conn = fixture();
        pool(&conn, "c2", 1);
        assert_eq!(
            create_sample(&conn, "absent", &["c2".into()], 1).unwrap_err(),
            "schema_deleted"
        );
        for collections in [&["c1"][..], &[], &["absent"]] {
            assert_eq!(
                sample(&conn, collections, 1).unwrap_err(),
                "trial_no_text_assets"
            );
        }
        assert_eq!(counts(&conn), [0, 0, 0]);
    }

    #[test]
    fn only_assets_with_text_of_the_chosen_collections_enter_a_smaller_sample() {
        let conn = fixture();
        pool(&conn, "c2", 1);
        add_asset(&conn, "c2", "blank", "extractions", "   ");
        // Two text sources must not draw the asset twice.
        add_asset(&conn, "c2", "audio", "transcriptions", "voz");
        conn.execute(
            "INSERT INTO extractions (id, asset_id, text_content, method, created_at)
             VALUES ('e-audio', 'audio', 'texto', 'ocr', 1)",
            [],
        )
        .unwrap();
        pool(&conn, "c3", 1);
        pool(&conn, "other", 3);

        let created = sample(&conn, &["c1", "c2", "c3"], 10).unwrap();
        assert_eq!(created.assets.len(), 3);
        assert_eq!(
            asset_ids(&created),
            BTreeSet::from(["c2-0", "audio", "c3-0"].map(String::from))
        );
        let audio = created.assets.iter().find(|a| a.asset_id == "audio");
        assert_eq!(
            audio,
            Some(&TrialAsset {
                asset_id: "audio".into(),
                item_id: "item-c2".into(),
                item_title: "Title c2".into(),
                page_number: None,
            })
        );
        assert_eq!(created.schema_id, SCHEMA);
        assert!(created.results.is_empty());
        assert_eq!(list_samples(&conn, SCHEMA).unwrap(), vec![created]);
    }

    #[test]
    fn a_new_sample_prefers_assets_no_earlier_sample_of_the_schema_used() {
        let conn = fixture();
        pool(&conn, "c2", 6);
        let first = sample(&conn, &["c2"], 3).unwrap();
        let second = sample(&conn, &["c2"], 3).unwrap();
        assert!(asset_ids(&first).is_disjoint(&asset_ids(&second)));
        // Everything was used once: the pool is reused instead of running dry.
        let third = sample(&conn, &["c2"], 6).unwrap();
        assert_eq!(third.assets.len(), 6);
        let listed: Vec<String> = list_samples(&conn, SCHEMA)
            .unwrap()
            .into_iter()
            .map(|s| s.id)
            .collect();
        assert_eq!(listed, [third.id, second.id, first.id], "newest first");
    }

    #[test]
    fn running_the_sample_again_keeps_each_run_with_its_own_configuration() {
        let conn = fixture();
        pool(&conn, "c2", 1);
        let id = sample(&conn, &["c2"], 1).unwrap().id;
        set(&conn, "llm_schema_temperature", "0.1");
        let records = vec![json!({"goods":[{"name":"A","lots":[]}],"people":[]})];
        let one = run_asset(&conn, &id, "c2-0", 1, |prepared| {
            assert!(conn.is_autocommit(), "no transaction spans the model call");
            assert_eq!(prepared.text, "texto");
            assert_eq!(prepared.model_override.as_deref(), Some("vendor/one"));
            // Settings changed mid-call belong to the next run.
            set(&conn, "llm_schema_temperature", "0.9");
            Ok(records.clone())
        })
        .unwrap();
        assert_eq!(
            one,
            TrialResult {
                asset_id: "c2-0".into(),
                run_no: 1,
                schema_version_no: Some(1),
                provider: Some("openrouter".into()),
                model_id: Some("vendor/one".into()),
                params: Some(TrialParams {
                    max_tokens: 2048,
                    temperature: Some(0.1),
                    top_p: None,
                    reasoning: None,
                }),
                records: Some(records),
                error: None,
                created_at: one.created_at,
            }
        );

        save_schema(&conn, "vendor/two", 2);
        set(&conn, "llm_schema_max_tokens", "4096");
        set(&conn, "llm_schema_top_p", "0.5");
        set(&conn, "llm_schema_reasoning", "low");
        let two = run_asset(&conn, &id, "c2-0", 2, |_| Ok(Vec::new())).unwrap();
        assert_eq!(two.schema_version_no, Some(2));
        assert_eq!(two.model_id.as_deref(), Some("vendor/two"));
        assert_eq!(
            two.params,
            Some(TrialParams {
                max_tokens: 4096,
                temperature: Some(0.9),
                top_p: Some(0.5),
                reasoning: Some("low".into()),
            })
        );
        assert_eq!((two.records.as_deref(), &two.error), (Some(&[][..]), &None));
        assert_eq!(
            list_samples(&conn, SCHEMA).unwrap()[0].results,
            vec![one, two]
        );
    }

    #[test]
    fn a_run_names_the_engine_that_answered_not_the_configured_one() {
        let conn = fixture();
        pool(&conn, "c2", 1);
        let id = sample(&conn, &["c2"], 1).unwrap().id;
        set(&conn, "llm_schema_reasoning", "low");
        // Downloaded after the engine loaded another model, which keeps answering.
        set(&conn, "local_model_filename", "configured.gguf");
        let run = |run_no, outcome: Result<Option<&str>, &str>| {
            let outcome = outcome
                .map(|model| Extracted {
                    records: Some(Vec::new()),
                    local_model: model.map(str::to_string),
                })
                .map_err(str::to_string);
            let result = super::run_asset(&conn, &id, "c2-0", run_no, |_| outcome).unwrap();
            let params = result.params.unwrap();
            assert_eq!(params.max_tokens, 2048);
            assert_eq!(params.temperature.is_some(), params.reasoning.is_some());
            (
                result.provider.unwrap(),
                result.model_id,
                params.temperature.is_some(),
            )
        };
        let remote = ("openrouter".into(), Some("vendor/one".into()), true);

        assert_eq!(
            run(1, Ok(Some("loaded.gguf"))),
            ("local".into(), Some("loaded.gguf".into()), false)
        );
        // In `auto`, the remote engine answered or failed after the local one.
        assert_eq!(run(2, Ok(None)), remote);
        assert_eq!(run(3, Err("HTTP 429")), remote);
        assert_eq!(
            run(4, Err("Local LLM unavailable: no model")),
            ("local".into(), None, false)
        );
    }

    #[test]
    fn an_unreadable_reply_is_an_error_of_the_model_that_gave_it() {
        let conn = fixture();
        pool(&conn, "c2", 1);
        let id = sample(&conn, &["c2"], 1).unwrap().id;
        for (run_no, local_model, model) in [
            (1, None, "vendor/one"),
            (2, Some("loaded.gguf"), "loaded.gguf"),
        ] {
            let result = super::run_asset(&conn, &id, "c2-0", run_no, |_| {
                Ok(Extracted {
                    records: None,
                    local_model: local_model.map(str::to_string),
                })
            })
            .unwrap();
            assert_eq!(result.error.as_deref(), Some("unreadable_reply"));
            assert_eq!(result.records, None);
            assert_eq!(result.model_id.as_deref(), Some(model));
        }
        assert_eq!(list_samples(&conn, SCHEMA).unwrap()[0].results.len(), 2);
    }

    #[test]
    fn rejected_runs_never_call_the_model_nor_write() {
        let conn = fixture();
        pool(&conn, "c2", 1);
        pool(&conn, "c3", 1);
        let id = sample(&conn, &["c2"], 1).unwrap().id;
        run_asset(&conn, &id, "c2-0", 1, |_| Ok(Vec::new())).unwrap();
        let before = list_samples(&conn, SCHEMA).unwrap();
        for (sample_id, asset_id, run_no, code) in [
            (id.as_str(), "c2-0", 1, "trial_already_run"),
            (id.as_str(), "c3-0", 1, "trial_not_found"),
            ("absent", "c2-0", 1, "trial_not_found"),
            (id.as_str(), "c2-0", 0, "invalid_trial_run"),
        ] {
            assert_eq!(
                run_asset(&conn, sample_id, asset_id, run_no, no_call).unwrap_err(),
                code
            );
        }
        assert_eq!(list_samples(&conn, SCHEMA).unwrap(), before);
    }

    #[test]
    fn a_change_during_the_model_call_is_reported_with_the_same_codes() {
        let conn = fixture();
        pool(&conn, "c2", 1);
        let id = sample(&conn, &["c2"], 1).unwrap().id;
        let raced = run_asset(&conn, &id, "c2-0", 1, |_| {
            run_asset(&conn, &id, "c2-0", 1, |_| Err("first".into())).unwrap();
            Ok(Vec::new())
        });
        assert_eq!(raced.unwrap_err(), "trial_already_run");
        let stored = &list_samples(&conn, SCHEMA).unwrap()[0].results;
        assert_eq!(stored[0].error.as_deref(), Some("first"));
        let deleted = run_asset(&conn, &id, "c2-0", 2, |_| {
            delete_sample(&conn, &id).unwrap();
            Ok(Vec::new())
        });
        assert_eq!(deleted.unwrap_err(), "trial_not_found");
        assert_eq!(counts(&conn), [0, 0, 0]);
    }

    #[test]
    fn a_model_failure_and_a_missing_text_are_stored_as_errors() {
        let conn = fixture();
        pool(&conn, "c2", 1);
        let id = sample(&conn, &["c2"], 1).unwrap().id;
        let failed = run_asset(&conn, &id, "c2-0", 1, |_| Err("HTTP 429".into())).unwrap();
        assert_eq!(failed.error.as_deref(), Some("HTTP 429"));
        assert_eq!(failed.records, None);
        assert_eq!(failed.model_id.as_deref(), Some("vendor/one"));

        conn.execute("UPDATE extractions SET text_content = ' '", [])
            .unwrap();
        let empty = run_asset(&conn, &id, "c2-0", 2, no_call).unwrap();
        assert_eq!(empty.error.as_deref(), Some("no_source_text"));
        assert_eq!(empty.records, None);
        assert_eq!((&empty.provider, &empty.model_id), (&None, &None));
        assert_eq!(empty.params, None);
        assert_eq!(
            list_samples(&conn, SCHEMA).unwrap()[0].results,
            vec![failed, empty]
        );
    }

    #[test]
    fn a_trial_leaves_the_definitive_results_and_the_batch_eligibility_alone() {
        let conn = fixture();
        pool(&conn, "c2", 1);
        let id = sample(&conn, &["c2"], 1).unwrap().id;
        run_asset(&conn, &id, "c2-0", 1, |_| {
            Ok(vec![
                json!({"goods":[],"people":[{"name":"P","info":null}]}),
            ])
        })
        .unwrap();
        run_asset(&conn, &id, "c2-0", 2, |_| Ok(Vec::new())).unwrap();
        assert_eq!(count(&conn, "extraction_records"), 0);
        assert_eq!(count(&conn, "extraction_runs"), 0);
        assert_eq!(
            schema_decision(&conn, "c2-0", SCHEMA).unwrap(),
            ExtractionDecision::Eligible
        );
    }

    #[test]
    fn deleting_a_sample_an_asset_or_the_schema_cascades() {
        let conn = fixture();
        pool(&conn, "c2", 2);
        let run_all = |sample: &TrialSample| {
            for asset in &sample.assets {
                run_asset(&conn, &sample.id, &asset.asset_id, 1, |_| Ok(Vec::new())).unwrap();
            }
        };
        let first = sample(&conn, &["c2"], 2).unwrap();
        let second = sample(&conn, &["c2"], 2).unwrap();
        run_all(&first);
        run_all(&second);
        assert_eq!(counts(&conn), [2, 4, 4]);

        delete_sample(&conn, &first.id).unwrap();
        assert_eq!(counts(&conn), [1, 2, 2]);

        conn.execute("DELETE FROM assets WHERE id = 'c2-0'", [])
            .unwrap();
        assert_eq!(counts(&conn), [1, 1, 1]);
        conn.execute("DELETE FROM assets WHERE id = 'c2-1'", [])
            .unwrap();
        assert_eq!(counts(&conn), [1, 0, 0]);
        assert_eq!(
            list_samples(&conn, SCHEMA).unwrap(),
            vec![],
            "a sample left with no assets is not listed"
        );

        pool(&conn, "c3", 1);
        run_all(&sample(&conn, &["c3"], 1).unwrap());
        conn.execute("DELETE FROM extraction_schemas WHERE id = ?1", [SCHEMA])
            .unwrap();
        assert_eq!(counts(&conn), [0, 0, 0]);
    }
}
