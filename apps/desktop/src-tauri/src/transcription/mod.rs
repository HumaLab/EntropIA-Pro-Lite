mod assemblyai;
#[cfg(feature = "local-ml")]
mod audio;
pub mod commands;
mod engine;
pub mod live_dictation;
#[cfg(any(feature = "local-ml", test))]
mod live_local;
#[cfg(feature = "local-ml")]
pub(crate) mod parakeet;
pub(crate) mod versions;
use crate::nlp::{lookup_item_id_for_asset, NlpJob, NlpQueue};
#[cfg(feature = "local-ml")]
use crate::path_utils::normalize_windows_path;
#[cfg(feature = "local-ml")]
use crate::runtime::{managed_hf_cache_dir, managed_script_path, RuntimeManager};
use assemblyai::AssemblyAiClient;
use engine::TranscriptionResult;
#[cfg(feature = "local-ml")]
use engine::{WhisperConfig, WhisperEngine};
#[cfg(feature = "local-ml")]
use parakeet::{
    parakeet_installed, parakeet_model_dir, parakeet_supports_language, ParakeetConfig,
    ParakeetEngine, PARAKEET_MODEL_NAME,
};
use serde::Serialize;
use std::path::Path;
#[cfg(feature = "local-ml")]
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager};

const STT_MODE_LOCAL: &str = "local";
const STT_MODE_ASSEMBLYAI: &str = "assemblyai";
const STT_MODE_AUTO: &str = "auto";
const STT_SETTING_MODE: &str = "stt_mode";
const STT_SETTING_ASSEMBLYAI_API_KEY: &str = "assemblyai_api_key";
/// Local engine selector (Pro settings): "parakeet" (default) or "whisper".
#[cfg(feature = "local-ml")]
const STT_SETTING_LOCAL_ENGINE: &str = "stt_local_engine";
#[cfg(feature = "local-ml")]
const STT_LOCAL_ENGINE_PARAKEET: &str = "parakeet";
#[cfg(feature = "local-ml")]
const STT_LOCAL_ENGINE_WHISPER: &str = "whisper";
/// Optional local diarization toggle (FASE 2): "true" runs the Sortformer
/// pass and labels segments Hablante A/B/… (max 4, else warning).
#[cfg(feature = "local-ml")]
const STT_SETTING_LOCAL_DIARIZE: &str = "stt_local_diarize";

pub(super) struct ManagedTranscriptionResult {
    pub(super) transcription: TranscriptionResult,
    pub(super) model_name: &'static str,
    pub(super) warning: Option<String>,
}

// ── Event payloads ──────────────────────────────────────────────────────────

#[derive(Clone, Serialize)]
pub struct TranscriptionProgressPayload {
    pub asset_id: String,
    pub pct: u8,
    pub stage: String,
}

#[derive(Clone, Serialize)]
pub struct TranscriptionCompletePayload {
    pub asset_id: String,
    pub text: String,
    pub language: String,
    pub duration_ms: u64,
    pub segments_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct TranscriptionErrorPayload {
    pub asset_id: String,
    pub error: String,
}

// ── Job & Queue ─────────────────────────────────────────────────────────────

/// A single transcription work unit submitted to the background worker.
pub struct TranscriptionJob {
    pub asset_id: String,
    pub asset_path: String,
}

/// Handle for submitting jobs to the background transcription worker.
///
/// Managed as Tauri state — the `transcribe_audio` command grabs this via
/// `State<TranscriptionQueue>`.
pub struct TranscriptionQueue {
    sender: tokio::sync::mpsc::Sender<TranscriptionJob>,
}

impl TranscriptionQueue {
    /// Create a new queue and return `(TranscriptionQueue, Receiver)`.
    pub fn new() -> (Self, tokio::sync::mpsc::Receiver<TranscriptionJob>) {
        let (sender, receiver) = tokio::sync::mpsc::channel::<TranscriptionJob>(64);
        (Self { sender }, receiver)
    }

    /// Submit a job to the queue. Returns immediately.
    pub fn submit(&self, job: TranscriptionJob) -> Result<(), String> {
        self.sender
            .try_send(job)
            .map_err(|e| format!("Failed to enqueue transcription job: {e}"))
    }

    /// Spawn the background worker loop on a dedicated thread.
    ///
    /// Each transcription call spawns a Python subprocess, so no persistent
    /// WhisperContext is held. The thread just drains the queue and spawns
    /// processes sequentially.
    pub fn start_worker(
        db_path: std::path::PathBuf,
        mut receiver: tokio::sync::mpsc::Receiver<TranscriptionJob>,
        app_handle: AppHandle,
    ) {
        std::thread::Builder::new()
            .name("transcription-worker".to_string())
            .stack_size(8 * 1024 * 1024) // 8 MB — subprocess only, no heavy stack needed
            .spawn(move || {
                #[cfg(feature = "local-ml")]
                let mut engine: Option<WhisperEngine> = None;
                #[cfg(feature = "local-ml")]
                let mut init_error: Option<String> = None;

                // ── Open dedicated DB connection ────────────────────────────
                let conn = match crate::db::open::open_archive_connection(&db_path) {
                    Ok(c) => c,
                    Err(e) => {
                        crate::app_logs::error(
                            &app_handle,
                            "transcription",
                            format!("No se pudo abrir conexión DB del worker de transcripción: {e}"),
                        );
                        while let Some(job) = receiver.blocking_recv() {
                            let _ = app_handle.emit(
                                "transcription:error",
                                TranscriptionErrorPayload {
                                    asset_id: job.asset_id,
                                    error: format!("DB connection failed: {e}"),
                                },
                            );
                        }
                        return;
                    }
                };

                // ── Main work loop ──────────────────────────────────────────
                while let Some(job) = receiver.blocking_recv() {
                    let asset_id = job.asset_id.clone();
                    let stt_mode = get_stt_mode(&conn);

                    #[cfg(feature = "local-ml")]
                    if stt_mode != STT_MODE_ASSEMBLYAI && engine.is_none() && init_error.is_none() {
                        match create_whisper_engine(&app_handle, Some(&db_path)) {
                            Ok(resolved_engine) => {
                                crate::app_logs::info(
                                    &app_handle,
                                    "transcription",
                                    "Motor local de transcripción listo",
                                );
                                engine = Some(resolved_engine);
                            }
                            Err(error) => {
                                crate::app_logs::warn(
                                    &app_handle,
                                    "transcription",
                                    format!("Motor local de transcripción no disponible: {error}"),
                                );
                                init_error = Some(format!("Transcription engine initialization failed: {error}"));
                            }
                        }
                    }

                    let result = {
                        #[cfg(feature = "local-ml")]
                        {
                            match engine.as_ref() {
                                Some(_) => process_job(&conn, &job, &db_path, &app_handle),
                                None => {
                                    let has_cloud_fallback =
                                        !get_assemblyai_api_key(&conn).is_empty();

                                    if stt_mode == STT_MODE_ASSEMBLYAI
                                        || (stt_mode == STT_MODE_AUTO && has_cloud_fallback)
                                    {
                                        process_job(&conn, &job, &db_path, &app_handle)
                                    } else {
                                        Err(init_error.clone().unwrap_or_else(|| {
                                            "Transcription engine unavailable after lazy init"
                                                .to_string()
                                        }))
                                    }
                                }
                            }
                        }
                        // Lean build: no local engine ever exists, so every job
                        // routes through the cloud (AssemblyAI) fallback path.
                        #[cfg(not(feature = "local-ml"))]
                        {
                            let has_cloud_fallback = !get_assemblyai_api_key(&conn).is_empty();

                            if stt_mode == STT_MODE_ASSEMBLYAI
                                || (stt_mode == STT_MODE_AUTO && has_cloud_fallback)
                            {
                                process_job(&conn, &job, &db_path, &app_handle)
                            } else {
                                Err(
                                    "Transcripción local no disponible en esta build y AssemblyAI no está configurado. Andá a Configuración > STT para resolverlo."
                                        .to_string(),
                                )
                            }
                        }
                    };

                     match result {
                         Ok((transcription, warning)) => {
                             crate::app_logs::info(
                                 &app_handle,
                                 "transcription",
                                 format!("Transcripción completada: asset_id={asset_id}, segmentos={}", transcription.segments.len()),
                             );
                             if let Some(warning) = &warning {
                                 crate::app_logs::warn(
                                     &app_handle,
                                     "transcription",
                                     format!("Transcripción asset_id={asset_id} con aviso: {warning}"),
                                 );
                             }
                             let _ = app_handle.emit(
                                 "transcription:complete",
                                 TranscriptionCompletePayload {
                                     asset_id: asset_id.clone(),
                                     text: transcription.text.clone(),
                                     language: transcription.language.clone(),
                                     duration_ms: transcription.duration_ms,
                                     segments_count: transcription.segments.len(),
                                     warning,
                                 },
                             );
                         }
                        Err(err) => {
                            crate::app_logs::error(
                                &app_handle,
                                "transcription",
                                format!("Transcripción falló: asset_id={asset_id}, error={err}"),
                            );
                            let _ = app_handle.emit(
                                "transcription:error",
                                TranscriptionErrorPayload {
                                    asset_id,
                                    error: err,
                                },
                            );
                        }
                    }
                }
            })
            .expect("Failed to spawn transcription worker thread");
    }
}

pub(crate) fn ensure_transcription_runtime_ready(app_handle: &AppHandle) -> Result<(), String> {
    // Dev fallback is acceptable: Ok(None) means managed runtime is not healthy
    // but callers will fall back to CARGO_MANIFEST_DIR / system Python.
    #[cfg(feature = "local-ml")]
    {
        managed_runtime_root_for_transcription(app_handle).map(|_| ())
    }
    // Lean build has no local runtime — this is a no-op so the unconditional
    // command surface (transcribe_audio / transcribe_dictation) still links.
    #[cfg(not(feature = "local-ml"))]
    {
        let _ = app_handle;
        Ok(())
    }
}

#[cfg(feature = "local-ml")]
fn managed_runtime_root_for_transcription(
    app_handle: &AppHandle,
) -> Result<Option<PathBuf>, String> {
    managed_runtime_root_for_transcription_with(
        || RuntimeManager::new().ensure_ready_or_bootstrap(app_handle),
        || RuntimeManager::new().hydrated_runtime_root(app_handle),
    )
}

#[cfg(feature = "local-ml")]
fn managed_runtime_root_for_transcription_with<E, H>(
    ensure_ready_or_bootstrap: E,
    hydrated_runtime_root: H,
) -> Result<Option<PathBuf>, String>
where
    E: FnOnce() -> Result<crate::runtime::status::RuntimeStatus, String>,
    H: FnOnce() -> Result<Option<std::path::PathBuf>, String>,
{
    let status = ensure_ready_or_bootstrap()?;
    if status.state != crate::runtime::status::RuntimeState::Healthy {
        // Dev fallback: return None so callers fall back to CARGO_MANIFEST_DIR resources.
        // Honest blocking (e.g. no Python available) is handled at engine init time.
        return Ok(None);
    }

    hydrated_runtime_root()
}

#[cfg(feature = "local-ml")]
fn resolve_transcription_script_path(app_handle: &AppHandle) -> Result<PathBuf, String> {
    let runtime_root = managed_runtime_root_for_transcription(app_handle)?;
    Ok(resolve_transcription_script_path_from_roots(
        runtime_root.as_deref(),
        Path::new(env!("CARGO_MANIFEST_DIR")),
    ))
}

#[cfg(feature = "local-ml")]
fn resolve_model_cache_dir(app_handle: &AppHandle) -> Result<PathBuf, String> {
    let runtime_root = managed_runtime_root_for_transcription(app_handle)?;
    let app_data_dir = crate::path_utils::cache_dir(app_handle)
        .map_err(|e| format!("Failed to get app data dir for model cache: {e}"))?;
    let model_cache_dir =
        resolve_transcription_model_cache_dir(runtime_root.as_deref(), &app_data_dir)?;

    std::fs::create_dir_all(&model_cache_dir).map_err(|e| {
        format!(
            "Could not create model cache dir {}: {e}",
            model_cache_dir.display()
        )
    })?;

    Ok(model_cache_dir)
}

#[cfg(feature = "local-ml")]
fn resolve_transcription_script_path_from_roots(
    managed_root: Option<&Path>,
    manifest_dir: &Path,
) -> PathBuf {
    if let Some(root) = managed_root {
        let managed = managed_script_path(root, "transcribe.py");
        if managed.exists() {
            return managed;
        }
    }

    normalize_windows_path(manifest_dir.join("scripts/transcribe.py"))
}

#[cfg(feature = "local-ml")]
fn resolve_transcription_model_cache_dir(
    managed_root: Option<&Path>,
    app_data_dir: &Path,
) -> Result<PathBuf, String> {
    Ok(managed_root
        .map(managed_hf_cache_dir)
        .unwrap_or_else(|| app_data_dir.join("hf_cache")))
}

#[cfg(feature = "local-ml")]
fn create_whisper_engine(
    app_handle: &AppHandle,
    settings_db_path: Option<&Path>,
) -> Result<WhisperEngine, String> {
    let python_path = which_python(settings_db_path).ok_or_else(|| {
        "No Python interpreter with faster_whisper found. Please install Python and run: pip install faster-whisper"
            .to_string()
    })?;

    WhisperEngine::init(WhisperConfig {
        python_path,
        script_path: resolve_transcription_script_path(app_handle)?,
        model_size: "base".to_string(),
        language: "es".to_string(),
        compute_type: "int8".to_string(),
        model_dir: Some(resolve_model_cache_dir(app_handle)?),
    })
}

#[cfg(feature = "local-ml")]
pub fn transcribe_audio_file(
    app_handle: &AppHandle,
    settings_db_path: Option<&Path>,
    audio_path: &str,
) -> Result<TranscriptionResult, String> {
    let engine = create_whisper_engine(app_handle, settings_db_path)?;
    engine.transcribe(audio_path, 0)
}

/// The transcription mode this build runs. Lite has no local engine and
/// transcribes through AssemblyAI, as its OCR and LLM go remote: a stored
/// `local` or `auto` is Pro's choice in the shared archive, which Lite
/// neither follows nor rewrites.
fn get_stt_mode(conn: &rusqlite::Connection) -> String {
    if cfg!(not(feature = "local-ml")) {
        return STT_MODE_ASSEMBLYAI.to_string();
    }
    crate::settings::get_setting(conn, STT_SETTING_MODE)
        .unwrap_or_else(|| STT_MODE_LOCAL.to_string())
        .to_lowercase()
}

fn get_assemblyai_api_key(conn: &rusqlite::Connection) -> String {
    crate::settings::get_setting(conn, STT_SETTING_ASSEMBLYAI_API_KEY)
        .unwrap_or_default()
        .trim()
        .to_string()
}

pub(super) fn ensure_selected_cloud_key(conn: &rusqlite::Connection) -> Result<(), String> {
    let mode = get_stt_mode(conn);
    if mode == STT_MODE_ASSEMBLYAI && get_assemblyai_api_key(conn).is_empty() {
        return Err(
            "AssemblyAI no está configurado. Andá a Configuración > STT y cargá una API key antes de transcribir."
                .to_string(),
        );
    }

    Ok(())
}

/// Whether the selected provider needs the managed AI runtime before it can
/// start. Only faster-whisper runs on the runtime's Python; Parakeet is ONNX
/// inside the app and AssemblyAI is remote, so neither must wait for (or fail
/// on) a runtime bootstrap. `auto` is left to the provider chain: a runtime
/// error there falls back to AssemblyAI instead of failing up front.
#[cfg(feature = "local-ml")]
pub(super) fn selected_provider_needs_runtime(conn: &rusqlite::Connection) -> bool {
    get_stt_mode(conn) == STT_MODE_LOCAL && get_local_engine(conn) == STT_LOCAL_ENGINE_WHISPER
}

#[cfg(not(feature = "local-ml"))]
pub(super) fn selected_provider_needs_runtime(_conn: &rusqlite::Connection) -> bool {
    false
}

#[cfg(feature = "local-ml")]
pub fn local_transcription_available(settings_db_path: Option<&Path>) -> bool {
    // Parakeet counts only once its model is on disk (R11): it used to count
    // as available unconditionally and then download 2.5 GB inside the first
    // dictation. A missing model is reported, never covered by faster-whisper.
    if local_engine_is_parakeet(settings_db_path) {
        return settings_db_path.is_some_and(|path| parakeet_installed(&parakeet_model_dir(path)));
    }
    which_python(settings_db_path).is_some()
}

/// Resident Parakeet engine: the 2.5 GB model loads once per app session.
/// Poisoned only if a holder panicked while transcribing (fail loudly).
#[cfg(feature = "local-ml")]
static PARAKEET_ENGINE: std::sync::Mutex<Option<ParakeetEngine>> = std::sync::Mutex::new(None);

/// Selected local engine from settings; unknown values mean Parakeet (default).
#[cfg(feature = "local-ml")]
fn get_local_engine(conn: &rusqlite::Connection) -> String {
    crate::settings::get_setting(conn, STT_SETTING_LOCAL_ENGINE)
        .unwrap_or_else(|| STT_LOCAL_ENGINE_PARAKEET.to_string())
        .to_lowercase()
}

#[cfg(feature = "local-ml")]
fn local_engine_is_parakeet(settings_db_path: Option<&Path>) -> bool {
    let Some(path) = settings_db_path else {
        return true;
    };
    let Ok(conn) = crate::db::open::open_archive_connection(path) else {
        return true;
    };
    get_local_engine(&conn) != STT_LOCAL_ENGINE_WHISPER
}

/// Transcription language. Hardcoded Spanish today (as the Whisper path
/// always was); the Parakeet guard below falls back to Whisper for any
/// language outside the 25 v3 covers once a language setting exists.
#[cfg(feature = "local-ml")]
const TRANSCRIPTION_LANGUAGE: &str = "es";

#[cfg(feature = "local-ml")]
fn transcribe_with_local_provider(
    app_handle: &AppHandle,
    settings_db_path: Option<&Path>,
    conn: &rusqlite::Connection,
    audio_path: &str,
    asset_id: Option<&str>,
) -> Result<ManagedTranscriptionResult, String> {
    let progress = |pct: u8, stage: &str| {
        if let Some(asset_id) = asset_id {
            emit_progress(app_handle, asset_id, pct, stage);
        }
    };
    let mut parakeet_error = None;
    let mut speakers_requested = false;
    if get_local_engine(conn) == STT_LOCAL_ENGINE_PARAKEET
        && parakeet_supports_language(TRANSCRIPTION_LANGUAGE)
    {
        // Not downloaded is not a failure to cover with faster-whisper: the
        // fallback probes every Python on the machine (~40 s) and then hides
        // the one thing to do. Say it at once (R11); `auto` still falls back
        // to AssemblyAI on this error.
        if !settings_db_path.is_some_and(|path| parakeet_installed(&parakeet_model_dir(path))) {
            return Err(parakeet::PARAKEET_NOT_DOWNLOADED.to_string());
        }
        // A dictation (no asset) is one voice inserting text: no speaker
        // labels in it, and no 400 MB diarizer download inside the call.
        let diarize = asset_id.is_some() && get_bool_setting(conn, STT_SETTING_LOCAL_DIARIZE);
        speakers_requested = diarize;
        match transcribe_with_parakeet(settings_db_path, audio_path, diarize, &progress) {
            Ok((result, _warning))
                if TRANSCRIPTION_LANGUAGE == "es"
                    && parakeet::drifted_from_spanish(&result.text) =>
            {
                // Parakeet takes no language: on some Spanish audio it switches
                // to translating into English. Whisper is told the language.
                log::warn!(
                    target: "transcription",
                    "Parakeet drifted into English on Spanish audio, re-transcribing with faster-whisper"
                );
                return Ok(
                    match transcribe_audio_file(app_handle, settings_db_path, audio_path) {
                        Ok(whisper) => ManagedTranscriptionResult {
                            transcription: whisper,
                            model_name: "faster-whisper/base",
                            warning: Some(drift_fallback_warning(diarize)),
                        },
                        // No Whisper to fall back on: keep Parakeet's text and say why
                        // it reads partly in English.
                        Err(whisper_error) => {
                            log::warn!(
                                target: "transcription",
                                "faster-whisper fallback after English drift failed: {whisper_error}"
                            );
                            ManagedTranscriptionResult {
                                transcription: result,
                                model_name: PARAKEET_MODEL_NAME,
                                warning: Some(DRIFT_KEPT_WARNING.to_string()),
                            }
                        }
                    },
                );
            }
            Ok((result, warning)) => {
                return Ok(ManagedTranscriptionResult {
                    transcription: result,
                    model_name: PARAKEET_MODEL_NAME,
                    warning,
                });
            }
            Err(error) => {
                log::warn!(
                    target: "transcription",
                    "Parakeet failed, falling back to faster-whisper: {error}"
                );
                parakeet_error = Some(error);
            }
        }
    }
    let parakeet_failed = parakeet_error.is_some();
    let result = transcribe_audio_file(app_handle, settings_db_path, audio_path).map_err(
        // The engine the user picked speaks first: "Parakeet is not
        // downloaded" says what to do, a missing faster-whisper does not.
        |whisper_error| match parakeet_error {
            Some(parakeet_error) => {
                format!("{parakeet_error} (respaldo faster-whisper: {whisper_error})")
            }
            None => whisper_error,
        },
    )?;
    Ok(ManagedTranscriptionResult {
        transcription: result,
        model_name: "faster-whisper/base",
        warning: whisper_fallback_warning(speakers_requested, parakeet_failed),
    })
}

/// faster-whisper has no speaker labels. When it covered for a failed Parakeet
/// run that was asked to label speakers, the transcript comes back without
/// them; say so instead of leaving the user to think the labelling failed.
#[cfg(feature = "local-ml")]
fn whisper_fallback_warning(speakers_requested: bool, parakeet_failed: bool) -> Option<String> {
    (speakers_requested && parakeet_failed).then(|| {
        "Parakeet no pudo procesar este audio y se transcribió con faster-whisper, que no identifica hablantes: el texto no tiene etiquetas de hablante.".to_string()
    })
}

/// Parakeet drifted into English and faster-whisper redid the audio in Spanish.
#[cfg(feature = "local-ml")]
fn drift_fallback_warning(speakers_requested: bool) -> String {
    let base = "Parakeet empezó a traducir este audio al inglés, así que se transcribió con faster-whisper en castellano";
    if speakers_requested {
        format!("{base}, que no identifica hablantes: el texto no tiene etiquetas de hablante.")
    } else {
        format!("{base}.")
    }
}

/// Parakeet drifted into English and no faster-whisper was there to redo it.
#[cfg(feature = "local-ml")]
const DRIFT_KEPT_WARNING: &str = "Parakeet tradujo parte de este audio al inglés y no hay faster-whisper para volver a transcribirlo: revisá el texto o probá con AssemblyAI.";

#[cfg(feature = "local-ml")]
fn get_bool_setting(conn: &rusqlite::Connection, key: &str) -> bool {
    crate::settings::get_setting(conn, key)
        .map(|v| v.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Load (once) + transcribe via the resident Parakeet engine. Never
/// downloads: a missing model fails at once with [`parakeet::PARAKEET_NOT_DOWNLOADED`].
#[cfg(feature = "local-ml")]
fn transcribe_with_parakeet(
    settings_db_path: Option<&Path>,
    audio_path: &str,
    diarize: bool,
    on_progress: &dyn Fn(u8, &str),
) -> Result<(TranscriptionResult, Option<String>), String> {
    let mut guard = PARAKEET_ENGINE
        .lock()
        .map_err(|_| "Parakeet engine lock poisoned".to_string())?;
    if guard.is_none() {
        let db_path = settings_db_path
            .ok_or_else(|| "Parakeet needs the archive path to find its model".to_string())?;
        let engine = ParakeetEngine::init(
            ParakeetConfig {
                model_dir: parakeet_model_dir(db_path),
                language: TRANSCRIPTION_LANGUAGE.to_string(),
            },
            on_progress,
        )?;
        *guard = Some(engine);
    }
    guard
        .as_mut()
        .expect("Parakeet engine just initialized")
        .transcribe(audio_path, diarize, on_progress)
}

/// Every AssemblyAI request goes through here, so the consent of an imported
/// interview is checked once for all modes and fallbacks.
fn transcribe_with_assemblyai_provider(
    conn: &rusqlite::Connection,
    audio_path: &str,
    asset_id: Option<&str>,
    api_key: &str,
    enable_role_speaker_identification: bool,
    on_progress: impl FnMut(u8, &str),
) -> Result<ManagedTranscriptionResult, String> {
    if let Some(asset_id) = asset_id {
        if crate::app_package::consent::transcription_service_refused(conn, asset_id)? {
            return Err(crate::app_package::consent::TRANSCRIPTION_SERVICE_REFUSED.to_string());
        }
    }
    let client = AssemblyAiClient::new(api_key.to_string());
    let result = tauri::async_runtime::block_on(client.transcribe_file(
        Path::new(audio_path),
        asset_id,
        enable_role_speaker_identification,
        on_progress,
    ))?;

    Ok(ManagedTranscriptionResult {
        transcription: result,
        model_name: "assemblyai/universal",
        warning: None,
    })
}

pub(super) fn transcribe_with_selected_provider(
    app_handle: &AppHandle,
    settings_db_path: Option<&Path>,
    conn: &rusqlite::Connection,
    asset_id: Option<&str>,
    audio_path: &str,
) -> Result<ManagedTranscriptionResult, String> {
    let mode = get_stt_mode(conn);
    let assemblyai_api_key = get_assemblyai_api_key(conn);

    // Lean build never touches the local provider, so this param is only used
    // under local-ml. Silence the unused-variable warning when gated out.
    #[cfg(not(feature = "local-ml"))]
    let _ = settings_db_path;

    let emit_provider_progress = |pct: u8, stage: &str| {
        if let Some(asset_id) = asset_id {
            emit_progress(app_handle, asset_id, pct, stage);
        }
    };
    let enable_role_speaker_identification = asset_id.is_some();

    match mode.as_str() {
        #[cfg(feature = "local-ml")]
        STT_MODE_LOCAL => {
            transcribe_with_local_provider(app_handle, settings_db_path, conn, audio_path, asset_id)
        }
        STT_MODE_ASSEMBLYAI => {
            if assemblyai_api_key.is_empty() {
                return Err(
                    "AssemblyAI no está configurado. Andá a Configuración > STT y cargá una API key antes de transcribir."
                        .to_string(),
                );
            }

            transcribe_with_assemblyai_provider(
                conn,
                audio_path,
                asset_id,
                &assemblyai_api_key,
                enable_role_speaker_identification,
                emit_provider_progress,
            )
        }
        STT_MODE_AUTO => {
            #[cfg(feature = "local-ml")]
            {
                let local_available = local_transcription_available(settings_db_path);

                if local_available {
                    match transcribe_with_local_provider(
                        app_handle,
                        settings_db_path,
                        conn,
                        audio_path,
                        asset_id,
                    ) {
                        Ok(result) => return Ok(result),
                        Err(local_error) => {
                            log::warn!(
                                target: "transcription",
                                "Local STT failed in auto mode, trying AssemblyAI fallback: {local_error}"
                            );

                            if assemblyai_api_key.is_empty() {
                                return Err(format!(
                                    "La transcripción local falló y no hay fallback cloud configurado. Error local: {local_error}"
                                ));
                            }

                            return transcribe_with_assemblyai_provider(
                                conn,
                                audio_path,
                                asset_id,
                                &assemblyai_api_key,
                                enable_role_speaker_identification,
                                emit_provider_progress,
                            )
                                .map_err(|cloud_error| {
                                    format!(
                                        "La transcripción local falló y el fallback con AssemblyAI también falló. Error local: {local_error}\nError AssemblyAI: {cloud_error}"
                                    )
                                });
                        }
                    }
                }
            }

            if assemblyai_api_key.is_empty() {
                return Err(
                    "No hay motor local disponible y AssemblyAI no está configurado. Andá a Configuración > STT para resolverlo."
                        .to_string(),
                );
            }

            log::warn!(
                target: "transcription",
                "Local STT unavailable in auto mode, using AssemblyAI fallback"
            );
            transcribe_with_assemblyai_provider(
                conn,
                audio_path,
                asset_id,
                &assemblyai_api_key,
                enable_role_speaker_identification,
                emit_provider_progress,
            )
        }
        #[cfg(feature = "local-ml")]
        _ => {
            transcribe_with_local_provider(app_handle, settings_db_path, conn, audio_path, asset_id)
        }
        // Lean build: LOCAL + unknown modes have no local engine, so route to
        // AssemblyAI (mirrors Lite's AssemblyAI-only shape).
        #[cfg(not(feature = "local-ml"))]
        _ => {
            if assemblyai_api_key.is_empty() {
                return Err(
                    "AssemblyAI no está configurado. Andá a Configuración > STT y cargá una API key antes de transcribir."
                        .to_string(),
                );
            }

            transcribe_with_assemblyai_provider(
                conn,
                audio_path,
                asset_id,
                &assemblyai_api_key,
                enable_role_speaker_identification,
                emit_provider_progress,
            )
        }
    }
}

pub fn cleanup_temp_audio_file(audio_path: &str) -> Result<(), String> {
    match std::fs::remove_file(audio_path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "Failed to remove temporary audio file {audio_path}: {error}"
        )),
    }
}

/// Find the Python interpreter on the system that has `faster_whisper` available.
///
/// Uses the shared Python candidate cache to avoid redundant filesystem scans
/// and log noise. Probes each candidate for the `faster_whisper` module.
#[cfg(feature = "local-ml")]
fn which_python(settings_db_path: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
    crate::python_discovery::which_python_for_module(
        "transcription",
        "faster_whisper",
        "faster_whisper",
        "import faster_whisper; print('ok')",
        settings_db_path,
    )
}

#[cfg(all(test, not(feature = "local-ml")))]
mod lite_tests {
    use super::*;

    fn settings_conn(pairs: &[(&str, &str)]) -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().expect("in-memory db");
        conn.execute_batch("CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .expect("settings table");
        for (key, value) in pairs {
            conn.execute(
                "INSERT INTO app_settings(key, value) VALUES (?1, ?2)",
                rusqlite::params![key, value],
            )
            .expect("insert setting");
        }
        conn
    }

    #[test]
    fn lite_transcribes_with_assemblyai_whatever_mode_pro_saved() {
        for stored in ["local", "auto", "assemblyai"] {
            let conn = settings_conn(&[("stt_mode", stored)]);
            assert_eq!(get_stt_mode(&conn), STT_MODE_ASSEMBLYAI, "stored {stored}");
        }
        assert_eq!(get_stt_mode(&settings_conn(&[])), STT_MODE_ASSEMBLYAI);
    }

    #[test]
    fn lite_asks_for_the_assemblyai_key_even_when_pro_saved_local() {
        let conn = settings_conn(&[("stt_mode", "local")]);
        let error = ensure_selected_cloud_key(&conn).expect_err("no key");
        assert!(error.contains("AssemblyAI"), "{error}");

        let ready = settings_conn(&[("stt_mode", "local"), ("assemblyai_api_key", "aai-key")]);
        assert!(ensure_selected_cloud_key(&ready).is_ok());
    }
}

#[cfg(all(test, feature = "local-ml"))]
mod tests {
    use super::*;
    use crate::runtime::status::{RuntimeCapability, RuntimeState, RuntimeStatus};
    use std::cell::RefCell;
    use tempfile::tempdir;

    fn settings_conn(pairs: &[(&str, &str)]) -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().expect("in-memory db");
        conn.execute_batch("CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .expect("settings table");
        for (key, value) in pairs {
            conn.execute(
                "INSERT INTO app_settings(key, value) VALUES (?1, ?2)",
                rusqlite::params![key, value],
            )
            .expect("insert setting");
        }
        conn
    }

    #[test]
    fn pro_reads_the_saved_transcription_mode() {
        for stored in ["local", "auto", "assemblyai"] {
            let conn = settings_conn(&[("stt_mode", stored)]);
            assert_eq!(get_stt_mode(&conn), stored);
        }
        assert_eq!(get_stt_mode(&settings_conn(&[])), STT_MODE_LOCAL);
    }

    #[test]
    #[cfg(feature = "local-ml")]
    fn drift_fallback_warning_mentions_lost_speakers_only_when_requested() {
        assert!(drift_fallback_warning(true).contains("no identifica hablantes"));
        assert!(!drift_fallback_warning(false).contains("hablantes"));
        assert!(drift_fallback_warning(false).contains("faster-whisper en castellano"));
    }

    #[test]
    #[cfg(feature = "local-ml")]
    fn whisper_fallback_warns_only_when_requested_speakers_are_lost() {
        let warning = whisper_fallback_warning(true, true).expect("speakers lost");
        assert!(warning.contains("no identifica hablantes"), "{warning}");
        assert_eq!(whisper_fallback_warning(false, true), None);
        assert_eq!(whisper_fallback_warning(true, false), None);
        assert_eq!(whisper_fallback_warning(false, false), None);
    }

    #[test]
    fn only_local_whisper_needs_the_managed_runtime() {
        let cases: &[(&[(&str, &str)], bool)] = &[
            (&[], false),
            (
                &[("stt_mode", "local"), ("stt_local_engine", "parakeet")],
                false,
            ),
            (
                &[("stt_mode", "local"), ("stt_local_engine", "whisper")],
                true,
            ),
            (
                &[("stt_mode", "auto"), ("stt_local_engine", "whisper")],
                false,
            ),
            (
                &[("stt_mode", "assemblyai"), ("stt_local_engine", "whisper")],
                false,
            ),
        ];
        for (settings, expected) in cases {
            let conn = settings_conn(settings);
            assert_eq!(
                selected_provider_needs_runtime(&conn),
                *expected,
                "settings {settings:?}"
            );
        }
    }

    #[test]
    fn resolve_transcription_script_prefers_managed_runtime_copy() {
        let runtime_dir = tempdir().expect("runtime dir");
        let manifest_dir = tempdir().expect("manifest dir");
        let managed_script = runtime_dir.path().join("scripts").join("transcribe.py");
        std::fs::create_dir_all(managed_script.parent().expect("script parent"))
            .expect("create script dir");
        std::fs::write(&managed_script, "print('ok')").expect("write script");

        let resolved = resolve_transcription_script_path_from_roots(
            Some(runtime_dir.path()),
            manifest_dir.path(),
        );

        assert_eq!(resolved, managed_script);
    }

    #[test]
    fn resolve_transcription_cache_prefers_managed_hf_cache() {
        let runtime_dir = tempdir().expect("runtime dir");
        let app_data_dir = tempdir().expect("app data dir");
        let managed_cache = runtime_dir.path().join("caches").join("hf");

        let resolved =
            resolve_transcription_model_cache_dir(Some(runtime_dir.path()), app_data_dir.path())
                .expect("cache dir should resolve");

        assert_eq!(resolved, managed_cache);
    }

    #[test]
    fn transcription_runtime_resolution_bootstraps_before_using_managed_assets() {
        let calls = RefCell::new(Vec::new());
        let expected = PathBuf::from("/tmp/runtime-ready");

        let resolved = managed_runtime_root_for_transcription_with(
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
    fn transcription_runtime_resolution_returns_none_when_not_healthy_allowing_dev_fallback() {
        let calls = RefCell::new(Vec::new());

        let resolved = managed_runtime_root_for_transcription_with(
            || {
                calls.borrow_mut().push("ensure_ready");
                Ok(RuntimeStatus {
                    state: RuntimeState::BlockedSourceUnavailable,
                    pack_version: Some("2026.05.0".to_string()),
                    repair_needed: false,
                    repair_available: false,
                    summary: "No hay una fuente confiable disponible para bootstrap".to_string(),
                    blocked_capabilities: vec![RuntimeCapability::Transcription],
                    details: vec!["manifest remoto no publicado".to_string()],
                    guidance: vec!["Reintentá cuando exista una fuente firmada".to_string()],
                    bootstrap_eligible: false,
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
    fn transcription_path_resolution_falls_back_to_dev_when_runtime_root_is_none() {
        let manifest_dir = tempdir().expect("manifest dir");
        let legacy_script = manifest_dir.path().join("resources/scripts/transcribe.py");
        let canonical_script = manifest_dir.path().join("scripts/transcribe.py");
        std::fs::create_dir_all(legacy_script.parent().unwrap()).unwrap();
        std::fs::create_dir_all(canonical_script.parent().unwrap()).unwrap();
        std::fs::write(&legacy_script, "print('legacy')").unwrap();
        std::fs::write(&canonical_script, "print('canonical')").unwrap();

        // Development must use the repository source, never an obsolete resource copy.
        let resolved = resolve_transcription_script_path_from_roots(None, manifest_dir.path());
        assert_eq!(resolved, canonical_script);
    }

    #[test]
    fn ensure_transcription_runtime_ready_accepts_dev_fallback() {
        // ensure_transcription_runtime_ready should return Ok(()) even when managed runtime is not healthy,
        // because callers fall back to dev paths / system Python.
        let result = managed_runtime_root_for_transcription_with(
            || {
                Ok(RuntimeStatus {
                    state: RuntimeState::BlockedSourceUnavailable,
                    pack_version: Some("2026.05.0".to_string()),
                    repair_needed: false,
                    repair_available: false,
                    summary: "No hay una fuente confiable disponible para bootstrap".to_string(),
                    blocked_capabilities: vec![RuntimeCapability::Transcription],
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
            "ensure_transcription_runtime_ready should accept dev fallback"
        );
        assert_eq!(result.unwrap(), None);
    }

    #[test]
    fn re_transcribing_keeps_the_replaced_transcript_as_a_version() {
        // Finding 14: a transcript with AssemblyAI roles was replaced for good.
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(include_str!("../../tests/fixtures/schema_full.sql"))
            .unwrap();
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             INSERT INTO collections (id, name, created_at, updated_at) VALUES ('c1', 'C', 0, 0);
             INSERT INTO items (id, title, collection_id, created_at, updated_at) VALUES ('i1', 'I', 'c1', 0, 0);
             INSERT INTO assets (id, item_id, path, type, created_at) VALUES ('a1', 'i1', 'assets/a.mp3', 'audio', 0);",
        )
        .unwrap();
        let result = |text: &str| TranscriptionResult {
            text: text.to_string(),
            language: "es".to_string(),
            segments: Vec::new(),
            duration_ms: 1000,
        };
        save_transcription(
            &conn,
            "a1",
            &result("Entrevistador: hola"),
            "assemblyai/best",
        )
        .unwrap();
        save_transcription(&conn, "a1", &result("hello there"), "parakeet/tdt").unwrap();

        let current: String = conn
            .query_row(
                "SELECT text_content FROM transcriptions WHERE asset_id = 'a1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(current, "hello there");
        let versions = versions::list(&conn, "a1").unwrap();
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].text_content, "Entrevistador: hola");
        assert_eq!(versions[0].model.as_deref(), Some("assemblyai/best"));
    }
}

// ── Persistence ─────────────────────────────────────────────────────────────

/// Save a transcription result to the database.
fn save_transcription(
    conn: &rusqlite::Connection,
    asset_id: &str,
    result: &TranscriptionResult,
    model_name: &str,
) -> Result<Option<String>, String> {
    // Serialize segments as JSON (using the same Segment struct)
    let segments_json = serde_json::to_string(&result.segments)
        .map_err(|e| format!("Failed to serialize segments: {e}"))?;

    // Deterministic id: one transcription per asset (UNIQUE index on
    // transcriptions.asset_id), so derive the id from asset_id to converge
    // duplicates across devices. The UPSERT re-asserts `id = excluded.id` and
    // fires only an UPDATE (no DELETE+INSERT tombstone in sync_oplog).
    let id = format!("trx-{asset_id}");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    // The replaced transcript moves to the versions in the same savepoint:
    // a replacement never loses it (finding 14).
    versions::in_savepoint(conn, || {
        versions::archive_current(conn, asset_id, now)?;
        conn.execute(
        "INSERT INTO transcriptions(id, asset_id, text_content, language, duration_ms, model, segments, confidence, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(asset_id) DO UPDATE SET
           id = excluded.id,
           text_content = excluded.text_content,
           language = excluded.language,
           duration_ms = excluded.duration_ms,
           model = excluded.model,
           segments = excluded.segments,
           confidence = excluded.confidence,
           created_at = excluded.created_at",
        rusqlite::params![
            id,
            asset_id,
            result.text,
            result.language,
            result.duration_ms as i64,
            model_name,
            segments_json,
            None::<f64>, // confidence — not provided by faster-whisper directly
            now,
        ],
    )
    .map_err(|e| format!("Failed to upsert transcription: {e}"))
    })?;

    let (tool, model) = model_name.split_once('/').unwrap_or((model_name, ""));
    crate::asset_history::record_best_effort(
        conn,
        &crate::asset_history::ProcessEvent::new(
            asset_id,
            crate::asset_history::PROCESS_TRANSCRIPTION,
            match tool {
                "assemblyai" => "AssemblyAI API",
                "faster-whisper" => "faster-whisper (local)",
                "parakeet" => "Parakeet (local)",
                other => other,
            },
        )
        .model(model)
        .params(serde_json::json!({
            "language": result.language,
            "durationMs": result.duration_ms,
            "segments": result.segments.len(),
        }))
        .output_text(&result.text),
    );

    lookup_item_id_for_asset(conn, asset_id)
}

/// Admits one embedding repair unit for a freshly transcribed asset. Shared
/// durable path with the OCR follow-up and the repair sweep: one live unit
/// per operation+asset, crash-safe by construction.
fn admit_repair_embedding(conn: &rusqlite::Connection, asset_id: &str) -> Result<(), String> {
    use crate::processing::repository;
    if !repository::is_schema_ready(conn)? {
        return Ok(());
    }
    let batch = repository::ensure_system_batch(conn, "repair")?;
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
    let fingerprint = crate::processing::eligibility::embedding_input_fingerprint(conn, asset_id)
        .unwrap_or_default();
    let _ = repository::admit_repair_or_attach(
        conn,
        &batch,
        asset_id,
        revision,
        &fingerprint,
        &crate::processing::eligibility::current_embedding_contract_hash(),
    )?;
    Ok(())
}

// ── Job Processing ──────────────────────────────────────────────────────────

/// Process a single transcription job.
fn process_job(
    conn: &rusqlite::Connection,
    job: &TranscriptionJob,
    settings_db_path: &Path,
    app_handle: &AppHandle,
) -> Result<(TranscriptionResult, Option<String>), String> {
    emit_progress(app_handle, &job.asset_id, 10, "reading");

    log::info!(target: "transcription", "Transcribing: {}", job.asset_path);
    emit_progress(app_handle, &job.asset_id, 30, "transcribing");

    let ManagedTranscriptionResult {
        transcription: result,
        model_name,
        warning,
    } = transcribe_with_selected_provider(
        app_handle,
        Some(settings_db_path),
        conn,
        Some(&job.asset_id),
        &job.asset_path,
    )?;

    emit_progress(app_handle, &job.asset_id, 80, "saving");

    // Stage 2 — persist to SQLite
    if let Some(item_id) = save_transcription(conn, &job.asset_id, &result, model_name)? {
        let nlp_queue = app_handle.state::<NlpQueue>();
        // FTS indexing: ensures the new transcript is searchable immediately.
        if let Err(e) = nlp_queue.submit(NlpJob::IndexFts {
            item_id: item_id.clone(),
        }) {
            log::warn!(
                target: "nlp",
                "Failed to auto-enqueue IndexFts after transcription save: {e}"
            );
        } else {
            log::info!(
                target: "nlp",
                "Auto-enqueued IndexFts after transcription save: item_id={item_id}"
            );
        }
        // Asset-level embedding keeps similarity in sync for the specific
        // transcribed asset. Admitted durably into the repair batch (never a
        // transient channel submit): the supervisor owns the only engine and
        // a restart loses nothing.
        if let Err(e) = admit_repair_embedding(conn, &job.asset_id) {
            log::warn!(
                target: "nlp",
                "Failed to admit repair embedding after transcription save: {e}"
            );
        } else {
            log::info!(
                target: "nlp",
                "Admitted repair embedding after transcription save: asset_id={}, item_id={}",
                job.asset_id, item_id
            );
        }
    }

    emit_progress(app_handle, &job.asset_id, 100, "done");

    Ok((result, warning))
}

/// Emit a `transcription:progress` event to the frontend.
fn emit_progress(app_handle: &AppHandle, asset_id: &str, pct: u8, stage: &str) {
    if pct == 0 || pct == 10 || pct == 100 {
        crate::app_logs::info(
            app_handle,
            "transcription",
            format!("Transcripción asset_id={asset_id} etapa={stage} progreso={pct}%"),
        );
    }
    let _ = app_handle.emit(
        "transcription:progress",
        TranscriptionProgressPayload {
            asset_id: asset_id.to_string(),
            pct,
            stage: stage.to_string(),
        },
    );
}

/// Built in Lite and Pro: AssemblyAI is Lite's only transcription engine.
#[cfg(test)]
mod consent_guard_tests {
    use super::*;

    /// An imported interview whose consent refuses transcription services is
    /// never sent to AssemblyAI, whatever mode reached the provider.
    #[test]
    fn assemblyai_refuses_an_audio_whose_consent_says_no() {
        let conn = rusqlite::Connection::open_in_memory().expect("in-memory db");
        conn.execute_batch(
            r#"CREATE TABLE items(id TEXT PRIMARY KEY, metadata TEXT);
               CREATE TABLE assets(id TEXT PRIMARY KEY, item_id TEXT);
               INSERT INTO items VALUES ('i1', '{"__entropia_app_package":{"consent":{"allow_transcription_service":false}}}');
               INSERT INTO assets VALUES ('a1', 'i1');"#,
        )
        .expect("seed");
        let error = transcribe_with_assemblyai_provider(
            &conn,
            "missing-audio.aac",
            Some("a1"),
            "unused-key",
            false,
            |_, _| {},
        )
        .err()
        .expect("refused");
        assert_eq!(
            error,
            crate::app_package::consent::TRANSCRIPTION_SERVICE_REFUSED
        );
    }
}
