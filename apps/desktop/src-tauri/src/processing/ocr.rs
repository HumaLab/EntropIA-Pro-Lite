//! OCR engine behind the batch queue (plan-lote.md §3.2, §8).
//!
//! Each page is computed and checkpointed independently. Only a complete,
//! validated manifest is published to canonical extraction/layout rows.
//! Restarting reuses compatible checksummed pages without another engine call.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use super::scheduler::{ClaimedTask, ExecCtx, ExecOutput, ExecResult, Executor, StopFlag};
use crate::db::open::open_archive_connection;
use crate::derived_source::SourceStamp;
use crate::ocr;

/// Whole-asset OCR result in plain data. Checkpoint-serializable: no
/// Pro-only types cross this boundary, only opaque layout JSON strings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrComputeOutput {
    pub text: String,
    pub method: String,
    /// `"text"` or `"no_text"` — an empty success is final, never requeued.
    pub outcome: String,
    pub regions_json: Option<String>,
    pub blocks_json: Option<String>,
    pub layout_model: String,
    pub image_width: u32,
    pub image_height: u32,
    pub provider: String,
    pub page_count: i64,
    /// Engine of each page of a PDF, in page order (`native`, `glm_ocr`...),
    /// for the asset's process history. Empty for one image.
    #[serde(default)]
    pub page_methods: Vec<String>,
    /// The file this result was computed from: its `assets.path` and the hash
    /// of its bytes at the moment the engine's input was read. It is part of
    /// the checkpointed unit, so a result resumed by a later attempt keeps the
    /// stamp of the read that produced it. `None` when the origin is unknown
    /// (a checkpoint written before the stamp existed).
    #[serde(default)]
    pub source: Option<SourceStamp>,
    /// OCRL recognition profile (`v5_latin`, `v6_tiny`) of a page the light
    /// engine read; empty when no light engine ran.
    #[serde(default)]
    pub rec_profile: String,
}

impl OcrComputeOutput {
    /// This result, stamped with the file its input was read from.
    fn read_from(mut self, source: &SourceStamp) -> Self {
        self.source = Some(source.clone());
        self
    }
}

/// One page served from the PDF's text layer, without running an engine: the
/// shape the batch path publishes for a usable layer, and the shape the
/// import path stores at once (S4). One builder so the two can never drift.
pub(crate) fn native_page_output(text: String, source: SourceStamp) -> OcrComputeOutput {
    OcrComputeOutput {
        text,
        method: "native".to_string(),
        outcome: "text".to_string(),
        regions_json: None,
        blocks_json: None,
        layout_model: String::new(),
        image_width: 0,
        image_height: 0,
        provider: "native".to_string(),
        page_count: 1,
        page_methods: Vec::new(),
        source: Some(source),
        rec_profile: String::new(),
    }
}

/// Writes extraction/layout rows for one asset. Runs INSIDE the commit
/// transaction (ambient, never begins its own) so canonical rows and the
/// task receipt confirm together. Mirrors the worker's atomic path exactly:
///
/// - deterministic `ext-{asset}` / `lay-{asset}` UPSERTs (UPDATE-only, no
///   sync tombstones),
/// - layout replaced or deleted to match the output,
/// - OCR-correction state invalidated with the new text.
pub fn publish_ocr_output(
    conn: &Connection,
    asset_id: &str,
    output: &OcrComputeOutput,
) -> Result<(), String> {
    ocr::save_extraction_row(
        conn,
        asset_id,
        &output.text,
        &output.method,
        output.source.as_ref(),
    )?;
    crate::asset_history::record_best_effort(conn, &ocr_history_event(asset_id, output));
    match (&output.regions_json, &output.blocks_json) {
        (Some(regions), Some(blocks)) => ocr::save_layout_rows(
            conn,
            asset_id,
            regions,
            blocks,
            &output.layout_model,
            output.image_width,
            output.image_height,
            output.source.as_ref(),
        )?,
        _ => ocr::delete_layout(conn, asset_id)?,
    }
    crate::llm::ocr_correction::clear_asset_state(conn, asset_id)?;
    Ok(())
}

/// The method `scripts/glm_ocr_local.py` reports.
const LOCAL_GLM_METHOD: &str = "glm_ocr_local";

/// The history row of a published OCR: which engine and model read the
/// asset, with the per-page engines of a PDF.
pub(crate) fn ocr_history_event(
    asset_id: &str,
    output: &OcrComputeOutput,
) -> crate::asset_history::ProcessEvent {
    use crate::asset_history::{ProcessEvent, PROCESS_OCR};
    // Local GLM-OCR runs inside the PaddleOCR-VL pipeline and reports
    // `provider: paddle`; its method is the only mark it leaves.
    let is_local_glm = |method: &str| method == LOCAL_GLM_METHOD;
    let uses_local_glm =
        is_local_glm(&output.method) || output.page_methods.iter().any(|m| is_local_glm(m));
    let uses_glm = output.provider == "glm"
        || output
            .page_methods
            .iter()
            .any(|m| m.contains("glm") && !is_local_glm(m));
    let all_native = output.method == "native";
    let mut event = if all_native {
        ProcessEvent::new(asset_id, PROCESS_OCR, "pdfium (capa de texto del PDF)")
    } else if uses_local_glm && !uses_glm {
        ProcessEvent::new(asset_id, PROCESS_OCR, "GLM-OCR (local, llama-server)").model("GLM-OCR")
    } else if uses_glm {
        ProcessEvent::new(asset_id, PROCESS_OCR, "GLM-OCR API (z.ai layout_parsing)")
            .tool_version("paas/v4")
            .model(crate::ocr::glm_ocr::GLM_OCR_MODEL_ID)
    } else {
        ProcessEvent::new(asset_id, PROCESS_OCR, "PaddleOCR (local)").model(
            if output.layout_model.is_empty() {
                output.method.clone()
            } else {
                output.layout_model.clone()
            },
        )
    };
    if (uses_glm || uses_local_glm) && !output.layout_model.is_empty() {
        event = event.model_version(output.layout_model.clone());
    }
    let mut params = serde_json::json!({
        "method": output.method,
        "provider": output.provider,
        "outcome": output.outcome,
        "pageCount": output.page_count,
        "textCharacters": output.text.chars().count(),
        "layout": output.blocks_json.is_some(),
    });
    if !output.page_methods.is_empty() {
        params["pageMethods"] = serde_json::json!(output.page_methods);
    }
    if !output.rec_profile.is_empty() {
        params["recProfile"] = serde_json::json!(output.rec_profile);
    }
    event.params(params).output_text(&output.text)
}

/// Resolves the OCR mode a new batch pins for its tasks. A batch that asked
/// for OCRL (`ocr_local_light`) reads with it whatever the OCRH setting says.
/// Otherwise the setting decides: `glm_ocr`/`auto` → high (auto tries GLM
/// first and falls back, exactly like the previous worker); `local` → high
/// when the batch asked for local OCRH (`ocr_local_high`), else OCRL in Pro
/// and `light`, the remote GLM-OCR, in Lite. Frozen at admission — a later
/// settings change does not rewrite running batches.
pub(crate) fn resolve_batch_ocr_mode(
    conn: &Connection,
    ops: &super::repository::BatchOperations,
) -> String {
    if ops.ocr_local_light {
        return ocrl_mode(conn);
    }
    let mode: String = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = 'ocrh_mode'",
            [],
            |row| row.get(0),
        )
        .unwrap_or_else(|_| "local".to_string());
    match mode.to_lowercase().as_str() {
        "glm_ocr" | "high" | "auto" => "high".to_string(),
        _ if ops.ocr_local_high => "high".to_string(),
        _ if cfg!(feature = "local-ml") => ocrl_mode(conn),
        _ => "light".to_string(),
    }
}

/// The mode of the engine the user chose for OCRL. In Lite that is always the
/// shared engine: `light` there would send the pages to GLM-OCR.
fn ocrl_mode(conn: &Connection) -> String {
    use ocr::shared_engine::OcrlEngine;
    match OcrlEngine::chosen(conn) {
        OcrlEngine::Tiny => OCR_TINY_MODE,
        OcrlEngine::V5Latin => "light",
    }
    .to_string()
}

/// The mode and the contract of the shared OCRL engine, for the document
/// button and for batches. Whether a task reads past a PDF's text layer is not
/// part of it: the requests linked to the task say so, as for every engine
/// (`repository::ocr_task_includes_native`).
pub(crate) const OCR_TINY_MODE: &str = "v6_tiny";
pub(crate) const OCR_TINY_CONTRACT: &str = "ocr:v6_tiny";

/// Error code of a task that waits for the shared engine's package. Apart from
/// `configuration_required_ocr`, so that saving a cloud key does not wake it
/// and installing the package wakes nothing else.
pub(crate) const OCRL_PACKAGE_REQUIRED_CODE: &str = "configuration_required_ocrl";

fn ocr_unit(
    ctx: &ExecCtx,
    task: &ClaimedTask,
    key: &str,
    include_native: bool,
    compute: impl FnOnce() -> Result<OcrComputeOutput, String>,
) -> Result<OcrComputeOutput, String> {
    if task.contract_hash != OCR_TINY_CONTRACT {
        return ctx.unit(task, key, compute);
    }
    // Pre-layout Tiny checkpoints (and their text) aren't reusable, nor is a
    // text layer once somebody asked to read past it. Write to the same unit
    // key so the queue still counts one checkpoint per page.
    if let Some(saved) = ctx.saved_unit::<OcrComputeOutput>(task, key)? {
        if saved.layout_model == ocr::V4_LAYOUT_MODEL
            || (saved.method == "native" && !include_native)
        {
            return Ok(saved);
        }
    }
    let output = compute()?;
    ctx.store_unit(task, key, &output)?;
    Ok(output)
}

pub(crate) fn ocr_task_contract(mode: &str) -> String {
    format!("ocr:{mode}")
}

/// Maps engine failures to the queue's retry vocabulary. Transient transport
/// and provider overload retry with backoff; missing credentials or models
/// park as configuration (a human fixes settings, then resumes); corrupt or
/// unreadable inputs fail terminally with their cause preserved.
pub(crate) fn map_ocr_error(error: &str) -> ExecOutput {
    for prefix in ["timeout:", "connection:", "rate_limited:", "provider_5xx:"] {
        if error.starts_with(prefix) {
            return ExecOutput::Retryable {
                code: prefix.trim_end_matches(':').to_string(),
                message: error.to_string(),
            };
        }
    }
    if error.starts_with("configuration:") {
        return ExecOutput::Blocked {
            code: "configuration_required_ocr".to_string(),
            message: error.to_string(),
        };
    }
    if error.contains("Failed to read") || error.contains("no such file") {
        return ExecOutput::Fatal {
            code: "file_missing".to_string(),
            message: error.to_string(),
        };
    }
    ExecOutput::Fatal {
        code: "ocr_failed".to_string(),
        message: error.to_string(),
    }
}

/// [`map_ocr_error`] for one task: the shared engine has no key to configure,
/// so what it lacks is always its package.
fn map_task_ocr_error(contract_hash: &str, error: &str) -> ExecOutput {
    match map_ocr_error(error) {
        ExecOutput::Blocked { message, .. } if contract_hash == OCR_TINY_CONTRACT => {
            ExecOutput::Blocked {
                code: OCRL_PACKAGE_REQUIRED_CODE.to_string(),
                message,
            }
        }
        output => output,
    }
}

/// One page of a PDF: its text layer when it is good enough and nobody asked
/// to read past it (#250), else what `engine` reads.
fn read_pdf_page(
    page: &[u8],
    source: &SourceStamp,
    include_native: bool,
    engine: impl FnOnce() -> Result<OcrComputeOutput, String>,
) -> Result<OcrComputeOutput, String> {
    if !include_native {
        if let Ok(text) = ocr::pdf::extract_pdf_text(page) {
            if ocr::pdf::is_quality_text(&text) {
                return Ok(native_page_output(text, source.clone()));
            }
        }
    }
    engine()
}

#[cfg(feature = "paddle-ocr")]
struct LocalEngines {
    provider: std::sync::Arc<dyn ocr::provider::OcrProvider>,
    paddle_vl: Mutex<Option<ocr::paddle_vl::PaddleVlEngine>>,
}

/// Queue-owned OCR executor. Local engines initialize lazily on first local
/// use and are reused afterwards — a remote-only batch never pays for (or
/// fails on) Paddle initialization, unlike the retired worker which blocked
/// every job behind it.
pub struct OcrExecutor {
    app: AppHandle,
    db_path: PathBuf,
    #[cfg(feature = "paddle-ocr")]
    local: Mutex<Option<LocalEngines>>,
    windows: Mutex<PdfWindows>,
}

/// Pages per GLM-OCR window request. The API reference says 30 pages, the
/// guide 100; a real request (2026-11-30) read 100 pages in one call.
const PAGES_PER_WINDOW: usize = crate::ocr::MAX_GLM_PDF_PAGE_COUNT;

/// How long a page read by a window, or marked to be read on its own, waits
/// for its own task before the entry is dropped (a cancelled task never
/// consumes it).
const WINDOW_ENTRY_TTL: Duration = Duration::from_secs(60 * 60);

/// Pages of an imported PDF read together through the container PDF, one
/// GLM-OCR request per window. The task of the first page that needs the
/// engine reads its window; every other page of the window keeps its own
/// task and picks up its own result here, so each page's text and layout
/// still land in that page's asset.
#[derive(Default)]
struct PdfWindows {
    /// Results waiting for their page's task, by (asset, task contract).
    ready: HashMap<(String, String), (Instant, OcrComputeOutput)>,
    /// Pages that are read on their own request: their window failed, it
    /// returned no text blocks for them, or they had no window to share.
    alone: HashMap<(String, String), Instant>,
}

impl PdfWindows {
    fn prune(&mut self, now: Instant) {
        self.ready
            .retain(|_, (at, _)| now.duration_since(*at) < WINDOW_ENTRY_TTL);
        self.alone
            .retain(|_, at| now.duration_since(*at) < WINDOW_ENTRY_TTL);
    }
}

/// One page of an imported PDF whose OCR is queued.
#[derive(Debug, Clone, PartialEq)]
struct QueuedPage {
    asset_id: String,
    task_id: String,
    stored_path: String,
    /// The page of the container PDF this asset was split from.
    page: u32,
}

/// The container page an asset's file was split from, when the file is still
/// the one the import wrote (`{prefix}_page_{n}.pdf`) and agrees with the
/// asset's `page_number`. An edited page (`_page_{n}_v2.pdf`, or an image)
/// no longer matches the container page and is `None`.
fn original_split_page(stored_path: &str, page_number: Option<i64>) -> Option<u32> {
    let path = std::path::Path::new(stored_path);
    let is_pdf = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"));
    if !is_pdf {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    let (_, number) = stem.rsplit_once("_page_")?;
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let page: u32 = number.parse().ok()?;
    (page >= 1 && page_number == Some(i64::from(page))).then_some(page)
}

/// The container of `asset_id` and its original split pages whose OCR is
/// queued under `contract`, `asset_id` included when it is one of them.
fn queued_window_pages(
    conn: &Connection,
    asset_id: &str,
    contract: &str,
) -> Result<Option<(String, String, Vec<QueuedPage>)>, String> {
    let parent: Option<(String, String)> = conn
        .query_row(
            // A GLM window uploads the entire container, not just the range.
            // While a page waits for the shared engine, or is being read by it,
            // its container stays here; a finished one no longer holds it.
            "SELECT p.id, p.path FROM assets c JOIN assets p ON p.id = c.parent_asset_id
             WHERE c.id = ?1 AND NOT EXISTS (
                 SELECT 1 FROM assets sibling
                 JOIN processing_tasks t ON t.asset_id_snapshot = sibling.id
                 WHERE sibling.parent_asset_id = p.id AND t.kind = 'ocr' AND t.contract_hash = ?2
                   AND t.state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled')
             )",
            rusqlite::params![asset_id, OCR_TINY_CONTRACT],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(other),
        })
        .map_err(|e| format!("Failed to read the page's PDF: {e}"))?;
    let Some((parent_id, parent_path)) = parent else {
        return Ok(None);
    };
    let mut statement = conn
        .prepare(
            "SELECT a.id, MIN(t.id), a.path, a.page_number FROM assets a
             JOIN processing_tasks t ON t.asset_id_snapshot = a.id
             WHERE a.parent_asset_id = ?1 AND t.kind = 'ocr' AND t.contract_hash = ?2
               AND t.state IN ('pending', 'running', 'retry_wait')
             GROUP BY a.id
             ORDER BY a.page_number",
        )
        .map_err(|e| e.to_string())?;
    let rows = statement
        .query_map(rusqlite::params![parent_id, contract], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<i64>>(3)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut pages = Vec::new();
    for row in rows {
        let (asset_id, task_id, stored_path, page_number) = row.map_err(|e| e.to_string())?;
        if let Some(page) = original_split_page(&stored_path, page_number) {
            pages.push(QueuedPage {
                asset_id,
                task_id,
                stored_path,
                page,
            });
        }
    }
    Ok(Some((parent_id, parent_path, pages)))
}

/// One output per page of a window; a page without text blocks is `None`.
type WindowPages = Result<Vec<Option<OcrComputeOutput>>, String>;

/// What the window step needs from the outside world, injected so the
/// planning and the cache can be tested without files or a provider.
struct WindowIo<'a> {
    /// Reads a stored asset path.
    read_file: &'a dyn Fn(&str) -> Result<Vec<u8>, String>,
    /// Whether a queued page is served by its text layer (its own task did
    /// not ask for the engine's reading of native text).
    served_natively: &'a dyn Fn(&QueuedPage, &[u8]) -> bool,
    /// Pages of the container PDF in one window, one output per page; a page
    /// without text blocks is `None`.
    read_window: &'a dyn Fn(&[u8], u32, u32) -> WindowPages,
}

/// This page's result from a window of the container PDF, or `None` when it
/// is read on its own request (the caller's path, unchanged). Holds the
/// window lock while a window is read, so a sibling page that runs at the
/// same time waits for the result instead of paying for its own request.
fn windowed_page(
    conn: &Connection,
    windows: &Mutex<PdfWindows>,
    asset_id: &str,
    contract: &str,
    io: &WindowIo<'_>,
) -> Option<OcrComputeOutput> {
    let key = (asset_id.to_string(), contract.to_string());
    let mut state = windows.lock().ok()?;
    state.prune(Instant::now());
    if let Some((_, output)) = state.ready.remove(&key) {
        return Some(output);
    }
    if state.alone.contains_key(&key) {
        return None;
    }
    let read_alone = |state: &mut PdfWindows| {
        state.alone.insert(key.clone(), Instant::now());
        None
    };
    let (_, parent_path, queued) = match queued_window_pages(conn, asset_id, contract) {
        Ok(Some(found)) => found,
        Ok(None) => return None,
        Err(error) => {
            log::warn!(target: "processing", "OCR window lookup failed for {asset_id}: {error}");
            return read_alone(&mut state);
        }
    };
    let Some(this) = queued.iter().find(|page| page.asset_id == asset_id) else {
        // Not an original split page (edited), or not queued under this
        // contract: it is read on its own.
        return read_alone(&mut state);
    };
    let this_page = this.page;
    // Pages that still need the engine: not waiting in the cache, not read
    // alone, and not served by their text layer.
    let needing: Vec<&QueuedPage> = queued
        .iter()
        .filter(|page| {
            let page_key = (page.asset_id.clone(), contract.to_string());
            if page.asset_id == asset_id {
                return true;
            }
            if state.ready.contains_key(&page_key) || state.alone.contains_key(&page_key) {
                return false;
            }
            match (io.read_file)(&page.stored_path) {
                Ok(bytes) => !(io.served_natively)(page, &bytes),
                Err(_) => false,
            }
        })
        .collect();
    let container = match (io.read_file)(&parent_path) {
        Ok(bytes) => bytes,
        Err(error) => {
            log::warn!(target: "processing", "OCR window: container unreadable for {asset_id}: {error}");
            return read_alone(&mut state);
        }
    };
    let total = match crate::ocr::pdf::pdf_page_count(&container) {
        Ok(total) => total,
        Err(error) => {
            log::warn!(target: "processing", "OCR window: container unreadable for {asset_id}: {error}");
            return read_alone(&mut state);
        }
    };
    let needing_numbers: Vec<i64> = needing.iter().map(|page| i64::from(page.page)).collect();
    // Every page that does not need the engine stops a window: a window
    // holds only consecutive pages queued under this contract.
    let stops: Vec<i64> = (1..=total as i64)
        .filter(|page| !needing_numbers.contains(page))
        .collect();
    let window = crate::bibliography::selective_ocr::plan_pdf_windows(
        &needing_numbers,
        &stops,
        total,
        PAGES_PER_WINDOW,
    )
    .into_iter()
    .find(|(first, last)| (*first..=*last).contains(&this_page));
    let Some((first, last)) = window.filter(|(first, last)| last > first) else {
        return read_alone(&mut state);
    };
    match (io.read_window)(&container, first, last) {
        Ok(outputs) => {
            let mut own = None;
            for page in needing
                .iter()
                .filter(|page| (first..=last).contains(&page.page))
            {
                let page_key = (page.asset_id.clone(), contract.to_string());
                let output = outputs.get((page.page - first) as usize).cloned().flatten();
                match output {
                    Some(output) if page.asset_id == asset_id => own = Some(output),
                    Some(output) => {
                        state.ready.insert(page_key, (Instant::now(), output));
                    }
                    None => {
                        state.alone.insert(page_key, Instant::now());
                    }
                }
            }
            if own.is_none() {
                state.alone.insert(key.clone(), Instant::now());
            }
            own
        }
        Err(error) => {
            log::warn!(
                target: "processing",
                "GLM-OCR window {first}-{last} failed for {asset_id}; its pages are read one by one: {error}"
            );
            for page in needing
                .iter()
                .filter(|page| (first..=last).contains(&page.page))
            {
                state.alone.insert(
                    (page.asset_id.clone(), contract.to_string()),
                    Instant::now(),
                );
            }
            None
        }
    }
}

/// Whether a high OCR task goes to the remote GLM-OCR API in Pro: explicit
/// GLM goes remote; auto goes remote when a key is set (and falls back to
/// local on failure); local stays local.
#[cfg(feature = "paddle-ocr")]
fn pro_uses_remote_glm(requested_high: bool, ocrh_mode: &str, api_key: &str) -> bool {
    requested_high
        && (ocrh_mode == ocr::OCRH_MODE_GLM_OCR
            || (ocrh_mode == ocr::OCRH_MODE_AUTO && !api_key.is_empty()))
}

impl OcrExecutor {
    pub fn new(app: AppHandle, db_path: PathBuf) -> Self {
        Self {
            app,
            db_path,
            #[cfg(feature = "paddle-ocr")]
            local: Mutex::new(None),
            windows: Mutex::new(PdfWindows::default()),
        }
    }

    /// The GLM-OCR key when this task's pages go to the remote API.
    fn remote_glm_key(&self, conn: &Connection, task: &ClaimedTask) -> Option<String> {
        let api_key = ocr::get_glm_ocr_api_key(conn);
        if api_key.is_empty() {
            return None;
        }
        #[cfg(feature = "paddle-ocr")]
        {
            let requested_high = task.contract_hash == ocr_task_contract("high");
            if !pro_uses_remote_glm(requested_high, &ocr::get_ocrh_mode(conn), &api_key) {
                return None;
            }
        }
        #[cfg(not(feature = "paddle-ocr"))]
        let _ = task;
        Some(api_key)
    }

    /// This single-page PDF asset's result from a window of its container,
    /// when it goes to remote GLM-OCR and shares a window with other queued
    /// pages; `None` reads it on its own request, as before.
    fn window_result(&self, task: &ClaimedTask) -> Option<OcrComputeOutput> {
        if task.contract_hash == OCR_TINY_CONTRACT {
            return None;
        }
        let conn = self.settings_conn().ok()?;
        let api_key = self.remote_glm_key(&conn, task)?;
        let read_file = |stored: &str| -> Result<Vec<u8>, String> {
            let path = crate::path_utils::resolve_asset_path_at_boundary(stored, &self.app)?;
            std::fs::read(&path).map_err(|e| format!("Failed to read {path}: {e}"))
        };
        let served_natively = |page: &QueuedPage, bytes: &[u8]| {
            let wants_engine =
                super::repository::ocr_task_includes_native(&conn, &page.task_id).unwrap_or(true);
            !wants_engine
                && crate::ocr::pdf::extract_pdf_text(bytes)
                    .is_ok_and(|text| crate::ocr::pdf::is_quality_text(&text))
        };
        let client = ocr::glm_ocr::GlmOcrClient::new(api_key);
        let read_window = |bytes: &[u8], first: u32, last: u32| {
            ocr::emit_progress(&self.app, &task.asset_id, 55, "submitting_glm_ocr");
            let pages = tauri::async_runtime::block_on(ocr::glm_recognize_pdf_window(
                &client,
                bytes,
                first,
                last,
                "pdf_glm_ocr",
            ))?;
            pages
                .into_iter()
                .map(|page| {
                    page.map(|output| to_compute_output(output, "glm", &[], "pdf", 1, None))
                        .transpose()
                })
                .collect::<Result<Vec<_>, String>>()
        };
        let io = WindowIo {
            read_file: &read_file,
            served_natively: &served_natively,
            read_window: &read_window,
        };
        let output = windowed_page(
            &conn,
            &self.windows,
            &task.asset_id,
            &task.contract_hash,
            &io,
        );
        if output.is_some() {
            crate::app_logs::info(
                &self.app,
                "ocr",
                format!("OCR por tramo: asset_id={}", task.asset_id),
            );
        }
        output
    }

    fn settings_conn(&self) -> Result<Connection, String> {
        open_archive_connection(&self.db_path)
    }

    fn read_asset(&self, asset_id: &str) -> Result<(String, String), String> {
        let conn = self.settings_conn()?;
        conn.query_row(
            "SELECT path, type FROM assets WHERE id = ?1",
            [asset_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .map_err(|e| format!("Failed to read asset {asset_id}: {e}"))
    }

    fn page_count(&self, asset_type: &str, bytes: &[u8]) -> i64 {
        if asset_type != "pdf" || !bytes.starts_with(b"%PDF-") {
            return 1;
        }
        // Best effort: progress granularity only, never eligibility.
        crate::ocr::pdf::pdf_page_count(bytes).unwrap_or(1).max(1) as i64
    }
}

impl Executor for OcrExecutor {
    fn kinds(&self) -> &[&str] {
        &["ocr"]
    }

    fn run(&self, ctx: &ExecCtx, task: &ClaimedTask, stop: &StopFlag) -> ExecResult {
        let started = std::time::Instant::now();
        let tiny = task.contract_hash == OCR_TINY_CONTRACT;
        let mode = if tiny {
            OCR_TINY_MODE
        } else if task.contract_hash == ocr_task_contract("high") {
            "high"
        } else {
            "light"
        };
        crate::app_logs::info(
            &self.app,
            "ocr",
            format!("OCR iniciado: asset_id={}, modo={mode}", task.asset_id),
        );
        let computed = (|| -> Result<OcrComputeOutput, String> {
            let (stored_path, asset_type) = self.read_asset(&task.asset_id)?;
            let asset_path =
                crate::path_utils::resolve_asset_path_at_boundary(&stored_path, &self.app)?;
            let (bytes, source) = read_asset_bytes(&stored_path, &asset_path, &asset_type)?;
            let children: i64 = self
                .settings_conn()?
                .query_row(
                    "SELECT COUNT(*) FROM assets WHERE parent_asset_id=?1",
                    [&task.asset_id],
                    |row| row.get(0),
                )
                .map_err(|e| e.to_string())?;
            if children > 0 {
                return Err("pdf_parent_with_pages: this PDF was imported with per-page assets; run OCR on each page instead of the parent".to_string());
            }
            // A request that included native text, or one the person made on
            // the document, wants the engine's reading, not the text layer
            // back (#250).
            let include_native =
                super::repository::ocr_task_includes_native(&self.settings_conn()?, &task.task_id)?;
            // OCRL requires every verified model even when resuming a task. A
            // PDF its text layer may serve whole loads them on first need.
            if tiny && (include_native || asset_type != "pdf") {
                ocr::shared_engine::ensure_loaded(&self.db_path)?;
            }
            let compute = |asset_type: &str, bytes: &[u8]| {
                if !tiny {
                    return self.compute(task, asset_type, bytes);
                }
                ocr::emit_progress(&self.app, &task.asset_id, 50, "ocr_inference");
                let output = recognize_tiny(asset_type, bytes, |image| {
                    ocr::shared_engine::read_page(&self.db_path, image)
                })?;
                ocr::emit_progress(&self.app, &task.asset_id, 100, "done");
                Ok(output)
            };
            if asset_type != "pdf" {
                ctx.progress_total(task, 1)?;
                if stop.stopped() {
                    return Err("stopped".to_string());
                }
                // The stamp is stored inside the unit: an attempt that resumes
                // from the checkpoint publishes the stamp of the read that
                // produced the result, not of its own.
                return ocr_unit(ctx, task, "image", include_native, || {
                    compute(&asset_type, &bytes).map(|output| output.read_from(&source))
                });
            }
            if tiny {
                let _ = ocr::pdf::ensure_pdfium_path_with_hydrated_runtime(&self.app);
            }
            let pages = crate::ocr::pdf::split_pdf_to_single_page_bytes(&bytes)?;
            // A one-page PDF may be a page of an imported PDF, read together
            // with its queued sibling pages through the container.
            let single_page = pages.len() == 1;
            ctx.progress_total(task, pages.len() as i64)?;
            let mut outputs = Vec::with_capacity(pages.len());
            for (number, page) in pages {
                if stop.stopped() {
                    return Err("stopped".to_string());
                }
                let key = format!("page:{number}");
                let output = ocr_unit(ctx, task, &key, include_native, || {
                    read_pdf_page(&page, &source, include_native, || {
                        if single_page {
                            if let Some(output) = self.window_result(task) {
                                return Ok(output.read_from(&source));
                            }
                        }
                        compute("pdf", &page).map(|output| output.read_from(&source))
                    })
                })?;
                outputs.push(output);
            }
            merge_pages(outputs)
        })();
        let seconds = started.elapsed().as_secs_f32();
        match computed {
            Ok(output) => {
                // R17: a 14-minute PaddleOCR-VL run on CPU left no trace at all.
                crate::app_logs::info(
                    &self.app,
                    "ocr",
                    format!(
                        "OCR terminado: asset_id={}, método={}, páginas={}, caracteres={}, duración={seconds:.1}s",
                        task.asset_id,
                        output.method,
                        output.page_count,
                        output.text.chars().count(),
                    ),
                );
                let outcome = output.outcome.clone();
                ExecResult {
                    checkpoints: Vec::new(),
                    progress_total: Some(output.page_count),
                    engine_output: Some(super::scheduler::EngineOutput::Ocr(output)),
                    output: ExecOutput::Success {
                        outcome,
                        receipt: "{}".to_string(),
                    },
                }
            }
            Err(error) => {
                if error == "stopped" {
                    crate::app_logs::info(
                        &self.app,
                        "ocr",
                        format!(
                            "OCR detenido: asset_id={}, tras {seconds:.1}s",
                            task.asset_id
                        ),
                    );
                } else {
                    crate::app_logs::warn(
                        &self.app,
                        "ocr",
                        format!(
                            "OCR falló: asset_id={}, tras {seconds:.1}s: {error}",
                            task.asset_id
                        ),
                    );
                }
                ExecResult {
                    checkpoints: Vec::new(),
                    progress_total: None,
                    engine_output: None,
                    output: if error == "stopped" {
                        ExecOutput::Stopped
                    } else {
                        map_task_ocr_error(&task.contract_hash, &error)
                    },
                }
            }
        }
    }
}

/// Reads an asset file for the OCR engines: an image comes back upright, a
/// PDF as it is on disk. The orientation is applied here, once, so no engine
/// downstream has to know about the tag.
///
/// `raw` is the file as it is on disk; a hash that identifies the source file
/// is taken over it, before the orientation.
///
/// The second value is the stamp of that file: `stored_path` is the
/// `assets.path` the file was found under.
fn read_asset_bytes(
    stored_path: &str,
    asset_path: &str,
    asset_type: &str,
) -> Result<(Vec<u8>, SourceStamp), String> {
    let raw = std::fs::read(asset_path).map_err(|e| format!("Failed to read {asset_path}: {e}"))?;
    let source = SourceStamp::of(stored_path, &raw);
    Ok((
        crate::image_orient::upright_asset_bytes(asset_type, raw)?,
        source,
    ))
}

/// The file every page was read from, or `None` when they do not agree (a
/// page resumed from a checkpoint of another read) or one of them has no stamp:
/// a text put together from two files has no single origin.
fn common_source(pages: &[OcrComputeOutput]) -> Option<SourceStamp> {
    let first = pages.first()?.source.as_ref()?;
    pages
        .iter()
        .all(|page| page.source.as_ref() == Some(first))
        .then(|| first.clone())
}

fn merge_pages(pages: Vec<OcrComputeOutput>) -> Result<OcrComputeOutput, String> {
    let count = pages.len() as i64;
    // "pdf_ocr" only when some page actually went through an OCR engine; a PDF
    // served entirely by its text layer is reported as "native".
    let all_native = !pages.is_empty() && pages.iter().all(|page| page.method == "native");
    let mut merged = OcrComputeOutput {
        text: String::new(),
        method: if all_native { "native" } else { "pdf_ocr" }.to_string(),
        outcome: "no_text".to_string(),
        regions_json: None,
        blocks_json: None,
        layout_model: String::new(),
        image_width: 0,
        image_height: 0,
        provider: String::new(),
        page_count: count,
        page_methods: Vec::new(),
        source: common_source(&pages),
        rec_profile: String::new(),
    };
    let mut regions = Vec::<serde_json::Value>::new();
    let mut blocks = Vec::<serde_json::Value>::new();
    for (index, page) in pages.into_iter().enumerate() {
        if index > 0 {
            merged.text.push_str("\n\n");
        }
        merged.text.push_str(&page.text);
        merged.page_methods.push(page.method.clone());
        merged.image_width = merged.image_width.max(page.image_width);
        merged.image_height = merged.image_height.max(page.image_height);
        // A page served by its text layer has no layout. It must not leave the
        // shared engine's blocks without the model their labels belong to.
        if !page.layout_model.is_empty()
            || merged.rec_profile != ocr::paddle::RecProfile::V6Tiny.id()
        {
            merged.layout_model = page.layout_model;
        }
        merged.provider = page.provider;
        if merged.rec_profile.is_empty() {
            merged.rec_profile = page.rec_profile;
        }
        for (json, target) in [
            (page.regions_json, &mut regions),
            (page.blocks_json, &mut blocks),
        ] {
            if let Some(json) = json {
                let values: Vec<serde_json::Value> =
                    serde_json::from_str(&json).map_err(|e| e.to_string())?;
                for mut value in values {
                    value["page"] = serde_json::json!(index + 1);
                    target.push(value);
                }
            }
        }
    }
    if !merged.text.trim().is_empty() {
        merged.outcome = "text".to_string();
    }
    if !regions.is_empty() || !blocks.is_empty() {
        merged.regions_json = Some(serde_json::to_string(&regions).map_err(|e| e.to_string())?);
        merged.blocks_json = Some(serde_json::to_string(&blocks).map_err(|e| e.to_string())?);
    }
    Ok(merged)
}

/// The user already chose the box: only the recognition files load, not V4.
#[cfg_attr(feature = "local-ml", allow(dead_code))] // Pro's block re-OCR still reads with v5.
pub(crate) fn recognize_tiny_crop(
    db_path: &std::path::Path,
    crop: &image::DynamicImage,
) -> Result<String, String> {
    use ocr::provider::OcrProvider;
    let provider =
        ocr::shared_engine::load_tiny_provider(&ocr::ppocr_v6_local::models_dir(db_path))?;
    Ok(provider.recognize_no_ori(crop)?.text)
}

/// Reads one image, or one already-split PDF page, with the shared engine
/// behind `read`.
fn recognize_tiny(
    asset_type: &str,
    bytes: &[u8],
    read: impl FnOnce(&[u8]) -> Result<ocr::ProcessedOcrOutput, String>,
) -> Result<OcrComputeOutput, String> {
    let output = if asset_type == "pdf" {
        read(&ocr::pdf::render_pdf_page_to_image(bytes, 0)?)?
    } else {
        read(bytes)?
    };
    to_compute_output(
        output,
        "paddle",
        bytes,
        asset_type,
        1,
        Some(ocr::paddle::RecProfile::V6Tiny.id()),
    )
}

#[cfg(not(feature = "paddle-ocr"))]
impl OcrExecutor {
    fn compute(
        &self,
        task: &ClaimedTask,
        asset_type: &str,
        bytes: &[u8],
    ) -> Result<OcrComputeOutput, String> {
        let conn = self.settings_conn()?;
        let api_key = ocr::get_glm_ocr_api_key(&conn);
        if api_key.is_empty() {
            return Err("configuration: GLM-OCR no está configurado. Andá a Configuración > OCRH y cargá una API key antes de usar OCR.".to_string());
        }
        let method = if asset_type == "pdf" {
            "pdf_glm_ocr"
        } else {
            "glm_ocr"
        };
        ocr::emit_progress(&self.app, &task.asset_id, 25, "reading");
        let output = tauri::async_runtime::block_on(ocr::process_with_glm_ocr_provider(
            bytes,
            &task.asset_id,
            &self.app,
            &api_key,
            method,
        ))?;
        to_compute_output(
            output,
            "glm",
            bytes,
            asset_type,
            self.page_count(asset_type, bytes),
            None,
        )
    }
}

#[cfg(feature = "paddle-ocr")]
impl OcrExecutor {
    fn ensure_local(&self) -> Result<(), String> {
        let mut guard = self
            .local
            .lock()
            .map_err(|e| format!("OCR engine lock poisoned: {e}"))?;
        if guard.is_some() {
            return Ok(());
        }
        match ocr::build_light_provider(
            &self.app,
            &self.db_path,
            ocr::desired_light_profile(&self.db_path),
        ) {
            Ok(provider) => {
                *guard = Some(LocalEngines {
                    provider: std::sync::Arc::new(provider),
                    paddle_vl: Mutex::new(None),
                });
                Ok(())
            }
            Err(error) => Err(format!(
                "configuration: PaddleOCR liviano no está disponible: {error}"
            )),
        }
    }

    fn compute(
        &self,
        task: &ClaimedTask,
        asset_type: &str,
        bytes: &[u8],
    ) -> Result<OcrComputeOutput, String> {
        let conn = self.settings_conn()?;
        // Remote-first exactly like the retired worker: explicit GLM goes
        // remote, auto tries remote and falls back to local, local stays
        // local. Remote jobs never initialize Paddle.
        let requested_high = task.contract_hash == ocr_task_contract("high");
        let ocrh_mode = ocr::get_ocrh_mode(&conn);
        let api_key = ocr::get_glm_ocr_api_key(&conn);
        let use_remote = pro_uses_remote_glm(requested_high, &ocrh_mode, &api_key);
        if use_remote {
            let method = if asset_type == "pdf" {
                "pdf_glm_ocr"
            } else {
                "glm_ocr"
            };
            let output = tauri::async_runtime::block_on(ocr::process_with_glm_ocr_provider(
                bytes,
                &task.asset_id,
                &self.app,
                &api_key,
                method,
            ));
            match output {
                Ok(output) => {
                    return to_compute_output(
                        output,
                        "glm",
                        bytes,
                        asset_type,
                        self.page_count(asset_type, bytes),
                        None,
                    )
                }
                Err(error) => {
                    log::warn!(
                        target: "processing",
                        "GLM-OCR failed for {}, falling back to local: {error}",
                        task.asset_id
                    );
                    if ocrh_mode == ocr::OCRH_MODE_GLM_OCR {
                        return Err(error);
                    }
                }
            }
        }
        // Anything not served remotely runs the local pipeline, which needs
        // the light provider (High degrades to it when PaddleVL is absent,
        // exactly like the retired worker).
        self.ensure_local()?;
        let guard = self
            .local
            .lock()
            .map_err(|e| format!("OCR engine lock poisoned: {e}"))?;
        let engines = guard
            .as_ref()
            .ok_or_else(|| "configuration: PaddleOCR liviano no está disponible".to_string())?;
        // The layout-assisted Light path needs the same engine. Creation is
        // lazy and cached; when Python/PaddleX is missing the error is
        // logged once here and Light falls back to its full-image heuristic.
        let mut vl = engines
            .paddle_vl
            .lock()
            .map_err(|e| format!("OCR engine lock poisoned: {e}"))?;
        // The local engine setting can change without an app restart
        // (Settings UI). Rebuild the cached engine when the desired
        // backend no longer matches it; when the desired backend cannot
        // even be resolved (e.g. forced GLM-OCR with missing assets),
        // keep the running engine instead of thrashing the cache.
        let desired = ocr::paddle_vl::resolve_desired_backend(&self.app, &self.db_path)
            .ok()
            .map(|backend| backend.kind());
        let current = vl.as_ref().map(|engine| engine.backend_kind());
        let stale = match (current, desired) {
            (Some(current), Some(desired)) => current != desired,
            (None, _) => true,
            (Some(_), None) => false,
        };
        if stale {
            if current.is_some_and(|kind| kind.uses_server()) {
                // The local llama-server pins gigabytes of VRAM; it must not
                // survive the switch to another backend.
                ocr::glm_ocr_local::shutdown();
            }
            *vl = None;
        }
        if vl.is_none() {
            match ocr::paddle_vl::create_paddle_vl_engine_result(
                &self.app,
                &self.db_path,
                if requested_high {
                    ocr::OcrMode::High
                } else {
                    ocr::OcrMode::Light
                },
            ) {
                Ok(engine) => *vl = Some(engine),
                Err(error) => {
                    log::warn!(
                        target: "processing",
                        "OCRH local engine unavailable, falling back to light: {error}"
                    );
                }
            }
        }
        if requested_high {
            let job = ocr::OcrJob {
                asset_id: task.asset_id.clone(),
                asset_type: asset_type.to_string(),
                mode: ocr::OcrMode::High,
                include_native: super::repository::ocr_task_includes_native(&conn, &task.task_id)?,
            };
            let output = tauri::async_runtime::block_on(ocr::process_job(
                &engines.provider,
                &conn,
                &job,
                bytes,
                &self.app,
                vl.as_ref(),
            ))?;
            return to_compute_output(
                output,
                "paddle",
                bytes,
                asset_type,
                self.page_count(asset_type, bytes),
                Some(ocr::desired_light_profile(&self.db_path).id()),
            );
        }
        // `vl` is still locked from the creation check above (std Mutex is
        // not reentrant): reuse it directly instead of locking again.
        let job = ocr::OcrJob {
            asset_id: task.asset_id.clone(),
            asset_type: asset_type.to_string(),
            mode: ocr::OcrMode::Light,
            include_native: super::repository::ocr_task_includes_native(&conn, &task.task_id)?,
        };
        let output = tauri::async_runtime::block_on(ocr::process_job(
            &engines.provider,
            &conn,
            &job,
            bytes,
            &self.app,
            vl.as_ref(),
        ))?;
        to_compute_output(
            output,
            "paddle",
            bytes,
            asset_type,
            self.page_count(asset_type, bytes),
            Some(ocr::desired_light_profile(&self.db_path).id()),
        )
    }
}

/// Flattens one image or one already-split PDF page into checkpoint data.
/// PDF fan-out happens in [`OcrExecutor::run`], before this provider call, so
/// this boundary must never receive the retired whole-document page payload.
fn to_compute_output(
    output: ocr::ProcessedOcrOutput,
    provider: &str,
    _bytes: &[u8],
    asset_type: &str,
    page_count: i64,
    light_profile: Option<&str>,
) -> Result<OcrComputeOutput, String> {
    // Only a page the light engine read carries its recognition profile.
    let rec_profile = light_profile.filter(|_| output.ocr.method == "paddle");
    if output.degradation_reason.is_some() {
        return Err(
            "provider_error: the OCR pipeline returned a degraded output the batch path cannot publish"
                .to_string(),
        );
    }
    let (regions_json, blocks_json, layout_model, image_width, image_height) = match &output.layout
    {
        Some(layout) => {
            let (regions, blocks) = ocr::serialize_layout_payload(layout)?;
            (
                Some(regions),
                Some(blocks),
                layout.model.clone(),
                layout.image_width,
                layout.image_height,
            )
        }
        None => (None, None, String::new(), 0, 0),
    };
    let _ = asset_type;
    Ok(OcrComputeOutput {
        outcome: if output.ocr.text.trim().is_empty() {
            "no_text".to_string()
        } else {
            "text".to_string()
        },
        text: output.ocr.text,
        method: output.ocr.method,
        regions_json,
        blocks_json,
        layout_model,
        image_width,
        image_height,
        provider: provider.to_string(),
        page_count,
        page_methods: Vec::new(),
        source: None,
        rec_profile: rec_profile.unwrap_or_default().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engines_read_a_camera_photo_upright_and_everything_else_as_stored() {
        use crate::image_orient::test_support::{
            assert_upright_quadrants, camera_jpeg, encode_jpeg, upright_quadrants,
        };
        let dir = tempfile::tempdir().expect("tempdir");
        let write = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            std::fs::write(&path, bytes).expect("write fixture");
            path.to_string_lossy().into_owned()
        };

        let photo = camera_jpeg(&upright_quadrants(64, 32), 6);
        let photo_path = write("photo.jpg", &photo);
        let (read, source) =
            read_asset_bytes("assets/c1/photo.jpg", &photo_path, "image").expect("read photo");
        // The stamp is the file on disk, not the upright re-encoding.
        assert_eq!(source.path, "assets/c1/photo.jpg");
        assert_eq!(
            source.sha256,
            crate::sync::blobs::hash_file(std::path::Path::new(&photo_path))
                .expect("hash")
                .0
        );
        assert_ne!(read, photo, "the engine gets the upright re-encoding");
        assert_eq!(crate::image_orient::exif_orientation_bytes(&read), 1);
        let decoded = image::load_from_memory(&read).expect("plain decode");
        assert_upright_quadrants(&decoded, 64, 32, "queue read, orientation 6");

        let scan = encode_jpeg(upright_quadrants(64, 32));
        assert_eq!(
            read_asset_bytes("assets/scan.jpg", &write("scan.jpg", &scan), "image")
                .expect("read scan")
                .0,
            scan
        );

        let pdf = b"%PDF-1.7\n1 0 obj\n<< >>\nendobj\n%%EOF\n".to_vec();
        assert_eq!(
            read_asset_bytes("assets/doc.pdf", &write("doc.pdf", &pdf), "pdf")
                .expect("read pdf")
                .0,
            pdf
        );

        let missing = dir.path().join("gone.jpg").to_string_lossy().into_owned();
        let error =
            read_asset_bytes("assets/gone.jpg", &missing, "image").expect_err("missing file");
        assert!(matches!(
            map_ocr_error(&error),
            ExecOutput::Fatal { code, .. } if code == "file_missing"
        ));
    }

    #[test]
    fn tiny_requires_the_pinned_bytes_before_provider_load() {
        let dir = tempfile::tempdir().unwrap();
        let det = &ocr::ppocr_v6_local::FILES[0];
        for bytes in [None, Some(vec![0]), Some(vec![0; det.size as usize])] {
            if let Some(bytes) = bytes {
                std::fs::write(dir.path().join(det.filename), bytes).unwrap();
            }
            let before = std::fs::read(dir.path().join(det.filename)).ok();
            let error =
                ocr::shared_engine::stage_tiny_models(dir.path()).expect_err("invalid Tiny model");
            assert!(error.starts_with("configuration: PP-OCRv6 Tiny no está disponible: "));
            assert!(error.contains(det.filename));
            assert_eq!(std::fs::read(dir.path().join(det.filename)).ok(), before);
            assert!(
                matches!(map_ocr_error(&error), ExecOutput::Blocked { code, message }
                if code == "configuration_required_ocr" && message == error)
            );
        }
    }

    #[test]
    fn tiny_v4_parks_when_the_required_layout_model_is_missing_or_invalid() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("archive.sqlite");
        let conn = stamped_db();
        publish_ocr_output(&conn, "a1", &output_from(None, "texto anterior")).unwrap();
        let model_dir = ocr::ppocr_v6_local::models_dir(&db_path);
        let missing = match ocr::shared_engine::load_engine(&model_dir) {
            Ok(_) => panic!("OCRL must require V4"),
            Err(error) => error,
        };
        assert!(
            matches!(map_ocr_error(&missing), ExecOutput::Blocked { code, message }
            if code == "configuration_required_ocr" && message.starts_with("configuration: PP-DocLayoutV4 no está disponible: "))
        );

        std::fs::create_dir_all(&model_dir).unwrap();
        std::fs::write(
            model_dir.join("PP-DocLayoutV4_official_fp16.mnn"),
            b"wrong model",
        )
        .unwrap();
        let invalid = match ocr::shared_engine::load_engine(&model_dir) {
            Ok(_) => panic!("OCRL must verify V4"),
            Err(error) => error,
        };
        assert_eq!(invalid, "configuration: PP-DocLayoutV4 no está disponible: tamaño o huella distintos. Volvé a descargar el paquete de OCRL.");
        assert!(
            matches!(map_ocr_error(&invalid), ExecOutput::Blocked { code, message }
            if code == "configuration_required_ocr" && message == invalid)
        );
        let stored: String = conn
            .query_row(
                "SELECT text_content FROM extractions WHERE asset_id = 'a1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored, "texto anterior");
    }

    #[test]
    fn tiny_v4_crops_in_reading_order_and_publishes_page_space_layout() {
        use image::{GenericImageView, ImageFormat, Rgb, RgbImage};
        use ocr::layout_v4::tests::{decode, row};
        use ocr::provider::{OcrOutput, OcrProvider};
        use serde_json::{json, Value};

        #[derive(Default)]
        struct FakeTiny(Mutex<Vec<(u8, u32, u32)>>);
        impl OcrProvider for FakeTiny {
            fn recognize(&self, _: &[u8]) -> Result<OcrOutput, String> {
                panic!("OCRL must not read the entire page when its blocks have text")
            }

            // The blocks cover every line of this page.
            fn read_lines_where(
                &self,
                _: &image::DynamicImage,
                _: &dyn Fn(&ocr::provider::BoundingBox) -> bool,
            ) -> Result<Vec<ocr::provider::OcrRegion>, String> {
                Ok(Vec::new())
            }

            fn recognize_no_ori(&self, crop: &image::DynamicImage) -> Result<OcrOutput, String> {
                let marker = crop.get_pixel(0, 0).0[0];
                self.0
                    .lock()
                    .unwrap()
                    .push((marker, crop.width(), crop.height()));
                Ok(OcrOutput {
                    text: match marker {
                        10 => " Headline ",
                        20 => "Left column\nInset",
                        30 => "Inset",
                        40 => "Right column",
                        50 => "Table words",
                        60 => "Header words",
                        _ => panic!("unexpected crop: {marker}"),
                    }
                    .to_string(),
                    regions: Vec::new(),
                    method: "paddle".to_string(),
                })
            }

            fn name(&self) -> &str {
                "paddle"
            }
        }

        let detections = [
            ("doc_title", [2, 1, 26, 6], 6, "Headline"),
            ("text", [2, 7, 12, 22], 22, "Left column\nInset"),
            ("aside_text", [5, 12, 13, 18], 2, ""),
            ("image", [28, 2, 34, 18], 14, ""),
            ("text", [14, 7, 26, 22], 22, "Right column"),
            ("table", [2, 24, 26, 29], 21, "Table words"),
            ("header", [28, 22, 39, 29], 12, "Header words"),
            ("image", [28, 22, 39, 29], 14, ""),
        ];
        let mut raster = RgbImage::new(40, 30);
        for (x, y, marker) in [
            (2, 1, 10),
            (2, 7, 20),
            (5, 12, 30),
            (14, 7, 40),
            (2, 24, 50),
            (28, 22, 60),
        ] {
            raster.put_pixel(x, y, Rgb([marker, 0, 0]));
        }
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::from(raster)
            .write_to(&mut png, ImageFormat::Png)
            .unwrap();
        let provider = FakeTiny::default();
        let mut rows = detections
            .map(|(_, [x, y, r, b], class, _)| {
                let score = if class == 14 { 0.99 } else { 0.8 };
                row(
                    class,
                    score,
                    [
                        x as f32 + 0.25,
                        y as f32 + 0.25,
                        r as f32 - 0.25,
                        b as f32 - 0.25,
                    ],
                )
            })
            .to_vec();
        rows.push(row(22, 0.95, [28.3, 22.25, 38.75, 28.75]));
        let read = |rows: &[[f32; 10]], order: &[usize]| {
            recognize_tiny("image", png.get_ref(), |bytes| {
                ocr::shared_engine::recognize_page(
                    &provider,
                    |_| Ok(decode(rows, order)),
                    &image::load_from_memory(bytes).unwrap(),
                )
            })
            .unwrap()
        };
        let output = read(&rows, &[0, 1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(
            *provider.0.lock().unwrap(),
            [
                (10, 24, 5),
                (20, 11, 15),
                (40, 12, 15),
                (50, 24, 5),
                (60, 11, 7)
            ]
        );
        let table = read(&rows[5..6], &[0]);
        assert_eq!(table.text, "Table words");
        assert_eq!(
            output.text,
            "Headline\n\nLeft column\nInset\n\nRight column\n\nTable words\n\nHeader words"
        );
        assert_eq!(output.method, "paddle");
        assert_eq!(output.rec_profile, "v6_tiny");
        assert_eq!(output.outcome, "text");

        let conn = stamped_db();
        publish_ocr_output(&conn, "a1", &output).expect("publish OCRL layout");
        let (model, width, height, blocks, regions): (String, u32, u32, String, String) = conn
            .query_row("SELECT model, image_width, image_height, blocks, regions FROM layouts WHERE id = 'lay-a1'", [], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
            }).unwrap();
        assert_eq!((model.as_str(), width, height), ("PP-DocLayoutV4", 40, 30));
        let blocks: Vec<Value> = serde_json::from_str(&blocks).unwrap();
        let regions: Vec<Value> = serde_json::from_str(&regions).unwrap();
        assert_eq!(
            (blocks.len(), regions.len()),
            (detections.len(), detections.len())
        );
        for (order, (label, [x, y, right, bottom], _, content)) in
            detections.into_iter().enumerate()
        {
            let bbox = json!({"x": x, "y": y, "width": right - x, "height": bottom - y});
            assert_eq!(
                blocks[order],
                json!({
                    "label": label, "content": content, "order": order, "bbox": bbox,
                    "page": 1, "image_width": 40, "image_height": 30, "group_id": 1,
                })
            );
            assert_eq!(
                regions[order],
                json!({
                    "category": label, "bbox": bbox, "confidence": 1.0,
                    "page": 1, "image_width": 40, "image_height": 30,
                })
            );
        }
        let merged = merge_pages(vec![output.clone(), output]).unwrap();
        assert_eq!(merged.page_methods, ["paddle", "paddle"]);
        assert_eq!(merged.layout_model, "PP-DocLayoutV4");
        for json in [merged.blocks_json.unwrap(), merged.regions_json.unwrap()] {
            let rows: Vec<Value> = serde_json::from_str(&json).unwrap();
            assert_eq!(rows[0]["page"], 1);
            assert_eq!(rows[detections.len()]["page"], 2);
        }
    }

    #[test]
    fn tiny_v4_replaces_legacy_checkpoints_and_reuses_only_layout_results() {
        use crate::processing::repository;
        let dir = tempfile::tempdir().unwrap();
        let ctx = ExecCtx {
            db_path: dir.path().join("archive.sqlite"),
        };
        stamped_db()
            .execute("VACUUM INTO ?1", [ctx.db_path.to_str().unwrap()])
            .unwrap();
        let conn = open_archive_connection(&ctx.db_path).unwrap();
        let batch = repository::ensure_system_batch(&conn, "manual").unwrap();
        repository::admit_or_attach(
            &conn,
            &batch,
            "ocr",
            "a1",
            0,
            "fixture",
            OCR_TINY_CONTRACT,
            None,
        )
        .unwrap();
        let task = repository::claim_next(&conn, "test", &["ocr"], repository::now_ms())
            .unwrap()
            .expect("claim OCRL task");
        let legacy = OcrComputeOutput {
            rec_profile: "v6_tiny".into(),
            ..page_output("paddle")
        };
        let v4 = OcrComputeOutput {
            text: "ordered".into(),
            layout_model: "PP-DocLayoutV4".into(),
            ..legacy.clone()
        };
        for key in ["image", "page:1"] {
            ctx.store_unit(&task, key, &legacy).unwrap();
            assert_eq!(
                ocr_unit(&ctx, &task, key, true, || Ok(v4.clone()))
                    .unwrap()
                    .text,
                "ordered"
            );
            assert_eq!(
                ocr_unit(&ctx, &task, key, true, || panic!("already read"))
                    .unwrap()
                    .text,
                "ordered"
            );
        }
        let done = conn
            .query_row(
                "SELECT progress_done FROM processing_tasks WHERE id = ?1",
                [&task.task_id],
                |row| row.get::<_, i64>(0),
            )
            .unwrap();
        assert_eq!(
            done, 2,
            "the two superseded outputs must not count as extra progress"
        );

        // A page its text layer served stays done for the batch, and is read
        // by the engine once somebody asks to read past that text.
        let native = page_output("native");
        ctx.store_unit(&task, "page:2", &native).unwrap();
        let unit = |include_native, compute: &dyn Fn() -> Result<OcrComputeOutput, String>| {
            ocr_unit(&ctx, &task, "page:2", include_native, compute)
                .unwrap()
                .method
        };
        assert_eq!(unit(false, &|| panic!("already read")), "native");
        assert_eq!(unit(true, &|| Ok(v4.clone())), "paddle");
        assert_eq!(unit(false, &|| panic!("already read")), "paddle");
    }

    #[test]
    fn a_page_with_native_text_reaches_the_engine_only_when_the_request_includes_it() {
        const LINE: &str =
            "La sesion del concejo comenzo con la lectura del acta anterior y su aprobacion";
        let page = text_page_pdf(LINE);
        let source = SourceStamp::of("assets/doc.pdf", &page);
        let read = |bytes: &[u8], include_native| {
            read_pdf_page(bytes, &source, include_native, || Ok(page_output("paddle"))).unwrap()
        };
        let native = read(&page, false);
        assert_eq!(native.method, "native");
        assert!(native.text.contains("lectura del acta"), "{}", native.text);
        assert_eq!(native.source, Some(source.clone()));
        assert_eq!(read(&page, true).method, "paddle");
        // A scan has no text layer to keep.
        assert_eq!(read(&container_pdf(1), false).method, "paddle");
    }

    #[test]
    fn a_native_last_page_does_not_erase_the_shared_engines_layout_model() {
        let tiny = OcrComputeOutput {
            layout_model: "PP-DocLayoutV4".into(),
            rec_profile: "v6_tiny".into(),
            ..page_output("paddle")
        };
        for pages in [
            [tiny.clone(), page_output("native")],
            [page_output("native"), tiny],
        ] {
            let merged = merge_pages(pages.to_vec()).unwrap();
            assert_eq!(merged.layout_model, "PP-DocLayoutV4");
            assert_eq!(merged.method, "pdf_ocr");
            let event = ocr_history_event("a1", &merged);
            assert_eq!(event.tool, "PaddleOCR (local)");
            assert_eq!(event.model.as_deref(), Some("PP-DocLayoutV4"));
        }
    }

    #[test]
    fn a_missing_model_parks_each_engine_under_its_own_code() {
        for (contract, code) in [
            (OCR_TINY_CONTRACT, "configuration_required_ocrl"),
            ("ocr:light", "configuration_required_ocr"),
            ("ocr:high", "configuration_required_ocr"),
        ] {
            assert!(
                matches!(map_task_ocr_error(contract, "configuration: falta"),
                    ExecOutput::Blocked { code: found, message }
                    if found == code && message == "configuration: falta"),
                "{contract}"
            );
        }
        assert!(matches!(
            map_task_ocr_error(OCR_TINY_CONTRACT, "Failed to decode image for OCRL: bad"),
            ExecOutput::Fatal { .. }
        ));
    }

    #[test]
    #[ignore = "requires ENTROPIA_V4_LAYOUT_MODEL, ENTROPIA_V4_TINY_MODELS and ENTROPIA_V4_LAYOUT_PAGE (IMG_9120.JPG)"]
    fn tiny_v4_reads_real_headline_before_body() {
        use serde_json::Value;
        let path =
            |var| PathBuf::from(std::env::var_os(var).unwrap_or_else(|| panic!("set {var}")));
        let model = path("ENTROPIA_V4_LAYOUT_MODEL");
        let page = path("ENTROPIA_V4_LAYOUT_PAGE");
        let provider = ocr::shared_engine::load_tiny_provider(&path("ENTROPIA_V4_TINY_MODELS"))
            .expect("load Tiny");
        let model = ocr::shared_engine::read_layout_model(model.parent().unwrap())
            .expect("verify V4 model");
        let mut layout =
            ocr::layout_v4::LayoutV4Engine::from_bytes(&model, 0).expect("load official V4");
        let page = page.to_str().expect("fixture path");
        let (upright, _) = read_asset_bytes(page, page, "image").expect("read page upright");
        let output = recognize_tiny("image", &upright, |bytes| {
            ocr::shared_engine::recognize_page(
                &provider,
                |image| layout.detect(image),
                &image::load_from_memory(bytes).unwrap(),
            )
        })
        .unwrap();
        println!("{}", output.text.chars().take(600).collect::<String>());

        let blocks: Vec<Value> = serde_json::from_str(&output.blocks_json.unwrap()).unwrap();
        let headline = blocks
            .iter()
            .find(|block| block["label"] == "doc_title")
            .expect("headline");
        let title_top = headline["bbox"]["y"].as_i64().unwrap();
        let title_bottom = title_top + headline["bbox"]["height"].as_i64().unwrap();
        let body = blocks
            .iter()
            .find(|block| {
                let top = block["bbox"]["y"].as_i64().unwrap();
                block["label"] == "text"
                    && top > title_top
                    && top + block["bbox"]["height"].as_i64().unwrap() > title_bottom
            })
            .expect("first body column");
        let text_position = |block: &Value| {
            let text = block["content"].as_str().unwrap();
            assert!(
                !text.is_empty(),
                "Tiny must read the {} crop",
                block["label"]
            );
            output
                .text
                .find(text)
                .expect("block text is in assembled OCR")
        };
        assert!(
            text_position(headline) < text_position(body),
            "headline must precede the first body column"
        );
    }

    #[test]
    fn tiny_reports_its_profile_and_finalizes_an_empty_local_answer() {
        let output = recognize_tiny("image", b"upright image bytes", |bytes| {
            assert_eq!(bytes, b"upright image bytes");
            Ok(ocr::ProcessedOcrOutput {
                ocr: ocr::provider::OcrOutput {
                    text: String::new(),
                    regions: Vec::new(),
                    method: "paddle".to_string(),
                },
                layout: None,
                degradation_reason: None,
            })
        })
        .unwrap();
        assert_eq!(output.provider, "paddle");
        assert_eq!(output.method, "paddle");
        assert_eq!(output.rec_profile, "v6_tiny");
        assert_eq!(output.page_count, 1);
        assert_eq!(output.outcome, "no_text");
        assert!(output.text.is_empty());
    }

    #[test]
    fn ocr_errors_map_to_retry_block_or_fatal() {
        assert!(matches!(
            map_ocr_error("timeout: GLM-OCR request timed out: x"),
            ExecOutput::Retryable { .. }
        ));
        assert!(matches!(
            map_ocr_error("connection: reset"),
            ExecOutput::Retryable { .. }
        ));
        assert!(matches!(
            map_ocr_error("rate_limited: 429"),
            ExecOutput::Retryable { .. }
        ));
        assert!(matches!(
            map_ocr_error("provider_5xx: 503"),
            ExecOutput::Retryable { .. }
        ));
        assert!(matches!(
            map_ocr_error("configuration: no key"),
            ExecOutput::Blocked { .. }
        ));
        assert!(matches!(
            map_ocr_error("Failed to read /tmp/x: gone"),
            ExecOutput::Fatal { .. }
        ));
        assert!(matches!(
            map_ocr_error("pdf encrypted"),
            ExecOutput::Fatal { .. }
        ));
    }

    fn empty_processed_output(text: &str) -> ocr::ProcessedOcrOutput {
        ocr::ProcessedOcrOutput {
            ocr: ocr::provider::OcrOutput {
                text: text.to_string(),
                regions: Vec::new(),
                method: "glm_ocr".to_string(),
            },
            layout: None,
            degradation_reason: None,
        }
    }

    #[test]
    fn an_empty_glm_answer_completes_as_no_text_without_retry() {
        for text in ["", "   ", "\n\t  \n"] {
            let output =
                to_compute_output(empty_processed_output(text), "glm", &[], "image", 1, None)
                    .expect("empty publishes");
            assert_eq!(output.outcome, "no_text");
            assert!(output.text.trim().is_empty());
        }
        let output =
            to_compute_output(empty_processed_output("hola"), "glm", &[], "image", 1, None)
                .expect("text publishes");
        assert_eq!(output.outcome, "text");
    }

    #[test]
    fn a_malformed_glm_body_stays_a_fatal_error() {
        assert!(matches!(
            map_ocr_error("provider_error: failed to parse GLM-OCR response: missing md_results and layout_details"),
            ExecOutput::Fatal { code, .. } if code == "ocr_failed"
        ));
    }

    #[test]
    fn batch_mode_defaults_to_local_and_honors_saved_settings() {
        let conn = Connection::open_in_memory().expect("memory db");
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .expect("settings table");
        // No row: legacy default is local, unless the batch asked for OCRH.
        let plain = crate::processing::repository::BatchOperations::default();
        let local_high = crate::processing::repository::BatchOperations {
            ocr_local_high: true,
            ..plain.clone()
        };
        let local = if cfg!(feature = "local-ml") {
            OCR_TINY_MODE
        } else {
            "light"
        };
        assert_eq!(resolve_batch_ocr_mode(&conn, &plain), local);
        assert_eq!(resolve_batch_ocr_mode(&conn, &local_high), "high");
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES ('ocrh_mode', 'glm_ocr')",
            [],
        )
        .expect("insert mode");
        assert_eq!(resolve_batch_ocr_mode(&conn, &plain), "high");
        assert_eq!(ocr_task_contract("high"), "ocr:high");
    }
    #[test]
    fn publish_writes_extraction_and_layout_atomically() {
        let conn = Connection::open_in_memory().expect("memory db");
        conn.execute_batch(
            "CREATE TABLE extractions (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, text_content TEXT NOT NULL, method TEXT NOT NULL, confidence REAL, created_at INTEGER NOT NULL, source_path TEXT, source_sha256 TEXT, edited_by_hand_at INTEGER);
             CREATE UNIQUE INDEX idx_extractions_asset_id_unique ON extractions(asset_id);
             CREATE TABLE layouts (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, regions TEXT NOT NULL, blocks TEXT NOT NULL, model TEXT NOT NULL, image_width INTEGER NOT NULL, image_height INTEGER NOT NULL, created_at INTEGER NOT NULL, source_path TEXT, source_sha256 TEXT);
             CREATE UNIQUE INDEX idx_layouts_asset_id_unique ON layouts(asset_id);
             CREATE TABLE llm_results (id TEXT PRIMARY KEY, target_id TEXT NOT NULL, target_type TEXT NOT NULL DEFAULT 'unknown', job_type TEXT NOT NULL, result TEXT NOT NULL, created_at INTEGER NOT NULL);
             CREATE TABLE ocr_correction_backups (asset_id TEXT PRIMARY KEY, text_content TEXT NOT NULL);",
        )
        .expect("publish fixture");
        // A stale manual correction must not survive a newer OCR publish.
        conn.execute(
            "INSERT INTO llm_results (id, target_id, target_type, job_type, result, created_at)
             VALUES ('r1', 'a1', 'asset', 'correct_ocr', 'corregido', 1)",
            [],
        )
        .expect("stale correction");
        let output = OcrComputeOutput {
            text: "hola mundo".to_string(),
            method: "ocr".to_string(),
            outcome: "text".to_string(),
            regions_json: Some("[]".to_string()),
            blocks_json: Some("[]".to_string()),
            layout_model: "paddle".to_string(),
            image_width: 100,
            image_height: 200,
            provider: "test".to_string(),
            page_count: 1,
            page_methods: Vec::new(),
            source: None,
            rec_profile: String::new(),
        };
        publish_ocr_output(&conn, "a1", &output).expect("publish");
        let (text, method): (String, String) = conn
            .query_row(
                "SELECT text_content, method FROM extractions WHERE asset_id = 'a1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("extraction published");
        assert_eq!((text.as_str(), method.as_str()), ("hola mundo", "ocr"));
        let model: String = conn
            .query_row(
                "SELECT model FROM layouts WHERE asset_id = 'a1'",
                [],
                |row| row.get(0),
            )
            .expect("layout published");
        assert_eq!(model, "paddle");
        let corrections: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_results WHERE target_id = 'a1'",
                [],
                |row| row.get(0),
            )
            .expect("correction check");
        assert_eq!(corrections, 0, "stale correction clears with the new text");
    }

    fn page_output(method: &str) -> OcrComputeOutput {
        OcrComputeOutput {
            text: "texto".to_string(),
            method: method.to_string(),
            outcome: "text".to_string(),
            regions_json: None,
            blocks_json: None,
            layout_model: String::new(),
            image_width: 0,
            image_height: 0,
            provider: method.to_string(),
            page_count: 1,
            page_methods: Vec::new(),
            source: None,
            rec_profile: String::new(),
        }
    }

    fn stamped_db() -> Connection {
        use crate::sync::test_support::new_synced_test_db;
        let conn = new_synced_test_db();
        conn.execute_batch(
            "INSERT INTO collections(id,name,created_at,updated_at) VALUES('c1','C',1,1);
             INSERT INTO items(id,title,collection_id,created_at,updated_at) VALUES('i1','I','c1',1,1);
             INSERT INTO assets(id,item_id,path,type,created_at)
             VALUES('a1','i1','assets/c1/photo_v3.jpg','image',1);",
        )
        .expect("seed asset");
        crate::llm::ocr_correction::ensure_schema(&conn).expect("correction schema");
        conn
    }

    fn output_from(source: Option<SourceStamp>, text: &str) -> OcrComputeOutput {
        OcrComputeOutput {
            text: text.to_string(),
            regions_json: Some("[]".to_string()),
            blocks_json: Some("[]".to_string()),
            layout_model: "glm_ocr".to_string(),
            source,
            ..page_output("glm_ocr")
        }
    }

    type Stamp = (Option<String>, Option<String>);

    fn stored_stamps(conn: &Connection, asset_id: &str) -> (Stamp, Stamp) {
        let read = |table: &str| -> Stamp {
            conn.query_row(
                &format!("SELECT source_path, source_sha256 FROM {table} WHERE asset_id = ?1"),
                [asset_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("stamp row")
        };
        (read("extractions"), read("layouts"))
    }

    fn as_columns(stamp: &SourceStamp) -> Stamp {
        (Some(stamp.path.clone()), Some(stamp.sha256.clone()))
    }

    #[test]
    fn a_result_is_stamped_with_the_file_it_read_even_if_the_asset_moved_on() {
        use crate::image_orient::test_support::{camera_jpeg, upright_quadrants};
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("photo_v3.jpg");
        std::fs::write(&file, camera_jpeg(&upright_quadrants(64, 32), 6)).expect("fixture");
        let conn = stamped_db();

        // The engine reads `_v3`...
        let (_, source) =
            read_asset_bytes("assets/c1/photo_v3.jpg", &file.to_string_lossy(), "image")
                .expect("read");
        // ...and the person edits the image while it works.
        conn.execute(
            "UPDATE assets SET path = 'assets/c1/photo_v4.jpg' WHERE id = 'a1'",
            [],
        )
        .expect("edit lands");
        publish_ocr_output(&conn, "a1", &output_from(Some(source), "texto")).expect("publish");

        let on_disk = crate::sync::blobs::hash_file(&file).expect("hash").0;
        let expected: Stamp = (Some("assets/c1/photo_v3.jpg".to_string()), Some(on_disk));
        assert_eq!(stored_stamps(&conn, "a1"), (expected.clone(), expected));
    }

    #[test]
    fn new_content_never_keeps_the_stamp_of_the_row_it_replaces() {
        let conn = stamped_db();
        let first = SourceStamp::of("assets/c1/photo_v3.jpg", b"third version");
        let second = SourceStamp::of("assets/c1/photo_v4.jpg", b"fourth version");

        publish_ocr_output(&conn, "a1", &output_from(Some(first.clone()), "uno")).expect("first");
        assert_eq!(
            stored_stamps(&conn, "a1"),
            (as_columns(&first), as_columns(&first))
        );

        publish_ocr_output(&conn, "a1", &output_from(Some(second.clone()), "dos")).expect("second");
        assert_eq!(
            stored_stamps(&conn, "a1"),
            (as_columns(&second), as_columns(&second))
        );

        // A result of unknown origin clears the stamp instead of inheriting it.
        publish_ocr_output(&conn, "a1", &output_from(None, "tres")).expect("third");
        assert_eq!(stored_stamps(&conn, "a1"), ((None, None), (None, None)));
        let text: String = conn
            .query_row(
                "SELECT text_content FROM extractions WHERE asset_id = 'a1'",
                [],
                |row| row.get(0),
            )
            .expect("unstamped row reads as before");
        assert_eq!(text, "tres");
    }

    #[test]
    fn the_stamp_survives_the_checkpoint_and_an_older_checkpoint_has_none() {
        let stamp = SourceStamp::of("assets/c1/photo_v3.jpg", b"bytes");
        let output = output_from(Some(stamp.clone()), "texto");

        let payload = serde_json::to_string(&output).expect("checkpoint");
        let resumed: OcrComputeOutput = serde_json::from_str(&payload).expect("resume");
        assert_eq!(resumed.source, Some(stamp));

        // A unit checkpointed before the stamp existed.
        let mut legacy: serde_json::Value = serde_json::from_str(&payload).expect("json");
        legacy.as_object_mut().expect("object").remove("source");
        let resumed: OcrComputeOutput = serde_json::from_value(legacy).expect("legacy resume");
        assert_eq!(resumed.source, None);
    }

    #[test]
    fn merged_pages_keep_the_stamp_only_when_every_page_read_the_same_file() {
        let stamp = SourceStamp::of("assets/doc.pdf", b"pdf bytes");
        let page = |source: Option<SourceStamp>| OcrComputeOutput {
            source,
            ..page_output("native")
        };

        let same =
            merge_pages(vec![page(Some(stamp.clone())), page(Some(stamp.clone()))]).expect("merge");
        assert_eq!(same.source, Some(stamp.clone()));

        let other = SourceStamp::of("assets/doc.pdf", b"other pdf bytes");
        let mixed = merge_pages(vec![page(Some(stamp.clone())), page(Some(other))]).expect("merge");
        assert_eq!(mixed.source, None, "pages of two files: origin unknown");

        let partial = merge_pages(vec![page(Some(stamp)), page(None)]).expect("merge");
        assert_eq!(partial.source, None);
    }

    #[test]
    fn merged_pdf_reports_native_only_when_every_page_used_the_text_layer() {
        let native = merge_pages(vec![page_output("native"), page_output("native")])
            .expect("merge native pages");
        assert_eq!(native.method, "native");

        let mixed = merge_pages(vec![page_output("native"), page_output("pdf_glm_ocr")])
            .expect("merge mixed pages");
        assert_eq!(mixed.method, "pdf_ocr");
    }

    /// Local GLM-OCR runs inside the PaddleOCR-VL pipeline, so its output
    /// says `provider: paddle`; only the method tells it apart.
    fn local_glm_output() -> OcrComputeOutput {
        OcrComputeOutput {
            provider: "paddle".to_string(),
            layout_model: "PP-DocLayoutV3".to_string(),
            ..page_output("glm_ocr_local")
        }
    }

    #[test]
    fn history_names_local_glm_ocr_not_paddle() {
        let event = ocr_history_event("a1", &local_glm_output());

        assert_eq!(event.tool, "GLM-OCR (local, llama-server)");
        assert_eq!(event.model.as_deref(), Some("GLM-OCR"));
        assert_eq!(event.model_version.as_deref(), Some("PP-DocLayoutV3"));
        let params = event.params.expect("params");
        assert_eq!(params["method"], "glm_ocr_local");
        assert_eq!(params["provider"], "paddle");
    }

    #[test]
    fn history_names_a_pdf_read_by_local_glm_ocr_as_local() {
        let output = OcrComputeOutput {
            method: "pdf_ocr".to_string(),
            page_count: 2,
            page_methods: vec!["native".to_string(), "glm_ocr_local".to_string()],
            ..local_glm_output()
        };

        let event = ocr_history_event("a1", &output);

        assert_eq!(event.tool, "GLM-OCR (local, llama-server)");
    }

    #[test]
    fn history_keeps_the_glm_api_and_paddle_names() {
        let api = OcrComputeOutput {
            provider: "glm".to_string(),
            ..page_output("glm_ocr")
        };
        assert_eq!(
            ocr_history_event("a1", &api).tool,
            "GLM-OCR API (z.ai layout_parsing)"
        );
        let api_pdf = OcrComputeOutput {
            provider: "paddle".to_string(),
            page_methods: vec!["pdf_glm_ocr".to_string()],
            ..page_output("pdf_ocr")
        };
        assert_eq!(
            ocr_history_event("a1", &api_pdf).tool,
            "GLM-OCR API (z.ai layout_parsing)"
        );
        let paddle = ocr_history_event("a1", &page_output("paddle"));
        assert_eq!(paddle.tool, "PaddleOCR (local)");
        assert_eq!(paddle.model.as_deref(), Some("paddle"));
    }

    #[test]
    fn history_records_the_ocrl_profile_of_a_light_run() {
        let mut light = page_output("paddle");
        light.rec_profile = "v6_tiny".to_string();
        let params = ocr_history_event("a1", &light).params.expect("params");
        assert_eq!(params["recProfile"], "v6_tiny");

        let remote = ocr_history_event("a1", &page_output("glm_ocr"));
        assert!(remote.params.expect("params").get("recProfile").is_none());

        let mut pdf_page = page_output("paddle");
        pdf_page.rec_profile = "v5_latin".to_string();
        let merged = merge_pages(vec![page_output("native"), pdf_page]).expect("merge");
        assert_eq!(merged.rec_profile, "v5_latin");
    }

    // --- Windows of an imported PDF read through its container (S1-S8) ---

    /// A PDF with `count` empty pages, built in memory.
    fn container_pdf(count: u32) -> Vec<u8> {
        use lopdf::{dictionary, Document, Object};
        let mut document = Document::with_version("1.5");
        let pages_id = document.new_object_id();
        let kids: Vec<Object> = (0..count)
            .map(|_| {
                document
                    .add_object(dictionary! {
                        "Type" => "Page",
                        "Parent" => pages_id,
                        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                    })
                    .into()
            })
            .collect();
        document.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Count" => count as i64, "Kids" => kids,
            }),
        );
        let catalog = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        document.trailer.set("Root", catalog);
        let mut bytes = Vec::new();
        document.save_to(&mut bytes).expect("save pdf");
        bytes
    }

    /// A one-page PDF whose text layer says `line`.
    fn text_page_pdf(line: &str) -> Vec<u8> {
        use lopdf::{dictionary, Document, Object, Stream};
        let mut document = Document::load_mem(&container_pdf(1)).expect("one page");
        let font = document.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let content = document.add_object(Stream::new(
            dictionary! {},
            format!("BT /F1 12 Tf 20 100 Td ({line}) Tj ET").into_bytes(),
        ));
        let page_id = document.get_pages()[&1];
        let page = document
            .get_object_mut(page_id)
            .and_then(Object::as_dict_mut)
            .expect("page");
        page.set("Contents", content);
        page.set(
            "Resources",
            dictionary! { "Font" => dictionary! { "F1" => font } },
        );
        let mut bytes = Vec::new();
        document.save_to(&mut bytes).expect("save pdf");
        bytes
    }

    /// An archive with container `c` of `total` pages split into `c-p{n}`
    /// assets, and one queued `ocr:high` task for each page in `queued`.
    fn window_db(total: u32, queued: &[u32]) -> Connection {
        let conn = Connection::open_in_memory().expect("db");
        conn.execute_batch(
            "CREATE TABLE assets (id TEXT PRIMARY KEY, path TEXT NOT NULL,
               parent_asset_id TEXT, page_number INTEGER);
             CREATE TABLE processing_tasks (id TEXT PRIMARY KEY, kind TEXT NOT NULL,
               asset_id_snapshot TEXT, contract_hash TEXT NOT NULL, state TEXT NOT NULL);
             INSERT INTO assets VALUES ('c', 'assets/i/doc.pdf', NULL, NULL);",
        )
        .expect("schema");
        for page in 1..=total {
            conn.execute(
                "INSERT INTO assets VALUES (?1, ?2, 'c', ?3)",
                rusqlite::params![
                    format!("c-p{page}"),
                    format!("assets/i/doc_page_{page}.pdf"),
                    page
                ],
            )
            .expect("page");
        }
        for page in queued {
            queue(&conn, &format!("c-p{page}"), "ocr:high", "pending");
        }
        conn
    }

    fn queue(conn: &Connection, asset: &str, contract: &str, state: &str) {
        conn.execute(
            "INSERT INTO processing_tasks VALUES (?1, 'ocr', ?2, ?3, ?4)",
            rusqlite::params![format!("t-{asset}-{contract}"), asset, contract, state],
        )
        .expect("task");
    }

    fn page_text(page: u32) -> OcrComputeOutput {
        let mut output = page_output("pdf_glm_ocr");
        output.text = format!("text of page {page}");
        output.provider = "glm".to_string();
        output
    }

    /// Runs the window step against a fake provider that answers every page
    /// of a window with that page's own text, except the `blank` pages.
    struct FakeWindows {
        total: u32,
        native: Vec<String>,
        blank: Vec<u32>,
        fail: bool,
        calls: std::cell::RefCell<Vec<(u32, u32)>>,
    }

    impl FakeWindows {
        fn new(total: u32) -> Self {
            Self {
                total,
                native: Vec::new(),
                blank: Vec::new(),
                fail: false,
                calls: std::cell::RefCell::new(Vec::new()),
            }
        }

        fn run(
            &self,
            conn: &Connection,
            windows: &Mutex<PdfWindows>,
            asset: &str,
        ) -> Option<OcrComputeOutput> {
            let container = container_pdf(self.total);
            let read_file = |path: &str| -> Result<Vec<u8>, String> {
                if path == "assets/i/doc.pdf" {
                    Ok(container.clone())
                } else {
                    Ok(path.as_bytes().to_vec())
                }
            };
            let served_natively =
                |page: &QueuedPage, _: &[u8]| self.native.contains(&page.asset_id);
            let read_window = |_: &[u8], first: u32, last: u32| {
                self.calls.borrow_mut().push((first, last));
                if self.fail {
                    return Err("provider_5xx: down".to_string());
                }
                Ok((first..=last)
                    .map(|page| (!self.blank.contains(&page)).then(|| page_text(page)))
                    .collect())
            };
            let io = WindowIo {
                read_file: &read_file,
                served_natively: &served_natively,
                read_window: &read_window,
            };
            windowed_page(conn, windows, asset, "ocr:high", &io)
        }
    }

    #[test]
    fn only_a_page_file_the_import_wrote_matches_its_container_page() {
        assert_eq!(
            original_split_page("assets/i/doc_page_3.pdf", Some(3)),
            Some(3)
        );
        assert_eq!(
            original_split_page("assets/i/my_page_doc_page_12.PDF", Some(12)),
            Some(12)
        );
        // Edited after import: cropped, rotated or erased.
        assert_eq!(
            original_split_page("assets/i/doc_page_3_v2.pdf", Some(3)),
            None
        );
        assert_eq!(
            original_split_page("assets/i/doc_page_3.png", Some(3)),
            None
        );
        // Moved to another position: the file and the page disagree.
        assert_eq!(
            original_split_page("assets/i/doc_page_3.pdf", Some(4)),
            None
        );
        assert_eq!(original_split_page("assets/i/doc.pdf", Some(1)), None);
        assert_eq!(original_split_page("assets/i/doc_page_.pdf", None), None);
    }

    #[test]
    fn queued_pages_are_read_in_one_request_and_each_page_keeps_its_own_text() {
        let conn = window_db(5, &[1, 2, 3]);
        let windows = Mutex::new(PdfWindows::default());
        let fake = FakeWindows::new(5);

        let first = fake
            .run(&conn, &windows, "c-p1")
            .expect("page 1 from the window");
        assert_eq!(first.text, "text of page 1");
        assert_eq!(first.provider, "glm");
        assert_eq!(
            *fake.calls.borrow(),
            vec![(1, 3)],
            "one request for pages 1-3"
        );

        for page in [3, 2] {
            let output = fake
                .run(&conn, &windows, &format!("c-p{page}"))
                .expect("sibling result");
            assert_eq!(output.text, format!("text of page {page}"), "page {page}");
        }
        assert_eq!(fake.calls.borrow().len(), 1, "siblings never pay again");
        assert!(
            windows.lock().unwrap().ready.is_empty(),
            "every result consumed"
        );
    }

    #[test]
    fn a_live_shared_engine_page_holds_its_container_back_from_glm_and_a_finished_one_does_not() {
        for (state, held) in [
            ("pending", true),
            ("running", true),
            ("retry_wait", true),
            // Waiting for the package, or for a resume, it is still unread.
            ("blocked", true),
            ("interrupted", true),
            ("succeeded", false),
            ("failed", false),
            ("skipped", false),
            ("cancelled", false),
        ] {
            let conn = window_db(3, &[1, 2]);
            let windows = Mutex::new(PdfWindows::default());
            let fake = FakeWindows::new(3);
            queue(&conn, "c-p3", OCR_TINY_CONTRACT, state);
            assert_eq!(fake.run(&conn, &windows, "c-p1").is_none(), held, "{state}");
            let calls: &[(u32, u32)] = if held { &[] } else { &[(1, 2)] };
            assert_eq!(*fake.calls.borrow(), calls, "{state}");
        }
    }

    #[test]
    fn a_window_holds_only_consecutive_queued_pages() {
        // Page 3 is not queued (it has text, or nobody asked for it): it is
        // never sent, so it splits the run.
        let conn = window_db(6, &[1, 2, 4, 5, 6]);
        let windows = Mutex::new(PdfWindows::default());
        let fake = FakeWindows::new(6);

        fake.run(&conn, &windows, "c-p5").expect("page 5");
        assert_eq!(*fake.calls.borrow(), vec![(4, 6)]);
        fake.run(&conn, &windows, "c-p1").expect("page 1");
        assert_eq!(*fake.calls.borrow(), vec![(4, 6), (1, 2)]);
    }

    #[test]
    fn a_lone_queued_page_is_read_on_its_own_request() {
        let conn = window_db(4, &[2, 4]);
        let windows = Mutex::new(PdfWindows::default());
        let fake = FakeWindows::new(4);

        assert!(fake.run(&conn, &windows, "c-p2").is_none());
        assert!(fake.calls.borrow().is_empty());
    }

    #[test]
    fn a_page_served_by_its_text_layer_is_not_sent() {
        let conn = window_db(3, &[1, 2, 3]);
        let windows = Mutex::new(PdfWindows::default());
        let mut fake = FakeWindows::new(3);
        fake.native = vec!["c-p2".to_string()];

        assert!(fake.run(&conn, &windows, "c-p1").is_none());
        assert!(
            fake.calls.borrow().is_empty(),
            "pages 1 and 3 are not consecutive"
        );
    }

    #[test]
    fn pages_queued_under_another_mode_or_finished_are_left_out() {
        let conn = window_db(4, &[1, 2]);
        queue(&conn, "c-p3", "ocr:light", "pending");
        queue(&conn, "c-p4", "ocr:high", "succeeded");
        let windows = Mutex::new(PdfWindows::default());
        let fake = FakeWindows::new(4);

        fake.run(&conn, &windows, "c-p1").expect("page 1");
        assert_eq!(*fake.calls.borrow(), vec![(1, 2)]);
    }

    #[test]
    fn an_edited_page_is_read_on_its_own_and_splits_the_window() {
        let conn = window_db(3, &[1, 2, 3]);
        conn.execute(
            "UPDATE assets SET path = 'assets/i/doc_page_2_v2.pdf' WHERE id = 'c-p2'",
            [],
        )
        .expect("edit");
        let windows = Mutex::new(PdfWindows::default());
        let fake = FakeWindows::new(3);

        assert!(fake.run(&conn, &windows, "c-p2").is_none());
        assert!(fake.run(&conn, &windows, "c-p1").is_none());
        assert!(fake.calls.borrow().is_empty());
    }

    #[test]
    fn a_failed_window_is_not_retried_by_its_pages() {
        let conn = window_db(3, &[1, 2, 3]);
        let windows = Mutex::new(PdfWindows::default());
        let mut fake = FakeWindows::new(3);
        fake.fail = true;

        for page in 1..=3 {
            assert!(
                fake.run(&conn, &windows, &format!("c-p{page}")).is_none(),
                "page {page} falls back to its own request"
            );
        }
        assert_eq!(fake.calls.borrow().len(), 1);
    }

    #[test]
    fn a_page_the_window_returns_without_text_blocks_falls_back_alone() {
        let conn = window_db(3, &[1, 2, 3]);
        let windows = Mutex::new(PdfWindows::default());
        let mut fake = FakeWindows::new(3);
        fake.blank = vec![2];

        assert_eq!(
            fake.run(&conn, &windows, "c-p1").expect("page 1").text,
            "text of page 1"
        );
        assert!(fake.run(&conn, &windows, "c-p2").is_none());
        assert_eq!(
            fake.run(&conn, &windows, "c-p3").expect("page 3").text,
            "text of page 3"
        );
        assert_eq!(fake.calls.borrow().len(), 1);
    }

    #[test]
    fn a_long_run_is_cut_into_windows_of_the_request_size() {
        let queued: Vec<u32> = (1..=120).collect();
        let conn = window_db(120, &queued);
        let windows = Mutex::new(PdfWindows::default());
        let fake = FakeWindows::new(120);

        fake.run(&conn, &windows, "c-p105").expect("page 105");
        fake.run(&conn, &windows, "c-p1").expect("page 1");
        assert_eq!(
            *fake.calls.borrow(),
            vec![(101, 120), (1, PAGES_PER_WINDOW as u32)]
        );
    }

    #[test]
    fn an_unclaimed_window_result_expires() {
        let mut state = PdfWindows::default();
        let key = ("c-p2".to_string(), "ocr:high".to_string());
        let now = Instant::now();
        state.ready.insert(key.clone(), (now, page_text(2)));
        state.alone.insert(key.clone(), now);
        state.prune(now + WINDOW_ENTRY_TTL - Duration::from_secs(1));
        assert!(state.ready.contains_key(&key) && state.alone.contains_key(&key));
        state.prune(now + WINDOW_ENTRY_TTL);
        assert!(state.ready.is_empty() && state.alone.is_empty());
    }

    #[cfg(feature = "paddle-ocr")]
    #[test]
    fn pro_sends_high_tasks_to_glm_only_in_glm_mode_or_auto_with_a_key() {
        assert!(pro_uses_remote_glm(true, ocr::OCRH_MODE_GLM_OCR, ""));
        assert!(pro_uses_remote_glm(true, ocr::OCRH_MODE_AUTO, "key"));
        assert!(!pro_uses_remote_glm(true, ocr::OCRH_MODE_AUTO, ""));
        assert!(!pro_uses_remote_glm(false, ocr::OCRH_MODE_GLM_OCR, "key"));
        assert!(!pro_uses_remote_glm(true, "local", "key"));
    }
}
