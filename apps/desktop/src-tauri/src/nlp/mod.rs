pub mod commands;
pub mod embeddings;
pub mod fts;
pub mod fuzzy;
pub mod ner;
pub mod snippet;
pub mod text_provider;
pub(crate) mod vector;
// NOTE: `triples` module removed — semantic triples are now Gemma-only via the LLM pipeline
// (see llm::LlmJob::ExtractTriples / ExtractTriplesAsset). The old NLP regex route has
// been retired to prevent low-quality triples from overwriting LLM results in the `triples` table.

use rusqlite::OptionalExtension;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc;
use tokio::time::{Instant, MissedTickBehavior};

#[cfg(feature = "local-ml")]
use crate::runtime::RuntimeManager;
use embeddings::EmbeddingEngine;

const NLP_EMBEDDING_REPAIR_BATCH_SIZE: usize = 16;
const NLP_EMBEDDING_REPAIR_PERIOD: Duration = Duration::from_secs(15 * 60);
const NLP_EMBEDDING_QUEUE_CAPACITY: usize = 64;
/// How long the trailing reindex waits between checks for an item's queue work
/// to settle. See [`schedule_fts_follow_up`].
const FTS_FOLLOW_UP_POLL: Duration = Duration::from_secs(5);
/// Upper bound on that wait. A unit parked `interrupted` until a human resumes
/// it must not hold the item's index hostage; index what we have and move on.
const FTS_FOLLOW_UP_MAX_WAIT: Duration = Duration::from_secs(300);

fn current_epoch_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

// ── Event payloads ───────────────────────────────────────────────────────────

#[derive(Clone, Serialize)]
pub struct NlpProgressPayload {
    pub item_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    pub job: String,
    pub pct: u8,
}

#[derive(Clone, Serialize)]
pub struct NlpCompletePayload {
    pub item_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    pub job: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entity_count: Option<usize>,
}

#[derive(Clone, Serialize)]
pub struct NlpErrorPayload {
    pub item_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    pub job: String,
    pub error: String,
}

// ── Job & Queue ──────────────────────────────────────────────────────────────

/// A single NLP work unit submitted to the background worker.
#[derive(Debug)]
pub enum NlpJob {
    IndexFts { item_id: String },
    ExtractEntities { item_id: String },
    ExtractEntitiesForAsset { item_id: String, asset_id: String },
}

pub fn lookup_item_id_for_asset(
    conn: &rusqlite::Connection,
    asset_id: &str,
) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT item_id FROM assets WHERE id = ?1",
        rusqlite::params![asset_id],
        |row| row.get(0),
    )
    .optional()
    .map_err(|e| format!("Failed to resolve item_id for asset {asset_id}: {e}"))
}

pub fn enqueue_entity_refresh_for_item(nlp_queue: &NlpQueue, item_id: &str) -> Result<(), String> {
    // Dedup: if this item is already pending or in-progress for NER, skip.
    if let Ok(mut pending) = nlp_queue.ner_pending.lock() {
        if pending.contains(item_id) {
            log::info!(
                target: "nlp/ner",
                "Skipping duplicate ExtractEntities enqueue for item_id={item_id}"
            );
            return Ok(());
        }
        pending.insert(item_id.to_string());
    }
    let submit_result = nlp_queue.submit(NlpJob::ExtractEntities {
        item_id: item_id.to_string(),
    });

    if submit_result.is_err() {
        if let Ok(mut pending) = nlp_queue.ner_pending.lock() {
            pending.remove(item_id);
        }
    }

    submit_result
}

#[derive(Clone)]
pub struct NlpQueue {
    sender: mpsc::Sender<NlpJob>,
    /// Set of item_ids currently pending or in-progress for ExtractEntities.
    /// Prevents repeated manual requests from processing the same item twice.
    ner_pending: Arc<Mutex<HashSet<String>>>,
    /// Tracks queued/in-progress FTS jobs per item.
    /// `true` means another enqueue arrived while the current one was busy,
    /// so one extra rerun should happen after the current pass completes.
    fts_pending: Arc<Mutex<HashMap<String, bool>>>,
    /// Tracks queued/in-progress asset-level NER jobs per asset.
    asset_ner_pending: Arc<Mutex<HashSet<String>>>,
}

impl NlpQueue {
    /// Create a new queue and return `(NlpQueue, Receiver)`.
    pub fn new() -> (Self, mpsc::Receiver<NlpJob>) {
        let (sender, receiver) = mpsc::channel::<NlpJob>(NLP_EMBEDDING_QUEUE_CAPACITY);
        (
            Self {
                sender,
                ner_pending: Arc::new(Mutex::new(HashSet::new())),
                fts_pending: Arc::new(Mutex::new(HashMap::new())),
                asset_ner_pending: Arc::new(Mutex::new(HashSet::new())),
            },
            receiver,
        )
    }

    /// Submit a job to the queue. Returns immediately.
    pub fn submit(&self, job: NlpJob) -> Result<(), String> {
        let mut tracked_fts_item = None;
        let mut tracked_asset_ner = None;

        match &job {
            NlpJob::IndexFts { item_id } => {
                if let Ok(mut pending) = self.fts_pending.lock() {
                    if let Some(needs_rerun) = pending.get_mut(item_id) {
                        *needs_rerun = true;
                        log::info!(
                            target: "nlp/fts",
                            "Coalescing duplicate IndexFts enqueue for item_id={item_id}"
                        );
                        return Ok(());
                    }
                    pending.insert(item_id.clone(), false);
                }
                tracked_fts_item = Some(item_id.clone());
            }
            NlpJob::ExtractEntitiesForAsset { asset_id, .. } => {
                if let Ok(mut pending) = self.asset_ner_pending.lock() {
                    if !pending.insert(asset_id.clone()) {
                        log::info!(
                            target: "nlp/ner",
                            "Coalescing duplicate ExtractEntitiesForAsset enqueue for asset_id={asset_id}"
                        );
                        return Ok(());
                    }
                }
                tracked_asset_ner = Some(asset_id.clone());
            }
            _ => {}
        }

        self.sender.try_send(job).map_err(|e| {
            if let Some(item_id) = tracked_fts_item {
                if let Ok(mut pending) = self.fts_pending.lock() {
                    pending.remove(&item_id);
                }
            }
            if let Some(asset_id) = tracked_asset_ner {
                if let Ok(mut pending) = self.asset_ner_pending.lock() {
                    pending.remove(&asset_id);
                }
            }
            format!("Failed to enqueue NLP job: {e}")
        })
    }

    /// Get a clone of the NER dedup set handle.
    /// Used by the worker to remove item_ids after processing completes.
    pub fn ner_pending_handle(&self) -> Arc<Mutex<HashSet<String>>> {
        Arc::clone(&self.ner_pending)
    }

    pub fn fts_pending_handle(&self) -> Arc<Mutex<HashMap<String, bool>>> {
        Arc::clone(&self.fts_pending)
    }

    /// A sender the worker can post follow-up jobs back through.
    pub fn sender_handle(&self) -> mpsc::Sender<NlpJob> {
        self.sender.clone()
    }

    pub fn asset_ner_pending_handle(&self) -> Arc<Mutex<HashSet<String>>> {
        Arc::clone(&self.asset_ner_pending)
    }
    /// Spawn the background worker loop on the Tokio runtime.
    ///
    /// The worker drains jobs serially and emits `nlp:progress`, `nlp:complete`,
    /// or `nlp:error` events per job.
    pub fn start_worker(
        db_path: std::path::PathBuf,
        mut receiver: mpsc::Receiver<NlpJob>,
        app_handle: AppHandle,
        ner_pending: Arc<Mutex<HashSet<String>>>,
        fts_pending: Arc<Mutex<HashMap<String, bool>>>,
        asset_ner_pending: Arc<Mutex<HashSet<String>>>,
        sender: mpsc::Sender<NlpJob>,
    ) {
        tauri::async_runtime::spawn(async move {
            // Open a dedicated SQLite connection for the NLP worker.
            let conn = match crate::db::open::open_archive_connection(&db_path) {
                Ok(c) => c,
                Err(e) => {
                    log::error!(target: "nlp", "Failed to open worker DB connection: {e}");
                    return;
                }
            };

            if table_exists(&conn, "entities") {
                if let Err(e) = ensure_entities_schema(&conn) {
                    log::warn!(target: "nlp", "Failed to migrate entities schema: {e}");
                }
            }

            // Create vec_assets storage for asset-level embeddings.
            if let Err(e) = conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS vec_assets(
                    asset_id TEXT PRIMARY KEY,
                    item_id TEXT NOT NULL,
                    embedding BLOB NOT NULL,
                    embedding_model TEXT NOT NULL DEFAULT 'legacy',
                    embedding_contract TEXT NOT NULL DEFAULT 'legacy',
                    dimensions INTEGER NOT NULL DEFAULT 0
                );
                CREATE INDEX IF NOT EXISTS idx_vec_assets_item_id ON vec_assets(item_id)",
            ) {
                log::error!(
                    target: "nlp",
                    "Failed to create embedding tables: {e} — embedding storage will be unavailable"
                );
            }

            while let Some(job) = receiver.recv().await {
                match job {
                    NlpJob::IndexFts { item_id } => {
                        emit_progress(&app_handle, &item_id, None, "fts", 10);
                        log::info!(target: "nlp/fts", "Reindex start: item_id={item_id}");
                        let result = tokio::task::block_in_place(|| {
                            fts::index_item_from_db(&conn, &item_id)
                        });
                        match result {
                            Ok(_) => {
                                log::info!(target: "nlp/fts", "Reindex complete: item_id={item_id}");
                                emit_progress(&app_handle, &item_id, None, "fts", 100);
                                emit_complete(&app_handle, &item_id, None, "fts", None);
                                schedule_fts_follow_up(&db_path, &sender, &fts_pending, &item_id);
                            }
                            Err(e) => {
                                if let Ok(mut pending) = fts_pending.lock() {
                                    pending.remove(&item_id);
                                }
                                emit_error(&app_handle, &item_id, None, "fts", &e);
                            }
                        }
                    }
                    NlpJob::ExtractEntities { item_id } => {
                        emit_progress(&app_handle, &item_id, None, "ner", 10);
                        let result = match ner::prepare_ner_candidates(&conn, &item_id, None) {
                            Ok(input) => {
                                run_configured_ner_batch(
                                    &app_handle,
                                    &db_path,
                                    ner_fallback_config(&conn),
                                    input,
                                )
                                .await
                            }
                            Err(error) => Err(format!("NER extraction failed: {error}")),
                        };
                        // Remove from dedup set so future enqueues for this item are allowed
                        if let Ok(mut pending) = ner_pending.lock() {
                            pending.remove(&item_id);
                        }
                        match result {
                            Ok(batch) => {
                                // Data-loss guard: text present but NER found nothing → do NOT
                                // persist (the delete-then-insert would wipe existing Gemma/manual
                                // automatic entities). Preserve what's already stored.
                                if !batch.input.text.trim().is_empty() && batch.entities.is_empty()
                                {
                                    log::info!(
                                        target: "nlp/ner",
                                        "NER returned 0 entities for non-empty text — preserving existing entities item_id={item_id}"
                                    );
                                    emit_progress(&app_handle, &item_id, None, "ner", 100);
                                    emit_complete(&app_handle, &item_id, None, "ner", Some(0));
                                    continue;
                                }
                                let count = match tokio::task::block_in_place(|| {
                                    ner::persist_entities(
                                        &conn,
                                        &item_id,
                                        None,
                                        &batch.input,
                                        &batch.entities,
                                    )
                                }) {
                                    Ok(count) => count,
                                    Err(e) => {
                                        emit_error(&app_handle, &item_id, None, "ner", &e);
                                        continue;
                                    }
                                };
                                emit_progress(&app_handle, &item_id, None, "ner", 100);
                                emit_complete(&app_handle, &item_id, None, "ner", Some(count));
                                // Auto-trigger geocoding for place entities
                                if let Err(e) = crate::geo::enqueue_geocoding_for_item(
                                    &app_handle.state::<crate::geo::GeoQueue>(),
                                    &item_id,
                                ) {
                                    log::warn!(
                                        target: "geo",
                                        "Failed to auto-enqueue geocoding after NER: {e}"
                                    );
                                }
                            }
                            Err(e) => emit_error(&app_handle, &item_id, None, "ner", &e),
                        }
                    }
                    NlpJob::ExtractEntitiesForAsset { item_id, asset_id } => {
                        emit_progress(&app_handle, &item_id, Some(&asset_id), "ner", 10);
                        let result = ner::prepare_ner_candidates(&conn, &item_id, Some(&asset_id));
                        let result = match result {
                            Ok(input) => run_configured_ner_batch(
                                &app_handle,
                                &db_path,
                                ner_fallback_config(&conn),
                                input,
                            )
                            .await
                            .map_err(|error| format!("NER extraction for asset failed: {error}")),
                            Err(error) => Err(format!("NER extraction for asset failed: {error}")),
                        };
                        // Remove from the dedup set so a later manual request can run.
                        if let Ok(mut pending) = asset_ner_pending.lock() {
                            pending.remove(&asset_id);
                        }
                        match result {
                            Ok(batch) => {
                                // Data-loss guard: text present but NER found nothing → do NOT
                                // persist. The delete-then-insert would wipe the asset's existing
                                // Gemma ('llm') entities. Preserve them; only clear when the text
                                // itself is genuinely empty (intentional clear).
                                if !batch.input.text.trim().is_empty() && batch.entities.is_empty()
                                {
                                    log::info!(
                                        target: "nlp/ner",
                                        "Asset NER returned 0 entities for non-empty text — preserving existing entities item_id={item_id} asset_id={asset_id}"
                                    );
                                    emit_progress(
                                        &app_handle,
                                        &item_id,
                                        Some(&asset_id),
                                        "ner",
                                        100,
                                    );
                                    emit_complete(
                                        &app_handle,
                                        &item_id,
                                        Some(&asset_id),
                                        "ner",
                                        Some(0),
                                    );
                                    continue;
                                }

                                let entity_count = match tokio::task::block_in_place(|| {
                                    ner::persist_entities(
                                        &conn,
                                        &item_id,
                                        Some(&asset_id),
                                        &batch.input,
                                        &batch.entities,
                                    )
                                }) {
                                    Ok(count) => count,
                                    Err(e) => {
                                        emit_error(
                                            &app_handle,
                                            &item_id,
                                            Some(&asset_id),
                                            "ner",
                                            &e,
                                        );
                                        continue;
                                    }
                                };
                                emit_progress(&app_handle, &item_id, Some(&asset_id), "ner", 100);
                                emit_complete(
                                    &app_handle,
                                    &item_id,
                                    Some(&asset_id),
                                    "ner",
                                    Some(entity_count),
                                );
                                if let Err(e) = crate::geo::enqueue_geocoding_for_item(
                                    &app_handle.state::<crate::geo::GeoQueue>(),
                                    &item_id,
                                ) {
                                    log::warn!(
                                        target: "geo",
                                        "Failed to auto-enqueue geocoding after asset NER: {e}"
                                    );
                                }
                            }
                            Err(e) => emit_error(&app_handle, &item_id, Some(&asset_id), "ner", &e),
                        }
                    }
                }
            }
        });
    }
}

/// Attempt to initialize the selected embedding engine from app settings.
#[cfg(test)]
pub(crate) fn try_init_embed_engine(conn: &rusqlite::Connection) -> Option<Arc<EmbeddingEngine>> {
    try_init_embed_engine_result(conn).ok()
}

/// The engine for the current settings, from the process-wide slot
/// ([`embeddings::get_or_init_engine`]): one engine per process, rebuilt when
/// the settings change, released when a local one sits idle.
pub(crate) fn ensure_embed_engine_for_current_settings(
    conn: &rusqlite::Connection,
    last_init_error: &mut Option<String>,
) -> Option<Arc<EmbeddingEngine>> {
    let config = match embeddings::config_from_settings(conn) {
        Ok(config) => config,
        Err(error) => {
            log::warn!(target: "nlp/embeddings", "Engine init blocked: {error}");
            *last_init_error = Some(error);
            return None;
        }
    };
    match embeddings::get_or_init_engine(config) {
        Ok(engine) => {
            *last_init_error = None;
            Some(engine)
        }
        Err(error) => {
            log::warn!(
                target: "nlp/embeddings",
                "Engine init failed: {error} — embedding jobs will degrade gracefully"
            );
            *last_init_error = Some(error);
            None
        }
    }
}

#[cfg(test)]
pub(crate) fn try_init_embed_engine_result(
    conn: &rusqlite::Connection,
) -> Result<Arc<EmbeddingEngine>, String> {
    let config = embeddings::config_from_settings(conn)?;
    EmbeddingEngine::init(config).map(Arc::new)
}

pub(crate) fn ensure_nlp_runtime_ready(app_handle: &AppHandle) -> Result<(), String> {
    // Dev fallback is acceptable: Ok(None) means managed runtime is not healthy
    // but callers will fall back to CARGO_MANIFEST_DIR / system Python.
    // Local NLP (spaCy/local-gemma) only exists under local-ml; the lean build has
    // no managed runtime to prepare, so it is a no-op (mirrors Lite).
    #[cfg(feature = "local-ml")]
    {
        managed_runtime_root_for_nlp(app_handle).map(|_| ())
    }
    #[cfg(not(feature = "local-ml"))]
    {
        let _ = app_handle;
        Ok(())
    }
}

#[cfg(feature = "local-ml")]
fn managed_runtime_root_for_nlp(app_handle: &AppHandle) -> Result<Option<PathBuf>, String> {
    managed_runtime_root_for_nlp_with(
        || RuntimeManager::new().ensure_ready_or_bootstrap(app_handle),
        || RuntimeManager::new().hydrated_runtime_root(app_handle),
    )
}

#[cfg(any(feature = "local-ml", test))]
fn managed_runtime_root_for_nlp_with<E, H>(
    ensure_ready_or_bootstrap: E,
    hydrated_runtime_root: H,
) -> Result<Option<PathBuf>, String>
where
    E: FnOnce() -> Result<crate::runtime::status::RuntimeStatus, String>,
    H: FnOnce() -> Result<Option<PathBuf>, String>,
{
    let status = ensure_ready_or_bootstrap()?;
    if status.state != crate::runtime::status::RuntimeState::Healthy {
        // Dev fallback: return None so callers fall back to CARGO_MANIFEST_DIR resources.
        // Honest blocking (e.g. no Python available) is handled at engine init time.
        return Ok(None);
    }

    hydrated_runtime_root()
}

// ── Helpers ──────────────────────────────────────────────────────────────────

fn emit_progress(
    app_handle: &AppHandle,
    item_id: &str,
    asset_id: Option<&str>,
    job: &str,
    pct: u8,
) {
    if pct == 10 || pct == 100 {
        crate::app_logs::info(
            app_handle,
            "nlp",
            format!("{job} item_id={item_id} progreso={pct}%"),
        );
    }
    let _ = app_handle.emit(
        "nlp:progress",
        NlpProgressPayload {
            item_id: item_id.to_string(),
            asset_id: asset_id.map(str::to_string),
            job: job.to_string(),
            pct,
        },
    );
}

fn emit_complete(
    app_handle: &AppHandle,
    item_id: &str,
    asset_id: Option<&str>,
    job: &str,
    entity_count: Option<usize>,
) {
    crate::app_logs::info(
        app_handle,
        "nlp",
        format!("{job} completado para item_id={item_id}"),
    );
    let _ = app_handle.emit(
        "nlp:complete",
        NlpCompletePayload {
            item_id: item_id.to_string(),
            asset_id: asset_id.map(str::to_string),
            job: job.to_string(),
            entity_count,
        },
    );
}

fn emit_error(
    app_handle: &AppHandle,
    item_id: &str,
    asset_id: Option<&str>,
    job: &str,
    error: &str,
) {
    crate::app_logs::error(
        app_handle,
        "nlp",
        format!("{job} falló para item_id={item_id}: {error}"),
    );
    let _ = app_handle.emit(
        "nlp:error",
        NlpErrorPayload {
            item_id: item_id.to_string(),
            asset_id: asset_id.map(str::to_string),
            job: job.to_string(),
            error: error.to_string(),
        },
    );
}

pub(crate) async fn run_configured_ner_input(
    app_handle: &AppHandle,
    db_path: &std::path::Path,
    fallback: NerFallbackConfig,
    input: &ner::NerExtractionInput,
) -> Result<Vec<ner::types::Entity>, String> {
    if input.text.trim().is_empty() {
        return Ok(Vec::new());
    }

    // Lean build routes NER straight to OpenRouter and never touches the local
    // (spaCy / Gemma) engines, so these params are only consumed under local-ml.
    #[cfg(not(feature = "local-ml"))]
    {
        let _ = app_handle;
        let _ = db_path;
    }

    // Keep distinct mentions until publication can recheck late protections
    // before choosing one representative per value.
    // Prefer a non-empty spaCy result. An EMPTY spaCy pass (model resolved but
    // found nothing for this text) must NOT short-circuit the LLM fallback — on a
    // re-run that would silently produce zero entities and, combined with the
    // persist step, wipe a richer earlier Gemma result. Fall through so Gemma can
    // re-derive the entities; the call-site empty-guard is the final safety net.
    //
    // Under the lean build (no local-ml) spaCy is compiled out entirely, so this
    // attempt is skipped and control falls straight through to the OpenRouter
    // fallback below — matching Lite's OpenRouter-only NER shape.
    #[cfg(feature = "local-ml")]
    match run_spacy_ner(app_handle, db_path, input).await {
        Ok(entities) if !entities.is_empty() => return Ok(entities),
        Ok(_) => {
            log::info!(
                target: "nlp/ner",
                "spaCy returned 0 entities; trying configured LLM fallback"
            )
        }
        Err(error) => {
            log::warn!(
                target: "nlp/ner",
                "spaCy NER unavailable; using configured LLM fallback: {error}"
            )
        }
    }

    match fallback.mode {
        #[cfg(feature = "local-ml")]
        NerLlmFallbackMode::Local => run_local_gemma_ner(app_handle, db_path, input).await,
        NerLlmFallbackMode::OpenRouter => ner::openrouter::extract_mentions_with_openrouter(
            fallback.openrouter?,
            &input.text,
            &input.protected_entities,
        )
        .await
        .map_err(|error| format!("NER extraction failed: {error}")),
    }
}

async fn run_configured_ner_batch(
    app_handle: &AppHandle,
    db_path: &std::path::Path,
    fallback: NerFallbackConfig,
    input: ner::NerExtractionInput,
) -> Result<ner::EntityExtractionBatch, String> {
    let entities = run_configured_ner_input(app_handle, db_path, fallback, &input).await?;
    Ok(ner::EntityExtractionBatch { input, entities })
}

#[derive(Clone, Copy)]
enum NerLlmFallbackMode {
    #[cfg(feature = "local-ml")]
    Local,
    OpenRouter,
}

pub(crate) struct NerFallbackConfig {
    mode: NerLlmFallbackMode,
    openrouter: Result<ner::RemoteNerSettings, String>,
}

pub(crate) fn ner_fallback_config(conn: &rusqlite::Connection) -> NerFallbackConfig {
    let mode = match crate::settings::get_setting(conn, "llm_mode")
        .unwrap_or_else(|| "local".to_string())
        .as_str()
    {
        "openrouter" | "auto" => NerLlmFallbackMode::OpenRouter,
        #[cfg(feature = "local-ml")]
        _ => NerLlmFallbackMode::Local,
        // Without the local engine the default must resolve to OpenRouter so NER
        // never routes to a non-existent local LLM engine.
        #[cfg(not(feature = "local-ml"))]
        _ => NerLlmFallbackMode::OpenRouter,
    };
    let openrouter = match mode {
        NerLlmFallbackMode::OpenRouter => ner::openrouter_settings(conn),
        #[cfg(feature = "local-ml")]
        NerLlmFallbackMode::Local => {
            Err("OpenRouter no seleccionado para fallback NER".to_string())
        }
    };
    NerFallbackConfig { mode, openrouter }
}

/// Whether the configured NER chain has what it needs to run: an OpenRouter
/// key when OpenRouter does the extraction (the local engine needs none).
pub(crate) fn ner_configuration_ready(conn: &rusqlite::Connection) -> bool {
    let config = ner_fallback_config(conn);
    match config.mode {
        NerLlmFallbackMode::OpenRouter => config.openrouter.is_ok(),
        #[cfg(feature = "local-ml")]
        NerLlmFallbackMode::Local => true,
    }
}

#[cfg(feature = "local-ml")]
async fn run_spacy_ner(
    app_handle: &AppHandle,
    db_path: &std::path::Path,
    input: &ner::NerExtractionInput,
) -> Result<Vec<ner::types::Entity>, String> {
    let app_handle = app_handle.clone();
    let db_path = db_path.to_path_buf();
    let text = input.text.clone();
    let protected = input.protected_entities.clone();
    tokio::task::spawn_blocking(move || {
        ner::spacy::extract_mentions_with_spacy(&app_handle, &db_path, &text, &protected)
    })
    .await
    .map_err(|error| format!("spaCy NER task panicked: {error}"))?
}

/// None means the prompt did not fit; an inference or parse error aborts the batch.
#[cfg(any(feature = "local-ml", test))]
fn local_ner_mentions(
    mut text: &str,
    window_chars: usize,
    mut generate: impl FnMut(&str) -> Result<Option<String>, String>,
) -> Result<Vec<ner::types::Entity>, String> {
    let mut mentions = Vec::new();
    let mut base = 0;
    while !text.is_empty() {
        let mut limit = window_chars;
        let (chunk, raw) = loop {
            if limit == 0 {
                return Err("Local NER cannot fit a single character in context".into());
            }
            let chunk = match text.char_indices().nth(limit) {
                None => text,
                Some((end, _)) => {
                    let prefix = &text[..end];
                    let boundary = prefix
                        .rmatch_indices(char::is_whitespace)
                        .next()
                        .map_or(end, |(i, space)| i + space.len());
                    &text[..boundary]
                }
            };
            if let Some(raw) = generate(chunk)? {
                break (chunk, raw);
            }
            limit = chunk.chars().count() / 2;
        };
        let length = chunk.chars().count();
        // Only publication has the current manual spans. It filters in document
        // coordinates before picking a representative for each repeated value.
        for mut entity in ner::openrouter::parse_local_window(chunk, &raw)? {
            if entity.end_offset > length {
                return Err("Local NER mention exceeds its window".into());
            }
            if entity.end_offset != 0 {
                entity.start_offset += base;
                entity.end_offset += base;
            }
            mentions.push(entity);
        }
        base += length;
        text = &text[chunk.len()..];
    }
    Ok(mentions)
}

#[cfg(feature = "local-ml")]
async fn run_local_gemma_ner(
    app_handle: &AppHandle,
    db_path: &std::path::Path,
    input: &ner::NerExtractionInput,
) -> Result<Vec<ner::types::Entity>, String> {
    let app_handle = app_handle.clone();
    let db_path = db_path.to_path_buf();
    let text = input.text.clone();
    tokio::task::spawn_blocking(move || {
        use crate::llm::engine::FitFailure;

        let conn = crate::db::open::open_archive_connection(&db_path)
            .map_err(|error| format!("Failed to open DB for local NER fallback: {error}"))?;
        let engine = crate::llm::get_or_init_local_gemma_engine(&conn, &db_path, &app_handle)?;
        let max_tokens = 1024;
        let engine = engine
            .lock()
            .map_err(|error| format!("Local LLM engine lock poisoned: {error}"))?;
        let context = engine.n_ctx();
        local_ner_mentions(&text, context as usize, |chunk| {
            let prompt = crate::llm::prompt::extract_entities(chunk);
            match engine.generate_fitted(&prompt, max_tokens, context, "[nlp/ner][local]") {
                Ok(output) if output.hit_budget => Err("Local NER response truncated".into()),
                Ok(output) => Ok(Some(output.text)),
                Err(FitFailure::TooLong { .. }) => Ok(None),
                Err(FitFailure::Tokenize(error)) => Err(error),
            }
        })
    })
    .await
    .map_err(|error| format!("Local LLM NER task panicked: {error}"))?
}

/// Decides what happens after one item finished indexing.
///
/// The FTS row covers the whole item, but OCR commits arrive one asset at a
/// time, so a document with 519 pages used to trigger 519 full reindexes —
/// each re-reading and re-tokenizing every page. Measured on a real archive
/// that is 11x the wall time and 258x the text of indexing once.
///
/// Requests that arrive while an item is queued or indexing only raise its
/// dirty flag (see [`NlpQueue::submit`]). This drains that flag: nothing
/// pending means the item is done and its entry goes away; otherwise one
/// follow-up waits for the item's queue work to settle and then asks for a
/// single reindex of the finished text.
///
/// The wait watches the queue rather than a fixed quiet window, so it behaves
/// the same whether a page takes three seconds or thirty, and a cancelled or
/// paused batch releases it instead of stranding it. It never blocks the
/// worker: jobs for other items keep draining while this one waits.
/// Takes the "another request arrived" flag for `item_id`.
///
/// `true` means a follow-up reindex is owed, and the item's entry is kept so
/// later requests keep coalescing into it rather than queueing a job apiece.
/// `false` clears the entry: the item is settled and the next request starts a
/// fresh cycle. A poisoned lock answers `false` — the entry then leaks, which
/// costs one skipped follow-up, never a duplicate storm.
fn drain_fts_request(fts_pending: &Arc<Mutex<HashMap<String, bool>>>, item_id: &str) -> bool {
    match fts_pending.lock() {
        Ok(mut pending) => match pending.get_mut(item_id) {
            Some(dirty) if *dirty => {
                *dirty = false;
                true
            }
            Some(_) => {
                pending.remove(item_id);
                false
            }
            None => false,
        },
        Err(_) => false,
    }
}

fn schedule_fts_follow_up(
    db_path: &std::path::Path,
    sender: &mpsc::Sender<NlpJob>,
    fts_pending: &Arc<Mutex<HashMap<String, bool>>>,
    item_id: &str,
) {
    if !drain_fts_request(fts_pending, item_id) {
        return;
    }

    let db_path = db_path.to_path_buf();
    let sender = sender.clone();
    let fts_pending = Arc::clone(fts_pending);
    let item_id = item_id.to_string();
    tauri::async_runtime::spawn(async move {
        let conn = crate::db::open::open_archive_connection(&db_path).ok();
        let deadline = Instant::now() + FTS_FOLLOW_UP_MAX_WAIT;
        loop {
            tokio::time::sleep(FTS_FOLLOW_UP_POLL).await;
            // No connection, or a schema that cannot answer, means index now:
            // a stale index is worse than a redundant pass.
            let still_working = conn
                .as_ref()
                .and_then(|conn| {
                    crate::processing::repository::item_has_live_queue_work(conn, &item_id).ok()
                })
                .unwrap_or(false);
            if !still_working || Instant::now() >= deadline {
                break;
            }
        }
        log::info!(
            target: "nlp/fts",
            "Reindex follow-up after settled queue work: item_id={item_id}"
        );
        if sender
            .send(NlpJob::IndexFts {
                item_id: item_id.clone(),
            })
            .await
            .is_err()
        {
            if let Ok(mut pending) = fts_pending.lock() {
                pending.remove(&item_id);
            }
        }
    });
}

fn embedding_scheduler_interval(period: Duration) -> tokio::time::Interval {
    let mut interval = tokio::time::interval_at(Instant::now() + period, period);
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    interval
}

fn scan_embedding_repair_candidates_at(
    conn: &rusqlite::Connection,
    _now_ms: i64,
) -> Result<Vec<embeddings::AssetEmbeddingCandidate>, String> {
    embeddings::scan_auto_embedding_candidates(conn, NLP_EMBEDDING_REPAIR_BATCH_SIZE)
}

/// Admits repair candidates into the durable queue's repair batch. The old
/// in-memory sweep is gone: admission dedups live units, the supervisor owns
/// execution, and crashes between sweeps lose nothing — the next period
/// re-admits whatever is still missing. Assets the shared eligibility
/// predicate already calls fresh are skipped without touching the queue.
fn enqueue_embedding_repair_candidates(
    conn: &rusqlite::Connection,
    candidates: &[embeddings::AssetEmbeddingCandidate],
) -> Result<usize, String> {
    use crate::processing::repository;
    if !repository::is_schema_ready(conn)? {
        // Frontend migrations haven't run yet on a fresh install; the next
        // period retries. Never admit into a half-migrated schema.
        return Ok(0);
    }
    let batch = repository::ensure_system_batch(conn, "repair")?;
    let mut admitted = 0;
    for candidate in candidates.iter().take(NLP_EMBEDDING_REPAIR_BATCH_SIZE) {
        match crate::processing::eligibility::embedding_decision(conn, &candidate.asset_id)? {
            crate::processing::eligibility::EmbeddingDecision::Eligible { .. } => {}
            _ => continue,
        }
        let revision = conn
            .query_row(
                "SELECT source_revision FROM processing_asset_revisions WHERE asset_id = ?1",
                [&candidate.asset_id],
                |row| row.get::<_, i64>(0),
            )
            .or_else(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Ok(0),
                other => Err(format!(
                    "Failed to read revision of {}: {other}",
                    candidate.asset_id
                )),
            })?;
        let fingerprint =
            crate::processing::eligibility::embedding_input_fingerprint(conn, &candidate.asset_id)
                .unwrap_or_default();
        if repository::admit_repair_or_attach(
            conn,
            &batch,
            &candidate.asset_id,
            revision,
            &fingerprint,
            &crate::processing::eligibility::resolve_effective_embedding_contract(conn)?.hash,
        )?
        .is_some()
        {
            admitted += 1;
        }
    }
    Ok(admitted)
}
pub fn start_embedding_scheduler(db_path: PathBuf) {
    tauri::async_runtime::spawn(async move {
        let conn = match crate::db::open::open_archive_connection(&db_path) {
            Ok(conn) => conn,
            Err(error) => {
                log::error!(
                    target: "nlp/embeddings",
                    "Failed to open scheduler DB connection: {error}"
                );
                return;
            }
        };
        let mut interval = embedding_scheduler_interval(NLP_EMBEDDING_REPAIR_PERIOD);
        loop {
            interval.tick().await;
            let now_ms = current_epoch_millis();
            let candidates = match scan_embedding_repair_candidates_at(&conn, now_ms) {
                Ok(candidates) => candidates,
                Err(error) => {
                    log::warn!(target: "nlp/embeddings", "EMBED repair scan failed: {error}");
                    continue;
                }
            };

            if candidates.is_empty() {
                continue;
            }

            match enqueue_embedding_repair_candidates(&conn, &candidates) {
                Ok(admitted) => {
                    if admitted > 0 {
                        log::info!(
                            target: "nlp/embeddings",
                            "EMBED repair scheduler admitted {} of {} candidate(s)",
                            admitted,
                            candidates.len()
                        );
                    }
                }
                Err(error) => log::warn!(
                    target: "nlp/embeddings",
                    "EMBED repair admit failed: {error}"
                ),
            }
        }
    });
}

fn table_exists(conn: &rusqlite::Connection, table: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1 LIMIT 1",
        rusqlite::params![table],
        |_| Ok(()),
    )
    .is_ok()
}

fn column_exists(conn: &rusqlite::Connection, table: &str, column: &str) -> Result<bool, String> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|e| format!("Failed to inspect {table}: {e}"))?;

    let columns = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| format!("Failed to read {table} columns: {e}"))?;

    for existing in columns {
        if existing.map_err(|e| format!("Failed to decode column name: {e}"))? == column {
            return Ok(true);
        }
    }

    Ok(false)
}

fn ensure_entities_schema(conn: &rusqlite::Connection) -> Result<(), String> {
    if !column_exists(conn, "entities", "source")? {
        conn.execute("ALTER TABLE entities ADD COLUMN source TEXT", [])
            .map_err(|e| format!("Failed to add entities.source: {e}"))?;
    }

    if !column_exists(conn, "entities", "model_name")? {
        conn.execute("ALTER TABLE entities ADD COLUMN model_name TEXT", [])
            .map_err(|e| format!("Failed to add entities.model_name: {e}"))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::status::{RuntimeCapability, RuntimeState, RuntimeStatus};
    use rusqlite::{params, Connection};
    use std::cell::RefCell;

    // ── Event payload contract ────────────────────────────────────────────────
    // These pin the JSON shape the frontend (lib/nlp.ts) routes on. Asset-scoped
    // jobs MUST carry asset_id so per-asset chips advance; NER completion MUST
    // carry entity_count. Regression guard for the asset_id/entity_count drift.

    #[test]
    fn complete_payload_carries_asset_id_and_entity_count_for_asset_jobs() {
        let payload = NlpCompletePayload {
            item_id: "item-1".to_string(),
            asset_id: Some("asset-9".to_string()),
            job: "ner".to_string(),
            entity_count: Some(7),
        };
        let value = serde_json::to_value(&payload).expect("payload serializes");
        assert_eq!(value["item_id"], "item-1");
        assert_eq!(value["asset_id"], "asset-9");
        assert_eq!(value["job"], "ner");
        assert_eq!(value["entity_count"], 7);
    }

    #[test]
    fn complete_payload_omits_asset_id_and_entity_count_for_item_jobs() {
        let payload = NlpCompletePayload {
            item_id: "item-1".to_string(),
            asset_id: None,
            job: "fts".to_string(),
            entity_count: None,
        };
        let value = serde_json::to_value(&payload).expect("payload serializes");
        let obj = value.as_object().expect("payload is a JSON object");
        assert!(
            !obj.contains_key("asset_id"),
            "item-level complete must omit asset_id, got: {value}"
        );
        assert!(
            !obj.contains_key("entity_count"),
            "non-NER complete must omit entity_count, got: {value}"
        );
    }

    #[test]
    fn progress_payload_carries_asset_id_when_present() {
        let payload = NlpProgressPayload {
            item_id: "item-1".to_string(),
            asset_id: Some("asset-9".to_string()),
            job: "embed".to_string(),
            pct: 100,
        };
        let value = serde_json::to_value(&payload).expect("payload serializes");
        assert_eq!(value["asset_id"], "asset-9");
        assert_eq!(value["pct"], 100);
    }

    #[test]
    fn error_payload_carries_asset_id_when_present() {
        let payload = NlpErrorPayload {
            item_id: "item-1".to_string(),
            asset_id: Some("asset-9".to_string()),
            job: "ner".to_string(),
            error: "boom".to_string(),
        };
        let value = serde_json::to_value(&payload).expect("payload serializes");
        assert_eq!(value["asset_id"], "asset-9");
        assert_eq!(value["error"], "boom");
    }

    #[test]
    fn draining_a_clean_item_ends_the_cycle_and_a_dirty_one_owes_a_follow_up() {
        let pending: Arc<Mutex<HashMap<String, bool>>> = Arc::new(Mutex::new(HashMap::new()));

        // Nothing arrived while the item indexed: the cycle is over and the
        // entry goes, so the next request queues a job of its own.
        pending
            .lock()
            .unwrap()
            .insert("item-clean".to_string(), false);
        assert!(!drain_fts_request(&pending, "item-clean"));
        assert!(!pending.lock().unwrap().contains_key("item-clean"));

        // Requests arrived: one follow-up is owed, and the entry STAYS so
        // everything that arrives while it waits coalesces into it.
        pending
            .lock()
            .unwrap()
            .insert("item-busy".to_string(), true);
        assert!(drain_fts_request(&pending, "item-busy"));
        assert_eq!(
            pending.lock().unwrap().get("item-busy").copied(),
            Some(false),
            "the flag is consumed but the item stays pending"
        );
        // The owed pass covers everything so far: no second follow-up.
        assert!(!drain_fts_request(&pending, "item-busy"));
        assert!(!pending.lock().unwrap().contains_key("item-busy"));

        // An item nobody queued owes nothing.
        assert!(!drain_fts_request(&pending, "item-unknown"));
    }

    #[test]
    fn submit_coalesces_duplicate_fts_jobs_while_pending() {
        let (queue, mut receiver) = NlpQueue::new();

        queue
            .submit(NlpJob::IndexFts {
                item_id: "item-dup".to_string(),
            })
            .expect("first enqueue should succeed");
        queue
            .submit(NlpJob::IndexFts {
                item_id: "item-dup".to_string(),
            })
            .expect("duplicate enqueue should coalesce");

        let first = receiver.try_recv().expect("one FTS job should be queued");
        assert!(matches!(first, NlpJob::IndexFts { ref item_id } if item_id == "item-dup"));
        assert!(
            receiver.try_recv().is_err(),
            "duplicate should not queue a second FTS job"
        );
        assert_eq!(
            queue
                .fts_pending
                .lock()
                .expect("fts pending lock")
                .get("item-dup")
                .copied(),
            Some(true),
            "duplicate enqueue should mark the item for one rerun"
        );
    }

    #[test]
    fn submit_coalesces_duplicate_asset_ner_jobs_while_pending() {
        let (queue, mut receiver) = NlpQueue::new();

        queue
            .submit(NlpJob::ExtractEntitiesForAsset {
                item_id: "item-1".to_string(),
                asset_id: "asset-dup".to_string(),
            })
            .expect("first asset NER enqueue should succeed");
        queue
            .submit(NlpJob::ExtractEntitiesForAsset {
                item_id: "item-1".to_string(),
                asset_id: "asset-dup".to_string(),
            })
            .expect("duplicate asset NER enqueue should coalesce");

        let first = receiver
            .try_recv()
            .expect("one asset NER job should be queued");
        assert!(
            matches!(first, NlpJob::ExtractEntitiesForAsset { ref asset_id, .. } if asset_id == "asset-dup")
        );
        assert!(
            receiver.try_recv().is_err(),
            "duplicate should not queue a second asset NER job"
        );
        assert!(
            queue
                .asset_ner_pending
                .lock()
                .expect("asset ner pending lock")
                .contains("asset-dup"),
            "duplicate asset NER should keep one pending marker"
        );
    }

    #[tokio::test]
    async fn embedding_scheduler_interval_skips_missed_ticks() {
        let interval = embedding_scheduler_interval(Duration::from_millis(5));

        assert_eq!(interval.missed_tick_behavior(), MissedTickBehavior::Skip);
    }

    #[test]
    fn enqueue_embedding_repair_candidates_waits_for_schema() {
        // Before the frontend migrations run there is no queue to admit
        // into: the sweep reports zero and retries next period instead of
        // failing the whole scheduler loop.
        let conn = Connection::open_in_memory().expect("in-memory db should open");
        let candidates = vec![embeddings::AssetEmbeddingCandidate {
            asset_id: "asset-1".to_string(),
            item_id: "item-1".to_string(),
        }];
        let admitted = enqueue_embedding_repair_candidates(&conn, &candidates)
            .expect("repair admit should succeed");
        assert_eq!(admitted, 0, "no schema yet: nothing may be admitted");
    }

    fn run_job_without_events(conn: &Connection, job: &NlpJob) -> Result<(), String> {
        match job {
            NlpJob::IndexFts { item_id } => fts::index_item_from_db(conn, item_id),
            NlpJob::ExtractEntities { .. } => Ok(()),
            NlpJob::ExtractEntitiesForAsset { .. } => Ok(()),
        }
    }

    fn setup_worker_test_db() -> Connection {
        let conn = Connection::open_in_memory().expect("in-memory db should open");

        conn.execute_batch(
            r#"
            CREATE TABLE items (
              id TEXT PRIMARY KEY,
              collection_id TEXT,
              title TEXT NOT NULL,
              metadata TEXT
            );

            CREATE TABLE assets (
              id TEXT PRIMARY KEY,
              item_id TEXT NOT NULL,
              path TEXT NOT NULL,
              type TEXT NOT NULL,
              sort_index INTEGER NOT NULL DEFAULT 0,
              created_at INTEGER NOT NULL
            );

            CREATE TABLE extractions (
              id TEXT PRIMARY KEY,
              asset_id TEXT NOT NULL,
              text_content TEXT,
              created_at INTEGER NOT NULL
            );

            CREATE TABLE transcriptions (
              id TEXT PRIMARY KEY,
              asset_id TEXT NOT NULL,
              text_content TEXT NOT NULL,
              language TEXT,
              duration_ms INTEGER,
              model TEXT NOT NULL,
              segments TEXT,
              confidence REAL,
              created_at INTEGER NOT NULL
            );

            CREATE TABLE entities (
              id TEXT PRIMARY KEY,
              item_id TEXT NOT NULL,
              entity_type TEXT NOT NULL,
              value TEXT NOT NULL,
              start_offset INTEGER NOT NULL,
              end_offset INTEGER NOT NULL,
              confidence REAL NOT NULL,
              source TEXT,
              model_name TEXT,
              created_at INTEGER NOT NULL
            );

            CREATE TABLE triples (
              id TEXT PRIMARY KEY,
              item_id TEXT NOT NULL,
              subject TEXT NOT NULL,
              predicate TEXT NOT NULL,
              object TEXT NOT NULL,
              created_at INTEGER NOT NULL
            );

            "#,
        )
        .expect("nlp worker schema should be created");
        conn.execute_batch(fts::FTS_ITEMS_DDL)
            .expect("FTS5 index creation failed");

        ensure_entities_schema(&conn).expect("entities schema migration should succeed");

        conn
    }

    fn seed_item(conn: &Connection, item_id: &str, asset_id: &str, title: &str, text: &str) {
        conn.execute(
            "INSERT INTO items(id, collection_id, title, metadata) VALUES (?1, ?2, ?3, ?4)",
            params![item_id, "col-1", title, "{}"],
        )
        .expect("item should be inserted");

        conn.execute(
            "INSERT INTO assets(id, item_id, path, type, sort_index, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![asset_id, item_id, "asset.txt", "txt", 0_i64, 1_i64],
        )
        .expect("asset should be inserted");

        conn.execute(
            "INSERT INTO extractions(id, asset_id, text_content, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![format!("ext-{item_id}"), asset_id, text, 2_i64],
        )
        .expect("extraction should be inserted");
    }

    // ── IndexFts integration tests ─────────────────────────────────────────────

    #[test]
    fn index_fts_job_runs_without_extracting_entities() {
        let conn = setup_worker_test_db();
        seed_item(
            &conn,
            "item-enrich",
            "asset-enrich",
            "Acta Colonial",
            "Don Manuel Belgrano creó la Bandera en la ciudad de Buenos Aires.",
        );

        let result = run_job_without_events(
            &conn,
            &NlpJob::IndexFts {
                item_id: "item-enrich".to_string(),
            },
        );
        assert!(result.is_ok(), "IndexFts should succeed");

        // FTS should have indexed the item
        let fts_rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM fts_items", [], |row| row.get(0))
            .expect("fts count should be queryable");
        assert_eq!(fts_rows, 1, "FTS should index the item");

        let entity_rows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM entities WHERE item_id = ?1",
                params!["item-enrich"],
                |row| row.get(0),
            )
            .expect("entity count should be queryable");
        assert_eq!(entity_rows, 0, "test helper should not call remote NER");
    }

    #[test]
    fn index_fts_job_does_not_create_entities() {
        let conn = setup_worker_test_db();
        seed_item(
            &conn,
            "item-partial",
            "asset-partial",
            "Acta Colonial",
            "Don Manuel Belgrano creó la Bandera en la ciudad de Buenos Aires.",
        );

        let _result = run_job_without_events(
            &conn,
            &NlpJob::IndexFts {
                item_id: "item-partial".to_string(),
            },
        );

        // FTS should still have indexed
        let fts_rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM fts_items", [], |row| row.get(0))
            .expect("fts count should be queryable");
        assert_eq!(fts_rows, 1, "FTS should index the item");

        let entity_rows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM entities WHERE item_id = ?1",
                params!["item-partial"],
                |row| row.get(0),
            )
            .expect("entity count should be queryable");
        assert_eq!(entity_rows, 0, "IndexFts must not run NER");
    }

    #[test]
    fn index_fts_job_handles_item_with_transcription_text() {
        let conn = setup_worker_test_db();

        // Create item and asset with extraction + transcription
        conn.execute(
            "INSERT INTO items(id, collection_id, title, metadata) VALUES (?1, ?2, ?3, ?4)",
            params!["item-trans-enrich", "col-1", "Transcription Item", "{}"],
        )
        .expect("item insert");

        conn.execute(
            "INSERT INTO assets(id, item_id, path, type, sort_index, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                "asset-trans-enrich",
                "item-trans-enrich",
                "audio.mp3",
                "audio",
                0_i64,
                1_i64
            ],
        )
        .expect("asset insert");

        // Transcription only
        conn.execute(
            "INSERT INTO transcriptions(id, asset_id, text_content, language, duration_ms, model, segments, confidence, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params!["trans-enrich-1", "asset-trans-enrich", "Don San Martín creó el Ejército.", "es", 5000_i64, "base", "[]", 0.9_f64, 10_i64],
        )
        .expect("transcription insert");

        let result = run_job_without_events(
            &conn,
            &NlpJob::IndexFts {
                item_id: "item-trans-enrich".to_string(),
            },
        );
        assert!(
            result.is_ok(),
            "IndexFts should complete for transcription-only text"
        );

        // FTS should find the transcription text
        let fts_rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM fts_items", [], |row| row.get(0))
            .expect("fts count should be queryable");
        assert_eq!(
            fts_rows, 1,
            "FTS should index the item with transcription text"
        );
    }

    #[test]
    fn nlp_runtime_resolution_bootstraps_before_using_managed_assets() {
        let calls = RefCell::new(Vec::new());
        let expected = PathBuf::from("/tmp/runtime-ready");

        let resolved = managed_runtime_root_for_nlp_with(
            || {
                calls.borrow_mut().push("ensure_ready");
                Ok(RuntimeStatus {
                    state: RuntimeState::Healthy,
                    pack_version: Some("2026.05.0".to_string()),
                    repair_needed: false,
                    repair_available: true,
                    summary: "Runtime listo".to_string(),
                    blocked_capabilities: vec![],
                    details: vec![],
                    guidance: vec![],
                    bootstrap_eligible: false,
                    bootstrap_required: false,
                    blocked_reason: None,
                    active_operation: None,
                })
            },
            || {
                calls.borrow_mut().push("hydrated_root");
                Ok(Some(expected.clone()))
            },
        )
        .expect("managed runtime should resolve");

        assert_eq!(resolved, Some(expected));
        assert_eq!(calls.into_inner(), vec!["ensure_ready", "hydrated_root"]);
    }

    #[test]
    fn nlp_runtime_resolution_returns_none_when_not_healthy_allowing_dev_fallback() {
        let calls = RefCell::new(Vec::new());

        let resolved = managed_runtime_root_for_nlp_with(
            || {
                calls.borrow_mut().push("ensure_ready");
                Ok(RuntimeStatus {
                    state: RuntimeState::BlockedOffline,
                    pack_version: Some("2026.05.0".to_string()),
                    repair_needed: false,
                    repair_available: false,
                    summary: "Bootstrap offline".to_string(),
                    blocked_capabilities: vec![RuntimeCapability::Nlp],
                    details: vec!["offline".to_string()],
                    guidance: vec!["Reintentá".to_string()],
                    bootstrap_eligible: true,
                    bootstrap_required: true,
                    blocked_reason: None,
                    active_operation: None,
                })
            },
            || {
                calls.borrow_mut().push("hydrated_root");
                Ok(Some(PathBuf::from("/tmp/stale-runtime")))
            },
        )
        .expect("non-healthy runtime should not raise transport errors");

        assert_eq!(resolved, None);
        assert_eq!(calls.into_inner(), vec!["ensure_ready"]);
    }

    #[test]
    fn ensure_nlp_runtime_ready_accepts_dev_fallback() {
        // ensure_nlp_runtime_ready should return Ok(()) even when managed runtime is not healthy,
        // because callers fall back to dev paths / system Python.
        let result = managed_runtime_root_for_nlp_with(
            || {
                Ok(RuntimeStatus {
                    state: RuntimeState::BlockedSourceUnavailable,
                    pack_version: Some("2026.05.0".to_string()),
                    repair_needed: false,
                    repair_available: false,
                    summary: "No hay una fuente confiable disponible para bootstrap".to_string(),
                    blocked_capabilities: vec![RuntimeCapability::Nlp],
                    details: vec!["fixture".to_string()],
                    guidance: vec![],
                    bootstrap_eligible: false,
                    bootstrap_required: true,
                    blocked_reason: None,
                    active_operation: None,
                })
            },
            || Ok(None),
        );
        assert!(
            result.is_ok(),
            "ensure_nlp_runtime_ready should accept dev fallback"
        );
        assert_eq!(result.unwrap(), None);
    }

    #[test]
    fn try_init_embed_engine_returns_none_when_openrouter_key_missing() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite should open");
        conn.execute_batch("CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .expect("settings table should be created");

        let result = try_init_embed_engine(&conn);
        assert!(
            result.is_none(),
            "Engine should be None when OpenRouter API key is missing"
        );
    }

    #[test]
    fn try_init_embed_engine_returns_some_when_openrouter_key_exists() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite should open");
        // Pro defaults embeddings to local BGE-M3; the API engine is opt-in, so the
        // api provider must be selected explicitly for this OpenRouter-key scenario.
        conn.execute_batch(
            "CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);\
             INSERT INTO app_settings(key, value) VALUES ('embedding_provider', 'api');\
             INSERT INTO app_settings(key, value) VALUES ('openrouter_api_key', 'sk-test');",
        )
        .expect("settings table should be created");

        let result = try_init_embed_engine(&conn);
        assert!(
            result.is_some(),
            "Engine should be Some when OpenRouter API key exists"
        );
    }

    #[test]
    fn embed_engine_retries_after_key_is_configured() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite should open");
        // Opt into the API embedding provider (Pro defaults to local BGE-M3). With the
        // api provider selected but no key yet, init must fail until the key arrives.
        conn.execute_batch(
            "CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);\
             INSERT INTO app_settings(key, value) VALUES ('embedding_provider', 'api');",
        )
        .expect("settings table should be created");

        let first = try_init_embed_engine(&conn);
        assert!(
            first.is_none(),
            "First init should fail when OpenRouter key is unavailable"
        );

        conn.execute(
            "INSERT INTO app_settings(key, value) VALUES ('openrouter_api_key', 'sk-test')",
            [],
        )
        .expect("setting insert should succeed");

        let second = try_init_embed_engine(&conn);
        assert!(
            second.is_some(),
            "Second init should succeed after OpenRouter key is configured"
        );
    }

    // Lite normalizes `embedding_provider=local` to the API provider (no local
    // ONNX engine in the lean build), so the local-missing-model diagnostics
    // only exist in Pro.
    #[cfg(feature = "local-ml")]
    #[test]
    fn try_init_embed_engine_error_remembers_local_missing_asset_details() {
        let temp = tempfile::tempdir().expect("temp dir should be created");
        let db_path = temp.path().join("entropia.sqlite");
        let conn = Connection::open(&db_path).expect("sqlite file should open");
        conn.execute_batch(
            "CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);\
             INSERT INTO app_settings(key, value) VALUES ('embedding_provider', 'local');",
        )
        .expect("settings table should be created");

        let error = match try_init_embed_engine_result(&conn) {
            Ok(_) => panic!("local provider without required files should fail with diagnostics"),
            Err(error) => error,
        };

        let expected_dir = temp.path().join("models").join("embeddings").join("bge-m3");
        assert!(error.contains("El modelo BGE-M3 local está incompleto"));
        assert!(error.contains(&expected_dir.to_string_lossy().to_string()));
        assert!(error.contains("model.onnx"));
        assert!(error.contains("model.onnx_data"));
        assert!(error.contains("tokenizer.json"));
        assert!(error.contains("Descargalo desde Configuración"));
        assert!(error.contains("proveedor BGE-M3 configurado"));
    }

    #[test]
    fn every_consumer_shares_one_engine_until_settings_change() {
        let _serialized = embeddings::ENGINE_CACHE_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let conn = Connection::open_in_memory().expect("in-memory sqlite should open");
        // Opt into the API provider (Pro defaults to local BGE-M3) to exercise the
        // cache path without needing local model files on disk.
        conn.execute_batch(
            "CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);\
             INSERT INTO app_settings(key, value) VALUES ('embedding_provider', 'api');\
             INSERT INTO app_settings(key, value) VALUES ('openrouter_api_key', 'sk-test');",
        )
        .expect("settings table should be created");
        let (mut batch_error, mut library_error) = (None, None);

        let batch = ensure_embed_engine_for_current_settings(&conn, &mut batch_error)
            .expect("api engine should initialize");
        let library = ensure_embed_engine_for_current_settings(&conn, &mut library_error)
            .expect("api engine should initialize");
        assert_eq!(batch.provider_name(), "api");
        // A local engine is ~2.5 GB: one per consumer multiplied it (R7).
        assert!(
            Arc::ptr_eq(&batch, &library),
            "consumers must share the engine"
        );

        conn.execute(
            "INSERT INTO app_settings(key, value) VALUES ('openrouter_embedding_model', 'custom/model')",
            [],
        )
        .expect("setting insert should succeed");

        let second = ensure_embed_engine_for_current_settings(&conn, &mut batch_error)
            .expect("api engine should reinitialize after model change");

        assert!(
            !Arc::ptr_eq(&batch, &second),
            "embedding engine cache must be invalidated when settings change"
        );
        assert!(batch_error.is_none());
    }

    // Pro-only: in Lite `local` normalizes to API, so there is no invalid
    // local config to switch into.
    #[cfg(feature = "local-ml")]
    #[test]
    fn cached_embed_engine_does_not_use_stale_api_after_switching_to_invalid_local() {
        let _serialized = embeddings::ENGINE_CACHE_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let temp = tempfile::tempdir().expect("temp dir should be created");
        let db_path = temp.path().join("entropia.sqlite");
        let conn = Connection::open(&db_path).expect("sqlite file should open");
        // Start on the opt-in API provider (Pro defaults to local BGE-M3), then switch
        // to an invalid local config and assert the stale API engine is not reused.
        conn.execute_batch(
            "CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);\
             INSERT INTO app_settings(key, value) VALUES ('embedding_provider', 'api');\
             INSERT INTO app_settings(key, value) VALUES ('openrouter_api_key', 'sk-test');",
        )
        .expect("settings table should be created");
        let mut last_error = None;

        let first = ensure_embed_engine_for_current_settings(&conn, &mut last_error)
            .expect("api engine should initialize");
        assert_eq!(first.provider_name(), "api");

        conn.execute(
            "INSERT OR REPLACE INTO app_settings(key, value) VALUES ('embedding_provider', 'local')",
            [],
        )
        .expect("provider update should succeed");

        let switched = ensure_embed_engine_for_current_settings(&conn, &mut last_error);

        assert!(
            switched.is_none(),
            "invalid local settings must not silently keep using stale API engine"
        );
        let error = last_error.expect("local init error should be recorded");
        assert!(error.contains("El modelo BGE-M3 local está incompleto"));
    }
}
