//! Local accounting and selected model snapshots for claimed queue tasks.
//! A physical task can serve multiple batches; both follow its existing links.

use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, Row};
use serde::Deserialize;
use serde_json::Value;

use super::{commands::UsageDto, repository};
use crate::db::open::open_archive_connection;

#[derive(Clone)]
pub(crate) struct Context {
    archive: PathBuf,
    task_id: String,
    kind: String,
}

// `sync_scope` covers the scheduler and blocking worker threads; `scope` carries
// the same value across async yields without a process-global active task.
tokio::task_local! { static ACTIVE: Option<Context>; }

pub(super) fn for_task<T>(
    conn: &Connection,
    archive: &Path,
    task_id: &str,
    kind: &str,
    run: impl FnOnce() -> T,
) -> T {
    if let Err(error) = ensure_tables(conn) {
        log::warn!(target: "processing", "Could not initialize local processing telemetry: {error}");
    }
    on_worker(
        Some(Context {
            archive: archive.to_path_buf(),
            task_id: task_id.to_owned(),
            kind: kind.to_owned(),
        }),
        run,
    )
}

pub(crate) fn current() -> Option<Context> {
    ACTIVE.try_with(Clone::clone).ok().flatten()
}

pub(crate) fn on_worker<T>(context: Option<Context>, run: impl FnOnce() -> T) -> T {
    ACTIVE.sync_scope(context, run)
}

pub(crate) fn in_async<F: Future>(future: F) -> impl Future<Output = F::Output> {
    ACTIVE.scope(current(), future)
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ResponseMetadata {
    model: Value,
    provider: Value,
    usage: Value,
}

pub(crate) struct ResponseUsage {
    /// The model EntropIA asked for: the grouping key, whoever served it.
    model: String,
    /// Who answered: the response's `provider`, else a reported model that
    /// differs from the requested one (OpenRouter names the serving
    /// provider's own model id when it routes elsewhere).
    provider: Option<String>,
    input_tokens: Option<i64>,
    output_tokens: Option<i64>,
    total_tokens: Option<i64>,
    cost_usd: Option<f64>,
    updated_at: i64,
}

impl ResponseUsage {
    /// Include every HTTP response (even unreadable bodies), but not transport
    /// failures with no response. Serde skips the answer and vector payloads.
    pub(crate) fn from_response(requested_model: &str, body: Option<&[u8]>) -> Self {
        let metadata: ResponseMetadata = body
            .and_then(|body| serde_json::from_slice(body).ok())
            .unwrap_or_default();
        let tokens = |key: &str| metadata.usage[key].as_i64().filter(|n| *n >= 0);
        let text = |value: &Value| {
            value
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        let provider = text(&metadata.provider).or_else(|| {
            text(&metadata.model).filter(|reported| !reported.eq_ignore_ascii_case(requested_model))
        });
        Self {
            model: requested_model.to_owned(),
            provider,
            input_tokens: tokens("prompt_tokens"),
            output_tokens: tokens("completion_tokens"),
            total_tokens: tokens("total_tokens"),
            cost_usd: metadata.usage["cost"]
                .as_f64()
                .filter(|cost| cost.is_finite()),
            updated_at: repository::now_ms(),
        }
    }
}

fn ensure_tables(conn: &Connection) -> rusqlite::Result<()> {
    let ready = conn.query_row(
        "SELECT COUNT(*) = 3 FROM sqlite_schema
         WHERE name IN ('processing_openrouter_usage', 'processing_openrouter_usage_task',
                        'processing_selected_models')",
        [],
        |row| row.get::<_, bool>(0),
    )?;
    // Local-only DDL, never inside a response handler.
    if !ready {
        create_tables(conn)?;
    }
    // Archives that predate the serving-provider column already hold the table.
    let has_provider = conn.query_row(
        "SELECT COUNT(*) > 0 FROM pragma_table_info('processing_openrouter_usage')
         WHERE name = 'provider'",
        [],
        |row| row.get::<_, bool>(0),
    )?;
    if !has_provider {
        conn.execute_batch("ALTER TABLE processing_openrouter_usage ADD COLUMN provider TEXT")?;
    }
    Ok(())
}

fn create_tables(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS processing_openrouter_usage (
           task_id TEXT NOT NULL REFERENCES processing_tasks(id) ON DELETE CASCADE,
           kind TEXT NOT NULL, model TEXT NOT NULL, provider TEXT,
           input_tokens INTEGER, output_tokens INTEGER, total_tokens INTEGER, cost_usd REAL,
           updated_at INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS processing_openrouter_usage_task
           ON processing_openrouter_usage(task_id);
         CREATE TABLE IF NOT EXISTS processing_selected_models (
           task_id TEXT PRIMARY KEY REFERENCES processing_tasks(id) ON DELETE CASCADE,
           model TEXT NOT NULL
         );",
    )
}

/// Snapshot the last model actually selected for this task, separately from
/// billable responses. Manual work (no scoped queue task) does not write it.
pub(crate) fn select_model(conn: &Connection, model: &str) {
    if let Some(context) = current() {
        context.select_model(conn, model);
    }
}

pub(crate) async fn select_model_async(model: &str) {
    if let Some(context) = current() {
        let model = model.to_owned();
        let _ =
            tokio::task::spawn_blocking(move || match open_archive_connection(&context.archive) {
                Ok(conn) => context.select_model(&conn, &model),
                Err(e) => log::warn!(target: "processing", "Could not record selected model: {e}"),
            })
            .await;
    }
}

impl Context {
    fn select_model(&self, conn: &Connection, model: &str) {
        let model = model.trim();
        if model.is_empty() {
            return;
        }
        if let Err(e) = conn.execute(
            "INSERT INTO processing_selected_models (task_id, model) VALUES (?1, ?2)
             ON CONFLICT(task_id) DO UPDATE SET model = excluded.model WHERE model <> excluded.model",
            params![self.task_id, model],
        ) {
            log::warn!(target: "processing", "Could not record selected model: {e}");
        }
    }

    pub(crate) fn record(&self, usage: ResponseUsage) {
        let result = (|| -> Result<(), String> {
            let conn = open_archive_connection(&self.archive)?;
            conn.execute(
                "INSERT INTO processing_openrouter_usage
                   (task_id, kind, model, provider, input_tokens, output_tokens, total_tokens,
                    cost_usd, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    self.task_id,
                    self.kind,
                    usage.model,
                    usage.provider,
                    usage.input_tokens,
                    usage.output_tokens,
                    usage.total_tokens,
                    usage.cost_usd,
                    usage.updated_at,
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })();
        if let Err(e) = result {
            log::warn!(target: "processing", "Could not record OpenRouter usage: {e}");
        }
    }
}

const GROUP_COLUMNS: &str = "kind, model, SUM(input_tokens), SUM(output_tokens), SUM(total_tokens),
    SUM(cost_usd), SUM(total_tokens IS NULL OR cost_usd IS NULL), MAX(updated_at),
    json_group_array(DISTINCT provider)";

/// `json_group_array` lists NULL for rows without a provider; keep real names, sorted.
fn providers(json: &str) -> Vec<String> {
    let mut names: Vec<String> = serde_json::from_str::<Vec<Option<String>>>(json)
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .collect();
    names.sort();
    names
}

fn usage_row(row: &Row<'_>, col: usize) -> rusqlite::Result<UsageDto> {
    Ok(UsageDto {
        kind: row.get(col)?,
        model: row.get(col + 1)?,
        input_tokens: row.get(col + 2)?,
        output_tokens: row.get(col + 3)?,
        total_tokens: row.get(col + 4)?,
        cost_usd: row.get(col + 5)?,
        missing_requests: row.get(col + 6)?,
        updated_at: row.get(col + 7)?,
        providers: providers(&row.get::<_, String>(col + 8)?),
    })
}

pub(super) fn planned_model(conn: &Connection, batch_id: &str, kind: &str) -> Option<String> {
    use crate::llm::{planned_asset_llm_model, route::Flow};

    let flow = match kind {
        "embedding" => {
            return super::eligibility::resolve_effective_embedding_contract(conn)
                .ok()
                .map(|contract| contract.model);
        }
        "ocr_correction" => Flow::OcrCorrection,
        "ner" => Flow::Ner,
        "summary" => Flow::Summary,
        "triples" => Flow::Triplets,
        "schema_extract" => {
            let id = repository::batch_operations(conn, batch_id).ok()?.schema?;
            let model: String = conn
                .query_row(
                    "SELECT COALESCE(model, '') FROM extraction_schemas WHERE id = ?1",
                    [&id],
                    |row| row.get(0),
                )
                .ok()?;
            return planned_asset_llm_model(conn, Flow::Schema, Some((&id, &model)));
        }
        // Plain OCR can select a different engine per asset at execution.
        _ => return None,
    };
    planned_asset_llm_model(conn, flow, None)
}

fn available(conn: &Connection, table: &str) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name=?1)",
        [table],
        |row| row.get(0),
    )
}

pub(super) fn batch(conn: &Connection, batch_id: &str) -> Vec<UsageDto> {
    let read = || -> rusqlite::Result<Vec<UsageDto>> {
        if !available(conn, "processing_openrouter_usage")? {
            return Ok(Vec::new());
        }
        let mut stmt = conn.prepare(&format!(
            "SELECT {GROUP_COLUMNS} FROM processing_openrouter_usage
             WHERE task_id IN (SELECT task_id FROM processing_batch_tasks WHERE batch_id = ?1)
             GROUP BY kind, model ORDER BY kind, model"
        ))?;
        let rows = stmt.query_map([batch_id], |row| usage_row(row, 0))?;
        rows.collect()
    };
    read().unwrap_or_else(|e| {
        log::warn!(target: "processing", "Could not read batch usage: {e}");
        Vec::new()
    })
}

#[derive(Default)]
pub(super) struct TaskUsage {
    pub metered: Vec<UsageDto>,
    pub selected_model: Option<String>,
}

pub(super) fn page(
    conn: &Connection,
    tasks: &[repository::TaskSummary],
) -> HashMap<String, TaskUsage> {
    let read = || -> rusqlite::Result<HashMap<String, TaskUsage>> {
        let mut grouped = HashMap::<String, TaskUsage>::new();
        if tasks.is_empty() {
            return Ok(grouped);
        }
        let ids = vec!["?"; tasks.len()].join(",");
        let task_ids = || rusqlite::params_from_iter(tasks.iter().map(|task| &task.task_id));
        if available(conn, "processing_openrouter_usage")? {
            let mut stmt = conn.prepare(&format!(
                "SELECT task_id, {GROUP_COLUMNS} FROM processing_openrouter_usage WHERE task_id IN ({ids})
                 GROUP BY task_id, kind, model ORDER BY task_id, kind, model"
            ))?;
            let entries =
                stmt.query_map(task_ids(), |row| Ok((row.get(0)?, usage_row(row, 1)?)))?;
            for entry in entries {
                let (task_id, usage) = entry?;
                grouped.entry(task_id).or_default().metered.push(usage);
            }
        }
        if available(conn, "processing_selected_models")? {
            let mut stmt = conn.prepare(&format!(
                "SELECT task_id, model FROM processing_selected_models WHERE task_id IN ({ids})"
            ))?;
            let entries = stmt.query_map(task_ids(), |row| Ok((row.get(0)?, row.get(1)?)))?;
            for entry in entries {
                let (task_id, model) = entry?;
                grouped.entry(task_id).or_default().selected_model = Some(model);
            }
        }
        Ok(grouped)
    };
    read().unwrap_or_else(|e| {
        log::warn!(target: "processing", "Could not read task usage: {e}");
        HashMap::new()
    })
}
