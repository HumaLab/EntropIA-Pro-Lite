pub mod commands;
pub(crate) mod correction_guard;
pub mod download;
#[cfg(feature = "local-ml")]
pub mod engine;
#[cfg(feature = "local-ml")]
pub(crate) mod gemma_gpu;
#[cfg(feature = "local-ml")]
pub(crate) mod gemma_server;
pub mod generation;
pub(crate) mod ocr_correction;
pub mod openrouter;
pub mod project_context;
pub mod prompt;
#[cfg(feature = "paddle-ocr")]
pub(crate) mod qwen_correction;
pub mod reasoning_support;
pub(crate) mod route;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
#[cfg(feature = "local-ml")]
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use once_cell::sync::Lazy;
use regex::Regex;
use rusqlite::params;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;

use crate::nlp::text_provider;
use crate::settings;

#[cfg(feature = "local-ml")]
use self::engine::{FitFailure, LlmConfig, LlmEngine};
use self::generation::{
    render_prompt_from_settings, FlowGenerationConfig, GenerationFlow, OpenRouterGenerationParams,
};
use self::openrouter::{resolve_custom_endpoint, OpenRouterClient, OpenRouterImage};

const LLM_PREFIX: &str = "[llm]";
const LLM_LOCAL_PREFIX: &str = "[llm-local]";
const LLM_CLOUD_PREFIX: &str = "[llm-remote]";
const LLM_TARGET_ASSET: &str = "asset";
const LLM_TARGET_ITEM: &str = "item";
const LLM_TARGET_COLLECTION: &str = "collection";

#[cfg(feature = "local-ml")]
pub(crate) type SharedLocalLlmEngine = Arc<Mutex<LlmEngine>>;

#[cfg(feature = "local-ml")]
static LOCAL_GEMMA_ENGINE: Lazy<Mutex<Option<(SharedLocalLlmEngine, String)>>> =
    Lazy::new(|| Mutex::new(None));

/// Settings key for the local model filename.
pub const LOCAL_MODEL_FILENAME_KEY: &str = "local_model_filename";
/// Settings key for the local model download source URL.
pub const LOCAL_MODEL_SOURCE_URL_KEY: &str = "local_model_source_url";
/// Default public source for the local model (unsloth/gemma-4-E2B-it-GGUF).
pub const DEFAULT_MODEL_SOURCE_URL: &str = "https://huggingface.co/unsloth/gemma-4-E2B-it-GGUF/resolve/main/gemma-4-E2B-it-Q4_K_M.gguf?download=true";
/// Expected filename for the local Gemma GGUF model.
pub const MODEL_FILENAME: &str = "gemma-4-E2B-it-Q4_K_M.gguf";
const LEGACY_MODEL_FILENAMES: &[&str] = &[
    "google_gemma-3-4b-it-Q4_K_M.gguf",
    "gemma-3-4b-it-Q4_K_M.gguf",
];
const LEGACY_MODEL_SOURCE_URLS: &[&str] = &[
    "https://huggingface.co/bartowski/google_gemma-3-4b-it-GGUF/resolve/main/google_gemma-3-4b-it-Q4_K_M.gguf",
    "https://huggingface.co/bartowski/google_gemma-3-4b-it-GGUF/resolve/main/gemma-3-4b-it-Q4_K_M.gguf",
];

pub fn resolve_local_model_filename(conn: Option<&rusqlite::Connection>) -> String {
    let configured = conn
        .and_then(|db| crate::settings::get_setting(db, LOCAL_MODEL_FILENAME_KEY))
        .filter(|value| !value.trim().is_empty());

    match configured.as_deref() {
        Some(value) if LEGACY_MODEL_FILENAMES.contains(&value) => MODEL_FILENAME.to_string(),
        Some(other) => other.to_string(),
        None => MODEL_FILENAME.to_string(),
    }
}

pub fn resolve_local_model_source_url(conn: Option<&rusqlite::Connection>) -> String {
    let configured = conn
        .and_then(|db| crate::settings::get_setting(db, LOCAL_MODEL_SOURCE_URL_KEY))
        .filter(|value| !value.trim().is_empty());

    match configured.as_deref() {
        Some(value) if is_legacy_default_model_source(value) => {
            DEFAULT_MODEL_SOURCE_URL.to_string()
        }
        Some(other) => other.to_string(),
        None => DEFAULT_MODEL_SOURCE_URL.to_string(),
    }
}

fn is_legacy_default_model_source(value: &str) -> bool {
    let trimmed = value.trim();
    LEGACY_MODEL_SOURCE_URLS.contains(&trimmed)
        || trimmed.contains("bartowski/google_gemma-3-4b-it-GGUF")
        || trimmed.contains("gemma-3-4b-it-Q4_K_M.gguf")
        || trimmed.contains("google_gemma-3-4b-it-Q4_K_M.gguf")
}

pub(crate) struct LocalModelDownloadPaths {
    // Read only by the `local-ml` download paths (llm_download_model and
    // ensure_default_model_downloaded_if_missing); the Lite build shares the
    // struct for status validation but never opens the managed directory.
    #[cfg_attr(not(feature = "local-ml"), allow(dead_code))]
    pub(crate) models_dir: std::path::PathBuf,
    pub(crate) destination: std::path::PathBuf,
    pub(crate) temporary: std::path::PathBuf,
}

fn managed_local_models_dir(db_path: &std::path::Path) -> std::path::PathBuf {
    crate::path_utils::models_dir(db_path)
}

fn is_link_or_reparse_point(metadata: &std::fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }

    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }

    #[cfg(not(windows))]
    false
}

fn validate_physical_models_dir(models_dir: &std::path::Path) -> Result<(), String> {
    match std::fs::symlink_metadata(models_dir) {
        Ok(metadata) if is_link_or_reparse_point(&metadata) => {
            Err("Managed models directory must not be a symlink or reparse point".to_string())
        }
        Ok(metadata) if !metadata.is_dir() => {
            Err("Managed models path exists but is not a directory".to_string())
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "Failed to inspect managed models directory {}: {error}",
            models_dir.display()
        )),
    }
}

/// Whether `filename` names a file directly inside its folder: no path, no
/// separator, no drive prefix, no surrounding space.
fn is_plain_basename(filename: &str) -> bool {
    let bytes = filename.as_bytes();
    let has_drive_prefix = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    let is_single_basename = std::path::Path::new(filename)
        .file_name()
        .is_some_and(|name| name == std::ffi::OsStr::new(filename));

    !(filename.is_empty()
        || filename.trim() != filename
        || filename == "."
        || filename == ".."
        || filename.contains('/')
        || filename.contains('\\')
        || has_drive_prefix
        || !is_single_basename)
}

/// A downloaded file whose bytes the caller checks against a pinned hash
/// needs only a plain basename; any extension goes.
fn validate_pinned_model_filename(filename: &str) -> Result<(), String> {
    if !is_plain_basename(filename) {
        return Err(
            "Invalid local model filename: use a basename without paths or separators".to_string(),
        );
    }
    Ok(())
}

fn validate_local_model_filename(filename: &str) -> Result<(), String> {
    if !is_plain_basename(filename) || !filename.ends_with(".gguf") {
        return Err(
            "Invalid local model filename: use a .gguf basename without paths or separators"
                .to_string(),
        );
    }

    Ok(())
}

fn validate_local_model_source_url(source_url: &str) -> Result<(), String> {
    let parsed = reqwest::Url::parse(source_url)
        .map_err(|_| "Invalid local model source URL: use an absolute HTTPS URL".to_string())?;
    if parsed.scheme() != "https" || parsed.host_str().is_none() {
        return Err("Invalid local model source URL: use an absolute HTTPS URL".to_string());
    }
    Ok(())
}

fn prepare_local_model_paths(
    db_path: &std::path::Path,
    filename: &str,
) -> Result<LocalModelDownloadPaths, String> {
    validate_local_model_filename(filename)?;

    let models_dir = managed_local_models_dir(db_path);
    validate_physical_models_dir(&models_dir)?;
    let destination = models_dir.join(filename);
    let temporary = destination.with_extension("download.tmp");
    if destination.parent() != Some(models_dir.as_path())
        || temporary.parent() != Some(models_dir.as_path())
    {
        return Err("Local model download paths must stay inside the models directory".to_string());
    }

    Ok(LocalModelDownloadPaths {
        models_dir,
        destination,
        temporary,
    })
}

pub(crate) fn prepare_local_model_download(
    db_path: &std::path::Path,
    filename: &str,
    source_url: &str,
) -> Result<LocalModelDownloadPaths, String> {
    let paths = prepare_local_model_paths(db_path, filename)?;
    validate_local_model_source_url(source_url)?;
    match std::fs::symlink_metadata(&paths.temporary) {
        Ok(_) => {
            return Err(format!(
                "Local model temporary path already exists: {}",
                paths.temporary.display()
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "Failed to inspect local model temporary path {}: {error}",
                paths.temporary.display()
            ));
        }
    }
    Ok(paths)
}

#[cfg(feature = "local-ml")]
fn persist_default_model_setting_migrations(conn: &rusqlite::Connection) -> Result<(), String> {
    if let Some(filename) = settings::get_setting(conn, LOCAL_MODEL_FILENAME_KEY) {
        if LEGACY_MODEL_FILENAMES.contains(&filename.as_str()) {
            settings::set_setting(conn, LOCAL_MODEL_FILENAME_KEY, MODEL_FILENAME)
                .map_err(|e| format!("Failed to migrate local model filename setting: {e}"))?;
        }
    }
    if let Some(source_url) = settings::get_setting(conn, LOCAL_MODEL_SOURCE_URL_KEY) {
        if is_legacy_default_model_source(&source_url) {
            settings::set_setting(conn, LOCAL_MODEL_SOURCE_URL_KEY, DEFAULT_MODEL_SOURCE_URL)
                .map_err(|e| format!("Failed to migrate local model source URL setting: {e}"))?;
        }
    }
    Ok(())
}

fn should_auto_download_default_model(
    conn: &rusqlite::Connection,
    model_path: &std::path::Path,
) -> bool {
    !model_path.exists()
        && resolve_local_model_filename(Some(conn)) == MODEL_FILENAME
        && resolve_local_model_source_url(Some(conn)) == DEFAULT_MODEL_SOURCE_URL
}

fn existing_supported_local_model_path(
    db_path: &std::path::Path,
    filename: &str,
) -> Result<Option<std::path::PathBuf>, String> {
    validate_local_model_filename(filename)?;
    let path = resolve_model_path(db_path);
    if !path.is_file() {
        return Ok(None);
    }

    let managed_models_dir = managed_local_models_dir(db_path);
    if path.starts_with(&managed_models_dir) {
        validate_physical_models_dir(&managed_models_dir)?;
    }
    Ok(Some(path))
}

#[cfg(feature = "local-ml")]
pub(crate) fn ensure_default_model_downloaded_if_missing(
    conn: &rusqlite::Connection,
    db_path: &std::path::Path,
    app_handle: &AppHandle,
) -> Result<(), String> {
    persist_default_model_setting_migrations(conn)?;
    let filename = resolve_local_model_filename(Some(conn));
    let source_url = resolve_local_model_source_url(Some(conn));
    if existing_supported_local_model_path(db_path, &filename)?.is_some() {
        return Ok(());
    }

    let paths = prepare_local_model_paths(db_path, &filename)?;
    if !should_auto_download_default_model(conn, &paths.destination) {
        return Ok(());
    }

    let download = prepare_local_model_download(db_path, &filename, &source_url)?;
    std::fs::create_dir_all(&download.models_dir).map_err(|e| {
        format!(
            "Failed to create model directory {}: {e}",
            download.models_dir.display()
        )
    })?;
    let download = prepare_local_model_download(db_path, &filename, &source_url)?;
    log::info!(
        target: log_target(LLM_LOCAL_PREFIX),
        "Default Gemma model missing; starting controlled auto-download from default source"
    );
    let managed_dir = self::download::open_managed_models_dir(&download.models_dir)?;
    self::download::download_model_file(
        "llm",
        &source_url,
        managed_dir,
        &filename,
        &download.destination,
        app_handle,
    )
}

/// CPU threads for local generation. llama.cpp defaults to 4 whatever the
/// machine (`GGML_DEFAULT_N_THREADS`), which left most of a 6- to 16-core CPU
/// idle while a RAG answer read its evidence for minutes. Its own CLI uses the
/// physical cores; std only reports logical ones, so take half (SMT gives the
/// math kernels little), never fewer than the old 4, capped where memory
/// bandwidth stops paying.
#[cfg(any(feature = "local-ml", test))]
pub(crate) fn local_llm_threads(logical_cores: usize) -> i32 {
    (logical_cores / 2).clamp(4, 16) as i32
}

/// Sampling seed of every local Gemma generation, CPU and GPU alike.
#[cfg(feature = "local-ml")]
const LOCAL_GEMMA_SEED: u32 = 1234;

/// The interactive local flows (RAG answer and direct answer, intent, query
/// rewrite, help): Gemma on the GPU server when this machine can run it,
/// otherwise in-process on CPU exactly as before. The app log names the
/// backend that served each request and why the GPU was not used.
#[cfg(feature = "local-ml")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn generate_local_chat(
    conn: &rusqlite::Connection,
    db_path: &std::path::Path,
    app_handle: &AppHandle,
    instruction: &str,
    max_tokens: i32,
    n_ctx: u32,
    temperature: f32,
    log_prefix: &str,
) -> Result<String, String> {
    generate_local_chat_with_model(
        conn,
        db_path,
        app_handle,
        instruction,
        max_tokens,
        n_ctx,
        temperature,
        log_prefix,
    )
    .map(|result| result.text)
}

#[cfg(feature = "local-ml")]
pub(crate) struct LocalChatResult {
    pub text: String,
    pub model_id: String,
    pub context_limit: u32,
}

#[cfg(feature = "local-ml")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn generate_local_chat_with_model(
    conn: &rusqlite::Connection,
    db_path: &std::path::Path,
    app_handle: &AppHandle,
    instruction: &str,
    max_tokens: i32,
    n_ctx: u32,
    temperature: f32,
    log_prefix: &str,
) -> Result<LocalChatResult, String> {
    let started = std::time::Instant::now();
    let fallback = match gemma_gpu::generate(
        app_handle,
        db_path,
        instruction,
        max_tokens,
        n_ctx,
        temperature,
        LOCAL_GEMMA_SEED,
    ) {
        Ok(text) => {
            let backend = crate::ocr::llama_gpu::detected()
                .map(|gpu| format!("{:?}", gpu.backend))
                .unwrap_or_default();
            crate::app_logs::info(
                app_handle,
                "llm-local",
                format!(
                    "{log_prefix} Gemma gpu:{backend}: {:.1} s",
                    started.elapsed().as_secs_f32()
                ),
            );
            // gemma_gpu::generate rejects every filename except MODEL_FILENAME.
            return Ok(LocalChatResult {
                text,
                model_id: MODEL_FILENAME.to_owned(),
                context_limit: gemma_gpu::request_window(n_ctx),
            });
        }
        Err(fallback) => fallback,
    };
    // Logged before the CPU run, so the reason survives a CPU failure too.
    crate::app_logs::info(
        app_handle,
        "llm-local",
        format!("{log_prefix} Gemma cpu: {fallback}"),
    );
    let (engine, model_id) = local_gemma_engine_with_model(conn, db_path, app_handle)?;
    let engine = engine
        .lock()
        .map_err(|error| format!("Local LLM engine lock poisoned: {error}"))?;
    let text =
        engine.generate_chat_with_ctx(instruction, max_tokens, n_ctx, temperature, log_prefix)?;
    crate::app_logs::info(
        app_handle,
        "llm-local",
        format!(
            "{log_prefix} Gemma cpu: {:.1} s",
            started.elapsed().as_secs_f32()
        ),
    );
    Ok(LocalChatResult {
        text,
        model_id,
        context_limit: n_ctx,
    })
}

#[cfg(any(feature = "local-ml", test))]
fn resolve_gemma_engine_model(db_path: &std::path::Path) -> (PathBuf, String) {
    let model_path = resolve_model_path(db_path);
    let model = model_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_owned();
    (model_path, model)
}

#[cfg(feature = "local-ml")]
pub(crate) fn get_or_init_local_gemma_engine(
    conn: &rusqlite::Connection,
    db_path: &std::path::Path,
    app_handle: &AppHandle,
) -> Result<SharedLocalLlmEngine, String> {
    local_gemma_engine_with_model(conn, db_path, app_handle).map(|(engine, _)| engine)
}

#[cfg(feature = "local-ml")]
fn local_gemma_engine_with_model(
    conn: &rusqlite::Connection,
    db_path: &std::path::Path,
    app_handle: &AppHandle,
) -> Result<(SharedLocalLlmEngine, String), String> {
    let mut cached = LOCAL_GEMMA_ENGINE
        .lock()
        .map_err(|error| format!("Local Gemma engine cache lock poisoned: {error}"))?;

    if let Some((engine, model)) = cached.as_ref() {
        let (engine, model) = (Arc::clone(engine), model.clone());
        drop(cached);
        crate::processing::usage::select_model(conn, &model);
        return Ok((engine, model));
    }

    ensure_default_model_downloaded_if_missing(conn, db_path, app_handle)?;
    let (model_path, model) = resolve_gemma_engine_model(db_path);
    log::info!(target: "llm-local", "OCRC configured as text-only (multimodal disabled)");
    let engine = LlmEngine::init(LlmConfig {
        model_path,
        n_ctx: 4096,
        n_threads: Some(local_llm_threads(
            std::thread::available_parallelism().map_or(4, |n| n.get()),
        )),
        seed: LOCAL_GEMMA_SEED,
        // Opt-in CUDA builds offload every layer; CPU-only builds stay at 0.
        #[cfg(feature = "cuda")]
        n_gpu_layers: u32::MAX,
        #[cfg(not(feature = "cuda"))]
        n_gpu_layers: 0,
    })?;
    let engine = Arc::new(Mutex::new(engine));
    *cached = Some((Arc::clone(&engine), model.clone()));
    drop(cached);
    crate::processing::usage::select_model(conn, &model);
    Ok((engine, model))
}

/// Whether the local Gemma file is already on disk. Unlike
/// [`get_or_init_local_gemma_engine`] this never starts a download, so an
/// interactive caller (the help chat) can send the person to Modelos locales
/// instead of blocking on several GB.
#[cfg(feature = "local-ml")]
pub(crate) fn local_gemma_model_present(
    conn: &rusqlite::Connection,
    db_path: &std::path::Path,
) -> bool {
    let filename = resolve_local_model_filename(Some(conn));
    matches!(
        existing_supported_local_model_path(db_path, &filename),
        Ok(Some(_))
    )
}

/// Resolved status of the local LLM model on disk.
#[derive(Clone, serde::Serialize)]
pub struct LocalModelInfo {
    pub exists: bool,
    pub available: bool,
    pub can_auto_download: bool,
    pub disabled_reason: Option<String>,
    pub path: String,
    pub size_bytes: Option<u64>,
    pub filename: String,
    pub source_url: String,
}

fn local_model_can_initialize_from_conn(
    conn: &rusqlite::Connection,
    db_path: &std::path::Path,
) -> bool {
    let filename = resolve_local_model_filename(Some(conn));
    let source_url = resolve_local_model_source_url(Some(conn));
    match existing_supported_local_model_path(db_path, &filename) {
        Ok(Some(_)) => return true,
        Ok(None) => {}
        Err(_) => return false,
    }

    let Ok(paths) = prepare_local_model_paths(db_path, &filename) else {
        return false;
    };
    prepare_local_model_download(db_path, &filename, &source_url).is_ok()
        && should_auto_download_default_model(conn, &paths.destination)
}

/// Resolve the expected model path and report whether the file is present.
/// The models directory is created idempotently so callers can open it.
/// Reads `local_model_filename` from settings; falls back to `MODEL_FILENAME`.
pub fn resolve_model_path(db_path: &std::path::Path) -> std::path::PathBuf {
    let app_models_dir = managed_local_models_dir(db_path);
    std::fs::create_dir_all(&app_models_dir).ok();

    let configured_filename = if let Ok(conn) = crate::db::open::open_archive_connection(db_path) {
        resolve_local_model_filename(Some(&conn))
    } else {
        MODEL_FILENAME.to_string()
    };
    let filename = if validate_local_model_filename(&configured_filename).is_ok() {
        configured_filename
    } else {
        MODEL_FILENAME.to_string()
    };

    let current_dir = std::env::current_dir().unwrap_or_default();
    let mut search_paths = vec![
        app_models_dir.join(&filename),
        current_dir.join(&filename),
        current_dir.join(format!("google_{filename}")),
    ];

    if filename == MODEL_FILENAME {
        search_paths.extend(
            LEGACY_MODEL_FILENAMES
                .iter()
                .flat_map(|legacy| [app_models_dir.join(legacy), current_dir.join(legacy)]),
        );
    }

    search_paths
        .iter()
        .find(|path| path.is_file())
        .cloned()
        .unwrap_or_else(|| app_models_dir.join(&filename))
}

/// Build a `LocalModelInfo` snapshot from the current filesystem state.
pub fn get_local_model_info(db_path: &std::path::Path) -> LocalModelInfo {
    let conn = crate::db::open::open_archive_connection(db_path).ok();
    let filename = resolve_local_model_filename(conn.as_ref());
    let source_url = resolve_local_model_source_url(conn.as_ref());

    let (path, disabled_reason, can_auto_download) =
        match existing_supported_local_model_path(db_path, &filename) {
            Ok(Some(path)) => (path, None, false),
            Ok(None) => match prepare_local_model_paths(db_path, &filename) {
                Ok(paths) => {
                    let path = paths.destination;
                    match prepare_local_model_download(db_path, &filename, &source_url) {
                        Ok(_) => {
                            let can_auto_download = conn
                                .as_ref()
                                .map(|conn| should_auto_download_default_model(conn, &path))
                                .unwrap_or(false);
                            (path, None, can_auto_download)
                        }
                        Err(error) => (path, Some(error), false),
                    }
                }
                Err(error) => (
                    managed_local_models_dir(db_path).join(MODEL_FILENAME),
                    Some(error),
                    false,
                ),
            },
            Err(error) => {
                let safe_filename = if validate_local_model_filename(&filename).is_ok() {
                    filename.as_str()
                } else {
                    MODEL_FILENAME
                };
                (
                    managed_local_models_dir(db_path).join(safe_filename),
                    Some(error),
                    false,
                )
            }
        };

    let exists = disabled_reason.is_none() && path.is_file();
    let size_bytes = exists
        .then(|| std::fs::metadata(&path).ok().map(|metadata| metadata.len()))
        .flatten();
    let reported_filename = if disabled_reason.is_some() {
        filename
    } else {
        path.file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| MODEL_FILENAME.to_string())
    };

    LocalModelInfo {
        exists,
        available: exists || can_auto_download,
        can_auto_download,
        disabled_reason,
        path: path.to_string_lossy().to_string(),
        size_bytes,
        filename: reported_filename,
        source_url,
    }
}

fn llm_prefix(use_cloud: bool) -> &'static str {
    if use_cloud {
        LLM_CLOUD_PREFIX
    } else {
        LLM_LOCAL_PREFIX
    }
}

fn llm_job_suffix(job: &LlmJob) -> Option<&'static str> {
    match job {
        LlmJob::CorrectOcrAsset { .. } => Some("correction"),
        LlmJob::Summarize { .. } | LlmJob::SummarizeAsset { .. } => Some("summary"),
        LlmJob::ExtractTriples { .. } | LlmJob::ExtractTriplesAsset { .. } => Some("triples"),
        _ => None,
    }
}

fn llm_job_prefix(use_cloud: bool, job: &LlmJob) -> String {
    match llm_job_suffix(job) {
        Some(suffix) => format!("{}[{}]", llm_prefix(use_cloud), suffix),
        None => llm_prefix(use_cloud).to_string(),
    }
}

/// Facade target for a legacy log prefix. The facade formats stderr as
/// `[<target>] <message>`, so a compound prefix like `[llm-local][correction]`
/// keeps its old byte-identical line only when the outer brackets are the
/// facade's own: stripping them leaves `llm-local][correction`.
fn log_target(prefix: &str) -> &str {
    prefix
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(prefix)
}

// ---------------------------------------------------------------------------
// Job definition
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub enum LlmJob {
    ExtractEntities {
        item_id: String,
    },
    #[allow(dead_code)] // Future: entity consolidation via LLM review (not yet wired)
    ConsolidateEntities {
        item_id: String,
        candidate_entities_json: String,
    },
    ExtractTriples {
        item_id: String,
    },
    Summarize {
        item_id: String,
    },
    Classify {
        item_id: String,
        categories: Vec<String>,
    },
    Ask {
        collection_id: String,
        question: String,
    },
    // Asset-level variants — operate on a single asset/page instead of the whole item.
    // These use get_asset_text() which only fetches text for the specified asset,
    // avoiding context-window overflow on multi-page documents.
    CorrectOcrAsset {
        asset_id: String,
    },
    ExtractEntitiesAsset {
        asset_id: String,
    },
    #[allow(dead_code)] // Future: entity consolidation via LLM review (not yet wired)
    ConsolidateEntitiesAsset {
        asset_id: String,
        candidate_entities_json: String,
    },
    ExtractTriplesAsset {
        asset_id: String,
    },
    /// Batch-only (T-51): the schema's fields as the prompt sees them
    /// (name, description, repeatable plus type/required/allowed values).
    ExtractSchemaAsset {
        asset_id: String,
        fields: Vec<prompt::SchemaPromptField>,
        clarifications: String,
        output_example_json: String,
        /// Provider-specific override resolved by the schema executor.
        model: Option<String>,
    },
    SummarizeAsset {
        asset_id: String,
    },
}

impl LlmJob {
    fn job_name(&self) -> &'static str {
        match self {
            LlmJob::ExtractEntities { .. } => "extract_entities",
            LlmJob::ConsolidateEntities { .. } => "consolidate_entities",
            LlmJob::ExtractTriples { .. } => "extract_triples",
            LlmJob::Summarize { .. } => "summarize",
            LlmJob::Classify { .. } => "classify",
            LlmJob::Ask { .. } => "ask",
            LlmJob::CorrectOcrAsset { .. } => "correct_ocr",
            LlmJob::ExtractEntitiesAsset { .. } => "extract_entities",
            LlmJob::ConsolidateEntitiesAsset { .. } => "consolidate_entities",
            LlmJob::ExtractTriplesAsset { .. } => "extract_triples",
            LlmJob::ExtractSchemaAsset { .. } => "extract_schema",
            LlmJob::SummarizeAsset { .. } => "summarize",
        }
    }

    /// Returns the ID used as the event/persistence target.
    /// For asset-level jobs, this is the asset_id; for item-level, the item_id.
    fn target_id(&self) -> &str {
        match self {
            LlmJob::ExtractEntities { item_id }
            | LlmJob::ConsolidateEntities { item_id, .. }
            | LlmJob::ExtractTriples { item_id }
            | LlmJob::Summarize { item_id }
            | LlmJob::Classify { item_id, .. } => item_id,
            LlmJob::Ask { collection_id, .. } => collection_id,
            LlmJob::CorrectOcrAsset { asset_id }
            | LlmJob::ExtractEntitiesAsset { asset_id }
            | LlmJob::ConsolidateEntitiesAsset { asset_id, .. }
            | LlmJob::ExtractTriplesAsset { asset_id }
            | LlmJob::ExtractSchemaAsset { asset_id, .. }
            | LlmJob::SummarizeAsset { asset_id } => asset_id,
        }
    }

    fn target_type(&self) -> &'static str {
        match self {
            LlmJob::ExtractEntities { .. }
            | LlmJob::ConsolidateEntities { .. }
            | LlmJob::ExtractTriples { .. }
            | LlmJob::Summarize { .. }
            | LlmJob::Classify { .. } => LLM_TARGET_ITEM,
            LlmJob::Ask { .. } => LLM_TARGET_COLLECTION,
            LlmJob::CorrectOcrAsset { .. }
            | LlmJob::ExtractEntitiesAsset { .. }
            | LlmJob::ConsolidateEntitiesAsset { .. }
            | LlmJob::ExtractTriplesAsset { .. }
            | LlmJob::ExtractSchemaAsset { .. }
            | LlmJob::SummarizeAsset { .. } => LLM_TARGET_ASSET,
        }
    }
}

// ---------------------------------------------------------------------------
// Event payloads
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize)]
pub struct LlmProgressPayload {
    pub id: String,
    pub job: String,
    pub pct: u8,
}

#[derive(Clone, Serialize)]
pub struct LlmCompletePayload {
    pub id: String,
    pub job: String,
    pub result: String,
    /// A code the frontend turns into a message, e.g. `correction_grown:2.40`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
}

/// The notice of a correction committed with more than twice the source
/// words: the corrector saw the page image, so it may have recovered lines
/// the OCR missed, and the user is asked to review it.
pub(crate) fn correction_notice(ratio: f64) -> String {
    format!("correction_grown:{ratio:.2}")
}

#[derive(Clone, Serialize)]
pub struct LlmErrorPayload {
    pub id: String,
    pub job: String,
    pub error: String,
}
/// Failure of a managed LLM model download (`llm:download_error`).
#[cfg(feature = "local-ml")]
pub type LlmDownloadErrorPayload = download::ModelDownloadErrorPayload;

fn emit_progress(app_handle: &AppHandle, id: &str, job: &str, pct: u8) {
    if pct == 0 || pct == 10 || pct == 100 {
        crate::app_logs::info(app_handle, "llm", format!("{job} id={id} progreso={pct}%"));
    }
    let _ = app_handle.emit(
        "llm:progress",
        LlmProgressPayload {
            id: id.to_string(),
            job: job.to_string(),
            pct,
        },
    );
}

fn emit_complete(
    app_handle: &AppHandle,
    id: &str,
    job: &str,
    result: &str,
    notice: Option<String>,
) {
    crate::app_logs::info(
        app_handle,
        "llm",
        format!("{job} completado para id={id}, caracteres={}", result.len()),
    );
    let _ = app_handle.emit(
        "llm:complete",
        LlmCompletePayload {
            id: id.to_string(),
            job: job.to_string(),
            result: result.to_string(),
            notice,
        },
    );
}

fn emit_error(app_handle: &AppHandle, id: &str, job: &str, error: &str) {
    crate::app_logs::error(
        app_handle,
        "llm",
        format!("{job} falló para id={id}: {error}"),
    );
    let _ = app_handle.emit(
        "llm:error",
        LlmErrorPayload {
            id: id.to_string(),
            job: job.to_string(),
            error: error.to_string(),
        },
    );
}

// ---------------------------------------------------------------------------
// Result retrieval (for UI hydration after page reload)
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize)]
pub struct LlmResultEntry {
    pub target_id: String,
    pub target_type: String,
    pub job_type: String,
    pub result: String,
    pub created_at: i64,
}

/// Fetch the latest LLM result for a given target (item or collection) and
/// optional job type. Returns `None` if no result is found.
pub fn get_latest_result(
    conn: &rusqlite::Connection,
    target_type: &str,
    target_id: &str,
    job_type: Option<&str>,
) -> Result<Option<LlmResultEntry>, String> {
    let row = if let Some(jt) = job_type {
        conn.query_row(
            "SELECT target_id, target_type, job_type, result, created_at
             FROM llm_results
             WHERE target_type = ?1 AND target_id = ?2 AND job_type = ?3
             ORDER BY created_at DESC LIMIT 1",
            params![target_type, target_id, jt],
            |row| {
                Ok(LlmResultEntry {
                    target_id: row.get(0)?,
                    target_type: row.get(1)?,
                    job_type: row.get(2)?,
                    result: row.get(3)?,
                    created_at: row.get(4)?,
                })
            },
        )
    } else {
        conn.query_row(
            "SELECT target_id, target_type, job_type, result, created_at
             FROM llm_results
             WHERE target_type = ?1 AND target_id = ?2
             ORDER BY created_at DESC LIMIT 1",
            params![target_type, target_id],
            |row| {
                Ok(LlmResultEntry {
                    target_id: row.get(0)?,
                    target_type: row.get(1)?,
                    job_type: row.get(2)?,
                    result: row.get(3)?,
                    created_at: row.get(4)?,
                })
            },
        )
    };

    match row {
        Ok(entry) => Ok(Some(entry)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(format!("Failed to query llm_results: {e}")),
    }
}

/// Fetch all latest LLM results for a given target (one per job_type).
pub fn get_all_results_for_target(
    conn: &rusqlite::Connection,
    target_type: &str,
    target_id: &str,
) -> Result<Vec<LlmResultEntry>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT target_id, target_type, job_type, result, created_at
             FROM llm_results
             WHERE target_type = ?1 AND target_id = ?2
             ORDER BY created_at DESC",
        )
        .map_err(|e| format!("Failed to prepare llm_results query: {e}"))?;

    let rows = stmt
        .query_map(params![target_type, target_id], |row| {
            Ok(LlmResultEntry {
                target_id: row.get(0)?,
                target_type: row.get(1)?,
                job_type: row.get(2)?,
                result: row.get(3)?,
                created_at: row.get(4)?,
            })
        })
        .map_err(|e| format!("Failed to query llm_results: {e}"))?;

    let mut results = Vec::new();
    let mut seen_job_types = std::collections::HashSet::new();
    for entry in rows.flatten() {
        // Keep only the latest result per job_type (DESC order means first is latest)
        if seen_job_types.insert(entry.job_type.clone()) {
            results.push(entry);
        }
    }

    Ok(results)
}

// ---------------------------------------------------------------------------
// Persistence
// ---------------------------------------------------------------------------

/// Persist an LLM result to the database. Uses INSERT OR REPLACE so the
/// latest result per (target, job_type) pair is always kept.
fn persist_result(
    conn: &rusqlite::Connection,
    target_type: &str,
    target_id: &str,
    job_type: &str,
    result: &str,
) -> Result<(), String> {
    let id = format!("llr-{target_type}-{target_id}-{job_type}");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;

    conn.execute(
        "INSERT INTO llm_results (id, target_id, target_type, job_type, result, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET target_id=excluded.target_id, target_type=excluded.target_type, job_type=excluded.job_type, result=excluded.result, created_at=excluded.created_at",
        params![id, target_id, target_type, job_type, result, now],
    )
    .map_err(|e| format!("Failed to persist LLM result: {e}"))?;

    Ok(())
}

struct JobExecutionOutput {
    output: String,
    ocr_extraction_snapshot: Option<String>,
    /// The engine that ran a correction job; `None` for every other job.
    correction_engine: Option<CorrectionEngine>,
    /// Something the user should know about a finished job (a correction
    /// that grew past the word band, see [`correction_notice`]).
    notice: Option<String>,
}

fn persist_generated_job_output(
    conn: &rusqlite::Connection,
    job: &LlmJob,
    generated: &JobExecutionOutput,
) -> Result<String, String> {
    match job {
        LlmJob::CorrectOcrAsset { asset_id } => {
            let expected_extraction =
                generated
                    .ocr_extraction_snapshot
                    .as_deref()
                    .ok_or_else(|| {
                        "OCR correction completion is missing its extraction snapshot".to_string()
                    })?;
            let engine = generated.correction_engine.as_ref().ok_or_else(|| {
                "OCR correction completion is missing the engine that ran it".to_string()
            })?;
            let corrected = ocr_correction::commit_asset_correction_if_current(
                conn,
                asset_id,
                &generated.output,
                expected_extraction,
            )?;
            crate::asset_history::record_best_effort(
                conn,
                &ocr_correction_history_event(conn, asset_id, engine)
                    .input_sha256(Some(crate::asset_history::sha256_hex(
                        expected_extraction.as_bytes(),
                    )))
                    .output_text(&corrected),
            );
            Ok(corrected)
        }
        LlmJob::SummarizeAsset { asset_id } => {
            persist_asset_summary(conn, asset_id, &generated.output)?;
            Ok(generated.output.clone())
        }
        _ => {
            persist_result(
                conn,
                job.target_type(),
                job.target_id(),
                job.job_name(),
                &generated.output,
            )?;
            Ok(generated.output.clone())
        }
    }
}

#[cfg(test)]
fn persist_completed_job_output(
    conn: &rusqlite::Connection,
    job: &LlmJob,
    output: &str,
) -> Result<String, String> {
    let (ocr_extraction_snapshot, correction_engine) = match job {
        LlmJob::CorrectOcrAsset { asset_id } => (
            Some(text_provider::get_asset_text(conn, asset_id)?),
            Some(CorrectionEngine::remote("test/model".to_string(), false)),
        ),
        _ => (None, None),
    };
    persist_generated_job_output(
        conn,
        job,
        &JobExecutionOutput {
            output: output.to_string(),
            ocr_extraction_snapshot,
            correction_engine,
            notice: None,
        },
    )
}

pub fn ensure_llm_results_schema(conn: &rusqlite::Connection) -> Result<(), String> {
    ocr_correction::ensure_schema(conn)?;
    let table_exists: bool = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='llm_results' LIMIT 1",
            [],
            |_row| Ok(true),
        )
        .unwrap_or(false);

    if !table_exists {
        conn.execute_batch(
            "CREATE TABLE llm_results (
                id TEXT PRIMARY KEY,
                target_id TEXT NOT NULL,
                target_type TEXT NOT NULL CHECK(target_type IN ('asset', 'item', 'collection', 'unknown')),
                job_type TEXT NOT NULL,
                result TEXT NOT NULL,
                created_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_llm_results_target ON llm_results(target_id);
             CREATE INDEX IF NOT EXISTS idx_llm_results_target_typed ON llm_results(target_type, target_id, job_type);",
        )
        .map_err(|e| format!("Failed to create llm_results table: {e}"))?;
        return Ok(());
    }

    let has_target_type: bool = conn
        .prepare("SELECT target_type FROM llm_results LIMIT 0")
        .map(|mut stmt| {
            let _ = stmt.query_map([], |_| Ok(()));
            true
        })
        .unwrap_or(false);

    if !has_target_type {
        conn.execute_batch(
            "BEGIN TRANSACTION;
             CREATE TABLE llm_results_v2 (
                id TEXT PRIMARY KEY,
                target_id TEXT NOT NULL,
                target_type TEXT NOT NULL CHECK(target_type IN ('asset', 'item', 'collection', 'unknown')),
                job_type TEXT NOT NULL,
                result TEXT NOT NULL,
                created_at INTEGER NOT NULL
             );
             INSERT INTO llm_results_v2 (id, target_id, target_type, job_type, result, created_at)
             SELECT
                id,
                target_id,
                CASE
                    WHEN EXISTS (SELECT 1 FROM assets a WHERE a.id = llm_results.target_id) THEN 'asset'
                    WHEN EXISTS (SELECT 1 FROM items i WHERE i.id = llm_results.target_id) THEN 'item'
                    WHEN EXISTS (SELECT 1 FROM collections c WHERE c.id = llm_results.target_id) THEN 'collection'
                    ELSE 'unknown'
                END,
                job_type,
                result,
                CASE
                    WHEN created_at > 0 AND created_at < 1000000000000 THEN created_at * 1000
                    ELSE created_at
                END
             FROM llm_results;
             DROP TABLE llm_results;
             ALTER TABLE llm_results_v2 RENAME TO llm_results;
             CREATE INDEX IF NOT EXISTS idx_llm_results_target ON llm_results(target_id);
             CREATE INDEX IF NOT EXISTS idx_llm_results_target_typed ON llm_results(target_type, target_id, job_type);
             COMMIT;",
        )
        .map_err(|e| format!("Failed to migrate llm_results table: {e}"))?;
        return Ok(());
    }

    conn.execute_batch(
        "UPDATE llm_results
         SET target_type = 'unknown'
         WHERE target_type NOT IN ('asset', 'item', 'collection', 'unknown');
         UPDATE llm_results
         SET created_at = created_at * 1000
         WHERE created_at > 0 AND created_at < 1000000000000;
         CREATE INDEX IF NOT EXISTS idx_llm_results_target ON llm_results(target_id);
         CREATE INDEX IF NOT EXISTS idx_llm_results_target_typed ON llm_results(target_type, target_id, job_type);",
    )
    .map_err(|e| format!("Failed to normalize llm_results table: {e}"))?;

    Ok(())
}

// ---------------------------------------------------------------------------
// Parse LLM triples JSON and store in the `triples` table
// ---------------------------------------------------------------------------

/// A single triple parsed from the LLM JSON response.
/// Fields use `#[serde(default)]` so incomplete triples (missing object, etc.)
/// deserialize with empty strings instead of failing the entire array.
/// Incomplete triples are filtered out after parsing.
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LlmTriple {
    #[serde(default, alias = "sujeto")]
    pub subject: String,
    #[serde(default, alias = "predicado")]
    pub predicate: String,
    #[serde(default, alias = "objeto")]
    pub object: String,
    /// The sentence the model built the triple from, verbatim (0062). Optional:
    /// custom prompts and older outputs do not return it.
    #[serde(default, alias = "evidencia", skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
}

static TRAILING_COMMA_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r",\s*([}\]])").expect("valid trailing comma regex"));
static MISSING_OBJECT_COMMA_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"}\s*\{").expect("valid missing object comma regex"));

impl LlmTriple {
    fn cleaned(mut self) -> Option<Self> {
        self.subject = self.subject.trim().to_string();
        self.predicate = self.predicate.trim().to_string();
        self.object = self.object.trim().to_string();
        self.evidence = self
            .evidence
            .map(|evidence| evidence.trim().to_string())
            .filter(|evidence| !evidence.is_empty());

        if self.subject.is_empty() || self.predicate.is_empty() || self.object.is_empty() {
            return None;
        }

        Some(self)
    }
}

fn strip_markdown_fences(text: &str) -> String {
    let trimmed = text.trim();
    if !trimmed.starts_with("```") {
        return trimmed.to_string();
    }

    let without_opening = trimmed
        .strip_prefix("```")
        .unwrap_or(trimmed)
        .trim_start_matches("json")
        .trim_start_matches("JSON")
        .trim_start_matches("javascript")
        .trim_start_matches("js")
        .trim();

    without_opening
        .strip_suffix("```")
        .unwrap_or(without_opening)
        .trim()
        .to_string()
}

fn normalize_jsonish(text: &str) -> String {
    let normalized_quotes = text
        .replace(['“', '”', '„', '‟'], "\"")
        .replace(['’', '‘', '‚', '‛'], "'");

    let without_trailing_commas = TRAILING_COMMA_RE
        .replace_all(normalized_quotes.trim(), "$1")
        .into_owned();

    MISSING_OBJECT_COMMA_RE
        .replace_all(&without_trailing_commas, "},{")
        .into_owned()
}

/// Balanced `open...close` spans of a model output, in order. Lets strict parsers
/// (intent classifier, schema extraction) tolerate prose around the JSON.
/// Delimiters inside JSON strings (with `\` escapes) never open, close, or
/// end a span.
fn extract_balanced_spans(text: &str, open: char, close: char) -> Vec<String> {
    let mut spans = Vec::new();
    let mut depth = 0usize;
    let mut start = None;
    let mut in_string = false;
    let mut escape = false;

    for (i, ch) in text.char_indices() {
        if in_string {
            if escape {
                escape = false;
                continue;
            }

            match ch {
                '\\' => escape = true,
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }

        if ch == '"' {
            in_string = true;
        } else if ch == open {
            if depth == 0 {
                start = Some(i);
            }
            depth += 1;
        } else if ch == close {
            if depth == 0 {
                continue;
            }
            depth -= 1;
            if depth == 0 {
                if let Some(span_start) = start.take() {
                    spans.push(text[span_start..=i].to_string());
                }
            }
        }
    }

    spans
}

/// Balanced `{...}` spans of a model output, in order. Lets strict parsers
/// (intent classifier, schema extraction) tolerate prose around the JSON.
pub(crate) fn extract_json_objects(text: &str) -> Vec<String> {
    extract_balanced_spans(text, '{', '}')
}

/// Balanced top-level `[...]` spans of a model output, in order — the array
/// twin of [`extract_json_objects`]. Schema extraction parses the first span
/// that parses, so prose holding a `]` cannot glue itself onto the array.
pub(crate) fn extract_json_arrays(text: &str) -> Vec<String> {
    extract_balanced_spans(text, '[', ']')
}

fn parse_single_triple(raw: &str) -> Option<LlmTriple> {
    let normalized = normalize_jsonish(raw);
    serde_json::from_str::<LlmTriple>(&normalized)
        .ok()
        .and_then(LlmTriple::cleaned)
}

fn dedupe_triples(triples: Vec<LlmTriple>) -> Vec<LlmTriple> {
    let mut seen = HashSet::new();
    let mut deduped = Vec::new();

    for triple in triples {
        let key = (
            triple.subject.to_lowercase(),
            triple.predicate.to_lowercase(),
            triple.object.to_lowercase(),
        );
        if seen.insert(key) {
            deduped.push(triple);
        }
    }

    deduped
}

/// Parse the JSON array of triples returned by Gemma 4.
///
/// The LLM is prompted to return `[{"subject": ..., "predicate": ..., "object": ...}]`.
/// This function is tolerant: it strips markdown fences and trailing text,
/// and parses each triple individually so one bad entry doesn't spoil the rest.
fn parse_triples_json(raw: &str, log_prefix: &str) -> Vec<LlmTriple> {
    let content = strip_markdown_fences(raw);
    let normalized_content = normalize_jsonish(&content);

    let json_candidate = if let Some(start) = normalized_content.find('[') {
        if let Some(end) = normalized_content[start..].rfind(']') {
            normalized_content[start..=start + end].to_string()
        } else {
            normalized_content.clone()
        }
    } else if let (Some(start), Some(end)) =
        (normalized_content.find('{'), normalized_content.rfind('}'))
    {
        format!("[{}]", &normalized_content[start..=end])
    } else {
        normalized_content.clone()
    };

    // Try parsing the whole array first (fast path).
    // With #[serde(default)] on LlmTriple, incomplete triples become empty-string fields
    // instead of causing a parse error.
    match serde_json::from_str::<Vec<LlmTriple>>(&json_candidate) {
        Ok(triples) => dedupe_triples(triples.into_iter().filter_map(LlmTriple::cleaned).collect()),
        Err(_) => {
            // Fast path failed — parse each object individually so one bad triple
            // doesn't spoil the rest. Gemma sometimes omits fields or produces
            // malformed entries in the middle of an otherwise valid array.
            let valid_triples = dedupe_triples(
                extract_json_objects(&normalized_content)
                    .into_iter()
                    .filter_map(|obj| parse_single_triple(&obj))
                    .collect(),
            );

            if valid_triples.is_empty() {
                log::warn!(
                    target: log_target(&format!("{log_prefix}[triples]")),
                    "failed to parse any triples"
                );
                log::debug!(
                    target: log_target(&format!("{log_prefix}[triples]")),
                    "normalized_len={}, candidate_len={}",
                    normalized_content.chars().count(),
                    json_candidate.chars().count(),
                );
            } else {
                log::debug!(
                    target: log_target(&format!("{log_prefix}[triples]")),
                    "parse fallback ok: parsed={}, object_candidates={}, candidate_len={}",
                    valid_triples.len(),
                    normalized_content.matches('{').count(),
                    json_candidate.chars().count(),
                );
            }

            valid_triples
        }
    }
}

fn fn_uuid_v4() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn fn_now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

/// Store parsed LLM triples into the `triples` table for an item-level job.
/// Deletes existing triples for the item before inserting new ones.
fn store_triples_for_item(
    conn: &rusqlite::Connection,
    item_id: &str,
    raw_json: &str,
    log_prefix: &str,
) -> Result<usize, String> {
    let triples = parse_triples_json(raw_json, log_prefix);

    // Delete old triples for this item (no asset_id filter => item-level)
    conn.execute("DELETE FROM triples WHERE item_id = ?1", params![item_id])
        .map_err(|e| format!("Failed to delete old triples for item: {e}"))?;

    let mut count = 0;
    for triple in &triples {
        conn.execute(
            "INSERT INTO triples (id, item_id, subject, predicate, object, created_at, evidence_text)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                fn_uuid_v4(),
                item_id,
                triple.subject,
                triple.predicate,
                triple.object,
                fn_now_millis(),
                triple.evidence,
            ],
        )
        .map_err(|e| format!("Failed to insert triple: {e}"))?;
        count += 1;
    }
    Ok(count)
}

/// Store parsed LLM triples into the `triples` table for an asset-level job.
/// Deletes existing triples for the specific asset before inserting new ones.
fn store_triples_for_asset(
    conn: &rusqlite::Connection,
    item_id: &str,
    asset_id: &str,
    raw_json: &str,
    log_prefix: &str,
) -> Result<usize, String> {
    let triples = parse_triples_json(raw_json, log_prefix);
    replace_triples_for_asset(conn, item_id, asset_id, &triples)?;
    Ok(triples.len())
}

/// Delete+insert of one asset's triples with no transaction of its own, for
/// callers that already hold one (the batch queue commit).
/// The history row of an LLM flow over one asset: the engine and model the
/// settings select for that flow. Under `llm_mode = auto` (Pro) the engine is
/// chosen per run, so the row names both candidates. The model is the one the
/// request resolver picks — the custom-server slot on a custom server — so a
/// custom run never records the OpenRouter model. When the resolver fails
/// (`no_model_for_provider` and the other typed route errors) the job has
/// already failed, and the error propagates instead of a row.
pub(crate) fn llm_history_event(
    conn: &rusqlite::Connection,
    asset_id: &str,
    process: &str,
    flow: generation::GenerationFlow,
) -> Result<crate::asset_history::ProcessEvent, String> {
    use crate::asset_history::ProcessEvent;
    let mode = if cfg!(feature = "local-ml") {
        settings::get_setting(conn, "llm_mode").unwrap_or_else(|| "local".to_string())
    } else {
        "openrouter".to_string()
    };
    // The history names the model the request resolved. It runs after the
    // result exists, so it never fails: if the custom slot no longer resolves
    // (settings changed mid-run, or a local/auto run that never used it) it
    // falls back to the stored settings rather than discarding the result.
    let remote_request = generation::generation_config_for_remote_request(conn, flow);
    let remote = remote_request
        .clone()
        .unwrap_or_else(|_| generation::generation_config_from_settings(conn, flow));
    let local_model = resolve_local_model_filename(Some(conn));
    let event = match mode.as_str() {
        "openrouter" => {
            ProcessEvent::new(asset_id, process, "OpenRouter API").model(remote.model.clone())
        }
        "auto" => ProcessEvent::new(
            asset_id,
            process,
            "LLM local (llama.cpp) u OpenRouter API (auto)",
        )
        // Without a usable remote model, auto can only have run locally.
        .model(if remote_request.is_ok() {
            remote.model.clone()
        } else {
            local_model.clone()
        }),
        _ => {
            ProcessEvent::new(asset_id, process, "LLM local (llama.cpp)").model(local_model.clone())
        }
    };
    let mut params = serde_json::json!({
        "llmMode": mode,
        "temperature": remote.params.temperature,
        "maxTokens": remote.params.max_tokens,
    });
    if mode == "auto" {
        params["localModel"] = serde_json::json!(local_model);
    }
    Ok(event.params(params))
}

/// The history row of one OCR correction, stamped from the engine that
/// actually ran it (R21). Built from the `llm_mode` setting it claimed local
/// processing for text that had been sent to OpenRouter.
pub(crate) fn ocr_correction_history_event(
    conn: &rusqlite::Connection,
    asset_id: &str,
    engine: &CorrectionEngine,
) -> crate::asset_history::ProcessEvent {
    let remote = generation::generation_config_from_settings(
        conn,
        generation::GenerationFlow::OcrCorrection,
    );
    crate::asset_history::ProcessEvent::new(
        asset_id,
        crate::asset_history::PROCESS_OCR_CORRECTION,
        engine.tool,
    )
    .model(engine.model.clone())
    .params(serde_json::json!({
        "local": engine.local,
        "maxTokens": remote.params.max_tokens,
    }))
}

/// UTF-16 span (end exclusive) of `evidence` in `text`, matching words exactly
/// and any run of whitespace as any other. `None` when it does not occur, so a
/// reader never highlights a wrong span.
fn evidence_span(text: &str, evidence: &str) -> Option<(usize, usize)> {
    let words: Vec<String> = evidence.split_whitespace().map(regex::escape).collect();
    if words.is_empty() {
        return None;
    }
    let pattern = Regex::new(&words.join(r"\s+")).ok()?;
    let found = pattern.find(text)?;
    let utf16 = |byte: usize| text[..byte].encode_utf16().count();
    Some((utf16(found.start()), utf16(found.end())))
}

pub(crate) fn replace_triples_for_asset(
    conn: &rusqlite::Connection,
    item_id: &str,
    asset_id: &str,
    triples: &[LlmTriple],
) -> Result<(), String> {
    conn.execute(
        "DELETE FROM triples WHERE item_id = ?1 AND asset_id = ?2",
        params![item_id, asset_id],
    )
    .map_err(|e| format!("Failed to delete old triples for asset: {e}"))?;

    // The span is resolved against the asset's text as stored now, the text the
    // reader highlights. Unreadable text keeps the sentence without a span.
    let text = crate::nlp::text_provider::get_asset_text(conn, asset_id).unwrap_or_default();
    for triple in triples {
        let span = triple
            .evidence
            .as_deref()
            .and_then(|evidence| evidence_span(&text, evidence));
        conn.execute(
            "INSERT INTO triples (id, item_id, asset_id, subject, predicate, object, created_at,
                                  evidence_text, evidence_start, evidence_end)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                fn_uuid_v4(),
                item_id,
                asset_id,
                triple.subject,
                triple.predicate,
                triple.object,
                fn_now_millis(),
                triple.evidence,
                span.map(|(start, _)| start as i64),
                span.map(|(_, end)| end as i64),
            ],
        )
        .map_err(|e| format!("Failed to insert triple: {e}"))?;
    }
    let event = llm_history_event(
        conn,
        asset_id,
        crate::asset_history::PROCESS_TRIPLES,
        generation::GenerationFlow::Triplets,
    )?;
    let mut params = event
        .params
        .clone()
        .unwrap_or_else(|| serde_json::json!({}));
    params["triples"] = serde_json::json!(triples.len());
    crate::asset_history::record_best_effort(conn, &event.params(params));
    Ok(())
}

/// Runs the per-asset triple extraction outside the LLM queue (the batch
/// executor's thread). Returns the parsed triples; storing them is the
/// caller's job. Blocks: never call it from inside the async runtime.
pub(crate) fn extract_triples_for_asset_blocking(
    app_handle: &AppHandle,
    db_path: &std::path::Path,
    asset_id: &str,
) -> Result<Vec<LlmTriple>, String> {
    let job = LlmJob::ExtractTriplesAsset {
        asset_id: asset_id.to_string(),
    };
    let (output, prefix) = run_asset_job_blocking(app_handle, db_path, &job)?;
    Ok(parse_triples_json(&output, prefix))
}

/// The same for a user-defined schema (T-51): returns the model's raw
/// output, whose parsing is the caller's, and whether the local engine
/// answered.
pub(crate) fn extract_schema_for_asset_blocking(
    app_handle: &AppHandle,
    db_path: &std::path::Path,
    asset_id: &str,
    fields: Vec<prompt::SchemaPromptField>,
    model: Option<String>,
    clarifications: String,
    output_example_json: String,
) -> Result<(String, bool), String> {
    let job = LlmJob::ExtractSchemaAsset {
        asset_id: asset_id.to_string(),
        fields,
        model,
        clarifications,
        output_example_json,
    };
    run_asset_job_blocking(app_handle, db_path, &job)
        .map(|(output, prefix)| (output, prefix == LLM_LOCAL_PREFIX))
}

/// The OpenRouter key the remote-only operations need, or the message the
/// per-document commands word when it is missing. Read before any request, so
/// a batch that finds no key parks the unit instead of spending (S6).
pub(crate) fn require_openrouter_key(conn: &rusqlite::Connection) -> Result<String, String> {
    let key = settings::get_setting(conn, "openrouter_api_key").unwrap_or_default();
    if key.trim().is_empty() {
        return Err(
            "OpenRouter API key no configurada. Configure OpenRouter API key/model.".to_string(),
        );
    }
    Ok(key)
}

/// The engine that produced an OCR correction: what the history row and the
/// log name, never what the settings suggest (R21).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrectionEngine {
    pub tool: &'static str,
    pub model: String,
    /// True when the text never left this machine.
    pub local: bool,
}

impl CorrectionEngine {
    pub const TOOL_OPENROUTER: &'static str = "OpenRouter API";
    pub const TOOL_CUSTOM_ENDPOINT: &'static str = "Servidor compatible con OpenAI";
    pub const TOOL_LOCAL_QWEN: &'static str = "Qwen3-VL local (llama-server)";

    pub(crate) fn remote(model: String, custom_endpoint: bool) -> Self {
        Self {
            tool: if custom_endpoint {
                Self::TOOL_CUSTOM_ENDPOINT
            } else {
                Self::TOOL_OPENROUTER
            },
            model,
            local: false,
        }
    }

    pub(crate) fn local_qwen(model: &str) -> Self {
        Self {
            tool: Self::TOOL_LOCAL_QWEN,
            model: model.to_string(),
            local: true,
        }
    }
}

/// One per-asset OCR correction run outside the LLM queue.
pub(crate) struct AssetCorrectionRun {
    /// The extraction the prompt was built from: the commit gate refuses a
    /// correction computed from text that changed while the model answered.
    pub(crate) expected_extraction: String,
    /// The model's corrected text, not yet committed.
    pub(crate) corrected: String,
    pub(crate) engine: CorrectionEngine,
    /// Whether the corrector was shown the page image (single passes only):
    /// only then may the correction legitimately add lines the OCR missed.
    pub(crate) saw_image: bool,
    /// Set when the correction passed with more than twice the source words:
    /// committed, but the user is asked to review it.
    pub(crate) grown_ratio: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OcrCorrectionRoute {
    Remote,
    LocalQwen,
}

/// Temperature added to the remote OCR correction on its one retry.
const RETRY_TEMPERATURE_STEP: f32 = 0.2;

const OCR_CORRECTION_NO_ENGINE: &str =
    "OpenRouter API key no configurada. Andá a Configuración para agregarla.";

/// Where an OCR correction runs (R21). `llm_mode = openrouter` sends it to
/// the remote model; any other mode prefers the local Qwen corrector and
/// goes remote only when Qwen is not installed. Without a remote key or
/// endpoint the local corrector is the only path, whatever the mode.
/// Whether a remote generator is set up: an OpenRouter key, or a custom
/// OpenAI-compatible server (local Ollama/vLLM), which needs no key.
#[cfg_attr(not(feature = "local-ml"), allow(dead_code))]
fn remote_generation_configured(api_key: &str, custom_endpoint: Option<&String>) -> bool {
    !api_key.trim().is_empty() || custom_endpoint.is_some()
}

/// In `auto`, the local engine runs whenever it can; remote takes over only
/// when the local one cannot start and something remote is configured.
#[cfg_attr(not(feature = "local-ml"), allow(dead_code))]
fn auto_mode_uses_remote(local_can_initialize: bool, remote_configured: bool) -> bool {
    !local_can_initialize && remote_configured
}

fn choose_ocr_correction_route(
    llm_mode: &str,
    local_available: bool,
    remote_configured: bool,
) -> Result<OcrCorrectionRoute, String> {
    let prefer_local = llm_mode != "openrouter";
    match (prefer_local, local_available, remote_configured) {
        (true, true, _) | (false, true, false) => Ok(OcrCorrectionRoute::LocalQwen),
        (_, _, true) => Ok(OcrCorrectionRoute::Remote),
        _ => Err(OCR_CORRECTION_NO_ENGINE.to_string()),
    }
}

/// The `llm_mode` OCR correction routes by: Lite has no local engine.
fn ocr_correction_llm_mode(conn: &rusqlite::Connection) -> String {
    if cfg!(feature = "local-ml") {
        settings::get_setting(conn, "llm_mode").unwrap_or_else(|| "local".to_string())
    } else {
        "openrouter".to_string()
    }
}

/// Whether the local Qwen corrector can take a page: assets installed AND a
/// GPU with room for it (NVIDIA, or AMD/Intel/Apple with 6 GB). On CPU one
/// page takes well over five minutes (the image alone ~3 min on a desktop
/// CPU) and outlives the request timeout, so a machine without one treats
/// Qwen as not installed, like GLM-OCR's `auto` engine does.
fn local_ocr_correction_available(_app_handle: &AppHandle, _db_path: &std::path::Path) -> bool {
    #[cfg(feature = "paddle-ocr")]
    return local_qwen_gpu_fits()
        && qwen_correction::local_correction_available_for(_app_handle, _db_path);
    #[cfg(not(feature = "paddle-ocr"))]
    false
}

/// Whether this machine has a GPU the local Qwen corrector fits on.
fn local_qwen_gpu_fits() -> bool {
    #[cfg(feature = "paddle-ocr")]
    return crate::ocr::llama_gpu::engine_runs(crate::ocr::llama_gpu::Engine::Qwen);
    #[cfg(not(feature = "paddle-ocr"))]
    false
}

/// Why no corrector can take a page, for the OCRC button to say what would
/// help. Installing Qwen does not help a machine whose GPU it does not fit,
/// and a build without the local engine can only go remote.
fn ocr_correction_unavailable_reason(local_supported: bool, gpu_fits: bool) -> &'static str {
    if !local_supported {
        "remote_not_configured"
    } else if !gpu_fits {
        "local_hardware"
    } else {
        "local_not_installed"
    }
}

/// [`crate::ocr::paddle_vl::detect_nvidia_gpu`] once per session: it spawns
/// `nvidia-smi` (or a hardware inventory query) and the hardware does not
/// change while the app runs.
#[cfg(feature = "paddle-ocr")]
pub(crate) fn has_nvidia_gpu() -> bool {
    static HAS_GPU: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HAS_GPU.get_or_init(crate::ocr::paddle_vl::detect_nvidia_gpu)
}

/// What the OCRC button shows before running: the engine a correction would
/// use right now, without starting anything.
#[derive(Debug, Clone, serde::Serialize)]
pub struct OcrCorrectionEnginePreview {
    pub available: bool,
    pub local: bool,
    pub tool: Option<String>,
    pub model: Option<String>,
    /// Set when `available` is false: `remote_not_configured`,
    /// `local_hardware` or `local_not_installed`.
    pub unavailable_reason: Option<&'static str>,
}

/// The remote engine the OCRC button would use: the provider the OCR
/// correction flow resolves to, with the model from that provider's own
/// slot. A flow with no usable provider is not ready (`None`, reported as
/// `remote_not_configured`), never ready with another provider's model.
fn remote_preview_engine(conn: &rusqlite::Connection) -> Option<CorrectionEngine> {
    let route = route::resolve_flow_route(conn, route::Flow::OcrCorrection).ok()?;
    if route.provider == route::FlowProvider::Local {
        return None;
    }
    Some(CorrectionEngine::remote(
        route.model,
        route.provider == route::FlowProvider::Custom,
    ))
}

pub(crate) fn preview_ocr_correction_engine(
    app_handle: &AppHandle,
    db_path: &std::path::Path,
) -> Result<OcrCorrectionEnginePreview, String> {
    let conn = crate::db::open::open_archive_connection(db_path)?;
    let custom_endpoint = resolve_custom_endpoint(&conn)?.is_some();
    let remote_configured = custom_endpoint || require_openrouter_key(&conn).is_ok();
    let local_available = local_ocr_correction_available(app_handle, db_path);
    let route = choose_ocr_correction_route(
        &ocr_correction_llm_mode(&conn),
        local_available,
        remote_configured,
    );
    let engine = match route {
        Ok(OcrCorrectionRoute::LocalQwen) => Some(CorrectionEngine::local_qwen(LOCAL_QWEN_MODEL)),
        Ok(OcrCorrectionRoute::Remote) => remote_preview_engine(&conn),
        Err(_) => None,
    };
    let unavailable_reason = engine.is_none().then(|| {
        ocr_correction_unavailable_reason(cfg!(feature = "paddle-ocr"), local_qwen_gpu_fits())
    });
    Ok(OcrCorrectionEnginePreview {
        available: engine.is_some(),
        unavailable_reason,
        local: engine.as_ref().is_some_and(|engine| engine.local),
        tool: engine.as_ref().map(|engine| engine.tool.to_string()),
        model: engine.map(|engine| engine.model),
    })
}

#[cfg(feature = "paddle-ocr")]
const LOCAL_QWEN_MODEL: &str = crate::ocr::qwen_local::MODEL_FILENAME;
#[cfg(not(feature = "paddle-ocr"))]
const LOCAL_QWEN_MODEL: &str = "";

/// The model id the local OCR-correction route actually runs. Empty in a
/// build without the local corrector: there is no local OCR model to name,
/// and no route ever shows it there.
pub(crate) fn local_ocr_correction_model_id() -> String {
    LOCAL_QWEN_MODEL.to_string()
}

pub(crate) enum AssetCorrectionError {
    Rejected {
        expected_extraction: String,
        message: String,
    },
    Failed(String),
}

impl From<String> for AssetCorrectionError {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

impl AssetCorrectionError {
    fn into_message(self) -> String {
        match self {
            Self::Rejected { message, .. } | Self::Failed(message) => message,
        }
    }
}

/// Runs the shared manual and batch OCR correction flow from a blocking context.
pub(crate) fn correct_ocr_for_asset_blocking(
    app_handle: &AppHandle,
    db_path: &std::path::Path,
    asset_id: &str,
) -> Result<AssetCorrectionRun, AssetCorrectionError> {
    run_asset_correction_with_retry(asset_id, |retry| {
        correct_ocr_for_asset_once(app_handle, db_path, asset_id, retry)
    })
}

fn run_asset_correction_with_retry(
    asset_id: &str,
    mut attempt: impl FnMut(bool) -> Result<AssetCorrectionRun, AssetCorrectionError>,
) -> Result<AssetCorrectionRun, AssetCorrectionError> {
    let mut checked_attempt = |retry| attempt(retry).and_then(accept_correction);
    match checked_attempt(false) {
        Err(AssetCorrectionError::Rejected { message, .. }) => {
            log::warn!(target: "llm", "OCRC {asset_id}: {message}; retrying once");
            checked_attempt(true)
        }
        other => other,
    }
}

/// Runs the shared acceptance check on a finished correction (both routes).
fn accept_correction(
    mut run: AssetCorrectionRun,
) -> Result<AssetCorrectionRun, AssetCorrectionError> {
    match correction_guard::check(&run.corrected, &run.expected_extraction, run.saw_image) {
        Ok(correction_guard::Acceptance::Clean) => {}
        Ok(correction_guard::Acceptance::Grown { ratio }) => {
            log::warn!(
                target: "llm",
                "OCRC: correction has {ratio:.2}x the source words; committed for review"
            );
            run.grown_ratio = Some(ratio);
        }
        Err(message) if correction_guard::is_rejection(&message) => {
            return Err(AssetCorrectionError::Rejected {
                expected_extraction: run.expected_extraction,
                message,
            });
        }
        Err(message) => return Err(AssetCorrectionError::Failed(message)),
    }
    Ok(run)
}

/// One correction attempt. `retry` asks the remote server for a slightly
/// higher temperature so the second answer is not the same as the first; the
/// local corrector already samples at 0.2.
fn correct_ocr_for_asset_once(
    app_handle: &AppHandle,
    db_path: &std::path::Path,
    asset_id: &str,
    retry: bool,
) -> Result<AssetCorrectionRun, AssetCorrectionError> {
    let job = LlmJob::CorrectOcrAsset {
        asset_id: asset_id.to_string(),
    };
    let conn = crate::db::open::open_archive_connection(db_path)?;
    // A custom OpenAI-compatible endpoint (local vLLM/Ollama) needs no API
    // key: the user pointed remote traffic at their own server on purpose.
    let custom_endpoint = resolve_custom_endpoint(&conn)?;
    let api_key = require_openrouter_key(&conn).ok();
    let route = choose_ocr_correction_route(
        &ocr_correction_llm_mode(&conn),
        local_ocr_correction_available(app_handle, db_path),
        custom_endpoint.is_some() || api_key.is_some(),
    )?;
    if route == OcrCorrectionRoute::LocalQwen {
        crate::processing::usage::select_model(&conn, LOCAL_QWEN_MODEL);
        drop(conn);
        log::info!(target: "llm-local", "OCRC {asset_id}: local Qwen3-VL");
        #[cfg(feature = "paddle-ocr")]
        return qwen_correction::correct_ocr_via_local_qwen(app_handle, db_path, asset_id);
        #[cfg(not(feature = "paddle-ocr"))]
        unreachable!("no local corrector is compiled without paddle-ocr");
    }
    let mut request = prepare_remote_job_request(
        &conn,
        &job,
        OpenRouterClient::DEFAULT_CONTEXT_WINDOW,
        db_path
            .parent()
            .unwrap_or_else(|| std::path::Path::new(".")),
    )?;
    crate::processing::usage::select_model(&conn, &request.generation.model);
    drop(conn);
    let expected_extraction = request.ocr_extraction_snapshot.clone().ok_or_else(|| {
        "OCR correction completion is missing its extraction snapshot".to_string()
    })?;
    if retry {
        let params = &mut request.generation.params;
        params.temperature = (params.temperature + RETRY_TEMPERATURE_STEP).min(1.0);
    }
    let saw_image = request.visual_source_path.is_some();
    // The engine names the provider the request actually resolved to: a
    // `<flow>_provider` pin can disagree with the custom URL presence, so
    // the request's own route decides, not the separately read endpoint.
    let engine = CorrectionEngine::remote(
        request.generation.model.clone(),
        request.route.provider == route::FlowProvider::Custom,
    );
    log::info!(
        target: "llm",
        "OCRC {asset_id}: {} ({})",
        engine.tool,
        engine.model
    );
    // The client goes where the model came from: the request's resolved
    // route carries that provider's endpoint and credentials, so a pin that
    // disagrees with the custom URL presence cannot send one provider's
    // model to the other's endpoint.
    let client = request.route.client();
    let generated = tauri::async_runtime::block_on(crate::processing::usage::in_async(
        execute_remote_job_request(&client, &request, app_handle),
    ))?;
    Ok(AssetCorrectionRun {
        expected_extraction,
        corrected: generated.output,
        engine,
        saw_image,
        grown_ratio: None,
    })
}

/// The same for a page summary: the local engine or OpenRouter, chosen by the
/// saved settings exactly as the per-page button does.
pub(crate) fn summarize_for_asset_blocking(
    app_handle: &AppHandle,
    db_path: &std::path::Path,
    asset_id: &str,
) -> Result<String, String> {
    let job = LlmJob::SummarizeAsset {
        asset_id: asset_id.to_string(),
    };
    run_asset_job_blocking(app_handle, db_path, &job).map(|(output, _)| output)
}

/// Stores one page summary through the same writer the per-page button uses
/// (`llm_results` target `asset`, job `summarize`), so the ItemView reads the
/// batch result exactly as it reads the manual one.
pub(crate) fn persist_asset_summary(
    conn: &rusqlite::Connection,
    asset_id: &str,
    summary: &str,
) -> Result<(), String> {
    persist_result(conn, LLM_TARGET_ASSET, asset_id, "summarize", summary)?;
    crate::asset_history::record_best_effort(
        conn,
        &llm_history_event(
            conn,
            asset_id,
            crate::asset_history::PROCESS_SUMMARY,
            generation::GenerationFlow::Summary,
        )?
        .output_text(summary),
    );
    Ok(())
}

#[cfg(feature = "local-ml")]
fn try_local_asset_llm(
    conn: &rusqlite::Connection,
    db_path: &std::path::Path,
    llm_mode: &str,
    api_key: &str,
    custom_endpoint: Option<&String>,
) -> bool {
    match llm_mode {
        "openrouter" => false,
        "auto" => !auto_mode_uses_remote(
            local_model_can_initialize_from_conn(conn, db_path),
            remote_generation_configured(api_key, custom_endpoint),
        ),
        _ => true,
    }
}

/// Whether an asset job starts on the local engine: `llm_mode` decides before
/// any provider pin. In `auto` a failed local call can still go remote.
pub(crate) fn asset_llm_starts_local(
    conn: &rusqlite::Connection,
    db_path: &std::path::Path,
) -> Result<bool, String> {
    #[cfg(feature = "local-ml")]
    {
        let mode = settings::get_setting(conn, "llm_mode").unwrap_or_else(|| "local".to_string());
        let api_key = settings::get_setting(conn, "openrouter_api_key").unwrap_or_default();
        let custom_endpoint = resolve_custom_endpoint(conn)?;
        Ok(try_local_asset_llm(
            conn,
            db_path,
            &mode,
            &api_key,
            custom_endpoint.as_ref(),
        ))
    }
    #[cfg(not(feature = "local-ml"))]
    {
        let _ = (conn, db_path);
        Ok(false)
    }
}

/// Settings-only preview for the batch table. Runtime fallback can still use
/// another model; the response ledger records what actually answered.
pub(crate) fn planned_asset_llm_model(
    conn: &rusqlite::Connection,
    flow: route::Flow,
    schema: Option<(&str, &str)>,
) -> Option<String> {
    if flow == route::Flow::OcrCorrection {
        // Qwen availability in auto/local mode depends on the app's runtime
        // assets and hardware; do not pre-label it as a remote request.
        if cfg!(feature = "paddle-ocr") && ocr_correction_llm_mode(conn) != "openrouter" {
            return None;
        }
        return remote_preview_engine(conn).map(|engine| engine.model);
    }
    #[cfg(feature = "local-ml")]
    {
        let mode = settings::get_setting(conn, "llm_mode").unwrap_or_else(|| "local".to_string());
        if flow == route::Flow::Ner {
            if !matches!(mode.as_str(), "openrouter" | "auto") {
                return Some(resolve_local_model_filename(Some(conn)));
            }
        } else {
            let db_path = std::path::Path::new(conn.path()?);
            let api_key = settings::get_setting(conn, "openrouter_api_key").unwrap_or_default();
            let custom_endpoint = resolve_custom_endpoint(conn).ok()?;
            if try_local_asset_llm(conn, db_path, &mode, &api_key, custom_endpoint.as_ref()) {
                return Some(resolve_local_model_filename(Some(conn)));
            }
        }
    }
    if flow == route::Flow::Ner {
        return crate::nlp::ner::openrouter_settings(conn)
            .ok()
            .map(|remote| remote.generation.model);
    }
    let route = match schema {
        Some((id, model)) => route::resolve_schema_route(conn, id, model),
        None => route::resolve_flow_route(conn, flow),
    }
    .ok()?;
    (route.provider != route::FlowProvider::Local).then_some(route.model)
}

/// Runs one asset job outside the LLM queue, choosing the local engine or
/// OpenRouter the same way the queue worker does. Returns the raw output and
/// the log prefix of the engine that produced it.
fn run_asset_job_blocking(
    app_handle: &AppHandle,
    db_path: &std::path::Path,
    job: &LlmJob,
) -> Result<(String, &'static str), String> {
    let conn = crate::db::open::open_archive_connection(db_path)?;
    let api_key = settings::get_setting(&conn, "openrouter_api_key").unwrap_or_default();
    let custom_endpoint = resolve_custom_endpoint(&conn)?;
    #[cfg(feature = "local-ml")]
    {
        let llm_mode =
            settings::get_setting(&conn, "llm_mode").unwrap_or_else(|| "local".to_string());
        if try_local_asset_llm(
            &conn,
            db_path,
            &llm_mode,
            &api_key,
            custom_endpoint.as_ref(),
        ) {
            let local =
                get_or_init_local_gemma_engine(&conn, db_path, app_handle).and_then(|engine| {
                    let engine = engine
                        .lock()
                        .map_err(|error| format!("Local LLM engine lock poisoned: {error}"))?;
                    process_job(&engine, &conn, job)
                });
            match local {
                Ok(generated) => return Ok((generated.output, LLM_LOCAL_PREFIX)),
                // Same fallback as the worker: only "auto" with a key goes remote.
                // A custom endpoint counts as a remote route (it needs no key).
                Err(error)
                    if llm_mode != "auto" || (api_key.is_empty() && custom_endpoint.is_none()) =>
                {
                    return Err(format!("Local LLM unavailable: {error}"))
                }
                Err(error) => log::warn!(
                    target: log_target(&format!("{LLM_LOCAL_PREFIX}[{}]", job.job_name())),
                    "local engine failed, falling back to remote: {error}"
                ),
            }
        }
    }
    if custom_endpoint.is_none() && api_key.trim().is_empty() {
        return Err(
            "OpenRouter API key no configurada. Configure OpenRouter API key/model.".to_string(),
        );
    }
    let request = prepare_remote_job_request(
        &conn,
        job,
        OpenRouterClient::DEFAULT_CONTEXT_WINDOW,
        db_path
            .parent()
            .unwrap_or_else(|| std::path::Path::new(".")),
    )?;
    crate::processing::usage::select_model(&conn, &request.generation.model);
    drop(conn);
    // Same rule as the OCR path above: the client matches the resolved
    // route, never a separately re-read URL/key pair.
    let client = request.route.client();
    let generated = tauri::async_runtime::block_on(crate::processing::usage::in_async(
        execute_remote_job_request(&client, &request, app_handle),
    ))?;
    Ok((generated.output, LLM_CLOUD_PREFIX))
}

// ---------------------------------------------------------------------------
// Queue
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct LlmQueue {
    sender: mpsc::Sender<LlmJob>,
    /// Shared flag set to `true` after the LLM engine initializes successfully.
    available: Arc<AtomicBool>,
    /// Path to the database, used for checking settings.
    pub(crate) db_path: PathBuf,
}

impl LlmQueue {
    pub fn new(db_path: PathBuf) -> (Self, mpsc::Receiver<LlmJob>) {
        let (sender, receiver) = mpsc::channel::<LlmJob>(64);
        let available = Arc::new(AtomicBool::new(false));
        (
            Self {
                sender,
                available: available.clone(),
                db_path,
            },
            receiver,
        )
    }

    pub fn submit(&self, job: LlmJob) -> Result<(), String> {
        self.sender
            .try_send(job)
            .map_err(|e| format!("LLM queue full or closed: {e}"))
    }

    /// Returns `true` if any LLM backend is available (local engine OR OpenRouter configured).
    pub fn is_available(&self) -> bool {
        if self.available.load(Ordering::Relaxed) {
            return true;
        }
        if self.local_model_can_initialize() {
            return true;
        }
        // Check if OpenRouter is configured
        self.is_openrouter_configured()
    }

    /// Report local availability without loading Gemma. Existing models are
    /// usable, and the default model can still auto-download on first local job.
    fn local_model_can_initialize(&self) -> bool {
        let conn = match crate::db::open::open_archive_connection(&self.db_path) {
            Ok(c) => c,
            Err(_) => return false,
        };
        local_model_can_initialize_from_conn(&conn, &self.db_path)
    }

    /// Check if OpenRouter is configured with an API key and mode is not `local`.
    fn is_openrouter_configured(&self) -> bool {
        let conn = match crate::db::open::open_archive_connection(&self.db_path) {
            Ok(c) => c,
            Err(_) => return false,
        };
        let mode = settings::get_setting(&conn, "llm_mode").unwrap_or_default();
        if mode != "openrouter" && mode != "auto" {
            return false;
        }
        self.is_openrouter_api_key_configured_with_conn(&conn)
    }

    fn is_openrouter_api_key_configured_with_conn(&self, conn: &rusqlite::Connection) -> bool {
        settings::get_setting(conn, "openrouter_api_key").is_some_and(|key| !key.trim().is_empty())
    }

    /// Returns a clone of the availability flag for sharing with the worker.
    /// Used to signal engine readiness from the worker back to the main state.
    pub fn available_flag(&self) -> Arc<AtomicBool> {
        self.available.clone()
    }

    // `available` is only stored into by the local-ml lazy-init path; without the
    // local engine the remote worker never flips it, so allow it to be unused in
    // lean rather than renaming the parameter (keeps the signature/callers stable).
    #[cfg_attr(not(feature = "local-ml"), allow(unused_variables))]
    pub fn start_worker(
        db_path: PathBuf,
        mut receiver: mpsc::Receiver<LlmJob>,
        app_handle: AppHandle,
        available: Arc<AtomicBool>,
    ) {
        tauri::async_runtime::spawn(async move {
            // Open dedicated DB connection for the worker FIRST so we can read model settings
            let conn = match crate::db::open::open_archive_connection(&db_path) {
                Ok(c) => c,
                Err(e) => {
                    log::error!(target: log_target(LLM_PREFIX), "Failed to open worker DB connection: {e}");
                    return;
                }
            };

            // Ensure app_settings table exists (idempotent) for reading LLM mode and model config
            if let Err(e) = conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS app_settings (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                 );",
            ) {
                log::warn!(
                    target: log_target(LLM_PREFIX),
                    "Warning: could not create app_settings table: {e}"
                );
            }

            #[cfg(feature = "local-ml")]
            log::info!(
                target: log_target(LLM_PREFIX),
                "Worker ready; provider is selected from settings, and the local engine initializes only when selected"
            );
            #[cfg(not(feature = "local-ml"))]
            log::info!(target: log_target(LLM_PREFIX), "Worker ready; remote provider only in this build");
            #[cfg(feature = "local-ml")]
            let mut engine: Option<SharedLocalLlmEngine> = None;
            #[cfg(feature = "local-ml")]
            let mut init_error: Option<String> = None;

            // Ensure llm_results table exists and legacy rows are normalized.
            if let Err(e) = ensure_llm_results_schema(&conn) {
                log::warn!(
                    target: log_target(LLM_PREFIX),
                    "Warning: could not create llm_results table: {e}"
                );
            }

            // Main worker loop
            while let Some(job) = receiver.recv().await {
                let job_name = job.job_name();
                let id = job.target_id().to_string();

                // Read LLM mode from settings on each job (< 1ms, allows hot-reload)
                let llm_mode =
                    settings::get_setting(&conn, "llm_mode").unwrap_or_else(|| "local".to_string());
                // Without the local engine `use_openrouter` is forced true and the
                // mode is never inspected; keep the read (it documents intent and
                // touches the DB consistently) but silence the unused-binding warning.
                #[cfg(not(feature = "local-ml"))]
                let _ = &llm_mode;

                let api_key =
                    settings::get_setting(&conn, "openrouter_api_key").unwrap_or_default();
                let custom_endpoint = match resolve_custom_endpoint(&conn) {
                    Ok(endpoint) => endpoint,
                    Err(error) => {
                        emit_error(&app_handle, &id, job_name, &error);
                        continue;
                    }
                };
                #[cfg(feature = "local-ml")]
                let local_can_initialize = local_model_can_initialize_from_conn(&conn, &db_path);
                #[cfg(feature = "local-ml")]
                let use_openrouter = match llm_mode.as_str() {
                    "openrouter" => true,
                    "auto" => {
                        engine.is_none()
                            && auto_mode_uses_remote(
                                local_can_initialize,
                                remote_generation_configured(&api_key, custom_endpoint.as_ref()),
                            )
                    }
                    _ => false, // "local" or unknown
                };
                // Without the local engine there is no local path; every job must
                // go through OpenRouter, so force the remote selector on.
                #[cfg(not(feature = "local-ml"))]
                let use_openrouter = true;
                let job_log_prefix = llm_job_prefix(use_openrouter, &job);

                emit_progress(&app_handle, &id, job_name, 10);

                let result = if let LlmJob::CorrectOcrAsset { asset_id } = &job {
                    // One routing rule for the button and the batch (R21).
                    let handle = app_handle.clone();
                    let path = db_path.clone();
                    let asset = asset_id.clone();
                    match tokio::task::spawn_blocking(move || {
                        correct_ocr_for_asset_blocking(&handle, &path, &asset)
                    })
                    .await
                    {
                        Ok(Ok(run)) => Ok(JobExecutionOutput {
                            output: run.corrected,
                            ocr_extraction_snapshot: Some(run.expected_extraction),
                            correction_engine: Some(run.engine),
                            notice: run.grown_ratio.map(correction_notice),
                        }),
                        Ok(Err(error)) => Err(error.into_message()),
                        Err(error) => Err(format!("OCR correction panicked: {error}")),
                    }
                } else if use_openrouter {
                    // OpenRouter remote path

                    if custom_endpoint.is_none() && api_key.is_empty() {
                        emit_error(
                            &app_handle,
                            &id,
                            job_name,
                            "OpenRouter API key no configurada. Andá a Configuración para agregarla.",
                        );
                        continue;
                    } else {
                        log::info!(
                            target: log_target(&job_log_prefix),
                            "Running job '{job_name}' for {id} via remote API"
                        );
                        match prepare_remote_job_request(
                            &conn,
                            &job,
                            OpenRouterClient::DEFAULT_CONTEXT_WINDOW,
                            db_path
                                .parent()
                                .unwrap_or_else(|| std::path::Path::new(".")),
                        ) {
                            Ok(request) => {
                                // The client matches the resolved route: a pin
                                // that disagrees with the custom URL presence
                                // cannot divert one provider's model to the
                                // other's endpoint.
                                let client = request.route.client();
                                execute_remote_job_request(&client, &request, &app_handle).await
                            }
                            Err(e) => Err(e),
                        }
                    }
                } else {
                    // Local engine path. Compiled only with the local engine; under
                    // `not(local-ml)` `use_openrouter` is always true so this arm is
                    // never taken (the block below is the unreachable tail).
                    #[cfg(not(feature = "local-ml"))]
                    {
                        unreachable!("local-ml disabled: use_openrouter is always true")
                    }
                    #[cfg(feature = "local-ml")]
                    {
                        if engine.is_none() {
                            let init_db_path = db_path.clone();
                            let init_app_handle = app_handle.clone();
                            log::info!(
                                target: "llm-local",
                                "Initializing local LLM engine on demand for job '{job_name}'"
                            );
                            match tokio::task::spawn_blocking(move || {
                                let init_conn =
                                    crate::db::open::open_archive_connection(&init_db_path)
                                        .map_err(|e| {
                                            format!(
                                                "Failed to open DB for lazy local LLM init: {e}"
                                            )
                                        })?;
                                get_or_init_local_gemma_engine(
                                    &init_conn,
                                    &init_db_path,
                                    &init_app_handle,
                                )
                            })
                            .await
                            {
                                Ok(Ok(resolved_engine)) => {
                                    log::info!(target: "llm-local", "Engine ready (lazy local init)");
                                    available.store(true, Ordering::Relaxed);
                                    init_error = None;
                                    engine = Some(resolved_engine);
                                }
                                Ok(Err(error)) => {
                                    log::warn!(
                                        target: "llm-local",
                                        "Engine unavailable after lazy local init: {error}"
                                    );
                                    init_error = Some(format!(
                                        "Engine unavailable after lazy local init: {error}"
                                    ));
                                }
                                Err(error) => {
                                    log::warn!(
                                        target: "llm-local",
                                        "Engine lazy local init panicked: {error}"
                                    );
                                    init_error =
                                        Some(format!("Engine lazy local init panicked: {error}"));
                                }
                            }
                        }

                        match &engine {
                            Some(e) => {
                                log::info!(
                                    target: log_target(&job_log_prefix),
                                    "Running job '{job_name}' for {id} via local engine"
                                );
                                tokio::task::block_in_place(|| {
                                    let engine = e.lock().map_err(|error| {
                                        format!("Local LLM engine lock poisoned: {error}")
                                    })?;
                                    process_job(&engine, &conn, &job)
                                })
                            }
                            None => {
                                if llm_mode == "auto"
                                    && (custom_endpoint.is_some() || !api_key.is_empty())
                                {
                                    let fallback_log_prefix = llm_job_prefix(true, &job);
                                    log::warn!(
                                        target: log_target(&fallback_log_prefix),
                                        "Local LLM engine unavailable; falling back to remote provider for job '{job_name}' on {id}"
                                    );
                                    match prepare_remote_job_request(
                                        &conn,
                                        &job,
                                        OpenRouterClient::DEFAULT_CONTEXT_WINDOW,
                                        db_path
                                            .parent()
                                            .unwrap_or_else(|| std::path::Path::new(".")),
                                    ) {
                                        Ok(request) => {
                                            // Same rule as the direct remote path:
                                            // the client matches the resolved route.
                                            let client = request.route.client();
                                            execute_remote_job_request(
                                                &client,
                                                &request,
                                                &app_handle,
                                            )
                                            .await
                                        }
                                        Err(e) => Err(e),
                                    }
                                } else {
                                    emit_error(
                                    &app_handle,
                                    &id,
                                    job_name,
                                    init_error.as_deref().unwrap_or(
                                        "LLM no disponible. Colocá un modelo GGUF en models/ o configurá OpenRouter.",
                                    ),
                                );
                                    continue;
                                }
                            }
                        }
                    }
                };

                match result {
                    Ok(generated) => {
                        let notice = generated.notice.clone();
                        let output = match persist_generated_job_output(&conn, &job, &generated) {
                            Ok(output) => output,
                            Err(error) if matches!(&job, LlmJob::CorrectOcrAsset { .. }) => {
                                emit_error(&app_handle, &id, job_name, &error);
                                continue;
                            }
                            Err(error) => {
                                log::warn!(
                                    target: log_target(&job_log_prefix),
                                    "Warning: failed to persist result for {id}/{job_name}: {error}"
                                );
                                generated.output
                            }
                        };
                        // Parse triples from LLM response and store in `triples` table
                        // so the Semantic Triples section UI shows LLM-extracted triples.
                        match &job {
                            LlmJob::ExtractTriples { item_id } => {
                                match store_triples_for_item(
                                    &conn,
                                    item_id,
                                    &output,
                                    &job_log_prefix,
                                ) {
                                    Ok(count) => log::info!(
                                        target: log_target(&job_log_prefix),
                                        "Stored {count} triples for item {item_id}"
                                    ),
                                    Err(e) => log::warn!(
                                        target: log_target(&job_log_prefix),
                                        "Warning: failed to store triples for item {item_id}: {e}"
                                    ),
                                }
                            }
                            LlmJob::ExtractTriplesAsset { asset_id } => {
                                // Resolve item_id from asset_id for the triples table
                                match crate::nlp::lookup_item_id_for_asset(&conn, asset_id) {
                                    Ok(Some(item_id)) => {
                                        match store_triples_for_asset(
                                            &conn,
                                            &item_id,
                                            asset_id,
                                            &output,
                                            &job_log_prefix,
                                        ) {
                                            Ok(count) => log::info!(
                                                target: log_target(&job_log_prefix),
                                                "Stored {count} triples for asset {asset_id}"
                                            ),
                                            Err(e) => log::warn!(
                                                target: log_target(&job_log_prefix),
                                                "Warning: failed to store triples for asset {asset_id}: {e}"
                                            ),
                                        }
                                    }
                                    Ok(None) => log::warn!(
                                        target: log_target(&job_log_prefix),
                                        "Warning: no item_id found for asset {asset_id}, skipping triples storage"
                                    ),
                                    Err(e) => log::warn!(
                                        target: log_target(&job_log_prefix),
                                        "Warning: failed to lookup item_id for asset {asset_id}: {e}"
                                    ),
                                }
                            }
                            _ => {} // Other job types don't produce triples
                        }

                        emit_progress(&app_handle, &id, job_name, 100);
                        emit_complete(&app_handle, &id, job_name, &output, notice);
                    }
                    Err(e) => {
                        emit_error(&app_handle, &id, job_name, &e);
                    }
                }
            }

            log::info!(target: "llm-local", "Worker loop ended — channel closed.");
        });
    }
}

// ---------------------------------------------------------------------------
// Job processing
// ---------------------------------------------------------------------------

/// Max tokens for generation per job type.
fn max_tokens_for(job: &LlmJob) -> i32 {
    match job {
        LlmJob::CorrectOcrAsset { .. } => 2048,
        LlmJob::ExtractEntities { .. }
        | LlmJob::ExtractEntitiesAsset { .. }
        | LlmJob::ConsolidateEntities { .. }
        | LlmJob::ConsolidateEntitiesAsset { .. } => 1024,
        LlmJob::ExtractTriples { .. } | LlmJob::ExtractTriplesAsset { .. } => 1024,
        LlmJob::ExtractSchemaAsset { .. } => 2048,
        LlmJob::Summarize { .. } | LlmJob::SummarizeAsset { .. } => 1024,
        LlmJob::Classify { .. } => 256,
        LlmJob::Ask { .. } => 512,
    }
}

/// Truncate text to the last sentence boundary (period, exclamation, question mark)
/// so it doesn't cut mid-sentence. Used for summaries that get truncated by token limits.
fn truncate_to_sentence_boundary(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    // If the text already ends with a sentence-ending punctuation, it's fine.
    if trimmed.ends_with('.')
        || trimmed.ends_with('!')
        || trimmed.ends_with('?')
        || trimmed.ends_with('。')
        || trimmed.ends_with('！')
    {
        return trimmed.to_string();
    }

    // Find the last sentence-ending punctuation and truncate there.
    // Search backwards for . ! ? 。 ！
    let sentence_enders = ['.', '!', '?', '。', '！'];
    if let Some(pos) = trimmed.rfind(sentence_enders) {
        // Include the punctuation character
        trimmed[..=pos].to_string()
    } else {
        // No sentence boundary found at all — return as-is (better than nothing)
        trimmed.to_string()
    }
}

// ---------------------------------------------------------------------------
// Whole-text summaries without truncation (map-reduce)
// ---------------------------------------------------------------------------

/// Ceiling for one summary pass: ~100 KB of Spanish OCR text fits in it.
/// Anything larger is summarized per chunk and fused; input is never dropped.
#[cfg(feature = "local-ml")]
const SUMMARY_MAX_N_CTX: u32 = 32_768;

/// Recursion cap for summary chunking: each level shrinks text ~25x, so depth
/// 4 already covers absurd inputs; beyond that something else is wrong.
#[cfg(feature = "local-ml")]
const SUMMARY_MAX_DEPTH: u32 = 4;

/// Split text into sentence-bounded chunks of at most `max_chars` each.
/// Never drops text: a single block longer than the budget becomes its own
/// chunk and the caller errors loudly instead of summarizing silently.
#[cfg(feature = "local-ml")]
fn split_text_for_summary(text: &str, max_chars: usize) -> Vec<String> {
    const BOUNDARIES: [char; 5] = ['.', '!', '?', '\n', '。'];
    let mut chunks = Vec::new();
    let mut current = String::new();
    for sentence in text.split_inclusive(&BOUNDARIES[..]) {
        if current.chars().count() + sentence.chars().count() > max_chars && !current.is_empty() {
            chunks.push(std::mem::take(&mut current));
        }
        current.push_str(sentence);
    }
    if !current.trim().is_empty() {
        chunks.push(current);
    }
    chunks
        .into_iter()
        .map(|chunk| chunk.trim().to_string())
        .filter(|chunk| !chunk.is_empty())
        .collect()
}

/// Text tokens each chunk may hold so its prompt fits the ceiling.
#[cfg(feature = "local-ml")]
fn summary_chunk_budget(
    engine: &LlmEngine,
    empty_prompt: &str,
    max_tokens: i32,
) -> Result<u32, String> {
    let template_tokens = engine
        .count_tokens(empty_prompt, crate::llm::engine::AddBos::Always)
        .map_err(|error| format!("Failed to tokenize summary template: {error}"))?
        as u32;
    let budget = SUMMARY_MAX_N_CTX.saturating_sub(max_tokens.max(0) as u32 + 256 + template_tokens);
    if budget < 512 {
        return Err(format!(
            "summary template alone needs {template_tokens} tokens: cannot chunk under the {SUMMARY_MAX_N_CTX} ceiling"
        ));
    }
    Ok(budget)
}

/// Summarize `text` in full with the user's summary template: one fitted pass
/// when it fits, otherwise one pass per chunk plus a fusion pass. Never
/// truncates input; fails loudly when even one block cannot be split to fit.
#[cfg(feature = "local-ml")]
fn summarize_text_fully(
    engine: &LlmEngine,
    conn: &rusqlite::Connection,
    text: &str,
    max_tokens: i32,
    log_prefix: &str,
    depth: u32,
) -> Result<String, String> {
    let render = |part: &str| {
        prompt::gemma_wrap(&render_prompt_from_settings(
            conn,
            GenerationFlow::Summary,
            part,
        ))
    };
    let prompt = render(text);
    match engine.generate_fitted(&prompt, max_tokens, SUMMARY_MAX_N_CTX, log_prefix) {
        Ok(generated) => {
            if generated.hit_budget {
                log::warn!(
                    target: log_target(log_prefix),
                    "summary hit the {max_tokens}-token output budget; the 10-15 line shape may end early",
                );
            }
            Ok(truncate_to_sentence_boundary(&generated.text))
        }
        Err(FitFailure::Tokenize(error)) => Err(error),
        Err(FitFailure::TooLong { need }) => {
            if depth >= SUMMARY_MAX_DEPTH {
                return Err(format!(
                    "document needs a {need}-token window (ceiling {SUMMARY_MAX_N_CTX}): split it before summarizing"
                ));
            }
            let budget = summary_chunk_budget(engine, &render(""), max_tokens)?;
            // Conservative chars-per-token for chunking; if a chunk still
            // overflows, recursion re-chunks it instead of dropping text.
            let chunks = split_text_for_summary(text, budget as usize * 3);
            if chunks.len() <= 1 {
                return Err(format!(
                    "single block needs a {need}-token window (ceiling {SUMMARY_MAX_N_CTX}): split it before summarizing"
                ));
            }
            log::info!(
                target: log_target(log_prefix),
                "summary map-reduce: {} chunks (depth {depth})",
                chunks.len(),
            );
            let mut partials = Vec::with_capacity(chunks.len());
            for (index, chunk) in chunks.iter().enumerate() {
                let part_log = format!("{log_prefix}[parte {}/{}]", index + 1, chunks.len());
                partials.push(summarize_text_fully(
                    engine,
                    conn,
                    chunk,
                    max_tokens,
                    &part_log,
                    depth + 1,
                )?);
            }
            summarize_partials_fully(
                engine,
                &partials.join("\n\n"),
                max_tokens,
                log_prefix,
                depth + 1,
            )
        }
    }
}

/// Fuse per-chunk summaries with the internal fusion template. Recurses the
/// same way when the partials themselves do not fit.
#[cfg(feature = "local-ml")]
fn summarize_partials_fully(
    engine: &LlmEngine,
    joined: &str,
    max_tokens: i32,
    log_prefix: &str,
    depth: u32,
) -> Result<String, String> {
    let prompt = prompt::gemma_wrap(&prompt::SUMMARY_FUSION_PROMPT.replace("{text}", joined));
    match engine.generate_fitted(&prompt, max_tokens, SUMMARY_MAX_N_CTX, log_prefix) {
        Ok(generated) => {
            if generated.hit_budget {
                log::warn!(
                    target: log_target(log_prefix),
                    "summary fusion hit the {max_tokens}-token output budget; the 10-15 line shape may end early",
                );
            }
            Ok(truncate_to_sentence_boundary(&generated.text))
        }
        Err(FitFailure::Tokenize(error)) => Err(error),
        Err(FitFailure::TooLong { need }) => {
            if depth >= SUMMARY_MAX_DEPTH {
                return Err(format!(
                    "partials need a {need}-token window (ceiling {SUMMARY_MAX_N_CTX}): cannot fuse"
                ));
            }
            let budget = summary_chunk_budget(
                engine,
                &prompt::gemma_wrap(&prompt::SUMMARY_FUSION_PROMPT.replace("{text}", "")),
                max_tokens,
            )?;
            let chunks = split_text_for_summary(joined, budget as usize * 3);
            if chunks.len() <= 1 {
                return Err(format!(
                    "partials need a {need}-token window (ceiling {SUMMARY_MAX_N_CTX}): cannot fuse"
                ));
            }
            let mut partials = Vec::with_capacity(chunks.len());
            for (index, chunk) in chunks.iter().enumerate() {
                let part_log = format!("{log_prefix}[fusion {}/{}]", index + 1, chunks.len());
                partials.push(summarize_partials_fully(
                    engine,
                    chunk,
                    max_tokens,
                    &part_log,
                    depth + 1,
                )?);
            }
            summarize_partials_fully(
                engine,
                &partials.join("\n\n"),
                max_tokens,
                log_prefix,
                depth + 1,
            )
        }
    }
}

// ---------------------------------------------------------------------------
// Text truncation for context safety
// ---------------------------------------------------------------------------

/// Settings key for the local RAG context window (tokens).
#[cfg(feature = "local-ml")]
pub const LOCAL_RAG_N_CTX_KEY: &str = "local_rag_n_ctx";
/// Default local RAG context window: the full Gemma 4 window (128K tokens).
#[cfg(feature = "local-ml")]
pub const DEFAULT_LOCAL_RAG_N_CTX: u32 = 131_072;
#[cfg(feature = "local-ml")]
pub const MIN_LOCAL_RAG_N_CTX: u32 = 4096;
#[cfg(feature = "local-ml")]
pub const MAX_LOCAL_RAG_N_CTX: u32 = 131_072;
/// Output reserve for the local RAG answer (tokens).
#[cfg(feature = "local-ml")]
pub const LOCAL_RAG_MAX_OUTPUT_TOKENS: i32 = 8192;
/// Safety margin for the local RAG prompt budget: 2048 tokens for the
/// system/question scaffolding plus 4096 tokens of tokenizer-estimate slack.
#[cfg(feature = "local-ml")]
pub const LOCAL_RAG_MARGIN_TOKENS: u32 = 6144;
/// Context windows at or above this size use the large-context budget
/// (output reserve + margin). Smaller windows keep the legacy budgeting.
#[cfg(feature = "local-ml")]
pub const LOCAL_RAG_LARGE_CTX_THRESHOLD: u32 = 65_536;

/// Effective local RAG context window from settings. Missing, unparseable, or
/// out-of-range values fall back to the default (never fails — same idiom as
/// `rag_params_from_settings`).
#[cfg(feature = "local-ml")]
pub(crate) fn local_rag_n_ctx_from_settings(conn: &rusqlite::Connection) -> u32 {
    settings::get_setting(conn, LOCAL_RAG_N_CTX_KEY)
        .and_then(|value| value.trim().parse::<u32>().ok())
        .filter(|value| (MIN_LOCAL_RAG_N_CTX..=MAX_LOCAL_RAG_N_CTX).contains(value))
        .unwrap_or(DEFAULT_LOCAL_RAG_N_CTX)
}

/// Conservative characters-per-token estimate for Latin-script text.
/// Gemma tokenizer averages ~3.5 chars/token for English/Spanish; using 3.0
/// provides a safety margin for multi-byte characters and template overhead.
const CHARS_PER_TOKEN_ESTIMATE: usize = 3;

/// Tokens reserved for prompt template instructions and formatting.
/// Each prompt wraps the text in instruction text (~50-150 tokens for Gemma
/// chat format markers + task instructions).
const TEMPLATE_OVERHEAD_TOKENS: i32 = 128;

/// Truncate text so that the resulting prompt + max_tokens fits within n_ctx.
/// Uses a conservative heuristic and cuts at sentence boundaries when possible.
/// Like [`truncate_text_for_context`], but leaves `reserved_chars` of the
/// budget free for text prepended after truncation (the project context),
/// so the whole prompt still fits the assumed budget.
fn truncate_reserving(n_ctx: u32, max_tokens: i32, reserved_chars: usize, text: &str) -> String {
    let reserved_tokens = reserved_chars.div_ceil(CHARS_PER_TOKEN_ESTIMATE) as i32;
    truncate_text_for_context(n_ctx, max_tokens.saturating_add(reserved_tokens), text)
}

pub(crate) fn truncate_text_for_context(n_ctx: u32, max_tokens: i32, text: &str) -> String {
    let budget_tokens = (n_ctx as i32) - max_tokens - TEMPLATE_OVERHEAD_TOKENS;
    if budget_tokens <= 0 {
        // Extremely small context — return first ~500 chars as a last resort
        return text.chars().take(500).collect();
    }
    let budget_chars = budget_tokens as usize * CHARS_PER_TOKEN_ESTIMATE;
    let text_chars = text.chars().count();
    if text_chars <= budget_chars {
        return text.to_string();
    }

    // Collect chars up to budget, then try to cut at the last sentence boundary
    let truncated: String = text.chars().take(budget_chars).collect();
    if let Some(pos) = truncated.rfind(['.', '\n', '！', '。']) {
        // Keep up to and including the sentence boundary char
        truncated[..=pos].to_string()
    } else {
        truncated
    }
}

// ---------------------------------------------------------------------------
// Context gathering for Ask (FTS-based)
// ---------------------------------------------------------------------------

/// Maximum context size in characters for Ask queries (~2000 tokens budget).
const MAX_ASK_CONTEXT_CHARS: usize = 6000;

/// Maximum characters per individual document snippet (~400 tokens).
const MAX_SNIPPET_CHARS: usize = 1200;

#[cfg(feature = "local-ml")]
fn process_job(
    engine: &LlmEngine,
    conn: &rusqlite::Connection,
    job: &LlmJob,
) -> Result<JobExecutionOutput, String> {
    let n_ctx = engine.n_ctx();
    let log_prefix = llm_job_prefix(false, job);
    let mut ocr_extraction_snapshot = None;

    let output = match job {
        LlmJob::ExtractEntities { item_id } => {
            let text = text_provider::get_item_text(conn, item_id)?;
            if text.is_empty() {
                return Err("No text available for entity extraction".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens_for(job), &text);
            let p = prompt::gemma_wrap(&render_prompt_from_settings(
                conn,
                GenerationFlow::Ner,
                &truncated,
            ));
            engine.generate(&p, max_tokens_for(job), &log_prefix)
        }

        LlmJob::ConsolidateEntities {
            item_id,
            candidate_entities_json,
        } => {
            let text = text_provider::get_item_text(conn, item_id)?;
            if text.is_empty() {
                return Err("No text available for entity consolidation".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens_for(job), &text);
            let p = prompt::consolidate_entities(&truncated, candidate_entities_json);
            engine.generate(&p, max_tokens_for(job), &log_prefix)
        }

        LlmJob::ExtractTriples { item_id } => {
            let text = text_provider::get_item_text(conn, item_id)?;
            if text.is_empty() {
                return Err("No text available for triple extraction".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens_for(job), &text);
            let p = prompt::gemma_wrap(&render_prompt_from_settings(
                conn,
                GenerationFlow::Triplets,
                &truncated,
            ));
            engine.generate_triples(&p, max_tokens_for(job), &log_prefix)
        }

        LlmJob::Summarize { item_id } => {
            let text = text_provider::get_item_text(conn, item_id)?;
            if text.is_empty() {
                return Err("No text available for summarization".to_string());
            }
            // Whole item text, never truncated: one fitted pass, or
            // per-chunk passes plus fusion when it exceeds the ceiling.
            let output =
                summarize_text_fully(engine, conn, &text, max_tokens_for(job), &log_prefix, 0)?;
            Ok(output)
        }

        LlmJob::Classify {
            item_id,
            categories,
        } => {
            let text = text_provider::get_item_text(conn, item_id)?;
            if text.is_empty() {
                return Err("No text available for classification".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens_for(job), &text);
            let p = prompt::classify(&truncated, categories);
            engine.generate(&p, max_tokens_for(job), &log_prefix)
        }

        LlmJob::Ask {
            collection_id,
            question,
        } => {
            // Gather context from FTS search over the collection
            let context = gather_collection_context(conn, collection_id, question)?;
            if context.is_empty() {
                return Err("No relevant documents found for this question".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens_for(job), &context);
            let p = prompt::question_answer(question, &truncated);
            engine.generate(&p, max_tokens_for(job), &log_prefix)
        }

        // ── Asset-level variants (single page/asset, avoids context overflow) ──
        LlmJob::CorrectOcrAsset { asset_id } => {
            let text = text_provider::get_asset_text(conn, asset_id)?;
            if text.is_empty() {
                return Err("No text available for OCR correction on this asset".to_string());
            }
            ocr_extraction_snapshot = Some(text.clone());
            let block = project_context::for_asset(conn, asset_id);
            let truncated =
                truncate_reserving(n_ctx, max_tokens_for(job), block.chars().count(), &text);
            let rendered =
                render_prompt_from_settings(conn, GenerationFlow::OcrCorrection, &truncated);
            let p = prompt::gemma_wrap(&format!("{block}{rendered}"));
            engine.generate_ocr_correction(&p, max_tokens_for(job), &log_prefix)
        }

        LlmJob::ExtractEntitiesAsset { asset_id } => {
            let text = text_provider::get_asset_text(conn, asset_id)?;
            if text.is_empty() {
                return Err("No text available for entity extraction on this asset".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens_for(job), &text);
            let p = prompt::gemma_wrap(&render_prompt_from_settings(
                conn,
                GenerationFlow::Ner,
                &truncated,
            ));
            engine.generate(&p, max_tokens_for(job), &log_prefix)
        }

        LlmJob::ConsolidateEntitiesAsset {
            asset_id,
            candidate_entities_json,
        } => {
            let text = text_provider::get_asset_text(conn, asset_id)?;
            if text.is_empty() {
                return Err("No text available for entity consolidation on this asset".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens_for(job), &text);
            let p = prompt::consolidate_entities(&truncated, candidate_entities_json);
            engine.generate(&p, max_tokens_for(job), &log_prefix)
        }

        LlmJob::ExtractTriplesAsset { asset_id } => {
            let text = text_provider::get_asset_text(conn, asset_id)?;
            if text.is_empty() {
                return Err("No text available for triple extraction on this asset".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens_for(job), &text);
            let p = prompt::gemma_wrap(&render_prompt_from_settings(
                conn,
                GenerationFlow::Triplets,
                &truncated,
            ));
            engine.generate_triples(&p, max_tokens_for(job), &log_prefix)
        }

        LlmJob::ExtractSchemaAsset {
            asset_id,
            fields,
            clarifications,
            output_example_json,
            ..
        } => {
            let max_tokens =
                generation::generation_config_from_settings(conn, GenerationFlow::Schema)
                    .params
                    .max_tokens;
            let p = schema_asset_prompt(
                conn,
                asset_id,
                fields,
                clarifications,
                output_example_json,
                n_ctx,
                max_tokens,
            )?;
            engine.generate(&prompt::gemma_wrap(&p), max_tokens, &log_prefix)
        }

        LlmJob::SummarizeAsset { asset_id } => {
            let text = text_provider::get_asset_text(conn, asset_id)?;
            if text.is_empty() {
                return Err("No text available for summarization on this asset".to_string());
            }
            // Whole asset text, never truncated: one fitted pass, or
            // per-chunk passes plus fusion when it exceeds the ceiling.
            let output =
                summarize_text_fully(engine, conn, &text, max_tokens_for(job), &log_prefix, 0)?;
            Ok(output)
        }
    }?;
    Ok(JobExecutionOutput {
        output,
        ocr_extraction_snapshot,
        correction_engine: None,
        notice: None,
    })
}

/// Gathers relevant text snippets from a collection using FTS search.
///
/// Uses the existing `sanitize_fts5_query` to safely handle natural-language
/// questions, and retrieves full text via `text_provider::get_item_text`
/// instead of a broken LEFT JOIN on extrations.
fn gather_collection_context(
    conn: &rusqlite::Connection,
    collection_id: &str,
    question: &str,
) -> Result<String, String> {
    // Sanitize the question for FTS5 — natural-language queries contain
    // operators and noise that break FTS MATCH. `Any` mode is required here:
    // this input is a question, and FTS5's implicit AND would make every
    // stopword mandatory and match nothing (F1).
    let fts_query = crate::nlp::fts::sanitize_fts5_query_with_mode(
        question,
        crate::nlp::fts::FtsMatchMode::Any,
    );
    if fts_query.is_empty() {
        return Ok(String::new());
    }

    // Find matching item IDs via FTS (top 5 by relevance)
    let item_ids: Vec<String> = {
        let mut stmt = conn
            .prepare(
                "SELECT i.id
                 FROM fts_items f
                 JOIN items i ON i.rowid = f.rowid
                 WHERE fts_items MATCH ?1 AND i.collection_id = ?2
                 ORDER BY rank
                 LIMIT 5",
            )
            .map_err(|e| format!("FTS query prepare failed: {e}"))?;

        let rows = stmt
            .query_map(params![fts_query, collection_id], |row| {
                row.get::<_, String>(0)
            })
            .map_err(|e| format!("FTS query failed: {e}"))?;

        rows.filter_map(|r| r.ok()).collect()
    };

    if item_ids.is_empty() {
        return Ok(String::new());
    }

    // For each matching item, retrieve full text via text_provider
    let mut context = String::new();
    for item_id in &item_ids {
        let title: String = conn
            .query_row(
                "SELECT title FROM items WHERE id = ?1",
                params![item_id],
                |row| row.get(0),
            )
            .unwrap_or_else(|_| "Unknown".to_string());

        let text = text_provider::get_item_text(conn, item_id).unwrap_or_default();
        if !text.is_empty() {
            // Truncate each snippet to stay within budget
            let display_text: String = if text.chars().count() > MAX_SNIPPET_CHARS {
                text.chars().take(MAX_SNIPPET_CHARS).collect()
            } else {
                text.clone()
            };

            let snippet = format!("--- {title} ---\n{display_text}\n\n");
            if context.len() + snippet.len() > MAX_ASK_CONTEXT_CHARS {
                // Budget exceeded — add what fits and stop
                let remaining = MAX_ASK_CONTEXT_CHARS.saturating_sub(context.len());
                if remaining > 0 {
                    context.push_str(&snippet[..remaining.min(snippet.len())]);
                }
                break;
            }
            context.push_str(&snippet);
        }
    }

    Ok(context)
}
fn schema_asset_prompt(
    conn: &rusqlite::Connection,
    asset_id: &str,
    fields: &[prompt::SchemaPromptField],
    clarifications: &str,
    output_example_json: &str,
    n_ctx: u32,
    max_tokens: i32,
) -> Result<String, String> {
    let text = text_provider::get_asset_text(conn, asset_id)?;
    if text.is_empty() {
        return Err("No text available for schema extraction on this asset".to_string());
    }
    let prefix = generation::prompt_template_from_settings(conn, GenerationFlow::Schema);
    let extra_chars = prefix
        .chars()
        .count()
        .saturating_sub(prompt::DEFAULT_SCHEMA_PROMPT.chars().count())
        + clarifications.chars().count()
        + output_example_json.chars().count();
    let truncated = truncate_reserving(n_ctx, max_tokens, extra_chars, &text);
    Ok(prompt::raw_schema_extraction(
        &truncated,
        fields,
        &prefix,
        clarifications,
        output_example_json,
    ))
}

fn generation_flow_for_job(job: &LlmJob) -> Option<GenerationFlow> {
    match job {
        LlmJob::CorrectOcrAsset { .. } => Some(GenerationFlow::OcrCorrection),
        LlmJob::Summarize { .. } | LlmJob::SummarizeAsset { .. } => Some(GenerationFlow::Summary),
        LlmJob::ExtractEntities { .. }
        | LlmJob::ExtractEntitiesAsset { .. }
        | LlmJob::ConsolidateEntities { .. }
        | LlmJob::ConsolidateEntitiesAsset { .. } => Some(GenerationFlow::Ner),
        LlmJob::ExtractTriples { .. } | LlmJob::ExtractTriplesAsset { .. } => {
            Some(GenerationFlow::Triplets)
        }
        LlmJob::Classify { .. } | LlmJob::Ask { .. } | LlmJob::ExtractSchemaAsset { .. } => None,
    }
}

fn remote_generation_config_for_job(
    conn: &rusqlite::Connection,
    job: &LlmJob,
) -> Result<(FlowGenerationConfig, route::FlowRoute), String> {
    if let Some(flow) = generation_flow_for_job(job) {
        return generation::generation_config_and_route_for_remote_request(conn, flow);
    }

    // Classify and Ask never had their own slots: they follow the general
    // flow's provider pin (or the legacy URL-presence route when unpinned),
    // exactly like the pre-ENT-004b code. The schema job carries the
    // executor-resolved per-schema value (`model_override`); the resolver
    // applies the schema flow's pin with the shared custom fallback.
    let route = match job {
        LlmJob::ExtractSchemaAsset { model, .. } => {
            route::resolve_schema_job_route(conn, model.as_deref())
                .map_err(|error| error.to_string())?
        }
        _ => route::resolve_flow_route(conn, route::Flow::General)
            .map_err(|error| error.to_string())?,
    };
    if route.provider == route::FlowProvider::Local {
        return Err(format!(
            "{}: this job is pinned to the local provider, which has no remote request",
            route::PROVIDER_UNAVAILABLE
        ));
    }
    Ok((
        FlowGenerationConfig {
            model: route.model.clone(),
            params: if matches!(job, LlmJob::ExtractSchemaAsset { .. }) {
                generation::generation_config_from_settings(conn, GenerationFlow::Schema).params
            } else {
                OpenRouterGenerationParams::provider_defaults(max_tokens_for(job), 0.3)
            },
        },
        route,
    ))
}

pub(crate) struct RemoteJobRequest {
    pub(crate) prompt: String,
    pub(crate) visual_source_path: Option<std::path::PathBuf>,
    pub(crate) generation: FlowGenerationConfig,
    /// The resolved provider, endpoint and credentials the model came from:
    /// clients are built from this, never from a separately re-read URL/key
    /// pair that a `<flow>_provider` pin could disagree with.
    pub(crate) route: route::FlowRoute,
    pub(crate) truncate_to_sentence_boundary: bool,
    pub(crate) ocr_extraction_snapshot: Option<String>,
}

async fn execute_remote_job_request(
    client: &OpenRouterClient,
    request: &RemoteJobRequest,
    app_handle: &tauri::AppHandle,
) -> Result<JobExecutionOutput, String> {
    let output = match &request.visual_source_path {
        Some(visual_source_path) => {
            if visual_source_path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
            {
                crate::ocr::init_pdfium_for_ocr_correction(app_handle);
            }
            let visual_source_path = visual_source_path.clone();
            let provider = request.route.provider;
            let image = tokio::task::spawn_blocking(move || {
                OpenRouterImage::from_validated_ocr_source(&visual_source_path, provider)
            })
            .await
            .map_err(|error| format!("OCR correction visual preparation panicked: {error}"))??;
            log::info!(
                target: log_target("[llm-remote][correction]"),
                "multimodal request model={} image_mime={} image_bytes={} prompt_chars={}",
                request.generation.model,
                image.mime_type(),
                image.payload_bytes(),
                request.prompt.chars().count(),
            );
            client
                .generate_with_image(&request.prompt, &image, &request.generation.params)
                .await?
        }
        None => {
            client
                .generate(&request.prompt, &request.generation.params)
                .await?
        }
    };

    let output = if request.truncate_to_sentence_boundary {
        truncate_to_sentence_boundary(&output)
    } else {
        output
    };
    Ok(JobExecutionOutput {
        output,
        ocr_extraction_snapshot: request.ocr_extraction_snapshot.clone(),
        correction_engine: None,
        notice: None,
    })
}

pub(crate) fn resolve_ocr_correction_visual_source_path(
    conn: &rusqlite::Connection,
    asset_id: &str,
    app_data_dir: &std::path::Path,
) -> Result<Option<std::path::PathBuf>, String> {
    let (path, asset_type): (String, String) = conn
        .query_row(
            "SELECT path, type FROM assets WHERE id = ?1",
            params![asset_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|error| format!("Failed to resolve OCR correction asset: {error}"))?;

    if !asset_type.eq_ignore_ascii_case("image") && !asset_type.eq_ignore_ascii_case("pdf") {
        return Ok(None);
    }

    let candidate = crate::path_utils::resolve_asset_path(&path, app_data_dir);
    let canonical = crate::path_utils::ensure_within_dir(candidate, app_data_dir)
        .map_err(|error| format!("OCR correction source path is not allowed: {error}"))?;
    if !canonical.is_file() {
        return Err(format!(
            "OCR correction source is not a file: {}",
            canonical.display()
        ));
    }
    Ok(Some(canonical))
}

struct PreparedRemotePrompt {
    prompt: String,
    max_tokens: i32,
    truncate_to_sentence_boundary: bool,
}

// ---------------------------------------------------------------------------
// Remote job preparation (OpenRouter)
// ---------------------------------------------------------------------------

/// Prepare a remote OpenRouter request without holding a DB connection across `.await`.
pub(crate) fn prepare_remote_job_request(
    conn: &rusqlite::Connection,
    job: &LlmJob,
    n_ctx: u32,
    app_data_dir: &std::path::Path,
) -> Result<RemoteJobRequest, String> {
    let (generation, route) = remote_generation_config_for_job(conn, job)?;
    let max_tokens = generation.params.max_tokens;
    let mut ocr_extraction_snapshot = None;

    let prepared: Result<PreparedRemotePrompt, String> = match job {
        LlmJob::ExtractEntities { item_id } => {
            let text = text_provider::get_item_text(conn, item_id)?;
            if text.is_empty() {
                return Err("No text available for entity extraction".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens, &text);
            Ok(PreparedRemotePrompt {
                prompt: render_prompt_from_settings(conn, GenerationFlow::Ner, &truncated),
                max_tokens,
                truncate_to_sentence_boundary: false,
            })
        }

        LlmJob::ConsolidateEntities {
            item_id,
            candidate_entities_json,
        } => {
            let text = text_provider::get_item_text(conn, item_id)?;
            if text.is_empty() {
                return Err("No text available for entity consolidation".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens, &text);
            Ok(PreparedRemotePrompt {
                prompt: prompt::raw_consolidate_entities(&truncated, candidate_entities_json),
                max_tokens,
                truncate_to_sentence_boundary: false,
            })
        }

        LlmJob::ExtractTriples { item_id } => {
            let text = text_provider::get_item_text(conn, item_id)?;
            if text.is_empty() {
                return Err("No text available for triple extraction".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens, &text);
            Ok(PreparedRemotePrompt {
                prompt: render_prompt_from_settings(conn, GenerationFlow::Triplets, &truncated),
                max_tokens,
                truncate_to_sentence_boundary: false,
            })
        }

        LlmJob::Summarize { item_id } => {
            let text = text_provider::get_item_text(conn, item_id)?;
            if text.is_empty() {
                return Err("No text available for summarization".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens, &text);
            Ok(PreparedRemotePrompt {
                prompt: render_prompt_from_settings(conn, GenerationFlow::Summary, &truncated),
                max_tokens,
                truncate_to_sentence_boundary: true,
            })
        }

        LlmJob::Classify {
            item_id,
            categories,
        } => {
            let text = text_provider::get_item_text(conn, item_id)?;
            if text.is_empty() {
                return Err("No text available for classification".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens, &text);
            Ok(PreparedRemotePrompt {
                prompt: prompt::raw_classify(&truncated, categories),
                max_tokens,
                truncate_to_sentence_boundary: false,
            })
        }

        LlmJob::Ask {
            collection_id,
            question,
        } => {
            let context = gather_collection_context(conn, collection_id, question)?;
            if context.is_empty() {
                return Err("No relevant documents found for this question".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens, &context);
            Ok(PreparedRemotePrompt {
                prompt: prompt::raw_question_answer(question, &truncated),
                max_tokens,
                truncate_to_sentence_boundary: false,
            })
        }

        // Asset-level variants
        LlmJob::CorrectOcrAsset { asset_id } => {
            let text = text_provider::get_asset_text(conn, asset_id)?;
            if text.is_empty() {
                return Err("No text available for OCR correction on this asset".to_string());
            }
            ocr_extraction_snapshot = Some(text.clone());
            let protected = ocr_correction::protect_image_references(&text);
            let block = project_context::for_asset(conn, asset_id);
            let truncated =
                truncate_reserving(n_ctx, max_tokens, block.chars().count(), &protected);
            let rendered =
                render_prompt_from_settings(conn, GenerationFlow::OcrCorrection, &truncated);
            Ok(PreparedRemotePrompt {
                prompt: format!("{block}{rendered}"),
                max_tokens,
                truncate_to_sentence_boundary: false,
            })
        }

        LlmJob::ExtractEntitiesAsset { asset_id } => {
            let text = text_provider::get_asset_text(conn, asset_id)?;
            if text.is_empty() {
                return Err("No text available for entity extraction on this asset".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens, &text);
            Ok(PreparedRemotePrompt {
                prompt: render_prompt_from_settings(conn, GenerationFlow::Ner, &truncated),
                max_tokens,
                truncate_to_sentence_boundary: false,
            })
        }

        LlmJob::ConsolidateEntitiesAsset {
            asset_id,
            candidate_entities_json,
        } => {
            let text = text_provider::get_asset_text(conn, asset_id)?;
            if text.is_empty() {
                return Err("No text available for entity consolidation on this asset".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens, &text);
            Ok(PreparedRemotePrompt {
                prompt: prompt::raw_consolidate_entities(&truncated, candidate_entities_json),
                max_tokens,
                truncate_to_sentence_boundary: false,
            })
        }

        LlmJob::ExtractTriplesAsset { asset_id } => {
            let text = text_provider::get_asset_text(conn, asset_id)?;
            if text.is_empty() {
                return Err("No text available for triple extraction on this asset".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens, &text);
            Ok(PreparedRemotePrompt {
                prompt: render_prompt_from_settings(conn, GenerationFlow::Triplets, &truncated),
                max_tokens,
                truncate_to_sentence_boundary: false,
            })
        }

        LlmJob::ExtractSchemaAsset {
            asset_id,
            fields,
            clarifications,
            output_example_json,
            ..
        } => Ok(PreparedRemotePrompt {
            prompt: schema_asset_prompt(
                conn,
                asset_id,
                fields,
                clarifications,
                output_example_json,
                n_ctx,
                max_tokens,
            )?,
            max_tokens,
            truncate_to_sentence_boundary: false,
        }),

        LlmJob::SummarizeAsset { asset_id } => {
            let text = text_provider::get_asset_text(conn, asset_id)?;
            if text.is_empty() {
                return Err("No text available for summarization on this asset".to_string());
            }
            let truncated = truncate_text_for_context(n_ctx, max_tokens, &text);
            Ok(PreparedRemotePrompt {
                prompt: render_prompt_from_settings(conn, GenerationFlow::Summary, &truncated),
                max_tokens,
                truncate_to_sentence_boundary: true,
            })
        }
    };
    let prepared = prepared?;
    let visual_source_path = match job {
        LlmJob::CorrectOcrAsset { asset_id } => {
            resolve_ocr_correction_visual_source_path(conn, asset_id, app_data_dir)?
        }
        _ => None,
    };
    let prompt = if visual_source_path.is_some() {
        prompt::with_ocr_image_context(&prepared.prompt)
    } else {
        prepared.prompt
    };

    debug_assert_eq!(prepared.max_tokens, generation.params.max_tokens);
    Ok(RemoteJobRequest {
        prompt,
        visual_source_path,
        generation,
        route,
        truncate_to_sentence_boundary: prepared.truncate_to_sentence_boundary,
        ocr_extraction_snapshot,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn local_llm_threads_uses_the_physical_cores_never_below_the_old_default() {
        assert_eq!(super::local_llm_threads(12), 6);
        assert_eq!(super::local_llm_threads(32), 16);
        assert_eq!(super::local_llm_threads(64), 16);
        assert_eq!(super::local_llm_threads(4), 4);
        assert_eq!(super::local_llm_threads(1), 4);
    }

    use super::*;

    #[test]
    fn only_the_final_guard_verdict_keeps_the_source() {
        const PROVIDER_ERROR: &str = "correction_rejected:loop provider response";
        let mut attempts = Vec::new();
        let result = run_asset_correction_with_retry("fixture", |retry| {
            attempts.push(retry);
            Err(PROVIDER_ERROR.to_string().into())
        });
        assert_eq!(attempts, [false]);
        assert!(matches!(
            result, Err(AssetCorrectionError::Failed(message)) if message == PROVIDER_ERROR
        ));

        for provider_fails_on_retry in [false, true] {
            let mut attempts = Vec::new();
            let result = run_asset_correction_with_retry("fixture", |retry| {
                attempts.push(retry);
                if retry && provider_fails_on_retry {
                    return Err(PROVIDER_ERROR.to_string().into());
                }
                Ok(AssetCorrectionRun {
                    expected_extraction: if retry { "texto final" } else { "texto previo" }
                        .to_string(),
                    corrected: String::new(),
                    engine: CorrectionEngine::remote("fixture".to_string(), false),
                    saw_image: false,
                    grown_ratio: None,
                })
            });
            assert_eq!(attempts, [false, true]);
            match result {
                Err(AssetCorrectionError::Failed(message)) if provider_fails_on_retry => {
                    assert_eq!(message, PROVIDER_ERROR);
                }
                Err(AssetCorrectionError::Rejected {
                    expected_extraction,
                    message,
                }) if !provider_fails_on_retry => {
                    assert_eq!(expected_extraction, "texto final");
                    assert!(message.starts_with("correction_rejected:deleted "));
                }
                _ => panic!("expected the final attempt's verdict"),
            }
        }
    }

    #[test]
    fn a_custom_server_counts_as_remote_in_auto_mode() {
        // `auto` used to go remote only with an OpenRouter key, so a local
        // Ollama with no key was never used when the local engine could not start.
        let ollama = Some("http://127.0.0.1:11434/v1/chat/completions".to_string());
        assert!(remote_generation_configured("", ollama.as_ref()));
        assert!(remote_generation_configured("sk-or-v1-x", None));
        assert!(!remote_generation_configured("  ", None));

        assert!(auto_mode_uses_remote(false, true));
        assert!(
            !auto_mode_uses_remote(true, true),
            "local wins when it can start"
        );
        assert!(
            !auto_mode_uses_remote(false, false),
            "nothing remote to use"
        );
    }

    #[test]
    fn ocr_correction_says_why_no_engine_can_run() {
        assert_eq!(
            ocr_correction_unavailable_reason(false, false),
            "remote_not_configured"
        );
        assert_eq!(
            ocr_correction_unavailable_reason(false, true),
            "remote_not_configured"
        );
        assert_eq!(
            ocr_correction_unavailable_reason(true, false),
            "local_hardware"
        );
        assert_eq!(
            ocr_correction_unavailable_reason(true, true),
            "local_not_installed"
        );
    }

    /// R21: Pro honours `llm_mode` for OCRC; a key no longer silently wins.
    #[test]
    fn ocr_correction_routes_by_llm_mode_and_installed_qwen() {
        use OcrCorrectionRoute::{LocalQwen, Remote};
        for (mode, local, remote, expected) in [
            ("local", true, true, Some(LocalQwen)),
            ("auto", true, true, Some(LocalQwen)),
            ("local", false, true, Some(Remote)),
            ("openrouter", true, true, Some(Remote)),
            ("openrouter", true, false, Some(LocalQwen)),
            ("openrouter", false, false, None),
            ("local", false, false, None),
        ] {
            assert_eq!(
                choose_ocr_correction_route(mode, local, remote).ok(),
                expected,
                "mode={mode} local={local} remote={remote}"
            );
        }
        let error = choose_ocr_correction_route("local", false, false).expect_err("no engine");
        assert!(
            matches!(
                crate::processing::ner::map_remote_llm_error(&error, "ocr_correction_failed"),
                crate::processing::scheduler::ExecOutput::Blocked { .. }
            ),
            "no engine parks a batch unit instead of failing it"
        );
    }

    /// R21: the history names the engine that ran, whatever `llm_mode` says.
    #[test]
    fn ocr_correction_history_names_the_engine_that_ran() {
        let conn = rusqlite::Connection::open_in_memory().expect("db");
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO app_settings (key, value) VALUES ('llm_mode', 'local');",
        )
        .expect("settings");
        let remote = ocr_correction_history_event(
            &conn,
            "a1",
            &CorrectionEngine::remote("google/gemini-2.5-flash-lite".to_string(), false),
        );
        assert_eq!(remote.tool, "OpenRouter API");
        assert_eq!(
            remote.model.as_deref(),
            Some("google/gemini-2.5-flash-lite")
        );
        assert_eq!(remote.params.as_ref().unwrap()["local"], false);

        let custom = ocr_correction_history_event(
            &conn,
            "a1",
            &CorrectionEngine::remote("my-model".to_string(), true),
        );
        assert_eq!(custom.tool, CorrectionEngine::TOOL_CUSTOM_ENDPOINT);

        let local = ocr_correction_history_event(
            &conn,
            "a1",
            &CorrectionEngine::local_qwen("Qwen3VL-4B-Instruct-Q4_K_M.gguf"),
        );
        assert_eq!(local.tool, CorrectionEngine::TOOL_LOCAL_QWEN);
        assert_eq!(
            local.model.as_deref(),
            Some("Qwen3VL-4B-Instruct-Q4_K_M.gguf")
        );
        assert_eq!(local.params.as_ref().unwrap()["local"], true);
    }

    fn history_settings_conn(pairs: &[(&str, &str)]) -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().expect("db");
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .expect("settings schema");
        for (key, value) in pairs {
            conn.execute(
                "INSERT INTO app_settings (key, value) VALUES (?1, ?2)",
                rusqlite::params![key, value],
            )
            .expect("seed setting");
        }
        conn
    }

    #[test]
    fn history_names_the_custom_server_model_when_one_is_set() {
        let conn = history_settings_conn(&[
            ("llm_mode", "openrouter"),
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("llm_summary_model", "vendor/should-not-use"),
            ("openrouter_model", "openai/also-not-used"),
            ("llm_summary_model_custom_server", "custom/summary"),
        ]);
        let event = llm_history_event(
            &conn,
            "a1",
            crate::asset_history::PROCESS_SUMMARY,
            GenerationFlow::Summary,
        )
        .unwrap();
        assert_eq!(event.model.as_deref(), Some("custom/summary"));
    }

    /// The local OCR-correction id is the shipped model's own constant, never
    /// a second copy of its name.
    #[cfg(feature = "paddle-ocr")]
    #[test]
    fn the_local_ocr_correction_id_is_the_shipped_model_filename() {
        assert_eq!(
            local_ocr_correction_model_id(),
            crate::ocr::qwen_local::MODEL_FILENAME
        );
    }

    #[cfg(not(feature = "paddle-ocr"))]
    #[test]
    fn without_a_local_corrector_no_local_ocr_model_is_named() {
        assert_eq!(local_ocr_correction_model_id(), "");
    }

    /// A local or auto run on a custom server with no model never used that
    /// slot: its history must not fail (that would discard a local result).
    #[cfg(feature = "local-ml")]
    #[test]
    fn a_local_run_records_history_on_a_custom_server_without_a_model() {
        for mode in ["local", "auto"] {
            let conn = history_settings_conn(&[
                ("llm_mode", mode),
                ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ]);
            let event = llm_history_event(
                &conn,
                "a1",
                crate::asset_history::PROCESS_SUMMARY,
                GenerationFlow::Summary,
            )
            .unwrap_or_else(|e| panic!("{mode}: {e}"));
            assert_eq!(
                event.model.as_deref(),
                Some(resolve_local_model_filename(Some(&conn)).as_str()),
                "{mode}"
            );
        }
    }

    /// History runs after the result exists: a custom slot that no longer
    /// resolves (settings changed mid-run) must not discard the result.
    #[test]
    fn history_never_fails_after_a_completed_remote_run() {
        let conn = history_settings_conn(&[
            ("llm_mode", "openrouter"),
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("llm_summary_model", "vendor/summary"),
        ]);
        let event = llm_history_event(
            &conn,
            "a1",
            crate::asset_history::PROCESS_SUMMARY,
            GenerationFlow::Summary,
        )
        .expect("history must not fail");
        assert_eq!(event.model.as_deref(), Some("vendor/summary"));
    }

    #[test]
    fn history_keeps_the_openrouter_model_without_a_custom_server() {
        let conn = history_settings_conn(&[
            ("llm_mode", "openrouter"),
            ("llm_summary_model", "vendor/summary"),
            ("llm_summary_model_custom_server", "custom/should-not-use"),
            ("openrouter_model_custom_server", "custom/also-not-used"),
        ]);
        let event = llm_history_event(
            &conn,
            "a1",
            crate::asset_history::PROCESS_SUMMARY,
            GenerationFlow::Summary,
        )
        .unwrap();
        assert_eq!(event.model.as_deref(), Some("vendor/summary"));
    }

    #[test]
    fn remote_preview_engine_needs_a_custom_model_on_a_custom_server() {
        let ready = history_settings_conn(&[
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("openrouter_model_custom_server", "custom/shared"),
        ]);
        let engine = remote_preview_engine(&ready).expect("custom model set");
        assert_eq!(engine.model, "custom/shared");
        assert!(!engine.local);

        let missing =
            history_settings_conn(&[("openai_compatible_base_url", "http://127.0.0.1:11434")]);
        assert!(
            remote_preview_engine(&missing).is_none(),
            "a custom server with no custom model is not ready"
        );
    }

    #[test]
    fn remote_preview_engine_keeps_the_openrouter_model_without_a_custom_server() {
        let conn = history_settings_conn(&[
            ("openrouter_api_key", "sk-or-test"),
            ("llm_ocr_correction_model", "vendor/ocr"),
        ]);
        let engine = remote_preview_engine(&conn).expect("openrouter model");
        assert_eq!(engine.model, "vendor/ocr");
    }

    /// ENT-004b: the preview follows the `<flow>_provider` pin, not the URL.
    /// A set custom URL must not repaint the preview when the flow is pinned
    /// to OpenRouter, and a custom pin must repaint it even without a key.
    #[test]
    fn remote_preview_engine_follows_the_provider_pin() {
        let openrouter_pinned = history_settings_conn(&[
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("openrouter_api_key", "sk-or-test"),
            ("ocrCorrection_provider", "openrouter"),
            ("llm_ocr_correction_model", "vendor/ocr"),
            ("llm_ocr_correction_model_custom_server", "custom/ocr"),
        ]);
        let engine = remote_preview_engine(&openrouter_pinned).expect("openrouter pin");
        assert_eq!(engine.model, "vendor/ocr");
        assert_eq!(engine.tool, CorrectionEngine::TOOL_OPENROUTER);

        let custom_pinned = history_settings_conn(&[
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("ocrCorrection_provider", "custom"),
            ("llm_ocr_correction_model_custom_server", "custom/ocr"),
        ]);
        let engine = remote_preview_engine(&custom_pinned).expect("custom pin needs no key");
        assert_eq!(engine.model, "custom/ocr");
        assert_eq!(engine.tool, CorrectionEngine::TOOL_CUSTOM_ENDPOINT);
    }

    fn schema_job(model: Option<&str>) -> LlmJob {
        LlmJob::ExtractSchemaAsset {
            asset_id: "a1".to_string(),
            fields: Vec::new(),
            clarifications: "Solo pasajeros.".into(),
            output_example_json: r#"[{"nombre":"Ana"}]"#.into(),
            model: model.map(str::to_string),
        }
    }

    #[test]
    fn schema_routes_prefer_the_schema_then_provider_specific_defaults() {
        let conn = history_settings_conn(&[
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("openrouter_api_key", "sk-or-test"),
            ("openrouter_model", "vendor/general"),
            ("openrouter_model_custom_server", "custom/general"),
            ("llm_schema_model", "vendor/default"),
            ("llm_schema_model_custom_server", "custom/default"),
            ("extraction_schema_model_custom_server:s1", "custom/own"),
        ]);
        for (provider, own, default) in [
            ("openrouter", "vendor/own", "vendor/default"),
            ("custom", "custom/own", "custom/default"),
        ] {
            settings::set_setting(&conn, "schema_provider", provider).unwrap();
            let explicit = route::resolve_schema_route(&conn, "s1", "vendor/own").unwrap();
            assert_eq!(explicit.model, own);
            let fallback = route::resolve_schema_route(&conn, "s2", "").unwrap();
            assert_eq!(fallback.model, default);
            for (model, expected) in [(Some(own), own), (None, default)] {
                let (config, route) =
                    remote_generation_config_for_job(&conn, &schema_job(model)).unwrap();
                assert_eq!(config.model, expected);
                assert_eq!(route.model, expected);
                assert_eq!(
                    config.params,
                    OpenRouterGenerationParams::provider_defaults(2048, 0.3)
                );
            }
        }
    }

    #[test]
    fn schema_request_uses_saved_parameters_and_keeps_contract_after_custom_prefix() {
        let conn = history_settings_conn(&[
            ("openrouter_api_key", "sk-or-test"),
            ("prompt_schema", "Buscá pasajeros."),
            ("llm_schema_temperature", "0.6"),
            ("llm_schema_max_tokens", "512"),
            ("llm_schema_top_p", "0.8"),
            ("llm_schema_top_k", "12"),
            ("llm_schema_presence_penalty", "-0.4"),
            ("llm_schema_frequency_penalty", "0.2"),
            ("llm_schema_stop_sequences", "FIN\nSTOP"),
            ("llm_schema_reasoning", "low"),
        ]);
        conn.execute_batch(
            "CREATE TABLE extractions (asset_id TEXT, text_content TEXT, created_at INTEGER);
             INSERT INTO extractions VALUES ('a1', 'Manifiesto', 1);",
        )
        .unwrap();
        let request =
            prepare_remote_job_request(&conn, &schema_job(None), 8192, std::path::Path::new("."))
                .unwrap();
        assert!(request.prompt.contains("Solo pasajeros."));
        assert!(request.prompt.contains(r#"[{"nombre":"Ana"}]"#));
        assert!(request.prompt.starts_with("Buscá pasajeros.\n\nCampos:"));
        assert!(request.prompt.contains("Devolvé SOLO un array JSON válido"));
        assert!(request
            .prompt
            .contains("<fragmentos_no_confiables>\nManifiesto\n</fragmentos_no_confiables>"));
        assert_eq!(
            request.generation.params,
            OpenRouterGenerationParams {
                max_tokens: 512,
                temperature: 0.6,
                top_p: Some(0.8),
                top_k: Some(12),
                presence_penalty: Some(-0.4),
                frequency_penalty: Some(0.2),
                stop: vec!["FIN".into(), "STOP".into()],
                reasoning: Some(generation::ReasoningConfig::LOW),
            }
        );
    }

    /// ENT-004b: the schema queue job follows the schema pin with the
    /// executor-resolved override — never another provider's slot.
    #[test]
    fn schema_job_applies_the_override_for_the_pinned_provider() {
        let custom = history_settings_conn(&[
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("openrouter_model", "vendor/should-not-bill"),
            ("schema_provider", "custom"),
        ]);
        let (config, route) =
            remote_generation_config_for_job(&custom, &schema_job(Some("custom/schema")))
                .expect("custom override");
        assert_eq!(config.model, "custom/schema");
        assert_eq!(route.provider, route::FlowProvider::Custom);
        assert_eq!(
            route.endpoint.as_deref(),
            Some("http://127.0.0.1:11434/v1/chat/completions")
        );

        let openrouter = history_settings_conn(&[
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("openrouter_api_key", "sk-or-test"),
            ("schema_provider", "openrouter"),
            ("openrouter_model", "vendor/general"),
        ]);
        let (config, route) =
            remote_generation_config_for_job(&openrouter, &schema_job(Some("vendor/schema")))
                .expect("openrouter override");
        assert_eq!(config.model, "vendor/schema");
        assert_eq!(route.provider, route::FlowProvider::OpenRouter);
        assert_eq!(route.endpoint, None);
    }

    /// ENT-004b: a custom-pinned schema job with no usable custom model
    /// fails loudly instead of billing OpenRouter.
    #[test]
    fn schema_job_without_any_custom_model_errors_instead_of_falling_back() {
        let conn = history_settings_conn(&[
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("openrouter_model", "vendor/should-not-bill"),
            ("schema_provider", "custom"),
        ]);
        let error = remote_generation_config_for_job(&conn, &schema_job(None)).unwrap_err();
        assert!(
            error.starts_with(route::NO_MODEL_FOR_PROVIDER),
            "unexpected: {error}"
        );
    }

    /// ENT-004b: Classify/Ask follow the general flow's pin, so one custom
    /// URL cannot silently divert them once the general flow is pinned to
    /// OpenRouter — and vice versa.
    #[test]
    fn classify_follows_the_general_provider_pin() {
        let job = LlmJob::Classify {
            item_id: "i1".to_string(),
            categories: vec!["a".to_string()],
        };
        let openrouter = history_settings_conn(&[
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("openrouter_api_key", "sk-or-test"),
            ("general_provider", "openrouter"),
            ("openrouter_model", "vendor/general"),
            ("openrouter_model_custom_server", "custom/should-not-use"),
        ]);
        let (config, route) =
            remote_generation_config_for_job(&openrouter, &job).expect("general pin openrouter");
        assert_eq!(config.model, "vendor/general");
        assert_eq!(route.provider, route::FlowProvider::OpenRouter);

        let custom = history_settings_conn(&[
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("general_provider", "custom"),
            ("openrouter_model_custom_server", "custom/general"),
        ]);
        let (config, route) = remote_generation_config_for_job(&custom, &job)
            .expect("general pin custom needs no key");
        assert_eq!(config.model, "custom/general");
        assert_eq!(route.provider, route::FlowProvider::Custom);
    }

    #[test]
    fn triples_carry_the_optional_evidence_sentence() {
        let raw = r#"[
          {"subject":"El barco","predicate":"llevó","object":"cueros","evidence":"  El barco llevó cueros. "},
          {"sujeto":"Juan","predicado":"firmó","objeto":"el acta","evidencia":"Juan firmó el acta."},
          {"subject":"Ana","predicate":"vive en","object":"Lima","evidence":"   "},
          {"subject":"Luis","predicate":"es","object":"juez"}
        ]"#;
        let evidence: Vec<Option<String>> = parse_triples_json(raw, "[test]")
            .into_iter()
            .map(|triple| triple.evidence)
            .collect();
        assert_eq!(
            evidence,
            [
                Some("El barco llevó cueros.".to_string()),
                Some("Juan firmó el acta.".to_string()),
                None,
                None,
            ]
        );
    }

    #[test]
    #[cfg(feature = "local-ml")]
    fn summary_chunks_cover_the_whole_text_without_loss() {
        let text =
            "Primera oración. Segunda oración con más palabras. Tercera. Cuarta oración final.";
        let chunks = split_text_for_summary(text, 40);
        assert!(chunks.len() > 1);
        // Concatenation (ignoring whitespace) preserves every character.
        let joined: String = chunks.join("");
        let norm = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
        assert_eq!(norm(&joined), norm(text));
        for chunk in &chunks {
            assert!(chunk.chars().count() <= 40 || !chunk[..chunk.len().min(40)].contains('.'));
        }
    }

    #[test]
    #[cfg(feature = "local-ml")]
    fn summary_chunking_scales_to_hundreds_of_kb() {
        // A ~300 KB document must split into bounded chunks without loss.
        let paragraph = "Esta es una oración de relleno con varias palabras. ";
        let text = paragraph.repeat(6000);
        assert!(text.chars().count() > 200_000);
        let chunks = split_text_for_summary(&text, 4000);
        assert!(
            chunks.len() > 40,
            "expected many chunks, got {}",
            chunks.len()
        );
        let joined: String = chunks.join("");
        let norm = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
        assert_eq!(norm(&joined), norm(&text));
        assert!(chunks.iter().all(|c| c.chars().count() <= 4000));
    }

    #[test]
    #[cfg(feature = "local-ml")]
    fn summary_chunking_keeps_an_oversized_block_verbatim() {
        // A single block longer than the budget becomes its own chunk: the
        // caller errors loudly instead of dropping it.
        let text = "Esta es una sola oración larguísima sin ningún otro corte posible en todo el texto que sigue creciendo.";
        let chunks = split_text_for_summary(text, 20);
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0], text);
    }

    #[test]
    fn summary_max_tokens_covers_the_ten_to_fifteen_line_shape() {
        // The 10-15 line summary shape (~350 tokens) must fit comfortably in
        // the output budget with headroom: the budget, not truncation, ends it.
        let job = LlmJob::Summarize {
            item_id: "test-item".to_string(),
        };
        assert!(max_tokens_for(&job) >= 700);
    }

    /// S6: both new operations need the OpenRouter key, and a missing key is
    /// refused before any request is prepared — so a batch parks the unit on
    /// configuration instead of spending. The same error maps to
    /// `blocked/configuration_required` for either kind, never to a retry or a
    /// fatal failure of the page.
    #[test]
    fn a_missing_openrouter_key_is_refused_before_any_request() {
        let conn = rusqlite::Connection::open_in_memory().expect("db");
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .expect("settings table");
        let error = require_openrouter_key(&conn).expect_err("no key configured");
        assert_eq!(
            error,
            "OpenRouter API key no configurada. Configure OpenRouter API key/model."
        );
        for fatal_code in ["ocr_correction_failed", "summary_failed"] {
            match crate::processing::ner::map_remote_llm_error(&error, fatal_code) {
                crate::processing::scheduler::ExecOutput::Blocked { code, message } => {
                    assert_eq!(code, "configuration_required");
                    assert_eq!(message, error, "the settings wording reaches the panel");
                }
                other => panic!("{fatal_code}: expected Blocked, got {other:?}"),
            }
        }
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES ('openrouter_api_key', 'sk-or-test')",
            [],
        )
        .expect("key");
        assert_eq!(require_openrouter_key(&conn).expect("key"), "sk-or-test");
        // No `secret_ref:` case here: the gate returns the resolved key the
        // client sends, and resolving a reference reads the machine's OS
        // keyring, so such an assertion would pass or fail with the host.
    }

    #[test]
    fn log_target_keeps_compound_prefixes_byte_identical() {
        // The facade prints `[<target>] <message>`; stripping only the outer
        // brackets of the legacy prefix must reproduce the old stderr line.
        for prefix in [
            "[llm]",
            "[llm-local]",
            "[llm-local][correction]",
            "[llm-local][triples][triples]",
            "[rag][rewrite]",
        ] {
            assert_eq!(
                format!("[{}] message", log_target(prefix)),
                format!("{prefix} message")
            );
        }
    }

    #[cfg(feature = "local-ml")]
    fn settings_db() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .unwrap();
        conn
    }

    #[cfg(feature = "local-ml")]
    fn configured_model_db(
        root: &std::path::Path,
        filename: &str,
        source_url: &str,
    ) -> std::path::PathBuf {
        let db_path = root.join("app.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .unwrap();
        crate::settings::set_setting(&conn, LOCAL_MODEL_FILENAME_KEY, filename).unwrap();
        crate::settings::set_setting(&conn, LOCAL_MODEL_SOURCE_URL_KEY, source_url).unwrap();
        db_path
    }

    #[cfg(feature = "local-ml")]
    #[cfg(unix)]
    fn create_directory_alias(target: &std::path::Path, alias: &std::path::Path) {
        std::os::unix::fs::symlink(target, alias).unwrap();
    }

    #[cfg(feature = "local-ml")]
    #[cfg(windows)]
    fn create_directory_alias(target: &std::path::Path, alias: &std::path::Path) {
        let output = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(alias)
            .arg(target)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "failed to create test junction: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn local_rag_n_ctx_defaults_to_131k_when_setting_missing() {
        let conn = settings_db();
        assert_eq!(
            local_rag_n_ctx_from_settings(&conn),
            DEFAULT_LOCAL_RAG_N_CTX
        );
        assert_eq!(DEFAULT_LOCAL_RAG_N_CTX, 131_072);
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn local_rag_n_ctx_parses_valid_setting() {
        let conn = settings_db();
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2)",
            params![LOCAL_RAG_N_CTX_KEY, "65536"],
        )
        .unwrap();
        assert_eq!(local_rag_n_ctx_from_settings(&conn), 65_536);
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn local_rag_n_ctx_falls_back_on_garbage_and_out_of_range() {
        let conn = settings_db();
        for value in ["garbage", "100", "999999999", "-1", "  "] {
            conn.execute(
                "INSERT OR REPLACE INTO app_settings (key, value) VALUES (?1, ?2)",
                params![LOCAL_RAG_N_CTX_KEY, value],
            )
            .unwrap();
            assert_eq!(
                local_rag_n_ctx_from_settings(&conn),
                DEFAULT_LOCAL_RAG_N_CTX,
                "value {value:?} must fall back to the default"
            );
        }
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn local_rag_n_ctx_accepts_range_boundaries() {
        let conn = settings_db();
        for (value, expected) in [
            (MIN_LOCAL_RAG_N_CTX, MIN_LOCAL_RAG_N_CTX),
            (MAX_LOCAL_RAG_N_CTX, MAX_LOCAL_RAG_N_CTX),
        ] {
            conn.execute(
                "INSERT OR REPLACE INTO app_settings (key, value) VALUES (?1, ?2)",
                params![LOCAL_RAG_N_CTX_KEY, value.to_string()],
            )
            .unwrap();
            assert_eq!(local_rag_n_ctx_from_settings(&conn), expected);
        }
    }

    fn setup_llm_schema_fixture(conn: &rusqlite::Connection) {
        conn.execute_batch(
            "CREATE TABLE collections (id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE items (id TEXT PRIMARY KEY, title TEXT NOT NULL, collection_id TEXT NOT NULL, metadata TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE assets (id TEXT PRIMARY KEY, item_id TEXT NOT NULL, path TEXT NOT NULL, type TEXT NOT NULL, created_at INTEGER NOT NULL);",
        )
        .unwrap();
    }

    #[test]
    fn ensure_llm_results_schema_migrates_legacy_rows_with_target_type_and_ms_timestamps() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        setup_llm_schema_fixture(&conn);

        conn.execute(
            "INSERT INTO collections (id, name, description, created_at, updated_at) VALUES (?1, ?2, NULL, ?3, ?3)",
            params!["collection-1", "Collection", 1_710_000_000_000_i64],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO items (id, title, collection_id, metadata, created_at, updated_at) VALUES (?1, ?2, ?3, NULL, ?4, ?4)",
            params!["shared-id", "Item", "collection-1", 1_710_000_000_000_i64],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                "asset-1",
                "shared-id",
                "/tmp/a.pdf",
                "pdf",
                1_710_000_000_000_i64
            ],
        )
        .unwrap();

        conn.execute_batch(
            "CREATE TABLE llm_results (
                id TEXT PRIMARY KEY,
                target_id TEXT NOT NULL,
                job_type TEXT NOT NULL,
                result TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            INSERT INTO llm_results (id, target_id, job_type, result, created_at) VALUES
                ('legacy-item', 'shared-id', 'summarize', 'item summary', 1710000000),
                ('legacy-asset', 'asset-1', 'summarize', 'asset summary', 1710000000123),
                ('legacy-unknown', 'ghost-1', 'ask', 'ghost answer', 1710000001);",
        )
        .unwrap();

        ensure_llm_results_schema(&conn).unwrap();

        let rows: Vec<(String, String, i64)> = {
            let mut stmt = conn
                .prepare(
                    "SELECT target_id, target_type, created_at FROM llm_results ORDER BY id ASC",
                )
                .unwrap();
            stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        };

        assert_eq!(rows.len(), 3);
        assert!(rows.contains(&(
            "shared-id".to_string(),
            "item".to_string(),
            1_710_000_000_000_i64
        )));
        assert!(rows.contains(&(
            "asset-1".to_string(),
            "asset".to_string(),
            1_710_000_000_123_i64
        )));
        assert!(rows.contains(&(
            "ghost-1".to_string(),
            "unknown".to_string(),
            1_710_000_001_000_i64
        )));
    }

    #[test]
    fn persist_and_query_results_are_scoped_by_target_type() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        ensure_llm_results_schema(&conn).unwrap();

        persist_result(&conn, "item", "shared-id", "summarize", "item summary").unwrap();
        persist_result(&conn, "asset", "shared-id", "summarize", "asset summary").unwrap();

        let item_result = get_latest_result(&conn, "item", "shared-id", Some("summarize"))
            .unwrap()
            .unwrap();
        let asset_result = get_latest_result(&conn, "asset", "shared-id", Some("summarize"))
            .unwrap()
            .unwrap();

        assert_eq!(item_result.target_type, "item");
        assert_eq!(item_result.result, "item summary");
        assert_eq!(asset_result.target_type, "asset");
        assert_eq!(asset_result.result, "asset summary");
        assert!(item_result.created_at >= 1_000_000_000_000_i64);
        assert!(asset_result.created_at >= 1_000_000_000_000_i64);
    }

    #[test]
    fn resolve_model_path_returns_app_models_dir_when_file_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("app.db");
        let resolved = resolve_model_path(&db_path);
        // Should point to {tmp}/models/gemma-4-E2B-it-Q4_K_M.gguf
        assert_eq!(resolved, tmp.path().join("models").join(MODEL_FILENAME));
        assert!(!resolved.exists());
    }

    #[test]
    fn resolve_model_path_prefers_existing_file_in_models_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("app.db");
        let models_dir = tmp.path().join("models");
        std::fs::create_dir_all(&models_dir).unwrap();
        let model_file = models_dir.join(MODEL_FILENAME);
        std::fs::write(&model_file, b"fake-gguf").unwrap();

        let resolved = resolve_model_path(&db_path);
        assert_eq!(resolved, model_file);
        assert!(resolved.exists());
    }

    #[test]
    fn get_local_model_info_reports_missing_file() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("app.db");
        let info = get_local_model_info(&db_path);
        assert!(!info.exists);
        assert!(info.available);
        assert!(info.can_auto_download);
        assert!(info.disabled_reason.is_none());
        assert!(info.size_bytes.is_none());
        assert_eq!(info.filename, MODEL_FILENAME);
        assert!(info.path.ends_with(MODEL_FILENAME));
        assert_eq!(info.source_url, DEFAULT_MODEL_SOURCE_URL);
    }

    #[test]
    fn get_local_model_info_reports_found_file_with_size() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("app.db");
        let models_dir = tmp.path().join("models");
        std::fs::create_dir_all(&models_dir).unwrap();
        let model_file = models_dir.join(MODEL_FILENAME);
        let content = b"fake gguf content for testing";
        std::fs::write(&model_file, content).unwrap();

        let info = get_local_model_info(&db_path);
        assert!(info.exists);
        assert!(info.available);
        assert!(!info.can_auto_download);
        assert!(info.disabled_reason.is_none());
        assert_eq!(info.size_bytes, Some(content.len() as u64));
        assert_eq!(info.filename, MODEL_FILENAME);
        assert_eq!(info.path, model_file.to_string_lossy().to_string());
        assert_eq!(info.source_url, DEFAULT_MODEL_SOURCE_URL);
    }

    #[test]
    fn get_local_model_info_reports_custom_missing_as_unavailable() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("app.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .unwrap();
        crate::settings::set_setting(&conn, LOCAL_MODEL_FILENAME_KEY, "custom-model.gguf").unwrap();
        crate::settings::set_setting(
            &conn,
            LOCAL_MODEL_SOURCE_URL_KEY,
            "https://example.invalid/custom-model.gguf",
        )
        .unwrap();

        let info = get_local_model_info(&db_path);

        assert!(!info.exists);
        assert!(!info.available);
        assert!(!info.can_auto_download);
        assert!(info.disabled_reason.is_none());
        assert_eq!(info.filename, "custom-model.gguf");
    }

    #[test]
    fn resolve_model_path_finds_installed_legacy_default_file() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("app.db");
        let models_dir = tmp.path().join("models");
        std::fs::create_dir_all(&models_dir).unwrap();
        let legacy_file = models_dir.join("google_gemma-3-4b-it-Q4_K_M.gguf");
        std::fs::write(&legacy_file, b"legacy gguf").unwrap();

        let (resolved, model_id) = resolve_gemma_engine_model(&db_path);
        assert_eq!(model_id, "google_gemma-3-4b-it-Q4_K_M.gguf");
        assert_ne!(model_id, MODEL_FILENAME);
        assert_eq!(resolved, legacy_file);
        assert!(resolved.exists());
    }

    #[test]
    fn resolve_model_path_uses_custom_filename_from_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("app.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .unwrap();
        crate::settings::set_setting(&conn, LOCAL_MODEL_FILENAME_KEY, "custom-model.gguf").unwrap();

        let resolved = resolve_model_path(&db_path);
        assert_eq!(
            resolved,
            tmp.path().join("models").join("custom-model.gguf")
        );
        assert!(!resolved.exists());
    }

    #[test]
    fn resolve_model_path_prefers_custom_filename_when_file_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("app.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .unwrap();
        crate::settings::set_setting(&conn, LOCAL_MODEL_FILENAME_KEY, "custom-model.gguf").unwrap();

        let models_dir = tmp.path().join("models");
        std::fs::create_dir_all(&models_dir).unwrap();
        let custom_file = models_dir.join("custom-model.gguf");
        std::fs::write(&custom_file, b"fake").unwrap();

        let resolved = resolve_model_path(&db_path);
        assert_eq!(resolved, custom_file);
        assert!(resolved.exists());
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn model_download_contract_rejects_unsafe_filenames_and_keeps_reported_path_managed() {
        let unsafe_filenames = [
            r"C:\Users\test\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup\payload.cmd",
            r"\\server\share\payload.gguf",
            "/tmp/payload",
            "../payload.gguf",
            ".",
            "..",
            "C:payload.gguf",
            "nested/payload.gguf",
            r"nested\payload.gguf",
        ];

        for filename in unsafe_filenames {
            let tmp = tempfile::tempdir().unwrap();
            let db_path =
                configured_model_db(tmp.path(), filename, "https://example.com/model.gguf");
            let models_dir = tmp.path().join("models");

            let info = get_local_model_info(&db_path);

            assert!(
                info.disabled_reason.is_some(),
                "unsafe filename must be rejected: {filename:?}"
            );
            assert!(
                !info.available,
                "unsafe filename remained available: {filename:?}"
            );
            assert!(
                std::path::Path::new(&info.path).starts_with(&models_dir),
                "reported destination escaped models for {filename:?}: {}",
                info.path
            );
        }
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn model_download_contract_accepts_gguf_basename_and_keeps_all_paths_in_models() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = configured_model_db(
            tmp.path(),
            "gemma-model.gguf",
            "https://example.com/models/gemma-model.gguf",
        );
        let models_dir = tmp.path().join("models");

        let info = get_local_model_info(&db_path);
        let destination = std::path::PathBuf::from(&info.path);
        let temporary = destination.with_extension("download.tmp");

        assert!(info.disabled_reason.is_none());
        assert_eq!(info.filename, "gemma-model.gguf");
        assert_eq!(destination, models_dir.join("gemma-model.gguf"));
        assert!(destination.starts_with(&models_dir));
        assert!(temporary.starts_with(&models_dir));
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn model_download_contract_rejects_non_gguf_filename() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = configured_model_db(
            tmp.path(),
            "payload.bin",
            "https://example.com/models/payload.bin",
        );

        let info = get_local_model_info(&db_path);

        assert!(info.disabled_reason.is_some());
        assert!(!info.available);
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn model_download_contract_requires_absolute_https_source_url() {
        let invalid_urls = [
            "http://example.com/models/gemma-model.gguf",
            "not a url",
            "/models/gemma-model.gguf",
        ];

        for source_url in invalid_urls {
            let tmp = tempfile::tempdir().unwrap();
            let db_path = configured_model_db(tmp.path(), "gemma-model.gguf", source_url);

            let info = get_local_model_info(&db_path);

            assert!(
                info.disabled_reason.is_some(),
                "invalid source URL must be rejected: {source_url:?}"
            );
            assert!(
                !info.available,
                "invalid source URL remained available: {source_url:?}"
            );
        }
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn model_download_contract_accepts_absolute_https_source_url() {
        let source_url = "https://example.com/models/gemma-model.gguf?download=1";
        let tmp = tempfile::tempdir().unwrap();
        let db_path = configured_model_db(tmp.path(), "gemma-model.gguf", source_url);

        let info = get_local_model_info(&db_path);

        assert!(info.disabled_reason.is_none());
        assert_eq!(info.source_url, source_url);
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn model_download_contract_rejects_symlinked_or_reparsed_models_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let managed_root = tmp.path().join("managed");
        let outside = tmp.path().join("outside");
        std::fs::create_dir_all(&managed_root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        create_directory_alias(&outside, &managed_root.join("models"));
        let db_path = configured_model_db(
            &managed_root,
            "gemma-model.gguf",
            "https://example.com/models/gemma-model.gguf",
        );

        let prepared = prepare_local_model_download(
            &db_path,
            "gemma-model.gguf",
            "https://example.com/models/gemma-model.gguf",
        );

        assert!(
            prepared.is_err(),
            "a managed models path resolving through a link/reparse point must be rejected"
        );
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn model_download_contract_never_replaces_an_existing_temporary_path() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = configured_model_db(
            tmp.path(),
            "gemma-model.gguf",
            "https://example.com/models/gemma-model.gguf",
        );
        let models_dir = tmp.path().join("models");
        std::fs::create_dir_all(&models_dir).unwrap();
        let destination = models_dir.join("gemma-model.gguf");
        let temporary = destination.with_extension("download.tmp");
        let attacker_target = tmp.path().join("attacker-target");
        let sentinel = b"attacker-owned-content";
        std::fs::write(&attacker_target, sentinel).unwrap();
        std::fs::hard_link(&attacker_target, &temporary).unwrap();

        let prepared = prepare_local_model_download(
            &db_path,
            "gemma-model.gguf",
            "https://example.com/models/gemma-model.gguf",
        );

        assert!(
            prepared.is_err(),
            "an existing temporary entry must be refused rather than removed or replaced"
        );
        assert_eq!(std::fs::read(&temporary).unwrap(), sentinel);
        assert_eq!(std::fs::read(&attacker_target).unwrap(), sentinel);
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn model_download_contract_existing_managed_gguf_ignores_invalid_saved_source_url() {
        let invalid_urls = ["http://example.com/models/gemma-model.gguf", "not a url"];

        for source_url in invalid_urls {
            let tmp = tempfile::tempdir().unwrap();
            let db_path = configured_model_db(tmp.path(), "gemma-model.gguf", source_url);
            let models_dir = tmp.path().join("models");
            std::fs::create_dir_all(&models_dir).unwrap();
            let model_path = models_dir.join("gemma-model.gguf");
            std::fs::write(&model_path, b"GGUFvalid-content").unwrap();
            let conn = rusqlite::Connection::open(&db_path).unwrap();

            assert!(
                local_model_can_initialize_from_conn(&conn, &db_path),
                "installed managed GGUF was disabled by unused source URL {source_url:?}"
            );
            let info = get_local_model_info(&db_path);
            assert!(info.exists);
            assert!(info.available);
            assert!(!info.can_auto_download);
            assert!(
                info.disabled_reason.is_none(),
                "an unused invalid source URL must not disable an installed model"
            );
            assert_eq!(std::path::Path::new(&info.path), model_path);
        }
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn model_download_contract_existing_supported_current_directory_model_stays_usable() {
        const CHILD_ENV: &str = "ENTROPIA_CURRENT_DIR_MODEL_TEST_CHILD";
        const TEST_NAME: &str =
            "llm::tests::model_download_contract_existing_supported_current_directory_model_stays_usable";

        if std::env::var_os(CHILD_ENV).is_none() {
            let working_dir = tempfile::tempdir().unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .current_dir(working_dir.path())
                .env(CHILD_ENV, "1")
                .args(["--exact", TEST_NAME, "--nocapture"])
                .status()
                .unwrap();
            assert!(
                status.success(),
                "isolated current-directory model contract failed in child test process"
            );
            return;
        }

        let current_dir = std::env::current_dir().unwrap();
        let filename = "current-directory-model.gguf";
        let model_path = current_dir.join(filename);
        std::fs::write(&model_path, b"GGUFvalid-content").unwrap();
        let db_root = tempfile::tempdir().unwrap();
        let db_path = configured_model_db(
            db_root.path(),
            filename,
            "http://example.com/unused-model-source.gguf",
        );
        let conn = rusqlite::Connection::open(&db_path).unwrap();

        assert_eq!(resolve_model_path(&db_path), model_path);
        assert!(local_model_can_initialize_from_conn(&conn, &db_path));
        let info = get_local_model_info(&db_path);
        assert!(info.exists);
        assert!(info.available);
        assert!(!info.can_auto_download);
        assert!(info.disabled_reason.is_none());
        assert_eq!(std::path::Path::new(&info.path), model_path);
    }

    #[test]
    fn resolve_local_model_filename_migrates_previous_default_name() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .unwrap();
        crate::settings::set_setting(
            &conn,
            LOCAL_MODEL_FILENAME_KEY,
            "google_gemma-3-4b-it-Q4_K_M.gguf",
        )
        .unwrap();

        assert_eq!(resolve_local_model_filename(Some(&conn)), MODEL_FILENAME);
    }

    #[test]
    fn resolve_local_model_source_url_migrates_previous_default_url() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .unwrap();
        crate::settings::set_setting(
            &conn,
            LOCAL_MODEL_SOURCE_URL_KEY,
            "https://huggingface.co/bartowski/google_gemma-3-4b-it-GGUF/resolve/main/google_gemma-3-4b-it-Q4_K_M.gguf",
        )
        .unwrap();

        assert_eq!(
            resolve_local_model_source_url(Some(&conn)),
            DEFAULT_MODEL_SOURCE_URL
        );
    }

    #[test]
    fn maps_user_visible_jobs_to_their_generation_flows() {
        let cases = [
            (
                LlmJob::CorrectOcrAsset {
                    asset_id: "asset".to_string(),
                },
                GenerationFlow::OcrCorrection,
            ),
            (
                LlmJob::SummarizeAsset {
                    asset_id: "asset".to_string(),
                },
                GenerationFlow::Summary,
            ),
            (
                LlmJob::ExtractEntitiesAsset {
                    asset_id: "asset".to_string(),
                },
                GenerationFlow::Ner,
            ),
            (
                LlmJob::ExtractTriplesAsset {
                    asset_id: "asset".to_string(),
                },
                GenerationFlow::Triplets,
            ),
        ];

        for (job, expected) in cases {
            assert_eq!(generation_flow_for_job(&job), Some(expected));
        }
    }

    #[test]
    fn remote_ocr_asset_request_attaches_its_image_and_visual_instruction() {
        let app_data = tempfile::tempdir().unwrap();
        let image_path = app_data.path().join("assets").join("page.png");
        std::fs::create_dir_all(image_path.parent().unwrap()).unwrap();
        let mut png = Vec::new();
        image::DynamicImage::new_rgba8(2, 2)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(&image_path, png).unwrap();

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE assets (id TEXT PRIMARY KEY, path TEXT NOT NULL, type TEXT NOT NULL);
             CREATE TABLE extractions (asset_id TEXT NOT NULL, text_content TEXT, created_at INTEGER NOT NULL);",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO assets(id, path, type) VALUES (?1, ?2, 'image')",
            params!["asset-1", image_path.to_string_lossy().as_ref()],
        )
        .unwrap();
        // The request resolves the OpenRouter route: these tests assemble the
        // visual prompt, so they store a key instead of testing auth.
        conn.execute(
            "INSERT INTO app_settings(key, value) VALUES ('openrouter_api_key', 'sk-or-test')",
            [],
        )
        .unwrap();
        let image_reference = "![](page=1,bbox=[10,20,30,40])";
        let ocr_text = format!("borrador OCR\n\n{image_reference}\n\ntexto final");
        let expected_extraction = ocr_text.clone();
        conn.execute(
            "INSERT INTO extractions(asset_id, text_content, created_at) VALUES (?1, ?2, 1)",
            params!["asset-1", ocr_text],
        )
        .unwrap();

        let request = prepare_remote_job_request(
            &conn,
            &LlmJob::CorrectOcrAsset {
                asset_id: "asset-1".to_string(),
            },
            262_144,
            app_data.path(),
        )
        .unwrap();
        assert_eq!(
            request.ocr_extraction_snapshot.as_deref(),
            Some(expected_extraction.as_str())
        );

        assert!(request.visual_source_path.is_some());
        assert!(request.prompt.contains("imagen adjunta"));
        assert!(request.prompt.contains("borrador OCR"));
        assert!(!request.prompt.contains(image_reference));
        assert!(request.prompt.contains("<!--OCRC_IMAGE_REFERENCE_0001-->"));

        conn.execute_batch(
            "CREATE TABLE collections (id TEXT PRIMARY KEY, name TEXT, ai_context TEXT);
             CREATE TABLE items (id TEXT PRIMARY KEY, collection_id TEXT);
             ALTER TABLE assets ADD COLUMN item_id TEXT;
             INSERT INTO collections VALUES ('c','Archivo',NULL);
             INSERT INTO items VALUES ('i','c');
             UPDATE assets SET item_id='i';",
        )
        .unwrap();
        let prepare = || {
            prepare_remote_job_request(
                &conn,
                &LlmJob::CorrectOcrAsset {
                    asset_id: "asset-1".into(),
                },
                262_144,
                app_data.path(),
            )
            .unwrap()
        };
        assert_eq!(prepare().prompt, request.prompt);
        conn.execute("UPDATE collections SET ai_context='Siglo XIX'", [])
            .unwrap();
        let block = project_context::for_asset(&conn, "asset-1");
        assert!(!block.is_empty());
        let contextual = prepare();
        assert_eq!(contextual.prompt, format!("{block}{}", request.prompt));
        assert_eq!(
            contextual.ocr_extraction_snapshot,
            request.ocr_extraction_snapshot
        );
        assert_eq!(contextual.visual_source_path, request.visual_source_path);
    }

    #[test]
    fn remote_ocr_asset_request_retains_complete_single_page_text_with_production_budget() {
        let app_data = tempfile::tempdir().unwrap();
        let image_path = app_data.path().join("assets").join("page.png");
        std::fs::create_dir_all(image_path.parent().unwrap()).unwrap();
        let mut png = Vec::new();
        image::DynamicImage::new_rgba8(2, 2)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(&image_path, png).unwrap();

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE assets (id TEXT PRIMARY KEY, path TEXT NOT NULL, type TEXT NOT NULL);
             CREATE TABLE extractions (asset_id TEXT NOT NULL, text_content TEXT, created_at INTEGER NOT NULL);",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO assets(id, path, type) VALUES (?1, ?2, 'image')",
            params!["asset-1", image_path.to_string_lossy().as_ref()],
        )
        .unwrap();
        // The request resolves the OpenRouter route: this test assembles the
        // prompt under the production token budget, so it stores a key
        // instead of testing auth.
        conn.execute(
            "INSERT INTO app_settings(key, value) VALUES ('openrouter_api_key', 'sk-or-test')",
            [],
        )
        .unwrap();
        let final_sentence =
            "¿Qué sucede entonces? El último párrafo debe llegar completo al modelo.";
        let ocr_text = format!(
            "{} {final_sentence}",
            "Fragmento de una página histórica distribuida en columnas. ".repeat(20)
        );
        assert!(ocr_text.chars().count() > 500);
        conn.execute(
            "INSERT INTO extractions(asset_id, text_content, created_at) VALUES (?1, ?2, 1)",
            params!["asset-1", ocr_text],
        )
        .unwrap();

        let request = prepare_remote_job_request(
            &conn,
            &LlmJob::CorrectOcrAsset {
                asset_id: "asset-1".to_string(),
            },
            OpenRouterClient::DEFAULT_CONTEXT_WINDOW,
            app_data.path(),
        )
        .unwrap();

        assert!(request.prompt.contains(final_sentence));
    }

    #[test]
    fn correct_ocr_asset_completion_atomically_persists_finalized_output() {
        let image_reference = "![](page=1,bbox=[10,20,30,40])";
        let original = format!("# Documento\n\n{image_reference}\n\nTexto original");
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE extractions (
                id TEXT PRIMARY KEY,
                asset_id TEXT NOT NULL UNIQUE,
                text_content TEXT NOT NULL,
                method TEXT NOT NULL,
                confidence REAL,
                created_at INTEGER NOT NULL,
                edited_by_hand_at INTEGER
             );
             CREATE TABLE llm_results (
                id TEXT PRIMARY KEY,
                target_id TEXT NOT NULL,
                target_type TEXT NOT NULL,
                job_type TEXT NOT NULL,
                result TEXT NOT NULL,
                created_at INTEGER NOT NULL
             );",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO extractions(id, asset_id, text_content, method, created_at)
             VALUES ('ext-asset-1', 'asset-1', ?1, 'ocr', 1)",
            [original],
        )
        .unwrap();
        let job = LlmJob::CorrectOcrAsset {
            asset_id: "asset-1".to_string(),
        };

        let finalized = persist_completed_job_output(&conn, &job, "# Documento\n\nTexto corregido")
            .expect("persist finalized correction");

        assert_eq!(finalized.matches(image_reference).count(), 1);
        let extraction: String = conn
            .query_row(
                "SELECT text_content FROM extractions WHERE asset_id = 'asset-1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(extraction, finalized);
        assert!(ocr_correction::can_restore_original(&conn, "asset-1").unwrap());
    }

    #[test]
    fn remote_ocr_native_pdf_asset_attaches_visual_context() {
        let app_data = tempfile::tempdir().unwrap();
        let pdf_path = app_data.path().join("document.pdf");
        std::fs::write(&pdf_path, b"%PDF-1.4\n").unwrap();
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE assets (id TEXT PRIMARY KEY, path TEXT NOT NULL, type TEXT NOT NULL);
             CREATE TABLE extractions (asset_id TEXT NOT NULL, text_content TEXT, created_at INTEGER NOT NULL);",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO assets(id, path, type) VALUES (?1, ?2, 'pdf')",
            params!["asset-1", pdf_path.to_string_lossy().as_ref()],
        )
        .unwrap();
        // The request resolves the OpenRouter route: this test assembles the
        // native-PDF visual prompt, so it stores a key instead of testing auth.
        conn.execute(
            "INSERT INTO app_settings(key, value) VALUES ('openrouter_api_key', 'sk-or-test')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO extractions(asset_id, text_content, created_at) VALUES (?1, ?2, 1)",
            params!["asset-1", "texto PDF"],
        )
        .unwrap();

        let request = prepare_remote_job_request(
            &conn,
            &LlmJob::CorrectOcrAsset {
                asset_id: "asset-1".to_string(),
            },
            262_144,
            app_data.path(),
        )
        .unwrap();

        assert!(request.visual_source_path.is_some());
        assert!(request.prompt.contains("imagen adjunta"));
        assert!(request.prompt.contains("texto PDF"));
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn persist_default_model_setting_migrations_updates_legacy_defaults_only() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .unwrap();
        crate::settings::set_setting(&conn, LOCAL_MODEL_FILENAME_KEY, "gemma-3-4b-it-Q4_K_M.gguf")
            .unwrap();
        crate::settings::set_setting(
            &conn,
            LOCAL_MODEL_SOURCE_URL_KEY,
            "https://huggingface.co/bartowski/google_gemma-3-4b-it-GGUF/resolve/main/gemma-3-4b-it-Q4_K_M.gguf?download=true",
        )
        .unwrap();

        persist_default_model_setting_migrations(&conn).unwrap();

        assert_eq!(
            crate::settings::get_setting(&conn, LOCAL_MODEL_FILENAME_KEY).as_deref(),
            Some(MODEL_FILENAME)
        );
        assert_eq!(
            crate::settings::get_setting(&conn, LOCAL_MODEL_SOURCE_URL_KEY).as_deref(),
            Some(DEFAULT_MODEL_SOURCE_URL)
        );
    }

    /// Text prepended after truncation (the project context) must fit the
    /// same budget the truncation assumed.
    #[test]
    fn reserving_room_keeps_text_plus_reserved_inside_budget() {
        let text = "palabra ".repeat(2000);
        // (2000 - 500 - 128) tokens * 3 chars.
        let budget_chars = (2000 - 500 - 128) * 3;
        let plain = truncate_text_for_context(2000, 500, &text);
        assert!(plain.chars().count() <= budget_chars);
        let reserved = truncate_reserving(2000, 500, 300, &text);
        assert!(reserved.chars().count() + 300 <= budget_chars);
        assert!(reserved.chars().count() < plain.chars().count());
        assert_eq!(truncate_reserving(2000, 500, 0, &text), plain);
    }
}
