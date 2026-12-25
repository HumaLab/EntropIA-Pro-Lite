//! Tauri commands for the batch queue (plan-lote.md §11).
//!
//! Thin async shells: validate arguments, open a short archive connection,
//! run one repository call on the blocking pool, and return a snapshot. All
//! durability lives in `repository`/`recovery`; a lost IPC response never
//! means lost work — the client re-reads the snapshot with its `requestId`.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::State;

use super::repository::{self, BatchAction, TERMINAL_TASK_STATES};
use super::usage;
use crate::db::open::open_archive_connection;
use crate::db::state::AppDbState;

fn payload_hash(parts: &[&str]) -> String {
    let digest = Sha256::digest(parts.join("\u{0}").as_bytes());
    hex::encode(digest)
}

/// Opens a short archive connection and refuses an archive whose batch-queue
/// migration has not run yet. Every caller of the services below — the Tauri
/// commands and the agent endpoint — opens its connection through here.
pub(crate) fn open_ready(db_path: &std::path::Path) -> Result<Connection, String> {
    let conn = open_archive_connection(db_path)?;
    if !repository::is_schema_ready(&conn)? {
        return Err(format!(
            "{}: {} is not applied yet",
            repository::SCHEMA_NOT_READY,
            repository::MIGRATION_NAME
        ));
    }
    Ok(conn)
}

async fn blocking<F, T>(task: F) -> Result<T, String>
where
    F: FnOnce() -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(task)
        .await
        .map_err(|e| format!("processing task failed: {e}"))?
}

// ── DTOs ────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepareResponse {
    pub batch_id: String,
    pub created: bool,
    pub members: usize,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageDto {
    pub kind: String,
    pub model: String,
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub total_tokens: Option<i64>,
    pub cost_usd: Option<f64>,
    pub missing_requests: i64,
    pub updated_at: i64,
    /// Distinct, sorted names of who served the requests; empty when unknown.
    pub providers: Vec<String>,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BatchSnapshotDto {
    pub usage: Vec<UsageDto>,
    pub id: String,
    pub request_id: String,
    pub origin: String,
    pub state: String,
    pub desired_state: String,
    pub operations: Vec<String>,
    pub planning_cursor: i64,
    pub planning_done: bool,
    pub revision: i64,
    pub priority: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
    pub last_error: Option<String>,
    pub members_total: i64,
    pub members_classified: i64,
    pub members_by_classification: Vec<StateCountDto>,
    pub progress_done: i64,
    pub progress_total: Option<i64>,
    pub progress_unknown_tasks: i64,
    pub configuration_blocked_tasks: i64,
    /// The batch still has pages to read with the shared OCRL engine, which
    /// needs its downloaded package (`ppocr_v6_local_info`).
    pub needs_shared_ocr_engine: bool,
    pub tasks_by_state: Vec<StateCountDto>,
    pub tasks_by_kind: Vec<StateCountDto>,
    pub collections: Vec<CollectionRefDto>,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StateCountDto {
    pub name: String,
    pub count: i64,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CollectionRefDto {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BatchSummaryDto {
    pub id: String,
    pub state: String,
    pub desired_state: String,
    pub operations: Vec<String>,
    pub revision: i64,
    pub priority: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub active_units: i64,
    pub failed_units: i64,
    pub succeeded_units: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchCursorDto {
    pub created_at: i64,
    pub id: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListBatchesResponse {
    pub batches: Vec<BatchSummaryDto>,
    pub next_cursor: Option<BatchCursorDto>,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TaskDocumentDto {
    pub asset_path: String,
    pub page_number: Option<i64>,
    pub item_id: String,
    pub item_title: String,
    pub collection_id: String,
    pub collection_name: String,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TaskSummaryDto {
    pub usage: Vec<UsageDto>,
    pub planned_model: Option<String>,
    pub document: Option<TaskDocumentDto>,
    pub task_id: String,
    pub kind: String,
    pub asset_id: String,
    pub domain: String,
    pub subject_kind: String,
    pub subject_id: String,
    pub state: String,
    pub stage: String,
    pub progress_done: i64,
    pub progress_total: i64,
    pub items_seen: Option<i64>,
    pub remote_total: Option<i64>,
    pub outcome: String,
    pub attempt_count: i64,
    pub retry_cycle: i64,
    pub next_retry_at: Option<i64>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub updated_at: i64,
    pub request_state: String,
    pub dependency_task_id: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListTasksResponse {
    pub tasks: Vec<TaskSummaryDto>,
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptDto {
    pub attempt_number: i64,
    pub lease_epoch: i64,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub outcome: String,
    pub retryable: bool,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckpointDto {
    pub unit_key: String,
    pub checksum: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDetailDto {
    pub task_id: String,
    pub kind: String,
    pub asset_id: String,
    pub domain: String,
    pub subject_kind: String,
    pub subject_id: String,
    pub state: String,
    pub stage: String,
    pub progress_done: i64,
    pub progress_total: i64,
    pub items_seen: Option<i64>,
    pub remote_total: Option<i64>,
    pub outcome: String,
    pub attempt_count: i64,
    pub retry_cycle: i64,
    pub next_retry_at: Option<i64>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub checkpoints: Vec<CheckpointDto>,
    pub attempts: Vec<AttemptDto>,
    pub shared_with_batches: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlResponse {
    pub affected: usize,
    pub snapshot: Option<BatchSnapshotDto>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RetryResponse {
    pub reopened: usize,
    pub operation_id: String,
}

/// Durable answer for one manual per-library bibliography synchronization
/// request. `created=false` means the request attached to existing work;
/// `requeued=true` means it explicitly reopened interrupted, blocked, or
/// failed work.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BibliographySyncResponse {
    pub batch_id: String,
    pub task_id: String,
    pub created: bool,
    pub requeued: bool,
}

/// Why one kind of blocked derived work is parked: the stable code the
/// executor wrote beside the message it recorded. `None` while that kind
/// has nothing blocked.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BibliographyBlockedReason {
    pub code: Option<String>,
    pub message: Option<String>,
}

/// The derived task the scheduler is running right now, named for the
/// screen: its kind, the work it belongs to (the work's title, never an id)
/// and its page progress. Pages belong to `bibliography_extract` alone (the
/// pages processed over the pages that need OCR); other kinds carry `0/0`,
/// and so does an extraction whose page total is not measured yet.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BibliographyCurrentTask {
    pub kind: String,
    pub title: String,
    pub pages_done: i64,
    pub pages_total: i64,
}

/// What one requested bibliography sync has actually done so far, read from
/// the task the scheduler owns. `state` is the task's own state vocabulary
/// (`pending`, `running`, `retry_wait`, `blocked`, `interrupted`, `succeeded`,
/// `failed`, `cancelled`); nothing here is inferred from the request.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BibliographySyncStatus {
    pub state: String,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub progress_done: i64,
    pub progress_total: Option<i64>,
    /// Works the finished sync walked, from its durable receipt.
    pub items_seen: Option<i64>,
    pub remote_total: Option<i64>,
    /// Derived work queued since the sync began: one profile per new or
    /// changed work, one extraction per new attachment. Zero on a finished
    /// sync means the library was already up to date.
    pub new_profiles: i64,
    pub new_extractions: i64,
    /// Live derived-work progress across the whole unsettled backlog window
    /// (the window `processing::repository::bibliography_sync_status`
    /// describes): distinct subjects of the kind, settled over queued — works
    /// for the profiles, attachments for the extractions. Each subject is
    /// classified by its latest task in the window (max rowid), so one work
    /// carrying several `bibliography_profile` tasks counts once and the
    /// screen can never show more fichas than the library has works. Keeps
    /// answering while the derived backlog drains after a success — and
    /// while the sync task itself is still `pending` or `running` — so the
    /// screen can follow the work instead of guessing.
    pub profiles_done: i64,
    pub profiles_total: i64,
    pub extractions_done: i64,
    pub extractions_total: i64,
    /// Settled but unsuccessful derived work in the backlog window: subjects
    /// whose latest task `failed` or was `cancelled`. Finished (the counters
    /// still converge: done + failed + left = total) but never counted as
    /// done, so a window where everything failed does not read as complete.
    pub profiles_failed: i64,
    pub extractions_failed: i64,
    /// Live blocked derived work in the backlog window: subjects whose
    /// latest task is parked `blocked`, waiting for a change only the owner
    /// can make. Not settled and never counted as done — the screen says «en
    /// espera» about these.
    pub profiles_blocked: i64,
    pub extractions_blocked: i64,
    /// Live derived work the pull-before-pay gate parked while it waits for the
    /// account's derived cache to arrive from the other devices (plan §2.6, D5,
    /// S5): subjects whose latest task is waiting under
    /// [`crate::sync::derived_gate::DERIVED_WAIT_CODE`]. Not blocked — nothing
    /// is wrong and nothing is owed to the owner, the work re-runs by itself
    /// when the pull lands or the bounded wait expires — and not settled: the
    /// status bar says «esperando resultados de tus otros dispositivos» about
    /// these instead of showing counters that cannot move.
    pub profiles_waiting: i64,
    pub extractions_waiting: i64,
    /// What the blocked work of each kind is parked on, read from each
    /// blocked subject's latest blocked task and named, per kind, by the
    /// first of those in window order (window order, stable across reads):
    /// the stable code the executor wrote (`configuration_required_embedding`
    /// when the embedding engine has no usable configuration,
    /// `configuration_required_ocr` when the OCR engine has none) beside its
    /// recorded message. Each kind names its own reason — profiles never
    /// borrow the extractions' — and `None` while that kind has nothing
    /// blocked.
    pub profiles_blocked_reason: Option<BibliographyBlockedReason>,
    pub extractions_blocked_reason: Option<BibliographyBlockedReason>,
    /// The derived unit executing right now, named — the supervisor runs one
    /// unit at a time, so this is the work the owner is watching (its page
    /// counter moving) or `None` while nothing runs. Never inferred from the
    /// counts: it is the task row the scheduler holds `running`.
    pub current: Option<BibliographyCurrentTask>,
    /// What the derived backlog still needs, in ms. A running extraction is
    /// timed by its own page rate — its remaining pages times the ms per OCR
    /// page measured from its own landed pages — because the average of
    /// other attachments says nothing about a 1500-page book; its long
    /// attempts are excluded from the per-attachment average that times the
    /// attachments queued behind it. Everything else is the *actionable*
    /// remaining subjects of the kind times the average duration of that
    /// kind's finished attempts inside the backlog window. Blocked subjects
    /// are never timed — they wait on the owner, not on the clock — and when
    /// every remaining subject of a kind is blocked that kind has no estimate
    /// at all, so the answer is `None`. `None` as well while the window holds
    /// fewer than three finished attempts, while any kind with actionable
    /// work left has fewer than three to average, or while the running
    /// extraction has not measured a single page — an honest unknown, never a
    /// made-up number.
    pub eta_ms: Option<i64>,
}

/// Reads the durable status of one `bibliography_sync` task.
pub fn bibliography_sync_status(
    conn: &Connection,
    task_id: &str,
) -> Result<BibliographySyncStatus, String> {
    repository::bibliography_sync_status(conn, task_id)
}

/// Honest progress for the manual "synchronize library" button: the state of
/// the scheduler's task, so the UI never claims work that is not happening.
#[tauri::command]
pub async fn processing_bibliography_sync_status(
    task_id: String,
    db: State<'_, AppDbState>,
) -> Result<BibliographySyncStatus, String> {
    let db_path = db.db_path.clone();
    blocking(move || {
        let conn = open_ready(&db_path)?;
        bibliography_sync_status(&conn, &task_id)
    })
    .await
}

/// Honest progress for the restart-safe follower: the status of the newest
/// `bibliography_sync` task, or `null` when none was ever admitted. After an
/// app restart no sync was requested in this session, so this read is what
/// finds the derived backlog that may still be draining. Read-only.
#[tauri::command]
pub async fn processing_latest_bibliography_sync_status(
    db: State<'_, AppDbState>,
) -> Result<Option<BibliographySyncStatus>, String> {
    let db_path = db.db_path.clone();
    blocking(move || {
        let conn = open_ready(&db_path)?;
        repository::latest_bibliography_sync_status(&conn)
    })
    .await
}

fn snapshot_dto(conn: &Connection, snapshot: repository::BatchSnapshot) -> BatchSnapshotDto {
    BatchSnapshotDto {
        usage: usage::batch(conn, &snapshot.id),
        id: snapshot.id,
        request_id: snapshot.request_id,
        origin: snapshot.origin,
        state: snapshot.state,
        desired_state: snapshot.desired_state,
        operations: snapshot.operations,
        planning_cursor: snapshot.planning_cursor,
        planning_done: snapshot.planning_done,
        revision: snapshot.revision,
        priority: snapshot.priority,
        created_at: snapshot.created_at,
        updated_at: snapshot.updated_at,
        started_at: snapshot.started_at,
        finished_at: snapshot.finished_at,
        last_error: snapshot.last_error,
        members_total: snapshot.members_total,
        members_classified: snapshot.members_classified,
        members_by_classification: snapshot
            .members_by_classification
            .into_iter()
            .map(|(name, count)| StateCountDto { name, count })
            .collect(),
        progress_done: snapshot.progress_done,
        progress_total: snapshot.progress_total,
        progress_unknown_tasks: snapshot.progress_unknown_tasks,
        configuration_blocked_tasks: snapshot.configuration_blocked_tasks,
        needs_shared_ocr_engine: snapshot.needs_shared_ocr_engine,
        tasks_by_state: snapshot
            .tasks_by_state
            .into_iter()
            .map(|(name, count)| StateCountDto { name, count })
            .collect(),
        tasks_by_kind: snapshot
            .tasks_by_kind
            .into_iter()
            .map(|(name, count)| StateCountDto { name, count })
            .collect(),
        collections: snapshot
            .collections
            .into_iter()
            .map(|(id, name)| CollectionRefDto { id, name })
            .collect(),
    }
}

// ── Commands ────────────────────────────────────────────────────────────────

/// Transactional core for the manual bibliography command. A request id owns
/// one selected external namespace and one durable response, so a lost IPC
/// response replays without reapplying demand. New request ids pass through to
/// the repository's shared single-flight admission/requeue path.
pub fn apply_bibliography_sync_request(
    conn: &Connection,
    request_id: &str,
    library_type: &str,
    library_id: &str,
) -> Result<BibliographySyncResponse, String> {
    if request_id.trim().is_empty() {
        return Err("invalid_selection: a request id is required".to_string());
    }
    let hash = payload_hash(&[library_type, library_id]);
    conn.execute_batch("BEGIN IMMEDIATE")
        .map_err(|error| format!("Failed to begin bibliography sync request: {error}"))?;
    let applied = (|| {
        if let Some(previous) = repository::find_request(conn, request_id)? {
            if previous.payload_hash != hash {
                return Err(format!(
                    "invalid_selection: request {request_id} was already used with different parameters"
                ));
            }
            let response = previous.response_json.ok_or_else(|| {
                format!("invalid_storage: request {request_id} has no durable response")
            })?;
            return serde_json::from_str::<BibliographySyncResponse>(&response).map_err(|error| {
                format!("invalid_storage: request {request_id} has an invalid response: {error}")
            });
        }

        // Nothing else creates catalog rows: register the local connection
        // and this library first (same transaction, idempotent).
        repository::ensure_local_zotero_library(conn, library_type, library_id)?;
        let outcome = repository::admit_bibliography_sync_demand(conn, library_type, library_id)?;
        let response = BibliographySyncResponse {
            batch_id: outcome.batch_id,
            task_id: outcome.task_id,
            created: outcome.created,
            requeued: outcome.requeued,
        };
        let response_json = serde_json::to_string(&response)
            .map_err(|error| format!("Failed to encode bibliography sync response: {error}"))?;
        repository::record_request(
            conn,
            request_id,
            "bibliography_sync",
            Some(&response.batch_id),
            &hash,
            &response_json,
            repository::now_ms(),
        )?;
        Ok(response)
    })();
    match applied {
        Ok(response) => {
            conn.execute_batch("COMMIT")
                .map_err(|error| format!("Failed to commit bibliography sync request: {error}"))?;
            Ok(response)
        }
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

/// Manually admits or requeues synchronization for one unambiguous catalog
/// library. It schedules through the shared bibliography system batch and
/// returns immediately; the scheduler performs all Zotero page work.
#[tauri::command]
pub async fn processing_sync_bibliography_library(
    request_id: String,
    library_type: String,
    library_id: String,
    db: State<'_, AppDbState>,
) -> Result<BibliographySyncResponse, String> {
    let db_path = db.db_path.clone();
    blocking(move || {
        let conn = open_ready(&db_path)?;
        apply_bibliography_sync_request(&conn, &request_id, &library_type, &library_id)
    })
    .await
}

// ── Services ────────────────────────────────────────────────────────────────
//
// One implementation of each batch operation over a caller-owned connection.
// The Tauri commands below and the agent endpoint (`automation::mcp`) both call
// these, so the rules — validation, idempotency, revision fencing — exist once.

/// Snapshots one batch scope durably as a paused draft. The scope is a set of
/// collections, of items, or both; each file is a member once. Retried
/// requests with the same `request_id` return the original batch; the same id
/// with a different payload is rejected, never forked.
/// Batch OCR modifier: pages whose only text is the native PDF layer are
/// OCR'd too, replacing that text. Off unless the request names it.
pub const OCR_INCLUDE_NATIVE: &str = "ocr_include_native";
/// Batch OCR modifier: with the OCRH mode set to local, the batch runs the
/// local OCRH pipeline (layout + PaddleOCR-VL or GLM-OCR) instead of OCRL
/// (layout + PaddleOCR). Remote and auto modes already run OCRH.
pub const OCR_LOCAL_HIGH: &str = "ocr_local_high";
/// Batch OCR modifier: read with OCRL whatever the OCRH mode is. In Lite that
/// is the shared local engine; in Pro, the engine chosen for OCRL. It cannot
/// be combined with [`OCR_LOCAL_HIGH`].
pub const OCR_LOCAL_LIGHT: &str = "ocr_local_light";

pub fn prepare_batch(
    conn: &Connection,
    request_id: &str,
    collection_ids: &[String],
    item_ids: &[String],
    operations: &[String],
) -> Result<PrepareResponse, String> {
    if request_id.trim().is_empty() || (collection_ids.is_empty() && item_ids.is_empty()) {
        return Err(
            "invalid_selection: a request id and at least one collection or item are required"
                .to_string(),
        );
    }
    let asks = |modifier: &str| operations.iter().any(|op| op == modifier);
    if asks(OCR_LOCAL_LIGHT) && asks(OCR_LOCAL_HIGH) {
        return Err("invalid_selection: choose OCRL or local OCRH, not both".to_string());
    }
    let mut ops: Vec<String> = operations
        .iter()
        .filter(|op| {
            matches!(
                op.as_str(),
                "ocr"
                    | "embeddings"
                    | "ner"
                    | "triples"
                    | "ocr_correction"
                    | "summary"
                    | "preprocess"
            ) || op.strip_prefix("schema:").is_some_and(|id| !id.is_empty())
        })
        .cloned()
        .collect();
    // The OCR modifiers only refine OCR; alone they select nothing.
    if ops.iter().any(|op| op == "ocr") {
        for modifier in [OCR_INCLUDE_NATIVE, OCR_LOCAL_HIGH, OCR_LOCAL_LIGHT] {
            if asks(modifier) {
                ops.push(modifier.to_string());
            }
        }
    }
    ops.sort();
    ops.dedup();
    if ops.is_empty() {
        return Err("invalid_selection: select OCR, embeddings, entities, triples, corrections or summaries".to_string());
    }
    let mut scope = collection_ids.to_vec();
    scope.sort();
    scope.dedup();
    let mut items = item_ids.to_vec();
    items.sort();
    items.dedup();
    // A collection-only scope hashes exactly as it always did, so a request an
    // earlier build recorded still replays instead of reading as a conflict.
    let items_part = format!("items:{}", items.join(","));
    let mut hash_parts = vec![scope.join(","), ops.join(",")];
    if !items.is_empty() {
        hash_parts.push(items_part);
    }
    let hash = payload_hash(&hash_parts.iter().map(String::as_str).collect::<Vec<_>>());
    let scope_json =
        serde_json::to_string(&scope).map_err(|e| format!("Failed to encode scope: {e}"))?;
    let items_json =
        serde_json::to_string(&items).map_err(|e| format!("Failed to encode scope: {e}"))?;
    conn.execute_batch("BEGIN IMMEDIATE")
        .map_err(|e| e.to_string())?;
    let result = (|| {
        if let Some(previous) = repository::find_request(conn, request_id)? {
            if previous.payload_hash != hash {
                return Err(format!("invalid_selection: request {request_id} was already used with different parameters"));
            }
            let batch_id = previous
                .batch_id
                .ok_or_else(|| format!("invalid_selection: request {request_id} has no batch"))?;
            let members: usize = previous
                .response_json
                .as_deref()
                .and_then(|json| serde_json::from_str::<serde_json::Value>(json).ok())
                .and_then(|value| value.get("members")?.as_u64())
                .unwrap_or(0) as usize;
            return Ok(PrepareResponse {
                batch_id,
                created: false,
                members,
            });
        }
        // Every referenced collection and item must exist: a typo must fail
        // here, not produce an empty batch that looks like "nothing to do".
        let count = |table: &str, ids: &str| -> Result<usize, String> {
            conn.query_row(
                &format!(
                    "SELECT COUNT(*) FROM {table} WHERE id IN (SELECT value FROM json_each(?1))"
                ),
                [ids],
                |row| row.get::<_, i64>(0),
            )
            .map(|found| found as usize)
            .map_err(|e| format!("Failed to validate {table}: {e}"))
        };
        if count("collections", &scope_json)? != scope.len() {
            return Err("invalid_selection: one or more collections do not exist".to_string());
        }
        if count("items", &items_json)? != items.len() {
            return Err("invalid_selection: one or more items do not exist".to_string());
        }
        for schema_id in ops.iter().filter_map(|op| op.strip_prefix("schema:")) {
            let exists: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM extraction_schemas WHERE id = ?1)",
                    [schema_id],
                    |row| row.get(0),
                )
                .map_err(|e| format!("Failed to validate schema: {e}"))?;
            if !exists {
                return Err(format!(
                    "invalid_selection: schema {schema_id} does not exist"
                ));
            }
        }
        let batch_id = format!("batch-{}", uuid::Uuid::new_v4());
        let ops_json =
            serde_json::to_string(&ops).map_err(|e| format!("Failed to encode operations: {e}"))?;
        let now = repository::now_ms();
        conn.execute(
            "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, created_at, updated_at)
             VALUES (?1, ?2, 'user', 'preparing', 'pause', ?3, ?4, ?4)",
            rusqlite::params![batch_id, request_id, ops_json, now],
        )
        .map_err(|e| format!("Failed to create batch: {e}"))?;
        // The collections the tab names: the ones selected and the ones the
        // selected items belong to.
        conn.execute(
            "INSERT INTO processing_batch_collections (batch_id, collection_id_snapshot, name_snapshot)
             SELECT ?1, id, name FROM collections
             WHERE id IN (SELECT value FROM json_each(?2))
                OR id IN (SELECT collection_id FROM items WHERE id IN (SELECT value FROM json_each(?3)))",
            rusqlite::params![batch_id, scope_json, items_json],
        )
        .map_err(|e| format!("Failed to snapshot scope: {e}"))?;
        let members = repository::prepare_scope_membership(conn, &batch_id, &scope, &items)?;
        if members == 0 {
            conn.execute(
                "UPDATE processing_batches SET planning_done = 1 WHERE id = ?1",
                [&batch_id],
            )
            .map_err(|e| format!("Failed to close empty planning: {e}"))?;
        }
        let response = serde_json::json!({ "batchId": batch_id, "members": members }).to_string();
        repository::record_request(
            conn,
            request_id,
            "prepare",
            Some(&batch_id),
            &hash,
            &response,
            now,
        )?;
        Ok(PrepareResponse {
            batch_id,
            created: true,
            members,
        })
    })();
    match result {
        Ok(response) => {
            conn.execute_batch("COMMIT").map_err(|e| e.to_string())?;
            Ok(response)
        }
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

/// Confirms a prepared draft: planning runs to completion in the background
/// and execution starts. The update is conditional on the state and revision
/// it just read, so two starts fenced by the same revision run exactly once
/// even when they race.
pub fn start_batch(
    conn: &Connection,
    batch_id: &str,
    expected_revision: Option<i64>,
) -> Result<BatchSnapshotDto, String> {
    let (state, revision): (String, i64) = conn
        .query_row(
            "SELECT state, revision FROM processing_batches WHERE id = ?1",
            [batch_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|_| format!("invalid_selection: unknown batch {batch_id}"))?;
    if let Some(expected) = expected_revision {
        if expected != revision {
            return Err(format!(
                "revision_conflict: batch {batch_id} is at revision {revision}, not {expected}"
            ));
        }
    }
    if state != "ready" {
        return Err(format!(
            "invalid_transition: batch {batch_id} is {state}, only a prepared draft can start"
        ));
    }
    let updated = conn
        .execute(
            "UPDATE processing_batches SET desired_state = 'run', updated_at = strftime('%s', 'now') * 1000,
               revision = revision + 1
             WHERE id = ?1 AND state = 'ready' AND revision = ?2",
            rusqlite::params![batch_id, revision],
        )
        .map_err(|e| format!("Failed to start {batch_id}: {e}"))?;
    if updated == 0 {
        return Err(format!(
            "revision_conflict: batch {batch_id} changed while it was being started"
        ));
    }
    batch_snapshot(conn, batch_id)
}

/// Pauses, resumes, or cancels one batch — or every live batch when
/// `batch_id` is absent (pause/resume only; cancelling everything at once is
/// rejected so a misclick cannot wipe the whole queue). Bulk control rejects
/// a scalar expected revision; unfenced bulk calls validate each target
/// against its own current revision.
pub fn control_batches(
    conn: &Connection,
    request: &ControlRequest,
) -> Result<ControlResponse, String> {
    let action = control_action(request)?;
    let targets: Vec<String> = match &request.batch_id {
        Some(id) => vec![id.clone()],
        None => conn
            .prepare("SELECT id FROM processing_batches WHERE state NOT IN ('completed', 'completed_with_errors', 'cancelled')")
            .map_err(|e| format!("Failed to list live batches: {e}"))?
            .query_map([], |row| row.get(0))
            .map_err(|e| format!("Failed to list live batches: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Failed to list live batches: {e}"))?,
    };
    let affected = targets.len();
    for id in &targets {
        repository::control_batch(conn, id, action, request.expected_revision)?;
    }
    let snapshot = match targets.as_slice() {
        [single] => Some(batch_snapshot(conn, single)?),
        _ => None,
    };
    Ok(ControlResponse { affected, snapshot })
}

/// Sets one batch scheduling priority (0 = background, 1 = high,
/// 2 = interactive) and answers with the fresh snapshot. Revision-fenced:
/// a stale caller fails closed instead of silently overriding a newer intent.
pub fn set_priority(
    conn: &Connection,
    request: &SetPriorityRequest,
) -> Result<BatchSnapshotDto, String> {
    repository::set_batch_priority(
        conn,
        &request.batch_id,
        request.priority,
        request.expected_revision,
    )?;
    batch_snapshot(conn, &request.batch_id)
}

/// Reopens failed units and, for bulk Retry, configuration-blocked units,
/// pulling their failed dependencies along. History is preserved; successes
/// are never rerun.
/// Idempotent per `request_id`: a replay opens exactly one cycle.
pub fn retry_batch(
    conn: &Connection,
    request_id: &str,
    batch_id: &str,
    task_id: Option<&str>,
    failed_only: bool,
) -> Result<RetryResponse, String> {
    if request_id.trim().is_empty() {
        return Err("invalid_selection: a request id is required".to_string());
    }
    if task_id.is_none() && !failed_only {
        return Err("invalid_selection: retry needs a task or failed_only".to_string());
    }
    let hash = payload_hash(&[
        batch_id,
        task_id.unwrap_or(""),
        if failed_only { "failed" } else { "single" },
    ]);
    if let Some(previous) = repository::find_request(conn, request_id)? {
        if previous.payload_hash != hash {
            return Err(format!("invalid_selection: request {request_id} was already used with different parameters"));
        }
        let reopened = previous
            .response_json
            .as_deref()
            .and_then(|json| serde_json::from_str::<serde_json::Value>(json).ok())
            .and_then(|value| value.get("reopened")?.as_u64())
            .unwrap_or(0) as usize;
        return Ok(RetryResponse {
            reopened,
            operation_id: request_id.to_string(),
        });
    }
    let reopened = repository::retry_failed(conn, batch_id, task_id)?;
    let response = serde_json::json!({ "reopened": reopened }).to_string();
    repository::record_request(
        conn,
        request_id,
        "retry",
        Some(batch_id),
        &hash,
        &response,
        repository::now_ms(),
    )?;
    Ok(RetryResponse {
        reopened,
        operation_id: request_id.to_string(),
    })
}

/// One page of batches, newest first, with the keyset cursor of the next one.
pub fn list_batches_page(
    conn: &Connection,
    states: Option<&[String]>,
    after: Option<(i64, String)>,
    limit: usize,
) -> Result<ListBatchesResponse, String> {
    let (batches, next) = repository::list_batches(conn, states, after, limit)?;
    Ok(ListBatchesResponse {
        batches: batches
            .into_iter()
            .map(|b| BatchSummaryDto {
                id: b.id,
                state: b.state,
                desired_state: b.desired_state,
                operations: b.operations,
                revision: b.revision,
                priority: b.priority,
                created_at: b.created_at,
                updated_at: b.updated_at,
                active_units: b.active_units,
                failed_units: b.failed_units,
                succeeded_units: b.succeeded_units,
            })
            .collect(),
        next_cursor: next.map(|(created_at, id)| BatchCursorDto { created_at, id }),
    })
}

/// The durable snapshot of one batch.
pub fn batch_snapshot(conn: &Connection, batch_id: &str) -> Result<BatchSnapshotDto, String> {
    Ok(snapshot_dto(
        conn,
        repository::read_batch_snapshot(conn, batch_id)?,
    ))
}

/// The filters and paging of [`list_batch_tasks`].
#[derive(Debug, Clone, Default)]
pub struct TaskQuery<'a> {
    pub state: Option<&'a str>,
    pub kind: Option<&'a str>,
    pub after_task_id: Option<&'a str>,
    pub limit: usize,
    pub offset: usize,
}

/// One page of a batch's tasks.
pub fn list_batch_tasks(
    conn: &Connection,
    batch_id: &str,
    query: &TaskQuery<'_>,
) -> Result<ListTasksResponse, String> {
    let (tasks, next) = repository::list_tasks(
        conn,
        batch_id,
        query.state,
        query.kind,
        query.after_task_id,
        query.limit,
        query.offset,
    )?;
    let mut by_task = usage::page(conn, &tasks);
    // A page can contain many units of the same flow, so resolve each once.
    let mut plans = HashMap::new();
    Ok(ListTasksResponse {
        tasks: tasks
            .into_iter()
            .map(|t| {
                let observed = by_task.remove(&t.task_id).unwrap_or_default();
                let planned_model = if observed.metered.is_empty() {
                    observed.selected_model.or_else(|| {
                        if TERMINAL_TASK_STATES.contains(&t.state.as_str()) {
                            return None;
                        }
                        plans
                            .entry(t.kind.clone())
                            .or_insert_with(|| usage::planned_model(conn, batch_id, &t.kind))
                            .clone()
                    })
                } else {
                    None
                };
                TaskSummaryDto {
                    usage: observed.metered,
                    planned_model,
                    document: t.document.map(|d| TaskDocumentDto {
                        asset_path: d.asset_path,
                        page_number: d.page_number,
                        item_id: d.item_id,
                        item_title: d.item_title,
                        collection_id: d.collection_id,
                        collection_name: d.collection_name,
                    }),
                    task_id: t.task_id,
                    kind: t.kind,
                    asset_id: t.asset_id,
                    domain: t.domain,
                    subject_kind: t.subject_kind,
                    subject_id: t.subject_id,
                    state: t.state,
                    stage: t.stage,
                    progress_done: t.progress_done,
                    progress_total: t.progress_total,
                    items_seen: t.items_seen,
                    remote_total: t.remote_total,
                    outcome: t.outcome,
                    attempt_count: t.attempt_count,
                    retry_cycle: t.retry_cycle,
                    next_retry_at: t.next_retry_at,
                    error_code: t.error_code,
                    error_message: t.error_message,
                    updated_at: t.updated_at,
                    request_state: t.request_state,
                    dependency_task_id: t.dependency_task_id,
                }
            })
            .collect(),
        next_cursor: next,
    })
}

/// One task of a batch with its checkpoints and its latest attempts.
pub fn task_detail(
    conn: &Connection,
    batch_id: &str,
    task_id: &str,
    attempt_limit: usize,
) -> Result<TaskDetailDto, String> {
    let detail = repository::read_task_detail(conn, batch_id, task_id, attempt_limit)?;
    Ok(TaskDetailDto {
        task_id: detail.task_id,
        kind: detail.kind,
        asset_id: detail.asset_id,
        domain: detail.domain,
        subject_kind: detail.subject_kind,
        subject_id: detail.subject_id,
        state: detail.state,
        stage: detail.stage,
        progress_done: detail.progress_done,
        progress_total: detail.progress_total,
        items_seen: detail.items_seen,
        remote_total: detail.remote_total,
        outcome: detail.outcome,
        attempt_count: detail.attempt_count,
        retry_cycle: detail.retry_cycle,
        next_retry_at: detail.next_retry_at,
        error_code: detail.error_code,
        error_message: detail.error_message,
        checkpoints: detail
            .checkpoints
            .into_iter()
            .map(|(unit_key, checksum, created_at)| CheckpointDto {
                unit_key,
                checksum,
                created_at,
            })
            .collect(),
        attempts: detail
            .attempts
            .into_iter()
            .map(|a| AttemptDto {
                attempt_number: a.attempt_number,
                lease_epoch: a.lease_epoch,
                started_at: a.started_at,
                finished_at: a.finished_at,
                outcome: a.outcome,
                retryable: a.retryable,
                error_code: a.error_code,
                error_message: a.error_message,
            })
            .collect(),
        shared_with_batches: detail.shared_with_batches,
    })
}

// ── Batch commands ──────────────────────────────────────────────────────────

/// The tab's own request checks, run before the archive is opened and worded
/// as the command always worded them. The tab never sends item ids.
fn validate_tab_prepare(
    request_id: &str,
    collection_ids: &[String],
    operations: &[String],
) -> Result<(), String> {
    if request_id.trim().is_empty() || collection_ids.is_empty() {
        return Err(
            "invalid_selection: a request id and at least one collection are required".to_string(),
        );
    }
    let known = operations.iter().any(|op| {
        matches!(
            op.as_str(),
            "ocr" | "embeddings" | "ner" | "triples" | "ocr_correction" | "summary" | "preprocess"
        ) || op.strip_prefix("schema:").is_some_and(|id| !id.is_empty())
    });
    if !known {
        return Err("invalid_selection: select OCR, embeddings, entities, triples, corrections or summaries".to_string());
    }
    Ok(())
}

/// Snapshots one batch scope durably and returns its id immediately (see
/// [`prepare_batch`]).
#[tauri::command]
pub async fn processing_prepare(
    request_id: String,
    collection_ids: Vec<String>,
    operations: Vec<String>,
    db: State<'_, AppDbState>,
) -> Result<PrepareResponse, String> {
    validate_tab_prepare(&request_id, &collection_ids, &operations)?;
    let db_path = db.db_path.clone();
    blocking(move || {
        let conn = open_ready(&db_path)?;
        prepare_batch(&conn, &request_id, &collection_ids, &[], &operations)
    })
    .await
}

/// Confirms a prepared draft (see [`start_batch`]). Answers from the durable
/// row, not from the worker.
#[tauri::command]
pub async fn processing_start(
    batch_id: String,
    expected_revision: Option<i64>,
    db: State<'_, AppDbState>,
) -> Result<BatchSnapshotDto, String> {
    let db_path = db.db_path.clone();
    blocking(move || {
        let conn = open_ready(&db_path)?;
        start_batch(&conn, &batch_id, expected_revision)
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlRequest {
    pub batch_id: Option<String>,
    pub action: String,
    pub expected_revision: Option<i64>,
}

fn validate_control_scope(request: &ControlRequest) -> Result<(), String> {
    if request.batch_id.is_none() && request.expected_revision.is_some() {
        return Err("invalid_selection: expected_revision requires a batch_id".to_string());
    }
    Ok(())
}

/// The action a control request names, validated without touching the
/// archive: an unknown action, a scalar revision for a bulk target set and
/// cancel-all are refused before any connection is opened.
fn control_action(request: &ControlRequest) -> Result<BatchAction, String> {
    let action = match request.action.as_str() {
        "pause" => BatchAction::Pause,
        "resume" => BatchAction::Resume,
        "cancel" => BatchAction::Cancel,
        other => return Err(format!("invalid_selection: unknown action {other}")),
    };
    validate_control_scope(request)?;
    if request.batch_id.is_none() && action == BatchAction::Cancel {
        return Err("invalid_selection: cancelling every batch at once is not allowed".to_string());
    }
    Ok(action)
}

/// Pauses, resumes, or cancels one batch or every live batch (see
/// [`control_batches`]). Invalid requests fail before the archive is opened.
#[tauri::command]
pub async fn processing_control(
    request: ControlRequest,
    db: State<'_, AppDbState>,
) -> Result<ControlResponse, String> {
    control_action(&request)?;
    let db_path = db.db_path.clone();
    blocking(move || {
        let conn = open_ready(&db_path)?;
        control_batches(&conn, &request)
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetPriorityRequest {
    pub batch_id: String,
    pub priority: i64,
    pub expected_revision: Option<i64>,
}

/// Sets one batch scheduling priority (see [`set_priority`]).
#[tauri::command]
pub async fn processing_set_priority(
    request: SetPriorityRequest,
    db: State<'_, AppDbState>,
) -> Result<BatchSnapshotDto, String> {
    let db_path = db.db_path.clone();
    blocking(move || {
        let conn = open_ready(&db_path)?;
        set_priority(&conn, &request)
    })
    .await
}

/// Opens a new retry cycle (see [`retry_batch`]). Bulk Retry also accepts
/// configuration blocks; the `failed_only` flag keeps its wire name.
/// Double-clicks open exactly one cycle.
#[tauri::command]
pub async fn processing_retry(
    request_id: String,
    batch_id: String,
    task_id: Option<String>,
    failed_only: bool,
    db: State<'_, AppDbState>,
) -> Result<RetryResponse, String> {
    if request_id.trim().is_empty() {
        return Err("invalid_selection: a request id is required".to_string());
    }
    if task_id.is_none() && !failed_only {
        return Err("invalid_selection: retry needs a task or failed_only".to_string());
    }
    let db_path = db.db_path.clone();
    blocking(move || {
        let conn = open_ready(&db_path)?;
        retry_batch(
            &conn,
            &request_id,
            &batch_id,
            task_id.as_deref(),
            failed_only,
        )
    })
    .await
}

/// Requeues the embedding units parked on a configuration change under the
/// current configuration (see [`super::repository::resume_paused_embeddings`]).
/// Inicio's «Reanudar»: the click is the consent to run them.
#[tauri::command]
pub async fn processing_resume_paused_embeddings(
    db: State<'_, AppDbState>,
) -> Result<usize, String> {
    let db_path = db.db_path.clone();
    blocking(move || {
        let conn = open_ready(&db_path)?;
        super::repository::resume_paused_embeddings(&conn)
    })
    .await
}

#[tauri::command]
pub async fn processing_list_batches(
    states: Option<Vec<String>>,
    cursor_created_at: Option<i64>,
    cursor_id: Option<String>,
    limit: Option<usize>,
    db: State<'_, AppDbState>,
) -> Result<ListBatchesResponse, String> {
    let db_path = db.db_path.clone();
    blocking(move || {
        let conn = open_ready(&db_path)?;
        list_batches_page(
            &conn,
            states.as_deref(),
            cursor_created_at.zip(cursor_id),
            limit.unwrap_or(50),
        )
    })
    .await
}

#[tauri::command]
pub async fn processing_get_batch(
    batch_id: String,
    db: State<'_, AppDbState>,
) -> Result<BatchSnapshotDto, String> {
    let db_path = db.db_path.clone();
    blocking(move || {
        let conn = open_ready(&db_path)?;
        batch_snapshot(&conn, &batch_id)
    })
    .await
}

/// A unit of work an asset is waiting on, as the item view shows it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetActiveTaskDto {
    pub task_id: String,
    /// `pending`, `retry_wait` or `running`.
    pub state: String,
    pub progress_done: i64,
    pub progress_total: Option<i64>,
    pub queued_at: i64,
    /// When its open attempt started (ms), while the unit is running: the
    /// item view counts the elapsed time from it.
    pub started_at: Option<i64>,
}

/// R16: the live `kind` unit of an asset, when some batch still wants it
/// run. The item view's OCR state lived only in memory, fed by events: after
/// leaving and returning to the document a running OCRH was invisible and the
/// previous extraction showed as DONE.
pub(crate) fn asset_active_task(
    conn: &Connection,
    asset_id: &str,
    kind: &str,
) -> Result<Option<AssetActiveTaskDto>, String> {
    let Some(task_id) = repository::live_task(conn, "corpus", "asset", asset_id, kind)? else {
        return Ok(None);
    };
    if !repository::execution_wanted(conn, &task_id)? {
        return Ok(None);
    }
    let (state, progress_done, progress_total, queued_at): (String, i64, Option<i64>, i64) = conn
        .query_row(
            "SELECT state, progress_done, progress_total, created_at
             FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .map_err(|e| format!("Failed to read task {task_id}: {e}"))?;
    if !matches!(state.as_str(), "pending" | "retry_wait" | "running") {
        return Ok(None);
    }
    let started_at = if state == "running" {
        conn.query_row(
            "SELECT started_at FROM processing_attempts
              WHERE task_id = ?1 AND finished_at IS NULL
              ORDER BY started_at DESC LIMIT 1",
            [&task_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("Failed to read the running attempt of {task_id}: {e}"))?
    } else {
        None
    };
    Ok(Some(AssetActiveTaskDto {
        task_id,
        state,
        progress_done,
        progress_total,
        queued_at,
        started_at,
    }))
}

#[tauri::command]
pub async fn processing_asset_active_task(
    asset_id: String,
    kind: String,
    db: State<'_, AppDbState>,
) -> Result<Option<AssetActiveTaskDto>, String> {
    let db_path = db.db_path.clone();
    blocking(move || {
        let conn = open_ready(&db_path)?;
        asset_active_task(&conn, &asset_id, &kind)
    })
    .await
}

// Keep in step with OCR_ACTIVE_TASKS_BATCH_SIZE in batch-processing.ts.
const MAX_ACTIVE_OCR_ASSETS: usize = 64;

fn active_ocr_batch(
    conn: &Connection,
    asset_ids: &[String],
) -> Result<HashMap<String, AssetActiveTaskDto>, String> {
    // Prefilter only to live candidates using the queue's partial index. The
    // single-page reader still decides demand, state, and attempt progress.
    let excluded = TERMINAL_TASK_STATES
        .iter()
        .map(|state| format!("'{state}'"))
        .collect::<Vec<_>>()
        .join(", ");
    let placeholders = vec!["?"; asset_ids.len()].join(", ");
    let lookup_error = |e| format!("Failed to look up live OCR candidates: {e}");
    let mut stmt = conn
        .prepare(&format!(
            "SELECT subject_id FROM processing_tasks
             WHERE domain = 'corpus' AND subject_kind = 'asset' AND kind = 'ocr'
               AND subject_id IN ({placeholders}) AND state NOT IN ({excluded})"
        ))
        .map_err(lookup_error)?;
    let candidates = stmt
        .query_map(rusqlite::params_from_iter(asset_ids), |row| {
            row.get::<_, String>(0)
        })
        .map_err(lookup_error)?;
    let mut active = HashMap::new();
    for candidate in candidates {
        let asset_id = candidate.map_err(lookup_error)?;
        // Restoration has always treated an error on a page as no active task.
        if let Ok(Some(task)) = asset_active_task(conn, &asset_id, "ocr") {
            active.insert(asset_id, task);
        }
    }
    Ok(active)
}

#[tauri::command]
pub async fn processing_assets_active_ocr(
    asset_ids: Vec<String>,
    db: State<'_, AppDbState>,
) -> Result<HashMap<String, AssetActiveTaskDto>, String> {
    if asset_ids.len() > MAX_ACTIVE_OCR_ASSETS {
        return Err(format!(
            "Expected at most {MAX_ACTIVE_OCR_ASSETS} asset IDs"
        ));
    }
    if asset_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let db_path = db.db_path.clone();
    blocking(move || {
        let conn = open_ready(&db_path)?;
        active_ocr_batch(&conn, &asset_ids)
    })
    .await
}

#[tauri::command]
pub async fn processing_list_tasks(
    batch_id: String,
    state: Option<String>,
    kind: Option<String>,
    after_task_id: Option<String>,
    limit: Option<usize>,
    offset: Option<usize>,
    db: State<'_, AppDbState>,
) -> Result<ListTasksResponse, String> {
    let db_path = db.db_path.clone();
    blocking(move || {
        let conn = open_ready(&db_path)?;
        list_batch_tasks(
            &conn,
            &batch_id,
            &TaskQuery {
                state: state.as_deref(),
                kind: kind.as_deref(),
                after_task_id: after_task_id.as_deref(),
                limit: limit.unwrap_or(50),
                offset: offset.unwrap_or(0),
            },
        )
    })
    .await
}

#[tauri::command]
pub async fn processing_get_task(
    batch_id: String,
    task_id: String,
    attempt_limit: Option<usize>,
    db: State<'_, AppDbState>,
) -> Result<TaskDetailDto, String> {
    let db_path = db.db_path.clone();
    blocking(move || {
        let conn = open_ready(&db_path)?;
        task_detail(&conn, &batch_id, &task_id, attempt_limit.unwrap_or(20))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::test_archive::{item_id, seeded_archive, ALFA, BETA};

    fn archive() -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let db_path = seeded_archive(dir.path());
        let conn = open_ready(&db_path).expect("a migrated archive is ready");
        (dir, conn)
    }

    fn batch_count(conn: &Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM processing_batches", [], |row| {
            row.get(0)
        })
        .unwrap()
    }

    /// R16: the item view sees an OCR as in progress only while it is
    /// queued or running and some batch still wants it.
    #[test]
    fn an_asset_reports_only_wanted_units_that_are_in_progress() {
        let (_dir, conn) = archive();
        conn.execute(
            "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, created_at, updated_at)
             VALUES ('b', 'req', 'manual', 'running', 'run', '[\"ocr\"]', 1, 1)",
            [],
        )
        .unwrap();
        let task = repository::admit_or_attach(&conn, "b", "ocr", "ast_alfa_2", 0, "fp", "c", None)
            .unwrap()
            .task_id;

        let active = asset_active_task(&conn, "ast_alfa_2", "ocr")
            .unwrap()
            .expect("queued");
        assert_eq!(
            (active.task_id.as_str(), active.state.as_str()),
            (task.as_str(), "pending")
        );
        assert!(asset_active_task(&conn, "ast_alfa_2", "embedding")
            .unwrap()
            .is_none());

        conn.execute(
            "UPDATE processing_tasks SET state = 'interrupted' WHERE id = ?1",
            [&task],
        )
        .unwrap();
        assert!(
            asset_active_task(&conn, "ast_alfa_2", "ocr")
                .unwrap()
                .is_none(),
            "an interrupted unit is not in progress"
        );

        conn.execute(
            "UPDATE processing_tasks SET state = 'running' WHERE id = ?1",
            [&task],
        )
        .unwrap();
        conn.execute("UPDATE processing_batches SET desired_state = 'pause'", [])
            .unwrap();
        assert!(
            asset_active_task(&conn, "ast_alfa_2", "ocr")
                .unwrap()
                .is_none(),
            "a unit nobody wants run any more is not in progress"
        );
    }

    #[test]
    fn a_running_unit_reports_when_its_open_attempt_started() {
        let (_dir, conn) = archive();
        conn.execute(
            "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, created_at, updated_at)
             VALUES ('b', 'req', 'manual', 'running', 'run', '[\"ocr\"]', 1, 1)",
            [],
        )
        .unwrap();
        let task = repository::admit_or_attach(&conn, "b", "ocr", "ast_alfa_2", 0, "fp", "c", None)
            .unwrap()
            .task_id;
        let started = |conn: &Connection| {
            asset_active_task(conn, "ast_alfa_2", "ocr")
                .unwrap()
                .expect("in progress")
                .started_at
        };
        assert_eq!(started(&conn), None, "a queued unit has not started");

        conn.execute(
            "UPDATE processing_tasks SET state = 'running' WHERE id = ?1",
            [&task],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO processing_attempts (task_id, attempt_number, lease_epoch, started_at, finished_at, outcome)
             VALUES (?1, 1, 1, 1000, 1500, 'failed'), (?1, 2, 2, 2000, NULL, 'open')",
            [&task],
        )
        .unwrap();
        assert_eq!(
            started(&conn),
            Some(2000),
            "the open attempt, not the finished one"
        );
    }

    #[test]
    fn active_ocr_batch_matches_single_page_probe() {
        let (_dir, conn) = archive();
        conn.execute(
            "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, created_at, updated_at)
             VALUES ('b', 'req', 'manual', 'running', 'run', '[\"ocr\"]', 1, 1)",
            [],
        )
        .unwrap();
        let pending =
            repository::admit_or_attach(&conn, "b", "ocr", "ast_alfa_1", 0, "fp", "c", None)
                .unwrap()
                .task_id;
        let running =
            repository::admit_or_attach(&conn, "b", "ocr", "ast_alfa_2", 0, "fp", "c", None)
                .unwrap()
                .task_id;
        conn.execute(
            "UPDATE processing_tasks SET state = 'running', progress_done = 2, progress_total = 5
             WHERE id = ?1",
            [&running],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO processing_attempts (task_id, attempt_number, lease_epoch, started_at, finished_at, outcome)
             VALUES (?1, 1, 1, 2000, NULL, 'open')",
            [&running],
        )
        .unwrap();

        let ids = ["ast_alfa_1", "missing", "ast_alfa_2", "ast_alfa_1"].map(str::to_owned);
        let only_requested = active_ocr_batch(&conn, &ids[..2]).unwrap();
        assert_eq!(only_requested.len(), 1);
        assert!(only_requested.contains_key("ast_alfa_1"));
        let compare = |expected_len| {
            let active = active_ocr_batch(&conn, &ids).unwrap();
            assert_eq!(active.len(), expected_len);
            for asset_id in &ids {
                let single = asset_active_task(&conn, asset_id, "ocr").unwrap();
                assert_eq!(
                    serde_json::to_value(active.get(asset_id)).unwrap(),
                    serde_json::to_value(single).unwrap(),
                    "{asset_id}"
                );
            }
        };
        compare(2);

        conn.execute(
            "UPDATE processing_tasks SET state = 'interrupted' WHERE id = ?1",
            [&pending],
        )
        .unwrap();
        compare(1);
        conn.execute("UPDATE processing_batches SET desired_state = 'pause'", [])
            .unwrap();
        compare(0);
    }

    /// Planning normally moves a draft to `ready` in the background; these
    /// tests drive the transition by hand to exercise start's fencing alone.
    fn mark_ready(conn: &Connection, batch_id: &str) {
        conn.execute(
            "UPDATE processing_batches SET state = 'ready', planning_done = 1 WHERE id = ?1",
            [batch_id],
        )
        .unwrap();
    }

    fn ops(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn prepare_snapshots_a_paused_draft_and_replays_the_same_request() {
        let (_dir, conn) = archive();
        let first = prepare_batch(&conn, "req-1", &[ALFA.to_string()], &[], &ops(&["ocr"]))
            .expect("prepare a draft");
        assert!(first.created);
        assert_eq!(first.members, 2, "the two assets of the first Alfa item");
        let snapshot = batch_snapshot(&conn, &first.batch_id).unwrap();
        assert_eq!(snapshot.state, "preparing");
        assert_eq!(snapshot.desired_state, "pause");
        assert_eq!(snapshot.operations, vec!["ocr".to_string()]);
        assert_eq!(snapshot.origin, "user");

        let replay = prepare_batch(&conn, "req-1", &[ALFA.to_string()], &[], &ops(&["ocr"]))
            .expect("the same request replays");
        assert_eq!(replay.batch_id, first.batch_id);
        assert!(!replay.created);
        assert_eq!(replay.members, 2);
        assert_eq!(
            batch_count(&conn),
            1,
            "a replay never creates a second batch"
        );
    }

    #[test]
    fn prepare_keeps_the_native_text_option_only_alongside_ocr() {
        let (_dir, conn) = archive();
        let with_ocr = prepare_batch(
            &conn,
            "req-1",
            &[ALFA.to_string()],
            &[],
            &ops(&["ocr", "ocr_include_native"]),
        )
        .expect("prepare with the option");
        assert_eq!(
            batch_snapshot(&conn, &with_ocr.batch_id)
                .unwrap()
                .operations,
            vec!["ocr".to_string(), "ocr_include_native".to_string()]
        );
        let without_ocr = prepare_batch(
            &conn,
            "req-2",
            &[ALFA.to_string()],
            &[],
            &ops(&["embeddings", "ocr_include_native"]),
        )
        .expect("prepare without OCR");
        assert_eq!(
            batch_snapshot(&conn, &without_ocr.batch_id)
                .unwrap()
                .operations,
            vec!["embeddings".to_string()]
        );
        let alone = prepare_batch(
            &conn,
            "req-3",
            &[ALFA.to_string()],
            &[],
            &ops(&["ocr_include_native", "ocr_local_high"]),
        )
        .expect_err("the modifiers alone select nothing");
        assert!(alone.starts_with("invalid_selection"), "{alone}");
        let high = prepare_batch(
            &conn,
            "req-4",
            &[ALFA.to_string()],
            &[],
            &ops(&["ocr", "ocr_local_high"]),
        )
        .expect("prepare with local OCRH");
        assert_eq!(
            batch_snapshot(&conn, &high.batch_id).unwrap().operations,
            vec!["ocr".to_string(), "ocr_local_high".to_string()]
        );
    }

    #[test]
    fn prepare_takes_ocrl_with_ocr_and_refuses_it_beside_local_ocrh() {
        let (_dir, conn) = archive();
        let prepare = |request: &str, operations: &[&str]| {
            prepare_batch(&conn, request, &[ALFA.to_string()], &[], &ops(operations))
        };
        let stored = |prepared: PrepareResponse| {
            batch_snapshot(&conn, &prepared.batch_id)
                .unwrap()
                .operations
        };
        assert_eq!(
            stored(prepare("req-1", &["ocr_local_light", "ocr", "ocr_include_native"]).unwrap()),
            ["ocr", "ocr_include_native", "ocr_local_light"]
        );
        // Like the other modifiers, it only refines OCR.
        assert_eq!(
            stored(prepare("req-2", &["embeddings", "ocr_local_light"]).unwrap()),
            ["embeddings"]
        );
        assert!(prepare("req-3", &["ocr_local_light"])
            .unwrap_err()
            .starts_with("invalid_selection: select OCR"));

        let before = batch_count(&conn);
        assert_eq!(
            prepare("req-4", &["ocr", "ocr_local_light", "ocr_local_high"]).unwrap_err(),
            "invalid_selection: choose OCRL or local OCRH, not both"
        );
        assert_eq!(batch_count(&conn), before);
        assert!(repository::find_request(&conn, "req-4").unwrap().is_none());
    }

    fn snapshot_collection_ids(conn: &Connection, batch_id: &str) -> Vec<String> {
        let mut ids: Vec<String> = batch_snapshot(conn, batch_id)
            .unwrap()
            .collections
            .into_iter()
            .map(|collection| collection.id)
            .collect();
        ids.sort();
        ids
    }

    #[test]
    fn prepare_by_items_takes_only_their_assets_and_names_their_collections() {
        let (_dir, conn) = archive();
        let items = [item_id(ALFA, 1), item_id(BETA, 1)];
        let prepared = prepare_batch(&conn, "req-1", &[], &items, &ops(&["ocr"]))
            .expect("items alone are a scope");
        assert_eq!(prepared.members, 2, "only the first Alfa item has files");
        assert_eq!(
            snapshot_collection_ids(&conn, &prepared.batch_id),
            vec![ALFA.to_string(), BETA.to_string()]
        );
    }

    #[test]
    fn a_collection_and_one_of_its_items_count_each_file_once() {
        let (_dir, conn) = archive();
        let prepared = prepare_batch(
            &conn,
            "req-1",
            &[ALFA.to_string()],
            &[item_id(ALFA, 1)],
            &ops(&["ocr"]),
        )
        .unwrap();
        assert_eq!(prepared.members, 2);
        assert_eq!(
            snapshot_collection_ids(&conn, &prepared.batch_id),
            vec![ALFA.to_string()]
        );
    }

    #[test]
    fn prepare_refuses_an_unknown_item_without_creating_anything() {
        let (_dir, conn) = archive();
        let error = prepare_batch(
            &conn,
            "req-1",
            &[],
            &[item_id(ALFA, 1), "ite_missing".to_string()],
            &ops(&["ocr"]),
        )
        .expect_err("a missing item fails");
        assert_eq!(error, "invalid_selection: one or more items do not exist");
        assert_eq!(batch_count(&conn), 0);
    }

    #[test]
    fn prepare_refuses_an_empty_scope() {
        let (_dir, conn) = archive();
        let error = prepare_batch(&conn, "req-1", &[], &[], &ops(&["ocr"])).expect_err("empty");
        assert_eq!(
            error,
            "invalid_selection: a request id and at least one collection or item are required"
        );
    }

    /// The tab replays a lost IPC answer with the same request id. A request
    /// recorded by an earlier build must still match, so a collection-only
    /// scope keeps the exact hash it always had.
    #[test]
    fn a_collection_only_request_keeps_the_hash_earlier_builds_recorded() {
        let (_dir, conn) = archive();
        prepare_batch(&conn, "req-1", &[ALFA.to_string()], &[], &ops(&["ocr"])).unwrap();
        let recorded = repository::find_request(&conn, "req-1").unwrap().unwrap();
        assert_eq!(recorded.payload_hash, payload_hash(&[ALFA, "ocr"]));
        let with_item = prepare_batch(
            &conn,
            "req-2",
            &[ALFA.to_string()],
            &[item_id(ALFA, 1)],
            &ops(&["ocr"]),
        )
        .unwrap();
        assert!(
            with_item.created,
            "a different scope is a different request"
        );
    }

    /// The Procesamiento tab's command checks its request before opening the
    /// archive, with the sentences it always used; item scope is not its own.
    #[test]
    fn the_tab_command_validates_before_the_archive_with_its_own_words() {
        assert_eq!(
            validate_tab_prepare("req", &[], &ops(&["ocr"])).unwrap_err(),
            "invalid_selection: a request id and at least one collection are required"
        );
        assert_eq!(
            validate_tab_prepare(" ", &[ALFA.to_string()], &ops(&["ocr"])).unwrap_err(),
            "invalid_selection: a request id and at least one collection are required"
        );
        assert_eq!(
            validate_tab_prepare("req", &[ALFA.to_string()], &ops(&["shell"])).unwrap_err(),
            "invalid_selection: select OCR, embeddings, entities, triples, corrections or summaries"
        );
        assert!(validate_tab_prepare("req", &[ALFA.to_string()], &ops(&["ocr"])).is_ok());
    }

    #[test]
    fn prepare_refuses_a_reused_request_id_with_other_parameters() {
        let (_dir, conn) = archive();
        prepare_batch(&conn, "req-1", &[ALFA.to_string()], &[], &ops(&["ocr"])).unwrap();
        let error = prepare_batch(&conn, "req-1", &[BETA.to_string()], &[], &ops(&["ocr"]))
            .expect_err("same id, different scope");
        assert_eq!(
            error,
            "invalid_selection: request req-1 was already used with different parameters"
        );
        assert_eq!(batch_count(&conn), 1);
    }

    #[test]
    fn prepare_refuses_an_unknown_collection_without_creating_anything() {
        let (_dir, conn) = archive();
        let error = prepare_batch(
            &conn,
            "req-1",
            &[ALFA.to_string(), "col_missing".to_string()],
            &[],
            &ops(&["ocr"]),
        )
        .expect_err("a missing collection fails");
        assert_eq!(
            error,
            "invalid_selection: one or more collections do not exist"
        );
        assert_eq!(batch_count(&conn), 0, "the transaction rolled back");
        assert!(repository::find_request(&conn, "req-1").unwrap().is_none());
    }

    #[test]
    fn prepare_refuses_no_known_operation() {
        let (_dir, conn) = archive();
        let error = prepare_batch(&conn, "req-1", &[ALFA.to_string()], &[], &ops(&["shell"]))
            .expect_err("only the known operations exist");
        assert_eq!(
            error,
            "invalid_selection: select OCR, embeddings, entities, triples, corrections or summaries"
        );
        assert_eq!(batch_count(&conn), 0);
    }

    /// T9a (S9/D9): the tab and the prepare service accept `preprocess` and
    /// store it verbatim, so planning and the saved flow agree.
    #[test]
    fn the_tab_and_prepare_accept_preprocess() {
        validate_tab_prepare("req", &[ALFA.to_string()], &ops(&["preprocess"]))
            .expect("preprocess must be a tab operation");
        let (_dir, conn) = archive();
        let prepared = prepare_batch(
            &conn,
            "req-1",
            &[ALFA.to_string()],
            &[],
            &ops(&["preprocess"]),
        )
        .expect("prepare preprocess");
        let snapshot = batch_snapshot(&conn, &prepared.batch_id).expect("snapshot");
        assert_eq!(snapshot.operations, vec!["preprocess".to_string()]);
    }

    /// S2/S5 (batch contracts): the tab and the prepare service accept the two
    /// new operation ids and store them verbatim, so the planning step and the
    /// saved flow agree on the same strings.
    #[test]
    fn the_tab_and_prepare_accept_correction_and_summary() {
        for op in ["ocr_correction", "summary"] {
            validate_tab_prepare("req", &[ALFA.to_string()], &ops(&[op]))
                .unwrap_or_else(|error| panic!("{op} must be a tab operation: {error}"));
        }
        validate_tab_prepare(
            "req",
            &[ALFA.to_string()],
            &ops(&["ocr_correction", "summary"]),
        )
        .expect("both together");
        let (_dir, conn) = archive();
        let prepared = prepare_batch(
            &conn,
            "req-1",
            &[ALFA.to_string()],
            &[],
            &ops(&["ocr_correction", "summary"]),
        )
        .expect("prepare both operations");
        let snapshot = batch_snapshot(&conn, &prepared.batch_id).expect("snapshot");
        assert_eq!(snapshot.operations, vec!["ocr_correction", "summary"]);
    }

    #[test]
    fn start_runs_a_ready_draft_and_bumps_its_revision() {
        let (_dir, conn) = archive();
        let prepared =
            prepare_batch(&conn, "req-1", &[ALFA.to_string()], &[], &ops(&["ocr"])).unwrap();
        mark_ready(&conn, &prepared.batch_id);
        let before = batch_snapshot(&conn, &prepared.batch_id).unwrap().revision;
        let started = start_batch(&conn, &prepared.batch_id, Some(before)).expect("start");
        assert_eq!(started.desired_state, "run");
        assert_eq!(started.revision, before + 1);
    }

    #[test]
    fn start_is_fenced_by_revision_and_runs_once() {
        let (_dir, conn) = archive();
        let prepared =
            prepare_batch(&conn, "req-1", &[ALFA.to_string()], &[], &ops(&["ocr"])).unwrap();
        mark_ready(&conn, &prepared.batch_id);
        let revision = batch_snapshot(&conn, &prepared.batch_id).unwrap().revision;

        let stale = start_batch(&conn, &prepared.batch_id, Some(revision + 5))
            .expect_err("a stale revision fails");
        assert_eq!(
            stale,
            format!(
                "revision_conflict: batch {} is at revision {revision}, not {}",
                prepared.batch_id,
                revision + 5
            )
        );
        assert_eq!(
            batch_snapshot(&conn, &prepared.batch_id)
                .unwrap()
                .desired_state,
            "pause",
            "a refused start changes nothing"
        );

        start_batch(&conn, &prepared.batch_id, Some(revision)).expect("the first start runs");
        let again = start_batch(&conn, &prepared.batch_id, Some(revision))
            .expect_err("the same revision cannot start twice");
        assert!(again.starts_with("revision_conflict:"), "{again}");
    }

    #[test]
    fn start_refuses_a_draft_that_is_still_planning() {
        let (_dir, conn) = archive();
        let prepared =
            prepare_batch(&conn, "req-1", &[ALFA.to_string()], &[], &ops(&["ocr"])).unwrap();
        let error = start_batch(&conn, &prepared.batch_id, None).expect_err("not ready yet");
        assert_eq!(
            error,
            format!(
                "invalid_transition: batch {} is preparing, only a prepared draft can start",
                prepared.batch_id
            )
        );
    }

    #[test]
    fn start_refuses_an_unknown_batch() {
        let (_dir, conn) = archive();
        let error = start_batch(&conn, "batch-missing", None).expect_err("unknown");
        assert_eq!(error, "invalid_selection: unknown batch batch-missing");
    }

    #[test]
    fn control_pauses_and_cancels_one_batch_but_never_cancels_all() {
        let (_dir, conn) = archive();
        let prepared =
            prepare_batch(&conn, "req-1", &[ALFA.to_string()], &[], &ops(&["ocr"])).unwrap();
        let all = control_batches(
            &conn,
            &ControlRequest {
                batch_id: None,
                action: "cancel".to_string(),
                expected_revision: None,
            },
        )
        .expect_err("cancel-all is refused");
        assert_eq!(
            all,
            "invalid_selection: cancelling every batch at once is not allowed"
        );

        let cancelled = control_batches(
            &conn,
            &ControlRequest {
                batch_id: Some(prepared.batch_id.clone()),
                action: "cancel".to_string(),
                expected_revision: None,
            },
        )
        .expect("cancel one batch");
        assert_eq!(cancelled.affected, 1);
        assert_eq!(
            cancelled
                .snapshot
                .expect("one target, one snapshot")
                .desired_state,
            "cancel"
        );
    }

    #[test]
    fn retry_requires_a_request_id_and_a_target() {
        let (_dir, conn) = archive();
        assert_eq!(
            retry_batch(&conn, " ", "batch-1", None, true).expect_err("no id"),
            "invalid_selection: a request id is required"
        );
        assert_eq!(
            retry_batch(&conn, "req-r", "batch-1", None, false).expect_err("no target"),
            "invalid_selection: retry needs a task or failed_only"
        );
    }

    #[test]
    fn bulk_control_rejects_one_revision_for_divergent_targets() {
        let error = validate_control_scope(&ControlRequest {
            batch_id: None,
            action: "pause".to_string(),
            expected_revision: Some(7),
        })
        .expect_err("one revision cannot fence a bulk target set");
        assert_eq!(
            error,
            "invalid_selection: expected_revision requires a batch_id"
        );

        assert!(validate_control_scope(&ControlRequest {
            batch_id: None,
            action: "pause".to_string(),
            expected_revision: None,
        })
        .is_ok());
        assert!(validate_control_scope(&ControlRequest {
            batch_id: Some("batch-1".to_string()),
            action: "pause".to_string(),
            expected_revision: Some(7),
        })
        .is_ok());
    }
}
