/// Tauri IPC commands for OCR operations.
use super::update_extraction_text;
use crate::db::commands::run_blocking_db_task;
use crate::db::state::AppDbState;
use crate::path_utils::normalize_windows_path_string;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, State};

/// A single rendered PDF page returned by `render_pdf_pages_cmd`.
#[derive(Clone, Serialize)]
pub struct RenderedPage {
    pub page_number: u32,
    pub png_path: String,
}

/// A single-page PDF produced by splitting a multi-page PDF.
///
/// Returned by `split_pdf_pages`. Each entry is one page of the original
/// document, preserved as an independent PDF (no rasterization).
#[derive(Clone, Serialize)]
pub struct SplitPage {
    pub page_number: u32,
    pub pdf_path: String,
}

#[derive(Debug, serde::Serialize)]
pub struct PdfCropResult {
    pub path: String,
    pub size: u64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfEditRegion {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl From<PdfEditRegion> for super::pdf::NormalizedPdfRegion {
    fn from(value: PdfEditRegion) -> Self {
        Self {
            x: value.x,
            y: value.y,
            width: value.width,
            height: value.height,
        }
    }
}

fn next_pdf_crop_path(path: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(crate::image_edit::next_version_path(path, None))
}

fn write_rendered_pages_with<R, F, W>(
    output_dir: &std::path::Path,
    filename_prefix: &str,
    render_pages: R,
    mut create_writer: F,
) -> Result<Vec<RenderedPage>, String>
where
    R: FnOnce(&mut dyn FnMut(usize, usize, &[u8]) -> Result<(), String>) -> Result<usize, String>,
    F: FnMut(&std::path::Path) -> std::io::Result<W>,
    W: std::io::Write,
{
    let mut rendered_pages = Vec::new();
    let mut write_error = None;
    let traversal = render_pages(&mut |page_idx, page_count, png_data| {
        if page_idx == 0 {
            log::info!(target: "render_pdf_pages", "Rendering {page_count} pages from PDF");
        }

        let page_number = (page_idx + 1) as u32;
        let filename = format!("{filename_prefix}_page_{page_number}.png");
        let file_path = output_dir.join(filename);
        let write_result = (|| {
            let mut file = create_writer(&file_path)
                .map_err(|e| format!("Failed to create PNG file for page {page_number}: {e}"))?;
            file.write_all(png_data)
                .map_err(|e| format!("Failed to write PNG data for page {page_number}: {e}"))
        })();

        if let Err(error) = write_result {
            write_error = Some(error.clone());
            return Err(error);
        }

        rendered_pages.push(RenderedPage {
            page_number,
            png_path: normalize_windows_path_string(&file_path),
        });
        log::info!(target: "render_pdf_pages", "Rendered page {page_number}/{page_count}");
        Ok(())
    });

    traversal.map_err(|error| {
        write_error.unwrap_or_else(|| format!("Failed to render PDF pages: {error}"))
    })?;

    Ok(rendered_pages)
}

/// Submit an OCR extraction job to the durable batch queue.
///
/// Returns immediately with `Ok("queued")` after the admission COMMITs: the
/// supervisor thread (not the caller) owns execution from there, and the
/// worker emits `ocr:progress`, `ocr:complete`, or `ocr:error` events.
/// Manual admissions keep the requested mode pinned on the task, exactly as
/// the retired channel worker honored it.
///
/// # Arguments
/// * `asset_id`   — unique ID of the asset in the database
/// * `asset_path` — absolute filesystem path to the asset file
/// * `asset_type` — `"pdf"` or `"image"`
/// * `mode`       — `"light"` (legacy default), `"high"` (configured OCRH), or
///                  `"v6_tiny"` (explicit local-only OCR; never falls back)
#[tauri::command]
pub async fn extract_text(
    asset_id: String,
    asset_path: String,
    asset_type: String,
    mode: Option<String>,
    app_handle: AppHandle,
    db: State<'_, AppDbState>,
) -> Result<String, String> {
    // Resolve once here: the executor re-resolves from the stored row, but
    // an unresolvable path must fail fast at the boundary, not as a task.
    let _asset_path = crate::path_utils::resolve_asset_path_at_boundary(&asset_path, &app_handle)?;

    let mode_name = manual_ocr_mode(mode.as_deref());

    if mode_name == "high" {
        let db = db.inner().clone();
        run_blocking_db_task(move || super::ensure_selected_cloud_key_unlocked(&db.ui_conn))
            .await?;
    }

    crate::app_logs::info(
        &app_handle,
        "ocr",
        format!(
            "Trabajo OCR encolado: asset_id={asset_id}, tipo={asset_type}, modo={}",
            manual_ocr_log_label(mode_name)
        ),
    );

    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = crate::db::open::open_archive_connection(&db_path)?;
        if mode_name != "v6_tiny" {
            return admit_manual_ocr(&conn, &asset_id, mode_name);
        }
        // The window-conflict check and Tiny admission must serialize with
        // other writes, including the scheduler marking a sibling running.
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed to begin Tiny OCR admission: {e}"))?;
        admit_manual_ocr(&tx, &asset_id, mode_name)?;
        tx.commit()
            .map_err(|e| format!("Failed to commit Tiny OCR admission: {e}"))
    })
    .await
    .map_err(|e| format!("OCR admission task failed: {e}"))??;
    Ok("queued".to_string())
}

/// Queue log label: Light and High keep the names earlier builds logged.
fn manual_ocr_log_label(mode_name: &str) -> &'static str {
    match mode_name {
        "v6_tiny" => "V6Tiny",
        "high" => "High",
        _ => "Light",
    }
}

fn manual_ocr_mode(mode: Option<&str>) -> &'static str {
    match mode {
        Some("v6_tiny") => "v6_tiny",
        Some("high") => "high",
        _ => "light",
    }
}

/// Admits one deliberate OCR action into the long-lived manual batch. Shared
/// with batch classification semantics (one live unit per operation+asset)
/// but keeps the caller-requested mode instead of the batch-resolved one.
fn admit_manual_ocr(conn: &rusqlite::Connection, asset_id: &str, mode: &str) -> Result<(), String> {
    use crate::processing::repository;
    if !repository::is_schema_ready(conn)? {
        return Err(format!(
            "{}: the queue schema is still migrating; retry in a moment",
            repository::SCHEMA_NOT_READY
        ));
    }
    let batch = repository::ensure_system_batch(conn, "manual")?;
    let revision = conn
        .query_row(
            "SELECT source_revision FROM processing_asset_revisions WHERE asset_id = ?1",
            [asset_id],
            |row| row.get::<_, i64>(0),
        )
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(0),
            other => Err(format!("Failed to read revision of {asset_id}: {other}")),
        })?;
    let fingerprint = conn
        .query_row(
            "SELECT id || '|' || path || '|' || COALESCE(size, -1) FROM assets WHERE id = ?1",
            [asset_id],
            |row| row.get::<_, String>(0),
        )
        .map_err(|_| format!("invalid_selection: unknown asset {asset_id}"))?;
    let outcome = repository::admit_or_attach(
        conn,
        &batch,
        "ocr",
        asset_id,
        revision,
        &fingerprint,
        &crate::processing::ocr::ocr_task_contract(mode),
        None,
    )?;
    // Asking again retries a unit an earlier configuration failure parked
    // (audit 1.8.1, item 8); attaching alone left it blocked.
    if !outcome.created {
        repository::requeue_ocr_configuration_blocked_task(conn, &outcome.task_id)?;
    }
    Ok(())
}
/// Materialize a normalized region from one PDF page as a standalone PDF.
#[tauri::command]
pub async fn crop_pdf(
    path: String,
    page: u32,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    app_handle: tauri::AppHandle,
) -> Result<PdfCropResult, String> {
    if page == 0 {
        return Err("PDF page numbers are 1-based".to_string());
    }

    let path = crate::path_utils::resolve_asset_path_at_boundary(&path, &app_handle)?;

    super::pdf::init_pdfium_path(&app_handle);
    let result = tokio::task::spawn_blocking(move || -> Result<PdfCropResult, String> {
        let source_path = std::path::PathBuf::from(&path);
        let source_bytes =
            std::fs::read(&source_path).map_err(|e| format!("Failed to read PDF file: {e}"))?;
        let cropped_bytes = super::pdf::crop_pdf_to_single_page_bytes(
            &source_bytes,
            (page - 1) as usize,
            x,
            y,
            width,
            height,
        )?;
        let output_path = next_pdf_crop_path(&path);
        std::fs::write(&output_path, &cropped_bytes)
            .map_err(|e| format!("Failed to write cropped PDF: {e}"))?;

        Ok(PdfCropResult {
            path: normalize_windows_path_string(&output_path),
            size: cropped_bytes.len() as u64,
        })
    })
    .await
    .map_err(|e| format!("PDF crop task panicked: {e}"))??;

    // The frontend writes this path into assets.path, so it is stored relative.
    Ok(PdfCropResult {
        path: crate::path_utils::store_asset_path_at_boundary(&result.path, &app_handle),
        ..result
    })
}

/// Materialize one PDF edit into a new versioned PDF, mirroring image edits.
// Tauri maps each parameter by name from the existing frontend IPC payload.
// Grouping them would change that stable command contract.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn edit_pdf(
    path: String,
    page: u32,
    operation: String,
    rotation_degrees: f32,
    region: Option<PdfEditRegion>,
    existing_crop: Option<PdfEditRegion>,
    existing_erasures: Vec<PdfEditRegion>,
    app_handle: tauri::AppHandle,
) -> Result<PdfCropResult, String> {
    if page == 0 {
        return Err("PDF page numbers are 1-based".to_string());
    }

    let path = crate::path_utils::resolve_asset_path_at_boundary(&path, &app_handle)?;

    let region = region.map(Into::into);
    let edit = match operation.as_str() {
        "crop" => super::pdf::PdfPageEdit::Crop(
            region.ok_or_else(|| "PDF crop requires a region".to_string())?,
        ),
        "erase" => super::pdf::PdfPageEdit::Erase(
            region.ok_or_else(|| "PDF erase requires a region".to_string())?,
        ),
        "rotate" => super::pdf::PdfPageEdit::Rotate,
        _ => return Err(format!("Unsupported PDF edit operation: {operation}")),
    };
    let erasures = existing_erasures
        .into_iter()
        .map(Into::into)
        .collect::<Vec<_>>();
    let existing_crop = existing_crop.map(Into::into);

    super::pdf::init_pdfium_path(&app_handle);
    let result = tokio::task::spawn_blocking(move || -> Result<PdfCropResult, String> {
        let source_bytes = read_editable_pdf(&path)?;

        let normalized_rotation = rotation_degrees.rem_euclid(360.0);
        let lossless_quarter_turn = matches!(&edit, super::pdf::PdfPageEdit::Rotate)
            && existing_crop.is_none()
            && erasures.is_empty()
            && (normalized_rotation % 90.0).abs() < f32::EPSILON;
        let edited_bytes = if lossless_quarter_turn {
            super::pdf::rotate_pdf_page_quarter_turns_to_bytes(
                &source_bytes,
                0,
                normalized_rotation.round() as i32,
            )?
        } else {
            super::pdf::edit_pdf_page_to_single_page_bytes(
                &source_bytes,
                0,
                normalized_rotation,
                existing_crop,
                &erasures,
                edit,
            )?
        };
        write_pdf_version(&path, &edited_bytes)
    })
    .await
    .map_err(|e| format!("PDF edit task panicked: {e}"))??;

    // The frontend writes this path into assets.path, so it is stored relative.
    Ok(PdfCropResult {
        path: crate::path_utils::store_asset_path_at_boundary(&result.path, &app_handle),
        ..result
    })
}

fn read_editable_pdf(path: &str) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Failed to read PDF file: {e}"))?;
    if super::pdf::pdf_page_count(&bytes)? != 1 {
        return Err("PDF editing requires a single-page asset".to_string());
    }
    Ok(bytes)
}

fn write_pdf_version(path: &str, bytes: &[u8]) -> Result<PdfCropResult, String> {
    let output_path = next_pdf_crop_path(path);
    std::fs::write(&output_path, bytes).map_err(|e| format!("Failed to write edited PDF: {e}"))?;
    Ok(PdfCropResult {
        path: normalize_windows_path_string(&output_path),
        size: bytes.len() as u64,
    })
}

#[derive(Debug, Serialize)]
pub struct PdfProcessingResult {
    #[serde(flatten)]
    report: crate::image_edit::PreprocessImageResult,
    size: u64,
}

pub(super) enum PdfProcessing {
    Preprocess(Option<PathBuf>, Option<PathBuf>),
    Unwarp(Option<PathBuf>),
}

/// Process the visible viewport of an editable, single-page PDF. Like image
/// preprocessing, a no-op has no path and must not enter the version history.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn process_pdf_page(
    path: String,
    page: u32,
    operation: String,
    rotation_degrees: f32,
    existing_crop: Option<PdfEditRegion>,
    existing_erasures: Vec<PdfEditRegion>,
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<PdfProcessingResult, String> {
    if page == 0 {
        return Err("PDF page numbers are 1-based".to_string());
    }
    if page != 1 {
        return Err("PDF editing requires a single-page asset".to_string());
    }
    let path = crate::path_utils::resolve_asset_path_at_boundary(&path, &app_handle)?;
    super::pdf::init_pdfium_path(&app_handle);
    let worker_handle = app_handle.clone();
    let db_path = db.db_path.clone();
    let mut result = tokio::task::spawn_blocking(move || {
        let models = match operation.as_str() {
            "preprocess" => PdfProcessing::Preprocess(
                super::doc_orientation_local::model_path(&worker_handle, &db_path),
                super::doc_quad_local::model_path(&db_path),
            ),
            "unwarp" => PdfProcessing::Unwarp(super::uvdoc_local::model_path(&db_path)),
            _ => return Err(format!("Unsupported PDF edit operation: {operation}")),
        };
        let erasures = existing_erasures
            .into_iter()
            .map(Into::into)
            .collect::<Vec<_>>();
        process_pdf_file(
            &path,
            rotation_degrees,
            existing_crop.map(Into::into),
            &erasures,
            models,
        )
    })
    .await
    .map_err(|e| format!("PDF edit task panicked: {e}"))??;
    result.report.path = result
        .report
        .path
        .map(|path| crate::path_utils::store_asset_path_at_boundary(&path, &app_handle));
    Ok(result)
}

pub(super) fn process_pdf_file(
    path: &str,
    rotation_degrees: f32,
    crop: Option<super::pdf::NormalizedPdfRegion>,
    erasures: &[super::pdf::NormalizedPdfRegion],
    operation: PdfProcessing,
) -> Result<PdfProcessingResult, String> {
    let started = std::time::Instant::now();
    let bytes = read_editable_pdf(path)?;
    let viewport = || {
        super::pdf::render_pdf_edit(
            &bytes,
            0,
            rotation_degrees.rem_euclid(360.0),
            crop,
            erasures,
            super::pdf::PdfPageEdit::Rotate,
        )
    };
    let (changed, mut report, scale) = match operation {
        PdfProcessing::Preprocess(orientation, quad) => {
            let (page, scale) = viewport()?;
            let (changed, report) = crate::image_edit::preprocess_pixels(
                &page,
                orientation.as_deref(),
                quad.as_deref(),
            );
            (changed, report, scale)
        }
        PdfProcessing::Unwarp(model) => {
            let model = crate::image_edit::require_uvdoc_model(model.as_deref())?;
            let (page, scale) = viewport()?;
            (
                Some(super::uvdoc::unwarp(&page, model)?),
                Default::default(),
                scale,
            )
        }
    };
    let mut size = 0;
    if let Some(image) = changed {
        let version = write_pdf_version(path, &super::pdf::export_pdf_edit(&image, scale)?)?;
        report.path = Some(version.path);
        size = version.size;
    }
    report.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(PdfProcessingResult { report, size })
}

#[tauri::command]
pub async fn test_glm_ocr_connection(
    api_key: String,
    db: State<'_, AppDbState>,
) -> Result<(), String> {
    let db = db.inner().clone();
    let api_key = run_blocking_db_task(move || {
        crate::settings::resolve_api_key_input_unlocked(
            &db.ui_conn,
            crate::settings::GLM_OCR_API_KEY,
            &api_key,
            &crate::settings::KeyringSecretStore,
        )
    })
    .await?;
    super::glm_ocr::GlmOcrClient::new(api_key)
        .test_connection()
        .await
}

/// Error payload for the local GLM-OCR model downloads (`glm-ocr:download_error`).
#[cfg(feature = "local-ml")]
#[derive(Clone, Serialize)]
pub struct GlmOcrDownloadErrorPayload {
    pub error: String,
}

/// Status of the local GLM-OCR install (models + server binary) for Settings.
#[cfg(feature = "local-ml")]
#[tauri::command]
pub async fn glm_ocr_local_info(
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<super::glm_ocr_local::GlmOcrLocalInfo, String> {
    use tauri::Manager;
    // The install check shells out to `nvidia-smi` and walks DXGI/sysfs, so
    // it runs on the blocking pool: the first Settings visit must not stall
    // the async runtime on it (settings-load-latency S3).
    let db_path = db.db_path.clone();
    let resource_dir = app_handle.path().resource_dir().ok();
    tokio::task::spawn_blocking(move || {
        super::glm_ocr_local::local_info(&db_path, resource_dir.as_deref())
    })
    .await
    .map_err(|error| format!("GLM-OCR info task panicked: {error}"))
}

/// Without `local-ml` there is no local engine to feed, so the command stays
/// registered but reports that local models are not needed in this build.
#[cfg(not(feature = "local-ml"))]
#[tauri::command]
pub async fn glm_ocr_local_info(_db: State<'_, AppDbState>) -> Result<String, String> {
    Err("No requerido en este build (solo Pro con modelos locales).".to_string())
}

/// Download the missing local GLM-OCR GGUF files from the official release.
/// Emits `glm-ocr:download_progress`, `glm-ocr:download_complete`, and
/// `glm-ocr:download_error` events; one file at a time, skipping what is
/// already installed. Returns immediately after queueing the background task.
#[cfg(feature = "local-ml")]
#[tauri::command]
pub async fn glm_ocr_download_models(
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<String, String> {
    start_glm_ocr_download(&db.db_path, app_handle)
}

/// Shared starter behind the Settings button and the assistant `models_setup`
/// tool: queue the missing GLM-OCR GGUF downloads in the background.
#[cfg(feature = "local-ml")]
pub(crate) fn start_glm_ocr_download(
    db_path: &std::path::Path,
    app_handle: AppHandle,
) -> Result<String, String> {
    let db_path = db_path.to_path_buf();
    use super::glm_ocr_local::{
        models_dir, MMPROJ_FILENAME, MMPROJ_URL, MODEL_FILENAME, MODEL_URL,
    };
    use crate::llm::download::{download_model_file, open_managed_models_dir};
    use tauri::Emitter;

    let dir = models_dir(&db_path);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create GLM-OCR models dir {}: {e}", dir.display()))?;
    let missing: Vec<(&str, &str)> = [(MODEL_FILENAME, MODEL_URL), (MMPROJ_FILENAME, MMPROJ_URL)]
        .into_iter()
        .filter(|(filename, _)| !dir.join(filename).is_file())
        .collect();
    if missing.is_empty() {
        return Ok("already complete".to_string());
    }
    {
        use crate::ocr::llama_gpu::{engine_runs, Engine};
        crate::ocr::local_server::ensure_gpu_for_vision_models(
            Engine::GlmOcr,
            engine_runs(Engine::GlmOcr),
        )?;
    }
    // Validated eagerly so a broken models dir fails fast, before queueing;
    // each file re-opens it inside the worker thread.
    open_managed_models_dir(&dir)?;

    crate::app_logs::info(
        &app_handle,
        "glm-ocr/download",
        format!(
            "Inicio descarga de GLM-OCR local: {} archivo(s)",
            missing.len()
        ),
    );
    let app_handle_clone = app_handle.clone();
    tauri::async_runtime::spawn(async move {
        let worker_handle = app_handle_clone;
        let files: Vec<(String, String)> = missing
            .into_iter()
            .map(|(filename, url)| (filename.to_string(), url.to_string()))
            .collect();
        let result = tokio::task::spawn_blocking(move || {
            for (filename, url) in &files {
                let managed_dir = open_managed_models_dir(&dir)?;
                download_model_file(
                    "glm-ocr",
                    url,
                    managed_dir,
                    filename,
                    &dir.join(filename),
                    &worker_handle,
                )?;
            }
            Ok::<_, String>(())
        })
        .await;
        match result {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                crate::app_logs::error(
                    &app_handle,
                    "glm-ocr/download",
                    format!("Descarga de GLM-OCR local falló: {e}"),
                );
                let _ = app_handle.emit(
                    "glm-ocr:download_error",
                    GlmOcrDownloadErrorPayload { error: e },
                );
            }
            Err(e) => {
                let error = format!("Download task panicked: {e}");
                crate::app_logs::error(&app_handle, "glm-ocr/download", &error);
                let _ = app_handle.emit(
                    "glm-ocr:download_error",
                    GlmOcrDownloadErrorPayload { error },
                );
            }
        }
    });
    Ok("started".to_string())
}

/// Without `local-ml` there is nothing to download.
#[cfg(not(feature = "local-ml"))]
#[tauri::command]
pub async fn glm_ocr_download_models(
    _db: State<'_, AppDbState>,
    _app_handle: AppHandle,
) -> Result<String, String> {
    Err("No requerido en este build (solo Pro con modelos locales).".to_string())
}

/// Delete the local GLM-OCR model files, returning the bytes freed. Stops the
/// server first when it runs them; the files download again from Settings.
#[cfg(feature = "local-ml")]
#[tauri::command]
pub async fn glm_ocr_delete_models(db: State<'_, AppDbState>) -> Result<u64, String> {
    use super::glm_ocr_local::{models_dir, MMPROJ_FILENAME, MODEL_FILENAME};
    let dir = models_dir(&db.db_path);
    tokio::task::spawn_blocking(move || {
        super::local_server::stop_if_serving_from(&dir);
        crate::llm::download::delete_model_files(&dir, &[MODEL_FILENAME, MMPROJ_FILENAME])
    })
    .await
    .map_err(|e| format!("GLM-OCR delete task panicked: {e}"))?
}

/// Without `local-ml` there are no local models to delete.
#[cfg(not(feature = "local-ml"))]
#[tauri::command]
pub async fn glm_ocr_delete_models(_db: State<'_, AppDbState>) -> Result<u64, String> {
    Err("No requerido en este build (solo Pro con modelos locales).".to_string())
}

/// Status of the PaddleOCR-VL GGUF install (models + server binary) for Settings.
#[cfg(feature = "local-ml")]
#[tauri::command]
pub async fn paddle_vl_local_info(
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<super::paddle_vl_local::PaddleVlLocalInfo, String> {
    use tauri::Manager;
    // Blocking GPU/filesystem probe: keep it off the async runtime, as
    // above (settings-load-latency S3).
    let db_path = db.db_path.clone();
    let resource_dir = app_handle.path().resource_dir().ok();
    tokio::task::spawn_blocking(move || {
        super::paddle_vl_local::local_info(&db_path, resource_dir.as_deref())
    })
    .await
    .map_err(|error| format!("PaddleOCR-VL info task panicked: {error}"))
}

#[cfg(not(feature = "local-ml"))]
#[tauri::command]
pub async fn paddle_vl_local_info(_db: State<'_, AppDbState>) -> Result<String, String> {
    Err("No requerido en este build (solo Pro con modelos locales).".to_string())
}

/// Download the missing PaddleOCR-VL GGUF files from the pinned official
/// release, checking each one's size and SHA-256 before it counts as
/// installed. Emits `paddle-vl:download_progress`, `paddle-vl:download_complete`
/// and `paddle-vl:download_error`. Returns once the background task is queued.
#[cfg(feature = "local-ml")]
#[tauri::command]
pub async fn paddle_vl_download_models(
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<String, String> {
    start_paddle_vl_download(&db.db_path, app_handle)
}

/// Shared starter behind the Settings button and the assistant `models_setup`
/// tool: queue the missing PaddleOCR-VL GGUF downloads in the background.
#[cfg(feature = "local-ml")]
pub(crate) fn start_paddle_vl_download(
    db_path: &std::path::Path,
    app_handle: AppHandle,
) -> Result<String, String> {
    use super::paddle_vl_local::{missing_bytes, missing_files, models_dir};
    use crate::llm::download::{
        download_model_file, ensure_room_in, open_managed_models_dir, verify_download,
    };
    use tauri::Emitter;

    let dir = models_dir(db_path);
    std::fs::create_dir_all(&dir).map_err(|e| {
        format!(
            "Failed to create PaddleOCR-VL models dir {}: {e}",
            dir.display()
        )
    })?;
    let missing = missing_files(&dir);
    if missing.is_empty() {
        return Ok("already complete".to_string());
    }
    {
        use crate::ocr::llama_gpu::{engine_runs, Engine};
        crate::ocr::local_server::ensure_gpu_for_vision_models(
            Engine::PaddleVl,
            engine_runs(Engine::PaddleVl),
        )?;
    }
    // Both files at once (1.8 GB): refuse before the first byte rather
    // than fill the disk halfway through the second file.
    ensure_room_in(&dir, missing_bytes(&dir))?;
    open_managed_models_dir(&dir)?;

    crate::app_logs::info(
        &app_handle,
        "paddle-vl/download",
        format!(
            "Inicio descarga de PaddleOCR-VL (llama-server): {} archivo(s)",
            missing.len()
        ),
    );
    let app_handle_clone = app_handle.clone();
    tauri::async_runtime::spawn(async move {
        let worker_handle = app_handle_clone;
        let result = tokio::task::spawn_blocking(move || {
            for file in &missing {
                let destination = dir.join(file.filename);
                let managed_dir = open_managed_models_dir(&dir)?;
                download_model_file(
                    "paddle-vl",
                    &file.url(),
                    managed_dir,
                    file.filename,
                    &destination,
                    &worker_handle,
                )?;
                verify_download(&destination, file)?;
            }
            Ok::<_, String>(())
        })
        .await;
        let error = match result {
            Ok(Ok(())) => return,
            Ok(Err(e)) => e,
            Err(e) => format!("Download task panicked: {e}"),
        };
        crate::app_logs::error(
            &app_handle,
            "paddle-vl/download",
            format!("Descarga de PaddleOCR-VL falló: {error}"),
        );
        let _ = app_handle.emit(
            "paddle-vl:download_error",
            GlmOcrDownloadErrorPayload { error },
        );
    });
    Ok("started".to_string())
}

#[cfg(not(feature = "local-ml"))]
#[tauri::command]
pub async fn paddle_vl_download_models(
    _db: State<'_, AppDbState>,
    _app_handle: AppHandle,
) -> Result<String, String> {
    Err("No requerido en este build (solo Pro con modelos locales).".to_string())
}

/// Delete the PaddleOCR-VL GGUF files, returning the bytes freed. Stops the
/// server first when it runs them; PaddleOCR-VL then runs on Paddle again.
#[cfg(feature = "local-ml")]
#[tauri::command]
pub async fn paddle_vl_delete_models(db: State<'_, AppDbState>) -> Result<u64, String> {
    use super::paddle_vl_local::{models_dir, MMPROJ, MODEL};
    let dir = models_dir(&db.db_path);
    tokio::task::spawn_blocking(move || {
        super::local_server::stop_if_serving_from(&dir);
        crate::llm::download::delete_model_files(&dir, &[MODEL.filename, MMPROJ.filename])
    })
    .await
    .map_err(|e| format!("PaddleOCR-VL delete task panicked: {e}"))?
}

#[cfg(not(feature = "local-ml"))]
#[tauri::command]
pub async fn paddle_vl_delete_models(_db: State<'_, AppDbState>) -> Result<u64, String> {
    Err("No requerido en este build (solo Pro con modelos locales).".to_string())
}

/// Status and full download size of the optional OCRL package.
#[tauri::command]
pub async fn ppocr_v6_local_info(
    db: State<'_, AppDbState>,
) -> Result<super::ppocr_v6_local::PpocrV6LocalInfo, String> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || super::ppocr_v6_local::local_info(&db_path))
        .await
        .map_err(|e| format!("OCRL model inventory task panicked: {e}"))
}

/// Install what `dir` lacks of the OCRL package, checking the size and SHA-256
/// of every file. Emits `ppocr-v6:download_progress` and
/// `ppocr-v6:download_complete` per file; a failure is logged here. Once every
/// file is right, the OCR that waited for them goes on by itself.
fn install_ocrl_package(
    app_handle: &AppHandle,
    db_path: &std::path::Path,
) -> Result<&'static str, String> {
    use super::ppocr_v6_local::{install_verified, models_dir, url, PACKAGE_FILES};
    use crate::llm::download::{download_pinned_file, ensure_room_in, open_managed_models_dir};

    let dir = &models_dir(db_path);
    let install = || {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Failed to create OCRL package dir {}: {e}", dir.display()))?;
        open_managed_models_dir(dir)?;
        install_verified(dir, &PACKAGE_FILES, |missing| {
            ensure_room_in(dir, missing.iter().map(|file| file.size).sum())?;
            crate::app_logs::info(
                app_handle,
                "ppocr-v6/download",
                format!(
                    "Inicio descarga del paquete de OCRL: {} archivo(s)",
                    missing.len()
                ),
            );
            for file in missing {
                download_pinned_file(
                    "ppocr-v6",
                    &url(file),
                    open_managed_models_dir(dir)?,
                    file.filename,
                    &dir.join(file.filename),
                    app_handle,
                )?;
            }
            Ok(())
        })
    };
    let result = install().and_then(|state| {
        // After the package: pages can already be read without it.
        let orientation = install_orientation_for_ocrl(app_handle, db_path)?;
        Ok(if orientation == "complete" {
            orientation
        } else {
            state
        })
    });
    match &result {
        Ok(_) => resume_ocr_waiting_for_the_package(db_path),
        Err(error) => crate::app_logs::error(
            app_handle,
            "ppocr-v6/download",
            format!("Descarga del paquete de OCRL falló: {error}"),
        ),
    }
    result
}

/// Lite: the orientation model comes with the package, so turned pages are read
/// upright. Pro bundles it.
fn install_orientation_for_ocrl(
    app_handle: &AppHandle,
    db_path: &std::path::Path,
) -> Result<&'static str, String> {
    #[cfg(feature = "local-ml")]
    {
        let _ = (app_handle, db_path);
        Ok("already complete")
    }
    #[cfg(not(feature = "local-ml"))]
    install_doc_orientation(app_handle, db_path, "ppocr-v6")
}

/// Download the orientation model when it is missing, reporting under `scope`,
/// and drop the loaded OCRL engine so its next page uses the model.
#[cfg(not(feature = "local-ml"))]
fn install_doc_orientation(
    app_handle: &AppHandle,
    db_path: &std::path::Path,
    scope: &str,
) -> Result<&'static str, String> {
    use super::doc_orientation_local::{install, models_dir, url};
    use crate::llm::download::{download_pinned_file, ensure_room_in, open_managed_models_dir};

    let dir = models_dir(db_path);
    std::fs::create_dir_all(&dir).map_err(|e| {
        format!(
            "Failed to create document orientation dir {}: {e}",
            dir.display()
        )
    })?;
    open_managed_models_dir(&dir)?;
    let state = install(&dir, |missing| {
        ensure_room_in(&dir, missing.iter().map(|file| file.size).sum())?;
        crate::app_logs::info(
            app_handle,
            "doc-orientation/download",
            "Inicio descarga del modelo de orientación de documentos",
        );
        for file in missing {
            download_pinned_file(
                scope,
                &url(),
                open_managed_models_dir(&dir)?,
                file.filename,
                &dir.join(file.filename),
                app_handle,
            )?;
        }
        Ok(())
    })?;
    if state == "complete" {
        super::shared_engine::release();
    }
    Ok(state)
}

/// Requeues the OCR parked for the OCRL package, now that it is installed.
/// Best effort: the install stands, and the next start tries again.
fn resume_ocr_waiting_for_the_package(db_path: &std::path::Path) {
    use crate::processing::repository;
    let resume = || {
        let conn = crate::db::open::open_archive_connection(db_path)?;
        if !repository::is_schema_ready(&conn)? {
            return Ok(0);
        }
        repository::resume_ocrl_package_blocked(&conn)
    };
    match resume() {
        Ok(0) => {}
        Ok(resumed) => {
            log::info!(target: "OCR", "Resumed {resumed} queue unit(s) waiting for the OCRL package")
        }
        Err(error) => {
            log::warn!(target: "OCR", "Could not resume the OCR waiting for the OCRL package: {error}")
        }
    }
}

/// Pro: download what is missing of the OCRL package in the background.
/// Returns `"started"` once the job is queued, or `"already complete"`. The
/// job emits `ppocr-v6:download_progress`, `ppocr-v6:download_complete` and
/// `ppocr-v6:download_error`.
#[cfg(feature = "local-ml")]
#[tauri::command]
pub async fn ppocr_v6_download_models(
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<String, String> {
    use super::ppocr_v6_local::{models_dir, unverified_files, PACKAGE_FILES};
    use tauri::Emitter;

    let db_path = db.db_path.clone();
    let install_db_path = db_path.clone();
    let missing_bytes = tokio::task::spawn_blocking(move || {
        let dir = models_dir(&db_path);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Failed to create OCRL package dir {}: {e}", dir.display()))?;
        let missing_bytes = unverified_files(&dir, &PACKAGE_FILES)
            .iter()
            .map(|file| file.size)
            .sum::<u64>();
        // A full disk is answered now, not by an event after "started".
        if missing_bytes > 0 {
            crate::llm::download::ensure_room_in(&dir, missing_bytes)?;
        } else {
            resume_ocr_waiting_for_the_package(&db_path);
        }
        Ok::<_, String>(missing_bytes)
    })
    .await
    .map_err(|e| format!("OCRL package check panicked: {e}"))??;
    if missing_bytes == 0 {
        return Ok("already complete".to_string());
    }

    tauri::async_runtime::spawn(async move {
        let worker_handle = app_handle.clone();
        let error = match tokio::task::spawn_blocking(move || {
            install_ocrl_package(&worker_handle, &install_db_path)
        })
        .await
        {
            Ok(Ok(_)) => return,
            Ok(Err(e)) => e,
            Err(e) => format!("Download task panicked: {e}"),
        };
        let _ = app_handle.emit(
            "ppocr-v6:download_error",
            GlmOcrDownloadErrorPayload { error },
        );
    });
    Ok("started".to_string())
}

/// Lite: install the OCRL package. Return `"complete"` only after every pinned
/// file passes its size and SHA-256 check, or `"already complete"` if no files
/// needed to be downloaded.
#[cfg(not(feature = "local-ml"))]
#[tauri::command]
pub async fn ppocr_v6_download_models(
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<String, String> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || install_ocrl_package(&app_handle, &db_path))
        .await
        .map_err(|e| format!("Download task panicked: {e}"))?
        .map(str::to_string)
}

/// Whether the document orientation model the preprocessing button uses is
/// ready. Pro bundles it (`bundled: true, installed: true`); Lite is installed
/// only once its download matches the pinned size and SHA-256.
#[tauri::command]
pub async fn doc_orientation_model_status(
    db: State<'_, AppDbState>,
) -> Result<super::doc_orientation_local::DocOrientationStatus, String> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || super::doc_orientation_local::status(&db_path))
        .await
        .map_err(|e| format!("Document orientation status task panicked: {e}"))
}

/// Download the document orientation model (Lite) from its pinned commit and
/// return the status once the file matches its size and SHA-256. Emits
/// `doc-orientation:download_progress` and `doc-orientation:download_complete`
/// like the PP-OCRv6 Tiny download does under `ppocr-v6:`. Pro bundles the
/// model: nothing is downloaded and the status comes back as it is.
#[tauri::command]
pub async fn download_doc_orientation_model(
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<super::doc_orientation_local::DocOrientationStatus, String> {
    use super::doc_orientation_local::status;

    let db_path = db.db_path.clone();
    #[cfg(feature = "local-ml")]
    {
        let _ = app_handle;
        Ok(status(&db_path))
    }

    #[cfg(not(feature = "local-ml"))]
    {
        use super::doc_orientation_local::{DocOrientationStatus, EVENT_SCOPE};

        let log_handle = app_handle.clone();
        let result =
            tokio::task::spawn_blocking(move || -> Result<DocOrientationStatus, String> {
                install_doc_orientation(&app_handle, &db_path, EVENT_SCOPE)?;
                Ok(status(&db_path))
            })
            .await
            .map_err(|e| format!("Download task panicked: {e}"))
            .and_then(|result| result);
        if let Err(error) = &result {
            crate::app_logs::error(
                &log_handle,
                "doc-orientation/download",
                format!("Descarga del modelo de orientación de documentos falló: {error}"),
            );
        }
        result
    }
}

/// Whether the pinned DocQuadNet model is present and verified.
#[tauri::command]
pub async fn doc_quad_model_status(
    db: State<'_, AppDbState>,
) -> Result<super::doc_quad_local::DocQuadStatus, String> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || super::doc_quad_local::status(&db_path))
        .await
        .map_err(|error| format!("DocQuadNet model status task panicked: {error}"))
}

/// Download the pinned DocQuadNet model on demand for either build. The
/// shared installer verifies its size and SHA-256 before returning success.
/// Emits `doc-quad:download_progress` and `doc-quad:download_complete`.
#[tauri::command]
pub async fn download_doc_quad_model(
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<super::doc_quad_local::DocQuadStatus, String> {
    use super::doc_quad_local::{install, models_dir, status, url, EVENT_SCOPE};
    use crate::llm::download::{download_pinned_file, ensure_room_in, open_managed_models_dir};

    let db_path = db.db_path.clone();
    let log_handle = app_handle.clone();
    let result = tokio::task::spawn_blocking(move || {
        let dir = models_dir(&db_path);
        std::fs::create_dir_all(&dir).map_err(|error| {
            format!(
                "Failed to create DocQuadNet models dir {}: {error}",
                dir.display()
            )
        })?;
        open_managed_models_dir(&dir)?;
        install(&dir, |missing| {
            ensure_room_in(&dir, missing.iter().map(|file| file.size).sum())?;
            crate::app_logs::info(
                &app_handle,
                "doc-quad/download",
                "Inicio descarga del modelo DocQuadNet-256 v4",
            );
            for file in missing {
                download_pinned_file(
                    EVENT_SCOPE,
                    &url(),
                    open_managed_models_dir(&dir)?,
                    file.filename,
                    &dir.join(file.filename),
                    &app_handle,
                )?;
            }
            Ok(())
        })?;
        Ok(status(&db_path))
    })
    .await
    .map_err(|error| format!("DocQuadNet download task panicked: {error}"))
    .and_then(|result| result);
    if let Err(error) = &result {
        crate::app_logs::error(
            &log_handle,
            "doc-quad/download",
            format!("Descarga del modelo DocQuadNet falló: {error}"),
        );
    }
    result
}

/// Whether the pinned UVDoc MNN model is present and verified.
#[tauri::command]
pub async fn uvdoc_model_status(
    db: State<'_, AppDbState>,
) -> Result<super::uvdoc_local::UvdocStatus, String> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || super::uvdoc_local::status(&db_path))
        .await
        .map_err(|error| format!("UVDoc model status task panicked: {error}"))
}

/// Download and verify the pinned UVDoc MNN model on demand for Pro or Lite.
/// Emits `uvdoc:download_progress` and `uvdoc:download_complete`.
#[tauri::command]
pub async fn download_uvdoc_model(
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<super::uvdoc_local::UvdocStatus, String> {
    use super::uvdoc_local::{install, models_dir, status, url, EVENT_SCOPE};
    use crate::llm::download::{download_pinned_file, ensure_room_in, open_managed_models_dir};

    let db_path = db.db_path.clone();
    let log_handle = app_handle.clone();
    let result = tokio::task::spawn_blocking(move || {
        let dir = models_dir(&db_path);
        std::fs::create_dir_all(&dir).map_err(|error| {
            format!(
                "Failed to create UVDoc models dir {}: {error}",
                dir.display()
            )
        })?;
        open_managed_models_dir(&dir)?;
        install(&dir, |missing| {
            ensure_room_in(&dir, missing.iter().map(|file| file.size).sum())?;
            crate::app_logs::info(
                &app_handle,
                "uvdoc/download",
                "Inicio descarga del modelo UVDoc",
            );
            for file in missing {
                download_pinned_file(
                    EVENT_SCOPE,
                    &url(),
                    open_managed_models_dir(&dir)?,
                    file.filename,
                    &dir.join(file.filename),
                    &app_handle,
                )?;
            }
            Ok(())
        })?;
        Ok(status(&db_path))
    })
    .await
    .map_err(|error| format!("UVDoc download task panicked: {error}"))
    .and_then(|result| result);
    if let Err(error) = &result {
        crate::app_logs::error(
            &log_handle,
            "uvdoc/download",
            format!("Descarga del modelo UVDoc falló: {error}"),
        );
    }
    result
}

/// Delete the OCRL package and its partial downloads, returning bytes freed.
/// The loaded engine goes with it, once it finishes the page it is reading.
#[tauri::command]
pub async fn ppocr_v6_delete_models(db: State<'_, AppDbState>) -> Result<u64, String> {
    use super::ppocr_v6_local::{delete_package, models_dir};
    let dir = models_dir(&db.db_path);
    tokio::task::spawn_blocking(move || {
        let freed = delete_package(&dir);
        super::shared_engine::release();
        freed
    })
    .await
    .map_err(|e| format!("OCRL package delete task panicked: {e}"))?
}

/// Delete the local Qwen correction model files, returning the bytes freed.
/// Stops the server first when it runs them; the files download again from
/// Settings.
#[cfg(feature = "local-ml")]
#[tauri::command]
pub async fn qwen_correction_delete_models(db: State<'_, AppDbState>) -> Result<u64, String> {
    use super::qwen_local::{models_dir, MMPROJ_FILENAME, MODEL_FILENAME};
    let dir = models_dir(&db.db_path);
    tokio::task::spawn_blocking(move || {
        super::local_server::stop_if_serving_from(&dir);
        crate::llm::download::delete_model_files(&dir, &[MODEL_FILENAME, MMPROJ_FILENAME])
    })
    .await
    .map_err(|e| format!("Qwen delete task panicked: {e}"))?
}

/// Without `local-ml` there are no local models to delete.
#[cfg(not(feature = "local-ml"))]
#[tauri::command]
pub async fn qwen_correction_delete_models(_db: State<'_, AppDbState>) -> Result<u64, String> {
    Err("No requerido en este build (solo Pro con modelos locales).".to_string())
}

/// Error payload for the local Qwen correction model downloads
/// (`qwen-correct:download_error`).
#[cfg(feature = "local-ml")]
#[derive(Clone, Serialize)]
pub struct QwenCorrectionDownloadErrorPayload {
    pub error: String,
}

/// Status of the local Qwen correction install (models + server binary).
#[cfg(feature = "local-ml")]
#[tauri::command]
pub async fn qwen_correction_local_info(
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<super::qwen_local::QwenLocalInfo, String> {
    use tauri::Manager;
    // Blocking GPU/filesystem probe: keep it off the async runtime, as
    // above (settings-load-latency S3).
    let db_path = db.db_path.clone();
    let resource_dir = app_handle.path().resource_dir().ok();
    tokio::task::spawn_blocking(move || {
        super::qwen_local::local_info(&db_path, resource_dir.as_deref())
    })
    .await
    .map_err(|error| format!("Qwen correction info task panicked: {error}"))
}

/// Without `local-ml` there is no local engine to feed, so the command stays
/// registered but reports that local models are not needed in this build.
#[cfg(not(feature = "local-ml"))]
#[tauri::command]
pub async fn qwen_correction_local_info(_db: State<'_, AppDbState>) -> Result<String, String> {
    Err("No requerido en este build (solo Pro con modelos locales).".to_string())
}

/// Download the missing local Qwen3-VL correction GGUF files from HuggingFace.
/// Emits `qwen-correct:download_progress`, `qwen-correct:download_complete`,
/// and `qwen-correct:download_error` events; one file at a time, skipping what
/// is already installed. Returns immediately after queueing the background task.
#[cfg(feature = "local-ml")]
#[tauri::command]
pub async fn qwen_correction_download_models(
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<String, String> {
    start_qwen_correction_download(&db.db_path, app_handle)
}

/// Shared starter behind the Settings button and the assistant `models_setup`
/// tool: queue the missing Qwen3-VL correction downloads in the background.
#[cfg(feature = "local-ml")]
pub(crate) fn start_qwen_correction_download(
    db_path: &std::path::Path,
    app_handle: AppHandle,
) -> Result<String, String> {
    let db_path = db_path.to_path_buf();
    use super::qwen_local::{models_dir, MMPROJ_FILENAME, MMPROJ_URL, MODEL_FILENAME, MODEL_URL};
    use crate::llm::download::{download_model_file, open_managed_models_dir};
    use tauri::Emitter;

    let dir = models_dir(&db_path);
    std::fs::create_dir_all(&dir).map_err(|e| {
        format!(
            "Failed to create Qwen correction models dir {}: {e}",
            dir.display()
        )
    })?;
    let missing: Vec<(&str, &str)> = [(MODEL_FILENAME, MODEL_URL), (MMPROJ_FILENAME, MMPROJ_URL)]
        .into_iter()
        .filter(|(filename, _)| !dir.join(filename).is_file())
        .collect();
    if missing.is_empty() {
        return Ok("already complete".to_string());
    }
    {
        use crate::ocr::llama_gpu::{engine_runs, Engine};
        crate::ocr::local_server::ensure_gpu_for_vision_models(
            Engine::Qwen,
            engine_runs(Engine::Qwen),
        )?;
    }
    // Validated eagerly so a broken models dir fails fast, before queueing;
    // each file re-opens it inside the worker thread.
    open_managed_models_dir(&dir)?;

    crate::app_logs::info(
        &app_handle,
        "qwen-correct/download",
        format!(
            "Inicio descarga de Qwen local: {} archivo(s)",
            missing.len()
        ),
    );
    let app_handle_clone = app_handle.clone();
    tauri::async_runtime::spawn(async move {
        let worker_handle = app_handle_clone;
        let files: Vec<(String, String)> = missing
            .into_iter()
            .map(|(filename, url)| (filename.to_string(), url.to_string()))
            .collect();
        let result = tokio::task::spawn_blocking(move || {
            for (filename, url) in &files {
                let managed_dir = open_managed_models_dir(&dir)?;
                download_model_file(
                    "qwen-correct",
                    url,
                    managed_dir,
                    filename,
                    &dir.join(filename),
                    &worker_handle,
                )?;
            }
            Ok::<_, String>(())
        })
        .await;
        match result {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                crate::app_logs::error(
                    &app_handle,
                    "qwen-correct/download",
                    format!("Descarga de Qwen local falló: {e}"),
                );
                let _ = app_handle.emit(
                    "qwen-correct:download_error",
                    QwenCorrectionDownloadErrorPayload { error: e },
                );
            }
            Err(e) => {
                let error = format!("Download task panicked: {e}");
                crate::app_logs::error(&app_handle, "qwen-correct/download", &error);
                let _ = app_handle.emit(
                    "qwen-correct:download_error",
                    QwenCorrectionDownloadErrorPayload { error },
                );
            }
        }
    });
    Ok("started".to_string())
}

/// Without `local-ml` there is nothing to download.
#[cfg(not(feature = "local-ml"))]
#[tauri::command]
pub async fn qwen_correction_download_models(
    _db: State<'_, AppDbState>,
    _app_handle: AppHandle,
) -> Result<String, String> {
    Err("No requerido en este build (solo Pro con modelos locales).".to_string())
}

/// Download the `llama-server` build both local engines run on, where the
/// installer does not ship it (Windows; see `llama_server_download`). Emits
/// `llama-server:download_progress`, `llama-server:download_complete` and
/// `llama-server:download_error`. Returns immediately after queueing.
#[cfg(feature = "local-ml")]
#[tauri::command]
pub async fn llama_server_download(
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<String, String> {
    super::llama_server_download::start_download(&db.db_path, app_handle)
}

/// Without `local-ml` there is no local engine to run.
#[cfg(not(feature = "local-ml"))]
#[tauri::command]
pub async fn llama_server_download(
    _db: State<'_, AppDbState>,
    _app_handle: AppHandle,
) -> Result<String, String> {
    Err("No requerido en este build (solo Pro con modelos locales).".to_string())
}

/// How OCRH would run right now, for the warnings before a slow local run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct LocalOcrhInfo {
    /// The OCRH mode is `local`: a batch runs OCRL unless it asks for OCRH.
    pub local_mode: bool,
    /// OCRH would run locally (local mode, or auto without a GLM-OCR key) on
    /// the CPU: Pro without an NVIDIA GPU, where it falls back to PaddleOCR-VL
    /// at ~15 min per page (R17).
    pub high_on_cpu: bool,
}

#[cfg_attr(not(feature = "local-ml"), allow(dead_code))]
fn local_ocrh_info(mode: &str, has_glm_key: bool, has_gpu: bool) -> LocalOcrhInfo {
    let local_mode = mode == super::OCRH_MODE_LOCAL;
    let runs_locally = local_mode || (mode == "auto" && !has_glm_key);
    LocalOcrhInfo {
        local_mode,
        high_on_cpu: runs_locally && !has_gpu,
    }
}

/// Always the default in Lite, which has no local OCRH.
#[tauri::command]
pub async fn ocr_local_high_info(db: State<'_, AppDbState>) -> Result<LocalOcrhInfo, String> {
    #[cfg(feature = "local-ml")]
    {
        let db_path = db.db_path.clone();
        tokio::task::spawn_blocking(move || {
            // A connection of its own: the GLM key read may go to the keyring.
            let conn = crate::db::open::open_archive_connection(&db_path)?;
            let mode = super::get_ocrh_mode(&conn);
            let has_glm_key = !super::get_glm_ocr_api_key(&conn).is_empty();
            drop(conn);
            Ok(local_ocrh_info(
                &mode,
                has_glm_key,
                crate::ocr::llama_gpu::engine_runs(crate::ocr::llama_gpu::Engine::GlmOcr),
            ))
        })
        .await
        .map_err(|e| format!("OCRH probe failed: {e}"))?
    }
    #[cfg(not(feature = "local-ml"))]
    {
        let _ = db;
        Ok(LocalOcrhInfo::default())
    }
}

/// Read the manual-edit signal of an asset's OCR text without changing it.
///
/// A user-requested OCR replaces the text even when it was corrected by hand
/// (only the automatic one skips it), so the item view asks first.
#[tauri::command]
pub async fn extraction_is_edited_by_hand(
    asset_id: String,
    db: State<'_, AppDbState>,
) -> Result<bool, String> {
    let db = db.inner().clone();
    run_blocking_db_task(move || {
        let conn = db
            .ui_conn
            .lock()
            .map_err(|e| format!("DB lock poisoned: {e}"))?;
        crate::asset_history::text_is_edited_by_hand(&conn, &asset_id)
    })
    .await
}

/// Update the text_content of the latest extraction for an asset.
///
/// This allows users to manually correct OCR output and persist the correction.
/// The original extraction metadata (id, created_at, method, confidence) is preserved.
#[tauri::command]
pub async fn update_extraction_text_cmd(
    asset_id: String,
    text_content: String,
    db: State<'_, AppDbState>,
) -> Result<(), String> {
    let db = db.inner().clone();
    run_blocking_db_task(move || {
        let conn = db
            .ui_conn
            .lock()
            .map_err(|e| format!("DB lock poisoned: {e}"))?;
        update_extraction_text(&conn, &asset_id, &text_content)?;
        crate::asset_history::record_text_edit(
            &conn,
            &asset_id,
            crate::asset_history::PROCESS_TEXT_EDIT,
            &text_content,
        );
        Ok(())
    })
    .await
}

/// Left in `thumbnails/` once the PDF thumbnails older builds rendered are
/// gone: those builds turned every landscape page 90°.
const PDF_THUMBNAILS_UPRIGHT_MARKER: &str = ".pdf-thumbnails-upright";

/// Removes, once per cache folder, the PDF thumbnails (`{asset_id}.png`) that
/// older builds rendered, so each card renders again in the page's own
/// orientation. Image thumbnails (`image-…`) are not PDF renders and stay.
/// Best-effort: a thumbnail that cannot be removed is only a stale picture.
fn purge_pdf_thumbnails_rendered_sideways(thumb_dir: &std::path::Path) {
    let marker = thumb_dir.join(PDF_THUMBNAILS_UPRIGHT_MARKER);
    if marker.exists() {
        return;
    }
    if let Ok(entries) = std::fs::read_dir(thumb_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(stem) = name.to_str().and_then(|name| name.strip_suffix(".png")) else {
                continue;
            };
            if uuid::Uuid::parse_str(stem).is_ok() {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    if let Err(error) = std::fs::write(&marker, b"") {
        log::warn!("could not record the PDF thumbnail purge: {error}");
    }
}

/// Generate a thumbnail PNG for the first page of a PDF.
///
/// Returns the filesystem path to the cached thumbnail. The frontend should
/// use `convertFileSrc()` to turn this path into a webview-accessible URL.
///
/// Thumbnails are cached at `{app_data_dir}/thumbnails/{asset_id}.png`.
/// If a cached thumbnail already exists, the cached path is returned immediately
/// without re-rendering.
#[tauri::command]
pub async fn generate_pdf_thumbnail(
    asset_path: String,
    asset_id: String,
    app_handle: tauri::AppHandle,
) -> Result<String, String> {
    use std::io::Write;

    let asset_path = crate::path_utils::resolve_asset_path_at_boundary(&asset_path, &app_handle)?;

    // Ensure Pdfium DLL path is initialized before any PDF operations.
    // This is a no-op if already called by the OCR worker; safe to call multiple times.
    super::pdf::init_pdfium_path(&app_handle);

    // Resolve thumbnails directory
    let app_dir = crate::path_utils::cache_dir(&app_handle)
        .map_err(|e| format!("Failed to get app data dir: {e}"))?;

    let thumb_dir = app_dir.join("thumbnails");
    std::fs::create_dir_all(&thumb_dir)
        .map_err(|e| format!("Failed to create thumbnails directory: {e}"))?;

    purge_pdf_thumbnails_rendered_sideways(&thumb_dir);
    let thumb_path = thumb_dir.join(format!("{asset_id}.png"));

    // Return cached thumbnail immediately if it exists
    if thumb_path.exists() {
        return Ok(normalize_windows_path_string(&thumb_path));
    }

    // Read PDF and render thumbnail in a blocking task
    // (pdfium is CPU-intensive and must not block the async runtime)
    let result_path = tokio::task::spawn_blocking(move || {
        let bytes =
            std::fs::read(&asset_path).map_err(|e| format!("Failed to read PDF file: {e}"))?;

        let png_data = super::pdf::render_pdf_thumbnail(&bytes)?;

        // Write thumbnail to disk
        let mut file = std::fs::File::create(&thumb_path)
            .map_err(|e| format!("Failed to create thumbnail file: {e}"))?;
        file.write_all(&png_data)
            .map_err(|e| format!("Failed to write thumbnail data: {e}"))?;

        Ok::<String, String>(normalize_windows_path_string(&thumb_path))
    })
    .await
    .map_err(|e| format!("Thumbnail generation task panicked: {e}"))??;

    Ok(result_path)
}

/// Longest edge of a generated card thumbnail, in pixels.
pub const IMAGE_THUMBNAIL_MAX_EDGE: u32 = 400;

/// Version of the image thumbnail generator. Raise it whenever the same source
/// file would now produce a different picture: the version is part of what the
/// cache key hashes, so every thumbnail made by an older generator stops being
/// served and is generated again the next time it is asked for.
///
/// - 1: the stored pixels, EXIF orientation ignored (never written into the
///   key: those thumbnails hash the path alone).
/// - 2: EXIF orientation applied.
const IMAGE_THUMBNAIL_GENERATOR_VERSION: u32 = 2;

/// Cache file name for one asset's thumbnail: `image-{asset_id}-{64 hex}.png`.
///
/// The hash covers the generator version and the file path. The path is there
/// so an edited asset, which receives a new file path, does not reuse the
/// pre-edit thumbnail under the same asset ID. The shape of the name does not
/// change with the version: the sync cleanup of a deleted asset recognises it
/// by its 64 hex characters (`sync::asset_files`).
pub fn image_thumbnail_file_name(asset_id: &str, asset_path: &str) -> String {
    use sha2::{Digest, Sha256};

    let mut hasher = Sha256::new();
    hasher.update(format!("image-thumbnail-v{IMAGE_THUMBNAIL_GENERATOR_VERSION}\n").as_bytes());
    hasher.update(asset_path.as_bytes());
    format!("image-{asset_id}-{}.png", hex::encode(hasher.finalize()))
}

/// True when `name` is a cached image thumbnail of exactly `asset_id`, from
/// any generator version. The hash must be the whole rest of the name, so
/// `abc` does not claim the thumbnails of `abc-2`.
fn is_image_thumbnail_of(name: &str, asset_id: &str) -> bool {
    name.strip_prefix("image-")
        .and_then(|rest| rest.strip_prefix(asset_id))
        .and_then(|rest| rest.strip_prefix('-'))
        .and_then(|rest| rest.strip_suffix(".png"))
        .is_some_and(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Remove the thumbnails of `asset_id` in `thumb_dir` other than `keep`: the
/// ones an older generator made and the ones of earlier file versions.
///
/// Best effort. Whatever cannot be listed or deleted stays as an unused file
/// and never fails the thumbnail that was just generated.
fn remove_superseded_image_thumbnails(
    thumb_dir: &std::path::Path,
    asset_id: &str,
    keep: &std::path::Path,
) {
    let Ok(entries) = std::fs::read_dir(thumb_dir) else {
        return;
    };
    let keep_name = keep.file_name();
    for entry in entries.flatten() {
        let name = entry.file_name();
        if Some(name.as_os_str()) == keep_name {
            continue;
        }
        if !is_image_thumbnail_of(&name.to_string_lossy(), asset_id) {
            continue;
        }
        if let Err(error) = std::fs::remove_file(entry.path()) {
            log::warn!(
                "could not remove a superseded image thumbnail ({}): {error}",
                entry.path().display()
            );
        }
    }
}

/// Decode one image, shrink it, and write the PNG thumbnail.
///
/// Split out of the command so the expensive half — decode, resize, encode —
/// can be exercised and timed directly. The command itself only resolves the
/// app data directory and checks the cache, neither of which is measurable
/// without a running Tauri app.
pub fn render_image_thumbnail(
    asset_path: &str,
    thumb_path: &std::path::Path,
) -> Result<(), String> {
    use image::ImageFormat;
    use std::io::Cursor;

    // Upright, as the WebView draws the image itself: a camera photo carries
    // its rotation in an EXIF tag, not in its pixels.
    let bytes = std::fs::read(asset_path).map_err(|e| format!("Failed to open image file: {e}"))?;
    let image = crate::image_orient::decode_oriented_bytes(&bytes)
        .map_err(|e| format!("Failed to decode image file: {e}"))?;
    drop(bytes);

    let thumbnail = image.thumbnail(IMAGE_THUMBNAIL_MAX_EDGE, IMAGE_THUMBNAIL_MAX_EDGE);
    let mut png_data = Vec::new();
    thumbnail
        .write_to(&mut Cursor::new(&mut png_data), ImageFormat::Png)
        .map_err(|e| format!("Failed to encode image thumbnail: {e}"))?;

    std::fs::write(thumb_path, png_data)
        .map_err(|e| format!("Failed to write image thumbnail: {e}"))?;

    Ok(())
}

/// Generate or retrieve a cached bounded thumbnail for an image asset.
#[tauri::command]
pub async fn generate_image_thumbnail(
    asset_path: String,
    asset_id: String,
    app_handle: tauri::AppHandle,
) -> Result<String, String> {
    // Resolved before the cache key is derived, so the key stays keyed on the
    // absolute path regardless of how the value is stored — a stored-shape
    // change does not orphan the thumbnail cache.
    let asset_path = crate::path_utils::resolve_asset_path_at_boundary(&asset_path, &app_handle)?;
    let app_dir = crate::path_utils::cache_dir(&app_handle)?;

    let thumb_dir = app_dir.join("thumbnails");
    std::fs::create_dir_all(&thumb_dir)
        .map_err(|e| format!("Failed to create thumbnails directory: {e}"))?;

    let result_path = tokio::task::spawn_blocking(move || {
        let thumb_path = cached_or_new_image_thumbnail(&thumb_dir, &asset_id, &asset_path)?;
        Ok::<String, String>(normalize_windows_path_string(&thumb_path))
    })
    .await
    .map_err(|e| format!("Image thumbnail generation task panicked: {e}"))??;

    Ok(result_path)
}

/// The cached thumbnail of `asset_path` under `thumb_dir`, generated first
/// when the cache does not hold it yet.
///
/// A newly generated thumbnail replaces every other one of the asset: those
/// belong to an older generator or to an earlier version of the file.
fn cached_or_new_image_thumbnail(
    thumb_dir: &std::path::Path,
    asset_id: &str,
    asset_path: &str,
) -> Result<std::path::PathBuf, String> {
    let thumb_path = thumb_dir.join(image_thumbnail_file_name(asset_id, asset_path));
    if thumb_path.exists() {
        return Ok(thumb_path);
    }
    render_image_thumbnail(asset_path, &thumb_path)?;
    remove_superseded_image_thumbnails(thumb_dir, asset_id, &thumb_path);
    Ok(thumb_path)
}

/// Delete cached image thumbnails for an asset. Best-effort cleanup when assets
/// are removed; stale path-version thumbnails are harmless if removal fails.
#[tauri::command]
pub async fn delete_image_thumbnail(
    asset_id: String,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    let app_dir = crate::path_utils::cache_dir(&app_handle)
        .map_err(|e| format!("Failed to get app data dir: {e}"))?;
    delete_image_thumbnail_files(&app_dir, &asset_id)
}

/// Delete every cached image thumbnail for `asset_id` under
/// `<cache_dir>/thumbnails`, leaving other assets' files alone.
pub(crate) fn delete_image_thumbnail_files(
    cache_dir: &std::path::Path,
    asset_id: &str,
) -> Result<(), String> {
    let thumb_dir = cache_dir.join("thumbnails");
    if !thumb_dir.exists() {
        return Ok(());
    }

    let prefix = format!("image-{asset_id}-");
    for entry in std::fs::read_dir(&thumb_dir)
        .map_err(|e| format!("Failed to read thumbnails directory: {e}"))?
    {
        let entry = entry.map_err(|e| format!("Failed to read thumbnail entry: {e}"))?;
        let filename = entry.file_name();
        let filename = filename.to_string_lossy();
        if filename.starts_with(&prefix) && filename.ends_with(".png") {
            std::fs::remove_file(entry.path())
                .map_err(|e| format!("Failed to delete image thumbnail: {e}"))?;
        }
    }

    Ok(())
}

/// Delete a cached PDF thumbnail for an asset.
///
/// Called when a PDF asset is deleted to clean up the thumbnail cache.
/// Returns `Ok(())` even if the file doesn't exist (ENOENT is OK).
#[tauri::command]
pub async fn delete_pdf_thumbnail(
    asset_id: String,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    let app_dir = crate::path_utils::cache_dir(&app_handle)
        .map_err(|e| format!("Failed to get app data dir: {e}"))?;
    delete_pdf_thumbnail_file(&app_dir, &asset_id)
}

/// Delete the cached PDF thumbnail for `asset_id` under
/// `<cache_dir>/thumbnails`.
pub(crate) fn delete_pdf_thumbnail_file(
    cache_dir: &std::path::Path,
    asset_id: &str,
) -> Result<(), String> {
    let thumb_path = cache_dir.join("thumbnails").join(format!("{asset_id}.png"));

    if thumb_path.exists() {
        std::fs::remove_file(&thumb_path)
            .map_err(|e| format!("Failed to delete thumbnail: {e}"))?;
    }

    Ok(())
}

/// Check whether a PDF is scanned (image-only) by testing if its native text
/// layer passes quality checks.
///
/// Returns `true` if the PDF has insufficient native text (likely scanned/image-only)
/// and should be split into per-page image assets during import.
#[tauri::command]
pub async fn is_scanned_pdf(
    asset_path: String,
    app_handle: tauri::AppHandle,
) -> Result<bool, String> {
    let asset_path = crate::path_utils::resolve_asset_path_at_boundary(&asset_path, &app_handle)?;

    // Ensure Pdfium is initialized
    super::pdf::init_pdfium_path(&app_handle);

    let bytes = tokio::task::spawn_blocking(move || std::fs::read(&asset_path))
        .await
        .map_err(|e| format!("Failed to read PDF file: {e}"))?
        .map_err(|e| format!("Failed to read PDF file: {e}"))?;

    let is_scanned = tokio::task::spawn_blocking(move || {
        // Try native text extraction first
        let native_text = super::pdf::extract_pdf_text(&bytes);
        match native_text {
            Ok(text) => !super::pdf::is_quality_text(&text),
            Err(_) => true, // If extraction itself fails, treat as scanned
        }
    })
    .await
    .map_err(|e| format!("PDF check task panicked: {e}"))?;

    Ok(is_scanned)
}

/// Build a conservative per-page profile for a PDF.
///
/// Only confidently native documents should stay as PDF; mixed, uncertain,
/// image-only, and image-with-OCR documents should be rendered as image pages.
/// The frontend invokes this as `probe_pdf` with `{ assetPath }` and expects a
/// `DocumentProfile` (see `apps/desktop/src/lib/file-import.ts`).
#[tauri::command]
pub async fn probe_pdf(
    asset_path: String,
    app_handle: tauri::AppHandle,
) -> Result<super::pdf_probe::DocumentProfile, String> {
    let asset_path = crate::path_utils::resolve_asset_path_at_boundary(&asset_path, &app_handle)?;

    // Ensure Pdfium DLL path is initialized before any PDF operations.
    super::pdf::init_pdfium_path(&app_handle);

    let bytes = tokio::task::spawn_blocking(move || std::fs::read(&asset_path))
        .await
        .map_err(|e| format!("Failed to read PDF file: {e}"))?
        .map_err(|e| format!("Failed to read PDF file: {e}"))?;

    // Pdfium work is blocking; profile off the async runtime.
    tokio::task::spawn_blocking(move || super::pdf_probe::profile_pdf_bytes(&bytes))
        .await
        .map_err(|e| format!("PDF profile task panicked: {e}"))?
}

/// Render all pages of a PDF as PNG images and save them to disk.
///
/// Used by the frontend import flow to convert scanned PDFs into per-page
/// image assets. Each page is rendered at 300 DPI (target width 2550px),
/// saved as a PNG file in the specified output directory.
///
/// # Arguments
/// * `pdf_path` — Absolute filesystem path to the source PDF file
/// * `output_dir` — Directory where PNG files will be saved (created if missing)
/// * `filename_prefix` — Prefix for output filenames (e.g., "document" → "document_page_1.png")
///
/// # Returns
/// A list of `RenderedPage` objects with page numbers and absolute file paths.
#[tauri::command]
pub async fn render_pdf_pages(
    pdf_path: String,
    output_dir: String,
    filename_prefix: String,
    app_handle: tauri::AppHandle,
) -> Result<Vec<RenderedPage>, String> {
    // Ensure Pdfium is initialized
    super::pdf::init_pdfium_path(&app_handle);

    // Create output directory if it doesn't exist
    let out_dir = std::path::PathBuf::from(&output_dir);
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("Failed to create output directory: {e}"))?;

    // Read PDF and render pages in a blocking task.
    let pages = tokio::task::spawn_blocking(move || {
        let bytes =
            std::fs::read(&pdf_path).map_err(|e| format!("Failed to read PDF file: {e}"))?;

        // Check if PDF has quality text (skip rendering if it's a text PDF)
        // This is a safety check — the frontend should only call this for scanned PDFs
        let native_text = super::pdf::extract_pdf_text(&bytes);
        if let Ok(ref text) = native_text {
            if super::pdf::is_quality_text(text) {
                return Err(
                    "PDF has quality native text — not a scanned PDF. Use as PDF asset instead."
                        .to_string(),
                );
            }
        }

        write_rendered_pages_with(
            &out_dir,
            &filename_prefix,
            |visitor| super::pdf::render_pdf_pages_with(&bytes, visitor),
            |path| std::fs::File::create(path),
        )
    })
    .await
    .map_err(|e| format!("PDF render task panicked: {e}"))??;

    Ok(pages)
}

// Cap for one split: a single import must not fill the disk.
const SPLIT_MAX_OUTPUT_BYTES: u64 = 2 * 1024 * 1024 * 1024;
// Free space kept untouched so the split never leaves the volume full.
const SPLIT_FREE_SPACE_RESERVE_BYTES: u64 = 512 * 1024 * 1024;
// A split that runs longer than this is pathological; abort instead of hanging import.
const SPLIT_MAX_DURATION: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// The split budget for one import into `out_dir`: the live free space minus
/// a reserve, capped so one import cannot claim the whole disk, and a time
/// bound. Shared by this command and the Rust ingest service.
pub(crate) fn split_limits_for(out_dir: &std::path::Path) -> super::pdf::SplitLimits {
    let free = fs2::available_space(out_dir).unwrap_or(u64::MAX);
    super::pdf::SplitLimits {
        max_output_bytes: free
            .saturating_sub(SPLIT_FREE_SPACE_RESERVE_BYTES)
            .min(SPLIT_MAX_OUTPUT_BYTES),
        max_duration: SPLIT_MAX_DURATION,
    }
}

/// Split a multi-page PDF into one single-page PDF file per page.
///
/// Each page is preserved as an independent PDF — no rasterization, no
/// recompression. The frontend uses this at import time to decompose a
/// multi-page PDF into one PDF asset per page, keeping the original as the
/// parent. Page order is preserved (1-based `page_number`).
///
/// # Arguments
/// * `pdf_path` - Absolute path to the source PDF.
/// * `output_dir` - Directory where single-page PDFs will be written.
/// * `filename_prefix` - Filename prefix (`"doc"` → `doc_page_1.pdf`).
///
/// # Returns
/// A list of `SplitPage` with page numbers and stored asset paths.
#[tauri::command]
pub async fn split_pdf_pages(
    pdf_path: String,
    output_dir: String,
    filename_prefix: String,
    app_handle: tauri::AppHandle,
) -> Result<Vec<SplitPage>, String> {
    // The source is the freshly-imported file, whose path the import flow now
    // hands over in stored form.
    let pdf_path = crate::path_utils::resolve_asset_path_at_boundary(&pdf_path, &app_handle)?;
    let out_dir = std::path::PathBuf::from(&output_dir);
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("Failed to create output directory: {e}"))?;

    let pages = tokio::task::spawn_blocking(move || -> Result<Vec<SplitPage>, String> {
        let bytes =
            std::fs::read(&pdf_path).map_err(|e| format!("Failed to read PDF file: {e}"))?;

        // Built per call: the budget follows the live free space, capped so one
        // import cannot claim the whole disk. Unknown free space falls back to
        // the cap; free space at or below the reserve yields a zero budget so
        // the split fails cleanly instead of filling the volume.
        let limits = split_limits_for(&out_dir);
        let split = super::pdf::split_pdf_to_files(&bytes, &out_dir, &filename_prefix, &limits)?;

        let mut rendered = Vec::with_capacity(split.len());
        for (page_number, file_path) in split {
            rendered.push(SplitPage {
                page_number,
                pdf_path: normalize_windows_path_string(&file_path),
            });
        }

        Ok(rendered)
    })
    .await
    .map_err(|e| format!("PDF split task panicked: {e}"))??;

    // Each page becomes an asset row, so the paths go back in stored form.
    Ok(pages
        .into_iter()
        .map(|page| SplitPage {
            pdf_path: crate::path_utils::store_asset_path_at_boundary(&page.pdf_path, &app_handle),
            ..page
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ocr::pdf::{visit_rendered_pages, RenderedPageSource};
    use std::path::PathBuf;

    #[test]
    fn the_queue_log_keeps_the_legacy_mode_labels() {
        let label = |mode: Option<&str>| manual_ocr_log_label(manual_ocr_mode(mode));
        assert_eq!(label(None), "Light");
        assert_eq!(label(Some("light")), "Light");
        assert_eq!(label(Some("high")), "High");
        assert_eq!(label(Some("v6_tiny")), "V6Tiny");
    }

    #[test]
    fn only_an_explicit_tiny_mode_selects_the_manual_tiny_contract() {
        use crate::processing::ocr::{ocr_task_contract, OCR_TINY_CONTRACT};
        assert_eq!(
            ocr_task_contract(manual_ocr_mode(Some("v6_tiny"))),
            OCR_TINY_CONTRACT
        );
        assert_eq!(ocr_task_contract(manual_ocr_mode(Some("high"))), "ocr:high");
        for mode in [None, Some("light"), Some("v5_latin"), Some("V6_TINY")] {
            assert_eq!(ocr_task_contract(manual_ocr_mode(mode)), "ocr:light");
        }
    }
    use tempfile::tempdir;

    /// No GLM-OCR key anywhere: the batch waits for the package alone, and
    /// goes on when it is installed.
    #[test]
    fn an_ocrl_batch_waits_for_its_package_and_goes_on_once_it_is_installed() {
        use crate::automation::test_archive::seeded_archive;
        use crate::processing::{commands, ocr::OCR_TINY_CONTRACT, repository};
        let dir = tempdir().unwrap();
        // An archive still without its queue has nothing to wake.
        resume_ocr_waiting_for_the_package(&dir.path().join("new.sqlite"));

        let db_path = seeded_archive(dir.path());
        let conn = commands::open_ready(&db_path).unwrap();
        let collection: String = conn
            .query_row(
                "SELECT i.collection_id FROM assets a JOIN items i ON i.id = a.item_id LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        conn.execute("DELETE FROM extractions", []).unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO app_settings (key, value) VALUES ('ocrl_engine', 'tiny')",
            [],
        )
        .unwrap();
        let operations = ["ocr", "ocr_local_light"].map(String::from);
        let batch = commands::prepare_batch(&conn, "req-1", &[collection], &[], &operations)
            .unwrap()
            .batch_id;
        repository::advance_planning(&conn, &batch, 10, 200).unwrap();
        let snapshot = || commands::batch_snapshot(&conn, &batch).unwrap();
        assert!(snapshot().needs_shared_ocr_engine);
        let blocked = conn
            .execute(
                "UPDATE processing_tasks SET state = 'blocked',
                   last_error_code = 'configuration_required_ocrl'
                 WHERE kind = 'ocr' AND contract_hash = ?1",
                [OCR_TINY_CONTRACT],
            )
            .unwrap() as i64;
        assert!(blocked > 0);
        assert_eq!(snapshot().configuration_blocked_tasks, blocked);

        resume_ocr_waiting_for_the_package(&db_path);
        assert_eq!(snapshot().configuration_blocked_tasks, 0);
        let states: Vec<_> = snapshot()
            .tasks_by_state
            .into_iter()
            .map(|state| (state.name, state.count))
            .collect();
        assert_eq!(states, [("pending".to_string(), blocked)]);
    }

    /// The library waits for the package behind the same hook as the batches.
    #[test]
    fn installing_the_package_wakes_the_library_that_reads_with_ocrl() {
        use crate::processing::commands;
        for (engine, wakes_in_lite) in [("ocrl", true), ("ocrh", false)] {
            let dir = tempdir().unwrap();
            let db_path = crate::automation::test_archive::seeded_archive(dir.path());
            let conn = commands::open_ready(&db_path).unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO app_settings (key, value)
                 VALUES ('library_ocr_engine', ?1), ('ocrl_engine', 'tiny')",
                [engine],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO processing_tasks
                   (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state,
                    last_error_code, created_at, updated_at)
                 VALUES ('t', 'bibliography_extract', 'x', 'bibliography', 'attachment', 'x',
                         'blocked', 'configuration_required_ocr', 1, 1)",
                [],
            )
            .unwrap();
            resume_ocr_waiting_for_the_package(&db_path);
            let state: String = conn
                .query_row(
                    "SELECT state FROM processing_tasks WHERE id = 't'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            // Pro reads with the engine it chose, whatever Lite's setting says.
            let wakes = cfg!(feature = "local-ml") || wakes_in_lite;
            assert_eq!(state, if wakes { "pending" } else { "blocked" }, "{engine}");
        }
    }

    #[test]
    fn ocrh_warns_only_when_it_would_run_locally_without_a_gpu() {
        let warn = |mode, key, gpu| local_ocrh_info(mode, key, gpu).high_on_cpu;
        assert!(warn("local", true, false));
        assert!(
            warn("auto", false, false),
            "auto without a key falls back to local"
        );
        assert!(!warn("auto", true, false), "auto with a key runs remote");
        assert!(!warn("glm_ocr", false, false));
        assert!(!warn("local", false, true), "a GPU runs it in seconds");
        assert!(local_ocrh_info("local", false, true).local_mode);
        assert!(!local_ocrh_info("auto", false, false).local_mode);
    }

    /// Write a JPEG of the given size, roughly what a scanned page looks like.
    fn write_source_image(path: &std::path::Path, width: u32, height: u32) {
        let mut buffer = image::RgbImage::new(width, height);
        for (x, y, pixel) in buffer.enumerate_pixels_mut() {
            // Non-uniform content: a flat fill compresses and decodes far
            // faster than a real scan, which would flatter the numbers.
            *pixel = image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x ^ y) % 256) as u8]);
        }
        image::DynamicImage::ImageRgb8(buffer)
            .save_with_format(path, image::ImageFormat::Jpeg)
            .expect("write source image");
    }

    #[test]
    fn image_thumbnail_name_changes_with_the_asset_path() {
        // An edit writes a new versioned file; the thumbnail must not be reused.
        let first = image_thumbnail_file_name("asset-1", "/a/scan.png");
        let edited = image_thumbnail_file_name("asset-1", "/a/scan_v2.png");

        assert!(first.starts_with("image-asset-1-"));
        assert!(first.ends_with(".png"));
        assert_ne!(first, edited);
    }

    #[test]
    fn render_image_thumbnail_bounds_the_longest_edge() {
        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("scan.jpg");
        let thumb = dir.path().join("thumb.png");
        write_source_image(&source, 3000, 2000);

        render_image_thumbnail(&source.to_string_lossy(), &thumb).expect("render");

        let generated = image::ImageReader::open(&thumb)
            .expect("open thumb")
            .decode()
            .expect("decode thumb");
        assert!(generated.width() <= IMAGE_THUMBNAIL_MAX_EDGE);
        assert!(generated.height() <= IMAGE_THUMBNAIL_MAX_EDGE);
        // Aspect ratio is preserved, so a 3:2 source stays 3:2.
        assert_eq!(generated.width(), IMAGE_THUMBNAIL_MAX_EDGE);
    }

    #[test]
    fn render_image_thumbnail_reports_a_missing_source_instead_of_panicking() {
        let dir = tempdir().expect("tempdir");
        let thumb = dir.path().join("thumb.png");

        let error = render_image_thumbnail("/does/not/exist.png", &thumb).unwrap_err();

        assert!(error.contains("Failed to open image file"), "{error}");
        assert!(!thumb.exists());
    }

    /// A photo as a camera writes it: 800×400 for the person, stored sideways
    /// with orientation 6.
    fn write_camera_photo(path: &std::path::Path) {
        use crate::image_orient::test_support::{camera_jpeg, upright_quadrants};
        std::fs::write(path, camera_jpeg(&upright_quadrants(800, 400), 6)).expect("write photo");
    }

    fn open_thumbnail(path: &std::path::Path) -> image::DynamicImage {
        image::ImageReader::open(path)
            .expect("open thumb")
            .decode()
            .expect("decode thumb")
    }

    /// The name the cache gave a thumbnail before the generator version was
    /// part of the key: the hash of the path alone.
    fn legacy_thumbnail_file_name(asset_id: &str, asset_path: &str) -> String {
        use sha2::{Digest, Sha256};
        format!(
            "image-{asset_id}-{}.png",
            hex::encode(Sha256::digest(asset_path.as_bytes()))
        )
    }

    #[test]
    fn the_thumbnail_of_a_camera_photo_is_upright() {
        use crate::image_orient::test_support::assert_upright_quadrants;

        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("photo.jpg");
        let thumb = dir.path().join("thumb.png");
        write_camera_photo(&source);

        render_image_thumbnail(&source.to_string_lossy(), &thumb).expect("render");

        assert_upright_quadrants(&open_thumbnail(&thumb), 400, 200, "thumbnail");
    }

    #[test]
    fn image_thumbnail_name_keeps_the_shape_the_sync_cleanup_matches() {
        let name = image_thumbnail_file_name("asset-1", "/a/scan.png");

        let hash = name
            .strip_prefix("image-asset-1-")
            .and_then(|rest| rest.strip_suffix(".png"))
            .expect("image-{asset_id}-{hash}.png");
        assert_eq!(hash.len(), 64, "{name}");
        assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()), "{name}");
    }

    #[test]
    fn pdf_thumbnails_rendered_sideways_are_purged_once() {
        let dir = tempdir().expect("tempdir");
        let thumb_dir = dir.path().join("thumbnails");
        std::fs::create_dir_all(&thumb_dir).expect("thumb dir");
        let pdf_thumb = thumb_dir.join("0644e951-f15c-4eb6-bae4-f96f35632120.png");
        let image_thumb = thumb_dir.join(image_thumbnail_file_name(
            "0644e951-f15c-4eb6-bae4-f96f35632120",
            "/a/scan.png",
        ));
        let not_ours = thumb_dir.join("notes.png");
        for path in [&pdf_thumb, &image_thumb, &not_ours] {
            std::fs::write(path, b"png").expect("seed");
        }

        purge_pdf_thumbnails_rendered_sideways(&thumb_dir);

        // Older builds turned landscape pages 90°: those cards render again.
        assert!(!pdf_thumb.exists(), "the PDF thumbnail is rendered again");
        assert!(image_thumb.exists(), "image thumbnails are not PDF renders");
        assert!(not_ours.exists(), "a name that is not an asset id stays");

        // Once purged, a thumbnail rendered upright is a cache hit for good.
        std::fs::write(&pdf_thumb, b"upright").expect("new thumbnail");
        purge_pdf_thumbnails_rendered_sideways(&thumb_dir);
        assert_eq!(std::fs::read(&pdf_thumb).expect("read"), b"upright");
    }

    #[test]
    fn a_thumbnail_cached_by_an_older_generator_is_replaced() {
        use crate::image_orient::test_support::assert_upright_quadrants;

        let dir = tempdir().expect("tempdir");
        let thumb_dir = dir.path().join("thumbnails");
        std::fs::create_dir_all(&thumb_dir).expect("thumb dir");
        let source = dir.path().join("photo.jpg");
        write_camera_photo(&source);
        let source = source.to_string_lossy().into_owned();
        let old = thumb_dir.join(legacy_thumbnail_file_name("asset-1", &source));
        std::fs::write(&old, b"sideways thumbnail").expect("old thumbnail");

        let served = cached_or_new_image_thumbnail(&thumb_dir, "asset-1", &source).expect("thumb");

        assert_ne!(served, old);
        assert!(!old.exists(), "the old thumbnail is left behind");
        assert_upright_quadrants(&open_thumbnail(&served), 400, 200, "regenerated");

        // The second request is a cache hit: same file, nothing rewritten.
        std::fs::write(&served, b"marker").expect("mark the cached file");
        let again = cached_or_new_image_thumbnail(&thumb_dir, "asset-1", &source).expect("thumb");
        assert_eq!(again, served);
        assert_eq!(std::fs::read(&again).expect("read"), b"marker");
    }

    #[test]
    fn regenerating_a_thumbnail_leaves_other_assets_alone() {
        let dir = tempdir().expect("tempdir");
        let thumb_dir = dir.path().join("thumbnails");
        std::fs::create_dir_all(&thumb_dir).expect("thumb dir");
        let source = dir.path().join("photo.jpg");
        write_camera_photo(&source);
        let source = source.to_string_lossy().into_owned();

        let own_old = thumb_dir.join(legacy_thumbnail_file_name("abc", &source));
        let kept = [
            // Ids that only start with this one.
            thumb_dir.join(image_thumbnail_file_name("abc-2", "/a/other.jpg")),
            thumb_dir.join(image_thumbnail_file_name("abcd", "/a/other.jpg")),
            // The PDF thumbnail of the same id, and a name that is not ours.
            thumb_dir.join("abc.png"),
            thumb_dir.join("image-abc-notahash.png"),
        ];
        std::fs::write(&own_old, b"old").expect("own old");
        for path in &kept {
            std::fs::write(path, b"other").expect("other thumbnail");
        }

        let served = cached_or_new_image_thumbnail(&thumb_dir, "abc", &source).expect("thumb");

        assert!(served.exists());
        assert!(!own_old.exists());
        for path in &kept {
            assert!(path.exists(), "{} was deleted", path.display());
        }
    }

    /// Measures what work unit 0 of the collections pagination plan could not:
    /// the per-thumbnail cost of the real decode/resize/encode path, and the
    /// cost of the cache hit that replaces it on a second open.
    ///
    /// Ignored by default — it is a measurement, not an assertion about the
    /// machine it runs on. Run with:
    ///   cargo test --lib image_thumbnail_generation_cost -- --ignored --nocapture
    #[test]
    #[ignore = "measurement, not a correctness assertion"]
    fn image_thumbnail_generation_cost() {
        use std::time::Instant;

        let dir = tempdir().expect("tempdir");
        const SAMPLES: usize = 12;

        for (label, width, height) in [
            ("2 MP  (1600x1200)", 1600u32, 1200u32),
            ("6 MP  (3000x2000)", 3000, 2000),
            ("12 MP (4000x3000)", 4000, 3000),
        ] {
            let mut sources = Vec::new();
            for index in 0..SAMPLES {
                let source = dir.path().join(format!("src-{width}-{index}.jpg"));
                write_source_image(&source, width, height);
                sources.push(source);
            }

            let cold = Instant::now();
            for (index, source) in sources.iter().enumerate() {
                let thumb = dir.path().join(format!("thumb-{width}-{index}.png"));
                render_image_thumbnail(&source.to_string_lossy(), &thumb).expect("render");
            }
            let cold_each = cold.elapsed().as_secs_f64() * 1000.0 / SAMPLES as f64;

            // The cache hit is an existence check, which is what the command
            // does before it ever reaches the decode above.
            let warm = Instant::now();
            for index in 0..SAMPLES {
                let thumb = dir.path().join(format!("thumb-{width}-{index}.png"));
                assert!(thumb.exists());
            }
            let warm_each = warm.elapsed().as_secs_f64() * 1000.0 / SAMPLES as f64;

            println!(
                "{label}: cold {cold_each:>7.2} ms/thumbnail   cached {warm_each:>6.3} ms/thumbnail"
            );
            println!(
                "  10,000 documents, 4 at a time: cold {:>7.1} s   cached {:>5.1} s",
                cold_each * 10_000.0 / 4.0 / 1000.0,
                warm_each * 10_000.0 / 4.0 / 1000.0
            );
        }
    }

    #[test]
    fn pdf_crop_uses_short_incrementing_version_names() {
        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("acta.pdf");
        std::fs::write(&source, b"source").expect("write source");

        let first = next_pdf_crop_path(&source.to_string_lossy());
        assert_eq!(
            first.file_name().and_then(|name| name.to_str()),
            Some("acta_v2.pdf")
        );

        std::fs::write(&first, b"crop").expect("write first crop");
        let second = next_pdf_crop_path(&first.to_string_lossy());
        assert_eq!(
            second.file_name().and_then(|name| name.to_str()),
            Some("acta_v3.pdf")
        );
    }

    struct FakeRenderedPageSource {
        pages: Vec<Vec<u8>>,
        rendered_indexes: Vec<usize>,
        expected_prior_output: Option<PathBuf>,
    }

    impl RenderedPageSource for FakeRenderedPageSource {
        fn page_count(&mut self) -> Result<usize, String> {
            Ok(self.pages.len())
        }

        fn render_page(&mut self, index: usize) -> Result<Vec<u8>, String> {
            if let Some(path) = self.expected_prior_output.as_ref().filter(|_| index == 1) {
                assert_eq!(
                    std::fs::read(path).expect("page 1 written before page 2 renders"),
                    [1]
                );
            }
            self.rendered_indexes.push(index);
            Ok(self.pages[index].clone())
        }
    }

    enum TestWriter {
        File(std::fs::File),
        PrefixThenFail(PrefixThenFailWriter),
    }

    enum CreateFailureTestWriter {
        File(std::fs::File),
    }

    impl std::io::Write for CreateFailureTestWriter {
        fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
            match self {
                Self::File(file) => std::io::Write::write(file, buffer),
            }
        }

        fn flush(&mut self) -> std::io::Result<()> {
            match self {
                Self::File(file) => std::io::Write::flush(file),
            }
        }
    }

    impl std::io::Write for TestWriter {
        fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
            match self {
                Self::File(file) => std::io::Write::write(file, buffer),
                Self::PrefixThenFail(writer) => writer.write(buffer),
            }
        }

        fn flush(&mut self) -> std::io::Result<()> {
            match self {
                Self::File(file) => std::io::Write::flush(file),
                Self::PrefixThenFail(writer) => writer.flush(),
            }
        }
    }

    struct PrefixThenFailWriter {
        file: std::fs::File,
        prefix_len: usize,
        wrote_prefix: bool,
    }

    impl std::io::Write for PrefixThenFailWriter {
        fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
            if self.wrote_prefix {
                return Err(std::io::Error::other("synthetic write failure"));
            }

            let prefix_len = self.prefix_len.min(buffer.len());
            std::io::Write::write_all(&mut self.file, &buffer[..prefix_len])?;
            self.wrote_prefix = true;
            Ok(prefix_len)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            std::io::Write::flush(&mut self.file)
        }
    }

    #[test]
    fn write_rendered_pages_writes_each_page_immediately_with_one_based_names_and_metadata() {
        let output = tempdir().expect("output dir");
        let mut source = FakeRenderedPageSource {
            pages: vec![vec![1], vec![2]],
            rendered_indexes: Vec::new(),
            expected_prior_output: Some(output.path().join("scan_page_1.png")),
        };

        let pages = write_rendered_pages_with(
            output.path(),
            "scan",
            |visitor| visit_rendered_pages(&mut source, visitor),
            |path| std::fs::File::create(path),
        )
        .expect("pages are written");

        assert_eq!(source.rendered_indexes, vec![0, 1]);
        assert_eq!(
            std::fs::read(output.path().join("scan_page_1.png")).expect("page 1"),
            [1]
        );
        assert_eq!(
            std::fs::read(output.path().join("scan_page_2.png")).expect("page 2"),
            [2]
        );
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].page_number, 1);
        assert_eq!(pages[1].page_number, 2);
        assert_eq!(
            pages[0].png_path,
            normalize_windows_path_string(output.path().join("scan_page_1.png"))
        );
        assert_eq!(
            pages[1].png_path,
            normalize_windows_path_string(output.path().join("scan_page_2.png"))
        );
    }

    #[test]
    fn write_rendered_pages_keeps_source_errors_mapped_to_the_existing_command_error() {
        struct FailingSource;

        impl RenderedPageSource for FailingSource {
            fn page_count(&mut self) -> Result<usize, String> {
                Err("source failed".to_string())
            }

            fn render_page(&mut self, _: usize) -> Result<Vec<u8>, String> {
                unreachable!("count failure stops traversal")
            }
        }

        let output = tempdir().expect("output dir");
        let mut source = FailingSource;

        let result = write_rendered_pages_with(
            output.path(),
            "scan",
            |visitor| visit_rendered_pages(&mut source, visitor),
            |path| std::fs::File::create(path),
        );
        let error = match result {
            Err(error) => error,
            Ok(_) => panic!("source failure is returned"),
        };

        assert_eq!(error, "Failed to render PDF pages: source failed");
    }

    #[test]
    fn write_rendered_pages_keeps_prior_output_and_stops_after_a_partial_write_failure() {
        let output = tempdir().expect("output dir");
        let mut source = FakeRenderedPageSource {
            pages: vec![vec![1], vec![2, 3, 4], vec![5]],
            rendered_indexes: Vec::new(),
            expected_prior_output: Some(output.path().join("scan_page_1.png")),
        };

        let result = write_rendered_pages_with(
            output.path(),
            "scan",
            |visitor| visit_rendered_pages(&mut source, visitor),
            |path| {
                if path.file_name().and_then(|name| name.to_str()) == Some("scan_page_2.png") {
                    Ok(TestWriter::PrefixThenFail(PrefixThenFailWriter {
                        file: std::fs::File::create(path)?,
                        prefix_len: 2,
                        wrote_prefix: false,
                    }))
                } else {
                    Ok(TestWriter::File(std::fs::File::create(path)?))
                }
            },
        );
        let error = match result {
            Err(error) => error,
            Ok(_) => panic!("partial write failure is returned"),
        };

        assert_eq!(
            error,
            "Failed to write PNG data for page 2: synthetic write failure"
        );
        assert_eq!(source.rendered_indexes, vec![0, 1]);
        assert_eq!(
            std::fs::read(output.path().join("scan_page_1.png")).expect("page 1"),
            [1]
        );
        assert_eq!(
            std::fs::read(output.path().join("scan_page_2.png")).expect("page 2"),
            [2, 3]
        );
        assert!(!output.path().join("scan_page_3.png").exists());
    }

    #[test]
    fn rendered_page_serializes_to_the_established_ipc_shape() {
        let page = RenderedPage {
            page_number: 7,
            png_path: "C:/output/scan_page_7.png".to_string(),
        };

        let serialized = serde_json::to_value(page).expect("RenderedPage serializes");

        assert_eq!(
            serialized,
            serde_json::json!({
                "page_number": 7,
                "png_path": "C:/output/scan_page_7.png",
            })
        );
    }

    #[test]
    fn write_rendered_pages_stops_after_a_page_two_create_failure() {
        let output = tempdir().expect("output dir");
        let mut source = FakeRenderedPageSource {
            pages: vec![vec![1], vec![2], vec![3]],
            rendered_indexes: Vec::new(),
            expected_prior_output: Some(output.path().join("scan_page_1.png")),
        };

        let result = write_rendered_pages_with(
            output.path(),
            "scan",
            |visitor| visit_rendered_pages(&mut source, visitor),
            |path| {
                if path.file_name().and_then(|name| name.to_str()) == Some("scan_page_2.png") {
                    Err::<CreateFailureTestWriter, _>(std::io::Error::other(
                        "synthetic create failure",
                    ))
                } else {
                    Ok(CreateFailureTestWriter::File(std::fs::File::create(path)?))
                }
            },
        );
        let error = match result {
            Err(error) => error,
            Ok(_) => panic!("create failure is returned"),
        };

        assert_eq!(
            error,
            "Failed to create PNG file for page 2: synthetic create failure"
        );
        assert_eq!(source.rendered_indexes, vec![0, 1]);
        assert_eq!(
            std::fs::read(output.path().join("scan_page_1.png")).expect("page 1"),
            [1]
        );
        assert!(!output.path().join("scan_page_2.png").exists());
        assert!(!output.path().join("scan_page_3.png").exists());
    }
}
