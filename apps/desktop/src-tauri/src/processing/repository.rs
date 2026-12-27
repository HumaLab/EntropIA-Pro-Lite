//! Durable storage behind the batch-processing queue (plan-lote.md §5).
//!
//! Every queue mutation in later units commits through this module on a
//! connection opened with [`crate::db::open::open_archive_connection`], so a
//! task receipt and its canonical result share one transaction. This file owns
//! the small read primitives Unidad 1 needs — migration presence, effective
//! PRAGMAs, and queue counters — plus the interface the scheduler builds on:
//! `prepare_batch`, `admit_or_attach`, `claim_next`, `save_checkpoint`,
//! `commit_success`, `finish_attempt`, `control_batch`, `recover_session` and
//! `read_snapshot` (those arrive in Unidades 2–3).

use rusqlite::Connection;
use sha2::{Digest, Sha256};

use crate::bibliography::ocr_engine::LibraryOcrEngine;

/// Migration that creates the processing tables. The frontend
/// `runMigrations()` applies it; the backend never runs DDL itself — it only
/// verifies presence before admitting or recovering work.
pub const MIGRATION_NAME: &str = "0032_batch_processing";

/// Error code returned when the queue schema is not applied yet. The frontend
/// treats it as a recoverable state (schema still migrating), never as a
/// per-item failure.
pub const SCHEMA_NOT_READY: &str = "schema_not_ready";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pragmas {
    pub journal_mode: String,
    pub synchronous: i64,
    pub foreign_keys: i64,
    pub busy_timeout: i64,
}

/// Reads the effective PRAGMAs of `conn`. Verification reads them back instead
/// of trusting the open call: a connection that silently lost one of these
/// must never admit queue work.
pub fn read_pragmas(conn: &Connection) -> Result<Pragmas, String> {
    let journal_mode: String = conn
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .map_err(|e| format!("Failed to read journal_mode: {e}"))?;
    let synchronous: i64 = conn
        .query_row("PRAGMA synchronous", [], |row| row.get(0))
        .map_err(|e| format!("Failed to read synchronous: {e}"))?;
    let foreign_keys: i64 = conn
        .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
        .map_err(|e| format!("Failed to read foreign_keys: {e}"))?;
    let busy_timeout: i64 = conn
        .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
        .map_err(|e| format!("Failed to read busy_timeout: {e}"))?;
    Ok(Pragmas {
        journal_mode,
        synchronous,
        foreign_keys,
        busy_timeout,
    })
}

/// True when the durable queue is usable on this connection: WAL is active,
/// commits are FULL, foreign keys are enforced, and the migration row exists.
pub fn is_schema_ready(conn: &Connection) -> Result<bool, String> {
    let pragmas = read_pragmas(conn)?;
    if !pragmas.journal_mode.eq_ignore_ascii_case("wal") {
        return Ok(false);
    }
    if pragmas.synchronous != 2 || pragmas.foreign_keys != 1 {
        return Ok(false);
    }
    if !is_migration_applied(conn, MIGRATION_NAME)? {
        return Ok(false);
    }
    // Claims no longer settle blocked dependents themselves; the 0038 trigger
    // does. Running the queue before it exists would strand them.
    let settle_trigger: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'trigger' AND name = 'processing_tasks_settle_dependents'",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to inspect sqlite_master: {e}"))?;
    Ok(settle_trigger == 1)
}

/// True when `_migrations` records `name`. A missing tracking table means no
/// migration has ever run here, which is also "not applied" — not an error.
pub fn is_migration_applied(conn: &Connection, name: &str) -> Result<bool, String> {
    use rusqlite::OptionalExtension as _;
    let table: Option<String> = conn
        .query_row(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name = '_migrations'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("Failed to inspect sqlite_master: {e}"))?;
    if table.is_none() {
        return Ok(false);
    }
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM _migrations WHERE name = ?1",
            [name],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to read _migrations: {e}"))?;
    Ok(count > 0)
}

/// Queue counters for the initialize response and the recovery banner.
/// Every count is a plain aggregate over the durable tables — no events, no
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QueueSummary {
    pub pending_batches: i64,
    pub active_tasks: i64,
    pub interrupted_tasks: i64,
    pub failed_tasks: i64,
    pub succeeded_tasks: i64,
}

fn count(conn: &Connection, sql: &str) -> Result<i64, String> {
    conn.query_row(sql, [], |row| row.get(0))
        .map_err(|e| format!("Failed to count queue rows: {e}"))
}

/// Reads the queue summary. Callers must check [`is_schema_ready`] first: on a
/// database without the migration these tables do not exist.
pub fn read_summary(conn: &Connection) -> Result<QueueSummary, String> {
    Ok(QueueSummary {
        pending_batches: count(
            conn,
            "SELECT COUNT(*) FROM processing_batches WHERE state IN ('preparing', 'ready', 'running', 'pausing', 'paused', 'interrupted')",
        )?,
        active_tasks: count(
            conn,
            "SELECT COUNT(*) FROM processing_tasks WHERE state IN ('pending', 'blocked', 'running', 'retry_wait')",
        )?,
        interrupted_tasks: count(
            conn,
            "SELECT COUNT(*) FROM processing_tasks WHERE state = 'interrupted'",
        )?,
        failed_tasks: count(
            conn,
            "SELECT COUNT(*) FROM processing_tasks WHERE state = 'failed'",
        )?,
        succeeded_tasks: count(
            conn,
            "SELECT COUNT(*) FROM processing_tasks WHERE state = 'succeeded'",
        )?,
    })
}
/// Task states that still own the work unit. Anything else is history: a new
/// admission after a terminal state transitions that same row (new
/// retry_cycle), never inserts a second live writer — the partial unique
/// index enforces it.
pub const TERMINAL_TASK_STATES: &[&str] = &["succeeded", "failed", "skipped", "cancelled"];

/// Operations a batch asked for, parsed from `processing_batches.operations`
/// (JSON array of `"ocr"` / `"embeddings"` / `"ner"` / `"triples"` /
/// `"ocr_correction"` / `"summary"` / `"preprocess"` / `"schema:<id>"`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BatchOperations {
    pub ocr: bool,
    /// OCR also admits pages whose only extraction is native PDF text.
    pub ocr_include_native: bool,
    /// With OCRH in local mode, run local OCRH instead of OCRL.
    pub ocr_local_high: bool,
    /// Read with OCRL, whatever the OCRH mode is.
    pub ocr_local_light: bool,
    pub embeddings: bool,
    pub ner: bool,
    pub triples: bool,
    /// LLM OCR correction per page (S3–S6).
    pub ocr_correction: bool,
    /// One summary per page (S2, S5).
    pub summary: bool,
    /// Image preprocessing before OCR (T9a, S9/D9): orientation + deskew.
    pub preprocess: bool,
    /// Extraction with a user-defined schema (T-51): the schema id.
    pub schema: Option<String>,
}
pub fn batch_operations(conn: &Connection, batch_id: &str) -> Result<BatchOperations, String> {
    let raw: String = conn
        .query_row(
            "SELECT operations FROM processing_batches WHERE id = ?1",
            [batch_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to read batch {batch_id}: {e}"))?;
    let mut ops = BatchOperations::default();
    if let Ok(list) = serde_json::from_str::<Vec<String>>(&raw) {
        for entry in list {
            match entry.as_str() {
                "ocr" => ops.ocr = true,
                super::commands::OCR_INCLUDE_NATIVE => ops.ocr_include_native = true,
                super::commands::OCR_LOCAL_HIGH => ops.ocr_local_high = true,
                super::commands::OCR_LOCAL_LIGHT => ops.ocr_local_light = true,
                "embeddings" => ops.embeddings = true,
                "ner" => ops.ner = true,
                "triples" => ops.triples = true,
                "ocr_correction" => ops.ocr_correction = true,
                "summary" => ops.summary = true,
                "preprocess" => ops.preprocess = true,
                other => {
                    if let Some(id) = other.strip_prefix("schema:") {
                        ops.schema = Some(id.to_string());
                    }
                }
            }
        }
    }
    Ok(ops)
}

/// Snapshots the batch scope: one member row per asset currently in the given
/// collections. See [`prepare_scope_membership`].
#[allow(dead_code)]
pub fn prepare_membership(
    conn: &Connection,
    batch_id: &str,
    collection_ids: &[String],
) -> Result<usize, String> {
    prepare_scope_membership(conn, batch_id, collection_ids, &[])
}

/// Snapshots the batch scope: one member row per asset currently in the given
/// collections or items, each asset once even when its item is named and its
/// collection too. A single `INSERT ... SELECT` statement, so concurrent
/// imports cannot leak half a scope into the batch — assets added afterwards
/// belong to a later batch. Returns the number of members added.
pub fn prepare_scope_membership(
    conn: &Connection,
    batch_id: &str,
    collection_ids: &[String],
    item_ids: &[String],
) -> Result<usize, String> {
    if collection_ids.is_empty() && item_ids.is_empty() {
        return Ok(0);
    }
    let collections = serde_json::to_string(collection_ids)
        .map_err(|e| format!("Failed to encode batch scope: {e}"))?;
    let items = serde_json::to_string(item_ids)
        .map_err(|e| format!("Failed to encode batch scope: {e}"))?;
    let added = conn
        .execute(
            "INSERT OR IGNORE INTO processing_batch_members
               (batch_id, ordinal, asset_id_snapshot, item_id_snapshot, collection_id_snapshot, title_snapshot)
             SELECT ?1, ROW_NUMBER() OVER (ORDER BY a.created_at, a.id) - 1,
                    a.id, a.item_id, i.collection_id, i.title
             FROM assets a JOIN items i ON i.id = a.item_id
             WHERE i.collection_id IN (SELECT value FROM json_each(?2))
                OR i.id IN (SELECT value FROM json_each(?3))",
            rusqlite::params![batch_id, collections, items],
        )
        .map_err(|e| format!("Failed to snapshot scope of batch {batch_id}: {e}"))?;
    Ok(added as usize)
}

/// Outcome of admitting one work unit for one batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmitOutcome {
    pub task_id: String,
    /// False when another batch (or an earlier page) already owned the unit
    /// and this batch only attached to it.
    pub created: bool,
}

/// Result of one manual bibliography-library demand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BibliographyDemandOutcome {
    pub batch_id: String,
    pub task_id: String,
    /// True only when this demand minted the physical scheduler task.
    pub created: bool,
    /// True when explicit demand made interrupted, blocked, or failed work
    /// runnable again.
    pub requeued: bool,
}

/// Stable contract hash pinned on every E2b-1 bibliography library sync task.
///
/// E2b-2 (claim/execute) and E2b-3 (gates/reconciliation) will formalize the
/// executor contract (input shape, versioning, invalidation); until then this
/// constant lets those slices detect pre-contract rows by plain equality and
/// lets E2b-1 admission stay conservative without inventing per-row terms.
pub const BIBLIOGRAPHY_SYNC_CONTRACT: &str = "bibliography_sync/v1";
/// Pinned contract of every native extraction task: the extractor identity
/// (whole-document pdf-extract text, E4a-WU2). Versioned so a future
/// extractor change re-evaluates queued work instead of mixing outputs.
pub const BIBLIOGRAPHY_EXTRACT_CONTRACT: &str = "bibliography-extract-v1";
/// Pinned contract of every EXPLICIT reprocess task (B4, plan-texto-nativo-
/// parte-b 2.3 "Modo durable sin migración"): the same `bibliography_extract`
/// task with another contract, `prefix + <plan hash>`. The durable mode lives
/// in the task row and survives restarts, retries and `processing_retry`;
/// reprocess checkpoints never mix with automatic ones because the checkpoint
/// key includes the contract.
pub const BIBLIOGRAPHY_EXTRACT_REPROCESS_CONTRACT_PREFIX: &str =
    "bibliography-extract-reprocess-v1|";

/// How one extraction task may spend provider budget (2.3 "Modo durable").
/// Decided ONLY by the task's `contract_hash`, through
/// [`parse_extract_contract`], at the three contract sites (claim, commit
/// gate, executor).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtractMode {
    /// The ordinary sync-demanded extraction.
    Automatic,
    /// The owner-approved repair: exactly the pages of the plan whose hash
    /// the contract pins. Nothing outside that plan may be charged.
    Reprocess { plan_hash: String },
}

/// The contract string a reprocess task pins: the prefix plus the approved
/// plan hash (2.3). Built here so the builder and the parser cannot drift.
pub fn reprocess_contract_hash(plan_hash: &str) -> String {
    format!("{BIBLIOGRAPHY_EXTRACT_REPROCESS_CONTRACT_PREFIX}{plan_hash}")
}

/// The ONE contract parser of `bibliography_extract` (2.3 "Las tres
/// comparaciones de contrato"): `Automatic` for the plain extractor
/// contract, `Reprocess` for the reprocess prefix followed by exactly 64
/// lowercase hex characters, and `None` for anything else — which every
/// gate treats exactly as it treated a foreign contract before (claim parks
/// `configuration_changed`, commit refuses, executor blocks).
pub fn parse_extract_contract(contract_hash: &str) -> Option<ExtractMode> {
    if contract_hash == BIBLIOGRAPHY_EXTRACT_CONTRACT {
        return Some(ExtractMode::Automatic);
    }
    let plan_hash = contract_hash.strip_prefix(BIBLIOGRAPHY_EXTRACT_REPROCESS_CONTRACT_PREFIX)?;
    // The approved hash is the canonical SHA-256 hex: exactly 64 lowercase
    // hex characters. Any other shape parses as nothing — a hand-edited or
    // truncated contract may never authorize a paid run.
    if plan_hash.len() == 64
        && plan_hash
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Some(ExtractMode::Reprocess {
            plan_hash: plan_hash.to_string(),
        });
    }
    None
}

/// Explicit subject identity for one work unit (E2a-3 wrapper/core, E2b-1 bibliography arm).
///
/// Corpus (`corpus`/`asset`) is the pre-E2b path. E2b-1 opens one bibliography
/// arm: `bibliography`/`library` keyed by the internal `zotero_libraries.id`
/// row id (never the external Zotero id), admitted only as `bibliography_sync`
/// after the library row is proven to exist. The subject-explicit
/// core ([`admit_subject_or_attach`]) rejects anything else honestly with
/// `unsupported_subject` — never a silent corpus fallback. The legacy
/// [`admit_or_attach`] wrapper stays corpus-only by construction and
/// delegates to the core with `corpus`/`asset`/`<asset id>` literals, so
/// external callers (lib/nlp/ocr/transcription) need no change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskSubject {
    pub domain: String,
    pub subject_kind: String,
    pub subject_id: String,
}

impl TaskSubject {
    pub fn corpus_asset(asset_id: &str) -> Self {
        Self {
            domain: "corpus".to_string(),
            subject_kind: "asset".to_string(),
            subject_id: asset_id.to_string(),
        }
    }

    fn check_admittable(&self) -> Result<(), String> {
        if self.domain != "corpus" || self.subject_kind != "asset" || self.subject_id.is_empty() {
            return Err(format!(
                "unsupported_subject: domain='{}' subject_kind='{}' is not admittable in E2a (corpus/asset only)",
                self.domain, self.subject_kind
            ));
        }
        Ok(())
    }
}

pub(crate) fn live_task(
    conn: &Connection,
    domain: &str,
    subject_kind: &str,
    subject_id: &str,
    kind: &str,
) -> Result<Option<String>, String> {
    use rusqlite::OptionalExtension as _;
    // Single source of truth with TERMINAL_TASK_STATES: the literals below
    // must stay in sync with the composite partial unique
    // (idx_processing_tasks_subject_active_unique, E2a-2 cutover), so they
    // are built from the constant instead of repeated by hand.
    let excluded = TERMINAL_TASK_STATES
        .iter()
        .map(|state| format!("'{state}'"))
        .collect::<Vec<_>>()
        .join(", ");
    conn.query_row(
        &format!(
            "SELECT id FROM processing_tasks WHERE domain = ?1 AND subject_kind = ?2 AND subject_id = ?3 AND kind = ?4 AND state NOT IN ({excluded})"
        ),
        rusqlite::params![domain, subject_kind, subject_id, kind],
        |row| row.get(0),
    )
    .optional()
    .map_err(|e| {
        format!("Failed to look up live {kind} task for {domain}/{subject_kind}/{subject_id}: {e}")
    })
}

fn link_batch_task(
    conn: &Connection,
    batch_id: &str,
    task_id: &str,
    kind: &str,
    asset_id: &str,
    dependency_task_id: Option<&str>,
) -> Result<(), String> {
    link_batch_task_subject(
        conn,
        batch_id,
        task_id,
        kind,
        asset_id,
        "corpus",
        "asset",
        asset_id,
        dependency_task_id,
    )
}

/// Subject-explicit link (E2b-1): the corpus wrapper above delegates with
/// `corpus`/`asset` literals; bibliography admission passes its own subject
/// with the library row id as the opaque `asset_id_snapshot` compat value.
/// Also the link helper of the B4 reprocess confirm, which owns its own
/// admission but shares the link shape.
#[allow(clippy::too_many_arguments)]
pub(crate) fn link_batch_task_subject(
    conn: &Connection,
    batch_id: &str,
    task_id: &str,
    kind: &str,
    asset_snapshot: &str,
    domain: &str,
    subject_kind: &str,
    subject_id: &str,
    dependency_task_id: Option<&str>,
) -> Result<(), String> {
    conn.execute(
        "INSERT OR IGNORE INTO processing_batch_tasks
           (batch_id, task_id, kind, asset_id_snapshot, domain, subject_kind, subject_id, request_state, dependency_task_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'active', ?8)",
        rusqlite::params![
            batch_id,
            task_id,
            kind,
            asset_snapshot,
            domain,
            subject_kind,
            subject_id,
            dependency_task_id
        ],
    )
    .map_err(|e| format!("Failed to link task {task_id} to batch {batch_id}: {e}"))?;
    Ok(())
}

const OCR_CONTRACT_BUSY: &str = "ocr_contract_busy: Ya hay un trabajo OCR incompatible en curso. Volvé a intentar cuando termine.";

/// The live-row probe and the INSERT race loser must enforce the same rule
/// before linking or requeueing. Legacy contracts still share one flight.
fn check_ocr_attachment(
    conn: &Connection,
    kind: &str,
    task_id: &str,
    contract_hash: &str,
) -> Result<(), String> {
    if kind != "ocr" {
        return Ok(());
    }
    let tiny = super::ocr::OCR_TINY_CONTRACT;
    let existing_is_tiny: bool = conn
        .query_row(
            "SELECT contract_hash = ?2 FROM processing_tasks WHERE id = ?1",
            rusqlite::params![task_id, tiny],
            |row| row.get(0),
        )
        .map_err(|error| format!("Failed to read OCR contract for {task_id}: {error}"))?;
    if existing_is_tiny != (contract_hash == tiny) {
        return Err(OCR_CONTRACT_BUSY.to_string());
    }
    Ok(())
}

/// Admits one work unit for one batch, or attaches the batch to the live unit
/// another batch already owns. Two batches over the same asset share one
/// physical task and never start two workers on it; per-batch pause/cancel
/// only flips the link's `request_state` (Unidad 3).
#[allow(dead_code)]
// One argument per column, which is what a persistence function for this row
// looks like. Bundling them into a struct would move the same fields somewhere
// else and add a type with exactly one caller, so the lint is acknowledged and
// declined rather than worked around.
#[allow(clippy::too_many_arguments)]
/// Subject-explicit admission core (E2a-3 wrapper/core, E2b-1 bibliography arm).
///
/// Corpus (`corpus`/`asset` with `ocr`/`embedding`) follows the pre-E2b-1 logic
/// verbatim, keyed by the subject id. Bibliography (`bibliography`/`library`
/// with `bibliography_sync`) delegates to the library arm below, which admits
/// only after proving the `zotero_libraries` row exists. Anything else fails
/// honestly with `unsupported_subject` — never a silent corpus fallback.
pub fn admit_subject_or_attach(
    conn: &Connection,
    batch_id: &str,
    kind: &str,
    subject: &TaskSubject,
    input_revision: i64,
    input_fingerprint: &str,
    contract_hash: &str,
    dependency_task_id: Option<&str>,
) -> Result<Option<AdmitOutcome>, String> {
    // `Ok(None)` means the demand was SKIPPED without admitting or
    // attaching: a live owner-approved reprocess task owns a bibliography
    // attachment and nothing may join it (JD8-A-003). Every other arm
    // always answers `Some`.
    if subject.domain == "bibliography" {
        if subject.subject_kind == "attachment" {
            return admit_bibliography_attachment_extract_or_attach(
                conn,
                batch_id,
                kind,
                subject,
                dependency_task_id,
            );
        }
        if subject.subject_kind == "item" {
            return Ok(Some(admit_bibliography_item_profile_or_attach(
                conn,
                batch_id,
                kind,
                subject,
                dependency_task_id,
            )?));
        }
        return Ok(Some(admit_bibliography_library_or_attach(
            conn,
            batch_id,
            kind,
            subject,
            dependency_task_id,
        )?));
    }
    subject.check_admittable()?;
    if !matches!(
        kind,
        "ocr"
            | "embedding"
            | "ner"
            | "triples"
            | "schema_extract"
            | "ocr_correction"
            | "summary"
            | "preprocess"
    ) {
        return Err(format!(
            "unsupported_subject: domain='{}' subject_kind='{}' kind='{kind}' is not admittable (corpus admits ocr/embedding/ner/triples/schema_extract/ocr_correction/summary/preprocess only)",
            subject.domain, subject.subject_kind
        ));
    }
    let asset_id = subject.subject_id.as_str();
    if contract_hash == super::ocr::OCR_TINY_CONTRACT {
        if kind != "ocr" {
            return Err("invalid_selection: PP-OCRv6 Tiny only does OCR".to_string());
        }
        // A running sibling may already have selected the whole container
        // for a GLM window. Every Tiny admission holds a write reservation:
        // siblings claimed after this commit will see it and skip the window.
        let sibling_running: bool = conn
            .query_row(
                "SELECT EXISTS (
                SELECT 1 FROM assets selected
                JOIN assets sibling ON sibling.parent_asset_id = selected.parent_asset_id
                JOIN processing_tasks t ON t.asset_id_snapshot = sibling.id
                WHERE selected.id = ?1 AND sibling.id != selected.id
                  AND t.kind = 'ocr' AND t.state = 'running' AND t.contract_hash != ?2
             )",
                rusqlite::params![asset_id, super::ocr::OCR_TINY_CONTRACT],
                |row| row.get(0),
            )
            .map_err(|error| format!("Failed to check for a live GLM window: {error}"))?;
        if sibling_running {
            return Err(OCR_CONTRACT_BUSY.to_string());
        }
    }
    if kind == "embedding" {
        let origin: String = conn
            .query_row(
                "SELECT origin FROM processing_batches WHERE id = ?1",
                [batch_id],
                |row| row.get(0),
            )
            .map_err(|error| format!("invalid_selection: unknown batch {batch_id}: {error}"))?;
        if origin != "repair" {
            conn.execute(
                "UPDATE processing_asset_revisions SET auto_suppressed_revision = NULL
                 WHERE asset_id = ?1 AND auto_suppressed_revision = ?2",
                rusqlite::params![asset_id, input_revision],
            )
            .map_err(|error| {
                format!("Failed to clear repair suppression for {asset_id}: {error}")
            })?;
        }
    }
    if let Some(task_id) = live_task(conn, "corpus", "asset", asset_id, kind)? {
        check_ocr_attachment(conn, kind, &task_id, contract_hash)?;
        link_batch_task(conn, batch_id, &task_id, kind, asset_id, dependency_task_id)?;
        requeue_interrupted_system_tasks(conn, Some(&task_id))?;
        requeue_interrupted_system_tasks(conn, Some(&task_id))?;
        return Ok(Some(AdmitOutcome {
            task_id,
            created: false,
        }));
    }
    // Terminal attempts remain immutable history; a new demand gets a new identity.
    let task_id = uuid::Uuid::new_v4().to_string();
    let state = if dependency_task_id.is_some() {
        "blocked"
    } else {
        "pending"
    };
    let inserted = conn
        .execute(
            "INSERT OR IGNORE INTO processing_tasks
               (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, input_revision, input_fingerprint, contract_hash, state, created_at, updated_at)
             VALUES (?1, ?2, ?3, 'corpus', 'asset', ?3, ?4, ?5, ?6, ?7, strftime('%s', 'now') * 1000, strftime('%s', 'now') * 1000)",
            rusqlite::params![
                task_id,
                kind,
                asset_id,
                input_revision,
                input_fingerprint,
                contract_hash,
                state
            ],
        )
        .map_err(|e| format!("Failed to admit {kind} task for {asset_id}: {e}"))?;
    if inserted == 0 {
        // Lost a race with a concurrent admitter (or a terminal row for the
        // same unit exists): fall back to the live row when there is one.
        // Single-flight now rests on the composite partial unique
        // (E2a-2 cutover), so only the same subject identity collides here —
        // a foreign-domain row sharing the snapshot string never does.
        if let Some(existing) = live_task(conn, "corpus", "asset", asset_id, kind)? {
            check_ocr_attachment(conn, kind, &existing, contract_hash)?;
            link_batch_task(
                conn,
                batch_id,
                &existing,
                kind,
                asset_id,
                dependency_task_id,
            )?;
            requeue_interrupted_system_tasks(conn, Some(&existing))?;
            return Ok(Some(AdmitOutcome {
                task_id: existing,
                created: false,
            }));
        }
        return Err(format!(
            "A terminal {kind} task already exists for {asset_id}; requeue it through an explicit retry"
        ));
    }
    link_batch_task(conn, batch_id, &task_id, kind, asset_id, dependency_task_id)?;
    Ok(Some(AdmitOutcome {
        task_id,
        created: true,
    }))
}

/// Bibliography library admission arm (E2b-1).
///
/// Accepts ONLY `bibliography`/`library`/`<zotero_libraries.id>` with
/// `kind == bibliography_sync`, and ONLY after the library row is proven to
/// exist via `bibliography::repository::library_row_exists` — a missing row
/// fails honestly with `unknown_library`, never a silent corpus fallback and
/// never an admitted orphan. The internal library row id doubles as the
/// `asset_id_snapshot` compat value: it is opaque to bibliography (never
/// interpreted as an asset) and exists only so the pre-E2b-1 corpus code
/// paths that read the snapshot column keep working byte-identically.
///
/// Pins are conservative and caller-independent: `input_revision` is the
/// library's `last_modified_version` (0 when NULL), the fingerprint is
/// `library|<id>|<version>`, and the contract is [`BIBLIOGRAPHY_SYNC_CONTRACT`]
/// (stable for E2b-2/3 to formalize). Caller-supplied revision/fingerprint/
/// contract arguments are intentionally NOT plumbed here — the core takes none
/// — so a stale caller can never pin a bibliography task to foreign terms.
/// Admitted tasks sit `pending` (or `blocked` with a dependency); E2b-2
/// makes them claimable through their own kind (`bibliography_sync`) while
/// corpus-only registries still never see them.
fn admit_bibliography_library_or_attach(
    conn: &Connection,
    batch_id: &str,
    kind: &str,
    subject: &TaskSubject,
    dependency_task_id: Option<&str>,
) -> Result<AdmitOutcome, String> {
    if subject.subject_kind != "library" || subject.subject_id.is_empty() {
        return Err(format!(
            "unsupported_subject: domain='{}' subject_kind='{}' is not admittable in E2b-1 (bibliography/library only)",
            subject.domain, subject.subject_kind
        ));
    }
    if kind != "bibliography_sync" {
        return Err(format!(
            "unsupported_subject: domain='bibliography' subject_kind='library' kind='{kind}' is not admittable in E2b-1 (bibliography_sync only)"
        ));
    }
    let library_id = subject.subject_id.as_str();
    let exists = crate::bibliography::repository::library_row_exists(conn, library_id)
        .map_err(|error| format!("Failed to check bibliography library: {error}"))?;
    if !exists {
        return Err(format!(
            "unknown_library: no zotero_libraries row for '{library_id}'"
        ));
    }
    let pin = crate::bibliography::repository::library_sync_pin(conn, library_id)
        .map_err(|error| format!("Failed to read bibliography library pin: {error}"))?;
    // Existence was just proven, so `None` here is only a lost race with a
    // concurrent deleter: stay honest instead of pinning a phantom row.
    let Some(version_nullable) = pin else {
        return Err(format!(
            "unknown_library: no zotero_libraries row for '{library_id}'"
        ));
    };
    let version = version_nullable.unwrap_or(0);
    let fingerprint = format!("library|{library_id}|{version}");
    if let Some(task_id) = live_task(conn, "bibliography", "library", library_id, kind)? {
        link_batch_task_subject(
            conn,
            batch_id,
            &task_id,
            kind,
            library_id,
            "bibliography",
            "library",
            library_id,
            dependency_task_id,
        )?;
        requeue_interrupted_system_tasks(conn, Some(&task_id))?;
        return Ok(AdmitOutcome {
            task_id,
            created: false,
        });
    }
    let task_id = uuid::Uuid::new_v4().to_string();
    let state = if dependency_task_id.is_some() {
        "blocked"
    } else {
        "pending"
    };
    let inserted = conn
        .execute(
            "INSERT OR IGNORE INTO processing_tasks
               (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, input_revision, input_fingerprint, contract_hash, state, created_at, updated_at)
             VALUES (?1, ?2, ?3, 'bibliography', 'library', ?3, ?4, ?5, ?6, ?7, strftime('%s', 'now') * 1000, strftime('%s', 'now') * 1000)",
            rusqlite::params![
                task_id,
                kind,
                library_id,
                version,
                fingerprint,
                BIBLIOGRAPHY_SYNC_CONTRACT,
                state
            ],
        )
        .map_err(|e| format!("Failed to admit {kind} task for library {library_id}: {e}"))?;
    if inserted == 0 {
        if let Some(existing) = live_task(conn, "bibliography", "library", library_id, kind)? {
            link_batch_task_subject(
                conn,
                batch_id,
                &existing,
                kind,
                library_id,
                "bibliography",
                "library",
                library_id,
                dependency_task_id,
            )?;
            requeue_interrupted_system_tasks(conn, Some(&existing))?;
            return Ok(AdmitOutcome {
                task_id: existing,
                created: false,
            });
        }
        return Err(format!(
            "A terminal {kind} task already exists for library {library_id}; requeue it through an explicit retry"
        ));
    }
    link_batch_task_subject(
        conn,
        batch_id,
        &task_id,
        kind,
        library_id,
        "bibliography",
        "library",
        library_id,
        dependency_task_id,
    )?;
    Ok(AdmitOutcome {
        task_id,
        created: true,
    })
}

/// E4a-WU2: per-attachment native extraction demand. Single-flight on
/// (bibliography, attachment, <attachment row id>, bibliography_extract).
/// The input pin names the source file identity (mtime/size) at admission
/// time, and the contract is the extractor identity — a replaced file or a
/// new extractor makes in-flight work re-evaluate instead of publishing a
/// stale text.
/// Admission-ordered id for derived bibliography tasks (profiles and
/// extractions, P3).
///
/// The claim scan serves one priority level in `id` order, so the derived
/// backlog of a library sync drains in admission order exactly when ids
/// ascend with admission: the demand walks works newest-first and those
/// tasks must run newest-first too ("recent works first"). Random uuid v4
/// ids would leave the claim order random. Corpus task ids stay untouched.
/// The ms+sequence prefix ascends within a process (the sequence breaks
/// same-millisecond ties); the uuid suffix keeps two instances from ever
/// colliding on the primary key.
static DERIVED_TASK_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(crate) fn derived_task_id(now_ms: i64) -> String {
    let seq = DERIVED_TASK_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 1_000_000;
    format!("z{now_ms:013}{seq:06}-{}", uuid::Uuid::new_v4())
}

/// Bibliography attachment admission arm (E4a-WU2).
///
/// Returns `Ok(None)` when the demand must be SKIPPED: a live task with a
/// reprocess contract owns the attachment (JD8-A-003). Its plan is the only
/// authorized spend, so no batch may attach to it — a system-batch link
/// would keep it wanted behind a paused or cancelled user batch and paid
/// OCR would continue behind the owner's back.
fn admit_bibliography_attachment_extract_or_attach(
    conn: &Connection,
    batch_id: &str,
    kind: &str,
    subject: &TaskSubject,
    dependency_task_id: Option<&str>,
) -> Result<Option<AdmitOutcome>, String> {
    if kind != "bibliography_extract" {
        return Err(format!(
            "unsupported_subject: domain='bibliography' subject_kind='attachment' kind='{kind}' is not admittable (bibliography_extract only)"
        ));
    }
    if subject.subject_id.is_empty() {
        return Err(
            "unsupported_subject: a bibliography attachment subject needs a non-empty attachment row id"
                .to_string(),
        );
    }
    let attachment_id = subject.subject_id.as_str();
    let attachment = crate::bibliography::attachment::attachment_ref_for(conn, attachment_id)
        .map_err(|error| format!("Failed to check bibliography attachment: {error}"))?
        .ok_or_else(|| {
            format!("unknown_attachment: no zotero_attachments row for '{attachment_id}'")
        })?;
    let fingerprint = attachment_extraction_fingerprint(&attachment);
    if let Some(task_id) = live_task(conn, "bibliography", "attachment", attachment_id, kind)? {
        if live_task_runs_reprocess(conn, &task_id)? {
            return Ok(None);
        }
        link_batch_task_subject(
            conn,
            batch_id,
            &task_id,
            kind,
            attachment_id,
            "bibliography",
            "attachment",
            attachment_id,
            dependency_task_id,
        )?;
        requeue_interrupted_system_tasks(conn, Some(&task_id))?;
        return Ok(Some(AdmitOutcome {
            task_id,
            created: false,
        }));
    }
    let task_id = derived_task_id(now_ms());
    let state = if dependency_task_id.is_some() {
        "blocked"
    } else {
        "pending"
    };
    let inserted = conn
        .execute(
            "INSERT OR IGNORE INTO processing_tasks
               (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, input_revision, input_fingerprint, contract_hash, state, created_at, updated_at)
             VALUES (?1, ?2, ?3, 'bibliography', 'attachment', ?3, 0, ?4, ?5, ?6, strftime('%s', 'now') * 1000, strftime('%s', 'now') * 1000)",
            rusqlite::params![
                task_id,
                kind,
                attachment_id,
                fingerprint,
                BIBLIOGRAPHY_EXTRACT_CONTRACT,
                state
            ],
        )
        .map_err(|e| format!("Failed to admit {kind} task for attachment {attachment_id}: {e}"))?;
    if inserted == 0 {
        if let Some(existing) = live_task(conn, "bibliography", "attachment", attachment_id, kind)?
        {
            if live_task_runs_reprocess(conn, &existing)? {
                return Ok(None);
            }
            link_batch_task_subject(
                conn,
                batch_id,
                &existing,
                kind,
                attachment_id,
                "bibliography",
                "attachment",
                attachment_id,
                dependency_task_id,
            )?;
            requeue_interrupted_system_tasks(conn, Some(&existing))?;
            return Ok(Some(AdmitOutcome {
                task_id: existing,
                created: false,
            }));
        }
        return Err(format!(
            "A terminal {kind} task already exists for attachment {attachment_id}; requeue it through an explicit retry"
        ));
    }
    link_batch_task_subject(
        conn,
        batch_id,
        &task_id,
        kind,
        attachment_id,
        "bibliography",
        "attachment",
        attachment_id,
        dependency_task_id,
    )?;
    Ok(Some(AdmitOutcome {
        task_id,
        created: true,
    }))
}

/// True when the live task is an owner-approved reprocess (its contract
/// parses as [`ExtractMode::Reprocess`]): no automatic demand may attach to
/// it (JD8-A-003), because only its plan authorizes its spend.
fn live_task_runs_reprocess(conn: &Connection, task_id: &str) -> Result<bool, String> {
    let contract_hash: String = conn
        .query_row(
            "SELECT contract_hash FROM processing_tasks WHERE id = ?1",
            [task_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to read contract of live task {task_id}: {e}"))?;
    Ok(parse_extract_contract(&contract_hash)
        .is_some_and(|mode| matches!(mode, ExtractMode::Reprocess { .. })))
}

/// Source file identity pinned on extraction tasks: the catalog's mtime
/// and native version. The commit gate re-reads both, so a replaced file
/// surfaces as `source_changed` instead of a stale text. Reprocess tasks
/// pin [`attachment_extraction_reprocess_fingerprint`] instead (JD8-A-001).
pub(crate) fn attachment_extraction_fingerprint(
    attachment: &crate::bibliography::attachment::AttachmentRef,
) -> String {
    format!(
        "attachment|{}|mtime:{}|version:{}",
        attachment.attachment_id,
        attachment
            .mtime
            .map(|mtime| mtime.to_string())
            .unwrap_or_default(),
        attachment
            .native_version
            .map(|version| version.to_string())
            .unwrap_or_default()
    )
}

/// Source identity pinned on REPROCESS-contract extraction tasks (JD8-A-001):
/// the file identity prefix plus a fixed reprocess marker, WITHOUT the
/// catalog version. A metadata-only edit bumps `native_version` without
/// touching the file; re-pinning the claim on it orphaned the paid page
/// checkpoints and re-sent them mid-reprocess. The content binding for a
/// reprocess is the plan hash in its contract (which covers `sourceSha256`),
/// not the catalog version. The automatic format above stays unchanged.
pub(crate) fn attachment_extraction_reprocess_fingerprint(
    attachment: &crate::bibliography::attachment::AttachmentRef,
) -> String {
    format!(
        "{}reprocess",
        attachment_extraction_identity_prefix(&attachment.attachment_id, attachment.mtime)
    )
}

/// The fingerprint one extraction task pins, decided per its contract
/// (JD8-A-001): the full catalog identity for an automatic task (unchanged),
/// the version-less reprocess identity for a reprocess task. ONE rule behind
/// the claim re-pin and the commit gate.
pub(crate) fn extraction_fingerprint_for_mode(
    mode: &ExtractMode,
    attachment: &crate::bibliography::attachment::AttachmentRef,
) -> String {
    match mode {
        ExtractMode::Automatic => attachment_extraction_fingerprint(attachment),
        ExtractMode::Reprocess { .. } => attachment_extraction_reprocess_fingerprint(attachment),
    }
}

/// The file identity every extraction attempt on the same file shares: the
/// `attachment_extraction_fingerprint` prefix without the catalog version —
/// a metadata edit must never look like a different file (JD7-A-002). One
/// format for admission and for the reprocess candidate scan.
pub(crate) fn attachment_extraction_identity_prefix(
    attachment_id: &str,
    mtime: Option<i64>,
) -> String {
    format!(
        "attachment|{}|mtime:{}|",
        attachment_id,
        mtime.map(|mtime| mtime.to_string()).unwrap_or_default()
    )
}

/// Terminal failure codes that count as one spent OCR attempt on a file.
/// They are exactly the OCR-provider verdicts
/// [`crate::bibliography::selective_ocr::map_page_ocr_error`] produces
/// (transient exhaustion, rate limit, provider failure, configuration) plus
/// `source_changed` — the commit-gate verdict a metadata edit during the
/// first extraction records — plus `publish_failed`: the OCR pages were
/// already paid for when the publish failed, so the next sync must not
/// re-pay them. Read and storage failures (`extraction_io`,
/// `storage_unavailable`, ...) are absent on purpose: they never reached a
/// provider and must still be re-demanded.
pub(crate) const TERMINAL_OCR_ATTEMPT_CODES: &[&str] = &[
    "provider_transient",
    RATE_LIMITED_CODE,
    "ocr_failed",
    "configuration_required_ocr",
    "configuration_required_ocrl",
    "source_changed",
    "publish_failed",
];

/// The spent-attempt verdict over one terminal task row (2.1): a cancelled
/// attempt counts whatever its code — the owner stopped a paid run and
/// nothing may restart it behind their back — and a failure counts only
/// when its verdict was one of [`TERMINAL_OCR_ATTEMPT_CODES`]. Read and
/// storage failures are absent on purpose: they never reached a provider.
/// One rule behind the admission query and the reprocess candidate scan.
pub(crate) fn is_terminal_ocr_attempt(state: &str, last_error_code: Option<&str>) -> bool {
    if state == "cancelled" {
        return true;
    }
    state == "failed"
        && last_error_code.is_some_and(|code| TERMINAL_OCR_ATTEMPT_CODES.contains(&code))
}

/// True when a terminal `bibliography_extract` task already finished this
/// exact file — a `failed` OCR verdict or a `cancelled` attempt whose
/// `input_fingerprint` carries the file identity prefix. Such an attempt is
/// spent: the sync must not silently re-queue and re-pay it (JD7-A-001);
/// the owner recovers it with the explicit reprocess action.
pub(crate) fn terminal_extraction_attempt_for(
    conn: &Connection,
    attachment: &crate::bibliography::attachment::AttachmentRef,
) -> Result<bool, String> {
    let prefix = attachment_extraction_identity_prefix(&attachment.attachment_id, attachment.mtime);
    let mut stmt = conn
        .prepare(
            "SELECT state, last_error_code FROM processing_tasks
             WHERE kind = 'bibliography_extract'
               AND domain = 'bibliography' AND subject_kind = 'attachment'
               AND subject_id = ?1
               AND state IN ('failed', 'cancelled')
               AND instr(input_fingerprint, ?2) = 1",
        )
        .map_err(|e| format!("Failed to list extraction attempts: {e}"))?;
    let rows = stmt
        .query_map(rusqlite::params![attachment.attachment_id, prefix], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
        })
        .map_err(|e| format!("Failed to list extraction attempts: {e}"))?;
    for row in rows {
        let (state, code) = row.map_err(|e| format!("Failed to list extraction attempts: {e}"))?;
        if is_terminal_ocr_attempt(&state, code.as_deref()) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// E3b-WU2: per-work profile demand. Single-flight on
/// (bibliography, item, <item row id>, bibliography_profile); the input pin
/// is the profile hash at admission time and the contract is the effective
/// embedding contract, so a metadata edit or a model switch makes the
/// in-flight work re-evaluate instead of publishing a stale space.
fn admit_bibliography_item_profile_or_attach(
    conn: &Connection,
    batch_id: &str,
    kind: &str,
    subject: &TaskSubject,
    dependency_task_id: Option<&str>,
) -> Result<AdmitOutcome, String> {
    if kind != "bibliography_profile" {
        return Err(format!(
            "unsupported_subject: domain=bibliography subject_kind=item kind={kind} is not admittable (bibliography_profile only)"
        ));
    }
    if subject.subject_id.is_empty() {
        return Err(
            "unsupported_subject: a bibliography item subject needs a non-empty item row id"
                .to_string(),
        );
    }
    let item_id = subject.subject_id.as_str();
    let exists = crate::bibliography::repository::bibliographic_item_exists(conn, item_id)
        .map_err(|error| format!("Failed to check bibliography item: {error}"))?;
    if !exists {
        return Err(format!(
            "unknown_item: no bibliographic_items row for {item_id}"
        ));
    }
    let input = crate::bibliography::profile::profile_input_for_item(conn, item_id)
        .map_err(|error| {
            format!(
                "Failed to read profile input: {}: {}",
                error.code, error.message
            )
        })?
        .ok_or_else(|| format!("unknown_item: no bibliographic_items row for {item_id}"))?;
    let fingerprint = crate::bibliography::profile::profile_input_hash(
        &crate::bibliography::profile::build_profile(&input).canonical_text,
    );
    let revision: i64 = conn
        .query_row(
            "SELECT COALESCE(item_version, 0) FROM bibliographic_items WHERE id = ?1",
            [item_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to read item version of {item_id}: {e}"))?;
    let contract = super::eligibility::resolve_effective_embedding_contract(conn)?.hash;
    if let Some(task_id) = live_task(conn, "bibliography", "item", item_id, kind)? {
        link_batch_task_subject(
            conn,
            batch_id,
            &task_id,
            kind,
            item_id,
            "bibliography",
            "item",
            item_id,
            dependency_task_id,
        )?;
        requeue_interrupted_system_tasks(conn, Some(&task_id))?;
        return Ok(AdmitOutcome {
            task_id,
            created: false,
        });
    }
    let task_id = derived_task_id(now_ms());
    let state = if dependency_task_id.is_some() {
        "blocked"
    } else {
        "pending"
    };
    let inserted = conn
        .execute(
            "INSERT OR IGNORE INTO processing_tasks
               (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, input_revision, input_fingerprint, contract_hash, state, created_at, updated_at)
             VALUES (?1, ?2, ?3, 'bibliography', 'item', ?3, ?4, ?5, ?6, ?7, strftime('%s', 'now') * 1000, strftime('%s', 'now') * 1000)",
            rusqlite::params![task_id, kind, item_id, revision, fingerprint, contract, state],
        )
        .map_err(|e| format!("Failed to admit {kind} task for item {item_id}: {e}"))?;
    if inserted == 0 {
        if let Some(existing) = live_task(conn, "bibliography", "item", item_id, kind)? {
            link_batch_task_subject(
                conn,
                batch_id,
                &existing,
                kind,
                item_id,
                "bibliography",
                "item",
                item_id,
                dependency_task_id,
            )?;
            requeue_interrupted_system_tasks(conn, Some(&existing))?;
            return Ok(AdmitOutcome {
                task_id: existing,
                created: false,
            });
        }
        return Err(format!(
            "A terminal {kind} task already exists for item {item_id}; requeue it through an explicit retry"
        ));
    }
    link_batch_task_subject(
        conn,
        batch_id,
        &task_id,
        kind,
        item_id,
        "bibliography",
        "item",
        item_id,
        dependency_task_id,
    )?;
    Ok(AdmitOutcome {
        task_id,
        created: true,
    })
}

/// Id of the one catalog connection that stands for the Zotero running on
/// this machine (its local API).
pub const LOCAL_ZOTERO_CONNECTION_ID: &str = "local-zotero";

/// Registers the local Zotero connection and `(library_type, library_id)` in
/// the catalog when no row owns that namespace yet, so a first sync request
/// has a library to resolve.
///
/// Library ids are the ones the local API is addressed with and the sync
/// executor reads: the personal library is `user/0` (the API's alias, the same
/// `Library::personal()` identity the Zotero tab uses), groups their numeric
/// id. Plain `INSERT ... DO NOTHING`, never `upsert_connection`: that bumps
/// the connection revision, which is the reconciliation identity fence, and
/// would retire an in-flight run on every click. A namespace that already has
/// any row (even several, owned by different connections) is left to the
/// caller's honest `ambiguous_library` / ordinary path.
pub fn ensure_local_zotero_library(
    conn: &Connection,
    library_type: &str,
    library_id: &str,
) -> Result<(), String> {
    if (library_type != "user" && library_type != "group") || library_id.trim().is_empty() {
        // Left to admit_bibliography_sync_demand's own validation.
        return Ok(());
    }
    let owned: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM zotero_libraries WHERE library_type = ?1 AND library_id = ?2",
            rusqlite::params![library_type, library_id],
            |row| row.get(0),
        )
        .map_err(|error| format!("Failed to look up Zotero library namespace: {error}"))?;
    if owned > 0 {
        return Ok(());
    }
    let now = now_ms();
    conn.execute(
        "INSERT INTO zotero_connections
           (id, source_origin, source_instance_id, endpoint, capabilities_json,
            created_at, updated_at)
         VALUES (?1, 'local', NULL, 'http://127.0.0.1:23119', '{}', ?2, ?2)
         ON CONFLICT(id) DO NOTHING",
        rusqlite::params![LOCAL_ZOTERO_CONNECTION_ID, now],
    )
    .map_err(|error| format!("Failed to register the local Zotero connection: {error}"))?;
    let name = if library_type == "user" && library_id == "0" {
        "Mi biblioteca".to_string()
    } else {
        format!("Zotero {library_type} {library_id}")
    };
    conn.execute(
        "INSERT INTO zotero_libraries
           (id, connection_id, library_type, library_id, name, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
         ON CONFLICT(connection_id, library_type, library_id) DO NOTHING",
        rusqlite::params![
            uuid::Uuid::new_v4().to_string(),
            LOCAL_ZOTERO_CONNECTION_ID,
            library_type,
            library_id,
            name,
            now
        ],
    )
    .map_err(|error| format!("Failed to register the Zotero library: {error}"))?;
    Ok(())
}

/// Resolves one external Zotero namespace and admits its manual sync demand
/// into the long-lived bibliography system batch.
///
/// External `(library_type, library_id)` values are deliberately not task
/// identities: exactly one catalog row must own that namespace before its
/// internal `zotero_libraries.id` becomes the scheduler subject. A missing or
/// cross-connection duplicate namespace fails honestly instead of selecting a
/// connection by row order. Repeated demand attaches to the one live physical
/// task through [`admit_subject_or_attach`]. A fresh demand requeues
/// interrupted/blocked work, opens a new retry cycle for failed work, and
/// leaves `retry_wait` on its durable backoff instead of bypassing it.
pub fn admit_bibliography_sync_demand(
    conn: &Connection,
    library_type: &str,
    library_id: &str,
) -> Result<BibliographyDemandOutcome, String> {
    if library_type != "user" && library_type != "group" {
        return Err(format!(
            "invalid_library: unknown Zotero library type '{library_type}'"
        ));
    }
    if library_id.trim().is_empty() {
        return Err("invalid_library: the library id must not be empty".to_string());
    }

    let library_rows = {
        let mut statement = conn
            .prepare(
                "SELECT id FROM zotero_libraries
                 WHERE library_type = ?1 AND library_id = ?2
                 ORDER BY id LIMIT 2",
            )
            .map_err(|error| format!("Failed to resolve Zotero library namespace: {error}"))?;
        let rows = statement
            .query_map(rusqlite::params![library_type, library_id], |row| {
                row.get::<_, String>(0)
            })
            .map_err(|error| format!("Failed to resolve Zotero library namespace: {error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Failed to resolve Zotero library namespace: {error}"))?;
        rows
    };
    let library_row_id = match library_rows.as_slice() {
        [] => {
            return Err(format!(
                "unknown_library: no catalog row for {library_type}/{library_id}"
            ))
        }
        [library_row_id] => library_row_id.clone(),
        _ => {
            return Err(format!(
                "ambiguous_library: more than one catalog row owns {library_type}/{library_id}"
            ))
        }
    };

    conn.execute_batch("SAVEPOINT bibliography_manual_demand")
        .map_err(|error| format!("Failed to begin bibliography demand: {error}"))?;
    let demanded = (|| {
        use rusqlite::OptionalExtension as _;

        let batch_id = ensure_system_batch(conn, "bibliography")?;
        let subject = TaskSubject {
            domain: "bibliography".to_string(),
            subject_kind: "library".to_string(),
            subject_id: library_row_id.clone(),
        };
        let live = live_task(
            conn,
            "bibliography",
            "library",
            &library_row_id,
            "bibliography_sync",
        )?;
        if live.is_none() {
            let latest: Option<(String, String)> = conn
                .query_row(
                    "SELECT id, state FROM processing_tasks
                     WHERE domain = 'bibliography' AND subject_kind = 'library'
                       AND subject_id = ?1 AND kind = 'bibliography_sync'
                     ORDER BY rowid DESC LIMIT 1",
                    [&library_row_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(|error| format!("Failed to inspect prior bibliography demand: {error}"))?;
            if let Some((task_id, _)) = latest.filter(|(_, state)| state == "failed") {
                link_batch_task_subject(
                    conn,
                    &batch_id,
                    &task_id,
                    "bibliography_sync",
                    &library_row_id,
                    "bibliography",
                    "library",
                    &library_row_id,
                    None,
                )?;
                let reopened = retry_failed(conn, &batch_id, Some(&task_id))?;
                if reopened != 1 {
                    return Err(format!(
                        "invalid_transition: failed bibliography task {task_id} was not reopened"
                    ));
                }
                return Ok(BibliographyDemandOutcome {
                    batch_id,
                    task_id,
                    created: false,
                    requeued: true,
                });
            }
        }

        let was_interrupted = match &live {
            Some(id) => conn
                .query_row(
                    "SELECT state = 'interrupted' FROM processing_tasks WHERE id = ?1",
                    [id],
                    |row| row.get::<_, bool>(0),
                )
                .map_err(|error| format!("Failed to inspect live bibliography task: {error}"))?,
            None => false,
        };
        let admitted = admit_subject_or_attach(
            conn,
            &batch_id,
            "bibliography_sync",
            &subject,
            0,
            "",
            "",
            None,
        )?
        .ok_or_else(|| {
            "unsupported_subject: a library sync demand can never be skipped".to_string()
        })?;
        // Attaching already resumes an interrupted system task.
        let requeued = !admitted.created
            && (was_interrupted
                || conn
                    .execute(
                        "UPDATE processing_tasks SET state = 'pending', outcome = '',
                       owner_session = NULL, next_retry_at = NULL,
                       last_error_code = NULL, last_error_message = NULL,
                       updated_at = strftime('%s', 'now') * 1000
                     WHERE id = ?1 AND state IN ('interrupted', 'blocked')",
                        [&admitted.task_id],
                    )
                    .map_err(|error| {
                        format!(
                            "Failed to requeue interrupted bibliography task {}: {error}",
                            admitted.task_id
                        )
                    })?
                    == 1);
        Ok(BibliographyDemandOutcome {
            batch_id,
            task_id: admitted.task_id,
            created: admitted.created,
            requeued,
        })
    })()
    .and_then(|outcome| {
        // A requested sync is quick, user-visible work: link it into the
        // interactive lane so it is not queued behind the derived backlog.
        let lane = ensure_bibliography_sync_lane(conn)?;
        link_batch_task_subject(
            conn,
            &lane,
            &outcome.task_id,
            "bibliography_sync",
            &library_row_id,
            "bibliography",
            "library",
            &library_row_id,
            None,
        )?;
        // A repeat click after a lane pause/cancel makes the demand active again.
        conn.execute(
            "UPDATE processing_batch_tasks SET request_state = 'active'
             WHERE batch_id = ?1 AND task_id = ?2 AND request_state != 'active'",
            rusqlite::params![lane, outcome.task_id],
        )
        .map_err(|e| format!("Failed to reactivate the sync lane link: {e}"))?;
        Ok(outcome)
    });
    match demanded {
        Ok(outcome) => {
            conn.execute_batch("RELEASE bibliography_manual_demand")
                .map_err(|error| format!("Failed to commit bibliography demand: {error}"))?;
            Ok(outcome)
        }
        Err(error) => {
            let _ = conn.execute_batch(
                "ROLLBACK TO bibliography_manual_demand; RELEASE bibliography_manual_demand",
            );
            Err(error)
        }
    }
}

/// Finished attempts needed before a duration average is worth showing as
/// an ETA (P3): below this the number would be a guess in a costume.
const ETA_MIN_FINISHED_ATTEMPTS: i64 = 3;

/// How many finished attempts of one kind the sync window holds and their
/// average duration in ms, from the attempt's own start/finish stamps. The
/// open attempt is never a sample: it has no finish stamp. Attempts of tasks
/// parked `blocked` are not samples either — they record a parking decision,
/// not work, and their near-zero durations would drag the average into a
/// lie. The pull-before-pay gate's waiting attempts (their durable code is
/// [`crate::sync::derived_gate::DERIVED_WAIT_CODE`]) are the same kind of
/// non-work: they wait for the account's cache, and a first boot that parks a
/// thousand units must not make the backlog look instantaneous.
/// Neither are the attempts of `exclude_task_id`: the unit running
/// right now is timed by its own progress, and its attempts (interrupted
/// hours-long walks of one huge attachment among them) are not what a fresh
/// attachment costs. A `None` average means nothing of the kind has
/// finished yet.
fn finished_attempt_average(
    conn: &Connection,
    anchor: i64,
    kind: &str,
    exclude_task_id: Option<&str>,
) -> Result<(i64, Option<i64>), String> {
    conn.query_row(
        "SELECT COUNT(*), AVG(a.finished_at - a.started_at)
           FROM processing_attempts a
           JOIN processing_tasks t ON t.id = a.task_id
          WHERE t.rowid > ?1 AND t.kind = ?2 AND t.state <> 'blocked'
            AND a.finished_at IS NOT NULL AND a.finished_at >= a.started_at
            AND (?3 IS NULL OR a.task_id <> ?3)
            AND COALESCE(a.error_code, '') <> ?4",
        rusqlite::params![
            anchor,
            kind,
            exclude_task_id,
            crate::sync::derived_gate::DERIVED_WAIT_CODE
        ],
        |row| {
            Ok((
                row.get(0)?,
                row.get::<_, Option<f64>>(1)?
                    .map(|average| average.round() as i64),
            ))
        },
    )
    .map_err(|error| format!("Failed to average finished attempts of {kind}: {error}"))
}

/// The derived task the supervisor is executing right now (one unit at a
/// time), with everything the screen and the ETA need about it: its identity,
/// the work it belongs to and its page progress. `None` while nothing runs.
struct RunningDerivedTask {
    task_id: String,
    kind: String,
    input_fingerprint: String,
    contract_hash: String,
    /// Pages processed over the pages that need OCR, for extractions only
    /// (`0/0` for other kinds and before an extraction measures its total).
    pages_done: i64,
    pages_total: i64,
    /// The work's own title (`bibliographic_items.title`), falling back to
    /// the attachment filename and finally the subject id — the screen says
    /// «Procesando «…»», never an empty pair of quotes.
    title: String,
}

/// Reads the running derived task of the backlog window. The latest running
/// row wins if history ever holds two; the kinds without a supervisor unit
/// are never candidates.
fn running_derived_task(
    conn: &Connection,
    anchor: i64,
) -> Result<Option<RunningDerivedTask>, String> {
    use rusqlite::OptionalExtension as _;
    type Row = (String, String, String, String, String, String, i64, i64);
    let row: Option<Row> = conn
        .query_row(
            "SELECT t.id, t.kind, t.subject_kind, t.subject_id, t.input_fingerprint,
                    t.contract_hash, t.progress_done, t.progress_total
               FROM processing_tasks t
              WHERE t.rowid > ?1 AND t.domain = 'bibliography'
                AND t.kind IN ('bibliography_profile', 'bibliography_extract')
                AND t.state = 'running'
              ORDER BY t.rowid DESC
              LIMIT 1",
            [anchor],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                ))
            },
        )
        .optional()
        .map_err(|error| format!("Failed to read the running bibliography work: {error}"))?;
    let Some((
        task_id,
        kind,
        subject_kind,
        subject_id,
        input_fingerprint,
        contract_hash,
        progress_done,
        progress_total,
    )) = row
    else {
        return Ok(None);
    };
    // The title of the work the task belongs to: for an extraction the
    // attachment's parent item, for a profile the item itself.
    let title = match subject_kind.as_str() {
        "attachment" => conn.query_row(
            "SELECT COALESCE(NULLIF(TRIM(i.title), ''), NULLIF(TRIM(a.filename), ''), ?2)
               FROM zotero_attachments a
               LEFT JOIN bibliographic_items i ON i.id = a.item_id
              WHERE a.id = ?1",
            rusqlite::params![&subject_id, &subject_id],
            |row| row.get::<_, String>(0),
        ),
        _ => conn.query_row(
            "SELECT COALESCE(NULLIF(TRIM(title), ''), NULLIF(TRIM(item_key), ''), ?2)
               FROM bibliographic_items
              WHERE id = ?1",
            rusqlite::params![&subject_id, &subject_id],
            |row| row.get::<_, String>(0),
        ),
    }
    .optional()
    .map_err(|error| format!("Failed to name the running bibliography work: {error}"))?
    .unwrap_or_else(|| subject_id.clone());
    let (pages_done, pages_total) = if kind == "bibliography_extract" {
        (progress_done, progress_total)
    } else {
        (0, 0)
    };
    Ok(Some(RunningDerivedTask {
        task_id,
        kind,
        input_fingerprint,
        contract_hash,
        pages_done,
        pages_total,
        title,
    }))
}

/// Pages one landed unit settles: the extraction executor records one page
/// per `ocr-page:{n}` checkpoint and a whole wave per `ocr-range:{first}-{last}`
/// one, so the ETA can weigh landings in pages and never in checkpoints.
/// Anything else counts as one page — a rate must never divide by zero.
fn checkpoint_unit_pages(unit_key: &str) -> i64 {
    if let Some(range) = unit_key.strip_prefix("ocr-range:") {
        if let Some((first, last)) = range.split_once('-') {
            if let (Ok(first), Ok(last)) = (first.parse::<i64>(), last.parse::<i64>()) {
                return (last - first + 1).max(1);
            }
        }
    }
    1
}

/// Average ms per OCR'd page of a running extraction, measured from its own
/// progress: the pages that landed inside the open attempt over the time
/// elapsed since that attempt started, and — while a resumed attempt still
/// walks cached pages and has landed none — the landing span of the whole
/// task from its checkpoint timestamps. `None` while nothing measurable
/// landed: a rate is never invented from someone else's book.
fn running_page_rate_ms(
    conn: &Connection,
    task: &RunningDerivedTask,
    now_ms: i64,
) -> Result<Option<i64>, String> {
    use rusqlite::OptionalExtension as _;
    let landings = |since_ms: i64| -> Result<Vec<(i64, String)>, String> {
        let mut statement = conn
            .prepare(
                "SELECT created_at, unit_key FROM processing_checkpoints
                  WHERE task_id = ?1 AND input_fingerprint = ?2 AND contract_hash = ?3
                    AND created_at >= ?4
                  ORDER BY created_at",
            )
            .map_err(|error| format!("Failed to read extraction landings: {error}"))?;
        let rows = statement
            .query_map(
                rusqlite::params![
                    task.task_id,
                    task.input_fingerprint,
                    task.contract_hash,
                    since_ms
                ],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
            )
            .map_err(|error| format!("Failed to read extraction landings: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Failed to read extraction landings: {error}"))
    };
    let attempt_started: Option<i64> = conn
        .query_row(
            "SELECT started_at FROM processing_attempts
              WHERE task_id = ?1 AND finished_at IS NULL
              ORDER BY started_at DESC LIMIT 1",
            [&task.task_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| format!("Failed to read the running attempt: {error}"))?;
    if let Some(started_at) = attempt_started {
        let pages: i64 = landings(started_at)?
            .iter()
            .map(|(_, unit_key)| checkpoint_unit_pages(unit_key))
            .sum();
        if pages > 0 && now_ms > started_at {
            return Ok(Some(((now_ms - started_at) / pages).max(1)));
        }
    }
    let rows = landings(0)?;
    if rows.len() >= 2 {
        let total_pages: i64 = rows
            .iter()
            .map(|(_, unit_key)| checkpoint_unit_pages(unit_key))
            .sum();
        let measured_pages = total_pages - checkpoint_unit_pages(&rows[0].1);
        let span_ms = rows[rows.len() - 1].0 - rows[0].0;
        if measured_pages > 0 && span_ms > 0 {
            return Ok(Some((span_ms / measured_pages).max(1)));
        }
    }
    Ok(None)
}

/// Durable status of one `bibliography_sync` task, for the manual button.
///
/// `new_profiles`/`new_extractions` count tasks queued after the sync task's
/// row was written (task timestamps are whole seconds, row order is not) and
/// are only meaningful once the task has succeeded, so they are zero before
/// that. The P3 progress counts (`profiles_done`/`profiles_total`,
/// `extractions_done`/`extractions_total`) read the same window live and
/// count distinct *subjects* — works for the profiles, attachments for the
/// extractions — each classified by its latest task in the window (max
/// rowid): one work carrying several `bibliography_profile` tasks (admission
/// plus a re-demand when an extraction moves its pages) is one work done or
/// left, never several. The counts
/// keep answering while the derived backlog drains after a success — and
/// while the sync task itself is still `pending` or `running`. Blocked work
/// (`profiles_blocked`/`extractions_blocked`) is counted beside them, with
/// the reason it is parked: waiting on the owner is not progress.
///
/// The progress window is the whole unsettled derived backlog, not one
/// sync's slice of it: derived tasks chain after the sync row that admitted
/// them, so each sync's window runs from its own row up to the next sync's.
/// Counts, blocked work and the ETA all start at the oldest such window
/// still holding unsettled (pending, running, retry_wait, blocked,
/// interrupted) derived work — a newer sync that found nothing new must
/// never hide older work still draining — and fall back to the requested
/// sync's own row when everything older is settled. The requested-sync
/// fields (state, pages progress, new counts) always describe the requested
/// sync alone.
pub fn bibliography_sync_status(
    conn: &Connection,
    task_id: &str,
) -> Result<super::commands::BibliographySyncStatus, String> {
    use rusqlite::OptionalExtension as _;

    type Row = (
        String,
        Option<String>,
        Option<String>,
        i64,
        Option<i64>,
        Option<String>,
        i64,
    );
    let row: Option<Row> = conn
        .query_row(
            "SELECT state, last_error_code, last_error_message, progress_done,
                    progress_total, result_receipt_json, rowid
               FROM processing_tasks
              WHERE id = ?1 AND kind = 'bibliography_sync'",
            [task_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            },
        )
        .optional()
        .map_err(|error| format!("Failed to read bibliography sync status: {error}"))?;
    let Some((state, error_code, error_message, progress_done, progress_total, receipt, anchor)) =
        row
    else {
        return Err(format!("unknown_task: no bibliography sync task {task_id}"));
    };

    // The anchor of the progress window: the oldest sync window that still
    // holds unsettled derived work. Each sync's window runs from its own row
    // to the next sync's row (derived tasks chain after the sync row that
    // admitted them), so the oldest unsettled derived unit lies in exactly
    // one window — the one that starts at the last sync row before it. With
    // every older window settled, the requested sync's own row is the
    // anchor and its slice still counts what it holds.
    let window_anchor: i64 = {
        let oldest_unsettled: Option<i64> = conn
            .query_row(
                "SELECT MIN(rowid) FROM processing_tasks
                  WHERE domain = 'bibliography'
                    AND kind IN ('bibliography_profile', 'bibliography_extract')
                    AND state IN ('pending', 'running', 'retry_wait', 'blocked', 'interrupted')",
                [],
                |row| row.get::<_, Option<i64>>(0),
            )
            .map_err(|error| {
                format!("Failed to find the unsettled bibliography backlog: {error}")
            })?;
        match oldest_unsettled {
            Some(unsettled) => conn
                .query_row(
                    "SELECT MAX(rowid) FROM processing_tasks
                      WHERE kind = 'bibliography_sync' AND rowid < ?1",
                    [unsettled],
                    |row| row.get::<_, Option<i64>>(0),
                )
                .optional()
                .map_err(|error| format!("Failed to find the sync that owns the backlog: {error}"))?
                .flatten()
                // No sync row before the unit (manual demand): the unit
                // itself starts the window, or it would hide inside none.
                .unwrap_or(unsettled - 1),
            None => anchor,
        }
    };

    let receipt: Option<serde_json::Value> =
        receipt.and_then(|json| serde_json::from_str(&json).ok());
    let receipt_number = |name: &str| {
        receipt
            .as_ref()
            .and_then(|value| value.get(name))
            .and_then(serde_json::Value::as_i64)
    };
    let derived = |kind: &str| -> Result<i64, String> {
        if state != "succeeded" {
            return Ok(0);
        }
        conn.query_row(
            "SELECT COUNT(*) FROM processing_tasks
              WHERE domain = 'bibliography' AND kind = ?1 AND rowid > ?2",
            rusqlite::params![kind, anchor],
            |row| row.get(0),
        )
        .map_err(|error| format!("Failed to count derived bibliography work: {error}"))
    };
    // P3 live progress: the backlog window counts *subjects*, not task rows —
    // one unit of work is one work (fichas) or one attachment (pasajes), and
    // the same subject can carry several tasks of the kind in the window
    // (sync admission plus a re-demand when an extraction moves its pages).
    // Each subject is classified by its *latest* task in the window (max
    // rowid): settled (succeeded/skipped/failed/cancelled) is finished work
    // the backlog will not repeat, so the counters always converge and the
    // follower knows when to stop; `blocked` is neither done nor moving — it
    // is parked on an owner-side change and counted beside the live counts,
    // never hidden inside them; the rest (pending, running, retry_wait,
    // interrupted) is what is left to do. A GROUP BY subject_id over the
    // window with a MAX(rowid) join keeps this index-friendly at backlog
    // sizes.
    // Settled splits in two: done (succeeded/skipped) and failed
    // (failed/cancelled). Both are finished, so done + failed + left = total.
    let window_progress = |kind: &str| -> Result<(i64, i64, i64, i64), String> {
        conn.query_row(
            "SELECT COALESCE(SUM(t.state IN ('succeeded', 'skipped')), 0),
                    COUNT(*),
                    COALESCE(SUM(t.state = 'blocked'), 0),
                    COALESCE(SUM(t.state IN ('failed', 'cancelled')), 0)
               FROM (SELECT MAX(rowid) AS latest_rowid
                       FROM processing_tasks
                      WHERE domain = 'bibliography' AND kind = ?1 AND rowid > ?2
                      GROUP BY subject_id) AS latest
               JOIN processing_tasks t ON t.rowid = latest.latest_rowid",
            rusqlite::params![kind, window_anchor],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .map_err(|error| format!("Failed to count derived bibliography work: {error}"))
    };
    let (profiles_done, profiles_total, profiles_blocked, profiles_failed) =
        window_progress("bibliography_profile")?;
    let (extractions_done, extractions_total, extractions_blocked, extractions_failed) =
        window_progress("bibliography_extract")?;
    // Why each kind's blocked work is parked: each blocked subject's latest
    // task is its latest blocked task, and among those the first in window
    // order names the reason (window order, so the answer is stable across
    // reads). The code is the durable vocabulary — `configuration_required_embedding`
    // when the embedding engine has no usable configuration,
    // `configuration_required_ocr` when the OCR engine has none — and the
    // message beside it is what the executor recorded. Per kind, never
    // borrowed: profiles wait on something else than extractions do.
    let blocked_reason = |kind: &str| {
        conn.query_row(
            "SELECT t.last_error_code, t.last_error_message
               FROM (SELECT MAX(rowid) AS latest_rowid
                       FROM processing_tasks
                      WHERE domain = 'bibliography' AND kind = ?1 AND rowid > ?2
                      GROUP BY subject_id) AS latest
               JOIN processing_tasks t ON t.rowid = latest.latest_rowid
              WHERE t.state = 'blocked'
              ORDER BY t.rowid LIMIT 1",
            rusqlite::params![kind, window_anchor],
            |row| {
                Ok(super::commands::BibliographyBlockedReason {
                    code: row.get(0)?,
                    message: row.get(1)?,
                })
            },
        )
        .optional()
        .map_err(|error| format!("Failed to read why bibliography work is blocked: {error}"))
    };
    // The unit executing right now, named — and the anchor of the one ETA
    // rule that is not a plain average: a running extraction is timed by its
    // own page rate, because the per-attachment average of other books says
    // nothing about a 1500-page scan still walking its pages.
    let running = running_derived_task(conn, window_anchor)?;
    let running_extraction = running
        .as_ref()
        .filter(|task| task.kind == "bibliography_extract");
    let running_pages = running_extraction.filter(|task| task.pages_total > 0);
    // P3 ETA: actionable remaining subjects per kind times the average duration
    // of that kind's finished attempts in this window. Blocked subjects are
    // never timed — they wait on the owner, not on the clock — and a kind
    // whose remaining work is entirely blocked has no estimate at all, which
    // makes the combined answer honestly unknown instead of zero. One
    // unmeasured kind with actionable work left makes the whole number a
    // guess as well, so the estimate stays `None` — as it does while the
    // window holds fewer than three finished attempts at all, and while the
    // running extraction has not measured a single page.
    let mut estimate_ms = 0_i64;
    let mut samples_total = 0_i64;
    let mut estimable = true;
    let mut page_rate_measured = false;
    for (kind, remaining, blocked) in [
        (
            "bibliography_profile",
            profiles_total - profiles_done - profiles_failed,
            profiles_blocked,
        ),
        (
            "bibliography_extract",
            extractions_total - extractions_done - extractions_failed,
            extractions_blocked,
        ),
    ] {
        let actionable = remaining - blocked;
        let (samples, average_ms) = finished_attempt_average(
            conn,
            window_anchor,
            kind,
            running_extraction
                .filter(|task| task.kind == kind)
                .map(|task| task.task_id.as_str()),
        )?;
        samples_total += samples;
        if remaining <= 0 {
            continue;
        }
        if actionable <= 0 {
            estimable = false;
            break;
        }
        if kind == "bibliography_extract" {
            if let Some(task) = running_pages {
                // Its own pages, its own rate: the remaining pages of the
                // running book times the ms per page its landings measure.
                match running_page_rate_ms(conn, task, now_ms())? {
                    Some(rate_ms) => {
                        page_rate_measured = true;
                        estimate_ms += (task.pages_total - task.pages_done).max(0) * rate_ms;
                    }
                    None => estimable = false,
                }
                // The attachments queued behind it keep the per-attachment
                // average — with its long attempts out of the sample.
                let queued = actionable - 1;
                if queued > 0 && estimable {
                    if samples < ETA_MIN_FINISHED_ATTEMPTS {
                        estimable = false;
                        break;
                    }
                    estimate_ms += queued * average_ms.unwrap_or(0);
                }
                break;
            }
        }
        if samples < ETA_MIN_FINISHED_ATTEMPTS {
            estimable = false;
            break;
        }
        estimate_ms += actionable * average_ms.unwrap_or(0);
    }
    let eta_ms = (estimable && (samples_total >= ETA_MIN_FINISHED_ATTEMPTS || page_rate_measured))
        .then_some(estimate_ms);
    // Live work the pull-before-pay gate parked (§2.6): counted beside the
    // blocked work, never inside it — these units move by themselves when the
    // engine's pull lands or the bounded wait expires, so the screen says it is
    // waiting for the other devices instead of asking the owner for anything.
    let (profiles_waiting, extractions_waiting) = derived_waiting_subjects(conn)?;
    Ok(super::commands::BibliographySyncStatus {
        new_profiles: derived("bibliography_profile")?,
        new_extractions: derived("bibliography_extract")?,
        profiles_done,
        profiles_total,
        extractions_done,
        extractions_total,
        profiles_failed,
        extractions_failed,
        profiles_blocked,
        extractions_blocked,
        profiles_waiting,
        extractions_waiting,
        profiles_blocked_reason: blocked_reason("bibliography_profile")?,
        extractions_blocked_reason: blocked_reason("bibliography_extract")?,
        current: running
            .as_ref()
            .map(|task| super::commands::BibliographyCurrentTask {
                kind: task.kind.clone(),
                title: task.title.clone(),
                pages_done: task.pages_done,
                pages_total: task.pages_total,
            }),
        eta_ms,
        items_seen: receipt_number("itemsSeen"),
        remote_total: receipt_number("remoteTotal"),
        state,
        error_code,
        error_message,
        progress_done,
        progress_total,
    })
}

/// Live derived work the pull-before-pay gate parked (plan §2.6, D5):
/// `(works, attachments)` whose LATEST task is waiting for the account's
/// derived cache, exactly the shape the status bar counts as blocked work.
///
/// Deferred units are not blocked — nothing is wrong and nothing is owed to the
/// owner, they re-run by themselves when the pull lands or the bounded wait
/// expires — so they are counted apart, under the gate's own durable code, and
/// never inside `blocked`.
pub fn derived_waiting_subjects(conn: &Connection) -> Result<(i64, i64), String> {
    conn.query_row(
        "SELECT COALESCE(SUM(t.kind = 'bibliography_profile'), 0),
                COALESCE(SUM(t.kind = 'bibliography_extract'), 0)
           FROM (SELECT MAX(rowid) AS latest_rowid
                   FROM processing_tasks
                  WHERE domain = 'bibliography'
                    AND kind IN ('bibliography_profile', 'bibliography_extract')
                  GROUP BY kind, subject_id) AS latest
           JOIN processing_tasks t ON t.rowid = latest.latest_rowid
          WHERE t.state = 'retry_wait' AND t.last_error_code = ?1",
        [crate::sync::derived_gate::DERIVED_WAIT_CODE],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .map_err(|error| format!("Failed to count the gate's waiting bibliography work: {error}"))
}

/// Durable status of the newest `bibliography_sync` task, or `None` when no
/// sync was ever admitted.
///
/// This is the restart-safe read behind the status bar's follower: after an
/// app restart no sync was requested in this session, so nothing holds a task
/// id to follow. The newest task is the one whose derived backlog the most
/// recent request can still be leaving behind, and the answer is exactly the
/// one-task read of that row — [`bibliography_sync_status`] — window and
/// estimate included.
pub fn latest_bibliography_sync_status(
    conn: &Connection,
) -> Result<Option<super::commands::BibliographySyncStatus>, String> {
    use rusqlite::OptionalExtension as _;
    let latest: Option<String> = conn
        .query_row(
            "SELECT id FROM processing_tasks
              WHERE kind = 'bibliography_sync'
              ORDER BY rowid DESC
              LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| format!("Failed to read the latest bibliography sync: {error}"))?;
    match latest {
        Some(task_id) => bibliography_sync_status(conn, &task_id).map(Some),
        None => Ok(None),
    }
}

/// Corpus-only convenience wrapper over [`admit_subject_or_attach`].
///
/// External callers (lib/nlp/ocr/transcription) stay on this signature: it
/// passes the explicit `corpus`/`asset`/`<asset id>` literals to the core,
/// so no silent fallback is possible and no outside file changes.
#[allow(dead_code)]
// One argument per column, which is what a persistence function for this row
// looks like. Bundling them into a struct would move the same fields somewhere
// else and add a type with exactly one caller, so the lint is acknowledged and
// declined rather than worked around.
#[allow(clippy::too_many_arguments)]
pub fn admit_or_attach(
    conn: &Connection,
    batch_id: &str,
    kind: &str,
    asset_id: &str,
    input_revision: i64,
    input_fingerprint: &str,
    contract_hash: &str,
    dependency_task_id: Option<&str>,
) -> Result<AdmitOutcome, String> {
    // Corpus admission is never skipped: `None` would be a contradiction.
    admit_subject_or_attach(
        conn,
        batch_id,
        kind,
        &TaskSubject::corpus_asset(asset_id),
        input_revision,
        input_fingerprint,
        contract_hash,
        dependency_task_id,
    )?
    .ok_or_else(|| "unsupported_subject: a corpus admission can never be skipped".to_string())
}

/// Repair core over an explicit subject (E2a-3): same validation as
/// [`admit_subject_or_attach`] — only `corpus`/`asset` proceeds, anything
/// else fails with `unsupported_subject` before touching repair state.
pub fn admit_repair_subject_or_attach(
    conn: &Connection,
    batch_id: &str,
    subject: &TaskSubject,
    input_revision: i64,
    input_fingerprint: &str,
    contract_hash: &str,
) -> Result<Option<AdmitOutcome>, String> {
    subject.check_admittable()?;
    let asset_id = subject.subject_id.as_str();
    let origin: String = conn
        .query_row(
            "SELECT origin FROM processing_batches WHERE id = ?1",
            [batch_id],
            |row| row.get(0),
        )
        .map_err(|error| format!("invalid_selection: unknown batch {batch_id}: {error}"))?;
    if origin != "repair" {
        return Err(format!(
            "invalid_selection: batch {batch_id} is not a repair batch"
        ));
    }
    if live_task(conn, "corpus", "asset", asset_id, "embedding")?.is_some() {
        return Ok(None);
    }
    let suppressed: Option<i64> = conn
        .query_row(
            "SELECT auto_suppressed_revision FROM processing_asset_revisions WHERE asset_id = ?1",
            [asset_id],
            |row| row.get(0),
        )
        .or_else(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(format!(
                "Failed to read repair suppression for {asset_id}: {other}"
            )),
        })?;
    if suppressed == Some(input_revision) {
        return Ok(None);
    }
    admit_subject_or_attach(
        conn,
        batch_id,
        "embedding",
        subject,
        input_revision,
        input_fingerprint,
        contract_hash,
        None,
    )
}

/// Admits automatic embedding repair only when the same source revision was
/// not explicitly cancelled and no user/manual request already owns it.
/// Corpus-only wrapper: delegates to [`admit_repair_subject_or_attach`] with
/// explicit `corpus`/`asset` literals so external callers stay untouched.
pub fn admit_repair_or_attach(
    conn: &Connection,
    batch_id: &str,
    asset_id: &str,
    input_revision: i64,
    input_fingerprint: &str,
    contract_hash: &str,
) -> Result<Option<AdmitOutcome>, String> {
    admit_repair_subject_or_attach(
        conn,
        batch_id,
        &TaskSubject::corpus_asset(asset_id),
        input_revision,
        input_fingerprint,
        contract_hash,
    )
}

/// R29: whether a finished OCR unit was asked for only by user or manual
/// batches that left `embeddings` out. Its new text is then not embedded
/// automatically. Any linked batch that asks for embeddings, or a system
/// batch (repair, bibliography), keeps the automatic follow-up.
pub fn ocr_excludes_embeddings(conn: &Connection, ocr_task_id: &str) -> Result<bool, String> {
    let batches = conn
        .prepare(
            "SELECT b.id, b.origin FROM processing_batch_tasks l
             JOIN processing_batches b ON b.id = l.batch_id
             WHERE l.task_id = ?1",
        )
        .and_then(|mut stmt| {
            stmt.query_map([ocr_task_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|e| format!("Failed to read the batches of task {ocr_task_id}: {e}"))?;
    let mut excluded = false;
    for (batch_id, origin) in batches {
        if !matches!(origin.as_str(), "user" | "manual")
            || batch_operations(conn, &batch_id)?.embeddings
        {
            return Ok(false);
        }
        excluded = true;
    }
    Ok(excluded)
}

/// Keeps automatic embedding (the OCR follow-up and the periodic repair
/// sweep) away from this source revision of an asset. An explicit embedding
/// request clears it ([`admit_subject_or_attach`]), and a new revision of the
/// text is not covered.
pub fn suppress_auto_embedding(
    conn: &Connection,
    asset_id: &str,
    revision: i64,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO processing_asset_revisions (asset_id, source_revision, auto_suppressed_revision)
         VALUES (?1, ?2, ?2)
         ON CONFLICT(asset_id) DO UPDATE SET auto_suppressed_revision = excluded.auto_suppressed_revision",
        rusqlite::params![asset_id, revision],
    )
    .map(|_| ())
    .map_err(|e| format!("Failed to suppress automatic embedding of {asset_id}: {e}"))
}

/// Cheap identity of the OCR input: asset id, stored path, and byte size.
/// v1 never regenerates finished OCR, so this only has to catch a source
/// swap before a claim or COMMIT — not invisible same-size rewrites.
fn ocr_fingerprint(conn: &Connection, asset_id: &str) -> Result<Option<String>, String> {
    use rusqlite::OptionalExtension as _;
    conn.query_row(
        "SELECT id || '|' || path || '|' || COALESCE(size, -1) FROM assets WHERE id = ?1",
        [asset_id],
        |row| row.get(0),
    )
    .optional()
    .map_err(|e| format!("Failed to fingerprint {asset_id}: {e}"))
}

/// Revalidates one preprocess unit inside the claim transaction (T9a).
/// Non-images and page children never reach a motor; a durable dedupe hit
/// (`AlreadyDone`) closes as `already_satisfied`. Otherwise pins the file
/// identity so a source swap before COMMIT requeues instead of publishing
/// over the wrong version.
fn validate_preprocess_claim_input(
    conn: &Connection,
    task_id: &str,
    asset_id: &str,
) -> Result<Option<(i64, String)>, String> {
    match super::eligibility::preprocess_decision(conn, asset_id)? {
        super::eligibility::PreprocessDecision::Eligible => {
            let fingerprint = ocr_fingerprint(conn, asset_id)?.ok_or_else(|| {
                format!("Failed to fingerprint {asset_id}: asset row vanished mid-claim")
            })?;
            Ok(Some((source_revision(conn, asset_id)?, fingerprint)))
        }
        super::eligibility::PreprocessDecision::AlreadyDone => {
            mark_skipped(conn, task_id, "already_satisfied")?;
            Ok(None)
        }
        super::eligibility::PreprocessDecision::UnsupportedType { .. }
        | super::eligibility::PreprocessDecision::ParentPage => {
            mark_skipped(conn, task_id, "unsupported_type")?;
            Ok(None)
        }
    }
}

fn source_revision(conn: &Connection, asset_id: &str) -> Result<i64, String> {
    conn.query_row(
        "SELECT source_revision FROM processing_asset_revisions WHERE asset_id = ?1",
        [asset_id],
        |row| row.get(0),
    )
    .or_else(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => Ok(0),
        other => Err(format!("Failed to read revision of {asset_id}: {other}")),
    })
}
/// Control actions a batch accepts. Pause never discards confirmed work;
/// cancel never deletes canonical results — both only withdraw demand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchAction {
    Pause,
    Resume,
    Cancel,
}
/// Applies a control intent to one batch: persists `desired_state` FIRST so a
/// crash between intent and effect still converges (recovery finishes
/// `cancelling`, honors `pausing`), flips this batch's links, and bumps the
/// revision. Supervisors observe the links; in-flight units finish their
/// current checkpoint and then stop.
pub fn control_batch(
    conn: &Connection,
    batch_id: &str,
    action: BatchAction,
    expected_revision: Option<i64>,
) -> Result<(), String> {
    let row: Option<(String, String, i64)> = conn
        .query_row(
            "SELECT state, desired_state, revision FROM processing_batches WHERE id = ?1",
            [batch_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(format!("Failed to read batch {batch_id}: {other}")),
        })?;
    let Some((state, _desired, revision)) = row else {
        return Err(format!("invalid_selection: unknown batch {batch_id}"));
    };
    if let Some(expected) = expected_revision {
        if expected != revision {
            return Err(format!(
                "revision_conflict: batch {batch_id} is at revision {revision}, not {expected}"
            ));
        }
    }
    if ["completed", "completed_with_errors", "cancelled"].contains(&state.as_str()) {
        return Err(format!(
            "invalid_transition: batch {batch_id} is already {state}"
        ));
    }
    let valid = state != "cancelling" || action == BatchAction::Cancel;
    if !valid {
        return Err(format!(
            "invalid_transition: cannot apply {action:?} to batch {batch_id} in {state}"
        ));
    }
    conn.execute_batch("BEGIN IMMEDIATE")
        .map_err(|e| format!("Failed to begin control of {batch_id}: {e}"))?;
    let controlled = (|| -> Result<(), String> {
        // Persist the intent first: a crash between intent and effect still
        // converges because recovery finishes `cancelling` and honors `pause`.
        let new_desired = match action {
            BatchAction::Pause => "pause",
            BatchAction::Resume => "run",
            BatchAction::Cancel => "cancel",
        };
        conn.execute(
            "UPDATE processing_batches SET desired_state = ?1,
               updated_at = strftime('%s', 'now') * 1000, revision = revision + 1
             WHERE id = ?2",
            rusqlite::params![new_desired, batch_id],
        )
        .map_err(|e| format!("Failed to persist intent on {batch_id}: {e}"))?;
        match action {
            BatchAction::Pause => {
                // running -> pausing; every other live state keeps running
                // under the persisted desired=pause (no new claims).
                conn.execute(
                    "UPDATE processing_batches SET state = 'pausing',
                       updated_at = strftime('%s', 'now') * 1000
                     WHERE id = ?1 AND state = 'running'",
                    [batch_id],
                )
                .map_err(|e| format!("Failed to pause {batch_id}: {e}"))?;
                conn.execute(
                    "UPDATE processing_batch_tasks SET request_state = 'paused' WHERE batch_id = ?1",
                    [batch_id],
                )
                .map_err(|e| format!("Failed to flip links of {batch_id}: {e}"))?;
            }
            BatchAction::Resume => {
                // Land where planning actually is: a complete snapshot goes
                // straight back to ready (the tick promotes to running), an
                // incomplete one re-enters preparing — resume never jumps
                // over unfinished planning, nor re-plans finished work.
                conn.execute(
                    "UPDATE processing_batches SET
                       state = CASE WHEN planning_done = 1 THEN 'ready' ELSE 'preparing' END,
                       updated_at = strftime('%s', 'now') * 1000
                     WHERE id = ?1 AND state IN ('paused', 'pausing', 'interrupted')",
                    [batch_id],
                )
                .map_err(|e| format!("Failed to resume {batch_id}: {e}"))?;
                conn.execute(
                    "UPDATE processing_batch_tasks SET request_state = 'active'
                     WHERE batch_id = ?1 AND request_state = 'paused'",
                    [batch_id],
                )
                .map_err(|e| format!("Failed to flip links of {batch_id}: {e}"))?;
                // Interrupted units go back to pending: the next claim
                // revalidates their input and replays only missing
                // checkpoints. Units blocked on a stale contract re-enter
                // evaluation instead of sticking forever.
                conn.execute(
                    "UPDATE processing_tasks SET state = 'pending', owner_session = NULL,
                       next_retry_at = NULL, updated_at = strftime('%s', 'now') * 1000
                     WHERE state = 'interrupted'
                       AND id IN (SELECT task_id FROM processing_batch_tasks WHERE batch_id = ?1)",
                    [batch_id],
                )
                .map_err(|e| format!("Failed to requeue interrupted units of {batch_id}: {e}"))?;
                conn.execute(
                    "UPDATE processing_tasks SET state = 'pending', outcome = '',
                       source_invalidation_count = 0,
                       last_error_code = NULL, last_error_message = NULL,
                       updated_at = strftime('%s', 'now') * 1000
                     WHERE state = 'blocked' AND outcome IN ('configuration_changed', 'source_unstable')
                       AND id IN (SELECT task_id FROM processing_batch_tasks WHERE batch_id = ?1)",
                    [batch_id],
                )
                .map_err(|e| format!("Failed to requeue blocked units of {batch_id}: {e}"))?;
            }
            BatchAction::Cancel => {
                conn.execute(
                    "INSERT INTO processing_asset_revisions
                       (asset_id, source_revision, invalidation_reason, auto_suppressed_revision)
                     SELECT DISTINCT t.asset_id_snapshot,
                       COALESCE(r.source_revision, t.input_revision), 'cancelled',
                       COALESCE(r.source_revision, t.input_revision)
                     FROM processing_batch_tasks l
                     JOIN processing_tasks t ON t.id = l.task_id
                     LEFT JOIN processing_asset_revisions r ON r.asset_id = t.asset_id_snapshot
                     WHERE l.batch_id = ?1 AND t.kind = 'embedding'
                     ON CONFLICT(asset_id) DO UPDATE SET
                       invalidation_reason = 'cancelled',
                       auto_suppressed_revision = excluded.auto_suppressed_revision",
                    [batch_id],
                )
                .map_err(|error| {
                    format!("Failed to suppress cancelled repairs for {batch_id}: {error}")
                })?;
                conn.execute(
                    "UPDATE processing_batches SET state = 'cancelling',
                       updated_at = strftime('%s', 'now') * 1000
                     WHERE id = ?1",
                    [batch_id],
                )
                .map_err(|e| format!("Failed to cancel {batch_id}: {e}"))?;
                conn.execute(
                    "UPDATE processing_batch_tasks SET request_state = 'cancelled' WHERE batch_id = ?1",
                    [batch_id],
                )
                .map_err(|e| format!("Failed to flip links of {batch_id}: {e}"))?;
                // A cancelled batch keeps no scheduling priority: if it is
                // ever revived through resume, it re-enters as background.
                conn.execute(
                    "UPDATE processing_batches SET priority = 0,
                       updated_at = strftime('%s', 'now') * 1000
                     WHERE id = ?1",
                    [batch_id],
                )
                .map_err(|e| format!("Failed to reset priority of {batch_id}: {e}"))?;
                cancel_orphaned_tasks(conn)?;
                maybe_finalize_batch(conn, batch_id)?;
            }
        }
        Ok(())
    })();
    match controlled {
        Ok(()) => {
            conn.execute_batch("COMMIT")
                .map_err(|e| format!("Failed to commit control of {batch_id}: {e}"))?;
            Ok(())
        }
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}
/// Sets one batch's scheduling priority (0 = background, 1 = high,
/// 2 = interactive). Revision-fenced like [control_batch]: callers display
/// the snapshot revision and send it back. Out-of-range values, unknown
/// batches, and terminal batches fail closed without touching the row.
pub fn set_batch_priority(
    conn: &Connection,
    batch_id: &str,
    priority: i64,
    expected_revision: Option<i64>,
) -> Result<(), String> {
    if !(0..=2).contains(&priority) {
        return Err(format!(
            "invalid_selection: priority {priority} is outside 0..=2 (0 = background, 1 = high, 2 = interactive)"
        ));
    }
    let row: Option<(String, i64)> = conn
        .query_row(
            "SELECT state, revision FROM processing_batches WHERE id = ?1",
            [batch_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(format!("Failed to read batch {batch_id}: {other}")),
        })?;
    let Some((state, revision)) = row else {
        return Err(format!("invalid_selection: unknown batch {batch_id}"));
    };
    if let Some(expected) = expected_revision {
        if expected != revision {
            return Err(format!(
                "revision_conflict: batch {batch_id} is at revision {revision}, not {expected}"
            ));
        }
    }
    if ["completed", "completed_with_errors", "cancelled"].contains(&state.as_str()) {
        return Err(format!(
            "invalid_transition: batch {batch_id} is already {state}"
        ));
    }
    conn.execute(
        "UPDATE processing_batches SET priority = ?1,
           updated_at = strftime('%s', 'now') * 1000, revision = revision + 1
         WHERE id = ?2",
        rusqlite::params![priority, batch_id],
    )
    .map_err(|e| format!("Failed to set priority on {batch_id}: {e}"))?;
    Ok(())
}

/// Starvation bound for background batches (E2c-WU3): promotes background
/// batches whose oldest runnable unit has waited longer than
/// [PRIORITY_AGING_STARVE_MS] to high. Capped at 1 and idempotent — a
/// second pass matches nothing — and interactive batches are never touched.
/// Returns how many batches were promoted.
pub const PRIORITY_AGING_STARVE_MS: i64 = 30 * 60 * 1000;

pub fn apply_priority_aging(conn: &Connection, now_ms: i64) -> Result<usize, String> {
    let promoted = conn
        .execute(
            "UPDATE processing_batches SET priority = 1,
               updated_at = ?1, revision = revision + 1
             WHERE priority = 0 AND state IN ('running', 'ready') AND desired_state = 'run'
               AND EXISTS (
                     SELECT 1 FROM processing_batch_tasks l
                     JOIN processing_tasks t ON t.id = l.task_id
                     WHERE l.batch_id = processing_batches.id
                       AND l.request_state = 'active'
                       AND t.state IN ('pending', 'retry_wait')
                       AND t.created_at <= ?2)",
            rusqlite::params![now_ms, now_ms - PRIORITY_AGING_STARVE_MS],
        )
        .map_err(|e| format!("Failed to age batch priorities: {e}"))?;
    Ok(promoted)
}

/// E3b-WU3: chains profile demand at sync success. For every live catalog
/// work of the library whose profile is missing or whose canonical text
/// moved, admits (or attaches to shared) a profile task inside the caller
/// transaction — the sync commit owns the surround, so a committed sync
/// never loses its reindex follow-up to a crash. Unchanged works get
/// nothing: no revision churn, no re-embedding of identical text. A stale
/// hash always mints a new task because terminal profile history is never
/// rewritten.
///
/// P3 opened works first, then recency: the walk admits the works the user
/// opened recently first (most recently opened first), then the rest by
/// recency of change (Zotero's `item_version`, NULL = unknown recency =
/// last), ties by item key. Admission order is execution order here (derived
/// task ids ascend with admission), so what the user touched last is
/// profiled first.
pub fn admit_stale_profile_demands(
    conn: &Connection,
    library_row_id: &str,
) -> Result<usize, String> {
    let batch_id = ensure_system_batch(conn, "bibliography")?;
    // Repair first: a generation that completed before any build activated
    // it (or whose last work was deleted) turns active here, so this call's
    // fresh chain starts a new staging generation instead of attaching its
    // manifest to a finished one.
    if let Err(error) =
        crate::bibliography::generation::activate_complete_staging_generations(conn, now_ms())
    {
        log::warn!(
            target: "bibliography",
            "generation repair skipped: {}: {}",
            error.code, error.message
        );
    }
    // The demand chains into the staging generation of the effective
    // contract; the manifest grows monotonically by the fresh chains of
    // this call over the distinct works already published.
    let effective = super::eligibility::resolve_effective_embedding_contract(conn)?;
    let generation = crate::bibliography::generation::ensure_staging_generation_for_contract(
        conn,
        &crate::bibliography::generation::EmbeddingContractRow {
            contract_hash: effective.hash.clone(),
            provider: effective.provider.clone(),
            model: effective.model.clone(),
            dimensions: effective.dimensions as i64,
            chunking_contract: crate::nlp::embeddings::RAG_CHUNKING_CONTRACT_V1.to_string(),
        },
        now_ms(),
    )
    .map_err(|error| format!("{}: {}", error.code, error.message))?;
    let mut items = conn
        .prepare(
            "SELECT i.id FROM bibliographic_items i
             LEFT JOIN zotero_item_tombstones t ON t.item_id = i.id
             WHERE i.library_id = ?1 AND t.item_id IS NULL
             ORDER BY (i.item_version IS NULL), i.item_version DESC, i.item_key",
        )
        .map_err(|e| format!("Failed to list works of {library_row_id}: {e}"))?
        .query_map([library_row_id], |row| row.get::<_, String>(0))
        .map_err(|e| format!("Failed to list works of {library_row_id}: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to list works of {library_row_id}: {e}"))?;
    items.dedup();
    // P3 opened works first: a stable sort over the recency order the query
    // already produced, keyed by the stored open rank (works never opened
    // keep their recency position).
    let opened_rank = crate::settings::recently_opened_ranks(conn);
    items.sort_by_key(|item_id| opened_rank.get(item_id).copied().unwrap_or(usize::MAX));
    let mut created = 0;
    for item_id in &items {
        let input = crate::bibliography::profile::profile_input_for_item(conn, item_id)
            .map_err(|error| {
                format!(
                    "Failed to read profile input: {}: {}",
                    error.code, error.message
                )
            })?
            .ok_or_else(|| {
                format!("unknown_item: live catalog row {item_id} vanished mid-commit")
            })?;
        let fresh = crate::bibliography::profile::build_profile(&input).canonical_text;
        let fresh_hash = crate::bibliography::profile::profile_input_hash(&fresh);
        let stored = crate::bibliography::repository::get_semantic_profile(conn, item_id).map_err(
            |error| {
                format!(
                    "Failed to read stored profile of {item_id}: {}: {}",
                    error.code, error.message
                )
            },
        )?;
        if let Some(stored) = stored {
            if stored.input_hash == fresh_hash {
                continue;
            }
        }
        let fresh_chain =
            !crate::bibliography::generation::generation_has_item(conn, &generation.id, item_id)
                .map_err(|error| format!("{}: {}", error.code, error.message))?;
        let outcome = admit_subject_or_attach(
            conn,
            &batch_id,
            "bibliography_profile",
            &TaskSubject {
                domain: "bibliography".to_string(),
                subject_kind: "item".to_string(),
                subject_id: item_id.clone(),
            },
            0,
            "",
            "",
            None,
        )?;
        if outcome.is_some_and(|outcome| outcome.created) {
            created += 1;
            // A chained item that has never landed in this generation
            // grows the eligible set; re-chains of already published
            // works leave the manifest untouched.
            if fresh_chain {
                let distinct = crate::bibliography::generation::generation_distinct_published(
                    conn,
                    &generation.id,
                )
                .map_err(|error| format!("{}: {}", error.code, error.message))?;
                let manifest = distinct + created as i64;
                crate::bibliography::generation::raise_generation_manifest(
                    conn,
                    &generation.id,
                    manifest,
                )
                .map_err(|error| format!("{}: {}", error.code, error.message))?;
            }
        }
    }
    Ok(created)
}

/// E4a-WU3: chains extraction demand at sync success. For every attachment
/// of the library's live works whose file resolves locally, admits an
/// extraction task when no extraction row exists or the stored source
/// identity (mtime/bytes of the resolved file) moved. Attachments with no
/// readable file get no demand — the executor would only park them blocked.
/// Runs inside the sync-success transaction, so a committed sync never
/// loses its extraction follow-up.
///
/// P3 opened works first, then recency: attachments are walked in the same
/// work order [`admit_stale_profile_demands`] uses (recently opened works
/// first, then recency of change), then by attachment row id within one
/// work.
pub fn admit_stale_extraction_demands(
    conn: &Connection,
    library_row_id: &str,
) -> Result<usize, String> {
    let batch_id = ensure_system_batch(conn, "bibliography")?;
    // Same key the extractor resolves with: demand only chains for files
    // the executor can actually read.
    let data_dir = crate::settings::get_setting(
        conn,
        crate::bibliography::processing::ZOTERO_DATA_DIR_SETTING_KEY,
    );
    let mut attachments: Vec<(String, String)> = conn
        .prepare(
            "SELECT a.id, a.item_id FROM zotero_attachments a
             JOIN bibliographic_items i ON i.id = a.item_id
             LEFT JOIN zotero_item_tombstones t ON t.item_id = i.id
             WHERE i.library_id = ?1 AND t.item_id IS NULL
             ORDER BY (i.item_version IS NULL), i.item_version DESC, i.item_key, a.id",
        )
        .map_err(|e| format!("Failed to list attachments of {library_row_id}: {e}"))?
        .query_map([library_row_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| format!("Failed to list attachments of {library_row_id}: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to list attachments of {library_row_id}: {e}"))?;
    // P3 opened works first: the same open rank as the profile walk, applied
    // over the query's work-recency order (stable, so attachments of one
    // work keep their row order).
    let opened_rank = crate::settings::recently_opened_ranks(conn);
    attachments.sort_by_key(|(_attachment_id, item_id)| {
        opened_rank.get(item_id).copied().unwrap_or(usize::MAX)
    });
    let mut created = 0;
    for (attachment_id, _item_id) in &attachments {
        let attachment = crate::bibliography::attachment::attachment_ref_for(conn, attachment_id)
            .map_err(|error| format!("Failed to read attachment: {error}"))?
            .ok_or_else(|| {
                format!("unknown_attachment: live row {attachment_id} vanished mid-commit")
            })?;
        let path = match crate::bibliography::attachment::resolve_attachment_file(
            &attachment,
            data_dir.as_deref(),
        ) {
            crate::bibliography::attachment::AttachmentResolution::File(path) => path,
            crate::bibliography::attachment::AttachmentResolution::Unavailable { .. } => continue,
        };
        let bytes = match std::fs::metadata(&path) {
            Ok(metadata) => metadata.len() as i64,
            Err(_) => continue,
        };
        // The extractor pins the CATALOG mtime of the attachment (Zotero's
        // value, in ms) next to the file's byte length. Comparing against the
        // file system's mtime (seconds) can never match, which re-demanded
        // every extracted attachment on every sync.
        if crate::bibliography::repository::extraction_is_settled(
            conn,
            attachment_id,
            attachment.mtime,
            bytes,
        )
        .map_err(|error| {
            format!(
                "Failed to read extraction of {attachment_id}: {}: {}",
                error.code, error.message
            )
        })? {
            continue;
        }
        // A terminal OCR attempt already spent on this exact file is not
        // silently repeated (JD7-A-001): no sync may re-queue and re-pay it.
        // The owner recovers the attachment with the explicit reprocess
        // action, which shows the cost first.
        if terminal_extraction_attempt_for(conn, &attachment)? {
            continue;
        }
        // A live owner-approved reprocess task makes the admission skip the
        // attachment (`None`): its plan alone is the authorized spend and
        // nothing may keep it wanted behind a paused/cancelled user batch
        // (JD8-A-003).
        let outcome = admit_subject_or_attach(
            conn,
            &batch_id,
            "bibliography_extract",
            &TaskSubject {
                domain: "bibliography".to_string(),
                subject_kind: "attachment".to_string(),
                subject_id: attachment_id.clone(),
            },
            0,
            "",
            "",
            None,
        )?;
        if outcome.is_some_and(|outcome| outcome.created) {
            created += 1;
        }
    }
    Ok(created)
}

/// Long-lived system batches that own out-of-band work: deliberate manual
/// actions (`manual`), automatic maintenance (`repair`), and bibliography
/// library sync (`bibliography`, E2b-1). Created lazily,
/// always `running` with a complete (empty) snapshot, so admitted units flow
/// straight to the scheduler without a UI batch around them. Hidden from the
/// batch history by origin (Unidad 5 lists `user` batches).
///
/// `manual` carries the work the user explicitly requests — a clicked OCR, a
/// requested embedding — so it is interactive (priority 2, the
/// [`ensure_bibliography_sync_lane`] pattern): every demand re-raises it
/// because a cancel resets priority, and starvation aging never reaches 2.
/// The other system origins stay background; aging may promote them to high,
/// never further.
pub fn ensure_system_batch(conn: &Connection, origin: &str) -> Result<String, String> {
    if origin != "manual" && origin != "repair" && origin != "bibliography" {
        return Err(format!("invalid_selection: unknown system origin {origin}"));
    }
    ensure_system_batch_row(
        conn,
        origin,
        &format!("system-{origin}"),
        &format!("batch-system-{origin}"),
        // Manual demand is interactive and re-raised here on every demand;
        // repair/bibliography keep the background default and age to high at
        // most.
        (origin == "manual").then_some(2),
    )
}

/// Request id of the bibliography sync lane (see [`ensure_bibliography_sync_lane`]).
const BIBLIOGRAPHY_SYNC_LANE_REQUEST_ID: &str = "system-bibliography-sync";
const BIBLIOGRAPHY_SYNC_LANE_BATCH_ID: &str = "batch-system-bibliography-sync";

/// The long-lived `running` batch that carries user-requested library syncs
/// at interactive priority.
///
/// Priority belongs to a batch, and every bibliography task (the sync and the
/// thousands of derived extract/profile tasks it chains) lives in the one
/// `bibliography` system batch, which starvation aging promotes to high. A
/// sync linked only there waits behind its own backlog in id order, so a
/// manual request is also linked here: a second, tiny batch at priority 2 that
/// owns nothing but the syncs the user asked for. The claim scan finds the
/// task at that level first and never reorders anything else; the lane is
/// reopened (and re-raised, a cancel resets priority) on every demand.
fn ensure_bibliography_sync_lane(conn: &Connection) -> Result<String, String> {
    ensure_system_batch_row(
        conn,
        "bibliography",
        BIBLIOGRAPHY_SYNC_LANE_REQUEST_ID,
        BIBLIOGRAPHY_SYNC_LANE_BATCH_ID,
        Some(2),
    )
}

fn ensure_system_batch_row(
    conn: &Connection,
    origin: &str,
    request_id: &str,
    new_batch_id: &str,
    priority: Option<i64>,
) -> Result<String, String> {
    if let Some(id) = conn
        .query_row(
            "SELECT id FROM processing_batches WHERE request_id = ?1",
            [request_id],
            |row| row.get::<_, String>(0),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(format!("Failed to read system batch {origin}: {other}")),
        })?
    {
        // Demand reopens the long-lived container from a finished run and
        // from a cancel (system batches never finalize on their own — the
        // origin guard in `maybe_finalize_batch` — so a cancel parks them
        // `cancelling`): the next demand is fresh work and must flow straight
        // to the scheduler. Cancelled links and units stay final; only the
        // batch row is revived.
        conn.execute(
            "UPDATE processing_batches SET state = 'running', desired_state = 'run', finished_at = NULL WHERE id = ?1 AND state IN ('completed','completed_with_errors','cancelling','cancelled')",
            [&id],
        ).map_err(|e| format!("Failed to reopen system batch: {e}"))?;
        if let Some(priority) = priority {
            conn.execute(
                "UPDATE processing_batches SET priority = ?1 WHERE id = ?2 AND priority != ?1",
                rusqlite::params![priority, id],
            )
            .map_err(|e| format!("Failed to raise system batch {origin}: {e}"))?;
        }
        return Ok(id);
    }
    // The priority column arrives with 0046; background batches never name it.
    conn.execute(
        "INSERT INTO processing_batches
           (id, request_id, origin, state, desired_state, operations, planning_done, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'running', 'run', '[\"ocr\", \"embeddings\"]', 1, strftime('%s', 'now') * 1000, strftime('%s', 'now') * 1000)",
        rusqlite::params![new_batch_id, request_id, origin],
    )
    .map_err(|e| format!("Failed to create system batch {origin}: {e}"))?;
    if let Some(priority) = priority {
        conn.execute(
            "UPDATE processing_batches SET priority = ?1 WHERE id = ?2",
            rusqlite::params![priority, new_batch_id],
        )
        .map_err(|e| format!("Failed to raise system batch {origin}: {e}"))?;
    }
    Ok(new_batch_id.to_string())
}

/// Startup sweep for the interactive manual lane: re-raises the manual
/// system batch to priority 2 when its row already exists and is live.
///
/// Priority arrives with 0046 and backfills nothing, so an archive whose
/// `batch-system-manual` predates interactive manual priority would keep the
/// user's own pending work behind the aged background backlog until the next
/// demand re-raised it. One UPDATE on the existing row: it never mints a
/// batch, never touches a cancelled container (a cancel stays final until
/// fresh demand reopens it), and never raises anything but the manual lane.
/// Returns whether a row was raised.
pub fn raise_manual_system_batch(conn: &Connection) -> Result<bool, String> {
    let raised = conn
        .execute(
            "UPDATE processing_batches SET priority = 2
              WHERE request_id = 'system-manual' AND priority != 2
                AND state IN ('running', 'ready') AND desired_state = 'run'",
            [],
        )
        .map_err(|e| format!("Failed to raise the manual system batch: {e}"))?;
    Ok(raised > 0)
}
/// A recorded control-plane request: the durable answer to "did this
/// requestId already run, and with which parameters?". Double-clicks,
/// retries, and lost IPC responses replay against this row instead of
/// duplicating batches or retry cycles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdempotentRequest {
    pub batch_id: Option<String>,
    pub payload_hash: String,
    pub response_json: Option<String>,
}

/// Looks up a previous request by id. `None` means first sight: proceed and
/// [`record_request`] the outcome in the same flow.
pub fn find_request(
    conn: &Connection,
    request_id: &str,
) -> Result<Option<IdempotentRequest>, String> {
    conn.query_row(
        "SELECT batch_id, payload_hash, response_json FROM processing_requests WHERE request_id = ?1",
        [request_id],
        |row| {
            Ok(IdempotentRequest {
                batch_id: row.get(0)?,
                payload_hash: row.get(1)?,
                response_json: row.get(2)?,
            })
        },
    )
    .map(Some)
    .or_else(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => Ok(None),
        other => Err(format!("Failed to check request {request_id}: {other}")),
    })
}

/// Records a request outcome. The primary key rejects a second insert for
/// the same id, so concurrent duplicates serialize on this write.
#[allow(clippy::too_many_arguments)]
pub fn record_request(
    conn: &Connection,
    request_id: &str,
    action: &str,
    batch_id: Option<&str>,
    payload_hash: &str,
    response_json: &str,
    now_ms: i64,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO processing_requests (request_id, action, batch_id, payload_hash, state, response_json, created_at)
         VALUES (?1, ?2, ?3, ?4, 'applied', ?5, ?6)",
        rusqlite::params![request_id, action, batch_id, payload_hash, response_json, now_ms],
    )
    .map_err(|e| format!("Failed to record request {request_id}: {e}"))?;
    Ok(())
}
/// Puts `interrupted` units that only system batches want back to `pending`.
///
/// A user batch parks its units on a restart and waits for the person to press
/// "Reanudar". A system batch (`manual`, `repair`, `bibliography`) has no such
/// button: it is a long-lived container nobody can resume, so a unit left
/// `interrupted` there stays live forever and, being live, also swallows every
/// later demand for the same subject (single-flight attaches to it). The rule
/// is therefore ownership-based: a unit is requeued when it has at least one
/// non-cancelled link and none of them belongs to a `user` batch. A unit shared
/// with a user batch keeps waiting for that user. Only the state flips: the
/// attempt was already closed as `interrupted`, so nothing is charged to the
/// retry budget, and checkpoints stay for the next claim to replay from.
/// `only` limits the sweep to one task (a demand attaching to it).
pub fn requeue_interrupted_system_tasks(
    conn: &Connection,
    only: Option<&str>,
) -> Result<usize, String> {
    conn.execute(
        "UPDATE processing_tasks SET state = 'pending', owner_session = NULL,
           next_retry_at = NULL, updated_at = strftime('%s', 'now') * 1000
         WHERE state = 'interrupted'
           AND (?1 IS NULL OR id = ?1)
           AND EXISTS (
             SELECT 1 FROM processing_batch_tasks l
             WHERE l.task_id = processing_tasks.id AND l.request_state != 'cancelled')
           AND NOT EXISTS (
             SELECT 1 FROM processing_batch_tasks l
             JOIN processing_batches b ON b.id = l.batch_id
             WHERE l.task_id = processing_tasks.id AND l.request_state != 'cancelled'
               AND b.origin = 'user')",
        [only],
    )
    .map_err(|e| format!("Failed to requeue interrupted system units: {e}"))
}

/// Interrupts a running unit without recording a provider failure: the
/// attempt closes as interrupted and every confirmed checkpoint survives.
/// Recovery, pause, and cooperative stop all funnel through here.
pub fn interrupt_task(conn: &Connection, task_id: &str, lease_epoch: i64) -> Result<(), String> {
    let changed = conn
        .execute(
            "UPDATE processing_tasks SET state = 'interrupted', owner_session = NULL,
               updated_at = strftime('%s', 'now') * 1000
             WHERE id = ?1 AND state = 'running' AND lease_epoch = ?2",
            rusqlite::params![task_id, lease_epoch],
        )
        .map_err(|e| format!("Failed to interrupt {task_id}: {e}"))?;
    if changed == 0 {
        return Err(format!(
            "lease_lost: {task_id} is no longer owned by epoch {lease_epoch}"
        ));
    }
    close_open_attempt(conn, task_id, "interrupted")?;
    Ok(())
}

/// Batches whose snapshot still needs classification work, oldest first.
/// The tick advances a bounded page per batch so planning shares the loop
/// with execution instead of starving it on huge collections. The ones waiting
/// for another engine's pages come on top of those four: they may wait for
/// long, and must not keep the rest from being planned.
pub fn planning_batches(conn: &Connection) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare(
            "WITH planning AS (
               SELECT id, created_at, COALESCE(last_error, '') LIKE 'ocr_contract_busy%' AS waiting
                 FROM processing_batches
                WHERE state IN ('preparing', 'ready') AND planning_done = 0
                  AND desired_state != 'cancel'
             )
             SELECT id FROM planning
              WHERE waiting OR id IN (
                SELECT id FROM planning WHERE NOT waiting ORDER BY created_at, id LIMIT 4
              )
              ORDER BY created_at, id",
        )
        .map_err(|e| format!("Failed to list planning batches: {e}"))?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| format!("Failed to list planning batches: {e}"))?
        .collect::<Result<Vec<String>, _>>()
        .map_err(|e| format!("Failed to list planning batches: {e}"))?;
    drop(stmt);
    Ok(rows)
}
/// Batches that may still transition: running work, observed pauses, and
/// unfinished cancellations. The tick sweeps them for finalization.
/// True while any unit of `item_id` is still expected to change its text.
///
/// The FTS index is keyed by item, but OCR commits arrive per asset, so a
/// naive reindex per commit re-reads and re-tokenizes the item's whole text
/// once per asset — quadratic on documents with many pages. The follow-up
/// waits on this instead of on a fixed quiet window, which collapses the same
/// whether a page takes three seconds or thirty.
///
/// Settled units (succeeded, failed, skipped, cancelled) do NOT count: a
/// withdrawn or exhausted batch must release the follow-up, never strand it.
pub fn item_has_live_queue_work(conn: &Connection, item_id: &str) -> Result<bool, String> {
    let live: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM processing_tasks t
             JOIN assets a ON a.id = t.asset_id_snapshot
             WHERE a.item_id = ?1
               AND t.state IN ('pending', 'blocked', 'running', 'retry_wait', 'interrupted')",
            [item_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to count live units of {item_id}: {e}"))?;
    Ok(live > 0)
}

pub fn open_batches(conn: &Connection) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id FROM processing_batches
             WHERE state IN ('running', 'pausing', 'ready', 'cancelling') AND planning_done = 1
             ORDER BY created_at, id LIMIT 32",
        )
        .map_err(|e| format!("Failed to list open batches: {e}"))?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| format!("Failed to list open batches: {e}"))?
        .collect::<Result<Vec<String>, _>>()
        .map_err(|e| format!("Failed to list open batches: {e}"))?;
    drop(stmt);
    Ok(rows)
}
/// Cancels tasks nobody wants anymore: pending-like units with zero active
/// links go `cancelled` (attempts closed as cancelled). Running units stay
/// for the supervisor, which revokes them at a checkpoint boundary — yanking
/// a lease mid-inference would orphan provider-side work and lie about it.
/// A cancelled `bibliography_extract` keeps its checkpoints (the paid pages,
/// JD8-B-002); every other kind wipes them as before.
pub fn cancel_orphaned_tasks(conn: &Connection) -> Result<usize, String> {
    let orphans: Vec<(String, String)> = conn
        .prepare(
            "SELECT id, kind FROM processing_tasks
             WHERE state IN ('pending', 'blocked', 'retry_wait', 'interrupted')
               AND NOT EXISTS (
                 SELECT 1 FROM processing_batch_tasks l
                 WHERE l.task_id = processing_tasks.id AND l.request_state IN ('active', 'paused'))",
        )
        .map_err(|e| format!("Failed to scan orphaned tasks: {e}"))?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(|e| format!("Failed to scan orphaned tasks: {e}"))?
        .collect::<Result<_, _>>()
        .map_err(|e| format!("Failed to scan orphaned tasks: {e}"))?;
    let changed = in_savepoint(conn, || {
        let changed = conn
            .execute(
                "UPDATE processing_tasks SET state = 'cancelled', owner_session = NULL,
                   next_retry_at = NULL, updated_at = strftime('%s', 'now') * 1000
                 WHERE state IN ('pending', 'blocked', 'retry_wait', 'interrupted')
                   AND NOT EXISTS (
                     SELECT 1 FROM processing_batch_tasks l
                     WHERE l.task_id = processing_tasks.id AND l.request_state IN ('active', 'paused'))",
                [],
            )
            .map_err(|e| format!("Failed to cancel orphaned tasks: {e}"))?;
        for (id, kind) in &orphans {
            delete_checkpoints_unless_paid_extraction(conn, id, kind)?;
        }
        Ok(changed)
    })?;
    conn.execute(
        "UPDATE processing_attempts SET outcome = 'cancelled',
           finished_at = strftime('%s', 'now') * 1000
         WHERE outcome = 'open'
           AND task_id IN (SELECT id FROM processing_tasks WHERE state = 'cancelled')",
        [],
    )
    .map_err(|e| format!("Failed to close orphaned attempts: {e}"))?;
    Ok(changed)
}

/// Cancels a running unit the supervisor no longer owns the demand for
/// (commit-time `demand_lost`). The task is terminal, so its checkpoints go
/// with it — except a `bibliography_extract`, which keeps its paid pages
/// (JD8-B-002) — and the attempt closes as cancelled, never as failed.
pub fn cancel_running_task(
    conn: &Connection,
    task_id: &str,
    lease_epoch: i64,
) -> Result<(), String> {
    let changed = in_savepoint(conn, || {
        let changed = conn
            .execute(
                "UPDATE processing_tasks SET state = 'cancelled', owner_session = NULL,
                   updated_at = strftime('%s', 'now') * 1000
                 WHERE id = ?1 AND state = 'running' AND lease_epoch = ?2",
                rusqlite::params![task_id, lease_epoch],
            )
            .map_err(|e| format!("Failed to cancel running {task_id}: {e}"))?;
        if changed > 0 {
            let kind: String = conn
                .query_row(
                    "SELECT kind FROM processing_tasks WHERE id = ?1",
                    [task_id],
                    |row| row.get(0),
                )
                .map_err(|e| format!("Failed to read kind of {task_id}: {e}"))?;
            delete_checkpoints_unless_paid_extraction(conn, task_id, &kind)?;
        }
        Ok(changed)
    })?;
    if changed == 0 {
        return Err(format!(
            "lease_lost: {task_id} is no longer owned by epoch {lease_epoch}"
        ));
    }
    close_open_attempt(conn, task_id, "cancelled")?;
    Ok(())
}

/// Returns a running unit to `pending` after a non-fault stop. Checkpoints
/// remain available and no provider failure is recorded.
pub fn requeue_task(conn: &Connection, task_id: &str, lease_epoch: i64) -> Result<(), String> {
    let changed = conn
        .execute(
            "UPDATE processing_tasks SET state = 'pending', owner_session = NULL,
               next_retry_at = NULL, updated_at = strftime('%s', 'now') * 1000
             WHERE id = ?1 AND state = 'running' AND lease_epoch = ?2",
            rusqlite::params![task_id, lease_epoch],
        )
        .map_err(|e| format!("Failed to requeue {task_id}: {e}"))?;
    if changed == 0 {
        return Err(format!(
            "lease_lost: {task_id} is no longer owned by epoch {lease_epoch}"
        ));
    }
    close_open_attempt(conn, task_id, "interrupted")?;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceChangeOutcome {
    Requeued,
    Blocked,
}

/// Records an input invalidation without charging it to the provider retry
/// budget. The third invalidation in one explicit cycle blocks until resume.
pub fn record_source_change(
    conn: &Connection,
    task_id: &str,
    lease_epoch: i64,
    message: &str,
) -> Result<SourceChangeOutcome, String> {
    conn.execute_batch("SAVEPOINT processing_source_change")
        .map_err(|error| error.to_string())?;
    let result = (|| {
        let count: i64 = conn
            .query_row(
                "SELECT source_invalidation_count FROM processing_tasks
                 WHERE id = ?1 AND state = 'running' AND lease_epoch = ?2",
                rusqlite::params![task_id, lease_epoch],
                |row| row.get(0),
            )
            .map_err(|_| {
                format!("lease_lost: {task_id} is no longer owned by epoch {lease_epoch}")
            })?;
        let next = count + 1;
        let blocked = next >= 3;
        conn.execute(
            "UPDATE processing_tasks SET state = ?1, outcome = ?2,
               source_invalidation_count = ?3, last_error_code = ?2,
               last_error_message = ?4, owner_session = NULL, next_retry_at = NULL,
               updated_at = strftime('%s', 'now') * 1000
             WHERE id = ?5 AND state = 'running' AND lease_epoch = ?6",
            rusqlite::params![
                if blocked { "blocked" } else { "pending" },
                if blocked {
                    "source_unstable"
                } else {
                    "source_changed"
                },
                next,
                message,
                task_id,
                lease_epoch,
            ],
        )
        .map_err(|error| format!("Failed to record source change for {task_id}: {error}"))?;
        conn.execute(
            "UPDATE processing_attempts SET outcome = 'interrupted',
               finished_at = strftime('%s', 'now') * 1000,
               error_code = 'source_changed', error_message = ?1
             WHERE task_id = ?2 AND outcome = 'open'",
            rusqlite::params![message, task_id],
        )
        .map_err(|error| format!("Failed to close invalidated attempt for {task_id}: {error}"))?;
        Ok(if blocked {
            SourceChangeOutcome::Blocked
        } else {
            SourceChangeOutcome::Requeued
        })
    })();
    match result {
        Ok(outcome) => {
            conn.execute_batch("RELEASE processing_source_change")
                .map_err(|error| error.to_string())?;
            Ok(outcome)
        }
        Err(error) => {
            let _ = conn.execute_batch(
                "ROLLBACK TO processing_source_change; RELEASE processing_source_change",
            );
            Err(error)
        }
    }
}

/// The configuration blocks that bulk Retry can reopen, also counted in the
/// batch snapshot so the button and the command agree.
const BULK_RETRY_CONFIGURATION_BLOCK: &str = "t.state = 'blocked'
    AND t.last_error_code IN ('configuration_required', 'configuration_required_ocr',
                              'configuration_required_ocrl',
                              'configuration_required_embedding')";

/// Opens a new retry cycle over the failed and configuration-blocked units of
/// one batch (or one failed `task_id`) without losing their history.
/// Reopened units with a live prerequisite wait in `blocked`; the rest go
/// back to `pending`. Dependencies that died with the unit
/// ride along one level — retrying an embedding without its OCR would just
/// fail the same way again. Cancelled units are never resurrected here.
pub fn retry_failed(
    conn: &Connection,
    batch_id: &str,
    task_id: Option<&str>,
) -> Result<usize, String> {
    let batch_state: String = conn
        .query_row(
            "SELECT state FROM processing_batches WHERE id = ?1",
            [batch_id],
            |row| row.get(0),
        )
        .map_err(|error| format!("invalid_selection: unknown batch {batch_id}: {error}"))?;
    if matches!(batch_state.as_str(), "cancelling" | "cancelled") {
        return Err(format!(
            "invalid_transition: cannot retry tasks while batch {batch_id} is {batch_state}"
        ));
    }
    let mut targets: Vec<(String, Option<String>)> = Vec::new();
    if let Some(single) = task_id {
        let row: Option<(String, Option<String>)> = conn
            .query_row(
                "SELECT t.state, l.dependency_task_id
                 FROM processing_tasks t
                 JOIN processing_batch_tasks l ON l.task_id = t.id
                 WHERE l.batch_id = ?1 AND t.id = ?2",
                rusqlite::params![batch_id, single],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map(Some)
            .or_else(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Ok(None),
                other => Err(format!("Failed to read {single} in {batch_id}: {other}")),
            })?;
        match row {
            Some((state, dependency)) if state == "failed" => {
                targets.push((single.to_string(), dependency))
            }
            Some((state, _)) => {
                return Err(format!(
                    "invalid_transition: {single} is {state}, not failed"
                ))
            }
            None => {
                return Err(format!(
                    "invalid_selection: {single} is not part of {batch_id}"
                ))
            }
        }
    } else {
        let mut stmt = conn
            .prepare(
                &format!(
                    "SELECT t.id, l.dependency_task_id
                     FROM processing_tasks t
                     JOIN processing_batch_tasks l ON l.task_id = t.id
                     WHERE l.batch_id = ?1 AND (t.state = 'failed' OR ({BULK_RETRY_CONFIGURATION_BLOCK}))"
                ),
            )
            .map_err(|e| format!("Failed to list failed units of {batch_id}: {e}"))?;
        targets = stmt
            .query_map([batch_id], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(|e| format!("Failed to list failed units of {batch_id}: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Failed to list failed units of {batch_id}: {e}"))?;
    }
    // Pull in the failed dependencies of the selected units (one level).
    let mut extra = Vec::new();
    for (_, dependency) in &targets {
        if let Some(dep) = dependency {
            let dep_state: Option<String> = conn
                .query_row(
                    "SELECT state FROM processing_tasks WHERE id = ?1",
                    [dep],
                    |row| row.get(0),
                )
                .map(Some)
                .or_else(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => Ok(None),
                    other => Err(format!("Failed to read dependency {dep}: {other}")),
                })?;
            if dep_state.as_deref() == Some("failed") {
                extra.push((dep.clone(), None));
            }
        }
    }
    targets.extend(extra);
    in_savepoint(conn, || {
        // The batch keeps observing retried units.
        for (id, _) in &targets {
            conn.execute(
                "UPDATE processing_batch_tasks SET request_state = 'active'
                 WHERE batch_id = ?1 AND task_id = ?2",
                rusqlite::params![batch_id, id],
            )
            .map_err(|e| format!("Failed to reactivate {id} in {batch_id}: {e}"))?;
        }
        let reopen = format!(
            "UPDATE processing_tasks AS t SET state = 'pending', outcome = '', retry_cycle = retry_cycle + 1,
               retry_count = 0, source_invalidation_count = 0, next_retry_at = NULL,
               last_error_code = NULL, last_error_message = NULL,
               owner_session = NULL, updated_at = strftime('%s', 'now') * 1000
             WHERE id = ?1 AND (state = 'failed' OR (?2 AND ({BULK_RETRY_CONFIGURATION_BLOCK})))"
        );
        let mut reopened = Vec::new();
        for (id, _) in &targets {
            let changed = conn
                .execute(&reopen, rusqlite::params![id, task_id.is_none()])
                .map_err(|e| format!("Failed to reopen {id}: {e}"))?;
            if changed != 0 {
                reopened.push(id);
            }
        }
        // All selected prerequisites are reopened now. Inspect every link of
        // the physical task, just as claiming does, not only this batch's link.
        for id in &reopened {
            conn.execute(
                "UPDATE processing_tasks SET state = 'blocked'
                 WHERE id = ?1 AND state = 'pending' AND EXISTS (
                     SELECT 1 FROM processing_batch_tasks l
                     JOIN processing_tasks d ON d.id = l.dependency_task_id
                     WHERE l.task_id = ?1
                       AND d.state IN ('pending', 'running', 'retry_wait', 'blocked', 'interrupted')
                 )",
                [id.as_str()],
            )
            .map_err(|e| format!("Failed to restore dependency wait for {id}: {e}"))?;
        }
        conn.execute(
            "UPDATE processing_batches SET revision = revision + 1, updated_at = strftime('%s', 'now') * 1000,
               state = CASE WHEN state = 'completed_with_errors' THEN 'ready' ELSE state END,
               desired_state = CASE WHEN state = 'completed_with_errors' THEN 'run' ELSE desired_state END,
               finished_at = NULL WHERE id = ?1",
            [batch_id],
        )
        .map_err(|e| format!("Failed to bump revision of {batch_id}: {e}"))?;
        Ok(reopened.len())
    })
}

/// Parks queued units whose pinned contract no longer matches the effective
/// one. Configuration drift blocks with `configuration_changed` — it never
/// fails units, and running units keep their pinned contract until commit,
/// which re-checks (see `commit_success_with`).
pub fn reconcile_contracts(conn: &Connection) -> Result<usize, String> {
    let current = super::eligibility::resolve_effective_embedding_contract(conn)?.hash;
    let changed = conn
        .execute(
            "UPDATE processing_tasks SET state = 'blocked', outcome = 'configuration_changed',
               last_error_code = 'configuration_changed',
               last_error_message = 'the effective embedding contract changed while this task waited; resume with the current configuration to re-evaluate',
               updated_at = strftime('%s', 'now') * 1000
             WHERE kind = 'embedding' AND state IN ('pending', 'retry_wait') AND contract_hash != ?1 AND contract_hash != ('force:' || ?1)",
            [current],
        )
        .map_err(|e| format!("Failed to reconcile contracts: {e}"))?;
    Ok(changed as usize)
}

/// Advances preparation by up to `max_pages` classification pages, then
/// promotes batches whose snapshot is complete: `preparing` with a running
/// demand becomes `ready`, and `ready` with completed planning becomes
/// `running` (recording `started_at`). Returns true when this batch needs no
/// more planning.
pub fn advance_planning(
    conn: &Connection,
    batch_id: &str,
    max_pages: usize,
    page_size: usize,
) -> Result<bool, String> {
    for _ in 0..max_pages.max(1) {
        if classify_batch_page(conn, batch_id, page_size)?.done {
            break;
        }
    }
    promote_batches(conn)?;
    let done: i64 = conn
        .query_row(
            "SELECT planning_done FROM processing_batches WHERE id = ?1",
            [batch_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to read planning of {batch_id}: {e}"))?;
    Ok(done == 1)
}

fn promote_batches(conn: &Connection) -> Result<(), String> {
    promote_prepared_batches(conn)?;
    promote_ready_batches(conn)?;
    observe_paused_batches(conn)?;
    Ok(())
}

fn promote_prepared_batches(conn: &Connection) -> Result<(), String> {
    conn.execute(
        "UPDATE processing_batches SET state = 'ready', updated_at = strftime('%s', 'now') * 1000
         WHERE state = 'preparing' AND planning_done = 1 AND desired_state != 'cancel'",
        [],
    )
    .map_err(|e| format!("Failed to promote ready batches: {e}"))?;
    Ok(())
}

/// Moves planned batches into execution. The tick calls this on every pass
/// (not only while planning advances) so a resumed `ready` batch reaches
/// `running` without waiting for new planning work.
pub fn promote_ready_batches(conn: &Connection) -> Result<(), String> {
    conn.execute(
        "UPDATE processing_batches SET state = 'running', started_at = COALESCE(started_at, strftime('%s', 'now') * 1000),
           updated_at = strftime('%s', 'now') * 1000
         WHERE state = 'ready' AND planning_done = 1 AND desired_state = 'run'",
        [],
    )
    .map_err(|e| format!("Failed to promote running batches: {e}"))?;
    Ok(())
}

fn observe_paused_batches(conn: &Connection) -> Result<(), String> {
    // A paused batch whose units all drained is observed as paused.
    conn.execute(
        "UPDATE processing_batches SET state = 'paused', updated_at = strftime('%s', 'now') * 1000
         WHERE state = 'pausing' AND desired_state = 'pause'
           AND NOT EXISTS (
             SELECT 1 FROM processing_batch_tasks l
             JOIN processing_tasks t ON t.id = l.task_id
             WHERE l.batch_id = processing_batches.id AND t.state = 'running')",
        [],
    )
    .map_err(|e| format!("Failed to observe paused batches: {e}"))?;
    Ok(())
}

/// Finalizes batches with nothing left to run: planning complete and no
/// linked unit still pending, blocked, running, waiting, or interrupted.
/// `completed` when every observed unit settled cleanly, `completed_with_errors`
/// when any linked unit failed, `cancelled` when the intent was withdrawn.
/// Returns true when the batch transitioned.
pub fn maybe_finalize_batch(conn: &Connection, batch_id: &str) -> Result<bool, String> {
    let row: Option<(String, String, i64)> = conn
        .query_row(
            "SELECT state, desired_state, planning_done FROM processing_batches WHERE id = ?1",
            [batch_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(format!("Failed to read {batch_id}: {other}")),
        })?;
    let Some((state, desired, planning_done)) = row else {
        return Err(format!("invalid_selection: unknown batch {batch_id}"));
    };
    let origin: String = conn
        .query_row(
            "SELECT origin FROM processing_batches WHERE id = ?1",
            [batch_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to read batch origin: {e}"))?;
    if origin != "user" {
        return Ok(false);
    }
    if desired == "pause" {
        observe_paused_batches(conn)?;
        return Ok(false);
    }
    // A cancelled batch never needs a complete snapshot: withdrawing demand
    // is final on its own. Every other path waits for planning to finish so
    // "completed" always covers the whole frozen scope.
    let needs_planning = desired != "cancel" && state != "cancelling";
    if !["running", "pausing", "cancelling", "ready"].contains(&state.as_str())
        || (needs_planning && planning_done != 1)
    {
        return Ok(false);
    }
    let open: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM processing_batch_tasks l
             JOIN processing_tasks t ON t.id = l.task_id
             WHERE l.batch_id = ?1 AND l.request_state != 'cancelled'
               AND t.state IN ('pending', 'blocked', 'running', 'retry_wait', 'interrupted')",
            [batch_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to count open units of {batch_id}: {e}"))?;
    if open > 0 {
        return Ok(false);
    }
    let failed: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM processing_batch_tasks l
             JOIN processing_tasks t ON t.id = l.task_id
             WHERE l.batch_id = ?1 AND l.request_state != 'cancelled' AND t.state = 'failed'",
            [batch_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to count failed units of {batch_id}: {e}"))?;
    let terminal = if desired == "cancel" || state == "cancelling" {
        "cancelled"
    } else if failed > 0 {
        "completed_with_errors"
    } else {
        "completed"
    };
    conn.execute(
        "UPDATE processing_batches SET state = ?1, finished_at = strftime('%s', 'now') * 1000,
           updated_at = strftime('%s', 'now') * 1000 WHERE id = ?2",
        rusqlite::params![terminal, batch_id],
    )
    .map_err(|e| format!("Failed to finalize {batch_id}: {e}"))?;
    Ok(true)
}
/// Durable snapshot of one batch: desired vs. observed state, planning
/// progress, and unit counters derived from the tables — never from events.
#[derive(Debug, Clone)]
pub struct BatchSnapshot {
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
    /// What planning decided for each member (`admitted`, `already_done`,
    /// `unsupported_type`, `parent_has_pages`, `unclassified`, ...), by name.
    pub members_by_classification: Vec<(String, i64)>,
    /// Sum of linked OCR/embedding tasks' durable, checkpoint-backed units.
    /// Bibliography page counts are incompatible with remote item totals and
    /// are deliberately excluded.
    pub progress_done: i64,
    /// Sum of positive OCR/embedding task totals. `None` means no compatible
    /// linked task has declared a total yet.
    pub progress_total: Option<i64>,
    /// Compatible tasks without totals plus every task whose units are not
    /// compatible with the OCR/embedding aggregate.
    pub progress_unknown_tasks: i64,
    /// Blocked tasks eligible for bulk Retry; excludes prerequisite waits.
    pub configuration_blocked_tasks: i64,
    /// Whether pages of this batch are still to be read with the shared OCRL
    /// engine: as planned, or as it would be planned now.
    pub needs_shared_ocr_engine: bool,
    pub tasks_by_state: Vec<(String, i64)>,
    pub tasks_by_kind: Vec<(String, i64)>,
    pub collections: Vec<(String, String)>,
}

fn needs_shared_ocr_engine(
    conn: &Connection,
    batch_id: &str,
    planning_done: bool,
    desired_state: &str,
) -> Result<bool, String> {
    let unread: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM processing_batch_tasks l
             JOIN processing_tasks t ON t.id = l.task_id
             WHERE l.batch_id = ?1 AND l.kind = 'ocr' AND l.request_state != 'cancelled'
               AND t.contract_hash = ?2
               AND t.state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled'))",
            rusqlite::params![batch_id, super::ocr::OCR_TINY_CONTRACT],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to read the OCR engine of {batch_id}: {e}"))?;
    if unread || planning_done || desired_state == "cancel" {
        return Ok(unread);
    }
    let ops = batch_operations(conn, batch_id)?;
    Ok(ops.ocr && batch_ocr_mode(conn, batch_id, &ops)? == super::ocr::OCR_TINY_MODE)
}

/// Reads one batch snapshot in short consistent reads. Callers display
/// `revision` and send it back as `expected_revision` on control calls.
// The tuple mirrors the SELECT's column list, position for position, so the
// destructuring below reads against the query. A named type would put a layer
// between the two and is the thing most likely to drift from the SQL.
#[allow(clippy::type_complexity)]
pub fn read_batch_snapshot(conn: &Connection, batch_id: &str) -> Result<BatchSnapshot, String> {
    let row: Option<(
        String, String, String, String, String, String, i64, i64, i64, i64, i64,
        Option<i64>, Option<i64>, Option<String>, i64,
    )> = conn
        .query_row(
            "SELECT id, request_id, origin, state, desired_state, operations, planning_cursor,
                    planning_done, revision, created_at, updated_at, started_at, finished_at, last_error, priority
             FROM processing_batches WHERE id = ?1",
            [batch_id],
            |row| {
                Ok((
                    row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?,
                    row.get(5)?, row.get(6)?, row.get(7)?, row.get(8)?, row.get(9)?,
                    row.get(10)?, row.get(11)?, row.get(12)?, row.get(13)?, row.get(14)?,
                ))
            },
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(format!("Failed to read batch {batch_id}: {other}")),
        })?;
    let Some(batch) = row else {
        return Err(format!("invalid_selection: unknown batch {batch_id}"));
    };
    let operations: Vec<String> = serde_json::from_str(&batch.5).unwrap_or_default();
    let members_total: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM processing_batch_members WHERE batch_id = ?1",
            [batch_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to count members of {batch_id}: {e}"))?;
    let members_classified: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM processing_batch_members WHERE batch_id = ?1 AND classification != 'unclassified'",
            [batch_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to count classified members of {batch_id}: {e}"))?;
    let (progress_done, progress_total, progress_unknown_tasks, configuration_blocked_tasks) = conn
        .query_row(
            &format!(
                "SELECT COALESCE(SUM(CASE
                                        WHEN t.kind IN ('ocr', 'embedding', 'preprocess') THEN t.progress_done
                                        ELSE 0
                                      END), 0),
                        SUM(CASE
                              WHEN t.kind IN ('ocr', 'embedding', 'preprocess') AND t.progress_total > 0
                                THEN t.progress_total
                            END),
                        COUNT(CASE
                                WHEN t.kind NOT IN ('ocr', 'embedding', 'preprocess') OR t.progress_total <= 0
                                  THEN 1
                              END),
                        COUNT(CASE WHEN {BULK_RETRY_CONFIGURATION_BLOCK} THEN 1 END)
                 FROM processing_batch_tasks l
                 JOIN processing_tasks t ON t.id = l.task_id
                 WHERE l.batch_id = ?1"
            ),
            [batch_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .map_err(|e| format!("Failed to aggregate progress of {batch_id}: {e}"))?;
    let needs_shared_ocr_engine = needs_shared_ocr_engine(conn, batch_id, batch.7 == 1, &batch.4)?;
    let mut states = conn
        .prepare(
            "SELECT t.state, COUNT(*) FROM processing_batch_tasks l
             JOIN processing_tasks t ON t.id = l.task_id
             WHERE l.batch_id = ?1 GROUP BY t.state ORDER BY t.state",
        )
        .map_err(|e| format!("Failed to count units of {batch_id}: {e}"))?;
    let tasks_by_state = states
        .query_map([batch_id], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(|e| format!("Failed to count units of {batch_id}: {e}"))?
        .collect::<Result<Vec<(String, i64)>, _>>()
        .map_err(|e| format!("Failed to count units of {batch_id}: {e}"))?;
    let mut kinds = conn
        .prepare(
            "SELECT t.kind, COUNT(*) FROM processing_batch_tasks l
             JOIN processing_tasks t ON t.id = l.task_id
             WHERE l.batch_id = ?1 GROUP BY t.kind ORDER BY t.kind",
        )
        .map_err(|e| format!("Failed to count kinds of {batch_id}: {e}"))?;
    let tasks_by_kind = kinds
        .query_map([batch_id], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(|e| format!("Failed to count kinds of {batch_id}: {e}"))?
        .collect::<Result<Vec<(String, i64)>, _>>()
        .map_err(|e| format!("Failed to count kinds of {batch_id}: {e}"))?;
    let mut classes = conn
        .prepare(
            "SELECT classification, COUNT(*) FROM processing_batch_members
             WHERE batch_id = ?1 GROUP BY classification ORDER BY classification",
        )
        .map_err(|e| format!("Failed to count classifications of {batch_id}: {e}"))?;
    let members_by_classification = classes
        .query_map([batch_id], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(|e| format!("Failed to count classifications of {batch_id}: {e}"))?
        .collect::<Result<Vec<(String, i64)>, _>>()
        .map_err(|e| format!("Failed to count classifications of {batch_id}: {e}"))?;
    let mut cols = conn
        .prepare(
            "SELECT collection_id_snapshot, name_snapshot FROM processing_batch_collections
             WHERE batch_id = ?1 ORDER BY name_snapshot",
        )
        .map_err(|e| format!("Failed to read collections of {batch_id}: {e}"))?;
    let collections = cols
        .query_map([batch_id], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(|e| format!("Failed to read collections of {batch_id}: {e}"))?
        .collect::<Result<Vec<(String, String)>, _>>()
        .map_err(|e| format!("Failed to read collections of {batch_id}: {e}"))?;
    Ok(BatchSnapshot {
        id: batch.0,
        request_id: batch.1,
        origin: batch.2,
        state: batch.3,
        desired_state: batch.4,
        operations,
        planning_cursor: batch.6,
        planning_done: batch.7 == 1,
        revision: batch.8,
        priority: batch.14,
        created_at: batch.9,
        updated_at: batch.10,
        started_at: batch.11,
        finished_at: batch.12,
        last_error: batch.13,
        members_total,
        members_classified,
        members_by_classification,
        progress_done,
        progress_total,
        progress_unknown_tasks,
        configuration_blocked_tasks,
        needs_shared_ocr_engine,
        tasks_by_state,
        tasks_by_kind,
        collections,
    })
}

/// One row of the batch history list.
#[derive(Debug, Clone)]
pub struct BatchSummary {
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

/// Newest-first batch history with keyset pagination over
/// `(created_at, id)`. `limit` clamps to 1..=200; the cursor is the last row
/// of the previous page. Returns the rows plus the cursor for the next page.
// The tuple mirrors the SELECT's column list, position for position, so the
// destructuring below reads against the query. A named type would put a layer
// between the two and is the thing most likely to drift from the SQL.
#[allow(clippy::type_complexity)]
pub fn list_batches(
    conn: &Connection,
    states: Option<&[String]>,
    after: Option<(i64, String)>,
    limit: usize,
) -> Result<(Vec<BatchSummary>, Option<(i64, String)>), String> {
    let limit = limit.clamp(1, 200) as i64;
    let state_list = states.map(|list| {
        list.iter()
            .map(|state| format!("'{state}'"))
            .collect::<Vec<_>>()
            .join(", ")
    });
    // States come from our own state machine vocabulary; anything else
    // matches nothing instead of touching SQL structure.
    let allowed = [
        "preparing",
        "ready",
        "running",
        "pausing",
        "paused",
        "cancelling",
        "cancelled",
        "interrupted",
        "completed",
        "completed_with_errors",
    ];
    if let Some(list) = states {
        for state in list {
            if !allowed.contains(&state.as_str()) {
                return Err(format!("invalid_selection: unknown batch state {state}"));
            }
        }
    }
    let mut sql = String::from(
        "SELECT id, state, desired_state, operations, revision, priority, created_at, updated_at FROM processing_batches",
    );
    // The listings are the user's own work. `manual` and `repair` containers
    // are always running by construction and never finalize, so listing them
    // puts a permanent row in "active" that no control can move.
    // A draft discarded before it ever started did no work: it is not part
    // of the person's history.
    let mut clauses = vec![
        "origin = 'user'".to_string(),
        "NOT (state = 'cancelled' AND started_at IS NULL)".to_string(),
    ];
    if let Some(list) = state_list {
        if !list.is_empty() {
            clauses.push(format!("state IN ({list})"));
        }
    }
    // Keyset parameters are bound, never interpolated.
    let (after_created, after_id) = after.map(|(c, i)| (c.to_string(), i)).unzip();
    if after_created.is_some() {
        clauses.push("(created_at, id) < (?1, ?2)".to_string());
    }
    if !clauses.is_empty() {
        sql.push_str(" WHERE ");
        sql.push_str(&clauses.join(" AND "));
    }
    sql.push_str(" ORDER BY created_at DESC, id DESC LIMIT ?3");
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("Failed to list batches: {e}"))?;
    let rows = stmt
        .query_map(
            rusqlite::params![
                after_created.unwrap_or_else(|| "99999999999999".to_string()),
                after_id.unwrap_or_default(),
                limit + 1
            ],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, i64>(7)?,
                ))
            },
        )
        .map_err(|e| format!("Failed to list batches: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to list batches: {e}"))?;
    let has_more = rows.len() > limit as usize;
    let mut summaries = Vec::new();
    for (id, state, desired, operations, revision, priority, created, updated) in
        rows.into_iter().take(limit as usize)
    {
        let operations: Vec<String> = serde_json::from_str(&operations).unwrap_or_default();
        let (active, failed_units, succeeded_units) = conn
            .query_row(
                "SELECT COUNT(*) FILTER (WHERE t.state IN ('pending', 'blocked', 'running', 'retry_wait', 'interrupted')),
                        COUNT(*) FILTER (WHERE t.state = 'failed'),
                        COUNT(*) FILTER (WHERE t.state = 'succeeded')
                 FROM processing_batch_tasks l
                 JOIN processing_tasks t ON t.id = l.task_id
                 WHERE l.batch_id = ?1",
                [&id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(|e| format!("Failed to count units of {id}: {e}"))?;
        summaries.push(BatchSummary {
            id,
            state,
            desired_state: desired,
            operations,
            revision,
            priority,
            created_at: created,
            updated_at: updated,
            active_units: active,
            failed_units,
            succeeded_units,
        });
    }
    let next = if has_more {
        summaries
            .last()
            .map(|last| (last.created_at, last.id.clone()))
    } else {
        None
    };
    Ok((summaries, next))
}

fn read_bibliography_progress(
    conn: &Connection,
    task_id: &str,
    kind: &str,
    domain: &str,
    subject_kind: &str,
) -> Result<(Option<i64>, Option<i64>), String> {
    if kind != "bibliography_sync" || domain != "bibliography" || subject_kind != "library" {
        return Ok((None, None));
    }

    // A terminal receipt is task-scoped and authoritative. While work is in
    // flight, each page checkpoint carries the same confirmed next cursor and
    // optional remote total that were committed with the catalog page. Reading
    // those existing records avoids a second progress store and, unlike a join
    // by library id, cannot attach a newer reconciliation run to an old task.
    let receipt: Option<String> = conn
        .query_row(
            "SELECT result_receipt_json FROM processing_tasks WHERE id = ?1",
            [task_id],
            |row| row.get(0),
        )
        .map_err(|error| format!("Failed to read bibliography receipt of {task_id}: {error}"))?;
    if let Some(receipt) = receipt {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&receipt) {
            if let Some(items_seen) = value.get("itemsSeen").and_then(|value| value.as_i64()) {
                let remote_total = value.get("remoteTotal").and_then(|value| value.as_i64());
                return Ok((Some(items_seen), remote_total));
            }
        }
    }

    let mut checkpoints = conn
        .prepare(
            "SELECT c.unit_key, c.payload, c.payload_checksum
             FROM processing_checkpoints c
             JOIN processing_tasks t ON t.id = c.task_id
             WHERE c.task_id = ?1
               AND c.input_fingerprint = t.input_fingerprint
               AND c.contract_hash = t.contract_hash
             ORDER BY c.created_at DESC, c.rowid DESC",
        )
        .map_err(|error| {
            format!("Failed to read bibliography checkpoints of {task_id}: {error}")
        })?;
    let records = checkpoints
        .query_map([task_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|error| {
            format!("Failed to read bibliography checkpoints of {task_id}: {error}")
        })?;
    let mut items_seen = None;
    let mut remote_total = None;
    for record in records {
        let (unit_key, payload, checksum) = record.map_err(|error| {
            format!("Failed to read bibliography checkpoint of {task_id}: {error}")
        })?;
        let first_page = unit_key == "page:0";
        if hex::encode(Sha256::digest(payload.as_bytes())) == checksum {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&payload) {
                if items_seen.is_none() {
                    items_seen = value.get("next_start").and_then(|value| value.as_i64());
                }
                if remote_total.is_none() {
                    remote_total = value.get("total").and_then(|value| value.as_i64());
                }
            }
        }
        // `page:0` is overwritten when a retry restarts enumeration. Older
        // higher-page keys can remain, so never fill an unknown total across
        // that boundary.
        if first_page || (items_seen.is_some() && remote_total.is_some()) {
            break;
        }
    }
    Ok((items_seen, remote_total))
}

/// One unit row of a batch detail view. Result payloads and full attempt
/// histories stay behind `read_task_detail` — list pages never haul them.
/// E2a-3 carries the subject identity alongside the legacy `asset_id`
/// snapshot (documentary `subject_id` mirrors it); old readers ignore the
/// new columns.
#[derive(Debug, Clone)]
pub struct TaskDocument {
    pub asset_path: String,
    pub page_number: Option<i64>,
    pub item_id: String,
    pub item_title: String,
    pub collection_id: String,
    pub collection_name: String,
}

#[derive(Debug, Clone)]
pub struct TaskSummary {
    pub document: Option<TaskDocument>,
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
    /// Confirmed bibliography item cursor derived from this task's existing
    /// receipt/checkpoints. Both fields are `None` for non-bibliography tasks
    /// or before a run exists; `remote_total=None` with `items_seen=Some(_)`
    /// is an honest unknown total, not zero work.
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

/// Stable `task_id`-ordered unit pages for one batch (default 50, max 200).
/// `after_task_id` walks forward from a cursor; `offset` skips a fixed number
/// of rows from the start of the same ordering. They answer different
/// questions — "the next page after this one" and "page 7" — and both are
/// stable because the order is the task id, which never changes. A caller
/// paging by number passes `offset` and leaves the cursor empty.
pub fn list_tasks(
    conn: &Connection,
    batch_id: &str,
    state_filter: Option<&str>,
    kind_filter: Option<&str>,
    after_task_id: Option<&str>,
    limit: usize,
    offset: usize,
) -> Result<(Vec<TaskSummary>, Option<String>), String> {
    let limit = limit.clamp(1, 200) as i64;
    let offset = offset as i64;
    if let Some(state) = state_filter {
        if ![
            "pending",
            "blocked",
            "running",
            "retry_wait",
            "interrupted",
            "succeeded",
            "failed",
            "skipped",
            "cancelled",
        ]
        .contains(&state)
        {
            return Err(format!("invalid_selection: unknown task state {state}"));
        }
    }
    if let Some(kind) = kind_filter {
        if !matches!(
            kind,
            "ocr"
                | "embedding"
                | "ner"
                | "triples"
                | "schema_extract"
                | "ocr_correction"
                | "summary"
        ) {
            return Err(format!("invalid_selection: unknown task kind {kind}"));
        }
    }
    let mut sql = String::from(
        "SELECT t.id, t.kind, t.asset_id_snapshot, t.domain, t.subject_kind, t.subject_id,
                t.state, t.stage, t.progress_done, t.progress_total,
                t.outcome, t.attempt_count, t.retry_cycle, t.next_retry_at, t.last_error_code,
                t.last_error_message, t.updated_at, l.request_state, l.dependency_task_id,
                a.path, a.page_number, i.id, i.title, c.id, c.name
         FROM processing_batch_tasks l JOIN processing_tasks t ON t.id = l.task_id
         LEFT JOIN assets a ON t.subject_kind = 'asset' AND a.id = t.subject_id
         LEFT JOIN items i ON i.id = a.item_id
         LEFT JOIN collections c ON c.id = i.collection_id
         WHERE l.batch_id = ?1",
    );
    if state_filter.is_some() {
        sql.push_str(" AND t.state = ?2");
    }
    if kind_filter.is_some() {
        sql.push_str(" AND t.kind = ?3");
    }
    // `limit + 1` is how the cursor is found: one row past the page says there
    // is a next one. OFFSET applies before LIMIT, so the probe row costs
    // nothing extra to skip.
    sql.push_str(" AND t.id > ?4 ORDER BY t.id LIMIT ?5 OFFSET ?6");
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("Failed to list units of {batch_id}: {e}"))?;
    let mut rows = stmt
        .query_map(
            rusqlite::params![
                batch_id,
                state_filter.unwrap_or(""),
                kind_filter.unwrap_or(""),
                after_task_id.unwrap_or(""),
                limit + 1,
                offset
            ],
            |row| {
                let document = match (
                    row.get::<_, Option<String>>(19)?,
                    row.get::<_, Option<String>>(21)?,
                    row.get::<_, Option<String>>(23)?,
                ) {
                    (Some(asset_path), Some(item_id), Some(collection_id)) => Some(TaskDocument {
                        asset_path,
                        page_number: row.get(20)?,
                        item_id,
                        item_title: row.get(22)?,
                        collection_id,
                        collection_name: row.get(24)?,
                    }),
                    _ => None,
                };
                Ok(TaskSummary {
                    document,
                    task_id: row.get(0)?,
                    kind: row.get(1)?,
                    asset_id: row.get(2)?,
                    domain: row.get(3)?,
                    subject_kind: row.get(4)?,
                    subject_id: row.get(5)?,
                    state: row.get(6)?,
                    stage: row.get(7)?,
                    progress_done: row.get(8)?,
                    progress_total: row.get(9)?,
                    items_seen: None,
                    remote_total: None,
                    outcome: row.get(10)?,
                    attempt_count: row.get(11)?,
                    retry_cycle: row.get(12)?,
                    next_retry_at: row.get(13)?,
                    error_code: row.get(14)?,
                    error_message: row.get(15)?,
                    updated_at: row.get(16)?,
                    request_state: row.get(17)?,
                    dependency_task_id: row.get(18)?,
                })
            },
        )
        .map_err(|e| format!("Failed to list units of {batch_id}: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to list units of {batch_id}: {e}"))?;
    for task in &mut rows {
        (task.items_seen, task.remote_total) = read_bibliography_progress(
            conn,
            &task.task_id,
            &task.kind,
            &task.domain,
            &task.subject_kind,
        )?;
    }
    let next = rows
        .get(limit as usize)
        .map(|_| rows[(limit as usize) - 1].task_id.clone());
    Ok((rows.into_iter().take(limit as usize).collect(), next))
}

/// Full detail of one unit: summary, checkpoint aggregates, newest-first
/// attempt history, and the batches sharing the physical task.
#[derive(Debug, Clone)]
pub struct TaskAttemptView {
    pub attempt_number: i64,
    pub lease_epoch: i64,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub outcome: String,
    pub retryable: bool,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone)]
pub struct TaskDetail {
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
    pub checkpoints: Vec<(String, String, i64)>,
    pub attempts: Vec<TaskAttemptView>,
    pub shared_with_batches: Vec<String>,
}

// The tuple mirrors the SELECT's column list, position for position, so the
// destructuring below reads against the query. A named type would put a layer
// between the two and is the thing most likely to drift from the SQL.
#[allow(clippy::type_complexity)]
pub fn read_task_detail(
    conn: &Connection,
    batch_id: &str,
    task_id: &str,
    attempt_limit: usize,
) -> Result<TaskDetail, String> {
    let link: Option<(String,)> = conn
        .query_row(
            "SELECT request_state FROM processing_batch_tasks WHERE batch_id = ?1 AND task_id = ?2",
            rusqlite::params![batch_id, task_id],
            |row| Ok((row.get(0)?,)),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(format!(
                "Failed to read link {task_id} in {batch_id}: {other}"
            )),
        })?;
    if link.is_none() {
        return Err(format!(
            "invalid_selection: {task_id} is not part of {batch_id}"
        ));
    }
    let task: Option<(
        String, String, String, String, String, String, String, i64, i64, String, i64, i64,
        Option<i64>, Option<String>, Option<String>, i64,
    )> = conn
        .query_row(
            "SELECT kind, asset_id_snapshot, domain, subject_kind, subject_id, state, stage,
                    progress_done, progress_total, outcome,
                    attempt_count, retry_cycle, next_retry_at, last_error_code, last_error_message, updated_at
             FROM processing_tasks WHERE id = ?1",
            [task_id],
            |row| {
                Ok((
                    row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?,
                    row.get(5)?, row.get(6)?, row.get(7)?, row.get(8)?, row.get(9)?,
                    row.get(10)?, row.get(11)?, row.get(12)?, row.get(13)?, row.get(14)?,
                    row.get(15)?,
                ))
            },
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(format!("Failed to read task {task_id}: {other}")),
        })?;
    let Some(task) = task else {
        return Err(format!("invalid_selection: unknown task {task_id}"));
    };
    let (items_seen, remote_total) =
        read_bibliography_progress(conn, task_id, &task.0, &task.2, &task.3)?;
    let mut cps = conn
        .prepare(
            "SELECT unit_key, payload_checksum, created_at FROM processing_checkpoints
             WHERE task_id = ?1 ORDER BY unit_key",
        )
        .map_err(|e| format!("Failed to read checkpoints of {task_id}: {e}"))?;
    let checkpoints = cps
        .query_map([task_id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .map_err(|e| format!("Failed to read checkpoints of {task_id}: {e}"))?
        .collect::<Result<Vec<(String, String, i64)>, _>>()
        .map_err(|e| format!("Failed to read checkpoints of {task_id}: {e}"))?;
    let attempt_limit = attempt_limit.clamp(1, 100) as i64;
    let mut ats = conn
        .prepare(
            "SELECT attempt_number, lease_epoch, started_at, finished_at, outcome, retryable, error_code, error_message
             FROM processing_attempts WHERE task_id = ?1 ORDER BY attempt_number DESC LIMIT ?2",
        )
        .map_err(|e| format!("Failed to read attempts of {task_id}: {e}"))?;
    let attempts = ats
        .query_map(rusqlite::params![task_id, attempt_limit], |row| {
            Ok(TaskAttemptView {
                attempt_number: row.get(0)?,
                lease_epoch: row.get(1)?,
                started_at: row.get(2)?,
                finished_at: row.get(3)?,
                outcome: row.get(4)?,
                retryable: row.get::<_, i64>(5)? == 1,
                error_code: row.get(6)?,
                error_message: row.get(7)?,
            })
        })
        .map_err(|e| format!("Failed to read attempts of {task_id}: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read attempts of {task_id}: {e}"))?;
    let mut shared = conn
        .prepare("SELECT batch_id FROM processing_batch_tasks WHERE task_id = ?1 ORDER BY batch_id")
        .map_err(|e| format!("Failed to read sharers of {task_id}: {e}"))?;
    let shared_with_batches = shared
        .query_map([task_id], |row| row.get(0))
        .map_err(|e| format!("Failed to read sharers of {task_id}: {e}"))?
        .collect::<Result<Vec<String>, _>>()
        .map_err(|e| format!("Failed to read sharers of {task_id}: {e}"))?;
    Ok(TaskDetail {
        task_id: task_id.to_string(),
        kind: task.0,
        asset_id: task.1,
        domain: task.2,
        subject_kind: task.3,
        subject_id: task.4,
        state: task.5,
        stage: task.6,
        progress_done: task.7,
        progress_total: task.8,
        items_seen,
        remote_total,
        outcome: task.9,
        attempt_count: task.10,
        retry_cycle: task.11,
        next_retry_at: task.12,
        error_code: task.13,
        error_message: task.14,
        checkpoints,
        attempts,
        shared_with_batches,
    })
}
/// Wall-clock milliseconds. Passed in by callers so tests control time.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

/// Diagnostic lease horizon. Elapsed time alone never grants takeover;
/// recovery requires exclusive OS ownership and increments the fencing epoch.
pub const LEASE_TTL_MS: i64 = 60_000;
const SCHEDULER_HEARTBEAT_KEY: &str = "scheduler_heartbeat";

/// Records this supervisor as alive. Called every tick; a single UPSERT on
/// a dedicated key, never inside a long transaction.
pub fn write_scheduler_heartbeat(
    conn: &Connection,
    session_id: &str,
    now_ms: i64,
) -> Result<(), String> {
    conn.execute(
        &format!(
            "INSERT INTO processing_meta (key, value) VALUES ('{SCHEDULER_HEARTBEAT_KEY}', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value"
        ),
        [format!("{session_id}|{now_ms}")],
    )
    .map_err(|e| format!("Failed to write scheduler heartbeat: {e}"))?;
    Ok(())
}

/// Retry delays within one cycle (1 initial + 2 retries): 5 s, then 30 s,
/// each with ±20% jitter applied by the caller. Pure function, pinned by test.
pub fn retry_delay_ms(retry_count_in_cycle: i64) -> i64 {
    match retry_count_in_cycle {
        0 => 5_000,
        1 => 30_000,
        _ => 30_000,
    }
}

fn retry_delay_with_jitter_ms(task_id: &str, attempt_number: i64, retry_count: i64) -> i64 {
    jitter_ms(task_id, attempt_number, retry_delay_ms(retry_count))
}

fn rate_limited_delay_with_jitter_ms(task_id: &str, attempt_number: i64, retry_count: i64) -> i64 {
    jitter_ms(task_id, attempt_number, rate_limited_delay_ms(retry_count))
}

fn jitter_ms(task_id: &str, attempt_number: i64, base: i64) -> i64 {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in task_id
        .as_bytes()
        .iter()
        .copied()
        .chain(attempt_number.to_le_bytes())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let permille = (hash % 401) as i64 - 200;
    base + (base * permille / 1_000)
}

fn provider_retry_after_ms(message: &str) -> Option<i64> {
    let (_, suffix) = message.split_once("[retry_after_ms=")?;
    let raw = suffix.split_once(']')?.0;
    raw.parse::<i64>().ok().filter(|delay| *delay >= 0)
}

/// Maximum attempts per retry cycle before a task goes terminally failed.
pub const MAX_ATTEMPTS_PER_CYCLE: i64 = 3;

/// Error code of a provider throttle (HTTP 429). It is the one retryable
/// failure that never exhausts the cycle: a rate limit says "later", not
/// "no", so the task keeps parking in `retry_wait` with a growing delay until
/// the provider lets it through. Credential and request errors stay terminal
/// or blocked, and plain outages (5xx, timeouts) keep the cycle cap.
pub const RATE_LIMITED_CODE: &str = "provider_rate_limited";

/// Delay before the next try of a throttled task: 15 s doubling per retry up
/// to 10 minutes, so a sustained limit is probed gently instead of hammered.
pub fn rate_limited_delay_ms(retry_count: i64) -> i64 {
    const FIRST_MS: i64 = 15_000;
    const CEILING_MS: i64 = 600_000;
    (FIRST_MS << retry_count.clamp(0, 6)).min(CEILING_MS)
}

/// A task under exclusive ownership of one supervisor thread.
/// E2a-3 carries the subject identity read at claim time: corpus/asset
/// rows populate `domain`/`subject_kind`/`subject_id` from the task row
/// (documentary `subject_id` mirrors `asset_id`); bibliography/library
/// rows (E2b-2) carry their own subject identity the same way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimedTask {
    pub task_id: String,
    pub kind: String,
    pub asset_id: String,
    pub domain: String,
    pub subject_kind: String,
    pub subject_id: String,
    pub input_revision: i64,
    pub input_fingerprint: String,
    pub contract_hash: String,
    pub lease_epoch: i64,
    pub attempt_number: i64,
}

/// Repairs dependency waits at startup. The terminal trigger normally settles
/// blocked dependents; older retries could leave them pending behind a failed
/// dependency, where neither the trigger nor the claim could reach them.
pub fn settle_blocked_dependents(conn: &Connection) -> Result<usize, String> {
    let rows = conn
        .prepare(&format!(
            "SELECT l.task_id, l.dependency_task_id, d.state
                 FROM processing_batch_tasks l
                 JOIN processing_tasks t ON t.id = l.task_id
                 JOIN processing_tasks d ON d.id = l.dependency_task_id
                 WHERE (t.state = 'blocked' AND d.state IN ('succeeded', 'skipped')
                        AND ({LLM_CONFIGURATION_BLOCK}) IS NOT TRUE)
                    OR (t.state IN ('blocked', 'pending') AND d.state IN ('failed', 'cancelled'))"
        ))
        .map_err(|e| format!("Failed to scan blocked dependents: {e}"))?
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| format!("Failed to scan blocked dependents: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to scan blocked dependents: {e}"))?;
    let mut settled = 0;
    for (task_id, dep_id, dep_state) in rows {
        // A skipped dependency is satisfied: the unit behind it revalidates its
        // own input at claim and skips itself if the source is gone.
        if dep_state == "succeeded" || dep_state == "skipped" {
            settled += conn
                .execute(
                    "UPDATE processing_tasks SET state = 'pending', stage = '', updated_at = strftime('%s', 'now') * 1000
                     WHERE id = ?1 AND state = 'blocked'",
                    [&task_id],
                )
                .map_err(|e| format!("Failed to unblock {task_id}: {e}"))?;
        } else if dep_state == "failed" || dep_state == "cancelled" {
            // Claiming requires all links' prerequisites to be satisfied.
            let changed = conn
                .execute(
                    "UPDATE processing_tasks SET state = 'failed', outcome = 'dependency_failed',
                       last_error_code = 'dependency_failed',
                       last_error_message = ?2, updated_at = strftime('%s', 'now') * 1000
                     WHERE id = ?1 AND state IN ('blocked', 'pending')",
                    rusqlite::params![task_id, format!("dependency {dep_id} ended as {dep_state}")],
                )
                .map_err(|e| format!("Failed to fail dependent {task_id}: {e}"))?;
            if changed != 0 {
                close_open_attempt(conn, &task_id, "failed")?;
                settled += changed;
            }
        }
    }
    Ok(settled)
}

/// Requeues the units the embedding engine parked on its configuration
/// (corpus embeddings and bibliography profiles) once that engine can
/// initialize from the current settings. The whole
/// `configuration_required…` family is resumed — the legacy
/// `configuration_required` code rows recorded before the subcodes existed,
/// `configuration_required_embedding` (no usable provider/engine) and
/// `configuration_required_embedding_contract` (the effective contract
/// changed under the task) — while every other block reason keeps its own
/// resume path. Returns how many were requeued; with the configuration still
/// invalid it touches nothing, so callers may invoke it on every settings
/// change and at startup without spinning.
pub fn resume_embedding_configuration_blocked(conn: &Connection) -> Result<usize, String> {
    if crate::nlp::embeddings::config_from_settings(conn).is_err() {
        return Ok(0);
    }
    conn.execute(
        "UPDATE processing_tasks SET state = 'pending', outcome = '', owner_session = NULL,
           next_retry_at = NULL, last_error_code = NULL, last_error_message = NULL,
           updated_at = strftime('%s', 'now') * 1000
         WHERE state = 'blocked'
           AND last_error_code IN ('configuration_required',
                                  'configuration_required_embedding',
                                  'configuration_required_embedding_contract')
           AND kind IN ('embedding', 'bibliography_profile')",
        [],
    )
    .map_err(|e| format!("Failed to resume configuration-blocked units: {e}"))
}

/// Requeues the corpus embedding units parked `configuration_changed` (the
/// effective contract changed while they waited) or `source_unstable`, under
/// the CURRENT contract. The pin is what makes it stick: a unit set back to
/// pending with its old contract is parked again by the next
/// `reconcile_contracts`, and nothing else re-pins one. A forced re-embed
/// keeps its `force:` intent. Works across every batch, the hidden system
/// ones included, which no batch control can reach.
///
/// Never called automatically: the current contract may be a paid provider,
/// so the user's explicit resume is the consent. Returns how many units were
/// requeued.
pub fn resume_paused_embeddings(conn: &Connection) -> Result<usize, String> {
    let effective = super::eligibility::resolve_effective_embedding_contract(conn)?.hash;
    conn.execute_batch("BEGIN IMMEDIATE")
        .map_err(|e| format!("Failed to begin resuming paused embeddings: {e}"))?;
    let resumed = (|| -> Result<usize, String> {
        conn.execute(
            "UPDATE processing_batch_tasks SET request_state = 'active'
             WHERE request_state = 'paused'
               AND task_id IN (SELECT id FROM processing_tasks
                                WHERE kind = 'embedding' AND domain = 'corpus'
                                  AND state = 'blocked'
                                  AND outcome IN ('configuration_changed', 'source_unstable'))",
            [],
        )
        .map_err(|e| format!("Failed to reactivate paused embedding links: {e}"))?;
        conn.execute(
            "UPDATE processing_tasks SET state = 'pending', outcome = '',
               contract_hash = CASE WHEN contract_hash LIKE 'force:%'
                                    THEN 'force:' || ?1 ELSE ?1 END,
               owner_session = NULL, next_retry_at = NULL,
               last_error_code = NULL, last_error_message = NULL,
               source_invalidation_count = 0,
               retry_cycle = retry_cycle + 1, retry_count = 0,
               updated_at = strftime('%s', 'now') * 1000
             WHERE kind = 'embedding' AND domain = 'corpus' AND state = 'blocked'
               AND outcome IN ('configuration_changed', 'source_unstable')",
            [&effective],
        )
        .map_err(|e| format!("Failed to resume paused embeddings: {e}"))
    })();
    match resumed {
        Ok(count) => {
            conn.execute_batch("COMMIT")
                .map_err(|e| format!("Failed to commit resumed embeddings: {e}"))?;
            Ok(count)
        }
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

/// Requeues the units the OCR engine parked on its configuration (corpus
/// OCR and bibliography extractions) once the selected OCR engine can
/// initialize from the current settings: every unit parked
/// `configuration_required_ocr`, plus the legacy plain
/// `configuration_required` rows of OCR work (`ocr`/`bibliography_extract`)
/// whose recorded message carries the executor's stable `configuration:`
/// prefix. Embedding blocks and contract-change blocks keep their own
/// resume paths — this never touches them. Bibliography extractions follow
/// the library's own engine ([`resume_library_ocr_blocked`]). Returns how many
/// were requeued; with the configuration still invalid it touches nothing, so
/// callers may invoke it on every settings change without spinning.
pub fn resume_ocr_configuration_blocked(conn: &Connection) -> Result<usize, String> {
    if crate::ocr::ensure_selected_cloud_key(conn).is_err() {
        return Ok(0);
    }
    let resumed = requeue_blocked(
        conn,
        &format!("kind <> 'bibliography_extract' AND {OCR_CONFIGURATION_BLOCKED}"),
    )?;
    Ok(resumed + resume_library_ocr_blocked(conn)?)
}

/// Requeues the bibliography extractions an OCR engine parked, whatever they
/// were waiting for, once the engine the library reads with now can run: GLM-OCR
/// has a key, the shared OCRL engine its package, v5 needs nothing. For a saved
/// key or engine choice, and for Pro at startup. Returns how many were
/// requeued.
pub fn resume_library_ocr_blocked(conn: &Connection) -> Result<usize, String> {
    // The engine may have to check 70 MB: only when something waits.
    if !any_task(conn, &library_ocr_blocked())? || !LibraryOcrEngine::of_archive(conn).can_run(conn)
    {
        return Ok(0);
    }
    requeue_blocked(conn, &library_ocr_blocked())
}

/// Requeues the units that wait for the shared OCRL engine's package, and only
/// those. For a caller that has just checked the package is installed. Returns
/// how many were requeued.
pub fn resume_ocrl_package_blocked(conn: &Connection) -> Result<usize, String> {
    requeue_blocked(conn, &ocrl_package_blocked(conn))
}

/// Whether any unit waits for the shared OCRL engine's package.
pub fn has_ocrl_package_blocked(conn: &Connection) -> Result<bool, String> {
    any_task(conn, &ocrl_package_blocked(conn))
}

/// The units the package wakes: the corpus OCR parked for it and, when the
/// library reads with the shared engine, every extraction an OCR engine
/// parked. One that waited for a key before the user changed the engine now
/// waits for the package.
fn ocrl_package_blocked(conn: &Connection) -> String {
    let corpus = format!("kind <> 'bibliography_extract' AND {OCRL_PACKAGE_BLOCKED}");
    match LibraryOcrEngine::chosen(conn, || true) {
        LibraryOcrEngine::Shared => format!("({corpus}) OR ({})", library_ocr_blocked()),
        _ => corpus,
    }
}

/// A bibliography extraction an OCR engine parked on its settings.
fn library_ocr_blocked() -> String {
    format!(
        "kind = 'bibliography_extract'
           AND (({OCR_CONFIGURATION_BLOCKED})
                OR (state = 'blocked' AND last_error_code = 'configuration_required_ocrl'))"
    )
}

fn any_task(conn: &Connection, condition: &str) -> Result<bool, String> {
    conn.query_row(
        &format!("SELECT EXISTS(SELECT 1 FROM processing_tasks WHERE {condition})"),
        [],
        |row| row.get(0),
    )
    .map_err(|e| format!("Failed to look for blocked OCR units: {e}"))
}

fn requeue_blocked(conn: &Connection, condition: &str) -> Result<usize, String> {
    conn.execute(
        &format!("UPDATE processing_tasks SET {REQUEUE_BLOCKED_SET} WHERE {condition}"),
        [],
    )
    .map_err(|e| format!("Failed to resume blocked OCR units: {e}"))
}

/// A unit parked because the shared OCRL engine's package was missing or
/// damaged. Builds before `configuration_required_ocrl` stored the plain OCR
/// code: there the contract tells it apart.
const OCRL_PACKAGE_BLOCKED: &str = "state = 'blocked'
           AND (last_error_code = 'configuration_required_ocrl'
                OR (last_error_code = 'configuration_required_ocr'
                    AND kind = 'ocr' AND contract_hash = 'ocr:v6_tiny'))";

/// What a resumed blocked unit is reset to.
const REQUEUE_BLOCKED_SET: &str = "state = 'pending', outcome = '', owner_session = NULL,
           next_retry_at = NULL, last_error_code = NULL, last_error_message = NULL,
           updated_at = strftime('%s', 'now') * 1000";

/// A unit an OCR engine parked on its settings (shared by the settings-change
/// resume and the manual retry, so the two cannot drift).
const OCR_CONFIGURATION_BLOCKED: &str = "state = 'blocked'
           AND (last_error_code = 'configuration_required_ocr'
                OR (last_error_code = 'configuration_required'
                    AND kind IN ('ocr', 'bibliography_extract')
                    AND last_error_message LIKE 'configuration:%'))";

/// A person asking for the OCR again is the retry (audit 1.8.1, item 8): the
/// unit an earlier configuration failure parked goes back to `pending`, so
/// it runs now instead of waiting for a settings change that may never come
/// (the cause can be a missing file the app itself repairs). If the
/// configuration is still wrong it fails again at once and says so. Returns
/// whether the task was requeued; any other state is left alone.
pub fn requeue_ocr_configuration_blocked_task(
    conn: &Connection,
    task_id: &str,
) -> Result<bool, String> {
    conn.execute(
        &format!(
            "UPDATE processing_tasks SET {REQUEUE_BLOCKED_SET}
             WHERE id = ?1 AND (({OCR_CONFIGURATION_BLOCKED}) OR ({OCRL_PACKAGE_BLOCKED}))"
        ),
        [task_id],
    )
    .map(|changed| changed > 0)
    .map_err(|e| format!("Failed to requeue OCR task {task_id}: {e}"))
}

// Older versions used the embedding-specific code for some LLM errors.
// Startup's dependency repair leaves these blocks to the configuration gate.
const LLM_CONFIGURATION_BLOCK: &str =
    "t.kind IN ('ner', 'ocr_correction', 'triples', 'summary', 'schema_extract')
    AND t.last_error_code IN ('configuration_required', 'configuration_required_embedding')";

/// Requeues configuration-blocked LLM units once the configured chain can
/// run. As at claim time, every link's prerequisite must be satisfied.
/// Returns how many were requeued; invalid configuration touches nothing.
pub fn resume_llm_configuration_blocked(conn: &Connection) -> Result<usize, String> {
    if !crate::nlp::ner_configuration_ready(conn) {
        return Ok(0);
    }
    let has_batch_links: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'processing_batch_tasks')",
            [],
            |row| row.get(0),
        )
        .unwrap_or(false);
    let sql = if has_batch_links {
        format!(
            "UPDATE processing_tasks AS t SET {REQUEUE_BLOCKED_SET}
             WHERE t.state = 'blocked' AND {LLM_CONFIGURATION_BLOCK}
               AND NOT EXISTS (
                   SELECT 1 FROM processing_batch_tasks l
                   JOIN processing_tasks d ON d.id = l.dependency_task_id
                   WHERE l.task_id = t.id AND d.state NOT IN ('succeeded', 'skipped')
               )"
        )
    } else {
        format!(
            "UPDATE processing_tasks AS t SET {REQUEUE_BLOCKED_SET}
             WHERE t.state = 'blocked' AND {LLM_CONFIGURATION_BLOCK}"
        )
    };
    conn.execute(&sql, [])
        .map_err(|e| format!("Failed to resume LLM configuration-blocked units: {e}"))
}

pub use resume_llm_configuration_blocked as resume_ner_configuration_blocked;

fn close_open_attempt(conn: &Connection, task_id: &str, outcome: &str) -> Result<(), String> {
    conn.execute(
        "UPDATE processing_attempts SET outcome = ?1, finished_at = strftime('%s', 'now') * 1000
         WHERE task_id = ?2 AND outcome = 'open'",
        rusqlite::params![outcome, task_id],
    )
    .map_err(|e| format!("Failed to close attempt of {task_id}: {e}"))?;
    Ok(())
}

/// A raised priority level whose running batches actively link fewer units
/// than this is scanned from its batches (cost bounded by the links); a
/// larger one takes the state-index walk. The count itself stops here.
const CLAIM_LEVEL_DRIVER_LINKS: i64 = 5_000;

/// One claim-scan row: id, kind, asset snapshot, domain, subject kind,
/// subject id, contract hash, lease epoch.
type ClaimCandidate = (String, String, String, String, String, String, String, i64);

/// What one claim pass found.
#[derive(Debug)]
pub enum ClaimStep {
    /// Nothing runnable right now.
    Idle,
    /// A unit is now running under the caller's session.
    Claimed(ClaimedTask),
    /// The claim closed a unit as `skipped` without calling any motor (its
    /// input was already satisfied, or there is nothing to compute). Whoever
    /// asked for it still waits for an answer.
    Skipped(SkippedClaim),
}

/// A unit the claim closed as `skipped`, with the outcome it recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedClaim {
    pub task_id: String,
    pub kind: String,
    pub asset_id: String,
    pub outcome: String,
}

/// [`claim_next_step`] for callers that only run claimed units.
pub fn claim_next(
    conn: &Connection,
    session_id: &str,
    kinds: &[&str],
    now_ms: i64,
) -> Result<Option<ClaimedTask>, String> {
    Ok(match claim_next_step(conn, session_id, kinds, now_ms)? {
        ClaimStep::Claimed(task) => Some(task),
        ClaimStep::Idle | ClaimStep::Skipped(_) => None,
    })
}

/// After the revalidation declined a unit: a `skipped` close is reported to
/// the caller; any other transition (blocked, cancelled) is not a skip.
fn claim_closed_without_motor(
    conn: &Connection,
    task_id: &str,
    kind: &str,
    asset_id: &str,
) -> Result<ClaimStep, String> {
    use rusqlite::OptionalExtension as _;
    let closed = conn
        .query_row(
            "SELECT outcome FROM processing_tasks WHERE id = ?1 AND state = 'skipped'",
            [task_id],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()
        .map_err(|e| format!("Failed to read the close of {task_id}: {e}"))?;
    Ok(match closed {
        Some(outcome) => ClaimStep::Skipped(SkippedClaim {
            task_id: task_id.to_string(),
            kind: kind.to_string(),
            asset_id: asset_id.to_string(),
            outcome: outcome.unwrap_or_default(),
        }),
        None => ClaimStep::Idle,
    })
}

/// Claims the next runnable task for `session_id`: BEGIN IMMEDIATE, pick the oldest runnable unit with an actively-wanted batch,
/// revalidate its input (admission data may be stale), CAS it to `running`
/// with a fresh fencing epoch, open an attempt, COMMIT — all before any
/// compute starts. Returns [`ClaimStep::Idle`] when no unit is runnable. `kinds` lists
/// the operations this supervisor can execute (`ocr`, `embedding`, and
/// since E2b-2 `bibliography_sync`); anything else stays queued.
pub fn claim_next_step(
    conn: &Connection,
    session_id: &str,
    kinds: &[&str],
    now_ms: i64,
) -> Result<ClaimStep, String> {
    if kinds.is_empty() {
        return Ok(ClaimStep::Idle);
    }
    for kind in kinds {
        if *kind != "ocr"
            && *kind != "embedding"
            && *kind != "ner"
            && *kind != "triples"
            && *kind != "schema_extract"
            && *kind != "ocr_correction"
            && *kind != "summary"
            && *kind != "preprocess"
            && *kind != "bibliography_sync"
            && *kind != "bibliography_profile"
            && *kind != "bibliography_extract"
        {
            return Err(format!("unknown task kind: {kind}"));
        }
    }
    let kind_list = kinds
        .iter()
        .map(|kind| format!("'{kind}'"))
        .collect::<Vec<_>>()
        .join(", ");
    // E2a-3/E2b-2 domain dispatch: the scan admits every claim arm by its
    // full subject identity — corpus/asset for ocr/embedding, and one
    // bibliography subject per bibliographic kind. A bibliography row of any
    // other shape matches no arm and stays queued forever.
    let runnable = format!(
        "t.kind IN ({kind_list})
         AND (
               (t.domain = 'corpus' AND t.subject_kind = 'asset')
               OR (t.domain = 'bibliography' AND t.subject_kind = 'library'
                   AND t.kind = 'bibliography_sync')
               OR (t.domain = 'bibliography' AND t.subject_kind = 'item'
                   AND t.kind = 'bibliography_profile')
               OR (t.domain = 'bibliography' AND t.subject_kind = 'attachment'
                   AND t.kind = 'bibliography_extract')
             )
         AND EXISTS (
               SELECT 1 FROM processing_batch_tasks l
               JOIN processing_batches b ON b.id = l.batch_id
               WHERE l.task_id = t.id AND l.request_state = 'active'
                 AND b.state = 'running' AND b.desired_state = 'run')
         AND NOT EXISTS (
               SELECT 1 FROM processing_batch_tasks l2
               WHERE l2.task_id = t.id AND l2.dependency_task_id IS NOT NULL
                 AND (SELECT state FROM processing_tasks d WHERE d.id = l2.dependency_task_id) NOT IN ('succeeded', 'skipped'))"
    );
    conn.execute_batch("BEGIN IMMEDIATE")
        .map_err(|e| format!("Failed to begin claim: {e}"))?;
    let claimed = (|| -> Result<ClaimStep, String> {
        use rusqlite::OptionalExtension as _;
        // The scan walks the claim arms in priority order (E2c-WU3): every
        // priority above background held by a running batch first, highest
        // first, then the background walk. Within a level the oldest unit
        // (smallest id) wins. A unit's level is the highest priority among the
        // running batches that actively want it; a unit with a higher level is
        // runnable at every lower level too, but it is always found at its own
        // level first, so a level only ever returns units of that level.
        //
        // Cost (0038): the background walk is one branch per state, each
        // walking its own index in id order and stopping at the first runnable
        // unit — a single `pending OR retry_wait` filter gathered and sorted
        // every pending unit on each claim (1.2 s per claim at 200k pages). A
        // raised level holding few links is driven from its batches; one
        // holding many (an aged backlog) takes the same state walk, filtered
        // to units linked to that level.
        let map_candidate = |row: &rusqlite::Row<'_>| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, i64>(7)?,
            ))
        };
        let columns = "t.id, t.kind, t.asset_id_snapshot, t.domain, t.subject_kind, t.subject_id,
                       t.contract_hash, t.lease_epoch";
        // P3 "profiles first": each scan takes exactly the unit the current
        // order picks (smallest id within the level) — except when that unit
        // is a `bibliography_extract` and a `bibliography_profile` is
        // runnable at the same level. Then the extract waits behind the
        // profile: the semantic index lands before the passage layer. Every
        // other pair keeps today's order byte-identical (corpus ocr/embedding
        // untouched); only the profile/extract pair swaps. The kind-filtered
        // re-scan keeps each query on its `ORDER BY t.id LIMIT 1` index walk,
        // so the common case still costs exactly one scan.
        let profile_kind_filter = " AND t.kind = 'bibliography_profile'";
        let state_walk = |kind_filter: &str, level_filter: &str| {
            format!(
                "SELECT * FROM (
                   SELECT * FROM (
                     SELECT {columns}
                     FROM processing_tasks t
                     WHERE t.state = 'pending' AND {runnable}{level_filter}{kind_filter}
                     ORDER BY t.id LIMIT 1)
                   UNION ALL
                   SELECT * FROM (
                     SELECT {columns}
                     FROM processing_tasks t
                     WHERE t.state = 'retry_wait' AND t.next_retry_at IS NOT NULL AND t.next_retry_at <= ?1
                       AND {runnable}{level_filter}{kind_filter}
                     ORDER BY t.id LIMIT 1))
                 ORDER BY id LIMIT 1"
            )
        };
        let driven_walk = |kind_filter: &str| {
            format!(
                "SELECT {columns}
                 FROM processing_batches pb
                 JOIN processing_batch_tasks pl ON pl.batch_id = pb.id
                 JOIN processing_tasks t ON t.id = pl.task_id
                 WHERE pb.priority = ?2 AND pb.state = 'running' AND pb.desired_state = 'run'
                   AND pl.request_state = 'active'
                   AND (t.state = 'pending'
                        OR (t.state = 'retry_wait' AND t.next_retry_at IS NOT NULL AND t.next_retry_at <= ?1))
                   AND {runnable}{kind_filter}
                 ORDER BY t.id LIMIT 1"
            )
        };
        let prefer_profile = |sql_general: &str,
                              sql_profile: &str,
                              params: &[&dyn rusqlite::ToSql]|
         -> Result<Option<ClaimCandidate>, String> {
            let general = conn
                .query_row(sql_general, params, map_candidate)
                .optional()
                .map_err(|e| format!("Failed to scan runnable tasks: {e}"))?;
            if !matches!(&general, Some(candidate) if candidate.1 == "bibliography_extract") {
                return Ok(general);
            }
            let profile = conn
                .query_row(sql_profile, params, map_candidate)
                .optional()
                .map_err(|e| format!("Failed to scan runnable tasks: {e}"))?;
            Ok(profile.or(general))
        };
        let raised_levels: Vec<i64> = {
            let mut stmt = conn
                .prepare(
                    "SELECT DISTINCT priority FROM processing_batches
                     WHERE priority > 0 AND state = 'running' AND desired_state = 'run'
                     ORDER BY priority DESC",
                )
                .map_err(|e| format!("Failed to read batch priorities: {e}"))?;
            let rows = stmt
                .query_map([], |row| row.get::<_, i64>(0))
                .map_err(|e| format!("Failed to read batch priorities: {e}"))?;
            rows.collect::<Result<_, _>>()
                .map_err(|e| format!("Failed to read batch priorities: {e}"))?
        };
        let mut candidate: Option<ClaimCandidate> = None;
        for level in raised_levels {
            let links: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM (
                       SELECT 1 FROM processing_batches pb
                       JOIN processing_batch_tasks pl ON pl.batch_id = pb.id
                       WHERE pb.priority = ?1 AND pb.state = 'running' AND pb.desired_state = 'run'
                         AND pl.request_state = 'active'
                       LIMIT ?2)",
                    rusqlite::params![level, CLAIM_LEVEL_DRIVER_LINKS],
                    |row| row.get(0),
                )
                .map_err(|e| format!("Failed to size priority level {level}: {e}"))?;
            let level_filter = "
                     AND EXISTS (
                           SELECT 1 FROM processing_batch_tasks pl
                           JOIN processing_batches pb ON pb.id = pl.batch_id
                           WHERE pl.task_id = t.id AND pl.request_state = 'active'
                             AND pb.priority = ?2 AND pb.state = 'running' AND pb.desired_state = 'run')";
            let (sql_general, sql_profile) = if links < CLAIM_LEVEL_DRIVER_LINKS {
                (driven_walk(""), driven_walk(profile_kind_filter))
            } else {
                (
                    state_walk("", level_filter),
                    state_walk(profile_kind_filter, level_filter),
                )
            };
            let params: Vec<&dyn rusqlite::ToSql> = vec![&now_ms, &level];
            candidate = prefer_profile(&sql_general, &sql_profile, &params)?;
            if candidate.is_some() {
                break;
            }
        }
        if candidate.is_none() {
            let params: Vec<&dyn rusqlite::ToSql> = vec![&now_ms];
            candidate = prefer_profile(
                &state_walk("", ""),
                &state_walk(profile_kind_filter, ""),
                &params,
            )?;
        }
        let Some((task_id, kind, asset_id, domain, subject_kind, subject_id, contract_hash, epoch)) =
            candidate
        else {
            return Ok(ClaimStep::Idle);
        };
        // Defensive depth: unreachable while the scan filters by the full
        // subject identity, but a row outside the two admitted arms must
        // fail honestly here — before any mutation — rather than fall
        // through to a foreign validator.
        if !((domain == "corpus" && subject_kind == "asset")
            || (domain == "bibliography"
                && subject_kind == "library"
                && kind == "bibliography_sync")
            || (domain == "bibliography"
                && subject_kind == "item"
                && kind == "bibliography_profile")
            || (domain == "bibliography"
                && subject_kind == "attachment"
                && kind == "bibliography_extract"))
        {
            return Err(format!(
                "unsupported_subject: task {task_id} domain='{domain}' subject_kind='{subject_kind}' kind='{kind}' is not claimable (corpus/asset for ocr/embedding, bibliography/library for bibliography_sync, bibliography/item for bibliography_profile, bibliography/attachment for bibliography_extract)"
            ));
        }
        // The world may have moved between admission and this claim: refresh
        // the pinned input, or skip the unit without ever calling a motor.
        let validated =
            validate_claim_input(conn, &task_id, &domain, &kind, &asset_id, &contract_hash)?;
        let Some((input_revision, input_fingerprint)) = validated else {
            return claim_closed_without_motor(conn, &task_id, &kind, &asset_id);
        };
        conn.execute(
            "UPDATE processing_tasks SET input_revision = ?1, input_fingerprint = ?2 WHERE id = ?3",
            rusqlite::params![input_revision, input_fingerprint, task_id],
        )
        .map_err(|e| format!("Failed to refresh input of {task_id}: {e}"))?;
        let changed = conn
            .execute(
                "UPDATE processing_tasks
                 SET state = 'running', owner_session = ?1, lease_epoch = lease_epoch + 1,
                     heartbeat_at = ?2, lease_expires_at = ?3, attempt_count = attempt_count + 1,
                     updated_at = ?2
                 WHERE id = ?4 AND state IN ('pending', 'retry_wait') AND lease_epoch = ?5",
                rusqlite::params![session_id, now_ms, now_ms + LEASE_TTL_MS, task_id, epoch],
            )
            .map_err(|e| format!("Failed to claim {task_id}: {e}"))?;
        if changed == 0 {
            // Lost a race with another supervisor: back off, do not compute.
            return Ok(ClaimStep::Idle);
        }
        let attempt_number: i64 = conn
            .query_row(
                "SELECT attempt_count FROM processing_tasks WHERE id = ?1",
                [&task_id],
                |row| row.get(0),
            )
            .map_err(|e| format!("Failed to read attempt of {task_id}: {e}"))?;
        conn.execute(
            "INSERT INTO processing_attempts (task_id, attempt_number, lease_epoch, started_at, outcome)
             VALUES (?1, ?2, ?3, ?4, 'open')",
            rusqlite::params![task_id, attempt_number, epoch + 1, now_ms],
        )
        .map_err(|e| format!("Failed to open attempt of {task_id}: {e}"))?;
        Ok(ClaimStep::Claimed(ClaimedTask {
            task_id,
            kind,
            asset_id,
            domain,
            subject_kind,
            subject_id,
            input_revision,
            input_fingerprint,
            contract_hash,
            lease_epoch: epoch + 1,
            attempt_number,
        }))
    })();
    match claimed {
        Ok(task) => {
            conn.execute_batch("COMMIT")
                .map_err(|e| format!("Failed to commit claim: {e}"))?;
            Ok(task)
        }
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

/// Revalidates one candidate inside the claim transaction. Returns the fresh
/// `(revision, fingerprint)` to pin, or `None` after transitioning the task
/// to a terminal-or-blocked state that needs no motor call.
///
/// Domain dispatch: the `corpus` arm is the pre-E2b logic byte-identical
/// (assets row, eligibility, fingerprint/contract pinning); the
/// `bibliography` arm (E2b-2) re-proves the internal `zotero_libraries` row
/// and re-pins the admission terms; any other domain rejects honestly with
/// `unsupported_subject` before any mutation.
fn validate_claim_input(
    conn: &Connection,
    task_id: &str,
    domain: &str,
    kind: &str,
    asset_id: &str,
    contract_hash: &str,
) -> Result<Option<(i64, String)>, String> {
    match domain {
        "corpus" => validate_corpus_claim_input(conn, task_id, kind, asset_id, contract_hash),
        "bibliography" => {
            validate_bibliography_claim_input(conn, task_id, kind, contract_hash)
        }
        other => Err(format!(
            "unsupported_subject: task {task_id} domain='{other}' is not claimable (corpus or bibliography only)"
        )),
    }
}

/// E2b-2 bibliography claim validation: re-proves the internal library row
/// exists and re-pins the admission terms (revision = the library's
/// `last_modified_version` or 0, fingerprint = `library|<id>|<version>`,
/// contract = [`BIBLIOGRAPHY_SYNC_CONTRACT`]). A library row that vanished
/// between admission and claim is a terminal skip mirroring corpus
/// `source_deleted` — no motor call, no attempt opened. A task pinning a
/// foreign contract parks blocked on `configuration_changed` exactly like a
/// moved embedding contract.
fn validate_bibliography_claim_input(
    conn: &Connection,
    task_id: &str,
    kind: &str,
    contract_hash: &str,
) -> Result<Option<(i64, String)>, String> {
    let subject_kind: String = conn
        .query_row(
            "SELECT subject_kind FROM processing_tasks WHERE id = ?1",
            [task_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to read subject of {task_id}: {e}"))?;
    if subject_kind == "item" {
        return validate_bibliography_item_claim_input(conn, task_id, kind, contract_hash);
    }
    if subject_kind == "attachment" {
        return validate_bibliography_attachment_claim_input(conn, task_id, kind, contract_hash);
    }
    if kind != "bibliography_sync" {
        return Err(format!(
            "unsupported_subject: task {task_id} domain='bibliography' kind='{kind}' is not claimable (bibliography_sync or bibliography_profile only)"
        ));
    }
    if contract_hash != BIBLIOGRAPHY_SYNC_CONTRACT {
        mark_blocked(
            conn,
            task_id,
            "configuration_changed",
            "the pinned bibliography sync contract differs from the one this build runs; resume with the current configuration to re-evaluate",
        )?;
        return Ok(None);
    }
    let library_row_id: String = conn
        .query_row(
            "SELECT subject_id FROM processing_tasks WHERE id = ?1",
            [task_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to read subject of {task_id}: {e}"))?;
    let pin = crate::bibliography::repository::library_sync_pin(conn, &library_row_id)
        .map_err(|error| format!("Failed to check bibliography library: {error}"))?;
    let Some(version_nullable) = pin else {
        mark_skipped(conn, task_id, "library_missing")?;
        return Ok(None);
    };
    let version = version_nullable.unwrap_or(0);
    Ok(Some((
        version,
        format!("library|{library_row_id}|{version}"),
    )))
}

/// E4a-WU2 attachment extraction claim validation: re-proves the
/// attachment row still exists and re-pins the source file identity, so a
/// file replaced between admission and claim re-pins instead of extracting
/// stale bytes. A foreign contract parks the task blocked.
fn validate_bibliography_attachment_claim_input(
    conn: &Connection,
    task_id: &str,
    kind: &str,
    contract_hash: &str,
) -> Result<Option<(i64, String)>, String> {
    if kind != "bibliography_extract" {
        return Err(format!(
            "unsupported_subject: task {task_id} domain='bibliography' kind='{kind}' is not claimable (bibliography_extract only)"
        ));
    }
    // The contract is also the mode switch: the reprocess tasks pin their
    // version-less identity (JD8-A-001), the automatic ones the full catalog
    // identity.
    let mode = match parse_extract_contract(contract_hash) {
        Some(mode) => mode,
        None => {
            mark_blocked(
                conn,
                task_id,
                "configuration_changed",
                "the bibliography extraction contract changed while this task waited; resume with the current configuration to re-evaluate",
            )?;
            return Ok(None);
        }
    };
    let item_id: String = conn
        .query_row(
            "SELECT subject_id FROM processing_tasks WHERE id = ?1",
            [task_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to read subject of {task_id}: {e}"))?;
    let attachment = crate::bibliography::attachment::attachment_ref_for(conn, &item_id)
        .map_err(|error| format!("Failed to read attachment: {error}"))?;
    let Some(attachment) = attachment else {
        mark_skipped(conn, task_id, "attachment_missing")?;
        return Ok(None);
    };
    Ok(Some((
        0,
        extraction_fingerprint_for_mode(&mode, &attachment),
    )))
}

/// E3b-WU2 item profile claim validation: re-proves the work still exists,
/// re-computes its profile hash (a metadata edit re-pins the claim), and
/// gates on the effective embedding contract — a model switch parks the
/// task blocked instead of computing into a dead space.
fn validate_bibliography_item_claim_input(
    conn: &Connection,
    task_id: &str,
    kind: &str,
    contract_hash: &str,
) -> Result<Option<(i64, String)>, String> {
    if kind != "bibliography_profile" {
        return Err(format!(
            "unsupported_subject: task {task_id} domain='bibliography' kind='{kind}' is not claimable (bibliography_profile only)"
        ));
    }
    if contract_hash != super::eligibility::resolve_effective_embedding_contract(conn)?.hash {
        mark_blocked(
            conn,
            task_id,
            "configuration_changed",
            "the effective embedding contract changed while this task waited; resume with the current configuration to re-evaluate",
        )?;
        return Ok(None);
    }
    let item_id: String = conn
        .query_row(
            "SELECT subject_id FROM processing_tasks WHERE id = ?1",
            [task_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to read subject of {task_id}: {e}"))?;
    let input =
        crate::bibliography::profile::profile_input_for_item(conn, &item_id).map_err(|error| {
            format!(
                "Failed to read profile input: {}: {}",
                error.code, error.message
            )
        })?;
    let Some(input) = input else {
        mark_skipped(conn, task_id, "item_missing")?;
        return Ok(None);
    };
    let fingerprint = crate::bibliography::profile::profile_input_hash(
        &crate::bibliography::profile::build_profile(&input).canonical_text,
    );
    let revision: i64 = conn
        .query_row(
            "SELECT COALESCE(item_version, 0) FROM bibliographic_items WHERE id = ?1",
            [&item_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to read item version of {item_id}: {e}"))?;
    Ok(Some((revision, fingerprint)))
}

fn validate_corpus_claim_input(
    conn: &Connection,
    task_id: &str,
    kind: &str,
    asset_id: &str,
    contract_hash: &str,
) -> Result<Option<(i64, String)>, String> {
    let asset_exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM assets WHERE id = ?1",
            [asset_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check asset {asset_id}: {e}"))?;
    if asset_exists == 0 {
        // Catalog deletion wins over queued work: never recreate content.
        mark_skipped(conn, task_id, "source_deleted")?;
        return Ok(None);
    }
    if kind == "preprocess" {
        return validate_preprocess_claim_input(conn, task_id, asset_id);
    }
    if kind == "ocr" {
        let manual: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM processing_batch_tasks l JOIN processing_batches b ON b.id=l.batch_id WHERE l.task_id=?1 AND l.request_state='active' AND b.origin='manual')",
            [task_id], |row| row.get(0),
        ).map_err(|e| format!("Failed to read OCR intent: {e}"))?;
        if !manual && crate::asset_history::text_is_edited_by_hand(conn, asset_id)? {
            mark_skipped(conn, task_id, "edited_by_hand")?;
            return Ok(None);
        }
        // Combined preprocess + OCR (T9a): a fresh OCR on the new version.
        // The OCR waits behind its preprocess unit; when that unit changed
        // the file (`outcome = 'changed'`) the old extraction is stale. A
        // preprocess that left the bytes alone (`no_change`, or skipped as
        // already satisfied) keeps the existing text, so re-OCRing never
        // overwrites its corrections. An already-running shared OCR task
        // has no preprocess dependency and keeps the old verdict here (no
        // retroactive ordering).
        let fresh_after_preprocess: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM processing_batch_tasks l JOIN processing_tasks d ON d.id = l.dependency_task_id WHERE l.task_id = ?1 AND d.kind = 'preprocess' AND d.outcome = 'changed')",
                [task_id],
                |row| row.get(0),
            )
            .map_err(|e| format!("Failed to read preprocess dependency of {task_id}: {e}"))?;
        let skip = match super::eligibility::ocr_decision(conn, asset_id)? {
            super::eligibility::OcrDecision::AlreadyDone { method } if !manual => {
                if fresh_after_preprocess {
                    false
                } else {
                    // A batch that asked for native-text pages still wants a page
                    // whose only text is native; any OCR'd page stays done.
                    method != "native" || !conn.query_row(
                        "SELECT EXISTS(SELECT 1 FROM processing_batch_tasks l JOIN processing_batches b ON b.id=l.batch_id, json_each(b.operations) op WHERE l.task_id=?1 AND l.request_state='active' AND op.value=?2)",
                        rusqlite::params![task_id, super::commands::OCR_INCLUDE_NATIVE], |row| row.get::<_, bool>(0),
                    ).map_err(|e| format!("Failed to read OCR intent: {e}"))?
                }
            }
            _ => false,
        };
        if skip {
            mark_skipped(conn, task_id, "already_satisfied")?;
            return Ok(None);
        }
        let fingerprint = ocr_fingerprint(conn, asset_id)?.ok_or_else(|| {
            format!("Failed to fingerprint {asset_id}: asset row vanished mid-claim")
        })?;
        return Ok(Some((source_revision(conn, asset_id)?, fingerprint)));
    }
    if kind == "ocr_correction" {
        // The correction rule re-checks itself: a page corrected (or edited)
        // between admission and this claim is skipped instead of paying twice.
        use super::eligibility::CorrectionDecision;
        return match super::eligibility::correction_decision(conn, asset_id)? {
            CorrectionDecision::Eligible => {
                Ok(Some((source_revision(conn, asset_id)?, String::new())))
            }
            CorrectionDecision::EditedByHand => {
                mark_skipped(conn, task_id, "edited_by_hand")?;
                Ok(None)
            }
            CorrectionDecision::AlreadyDone => {
                mark_skipped(conn, task_id, "already_satisfied")?;
                Ok(None)
            }
            CorrectionDecision::NoSourceText => {
                mark_skipped(conn, task_id, "no_source_text")?;
                Ok(None)
            }
        };
    }
    if matches!(kind, "ner" | "triples" | "schema_extract" | "summary") {
        // Text extractions re-check their own rule; the embedding freshness
        // rule below would skip them as soon as the asset was embedded. They
        // pin only the source revision (admission stores no fingerprint).
        use super::eligibility::ExtractionDecision;
        let decision = match kind {
            "ner" => super::eligibility::ner_decision(conn, asset_id)?,
            "triples" => super::eligibility::triples_decision(conn, asset_id)?,
            "summary" => super::eligibility::summary_decision(conn, asset_id)?,
            _ => match super::schema_extract::schema_id_from_contract(contract_hash) {
                Some(schema_id) => super::eligibility::schema_decision(conn, asset_id, schema_id)?,
                None => {
                    mark_skipped(conn, task_id, "schema_missing")?;
                    return Ok(None);
                }
            },
        };
        return match decision {
            ExtractionDecision::Eligible => {
                Ok(Some((source_revision(conn, asset_id)?, String::new())))
            }
            ExtractionDecision::AlreadyDone => {
                mark_skipped(conn, task_id, "already_satisfied")?;
                Ok(None)
            }
            ExtractionDecision::NoSourceText => {
                mark_skipped(conn, task_id, "no_source_text")?;
                Ok(None)
            }
        };
    }
    let force = contract_hash.starts_with("force:");
    let contract_hash = contract_hash
        .strip_prefix("force:")
        .unwrap_or(contract_hash);
    let effective = super::eligibility::resolve_effective_embedding_contract(conn)?.hash;
    let decision = super::eligibility::embedding_decision(conn, asset_id)?;
    if force
        && !matches!(
            decision,
            super::eligibility::EmbeddingDecision::NoSourceText
        )
        && contract_hash == effective
    {
        return Ok(Some((
            source_revision(conn, asset_id)?,
            super::eligibility::embedding_input_fingerprint(conn, asset_id)?,
        )));
    }
    match decision {
        super::eligibility::EmbeddingDecision::Fresh => {
            // Another path satisfied the input while this task waited.
            mark_skipped(conn, task_id, "already_satisfied")?;
            Ok(None)
        }
        super::eligibility::EmbeddingDecision::NoSourceText => {
            mark_skipped(conn, task_id, "no_source_text")?;
            Ok(None)
        }
        super::eligibility::EmbeddingDecision::Eligible { .. } => {
            if contract_hash != effective {
                mark_blocked(conn, task_id, "configuration_changed",
                    "the effective embedding contract changed while this task waited; resume with the current configuration to re-evaluate")?;
                return Ok(None);
            }
            let fingerprint = super::eligibility::embedding_input_fingerprint(conn, asset_id)?;
            Ok(Some((source_revision(conn, asset_id)?, fingerprint)))
        }
    }
}

/// Whether an OCR task must read past a PDF's text layer and run the engine.
///
/// True while some active request for it asked for that: a batch with
/// "Incluir texto nativo", or an OCR the person started on the document (a
/// page whose text is native would otherwise come back unchanged, #250).
pub(crate) fn ocr_task_includes_native(conn: &Connection, task_id: &str) -> Result<bool, String> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM processing_batch_tasks l JOIN processing_batches b ON b.id=l.batch_id \
         WHERE l.task_id=?1 AND l.request_state='active' AND (b.origin='manual' \
         OR EXISTS(SELECT 1 FROM json_each(b.operations) op WHERE op.value=?2)))",
        rusqlite::params![task_id, super::commands::OCR_INCLUDE_NATIVE],
        |row| row.get(0),
    )
    .map_err(|e| format!("Failed to read OCR intent: {e}"))
}

fn mark_skipped(conn: &Connection, task_id: &str, outcome: &str) -> Result<(), String> {
    in_savepoint(conn, || {
        conn.execute(
            "UPDATE processing_tasks SET state = 'skipped', outcome = ?1, owner_session = NULL,
               next_retry_at = NULL, updated_at = strftime('%s', 'now') * 1000
             WHERE id = ?2",
            rusqlite::params![outcome, task_id],
        )
        .map_err(|e| format!("Failed to skip {task_id}: {e}"))?;
        delete_task_checkpoints(conn, task_id)?;
        // The 0038 trigger ignores `skipped`, so release the dependents here.
        conn.execute(
            "UPDATE processing_tasks SET state = 'pending', stage = '',
               updated_at = strftime('%s', 'now') * 1000
             WHERE state = 'blocked'
               AND id IN (SELECT task_id FROM processing_batch_tasks WHERE dependency_task_id = ?1)",
            [task_id],
        )
        .map_err(|e| format!("Failed to release dependents of {task_id}: {e}"))?;
        Ok(())
    })
}

fn mark_blocked(
    conn: &Connection,
    task_id: &str,
    outcome: &str,
    message: &str,
) -> Result<(), String> {
    conn.execute(
        "UPDATE processing_tasks SET state = 'blocked', outcome = ?1, last_error_code = ?1,
           last_error_message = ?2, owner_session = NULL, next_retry_at = NULL,
           updated_at = strftime('%s', 'now') * 1000
         WHERE id = ?3",
        rusqlite::params![outcome, message, task_id],
    )
    .map_err(|e| format!("Failed to block {task_id}: {e}"))?;
    Ok(())
}

/// Parks a running task whose pinned contract no longer matches the
/// effective one (or whose demand vanished mid-flight): the attempt closes
/// as interrupted, checkpoints survive, and a later resume re-evaluates.
pub fn block_running_task(
    conn: &Connection,
    task_id: &str,
    lease_epoch: i64,
    outcome: &str,
    message: &str,
) -> Result<(), String> {
    let changed = conn
        .execute(
            "UPDATE processing_tasks SET state = 'blocked', outcome = ?1, last_error_code = ?1,
               last_error_message = ?2, owner_session = NULL,
               updated_at = strftime('%s', 'now') * 1000
             WHERE id = ?3 AND state = 'running' AND lease_epoch = ?4",
            rusqlite::params![outcome, message, task_id, lease_epoch],
        )
        .map_err(|e| format!("Failed to block running {task_id}: {e}"))?;
    if changed == 0 {
        return Err(format!(
            "lease_lost: {task_id} is no longer owned by epoch {lease_epoch}"
        ));
    }
    close_open_attempt(conn, task_id, "interrupted")?;
    Ok(())
}

/// Parks a running unit on the pull-before-pay gate until `resume_at_ms`
/// (plan-sync-bibliografia-derivada §2.6, D5).
///
/// This is not a failure: no provider call was made, so the attempt closes as
/// `interrupted` — the shape [`requeue_task`] leaves — and `retry_count` and
/// `retry_cycle` are untouched, which is what "does not burn the retry budget"
/// means. The task re-runs by itself at `next_retry_at_ms`, when the engine's
/// pull has landed or the bounded wait expired. The deferred attempt carries
/// `code` (today [`crate::sync::derived_gate::DERIVED_WAIT_CODE`]) in both the
/// task row and the attempt, so the status bar can count the wait and the ETA
/// average can leave these near-zero attempts out.
pub fn defer_task(
    conn: &Connection,
    task_id: &str,
    lease_epoch: i64,
    next_retry_at_ms: i64,
    code: &str,
    reason: &str,
    now_ms: i64,
) -> Result<(), String> {
    let changed = conn
        .execute(
            "UPDATE processing_tasks SET state = 'retry_wait', next_retry_at = ?1,
               last_error_code = ?2, last_error_message = ?3, owner_session = NULL,
               updated_at = ?4
             WHERE id = ?5 AND state = 'running' AND lease_epoch = ?6",
            rusqlite::params![next_retry_at_ms, code, reason, now_ms, task_id, lease_epoch],
        )
        .map_err(|e| format!("Failed to park {task_id} on the derived gate: {e}"))?;
    if changed == 0 {
        return Err(format!(
            "lease_lost: {task_id} is no longer owned by epoch {lease_epoch}"
        ));
    }
    conn.execute(
        "UPDATE processing_attempts SET outcome = 'interrupted', finished_at = ?1,
           error_code = ?2
         WHERE task_id = ?3 AND outcome = 'open'",
        rusqlite::params![now_ms, code, task_id],
    )
    .map_err(|e| format!("Failed to close the deferred attempt of {task_id}: {e}"))?;
    Ok(())
}

/// A validated, complete output unit: one PDF page, one chunk set, one
/// vector. Partial tokens or unflushed buffers must never reach this call —
/// only units whose COMMIT-equivalent already happened upstream.
#[derive(Debug, Clone)]
pub struct NewCheckpoint {
    pub unit_key: String,
    pub input_fingerprint: String,
    pub contract_hash: String,
    pub payload: String,
    pub payload_checksum: String,
}

/// Persists one checkpoint under the caller's fencing epoch while at least one
/// active batch still wants the task. Lease or demand loss rolls the whole
/// attempt back; checkpoints committed before demand withdrawal remain intact.
pub fn save_checkpoint(
    conn: &Connection,
    task_id: &str,
    lease_epoch: i64,
    checkpoint: &NewCheckpoint,
    now_ms: i64,
) -> Result<(), String> {
    conn.execute_batch("SAVEPOINT processing_checkpoint")
        .map_err(|e| e.to_string())?;
    let result = (|| {
        let changed = conn
        .execute(
            "UPDATE processing_tasks SET heartbeat_at = ?1, lease_expires_at = ?2, updated_at = ?1
             WHERE id = ?3 AND state = 'running' AND lease_epoch = ?4",
            rusqlite::params![now_ms, now_ms + LEASE_TTL_MS, task_id, lease_epoch],
        )
        .map_err(|e| format!("Failed to fence checkpoint on {task_id}: {e}"))?;
        if changed == 0 {
            return Err(format!(
                "lease_lost: {task_id} is no longer owned by epoch {lease_epoch}"
            ));
        }
        if !execution_wanted(conn, task_id)? {
            return Err(format!(
                "demand_lost: {task_id} is no longer wanted by any batch"
            ));
        }
        conn.execute(
        "INSERT INTO processing_checkpoints
           (task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(task_id, unit_key) DO UPDATE SET
           input_fingerprint = excluded.input_fingerprint,
           contract_hash = excluded.contract_hash,
           payload = excluded.payload,
           payload_checksum = excluded.payload_checksum,
           created_at = excluded.created_at",
        rusqlite::params![
            task_id,
            checkpoint.unit_key,
            checkpoint.input_fingerprint,
            checkpoint.contract_hash,
            checkpoint.payload,
            checkpoint.payload_checksum,
            now_ms
        ],
    )
    .map_err(|e| format!("Failed to save checkpoint on {task_id}: {e}"))?;
        conn.execute(
            "UPDATE processing_tasks SET progress_done =
           (SELECT COUNT(*) FROM processing_checkpoints c WHERE c.task_id = ?1
            AND c.input_fingerprint = processing_tasks.input_fingerprint
            AND c.contract_hash = processing_tasks.contract_hash)
         WHERE id = ?1",
            [task_id],
        )
        .map_err(|e| format!("Failed to advance progress of {task_id}: {e}"))?;
        Ok(())
    })();
    match result {
        Ok(()) => conn
            .execute_batch("RELEASE processing_checkpoint")
            .map_err(|e| e.to_string()),
        Err(error) => {
            let _ = conn
                .execute_batch("ROLLBACK TO processing_checkpoint; RELEASE processing_checkpoint");
            Err(error)
        }
    }
}

/// States after which a task never resumes: its checkpoints have no reader.
const TERMINAL_STATES_SQL: &str = "'succeeded', 'failed', 'cancelled', 'skipped'";

/// Terminal tasks whose checkpoints are KEPT by every sweep (JD8-B-002): a
/// `bibliography_extract` in `failed` or `cancelled` still owns paid provider
/// pages — its checkpoints are what the owner's re-confirm of the SAME plan
/// adopts ([`adopt_reprocess_checkpoints`]) or what `processing_retry` resumes
/// from, so dropping them after a restart would silently re-bill pages the
/// user already paid for. Must be qualified with the `t` alias.
const PAID_EXTRACTION_RETENTION_SQL: &str =
    "t.kind = 'bibliography_extract' AND t.state IN ('failed', 'cancelled')";

/// Result of one retention sweep over terminal tasks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CheckpointPurge {
    pub rows: usize,
    pub bytes: i64,
    pub batches: usize,
}

/// Drops the checkpoints of one task that just reached a terminal state.
/// Must run in the same transaction (or savepoint) as the state change.
pub fn delete_task_checkpoints(conn: &Connection, task_id: &str) -> Result<usize, String> {
    conn.execute(
        "DELETE FROM processing_checkpoints WHERE task_id = ?1",
        [task_id],
    )
    .map_err(|e| format!("Failed to delete checkpoints of {task_id}: {e}"))
}

/// Drops the checkpoints of a CANCELLED task unless it is a
/// `bibliography_extract` (JD8-B-002): its checkpoints are paid provider
/// pages, and the owner's re-confirm of the SAME plan adopts them (see
/// [`adopt_reprocess_checkpoints`]) instead of re-paying. Every other kind
/// wipes them exactly as before.
fn delete_checkpoints_unless_paid_extraction(
    conn: &Connection,
    task_id: &str,
    task_kind: &str,
) -> Result<(), String> {
    if task_kind == "bibliography_extract" {
        return Ok(());
    }
    delete_task_checkpoints(conn, task_id).map(|_| ())
}

/// JD8-B-002: copies the checkpoints of prior TERMINAL
/// `bibliography_extract` tasks of the same subject onto `task` before its
/// OCR pass, inside one transaction, so the cumulative provider sends for
/// ONE approved plan never exceed `plan.ocr_pages` across cancels and
/// re-confirms. Narrow by construction: only a REPROCESS task may adopt
/// (its contract is the plan authorization — an automatic task never does),
/// and only rows whose `contract_hash` AND `input_fingerprint` are IDENTICAL
/// to this task's pinned ones are copied, so a different plan or a different
/// file can never inherit a paid page. Rows the task already owns win the
/// `(task_id, unit_key)` key (`DO NOTHING`).
pub(crate) fn adopt_reprocess_checkpoints(
    conn: &Connection,
    task: &ClaimedTask,
) -> Result<usize, String> {
    if !matches!(
        parse_extract_contract(&task.contract_hash),
        Some(ExtractMode::Reprocess { .. })
    ) {
        return Err(
            "unsupported_subject: only a reprocess task adopts prior paid checkpoints".to_string(),
        );
    }
    in_savepoint(conn, || {
        conn.execute(
            "INSERT INTO processing_checkpoints
               (task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at)
             SELECT ?1, c.unit_key, c.input_fingerprint, c.contract_hash, c.payload,
                    c.payload_checksum, c.created_at
             FROM processing_checkpoints c
             JOIN processing_tasks t ON t.id = c.task_id
             WHERE t.kind = 'bibliography_extract'
               AND t.domain = 'bibliography' AND t.subject_kind = 'attachment'
               AND t.subject_id = ?2
               AND t.id != ?1
               AND t.state IN ('failed', 'cancelled')
               AND c.contract_hash = ?3
               AND c.input_fingerprint = ?4
             ON CONFLICT(task_id, unit_key) DO NOTHING",
            rusqlite::params![
                task.task_id,
                task.subject_id,
                task.contract_hash,
                task.input_fingerprint
            ],
        )
        .map_err(|e| {
            format!(
                "Failed to adopt paid extraction checkpoints into {}: {e}",
                task.task_id
            )
        })
    })
}

/// Runs `body` under a savepoint so a state change and the checkpoint
/// deletion that goes with it commit together or not at all, whether or not
/// the caller already holds a transaction.
fn in_savepoint<T>(
    conn: &Connection,
    body: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    conn.execute_batch("SAVEPOINT processing_terminal")
        .map_err(|e| format!("Failed to open savepoint: {e}"))?;
    match body() {
        Ok(value) => {
            conn.execute_batch("RELEASE processing_terminal")
                .map_err(|e| format!("Failed to release savepoint: {e}"))?;
            Ok(value)
        }
        Err(error) => {
            let _ =
                conn.execute_batch("ROLLBACK TO processing_terminal; RELEASE processing_terminal");
            Err(error)
        }
    }
}

/// Deletes checkpoints of terminal or vanished tasks in bounded batches.
///
/// Each batch is one short write transaction over at most `tasks_per_batch`
/// tasks, followed by `pause`, so a multi-GB backlog never holds the writer
/// lock for long. Only terminal tasks (`succeeded`, `failed`, `cancelled`,
/// `skipped`) and checkpoints whose task row no longer exists are touched:
/// everything a resume can still read stays.
///
/// The paid pages of a `bibliography_extract` in `failed` or `cancelled` are
/// kept across the sweep (JD8-B-002): they are provider work the owner
/// already paid for, waiting for the owner's re-confirm of the SAME plan or
/// for `processing_retry`, so a startup sweep that dropped them would make a
/// restart silently re-bill every paid page. A succeeded or skipped
/// extraction has published its text and needs no reader anymore, so it is
/// purged like every other terminal task, as are orphaned rows (checkpoints
/// whose task row is gone) and every other kind exactly as before.
pub fn purge_terminal_checkpoints(
    conn: &Connection,
    tasks_per_batch: usize,
    pause: std::time::Duration,
) -> Result<CheckpointPurge, String> {
    let limit = tasks_per_batch.max(1) as i64;
    let mut total = CheckpointPurge::default();
    loop {
        let ids: Vec<String> = conn
            .prepare(&format!(
                "SELECT DISTINCT c.task_id
                 FROM processing_checkpoints c
                 LEFT JOIN processing_tasks t ON t.id = c.task_id
                 WHERE t.id IS NULL
                    OR (t.state IN ({TERMINAL_STATES_SQL})
                        AND NOT ({PAID_EXTRACTION_RETENTION_SQL}))
                 LIMIT ?1"
            ))
            .map_err(|e| format!("Failed to scan terminal checkpoints: {e}"))?
            .query_map([limit], |row| row.get(0))
            .map_err(|e| format!("Failed to scan terminal checkpoints: {e}"))?
            .collect::<Result<_, _>>()
            .map_err(|e| format!("Failed to scan terminal checkpoints: {e}"))?;
        if ids.is_empty() {
            return Ok(total);
        }
        conn.execute_batch("BEGIN IMMEDIATE")
            .map_err(|e| format!("Failed to begin checkpoint purge: {e}"))?;
        let batch = (|| -> Result<(usize, i64), String> {
            let mut rows = 0;
            let mut bytes = 0_i64;
            for id in &ids {
                // Re-check under the write lock: the task may have been
                // reopened (retry) — or settled into a paid extraction the
                // sweep keeps — between the scan and now.
                let still_dead: bool = conn
                    .query_row(
                        &format!(
                            "SELECT NOT EXISTS (SELECT 1 FROM processing_tasks t
                                                WHERE t.id = ?1
                                                  AND (t.state NOT IN ({TERMINAL_STATES_SQL})
                                                       OR ({PAID_EXTRACTION_RETENTION_SQL})))"
                        ),
                        [id],
                        |row| row.get(0),
                    )
                    .map_err(|e| format!("Failed to confirm terminal state of {id}: {e}"))?;
                if !still_dead {
                    continue;
                }
                bytes += conn
                    .query_row(
                        "SELECT COALESCE(SUM(LENGTH(CAST(payload AS BLOB))), 0)
                         FROM processing_checkpoints WHERE task_id = ?1",
                        [id],
                        |row| row.get::<_, i64>(0),
                    )
                    .map_err(|e| format!("Failed to measure checkpoints of {id}: {e}"))?;
                rows += delete_task_checkpoints(conn, id)?;
            }
            Ok((rows, bytes))
        })();
        match batch {
            Ok((rows, bytes)) => {
                conn.execute_batch("COMMIT")
                    .map_err(|e| format!("Failed to commit checkpoint purge: {e}"))?;
                total.rows += rows;
                total.bytes += bytes;
                total.batches += 1;
                if rows == 0 {
                    // Nothing in this page was deletable (all reopened):
                    // stop instead of rescanning the same ids forever.
                    return Ok(total);
                }
            }
            Err(error) => {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(error);
            }
        }
        if !pause.is_zero() {
            std::thread::sleep(pause);
        }
    }
}

/// Pages one `incremental_vacuum` step releases (8 MB at 4 KB pages).
const VACUUM_STEP_PAGES: i64 = 2_048;

/// Returns free pages to the OS in bounded steps, but only when the archive
/// was created with `auto_vacuum = INCREMENTAL`. Any other mode ignores the
/// pragma, and a blocking `VACUUM` of a multi-GB file does not belong at
/// startup, so those archives report `None` and keep the space for reuse.
/// Returns the pages released.
pub fn reclaim_free_pages(
    conn: &Connection,
    max_pages: i64,
    pause: std::time::Duration,
) -> Result<Option<i64>, String> {
    let mode: i64 = conn
        .query_row("PRAGMA auto_vacuum", [], |row| row.get(0))
        .map_err(|e| format!("Failed to read auto_vacuum: {e}"))?;
    if mode != 2 {
        return Ok(None);
    }
    let mut released = 0_i64;
    while released < max_pages {
        let free: i64 = conn
            .query_row("PRAGMA freelist_count", [], |row| row.get(0))
            .map_err(|e| format!("Failed to read freelist_count: {e}"))?;
        if free == 0 {
            break;
        }
        let step = free.min(VACUUM_STEP_PAGES).min(max_pages - released);
        // incremental_vacuum returns one row per freed page; drain them.
        let mut stmt = conn
            .prepare(&format!("PRAGMA incremental_vacuum({step})"))
            .map_err(|e| format!("Failed to prepare incremental_vacuum: {e}"))?;
        let mut rows = stmt
            .query([])
            .map_err(|e| format!("Failed to run incremental_vacuum: {e}"))?;
        while rows
            .next()
            .map_err(|e| format!("Failed to run incremental_vacuum: {e}"))?
            .is_some()
        {}
        released += step;
        if !pause.is_zero() {
            std::thread::sleep(pause);
        }
    }
    Ok(Some(released))
}

/// Declares how many units the task holds in total (pages, chunks). Called
/// once the manifest is known; `progress_done` only ever comes from saved
/// checkpoints (or the executor's own [`set_progress_done`] page count for
/// wave-granular engines), never from in-flight provider progress.
pub fn set_progress_total(
    conn: &Connection,
    task_id: &str,
    lease_epoch: i64,
    total: i64,
) -> Result<(), String> {
    let changed = conn
        .execute(
            "UPDATE processing_tasks SET progress_total = ?1 WHERE id = ?2 AND state = 'running' AND lease_epoch = ?3",
            rusqlite::params![total, task_id, lease_epoch],
        )
        .map_err(|e| format!("Failed to set progress of {task_id}: {e}"))?;
    if changed == 0 {
        return Err(format!(
            "lease_lost: {task_id} is no longer owned by epoch {lease_epoch}"
        ));
    }
    Ok(())
}

/// Records how many pages the task has processed so far. Ordinary
/// `progress_done` bookkeeping counts saved checkpoints; an engine whose
/// units land in waves — whole-document OCR windows settle many pages per
/// checkpoint — reports its true page count here instead, still fenced on
/// the running lease like every other executor write.
pub fn set_progress_done(
    conn: &Connection,
    task_id: &str,
    lease_epoch: i64,
    done: i64,
) -> Result<(), String> {
    let changed = conn
        .execute(
            "UPDATE processing_tasks SET progress_done = ?1 WHERE id = ?2 AND state = 'running' AND lease_epoch = ?3",
            rusqlite::params![done, task_id, lease_epoch],
        )
        .map_err(|e| format!("Failed to set progress of {task_id}: {e}"))?;
    if changed == 0 {
        return Err(format!(
            "lease_lost: {task_id} is no longer owned by epoch {lease_epoch}"
        ));
    }
    Ok(())
}

/// Refreshes the liveness mark on every task this supervisor owns. The
/// waiting loop calls it between units; executors never touch it.
pub fn heartbeat_owned(conn: &Connection, session_id: &str, now_ms: i64) -> Result<usize, String> {
    let changed = conn
        .execute(
            "UPDATE processing_tasks SET heartbeat_at = ?1, lease_expires_at = ?2
             WHERE owner_session = ?3 AND state = 'running'",
            rusqlite::params![now_ms, now_ms + LEASE_TTL_MS, session_id],
        )
        .map_err(|e| format!("Failed to heartbeat {session_id}: {e}"))?;
    Ok(changed)
}

/// True while at least one batch still wants this task executed. The
/// supervisor checks it between units and after every blocking call: a task
/// nobody wants anymore stops at the next checkpoint boundary instead of
/// burning provider budget.
pub fn execution_wanted(conn: &Connection, task_id: &str) -> Result<bool, String> {
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM processing_batch_tasks l
             JOIN processing_batches b ON b.id = l.batch_id
             WHERE l.task_id = ?1 AND l.request_state = 'active'
               AND b.state IN ('running', 'ready') AND b.desired_state = 'run'",
            [task_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check demand for {task_id}: {e}"))?;
    Ok(count > 0)
}

/// R14: true when a unit of a higher priority level than this running task
/// is waiting to be claimed. The supervisor runs one unit at a time, so a
/// long background unit (a 371-chunk embedding) used to hold the slot for
/// minutes while the OCR a person had just asked for sat `pending`. The
/// running unit's level is the highest priority among the running batches
/// that want it, the same rule [`claim_next`] orders by; only units of a
/// claimable kind, with no unfinished dependency, count.
pub fn preempting_work_exists(
    conn: &Connection,
    task_id: &str,
    kinds: &[&str],
    now_ms: i64,
) -> Result<bool, String> {
    if kinds.is_empty() {
        return Ok(false);
    }
    let kind_list = kinds
        .iter()
        .map(|kind| format!("'{kind}'"))
        .collect::<Vec<_>>()
        .join(", ");
    conn.query_row(
        &format!(
            "SELECT EXISTS(
               SELECT 1 FROM processing_batches pb
               JOIN processing_batch_tasks pl ON pl.batch_id = pb.id
               JOIN processing_tasks t ON t.id = pl.task_id
               WHERE pb.state = 'running' AND pb.desired_state = 'run'
                 AND pl.request_state = 'active'
                 AND pb.priority > (
                   SELECT COALESCE(MAX(cb.priority), 0)
                   FROM processing_batch_tasks cl
                   JOIN processing_batches cb ON cb.id = cl.batch_id
                   WHERE cl.task_id = ?1 AND cl.request_state = 'active'
                     AND cb.state = 'running' AND cb.desired_state = 'run')
                 AND t.id != ?1
                 AND t.kind IN ({kind_list})
                 AND (t.state = 'pending'
                      OR (t.state = 'retry_wait' AND t.next_retry_at IS NOT NULL
                          AND t.next_retry_at <= ?2))
                 AND NOT EXISTS (
                   SELECT 1 FROM processing_batch_tasks l2
                   WHERE l2.task_id = t.id AND l2.dependency_task_id IS NOT NULL
                     AND (SELECT state FROM processing_tasks d WHERE d.id = l2.dependency_task_id)
                         NOT IN ('succeeded', 'skipped')))"
        ),
        rusqlite::params![task_id, now_ms],
        |row| row.get(0),
    )
    .map_err(|e| format!("Failed to check for higher-priority work: {e}"))
}

/// Final publish of one task: validates lease, domain/subject/kind route,
/// source pin, contract, and demand, runs the engine-specific `publish`
/// (canonical rows + receipt), marks `succeeded`, closes the attempt, stamps
/// the completed revision for embeddings, unblocks dependents, and bumps the
/// batch revisions — all in
/// ONE transaction on this connection. Nothing may COMMIT inside `publish`.
pub fn commit_success_with(
    conn: &Connection,
    task_id: &str,
    lease_epoch: i64,
    kind: &str,
    outcome: &str,
    receipt_json: &str,
    publish: impl FnOnce(&Connection) -> Result<(), String>,
) -> Result<(), String> {
    commit_success_with_receipt(
        conn,
        task_id,
        lease_epoch,
        kind,
        outcome,
        receipt_json,
        |tx| {
            publish(tx)?;
            Ok(None)
        },
    )
}

/// Publishers that filter staged rows can replace the provisional outcome and
/// receipt with what actually survived inside the transaction.
#[allow(clippy::type_complexity)]
pub(super) fn commit_success_with_receipt(
    conn: &Connection,
    task_id: &str,
    lease_epoch: i64,
    kind: &str,
    outcome: &str,
    receipt_json: &str,
    publish: impl FnOnce(&Connection) -> Result<Option<(String, String)>, String>,
) -> Result<(), String> {
    conn.execute_batch("BEGIN IMMEDIATE")
        .map_err(|e| format!("Failed to begin commit of {task_id}: {e}"))?;
    let committed = (|| -> Result<(), String> {
        use rusqlite::OptionalExtension as _;
        let row: Option<(
            String,
            i64,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
        )> = conn
            .query_row(
                "SELECT state, input_revision, input_fingerprint, asset_id_snapshot,
                        domain, subject_kind, subject_id, kind, contract_hash
                 FROM processing_tasks WHERE id = ?1 AND lease_epoch = ?2",
                rusqlite::params![task_id, lease_epoch],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, String>(7)?,
                        row.get::<_, String>(8)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| format!("Failed to read {task_id} for commit: {e}"))?;
        let Some((
            state,
            input_revision,
            input_fingerprint,
            asset_id,
            domain,
            subject_kind,
            subject_id,
            stored_kind,
            contract_hash,
        )) = row
        else {
            return Err(format!(
                "lease_lost: {task_id} has no row for epoch {lease_epoch}"
            ));
        };
        let corpus_route = domain == "corpus"
            && subject_kind == "asset"
            && matches!(
                stored_kind.as_str(),
                "ocr"
                    | "embedding"
                    | "ner"
                    | "triples"
                    | "schema_extract"
                    | "ocr_correction"
                    | "summary"
                    | "preprocess"
            );
        let bibliography_route = domain == "bibliography"
            && subject_kind == "library"
            && stored_kind == "bibliography_sync";
        let bibliography_profile_route = domain == "bibliography"
            && subject_kind == "item"
            && stored_kind == "bibliography_profile";
        let bibliography_extract_route = domain == "bibliography"
            && subject_kind == "attachment"
            && stored_kind == "bibliography_extract";
        if stored_kind != kind
            || (!corpus_route
                && !bibliography_route
                && !bibliography_profile_route
                && !bibliography_extract_route)
        {
            return Err(format!(
                "unsupported_subject: task {task_id} domain='{domain}' subject_kind='{subject_kind}' kind='{stored_kind}' cannot commit as '{kind}'"
            ));
        }
        if state != "running" {
            return Err(format!("lease_lost: {task_id} is {state}, not running"));
        }
        if !execution_wanted(conn, task_id)? {
            return Err(format!(
                "demand_lost: {task_id} is no longer wanted by any batch"
            ));
        }
        // The source must not have moved under the computation. Corpus keeps
        // its documentary revision/fingerprint gates unchanged; bibliography
        // re-proves the library pin and contract before its own publisher.
        if bibliography_extract_route {
            // Extraction tasks pin the source
            // file identity — the full catalog identity for an automatic task,
            // the version-less one for a reprocess task (JD8-A-001) — so a
            // replaced file is a source change while a metadata-only edit is
            // not. The publisher is the only writer of the extraction row.
            // Both admitted contract shapes (automatic, reprocess-with-plan-hash)
            // pass this gate; an unparsable one refuses exactly as a moved
            // contract did.
            let extract_mode = match parse_extract_contract(&contract_hash) {
                Some(mode) => mode,
                None => {
                    return Err("configuration_changed: extraction contract changed".to_string())
                }
            };
            let attachment_id = subject_id.as_str();
            let attachment =
                crate::bibliography::attachment::attachment_ref_for(conn, attachment_id)
                    .map_err(|error| format!("Failed to read attachment: {error}"))?
                    .ok_or_else(|| {
                        format!("source_changed: bibliography attachment {attachment_id} vanished")
                    })?;
            let fresh = extraction_fingerprint_for_mode(&extract_mode, &attachment);
            if fresh != input_fingerprint {
                return Err(format!(
                    "source_changed: source file of bibliography attachment {attachment_id} moved mid-computation"
                ));
            }
        } else if bibliography_profile_route {
            // Profile tasks pin the effective embedding contract at admission
            // and the profile hash as their fingerprint: a model switch is a
            // configuration change, a metadata edit is a source change. The
            // publisher (commit transaction) is the only writer of the
            // profile and its vector.
            let effective = super::eligibility::resolve_effective_embedding_contract(conn)?;
            if contract_hash != effective.hash {
                return Err("configuration_changed: embedding contract changed".to_string());
            }
            let item_id = subject_id.as_str();
            let exists = crate::bibliography::repository::bibliographic_item_exists(conn, item_id)
                .map_err(|error| format!("Failed to check bibliography item: {error}"))?;
            if !exists {
                return Err(format!(
                    "source_changed: bibliography item {item_id} vanished"
                ));
            }
            let input = crate::bibliography::profile::profile_input_for_item(conn, item_id)
                .map_err(|error| {
                    format!(
                        "Failed to read profile input: {}: {}",
                        error.code, error.message
                    )
                })?
                .ok_or_else(|| format!("source_changed: bibliography item {item_id} vanished"))?;
            let fresh_hash = crate::bibliography::profile::profile_input_hash(
                &crate::bibliography::profile::build_profile(&input).canonical_text,
            );
            if fresh_hash != input_fingerprint {
                return Err(format!(
                    "source_changed: profile input of bibliography item {item_id} moved mid-computation"
                ));
            }
        } else if bibliography_route {
            if contract_hash != BIBLIOGRAPHY_SYNC_CONTRACT {
                return Err("configuration_changed: bibliography sync contract changed".to_string());
            }
            let current =
                crate::bibliography::repository::required_library_sync_pin(conn, &subject_id)
                    .map_err(|error| format!("Failed to read bibliography library pin: {error}"))?
                    .ok_or_else(|| {
                        format!("source_changed: bibliography library {subject_id} vanished")
                    })?
                    .unwrap_or(0);
            if current != input_revision {
                return Err(format!(
                    "source_changed: bibliography library {subject_id} moved from version {input_revision} to {current}"
                ));
            }
            let current_fingerprint = format!("library|{subject_id}|{current}");
            if current_fingerprint != input_fingerprint {
                return Err(format!(
                    "source_changed: input set of bibliography library {subject_id} moved mid-computation"
                ));
            }
        } else {
            let current_revision = source_revision(conn, &asset_id)?;
            if current_revision != input_revision {
                return Err(format!(
                    "source_changed: {asset_id} moved from revision {input_revision} to {current_revision}"
                ));
            }
        }
        if corpus_route && kind == "embedding" {
            let pinned: String = conn
                .query_row(
                    "SELECT contract_hash FROM processing_tasks WHERE id=?1",
                    [task_id],
                    |row| row.get(0),
                )
                .map_err(|e| e.to_string())?;
            let effective = super::eligibility::resolve_effective_embedding_contract(conn)?.hash;
            if pinned.strip_prefix("force:").unwrap_or(&pinned) != effective {
                return Err("configuration_changed: embedding contract changed".to_string());
            }
            let current = super::eligibility::embedding_input_fingerprint(conn, &asset_id)?;
            if current != input_fingerprint {
                return Err(format!(
                    "source_changed: input set of {asset_id} moved mid-computation"
                ));
            }
        } else if corpus_route && (kind == "ocr" || kind == "preprocess") {
            let current = ocr_fingerprint(conn, &asset_id)?
                .ok_or_else(|| format!("source_deleted: {asset_id} vanished mid-computation"))?;
            if current != input_fingerprint {
                return Err(format!(
                    "source_changed: file identity of {asset_id} moved mid-computation"
                ));
            }
        }
        let published = publish(conn)?;
        let (outcome, receipt_json) = match &published {
            Some((outcome, receipt)) => (outcome.as_str(), receipt.as_str()),
            None => (outcome, receipt_json),
        };
        conn.execute(
            "UPDATE processing_tasks SET state = 'succeeded', outcome = ?1, result_receipt_json = ?2,
               last_error_code = NULL, last_error_message = NULL, owner_session = NULL,
               updated_at = strftime('%s', 'now') * 1000
             WHERE id = ?3",
            rusqlite::params![outcome, receipt_json, task_id],
        )
        .map_err(|e| format!("Failed to mark {task_id} succeeded: {e}"))?;
        // The result is published; the staged units have no reader left.
        delete_task_checkpoints(conn, task_id)?;
        if kind == "embedding" {
            conn.execute(
                "UPDATE processing_asset_revisions SET embedding_completed_revision = ?1 WHERE asset_id = ?2",
                rusqlite::params![input_revision, asset_id],
            )
            .map_err(|e| format!("Failed to stamp completion of {asset_id}: {e}"))?;
        }
        close_open_attempt(conn, task_id, "succeeded")?;
        conn.execute(
            "UPDATE processing_batches SET revision = revision + 1, updated_at = strftime('%s', 'now') * 1000
             WHERE id IN (SELECT batch_id FROM processing_batch_tasks WHERE task_id = ?1)",
            [task_id],
        )
        .map_err(|e| format!("Failed to bump revisions for {task_id}: {e}"))?;
        Ok(())
    })();
    match committed {
        Ok(()) => {
            conn.execute_batch("COMMIT")
                .map_err(|e| format!("Failed to commit success of {task_id}: {e}"))?;
            Ok(())
        }
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

/// Outcome of closing a failed attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailOutcome {
    RetryWait { next_retry_at: i64 },
    Failed,
}

/// Closes one attempt as failed. Transient errors within budget park the
/// task in `retry_wait` with a persisted wake-up time (the slot is freed —
/// nobody sleeps holding a worker); anything else, or the third strike in
/// a cycle, fails the task terminally with its code and message preserved.
/// A terminal `bibliography_extract` failure keeps its checkpoints (the
/// paid pages); every other kind wipes them as before.
// One argument per column, which is what a persistence function for this row
// looks like. Bundling them into a struct would move the same fields somewhere
// else and add a type with exactly one caller, so the lint is acknowledged and
// declined rather than worked around.
#[allow(clippy::too_many_arguments)]
pub fn fail_attempt(
    conn: &Connection,
    task_id: &str,
    lease_epoch: i64,
    attempt_number: i64,
    error_code: &str,
    error_message: &str,
    retryable: bool,
    provider_request_id: Option<&str>,
    now_ms: i64,
) -> Result<FailOutcome, String> {
    let row: Option<(String, i64, i64, String)> = conn
        .query_row(
            "SELECT state, lease_epoch, retry_count, kind FROM processing_tasks WHERE id = ?1",
            [task_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(format!("Failed to read {task_id} for failure: {other}")),
        })?;
    let Some((state, epoch, retry_count, task_kind)) = row else {
        return Err(format!("lease_lost: {task_id} vanished mid-attempt"));
    };
    if state != "running" || epoch != lease_epoch {
        return Err(format!("lease_lost: {task_id} is {state} at epoch {epoch}"));
    }
    conn.execute(
        "UPDATE processing_attempts SET outcome = 'failed', finished_at = ?1, retryable = ?2,
           error_code = ?3, error_message = ?4, provider_request_id = ?5
         WHERE task_id = ?6 AND attempt_number = ?7",
        rusqlite::params![
            now_ms,
            if retryable { 1 } else { 0 },
            error_code,
            error_message,
            provider_request_id,
            task_id,
            attempt_number
        ],
    )
    .map_err(|e| format!("Failed to record failure of {task_id}: {e}"))?;
    let rate_limited = error_code == RATE_LIMITED_CODE;
    if retryable && (rate_limited || retry_count + 1 < MAX_ATTEMPTS_PER_CYCLE) {
        let local_delay = if rate_limited {
            rate_limited_delay_with_jitter_ms(task_id, attempt_number, retry_count)
        } else {
            retry_delay_with_jitter_ms(task_id, attempt_number, retry_count)
        };
        let delay = provider_retry_after_ms(error_message)
            .map(|provider| provider.max(local_delay))
            .unwrap_or(local_delay);
        let next_retry_at = now_ms.saturating_add(delay);
        conn.execute(
            "UPDATE processing_tasks SET state = 'retry_wait', retry_count = retry_count + 1,
               next_retry_at = ?1, last_error_code = ?2, last_error_message = ?3,
               owner_session = NULL, updated_at = ?4
             WHERE id = ?5",
            rusqlite::params![next_retry_at, error_code, error_message, now_ms, task_id],
        )
        .map_err(|e| format!("Failed to park {task_id} in retry_wait: {e}"))?;
        return Ok(FailOutcome::RetryWait { next_retry_at });
    }
    in_savepoint(conn, || {
        conn.execute(
            "UPDATE processing_tasks SET state = 'failed', last_error_code = ?1, last_error_message = ?2,
               owner_session = NULL, next_retry_at = NULL, updated_at = ?3
             WHERE id = ?4",
            rusqlite::params![error_code, error_message, now_ms, task_id],
        )
        .map_err(|e| format!("Failed to fail {task_id}: {e}"))?;
        // A terminal extraction failure keeps its checkpoints: the pages the
        // provider already answered for are paid and the owner's
        // `processing_retry` must reuse them (JD7-A-001, JD7-B). Every other
        // kind keeps today's wipe.
        if task_kind != "bibliography_extract" {
            delete_task_checkpoints(conn, task_id)?;
        }
        Ok(())
    })?;
    Ok(FailOutcome::Failed)
}

/// Which earlier unit of the same page a text-derived task must wait for.
///
/// A page that needs OCR has no text yet; a page that needs correction has
/// text that is about to be rewritten. Either way the derived unit reads the
/// text the earlier unit produces, so it is admitted blocked behind it (S4 /
/// L3-L5) — never from the text that is about to disappear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextDependency {
    /// The page's OCR task: it creates the text.
    Ocr,
    /// The page's OCR-correction task: it replaces the text.
    Correction,
    /// The page's preprocessing task: it rewrites the image file. Only
    /// correction waits on it directly (T9a); text-derived units reach it
    /// transitively through OCR/correction.
    Preprocess,
}

/// One classified member: what the batch will do about it, if anything.
#[derive(Debug, Clone)]
struct MemberWork {
    ordinal: i64,
    asset_id: String,
    classification: &'static str,
    reason: String,
    /// Preprocess: `(kind, fingerprint, contract)`. Always first; OCR waits
    /// on it when both are admitted for the same asset (T9a).
    preprocess_task: Option<(String, String, String)>,
    ocr_task: Option<(String, String, String)>,
    /// Correction: `(kind, contract, dependency)`. It rewrites the page's
    /// text, so everything derived after it waits for it.
    correction_task: Option<(String, String, Option<TextDependency>)>,
    emb_task: Option<(String, String, Option<TextDependency>)>,
    /// Text-extraction tasks (NER, triples, schema, summary):
    /// `(kind, contract, dependency)`.
    extract_tasks: Vec<(&'static str, String, Option<TextDependency>)>,
    /// The per-page summary (S2): its own unit, dependency resolved like the
    /// rest of the text-derived work.
    summary_task: Option<(String, String, Option<TextDependency>)>,
}

/// Progress of one classification page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassifyPageOutcome {
    pub processed: usize,
    pub admitted: usize,
    /// True when no members remain unclassified.
    pub done: bool,
}

/// Classifies the next page of snapshot members and admits the needed tasks.
/// Read phase (decisions + fingerprints) runs outside the write transaction;
/// the page then commits atomically — member rows, task rows, links, cursor —
/// so a crash replays the page without duplicates. `page_size` 200 matches
/// the plan; callers repeat until `done`.
#[allow(dead_code)]
pub fn classify_batch_page(
    conn: &Connection,
    batch_id: &str,
    page_size: usize,
) -> Result<ClassifyPageOutcome, String> {
    let ops = batch_operations(conn, batch_id)?;
    let cursor: i64 = conn
        .query_row(
            "SELECT planning_cursor FROM processing_batches WHERE id = ?1",
            [batch_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to read cursor of batch {batch_id}: {e}"))?;
    let planning_done: i64 = conn
        .query_row(
            "SELECT planning_done FROM processing_batches WHERE id = ?1",
            [batch_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to read planning state of batch {batch_id}: {e}"))?;
    if planning_done == 1 {
        return Ok(ClassifyPageOutcome {
            processed: 0,
            admitted: 0,
            done: true,
        });
    }
    let mut stmt = conn
        .prepare(
            "SELECT ordinal, asset_id_snapshot FROM processing_batch_members
             WHERE batch_id = ?1 AND ordinal >= ?2 ORDER BY ordinal LIMIT ?3",
        )
        .map_err(|e| format!("Failed to read members of batch {batch_id}: {e}"))?;
    let page = stmt
        .query_map(
            rusqlite::params![batch_id, cursor, page_size as i64],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        )
        .map_err(|e| format!("Failed to read members of batch {batch_id}: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read members of batch {batch_id}: {e}"))?;
    drop(stmt);
    if page.is_empty() {
        conn.execute(
            "UPDATE processing_batches SET planning_done = 1, updated_at = strftime('%s', 'now') * 1000 WHERE id = ?1",
            [batch_id],
        )
        .map_err(|e| format!("Failed to close planning of batch {batch_id}: {e}"))?;
        return Ok(ClassifyPageOutcome {
            processed: 0,
            admitted: 0,
            done: true,
        });
    }
    // Read phase: eligibility verdicts for every member, no write lock held.
    // The OCR mode pins once per page from the saved setting (frozen scope).
    let ocr_mode = batch_ocr_mode(conn, batch_id, &ops)?;
    let mut works = Vec::with_capacity(page.len());
    for (ordinal, asset_id) in &page {
        works.push(plan_member(conn, *ordinal, asset_id, &ops, &ocr_mode)?);
    }
    // Write phase: one atomic page.
    conn.execute_batch("BEGIN IMMEDIATE")
        .map_err(|e| format!("Failed to begin classification page: {e}"))?;
    let outcome = (|| -> Result<ClassifyPageOutcome, String> {
        let emb_contract = super::eligibility::resolve_effective_embedding_contract(conn)?.hash;
        let mut admitted = 0;
        let mut processed = 0;
        let mut last_ordinal = cursor;
        let mut waiting: Option<&str> = None;
        for work in &works {
            // Preprocess first (T9a): no dependency, so OCR can wait on it.
            let mut preprocess_id: Option<String> = None;
            if let Some((kind, fingerprint, contract)) = &work.preprocess_task {
                let revision = source_revision(conn, &work.asset_id)?;
                let out = admit_subject_or_attach(
                    conn,
                    batch_id,
                    kind,
                    &TaskSubject::corpus_asset(&work.asset_id),
                    revision,
                    fingerprint,
                    contract,
                    None,
                )?
                .ok_or_else(|| {
                    "unsupported_subject: a corpus classification admission can never be skipped"
                        .to_string()
                })?;
                preprocess_id = Some(out.task_id.clone());
                if out.created {
                    admitted += 1;
                }
            }
            let mut ocr_id = None;
            if let Some((kind, fingerprint, contract)) = &work.ocr_task {
                let revision = source_revision(conn, &work.asset_id)?;
                // Shared in-flight (`running`) OCR keeps no retroactive
                // ordering (T9a): only an already-running unit attaches
                // without a dependency. A merely queued (`pending`) OCR task
                // is held behind preprocess so it reads the new version.
                let existing_ocr = live_task(conn, "corpus", "asset", &work.asset_id, "ocr")?;
                let existing_state = existing_ocr
                    .as_deref()
                    .map(|id| {
                        conn.query_row(
                            "SELECT state FROM processing_tasks WHERE id = ?1",
                            [id],
                            |row| row.get::<_, String>(0),
                        )
                    })
                    .transpose()
                    .map_err(|e| format!("Failed to read state of live OCR task: {e}"))?;
                let in_flight = existing_state.as_deref() == Some("running");
                let dependency = if in_flight {
                    None
                } else {
                    preprocess_id.as_deref()
                };
                // Explicit corpus/asset subject at admission (E2a-3): the
                // classifier only ever mints documentary work.
                let admission = admit_subject_or_attach(
                    conn,
                    batch_id,
                    kind,
                    &TaskSubject::corpus_asset(&work.asset_id),
                    revision,
                    fingerprint,
                    contract,
                    dependency,
                );
                let out = match admission {
                    // Leave this member unclassified while another engine owns
                    // its flight. An error here stops the whole scheduler tick,
                    // including the task the batch is waiting for.
                    Err(error) if error == OCR_CONTRACT_BUSY => {
                        waiting = Some(OCR_CONTRACT_BUSY);
                        break;
                    }
                    other => other?,
                }
                .ok_or_else(|| {
                    "unsupported_subject: a corpus classification admission can never be skipped"
                        .to_string()
                })?;
                // Only once this batch has joined it: held for a dependency it
                // does not have, the task would never run.
                if let (Some(existing_id), Some("pending"), Some(_)) = (
                    existing_ocr.as_deref(),
                    existing_state.as_deref(),
                    dependency,
                ) {
                    conn.execute(
                        "UPDATE processing_tasks SET state = 'blocked', updated_at = strftime('%s', 'now') * 1000
                          WHERE id = ?1 AND state = 'pending'",
                        [existing_id],
                    )
                    .map_err(|e| format!("Failed to hold queued OCR task {existing_id}: {e}"))?;
                }
                ocr_id = Some(out.task_id.clone());
                if out.created {
                    admitted += 1;
                }
            }
            // The correction owns the page's text for everything admitted
            // after it: it is admitted before the derived units so their
            // dependency rows can point at it.
            let mut correction_id = None;
            if let Some((kind, contract, dependency)) = &work.correction_task {
                let revision = source_revision(conn, &work.asset_id)?;
                let dependency = match dependency {
                    Some(TextDependency::Ocr) => ocr_id.as_deref(),
                    Some(TextDependency::Preprocess) => preprocess_id.as_deref(),
                    Some(TextDependency::Correction) | None => None,
                };
                let out = admit_subject_or_attach(
                    conn,
                    batch_id,
                    kind,
                    &TaskSubject::corpus_asset(&work.asset_id),
                    revision,
                    "",
                    contract,
                    dependency,
                )?
                .ok_or_else(|| {
                    "unsupported_subject: a corpus classification admission can never be skipped"
                        .to_string()
                })?;
                correction_id = Some(out.task_id.clone());
                if out.created {
                    admitted += 1;
                }
            }
            let resolve = |dependency: Option<TextDependency>| -> Option<String> {
                match dependency {
                    Some(TextDependency::Ocr) => ocr_id.clone(),
                    Some(TextDependency::Correction) => correction_id.clone(),
                    Some(TextDependency::Preprocess) => preprocess_id.clone(),
                    None => None,
                }
            };
            if let Some((kind, fingerprint, dependency)) = &work.emb_task {
                let revision = source_revision(conn, &work.asset_id)?;
                let dependency = resolve(*dependency);
                // Explicit corpus/asset subject at admission (E2a-3).
                let out = admit_subject_or_attach(
                    conn,
                    batch_id,
                    kind,
                    &TaskSubject::corpus_asset(&work.asset_id),
                    revision,
                    fingerprint,
                    &emb_contract,
                    dependency.as_deref(),
                )?
                .ok_or_else(|| {
                    "unsupported_subject: a corpus classification admission can never be skipped"
                        .to_string()
                })?;
                if out.created {
                    admitted += 1;
                }
            }
            for (kind, contract, dependency) in &work.extract_tasks {
                let (kind, dependency) = (*kind, *dependency);
                let revision = source_revision(conn, &work.asset_id)?;
                let dependency = resolve(dependency);
                // Text extraction pins only the source revision: the commit
                // gate rejects results computed from text that changed mid-run.
                let out = admit_subject_or_attach(
                    conn,
                    batch_id,
                    kind,
                    &TaskSubject::corpus_asset(&work.asset_id),
                    revision,
                    "",
                    contract,
                    dependency.as_deref(),
                )?
                .ok_or_else(|| {
                    "unsupported_subject: a corpus classification admission can never be skipped"
                        .to_string()
                })?;
                if out.created {
                    admitted += 1;
                }
            }
            if let Some((kind, contract, dependency)) = &work.summary_task {
                let revision = source_revision(conn, &work.asset_id)?;
                let dependency = resolve(*dependency);
                let out = admit_subject_or_attach(
                    conn,
                    batch_id,
                    kind,
                    &TaskSubject::corpus_asset(&work.asset_id),
                    revision,
                    "",
                    contract,
                    dependency.as_deref(),
                )?
                .ok_or_else(|| {
                    "unsupported_subject: a corpus classification admission can never be skipped"
                        .to_string()
                })?;
                if out.created {
                    admitted += 1;
                }
            }
            conn.execute(
                "UPDATE processing_batch_members SET classification = ?1, reason = ?2
                 WHERE batch_id = ?3 AND ordinal = ?4",
                rusqlite::params![work.classification, work.reason, batch_id, work.ordinal],
            )
            .map_err(|e| format!("Failed to classify member {}: {e}", work.ordinal))?;
            last_ordinal = work.ordinal;
            processed += 1;
        }
        if processed != 0 {
            conn.execute(
                "UPDATE processing_batches SET planning_cursor = ?1, updated_at = strftime('%s', 'now') * 1000 WHERE id = ?2",
                rusqlite::params![last_ordinal + 1, batch_id],
            )
            .map_err(|e| format!("Failed to advance cursor of batch {batch_id}: {e}"))?;
        }
        // The task it waits for may belong to a paused batch or a draft, and
        // then planning stays here: the snapshot says why.
        conn.execute(
            "UPDATE processing_batches SET last_error = ?1 WHERE id = ?2 AND last_error IS NOT ?1",
            rusqlite::params![waiting, batch_id],
        )
        .map_err(|e| format!("Failed to record what batch {batch_id} waits for: {e}"))?;
        Ok(ClassifyPageOutcome {
            processed,
            admitted,
            done: false,
        })
    })();
    match outcome {
        Ok(done) => {
            conn.execute_batch("COMMIT")
                .map_err(|e| format!("Failed to commit classification page: {e}"))?;
            Ok(done)
        }
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

/// The OCR mode the next page of this batch is planned with. The OCRL engine
/// does not change halfway: the shared engine's tasks and the other ones never
/// share a flight, so any OCR task the batch has says which one it planned.
fn batch_ocr_mode(
    conn: &Connection,
    batch_id: &str,
    ops: &BatchOperations,
) -> Result<String, String> {
    use rusqlite::OptionalExtension as _;
    let planned_shared: Option<bool> = conn
        .query_row(
            "SELECT t.contract_hash = ?2 FROM processing_batch_tasks l
             JOIN processing_tasks t ON t.id = l.task_id
             WHERE l.batch_id = ?1 AND l.kind = 'ocr' LIMIT 1",
            rusqlite::params![batch_id, super::ocr::OCR_TINY_CONTRACT],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("Failed to read the OCR engine of batch {batch_id}: {e}"))?;
    let mode = super::ocr::resolve_batch_ocr_mode(conn, ops);
    Ok(match planned_shared {
        Some(true) => super::ocr::OCR_TINY_MODE.to_string(),
        // Only Pro gets here: in Lite OCRL is always the shared engine.
        Some(false) if mode == super::ocr::OCR_TINY_MODE => "light".to_string(),
        _ => mode,
    })
}

/// Decides one member: eligibility per selected operation, task admissions to
/// issue, and the durable classification for the batch preview.
fn plan_member(
    conn: &Connection,
    ordinal: i64,
    asset_id: &str,
    ops: &BatchOperations,
    ocr_mode: &str,
) -> Result<MemberWork, String> {
    let mut preprocess_task = None;
    let mut ocr_task = None;
    let mut correction_task = None;
    let mut summary_task = None;
    let mut emb_task = None;
    let mut notes: Vec<String> = Vec::new();
    // Preprocess first: an eligible preprocess task becomes the OCR
    // dependency below (T9a, S9/D9). Images only; PDFs and pages excluded.
    let mut preprocess_open = false;
    if ops.preprocess {
        match super::eligibility::preprocess_decision(conn, asset_id)? {
            super::eligibility::PreprocessDecision::Eligible => {
                match ocr_fingerprint(conn, asset_id)? {
                    Some(fingerprint) => {
                        preprocess_task = Some((
                            super::preprocess::PREPROCESS_TASK_KIND.to_string(),
                            fingerprint,
                            super::preprocess::PREPROCESS_TASK_CONTRACT.to_string(),
                        ));
                        preprocess_open = true;
                        notes.push("preprocess:admit".to_string());
                    }
                    None => notes.push("preprocess:source_missing".to_string()),
                }
            }
            super::eligibility::PreprocessDecision::AlreadyDone => {
                notes.push("preprocess:already_done".to_string());
            }
            super::eligibility::PreprocessDecision::UnsupportedType { asset_type } => {
                notes.push(format!("preprocess:unsupported({asset_type})"));
            }
            super::eligibility::PreprocessDecision::ParentPage => {
                notes.push("preprocess:parent_page".to_string());
            }
        }
    }
    // OCR next: an eligible OCR task becomes the embedding dependency below.
    // Combined preprocess + OCR runs fresh OCR on the new version: when
    // preprocess is admitted for this asset, an `AlreadyDone` extraction is
    // stale (the file is about to change), so OCR is still admitted behind
    // preprocess — unless the text was edited by hand, which is preserved.
    let mut ocr_open: Option<String> = None;
    if ops.ocr && crate::asset_history::text_is_edited_by_hand(conn, asset_id)? {
        notes.push("ocr:edited_by_hand".to_string());
    } else if ops.ocr {
        let decision = match super::eligibility::ocr_decision(conn, asset_id)? {
            super::eligibility::OcrDecision::AlreadyDone { method }
                if method == "native" && ops.ocr_include_native =>
            {
                super::eligibility::OcrDecision::Eligible
            }
            decision => decision,
        };
        match decision {
            super::eligibility::OcrDecision::Eligible => match ocr_fingerprint(conn, asset_id)? {
                Some(fingerprint) => {
                    let contract = super::ocr::ocr_task_contract(ocr_mode);
                    ocr_task = Some(("ocr".to_string(), fingerprint, contract));
                    ocr_open = Some(String::new());
                    notes.push("ocr:admit".to_string());
                }
                None => notes.push("ocr:source_missing".to_string()),
            },
            super::eligibility::OcrDecision::AlreadyDone { method } => {
                if preprocess_open {
                    match ocr_fingerprint(conn, asset_id)? {
                        Some(fingerprint) => {
                            let contract = super::ocr::ocr_task_contract(ocr_mode);
                            ocr_task = Some(("ocr".to_string(), fingerprint, contract));
                            ocr_open = Some(String::new());
                            notes.push(format!("ocr:admit_after_preprocess({method})"));
                        }
                        None => notes.push("ocr:source_missing".to_string()),
                    }
                } else {
                    notes.push(format!("ocr:already_done({method})"));
                }
            }
            super::eligibility::OcrDecision::UnsupportedType { asset_type } => {
                notes.push(format!("ocr:unsupported({asset_type})"));
            }
            super::eligibility::OcrDecision::ParentHasPages { page_count } => {
                notes.push(format!("ocr:parent_has_pages({page_count})"));
            }
        }
    }
    // The correction rewrites the page's text, so it is planned before
    // anything derived from that text: it pins the dependency the derived
    // units wait for (S4), and when the page also needs OCR it follows that
    // OCR instead of running from text that does not exist yet. With
    // preprocess but no OCR, it follows preprocess (T9a chain).
    let mut correction_open = false;
    if ops.ocr_correction {
        use super::eligibility::CorrectionDecision;
        match super::eligibility::correction_decision(conn, asset_id)? {
            CorrectionDecision::Eligible => {
                correction_task = Some((
                    super::ocr_correction::CORRECTION_TASK_KIND.to_string(),
                    super::ocr_correction::OCR_CORRECTION_TASK_CONTRACT.to_string(),
                    if ocr_open.is_some() {
                        Some(TextDependency::Ocr)
                    } else if preprocess_open {
                        Some(TextDependency::Preprocess)
                    } else {
                        None
                    },
                ));
                correction_open = true;
                notes.push("ocr_correction:admit".to_string());
            }
            CorrectionDecision::EditedByHand => {
                notes.push("ocr_correction:edited_by_hand".to_string());
            }
            CorrectionDecision::AlreadyDone => {
                notes.push("ocr_correction:already_done".to_string());
            }
            CorrectionDecision::NoSourceText => {
                if ocr_open.is_some() {
                    correction_task = Some((
                        super::ocr_correction::CORRECTION_TASK_KIND.to_string(),
                        super::ocr_correction::OCR_CORRECTION_TASK_CONTRACT.to_string(),
                        Some(TextDependency::Ocr),
                    ));
                    correction_open = true;
                    notes.push("ocr_correction:wait_for_ocr".to_string());
                } else {
                    notes.push("ocr_correction:no_source_text".to_string());
                }
            }
        }
    }
    // What a text-derived unit waits for when the page has no text yet, and
    // what it waits for when the page's text is about to change under it.
    let text_wait = if correction_open {
        Some(TextDependency::Correction)
    } else if ocr_open.is_some() {
        Some(TextDependency::Ocr)
    } else {
        None
    };
    // Fresh text: only a correction that is about to rewrite it can make a
    // derived unit stale, so this is the one dependency an eligible unit takes.
    let text_rewrite = correction_open.then_some(TextDependency::Correction);
    if ops.embeddings {
        match super::eligibility::embedding_decision(conn, asset_id)? {
            super::eligibility::EmbeddingDecision::Eligible { reason } => {
                // Sources are non-empty here (empty text reports NoSourceText
                // below), so the fingerprint pins the real input set.
                let fingerprint = super::eligibility::embedding_input_fingerprint(conn, asset_id)?;
                let _ = reason;
                emb_task = Some(("embedding".to_string(), fingerprint, text_rewrite));
                notes.push("embeddings:admit".to_string());
            }
            super::eligibility::EmbeddingDecision::Fresh => {
                notes.push("embeddings:fresh".to_string());
            }
            super::eligibility::EmbeddingDecision::NoSourceText => {
                if text_wait.is_some() {
                    emb_task = Some(("embedding".to_string(), String::new(), text_wait));
                    notes.push("embeddings:wait_for_ocr".to_string());
                } else {
                    notes.push("embeddings:no_source_text".to_string());
                }
            }
        }
    }
    let mut extract_tasks = Vec::new();
    use super::eligibility::ExtractionDecision;
    let mut decisions: Vec<(&'static str, String, ExtractionDecision)> = Vec::new();
    if ops.ner {
        let decision = super::eligibility::ner_decision(conn, asset_id)?;
        decisions.push(("ner", super::ner::NER_TASK_CONTRACT.to_string(), decision));
    }
    if ops.triples {
        let decision = super::eligibility::triples_decision(conn, asset_id)?;
        decisions.push((
            "triples",
            super::triples::TRIPLES_TASK_CONTRACT.to_string(),
            decision,
        ));
    }
    if let Some(schema_id) = &ops.schema {
        let decision = super::eligibility::schema_decision(conn, asset_id, schema_id)?;
        decisions.push((
            super::schema_extract::SCHEMA_TASK_KIND,
            super::schema_extract::contract_for(schema_id),
            decision,
        ));
    }
    for (kind, contract, decision) in decisions {
        match decision {
            ExtractionDecision::Eligible => {
                extract_tasks.push((kind, contract, text_rewrite));
                notes.push(format!("{kind}:admit"));
            }
            ExtractionDecision::AlreadyDone => {
                notes.push(format!("{kind}:already_done"));
            }
            ExtractionDecision::NoSourceText => {
                if text_wait.is_some() {
                    extract_tasks.push((kind, contract, text_wait));
                    notes.push(format!("{kind}:wait_for_ocr"));
                } else {
                    notes.push(format!("{kind}:no_source_text"));
                }
            }
        }
    }
    // S2: the summary unit is the page. L5: when the same batch corrects this
    // page, the summary reads the corrected text — the same dependency the
    // embeddings and the extractions take.
    if ops.summary {
        match super::eligibility::summary_decision(conn, asset_id)? {
            ExtractionDecision::Eligible => {
                summary_task = Some((
                    super::summary::SUMMARY_TASK_KIND.to_string(),
                    super::summary::SUMMARY_TASK_CONTRACT.to_string(),
                    text_rewrite,
                ));
                notes.push("summary:admit".to_string());
            }
            ExtractionDecision::AlreadyDone => {
                notes.push("summary:already_done".to_string());
            }
            ExtractionDecision::NoSourceText => {
                if text_wait.is_some() {
                    summary_task = Some((
                        super::summary::SUMMARY_TASK_KIND.to_string(),
                        super::summary::SUMMARY_TASK_CONTRACT.to_string(),
                        text_wait,
                    ));
                    notes.push("summary:wait_for_ocr".to_string());
                } else {
                    notes.push("summary:no_source_text".to_string());
                }
            }
        }
    }
    let classification = if preprocess_task.is_some()
        || ocr_task.is_some()
        || correction_task.is_some()
        || emb_task.is_some()
        || summary_task.is_some()
        || !extract_tasks.is_empty()
    {
        "admitted"
    } else if notes.iter().any(|n| n.starts_with("ocr:unsupported"))
        || notes
            .iter()
            .any(|n| n.starts_with("preprocess:unsupported"))
    {
        "unsupported_type"
    } else if notes.iter().any(|n| n.starts_with("ocr:parent_has_pages"))
        || notes
            .iter()
            .any(|n| n.starts_with("preprocess:parent_page"))
    {
        "parent_has_pages"
    } else if notes.iter().any(|n| n.ends_with(":no_source_text")) {
        "no_source_text"
    } else {
        "already_done"
    };
    Ok(MemberWork {
        ordinal,
        asset_id: asset_id.to_string(),
        classification,
        reason: notes.join("; "),
        preprocess_task,
        ocr_task,
        correction_task,
        emb_task,
        extract_tasks,
        summary_task,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The mirrored migration file, exercised here so registry/file drift
    /// breaks a test instead of reaching a user database.
    const MIGRATION_SQL: &str =
        include_str!("../../../../../packages/store/src/migrations/0032_batch_processing.sql");
    const MIGRATION_0033_SQL: &str = include_str!(
        "../../../../../packages/store/src/migrations/0033_processing_source_invalidation.sql"
    );
    const MIGRATION_0033_NAME: &str = "0033_processing_source_invalidation";
    const MIGRATION_0038_SQL: &str = include_str!(
        "../../../../../packages/store/src/migrations/0038_processing_settle_on_terminal.sql"
    );
    // E2a-1 task-subject identity: additive corpus/asset columns + backfill +
    // parallel partial unique, exercised here so registry/file drift breaks a
    // test instead of reaching a user database.
    const MIGRATION_0043_SQL: &str = include_str!(
        "../../../../../packages/store/src/migrations/0043_processing_task_subject_identity.sql"
    );
    const MIGRATION_0043_NAME: &str = "0043_processing_task_subject_identity";
    // E2a-2 single-flight cutover: drops the snapshot-scoped partial unique so
    // the composite built in 0043 becomes the sole authority, exercised here so
    // registry/file drift breaks a test instead of reaching a user database.
    const MIGRATION_0044_SQL: &str = include_str!(
        "../../../../../packages/store/src/migrations/0044_processing_task_subject_cutover.sql"
    );
    const MIGRATION_0044_NAME: &str = "0044_processing_task_subject_cutover";
    // E2b-1 bibliography admission: widens the kind CHECK to bibliography_sync
    // and the batch origin CHECK to bibliography, exercised here so
    // registry/file drift breaks a test instead of reaching a user database.
    const MIGRATION_0045_SQL: &str = include_str!(
        "../../../../../packages/store/src/migrations/0045_bibliography_sync_tasks.sql"
    );
    const MIGRATION_0045_NAME: &str = "0045_bibliography_sync_tasks";
    // E2c-WU3 per-batch priority: additive column + index, exercised here so
    // registry/file drift breaks a test instead of reaching a user database.
    const MIGRATION_0046_SQL: &str =
        include_str!("../../../../../packages/store/src/migrations/0046_processing_priority.sql");
    const MIGRATION_0046_NAME: &str = "0046_processing_priority";
    // E3b-WU1 semantic profiles: additive catalog-adjacent table, exercised
    // here so registry/file drift breaks a test instead of reaching a user db.
    const MIGRATION_0047_SQL: &str = include_str!(
        "../../../../../packages/store/src/migrations/0047_bibliographic_semantic_profiles.sql"
    );
    const MIGRATION_0047_NAME: &str = "0047_bibliographic_semantic_profiles";
    // E3b-WU2 profile tasks: kind CHECK widening + per-contract embeddings,
    // exercised here so registry/file drift breaks a test instead of a user db.
    const MIGRATION_0048_SQL: &str = include_str!(
        "../../../../../packages/store/src/migrations/0048_bibliography_profile_tasks.sql"
    );
    const MIGRATION_0048_NAME: &str = "0048_bibliography_profile_tasks";
    // E3c-WU1 index generations: immutable contracts + lifecycle rows,
    // exercised here so registry/file drift breaks a test instead of a user db.
    const MIGRATION_0049_SQL: &str = include_str!(
        "../../../../../packages/store/src/migrations/0049_bibliographic_index_generations.sql"
    );
    const MIGRATION_0049_NAME: &str = "0049_bibliographic_index_generations";
    // E3c-WU3 profile FTS: virtual table plus transactional triggers. No
    // catalog-row dependency at apply time, so the corpus harness takes it.
    const MIGRATION_0051_SQL: &str = include_str!(
        "../../../../../packages/store/src/migrations/0051_bibliographic_profile_fts.sql"
    );
    const MIGRATION_0051_NAME: &str = "0051_bibliographic_profile_fts";
    // E4a-WU2 native extraction: kind CHECK widening plus the per-attachment
    // rows. The data half is DDL plus a rebuild with no inserts, so the
    // corpus harness takes it like 0051.
    const MIGRATION_0052_SQL: &str = include_str!(
        "../../../../../packages/store/src/migrations/0052_bibliographic_extraction_tasks.sql"
    );
    const MIGRATION_0052_NAME: &str = "0052_bibliographic_extraction_tasks";
    // E4b-WU2 per-page native texts: DDL-only, no catalog-row dependency
    // at apply time, so the corpus harness takes it.
    const MIGRATION_0053_SQL: &str = include_str!(
        "../../../../../packages/store/src/migrations/0053_bibliographic_page_texts.sql"
    );
    const MIGRATION_0053_NAME: &str = "0053_bibliographic_page_texts";
    // E4c-WU1 structural chunks and spans: DDL-only, no catalog-row
    // dependency at apply time, so the corpus harness takes it.
    const MIGRATION_0054_SQL: &str =
        include_str!("../../../../../packages/store/src/migrations/0054_bibliographic_chunks.sql");
    const MIGRATION_0054_NAME: &str = "0054_bibliographic_chunks";
    // E4c-WU2 chunk vectors per generation: DDL-only, no catalog-row
    // dependency at apply time, so the corpus harness takes it.
    const MIGRATION_0055_SQL: &str = include_str!(
        "../../../../../packages/store/src/migrations/0055_bibliographic_chunk_embeddings.sql"
    );
    const MIGRATION_0055_NAME: &str = "0055_bibliographic_chunk_embeddings";
    // Batch NER kind CHECK widening: same rebuild shape as 0052.
    const MIGRATION_0058_SQL: &str =
        include_str!("../../../../../packages/store/src/migrations/0058_processing_ner_tasks.sql");
    const MIGRATION_0058_NAME: &str = "0058_processing_ner_tasks";
    // Batch OCR correction and page summaries: kind CHECK widening for the
    // two new corpus kinds, same rebuild shape as 0058.
    const MIGRATION_0060_SQL: &str = include_str!(
        "../../../../../packages/store/src/migrations/0060_processing_ocr_correction_summary_tasks.sql"
    );
    const MIGRATION_0060_NAME: &str = "0060_processing_ocr_correction_summary_tasks";
    // Batch image preprocessing (T9a): kind CHECK widening for `preprocess`,
    // same rebuild shape as 0060.
    const MIGRATION_0068_SQL: &str = include_str!(
        "../../../../../packages/store/src/migrations/0068_processing_preprocess_tasks.sql"
    );
    const MIGRATION_0068_NAME: &str = "0068_processing_preprocess_tasks";

    fn migrated_db() -> (tempfile::TempDir, Connection) {
        let (dir, conn) = legacy_db();
        // E2a-1 additive subject identity: dual-write columns plus the
        // parallel composite unique. E2a-2 cuts the single-flight authority
        // over to that composite and drops the snapshot-scoped unique, so
        // lookups resolve on the full subject identity from here on.
        conn.execute_batch(MIGRATION_0043_SQL)
            .expect("apply 0043 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0043_NAME],
        )
        .expect("track 0043");
        conn.execute_batch(MIGRATION_0044_SQL)
            .expect("apply 0044 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0044_NAME],
        )
        .expect("track 0044");
        // E2b-1 bibliography admission widening (kind + origin CHECKs) with
        // byte-identical row preservation; bibliography tests seed on top.
        conn.execute_batch(MIGRATION_0045_SQL)
            .expect("apply 0045 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0045_NAME],
        )
        .expect("track 0045");
        // E2c-WU3 batch priority column; existing rows default to background.
        conn.execute_batch(MIGRATION_0046_SQL)
            .expect("apply 0046 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0046_NAME],
        )
        .expect("track 0046");
        // E3b-WU1 semantic profiles table.
        conn.execute_batch(MIGRATION_0047_SQL)
            .expect("apply 0047 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0047_NAME],
        )
        .expect("track 0047");
        // E3b-WU2 profile-task kind widening.
        conn.execute_batch(MIGRATION_0048_SQL)
            .expect("apply 0048 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0048_NAME],
        )
        .expect("track 0048");
        // E3c-WU1 index generations.
        conn.execute_batch(MIGRATION_0049_SQL)
            .expect("apply 0049 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0049_NAME],
        )
        .expect("track 0049");
        // 0050 is deliberately skipped here: its data half inserts rows
        // whose FK requires bibliographic_items, a catalog table this
        // corpus-only harness never builds. Coverage lives in
        // bibliography_processing and processing_recovery.
        // 0051 needs only the profiles table (already applied above).
        conn.execute_batch(MIGRATION_0051_SQL)
            .expect("apply 0051 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0051_NAME],
        )
        .expect("track 0051");
        conn.execute_batch(MIGRATION_0052_SQL)
            .expect("apply 0052 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0052_NAME],
        )
        .expect("track 0052");
        conn.execute_batch(MIGRATION_0053_SQL)
            .expect("apply 0053 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0053_NAME],
        )
        .expect("track 0053");
        conn.execute_batch(MIGRATION_0054_SQL)
            .expect("apply 0054 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0054_NAME],
        )
        .expect("track 0054");
        conn.execute_batch(MIGRATION_0055_SQL)
            .expect("apply 0055 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0055_NAME],
        )
        .expect("track 0055");
        conn.execute_batch(MIGRATION_0058_SQL)
            .expect("apply 0058 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0058_NAME],
        )
        .expect("track 0058");
        // The kind CHECK must admit the two new corpus kinds before any test
        // seeds them; the mirror is the same file the store runner applies.
        conn.execute_batch(MIGRATION_0060_SQL)
            .expect("apply 0060 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0060_NAME],
        )
        .expect("track 0060");
        // The kind CHECK must admit `preprocess` before any T9a test seeds
        // it; same mirror discipline as 0060.
        conn.execute_batch(MIGRATION_0068_SQL)
            .expect("apply 0068 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0068_NAME],
        )
        .expect("track 0068");
        conn.execute_batch("ALTER TABLE extractions ADD COLUMN edited_by_hand_at INTEGER;")
            .expect("apply 0069 extraction marker schema");
        (dir, conn)
    }

    /// Pre-0043 shape for the E2a-1 upgrade tests: 0032 + 0033 only, legacy
    /// snapshot-scoped rows, no subject columns. [`migrated_db`] delegates
    /// here, so the upgrade path stays exercisable without a second copy of
    /// the legacy setup.
    fn legacy_db() -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().expect("tempdir");
        let db_path = dir.path().join("entropia.sqlite");
        let conn = crate::db::open::open_archive_connection(&db_path).expect("open");
        conn.execute_batch("CREATE TABLE collections (id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);")
            .expect("minimal collections");
        conn.execute_batch("CREATE TABLE items (id TEXT PRIMARY KEY, title TEXT NOT NULL, collection_id TEXT NOT NULL, metadata TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);")
            .expect("minimal items");
        conn.execute_batch("CREATE TABLE assets (id TEXT PRIMARY KEY, item_id TEXT NOT NULL, path TEXT NOT NULL, type TEXT NOT NULL, sort_index INTEGER NOT NULL DEFAULT 0, size INTEGER, parent_asset_id TEXT REFERENCES assets(id) ON DELETE CASCADE, page_number INTEGER, created_at INTEGER NOT NULL);")
            .expect("minimal assets");
        conn.execute_batch("CREATE TABLE extractions (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE, text_content TEXT NOT NULL, method TEXT NOT NULL, confidence REAL, created_at INTEGER NOT NULL);")
            .expect("minimal extractions");
        conn.execute_batch("CREATE TABLE transcriptions (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE, text_content TEXT NOT NULL, language TEXT, duration_ms INTEGER, model TEXT NOT NULL, segments TEXT, confidence REAL, created_at INTEGER NOT NULL);")
            .expect("minimal transcriptions");
        conn.execute_batch("CREATE TABLE _migrations (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE, applied_at INTEGER NOT NULL);")
            .expect("migrations tracking");
        conn.execute_batch(&format!("BEGIN IMMEDIATE;\n{MIGRATION_SQL}\nCOMMIT;"))
            .expect("apply 0032 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_NAME],
        )
        .expect("track 0032");
        conn.execute_batch(MIGRATION_0033_SQL)
            .expect("apply 0033 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0033_NAME],
        )
        .expect("track 0033");
        conn.execute_batch(MIGRATION_0038_SQL)
            .expect("apply 0038 mirror");
        (dir, conn)
    }

    fn index_present(conn: &Connection, name: &str) -> bool {
        conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = ?1",
            [name],
            |row| row.get::<_, i64>(0),
        )
        .map(|count| count > 0)
        .unwrap_or(false)
    }

    #[test]
    fn an_unmigrated_database_is_not_schema_ready() {
        let dir = tempfile::tempdir().expect("tempdir");
        let conn = crate::db::open::open_archive_connection(&dir.path().join("entropia.sqlite"))
            .expect("open");
        assert!(
            !is_schema_ready(&conn).expect("check"),
            "no migration row, no tables: the gate must stay closed"
        );
    }

    #[test]
    fn a_queue_without_the_settle_trigger_is_not_schema_ready() {
        let (_dir, conn) = migrated_db();
        conn.execute_batch("DROP TRIGGER processing_tasks_settle_dependents")
            .expect("drop trigger");
        assert!(
            !is_schema_ready(&conn).expect("check"),
            "claims no longer settle dependents, so a pre-0038 archive must wait"
        );
    }

    #[test]
    fn the_mirrored_migration_applies_and_opens_the_gate() {
        let (_dir, conn) = migrated_db();
        assert!(
            is_schema_ready(&conn).expect("check"),
            "tables + tracking row + durable PRAGMAs must read ready"
        );
        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name LIKE 'processing_%' ORDER BY name")
            .expect("tables query")
            .query_map([], |row| row.get(0))
            .expect("map")
            .collect::<Result<_, _>>()
            .expect("collect");
        assert_eq!(tables.len(), 10, "all ten processing tables: {tables:?}");
    }

    /// E2a-1 (a): upgrading a database that already holds documentary work
    /// backfills the subject identity from the snapshot and leaves every
    /// documentary field — state, pins, checkpoints — byte-identical.
    #[test]
    fn upgrade_backfills_subject_identity_without_touching_documentary_fields() {
        let (_dir, conn) = legacy_db();
        conn.execute(
            "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, planning_done, created_at, updated_at)
             VALUES ('b1', 'req-1', 'user', 'running', 'run', '[\"ocr\", \"embeddings\"]', 1, 1, 1)",
            [],
        )
        .expect("batch");
        // Live and terminal documentary units, each with distinct pins so a
        // rewrite would show. Same asset across kinds is legal: the old
        // partial unique is scoped by (kind, asset_id_snapshot).
        for (id, kind, asset, revision, fingerprint, contract, state) in [
            ("t-pending", "ocr", "a1", 3, "fp-a1", "ch-a1", "pending"),
            (
                "t-interrupted",
                "embedding",
                "a2",
                5,
                "fp-a2",
                "ch-a2",
                "interrupted",
            ),
            ("t-done", "ocr", "a3", 7, "fp-a3", "ch-a3", "succeeded"),
            ("t-failed", "embedding", "a1", 9, "fp-a4", "ch-a4", "failed"),
        ] {
            conn.execute(
                "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, input_revision, input_fingerprint, contract_hash, state, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 10, 11)",
                rusqlite::params![id, kind, asset, revision, fingerprint, contract, state],
            )
            .expect("legacy task");
        }
        for (task, kind, asset, request_state) in [
            ("t-pending", "ocr", "a1", "active"),
            ("t-interrupted", "embedding", "a2", "paused"),
        ] {
            conn.execute(
                "INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, request_state)
                 VALUES ('b1', ?1, ?2, ?3, ?4)",
                rusqlite::params![task, kind, asset, request_state],
            )
            .expect("legacy link");
        }
        conn.execute(
            "INSERT INTO processing_checkpoints (task_id, unit_key, input_fingerprint, contract_hash, payload, created_at)
             VALUES ('t-pending', 'page:1', 'fp-a1', 'ch-a1', '{}', 16),
                    ('t-done', 'page:1', 'fp-a3', 'ch-a3', '{}', 17)",
            [],
        )
        .expect("checkpoints");
        let documentary_before: Vec<String> = conn
            .prepare(
                "SELECT id || '|' || kind || '|' || asset_id_snapshot || '|' || input_revision || '|' || input_fingerprint || '|' || contract_hash || '|' || state
                 FROM processing_tasks ORDER BY id",
            )
            .expect("snapshot query")
            .query_map([], |row| row.get(0))
            .expect("map")
            .collect::<Result<_, _>>()
            .expect("collect");
        let checkpoints_before: Vec<String> = conn
            .prepare(
                "SELECT task_id || '|' || unit_key || '|' || input_fingerprint || '|' || contract_hash || '|' || payload || '|' || created_at
                 FROM processing_checkpoints ORDER BY task_id",
            )
            .expect("checkpoint query")
            .query_map([], |row| row.get(0))
            .expect("map")
            .collect::<Result<_, _>>()
            .expect("collect");

        conn.execute_batch(MIGRATION_0043_SQL)
            .expect("apply 0043 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0043_NAME],
        )
        .expect("track 0043");

        // Every row — live and terminal — reads back as corpus/asset identity
        // keyed by its own snapshot, never by a rewritten fingerprint.
        let subjects: Vec<(String, String, String, String, String)> = conn
            .prepare("SELECT id, asset_id_snapshot, domain, subject_kind, subject_id FROM processing_tasks ORDER BY id")
            .expect("subject query")
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })
            .expect("map")
            .collect::<Result<_, _>>()
            .expect("collect");
        assert_eq!(
            subjects.len(),
            4,
            "no task lost or duplicated by the upgrade"
        );
        for (id, snapshot, domain, subject_kind, subject_id) in &subjects {
            assert_eq!(domain, "corpus", "{id} must backfill the corpus domain");
            assert_eq!(
                subject_kind, "asset",
                "{id} must backfill the asset subject kind"
            );
            assert_eq!(
                subject_id, snapshot,
                "{id} must backfill subject_id from its own snapshot"
            );
        }

        let links: Vec<(String, String, String, String, String)> = conn
            .prepare("SELECT task_id, asset_id_snapshot, domain, subject_kind, subject_id FROM processing_batch_tasks ORDER BY task_id")
            .expect("link query")
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })
            .expect("map")
            .collect::<Result<_, _>>()
            .expect("collect");
        assert_eq!(
            links,
            vec![
                (
                    "t-interrupted".to_string(),
                    "a2".to_string(),
                    "corpus".to_string(),
                    "asset".to_string(),
                    "a2".to_string()
                ),
                (
                    "t-pending".to_string(),
                    "a1".to_string(),
                    "corpus".to_string(),
                    "asset".to_string(),
                    "a1".to_string()
                ),
            ]
        );

        // Documentary fields are byte-identical across the upgrade.
        let documentary_after: Vec<String> = conn
            .prepare(
                "SELECT id || '|' || kind || '|' || asset_id_snapshot || '|' || input_revision || '|' || input_fingerprint || '|' || contract_hash || '|' || state
                 FROM processing_tasks ORDER BY id",
            )
            .expect("snapshot query")
            .query_map([], |row| row.get(0))
            .expect("map")
            .collect::<Result<_, _>>()
            .expect("collect");
        assert_eq!(documentary_before, documentary_after);
        let checkpoints_after: Vec<String> = conn
            .prepare(
                "SELECT task_id || '|' || unit_key || '|' || input_fingerprint || '|' || contract_hash || '|' || payload || '|' || created_at
                 FROM processing_checkpoints ORDER BY task_id",
            )
            .expect("checkpoint query")
            .query_map([], |row| row.get(0))
            .expect("map")
            .collect::<Result<_, _>>()
            .expect("collect");
        assert_eq!(checkpoints_before, checkpoints_after);

        // The new partial unique is built now; the old one stays until E2a-2.
        assert!(
            index_present(&conn, "idx_processing_tasks_subject_active_unique"),
            "the subject-scoped partial unique must exist after the upgrade"
        );
        assert!(
            index_present(&conn, "idx_processing_tasks_active_unique"),
            "the snapshot-scoped partial unique must survive until the E2a-2 cutover"
        );
    }

    /// E2a-1 (b), still true after the E2a-2 cutover: admitting after the
    /// upgrade resolves on the composite subject identity — the 0043 backfill
    /// keeps it aligned with the snapshot for corpus rows — so the live task
    /// is attached, never duplicated — while new rows dual-write the subject
    /// identity.
    #[test]
    fn admit_after_upgrade_attaches_to_the_live_task_without_duplicating() {
        let (_dir, conn) = legacy_db();
        for (id, request_id) in [("b1", "req-1"), ("b2", "req-2")] {
            conn.execute(
                "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, planning_done, created_at, updated_at)
                 VALUES (?1, ?2, 'user', 'running', 'run', '[\"ocr\"]', 1, 1, 1)",
                rusqlite::params![id, request_id],
            )
            .expect("batch");
        }
        conn.execute(
            "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, input_revision, input_fingerprint, contract_hash, state, created_at, updated_at)
             VALUES ('t-live', 'ocr', 'a1', 3, 'fp-a1', 'ch-a1', 'pending', 10, 11)",
            [],
        )
        .expect("legacy live task");
        conn.execute(
            "INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, request_state)
             VALUES ('b1', 't-live', 'ocr', 'a1', 'active')",
            [],
        )
        .expect("legacy link");

        conn.execute_batch(MIGRATION_0043_SQL)
            .expect("apply 0043 mirror");

        let attached =
            admit_or_attach(&conn, "b2", "ocr", "a1", 3, "fp-a1", "ch-a1", None).expect("admit");
        assert_eq!(attached.task_id, "t-live");
        assert!(
            !attached.created,
            "a live unit must attach, never duplicate"
        );
        let live_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_tasks
                 WHERE kind = 'ocr' AND asset_id_snapshot = 'a1'
                   AND state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled')",
                [],
                |row| row.get(0),
            )
            .expect("count");
        assert_eq!(live_count, 1);

        // A genuinely new unit dual-writes corpus/asset identity on both rows.
        let fresh = admit_or_attach(&conn, "b2", "ocr", "a9", 1, "fp-a9", "ch-a9", None)
            .expect("admit fresh");
        assert!(fresh.created);
        let (domain, subject_kind, subject_id): (String, String, String) = conn
            .query_row(
                "SELECT domain, subject_kind, subject_id FROM processing_tasks WHERE id = ?1",
                [&fresh.task_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("task subject");
        assert_eq!(domain, "corpus");
        assert_eq!(subject_kind, "asset");
        assert_eq!(subject_id, "a9");
        let (link_domain, link_kind, link_subject): (String, String, String) = conn
            .query_row(
                "SELECT domain, subject_kind, subject_id FROM processing_batch_tasks
                 WHERE batch_id = 'b2' AND task_id = ?1",
                [&fresh.task_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("link subject");
        assert_eq!(link_domain, "corpus");
        assert_eq!(link_kind, "asset");
        assert_eq!(link_subject, "a9");

        assert!(index_present(
            &conn,
            "idx_processing_tasks_subject_active_unique"
        ));
        assert!(index_present(&conn, "idx_processing_tasks_active_unique"));
    }

    /// E2a-1 (c): old readers naming only the snapshot columns keep working
    /// after the upgrade, old writers land on corpus/asset defaults, and the
    /// claim DTO is unchanged (no subject fields anywhere on the path).
    #[test]
    fn legacy_snapshot_selects_keep_working_and_claimed_dtos_are_unchanged() {
        let (_dir, conn) = legacy_db();
        conn.execute(
            "INSERT INTO collections (id, name, created_at, updated_at) VALUES ('c1', 'legajo', 1, 1)",
            [],
        )
        .expect("collection");
        conn.execute(
            "INSERT INTO items (id, title, collection_id, created_at, updated_at) VALUES ('i1', 'doc', 'c1', 1, 1)",
            [],
        )
        .expect("item");
        for asset in ["a1", "a2"] {
            conn.execute(
                "INSERT INTO assets (id, item_id, path, type, size, created_at) VALUES (?1, 'i1', 'scan.png', 'image', 10, 1)",
                [asset],
            )
            .expect("asset");
        }
        conn.execute(
            "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, planning_done, created_at, updated_at)
             VALUES ('b1', 'req-1', 'user', 'running', 'run', '[\"ocr\"]', 1, 1, 1)",
            [],
        )
        .expect("batch");
        conn.execute(
            "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, input_revision, input_fingerprint, contract_hash, state, created_at, updated_at)
             VALUES ('t1', 'ocr', 'a1', 3, 'fp-a1', 'ch-a1', 'pending', 10, 11)",
            [],
        )
        .expect("legacy task");
        conn.execute(
            "INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, request_state)
             VALUES ('b1', 't1', 'ocr', 'a1', 'active')",
            [],
        )
        .expect("legacy link");

        conn.execute_batch(MIGRATION_0043_SQL)
            .expect("apply 0043 mirror");
        // E2c-WU3 priority is an additive batches-table column: the claim
        // scan orders by it, so even this legacy-shape database needs it.
        // The snapshot-column premise below is unaffected.
        conn.execute_batch(MIGRATION_0046_SQL)
            .expect("apply 0046 mirror");

        // Old readers name only the snapshot columns.
        let (id, kind, snapshot): (String, String, String) = conn
            .query_row(
                "SELECT id, kind, asset_id_snapshot FROM processing_tasks WHERE id = 't1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("legacy select");
        assert_eq!(id, "t1");
        assert_eq!(kind, "ocr");
        assert_eq!(snapshot, "a1");

        // Old writers omit the new columns and land on corpus/asset defaults.
        conn.execute(
            "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, state, created_at, updated_at)
             VALUES ('t-old', 'ocr', 'a2', 'pending', 1, 1)",
            [],
        )
        .expect("legacy insert");
        let (domain, subject_kind, subject_id): (String, String, String) = conn
            .query_row(
                "SELECT domain, subject_kind, subject_id FROM processing_tasks WHERE id = 't-old'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("defaults");
        assert_eq!(domain, "corpus");
        assert_eq!(subject_kind, "asset");
        assert_eq!(subject_id, "");

        // The claim path still resolves on (kind, asset_id_snapshot) and the
        // DTO carries exactly the pre-slice fields — compile-time proof, plus
        // runtime values.
        let claimed = claim_next(&conn, "s", &["ocr"], 100)
            .expect("claim")
            .expect("a runnable task");
        assert_eq!(claimed.task_id, "t1");
        assert_eq!(claimed.kind, "ocr");
        assert_eq!(claimed.asset_id, "a1");
    }

    #[test]
    fn cutover_leaves_composite_as_sole_single_flight_authority_on_fresh_db() {
        let (_dir, conn) = migrated_db();
        assert!(
            index_present(&conn, "idx_processing_tasks_subject_active_unique"),
            "the composite partial unique must exist after the cutover"
        );
        assert!(
            !index_present(&conn, "idx_processing_tasks_active_unique"),
            "E2a-2 drops the snapshot-scoped unique: the composite is the sole single-flight authority"
        );
    }

    /// E2a-2 (upgraded): a 0043-era database keeps its documentary rows while
    /// the cutover drops the old snapshot-scoped unique. The checked-in 0044
    /// file is applied exactly as the runner applies it.
    #[test]
    fn cutover_drops_old_unique_on_upgraded_db_without_touching_rows() {
        let (_dir, conn) = legacy_db();
        conn.execute(
            "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, planning_done, created_at, updated_at)
             VALUES ('b1', 'req-1', 'user', 'running', 'run', '[\"ocr\"]', 1, 1, 1)",
            [],
        )
        .expect("batch");
        conn.execute(
            "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, input_revision, input_fingerprint, contract_hash, state, created_at, updated_at)
             VALUES ('t-live', 'ocr', 'a1', 3, 'fp-a1', 'ch-a1', 'pending', 10, 11)",
            [],
        )
        .expect("legacy live task");
        conn.execute_batch(MIGRATION_0043_SQL)
            .expect("apply 0043 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0043_NAME],
        )
        .expect("track 0043");
        conn.execute_batch(MIGRATION_0044_SQL)
            .expect("apply 0044 mirror");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [MIGRATION_0044_NAME],
        )
        .expect("track 0044");

        let documentary: String = conn
            .query_row(
                "SELECT id || '|' || kind || '|' || asset_id_snapshot || '|' || input_fingerprint || '|' || state
                 FROM processing_tasks WHERE id = 't-live'",
                [],
                |row| row.get(0),
            )
            .expect("documentary row");
        assert_eq!(documentary, "t-live|ocr|a1|fp-a1|pending");
        assert!(
            !index_present(&conn, "idx_processing_tasks_active_unique"),
            "E2a-2 drops the snapshot-scoped unique on upgraded databases too"
        );
        assert!(
            index_present(&conn, "idx_processing_tasks_subject_active_unique"),
            "the composite partial unique must survive the cutover"
        );
    }

    /// E2a-2 (a), adversarial equal-string: a live bibliography row whose
    /// snapshot string collides with a corpus asset must NOT capture corpus
    /// admission. The old (kind, asset_id_snapshot) lookup matched that row;
    /// the composite (domain, subject_kind, subject_id, kind) lookup does not.
    #[test]
    fn corpus_admission_ignores_live_bibliography_row_with_colliding_snapshot() {
        let (_dir, conn) = migrated_db();
        conn.execute(
            "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, planning_done, created_at, updated_at)
             VALUES ('b1', 'req-1', 'user', 'running', 'run', '[\"ocr\"]', 1, 1, 1)",
            [],
        )
        .expect("batch");
        // Bibliography rows are admitted only by direct SQL until E2b (kind
        // CHECK still ocr|embedding; the subject string lives in subject_id).
        // asset_id_snapshot is deliberately 'a1': the exact collision the old
        // lookup could not tell apart from corpus work for asset a1.
        conn.execute(
            "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state, created_at, updated_at)
             VALUES ('t-biblio', 'ocr', 'a1', 'bibliography', 'item', 'a1', 'pending', 1, 1)",
            [],
        )
        .expect("adversarial bibliography row");

        let admitted =
            admit_or_attach(&conn, "b1", "ocr", "a1", 0, "fp-a1", "ch-a1", None).expect("admit");
        assert!(
            admitted.created,
            "corpus admission must create its own task, never attach to a bibliography row"
        );
        assert_ne!(
            admitted.task_id, "t-biblio",
            "a bibliography row must never be returned by corpus admission"
        );

        let (domain, subject_kind, subject_id): (String, String, String) = conn
            .query_row(
                "SELECT domain, subject_kind, subject_id FROM processing_tasks WHERE id = ?1",
                [&admitted.task_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("admitted subject");
        assert_eq!(domain.as_str(), "corpus");
        assert_eq!(subject_kind.as_str(), "asset");
        assert_eq!(subject_id.as_str(), "a1");

        // The bibliography row is untouched: still live, still foreign.
        let biblio: (String, String, String, String) = conn
            .query_row(
                "SELECT domain, subject_kind, subject_id, state FROM processing_tasks WHERE id = 't-biblio'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .expect("bibliography row survives");
        assert_eq!(biblio.0.as_str(), "bibliography");
        assert_eq!(biblio.1.as_str(), "item");
        assert_eq!(biblio.2.as_str(), "a1");
        assert_eq!(biblio.3.as_str(), "pending");

        // Exactly one live corpus unit for (ocr, a1): the biblio row never
        // blocked it and never counted toward it.
        let live_corpus: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_tasks
                 WHERE domain = 'corpus' AND subject_kind = 'asset' AND subject_id = 'a1' AND kind = 'ocr'
                   AND state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled')",
                [],
                |row| row.get(0),
            )
            .expect("count live corpus units");
        assert_eq!(live_corpus, 1);
    }

    /// E2a-2 (c1): attaching over a live corpus task reuses its task_id —
    /// two batches share one physical task.
    #[test]
    fn shared_corpus_task_across_batches_survives_cutover() {
        let (_dir, conn) = migrated_db();
        for (id, request_id) in [("b1", "req-1"), ("b2", "req-2")] {
            conn.execute(
                "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, planning_done, created_at, updated_at)
                 VALUES (?1, ?2, 'user', 'running', 'run', '[\"ocr\"]', 1, 1, 1)",
                rusqlite::params![id, request_id],
            )
            .expect("batch");
        }
        let first =
            admit_or_attach(&conn, "b1", "ocr", "a1", 0, "fp-a1", "ch-a1", None).expect("admit b1");
        assert!(first.created);
        let second =
            admit_or_attach(&conn, "b2", "ocr", "a1", 0, "fp-a1", "ch-a1", None).expect("admit b2");
        assert!(
            !second.created,
            "a live corpus unit must attach, never duplicate"
        );
        assert_eq!(second.task_id, first.task_id);
        let physical: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_tasks
                 WHERE kind = 'ocr' AND asset_id_snapshot = 'a1'
                   AND state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled')",
                [],
                |row| row.get(0),
            )
            .expect("count physical units");
        assert_eq!(physical, 1);
        let links: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_batch_tasks WHERE task_id = ?1",
                [&first.task_id],
                |row| row.get(0),
            )
            .expect("count links");
        assert_eq!(links, 2);
    }

    /// E2a-2 (c2): terminal rows are never resurrected. The explicit-retry
    /// path refuses non-failed units, and a fresh demand after a terminal
    /// row mints a new identity while the history row stays terminal.
    #[test]
    fn terminal_row_is_never_resurrected_only_failed_units_retry() {
        let (_dir, conn) = migrated_db();
        for (id, request_id) in [("b1", "req-1"), ("b2", "req-2")] {
            conn.execute(
                "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, planning_done, created_at, updated_at)
                 VALUES (?1, ?2, 'user', 'running', 'run', '[\"ocr\"]', 1, 1, 1)",
                rusqlite::params![id, request_id],
            )
            .expect("batch");
        }
        let first =
            admit_or_attach(&conn, "b1", "ocr", "a1", 0, "fp-a1", "ch-a1", None).expect("admit");
        conn.execute(
            "UPDATE processing_tasks SET state = 'succeeded' WHERE id = ?1",
            [&first.task_id],
        )
        .expect("succeed");
        // The explicit-retry path rejects anything that is not failed.
        assert!(
            retry_failed(&conn, "b1", Some(&first.task_id)).is_err(),
            "retrying a succeeded unit must error, not resurrect it"
        );
        let (state, cycle): (String, i64) = conn
            .query_row(
                "SELECT state, retry_cycle FROM processing_tasks WHERE id = ?1",
                [&first.task_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("terminal row untouched");
        assert_eq!(state.as_str(), "succeeded");
        assert_eq!(cycle, 0);
        // A fresh demand mints a new live identity; the terminal row is history.
        let second = admit_or_attach(&conn, "b2", "ocr", "a1", 0, "fp-a1", "ch-a1", None)
            .expect("fresh demand");
        assert!(second.created);
        assert_ne!(second.task_id, first.task_id);
        let old_state: String = conn
            .query_row(
                "SELECT state FROM processing_tasks WHERE id = ?1",
                [&first.task_id],
                |row| row.get(0),
            )
            .expect("history row");
        assert_eq!(old_state.as_str(), "succeeded");
    }

    /// E2a-2 (c3): pausing one batch keeps the other batch's demand — the
    /// shared task stays live while the paused link parks.
    #[test]
    fn pausing_one_batch_keeps_other_batch_demand() {
        let (_dir, conn) = migrated_db();
        for (id, request_id) in [("b1", "req-1"), ("b2", "req-2")] {
            conn.execute(
                "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, planning_done, created_at, updated_at)
                 VALUES (?1, ?2, 'user', 'running', 'run', '[\"ocr\"]', 1, 1, 1)",
                rusqlite::params![id, request_id],
            )
            .expect("batch");
        }
        let first =
            admit_or_attach(&conn, "b1", "ocr", "a1", 0, "fp-a1", "ch-a1", None).expect("admit b1");
        let second =
            admit_or_attach(&conn, "b2", "ocr", "a1", 0, "fp-a1", "ch-a1", None).expect("admit b2");
        assert_eq!(second.task_id, first.task_id);

        control_batch(&conn, "b1", BatchAction::Pause, None).expect("pause b1");

        let b1_link: String = conn
            .query_row(
                "SELECT request_state FROM processing_batch_tasks WHERE batch_id = 'b1' AND task_id = ?1",
                [&first.task_id],
                |row| row.get(0),
            )
            .expect("b1 link parked");
        let b2_link: String = conn
            .query_row(
                "SELECT request_state FROM processing_batch_tasks WHERE batch_id = 'b2' AND task_id = ?1",
                [&first.task_id],
                |row| row.get(0),
            )
            .expect("b2 link kept");
        assert_eq!(b1_link.as_str(), "paused");
        assert_eq!(b2_link.as_str(), "active");
        // The shared unit is still live under the composite identity.
        let live: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_tasks
                 WHERE domain = 'corpus' AND subject_kind = 'asset' AND subject_id = 'a1' AND kind = 'ocr'
                   AND state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled')",
                [],
                |row| row.get(0),
            )
            .expect("shared unit stays live");
        assert_eq!(live, 1);
    }

    #[test]
    fn tiny_admission_never_cross_attaches_or_requeues_a_legacy_flight() {
        use crate::processing::ocr::OCR_TINY_CONTRACT;
        let (_dir, conn) = batch_db();
        let manual = ensure_system_batch(&conn, "manual").unwrap();
        insert_batch(&conn, "collect", "collect-request", r#"["ocr"]"#);
        let admit = |batch, asset, contract| {
            admit_or_attach(&conn, batch, "ocr", asset, 0, "fp", contract, None)
        };
        let legacy = admit("collect", "a1", "ocr:high").unwrap();
        conn.execute(
            "UPDATE processing_tasks SET state = 'interrupted' WHERE id = ?1",
            [&legacy.task_id],
        )
        .unwrap();
        assert_eq!(
            admit(&manual, "a1", OCR_TINY_CONTRACT).unwrap_err(),
            OCR_CONTRACT_BUSY
        );
        let legacy_task = list_tasks(&conn, "collect", None, None, None, 100, 0)
            .unwrap()
            .0;
        assert_eq!(legacy_task.len(), 1);
        assert_eq!(legacy_task[0].task_id, legacy.task_id);
        assert_eq!(legacy_task[0].state, "interrupted");
        assert!(list_tasks(&conn, &manual, None, None, None, 100, 0)
            .unwrap()
            .0
            .is_empty());

        assert_eq!(
            admit_or_attach(
                &conn,
                "collect",
                "ner",
                "a2",
                0,
                "fp",
                OCR_TINY_CONTRACT,
                None
            )
            .unwrap_err(),
            "invalid_selection: PP-OCRv6 Tiny only does OCR"
        );
        let tiny = admit(&manual, "a2", OCR_TINY_CONTRACT).unwrap();
        let repeat = admit(&manual, "a2", OCR_TINY_CONTRACT).unwrap();
        assert!(!repeat.created);
        assert_eq!(repeat.task_id, tiny.task_id);
        assert_eq!(
            admit("collect", "a2", "ocr:light").unwrap_err(),
            OCR_CONTRACT_BUSY
        );
        assert_eq!(
            list_tasks(&conn, "collect", None, None, None, 100, 0)
                .unwrap()
                .0
                .len(),
            1
        );
        assert_eq!(
            list_tasks(&conn, &manual, None, None, None, 100, 0)
                .unwrap()
                .0
                .len(),
            1
        );
    }

    #[test]
    fn tiny_cross_contract_insert_loser_cannot_join_the_winner() {
        use crate::processing::ocr::OCR_TINY_CONTRACT;
        let (_dir, conn) = batch_db();
        let manual = ensure_system_batch(&conn, "manual").unwrap();
        insert_batch(&conn, "collect", "collect-request", r#"["ocr"]"#);
        // Deterministically make the competing row appear after live_task's
        // initial miss but before the outer INSERT checks the unique index.
        conn.execute_batch(
            "CREATE TEMP TRIGGER ocr_admission_race BEFORE INSERT ON processing_tasks
            WHEN NEW.kind = 'ocr' AND NEW.id NOT LIKE 'winner-%'
            BEGIN
              INSERT INTO processing_tasks
                (id, kind, asset_id_snapshot, domain, subject_kind, subject_id,
                 input_revision, input_fingerprint, contract_hash, state, created_at, updated_at)
              VALUES ('winner-' || NEW.subject_id, NEW.kind, NEW.asset_id_snapshot, NEW.domain,
                      NEW.subject_kind, NEW.subject_id, NEW.input_revision, NEW.input_fingerprint,
                      CASE WHEN NEW.subject_id = 'a1' THEN 'ocr:high' ELSE 'ocr:v6_tiny' END,
                      'interrupted', 1, 1);
            END;",
        )
        .unwrap();
        for (batch, asset, contract) in [
            (&manual[..], "a1", OCR_TINY_CONTRACT),
            ("collect", "a2", "ocr:light"),
        ] {
            assert_eq!(
                admit_or_attach(&conn, batch, "ocr", asset, 0, "fp", contract, None).unwrap_err(),
                OCR_CONTRACT_BUSY
            );
            assert_eq!(
                live_task(&conn, "corpus", "asset", asset, "ocr").unwrap(),
                Some(format!("winner-{asset}"))
            );
            assert!(list_tasks(&conn, batch, None, None, None, 100, 0)
                .unwrap()
                .0
                .is_empty());
        }
    }

    #[test]
    fn tiny_does_not_accept_a_page_while_a_sibling_can_upload_the_container() {
        use crate::processing::ocr::OCR_TINY_CONTRACT;
        let (_dir, conn) = batch_db();
        let manual = ensure_system_batch(&conn, "manual").unwrap();
        insert_batch(&conn, "collect", "collect-request", r#"["ocr"]"#);
        let legacy =
            admit_or_attach(&conn, "collect", "ocr", "a5p1", 0, "fp", "ocr:high", None).unwrap();
        conn.execute(
            "UPDATE processing_tasks SET state = 'running' WHERE id = ?1",
            [&legacy.task_id],
        )
        .unwrap();
        let admit = || {
            admit_or_attach(
                &conn,
                &manual,
                "ocr",
                "a5p2",
                0,
                "fp",
                OCR_TINY_CONTRACT,
                None,
            )
        };
        assert_eq!(admit().unwrap_err(), OCR_CONTRACT_BUSY);
        assert!(list_tasks(&conn, &manual, None, None, None, 100, 0)
            .unwrap()
            .0
            .is_empty());
        conn.execute(
            "UPDATE processing_tasks SET state = 'succeeded' WHERE id = ?1",
            [&legacy.task_id],
        )
        .unwrap();
        assert!(admit().unwrap().created);
    }

    fn save_setting(conn: &Connection, key: &str, value: &str) {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL)",
        )
        .unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO app_settings VALUES (?1, ?2)",
            [key, value],
        )
        .unwrap();
    }

    /// The contract of every OCR task the batch is linked to.
    fn ocr_contracts(conn: &Connection, batch: &str) -> Vec<String> {
        conn.prepare(
            "SELECT t.contract_hash FROM processing_batch_tasks l
             JOIN processing_tasks t ON t.id = l.task_id
             WHERE l.batch_id = ?1 AND l.kind = 'ocr' ORDER BY t.asset_id_snapshot",
        )
        .unwrap()
        .query_map([batch], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
    }

    #[test]
    fn a_batch_plans_ocr_with_the_engine_its_operation_and_the_settings_name() {
        const TINY: &str = "ocr:v6_tiny";
        let ocrl = r#"["ocr", "ocr_local_light"]"#;
        let plain = r#"["ocr"]"#;
        let local_high = r#"["ocr", "ocr_local_high"]"#;
        // (operations, OCRH mode, OCRL engine, contract in Lite, in Pro)
        for (operations, ocrh_mode, ocrl_engine, lite, pro) in [
            (ocrl, None, None, TINY, "ocr:light"),
            (ocrl, Some("glm_ocr"), Some("tiny"), TINY, TINY),
            (ocrl, Some("auto"), None, TINY, "ocr:light"),
            (ocrl, None, Some("other"), TINY, "ocr:light"),
            (ocrl, Some("glm_ocr"), Some("v5_latin"), TINY, "ocr:light"),
            (ocrl, Some("local"), Some("v5_latin"), TINY, "ocr:light"),
            (plain, None, None, "ocr:light", "ocr:light"),
            (plain, Some("local"), Some("tiny"), "ocr:light", TINY),
            (
                plain,
                Some("local"),
                Some("v5_latin"),
                "ocr:light",
                "ocr:light",
            ),
            (plain, Some("glm_ocr"), None, "ocr:high", "ocr:high"),
            (plain, Some("auto"), None, "ocr:high", "ocr:high"),
            (local_high, Some("local"), None, "ocr:high", "ocr:high"),
        ] {
            let (_dir, conn) = batch_db();
            for (key, value) in [("ocrh_mode", ocrh_mode), ("ocrl_engine", ocrl_engine)] {
                if let Some(value) = value {
                    save_setting(&conn, key, value);
                }
            }
            insert_batch(&conn, "b1", "req-1", operations);
            prepare_membership(&conn, "b1", &["c1".to_string()]).unwrap();
            assert!(advance_planning(&conn, "b1", 10, 200).unwrap());
            let expected = if cfg!(feature = "local-ml") {
                pro
            } else {
                lite
            };
            assert_eq!(
                ocr_contracts(&conn, "b1"),
                [expected, expected],
                "{operations} {ocrh_mode:?} {ocrl_engine:?}"
            );
            // Only the shared engine's pages need the downloaded package.
            assert_eq!(
                read_batch_snapshot(&conn, "b1")
                    .unwrap()
                    .needs_shared_ocr_engine,
                expected == TINY,
                "{operations} {ocrh_mode:?} {ocrl_engine:?}"
            );
        }
    }

    #[test]
    fn an_ocrl_batch_keeps_its_engine_when_the_settings_change_halfway() {
        for (before, after) in [("tiny", "v5_latin"), ("v5_latin", "tiny")] {
            for operations in [r#"["ocr", "ocr_local_light"]"#, r#"["ocr"]"#] {
                let (_dir, conn) = batch_db();
                save_setting(&conn, "ocrl_engine", before);
                insert_batch(&conn, "b1", "req-1", operations);
                prepare_membership(&conn, "b1", &["c1".to_string()]).unwrap();
                assert!(!advance_planning(&conn, "b1", 1, 1).unwrap());
                let planned = ocr_contracts(&conn, "b1");
                assert_eq!(planned.len(), 1);

                save_setting(&conn, "ocrl_engine", after);
                assert!(advance_planning(&conn, "b1", 20, 1).unwrap());
                assert_eq!(
                    ocr_contracts(&conn, "b1"),
                    [planned[0].clone(), planned[0].clone()],
                    "{operations} {before} -> {after}"
                );
            }
        }
    }

    #[test]
    fn stored_light_and_high_tasks_keep_their_contract_through_a_claim() {
        let (_dir, conn) = batch_db();
        save_setting(&conn, "ocrl_engine", "tiny");
        insert_batch(&conn, "b1", "req-1", r#"["ocr"]"#);
        for (asset, contract) in [("a1", "ocr:light"), ("a5p1", "ocr:high")] {
            admit_or_attach(&conn, "b1", "ocr", asset, 0, "", contract, None).unwrap();
        }
        prepare_membership(&conn, "b1", &["c1".to_string()]).unwrap();
        advance_planning(&conn, "b1", 10, 200).unwrap();
        let mut claimed = Vec::new();
        while let Some(task) = claim_next(&conn, "s", &["ocr"], 1).unwrap() {
            claimed.push((task.asset_id, task.contract_hash));
        }
        claimed.sort();
        assert_eq!(
            claimed,
            [
                ("a1".to_string(), "ocr:light".to_string()),
                ("a5p1".to_string(), "ocr:high".to_string()),
            ]
        );
    }

    #[test]
    fn an_ocrl_batch_waits_for_preprocess_and_its_derived_work_waits_for_it() {
        let (_dir, conn) = batch_db();
        save_setting(&conn, "ocrl_engine", "tiny");
        insert_batch(
            &conn,
            "b1",
            "req-1",
            r#"["preprocess", "ocr", "ocr_local_light", "embeddings", "ner"]"#,
        );
        prepare_membership(&conn, "b1", &["c1".to_string()]).unwrap();
        advance_planning(&conn, "b1", 10, 200).unwrap();
        let task = |kind| {
            live_task(&conn, "corpus", "asset", "a1", kind)
                .unwrap()
                .unwrap()
        };
        let (preprocess, ocr) = (task("preprocess"), task("ocr"));
        assert!(ocr_contracts(&conn, "b1")
            .iter()
            .all(|contract| contract == "ocr:v6_tiny"));
        assert_eq!(dependency_of(&conn, "b1", &ocr), Some(preprocess.clone()));
        assert_eq!(state_of(&conn, &ocr), "blocked");
        for kind in ["embedding", "ner"] {
            assert_eq!(dependency_of(&conn, "b1", &task(kind)), Some(ocr.clone()));
            assert_eq!(state_of(&conn, &task(kind)), "blocked");
        }
        let settle = |id: &str| {
            conn.execute(
                "UPDATE processing_tasks SET state = 'succeeded' WHERE id = ?1",
                [id],
            )
            .unwrap()
        };
        settle(&preprocess);
        assert_eq!(state_of(&conn, &ocr), "pending");
        settle(&ocr);
        for kind in ["embedding", "ner"] {
            assert_eq!(state_of(&conn, &task(kind)), "pending");
        }
    }

    /// The same contract serves the button and the batches: the requests
    /// linked to the task say whether it reads past the text layer.
    #[test]
    fn an_ocrl_task_reads_past_native_text_only_when_somebody_asked_for_it() {
        let ocrl = r#"["ocr", "ocr_local_light"]"#;
        let with_native = r#"["ocr", "ocr_include_native", "ocr_local_light"]"#;
        for (operations, native_pages) in [(ocrl, false), (with_native, true)] {
            let (_dir, conn) = batch_db();
            save_setting(&conn, "ocrl_engine", "tiny");
            insert_batch(&conn, "b1", "req-1", operations);
            prepare_membership(&conn, "b1", &["c1".to_string()]).unwrap();
            advance_planning(&conn, "b1", 10, 200).unwrap();
            // a4 is the page whose only text is its native layer.
            let admitted = live_task(&conn, "corpus", "asset", "a4", "ocr").unwrap();
            assert_eq!(admitted.is_some(), native_pages);
            let shared = live_task(&conn, "corpus", "asset", "a1", "ocr")
                .unwrap()
                .unwrap();
            assert_eq!(
                ocr_task_includes_native(&conn, &shared).unwrap(),
                native_pages
            );

            // The button on a page the batch has queued joins its task.
            let manual = ensure_system_batch(&conn, "manual").unwrap();
            let pressed =
                admit_or_attach(&conn, &manual, "ocr", "a1", 0, "", "ocr:v6_tiny", None).unwrap();
            assert_eq!((pressed.task_id, pressed.created), (shared.clone(), false));
            assert!(ocr_task_includes_native(&conn, &shared).unwrap());
        }
    }

    #[test]
    fn batch_planning_waits_for_tiny_without_owning_its_flight() {
        use crate::processing::ocr::OCR_TINY_CONTRACT;
        let (_dir, conn) = batch_db();
        let manual = ensure_system_batch(&conn, "manual").unwrap();
        let tiny = admit_or_attach(
            &conn,
            &manual,
            "ocr",
            "a1",
            0,
            "fp",
            OCR_TINY_CONTRACT,
            None,
        )
        .unwrap();
        // In both variants a batch the shared engine does not read.
        save_setting(&conn, "ocrh_mode", "glm_ocr");
        insert_batch(&conn, "collect", "collect-request", r#"["ocr"]"#);
        prepare_membership(&conn, "collect", &["c1".to_string()]).unwrap();
        assert!(!advance_planning(&conn, "collect", 1, 200).unwrap());
        let last_error = || read_batch_snapshot(&conn, "collect").unwrap().last_error;
        assert_eq!(last_error().as_deref(), Some(OCR_CONTRACT_BUSY));
        assert!(list_tasks(&conn, "collect", None, None, None, 100, 0)
            .unwrap()
            .0
            .is_empty());
        conn.execute(
            "UPDATE processing_tasks SET state = 'failed' WHERE id = ?1",
            [&tiny.task_id],
        )
        .unwrap();
        assert!(advance_planning(&conn, "collect", 10, 200).unwrap());
        assert_eq!(last_error(), None);
        let legacy = live_task(&conn, "corpus", "asset", "a1", "ocr")
            .unwrap()
            .unwrap();
        assert_ne!(legacy, tiny.task_id);
    }

    /// E2a-2 (d): two connections admitting the same corpus unit at once
    /// converge on exactly one physical task — one creator, one attacher —
    /// with both batches linked. The INSERT OR IGNORE + race-fallback path
    /// rests on the composite unique after the cutover.
    #[test]
    fn concurrent_double_admit_yields_single_shared_task() {
        let (dir, _held) = migrated_db();
        let db_path = dir.path().join("entropia.sqlite");
        {
            let conn = crate::db::open::open_archive_connection(&db_path).expect("open");
            for (id, request_id) in [("b1", "req-1"), ("b2", "req-2")] {
                conn.execute(
                    "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, planning_done, created_at, updated_at)
                     VALUES (?1, ?2, 'user', 'running', 'run', '[\"ocr\"]', 1, 1, 1)",
                    rusqlite::params![id, request_id],
                )
                .expect("batch");
            }
        }
        // Both admitters run on archive connections, so the busy_timeout the
        // queue requires is active on each side of the race.
        let probe = crate::db::open::open_archive_connection(&db_path).expect("probe");
        let busy_timeout: i64 = probe
            .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
            .expect("read busy_timeout");
        assert!(busy_timeout > 0, "the race must run with busy_timeout set");
        drop(probe);

        let barrier = std::sync::Barrier::new(2);
        let (first, second) = std::thread::scope(|scope| {
            let a = scope.spawn(|| {
                let conn = crate::db::open::open_archive_connection(&db_path).expect("open worker");
                barrier.wait();
                admit_or_attach(&conn, "b1", "ocr", "a1", 0, "fp-a1", "ch-a1", None)
                    .expect("concurrent admit")
            });
            let b = scope.spawn(|| {
                let conn = crate::db::open::open_archive_connection(&db_path).expect("open worker");
                barrier.wait();
                admit_or_attach(&conn, "b2", "ocr", "a1", 0, "fp-a1", "ch-a1", None)
                    .expect("concurrent admit")
            });
            (a.join().expect("worker b1"), b.join().expect("worker b2"))
        });

        assert!(
            first.created != second.created,
            "exactly one admitter must create, the other must attach"
        );
        assert_eq!(first.task_id, second.task_id);
        let conn = crate::db::open::open_archive_connection(&db_path).expect("reopen");
        let physical: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_tasks
                 WHERE kind = 'ocr' AND asset_id_snapshot = 'a1'
                   AND state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled')",
                [],
                |row| row.get(0),
            )
            .expect("count physical units");
        assert_eq!(physical, 1);
        let links: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_batch_tasks WHERE task_id = ?1",
                [&first.task_id],
                |row| row.get(0),
            )
            .expect("count links");
        assert_eq!(links, 2);
    }

    #[test]
    fn a_committed_task_survives_closing_and_reopening_the_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let db_path = dir.path().join("entropia.sqlite");
        {
            let conn = crate::db::open::open_archive_connection(&db_path).expect("open");
            conn.execute_batch("CREATE TABLE collections (id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);")
                .expect("collections");
            conn.execute_batch("CREATE TABLE items (id TEXT PRIMARY KEY, title TEXT NOT NULL, collection_id TEXT NOT NULL, metadata TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);")
                .expect("items");
            conn.execute_batch("CREATE TABLE assets (id TEXT PRIMARY KEY, item_id TEXT NOT NULL, path TEXT NOT NULL, type TEXT NOT NULL, created_at INTEGER NOT NULL);")
                .expect("assets");
            conn.execute_batch("CREATE TABLE extractions (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE, text_content TEXT NOT NULL, method TEXT NOT NULL, confidence REAL, created_at INTEGER NOT NULL);")
                .expect("extractions");
            conn.execute_batch("CREATE TABLE transcriptions (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE, text_content TEXT NOT NULL, language TEXT, duration_ms INTEGER, model TEXT NOT NULL, segments TEXT, confidence REAL, created_at INTEGER NOT NULL);")
                .expect("transcriptions");
            conn.execute_batch("CREATE TABLE _migrations (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE, applied_at INTEGER NOT NULL);")
                .expect("tracking");
            conn.execute_batch(&format!("BEGIN IMMEDIATE;\n{MIGRATION_SQL}\nCOMMIT;"))
                .expect("apply 0032");
            conn.execute(
                "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
                [MIGRATION_NAME],
            )
            .expect("track");
            conn.execute_batch(MIGRATION_0033_SQL).expect("apply 0033");
            conn.execute(
                "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
                [MIGRATION_0033_NAME],
            )
            .expect("track 0033");
            conn.execute_batch(MIGRATION_0038_SQL).expect("apply 0038");
            conn.execute(
                "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, state, created_at, updated_at) VALUES ('t1', 'ocr', 'a1', 'succeeded', 1, 1)",
                [],
            )
            .expect("insert task");
        }
        // Process "death": drop every connection, then reopen the same file.
        let reopened = crate::db::open::open_archive_connection(&db_path).expect("reopen");
        assert!(is_schema_ready(&reopened).expect("check"));
        let state: String = reopened
            .query_row(
                "SELECT state FROM processing_tasks WHERE id = 't1'",
                [],
                |row| row.get(0),
            )
            .expect("task survived the restart");
        assert_eq!(state, "succeeded");
    }

    #[test]
    fn the_active_task_exclusion_rejects_a_second_live_writer() {
        let (_dir, conn) = migrated_db();
        conn.execute(
            "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, state, created_at, updated_at) VALUES ('t1', 'ocr', 'a1', 'pending', 1, 1)",
            [],
        )
        .expect("first admission");
        let second = conn.execute(
            "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, state, created_at, updated_at) VALUES ('t2', 'ocr', 'a1', 'pending', 1, 1)",
            [],
        );
        assert!(
            second.is_err(),
            "two live rows for one operation+asset would let two workers compute twice"
        );
    }

    #[test]
    fn source_text_writes_bump_the_asset_revision() {
        let (_dir, conn) = migrated_db();
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, created_at) VALUES ('a1', 'i1', 'p', 'image', 1)",
            [],
        )
        .expect("asset");
        conn.execute(
            "INSERT INTO extractions (id, asset_id, text_content, method, created_at) VALUES ('e1', 'a1', 'hola', 'ocr', 1)",
            [],
        )
        .expect("extraction");
        let rev: i64 = conn
            .query_row(
                "SELECT source_revision FROM processing_asset_revisions WHERE asset_id = 'a1'",
                [],
                |row| row.get(0),
            )
            .expect("revision bumped by the trigger");
        assert_eq!(rev, 1);
        conn.execute(
            "UPDATE extractions SET text_content = 'hola mundo' WHERE id = 'e1'",
            [],
        )
        .expect("edit");
        let rev: i64 = conn
            .query_row(
                "SELECT source_revision FROM processing_asset_revisions WHERE asset_id = 'a1'",
                [],
                |row| row.get(0),
            )
            .expect("revision bumped again");
        assert_eq!(rev, 2);
    }

    #[test]
    fn invalid_states_are_rejected_by_check_constraints() {
        let (_dir, conn) = migrated_db();
        let bad = conn.execute(
            "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, state, created_at, updated_at) VALUES ('t9', 'ocr', 'a9', 'finished', 1, 1)",
            [],
        );
        assert!(
            bad.is_err(),
            "'finished' is not a task state: the UI must never invent one"
        );
    }
    // ── Unidad 2: admission, eligibility, invalidation ──────────────────────

    fn batch_db() -> (tempfile::TempDir, Connection) {
        use crate::nlp::embeddings as emb;
        let (dir, conn) = migrated_db();
        std::fs::write(
            dir.path().join("a5.pdf"),
            include_bytes!("../../tests/fixtures/pdf-aes128-owner-password.pdf"),
        )
        .unwrap();
        conn.execute_batch(
            "CREATE TABLE vec_assets(asset_id TEXT PRIMARY KEY, item_id TEXT NOT NULL,
               embedding BLOB NOT NULL, embedding_model TEXT NOT NULL DEFAULT 'legacy',
               embedding_contract TEXT NOT NULL DEFAULT 'legacy',
               dimensions INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE rag_chunks(id TEXT PRIMARY KEY, asset_id TEXT NOT NULL,
               item_id TEXT NOT NULL, source_kind TEXT NOT NULL, source_id TEXT NOT NULL,
               chunk_ordinal INTEGER NOT NULL, text_content TEXT NOT NULL,
               start_char INTEGER NOT NULL, end_char INTEGER NOT NULL,
               source_text_hash TEXT NOT NULL, chunking_contract TEXT NOT NULL,
               embedding BLOB NOT NULL, embedding_model TEXT NOT NULL,
               embedding_contract TEXT NOT NULL, dimensions INTEGER NOT NULL);
             CREATE TABLE llm_results(id TEXT PRIMARY KEY, target_id TEXT NOT NULL,
               target_type TEXT NOT NULL, job_type TEXT NOT NULL, result TEXT NOT NULL,
               created_at INTEGER NOT NULL);",
        )
        .expect("embedding tables");
        conn.execute(
            "INSERT INTO collections (id, name, created_at, updated_at) VALUES
               ('c1', 'legajo', 1, 1), ('c2', 'fotos', 2, 2)",
            [],
        )
        .expect("collections");
        conn.execute(
            "INSERT INTO items (id, title, collection_id, created_at, updated_at) VALUES
               ('i1', 'doc', 'c1', 1, 1), ('i2', 'foto', 'c2', 2, 2)",
            [],
        )
        .expect("items");
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, created_at) VALUES
               ('a1', 'i1', 'a1.png', 'image', 1),
               ('a2', 'i1', 'a2.png', 'image', 2),
               ('a3', 'i1', 'a3.mp3', 'audio', 3),
               ('a4', 'i1', 'a4.pdf', 'pdf', 4),
               ('a5', 'i1', 'a5.pdf', 'pdf', 5),
               ('a5p1', 'i1', 'a5p1.png', 'image', 6),
               ('a5p2', 'i1', 'a5p2.png', 'image', 7),
               ('a6', 'i2', 'a6.png', 'image', 8),
               ('a7', 'i1', 'a7.png', 'image', 9)",
            [],
        )
        .expect("assets");
        conn.execute(
            "UPDATE assets SET parent_asset_id = 'a5', page_number = 1 WHERE id = 'a5p1'",
            [],
        )
        .expect("page 1");
        conn.execute(
            "UPDATE assets SET parent_asset_id = 'a5', page_number = 2 WHERE id = 'a5p2'",
            [],
        )
        .expect("page 2");
        let short_text = "hola mundo, texto con contenido suficiente".to_string();
        let long_text = "lorem ipsum ".repeat(200);
        conn.execute(
            "INSERT INTO extractions (id, asset_id, text_content, method, created_at) VALUES
               ('e2', 'a2', ?1, 'ocr', 1),
               ('e4', 'a4', 'texto nativo del pdf', 'native', 1),
               ('e5p2', 'a5p2', 'texto de la pagina dos', 'ocr', 1),
               ('e7', 'a7', ?2, 'ocr', 1)",
            rusqlite::params![short_text, long_text],
        )
        .expect("extractions");
        conn.execute(
            "INSERT INTO transcriptions (id, asset_id, text_content, model, created_at)
             VALUES ('t6', 'a6', 'texto hablado en el audio', 'whisper', 1)",
            [],
        )
        .expect("transcriptions");
        // a2: current vector + complete chunk set → Fresh.
        conn.execute(
            "INSERT INTO vec_assets (asset_id, item_id, embedding, embedding_model, embedding_contract, dimensions)
             VALUES ('a2', 'i1', zeroblob(16), ?1, ?2, ?3)",
            rusqlite::params![
                emb::CANONICAL_EMBEDDING_MODEL,
                emb::CANONICAL_EMBEDDING_CONTRACT_V1,
                emb::CANONICAL_EMBEDDING_DIMENSIONS as i64,
            ],
        )
        .expect("a2 vector");
        insert_matching_chunks(&conn, "a2", "i1", "e2", &short_text);
        // a6: legacy vector → ContractMismatch.
        conn.execute(
            "INSERT INTO vec_assets (asset_id, item_id, embedding, embedding_model, embedding_contract, dimensions)
             VALUES ('a6', 'i2', zeroblob(16), 'legacy', 'legacy', 0)",
            [],
        )
        .expect("a6 legacy vector");
        // a7: current vector but no chunks → IncompleteChunks.
        conn.execute(
            "INSERT INTO vec_assets (asset_id, item_id, embedding, embedding_model, embedding_contract, dimensions)
             VALUES ('a7', 'i1', zeroblob(16), ?1, ?2, ?3)",
            rusqlite::params![
                emb::CANONICAL_EMBEDDING_MODEL,
                emb::CANONICAL_EMBEDDING_CONTRACT_V1,
                emb::CANONICAL_EMBEDDING_DIMENSIONS as i64,
            ],
        )
        .expect("a7 vector");
        (dir, conn)
    }

    fn insert_matching_chunks(
        conn: &Connection,
        asset_id: &str,
        item_id: &str,
        source_id: &str,
        text: &str,
    ) {
        use crate::nlp::embeddings as emb;
        let source = emb::RagChunkSource {
            asset_id: asset_id.to_string(),
            item_id: item_id.to_string(),
            source_kind: emb::RagChunkSourceKind::Extraction,
            source_id: source_id.to_string(),
            text: text.to_string(),
        };
        for draft in emb::plan_rag_chunks(&source).expect("plan fixture chunks") {
            conn.execute(
                "INSERT INTO rag_chunks (id, asset_id, item_id, source_kind, source_id, chunk_ordinal,
                   text_content, start_char, end_char, source_text_hash, chunking_contract,
                   embedding, embedding_model, embedding_contract, dimensions)
                 VALUES (?1, ?2, ?3, 'extraction', ?4, ?5, ?6, ?7, ?8, ?9, ?10, zeroblob(8), ?11, ?12, ?13)",
                rusqlite::params![
                    draft.id,
                    draft.asset_id,
                    draft.item_id,
                    draft.source_id,
                    draft.chunk_ordinal as i64,
                    draft.text_content,
                    draft.start_char as i64,
                    draft.end_char as i64,
                    draft.source_text_hash,
                    draft.chunking_contract,
                    emb::CANONICAL_EMBEDDING_MODEL,
                    emb::CANONICAL_EMBEDDING_CONTRACT_V1,
                    emb::CANONICAL_EMBEDDING_DIMENSIONS as i64,
                ],
            )
            .expect("insert fixture chunk");
        }
    }

    fn insert_batch(conn: &Connection, id: &str, request: &str, ops: &str) {
        conn.execute(
            "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, created_at, updated_at)
             VALUES (?1, ?2, 'user', 'preparing', 'run', ?3, 1, 1)",
            rusqlite::params![id, request, ops],
        )
        .expect("insert batch");
    }

    fn task_count(conn: &Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM processing_tasks", [], |row| {
            row.get(0)
        })
        .expect("count tasks")
    }

    fn member_class(conn: &Connection, batch: &str, asset: &str) -> (String, String) {
        conn.query_row(
            "SELECT classification, reason FROM processing_batch_members WHERE batch_id = ?1 AND asset_id_snapshot = ?2",
            rusqlite::params![batch, asset],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("read member")
    }

    #[test]
    fn ocr_rule_distinguishes_missing_done_unsupported_and_parents() {
        use super::super::eligibility::{ocr_decision, OcrDecision};
        let (_dir, conn) = batch_db();
        assert_eq!(
            ocr_decision(&conn, "a1").expect("a1"),
            OcrDecision::Eligible
        );
        assert!(matches!(
            ocr_decision(&conn, "a2").expect("a2"),
            OcrDecision::AlreadyDone { .. }
        ));
        // Native extraction satisfies the text need: no rasterization.
        assert!(matches!(
            ocr_decision(&conn, "a4").expect("a4"),
            OcrDecision::AlreadyDone { .. }
        ));
        assert!(matches!(
            ocr_decision(&conn, "a3").expect("a3"),
            OcrDecision::UnsupportedType { .. }
        ));
        assert!(matches!(
            ocr_decision(&conn, "a5").expect("a5"),
            OcrDecision::ParentHasPages { page_count: 2 }
        ));
        assert_eq!(
            ocr_decision(&conn, "a5p1").expect("a5p1"),
            OcrDecision::Eligible
        );
    }

    #[test]
    fn empty_successful_ocr_is_done_not_missing() {
        use super::super::eligibility::{ocr_decision, OcrDecision};
        let (_dir, conn) = batch_db();
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, created_at) VALUES ('ae', 'i1', 'ae.png', 'image', 10)",
            [],
        )
        .expect("asset");
        conn.execute(
            "INSERT INTO extractions (id, asset_id, text_content, method, created_at) VALUES ('ee', 'ae', '', 'ocr', 1)",
            [],
        )
        .expect("empty extraction");
        // Empty text with a canonical row means "recognized nothing", not
        // "never ran": requeueing it would loop forever on blank pages.
        assert!(matches!(
            ocr_decision(&conn, "ae").expect("ae"),
            OcrDecision::AlreadyDone { .. }
        ));
    }

    #[test]
    fn embedding_rule_covers_fresh_stale_and_textless() {
        use super::super::eligibility::{
            embedding_decision, EmbeddingDecision, EmbeddingStaleReason,
        };
        let (_dir, conn) = batch_db();
        assert_eq!(
            embedding_decision(&conn, "a2").expect("a2"),
            EmbeddingDecision::Fresh
        );
        assert_eq!(
            embedding_decision(&conn, "a1").expect("a1"),
            EmbeddingDecision::NoSourceText
        );
        assert_eq!(
            embedding_decision(&conn, "a4").expect("a4"),
            EmbeddingDecision::Eligible {
                reason: EmbeddingStaleReason::MissingVector
            }
        );
        assert_eq!(
            embedding_decision(&conn, "a6").expect("a6"),
            EmbeddingDecision::Eligible {
                reason: EmbeddingStaleReason::ContractMismatch
            }
        );
        assert_eq!(
            embedding_decision(&conn, "a7").expect("a7"),
            EmbeddingDecision::Eligible {
                reason: EmbeddingStaleReason::IncompleteChunks
            }
        );
    }

    #[test]
    fn editing_source_text_invalidates_fresh_embeddings() {
        use super::super::eligibility::{
            embedding_decision, EmbeddingDecision, EmbeddingStaleReason,
        };
        let (_dir, conn) = batch_db();
        // Simulate Unidad 4 completion: the embedding run records which
        // revision it published.
        conn.execute(
            "UPDATE processing_asset_revisions SET embedding_completed_revision = source_revision WHERE asset_id = 'a2'",
            [],
        )
        .expect("completion marker");
        assert_eq!(
            embedding_decision(&conn, "a2").expect("a2 fresh"),
            EmbeddingDecision::Fresh
        );
        // The invalidation trigger (0032) bumps the revision in the same
        // transaction as the text edit — no UI refresh needed.
        conn.execute(
            "UPDATE extractions SET text_content = 'texto corregido' WHERE id = 'e2'",
            [],
        )
        .expect("edit source");
        assert_eq!(
            embedding_decision(&conn, "a2").expect("a2 stale"),
            EmbeddingDecision::Eligible {
                reason: EmbeddingStaleReason::SourceChanged
            }
        );
    }

    #[test]
    fn batches_preserve_manual_text_at_planning_and_claim() {
        use crate::asset_history::{
            record, record_text_edit, ProcessEvent, PROCESS_TEXT_EDIT, TEST_DDL,
        };
        for (operations, kind) in [
            (r#"["ocr", "ocr_include_native"]"#, "ocr"),
            (r#"["ocr_correction"]"#, "ocr_correction"),
        ] {
            for edit_before_plan in [true, false] {
                let (_dir, conn) = batch_db();
                conn.execute_batch(TEST_DDL).unwrap();
                if kind == "ocr_correction" && edit_before_plan {
                    conn.execute(
                        "INSERT INTO llm_results (id, target_id, target_type, job_type, result, created_at) VALUES ('manual-test', 'a4', 'asset', 'correct_ocr', 'old correction', 1)", [],
                    ).unwrap();
                    record(&conn, &ProcessEvent::new("a4", "ocr_correction", "test")).unwrap();
                }
                if edit_before_plan {
                    record_text_edit(&conn, "a4", PROCESS_TEXT_EDIT, "manual text");
                    conn.execute(
                        "UPDATE extractions SET edited_by_hand_at = 1 WHERE asset_id = 'a4'",
                        [],
                    )
                    .unwrap();
                }
                conn.execute(
                    "UPDATE extractions SET text_content='manual text' WHERE asset_id='a4'",
                    [],
                )
                .unwrap();
                insert_batch(&conn, "b1", "req-1", operations);
                prepare_membership(&conn, "b1", &["c1".to_string()]).unwrap();
                advance_planning(&conn, "b1", 10, 200).unwrap();
                if edit_before_plan {
                    assert_eq!(member_class(&conn, "b1", "a4").0, "already_done");
                    assert!(member_class(&conn, "b1", "a4").1.contains("edited_by_hand"));
                    assert!(live_task(&conn, "corpus", "asset", "a4", kind)
                        .unwrap()
                        .is_none());
                } else {
                    assert_eq!(member_class(&conn, "b1", "a4").0, "admitted");
                    record_text_edit(&conn, "a4", PROCESS_TEXT_EDIT, "manual text");
                    conn.execute(
                        "UPDATE extractions SET edited_by_hand_at = 1 WHERE asset_id = 'a4'",
                        [],
                    )
                    .unwrap();
                }
                while let Some(task) = claim_next(&conn, "s", &[kind], 1).unwrap() {
                    assert_ne!(task.asset_id, "a4", "manual text must not be claimed");
                }
                assert_eq!(extraction_text(&conn, "a4"), "manual text");
            }
        }
    }

    #[test]
    fn automatic_text_after_manual_edit_reopens_correction() {
        use super::super::eligibility::{correction_decision, CorrectionDecision};
        use crate::asset_history::{
            record, record_text_edit, ProcessEvent, PROCESS_TEXT_EDIT, TEST_DDL,
        };
        for process in [
            "ocr",
            "ocr_correction",
            "ocr_restore",
            "layout_box_ocr",
            "text_replace",
        ] {
            let (_dir, conn) = batch_db();
            conn.execute_batch(TEST_DDL).unwrap();
            assert_eq!(
                correction_decision(&conn, "a4").unwrap(),
                CorrectionDecision::Eligible
            );
            record_text_edit(&conn, "a4", PROCESS_TEXT_EDIT, "manual");
            conn.execute(
                "UPDATE extractions SET edited_by_hand_at = 1 WHERE asset_id = 'a4'",
                [],
            )
            .unwrap();
            assert_ne!(
                correction_decision(&conn, "a4").unwrap(),
                CorrectionDecision::Eligible
            );
            record(&conn, &ProcessEvent::new("a4", process, "test")).unwrap();
            conn.execute(
                "UPDATE extractions SET edited_by_hand_at = NULL WHERE asset_id = 'a4'",
                [],
            )
            .unwrap();
            assert_eq!(
                correction_decision(&conn, "a4").unwrap(),
                CorrectionDecision::Eligible
            );
        }
    }

    #[test]
    fn including_native_text_admits_and_claims_native_pages_only() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr", "ocr_include_native"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        advance_planning(&conn, "b1", 10, 200).expect("plan");
        let (class_a4, reason_a4) = member_class(&conn, "b1", "a4");
        assert_eq!(class_a4, "admitted", "{reason_a4}");
        assert!(reason_a4.contains("ocr:admit"), "{reason_a4}");
        // A page an OCR engine already processed stays done.
        let (class_a2, _) = member_class(&conn, "b1", "a2");
        assert_eq!(class_a2, "already_done");
        let mut claimed = Vec::new();
        while let Some(task) = claim_next(&conn, "s", &["ocr"], 1).expect("claim") {
            // The engine is told to read past the PDF's text layer (#250).
            assert!(
                ocr_task_includes_native(&conn, &task.task_id).unwrap(),
                "{}",
                task.asset_id
            );
            claimed.push(task.asset_id);
        }
        claimed.sort();
        assert_eq!(claimed, vec!["a1", "a4", "a5p1"]);
    }

    #[test]
    fn a_batch_without_native_text_lets_the_engine_keep_the_text_layer() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        advance_planning(&conn, "b1", 10, 200).expect("plan");
        let task = claim_next(&conn, "s", &["ocr"], 1)
            .expect("claim")
            .expect("one OCR task");
        assert!(!ocr_task_includes_native(&conn, &task.task_id).unwrap());
    }

    #[test]
    fn an_ocr_the_person_asks_for_reads_past_the_text_layer() {
        let (_dir, conn) = batch_db();
        let manual = ensure_system_batch(&conn, "manual").unwrap();
        let admitted =
            admit_or_attach(&conn, &manual, "ocr", "a4", 0, "", "ocr:high", None).unwrap();
        assert!(ocr_task_includes_native(&conn, &admitted.task_id).unwrap());
        // A request that was withdrawn no longer counts.
        conn.execute(
            "UPDATE processing_batch_tasks SET request_state='cancelled' WHERE task_id=?1",
            [&admitted.task_id],
        )
        .unwrap();
        assert!(!ocr_task_includes_native(&conn, &admitted.task_id).unwrap());
    }

    #[test]
    fn native_pages_stay_excluded_by_default() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        advance_planning(&conn, "b1", 10, 200).expect("plan");
        let (class_a4, reason_a4) = member_class(&conn, "b1", "a4");
        assert_eq!(class_a4, "already_done");
        assert!(
            reason_a4.contains("ocr:already_done(native)"),
            "{reason_a4}"
        );
        assert!(live_task(&conn, "corpus", "asset", "a4", "ocr")
            .unwrap()
            .is_none());
    }

    #[test]
    fn prepare_and_classify_admits_exactly_the_missing_work() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr", "embeddings"]"#);
        let added = prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        assert_eq!(added, 8, "every c1 asset snapshotted exactly once");
        let page = classify_batch_page(&conn, "b1", 200).expect("classify");
        assert_eq!(page.processed, 8);
        assert!(!page.done, "done flips on the draining call");
        let drain = classify_batch_page(&conn, "b1", 200).expect("drain");
        assert!(drain.done);
        // OCR tasks: a1, a5p1. Embeddings: a1(wait), a4, a5p1(wait), a5p2, a7.
        assert_eq!(task_count(&conn), 7);
        let (class_a2, _) = member_class(&conn, "b1", "a2");
        assert_eq!(class_a2, "already_done");
        let (class_a3, _) = member_class(&conn, "b1", "a3");
        assert_eq!(class_a3, "unsupported_type");
        let (class_a5, _) = member_class(&conn, "b1", "a5");
        assert_eq!(class_a5, "parent_has_pages");
        let (class_a1, reason_a1) = member_class(&conn, "b1", "a1");
        assert_eq!(class_a1, "admitted");
        assert!(reason_a1.contains("ocr:admit"), "{reason_a1}");
        // The embedding blocked on OCR carries the dependency link.
        let dep: Option<String> = conn
            .query_row(
                "SELECT dependency_task_id FROM processing_batch_tasks WHERE batch_id = 'b1' AND kind = 'embedding' AND asset_id_snapshot = 'a1'",
                [],
                |row| row.get(0),
            )
            .expect("dependency link");
        assert_eq!(
            dep,
            live_task(&conn, "corpus", "asset", "a1", "ocr").unwrap()
        );
        let state: String = conn
            .query_row(
                "SELECT state FROM processing_tasks WHERE kind = 'embedding' AND asset_id_snapshot = 'a1'",
                [],
                |row| row.get(0),
            )
            .expect("blocked state");
        assert_eq!(state, "blocked");
    }

    fn extraction_text(conn: &Connection, asset_id: &str) -> String {
        conn.query_row(
            "SELECT text_content FROM extractions WHERE asset_id = ?1",
            [asset_id],
            |row| row.get(0),
        )
        .expect("extraction text")
    }

    fn state_of(conn: &Connection, task_id: &str) -> String {
        conn.query_row(
            "SELECT state FROM processing_tasks WHERE id = ?1",
            [task_id],
            |row| row.get(0),
        )
        .expect("task state")
    }

    fn dependency_of(conn: &Connection, batch: &str, task_id: &str) -> Option<String> {
        conn.query_row(
            "SELECT dependency_task_id FROM processing_batch_tasks WHERE batch_id = ?1 AND task_id = ?2",
            rusqlite::params![batch, task_id],
            |row| row.get(0),
        )
        .expect("dependency link")
    }

    fn kinds_of(conn: &Connection, batch: &str) -> Vec<(String, i64)> {
        read_batch_snapshot(conn, batch)
            .expect("snapshot")
            .tasks_by_kind
    }

    fn count_kind(conn: &Connection, batch: &str, kind: &str) -> i64 {
        kinds_of(conn, batch)
            .into_iter()
            .find(|(name, _)| name == kind)
            .map(|(_, count)| count)
            .unwrap_or(0)
    }

    /// S2: correction and summary are one task per page (asset), admitted for
    /// exactly the pages that still need them — the correction for pages with
    /// OCR text, the summary for every page with any text.
    #[test]
    fn plan_admits_correction_and_summary_per_page() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr_correction", "summary"]"#);
        // c1 holds the legajo; c2 brings a6, whose only text is a transcription.
        prepare_membership(&conn, "b1", &["c1".to_string(), "c2".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b1", 200).expect("classify");
        // Correction: a2, a4, a5p2, a7 hold an extraction. Summary: those plus
        // a6, whose text comes from its transcription.
        assert_eq!(count_kind(&conn, "b1", "ocr_correction"), 4);
        assert_eq!(count_kind(&conn, "b1", "summary"), 5);
        // Pages without text are classified, never queued.
        assert_eq!(member_class(&conn, "b1", "a1").0, "no_source_text");
        assert_eq!(member_class(&conn, "b1", "a3").0, "no_source_text");
        // A transcription is not an extraction: correction has nothing to
        // replace there, the summary does have text to read.
        assert!(member_class(&conn, "b1", "a6")
            .1
            .contains("ocr_correction:no_source_text"));
        assert!(member_class(&conn, "b1", "a6").1.contains("summary:admit"));
        assert!(member_class(&conn, "b1", "a2")
            .1
            .contains("ocr_correction:admit"));
        // One task per page and kind, never one per item.
        for (asset, kind) in [
            ("a2", "ocr_correction"),
            ("a2", "summary"),
            ("a4", "ocr_correction"),
            ("a4", "summary"),
            ("a7", "summary"),
            ("a6", "summary"),
        ] {
            let per_page: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM processing_tasks WHERE kind = ?1 AND asset_id_snapshot = ?2",
                    rusqlite::params![kind, asset],
                    |row| row.get(0),
                )
                .expect("task rows");
            assert_eq!(per_page, 1, "{asset}/{kind}");
        }
    }

    /// S4: a page without OCR text waits for OCR, and the correction that
    /// turns that text is itself what the summary waits for — the chain is
    /// OCR → correction → summary, not both behind OCR.
    #[test]
    fn correction_and_summary_chain_behind_a_missing_ocr() {
        let (_dir, conn) = batch_db();
        insert_batch(
            &conn,
            "b1",
            "req-1",
            r#"["ocr", "ocr_correction", "summary"]"#,
        );
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b1", 200).expect("classify");
        let ocr = live_task(&conn, "corpus", "asset", "a1", "ocr")
            .expect("ocr lookup")
            .expect("an OCR task for a1");
        let correction = live_task(&conn, "corpus", "asset", "a1", "ocr_correction")
            .expect("correction lookup")
            .expect("a correction for a1");
        let summary = live_task(&conn, "corpus", "asset", "a1", "summary")
            .expect("summary lookup")
            .expect("a summary for a1");
        assert_eq!(dependency_of(&conn, "b1", &correction), Some(ocr));
        assert_eq!(
            dependency_of(&conn, "b1", &summary),
            Some(correction.clone())
        );
        assert_eq!(state_of(&conn, &correction), "blocked");
        assert_eq!(state_of(&conn, &summary), "blocked");
    }

    /// T9a (S9/D9): preprocess-only admits loose images and links nothing.
    #[test]
    fn preprocess_only_admits_loose_images() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["preprocess"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b1", 200).expect("classify");
        // a1, a2, a7 are loose images (fake paths hash nothing, so no dedupe).
        for asset in ["a1", "a2", "a7"] {
            let task = live_task(&conn, "corpus", "asset", asset, "preprocess")
                .expect("lookup")
                .unwrap_or_else(|| panic!("a preprocess task for {asset}"));
            assert_eq!(dependency_of(&conn, "b1", &task), None);
            assert_eq!(state_of(&conn, &task), "pending");
        }
        assert_eq!(count_kind(&conn, "b1", "preprocess"), 3);
        assert_eq!(member_class(&conn, "b1", "a1").0, "admitted");
    }

    /// T9a: PDFs and PDF pages never preprocess (type + parent metadata).
    #[test]
    fn preprocess_excludes_pdfs_and_pdf_pages() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["preprocess"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b1", 200).expect("classify");
        for asset in ["a4", "a5", "a5p1", "a5p2"] {
            assert!(
                live_task(&conn, "corpus", "asset", asset, "preprocess")
                    .expect("lookup")
                    .is_none(),
                "{asset} must never preprocess"
            );
        }
        // Audio is unsupported too.
        assert!(live_task(&conn, "corpus", "asset", "a3", "preprocess")
            .expect("lookup")
            .is_none());
        // Claim revalidates the same gate: an admitted unit whose asset
        // turned into a page closes as unsupported instead of running.
        insert_batch(&conn, "b2", "req-2", r#"["preprocess"]"#);
        prepare_membership(&conn, "b2", &["c1".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b2", 200).expect("classify");
        let task = live_task(&conn, "corpus", "asset", "a1", "preprocess")
            .expect("lookup")
            .expect("a preprocess task for a1");
        conn.execute(
            "UPDATE assets SET parent_asset_id = 'a5', page_number = 1 WHERE id = 'a1'",
            [],
        )
        .expect("turn a1 into a page");
        // Direct revalidation (deterministic): the admitted unit now reads
        // as a page and closes as unsupported instead of running.
        let validated =
            validate_corpus_claim_input(&conn, &task, "preprocess", "a1", "preprocess:v1")
                .expect("revalidate");
        assert!(validated.is_none(), "a page must not validate");
        let outcome: String = conn
            .query_row(
                "SELECT outcome FROM processing_tasks WHERE id = ?1",
                [&task],
                |row| row.get(0),
            )
            .expect("outcome");
        assert_eq!(outcome, "unsupported_type");
    }

    /// T9a durable dedupe: a current SHA matching a successful
    /// `image_preprocess` output SHA skips without a motor call.
    #[test]
    fn preprocess_dedupe_skips_when_the_current_sha_matches() {
        use crate::asset_history::{ProcessEvent, TEST_DDL};
        let (dir, conn) = batch_db();
        conn.execute_batch(TEST_DDL).expect("history table");
        let bytes = b"fake image bytes";
        std::fs::write(dir.path().join("a1.png"), bytes).expect("write fixture");
        let sha = crate::asset_history::sha256_hex(bytes);
        crate::asset_history::record(
            &conn,
            &ProcessEvent::new("a1", "image_preprocess", "test")
                .model("PP-LCNet_x1_0_doc_ori")
                .params(serde_json::json!({
                    "contract": crate::processing::preprocess::PREPROCESS_TASK_CONTRACT,
                    "orientationAvailable": true,
                }))
                .input_sha256(Some(sha.clone()))
                .output_sha256(Some(sha.clone())),
        )
        .expect("history row");
        insert_batch(&conn, "b1", "req-1", r#"["preprocess"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b1", 200).expect("classify");
        assert_eq!(member_class(&conn, "b1", "a1").0, "already_done");
        assert!(live_task(&conn, "corpus", "asset", "a1", "preprocess")
            .expect("lookup")
            .is_none());
    }

    #[test]
    fn preprocess_dedupe_reprocesses_when_contract_or_model_changes() {
        use crate::asset_history::{ProcessEvent, TEST_DDL};
        let (dir, conn) = batch_db();
        conn.execute_batch(TEST_DDL).expect("history table");
        let bytes = b"fake sideways image";
        std::fs::write(dir.path().join("a1.png"), bytes).expect("write fixture");
        let sha = crate::asset_history::sha256_hex(bytes);
        // Receipt from a run with an outdated contract or without orientation
        // must not permanently suppress reprocessing once the model is present.
        crate::asset_history::record(
            &conn,
            &ProcessEvent::new("a1", "image_preprocess", "test")
                .params(serde_json::json!({
                    "contract": "preprocess:v0",
                    "orientationAvailable": false,
                }))
                .input_sha256(Some(sha.clone()))
                .output_sha256(Some(sha.clone())),
        )
        .expect("old-contract row");
        // Also simulate a no-orientation receipt on a2, with the model now installed.
        std::fs::write(dir.path().join("a2.png"), bytes).expect("write a2");
        let db_path: String = conn
            .query_row("PRAGMA database_list", [], |row| row.get(2))
            .expect("db path");
        let model_dir =
            crate::ocr::doc_orientation_local::models_dir(std::path::Path::new(&db_path));
        std::fs::create_dir_all(&model_dir).expect("model dir");
        let vendored = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("models")
            .join("ocr")
            .join(crate::ocr::paddle::ORI_MODEL_FILENAME);
        std::fs::copy(
            &vendored,
            model_dir.join(crate::ocr::paddle::ORI_MODEL_FILENAME),
        )
        .expect("copy pinned model");
        crate::asset_history::record(
            &conn,
            &ProcessEvent::new("a2", "image_preprocess", "test")
                .params(serde_json::json!({
                    "contract": crate::processing::preprocess::PREPROCESS_TASK_CONTRACT,
                    "orientationAvailable": false,
                }))
                .input_sha256(Some(sha.clone()))
                .output_sha256(Some(sha)),
        )
        .expect("no-orientation row");
        insert_batch(&conn, "b1", "req-1", r#"["preprocess"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b1", 200).expect("classify");
        assert_eq!(member_class(&conn, "b1", "a1").0, "admitted");
        assert_eq!(member_class(&conn, "b1", "a2").0, "admitted");
    }

    /// T9a combined preprocess + OCR: fresh OCR on the new version behind
    /// preprocess, while a hand-edited text stays untouched.
    #[test]
    fn combined_preprocess_and_ocr_runs_fresh_ocr_behind_preprocess() {
        use crate::asset_history::{record_text_edit, PROCESS_TEXT_EDIT, TEST_DDL};
        let (_dir, conn) = batch_db();
        conn.execute_batch(TEST_DDL).expect("history table");
        // a2 already has OCR text: without preprocess it would stay done.
        insert_batch(&conn, "b1", "req-1", r#"["preprocess", "ocr"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b1", 200).expect("classify");
        let preprocess = live_task(&conn, "corpus", "asset", "a2", "preprocess")
            .expect("lookup")
            .expect("preprocess for a2");
        let ocr = live_task(&conn, "corpus", "asset", "a2", "ocr")
            .expect("lookup")
            .expect("fresh OCR for a2");
        assert_eq!(dependency_of(&conn, "b1", &ocr), Some(preprocess.clone()));
        assert_eq!(state_of(&conn, &ocr), "blocked");
        assert_eq!(state_of(&conn, &preprocess), "pending");
        // Hand-edited text is preserved: preprocess still runs (the image
        // changed) but OCR is never admitted for the edited page.
        record_text_edit(&conn, "a7", PROCESS_TEXT_EDIT, "manual text");
        conn.execute(
            "UPDATE extractions SET text_content = 'manual text', edited_by_hand_at = 1 WHERE asset_id = 'a7'",
            [],
        )
        .expect("manual text");
        insert_batch(&conn, "b2", "req-2", r#"["preprocess", "ocr"]"#);
        prepare_membership(&conn, "b2", &["c1".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b2", 200).expect("classify");
        // b2 links no OCR for the edited page (b1's earlier OCR unit stays
        // shared and will skip at claim as edited_by_hand).
        let b2_ocr_links: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_batch_tasks WHERE batch_id = 'b2' AND kind = 'ocr' AND asset_id_snapshot = 'a7'",
                [],
                |row| row.get(0),
            )
            .expect("b2 ocr links");
        assert_eq!(b2_ocr_links, 0, "hand-edited text must not be OCRed");
        assert!(live_task(&conn, "corpus", "asset", "a7", "preprocess")
            .expect("lookup")
            .is_some());
    }

    /// T9a: the fresh OCR behind a combined preprocess only replaces the
    /// existing text when preprocess changed the file; a no-change preprocess
    /// (equal input/output SHA) skips OCR at claim and keeps the extraction
    /// (and any corrections made to it).
    #[test]
    fn combined_ocr_claim_reruns_only_when_preprocess_changed_the_file() {
        use crate::asset_history::{ProcessEvent, TEST_DDL};
        let (dir, conn) = batch_db();
        conn.execute_batch(TEST_DDL).expect("history table");
        std::fs::write(dir.path().join("a2.png"), b"fake page bytes").expect("fixture");
        let sha = crate::asset_history::sha256_hex(b"fake page bytes");
        insert_batch(&conn, "b1", "req-1", r#"["preprocess", "ocr"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b1", 200).expect("classify");
        let preprocess = live_task(&conn, "corpus", "asset", "a2", "preprocess")
            .expect("lookup")
            .expect("preprocess for a2");
        let ocr = live_task(&conn, "corpus", "asset", "a2", "ocr")
            .expect("lookup")
            .expect("fresh OCR for a2");
        assert_eq!(dependency_of(&conn, "b1", &ocr), Some(preprocess.clone()));
        let before = extraction_text(&conn, "a2");
        let ocr_contract = || -> String {
            conn.query_row(
                "SELECT contract_hash FROM processing_tasks WHERE id = ?1",
                [&ocr],
                |row| row.get(0),
            )
            .expect("ocr contract")
        };

        // (a) Preprocess finished without touching the file: input == output.
        crate::asset_history::record(
            &conn,
            &ProcessEvent::new("a2", "image_preprocess", "test")
                .params(serde_json::json!({
                    "contract": crate::processing::preprocess::PREPROCESS_TASK_CONTRACT,
                    "changed": false,
                }))
                .input_sha256(Some(sha.clone()))
                .output_sha256(Some(sha.clone())),
        )
        .expect("no-change receipt");
        conn.execute(
            "UPDATE processing_tasks SET state = 'succeeded', outcome = 'no_change' WHERE id = ?1",
            [&preprocess],
        )
        .expect("settle preprocess");
        let verdict = validate_corpus_claim_input(&conn, &ocr, "ocr", "a2", &ocr_contract())
            .expect("revalidate");
        assert!(verdict.is_none(), "no-change preprocess must skip OCR");
        let (state, outcome): (String, String) = conn
            .query_row(
                "SELECT state, outcome FROM processing_tasks WHERE id = ?1",
                [&ocr],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("ocr state");
        assert_eq!(
            (state.as_str(), outcome.as_str()),
            ("skipped", "already_satisfied")
        );
        assert_eq!(extraction_text(&conn, "a2"), before, "text is preserved");

        // (b) Preprocess changed the file: input != output, OCR runs fresh.
        conn.execute(
            "UPDATE processing_tasks SET state = 'pending', outcome = '' WHERE id = ?1",
            [&ocr],
        )
        .expect("rearm OCR");
        crate::asset_history::record(
            &conn,
            &ProcessEvent::new("a2", "image_preprocess", "test")
                .params(serde_json::json!({
                    "contract": crate::processing::preprocess::PREPROCESS_TASK_CONTRACT,
                    "changed": true,
                }))
                .input_sha256(Some(sha))
                .output_sha256(Some("rotated".to_string())),
        )
        .expect("changed receipt");
        conn.execute(
            "UPDATE processing_tasks SET outcome = 'changed' WHERE id = ?1",
            [&preprocess],
        )
        .expect("preprocess changed the file");
        let verdict = validate_corpus_claim_input(&conn, &ocr, "ocr", "a2", &ocr_contract())
            .expect("revalidate");
        assert!(verdict.is_some(), "a changed file must be OCRed fresh");
        assert_eq!(state_of(&conn, &ocr), "pending");
    }

    /// T9a: attaching to an already-running shared OCR task imposes no
    /// retroactive ordering.
    #[test]
    fn shared_in_flight_ocr_attaches_without_a_preprocess_dependency() {
        let (_dir, conn) = batch_db();
        // In Pro the batch must read with the engine of the shared task.
        save_setting(&conn, "ocrl_engine", "v5_latin");
        let manual = ensure_system_batch(&conn, "manual").expect("manual batch");
        let shared = admit_or_attach(&conn, &manual, "ocr", "a1", 0, "fp-a1", "ocr:light", None)
            .expect("manual OCR")
            .task_id;
        conn.execute(
            "UPDATE processing_tasks SET state = 'running' WHERE id = ?1",
            [&shared],
        )
        .expect("mark running");
        insert_batch(&conn, "b1", "req-1", r#"["preprocess", "ocr"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b1", 200).expect("classify");
        let ocr = live_task(&conn, "corpus", "asset", "a1", "ocr")
            .expect("lookup")
            .expect("shared OCR");
        assert_eq!(ocr, shared);
        assert_eq!(dependency_of(&conn, "b1", &ocr), None);
        // Preprocess still has its own unit with no dependency.
        let preprocess = live_task(&conn, "corpus", "asset", "a1", "preprocess")
            .expect("lookup")
            .expect("preprocess for a1");
        assert_eq!(dependency_of(&conn, "b1", &preprocess), None);
    }

    #[test]
    fn queued_ocr_waits_for_combined_preprocess() {
        let (_dir, conn) = batch_db();
        // In Pro the batch must read with the engine of the shared task.
        save_setting(&conn, "ocrl_engine", "v5_latin");
        let manual = ensure_system_batch(&conn, "manual").expect("manual batch");
        let queued = admit_or_attach(&conn, &manual, "ocr", "a1", 0, "fp-a1", "ocr:light", None)
            .expect("queued OCR")
            .task_id;
        assert_eq!(state_of(&conn, &queued), "pending");
        insert_batch(&conn, "b1", "req-1", r#"["preprocess", "ocr"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b1", 200).expect("classify");
        let preprocess = live_task(&conn, "corpus", "asset", "a1", "preprocess")
            .expect("lookup")
            .expect("preprocess for a1");
        let ocr = live_task(&conn, "corpus", "asset", "a1", "ocr")
            .expect("lookup")
            .expect("queued OCR");
        assert_eq!(ocr, queued);
        assert_eq!(dependency_of(&conn, "b1", &ocr), Some(preprocess));
        assert_eq!(state_of(&conn, &ocr), "blocked");
    }

    /// A batch that cannot share the queued OCR leaves it runnable: held
    /// without a dependency, nothing would ever release it.
    #[test]
    fn a_batch_waiting_for_another_engine_does_not_hold_its_task() {
        let (_dir, conn) = batch_db();
        save_setting(&conn, "ocrl_engine", "tiny");
        save_setting(&conn, "ocrh_mode", "glm_ocr");
        let manual = ensure_system_batch(&conn, "manual").unwrap();
        for (batch, operations, queued) in [
            ("b1", r#"["preprocess", "ocr"]"#, "ocr:v6_tiny"),
            (
                "b2",
                r#"["preprocess", "ocr", "ocr_local_light"]"#,
                "ocr:high",
            ),
        ] {
            let task = admit_or_attach(&conn, &manual, "ocr", "a1", 0, "fp", queued, None)
                .unwrap()
                .task_id;
            insert_batch(&conn, batch, batch, operations);
            prepare_membership(&conn, batch, &["c1".to_string()]).unwrap();
            assert!(!advance_planning(&conn, batch, 3, 200).unwrap());
            assert_eq!(state_of(&conn, &task), "pending", "{queued}");
            conn.execute(
                "UPDATE processing_tasks SET state = 'succeeded' WHERE id = ?1",
                [&task],
            )
            .unwrap();
        }
    }

    /// S4 (L3/L5): when the same batch corrects a page and derives from it,
    /// the derived units wait for the correction so they read its text.
    #[test]
    fn derived_units_wait_for_the_same_batchs_correction() {
        let (_dir, conn) = batch_db();
        insert_batch(
            &conn,
            "b1",
            "req-1",
            r#"["ocr_correction", "embeddings", "ner", "triples"]"#,
        );
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b1", 200).expect("classify");
        // a4: native text, no vector, no entities, no triples.
        let correction = live_task(&conn, "corpus", "asset", "a4", "ocr_correction")
            .expect("correction lookup")
            .expect("a correction for a4");
        assert_eq!(state_of(&conn, &correction), "pending");
        for kind in ["embedding", "ner", "triples"] {
            let task = live_task(&conn, "corpus", "asset", "a4", kind)
                .expect("derived lookup")
                .unwrap_or_else(|| panic!("a {kind} task for a4"));
            assert_eq!(
                dependency_of(&conn, "b1", &task),
                Some(correction.clone()),
                "{kind} must read the corrected text"
            );
            assert_eq!(state_of(&conn, &task), "blocked", "{kind}");
        }
        // a2's embeddings are fresh: S3 keeps them and they never wait on the
        // correction they were not made from.
        assert!(live_task(&conn, "corpus", "asset", "a2", "embedding")
            .expect("embedding lookup")
            .is_none());
    }

    /// S5: a page corrected from its current text is not corrected again, so
    /// re-running the flow never pays twice; a later edit re-admits it.
    #[test]
    fn a_page_already_corrected_is_not_corrected_again() {
        let (_dir, conn) = batch_db();
        let corrected = extraction_text(&conn, "a2");
        conn.execute(
            "INSERT INTO llm_results (id, target_id, target_type, job_type, result, created_at)
             VALUES ('llr-asset-a2-correct_ocr', 'a2', 'asset', 'correct_ocr', ?1, 1)",
            [&corrected],
        )
        .expect("stored correction");
        insert_batch(&conn, "b1", "req-1", r#"["ocr_correction"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b1", 200).expect("classify");
        assert!(live_task(&conn, "corpus", "asset", "a2", "ocr_correction")
            .expect("lookup")
            .is_none());
        let (class, reason) = member_class(&conn, "b1", "a2");
        assert_eq!(class, "already_done");
        assert!(reason.contains("ocr_correction:already_done"), "{reason}");
        // The text moved: the stored correction no longer matches it.
        conn.execute(
            "UPDATE extractions SET text_content = 'texto nuevo' WHERE id = 'e2'",
            [],
        )
        .expect("edit text");
        insert_batch(&conn, "b2", "req-2", r#"["ocr_correction"]"#);
        prepare_membership(&conn, "b2", &["c1".to_string()]).expect("prepare b2");
        classify_batch_page(&conn, "b2", 200).expect("classify b2");
        assert!(live_task(&conn, "corpus", "asset", "a2", "ocr_correction")
            .expect("lookup")
            .is_some());
    }

    /// S2/S5: the summary unit is the page — an item-level summary is not this
    /// page's summary — and a page that already has one is not summarized
    /// again.
    #[test]
    fn a_page_with_a_summary_is_not_summarized_again() {
        let (_dir, conn) = batch_db();
        conn.execute(
            "INSERT INTO llm_results (id, target_id, target_type, job_type, result, created_at)
             VALUES ('llr-item-i1-summarize', 'i1', 'item', 'summarize', 'resumen del documento', 1)",
            [],
        )
        .expect("item summary");
        insert_batch(&conn, "b1", "req-1", r#"["summary"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b1", 200).expect("classify");
        assert!(
            live_task(&conn, "corpus", "asset", "a2", "summary")
                .expect("lookup")
                .is_some(),
            "every page with text is still owed its own summary"
        );
        // Settle the first batch, store a2's page summary, run the flow again.
        conn.execute("UPDATE processing_tasks SET state = 'succeeded'", [])
            .expect("settle b1");
        conn.execute(
            "INSERT INTO llm_results (id, target_id, target_type, job_type, result, created_at)
             VALUES ('llr-asset-a2-summarize', 'a2', 'asset', 'summarize', 'resumen de la página', 2)",
            [],
        )
        .expect("page summary");
        insert_batch(&conn, "b2", "req-2", r#"["summary"]"#);
        prepare_membership(&conn, "b2", &["c1".to_string()]).expect("prepare b2");
        classify_batch_page(&conn, "b2", 200).expect("classify b2");
        assert!(live_task(&conn, "corpus", "asset", "a2", "summary")
            .expect("lookup")
            .is_none());
        assert_eq!(member_class(&conn, "b2", "a2").0, "already_done");
    }

    /// S8: the snapshot counts the new kinds like any other, and the task list
    /// filter accepts them instead of refusing them as unknown.
    #[test]
    fn snapshot_counts_the_new_kinds_and_lists_them() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr_correction", "summary"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b1", 200).expect("classify");
        let kinds: Vec<String> = kinds_of(&conn, "b1")
            .into_iter()
            .map(|(kind, _)| kind)
            .collect();
        assert_eq!(kinds, ["ocr_correction", "summary"]);
        for kind in ["ocr_correction", "summary"] {
            let (tasks, _) = list_tasks(&conn, "b1", None, Some(kind), None, 50, 0)
                .unwrap_or_else(|error| panic!("{kind} must be a filterable kind: {error}"));
            assert!(!tasks.is_empty(), "{kind}");
        }
    }

    /// The new kinds are their own claim rule, never a fallback to the
    /// embedding (or any other) freshness rule: a page whose embeddings are
    /// fresh still claims its correction.
    #[test]
    fn the_new_kinds_claim_as_their_own_rule_and_not_as_embeddings() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr_correction", "summary"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b1", 200).expect("classify");
        // Claiming needs the running demand the tab's start produces.
        conn.execute("UPDATE processing_batches SET state = 'running'", [])
            .expect("running batch");
        // a2's embeddings are fresh: an embedding-shaped validation would
        // skip its correction as already satisfied and claim nothing at all.
        // The other pages' units settle first so a2's is the only candidate.
        for kind in ["ocr_correction", "summary"] {
            conn.execute(
                "UPDATE processing_tasks SET state = 'succeeded' WHERE kind = ?1 AND asset_id_snapshot <> 'a2'",
                [kind],
            )
            .expect("settle the other pages");
        }
        let claimed = claim_next(&conn, "s", &["ocr_correction"], 1)
            .expect("claim")
            .expect("a correction is claimable");
        assert_eq!(claimed.kind, "ocr_correction");
        assert_eq!(claimed.asset_id, "a2");
        assert_eq!(state_of(&conn, &claimed.task_id), "running");
        // L5: the same page's summary waits for that correction, and becomes
        // claimable the moment it lands.
        let blocked_summary = live_task(&conn, "corpus", "asset", "a2", "summary")
            .expect("summary lookup")
            .expect("a summary for a2");
        assert_eq!(state_of(&conn, &blocked_summary), "blocked");
        assert_eq!(
            dependency_of(&conn, "b1", &blocked_summary),
            Some(claimed.task_id.clone())
        );
        conn.execute(
            "UPDATE processing_tasks SET state = 'succeeded' WHERE id = ?1",
            [&claimed.task_id],
        )
        .expect("settle the correction");
        let summary = claim_next(&conn, "s", &["summary"], 1)
            .expect("claim summary")
            .expect("a summary is claimable");
        assert_eq!(summary.kind, "summary");
        assert_eq!(summary.asset_id, "a2");
        assert_eq!(state_of(&conn, &summary.task_id), "running");
    }

    /// The commit gate knows both new kinds: they commit through the corpus
    /// route, and their real publishers write inside that one transaction
    /// instead of being refused as foreign work or opening a nested one. The
    /// gate also holds for them: a summary computed from the text a correction
    /// just replaced cannot land on top of it.
    #[test]
    fn the_new_kinds_commit_through_the_corpus_route() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr_correction", "summary"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        classify_batch_page(&conn, "b1", 200).expect("classify");
        // Committing proves the batch still wants the unit.
        conn.execute("UPDATE processing_batches SET state = 'ready'", [])
            .expect("ready batch");
        let original = extraction_text(&conn, "a4");
        let own = |task_id: &str| {
            conn.execute(
                "UPDATE processing_tasks SET state = 'running', lease_epoch = 1 WHERE id = ?1",
                [task_id],
            )
            .expect("own the task");
        };
        let correction_id = live_task(&conn, "corpus", "asset", "a4", "ocr_correction")
            .expect("lookup")
            .expect("a correction for a4");
        // Keep the summary pinned to the pre-correction revision, as the batch
        // would have planned it, to prove the gate is not kind-blind.
        let summary_id = live_task(&conn, "corpus", "asset", "a4", "summary")
            .expect("lookup")
            .expect("a summary for a4");
        own(&correction_id);
        commit_success_with(
            &conn,
            &correction_id,
            1,
            "ocr_correction",
            "corrected",
            r#"{"characters":22}"#,
            |conn| {
                super::super::ocr_correction::publish_correction_output(
                    conn,
                    "a4",
                    &super::super::ocr_correction::CorrectionComputeOutput {
                        expected_extraction: original.clone(),
                        corrected: "Texto nativo corregido.".to_string(),
                        engine: None,
                        notice: None,
                    },
                )
            },
        )
        .expect("a correction commits");
        assert_eq!(state_of(&conn, &correction_id), "succeeded");
        assert_eq!(extraction_text(&conn, "a4"), "Texto nativo corregido.");
        assert_eq!(
            one_text(
                &conn,
                "SELECT original_text_content FROM ocr_correction_backups WHERE asset_id = 'a4'"
            ),
            original
        );
        own(&summary_id);
        let stale = commit_success_with(
            &conn,
            &summary_id,
            1,
            "summary",
            "summary",
            r#"{"characters":28}"#,
            |conn| {
                super::super::summary::publish_summary_output(
                    conn,
                    "a4",
                    &super::super::summary::SummaryComputeOutput {
                        summary: "Resumen de la página cuatro.".to_string(),
                    },
                )
            },
        )
        .expect_err("a summary from the old text is refused");
        assert!(stale.starts_with("source_changed"), "{stale}");
        let stored_summaries: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_results WHERE id = 'llr-asset-a4-summarize'",
                [],
                |row| row.get(0),
            )
            .expect("count summaries");
        assert_eq!(stored_summaries, 0, "the stale summary wrote nothing");
        // What claiming after a source change does: re-pin the live revision.
        conn.execute(
            "UPDATE processing_tasks SET input_revision = (SELECT source_revision FROM processing_asset_revisions WHERE asset_id = 'a4') WHERE id = ?1",
            [&summary_id],
        )
        .expect("re-pin the revision");
        commit_success_with(
            &conn,
            &summary_id,
            1,
            "summary",
            "summary",
            r#"{"characters":28}"#,
            |conn| {
                super::super::summary::publish_summary_output(
                    conn,
                    "a4",
                    &super::super::summary::SummaryComputeOutput {
                        summary: "Resumen de la página cuatro.".to_string(),
                    },
                )
            },
        )
        .expect("a summary commits");
        assert_eq!(
            one_text(
                &conn,
                "SELECT result FROM llm_results WHERE id = 'llr-asset-a4-summarize'"
            ),
            "Resumen de la página cuatro."
        );
    }

    fn one_text(conn: &Connection, sql: &str) -> String {
        conn.query_row(sql, [], |row| row.get(0))
            .expect("query text")
    }

    #[test]
    fn overlapping_batches_share_one_physical_task() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr", "embeddings"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare b1");
        classify_batch_page(&conn, "b1", 200).expect("classify b1");
        classify_batch_page(&conn, "b1", 200).expect("drain b1");
        assert_eq!(task_count(&conn), 7);
        // Second batch over both collections: c1 work attaches, a6 creates.
        insert_batch(&conn, "b2", "req-2", r#"["ocr", "embeddings"]"#);
        prepare_membership(&conn, "b2", &["c1".to_string(), "c2".to_string()]).expect("prepare b2");
        classify_batch_page(&conn, "b2", 200).expect("classify b2");
        classify_batch_page(&conn, "b2", 200).expect("drain b2");
        // Only a6's two tasks are new; everything else attached.
        assert_eq!(task_count(&conn), 9);
        let links: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_batch_tasks WHERE kind = 'ocr' AND asset_id_snapshot = 'a1'",
                [],
                |row| row.get(0),
            )
            .expect("shared links");
        assert_eq!(links, 2);
    }

    #[test]
    fn crashed_classification_replays_without_duplicates() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr", "embeddings"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        let first = classify_batch_page(&conn, "b1", 3).expect("page 1");
        assert_eq!(first.processed, 3);
        assert!(!first.done);
        let tasks_after_crash = task_count(&conn);
        // Crash replay: the cursor never confirmed, so the same page runs
        // again. Deterministic ids + live-task lookup make it idempotent.
        conn.execute(
            "UPDATE processing_batches SET planning_cursor = 0 WHERE id = 'b1'",
            [],
        )
        .expect("simulate lost cursor");
        let replay = classify_batch_page(&conn, "b1", 3).expect("replay");
        assert_eq!(replay.processed, 3);
        assert_eq!(task_count(&conn), tasks_after_crash);
        let members: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_batch_members WHERE batch_id = 'b1'",
                [],
                |row| row.get(0),
            )
            .expect("members stable");
        assert_eq!(members, 8);
    }

    #[test]
    fn new_assets_after_the_snapshot_belong_to_a_later_batch() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, created_at) VALUES ('a8', 'i1', 'a8.png', 'image', 10)",
            [],
        )
        .expect("late asset");
        // Classification only walks the snapshotted members.
        classify_batch_page(&conn, "b1", 200).expect("classify");
        classify_batch_page(&conn, "b1", 200).expect("drain");
        let late: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_batch_members WHERE batch_id = 'b1' AND asset_id_snapshot = 'a8'",
                [],
                |row| row.get(0),
            )
            .expect("late asset excluded");
        assert_eq!(late, 0);
        let task: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_tasks WHERE kind = 'ocr' AND asset_id_snapshot = 'a8'",
                [],
                |row| row.get(0),
            )
            .expect("no task for late asset");
        assert_eq!(task, 0);
    }
    #[test]
    fn system_batches_are_stable_singletons() {
        let (_dir, conn) = batch_db();
        let manual = ensure_system_batch(&conn, "manual").expect("create manual");
        let again = ensure_system_batch(&conn, "manual").expect("reopen manual");
        assert_eq!(manual, again);
        let repair = ensure_system_batch(&conn, "repair").expect("create repair");
        assert_ne!(manual, repair);
        let (state, desired, done): (String, String, i64) = conn
            .query_row(
                "SELECT state, desired_state, planning_done FROM processing_batches WHERE id = ?1",
                [&manual],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("system batch runnable");
        assert_eq!(
            (state.as_str(), desired.as_str(), done),
            ("running", "run", 1)
        );
        assert!(!maybe_finalize_batch(&conn, &manual).unwrap());
        conn.execute(
            "UPDATE processing_batches SET state='completed' WHERE id=?1",
            [&manual],
        )
        .unwrap();
        ensure_system_batch(&conn, "manual").unwrap();
        let admitted =
            admit_or_attach(&conn, &manual, "ocr", "a1", 0, "", "ocr:light", None).unwrap();
        let claim = claim_next(&conn, "s", &["ocr"], 1).unwrap().unwrap();
        assert_eq!(claim.task_id, admitted.task_id);
        assert!(ensure_system_batch(&conn, "user").is_err());
    }

    #[test]
    fn pause_resume_cancel_converge_without_losing_confirmed_work() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        // Start: preparing with desired run promotes once planning drains.
        control_batch(&conn, "b1", BatchAction::Resume, None).expect("start");
        advance_planning(&conn, "b1", 10, 200).expect("plan");
        let state: String = conn
            .query_row(
                "SELECT state FROM processing_batches WHERE id = 'b1'",
                [],
                |row| row.get(0),
            )
            .expect("running");
        assert_eq!(state, "running");
        // Pause withdraws demand: links flip, batch observes pausing.
        control_batch(&conn, "b1", BatchAction::Pause, None).expect("pause");
        let (state, desired): (String, String) = conn
            .query_row(
                "SELECT state, desired_state FROM processing_batches WHERE id = 'b1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("pausing");
        assert_eq!((state.as_str(), desired.as_str()), ("pausing", "pause"));
        let paused_links: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_batch_tasks WHERE batch_id = 'b1' AND request_state = 'paused'",
                [],
                |row| row.get(0),
            )
            .expect("links paused");
        assert!(paused_links > 0);
        assert_eq!(cancel_orphaned_tasks(&conn).unwrap(), 0);
        assert!(!maybe_finalize_batch(&conn, "b1").unwrap());
        assert_eq!(read_batch_snapshot(&conn, "b1").unwrap().state, "paused");
        // Resume reopens demand; cancel withdraws it permanently.
        control_batch(&conn, "b1", BatchAction::Resume, None).expect("resume");
        control_batch(&conn, "b1", BatchAction::Cancel, None).expect("cancel");
        let state: String = conn
            .query_row(
                "SELECT state FROM processing_batches WHERE id = 'b1'",
                [],
                |row| row.get(0),
            )
            .expect("cancelled");
        assert_eq!(state, "cancelled");
        // Terminal batches reject further transitions.
        assert!(control_batch(&conn, "b1", BatchAction::Resume, None).is_err());
    }

    #[test]
    fn live_queue_work_tracks_an_items_unsettled_units() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr"]"#);
        control_batch(&conn, "b1", BatchAction::Resume, None).expect("start");
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        advance_planning(&conn, "b1", 10, 200).expect("plan");

        // Planned units are still pending: the item's text is not final yet.
        assert!(item_has_live_queue_work(&conn, "i1").expect("live check"));
        // An item nobody queued has nothing outstanding.
        assert!(!item_has_live_queue_work(&conn, "i2").expect("live check"));

        conn.execute(
            "UPDATE processing_tasks SET state = 'succeeded' WHERE state != 'succeeded'",
            [],
        )
        .expect("settle everything");
        assert!(!item_has_live_queue_work(&conn, "i1").expect("live check"));

        // A cancelled unit is settled too — a withdrawn batch must not keep
        // the follow-up waiting forever.
        conn.execute(
            "UPDATE processing_tasks SET state = 'cancelled' WHERE rowid = (SELECT MIN(rowid) FROM processing_tasks)",
            [],
        )
        .expect("cancel one");
        assert!(!item_has_live_queue_work(&conn, "i1").expect("live check"));
    }

    #[test]
    fn listings_hide_system_batches() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr"]"#);
        let repair = ensure_system_batch(&conn, "repair").expect("repair");
        let manual = ensure_system_batch(&conn, "manual").expect("manual");

        // The batch lists are the user's own work. System containers own
        // out-of-band units and are always running, so showing them puts a
        // row in "active" that no human can act on and that never finishes.
        let (batches, _) = list_batches(&conn, None, None, 50).expect("list");
        let ids: Vec<&str> = batches.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids, vec!["b1"]);
        assert!(!ids.contains(&repair.as_str()));
        assert!(!ids.contains(&manual.as_str()));
    }

    #[test]
    fn batch_snapshot_aggregates_durable_task_progress_without_hiding_unknown_totals() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr", "embeddings"]"#);
        conn.execute(
            "UPDATE processing_batches SET state = 'running', desired_state = 'run', planning_done = 1 WHERE id = 'b1'",
            [],
        )
        .expect("start batch");
        conn.execute(
            "INSERT INTO processing_tasks
                (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state,
                 progress_done, progress_total, created_at, updated_at)
             VALUES ('t-known-1', 'ocr', 'a1', 'corpus', 'asset', 'a1', 'running', 2, 5, 1, 1),
                    ('t-known-2', 'embedding', 'a2', 'corpus', 'asset', 'a2', 'running', 3, 7, 1, 1),
                    ('t-bibliography', 'bibliography_sync', 'lib-1', 'bibliography', 'library', 'lib-1', 'running', 1, 100, 1, 1)",
            [],
        )
        .expect("tasks with compatible and incompatible progress units");
        conn.execute(
            "INSERT INTO processing_batch_tasks
                (batch_id, task_id, kind, asset_id_snapshot, domain, subject_kind, subject_id, request_state)
             VALUES ('b1', 't-known-1', 'ocr', 'a1', 'corpus', 'asset', 'a1', 'active'),
                    ('b1', 't-known-2', 'embedding', 'a2', 'corpus', 'asset', 'a2', 'active'),
                    ('b1', 't-bibliography', 'bibliography_sync', 'lib-1', 'bibliography', 'library', 'lib-1', 'active')",
            [],
        )
        .expect("link tasks");

        let snapshot = read_batch_snapshot(&conn, "b1").expect("snapshot");
        assert_eq!(snapshot.progress_done, 5);
        assert_eq!(snapshot.progress_total, Some(12));
        assert_eq!(snapshot.progress_unknown_tasks, 1);

        conn.execute(
            "INSERT INTO processing_batches
                (id, request_id, origin, state, desired_state, operations, planning_done, created_at, updated_at)
             VALUES ('b-bibliography', 'req-bibliography', 'bibliography', 'running', 'run',
                     '[\"bibliography_sync\"]', 1, 2, 2)",
            [],
        )
        .expect("bibliography-only batch");
        conn.execute(
            "INSERT INTO processing_batch_tasks
                (batch_id, task_id, kind, asset_id_snapshot, domain, subject_kind, subject_id, request_state)
             VALUES ('b-bibliography', 't-bibliography', 'bibliography_sync', 'lib-1',
                     'bibliography', 'library', 'lib-1', 'active')",
            [],
        )
        .expect("link bibliography task");

        let bibliography =
            read_batch_snapshot(&conn, "b-bibliography").expect("bibliography snapshot");
        assert_eq!(bibliography.progress_done, 0);
        assert_eq!(bibliography.progress_total, None);
        assert_eq!(bibliography.progress_unknown_tasks, 1);
    }

    #[test]
    fn interactive_batch_claims_ahead_of_background_without_preempting_running() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b-bg", "req-bg", r#"["ocr"]"#);
        insert_batch(&conn, "b-hi", "req-hi", r#"["ocr"]"#);
        conn.execute(
            "UPDATE processing_batches SET state = 'running', desired_state = 'run', planning_done = 1 WHERE id IN ('b-bg', 'b-hi')",
            [],
        )
        .expect("start batches");
        let bg = admit_or_attach(&conn, "b-bg", "ocr", "a1", 0, "", "ocr:light", None)
            .expect("admit background unit");
        let hi = admit_or_attach(&conn, "b-hi", "ocr", "a6", 0, "", "ocr:light", None)
            .expect("admit interactive unit");
        // Roles follow the physical id order so the test is deterministic:
        // the smaller id is background, the larger one interactive. FIFO
        // by id would serve the background unit first.
        let (bg_batch, hi_batch) = if bg.task_id < hi.task_id {
            ("b-bg", "b-hi")
        } else {
            ("b-hi", "b-bg")
        };
        let (bg_task, hi_task) = if bg.task_id < hi.task_id {
            (&bg.task_id, &hi.task_id)
        } else {
            (&hi.task_id, &bg.task_id)
        };
        conn.execute(
            "UPDATE processing_batches SET priority = 2 WHERE id = ?1",
            [hi_batch],
        )
        .expect("raise interactive batch");
        assert_eq!(
            conn.query_row(
                "SELECT priority FROM processing_batches WHERE id = ?1",
                [bg_batch],
                |row| row.get::<_, i64>(0)
            )
            .expect("background priority"),
            0
        );
        let first = claim_next(&conn, "worker", &["ocr"], 1_000)
            .expect("claim")
            .expect("a unit must be runnable");
        assert_eq!(
            first.task_id, *hi_task,
            "the interactive batch jumps ahead of the background backlog"
        );
        // The running unit is never preempted: the next claim serves the
        // background unit, not the running one.
        let second = claim_next(&conn, "worker", &["ocr"], 1_000)
            .expect("claim")
            .expect("the survivor must be runnable");
        assert_eq!(second.task_id, *bg_task);
        assert!(claim_next(&conn, "worker", &["ocr"], 1_000)
            .expect("drain")
            .is_none());
    }

    #[test]
    fn a_raised_level_with_many_links_still_jumps_ahead_through_the_state_walk() {
        // Same race as above, but the raised batch carries more links than
        // CLAIM_LEVEL_DRIVER_LINKS (an aged backlog), so its level is found by
        // the state-index walk instead of being scanned from the batch.
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b-bg", "req-bg", r#"["ocr"]"#);
        insert_batch(&conn, "b-hi", "req-hi", r#"["ocr"]"#);
        conn.execute(
            "UPDATE processing_batches SET state = 'running', desired_state = 'run', planning_done = 1 WHERE id IN ('b-bg', 'b-hi')",
            [],
        )
        .expect("start batches");
        let first_admitted = admit_or_attach(&conn, "b-bg", "ocr", "a1", 0, "", "ocr:light", None)
            .expect("admit background unit");
        let second_admitted = admit_or_attach(&conn, "b-hi", "ocr", "a6", 0, "", "ocr:light", None)
            .expect("admit raised unit");
        // Roles follow the physical id order: the smaller id is background.
        let (hi_batch, bg_task, hi_task) = if first_admitted.task_id < second_admitted.task_id {
            ("b-hi", first_admitted.task_id, second_admitted.task_id)
        } else {
            ("b-bg", second_admitted.task_id, first_admitted.task_id)
        };
        conn.execute(
            "UPDATE processing_batches SET priority = 1 WHERE id = ?1",
            [hi_batch],
        )
        .expect("raise batch");
        // Settled units the raised batch still links: they count as links but
        // are never candidates.
        conn.execute(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?1)
             INSERT INTO processing_tasks (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state, created_at, updated_at)
             SELECT 'zz-filler-' || i, 'ocr', 'filler-' || i, 'corpus', 'asset', 'filler-' || i, 'succeeded', 1, 1 FROM n",
            [CLAIM_LEVEL_DRIVER_LINKS],
        )
        .expect("filler tasks");
        conn.execute(
            "INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, request_state, domain, subject_kind, subject_id)
             SELECT ?1, id, 'ocr', asset_id_snapshot, 'active', 'corpus', 'asset', subject_id
             FROM processing_tasks WHERE id LIKE 'zz-filler-%'",
            [hi_batch],
        )
        .expect("filler links");
        let links: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_batch_tasks WHERE batch_id = ?1",
                [hi_batch],
                |row| row.get(0),
            )
            .expect("links");
        assert!(links > CLAIM_LEVEL_DRIVER_LINKS);
        let first = claim_next(&conn, "worker", &["ocr"], 1_000)
            .expect("claim")
            .expect("a unit must be runnable");
        assert_eq!(first.task_id, hi_task, "the raised level is served first");
        let second = claim_next(&conn, "worker", &["ocr"], 1_000)
            .expect("claim")
            .expect("the background unit must be runnable");
        assert_eq!(second.task_id, bg_task);
    }

    #[test]
    fn set_batch_priority_validates_range_fences_revision_and_bumps() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr"]"#);
        set_batch_priority(&conn, "b1", 2, None).expect("raise to interactive");
        let (priority, revision): (i64, i64) = conn
            .query_row(
                "SELECT priority, revision FROM processing_batches WHERE id = 'b1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("priority row");
        assert_eq!((priority, revision), (2, 1));
        let stale = set_batch_priority(&conn, "b1", 1, Some(0));
        assert!(stale.is_err(), "a stale revision must fail closed");
        for bad in [-1, 3, 99] {
            assert!(
                set_batch_priority(&conn, "b1", bad, None).is_err(),
                "priority {bad} is outside 0..=2"
            );
        }
        assert!(set_batch_priority(&conn, "nope", 1, None).is_err());
        let unchanged: (i64, i64) = conn
            .query_row(
                "SELECT priority, revision FROM processing_batches WHERE id = 'b1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("priority row");
        assert_eq!(unchanged, (2, 1), "rejected writes change nothing");
        set_batch_priority(&conn, "b1", 1, Some(1)).expect("fenced write with the fresh revision");
        let lowered: i64 = conn
            .query_row(
                "SELECT priority FROM processing_batches WHERE id = 'b1'",
                [],
                |row| row.get(0),
            )
            .expect("priority row");
        assert_eq!(lowered, 1);
    }

    #[test]
    fn cancel_resets_batch_priority_to_background() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr"]"#);
        set_batch_priority(&conn, "b1", 2, None).expect("raise to interactive");
        control_batch(&conn, "b1", BatchAction::Cancel, None).expect("cancel");
        let priority: i64 = conn
            .query_row(
                "SELECT priority FROM processing_batches WHERE id = 'b1'",
                [],
                |row| row.get(0),
            )
            .expect("priority row");
        assert_eq!(priority, 0, "a cancelled batch keeps no priority");
        assert!(
            set_batch_priority(&conn, "b1", 1, None).is_err(),
            "a terminal batch takes no new priority"
        );
    }

    #[test]
    fn aging_promotes_exactly_one_starved_background_batch_to_high() {
        let (_dir, conn) = batch_db();
        for (id, req) in [
            ("b-old", "req-old"),
            ("b-new", "req-new"),
            ("b-hi", "req-hi"),
            ("b-empty", "req-empty"),
        ] {
            insert_batch(&conn, id, req, r#"["ocr"]"#);
        }
        conn.execute(
            "UPDATE processing_batches SET state = 'running', desired_state = 'run', planning_done = 1 WHERE id LIKE 'b-%'",
            [],
        )
        .expect("start batches");
        let old = admit_or_attach(&conn, "b-old", "ocr", "a1", 0, "", "ocr:light", None)
            .expect("old unit");
        admit_or_attach(&conn, "b-new", "ocr", "a6", 0, "", "ocr:light", None).expect("new unit");
        admit_or_attach(&conn, "b-hi", "ocr", "a2", 0, "", "ocr:light", None).expect("high unit");
        set_batch_priority(&conn, "b-hi", 2, None).expect("raise high batch");
        let now_ms: i64 = 10_000_000_000;
        conn.execute(
            "UPDATE processing_tasks SET created_at = ?1 WHERE id = ?2",
            rusqlite::params![now_ms - 1_900_000, old.task_id],
        )
        .expect("starve the old unit past the 30-minute bound");
        assert_eq!(apply_priority_aging(&conn, now_ms).expect("age"), 1);
        let priority = |id: &str| -> i64 {
            conn.query_row(
                "SELECT priority FROM processing_batches WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .expect("priority row")
        };
        assert_eq!(priority("b-old"), 1);
        assert_eq!(priority("b-new"), 0);
        assert_eq!(
            priority("b-hi"),
            2,
            "aging never touches interactive batches"
        );
        assert_eq!(
            priority("b-empty"),
            0,
            "a batch with nothing runnable gains nothing"
        );
        // Idempotent and capped: a second pass promotes nothing, never to 2.
        assert_eq!(apply_priority_aging(&conn, now_ms).expect("age again"), 0);
        assert_eq!(priority("b-old"), 1);
    }

    #[test]
    fn manual_system_batch_is_interactive_and_re_raised_on_every_demand() {
        let (_dir, conn) = batch_db();
        let priority = |id: &str| -> i64 {
            conn.query_row(
                "SELECT priority FROM processing_batches WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .expect("priority row")
        };
        let manual = ensure_system_batch(&conn, "manual").expect("create manual");
        assert_eq!(
            priority(&manual),
            2,
            "deliberate manual work is interactive by construction"
        );
        let repair = ensure_system_batch(&conn, "repair").expect("create repair");
        let bibliography = ensure_system_batch(&conn, "bibliography").expect("create bibliography");
        assert_eq!(priority(&repair), 0, "repair stays background");
        assert_eq!(
            priority(&bibliography),
            0,
            "background system batches stay background; aging caps at high"
        );
        // An archive whose manual row predates interactive manual priority
        // (0046 backfills nothing) — or was reset by a cancel — is re-raised
        // by the next demand.
        conn.execute(
            "UPDATE processing_batches SET priority = 0 WHERE id = ?1",
            [&manual],
        )
        .expect("reset priority");
        assert_eq!(
            ensure_system_batch(&conn, "manual").expect("reopen"),
            manual
        );
        assert_eq!(
            priority(&manual),
            2,
            "every demand re-raises the manual lane"
        );
    }

    #[test]
    fn manual_demand_reopens_a_cancelled_manual_batch_and_re_raises_it() {
        let (_dir, conn) = batch_db();
        let manual = ensure_system_batch(&conn, "manual").expect("create manual");
        let first = admit_or_attach(&conn, &manual, "ocr", "a1", 0, "", "ocr:light", None)
            .expect("first demand");
        control_batch(&conn, &manual, BatchAction::Cancel, None).expect("cancel");
        let (state, priority): (String, i64) = conn
            .query_row(
                "SELECT state, priority FROM processing_batches WHERE id = ?1",
                [&manual],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("cancelled batch row");
        assert_eq!(state, "cancelling");
        assert_eq!(priority, 0, "a cancel resets priority");

        // The next demand is fresh work: it reopens the long-lived container
        // and re-raises it, and only the fresh unit flows.
        let reopened = ensure_system_batch(&conn, "manual").expect("next demand");
        assert_eq!(reopened, manual);
        let (state, desired, priority): (String, String, i64) = conn
            .query_row(
                "SELECT state, desired_state, priority FROM processing_batches WHERE id = ?1",
                [&manual],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("reopened batch row");
        assert_eq!((state.as_str(), desired.as_str()), ("running", "run"));
        assert_eq!(
            priority, 2,
            "the next demand re-raises interactive priority"
        );
        let second = admit_or_attach(&conn, &manual, "ocr", "a1", 0, "", "ocr:light", None)
            .expect("second demand");
        assert_ne!(
            first.task_id, second.task_id,
            "a fresh demand is a fresh unit"
        );
        let claimed = claim_next(&conn, "s", &["ocr"], 1)
            .expect("claim")
            .expect("the fresh manual demand must be runnable");
        assert_eq!(claimed.task_id, second.task_id);
        let first_state: String = conn
            .query_row(
                "SELECT state FROM processing_tasks WHERE id = ?1",
                [&first.task_id],
                |row| row.get(0),
            )
            .expect("withdrawn demand state");
        assert_eq!(
            first_state, "cancelled",
            "cancelled demand is never resurrected"
        );
    }

    #[test]
    fn startup_sweep_re_raises_an_existing_manual_batch_only() {
        let (_dir, conn) = batch_db();
        assert!(
            !raise_manual_system_batch(&conn).expect("empty sweep"),
            "an archive with no manual row has nothing to raise"
        );
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM processing_batches", [], |row| {
                row.get(0)
            })
            .expect("batch count");
        assert_eq!(rows, 0, "the sweep never mints a batch row");
        let manual = ensure_system_batch(&conn, "manual").expect("create manual");
        // The owner's shape: a manual row created before interactive manual
        // priority (0046 defaults existing rows to background).
        conn.execute(
            "UPDATE processing_batches SET priority = 0 WHERE id = ?1",
            [&manual],
        )
        .expect("reset priority");
        assert!(raise_manual_system_batch(&conn).expect("startup sweep"));
        let priority: i64 = conn
            .query_row(
                "SELECT priority FROM processing_batches WHERE id = ?1",
                [&manual],
                |row| row.get(0),
            )
            .expect("priority row");
        assert_eq!(
            priority, 2,
            "an existing manual row is interactive before the next click"
        );
        assert!(
            !raise_manual_system_batch(&conn).expect("idempotent sweep"),
            "a second sweep changes nothing"
        );
    }

    #[test]
    fn custom_model_settings_stop_trusting_canonical_rows() {
        let (_dir, conn) = batch_db();
        assert_eq!(
            super::super::eligibility::embedding_decision(&conn, "a2").expect("decision"),
            super::super::eligibility::EmbeddingDecision::Fresh,
            "canonical rows are fresh under canonical settings"
        );
        conn.execute_batch("CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .expect("settings table");
        conn.execute(
            "INSERT INTO app_settings(key, value) VALUES ('openrouter_embedding_model', 'custom/model')",
            [],
        )
        .expect("custom model");
        let stale = super::super::eligibility::embedding_decision(&conn, "a2").expect("decision");
        assert!(
            matches!(
                stale,
                super::super::eligibility::EmbeddingDecision::Eligible { .. }
            ),
            "canonical rows under a custom model must reindex, got {stale:?}"
        );
        conn.execute(
            "UPDATE app_settings SET value = 'baai/bge-m3' WHERE key = 'openrouter_embedding_model'",
            [],
        )
        .expect("restore canonical model");
        assert_eq!(
            super::super::eligibility::embedding_decision(&conn, "a2").expect("decision"),
            super::super::eligibility::EmbeddingDecision::Fresh,
            "restoring the canonical model restores trust"
        );
    }

    #[test]
    fn custom_model_pin_commits_while_stable_and_refuses_after_a_switch() {
        let (_dir, conn) = batch_db();
        conn.execute_batch("CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .expect("settings table");
        let set_model = |model: &str| {
            conn.execute(
                "INSERT INTO app_settings(key, value) VALUES ('openrouter_embedding_model', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [model],
            )
            .expect("model setting");
        };
        set_model("custom/model");
        insert_batch(&conn, "b1", "req-1", r#"["embeddings"]"#);
        conn.execute(
            "UPDATE processing_batches SET state = 'running', desired_state = 'run', planning_done = 1 WHERE id = 'b1'",
            [],
        )
        .expect("start batch");
        let fingerprint = super::super::eligibility::embedding_input_fingerprint(&conn, "a9")
            .expect("fingerprint");
        let admitted = admit_or_attach(
            &conn,
            "b1",
            "embedding",
            "a9",
            0,
            &fingerprint,
            "emb-ch",
            None,
        )
        .expect("admit");
        // NOTE: admit_or_attach takes the caller contract verbatim; the
        // planning path resolves the effective pin (covered below by the
        // commit gate refusing a stale pin after a model switch).
        let _ = admitted;
        let effective = super::super::eligibility::resolve_effective_embedding_contract(&conn)
            .expect("resolve");
        assert_ne!(
            effective.hash,
            super::super::eligibility::current_embedding_contract_hash(),
            "a custom model owns its own space"
        );
        // A task pinned to the legacy space no longer commits once settings
        // moved: the gate refuses configuration_changed without publishing.
        conn.execute(
            "UPDATE processing_tasks SET state = 'running', lease_epoch = 3, contract_hash = ?1 WHERE id = ?2",
            rusqlite::params![
                super::super::eligibility::current_embedding_contract_hash(),
                admitted.task_id
            ],
        )
        .expect("legacy pin");
        let published = std::cell::Cell::new(false);
        let err = commit_success_with(
            &conn,
            &admitted.task_id,
            3,
            "embedding",
            "embedded",
            "{}",
            |_| {
                published.set(true);
                Ok(())
            },
        )
        .expect_err("a legacy pin under custom settings must fail");
        assert!(
            err.starts_with("configuration_changed"),
            "a moved contract must fail configuration_changed, got: {err}"
        );
        assert!(!published.get(), "a refused commit publishes nothing");
    }

    #[test]
    fn custom_space_pin_commits_while_stable_and_refuses_after_a_switch() {
        let (_dir, conn) = batch_db();
        conn.execute_batch("CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .expect("settings table");
        let set_model = |model: &str| {
            conn.execute(
                "INSERT INTO app_settings(key, value) VALUES ('openrouter_embedding_model', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [model],
            )
            .expect("model setting");
        };
        set_model("custom/model");
        let effective = super::super::eligibility::resolve_effective_embedding_contract(&conn)
            .expect("resolve");
        assert_ne!(
            effective.hash,
            super::super::eligibility::current_embedding_contract_hash(),
            "a custom model owns its own space"
        );
        insert_batch(&conn, "b1", "req-1", r#"["embeddings"]"#);
        conn.execute(
            "UPDATE processing_batches SET state = 'running', desired_state = 'run', planning_done = 1 WHERE id = 'b1'",
            [],
        )
        .expect("start batch");
        // Admission pins the resolved space (what advance_planning stores).
        let fingerprint = super::super::eligibility::embedding_input_fingerprint(&conn, "a9")
            .expect("fingerprint");
        let admitted = admit_or_attach(
            &conn,
            "b1",
            "embedding",
            "a9",
            0,
            &fingerprint,
            &effective.hash,
            None,
        )
        .expect("admit");
        conn.execute(
            "UPDATE processing_tasks SET state = 'running', lease_epoch = 3 WHERE id = ?1",
            [&admitted.task_id],
        )
        .expect("run it");
        let published = std::cell::Cell::new(false);
        commit_success_with(
            &conn,
            &admitted.task_id,
            3,
            "embedding",
            "embedded",
            "{}",
            |_| {
                published.set(true);
                Ok(())
            },
        )
        .expect("a stable custom space commits");
        assert!(published.get());
        // Switching models invalidates the pin: the gate refuses without
        // publishing, so old-space vectors are never reused.
        set_model("other/model");
        let fingerprint2 = super::super::eligibility::embedding_input_fingerprint(&conn, "a8")
            .expect("fingerprint");
        let admitted2 = admit_or_attach(
            &conn,
            "b1",
            "embedding",
            "a8",
            0,
            &fingerprint2,
            &effective.hash,
            None,
        )
        .expect("admit with the stale pin");
        conn.execute(
            "UPDATE processing_tasks SET state = 'running', lease_epoch = 5 WHERE id = ?1",
            [&admitted2.task_id],
        )
        .expect("run it");
        let published2 = std::cell::Cell::new(false);
        let err = commit_success_with(
            &conn,
            &admitted2.task_id,
            5,
            "embedding",
            "embedded",
            "{}",
            |_| {
                published2.set(true);
                Ok(())
            },
        )
        .expect_err("a moved contract must fail");
        assert!(
            err.starts_with("configuration_changed"),
            "a moved contract must fail configuration_changed, got: {err}"
        );
        assert!(!published2.get(), "a refused commit publishes nothing");
    }

    #[test]
    fn task_documents_resolve_and_preserve_missing_asset_tasks() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        control_batch(&conn, "b1", BatchAction::Resume, None).expect("start");
        advance_planning(&conn, "b1", 10, 200).expect("plan");
        let (tasks, _) = list_tasks(&conn, "b1", None, None, None, 50, 0).expect("tasks");
        let task = tasks.iter().find(|t| t.asset_id == "a1").expect("a1");
        let document = task.document.as_ref().expect("document");
        assert_eq!(document.asset_path, "a1.png");
        assert_eq!(document.page_number, None);
        assert_eq!(document.item_id, "i1");
        assert_eq!(document.item_title, "doc");
        assert_eq!(document.collection_id, "c1");
        assert_eq!(document.collection_name, "legajo");
        conn.execute(
            "UPDATE processing_tasks SET subject_id = 'missing' WHERE id = ?1",
            [&task.task_id],
        )
        .expect("unresolvable asset");
        let (after, _) = list_tasks(&conn, "b1", None, None, None, 50, 0).expect("tasks");
        assert_eq!(after.len(), tasks.len());
        assert!(after
            .iter()
            .find(|t| t.task_id == task.task_id)
            .unwrap()
            .document
            .is_none());
    }

    #[test]
    fn batch_history_counts_each_task_state_once() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr", "embeddings"]"#);
        let states = [
            "pending",
            "blocked",
            "running",
            "retry_wait",
            "interrupted",
            "failed",
            "succeeded",
            "cancelled",
        ];
        for (i, state) in states.iter().enumerate() {
            let id = format!("task-{i}");
            conn.execute(
                "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, subject_id, state, created_at, updated_at)
                 VALUES (?1, 'ocr', ?1, ?1, ?2, 10, 11)",
                rusqlite::params![id, state],
            ).expect("insert task");
            conn.execute(
                "INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, request_state)
                 VALUES ('b1', ?1, 'ocr', ?1, 'active')",
                [&id],
            ).expect("link task");
        }
        let (batches, _) = list_batches(&conn, None, None, 20).expect("history");
        let batch = &batches[0];
        assert_eq!(
            (
                batch.active_units,
                batch.failed_units,
                batch.succeeded_units
            ),
            (5, 1, 1)
        );
    }

    #[test]
    fn snapshots_list_and_detail_read_durable_state() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr", "embeddings"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        control_batch(&conn, "b1", BatchAction::Resume, None).expect("start");
        advance_planning(&conn, "b1", 10, 200).expect("plan");
        let snapshot = read_batch_snapshot(&conn, "b1").expect("snapshot");
        assert_eq!(snapshot.members_total, 8);
        assert_eq!(snapshot.members_classified, 8);
        assert!(snapshot.tasks_by_state.iter().any(|(s, _)| s == "pending"));
        let (batches, next) = list_batches(&conn, None, None, 50).expect("list");
        assert_eq!(batches.len(), 1);
        assert!(next.is_none());
        let (tasks, tasks_next) =
            list_tasks(&conn, "b1", Some("pending"), None, None, 50, 0).expect("tasks");
        assert!(!tasks.is_empty());
        assert!(tasks_next.is_none());
        assert!(tasks.iter().all(|t| t.state == "pending"));
        let detail = read_task_detail(&conn, "b1", &tasks[0].task_id, 10).expect("detail");
        assert_eq!(detail.task_id, tasks[0].task_id);
        assert!(read_task_detail(&conn, "b1", "nope", 10).is_err());
        assert!(read_batch_snapshot(&conn, "nope").is_err());
    }

    /// Numbered pages are only worth having if the pages tile the list: every
    /// unit once, in order, with nothing dropped between one page and the
    /// next. A wrong OFFSET is invisible on page one and silently eats or
    /// repeats a row from page two onwards, which is precisely what a
    /// walk-forward cursor could never do.
    #[test]
    fn offset_pages_tile_the_unit_list_without_gaps_or_repeats() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr", "embeddings"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        control_batch(&conn, "b1", BatchAction::Resume, None).expect("start");
        advance_planning(&conn, "b1", 10, 200).expect("plan");

        let (everything, _) = list_tasks(&conn, "b1", None, None, None, 200, 0).expect("all");
        assert!(everything.len() > 4, "needs several pages worth of units");
        let expected: Vec<String> = everything.iter().map(|t| t.task_id.clone()).collect();

        let page_size = 3;
        let mut paged: Vec<String> = Vec::new();
        let mut offset = 0;
        loop {
            let (page, _) =
                list_tasks(&conn, "b1", None, None, None, page_size, offset).expect("page");
            if page.is_empty() {
                break;
            }
            paged.extend(page.iter().map(|t| t.task_id.clone()));
            offset += page_size;
        }

        assert_eq!(paged, expected);

        // Past the end is an empty page, not an error and not a wrapped one.
        let (beyond, next) = list_tasks(
            &conn,
            "b1",
            None,
            None,
            None,
            page_size,
            expected.len() + 10,
        )
        .expect("beyond");
        assert!(beyond.is_empty());
        assert!(next.is_none());
    }

    #[test]
    fn ner_batch_admits_text_waits_on_ocr_and_skips_done_assets() {
        let (_dir, conn) = batch_db();
        conn.execute_batch(
            "CREATE TABLE entities (id TEXT PRIMARY KEY, item_id TEXT NOT NULL, asset_id TEXT,
               entity_type TEXT NOT NULL, value TEXT NOT NULL, source TEXT);
             INSERT INTO entities (id, item_id, asset_id, entity_type, value, source)
               VALUES ('n1', 'i1', 'a4', 'person', 'Artigas', 'spacy'),
                      ('n2', 'i1', 'a7', 'person', 'Rivera', 'manual'),
                      ('n3', 'i2', NULL, 'place', 'Montevideo', 'spacy');",
        )
        .expect("entities");
        insert_batch(&conn, "b1", "req-1", r#"["ocr", "ner"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string(), "c2".to_string()]).expect("prepare");
        control_batch(&conn, "b1", BatchAction::Resume, None).expect("start");
        advance_planning(&conn, "b1", 10, 200).expect("plan");
        let ner = |asset: &str| live_task(&conn, "corpus", "asset", asset, "ner").unwrap();
        // Text already there: admitted and runnable right away.
        assert!(ner("a2").is_some());
        // Only manual entities do not count as done.
        assert!(ner("a7").is_some());
        // Automatic entities already extracted: left alone.
        assert!(ner("a4").is_none());
        assert!(member_class(&conn, "b1", "a4")
            .1
            .contains("ner:already_done"));
        // An item-level run (asset_id NULL) covers every asset of its item.
        assert!(ner("a6").is_none());
        // Image without text: NER waits for its OCR task.
        let ocr_id = live_task(&conn, "corpus", "asset", "a1", "ocr")
            .unwrap()
            .unwrap();
        let ner_a1 = ner("a1").expect("ner waits for ocr");
        let (state, dependency): (String, Option<String>) = conn
            .query_row(
                "SELECT t.state, l.dependency_task_id FROM processing_tasks t
                   JOIN processing_batch_tasks l ON l.task_id = t.id WHERE t.id = ?1",
                [&ner_a1],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("ner task");
        assert_eq!((state.as_str(), dependency), ("blocked", Some(ocr_id)));
        // Audio has no OCR and no text: nothing to run.
        assert!(ner("a3").is_none());
    }

    #[test]
    fn a_text_extraction_task_is_claimed_not_judged_by_the_embedding_rule() {
        // Field bug 2026-10-08: every schema task of an embedded collection
        // ended skipped/already_satisfied before reaching the model.
        let (_dir, conn) = batch_db();
        conn.execute_batch(
            "CREATE TABLE entities (id TEXT PRIMARY KEY, item_id TEXT NOT NULL, asset_id TEXT,
               entity_type TEXT NOT NULL, value TEXT NOT NULL, source TEXT);",
        )
        .expect("entities");
        insert_batch(&conn, "b1", "req-1", r#"["ner"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        control_batch(&conn, "b1", BatchAction::Resume, None).expect("start");
        advance_planning(&conn, "b1", 10, 200).expect("plan");
        assert!(live_task(&conn, "corpus", "asset", "a2", "ner")
            .unwrap()
            .is_some());

        let claimed = claim_next(&conn, "s", &["ner"], 1)
            .unwrap()
            .expect("the task reaches the motor");
        assert_eq!(claimed.kind, "ner");
    }

    #[test]
    fn triples_batch_admits_text_waits_on_ocr_and_skips_done_assets() {
        let (_dir, conn) = batch_db();
        conn.execute_batch(
            "CREATE TABLE triples (id TEXT PRIMARY KEY, item_id TEXT NOT NULL, asset_id TEXT,
               subject TEXT NOT NULL, predicate TEXT NOT NULL, object TEXT NOT NULL,
               created_at INTEGER NOT NULL DEFAULT 0);
             INSERT INTO triples (id, item_id, asset_id, subject, predicate, object)
               VALUES ('t1', 'i1', 'a4', 'Artigas', 'fundó', 'Purificación'),
                      ('t2', 'i2', NULL, 'Barco', 'llevó', 'Cueros');",
        )
        .expect("triples");
        insert_batch(&conn, "b1", "req-1", r#"["ocr", "ner", "triples"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string(), "c2".to_string()]).expect("prepare");
        control_batch(&conn, "b1", BatchAction::Resume, None).expect("start");
        advance_planning(&conn, "b1", 10, 200).expect("plan");
        let triples = |asset: &str| live_task(&conn, "corpus", "asset", asset, "triples").unwrap();
        // Text already there: admitted next to its NER task.
        assert!(triples("a2").is_some());
        assert!(live_task(&conn, "corpus", "asset", "a2", "ner")
            .unwrap()
            .is_some());
        // Triples already extracted for the asset or its whole item: left alone.
        assert!(triples("a4").is_none());
        assert!(member_class(&conn, "b1", "a4")
            .1
            .contains("triples:already_done"));
        assert!(triples("a6").is_none());
        // Image without text: triples wait for its OCR task.
        let ocr_id = live_task(&conn, "corpus", "asset", "a1", "ocr")
            .unwrap()
            .unwrap();
        let triples_a1 = triples("a1").expect("triples wait for ocr");
        let dependency: Option<String> = conn
            .query_row(
                "SELECT dependency_task_id FROM processing_batch_tasks WHERE task_id = ?1",
                [&triples_a1],
                |row| row.get(0),
            )
            .expect("triples link");
        assert_eq!(dependency, Some(ocr_id));
        // Audio has no OCR and no text: nothing to run.
        assert!(triples("a3").is_none());
    }

    #[test]
    fn a_succeeded_dependency_unblocks_its_dependent_without_a_scan() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr", "embeddings"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        control_batch(&conn, "b1", BatchAction::Resume, None).expect("start");
        advance_planning(&conn, "b1", 10, 200).expect("plan");
        let ocr_id = live_task(&conn, "corpus", "asset", "a1", "ocr")
            .unwrap()
            .unwrap();
        let embedding_id = live_task(&conn, "corpus", "asset", "a1", "embedding")
            .unwrap()
            .unwrap();
        let state = |id: &str| -> String {
            conn.query_row(
                "SELECT state FROM processing_tasks WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .expect("state")
        };
        assert_eq!(state(&embedding_id), "blocked");
        conn.execute(
            "UPDATE processing_tasks SET state = 'succeeded' WHERE id = ?1",
            [&ocr_id],
        )
        .expect("finish ocr");
        assert_eq!(state(&embedding_id), "pending");
    }

    #[test]
    fn retry_opens_a_new_cycle_and_pulls_failed_dependencies() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr", "embeddings"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        control_batch(&conn, "b1", BatchAction::Resume, None).expect("start");
        advance_planning(&conn, "b1", 10, 200).expect("plan");
        let ocr_id = live_task(&conn, "corpus", "asset", "a1", "ocr")
            .unwrap()
            .unwrap();
        let embedding_id = live_task(&conn, "corpus", "asset", "a1", "embedding")
            .unwrap()
            .unwrap();
        // Fail the OCR unit terminally: its blocked embedding must follow,
        // with no settle call — the 0038 trigger does it on the transition.
        conn.execute(
            "UPDATE processing_tasks SET state = 'failed', last_error_code = 'corrupt_pdf', last_error_message = 'locked' WHERE id = ?1",
            [&ocr_id],
        )
        .expect("fail ocr");
        let dep_state: String = conn
            .query_row(
                "SELECT state FROM processing_tasks WHERE id = ?1",
                [&embedding_id],
                |row| row.get(0),
            )
            .expect("dependent failed");
        assert_eq!(dep_state, "failed");
        // Retrying only the embedding reopens the OCR chain too.
        let reopened = retry_failed(&conn, "b1", Some(&embedding_id)).expect("retry");
        assert_eq!(reopened, 2);
        for (id, expected_state) in [(&ocr_id, "pending"), (&embedding_id, "blocked")] {
            let (state, cycle): (String, i64) = conn
                .query_row(
                    "SELECT state, retry_cycle FROM processing_tasks WHERE id = ?1",
                    [id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .expect("reopened");
            assert_eq!((state.as_str(), cycle), (expected_state, 1));
        }
        // A second retry of a non-failed unit is rejected, not duplicated.
        assert!(retry_failed(&conn, "b1", Some(&embedding_id)).is_err());
    }

    #[test]
    fn ocrc_retry_shared_task_waits_for_the_other_batch_and_skip_releases_it() {
        let (_dir, conn) = batch_db();
        let (ocr, embedding) = plan_ocr_then_embedding(&conn);
        insert_batch(&conn, "b2", "req-2", r#"["embeddings"]"#);
        link_batch_task(&conn, "b2", &embedding, "embedding", "a1", None).unwrap();
        conn.execute(
            "UPDATE processing_tasks SET state = 'failed' WHERE id = ?1",
            [&embedding],
        )
        .unwrap();

        assert_eq!(retry_failed(&conn, "b2", Some(&embedding)).unwrap(), 1);
        assert_eq!(state_of(&conn, &ocr), "pending");
        assert_eq!(state_of(&conn, &embedding), "blocked");
        assert_eq!(dependency_of(&conn, "b1", &embedding), Some(ocr.clone()));
        assert_eq!(dependency_of(&conn, "b2", &embedding), None);
        mark_skipped(&conn, &ocr, "already_satisfied").unwrap();
        assert_eq!(state_of(&conn, &embedding), "pending");
    }

    fn start_ocrc_retry_batch(conn: &Connection) {
        insert_batch(
            conn,
            "b1",
            "req-1",
            r#"["ocr_correction", "summary", "ner", "triples"]"#,
        );
        prepare_membership(conn, "b1", &["c1".to_string()]).unwrap();
        control_batch(conn, "b1", BatchAction::Resume, None).unwrap();
        advance_planning(conn, "b1", 10, 200).unwrap();
        for kind in ["ocr_correction", "summary", "ner", "triples"] {
            assert_eq!(count_kind(conn, "b1", kind), 4, "{kind}");
        }
    }

    fn fail_four_corrections(conn: &Connection, now: i64, message: &str) {
        for _ in 0..4 {
            let task = claim_next(conn, "session", &["ocr_correction"], now)
                .unwrap()
                .expect("claim correction");
            assert_eq!(
                fail_attempt(
                    conn,
                    &task.task_id,
                    task.lease_epoch,
                    task.attempt_number,
                    "ocr_correction_failed",
                    message,
                    false,
                    None,
                    now + 1,
                )
                .unwrap(),
                FailOutcome::Failed
            );
        }
    }

    #[test]
    fn ocrc_retry_second_terminal_failure_settles_twelve_dependents() {
        let (_dir, conn) = batch_db();
        start_ocrc_retry_batch(&conn);
        fail_four_corrections(&conn, 1_000, "first failure");
        assert!(maybe_finalize_batch(&conn, "b1").unwrap());
        assert_eq!(retry_failed(&conn, "b1", None).unwrap(), 16);
        promote_ready_batches(&conn).unwrap();

        fail_four_corrections(&conn, 2_000, "second failure");
        let (tasks, _) = list_tasks(&conn, "b1", None, None, None, 20, 0).unwrap();
        assert_eq!(tasks.len(), 16);
        for task in tasks {
            assert_eq!(task.state, "failed");
            assert_eq!(task.retry_cycle, 1);
            if task.kind == "ocr_correction" {
                assert_eq!(task.attempt_count, 2);
                let detail = read_task_detail(&conn, "b1", &task.task_id, 2).unwrap();
                assert_eq!(detail.attempts.len(), 2);
                assert_eq!(
                    detail.attempts[0].error_message.as_deref(),
                    Some("second failure")
                );
                assert_eq!(
                    detail.attempts[1].error_message.as_deref(),
                    Some("first failure")
                );
            } else {
                let dep = task.dependency_task_id.unwrap();
                assert_eq!(task.attempt_count, 0);
                assert_eq!(task.outcome, "dependency_failed");
                assert_eq!(task.error_code.as_deref(), Some("dependency_failed"));
                assert_eq!(
                    task.error_message.unwrap(),
                    format!("dependency {dep} ended as failed")
                );
            }
        }
        assert!(maybe_finalize_batch(&conn, "b1").unwrap());
        assert_eq!(
            read_batch_snapshot(&conn, "b1").unwrap().state,
            "completed_with_errors"
        );
    }

    #[test]
    fn ocrc_retry_startup_repairs_twelve_legacy_pending_dependents() {
        let (_dir, conn) = batch_db();
        start_ocrc_retry_batch(&conn);
        fail_four_corrections(&conn, 1_000, "first failure");
        assert_eq!(retry_failed(&conn, "b1", None).unwrap(), 16);
        // Model the old retry, which reopened the children as pending.
        conn.execute(
            "UPDATE processing_tasks SET state = 'pending' WHERE kind != 'ocr_correction'",
            [],
        )
        .unwrap();
        let rejection = "correction_rejected:deleted legacy fixture";
        fail_four_corrections(&conn, 2_000, rejection);

        assert_eq!(settle_blocked_dependents(&conn).unwrap(), 12);
        assert_eq!(settle_blocked_dependents(&conn).unwrap(), 0);
        let (tasks, _) = list_tasks(&conn, "b1", None, None, None, 20, 0).unwrap();
        assert_eq!(tasks.len(), 16);
        for task in tasks {
            assert_eq!(task.state, "failed");
            assert_eq!(task.retry_cycle, 1);
            if task.kind == "ocr_correction" {
                assert_eq!(task.attempt_count, 2);
                assert_eq!(task.error_code.as_deref(), Some("ocr_correction_failed"));
                assert_eq!(task.error_message.as_deref(), Some(rejection));
            } else {
                let dep = task.dependency_task_id.unwrap();
                assert_eq!(task.attempt_count, 0);
                assert_eq!(task.error_code.as_deref(), Some("dependency_failed"));
                assert_eq!(
                    task.error_message.unwrap(),
                    format!("dependency {dep} ended as failed")
                );
            }
        }
        assert_eq!(retry_failed(&conn, "b1", None).unwrap(), 16);
    }

    #[test]
    fn control_rejects_stale_revisions() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr"]"#);
        let revision: i64 = conn
            .query_row(
                "SELECT revision FROM processing_batches WHERE id = 'b1'",
                [],
                |row| row.get(0),
            )
            .expect("revision");
        control_batch(&conn, "b1", BatchAction::Pause, Some(revision + 99)).expect_err("stale");
        control_batch(&conn, "b1", BatchAction::Pause, Some(revision)).expect("fresh");
    }

    #[test]
    fn cancelling_batch_rejects_retry() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b", "req", r#"["ocr"]"#);
        let task = admit_or_attach(&conn, "b", "ocr", "a1", 0, "", "ocr:light", None).unwrap();
        conn.execute(
            "UPDATE processing_tasks SET state='failed' WHERE id=?1",
            [&task.task_id],
        )
        .unwrap();
        conn.execute(
            "UPDATE processing_batches SET state='cancelling', desired_state='cancel' WHERE id='b'",
            [],
        )
        .unwrap();
        assert!(retry_failed(&conn, "b", Some(&task.task_id)).is_err());
        let state: String = conn
            .query_row(
                "SELECT state FROM processing_tasks WHERE id=?1",
                [&task.task_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(state, "failed");
    }

    #[test]
    fn cancelling_batch_rejects_pause_and_resume() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b", "req", r#"["ocr"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='cancelling', desired_state='cancel' WHERE id='b'",
            [],
        )
        .unwrap();
        assert!(control_batch(&conn, "b", BatchAction::Pause, None).is_err());
        assert!(control_batch(&conn, "b", BatchAction::Resume, None).is_err());
        let state: (String, String) = conn
            .query_row(
                "SELECT state, desired_state FROM processing_batches WHERE id='b'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(state, ("cancelling".to_string(), "cancel".to_string()));
    }

    #[test]
    fn reconcile_parks_contract_drift_without_failing() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["embeddings"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        control_batch(&conn, "b1", BatchAction::Resume, None).expect("start");
        advance_planning(&conn, "b1", 10, 200).expect("plan");
        // Simulate a provider/model change after admission.
        conn.execute(
            "UPDATE processing_tasks SET contract_hash = 'old-contract' WHERE kind = 'embedding' AND state = 'pending'",
            [],
        )
        .expect("drift contracts");
        let parked = reconcile_contracts(&conn).expect("reconcile");
        assert!(parked > 0);
        let blocked: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_tasks WHERE state = 'blocked' AND outcome = 'configuration_changed'",
                [],
                |row| row.get(0),
            )
            .expect("blocked count");
        assert_eq!(blocked as usize, parked);
        let failed: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_tasks WHERE state = 'failed'",
                [],
                |row| row.get(0),
            )
            .expect("failed count");
        assert_eq!(failed, 0, "drift parks, never fails");
    }

    #[test]
    fn batch_history_paginates_newest_first() {
        let (_dir, conn) = batch_db();
        for index in 0..3 {
            let id = format!("b{index}");
            let request = format!("req-{index}");
            conn.execute(
                "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, created_at, updated_at)
                 VALUES (?1, ?2, 'user', 'completed', 'run', '[\"ocr\"]', ?3, ?3)",
                rusqlite::params![id, request, 100 + index],
            )
            .expect("insert batch");
        }
        let (page1, cursor) = list_batches(&conn, None, None, 2).expect("page 1");
        assert_eq!(page1.len(), 2);
        assert_eq!(page1[0].id, "b2");
        assert!(page1.iter().all(|batch| batch.active_units == 0
            && batch.failed_units == 0
            && batch.succeeded_units == 0));
        let cursor = cursor.expect("more pages");
        let (page2, cursor) = list_batches(&conn, None, Some(cursor), 2).expect("page 2");
        assert_eq!(page2.len(), 1);
        assert_eq!(page2[0].id, "b0");
        assert!(cursor.is_none());
    }

    #[test]
    fn a_discarded_draft_stays_out_of_the_batch_lists() {
        let (_dir, conn) = batch_db();
        for (id, state, started) in [
            ("draft", "cancelled", None),
            ("stopped", "cancelled", Some(150_i64)),
            ("done", "completed", Some(160_i64)),
        ] {
            conn.execute(
                "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, created_at, updated_at, started_at)
                 VALUES (?1, ?1, 'user', ?2, 'cancel', '[\"ocr\"]', 100, 100, ?3)",
                rusqlite::params![id, state, started],
            )
            .expect("insert batch");
        }
        let (all, _) = list_batches(&conn, None, None, 50).expect("list");
        let mut ids: Vec<&str> = all.iter().map(|b| b.id.as_str()).collect();
        ids.sort_unstable();
        assert_eq!(ids, ["done", "stopped"]);
        let cancelled = ["cancelled".to_string()];
        let (history, _) = list_batches(&conn, Some(&cancelled), None, 50).expect("history");
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].id, "stopped");
    }

    #[test]
    fn the_snapshot_says_what_planning_decided_for_each_member() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr", "embeddings"]"#);
        prepare_membership(&conn, "b1", &["c1".to_string()]).expect("prepare");
        advance_planning(&conn, "b1", 10, 200).expect("plan");
        let snapshot = read_batch_snapshot(&conn, "b1").expect("snapshot");
        let mut expected: Vec<(String, i64)> = conn
            .prepare(
                "SELECT classification, COUNT(*) FROM processing_batch_members
                 WHERE batch_id = 'b1' GROUP BY classification ORDER BY classification",
            )
            .expect("prepare")
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .expect("query")
            .collect::<Result<_, _>>()
            .expect("rows");
        assert!(expected.len() > 1, "the fixture mixes classifications");
        expected.sort();
        assert_eq!(snapshot.members_by_classification, expected);
        let total: i64 = snapshot
            .members_by_classification
            .iter()
            .map(|(_, n)| n)
            .sum();
        assert_eq!(total, snapshot.members_total);
    }

    #[test]
    fn request_rows_answer_replay_without_duplicating() {
        let (_dir, conn) = batch_db();
        assert!(find_request(&conn, "req-1").expect("lookup").is_none());
        record_request(
            &conn,
            "req-1",
            "prepare",
            None,
            "hash-a",
            r#"{"members":2}"#,
            7,
        )
        .expect("record");
        let replay = find_request(&conn, "req-1").expect("replay").expect("row");
        assert_eq!(
            replay,
            IdempotentRequest {
                batch_id: None,
                payload_hash: "hash-a".to_string(),
                response_json: Some(r#"{"members":2}"#.to_string()),
            }
        );
        // Same id twice is a primary-key conflict: concurrent duplicates
        // serialize here instead of forking a second batch.
        assert!(record_request(&conn, "req-1", "prepare", None, "hash-a", "{}", 8).is_err());
    }

    #[test]
    fn a_terminal_result_does_not_prevent_new_revision_admission() {
        let (_dir, conn) = batch_db();
        let batch = ensure_system_batch(&conn, "manual").unwrap();
        let old = admit_or_attach(&conn, &batch, "ocr", "a1", 0, "", "ocr:light", None).unwrap();
        conn.execute(
            "UPDATE processing_tasks SET state='succeeded' WHERE id=?1",
            [&old.task_id],
        )
        .unwrap();
        let next =
            admit_or_attach(&conn, &batch, "ocr", "a1", 1, "new", "ocr:light", None).unwrap();
        assert_ne!(old.task_id, next.task_id);
        assert_eq!(
            claim_next(&conn, "s", &["ocr"], 1)
                .unwrap()
                .unwrap()
                .task_id,
            next.task_id
        );
        let old_state: String = conn
            .query_row(
                "SELECT state FROM processing_tasks WHERE id=?1",
                [&old.task_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(old_state, "succeeded");
    }

    #[test]
    fn retrying_a_completed_error_batch_makes_its_task_claimable() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b", "req", r#"["ocr"]"#);
        conn.execute("UPDATE processing_batches SET state='completed_with_errors',planning_done=1 WHERE id='b'", []).unwrap();
        let task = admit_or_attach(&conn, "b", "ocr", "a1", 0, "", "ocr:light", None).unwrap();
        conn.execute(
            "UPDATE processing_tasks SET state='failed' WHERE id=?1",
            [&task.task_id],
        )
        .unwrap();
        retry_failed(&conn, "b", Some(&task.task_id)).unwrap();
        promote_ready_batches(&conn).unwrap();
        assert_eq!(
            claim_next(&conn, "s", &["ocr"], 1)
                .unwrap()
                .unwrap()
                .task_id,
            task.task_id
        );
    }

    #[test]
    fn batches_waiting_for_another_engine_do_not_starve_the_rest() {
        let (_dir, conn) = batch_db();
        save_setting(&conn, "ocrl_engine", "tiny");
        let manual = ensure_system_batch(&conn, "manual").unwrap();
        let held = admit_or_attach(&conn, &manual, "ocr", "a1", 0, "", "ocr:high", None).unwrap();
        let waiting: Vec<String> = (0..6).map(|n| format!("w{n}")).collect();
        for id in &waiting {
            insert_batch(&conn, id, id, r#"["ocr", "ocr_local_light"]"#);
            prepare_membership(&conn, id, &["c1".to_string()]).unwrap();
        }
        insert_batch(&conn, "z", "z", r#"["embeddings"]"#);
        prepare_membership(&conn, "z", &["c2".to_string()]).unwrap();
        let tick = || {
            for id in planning_batches(&conn).unwrap() {
                advance_planning(&conn, &id, 1, 200).unwrap();
            }
        };
        let planned = |id: &str| read_batch_snapshot(&conn, id).unwrap().planning_done;
        for _ in 0..20 {
            tick();
        }
        assert!(planned("z"));
        assert!(!waiting.iter().any(|id| planned(id)));

        // Each of them goes on as soon as the page is free.
        conn.execute(
            "UPDATE processing_tasks SET state = 'cancelled' WHERE id = ?1",
            [held.task_id],
        )
        .unwrap();
        for _ in 0..20 {
            tick();
        }
        assert!(waiting.iter().all(|id| planned(id)));
    }

    #[test]
    fn analyzing_a_paused_draft_finishes_without_claiming_work() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b", "req", r#"["ocr"]"#);
        conn.execute(
            "UPDATE processing_batches SET desired_state='pause' WHERE id='b'",
            [],
        )
        .unwrap();
        prepare_membership(&conn, "b", &["c1".to_string()]).unwrap();
        assert_eq!(planning_batches(&conn).unwrap(), vec!["b".to_string()]);
        advance_planning(&conn, "b", 10, 200).unwrap();
        let snapshot = read_batch_snapshot(&conn, "b").unwrap();
        assert!(snapshot.planning_done);
        assert_eq!(snapshot.state, "ready");
        assert!(claim_next(&conn, "s", &["ocr"], 1).unwrap().is_none());
    }

    #[test]
    fn automatic_ocr_does_not_replace_a_newly_arrived_extraction() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b", "req", r#"["ocr"]"#);
        conn.execute("UPDATE processing_batches SET state='running',desired_state='run',planning_done=1 WHERE id='b'", []).unwrap();
        let task = admit_or_attach(&conn, "b", "ocr", "a1", 0, "", "ocr:light", None).unwrap();
        conn.execute("INSERT INTO extractions(id,asset_id,text_content,method,created_at) VALUES('new','a1','edited text','ocr',1)", []).unwrap();
        assert!(claim_next(&conn, "s", &["ocr"], 1).unwrap().is_none());
        let state: String = conn
            .query_row(
                "SELECT state FROM processing_tasks WHERE id=?1",
                [&task.task_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(state, "skipped");
    }

    #[test]
    fn a_partial_pdf_import_is_not_classified_as_complete() {
        let (_dir, conn) = batch_db();
        conn.execute("DELETE FROM assets WHERE id='a5p2'", [])
            .unwrap();
        assert_eq!(
            super::super::eligibility::ocr_decision(&conn, "a5").unwrap(),
            super::super::eligibility::OcrDecision::Eligible
        );
    }

    #[test]
    fn repair_finds_missing_work_beyond_sixteen_fresh_assets() {
        let (_dir, conn) = batch_db();
        conn.execute("DELETE FROM assets WHERE id!='a2'", [])
            .unwrap();
        let text: String = conn
            .query_row(
                "SELECT text_content FROM extractions WHERE id='e2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        for index in 0..17 {
            let id = format!("copy-{index:02}");
            let ext = format!("ext-{index}");
            conn.execute("INSERT INTO assets(id,item_id,path,type,created_at) VALUES(?1,'i1','a.png','image',?2)", rusqlite::params![id,index+10]).unwrap();
            conn.execute("INSERT INTO extractions(id,asset_id,text_content,method,created_at) VALUES(?1,?2,?3,'ocr',1)", rusqlite::params![ext,id,text]).unwrap();
            if index < 16 {
                conn.execute("INSERT INTO vec_assets SELECT ?1,item_id,embedding,embedding_model,embedding_contract,dimensions FROM vec_assets WHERE asset_id='a2'", [&id]).unwrap();
                insert_matching_chunks(&conn, &id, "i1", &ext, &text);
            }
        }
        let candidates = crate::nlp::embeddings::scan_text_assets(&conn, Some(16), true).unwrap();
        assert_eq!(
            candidates
                .iter()
                .map(|row| row.asset_id.as_str())
                .collect::<Vec<_>>(),
            vec!["copy-16"]
        );
    }

    #[test]
    fn forced_backfill_preserves_published_vectors_until_replacement_succeeds() {
        let (_dir, conn) = batch_db();
        conn.execute("DELETE FROM assets WHERE id!='a2'", [])
            .unwrap();
        let before: Vec<u8> = conn
            .query_row(
                "SELECT embedding FROM vec_assets WHERE asset_id='a2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let chunks_before: Vec<Vec<u8>> = conn
            .prepare("SELECT embedding FROM rag_chunks WHERE asset_id='a2' ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let report = crate::nlp::commands::admit_backfill(&conn, true, None).unwrap();
        assert_eq!(report.requested, 1);
        let task = claim_next(&conn, "force-test", &["embedding"], now_ms())
            .unwrap()
            .expect("fresh vectors still admit forced replacement");
        fail_attempt(
            &conn,
            &task.task_id,
            task.lease_epoch,
            task.attempt_number,
            "provider_failure",
            "offline",
            false,
            None,
            now_ms(),
        )
        .unwrap();
        let after: Vec<u8> = conn
            .query_row(
                "SELECT embedding FROM vec_assets WHERE asset_id='a2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let chunks_after: Vec<Vec<u8>> = conn
            .prepare("SELECT embedding FROM rag_chunks WHERE asset_id='a2' ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(before, after);
        assert_eq!(chunks_before, chunks_after);
        assert_eq!(
            super::super::eligibility::embedding_decision(&conn, "a2").unwrap(),
            super::super::eligibility::EmbeddingDecision::Fresh
        );
    }

    #[test]
    fn cancelled_revision_suppresses_automatic_repair_until_input_changes() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "user", "req-user", r#"["embeddings"]"#);
        let revision = source_revision(&conn, "a6").unwrap();
        let fingerprint =
            super::super::eligibility::embedding_input_fingerprint(&conn, "a6").unwrap();
        admit_or_attach(
            &conn,
            "user",
            "embedding",
            "a6",
            revision,
            &fingerprint,
            &super::super::eligibility::current_embedding_contract_hash(),
            None,
        )
        .unwrap();
        control_batch(&conn, "user", BatchAction::Cancel, None).unwrap();
        let suppressed: Option<i64> = conn
            .query_row(
                "SELECT auto_suppressed_revision FROM processing_asset_revisions WHERE asset_id='a6'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(suppressed, Some(revision));

        let repair = ensure_system_batch(&conn, "repair").unwrap();
        assert!(admit_repair_or_attach(
            &conn,
            &repair,
            "a6",
            revision,
            &fingerprint,
            &super::super::eligibility::current_embedding_contract_hash(),
        )
        .unwrap()
        .is_none());
        conn.execute(
            "UPDATE processing_asset_revisions SET source_revision=source_revision+1 WHERE asset_id='a6'",
            [],
        )
        .unwrap();
        assert!(admit_repair_or_attach(
            &conn,
            &repair,
            "a6",
            revision + 1,
            &super::super::eligibility::embedding_input_fingerprint(&conn, "a6").unwrap(),
            &super::super::eligibility::current_embedding_contract_hash(),
        )
        .unwrap()
        .is_some());
    }

    /// R14: a background unit yields only to waiting work of a strictly
    /// higher level that this build can claim.
    #[test]
    fn background_work_yields_only_to_claimable_higher_priority_units() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "bg", "req-bg", r#"["embeddings"]"#);
        insert_batch(&conn, "user", "req-user", r#"["ocr"]"#);
        conn.execute_batch(
            "UPDATE processing_batches SET state = 'running';
             UPDATE processing_batches SET priority = 2 WHERE id = 'user';",
        )
        .unwrap();
        let background = admit_or_attach(&conn, "bg", "embedding", "a7", 0, "fp", "c", None)
            .unwrap()
            .task_id;
        let user = admit_or_attach(&conn, "user", "ocr", "a1", 0, "fp", "c", None)
            .unwrap()
            .task_id;
        let kinds = ["ocr", "embedding"];

        assert!(preempting_work_exists(&conn, &background, &kinds, 0).unwrap());
        assert!(
            !preempting_work_exists(&conn, &user, &kinds, 0).unwrap(),
            "the top level never yields"
        );
        assert!(
            !preempting_work_exists(&conn, &background, &["embedding"], 0).unwrap(),
            "a kind this build cannot claim does not count"
        );

        conn.execute(
            "UPDATE processing_batches SET desired_state = 'pause' WHERE id = 'user'",
            [],
        )
        .unwrap();
        assert!(
            !preempting_work_exists(&conn, &background, &kinds, 0).unwrap(),
            "a paused batch does not take the slot"
        );
    }

    /// R29: an OCR batch that left embeddings out keeps its pages away from
    /// automatic embedding (follow-up and repair sweep) until an explicit
    /// embedding request asks for them.
    #[test]
    fn an_ocr_only_batch_keeps_its_pages_out_of_automatic_embedding() {
        let (_dir, conn) = batch_db();
        let contract = super::super::eligibility::current_embedding_contract_hash();
        insert_batch(&conn, "ocr-only", "req-ocr", r#"["ocr"]"#);
        insert_batch(&conn, "both", "req-both", r#"["ocr","embeddings"]"#);
        let revision = source_revision(&conn, "a7").unwrap();
        let fingerprint =
            super::super::eligibility::embedding_input_fingerprint(&conn, "a7").unwrap();
        let ocr = admit_or_attach(&conn, "ocr-only", "ocr", "a7", revision, "fp", "c", None)
            .unwrap()
            .task_id;
        assert!(ocr_excludes_embeddings(&conn, &ocr).unwrap());

        suppress_auto_embedding(&conn, "a7", revision).unwrap();
        let automatic: Vec<String> =
            crate::nlp::embeddings::scan_auto_embedding_candidates(&conn, 16)
                .unwrap()
                .into_iter()
                .map(|candidate| candidate.asset_id)
                .collect();
        assert!(!automatic.contains(&"a7".to_string()), "{automatic:?}");
        assert!(
            automatic.contains(&"a6".to_string()),
            "other stale pages still repair"
        );
        let repair = ensure_system_batch(&conn, "repair").unwrap();
        assert!(
            admit_repair_or_attach(&conn, &repair, "a7", revision, &fingerprint, &contract)
                .unwrap()
                .is_none()
        );

        // The same OCR unit also asked for by a batch that wants embeddings.
        admit_or_attach(&conn, "both", "ocr", "a7", revision, "fp", "c", None).unwrap();
        assert!(!ocr_excludes_embeddings(&conn, &ocr).unwrap());

        // An explicit embedding request lifts the suppression.
        admit_or_attach(
            &conn,
            "both",
            "embedding",
            "a7",
            revision,
            &fingerprint,
            &contract,
            None,
        )
        .unwrap();
        let suppressed: Option<i64> = conn
            .query_row(
                "SELECT auto_suppressed_revision FROM processing_asset_revisions WHERE asset_id='a7'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(suppressed, None);
    }

    #[test]
    fn third_source_change_in_one_cycle_blocks_the_task() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b", "req", r#"["ocr"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id='b'",
            [],
        )
        .unwrap();
        let admitted = admit_or_attach(&conn, "b", "ocr", "a1", 0, "", "ocr:light", None).unwrap();
        for invalidation in 1..=3 {
            let task = claim_next(&conn, "worker", &["ocr"], invalidation)
                .unwrap()
                .unwrap();
            let outcome =
                record_source_change(&conn, &task.task_id, task.lease_epoch, "edited").unwrap();
            if invalidation < 3 {
                assert_eq!(outcome, SourceChangeOutcome::Requeued);
            } else {
                assert_eq!(outcome, SourceChangeOutcome::Blocked);
            }
        }
        let state: (String, String, i64) = conn
            .query_row(
                "SELECT state, outcome, source_invalidation_count FROM processing_tasks WHERE id=?1",
                [&admitted.task_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            state,
            ("blocked".to_string(), "source_unstable".to_string(), 3)
        );
    }

    /// Parks `kind`/`a1` and fails its attempt `rounds` times with `code`,
    /// returning every outcome. Each round claims at a clock past the
    /// previous retry time.
    fn fail_repeatedly(code: &str, message: &str, rounds: usize) -> Vec<FailOutcome> {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b", "req", r#"["ocr"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id='b'",
            [],
        )
        .unwrap();
        admit_or_attach(&conn, "b", "ocr", "a1", 0, "", "ocr:light", None).unwrap();
        let mut now = 1_000_i64;
        let mut outcomes = Vec::new();
        for _ in 0..rounds {
            let task = claim_next(&conn, "worker", &["ocr"], now)
                .unwrap()
                .expect("claimable once its retry time has passed");
            let outcome = fail_attempt(
                &conn,
                &task.task_id,
                task.lease_epoch,
                task.attempt_number,
                code,
                message,
                true,
                None,
                now,
            )
            .unwrap();
            if let FailOutcome::RetryWait { next_retry_at } = outcome {
                now = next_retry_at + 1;
            }
            outcomes.push(outcome);
        }
        outcomes
    }

    #[test]
    fn a_rate_limit_never_exhausts_the_retry_cycle() {
        let outcomes = fail_repeatedly(RATE_LIMITED_CODE, "429 Too Many Requests", 8);
        assert!(
            outcomes
                .iter()
                .all(|outcome| matches!(outcome, FailOutcome::RetryWait { .. })),
            "{outcomes:?}"
        );
    }

    #[test]
    fn a_rate_limit_backs_off_further_each_time_up_to_a_ceiling() {
        let delays: Vec<i64> = (0..10).map(rate_limited_delay_ms).collect();
        assert!(
            delays.windows(2).all(|pair| pair[1] >= pair[0]),
            "{delays:?}"
        );
        assert!(delays[3] > delays[0], "{delays:?}");
        assert_eq!(delays[8], delays[9], "capped: {delays:?}");
        assert!(delays[9] <= 900_000, "{delays:?}");
    }

    #[test]
    fn a_plain_transient_failure_still_ends_after_the_cycle_cap() {
        let outcomes = fail_repeatedly("provider_transient", "503 Service Unavailable", 3);
        assert!(matches!(outcomes[0], FailOutcome::RetryWait { .. }));
        assert!(matches!(outcomes[1], FailOutcome::RetryWait { .. }));
        assert_eq!(outcomes[2], FailOutcome::Failed);
    }

    #[test]
    fn retry_delay_is_jittered_and_respects_longer_provider_delay() {
        let first = retry_delay_with_jitter_ms("task-a", 1, 0);
        let second = retry_delay_with_jitter_ms("task-b", 1, 0);
        assert!((4_000..=6_000).contains(&first));
        assert!((4_000..=6_000).contains(&second));
        assert_ne!(first, second);

        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b", "req", r#"["ocr"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id='b'",
            [],
        )
        .unwrap();
        admit_or_attach(&conn, "b", "ocr", "a1", 0, "", "ocr:light", None).unwrap();
        let task = claim_next(&conn, "worker", &["ocr"], 1_000)
            .unwrap()
            .unwrap();
        let outcome = fail_attempt(
            &conn,
            &task.task_id,
            task.lease_epoch,
            task.attempt_number,
            "rate_limited",
            "slow down [retry_after_ms=120000]",
            true,
            None,
            1_000,
        )
        .unwrap();
        assert_eq!(
            outcome,
            FailOutcome::RetryWait {
                next_retry_at: 121_000
            }
        );
    }

    // ── E2a-3 domain-dispatched lock-in ──
    // Unsupported bibliography shapes remain isolated from the documentary
    // route; E2b-3 adds only bibliography/library/bibliography_sync.

    #[test]
    fn e2a3_red_bibliography_only_pending_is_never_claimed_nor_mutated() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id='b1'",
            [],
        )
        .unwrap();
        // Bibliography row until E2b: minted by direct SQL only. The snapshot
        // string deliberately collides with corpus asset a1 so a
        // snapshot-scoped lookup could not tell them apart.
        conn.execute(
            "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state, created_at, updated_at)
             VALUES ('t-biblio-only', 'ocr', 'a1', 'bibliography', 'item', 'bib-row-1', 'pending', 1, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, domain, subject_kind, subject_id, request_state)
             VALUES ('b1', 't-biblio-only', 'ocr', 'a1', 'bibliography', 'item', 'bib-row-1', 'active')",
            [],
        )
        .unwrap();
        let before: (String, String) = conn
            .query_row(
                "SELECT state, outcome FROM processing_tasks WHERE id = 't-biblio-only'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        let attempts_before: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_attempts WHERE task_id = 't-biblio-only'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let claimed = claim_next(&conn, "s", &["ocr"], 100).unwrap();
        assert!(
            claimed.is_none(),
            "bibliography rows must never be claimed, got {claimed:?}"
        );
        let after: (String, String) = conn
            .query_row(
                "SELECT state, outcome FROM processing_tasks WHERE id = 't-biblio-only'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            before, after,
            "claiming must never mutate a bibliography row"
        );
        let attempts_after: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_attempts WHERE task_id = 't-biblio-only'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            attempts_before, attempts_after,
            "claiming must never open an attempt on a bibliography row"
        );
    }

    #[test]
    fn e2a3_red_commit_rejects_bibliography_without_publishing() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id='b1'",
            [],
        )
        .unwrap();
        let fingerprint: String = conn
            .query_row(
                "SELECT id || '|' || path || '|' || COALESCE(size, -1) FROM assets WHERE id = 'a1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, domain, subject_kind, subject_id,
               input_revision, input_fingerprint, contract_hash, state, owner_session, lease_epoch, created_at, updated_at)
             VALUES ('t-biblio-commit', 'ocr', 'a1', 'bibliography', 'item', 'bib-commit-1',
               0, ?1, 'ocr:light', 'running', 's1', 7, 1, 1)",
            rusqlite::params![fingerprint],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, domain, subject_kind, subject_id, request_state)
             VALUES ('b1', 't-biblio-commit', 'ocr', 'a1', 'bibliography', 'item', 'bib-commit-1', 'active')",
            [],
        )
        .unwrap();
        let published = std::cell::Cell::new(false);
        let result = commit_success_with(&conn, "t-biblio-commit", 7, "ocr", "text", "{}", |_| {
            published.set(true);
            Ok(())
        });
        assert!(
            result.is_err(),
            "commit on a bibliography task must fail, got Ok"
        );
        assert!(
            result.unwrap_err().contains("unsupported_subject"),
            "bibliography commit must reject honestly"
        );
        assert!(
            !published.get(),
            "a rejected bibliography commit must never publish canonical rows"
        );
        let state: String = conn
            .query_row(
                "SELECT state FROM processing_tasks WHERE id = 't-biblio-commit'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(state.as_str(), "running");
    }

    // Documentary lock-in: passes before and after E2a-3, proving the slice
    // changed no scheduling/priority meaning on documentary rows.
    #[test]
    fn e2a3_lockin_retry_never_resurrects_cancelled_or_succeeded() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id='b1'",
            [],
        )
        .unwrap();
        let cancelled =
            admit_or_attach(&conn, "b1", "ocr", "a1", 0, "", "ocr:light", None).unwrap();
        conn.execute(
            "UPDATE processing_tasks SET state = 'cancelled' WHERE id = ?1",
            [&cancelled.task_id],
        )
        .unwrap();
        assert!(
            retry_failed(&conn, "b1", Some(&cancelled.task_id)).is_err(),
            "retrying a cancelled unit must error, not resurrect it"
        );
        let succeeded =
            admit_or_attach(&conn, "b1", "ocr", "a2", 0, "", "ocr:light", None).unwrap();
        conn.execute(
            "UPDATE processing_tasks SET state = 'succeeded' WHERE id = ?1",
            [&succeeded.task_id],
        )
        .unwrap();
        assert!(
            retry_failed(&conn, "b1", Some(&succeeded.task_id)).is_err(),
            "retrying a succeeded unit must error, not resurrect it"
        );
        for id in [&cancelled.task_id, &succeeded.task_id] {
            let (state, cycle): (String, i64) = conn
                .query_row(
                    "SELECT state, retry_cycle FROM processing_tasks WHERE id = ?1",
                    [id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            assert!(
                state == "cancelled" || state == "succeeded",
                "terminal history must stay terminal"
            );
            assert_eq!(cycle, 0);
        }
    }

    // ── E2a-3 GREEN: subject core, claim identity, DTO identity ──

    #[test]
    fn e2a3_green_subject_core_rejects_non_corpus_without_fallback() {
        let (_dir, conn) = migrated_db();
        for (id, request) in [("b1", "req-1"), ("repair", "req-repair")] {
            let origin = if id == "repair" { "repair" } else { "user" };
            conn.execute(
                "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, planning_done, created_at, updated_at)
                 VALUES (?1, ?2, ?3, 'running', 'run', '[\"ocr\", \"embeddings\"]', 1, 1, 1)",
                rusqlite::params![id, request, origin],
            )
            .unwrap();
        }
        let biblio = TaskSubject {
            domain: "bibliography".to_string(),
            subject_kind: "item".to_string(),
            subject_id: "bib-row-1".to_string(),
        };
        let err =
            admit_subject_or_attach(&conn, "b1", "ocr", &biblio, 0, "fp", "ch", None).unwrap_err();
        assert!(
            err.contains("unsupported_subject"),
            "bibliography admission must reject honestly, got: {err}"
        );
        let non_asset = TaskSubject {
            domain: "corpus".to_string(),
            subject_kind: "document".to_string(),
            subject_id: "a1".to_string(),
        };
        assert!(
            admit_subject_or_attach(&conn, "b1", "ocr", &non_asset, 0, "fp", "ch", None)
                .unwrap_err()
                .contains("unsupported_subject"),
            "non-asset subject kinds must reject"
        );
        let empty = TaskSubject {
            domain: "corpus".to_string(),
            subject_kind: "asset".to_string(),
            subject_id: String::new(),
        };
        assert!(
            admit_subject_or_attach(&conn, "b1", "ocr", &empty, 0, "fp", "ch", None)
                .unwrap_err()
                .contains("unsupported_subject"),
            "empty subject ids must reject"
        );
        // No silent fallback: nothing was admitted for the foreign subjects.
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM processing_tasks", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 0);
        // The corpus core admits; the legacy wrapper delegates to it and
        // attaches instead of duplicating.
        let created = admit_subject_or_attach(
            &conn,
            "b1",
            "ocr",
            &TaskSubject::corpus_asset("a1"),
            0,
            "fp-a1",
            "ch-a1",
            None,
        )
        .unwrap()
        .expect("corpus admission is never skipped");
        assert!(created.created);
        let attached =
            admit_or_attach(&conn, "b1", "ocr", "a1", 0, "fp-a1", "ch-a1", None).unwrap();
        assert!(!attached.created);
        assert_eq!(attached.task_id, created.task_id);
        // Repair core validates before touching repair state.
        let repair_err = admit_repair_subject_or_attach(
            &conn,
            "repair",
            &biblio,
            0,
            "fp",
            &super::super::eligibility::current_embedding_contract_hash(),
        )
        .unwrap_err();
        assert!(
            repair_err.contains("unsupported_subject"),
            "repair must reject bibliography before origin checks, got: {repair_err}"
        );
    }

    #[test]
    fn e2a3_green_claimed_task_carries_corpus_subject() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id='b1'",
            [],
        )
        .unwrap();
        let admitted = admit_or_attach(&conn, "b1", "ocr", "a1", 0, "", "ocr:light", None).unwrap();
        let claimed = claim_next(&conn, "s", &["ocr"], 100)
            .unwrap()
            .expect("corpus unit must be claimable");
        assert_eq!(claimed.task_id, admitted.task_id);
        assert_eq!(claimed.domain.as_str(), "corpus");
        assert_eq!(claimed.subject_kind.as_str(), "asset");
        assert_eq!(claimed.subject_id.as_str(), "a1");
        assert_eq!(claimed.asset_id.as_str(), "a1");
    }

    #[test]
    fn e2a3_green_list_and_detail_carry_subject_alongside_snapshot() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id='b1'",
            [],
        )
        .unwrap();
        let admitted = admit_or_attach(&conn, "b1", "ocr", "a1", 0, "", "ocr:light", None).unwrap();
        let (tasks, _) = list_tasks(&conn, "b1", None, None, None, 50, 0).unwrap();
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].task_id, admitted.task_id);
        assert_eq!(tasks[0].asset_id.as_str(), "a1");
        assert_eq!(tasks[0].domain.as_str(), "corpus");
        assert_eq!(tasks[0].subject_kind.as_str(), "asset");
        assert_eq!(tasks[0].subject_id.as_str(), "a1");
        let detail = read_task_detail(&conn, "b1", &admitted.task_id, 10).unwrap();
        assert_eq!(detail.asset_id.as_str(), "a1");
        assert_eq!(detail.domain.as_str(), "corpus");
        assert_eq!(detail.subject_kind.as_str(), "asset");
        assert_eq!(detail.subject_id.as_str(), "a1");
    }

    // Documentary lock-in: cancelling one sharer never cancels the
    // survivor's demand and never publishes; with no survivor the commit
    // fails `demand_lost`.
    #[test]
    fn e2a3_lockin_cancel_shared_task_settles_per_survivor_demand() {
        let (_dir, conn) = batch_db();
        for (id, request) in [("a", "req-a"), ("b", "req-b")] {
            insert_batch(&conn, id, request, r#"["ocr"]"#);
            conn.execute(
                "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id=?1",
                [id],
            )
            .unwrap();
        }
        let first = admit_or_attach(&conn, "a", "ocr", "a1", 0, "", "ocr:light", None).unwrap();
        let second = admit_or_attach(&conn, "b", "ocr", "a1", 0, "", "ocr:light", None).unwrap();
        assert_eq!(first.task_id, second.task_id);
        let task_id = first.task_id.clone();
        let claimed = claim_next(&conn, "worker", &["ocr"], 1_000)
            .unwrap()
            .expect("shared unit must be claimable");
        assert_eq!(claimed.task_id, task_id);
        control_batch(&conn, "a", BatchAction::Cancel, None).unwrap();
        let (a_link, b_link): (String, String) = conn
            .query_row(
                "SELECT (SELECT request_state FROM processing_batch_tasks WHERE batch_id='a' AND task_id=?1),
                        (SELECT request_state FROM processing_batch_tasks WHERE batch_id='b' AND task_id=?1)",
                [&task_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(a_link.as_str(), "cancelled");
        assert_eq!(
            b_link.as_str(),
            "active",
            "cancelling A must not touch B's demand"
        );
        assert!(
            execution_wanted(&conn, &task_id).unwrap(),
            "survivor demand keeps the unit wanted"
        );
        let published = std::cell::Cell::new(false);
        commit_success_with(
            &conn,
            &task_id,
            claimed.lease_epoch,
            "ocr",
            "text",
            "{}",
            |_| {
                published.set(true);
                Ok(())
            },
        )
        .expect("commit with survivor demand must succeed");
        assert!(published.get());
        assert_eq!(
            conn.query_row(
                "SELECT state FROM processing_tasks WHERE id=?1",
                [&task_id],
                |row| row.get::<_, String>(0)
            )
            .unwrap()
            .as_str(),
            "succeeded"
        );
        // No survivor: the late commit fails `demand_lost` and publishes nothing.
        for (id, request) in [("c", "req-c"), ("d", "req-d")] {
            insert_batch(&conn, id, request, r#"["ocr"]"#);
            conn.execute(
                "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id=?1",
                [id],
            )
            .unwrap();
        }
        let c = admit_or_attach(&conn, "c", "ocr", "a5p1", 0, "", "ocr:light", None).unwrap();
        admit_or_attach(&conn, "d", "ocr", "a5p1", 0, "", "ocr:light", None).unwrap();
        let stale = claim_next(&conn, "worker", &["ocr"], 2_000)
            .unwrap()
            .expect("second shared unit must be claimable");
        assert_eq!(stale.task_id, c.task_id);
        control_batch(&conn, "c", BatchAction::Cancel, None).unwrap();
        control_batch(&conn, "d", BatchAction::Cancel, None).unwrap();
        assert!(
            !execution_wanted(&conn, &stale.task_id).unwrap(),
            "with every sharer cancelled nothing wants the unit"
        );
        let published = std::cell::Cell::new(false);
        let err = commit_success_with(
            &conn,
            &stale.task_id,
            stale.lease_epoch,
            "ocr",
            "text",
            "{}",
            |_| {
                published.set(true);
                Ok(())
            },
        )
        .unwrap_err();
        assert!(
            err.starts_with("demand_lost"),
            "a commit with no survivor demand must fail demand_lost, got: {err}"
        );
        assert!(!published.get());
        cancel_running_task(&conn, &stale.task_id, stale.lease_epoch).unwrap();
        assert_eq!(
            conn.query_row(
                "SELECT state FROM processing_tasks WHERE id=?1",
                [&stale.task_id],
                |row| row.get::<_, String>(0)
            )
            .unwrap()
            .as_str(),
            "cancelled"
        );
    }

    #[test]
    fn checkpoint_attempt_rolls_back_when_last_batch_withdraws_demand() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id='b1'",
            [],
        )
        .unwrap();
        let admitted = admit_or_attach(&conn, "b1", "ocr", "a1", 0, "", "ocr:light", None).unwrap();
        let claimed = claim_next(&conn, "worker", &["ocr"], 1_000)
            .unwrap()
            .expect("unit must be claimable");
        assert_eq!(claimed.task_id, admitted.task_id);

        save_checkpoint(
            &conn,
            &claimed.task_id,
            claimed.lease_epoch,
            &NewCheckpoint {
                unit_key: "page:1".to_string(),
                input_fingerprint: claimed.input_fingerprint.clone(),
                contract_hash: claimed.contract_hash.clone(),
                payload: r#"{"page":1}"#.to_string(),
                payload_checksum: "confirmed-checksum".to_string(),
            },
            1_100,
        )
        .expect("first checkpoint commits while demand is active");

        control_batch(&conn, "b1", BatchAction::Cancel, None).expect("withdraw last demand");
        assert!(!execution_wanted(&conn, &claimed.task_id).unwrap());
        let error = save_checkpoint(
            &conn,
            &claimed.task_id,
            claimed.lease_epoch,
            &NewCheckpoint {
                unit_key: "page:2".to_string(),
                input_fingerprint: claimed.input_fingerprint.clone(),
                contract_hash: claimed.contract_hash.clone(),
                payload: r#"{"page":2}"#.to_string(),
                payload_checksum: "rejected-checksum".to_string(),
            },
            1_200,
        )
        .expect_err("a checkpoint without live demand must fail closed");
        assert_eq!(
            error,
            format!(
                "demand_lost: {} is no longer wanted by any batch",
                claimed.task_id
            )
        );

        let durable: (i64, i64, Option<i64>) = conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM processing_checkpoints WHERE task_id=?1),
                        progress_done, heartbeat_at
                   FROM processing_tasks WHERE id=?1",
                [&claimed.task_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("durable checkpoint state");
        assert_eq!(durable, (1, 1, Some(1_100)));
        let payload: String = conn
            .query_row(
                "SELECT payload FROM processing_checkpoints WHERE task_id=?1 AND unit_key='page:1'",
                [&claimed.task_id],
                |row| row.get(0),
            )
            .expect("previous checkpoint survives demand withdrawal");
        assert_eq!(payload, r#"{"page":1}"#);
    }

    // A unit the claim closes without a motor is reported as such, not as an
    // empty queue: the item view waits on it to leave "en cola".
    #[test]
    fn a_fresh_embedding_is_reported_as_skipped_at_claim() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b-fresh", "req-fresh", r#"["embeddings"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id='b-fresh'",
            [],
        )
        .unwrap();
        let fresh = admit_or_attach(
            &conn,
            "b-fresh",
            "embedding",
            "a2",
            0,
            "fp-a2",
            &super::super::eligibility::current_embedding_contract_hash(),
            None,
        )
        .unwrap();
        match claim_next_step(&conn, "s", &["embedding"], 2).unwrap() {
            ClaimStep::Skipped(skip) => {
                assert_eq!(skip.task_id, fresh.task_id);
                assert_eq!(skip.kind, "embedding");
                assert_eq!(skip.asset_id, "a2");
                assert_eq!(skip.outcome, "already_satisfied");
            }
            other => panic!("expected a skip, got {other:?}"),
        }
        // Nothing left: the queue is idle, not skipping again.
        assert!(matches!(
            claim_next_step(&conn, "s", &["embedding"], 3).unwrap(),
            ClaimStep::Idle
        ));
    }

    // Documentary lock-in: claim-time transitions fire identically on corpus
    // fixtures — OCR `already_satisfied` on a newly arrived extraction,
    // embedding `already_satisfied` on a Fresh input, and
    // `configuration_changed` on a stale contract.
    #[test]
    fn e2a3_lockin_claim_time_transitions_fire_identically() {
        let (_dir, conn) = batch_db();
        // OCR: a newly arrived extraction satisfies the queued unit.
        insert_batch(&conn, "b-ocr", "req-ocr", r#"["ocr"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id='b-ocr'",
            [],
        )
        .unwrap();
        let ocr = admit_or_attach(&conn, "b-ocr", "ocr", "a1", 0, "", "ocr:light", None).unwrap();
        conn.execute(
            "INSERT INTO extractions (id, asset_id, text_content, method, created_at)
             VALUES ('new-ocr', 'a1', 'edited text', 'ocr', 1)",
            [],
        )
        .unwrap();
        assert!(claim_next(&conn, "s", &["ocr"], 1).unwrap().is_none());
        assert_eq!(
            conn.query_row(
                "SELECT state || '|' || outcome FROM processing_tasks WHERE id=?1",
                [&ocr.task_id],
                |row| row.get::<_, String>(0)
            )
            .unwrap()
            .as_str(),
            "skipped|already_satisfied"
        );
        // Embedding Fresh: another path satisfied the input while queued.
        insert_batch(&conn, "b-fresh", "req-fresh", r#"["embeddings"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id='b-fresh'",
            [],
        )
        .unwrap();
        let fresh = admit_or_attach(
            &conn,
            "b-fresh",
            "embedding",
            "a2",
            0,
            "fp-a2",
            &super::super::eligibility::current_embedding_contract_hash(),
            None,
        )
        .unwrap();
        assert!(claim_next(&conn, "s", &["embedding"], 2).unwrap().is_none());
        assert_eq!(
            conn.query_row(
                "SELECT state || '|' || outcome FROM processing_tasks WHERE id=?1",
                [&fresh.task_id],
                |row| row.get::<_, String>(0)
            )
            .unwrap()
            .as_str(),
            "skipped|already_satisfied"
        );
        // Embedding stale contract: parks blocked for resume.
        insert_batch(&conn, "b-stale", "req-stale", r#"["embeddings"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id='b-stale'",
            [],
        )
        .unwrap();
        let stale = admit_or_attach(
            &conn,
            "b-stale",
            "embedding",
            "a4",
            0,
            "fp-a4",
            "old-contract",
            None,
        )
        .unwrap();
        assert!(claim_next(&conn, "s", &["embedding"], 3).unwrap().is_none());
        assert_eq!(
            conn.query_row(
                "SELECT state || '|' || outcome FROM processing_tasks WHERE id=?1",
                [&stale.task_id],
                |row| row.get::<_, String>(0)
            )
            .unwrap()
            .as_str(),
            "blocked|configuration_changed"
        );
    }

    // Documentary lock-in: the corpus commit gates are unchanged — a source
    // move under the computation fails `source_changed` and publishes nothing.
    #[test]
    fn e2a3_lockin_commit_source_changed_still_guards_corpus() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b", "req", r#"["ocr"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id='b'",
            [],
        )
        .unwrap();
        admit_or_attach(&conn, "b", "ocr", "a1", 0, "", "ocr:light", None).unwrap();
        let claimed = claim_next(&conn, "worker", &["ocr"], 1_000)
            .unwrap()
            .expect("corpus unit must be claimable");
        conn.execute("UPDATE assets SET size = 999 WHERE id = 'a1'", [])
            .unwrap();
        let published = std::cell::Cell::new(false);
        let err = commit_success_with(
            &conn,
            &claimed.task_id,
            claimed.lease_epoch,
            "ocr",
            "text",
            "{}",
            |_| {
                published.set(true);
                Ok(())
            },
        )
        .unwrap_err();
        assert!(
            err.starts_with("source_changed"),
            "a moved source must fail source_changed, got: {err}"
        );
        assert!(!published.get());
    }

    #[test]
    fn e2b1_red_admits_only_existing_bibliography_libraries_and_pins_the_row() {
        let (_dir, conn) = migrated_db();
        conn.execute_batch(
            "CREATE TABLE zotero_libraries (
               id TEXT PRIMARY KEY,
               last_modified_version INTEGER,
               revision INTEGER NOT NULL DEFAULT 0
             )",
        )
        .expect("synthetic bibliography library table");
        conn.execute(
            "INSERT INTO zotero_libraries (id, last_modified_version, revision)
             VALUES ('library-row-1', 7, 2)",
            [],
        )
        .expect("synthetic library");

        let batch = ensure_system_batch(&conn, "bibliography").expect("bibliography batch");
        assert_eq!(
            ensure_system_batch(&conn, "bibliography").expect("reopen bibliography batch"),
            batch
        );
        let origin: String = conn
            .query_row(
                "SELECT origin FROM processing_batches WHERE id = ?1",
                [&batch],
                |row| row.get(0),
            )
            .expect("bibliography origin");
        assert_eq!(origin, "bibliography");

        let subject = TaskSubject {
            domain: "bibliography".to_string(),
            subject_kind: "library".to_string(),
            subject_id: "library-row-1".to_string(),
        };
        let admitted = admit_subject_or_attach(
            &conn,
            &batch,
            "bibliography_sync",
            &subject,
            999,
            "caller-fingerprint",
            "caller-contract",
            None,
        )
        .expect("existing library admission")
        .expect("library admission is never skipped");
        assert!(admitted.created);

        let row: (
            String,
            String,
            String,
            String,
            String,
            String,
            i64,
            String,
            String,
            String,
        ) = conn
            .query_row(
                "SELECT kind, asset_id_snapshot, domain, subject_kind, subject_id,
                            state, input_revision, input_fingerprint, contract_hash, outcome
                       FROM processing_tasks WHERE id = ?1",
                [&admitted.task_id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                        row.get(9)?,
                    ))
                },
            )
            .expect("admitted bibliography row");
        assert_eq!(
            row,
            (
                "bibliography_sync".to_string(),
                "library-row-1".to_string(),
                "bibliography".to_string(),
                "library".to_string(),
                "library-row-1".to_string(),
                "pending".to_string(),
                7,
                "library|library-row-1|7".to_string(),
                "bibliography_sync/v1".to_string(),
                "".to_string(),
            )
        );

        let attached = admit_subject_or_attach(
            &conn,
            &batch,
            "bibliography_sync",
            &subject,
            0,
            "different",
            "different",
            None,
        )
        .expect("attach existing bibliography task")
        .expect("library admission is never skipped");
        assert!(!attached.created);
        assert_eq!(attached.task_id, admitted.task_id);

        let missing = TaskSubject {
            domain: "bibliography".to_string(),
            subject_kind: "library".to_string(),
            subject_id: "missing-library".to_string(),
        };
        let error = admit_subject_or_attach(
            &conn,
            &batch,
            "bibliography_sync",
            &missing,
            0,
            "",
            "",
            None,
        )
        .expect_err("missing library must not be admitted");
        assert!(
            error.contains("unknown_library"),
            "honest missing-library error: {error}"
        );
    }

    // ── E2b-2 RED: bibliography claim eligibility (claim/validate routing) ──
    // Admitted E2b-1 rows become claimable through their own kind only; the
    // corpus arm (ocr/embedding claim/validate) must not move. These must
    // FAIL before the E2b-2 claim dispatch lands and PASS after.

    fn synthetic_zotero_libraries(conn: &Connection) {
        conn.execute_batch(
            "CREATE TABLE zotero_libraries (
               id TEXT PRIMARY KEY,
               connection_id TEXT NOT NULL,
               library_type TEXT NOT NULL CHECK(library_type IN ('user', 'group')),
               library_id TEXT NOT NULL,
               name TEXT NOT NULL,
               last_modified_version INTEGER,
               revision INTEGER NOT NULL DEFAULT 0,
               created_at INTEGER NOT NULL,
               updated_at INTEGER NOT NULL
             )",
        )
        .expect("synthetic bibliography library table");
        conn.execute(
            "INSERT INTO zotero_libraries (id, connection_id, library_type, library_id, name,
                                            last_modified_version, revision, created_at, updated_at)
             VALUES ('lib-row-1', 'conn-1', 'user', '0', 'Personal', 7, 1, 1, 1)",
            [],
        )
        .expect("synthetic library");
    }

    fn admit_bibliography_task(conn: &Connection) -> String {
        let batch = ensure_system_batch(conn, "bibliography").expect("bibliography batch");
        let subject = TaskSubject {
            domain: "bibliography".to_string(),
            subject_kind: "library".to_string(),
            subject_id: "lib-row-1".to_string(),
        };
        admit_subject_or_attach(conn, &batch, "bibliography_sync", &subject, 0, "", "", None)
            .expect("admit bibliography sync task")
            .expect("library admission is never skipped")
            .task_id
    }

    #[test]
    fn e2b2_bibliography_sync_is_claimable_only_through_its_kind() {
        let (_dir, conn) = migrated_db();
        synthetic_zotero_libraries(&conn);
        let task_id = admit_bibliography_task(&conn);

        // A corpus-only supervisor (today's production registry) never
        // claims bibliography work, and never mutates it.
        let corpus_only =
            claim_next(&conn, "s-corpus", &["ocr", "embedding"], 100).expect("corpus claim scan");
        assert!(
            corpus_only.is_none(),
            "an ocr/embedding registry must not claim bibliography_sync"
        );
        let untouched: (String, i64) = conn
            .query_row(
                "SELECT state, attempt_count FROM processing_tasks WHERE id = ?1",
                [&task_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("bibliography row");
        assert_eq!(untouched, ("pending".to_string(), 0));

        // A registry that owns bibliography_sync claims it with the honest
        // subject identity and the admission pin still attached.
        let claimed = claim_next(&conn, "s-biblio", &["bibliography_sync"], 100)
            .expect("bibliography claim scan")
            .expect("claimable bibliography task");
        assert_eq!(claimed.task_id, task_id);
        assert_eq!(claimed.kind, "bibliography_sync");
        assert_eq!(claimed.domain, "bibliography");
        assert_eq!(claimed.subject_kind, "library");
        assert_eq!(claimed.subject_id, "lib-row-1");
        assert_eq!(claimed.asset_id, "lib-row-1");
        assert_eq!(claimed.input_revision, 7);
        assert_eq!(claimed.input_fingerprint, "library|lib-row-1|7");
        assert_eq!(claimed.contract_hash, BIBLIOGRAPHY_SYNC_CONTRACT);

        // And a bibliography-only registry never claims corpus rows: mint
        // one the corpus arm would take (E2a fixtures) and prove the kinds
        // partition the queue.
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, size, created_at) VALUES ('a1', 'i0', 'a1.png', 'image', 10, 1)",
            [],
        )
        .unwrap();
        insert_batch(&conn, "b-corpus", "req-corpus", r#"["ocr"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id='b-corpus'",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state, created_at, updated_at)
             VALUES ('t-corpus', 'ocr', 'a1', 'corpus', 'asset', 'a1', 'pending', 1, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, domain, subject_kind, subject_id, request_state)
             VALUES ('b-corpus', 't-corpus', 'ocr', 'a1', 'corpus', 'asset', 'a1', 'active')",
            [],
        )
        .unwrap();
        let biblio_only = claim_next(&conn, "s-biblio2", &["bibliography_sync"], 200)
            .expect("bibliography-only claim scan");
        assert!(
            biblio_only.is_none(),
            "a bibliography_sync registry must not claim corpus rows"
        );
        let corpus_state: String = conn
            .query_row(
                "SELECT state FROM processing_tasks WHERE id = 't-corpus'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(corpus_state, "pending");
        // The corpus row stays claimable by its own kind right after.
        let corpus = claim_next(&conn, "s-corpus2", &["ocr"], 300)
            .expect("corpus claim after bibliography")
            .expect("corpus task claimable");
        assert_eq!(corpus.task_id, "t-corpus");
    }

    #[test]
    fn e2b2_missing_library_row_skips_at_claim_without_a_motor() {
        let (_dir, conn) = migrated_db();
        synthetic_zotero_libraries(&conn);
        let task_id = admit_bibliography_task(&conn);
        // The library row disappears between admission and claim: the
        // subject is gone from the catalog, which is a terminal skip
        // (mirroring corpus `source_deleted`), never a motor call.
        conn.execute("DELETE FROM zotero_libraries WHERE id = 'lib-row-1'", [])
            .unwrap();
        let claimed = claim_next(&conn, "s", &["bibliography_sync"], 100).expect("claim scan");
        assert!(claimed.is_none(), "no motor may run for a lost library");
        let settled: (String, String) = conn
            .query_row(
                "SELECT state, outcome FROM processing_tasks WHERE id = ?1",
                [&task_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("settled bibliography row");
        assert_eq!(
            settled,
            ("skipped".to_string(), "library_missing".to_string())
        );
        let attempts: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_attempts WHERE task_id = ?1",
                [&task_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(attempts, 0, "a skipped task opens no attempt");
    }
    // ---- checkpoint retention: a terminal task keeps no checkpoints ----

    fn checkpoint_count(conn: &Connection, task_id: &str) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM processing_checkpoints WHERE task_id = ?1",
            [task_id],
            |row| row.get(0),
        )
        .expect("count checkpoints")
    }

    /// Admits and claims one OCR unit and leaves one confirmed checkpoint on it.
    fn running_with_checkpoint(conn: &Connection, batch: &str, asset: &str) -> ClaimedTask {
        insert_batch(conn, batch, &format!("req-{batch}"), r#"["ocr"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id=?1",
            [batch],
        )
        .unwrap();
        admit_or_attach(conn, batch, "ocr", asset, 0, "", "ocr:light", None).unwrap();
        let claimed = claim_next(conn, "worker", &["ocr"], now_ms())
            .unwrap()
            .expect("unit must be claimable");
        save_checkpoint(
            conn,
            &claimed.task_id,
            claimed.lease_epoch,
            &NewCheckpoint {
                unit_key: "page:1".to_string(),
                input_fingerprint: claimed.input_fingerprint.clone(),
                contract_hash: claimed.contract_hash.clone(),
                payload: r#"{"page":1}"#.to_string(),
                payload_checksum: "sum".to_string(),
            },
            now_ms(),
        )
        .expect("checkpoint");
        assert_eq!(checkpoint_count(conn, &claimed.task_id), 1);
        claimed
    }

    #[test]
    fn success_deletes_the_checkpoints_in_the_commit() {
        let (_dir, conn) = batch_db();
        let task = running_with_checkpoint(&conn, "b1", "a1");
        commit_success_with(
            &conn,
            &task.task_id,
            task.lease_epoch,
            "ocr",
            "text",
            "{}",
            |conn| {
                assert_eq!(
                    checkpoint_count(conn, &task.task_id),
                    1,
                    "publish still reads them"
                );
                Ok(())
            },
        )
        .expect("commit");
        assert_eq!(checkpoint_count(&conn, &task.task_id), 0);
    }

    #[test]
    fn a_failed_publish_keeps_the_checkpoints_for_the_retry() {
        let (_dir, conn) = batch_db();
        let task = running_with_checkpoint(&conn, "b1", "a1");
        commit_success_with(
            &conn,
            &task.task_id,
            task.lease_epoch,
            "ocr",
            "text",
            "{}",
            |_| Err("publish_failed".to_string()),
        )
        .expect_err("publish fails");
        assert_eq!(checkpoint_count(&conn, &task.task_id), 1);
    }

    #[test]
    fn terminal_failure_deletes_but_retry_wait_keeps_the_checkpoints() {
        let (_dir, conn) = batch_db();
        let task = running_with_checkpoint(&conn, "b1", "a1");
        let outcome = fail_attempt(
            &conn,
            &task.task_id,
            task.lease_epoch,
            task.attempt_number,
            "provider_failure",
            "offline",
            true,
            None,
            now_ms(),
        )
        .unwrap();
        assert!(matches!(outcome, FailOutcome::RetryWait { .. }));
        assert_eq!(
            checkpoint_count(&conn, &task.task_id),
            1,
            "a retry resumes from them"
        );

        let other = running_with_checkpoint(&conn, "b2", "a5p1");
        let outcome = fail_attempt(
            &conn,
            &other.task_id,
            other.lease_epoch,
            other.attempt_number,
            "corrupt_pdf",
            "locked",
            false,
            None,
            now_ms(),
        )
        .unwrap();
        assert!(matches!(outcome, FailOutcome::Failed));
        assert_eq!(checkpoint_count(&conn, &other.task_id), 0);
    }

    // B1 (JD7-B): the paid pages of an extraction survive its terminal
    // failure, so the owner's `processing_retry` reuses them instead of
    // paying the provider again. Only `bibliography_extract` keeps them.
    #[test]
    fn terminal_failure_keeps_the_checkpoints_of_a_bibliography_extract() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b-bib", "req-bib", r#"["bibliography_extract"]"#);
        conn.execute(
            "UPDATE processing_batches SET state='running', desired_state='run', planning_done=1 WHERE id='b-bib'",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, domain, subject_kind, subject_id,
               input_revision, input_fingerprint, contract_hash, state, owner_session, lease_epoch, created_at, updated_at)
             VALUES ('t-bib-extract', 'bibliography_extract', 'att-1', 'bibliography', 'attachment', 'att-1',
               0, 'attachment|att-1|mtime:1|version:1', 'bibliography-extract-v1', 'running', 's1', 7, 1, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, domain, subject_kind, subject_id, request_state)
             VALUES ('b-bib', 't-bib-extract', 'bibliography_extract', 'att-1', 'bibliography', 'attachment', 'att-1', 'active')",
            [],
        )
        .unwrap();
        save_checkpoint(
            &conn,
            "t-bib-extract",
            7,
            &NewCheckpoint {
                unit_key: "ocr-page:1".to_string(),
                input_fingerprint: "attachment|att-1|mtime:1|version:1".to_string(),
                contract_hash: "bibliography-extract-v1".to_string(),
                payload: r#""paid page text""#.to_string(),
                payload_checksum: "sum".to_string(),
            },
            now_ms(),
        )
        .expect("checkpoint");
        let outcome = fail_attempt(
            &conn,
            "t-bib-extract",
            7,
            1,
            "provider_transient",
            "timeout",
            false,
            None,
            now_ms(),
        )
        .unwrap();
        assert!(matches!(outcome, FailOutcome::Failed));
        assert_eq!(
            checkpoint_count(&conn, "t-bib-extract"),
            1,
            "the paid pages of an extraction survive for the owner's retry"
        );
    }

    #[test]
    fn interrupt_and_requeue_keep_the_checkpoints() {
        let (_dir, conn) = batch_db();
        let task = running_with_checkpoint(&conn, "b1", "a1");
        interrupt_task(&conn, &task.task_id, task.lease_epoch).unwrap();
        assert_eq!(checkpoint_count(&conn, &task.task_id), 1);
        let other = running_with_checkpoint(&conn, "b2", "a5p1");
        requeue_task(&conn, &other.task_id, other.lease_epoch).unwrap();
        assert_eq!(checkpoint_count(&conn, &other.task_id), 1);
    }

    #[test]
    fn cancelling_a_running_task_deletes_its_checkpoints() {
        let (_dir, conn) = batch_db();
        let task = running_with_checkpoint(&conn, "b1", "a1");
        cancel_running_task(&conn, &task.task_id, task.lease_epoch).unwrap();
        assert_eq!(checkpoint_count(&conn, &task.task_id), 0);
    }

    #[test]
    fn cancelling_orphaned_tasks_deletes_their_checkpoints() {
        let (_dir, conn) = batch_db();
        let task = running_with_checkpoint(&conn, "b1", "a1");
        interrupt_task(&conn, &task.task_id, task.lease_epoch).unwrap();
        conn.execute(
            "UPDATE processing_batch_tasks SET request_state = 'cancelled' WHERE task_id = ?1",
            [&task.task_id],
        )
        .unwrap();
        assert_eq!(cancel_orphaned_tasks(&conn).unwrap(), 1);
        assert_eq!(checkpoint_count(&conn, &task.task_id), 0);
    }

    #[test]
    fn skipping_a_task_deletes_its_checkpoints() {
        let (_dir, conn) = batch_db();
        let task = running_with_checkpoint(&conn, "b1", "a1");
        mark_skipped(&conn, &task.task_id, "source_deleted").unwrap();
        assert_eq!(checkpoint_count(&conn, &task.task_id), 0);
    }

    fn seed_checkpoint(conn: &Connection, task_id: &str, payload_len: usize) {
        conn.execute(
            "INSERT INTO processing_checkpoints
               (task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at)
             VALUES (?1, 'u', 'f', 'c', ?2, 'x', 1)",
            rusqlite::params![task_id, "x".repeat(payload_len)],
        )
        .unwrap();
    }

    #[test]
    fn startup_purge_deletes_terminal_and_orphan_checkpoints_in_batches() {
        let (_dir, conn) = batch_db();
        for (index, state) in [
            "succeeded",
            "succeeded",
            "failed",
            "cancelled",
            "skipped",
            "pending",
            "running",
            "retry_wait",
            "interrupted",
            "blocked",
        ]
        .iter()
        .enumerate()
        {
            let id = format!("seed-{index}");
            conn.execute(
                "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, subject_id, state, created_at, updated_at)
                 VALUES (?1, 'ocr', ?1, ?1, ?2, 1, 1)",
                rusqlite::params![id, state],
            )
            .unwrap();
            seed_checkpoint(&conn, &id, 1_000);
        }
        // A checkpoint whose task row is gone (written with FKs off, as an
        // older build or a restore could leave it).
        conn.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
        seed_checkpoint(&conn, "ghost", 1_000);
        conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();

        let purge = purge_terminal_checkpoints(&conn, 2, std::time::Duration::ZERO).unwrap();
        assert_eq!(purge.rows, 6, "5 terminal + 1 orphan");
        assert_eq!(purge.bytes, 6_000);
        assert!(purge.batches >= 3, "bounded batches of 2 tasks");
        let left: Vec<String> = conn
            .prepare("SELECT task_id FROM processing_checkpoints ORDER BY task_id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(left, vec!["seed-5", "seed-6", "seed-7", "seed-8", "seed-9"]);
        let again = purge_terminal_checkpoints(&conn, 2, std::time::Duration::ZERO).unwrap();
        assert_eq!(again, CheckpointPurge::default());
    }

    /// JD8-B-002 round 2: the startup sweep must not undo the paid-page
    /// retention. The checkpoints of a `bibliography_extract` in `failed` or
    /// `cancelled` are paid provider pages waiting for the owner's re-confirm
    /// ([`adopt_reprocess_checkpoints`]) or `processing_retry`, so a restart
    /// keeps them; a succeeded extraction, a failed corpus task and orphan
    /// rows are still purged exactly as before.
    #[test]
    fn startup_purge_keeps_the_paid_pages_of_failed_and_cancelled_extractions() {
        let (_dir, conn) = batch_db();
        for (id, kind, state) in [
            ("paid-failed", "bibliography_extract", "failed"),
            ("paid-cancelled", "bibliography_extract", "cancelled"),
            ("done-extract", "bibliography_extract", "succeeded"),
            ("failed-ocr", "ocr", "failed"),
        ] {
            conn.execute(
                "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, subject_id, state, created_at, updated_at)
                 VALUES (?1, ?2, ?1, ?1, ?3, 1, 1)",
                rusqlite::params![id, kind, state],
            )
            .unwrap();
            seed_checkpoint(&conn, id, 1_000);
        }

        let purge = purge_terminal_checkpoints(&conn, 8, std::time::Duration::ZERO).unwrap();
        assert_eq!(purge.rows, 2, "succeeded extraction + failed ocr");
        assert_eq!(purge.bytes, 2_000);
        let left: Vec<String> = conn
            .prepare("SELECT task_id FROM processing_checkpoints ORDER BY task_id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(left, vec!["paid-cancelled", "paid-failed"]);
        let again = purge_terminal_checkpoints(&conn, 8, std::time::Duration::ZERO).unwrap();
        assert_eq!(
            again,
            CheckpointPurge::default(),
            "a second start leaves the paid pages alone"
        );
    }

    #[test]
    fn free_pages_return_to_the_os_only_with_incremental_auto_vacuum() {
        let dir = tempfile::tempdir().expect("tempdir");
        let build = |name: &str, mode: i64| {
            let path = dir.path().join(name);
            let conn = Connection::open(&path).expect("open");
            conn.execute_batch(&format!(
                "PRAGMA auto_vacuum = {mode};
                 CREATE TABLE blobs (id INTEGER PRIMARY KEY, payload BLOB);"
            ))
            .unwrap();
            for _ in 0..64 {
                conn.execute("INSERT INTO blobs (payload) VALUES (zeroblob(65536))", [])
                    .unwrap();
            }
            conn.execute("DELETE FROM blobs", []).unwrap();
            conn
        };
        let pages = |conn: &Connection| -> i64 {
            conn.query_row("PRAGMA page_count", [], |row| row.get(0))
                .unwrap()
        };

        let incremental = build("inc.sqlite", 2);
        let before = pages(&incremental);
        let released = reclaim_free_pages(&incremental, 10_000, std::time::Duration::ZERO)
            .unwrap()
            .expect("incremental archives are reclaimed");
        assert!(released > 0);
        assert!(pages(&incremental) < before / 2, "the file shrinks");

        let none = build("none.sqlite", 0);
        let before = pages(&none);
        assert_eq!(
            reclaim_free_pages(&none, 10_000, std::time::Duration::ZERO).unwrap(),
            None,
            "no blocking VACUUM and no pretend reclaim"
        );
        assert_eq!(pages(&none), before);
    }

    /// Plans a one-asset batch (ocr -> embedding on `a1`) and returns the two
    /// task ids, the embedding still blocked behind its OCR dependency.
    fn plan_ocr_then_embedding(conn: &Connection) -> (String, String) {
        insert_batch(conn, "b1", "req-1", r#"["ocr", "embeddings"]"#);
        prepare_membership(conn, "b1", &["c1".to_string()]).expect("prepare");
        control_batch(conn, "b1", BatchAction::Resume, None).expect("start");
        advance_planning(conn, "b1", 10, 200).expect("plan");
        let ocr = live_task(conn, "corpus", "asset", "a1", "ocr")
            .unwrap()
            .unwrap();
        let embedding = live_task(conn, "corpus", "asset", "a1", "embedding")
            .unwrap()
            .unwrap();
        (ocr, embedding)
    }

    fn task_state(conn: &Connection, id: &str) -> String {
        conn.query_row(
            "SELECT state FROM processing_tasks WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .expect("task state")
    }

    #[test]
    fn a_skipped_dependency_does_not_strand_its_pending_dependent() {
        // Field shape: the OCR unit ended `skipped/already_satisfied` (the
        // trigger of 0038 only settles succeeded/failed/cancelled), and the
        // embedding behind it ended up `pending` with its dependency link.
        // The claim used to demand `succeeded`, so it waited forever.
        let (_dir, conn) = batch_db();
        let (ocr, embedding) = plan_ocr_then_embedding(&conn);
        conn.execute(
            "INSERT INTO extractions(id, asset_id, text_content, method, created_at)
             VALUES ('ex-a1', 'a1', 'texto suficiente para producir al menos un fragmento', 'ocr', 1)",
            [],
        )
        .expect("source text");
        conn.execute(
            "UPDATE processing_tasks SET state = 'skipped', outcome = 'already_satisfied' WHERE id = ?1",
            [&ocr],
        )
        .expect("skip ocr");
        conn.execute(
            "UPDATE processing_tasks SET state = 'pending' WHERE id = ?1",
            [&embedding],
        )
        .expect("embedding pending");
        conn.execute(
            "UPDATE processing_tasks SET state = 'succeeded' WHERE kind = 'embedding' AND id != ?1",
            [&embedding],
        )
        .expect("settle the other embeddings so only the dependent is runnable");
        let claimed = claim_next(&conn, "s", &["embedding"], 1_000)
            .expect("claim")
            .expect("the dependent must be claimable once its dependency is skipped");
        assert_eq!(claimed.task_id, embedding);
    }

    #[test]
    fn skipping_a_unit_releases_the_units_blocked_behind_it() {
        let (_dir, conn) = batch_db();
        let (ocr, embedding) = plan_ocr_then_embedding(&conn);
        assert_eq!(task_state(&conn, &embedding), "blocked");
        mark_skipped(&conn, &ocr, "already_satisfied").expect("skip");
        assert_eq!(task_state(&conn, &embedding), "pending");
    }

    #[test]
    fn the_recovery_scan_releases_dependents_of_a_skipped_dependency() {
        let (_dir, conn) = batch_db();
        let (ocr, embedding) = plan_ocr_then_embedding(&conn);
        conn.execute(
            "UPDATE processing_tasks SET state = 'skipped', outcome = 'already_satisfied' WHERE id = ?1",
            [&ocr],
        )
        .expect("skip ocr without the helper");
        assert_eq!(task_state(&conn, &embedding), "blocked");
        assert_eq!(settle_blocked_dependents(&conn).expect("settle"), 1);
        assert_eq!(task_state(&conn, &embedding), "pending");
    }

    fn insert_blocked_embedding(conn: &Connection, id: &str, code: &str) {
        conn.execute(
            "INSERT INTO processing_tasks
               (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state, outcome,
                last_error_code, last_error_message, created_at, updated_at)
             VALUES (?1, 'embedding', ?1, 'corpus', 'asset', ?1, 'blocked', ?2, ?2, 'no engine', 1, 1)",
            rusqlite::params![id, code],
        )
        .expect("blocked task");
    }

    fn insert_blocked_unit(conn: &Connection, id: &str, kind: &str, code: &str, message: &str) {
        conn.execute(
            "INSERT INTO processing_tasks
               (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state, outcome,
                last_error_code, last_error_message, created_at, updated_at)
             VALUES (?1, ?2, ?1, 'corpus', 'asset', ?1, 'blocked', ?3, ?3, ?4, 1, 1)",
            rusqlite::params![id, kind, code, message],
        )
        .expect("blocked unit");
    }

    #[test]
    fn configuration_blocked_ocr_work_resumes_once_the_selected_engine_has_its_key() {
        let (_dir, conn) = batch_db();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL)",
        )
        .expect("settings table");
        // The OCR family: the stable subcode on any unit, plus the legacy
        // plain-code rows of OCR work signed with the executor's stable
        // `configuration:` message prefix.
        insert_blocked_unit(
            &conn,
            "t-ocr",
            "ocr",
            "configuration_required_ocr",
            "configuration: no key",
        );
        insert_blocked_unit(
            &conn,
            "t-extract",
            "bibliography_extract",
            "configuration_required_ocr",
            "configuration: no key",
        );
        insert_blocked_unit(
            &conn,
            "t-legacy",
            "bibliography_extract",
            "configuration_required",
            "configuration: GLM-OCR no está configurado.",
        );
        // Not OCR configuration blocks: an unsigned legacy row, a
        // contract-change block and an embedding block keep their own
        // resume paths.
        insert_blocked_unit(
            &conn,
            "t-legacy-plain",
            "ocr",
            "configuration_required",
            "the bibliography extraction contract changed",
        );
        insert_blocked_unit(
            &conn,
            "t-contract",
            "bibliography_extract",
            "configuration_required_extract_contract",
            "contract changed",
        );
        insert_blocked_unit(
            &conn,
            "t-embed",
            "bibliography_profile",
            "configuration_required_embedding",
            "no engine",
        );
        // GLM-OCR selected with no key yet: nothing may move into the wall.
        conn.execute_batch(
            "INSERT OR REPLACE INTO app_settings(key, value) VALUES ('ocrh_mode', 'glm_ocr')",
        )
        .expect("mode");
        assert_eq!(resume_ocr_configuration_blocked(&conn).unwrap(), 0);
        conn.execute_batch(
            "INSERT OR REPLACE INTO app_settings(key, value) VALUES ('glm_ocr_api_key', 'sk-test')",
        )
        .expect("key");
        assert_eq!(resume_ocr_configuration_blocked(&conn).unwrap(), 3);
        assert_eq!(task_state(&conn, "t-ocr"), "pending");
        assert_eq!(task_state(&conn, "t-extract"), "pending");
        assert_eq!(task_state(&conn, "t-legacy"), "pending");
        assert_eq!(task_state(&conn, "t-legacy-plain"), "blocked");
        assert_eq!(task_state(&conn, "t-contract"), "blocked");
        assert_eq!(task_state(&conn, "t-embed"), "blocked");
        assert_eq!(resume_ocr_configuration_blocked(&conn).unwrap(), 0);
    }

    #[test]
    fn the_ocrl_package_and_the_cloud_key_each_resume_only_their_own_ocr() {
        let (_dir, conn) = batch_db();
        assert!(!has_ocrl_package_blocked(&conn).unwrap());
        assert_eq!(resume_ocrl_package_blocked(&conn).unwrap(), 0);
        for (id, kind, code, contract) in [
            ("t-key", "ocr", "configuration_required_ocr", "ocr:light"),
            (
                "t-tiny",
                "ocr",
                "configuration_required_ocrl",
                "ocr:v6_tiny",
            ),
            (
                "t-embed",
                "embedding",
                "configuration_required_embedding",
                "",
            ),
        ] {
            insert_blocked_unit(&conn, id, kind, code, "configuration: missing");
            conn.execute(
                "UPDATE processing_tasks SET contract_hash = ?2 WHERE id = ?1",
                [id, contract],
            )
            .unwrap();
        }
        let states = || ["t-key", "t-tiny", "t-embed"].map(|id| task_state(&conn, id));

        // The key (local mode needs none) leaves the package's task waiting.
        assert_eq!(resume_ocr_configuration_blocked(&conn).unwrap(), 1);
        assert_eq!(states(), ["pending", "blocked", "blocked"]);

        conn.execute(
            "UPDATE processing_tasks SET state = 'blocked', last_error_code = 'configuration_required_ocr'
             WHERE id = 't-key'",
            [],
        )
        .unwrap();
        assert!(has_ocrl_package_blocked(&conn).unwrap());
        assert_eq!(resume_ocrl_package_blocked(&conn).unwrap(), 1);
        assert_eq!(states(), ["blocked", "pending", "blocked"]);
        assert!(!has_ocrl_package_blocked(&conn).unwrap());

        // A task an earlier build parked under the plain OCR code.
        conn.execute(
            "UPDATE processing_tasks SET state = 'blocked', last_error_code = 'configuration_required_ocr'
             WHERE id = 't-tiny'",
            [],
        )
        .unwrap();
        assert_eq!(resume_ocrl_package_blocked(&conn).unwrap(), 1);
        assert_eq!(states(), ["blocked", "pending", "blocked"]);
    }

    /// Library work wakes only when the engine the library reads with now can
    /// run, whatever it was waiting for.
    #[test]
    fn library_ocr_wakes_only_when_the_chosen_engine_can_run() {
        type Resume = fn(&Connection) -> Result<usize, String>;
        let key_saved: Resume = resume_ocr_configuration_blocked;
        let setting_changed: Resume = resume_library_ocr_blocked;
        let installed: Resume = resume_ocrl_package_blocked;
        const KEY: &str = "configuration_required_ocr";
        const PACKAGE: &str = "configuration_required_ocrl";
        // (what the work waits for, engine now, key, what happened, wakes in Lite)
        for (code, engine, key, event, lite) in [
            // Waiting for the package.
            (PACKAGE, "ocrl", "sk-test", key_saved, false),
            (PACKAGE, "ocrl", "sk-test", setting_changed, false),
            (PACKAGE, "ocrl", "", installed, true),
            (PACKAGE, "ocrh", "", setting_changed, false),
            (PACKAGE, "ocrh", "sk-test", setting_changed, true),
            (PACKAGE, "ocrh", "sk-test", key_saved, true),
            (PACKAGE, "ocrh", "", installed, false),
            // Waiting for the key.
            (KEY, "ocrh", "", installed, false),
            (KEY, "ocrh", "sk-test", installed, false),
            (KEY, "ocrh", "", key_saved, false),
            (KEY, "ocrh", "sk-test", key_saved, true),
            (KEY, "ocrl", "", setting_changed, false),
            (KEY, "ocrl", "sk-test", key_saved, false),
            (KEY, "ocrl", "", installed, true),
        ] {
            let (_dir, conn) = batch_db();
            save_setting(&conn, "ocrl_engine", "tiny");
            save_setting(&conn, "library_ocr_engine", engine);
            save_setting(&conn, "glm_ocr_api_key", key);
            insert_blocked_unit(&conn, "t", "bibliography_extract", code, "configuration: x");
            let needs_the_shared_engine = has_ocrl_package_blocked(&conn).unwrap();
            let woken = event(&conn).unwrap() == 1;
            assert_eq!(woken, task_state(&conn, "t") == "pending");
            let case = format!("{code} {engine} key={key:?}");
            if cfg!(feature = "local-ml") {
                // Pro reads the library here, with v5 until the package comes.
                assert!(woken, "{case}");
            } else {
                assert_eq!(woken, lite, "{case}");
                assert_eq!(needs_the_shared_engine, engine == "ocrl", "{case}");
            }
        }
        // With v5, Pro's default, the package is nothing to the library.
        if cfg!(feature = "local-ml") {
            for (event, woken) in [(key_saved, 1), (setting_changed, 1), (installed, 0)] {
                let (_dir, conn) = batch_db();
                insert_blocked_unit(&conn, "t", "bibliography_extract", PACKAGE, "x");
                assert!(!has_ocrl_package_blocked(&conn).unwrap());
                assert_eq!(event(&conn).unwrap(), woken);
            }
        }
    }

    #[test]
    fn a_retry_reopens_an_ocrl_task_waiting_for_its_package() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", r#"["ocr", "ocr_local_light"]"#);
        let block = || {
            conn.execute(
                "UPDATE processing_tasks SET state = 'blocked', last_error_code = 'configuration_required_ocrl'",
                [],
            )
            .unwrap()
        };
        let task = admit_or_attach(&conn, "b1", "ocr", "a1", 0, "", "ocr:v6_tiny", None)
            .unwrap()
            .task_id;
        block();
        assert!(requeue_ocr_configuration_blocked_task(&conn, &task).unwrap());
        assert_eq!(task_state(&conn, &task), "pending");
        block();
        let blocked = || {
            read_batch_snapshot(&conn, "b1")
                .unwrap()
                .configuration_blocked_tasks
        };
        assert_eq!(blocked(), 1);
        assert_eq!(retry_failed(&conn, "b1", None).unwrap(), 1);
        assert_eq!(
            (task_state(&conn, &task).as_str(), blocked()),
            ("pending", 0)
        );
    }

    #[test]
    fn a_snapshot_says_whether_pages_are_left_for_the_shared_engine() {
        let ocrl = r#"["ocr", "ocr_local_light"]"#;
        let (_dir, conn) = batch_db();
        save_setting(&conn, "ocrl_engine", "tiny");
        let needs = |id: &str| {
            read_batch_snapshot(&conn, id)
                .unwrap()
                .needs_shared_ocr_engine
        };
        save_setting(&conn, "ocrh_mode", "glm_ocr");
        insert_batch(&conn, "high", "req-1", r#"["ocr"]"#);
        insert_batch(&conn, "text", "req-2", r#"["embeddings"]"#);
        assert!(!needs("high") && !needs("text"));

        // Before planning it answers from the request, then from the tasks.
        insert_batch(&conn, "ocrl", "req-3", ocrl);
        prepare_membership(&conn, "ocrl", &["c1".to_string()]).unwrap();
        assert!(needs("ocrl"));
        advance_planning(&conn, "ocrl", 10, 200).unwrap();
        assert!(needs("ocrl"));
        conn.execute("UPDATE processing_tasks SET state = 'succeeded'", [])
            .unwrap();
        assert!(!needs("ocrl"));

        // Every page of i2 already has text: nothing to download for.
        conn.execute(
            "INSERT INTO extractions (id, asset_id, text_content, method, created_at)
             VALUES ('e6', 'a6', 'texto', 'ocr', 1)",
            [],
        )
        .unwrap();
        insert_batch(&conn, "done", "req-4", ocrl);
        prepare_membership(&conn, "done", &["c2".to_string()]).unwrap();
        advance_planning(&conn, "done", 10, 200).unwrap();
        assert!(!needs("done"));
    }

    #[test]
    fn a_manual_retry_requeues_only_the_ocr_unit_parked_on_its_configuration() {
        let (_dir, conn) = batch_db();
        insert_blocked_unit(
            &conn,
            "t-ocr",
            "ocr",
            "configuration_required_ocr",
            "configuration: PaddleOCR liviano no está disponible",
        );
        insert_blocked_unit(
            &conn,
            "t-contract",
            "ocr",
            "configuration_required_extract_contract",
            "contract changed",
        );

        assert!(requeue_ocr_configuration_blocked_task(&conn, "t-ocr").unwrap());
        assert_eq!(task_state(&conn, "t-ocr"), "pending");
        let (code, message): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT last_error_code, last_error_message FROM processing_tasks WHERE id = 't-ocr'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((code, message), (None, None));

        // Another block reason, and a unit already pending, stay as they are.
        assert!(!requeue_ocr_configuration_blocked_task(&conn, "t-contract").unwrap());
        assert_eq!(task_state(&conn, "t-contract"), "blocked");
        assert!(!requeue_ocr_configuration_blocked_task(&conn, "t-ocr").unwrap());
    }

    #[test]
    fn bulk_retry_reopens_configuration_blocks_but_not_dependency_waits() {
        let (_dir, conn) = batch_db();
        insert_batch(&conn, "b1", "req-1", "[]");
        let configuration_blocks = [
            (
                "t-correction",
                "ocr_correction",
                "configuration_required",
                None,
            ),
            (
                "t-triples",
                "triples",
                "configuration_required_embedding",
                Some("t-correction"),
            ),
            ("t-ocr", "ocr", "configuration_required_ocr", None),
        ];
        for (id, kind, code, prerequisite) in configuration_blocks {
            insert_blocked_unit(&conn, id, kind, code, "configuration failed");
            link_batch_task(&conn, "b1", id, kind, id, prerequisite).unwrap();
        }
        for (id, code) in [("t-null", None), ("t-empty", Some(""))] {
            insert_blocked_unit(&conn, id, "ner", "", "");
            conn.execute(
                "UPDATE processing_tasks SET last_error_code = ?2 WHERE id = ?1",
                rusqlite::params![id, code],
            )
            .unwrap();
            link_batch_task(&conn, "b1", id, "ner", id, Some("t-correction")).unwrap();
        }
        assert_eq!(
            retry_failed(&conn, "b1", Some("t-null")).unwrap_err(),
            "invalid_transition: t-null is blocked, not failed"
        );
        assert_eq!(
            read_batch_snapshot(&conn, "b1")
                .unwrap()
                .configuration_blocked_tasks,
            3
        );
        assert_eq!(retry_failed(&conn, "b1", None).unwrap(), 3);
        assert_eq!(
            read_batch_snapshot(&conn, "b1")
                .unwrap()
                .configuration_blocked_tasks,
            0
        );
        let (tasks, _) = list_tasks(&conn, "b1", None, None, None, 20, 0).unwrap();
        for (id, expected_state, cycle, code) in [
            ("t-correction", "pending", 1, None),
            ("t-triples", "blocked", 1, None),
            ("t-ocr", "pending", 1, None),
            ("t-null", "blocked", 0, None),
            ("t-empty", "blocked", 0, Some("")),
        ] {
            let task = tasks.iter().find(|task| task.task_id == id).unwrap();
            assert_eq!(
                (
                    task.state.as_str(),
                    task.retry_cycle,
                    task.error_code.as_deref()
                ),
                (expected_state, cycle, code),
                "{id}"
            );
        }
        assert_eq!(retry_failed(&conn, "b1", None).unwrap(), 0);
    }

    #[test]
    fn saving_the_openrouter_key_resumes_llm_configuration_blocks_without_bypassing_dependencies() {
        let (_dir, conn) = batch_db();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT OR REPLACE INTO app_settings(key, value) VALUES ('llm_mode', 'openrouter');",
        )
        .unwrap();
        insert_batch(&conn, "b1", "req-1", "[]");
        let configuration_blocks = [
            ("t-correction", "ocr_correction", "configuration_required"),
            ("t-triples", "triples", "configuration_required_embedding"),
            ("t-summary", "summary", "configuration_required"),
            (
                "t-schema",
                "schema_extract",
                "configuration_required_embedding",
            ),
            ("t-ner", "ner", "configuration_required_embedding"),
        ];
        for (id, kind, code) in configuration_blocks {
            insert_blocked_unit(&conn, id, kind, code, "configuration failed");
            link_batch_task(&conn, "b1", id, kind, id, None).unwrap();
        }
        for (id, code) in [
            ("t-with-prerequisite", "configuration_required"),
            ("t-dependency", ""),
        ] {
            insert_blocked_unit(&conn, id, "ner", code, "");
            link_batch_task(&conn, "b1", id, "ner", id, Some("t-correction")).unwrap();
        }
        // This task is shared with a batch that has no prerequisite for it.
        insert_batch(&conn, "b2", "req-2", "[]");
        link_batch_task(
            &conn,
            "b2",
            "t-with-prerequisite",
            "ner",
            "t-with-prerequisite",
            None,
        )
        .unwrap();
        assert_eq!(
            crate::settings::resume_work_after_setting_change(&conn, "openrouter_api_key"),
            0
        );
        crate::settings::set_setting(&conn, "openrouter_api_key", "sk-test").unwrap();
        assert_eq!(
            crate::settings::resume_work_after_setting_change(&conn, "openrouter_api_key"),
            5
        );
        let (tasks, _) = list_tasks(&conn, "b1", None, None, None, 20, 0).unwrap();
        for (id, _, _) in configuration_blocks {
            let task = tasks.iter().find(|task| task.task_id == id).unwrap();
            assert_eq!(
                (
                    task.state.as_str(),
                    task.error_code.as_deref(),
                    task.error_message.as_deref(),
                    task.retry_cycle
                ),
                ("pending", None, None, 0),
                "{id}"
            );
        }
        for (id, code) in [
            ("t-with-prerequisite", "configuration_required"),
            ("t-dependency", ""),
        ] {
            let task = tasks.iter().find(|task| task.task_id == id).unwrap();
            assert_eq!(
                (
                    task.state.as_str(),
                    task.error_code.as_deref(),
                    task.retry_cycle
                ),
                ("blocked", Some(code), 0),
                "{id}"
            );
        }
    }

    #[test]
    fn configuration_blocked_ner_resumes_once_its_openrouter_key_exists() {
        let (_dir, conn) = batch_db();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT OR REPLACE INTO app_settings(key, value) VALUES ('llm_mode', 'openrouter');",
        )
        .expect("settings");
        insert_blocked_unit(
            &conn,
            "t-ner",
            "ner",
            "configuration_required",
            "NER extraction failed: OpenRouter NER unavailable: Failed to parse OpenRouter response: error decoding response body. Configure OpenRouter API key/model.",
        );
        // Other kinds and other block reasons keep their own resume paths.
        insert_blocked_unit(
            &conn,
            "t-embed",
            "embedding",
            "configuration_required",
            "no engine",
        );
        insert_blocked_unit(
            &conn,
            "t-ner-other",
            "ner",
            "configuration_changed",
            "contract",
        );
        // No OpenRouter key yet: nothing may move back into the same wall.
        assert_eq!(resume_ner_configuration_blocked(&conn).unwrap(), 0);
        assert_eq!(task_state(&conn, "t-ner"), "blocked");
        conn.execute(
            "INSERT OR REPLACE INTO app_settings(key, value) VALUES ('openrouter_api_key', 'sk-test')",
            [],
        )
        .expect("key");
        assert_eq!(resume_ner_configuration_blocked(&conn).unwrap(), 1);
        assert_eq!(task_state(&conn, "t-ner"), "pending");
        let (code, message, outcome): (Option<String>, Option<String>, String) = conn
            .query_row(
                "SELECT last_error_code, last_error_message, outcome FROM processing_tasks WHERE id = 't-ner'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!((code, message, outcome.as_str()), (None, None, ""));
        assert_eq!(task_state(&conn, "t-embed"), "blocked");
        assert_eq!(task_state(&conn, "t-ner-other"), "blocked");
        assert_eq!(resume_ner_configuration_blocked(&conn).unwrap(), 0);
    }

    #[test]
    fn configuration_blocked_embeddings_resume_only_once_the_engine_can_initialize() {
        let (_dir, conn) = batch_db();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL)",
        )
        .expect("settings table");
        // The whole embedding-configuration family resumes together: the
        // legacy code, the provider/engine code and the contract-change code.
        insert_blocked_embedding(&conn, "t-config", "configuration_required");
        insert_blocked_embedding(&conn, "t-embed", "configuration_required_embedding");
        insert_blocked_embedding(
            &conn,
            "t-embed-contract",
            "configuration_required_embedding_contract",
        );
        insert_blocked_embedding(&conn, "t-contract", "configuration_changed");
        // Pin the remote provider: Pro defaults to the local engine, which
        // needs no OpenRouter key and would make the "no key" phase valid.
        conn.execute(
            "INSERT OR REPLACE INTO app_settings(key, value) VALUES ('embedding_provider', 'api')",
            [],
        )
        .expect("provider");
        // No OpenRouter key yet: nothing to resume, and no spinning.
        assert_eq!(resume_embedding_configuration_blocked(&conn).unwrap(), 0);
        assert_eq!(task_state(&conn, "t-config"), "blocked");
        conn.execute(
            "INSERT OR REPLACE INTO app_settings(key, value) VALUES ('openrouter_api_key', 'sk-test')",
            [],
        )
        .expect("key");
        assert_eq!(resume_embedding_configuration_blocked(&conn).unwrap(), 3);
        assert_eq!(task_state(&conn, "t-config"), "pending");
        assert_eq!(task_state(&conn, "t-embed"), "pending");
        assert_eq!(task_state(&conn, "t-embed-contract"), "pending");
        let (code, outcome): (Option<String>, String) = conn
            .query_row(
                "SELECT last_error_code, outcome FROM processing_tasks WHERE id = 't-config'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((code, outcome.as_str()), (None, ""));
        assert_eq!(
            task_state(&conn, "t-contract"),
            "blocked",
            "other block reasons keep their own resume path"
        );
        assert_eq!(resume_embedding_configuration_blocked(&conn).unwrap(), 0);
    }

    /// 1.8.6: 17 embedding units parked on a contract change in the hidden
    /// repair batch never ran again — Resume left their old contract pinned
    /// and the next tick parked them once more. Resuming pins the current
    /// contract, so they stay queued and run.
    #[test]
    fn resuming_paused_embeddings_pins_the_current_contract_so_they_stay_queued() {
        let (_dir, conn) = batch_db();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL)",
        )
        .expect("settings table");
        let effective = super::super::eligibility::resolve_effective_embedding_contract(&conn)
            .expect("effective contract")
            .hash;
        insert_blocked_embedding(&conn, "t-changed", "configuration_changed");
        insert_blocked_embedding(&conn, "t-forced", "configuration_changed");
        insert_blocked_embedding(&conn, "t-unstable", "source_unstable");
        insert_blocked_embedding(&conn, "t-engine", "configuration_required_embedding");
        conn.execute(
            "UPDATE processing_tasks SET contract_hash = 'old-contract',
               retry_count = 2
             WHERE id IN ('t-changed', 't-unstable', 't-engine')",
            [],
        )
        .expect("old contract");
        conn.execute(
            "UPDATE processing_tasks SET contract_hash = 'force:old-contract' WHERE id = 't-forced'",
            [],
        )
        .expect("forced old contract");

        assert_eq!(resume_paused_embeddings(&conn).expect("resume"), 3);

        let row = |id: &str| -> (String, String, String, Option<String>, i64) {
            conn.query_row(
                "SELECT state, outcome, contract_hash, last_error_code, retry_count
                   FROM processing_tasks WHERE id = ?1",
                [id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .expect("task row")
        };
        assert_eq!(
            row("t-changed"),
            ("pending".into(), String::new(), effective.clone(), None, 0)
        );
        assert_eq!(row("t-unstable").2, effective, "every resumed unit re-pins");
        assert_eq!(
            row("t-forced").2,
            format!("force:{effective}"),
            "a forced re-embed stays forced, under the current contract"
        );
        assert_eq!(
            row("t-engine").0,
            "blocked",
            "a missing engine keeps its own resume path"
        );

        assert_eq!(reconcile_contracts(&conn).expect("reconcile"), 0);
        assert_eq!(task_state(&conn, "t-changed"), "pending");
        assert_eq!(task_state(&conn, "t-forced"), "pending");
        assert_eq!(resume_paused_embeddings(&conn).expect("again"), 0);
    }

    // ── Restart-safe bibliography progress (P3 follow-up) ────────────────
    // After an app restart no sync was requested in this session, so the
    // status bar follows the newest `bibliography_sync` task — the one whose
    // derived backlog the most recent request can still be leaving behind.

    #[test]
    fn latest_bibliography_sync_status_reads_the_newest_task_or_none() {
        let (_dir, conn) = migrated_db();
        assert!(
            latest_bibliography_sync_status(&conn)
                .expect("read with no tasks")
                .is_none(),
            "no sync task was ever admitted: there is nothing to follow"
        );
        conn.execute_batch(
            "INSERT INTO processing_tasks
                (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state,
                 progress_done, created_at, updated_at)
             VALUES ('sync-old', 'bibliography_sync', 'lib-1', 'bibliography', 'library', 'lib-1',
                     'succeeded', 5, 1, 1),
                    ('profile-1', 'bibliography_profile', 'item-1', 'bibliography', 'item', 'item-1',
                     'pending', 0, 2, 2),
                    ('sync-new', 'bibliography_sync', 'lib-1', 'bibliography', 'library', 'lib-1',
                     'running', 9, 3, 3)",
        )
        .expect("seed sync tasks");

        let latest = latest_bibliography_sync_status(&conn)
            .expect("latest read")
            .expect("one sync task exists");
        // The newest row, not the oldest.
        assert_eq!(latest.state, "running");
        assert_eq!(latest.progress_done, 9);
        // The window is the whole unsettled backlog: the older task's window
        // still holds a pending profile, so the counts reach back to it
        // instead of hiding behind the newer row's empty slice.
        assert_eq!((latest.profiles_done, latest.profiles_total), (0, 1));
        // Exactly the answer the one-task read gives for that same row.
        assert_eq!(
            latest,
            bibliography_sync_status(&conn, "sync-new").expect("direct read")
        );
    }

    #[test]
    fn latest_bibliography_sync_status_reports_the_live_window_of_the_newest_task() {
        let (_dir, conn) = migrated_db();
        conn.execute_batch(
            "INSERT INTO processing_tasks
                (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state,
                 progress_done, created_at, updated_at)
             VALUES ('sync-1', 'bibliography_sync', 'lib-1', 'bibliography', 'library', 'lib-1',
                     'succeeded', 40, 1, 1),
                    ('profile-1', 'bibliography_profile', 'item-1', 'bibliography', 'item', 'item-1',
                     'succeeded', 0, 2, 2),
                    ('extract-1', 'bibliography_extract', 'att-1', 'bibliography', 'attachment', 'att-1',
                     'pending', 0, 3, 3)",
        )
        .expect("seed one sync with draining derived work");

        let latest = latest_bibliography_sync_status(&conn)
            .expect("latest read")
            .expect("one sync task exists");
        // The sync succeeded but its derived backlog is still draining: the
        // live window is exactly what the status bar follows.
        assert_eq!(latest.state, "succeeded");
        assert_eq!((latest.profiles_done, latest.profiles_total), (1, 1));
        assert_eq!((latest.extractions_done, latest.extractions_total), (0, 1));
    }

    /// Failed and cancelled work is finished (the counters still converge) but
    /// is NOT done: it is counted apart, so a window where everything failed
    /// never reads as a completed one.
    #[test]
    fn failed_and_cancelled_work_is_counted_apart_from_done() {
        let (_dir, conn) = migrated_db();
        conn.execute_batch(
            "INSERT INTO processing_tasks
                (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state,
                 progress_done, created_at, updated_at)
             VALUES ('sync-1', 'bibliography_sync', 'lib-1', 'bibliography', 'library', 'lib-1',
                     'succeeded', 40, 1, 1),
                    ('profile-ok', 'bibliography_profile', 'item-1', 'bibliography', 'item', 'item-1',
                     'succeeded', 0, 2, 2),
                    ('profile-skip', 'bibliography_profile', 'item-2', 'bibliography', 'item', 'item-2',
                     'skipped', 0, 3, 3),
                    ('profile-fail', 'bibliography_profile', 'item-3', 'bibliography', 'item', 'item-3',
                     'failed', 0, 4, 4),
                    ('profile-cancel', 'bibliography_profile', 'item-4', 'bibliography', 'item', 'item-4',
                     'cancelled', 0, 5, 5),
                    ('extract-fail', 'bibliography_extract', 'att-1', 'bibliography', 'attachment', 'att-1',
                     'failed', 0, 6, 6),
                    ('extract-pending', 'bibliography_extract', 'att-2', 'bibliography', 'attachment', 'att-2',
                     'pending', 0, 7, 7)",
        )
        .expect("seed a window with failures");

        let status = bibliography_sync_status(&conn, "sync-1").expect("status");
        assert_eq!((status.profiles_done, status.profiles_total), (2, 4));
        assert_eq!(status.profiles_failed, 2, "failed + cancelled");
        assert_eq!((status.extractions_done, status.extractions_total), (0, 2));
        assert_eq!(status.extractions_failed, 1);
        let wire = serde_json::to_value(&status).expect("wire shape");
        assert_eq!(wire["profilesFailed"], serde_json::json!(2));
        assert_eq!(wire["extractionsFailed"], serde_json::json!(1));
    }

    /// §2.6 / S5: work the pull-before-pay gate parked is counted APART from the
    /// blocked work — the status bar says it is waiting for the other devices
    /// instead of asking the owner for anything — and the counts travel under the
    /// exact camelCase names `lib/writing-zotero.ts` reads.
    #[test]
    fn a_gate_deferred_task_is_counted_as_waiting_not_blocked() {
        let (_dir, conn) = migrated_db();
        conn.execute_batch(
            "INSERT INTO processing_tasks
                (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state,
                 last_error_code, progress_done, created_at, updated_at)
             VALUES ('sync-1', 'bibliography_sync', 'lib-1', 'bibliography', 'library', 'lib-1',
                     'succeeded', NULL, 40, 1, 1),
                    ('profile-waiting', 'bibliography_profile', 'item-1', 'bibliography', 'item', 'item-1',
                     'retry_wait', 'derived_cache_wait', 0, 2, 2),
                    ('extract-waiting', 'bibliography_extract', 'att-1', 'bibliography', 'attachment', 'att-1',
                     'retry_wait', 'derived_cache_wait', 0, 3, 3),
                    ('extract-blocked', 'bibliography_extract', 'att-2', 'bibliography', 'attachment', 'att-2',
                     'blocked', 'configuration_required_ocr', 0, 4, 4),
                    ('profile-paid', 'bibliography_profile', 'item-2', 'bibliography', 'item', 'item-2',
                     'succeeded', NULL, 0, 5, 5),
                    ('extract-rate-limited', 'bibliography_extract', 'att-3', 'bibliography', 'attachment', 'att-3',
                     'retry_wait', 'rate_limited', 0, 6, 6)",
        )
        .expect("seed the gated backlog");

        let status = bibliography_sync_status(&conn, "sync-1").expect("status");
        assert_eq!(status.profiles_waiting, 1, "the parked ficha waits");
        assert_eq!(status.extractions_waiting, 1, "the parked pasaje waits");
        assert_eq!(
            status.extractions_blocked, 1,
            "blocked work keeps its own count"
        );
        assert_eq!(status.profiles_blocked, 0);
        let wire = serde_json::to_value(&status).expect("wire shape");
        assert_eq!(wire["profilesWaiting"], serde_json::json!(1));
        assert_eq!(wire["extractionsWaiting"], serde_json::json!(1));
        assert_eq!(
            wire["profilesBlocked"],
            serde_json::json!(0),
            "the pre-existing names keep working beside the new ones"
        );
        assert_eq!(
            status.profiles_waiting + status.extractions_waiting,
            2,
            "a retry_wait of another kind (rate limited) is not a gate wait"
        );
    }

    /// B4 (2.3 "Las tres comparaciones de contrato"): ONE parser decides the
    /// durable extraction mode. The plain contract is `Automatic`; the
    /// reprocess prefix plus exactly 64 lowercase hex characters is
    /// `Reprocess`; everything else parses as nothing and keeps the blocked/
    /// refused behavior every gate already had.
    #[test]
    fn the_extract_contract_parses_to_automatic_reprocess_or_nothing() {
        let hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        assert_eq!(
            parse_extract_contract(BIBLIOGRAPHY_EXTRACT_CONTRACT),
            Some(ExtractMode::Automatic)
        );
        assert_eq!(
            parse_extract_contract(&reprocess_contract_hash(hash)),
            Some(ExtractMode::Reprocess {
                plan_hash: hash.to_string()
            })
        );
        for foreign in [
            "",
            "bibliography-extract-v2",
            // Right prefix, wrong hash shape.
            "bibliography-extract-reprocess-v1|",
            "bibliography-extract-reprocess-v1|deadbeef",
            &format!("bibliography-extract-reprocess-v1|{}", &hash[..63]),
            &format!("bibliography-extract-reprocess-v1|{}0", &hash[..62]),
            // Uppercase hex is not the approved canonical form.
            &format!(
                "bibliography-extract-reprocess-v1|{}",
                hash.to_ascii_uppercase()
            ),
            // Suffix noise.
            &format!("bibliography-extract-reprocess-v1|{hash}x"),
        ] {
            assert_eq!(
                parse_extract_contract(foreign),
                None,
                "{foreign:?} must parse as no extraction mode"
            );
        }
    }

    /// §2.6 / D5: a unit the pull-before-pay gate parked re-runs by itself, and
    /// its near-zero waiting attempt is not a sample of how long the work takes.
    /// A first boot that parks a thousand units must leave the ETA average where
    /// the paid attempts put it.
    #[test]
    fn the_gate_s_waiting_attempts_stay_out_of_the_eta_average() {
        let (_dir, conn) = migrated_db();
        let insert_task = |id: &str| {
            conn.execute(
                "INSERT INTO processing_tasks
                   (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state, created_at, updated_at)
                 VALUES (?1, 'bibliography_extract', ?1, 'bibliography', 'attachment', ?1, 'retry_wait', 1, 1)",
                [id],
            )
            .expect("task row");
        };
        let insert_attempt = |task: &str,
                              number: i64,
                              started: i64,
                              finished: i64,
                              code: Option<&str>| {
            conn.execute(
                "INSERT INTO processing_attempts
                   (task_id, attempt_number, lease_epoch, started_at, finished_at, outcome, error_code)
                 VALUES (?1, ?2, 1, ?3, ?4, 'interrupted', ?5)",
                rusqlite::params![task, number, started, finished, code],
            )
            .expect("attempt row");
        };
        insert_task("paid-1");
        insert_attempt("paid-1", 1, 0, 1_000, None);
        insert_task("paid-2");
        insert_attempt("paid-2", 1, 0, 2_000, None);
        insert_task("waiting");
        insert_attempt(
            "waiting",
            1,
            5_000,
            5_000,
            Some(crate::sync::derived_gate::DERIVED_WAIT_CODE),
        );

        assert_eq!(
            finished_attempt_average(&conn, 0, "bibliography_extract", None).expect("average"),
            (2, Some(1_500)),
            "the waiting attempt is not a work sample"
        );
    }
}
