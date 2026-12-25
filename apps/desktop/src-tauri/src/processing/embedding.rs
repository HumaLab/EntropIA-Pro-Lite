//! Embedding engine behind the batch queue (plan-lote.md §3.3, §8).
//!
//! One asset becomes one aggregate BGE-M3 vector plus one chunk set per text
//! source, reusing the canonical chunker, contracts, and validation of
//! `nlp::embeddings` — but split into stageable pieces:
//!
//! - snapshot (short read) → compute outside any transaction → stage one
//!   checkpoint per source → publish vector + full chunk set + receipt in ONE
//!   commit transaction.
//!
//! A resumed run skips sources whose staged checkpoint already matches the
//! pinned fingerprint and contract, so a crash after seven confirmed sources
//! never re-invokes the provider for them.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use super::compact::CompactVec;
use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use super::scheduler::{ClaimedTask, ExecCtx, ExecOutput, ExecResult, Executor, StopFlag};
use crate::db::open::open_archive_connection;
use crate::nlp::embeddings::{
    self, RagChunkEmbeddingSpec, RagChunkSource, RagChunkSourceKind, CANONICAL_EMBEDDING_DIMENSIONS,
};
#[cfg(test)]
use crate::nlp::embeddings::{CANONICAL_EMBEDDING_CONTRACT_V1, CANONICAL_EMBEDDING_MODEL};

/// One text source with its computed chunk vectors, in plan order.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagedSource {
    pub kind: String,
    pub source_id: String,
    pub text_hash: String,
    /// Base64 little-endian f32 blobs, one per planned chunk, in order.
    pub chunk_blobs: Vec<String>,
    /// sha256 of each chunk's exact text (the string handed to the embedder),
    /// in `chunk_blobs` order — the derived-cache key half (§2.8). Empty for a
    /// payload staged before the cache existed.
    #[serde(default)]
    pub chunk_input_hashes: Vec<String>,
}

/// Whole-asset embedding result in plain data.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbeddingComputeOutput {
    pub item_id: String,
    pub aggregate_blob: String,
    pub provider: String,
    /// Effective contract the run resolved from settings: publish stamps
    /// exactly these values, so non-canonical spaces never wear the
    /// canonical labels.
    pub model: String,
    pub contract: String,
    pub dimensions: i64,
    /// Effective contract hash the run resolved (the task pin): the derived
    /// cache keys this run's vectors under it (§2.8). Empty for a payload
    /// staged before the cache existed.
    #[serde(default)]
    pub contract_hash: String,
    /// sha256 of the asset's full source text — what the aggregate vector was
    /// computed from (§2.8). Empty for a payload staged before the cache.
    #[serde(default)]
    pub aggregate_input_hash: String,
    pub sources: Vec<StagedSource>,
}

fn decode_blob(blob_b64: &str) -> Result<Vec<f32>, String> {
    let bytes = BASE64_STANDARD
        .decode(blob_b64)
        .map_err(|e| format!("Stored embedding checkpoint is corrupt: {e}"))?;
    if bytes.len() % 4 != 0 {
        return Err("Stored embedding checkpoint has a truncated vector".to_string());
    }
    Ok(bytes
        .chunks_exact(4)
        .map(|w| f32::from_le_bytes([w[0], w[1], w[2], w[3]]))
        .collect())
}

fn encode_blob(vector: &[f32]) -> String {
    BASE64_STANDARD.encode(embeddings::floats_to_blob(vector))
}

/// Publishes one asset's embeddings inside the commit transaction: aggregate
/// vector UPSERT (UPDATE-only, no sync tombstones), per-source chunk-set
/// replacement replaying the staged vectors positionally, stale-source
/// cleanup, and legacy repair-marker drainage. Never begins its own
/// transaction; never calls the provider.
pub fn publish_embedding_output(
    conn: &Connection,
    asset_id: &str,
    output: &EmbeddingComputeOutput,
) -> Result<(), String> {
    let aggregate = decode_blob(&output.aggregate_blob)?;
    validate_vector(&aggregate)?;
    // Validate every staged set BEFORE writing anything: a short set must
    // refuse the whole publish, not leave a vector without its chunks.
    // (Inside the commit transaction the caller aborts on any error; this
    // ordering also keeps direct callers from persisting half a result.)
    let mut validated = Vec::with_capacity(output.sources.len());
    for staged in &output.sources {
        let kind = match staged.kind.as_str() {
            "transcription" => RagChunkSourceKind::Transcription,
            _ => RagChunkSourceKind::Extraction,
        };
        let source = RagChunkSource {
            asset_id: asset_id.to_string(),
            item_id: output.item_id.clone(),
            source_kind: kind,
            source_id: staged.source_id.clone(),
            text: staged_text(conn, asset_id, kind, &staged.source_id)?,
        };
        let planned = embeddings::plan_rag_chunks(&source)?;
        if planned.len() != staged.chunk_blobs.len() {
            return Err(format!(
                "Staged embedding for {} has {} vectors for {} planned chunks; refusing a partial publish",
                staged.source_id,
                staged.chunk_blobs.len(),
                planned.len()
            ));
        }
        let mut vectors = Vec::with_capacity(staged.chunk_blobs.len());
        for blob_b64 in &staged.chunk_blobs {
            vectors.push(decode_blob(blob_b64)?);
        }
        // The published text is what a cache row may claim to answer: hash it
        // here so [`cache_collection_vectors`] can refuse a space that moved
        // between the run and this commit.
        let published_hashes = planned
            .iter()
            .map(|chunk| sha256_hex_label(chunk.text_content.as_bytes()))
            .collect();
        validated.push((source, vectors, published_hashes));
    }
    embeddings::upsert_vec_asset(
        conn,
        &output.item_id,
        asset_id,
        &embeddings::floats_to_blob(&aggregate),
        &output.model,
        &output.contract,
        output.dimensions,
    )?;
    crate::asset_history::record_best_effort(
        conn,
        &crate::asset_history::ProcessEvent::new(
            asset_id,
            crate::asset_history::PROCESS_EMBEDDING,
            match output.provider.as_str() {
                "api" | "openrouter" => "OpenRouter API (embeddings)",
                "local" => "ONNX Runtime (embeddings locales)",
                other => other,
            },
        )
        .model(output.model.clone())
        .model_version(output.contract.clone())
        .params(serde_json::json!({
            "dimensions": output.dimensions,
            "sources": output.sources.len(),
            "provider": output.provider,
        }))
        .input_sha256(Some(output.aggregate_input_hash.clone()).filter(|hash| !hash.is_empty())),
    );
    let spec = RagChunkEmbeddingSpec {
        model: output.model.clone(),
        contract: output.contract.clone(),
        dimensions: output.dimensions as usize,
    };
    for (source, vectors, _) in &validated {
        let mut replay = vectors.iter();
        embeddings::backfill_rag_chunks(conn, source, spec.clone(), |_chunk_text| {
            replay
                .next()
                .cloned()
                .ok_or_else(|| "Staged embedding ran out of vectors mid-publish".to_string())
        })?;
    }
    // §2.3/§2.8: the vectors this publish paid for — every fragment and the
    // asset aggregate — reach the other devices of the account through the
    // derived cache, recorded in this same transaction so a rollback leaves
    // neither rows nor cache entries. The cache never costs the publish.
    cache_paid_vectors(cache_collection_vectors(
        conn, output, &aggregate, &validated,
    ));
    // Sources deleted while the unit ran leave orphan chunk sets behind:
    // retire them in the same commit so search never sees mixed revisions.
    let staged_ids: std::collections::HashSet<(String, String)> = output
        .sources
        .iter()
        .map(|s| (s.kind.clone(), s.source_id.clone()))
        .collect();
    let mut stmt = conn
        .prepare("SELECT DISTINCT source_kind, source_id FROM rag_chunks WHERE asset_id = ?1")
        .map_err(|e| format!("Failed to scan persisted chunk sources: {e}"))?;
    let persisted = stmt
        .query_map([asset_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| format!("Failed to scan persisted chunk sources: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to scan persisted chunk sources: {e}"))?;
    drop(stmt);
    for (kind, source_id) in persisted {
        if !staged_ids.contains(&(kind.clone(), source_id.clone())) {
            conn.execute(
                "DELETE FROM rag_chunks WHERE asset_id = ?1 AND source_kind = ?2 AND source_id = ?3",
                rusqlite::params![asset_id, kind, source_id],
            )
            .map_err(|e| format!("Failed to retire orphan chunk source {source_id}: {e}"))?;
        }
    }
    // Drain the legacy repair marker this result supersedes (Unidad 4
    // cutover): the queue receipt replaces it as the source of truth.
    let marker: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'rag_asset_embedding_state'",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to inspect repair state: {e}"))?;
    if marker > 0 {
        conn.execute(
            "DELETE FROM rag_asset_embedding_state WHERE asset_id = ?1",
            [asset_id],
        )
        .map_err(|e| format!("Failed to drain repair marker: {e}"))?;
    }
    Ok(())
}
fn validate_vector(vector: &[f32]) -> Result<(), String> {
    if vector.len() != CANONICAL_EMBEDDING_DIMENSIONS
        || vector.iter().any(|value| !value.is_finite())
    {
        return Err(format!(
            "Computed embedding does not satisfy {CANONICAL_EMBEDDING_DIMENSIONS} finite dimensions"
        ));
    }
    Ok(())
}

/// One source's staged vectors with the sha256 of the text each one answers.
type ValidatedSource = (RagChunkSource, Vec<Vec<f32>>, Vec<String>);

/// Derived-cache write policy (plan-sync-bibliografia-derivada §2.3, §2.8).
///
/// The device that pays also records the result for the other devices of the
/// account, inside the same transaction that publishes it, so the cache can
/// never hold a vector the Collection did not confirm. The cache is only an
/// optimization for a FUTURE saving: a write that cannot land never costs the
/// work that was already paid for. Every failure is logged and dropped instead
/// of failing the commit — the same policy the Bibliography applies in
/// `bibliography/processing.rs`.
fn cache_paid_vectors(result: Result<(), String>) {
    if let Err(error) = result {
        log::warn!(
            target: "processing",
            "derived cache write skipped: {error}"
        );
    }
}

/// True when this connection carries the derived cache tables (§2.2).
///
/// A processing connection can reach a publish before `ensure_sync_schema`
/// ran — a fresh archive whose first import overlaps startup, a repaired
/// database, an archive that never synced — so every write asks first instead
/// of failing on a missing table.
fn derived_tables_present(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master
          WHERE type = 'table'
            AND name IN ('sync_derived_vectors', 'sync_derived_ocr_pages',
                         'sync_derived_contracts')",
        [],
        |row| row.get::<_, i64>(0),
    )
    .map(|count| count == 3)
    .unwrap_or(false)
}

/// Mirrors the immutable contract row the Collections cache keys under
/// (§2.2), from the effective contract this run resolved. The Bibliography
/// mirror (`bibliography_embedding_contracts`) only knows the spaces it has
/// published itself, so a Collection can be the first thing to pay in a space:
/// without this row the reading device would find vectors it cannot name. First
/// writer wins, exactly like the Bibliography's own mirror.
fn mirror_collection_contract(
    conn: &Connection,
    output: &EmbeddingComputeOutput,
    contract_hash: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT OR IGNORE INTO sync_derived_contracts
           (contract_hash, provider, model, dimensions, chunking_contract)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![
            contract_hash,
            output.provider,
            output.model,
            output.dimensions,
            embeddings::RAG_CHUNKING_CONTRACT_V1,
        ],
    )
    .map(|_| ())
    .map_err(|e| format!("[processing] failed to mirror derived contract {contract_hash}: {e}"))
}

/// Records every vector this publish paid for — each fragment and the asset
/// aggregate — under `(contract hash, sha256 of the exact text sent to the
/// embedder)` (§2.8). A cache hit is written too and lands as a no-op
/// (`INSERT OR IGNORE`): the row already names the same bytes under the same
/// account, so the cache only ever keeps the bytes it served.
///
/// Every write is gated on the text being published still hashing to what the
/// run keyed: a source that moved between compute and commit leaves the
/// vector uncached rather than storing it under a key no reader could honour.
fn cache_collection_vectors(
    conn: &Connection,
    output: &EmbeddingComputeOutput,
    aggregate: &[f32],
    validated: &[ValidatedSource],
) -> Result<(), String> {
    let contract_hash = output.contract_hash.trim();
    if contract_hash.is_empty() {
        // Payload staged before the cache existed: nothing names its space.
        return Ok(());
    }
    if output.sources.len() != validated.len() {
        return Ok(());
    }
    if !derived_tables_present(conn) {
        return Ok(());
    }
    mirror_collection_contract(conn, output, contract_hash)?;
    for (staged, (_, vectors, published_hashes)) in output.sources.iter().zip(validated) {
        if staged.chunk_input_hashes != *published_hashes || vectors.len() != published_hashes.len()
        {
            continue;
        }
        for (input_hash, vector) in staged.chunk_input_hashes.iter().zip(vectors) {
            let blob = embeddings::floats_to_blob(vector);
            crate::sync::derived::cache_paid_vector(
                conn,
                contract_hash,
                input_hash,
                output.dimensions,
                &blob,
            )?;
        }
    }
    let aggregate_text =
        aggregate_request_text(validated.iter().map(|(source, _, _)| source.text.as_str()));
    if !output.aggregate_input_hash.is_empty()
        && sha256_hex_label(aggregate_text.as_bytes()) == output.aggregate_input_hash
    {
        crate::sync::derived::cache_paid_vector(
            conn,
            contract_hash,
            &output.aggregate_input_hash,
            output.dimensions,
            &embeddings::floats_to_blob(aggregate),
        )?;
    }
    Ok(())
}

/// Classifies engine failures. Transport and overload signals retry with
/// backoff; a missing engine parks as configuration (the user fixes
/// settings, then resumes); anything else fails the unit with its cause.
pub(crate) fn map_embedding_error(error: &str) -> ExecOutput {
    let lower = error.to_lowercase();
    if lower.contains("429") || lower.contains("rate limit") {
        return ExecOutput::Retryable {
            code: crate::processing::repository::RATE_LIMITED_CODE.to_string(),
            message: error.to_string(),
        };
    }
    for signal in [
        "timeout",
        "timed out",
        "connection",
        "429",
        "rate limit",
        "500",
        "502",
        "503",
        "504",
    ] {
        if lower.contains(signal) {
            return ExecOutput::Retryable {
                code: "provider_transient".to_string(),
                message: error.to_string(),
            };
        }
    }
    if lower.contains("no bge-m3 embedding engine")
        || lower.contains(&crate::nlp::embeddings::EMBEDDINGS_UNAVAILABLE_PREFIX.to_lowercase())
        || lower.contains("api credential")
        || lower.contains("unauthorized")
        || lower.contains("401")
        || lower.contains("403")
    {
        return ExecOutput::Blocked {
            code: "configuration_required_embedding".to_string(),
            message: error.to_string(),
        };
    }
    ExecOutput::Fatal {
        code: "embedding_failed".to_string(),
        message: error.to_string(),
    }
}

fn staged_text(
    conn: &Connection,
    asset_id: &str,
    kind: RagChunkSourceKind,
    source_id: &str,
) -> Result<String, String> {
    let table = match kind {
        RagChunkSourceKind::Extraction => "extractions",
        RagChunkSourceKind::Transcription => "transcriptions",
    };
    conn.query_row(
        &format!("SELECT text_content FROM {table} WHERE id = ?1 AND asset_id = ?2"),
        rusqlite::params![source_id, asset_id],
        |row| row.get(0),
    )
    .map_err(|e| format!("Source {source_id} vanished before publish: {e}"))
}
/// Last engine init failure, for the "unavailable" message; the engine itself
/// lives in the process-wide slot (`embeddings::get_or_init_engine`).
pub(crate) struct EngineCache {
    pub(crate) last_error: Option<String>,
}

/// Provider boundary of the embeddings executor (plan-sync-bibliografia-derivada
/// §2.8). Production resolves the shared BGE-M3 engine; tests inject a counting
/// fake so the derived-cache path is verifiable through the executor's public
/// run without a network or model files.
///
/// `embed_text` receives the text exactly as the executor hashed it for the
/// derived cache — no instruction, task prefix, or wrapper of any kind (plan
/// assumption S-e). The engine's internal split-and-aggregate over
/// `EMBEDDING_CHUNK_MAX_CHARS` is a pure function of that same text and is
/// shared with `embed_batch` (the bibliography passage path), so the same
/// `(contract, sha256(text))` names the same vector in both domains.
pub trait CollectionEmbedder: Send + Sync {
    fn embed_text(&self, text: &str) -> Result<Vec<f32>, String>;
}

/// Production embedder: the shared, lazily initialized engine behind
/// `nlp::ensure_embed_engine_for_current_settings`. Exactly one engine exists
/// per process, and it re-initializes when settings change.
struct EngineCollectionEmbedder {
    db_path: PathBuf,
    cache: Mutex<EngineCache>,
}

impl EngineCollectionEmbedder {
    fn new(db_path: PathBuf) -> Self {
        Self {
            db_path,
            cache: Mutex::new(EngineCache { last_error: None }),
        }
    }

    fn engine(&self) -> Result<std::sync::Arc<embeddings::EmbeddingEngine>, String> {
        let conn = open_archive_connection(&self.db_path)?;
        let mut guard = self
            .cache
            .lock()
            .map_err(|e| format!("Embedding engine lock poisoned: {e}"))?;
        let EngineCache { last_error } = &mut *guard;
        let engine = crate::nlp::ensure_embed_engine_for_current_settings(&conn, last_error);
        engine.ok_or_else(|| embeddings::embedding_engine_unavailable_reason(last_error.as_deref()))
    }
}

impl CollectionEmbedder for EngineCollectionEmbedder {
    fn embed_text(&self, text: &str) -> Result<Vec<f32>, String> {
        self.engine()?.embed_text(text)
    }
}

/// Queue-owned embedding executor. The engine initializes lazily from the
/// current settings and re-initializes when they change (same fingerprint
/// rule as the retired worker); exactly one engine exists per process.
pub struct EmbeddingExecutor {
    db_path: PathBuf,
    embedder: Arc<dyn CollectionEmbedder>,
}

impl EmbeddingExecutor {
    /// `app` is accepted for symmetry with the other engines' constructors;
    /// every read and write of this executor goes through `db_path`.
    pub fn new(_app: AppHandle, db_path: PathBuf) -> Self {
        let embedder: Arc<dyn CollectionEmbedder> =
            Arc::new(EngineCollectionEmbedder::new(db_path.clone()));
        Self { db_path, embedder }
    }

    /// Executor over an explicit provider boundary: tests drive the real run
    /// against a counting fake. Production always goes through [`Self::new`].
    pub fn with_embedder(db_path: PathBuf, embedder: Arc<dyn CollectionEmbedder>) -> Self {
        Self { db_path, embedder }
    }

    fn settings_conn(&self) -> Result<Connection, String> {
        open_archive_connection(&self.db_path)
    }
}
fn sha256_hex_label(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    use std::fmt::Write as _;
    let digest = sha2::Sha256::digest(bytes);
    let mut output = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(output, "{byte:02x}");
    }
    output
}

impl Executor for EmbeddingExecutor {
    fn kinds(&self) -> &[&str] {
        &["embedding"]
    }

    fn run(&self, ctx: &ExecCtx, task: &ClaimedTask, stop: &StopFlag) -> ExecResult {
        let failed = |output: ExecOutput| ExecResult {
            checkpoints: Vec::new(),
            progress_total: None,
            engine_output: None,
            output,
        };
        let fatal = |code: &str, message: String| {
            failed(ExecOutput::Fatal {
                code: code.to_string(),
                message,
            })
        };
        // Snapshot the input set on a short read: texts travel with the
        // run, the commit transaction only verifies and writes.
        let conn = match self.settings_conn() {
            Ok(conn) => conn,
            Err(error) => return fatal("storage_unavailable", error),
        };
        let item_id = match crate::nlp::lookup_item_id_for_asset(&conn, &task.asset_id) {
            Ok(Some(item_id)) => item_id,
            Ok(None) => {
                return fatal(
                    "source_deleted",
                    format!("Asset {} no longer exists", task.asset_id),
                )
            }
            Err(error) => return fatal("storage_unavailable", error),
        };
        let sources = match snapshot_sources(&conn, &task.asset_id, &item_id) {
            Ok(sources) => sources,
            Err(error) => return fatal("storage_unavailable", error),
        };
        if sources.is_empty() {
            // The claim validated text; losing it mid-flight is a stop, not
            // a provider fault — resume revalidates instead of failing.
            return ExecResult {
                checkpoints: Vec::new(),
                progress_total: Some(0),
                engine_output: None,
                output: ExecOutput::Stopped,
            };
        }
        let effective = match super::eligibility::resolve_effective_embedding_contract(&conn) {
            Ok(contract) => contract,
            Err(error) => {
                return failed(ExecOutput::Blocked {
                    code: "configuration_required_embedding".to_string(),
                    message: error,
                })
            }
        };
        super::usage::select_model(&conn, &effective.model);
        // §2.8: plan every chunk and the aggregate text before the paid loop so
        // the derived-cache read can name all of them in one query. Planning is
        // a pure function of the source text; nothing is paid here.
        let mut planned_all = Vec::with_capacity(sources.len());
        for (kind, source_id, text) in &sources {
            let source = RagChunkSource {
                asset_id: task.asset_id.clone(),
                item_id: item_id.clone(),
                source_kind: if kind == "transcription" {
                    RagChunkSourceKind::Transcription
                } else {
                    RagChunkSourceKind::Extraction
                },
                source_id: source_id.clone(),
                text: text.clone(),
            };
            let planned = match embeddings::plan_rag_chunks(&source) {
                Ok(planned) => planned,
                Err(error) => return fatal("embedding_failed", error),
            };
            planned_all.push((kind.clone(), source_id.clone(), text.clone(), planned));
        }
        let full_text =
            aggregate_request_text(planned_all.iter().map(|(_, _, text, _)| text.as_str()));
        // Key half that travels: `sha256` of the exact string handed to
        // `embed_text` — the fragment's own `text_content`, or the asset's full
        // source text for the aggregate (plan assumption S-e: the engine adds no
        // instruction or task prefix, and its internal split-and-aggregate is a
        // pure function shared with the Bibliography's `embed_batch`).
        let mut asked_hashes = Vec::new();
        for (_, _, _, planned) in &planned_all {
            for chunk in planned {
                asked_hashes.push(sha256_hex_label(chunk.text_content.as_bytes()));
            }
        }
        let aggregate_input_hash = sha256_hex_label(full_text.as_bytes());
        asked_hashes.push(aggregate_input_hash.clone());
        // §2.4/§2.8: read before paying. One query for every fragment and the
        // aggregate; only rows of the effective account under this contract
        // answer, and the stored bytes publish exactly as a computation would.
        let cached = crate::sync::derived::cached_vectors(
            &conn,
            &effective.hash,
            effective.dimensions,
            &asked_hashes,
        );
        let contract_hash = effective.hash.clone();
        // The published `provider` names the space the settings resolved, not
        // the engine object: a run that finishes entirely from the cache never
        // builds an engine, and the two values coincide in production (`api` or
        // `local`, resolved from the same settings).
        let provider = effective.provider.clone();
        // §2.6: every fragment and the aggregate that the cache did NOT answer
        // is a paid `embed_text`. Before the first one, the pull-before-pay gate
        // asks whether the account's cache can still grow; a fully cached asset
        // has no miss and never waits. The gate reads its own connection, so the
        // run keeps none open while it parks.
        let misses = planned_all
            .iter()
            .flat_map(|(_, _, _, planned)| planned.iter())
            .map(|chunk| sha256_hex_label(chunk.text_content.as_bytes()))
            .chain(std::iter::once(aggregate_input_hash.clone()))
            .any(|input_hash| !cached.contains_key(&input_hash));
        drop(conn);
        if misses {
            let gate_conn = match open_archive_connection(&ctx.db_path) {
                Ok(conn) => Some(conn),
                Err(error) => {
                    log::warn!(
                        target: "processing",
                        "derived gate read skipped, paying as before: {error}"
                    );
                    None
                }
            };
            if let Some(gate_conn) = gate_conn {
                match crate::sync::derived_gate::evaluate(
                    &gate_conn,
                    &task.task_id,
                    super::repository::now_ms(),
                ) {
                    crate::sync::derived_gate::GateVerdict::Proceed(reason) => {
                        log::info!(
                            target: "processing",
                            "derived gate lets {} pay ({}), cache misses only",
                            task.task_id,
                            reason.as_str()
                        );
                    }
                    crate::sync::derived_gate::GateVerdict::Defer {
                        resume_at_ms,
                        reason,
                    } => {
                        log::info!(
                            target: "processing",
                            "derived gate parks {} until {resume_at_ms} ({})",
                            task.task_id,
                            reason.as_str()
                        );
                        return failed(ExecOutput::Deferred {
                            code: crate::sync::derived_gate::DERIVED_WAIT_CODE.to_string(),
                            reason: reason.as_str().to_string(),
                            next_retry_at_ms: resume_at_ms,
                        });
                    }
                }
            }
        }
        let total = sources
            .iter()
            .map(|(_, _, text)| {
                super::eligibility::expected_chunk_count(text.chars().count()) as i64
            })
            .sum::<i64>()
            + 1;
        if let Err(error) = ctx.progress_total(task, total) {
            return fatal("storage_unavailable", error);
        }
        let mut staged_all = Vec::with_capacity(planned_all.len());
        for (kind, source_id, text, planned) in &planned_all {
            if stop.stopped() {
                return failed(ExecOutput::Stopped);
            }
            let mut blobs = Vec::with_capacity(planned.len());
            let mut chunk_input_hashes = Vec::with_capacity(planned.len());
            for (index, chunk) in planned.iter().enumerate() {
                if stop.stopped() {
                    return failed(ExecOutput::Stopped);
                }
                let input_hash = sha256_hex_label(chunk.text_content.as_bytes());
                match cached.get(&input_hash) {
                    // A hit publishes the stored bytes verbatim: decoding and
                    // re-encoding could only move bytes away from what the
                    // paying device cached.
                    Some(blob) => blobs.push(BASE64_STANDARD.encode(blob)),
                    None => {
                        let key = format!("chunk:{kind}:{source_id}:{index}");
                        match ctx.unit(task, &key, || {
                            let vector = self.embedder.embed_text(&chunk.text_content)?;
                            validate_vector(&vector)?;
                            Ok(CompactVec(vector))
                        }) {
                            // A restored checkpoint never ran the closure:
                            // validate it too, as the historic resume path did.
                            Ok(CompactVec(vector)) => {
                                if let Err(error) = validate_vector(&vector) {
                                    return fatal("embedding_failed", error);
                                }
                                blobs.push(encode_blob(&vector));
                            }
                            Err(error) => return failed(map_embedding_error(&error)),
                        }
                    }
                }
                chunk_input_hashes.push(input_hash);
            }
            let staged_source = StagedSource {
                kind: kind.clone(),
                source_id: source_id.clone(),
                text_hash: sha256_hex_label(text.as_bytes()),
                chunk_blobs: blobs,
                chunk_input_hashes,
            };
            staged_all.push(staged_source);
        }
        if stop.stopped() {
            return failed(ExecOutput::Stopped);
        }
        // The aggregate is read from the cache by the same rule as a fragment;
        // a hit publishes the stored bytes verbatim and never touches the
        // engine (a device without credentials still finishes a cached asset).
        // A checkpoint staged before the derived cache carried the provider
        // name beside the vector, so it no longer decodes: `ExecCtx::unit`
        // recomputes that one aggregate, which is the safe direction.
        let aggregate_blob = match cached.get(&aggregate_input_hash) {
            Some(blob) => BASE64_STANDARD.encode(blob),
            None => match ctx.unit(task, "aggregate", || {
                let vector = self.embedder.embed_text(&full_text)?;
                validate_vector(&vector)?;
                Ok(CompactVec(vector))
            }) {
                // A restored checkpoint never ran the closure: validate it too,
                // exactly as the historic resume path did.
                Ok(CompactVec(vector)) => {
                    if let Err(error) = validate_vector(&vector) {
                        return fatal("embedding_failed", error);
                    }
                    encode_blob(&vector)
                }
                Err(error) => return failed(map_embedding_error(&error)),
            },
        };
        let output = EmbeddingComputeOutput {
            item_id,
            aggregate_blob,
            provider,
            model: effective.model,
            contract: effective.contract,
            dimensions: effective.dimensions as i64,
            contract_hash,
            aggregate_input_hash,
            sources: staged_all,
        };
        if let Err(error) = ctx.progress_done(task, total) {
            return fatal("storage_unavailable", error);
        }
        ExecResult {
            checkpoints: Vec::new(),
            progress_total: Some(total),
            engine_output: Some(super::scheduler::EngineOutput::Embedding(output)),
            output: ExecOutput::Success {
                outcome: "embedded".to_string(),
                receipt: "{}".to_string(),
            },
        }
    }
}

/// The exact string one asset's aggregate vector answers (§2.8): every non-empty
/// source text the run snapshotted, joined by a blank line, in the run's own
/// order.
///
/// One construction for every writer and reader of that key — the executor's
/// paid request, the publisher's cache write and the §2.3b backfill — so the
/// `sha256` a later run looks up can never drift from the one a paying device
/// stored.
pub(crate) fn aggregate_request_text<'a>(texts: impl IntoIterator<Item = &'a str>) -> String {
    texts.into_iter().collect::<Vec<_>>().join("\n\n")
}

/// (kind, source_id, text) snapshot, same ordering as the historic backfill.
pub(crate) fn snapshot_sources(
    conn: &Connection,
    asset_id: &str,
    _item_id: &str,
) -> Result<Vec<(String, String, String)>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, 'extraction', text_content FROM extractions
             WHERE asset_id = ?1 AND LENGTH(TRIM(COALESCE(text_content, ''))) > 0
             UNION ALL
             SELECT id, 'transcription', text_content FROM transcriptions
             WHERE asset_id = ?1 AND LENGTH(TRIM(COALESCE(text_content, ''))) > 0
             ORDER BY 2, 1",
        )
        .map_err(|e| format!("Failed to snapshot sources of {asset_id}: {e}"))?;
    let rows = stmt
        .query_map([asset_id], |row| {
            Ok((
                row.get::<_, String>(1)?,
                row.get::<_, String>(0)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| format!("Failed to snapshot sources of {asset_id}: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to snapshot sources of {asset_id}: {e}"))?;
    drop(stmt);
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn publish_db() -> Connection {
        let conn = Connection::open_in_memory().expect("memory db");
        conn.execute_batch(
            "CREATE TABLE assets (id TEXT PRIMARY KEY, item_id TEXT NOT NULL, path TEXT NOT NULL, type TEXT NOT NULL, created_at INTEGER NOT NULL);
             CREATE TABLE extractions (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, text_content TEXT NOT NULL, method TEXT NOT NULL, created_at INTEGER NOT NULL);
             CREATE TABLE transcriptions (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, text_content TEXT NOT NULL, model TEXT NOT NULL, created_at INTEGER NOT NULL);
             CREATE TABLE vec_assets(asset_id TEXT PRIMARY KEY, item_id TEXT NOT NULL, embedding BLOB NOT NULL, embedding_model TEXT NOT NULL DEFAULT 'legacy', embedding_contract TEXT NOT NULL DEFAULT 'legacy', dimensions INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE rag_chunks(id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, item_id TEXT NOT NULL, source_kind TEXT NOT NULL, source_id TEXT NOT NULL, chunk_ordinal INTEGER NOT NULL, text_content TEXT NOT NULL, start_char INTEGER NOT NULL, end_char INTEGER NOT NULL, source_text_hash TEXT NOT NULL, chunking_contract TEXT NOT NULL, embedding BLOB NOT NULL, embedding_model TEXT NOT NULL, embedding_contract TEXT NOT NULL, dimensions INTEGER NOT NULL);
             CREATE VIRTUAL TABLE rag_chunks_fts USING fts5(chunk_id UNINDEXED, text_content, tokenize = 'unicode61 remove_diacritics 1');
             CREATE TRIGGER rag_chunks_fts_insert AFTER INSERT ON rag_chunks BEGIN INSERT INTO rag_chunks_fts(chunk_id, text_content) VALUES (NEW.id, NEW.text_content); END;
             CREATE TRIGGER rag_chunks_fts_delete AFTER DELETE ON rag_chunks BEGIN DELETE FROM rag_chunks_fts WHERE chunk_id = OLD.id; END;",
        )
        .expect("publish fixture");
        conn
    }

    fn staged_fixture(text: &str, chunks: usize) -> StagedSource {
        // Builds staged vectors through the canonical chunker so the test
        // pins positional replay against plan_rag_chunks.
        let source = RagChunkSource {
            asset_id: "a1".to_string(),
            item_id: "i1".to_string(),
            source_kind: RagChunkSourceKind::Extraction,
            source_id: "e1".to_string(),
            text: text.to_string(),
        };
        let planned = embeddings::plan_rag_chunks(&source).expect("plan");
        assert_eq!(planned.len(), chunks);
        let blobs = planned
            .iter()
            .enumerate()
            .map(|(index, _)| {
                encode_blob(&vec![index as f32 + 0.5; CANONICAL_EMBEDDING_DIMENSIONS])
            })
            .collect();
        StagedSource {
            kind: "extraction".to_string(),
            source_id: "e1".to_string(),
            text_hash: "hash".to_string(),
            chunk_blobs: blobs,
            chunk_input_hashes: Vec::new(),
        }
    }
    #[test]
    fn publish_writes_vector_chunks_and_drains_the_legacy_marker() {
        let conn = publish_db();
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, created_at) VALUES ('a1', 'i1', 'a1.png', 'image', 1)",
            [],
        )
        .expect("asset");
        let text = "contenido con peso semántico ".repeat(60);
        conn.execute(
            "INSERT INTO extractions (id, asset_id, text_content, method, created_at) VALUES ('e1', 'a1', ?1, 'ocr', 1)",
            rusqlite::params![text],
        )
        .expect("extraction");
        // Legacy incomplete marker from the retired pipeline.
        conn.execute_batch(
            "CREATE TABLE rag_asset_embedding_state(asset_id TEXT PRIMARY KEY, item_id TEXT NOT NULL, rag_incomplete INTEGER NOT NULL DEFAULT 0, failure_count INTEGER NOT NULL DEFAULT 0, next_retry_at_ms INTEGER NOT NULL DEFAULT 0, last_error TEXT, updated_at_ms INTEGER NOT NULL DEFAULT 0);
             INSERT INTO rag_asset_embedding_state (asset_id, item_id, rag_incomplete) VALUES ('a1', 'i1', 1);",
        )
        .expect("legacy marker");
        // Stale chunk set from a deleted source: same asset, unknown source.
        conn.execute(
            "INSERT INTO rag_chunks (id, asset_id, item_id, source_kind, source_id, chunk_ordinal, text_content, start_char, end_char, source_text_hash, chunking_contract, embedding, embedding_model, embedding_contract, dimensions)
             VALUES ('stale', 'a1', 'i1', 'extraction', 'gone', 0, 'viejo', 0, 5, 'h', 'c', zeroblob(8), 'm', 'c', 1024)",
            [],
        )
        .expect("stale chunk");
        let staged = staged_fixture(&text, 3);
        let output = EmbeddingComputeOutput {
            item_id: "i1".to_string(),
            aggregate_blob: encode_blob(&vec![0.25; CANONICAL_EMBEDDING_DIMENSIONS]),
            provider: "test".to_string(),
            model: CANONICAL_EMBEDDING_MODEL.to_string(),
            contract: CANONICAL_EMBEDDING_CONTRACT_V1.to_string(),
            dimensions: CANONICAL_EMBEDDING_DIMENSIONS as i64,
            contract_hash: String::new(),
            aggregate_input_hash: String::new(),
            sources: vec![staged],
        };
        publish_embedding_output(&conn, "a1", &output).expect("publish");
        let (model, dims): (String, i64) = conn
            .query_row(
                "SELECT embedding_model, dimensions FROM vec_assets WHERE asset_id = 'a1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("vector published");
        assert_eq!(model, CANONICAL_EMBEDDING_MODEL);
        assert_eq!(dims, CANONICAL_EMBEDDING_DIMENSIONS as i64);
        let chunks: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM rag_chunks WHERE asset_id = 'a1' AND source_id = 'e1'",
                [],
                |row| row.get(0),
            )
            .expect("chunks published");
        assert_eq!(chunks, 3);
        let stale: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM rag_chunks WHERE id = 'stale'",
                [],
                |row| row.get(0),
            )
            .expect("stale check");
        assert_eq!(stale, 0, "orphan chunk sets retire in the same commit");
        let marker: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM rag_asset_embedding_state WHERE asset_id = 'a1'",
                [],
                |row| row.get(0),
            )
            .expect("marker check");
        assert_eq!(marker, 0, "the queue receipt replaces the legacy marker");
        // Every published chunk carries the canonical contract.
        let contracts: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM rag_chunks WHERE asset_id = 'a1' AND embedding_contract != ?1",
                [CANONICAL_EMBEDDING_CONTRACT_V1],
                |row| row.get(0),
            )
            .expect("contract check");
        assert_eq!(contracts, 0);
    }

    #[test]
    fn publish_rejects_a_short_staged_set() {
        let conn = publish_db();
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, created_at) VALUES ('a1', 'i1', 'a1.png', 'image', 1)",
            [],
        )
        .expect("asset");
        let text = "texto ".repeat(200);
        conn.execute(
            "INSERT INTO extractions (id, asset_id, text_content, method, created_at) VALUES ('e1', 'a1', ?1, 'ocr', 1)",
            rusqlite::params![text],
        )
        .expect("extraction");
        // Two chunks planned, one staged: publish must refuse rather than
        // confirm half a source set as complete.
        let mut staged = staged_fixture(&text, 2);
        staged.chunk_blobs.truncate(1);
        let output = EmbeddingComputeOutput {
            item_id: "i1".to_string(),
            aggregate_blob: encode_blob(&vec![0.25; CANONICAL_EMBEDDING_DIMENSIONS]),
            provider: "test".to_string(),
            model: CANONICAL_EMBEDDING_MODEL.to_string(),
            contract: CANONICAL_EMBEDDING_CONTRACT_V1.to_string(),
            dimensions: CANONICAL_EMBEDDING_DIMENSIONS as i64,
            contract_hash: String::new(),
            aggregate_input_hash: String::new(),
            sources: vec![staged],
        };
        let error = publish_embedding_output(&conn, "a1", &output).expect_err("short set refused");
        assert!(error.contains("refusing a partial publish"), "{error}");
        let vectors: i64 = conn
            .query_row("SELECT COUNT(*) FROM vec_assets", [], |row| row.get(0))
            .expect("no partial vector");
        assert_eq!(vectors, 0);
    }

    #[test]
    fn publish_stamps_the_resolved_space_not_the_canonical_labels() {
        let conn = publish_db();
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, created_at) VALUES ('a1', 'i1', 'a1.png', 'image', 1)",
            [],
        )
        .expect("asset");
        let text = "contenido con peso semántico ".repeat(60);
        conn.execute(
            "INSERT INTO extractions (id, asset_id, text_content, method, created_at) VALUES ('e1', 'a1', ?1, 'ocr', 1)",
            rusqlite::params![text],
        )
        .expect("extraction");
        let staged = staged_fixture(&text, 3);
        let output = EmbeddingComputeOutput {
            item_id: "i1".to_string(),
            aggregate_blob: encode_blob(&vec![0.25; CANONICAL_EMBEDDING_DIMENSIONS]),
            provider: "api".to_string(),
            model: "custom/model".to_string(),
            contract: "custom-contract".to_string(),
            dimensions: CANONICAL_EMBEDDING_DIMENSIONS as i64,
            contract_hash: String::new(),
            aggregate_input_hash: String::new(),
            sources: vec![staged],
        };
        publish_embedding_output(&conn, "a1", &output).expect("publish");
        let stamped: (String, String, i64) = conn
            .query_row(
                "SELECT embedding_model, embedding_contract, dimensions FROM vec_assets WHERE asset_id = 'a1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("vector published");
        assert_eq!(
            stamped,
            (
                "custom/model".to_string(),
                "custom-contract".to_string(),
                CANONICAL_EMBEDDING_DIMENSIONS as i64
            ),
            "a custom space must wear its own labels"
        );
        let custom_chunks: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM rag_chunks WHERE asset_id = 'a1' AND embedding_model = 'custom/model' AND embedding_contract = 'custom-contract'",
                [],
                |row| row.get(0),
            )
            .expect("chunks published");
        assert_eq!(custom_chunks, 3);
    }

    #[test]
    fn embedding_errors_map_to_retry_block_or_fatal() {
        assert!(matches!(
            map_embedding_error("request timed out after 180s"),
            ExecOutput::Retryable { .. }
        ));
        assert!(matches!(
            map_embedding_error("OpenRouter API error (429): slow down"),
            ExecOutput::Retryable { .. }
        ));
        assert!(matches!(
            map_embedding_error(
                "No BGE-M3 embedding engine configured. Set OpenRouter API credentials"
            ),
            ExecOutput::Blocked { .. }
        ));
        // Lite with a stored `local` provider: parked, never retried or fatal.
        let lite = crate::nlp::embeddings::embedding_engine_unavailable_reason(Some(
            "Este archivo usa embeddings locales, que solo tiene EntropIA Pro.",
        ));
        assert!(!lite.contains("BGE-M3"), "{lite}");
        assert!(matches!(
            map_embedding_error(&lite),
            ExecOutput::Blocked { code, .. } if code == "configuration_required_embedding"
        ));
    }

    #[test]
    fn a_rate_limit_is_retryable_under_its_own_never_terminal_code() {
        for message in [
            "OpenRouter embedding API error (429 Too Many Requests): {}",
            "provider said: rate limit exceeded [retry_after_ms=120000]",
        ] {
            match map_embedding_error(message) {
                ExecOutput::Retryable { code, .. } => {
                    assert_eq!(code, crate::processing::repository::RATE_LIMITED_CODE)
                }
                other => panic!("{message}: {other:?}"),
            }
        }
        // A plain outage keeps the capped transient code.
        match map_embedding_error("OpenRouter embedding API error (503 Service Unavailable)") {
            ExecOutput::Retryable { code, .. } => assert_eq!(code, "provider_transient"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn credential_and_request_errors_stay_terminal_or_blocked() {
        assert!(matches!(
            map_embedding_error("OpenRouter embedding API error (401 Unauthorized): bad key"),
            ExecOutput::Blocked { .. }
        ));
        assert!(matches!(
            map_embedding_error("OpenRouter embedding API error (400 Bad Request): bad input"),
            ExecOutput::Fatal { .. }
        ));
        assert!(matches!(
            map_embedding_error("some programming bug"),
            ExecOutput::Fatal { .. }
        ));
    }
}
