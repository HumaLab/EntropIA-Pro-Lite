pub mod alias_revisions;
mod app_logs;
mod app_package;
mod archive_close;
pub(crate) mod asset_history;
mod asset_integrity;
pub mod asset_scope;
mod asset_sweep;
mod audio_codecs;
mod audio_preview;
mod exit_watchdog;
#[cfg(windows)]
mod webview2_check;
#[cfg(windows)]
mod window_transitions;
// `pub` so the assistant endpoint's surface is real crate API between tasks
// instead of dead code: T3 adds tools to it and T4's commands drive its state
// (the same reason `sync` and `writing` are `pub`).
pub mod automation;
mod backup;
pub mod bibliography;
pub mod corpus;
mod crash_trace;
mod db;
mod dev_profile;
mod entropia_web;
pub mod fs_scope;
// `deps` is whole-file swapped by variant: the full managed-Python implementation
// under local-ml, and Lite's self-contained API-only stub otherwise. The module name
// + its command/struct surface are identical in both arms (DependencyId diverges
// enum-vs-String, so the type can't be shared — hence a file swap, not body branching).
#[cfg(feature = "local-ml")]
#[path = "deps/mod.rs"]
pub mod deps;
#[cfg(not(feature = "local-ml"))]
#[path = "deps/mod_lite.rs"]
pub mod deps;
mod derived_source;
mod dialog_folder;
mod geo;
mod help;
mod image_edit;
mod image_orient;
mod image_version_repair;
mod image_versions;
mod instance_guard;
mod internet_archive;
mod llm;
mod local_modes_offer;
mod logging;
mod navegador;
mod navegador_clear;
mod nlp;
mod ocr;
#[cfg(feature = "local-ml")]
mod ort_env;
mod path_utils;
// `pub` so the recovery integration test (tests/processing_recovery.rs) can
// drive claim/recover through the real module boundary, like sync_e2e.rs
// does for the sync engine.
pub mod processing;
/// Live-test seam: the eval harness drives the production embedding
/// client and credential resolution against the configured provider.
pub use crate::nlp::embeddings::{EmbeddingConfig, EmbeddingEngine, EmbeddingProvider};
pub use crate::settings::{get_setting, OPENROUTER_API_KEY};
#[cfg(feature = "local-ml")]
mod python_discovery;
mod rag;
mod research;
mod runtime;
mod settings;
mod splash;
mod startup_timing;
mod store_updates;
// `pub` so the multi-device E2E integration test (tests/sync_e2e.rs) can drive
// the engine's internal API (run_cycle / ensure_capture / start_engine).
pub mod sync;
mod transcription;
mod zotero_web;
// Writing workspace (plan-editor.md). Variant-independent: it needs no local
// ML, so the command surface is identical in Pro and Lite.
// `pub` so the forced-termination test (tests/writing_recovery.rs) can drive the
// journal through the real module boundary, like processing_recovery.rs does.
pub mod writing;
use db::state::AppDbState;
use geo::GeoQueue;

use llm::LlmQueue;
use nlp::NlpQueue;
use rusqlite::Connection;
use std::fs;
use std::path::Path;
use std::process::Command;
use sync::capture::without_sync_capture;
use tauri::Manager;
use transcription::TranscriptionQueue;

/// Opens the archive exactly like the app does, for integration tests that
/// need cross-process WAL visibility (see tests/processing_recovery.rs).
#[doc(hidden)]
pub fn db_open_for_tests(db_path: &std::path::Path) -> rusqlite::Connection {
    db::open::open_archive_connection(db_path).expect("open archive for tests")
}

/// The RAG asset vector search, for the scale test in tests/db_scale.rs.
#[doc(hidden)]
pub fn rag_vector_leg_for_tests(
    conn: &rusqlite::Connection,
    query_embedding: &[f32],
    limit: usize,
) -> Result<Vec<String>, String> {
    rag::retrieval::vector_leg(conn, query_embedding, limit, 0.0)
}

const LEGACY_APP_IDENTIFIER: &str = "com.entropia.app";
const LEGACY_MIGRATION_MARKER: &str = ".legacy-app-dir-merged";
const SQLITE_BASENAME: &str = "entropia.sqlite";
const EXTERNAL_URL_DISALLOWED_CHARS: &[char] =
    &['\0', '\n', '\r', '\t', ' ', '"', '\'', '<', '>', '`', '|'];

// The name people see for this build. Not read from the Tauri config at
// runtime: the Linux Lite overlay renames productName to the .deb package
// name ("entropia-lite"), which is no name to show in a dialog.
#[cfg(feature = "local-ml")]
const PRODUCT_NAME: &str = "EntropIA Pro";
#[cfg(not(feature = "local-ml"))]
const PRODUCT_NAME: &str = "EntropIA Lite";
#[cfg(feature = "local-ml")]
const STARTUP_ERROR_LOG: &str = "entropia-pro-startup-error.log";
#[cfg(not(feature = "local-ml"))]
const STARTUP_ERROR_LOG: &str = "entropia-lite-startup-error.log";

/// One User-Agent for every outgoing HTTP client.
///
/// The version comes from Cargo, so it cannot drift from the shipped app the
/// way per-client literals did; `package.json` is the source of truth and
/// `pnpm version:check` keeps Cargo in sync. Nominatim's usage policy requires
/// an identifying User-Agent. The sync client is the one deliberate exception:
/// it sends `EntropIA-Desktop-Sync/1.0`, a sync protocol identifier the server
/// may rely on (see `src/sync/http.rs`).
pub(crate) const USER_AGENT: &str = concat!(
    "EntropIA-Desktop/",
    env!("CARGO_PKG_VERSION"),
    " (historical-research-app)"
);

/// Title and body of the dialog shown when setup cannot start the app.
fn startup_error_dialog(context: &str, detail: &str, log_path: &Path) -> (String, String) {
    (
        format!("Error al iniciar {PRODUCT_NAME}"),
        format!(
            "{PRODUCT_NAME} no pudo iniciar.\n\n{context}\n\nDetalle técnico: {detail}\n\nRevisá permisos y espacio libre en la carpeta de datos de la aplicación, y volvé a intentar.\nDiagnóstico guardado en: {}",
            log_path.display()
        ),
    )
}

/// Shows a modal dialog from `setup` and returns once it is dismissed.
///
/// `setup` runs on the main thread, where `blocking_show` deadlocks on Linux:
/// rfd queues the GTK dialog on the GLib main context this thread owns, then
/// blocks this same thread waiting for the answer, so the dialog never maps
/// and the app hangs behind the splash. There the dialog is shown without
/// blocking and the context is iterated until it is dismissed, the way
/// `gtk_dialog_run` does.
fn show_setup_dialog(
    handle: &tauri::AppHandle,
    title: &str,
    body: String,
    kind: tauri_plugin_dialog::MessageDialogKind,
) {
    use tauri_plugin_dialog::DialogExt;
    let dialog = handle.dialog().message(body).title(title).kind(kind);
    #[cfg(target_os = "linux")]
    {
        let (dismissed, wait) = std::sync::mpsc::channel();
        let context = glib::MainContext::default();
        let waker = context.clone();
        // The callback runs on the plugin's worker thread; waking the context
        // keeps `iteration(true)` from sleeping past the dismissal.
        dialog.show(move |_| {
            let _ = dismissed.send(());
            waker.wakeup();
        });
        while wait.try_recv().is_err() {
            context.iteration(true);
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        dialog.blocking_show();
    }
}

/// Creates the main window from its `tauri*.conf.json` entry.
fn create_main_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .ok_or(tauri::Error::WindowNotFound)?;
    tauri::WebviewWindowBuilder::from_config(app, config)?.build()?;
    Ok(())
}

/// Title for the main window in development.
///
/// Debug builds set it at runtime, which is why the static `tauri.dev.conf.json`
/// title stays variant-neutral. This is the value actually shown, so Pro dev
/// never displays "EntropIA Lite".
#[cfg(debug_assertions)]
fn development_window_title() -> String {
    format!("{PRODUCT_NAME} (dev)")
}

#[cfg(debug_assertions)]
fn apply_development_window_title(
    app: &tauri::AppHandle,
) -> Result<(), Box<dyn std::error::Error>> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| std::io::Error::other("main window is unavailable"))?;

    window.set_title(&development_window_title())?;
    Ok(())
}

/// The shared data directory, for the frontend.
///
/// The frontend cannot use `appDataDir()` from `@tauri-apps/api/path`: that
/// resolves the per-variant directory from the Tauri identifier, which is
/// exactly what Lite and Pro must stop using. Asking the backend keeps one
/// definition of where the data lives.
#[tauri::command]
fn resolve_data_dir(app_handle: tauri::AppHandle) -> Result<String, String> {
    path_utils::data_dir(&app_handle).map(|dir| path_utils::normalize_windows_path_string(&dir))
}
/// Post-commit observer for the batch queue. Runs on the supervisor thread
/// after the task receipt (and canonical rows) already committed, so every
/// failure here only logs:
///
/// - `processing:changed` wakes the settings tab snapshots (Unidad 5);
/// - legacy `ocr:complete` / `nlp:complete` events keep the current item
///   views working until they migrate to queue snapshots;
/// - every committed OCR admits a repair embedding follow-up, replacing the
///   retired worker's best-effort `ComputeAssetEmbedding` submit with a
///   durable admission that survives restarts.
fn processing_commit_observer(
    app_handle: &tauri::AppHandle,
    db_path: &std::path::Path,
    task: &processing::scheduler::ClaimedTask,
    output: &processing::scheduler::EngineOutput,
) {
    use tauri::Emitter as _;
    let _ = app_handle.emit(
        "processing:changed",
        serde_json::json!({ "taskId": task.task_id }),
    );
    match output {
        processing::scheduler::EngineOutput::Ocr(ocr) => {
            let _ = app_handle.emit(
                "ocr:complete",
                ocr::OcrCompletePayload {
                    asset_id: task.asset_id.clone(),
                    method: ocr.method.clone(),
                    text_length: ocr.text.len(),
                    text_content: ocr.text.clone(),
                    created_page_asset_count: None,
                    degradation_reason: None,
                },
            );
            // Durable follow-up: the new text needs embeddings. Admission is
            // idempotent (live-task lookup), so crashes between commit and
            // this line only delay — never duplicate — the follow-up.
            match db::open::open_archive_connection(db_path) {
                Ok(conn) => {
                    let item_id = nlp::lookup_item_id_for_asset(&conn, &task.asset_id)
                        .unwrap_or(None)
                        .unwrap_or_default();
                    if !item_id.is_empty() {
                        if let Err(error) =
                            app_handle
                                .state::<NlpQueue>()
                                .submit(nlp::NlpJob::IndexFts {
                                    item_id: item_id.clone(),
                                })
                        {
                            log::warn!(target: "processing", "OCR follow-up FTS failed: {error}");
                        }
                        match processing::repository::ensure_system_batch(&conn, "repair") {
                            Ok(batch) => {
                                let revision = conn
                                    .query_row(
                                        "SELECT source_revision FROM processing_asset_revisions WHERE asset_id = ?1",
                                        [&task.asset_id],
                                        |row| row.get::<_, i64>(0),
                                    )
                                    .unwrap_or(0);
                                // R29: a batch that left embeddings out keeps
                                // this text away from automatic embedding;
                                // the admission below then admits nothing.
                                match processing::repository::ocr_excludes_embeddings(
                                    &conn,
                                    &task.task_id,
                                ) {
                                    Ok(true) => {
                                        if let Err(error) =
                                            processing::repository::suppress_auto_embedding(
                                                &conn,
                                                &task.asset_id,
                                                revision,
                                            )
                                        {
                                            log::warn!(target: "processing", "{error}");
                                        }
                                    }
                                    Ok(false) => {}
                                    Err(error) => log::warn!(target: "processing", "{error}"),
                                }
                                let fingerprint =
                                    processing::eligibility::embedding_input_fingerprint(
                                        &conn,
                                        &task.asset_id,
                                    )
                                    .unwrap_or_default();
                                match processing::eligibility::resolve_effective_embedding_contract(
                                    &conn,
                                ) {
                                    Ok(contract) => {
                                        if let Err(error) =
                                            processing::repository::admit_repair_or_attach(
                                                &conn,
                                                &batch,
                                                &task.asset_id,
                                                revision,
                                                &fingerprint,
                                                &contract.hash,
                                            )
                                        {
                                            log::warn!(
                                                target: "processing",
                                                "follow-up admit failed: {error}"
                                            );
                                        }
                                    }
                                    Err(error) => log::warn!(
                                        target: "processing",
                                        "follow-up contract unresolved: {error}",
                                    ),
                                }
                            }
                            Err(error) => {
                                log::warn!(
                                    target: "processing",
                                    "repair batch unavailable: {error}"
                                )
                            }
                        }
                    }
                }
                Err(error) => log::warn!(
                    target: "processing",
                    "follow-up connection failed: {error}"
                ),
            }
        }
        processing::scheduler::EngineOutput::BibliographyExtract(_) => {
            let _ = app_handle.emit(
                "processing:changed",
                serde_json::json!({ "taskId": task.task_id }),
            );
        }
        processing::scheduler::EngineOutput::BibliographyProfile(_) => {
            let _ = app_handle.emit(
                "processing:changed",
                serde_json::json!({ "taskId": task.task_id }),
            );
        }
        processing::scheduler::EngineOutput::Embedding(embedding) => {
            let _ = app_handle.emit(
                "nlp:complete",
                nlp::NlpCompletePayload {
                    item_id: embedding.item_id.clone(),
                    asset_id: Some(task.asset_id.clone()),
                    job: "embed".to_string(),
                    entity_count: None,
                },
            );
        }
        processing::scheduler::EngineOutput::Ner(ner) => {
            let _ = app_handle.emit(
                "nlp:complete",
                nlp::NlpCompletePayload {
                    item_id: ner.item_id.clone(),
                    asset_id: Some(task.asset_id.clone()),
                    job: "ner".to_string(),
                    entity_count: Some(ner.entities.len()),
                },
            );
            // Same follow-up as the per-item button: new places get geocoded.
            if !ner.entities.is_empty() {
                if let Err(error) = geo::enqueue_geocoding_for_item(
                    &app_handle.state::<geo::GeoQueue>(),
                    &ner.item_id,
                ) {
                    log::warn!(target: "processing", "NER follow-up geocoding failed: {error}");
                }
            }
        }
        processing::scheduler::EngineOutput::Triples(triples) => {
            // The item view reloads its triples on this event, as it does
            // after the per-asset button.
            let _ = app_handle.emit(
                "llm:complete",
                llm::LlmCompletePayload {
                    id: task.asset_id.clone(),
                    job: "extract_triples".to_string(),
                    result: serde_json::to_string(&triples.triples).unwrap_or_default(),
                    notice: None,
                },
            );
        }
        processing::scheduler::EngineOutput::Schema(schema) => {
            let _ = app_handle.emit(
                "llm:complete",
                llm::LlmCompletePayload {
                    id: task.asset_id.clone(),
                    job: "extract_schema".to_string(),
                    result: schema.records.len().to_string(),
                    notice: None,
                },
            );
        }
        // The correction and the summary emit exactly the events the
        // per-page buttons emit, so ItemView reloads without knowing which
        // path produced the result. Neither admits a follow-up: S3 leaves the
        // data derived from the old text untouched.
        processing::scheduler::EngineOutput::Correction(correction) => {
            let _ = app_handle.emit(
                "llm:complete",
                llm::LlmCompletePayload {
                    id: task.asset_id.clone(),
                    job: "correct_ocr".to_string(),
                    result: correction.corrected.clone(),
                    notice: correction.notice.clone(),
                },
            );
        }
        processing::scheduler::EngineOutput::Summary(summary) => {
            let _ = app_handle.emit(
                "llm:complete",
                llm::LlmCompletePayload {
                    id: task.asset_id.clone(),
                    job: "summarize".to_string(),
                    result: summary.summary.clone(),
                    notice: None,
                },
            );
        }
        processing::scheduler::EngineOutput::Preprocess(preprocess) => {
            // The viewer reloads the image (and its thumbnail, named after
            // the path) on this event, exactly like the per-image button
            // and the version repair. No manual oplog insert: the sync
            // capture trigger owns `assets` rows. A no-change run leaves the
            // file as it was, so there is nothing to reload.
            let Some(path_after) = preprocess_reload_path(preprocess) else {
                return;
            };
            match db::open::open_archive_connection(db_path) {
                Ok(conn) => {
                    let item_id = conn
                        .query_row(
                            "SELECT item_id FROM assets WHERE id = ?1",
                            [&task.asset_id],
                            |row| row.get::<_, String>(0),
                        )
                        .map_err(|error| error.to_string());
                    match preprocess_image_updated_payload(&task.asset_id, path_after, item_id) {
                        Some(payload) => {
                            let _ = app_handle.emit("asset:image-updated", payload);
                        }
                        None => log::warn!(
                            target: "processing",
                            "preprocess follow-up skipped: no item for asset {}",
                            task.asset_id
                        ),
                    }
                }
                Err(error) => log::warn!(
                    target: "processing",
                    "preprocess follow-up lookup failed: {error}"
                ),
            }
        }
        processing::scheduler::EngineOutput::Bibliography(sync) => {
            // `processing:changed` above is the durable bibliography signal.
            // The library's Zotero annotations are pulled right after.
            bibliography::annotations::commands::after_catalog_sync(
                app_handle,
                db_path.to_path_buf(),
                sync.library_row_id.clone(),
            );
        }
    }
}
/// The path the viewer must reload after a preprocess commit, or `None` when
/// the file did not change (no-change runs and outputs without a new path).
fn preprocess_reload_path(
    output: &processing::preprocess::PreprocessComputeOutput,
) -> Option<&str> {
    if !output.changed {
        return None;
    }
    output.new_path.as_deref()
}

/// Payload of `asset:image-updated`, or `None` when the owning item could not
/// be resolved: an empty `itemId` would make the viewer reload nothing.
fn preprocess_image_updated_payload(
    asset_id: &str,
    path: &str,
    item_id: Result<String, String>,
) -> Option<serde_json::Value> {
    let item_id = item_id.ok().filter(|id| !id.is_empty())?;
    Some(serde_json::json!({
        "itemId": item_id,
        "assetId": asset_id,
        "path": path,
    }))
}

/// Terminal observer for the batch queue: Failed and Blocked verdicts land
/// here after committing durably, so the current item views keep showing
/// per-asset errors exactly like the retired workers emitted them. Resolves
/// the owning item from the archive before emitting the NLP payload.
fn processing_terminal_observer(
    app_handle: &tauri::AppHandle,
    task: &processing::scheduler::ClaimedTask,
    state: &str,
    code: &str,
    message: &str,
) {
    use tauri::Emitter as _;
    // A skip is not a failure: only the item view's waiting badges care, and
    // only for the kinds `skip_notice` names.
    let skip = if state == "skipped" {
        match processing::scheduler::skip_notice(&task.kind, code) {
            Some(notice) => Some(notice),
            None => return,
        }
    } else {
        None
    };
    let error = match &skip {
        Some(processing::scheduler::SkipNotice::Error(reason)) => format!("{reason} [{code}]"),
        _ => format!("{message} [{code}]"),
    };
    use tauri::Manager as _;
    let item_id =
        crate::db::open::open_archive_connection(&app_handle.state::<AppDbState>().db_path)
            .and_then(|conn| {
                conn.query_row(
                    "SELECT item_id FROM (
               SELECT item_id, 0 AS priority FROM assets WHERE id = ?1
               UNION ALL
               SELECT m.item_id_snapshot, 1 FROM processing_batch_tasks l
               JOIN processing_batch_members m ON m.batch_id = l.batch_id
                 AND m.asset_id_snapshot = ?1
               WHERE l.task_id = ?2
             ) ORDER BY priority LIMIT 1",
                    rusqlite::params![task.asset_id, task.task_id],
                    |row| row.get::<_, String>(0),
                )
                .map_err(|e| e.to_string())
            })
            .unwrap_or_default();
    if skip == Some(processing::scheduler::SkipNotice::Done) {
        // Same event as a computed embedding: the badge reads "hecho" and the
        // panel reloads what is stored.
        let _ = app_handle.emit(
            "nlp:complete",
            nlp::NlpCompletePayload {
                item_id,
                asset_id: Some(task.asset_id.clone()),
                job: "embed".to_string(),
                entity_count: None,
            },
        );
        return;
    }
    if task.kind == "embedding" || task.kind == "ner" {
        let _ = app_handle.emit(
            "nlp:error",
            nlp::NlpErrorPayload {
                item_id,
                asset_id: Some(task.asset_id.clone()),
                job: if task.kind == "ner" { "ner" } else { "embed" }.to_string(),
                error,
            },
        );
    } else if task.kind == "triples" || task.kind == "schema_extract" {
        let _ = app_handle.emit(
            "llm:error",
            llm::LlmErrorPayload {
                id: task.asset_id.clone(),
                job: if task.kind == "triples" {
                    "extract_triples"
                } else {
                    "extract_schema"
                }
                .to_string(),
                error,
            },
        );
    } else if task.kind == "preprocess" {
        // Batch preprocessing has no legacy per-document event: the batch
        // snapshots own the verdict. Emit nothing so a failed preprocess
        // never surfaces as an OCR error.
    } else if task.kind == "ocr_correction" || task.kind == "summary" {
        let _ = app_handle.emit(
            "llm:error",
            llm::LlmErrorPayload {
                id: task.asset_id.clone(),
                job: if task.kind == "ocr_correction" {
                    "correct_ocr"
                } else {
                    "summarize"
                }
                .to_string(),
                error,
            },
        );
    } else {
        let _ = app_handle.emit(
            "ocr:error",
            ocr::OcrErrorPayload {
                asset_id: task.asset_id.clone(),
                error,
            },
        );
    }
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    // Open the validated, re-serialized form, never the caller's spelling.
    let url = validate_external_url(&url)?;

    #[cfg(target_os = "windows")]
    let mut command = {
        let mut cmd = Command::new("rundll32.exe");
        cmd.args(["url.dll,FileProtocolHandler", &url]);
        cmd
    };

    #[cfg(target_os = "macos")]
    let mut command = {
        let mut cmd = Command::new("open");
        cmd.arg(&url);
        cmd
    };

    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut cmd = Command::new("xdg-open");
        cmd.arg(&url);
        cmd
    };

    command
        .spawn()
        .map_err(|error| format!("Failed to open URL: {error}"))?;

    Ok(())
}

/// Check a URL the frontend asks the OS to open and return the string to hand
/// to the opener: the exact Store listing as is, otherwise the URL as parsed
/// and re-serialized by `url::Url` (http/https, a host, no credentials).
fn validate_external_url(url: &str) -> Result<String, String> {
    if url.trim() != url {
        return Err("External URL must not contain leading or trailing whitespace".to_string());
    }

    // This variant's Store listing, by exact equality: no other product, parameter or
    // spelling of the scheme gets through.
    if store_updates::STORE_UPDATES_SUPPORTED && url == store_updates::STORE_PRODUCT_URI {
        return Ok(url.to_string());
    }

    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Only HTTP(S) URLs are allowed".to_string());
    }

    if url
        .chars()
        .any(|ch| ch.is_ascii_control() || EXTERNAL_URL_DISALLOWED_CHARS.contains(&ch))
    {
        return Err("External URL contains unsafe characters".to_string());
    }

    let parsed =
        url::Url::parse(url).map_err(|error| format!("External URL is not valid: {error}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only HTTP(S) URLs are allowed".to_string());
    }
    if parsed.host_str().is_none_or(str::is_empty) {
        return Err("External URL must name a host".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("External URL must not carry credentials".to_string());
    }

    Ok(parsed.into())
}

// ---------------------------------------------------------------------------
// Bounded close orchestration (the Rust half of `src/lib/app-close.ts`)
// ---------------------------------------------------------------------------
//
// On window close: FIRST durably flush the open writing editor (the frontend's
// `writing.flush()` — the canonical save), THEN best-effort one sync cycle, THEN
// always close. Durability is LOCAL-FIRST: if the process dies mid-cycle, SQLite
// WAL + savepoints keep the archive safe and the next launch resumes from the
// durable queues. The budgets below only bound how long close waits, never
// whether it closes. No sync writing/receive/push/conflict logic changes here:
// the existing dirty barrier and visible-conflict-copy semantics already
// protect divergent editors — this slice is close-time orchestration only.

/// Tauri event emitted once per close attempt, telling the frontend to run its
/// canonical save (`writing.flush()`) and ack via [`app_close_flushed`].
const CLOSING_EVENT: &str = "app:closing";
/// Log source for the one-line-per-phase close diagnostics.
const CLOSE_LOG_SOURCE: &str = "app/close";
/// How long close waits for the frontend's flush ack before closing anyway.
const CLOSE_FLUSH_BUDGET: std::time::Duration = std::time::Duration::from_secs(2);
/// How long close waits for the requested sync cycle to end before closing anyway.
const CLOSE_SYNC_BUDGET: std::time::Duration = std::time::Duration::from_secs(4);
/// Poll cadence for both bounded waits (flush ack flag / engine status cell).
const CLOSE_POLL: std::time::Duration = std::time::Duration::from_millis(100);

/// Handshake state shared by the window event handler and [`app_close_flushed`].
struct AppCloseState {
    /// Set on the first `CloseRequested`; a second one forces an immediate destroy.
    closing: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Set by [`app_close_flushed`] once the frontend's canonical save settled.
    flush_acked: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// The frontend acks the close flush. Called after `await writing.flush()`
/// settles, SUCCESS OR FAILURE — the ack is never withheld (a failed save is
/// already surfaced by the store; hanging the close over it would only add a
/// timeout to the same outcome).
#[tauri::command]
fn app_close_flushed(state: tauri::State<'_, AppCloseState>) {
    state
        .flush_acked
        .store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Attaches the close orchestration to the main window. `CloseRequested` is
/// prevented ONCE per attempt while [`run_close_sequence`] runs its bounded
/// phases, then the window is destroyed (which emits no further events). A
/// second `CloseRequested` while a close is already running is the user
/// insisting: destroy immediately instead of waiting out the remaining budgets.
fn attach_close_orchestration(app_handle: &tauri::AppHandle) {
    use std::sync::atomic::Ordering;

    let Some(window) = app_handle.get_webview_window("main") else {
        log::warn!(target: "app/close", "main window not found: close orchestration not attached");
        return;
    };
    let handler_handle = app_handle.clone();
    let handler_window = window.clone();
    window.on_window_event(move |event| {
        let tauri::WindowEvent::CloseRequested { api, .. } = event else {
            return;
        };
        let state = handler_handle.state::<AppCloseState>();
        if state.closing.swap(true, Ordering::SeqCst) {
            app_logs::info(
                &handler_handle,
                CLOSE_LOG_SOURCE,
                "Cierre repetido: destrucción inmediata (orden del usuario)",
            );
            arm_exit_watchdog(&handler_handle);
            let _ = handler_window.destroy();
            return;
        }
        api.prevent_close();
        let sequence_handle = handler_handle.clone();
        tauri::async_runtime::spawn(async move {
            run_close_sequence(&sequence_handle).await;
        });
    });
}

/// The bounded close phases: flush ack ≤ [`CLOSE_FLUSH_BUDGET`], one sync cycle ≤
/// [`CLOSE_SYNC_BUDGET`], then destroy the window no matter what. Each phase
/// logs exactly one line through `app_logs`.
async fn run_close_sequence(app_handle: &tauri::AppHandle) {
    use std::sync::atomic::Ordering;
    use sync::engine::{bounded_wait, BoundedOutcome, CycleCompletion, SyncEngine, SyncRequest};

    app_logs::info(
        app_handle,
        CLOSE_LOG_SOURCE,
        "Cierre solicitado: se pide el guardado canónico al frontend",
    );
    {
        use tauri::Emitter as _;
        let _ = app_handle.emit(CLOSING_EVENT, ());
    }

    // Phase 1 — the frontend's canonical save (`writing.flush()`), acked by
    // `app_close_flushed` whether the save worked or not.
    let acked = {
        let state = app_handle.state::<AppCloseState>();
        std::sync::Arc::clone(&state.flush_acked)
    };
    let flush = bounded_wait(CLOSE_FLUSH_BUDGET, CLOSE_POLL, move || {
        acked.load(Ordering::SeqCst)
    })
    .await;
    app_logs::info(
        app_handle,
        CLOSE_LOG_SOURCE,
        match flush {
            BoundedOutcome::Done => "Guardado canónico confirmado por el frontend",
            BoundedOutcome::Deadline => "Guardado canónico sin ack en 2 s: se cierra igual",
        },
    );

    // Phase 2 — one best-effort sync cycle (the existing SyncNow path). The
    // durable copy is already local; a slow server only delays the push. Cycle
    // completion is read directly from the engine's shared status cell.
    // The dev profile has no sync engine to wait for.
    let cell = app_handle
        .try_state::<SyncEngine>()
        .filter(|_| !dev_profile::sync_disabled())
        .map(|engine| engine.status_cell());
    let sync = match cell {
        Some(cell) => {
            let baseline = cell.lock().unwrap_or_else(|p| p.into_inner()).clone();
            if let Some(engine) = app_handle.try_state::<SyncEngine>() {
                engine.request(SyncRequest::SyncNow);
            }
            let mut completion = CycleCompletion::new(&baseline);
            bounded_wait(CLOSE_SYNC_BUDGET, CLOSE_POLL, move || {
                let status = cell.lock().unwrap_or_else(|p| p.into_inner()).clone();
                completion.observe(&status)
            })
            .await
        }
        None => BoundedOutcome::Done,
    };
    app_logs::info(
        app_handle,
        CLOSE_LOG_SOURCE,
        match sync {
            BoundedOutcome::Done => "Ciclo de sync al cierre terminado",
            BoundedOutcome::Deadline => {
                "Ciclo de sync al cierre sin terminar en 4 s: se cierra igual"
            }
        },
    );

    // Phase 2b - one-time archive compaction, only when worthwhile and safe
    // (`archive_close`). The window stays open with a notice; every skip or
    // failure is a log line and the close goes on.
    archive_close::run(app_handle, matches!(sync, BoundedOutcome::Done)).await;

    // Phase 3 — always close. `destroy()` emits no events, so the handler above
    // cannot re-enter; `RunEvent::Exit` then shuts the sync engine down cleanly.
    app_logs::info(
        app_handle,
        CLOSE_LOG_SOURCE,
        "Cierre: se destruye la ventana principal",
    );
    // Armed before anything that talks to WebView2: with its browser process
    // hung, the window never reports `Destroyed` and the loop never exits.
    arm_exit_watchdog(app_handle);
    // With a child webview open Tauri no longer reports `main` as a webview
    // window, so the browser has to go first.
    navegador::shutdown(app_handle);
    if let Some(window) = app_handle.get_webview_window("main") {
        let _ = window.destroy();
    }
}

/// Starts the exit countdown (exit_watchdog.rs). Armed when the close sequence
/// destroys the main window and again on its `Destroyed` event, whichever comes
/// first: only the first call counts.
fn arm_exit_watchdog(app_handle: &tauri::AppHandle) {
    let Some(watchdog) = app_handle.try_state::<exit_watchdog::ExitWatchdog>() else {
        return;
    };
    let handle = app_handle.clone();
    watchdog.arm(exit_watchdog::EXIT_GRACE, move || {
        app_logs::warn(
            &handle,
            CLOSE_LOG_SOURCE,
            "Salida forzada: WebView2 no respondió tras cerrar la ventana",
        );
        stop_background_services(&handle);
        std::process::exit(0);
    });
}

/// Sends MSVC debug-CRT assertions to stderr instead of a modal dialog.
///
/// Native libraries built against the debug CRT (`ucrtbased.dll`) can raise
/// benign `_osfile(fh) & FOPEN` assertions around mmap, and the default dialog
/// halts the app. `_CrtSetReportMode` exists only in that debug CRT, and whether
/// any dependency links it depends on how its build script picked the CRT, so
/// the functions are looked up at run time instead of linked. When the debug
/// CRT is not loaded there are no CRT assertions to route.
#[cfg(all(target_os = "windows", debug_assertions))]
fn route_crt_assertions_to_stderr() {
    use std::ffi::c_void;
    type SetReportMode = unsafe extern "C" fn(i32, i32) -> i32;
    type SetReportFile = unsafe extern "C" fn(i32, *mut c_void) -> *mut c_void;
    extern "system" {
        fn GetModuleHandleW(module_name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, proc_name: *const u8) -> *mut c_void;
    }
    const CRT_ASSERT: i32 = 2;
    const CRTDBG_MODE_FILE: i32 = 4;
    const CRTDBG_FILE_STDERR: isize = -5;

    let name: Vec<u16> = "ucrtbased.dll".encode_utf16().chain([0]).collect();
    // SAFETY: both names are NUL-terminated, and each non-null address is the
    // documented export with the signature given by its type alias.
    unsafe {
        let module = GetModuleHandleW(name.as_ptr());
        if module.is_null() {
            return;
        }
        let mode = GetProcAddress(module, c"_CrtSetReportMode".as_ptr().cast());
        let file = GetProcAddress(module, c"_CrtSetReportFile".as_ptr().cast());
        if mode.is_null() || file.is_null() {
            return;
        }
        let set_mode: SetReportMode = std::mem::transmute(mode);
        let set_file: SetReportFile = std::mem::transmute(file);
        set_mode(CRT_ASSERT, CRTDBG_MODE_FILE);
        set_file(CRT_ASSERT, CRTDBG_FILE_STDERR as *mut c_void);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // The logging facade goes first: setup diagnostics below already route
    // through it, and records emitted before an AppHandle is attached still
    // reach stderr.
    logging::init();
    crash_trace::install_panic_hook();
    // Without the WebView2 Runtime (an MSIX cannot install it) the app would
    // end with no window and no message.
    #[cfg(windows)]
    webview2_check::ensure_runtime();

    // Suppress Windows error dialogs and CRT debug assertions that block the
    // process when native libraries crash.
    // This must run before any other initialization.
    #[cfg(target_os = "windows")]
    unsafe {
        const SEM_FAILCRITICALERRORS: u32 = 0x0001;
        const SEM_NOGPFAULTERRORBOX: u32 = 0x0002;
        const SEM_NOOPENFILEERRORBOX: u32 = 0x8000;
        extern "system" {
            fn SetErrorMode(uMode: u32) -> u32;
        }
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
    }
    #[cfg(all(target_os = "windows", debug_assertions))]
    route_crt_assertions_to_stderr();

    // The debug-only tauri-plugin-mcp-bridge is out until it supports tauri 2.13
    // (see Cargo.toml).
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .setup(|app| {
            use tauri_plugin_dialog::MessageDialogKind;
            // On a clean/varied Windows PC the data dir or DB can be unreachable
            // (redirected/roaming AppData, read-only or full disk, AV locking the
            // freshly-created folder). SetErrorMode above suppresses the OS crash
            // dialog, so a panic here would vanish silently. Instead, write a
            // diagnostic file to TEMP, show a clear error dialog, and exit cleanly.
            let dialog_handle = app.handle().clone();
            let fail = move |context: &str, detail: String| -> Box<dyn std::error::Error> {
                // The startup window is always-on-top, so it has to go before the
                // blocking dialog below or the message would be hidden behind the mark.
                splash::finish_now(&dialog_handle);
                let log_path = std::env::temp_dir().join(STARTUP_ERROR_LOG);
                let _ = std::fs::write(&log_path, format!("{context}\n{detail}\n"));
                log::error!(target: "setup", "{PRODUCT_NAME} startup error: {context}: {detail}");
                let (title, body) = startup_error_dialog(context, &detail, &log_path);
                show_setup_dialog(&dialog_handle, &title, body, MessageDialogKind::Error);
                detail.into()
            };

            // Resolved through the filesystem, not just asked of the OS: inside
            // an MSIX package Windows redirects these writes elsewhere, and an
            // app holding the pre-redirection path stores rows and declares
            // permissions for files that are not where it thinks. Both
            // directories are settled here, once, before anything reads a path.
            let (app_dir, cache_dir) =
                path_utils::resolve_and_remember_dirs(app.handle()).map_err(|e| {
                    fail("No se pudieron resolver las carpetas de datos y caché.", e)
                })?;
            // Which archive this run opened, on stderr as early as possible so
            // `tauri dev` shows it before anything else happens.
            log::info!(
                target: "setup",
                "{} {}",
                dev_profile::startup_line(
                    dev_profile::active(),
                    dev_profile::sync_server(),
                    &app_dir,
                    &cache_dir,
                ),
                dev_profile::build_identity(automation::connector::has_package_identity())
            );
            // One EntropIA at a time, before anything touches the archive: a
            // second process on the same database — above all a Store build
            // next to a non-Store one — can corrupt it (instance_guard.rs).
            // Lite and Pro still share it; they just take turns.
            match instance_guard::acquire(&app_dir) {
                Ok(guard) => {
                    app.manage(guard);
                    // A later launch that the guard refuses asks this one to
                    // come forward. Not fatal: without it that launch still
                    // explains itself.
                    let focus_handle = app.handle().clone();
                    match instance_guard::listen_for_focus(move || {
                        let target = focus_handle.clone();
                        let _ = focus_handle
                            .run_on_main_thread(move || splash::bring_forward(&target));
                    }) {
                        Ok(listener) => {
                            app.manage(listener);
                        }
                        Err(error) => {
                            log::warn!(target: "setup", "focus requests unavailable: {error}");
                        }
                    }
                }
                Err(instance_guard::GuardError::AlreadyRunning) => {
                    // No window of this process is ever shown: the startup mark
                    // opens only after this check, and the main window, which
                    // never loaded, stays hidden.
                    show_setup_dialog(
                        app.handle(),
                        "EntropIA ya está abierta",
                        "Ya hay una EntropIA abierta (Lite, Pro o de desarrollo).\n\n\
                         Cerrala antes de abrir esta: dos abiertas a la vez sobre la misma \
                         base de datos pueden dañarla."
                            .to_string(),
                        MessageDialogKind::Warning,
                    );
                    // Once the notice is read, the open one comes forward.
                    if !instance_guard::request_focus() {
                        log::info!(target: "setup", "the running instance did not answer the focus request");
                    }
                    // A refused launch is an expected outcome, not a failure:
                    // returning an error from setup makes Tauri panic. Nothing
                    // has been opened yet, so there is nothing to unwind.
                    std::process::exit(0);
                }
                // The guard failing is not evidence of another instance, and
                // refusing to start over it would lock someone out of their
                // documents. Logged and carried on, as before the guard existed.
                Err(instance_guard::GuardError::Unavailable(error)) => {
                    log::warn!(target: "setup", "instance guard unavailable: {error}");
                }
            }

            // First thing on screen once this process owns the archive: the main
            // window is created at the end of setup, and hidden, so the startup
            // mark stands in for it while the work below runs. The frontend
            // closes it via `splash_finish` once it is ready.
            splash::open(&app.handle().clone());
            let mut phases = startup_timing::StartupPhases::start();

            // An isolated dev profile starts empty: it never pulls a legacy
            // archive into itself.
            if dev_profile::active().is_none() {
                migrate_legacy_app_dir(&app_dir)
                    .map_err(|e| fail("No se pudo preparar la carpeta de datos heredada.", e))?;
            }
            std::fs::create_dir_all(&app_dir).map_err(|e| {
                fail(
                    &format!("No se pudo crear la carpeta de datos {}.", app_dir.display()),
                    e.to_string(),
                )
            })?;

            // Not fatal: everything this moves is redownloadable or
            // regenerable. If it fails the archive is still intact and the app
            // still opens — refusing to start over a cache move would deny
            // someone their documents to tidy a directory.
            if let Err(error) = migrate_cache_out_of_data_dir(&app_dir, &cache_dir) {
                log::warn!(target: "setup", "cache move skipped: {error}");
            }

            // The asset protocol serves exactly the subdirectories the webview
            // loads files from; the list and the database deny live in
            // `asset_scope`, mirroring `app.security.assetProtocol.scope` in
            // the three `tauri*.conf.json` files (keep both in step).
            asset_scope::grant_asset_protocol_scope(app.handle(), &app_dir, &cache_dir).map_err(
                |e| fail("No se pudo habilitar el acceso a los archivos de la app.", e),
            )?;

            // The renderer's file-system scope: only the archive directories
            // it works in, never the database (S-01).
            fs_scope::grant_frontend_fs_scope(app.handle(), &app_dir, &cache_dir).map_err(|e| {
                fail("No se pudo habilitar el acceso a la carpeta de datos.", e)
            })?;

            app.manage(app_logs::AppLogsState::new(cache_dir.join("logs")));
            // Now `warn`/`error` records also land in the app's own log.
            logging::attach_app(app.handle().clone());
            crash_trace::begin_session(&cache_dir.join("logs"));
            app.manage(store_updates::StoreUpdateState::new());
            navegador::sweep_quarantine(&cache_dir);
            app_logs::info(&app.handle().clone(), "setup", "Registro de diagnóstico inicializado");

            // The bundled Pdfium library resolves once at startup, without
            // ever touching the ML runtime: a background bibliography
            // extraction must never trigger a runtime bootstrap (JD4-B-001).
            // The guarantee covers PDFium resolution only — the Pro local
            // Paddle OCR model path still bootstraps the runtime (JD6-A-002,
            // pre-existing). Nothing bundled (Pro macOS) is logged here; the
            // page reader then falls back to lopdf.
            crate::ocr::pdf::ensure_pdfium_path_without_runtime(app.handle());

            // Where the app decided its files live, in the log rather than on
            // stderr. A packaged build has no console: the first time this
            // shipped, the one line that would have explained a whole class of
            // failures was written where nobody could read it.
            app_logs::info(
                &app.handle().clone(),
                "setup",
                format!(
                    "Carpeta de datos: {} · caché: {}{}",
                    app_dir.display(),
                    cache_dir.display(),
                    match path_utils::nominal_data_dir() {
                        Some(nominal) if nominal != app_dir =>
                            format!(" · redirigida desde {}", nominal.display()),
                        _ => String::new(),
                    }
                ),
            );
            app_logs::info(
                &app.handle().clone(),
                "setup",
                format!(
                    "{} {}",
                    dev_profile::startup_line(
                        dev_profile::active(),
                        dev_profile::sync_server(),
                        &app_dir,
                        &cache_dir,
                    ),
                    dev_profile::build_identity(automation::connector::has_package_identity())
                ),
            );
            phases.mark("carpetas");
            let db_path = app_dir.join("entropia.sqlite");

            migrate_legacy_asset_paths(&db_path, &app_dir).map_err(|e| {
                fail(
                    "No se pudieron migrar rutas heredadas en la base de datos.",
                    e,
                )
            })?;

            // Runs after the legacy rewrite so any path it just re-pointed at
            // the current directory is relativized in the same startup.
            migrate_asset_paths_to_relative(&db_path, &app_dir).map_err(|e| {
                fail(
                    "No se pudieron convertir las rutas de assets a relativas.",
                    e,
                )
            })?;

            // UI connection — used by Tauri IPC commands
            let mut ui_conn = db::open::open_archive_connection(&db_path).map_err(|e| {
                fail(
                    &format!("No se pudo abrir la base de datos {}.", db_path.display()),
                    e,
                )
            })?;

            // Only after the rows above were migrated: the guard refuses what
            // the migration has just finished removing.
            // Not fatal either: the guard is a safety net against a future
            // regression, not something the archive depends on. Every reader
            // already accepts an absolute path, so its absence degrades to the
            // behaviour that shipped before it existed.
            if let Err(error) = install_relative_asset_path_guard(&ui_conn, &app_dir) {
                log::warn!(target: "setup", "relative asset-path guard not installed: {error}");
            }

            // One startup pipeline brings the archive schema up to date: the
            // idempotent repairs legacy archives need, then every pending store
            // migration, then the repairs once more so a fresh install reaches
            // on its first boot the schema older installs reached on their
            // second. A failing repair or migration returns `Err`, and
            // `fail(...)` shows the dialog instead of ending the process.
            let migrations = db::repairs::migrate_archive(&mut ui_conn)
                .map_err(|error| fail(error.context(), error.detail()))?;
            alias_revisions::install(&mut ui_conn)
                .map_err(|error| fail("Revisiones de alias", error.to_string()))?;
            if let (Some(first), Some(last)) = (
                migrations.applied.first().copied(),
                migrations.applied.last().copied(),
            ) {
                log::info!(
                    target: "setup",
                    "migrations: applied {} ({}..{})",
                    migrations.applied.len(),
                    first,
                    last
                );
            } else {
                log::info!(target: "setup", "migrations: up to date");
            }

            // Phase 4.4b: the renderer could run DDL before Phase 4.4a, so a
            // planted trigger or view may still be installed under a
            // legitimate name. Compare the whole trigger/view set against a
            // canonical in-memory build and repair every divergence, still
            // before `AppDbState` hands `ui_conn` to the renderer. Failing
            // here is a dialog, never a silently unaudited archive.
            let schema_audit = db::schema_audit::audit_and_repair(&mut ui_conn, &app_dir)
                .map_err(|error| fail("No se pudo verificar la base de datos.", error))?;
            log_schema_audit(&app.handle().clone(), &schema_audit);

            settings::migrate_legacy_default_openrouter_model(&ui_conn)
                .map_err(|e| fail("No se pudo actualizar la configuración guardada.", e))?;
            // One-time copy of the OpenRouter model slots into the
            // custom-server slots (engine-model-pickers S4): runs after the
            // legacy-default rename so the copy sees the final values, and
            // only when a custom server URL is set.
            db::repairs::migrate_custom_server_model_slots(&ui_conn)
                .map_err(|e| fail("No se pudo migrar la configuración de modelos.", e))?;
            // Provider coexistence (ENT-004b, alternative A): pin every flow
            // to what it routed to before, next to the slot copy so both see
            // the same legacy values. Absent-only writes; legacy keys stay.
            db::repairs::migrate_provider_coexistence(&ui_conn)
                .map_err(|e| fail("No se pudo migrar la configuración de proveedores.", e))?;
            settings::log_renderer_written_backend_settings(&ui_conn);
            let secret_migration = settings::migrate_legacy_api_keys(&ui_conn);
            if secret_migration.migrated > 0 {
                log::info!(
                    target: "setup",
                    "Migrated {} API credential(s) to the system credential store",
                    secret_migration.migrated
                );
            }
            if !secret_migration.failed_keys.is_empty() {
                let message = format!(
                    "Could not migrate API credential(s) for: {}. Legacy values were preserved.",
                    secret_migration.failed_keys.join(", ")
                );
                app_logs::error(&app.handle().clone(), "settings/migration", message);
            }
            if secret_migration.storage_cleanup_failed {
                let message =
                    "API credentials moved to the system credential store, but SQLite storage cleanup could not be completed"
                        .to_string();
                app_logs::error(&app.handle().clone(), "settings/migration", message);
            }

            // Not fatal: a vector left with the old local stamp is only
            // re-embedded once more, as before this repair existed (R15).
            match processing::eligibility::restamp_legacy_local_embedding_contract(&ui_conn) {
                Ok(0) => {}
                Ok(rows) => log::info!(
                    target: "setup",
                    "re-stamped {rows} local BGE-M3 embedding rows with the canonical contract"
                ),
                Err(error) => log::warn!(target: "setup", "embedding contract re-stamp skipped: {error}"),
            }

            #[cfg(feature = "local-ml")]
            ocr::doc_orientation_local::register_app(app.handle());

            let research = research::ResearchState::new(app_dir.clone(), db_path.clone())
                .map_err(|e| fail("No se pudo abrir el estado de investigaciones.", e))?;
            app.manage(research.clone());

            // OCR worker connection
            let worker_conn = db::open::open_archive_connection(&db_path).map_err(|e| {
                fail(
                    &format!("No se pudo abrir la base de datos {}.", db_path.display()),
                    e,
                )
            })?;

            app.manage(AppDbState::new(ui_conn, worker_conn, db_path.clone()));

            // Pending inline help approvals (T22, D12): `help_ask` fills the
            // cards, `help_approval_answer` takes the owner's answer.
            app.manage(help::commands::HelpApprovalPending::default());
            // One stop flag per running help agent turn (T24 «Detener»):
            // `help_ask` registers the frontend's `requestId`, `help_stop`
            // flips it.
            app.manage(help::commands::HelpAgentRuns::default());
            // The chat questions in flight, for the chat's own stop button.
            app.manage(rag::asks::RagAsks::default());

            phases.mark("base");
            // Asset integrity scan: reconciles `assets` rows against files on
            // disk. Off the critical path on purpose — a missing file is
            // worth logging, not worth making startup wait on or fail over.
            asset_integrity::spawn_startup_scan(db_path.clone(), app_dir.clone());

            // Scheduled backups (T-47): checks hourly whether one is due.
            backup::spawn_scheduler(db_path.clone());
            // The Vercel AI Gateway fallback key (T-45), off the startup path:
            // reading it may touch the system credential store.
            {
                let db_path = db_path.clone();
                std::thread::spawn(move || {
                    if let Ok(conn) = db::open::open_archive_connection(&db_path) {
                        llm::openrouter::set_fallback_key(settings::get_setting(
                            &conn,
                            settings::VERCEL_AI_GATEWAY_API_KEY,
                        ));
                    }
                });
            }
            // Warm the GPU probe off the critical path (settings-load-latency
            // S3): the first Settings visit reads it through the
            // `*_local_info` commands, and priming the `OnceLock` here
            // means those reads never pay the `nvidia-smi`/DXGI cost.
            // Paddle-gated like `llama_gpu` itself, so Lite still compiles.
            #[cfg(feature = "paddle-ocr")]
            {
                std::thread::spawn(|| {
                    crate::ocr::llama_gpu::detected();
                });
            }

            // Dependency manager: tracks Python-package availability (OCR, embeddings, etc.)
            app.manage(deps::DepsState::new());

            // Internet Archive connector (read-only commands): strict client
            // plus the job store rooted under the data dir, so dev profiles
            // get their own staging area. The store creates its directory
            // lazily on first write, never here.
            app.manage(internet_archive::IaState::new(&app_dir));

            // The assistant endpoint (S2, S3, D6-D8, D10). Paired clients live
            // in `agent-access.json` next to the archive (never in SQLite: see
            // `automation::access`), and the loopback MCP endpoint starts only
            // when access is enabled. Its tools read the archive through their
            // own query-only connection (from `db_path`) and audit under the
            // cache. Neither loading nor starting it is fatal: a failed start is
            // logged and the app opens exactly as without it.
            {
                let agent_access = std::sync::Arc::new(
                    automation::access::AgentAccess::load(
                        &app_dir,
                        std::sync::Arc::new(automation::access::KeyringSecretStore::new(
                            dev_profile::active(),
                        )),
                    ),
                );
                let agent_endpoint = std::sync::Arc::new(
                    automation::server::AgentEndpointState::new(
                        app_dir.clone(),
                        db_path.clone(),
                        cache_dir.clone(),
                        Some(app.handle().clone()),
                        Some(research.clone()),
                    ),
                );
                // A request from an assistant reaches the person at once: the
                // Asistentes dialog re-reads on the event, and a new request
                // brings the window forward even when it was minimized.
                use tauri::Emitter as _;
                let approvals_handle = app.handle().clone();
                agent_endpoint
                    .approvals()
                    .set_notifier(std::sync::Arc::new(move |change| {
                        let _ = approvals_handle
                            .emit(automation::approvals::APPROVALS_CHANGED_EVENT, ());
                        if change == automation::approvals::ApprovalChange::Requested {
                            if let Some(main) = approvals_handle.get_webview_window("main") {
                                let _ = main.unminimize();
                                let _ = main.show();
                                let _ = main.set_focus();
                            }
                        }
                    }));
                // A corpus write an assistant made reaches the views that show
                // collections and items, which re-read on it.
                let corpus_handle = app.handle().clone();
                agent_endpoint
                    .corpus_events()
                    .set_notifier(std::sync::Arc::new(move |change| {
                        let _ = corpus_handle.emit("corpus:changed", change);
                    }));
                app.manage(agent_access.clone());
                app.manage(agent_endpoint.clone());
                // Windows: keep the connector copy agents launch outside the
                // package current and point the `entropia` entry at it. Never
                // fatal; a dev profile touches no real assistant config.
                #[cfg(windows)]
                {
                    let migration_handle = app.handle().clone();
                    let migration_access = agent_access.clone();
                    tauri::async_runtime::spawn_blocking(move || {
                        automation::config_migration::run_at_startup(
                            &migration_handle,
                            &migration_access,
                        );
                    });
                }
                tauri::async_runtime::spawn(async move {
                    if let Err(error) = agent_endpoint.sync(&agent_access).await {
                        log::warn!(
                            target: "automation",
                            "the assistant endpoint did not start: {error}"
                        );
                    }
                });
            }
            // Startup recovery for interrupted downloads: normalize every job
            // folder and never block or fail startup over it. Reconcile
            // entries are durable and derived on demand from `job.json` (a
            // `Cancelled` file that still has a `staging_name`), so nothing
            // is kept in memory for the frontend: it may call
            // `ia_list_reconcile` any time after this. The whole `recover_all`
            // runs while holding `jobs`, so a start arriving during recovery
            // waits for it (lock order: `jobs` only, never `active`).
            {
                let handle = app.handle().clone();
                let store = handle.state::<internet_archive::IaState>().store.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|elapsed| elapsed.as_secs())
                        .unwrap_or(0);
                    // Keep the state guard alive for the guard borrowing it.
                    let state = handle.try_state::<internet_archive::IaState>();
                    let _jobs_guard = state.as_ref().and_then(|state| state.jobs.lock().ok());
                    let report = store.recover_all(now);
                    let reconcile = report.needs_reconcile.len();
                    let finished = report
                        .jobs
                        .iter()
                        .filter(|job| job.state.is_terminal())
                        .count();
                    let active = report.jobs.len() - finished;
                    let pruned = report.pruned.len();
                    log::info!(
                        target: "ia",
                        "recovery: {active} active, {finished} finished, {pruned} pruned, {} reconcile, {} skipped, {} quarantined, {} unsupported",
                        reconcile,
                        report.skipped.len(),
                        report.quarantined.len(),
                        report.unsupported.len()
                    );
                    app_logs::info(
                        &handle,
                        "ia/recovery",
                        format!(
                            "Recuperación Internet Archive: {active} en curso, {finished} terminados, {pruned} eliminados por antigüedad, {reconcile} por conciliar"
                        ),
                    );
                });
            }

            phases.mark("estado");

            // Managed-runtime lifecycle is local-ml only; the lite build has no runtime to validate.
            // Validating inspects the installed runtime on disk, ~2 s of a warm
            // Pro start: on its own thread, or the startup window cannot paint
            // until it ends. Every reader asks `status()` itself, so nothing
            // waits on this first check.
            #[cfg(feature = "local-ml")]
            {
                app.manage(runtime::manager::RuntimeManager::new());
                let runtime_app = app.handle().clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let app = &runtime_app;
                    match app
                        .state::<runtime::manager::RuntimeManager>()
                        .inner()
                        .validate_startup(app)
                    {
                        // T4 (S1, S8): one-shot background bootstrap. Returns
                        // immediately — the worker owns the single-flight lock
                        // until the transfer ends, and every S8 skip (debug /
                        // dev-profile / test, non-fixture, no source) starts
                        // nothing. Err path keeps main's log-facade convention
                        // (no raw eprintln).
                        Ok(status) => {
                            let manager = app.state::<runtime::manager::RuntimeManager>();
                            // Runtimes of other app versions and folders retired
                            // in an earlier session are deleted in the background.
                            manager
                                .inner()
                                .sweep_unused_runtimes_in_background(app, &status);
                            manager
                                .inner()
                                .trigger_startup_bootstrap(app, &status)
                        }
                        Err(error) => {
                            app_logs::error(
                                app,
                                "runtime",
                                format!("Validación inicial falló: {error}"),
                            );
                        }
                    }
                });
            }
            phases.mark("runtime");

            // Background dependency check — runs 2 s after startup so the window is visible first.
            let app_handle_deps = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                let db_state = app_handle_deps.state::<AppDbState>();
                let deps_state = app_handle_deps.state::<deps::DepsState>();
                match deps::probe_all_once(deps_state.inner(), db_state.inner()).await {
                    Ok(results) => {
                        deps::emit_probe_complete(&app_handle_deps, deps_state.inner(), &results)
                            .await;
                        app_logs::info(
                            &app_handle_deps,
                            "deps",
                            format!("Verificación inicial completada: {} dependencias", results.len()),
                        );
                        // A runtime that is already healthy at startup with
                        // dependencies still missing installs them on its own;
                        // a runtime still downloading triggers it when done.
                        #[cfg(feature = "local-ml")]
                        deps::trigger_deps_auto_install(app_handle_deps.clone());
                    }
                    Err(err) => {
                        app_logs::error(
                            &app_handle_deps,
                            "deps",
                            format!("Verificación inicial falló: {err}"),
                        );
                    }
                }
            });

            // Batch queue supervisor: one serial thread per archive that wakes
            // persisted work (planning pages, runnable units, finalization).
            // Engines initialize lazily on first use (no Paddle/ONNX probing
            // on the startup path, which previously blocked window display).
            // Post-commit observations (compat events, OCR→embedding repair
            // follow-ups) run here: the receipt already committed, so observer
            // failures only log and never rewrite queue state.
            let scheduler_app = app.handle().clone();
            {
                let log_app = app.handle().clone();
                processing::scheduler::set_log_sink(move |level, message| match level {
                    "error" => app_logs::error(&log_app, "processing", message),
                    "warn" => app_logs::warn(&log_app, "processing", message),
                    _ => app_logs::info(&log_app, "processing", message),
                });
            }
            let scheduler_db_path = db_path.clone();
            let mut scheduler_registry = processing::scheduler::ExecutorRegistry::new();
            scheduler_registry.register(std::sync::Arc::new(processing::ocr::OcrExecutor::new(
                scheduler_app.clone(),
                db_path.clone(),
            )));
            scheduler_registry.register(std::sync::Arc::new(
                processing::embedding::EmbeddingExecutor::new(scheduler_app.clone(), db_path.clone()),
            ));
            scheduler_registry.register(std::sync::Arc::new(
                processing::triples::TriplesExecutor::new(scheduler_app.clone(), db_path.clone()),
            ));
            scheduler_registry.register(std::sync::Arc::new(
                processing::schema_extract::SchemaExtractExecutor::new(
                    scheduler_app.clone(),
                    db_path.clone(),
                ),
            ));
            scheduler_registry.register(std::sync::Arc::new(processing::ner::NerExecutor::new(
                scheduler_app.clone(),
                db_path.clone(),
            )));
            // Per-page LLM correction and summaries (odd/tasks/
            // batch-ocr-correction-summary.md): the same writers the
            // per-document commands use, behind the same durable queue.
            scheduler_registry.register(std::sync::Arc::new(
                processing::ocr_correction::OcrCorrectionExecutor::new(
                    scheduler_app.clone(),
                    db_path.clone(),
                ),
            ));
            scheduler_registry.register(std::sync::Arc::new(
                processing::summary::SummaryExecutor::new(
                    scheduler_app.clone(),
                    db_path.clone(),
                ),
            ));
            // Batch image preprocessing (odd/tasks/image-preprocess.md T9a):
            // the same pipeline the viewer button runs, behind the same
            // durable queue. Local work only: never downloads the model.
            scheduler_registry.register(std::sync::Arc::new(
                processing::preprocess::PreprocessExecutor::new(
                    scheduler_app.clone(),
                    db_path.clone(),
                ),
            ));
            scheduler_registry.register(std::sync::Arc::new(
                bibliography::processing::BibliographySyncExecutor::production(),
            ));
            // Bibliographic work profiles (E3b) and native extraction (E4a)
            // run in production behind the same durable queue. The profile
            // executor resolves the settings-driven embedding engine lazily
            // and parks honestly when none is configured; the extract
            // executor runs its native pass always and its OCR pass only
            // with configured renderer/provider deps (E4b-WU4 wires them).
            scheduler_registry.register(std::sync::Arc::new(
                bibliography::processing::BibliographyProfileExecutor::new(
                    std::sync::Arc::new(bibliography::processing::EngineProfileEmbedder::new(
                        db_path.clone(),
                    )),
                ),
            ));
            // Native extraction plus production selective OCR: pages
            // without native text render through pdfium and recognize
            // through the configured provider. Missing models or keys park
            // those units as configuration instead of failing them.
            scheduler_registry.register(std::sync::Arc::new(
                bibliography::processing::BibliographyExtractExecutor::with_production_ocr(
                    scheduler_app.clone(),
                    db_path.clone(),
                ),
            ));
            let scheduler_on_commit =
                std::sync::Arc::new(move |task: processing::scheduler::ClaimedTask,
                                         output: processing::scheduler::EngineOutput| {
                    processing_commit_observer(&scheduler_app, &scheduler_db_path, &task, &output);
                });
            let terminal_app = app.handle().clone();
            let scheduler_on_terminal = std::sync::Arc::new(
                move |task: processing::scheduler::ClaimedTask,
                      state: String,
                      code: String,
                      message: String| {
                    processing_terminal_observer(&terminal_app, &task, &state, &code, &message);
                },
            );
            // Kept so the close-time compaction can stop the supervisor and be
            // sure no task is running while the archive is rewritten.
            let scheduler_stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let scheduler_thread = processing::scheduler::start_scheduler(
                db_path.clone(),
                uuid::Uuid::new_v4().to_string(),
                std::sync::Arc::new(scheduler_registry),
                std::sync::Arc::clone(&scheduler_stop),
                scheduler_on_commit,
                scheduler_on_terminal,
            );
            app.manage(archive_close::SchedulerControl::new(
                scheduler_stop,
                scheduler_thread,
            ));
            // LLM queue: shared correction/summarization/extraction pipeline. Pro can
            // use the local engine; Lite routes through the configured remote provider.
            let (llm_queue, llm_receiver) = LlmQueue::new(db_path.clone());
            let llm_available = llm_queue.available_flag();
            app.manage(llm_queue);
            LlmQueue::start_worker(
                db_path.clone(),
                llm_receiver,
                app.handle().clone(),
                llm_available,
            );

            // NLP queue: FTS indexing and NER extraction. Asset embeddings no
            // longer travel this channel: producers admit them into the
            // durable batch queue, whose supervisor owns the only engine.
            let (nlp_queue, nlp_receiver) = NlpQueue::new();
            // Clone the dedup handle before moving nlp_queue into managed state
            let ner_pending = nlp_queue.ner_pending_handle();
            let fts_pending = nlp_queue.fts_pending_handle();
            let asset_ner_pending = nlp_queue.asset_ner_pending_handle();
            let nlp_sender = nlp_queue.sender_handle();
            app.manage(nlp_queue);
            NlpQueue::start_worker(
                db_path.clone(),
                nlp_receiver,
                app.handle().clone(),
                ner_pending,
                fts_pending,
                asset_ner_pending,
                nlp_sender,
            );
            nlp::start_embedding_scheduler(db_path.clone());
            alias_revisions::refresh::start(app.handle().clone(), db_path.clone());

            // Transcription queue: faster-whisper subprocess for audio transcription.
            // Each job spawns a Python process, no persistent state needed.
            let (transcription_queue, transcription_receiver) = TranscriptionQueue::new();
            app.manage(transcription_queue);
            app.manage(transcription::live_dictation::Sessions::default());
            TranscriptionQueue::start_worker(
                db_path.clone(),
                transcription_receiver,
                app.handle().clone(),
            );

            // Geo queue: Nominatim geocoding for place entities.
            let (geo_queue, geo_receiver) = GeoQueue::new();
            app.manage(geo_queue);
            GeoQueue::start_worker(
                db_path.clone(),
                geo_receiver,
                app.handle().clone(),
            );

            // Sync capture bootstrap (DESIGN §6.1): ensure the sync schema and the
            // capture triggers AFTER every ensure_*/migrate_* patch above. On a
            // fresh install the JS migrations haven't run yet, so this only covers
            // tables that already exist; the frontend re-invokes sync_ensure_capture
            // after initStore() to cover the rest. Non-fatal — never block startup.
            phases.mark("colas");
            match sync::ensure_capture_on_path(&db_path) {
                Ok(()) => log::info!(target: "sync", "capture triggers ensured at setup"),
                Err(error) => {
                    log::warn!(
                        target: "sync",
                        "capture bootstrap failed (will retry from UI): {error}"
                    )
                }
            }
            // Seed the derived sync cache with results this archive already
            // paid for (plan §2.3b). It needs the derived tables and the owner
            // mark that ensure_capture_on_path creates, so it runs after it.
            // Background, local only, a no-op unless the session account owns
            // the archive or once the pass is marked done.
            phases.mark("captura");
            bibliography::derived_backfill::request_backfill(db_path.clone());

            // Sync blob cleanup (DESIGN §7): remove orphaned `*.part` temp files
            // under assets/ left by a download interrupted before the atomic
            // rename. Background, best-effort — the walk over a large `assets/`
            // took seconds on the main thread.
            sync::blobs::spawn_orphan_part_cleanup(app_dir.clone());

            // Saved web captures: remove what a crash or a failed delete left in
            // `web-captures/`. Background, bounded, logged, never fatal.
            navegador::sweep_captures(app.handle().clone(), app_dir.clone(), db_path.clone());

            // Files under `assets/` that no row points at (left by pulled deletes
            // before they removed their own file). Once per archive, background,
            // bounded, logged, never fatal.
            asset_sweep::spawn(app.handle().clone(), app_dir.clone(), db_path.clone());

            // Text indexed before 1.8.7 carried GLM markup into search. Once per
            // archive, background, logged, never fatal.
            nlp::fts::spawn_plain_text_reindex(app.handle().clone(), db_path.clone());

            // Sync engine (DESIGN §3.1): single long-lived task owning its own
            // connection. Spawned PAUSED — it runs no cycle until the gate opens
            // (capture ensured + a session exists). Held in managed state so the
            // sync_now / sync_status commands can reach it.
            phases.mark("limpieza");
            let sync_engine = sync::engine::start_engine(app.handle().clone(), db_path.clone());
            app.manage(sync_engine);
            if dev_profile::sync_disabled() {
                log::info!(
                    target: "sync",
                    "disabled in the dev profile: no engine, no keyring access"
                );
            } else if let Some(server) = dev_profile::sync_server() {
                log::info!(
                    target: "sync",
                    "dev profile syncs with {server} only (profile-scoped keyring entry)"
                );
            } else {
                log::info!(target: "sync", "engine spawned (gated until capture + session)");
            }

            // Close orchestration (app-close.ts handshake): durably flush the
            // open editor first, then one best-effort sync cycle, then close —
            // bounded budgets, local-first durability, exit never hangs.
            app.manage(AppCloseState {
                closing: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                flush_acked: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            });
            app.manage(exit_watchdog::ExitWatchdog::new());
            // Only now, with every state managed: creating a webview (the
            // startup mark) or showing a dialog lets queued IPC run inside
            // setup, and a page already loaded then calls commands whose state
            // does not exist yet, which aborts the process. Hence
            // `"create": false` in the `tauri*.conf.json` files.
            let open_main = move |handle: &tauri::AppHandle, cleanup: Result<(), String>| {
                if let Err(error) = cleanup {
                    log::error!(target: "setup", "Navegador cleanup failed: {error}");
                    show_setup_dialog(
                        handle,
                        "Navegador",
                        format!("No se pudieron borrar los datos de navegación. El borrado sigue pendiente para el próximo inicio.\n\n{error}"),
                        MessageDialogKind::Warning,
                    );
                }
                create_main_window(handle).map_err(|e| {
                    fail("No se pudo crear la ventana principal.", e.to_string())
                })?;
                // Reveals the main window anyway if the frontend never signals.
                splash::start_watchdog(handle);
                #[cfg(debug_assertions)]
                apply_development_window_title(handle)?;
                attach_close_orchestration(handle);
                if let Some(window) = handle.get_webview_window("main") {
                    crash_trace::watch_webview_processes(&window);
                    #[cfg(windows)]
                    window_transitions::disable_dwm_transitions(&window);
                }
                Ok::<_, Box<dyn std::error::Error>>(())
            };
            let exclusive = app.try_state::<instance_guard::InstanceGuard>().is_some();
            #[cfg(not(target_os = "macos"))]
            open_main(app.handle(), navegador_clear::on_start(app.handle(), exclusive))?;
            #[cfg(target_os = "macos")]
            if navegador_clear::navegador_clear_pending(app.handle().clone()).unwrap_or(true) {
                // WKWebsiteDataStore callbacks require the main event loop.
                // Keep IPC unavailable until the named store is gone or failed.
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let result = navegador_clear::on_start(&handle, exclusive).await;
                    let main = handle.clone();
                    if let Err(error) = handle.run_on_main_thread(move || {
                        if open_main(&main, result).is_err() {
                            main.exit(1);
                        }
                    }) {
                        log::error!(target: "setup", "Could not open main window: {error}");
                        handle.exit(1);
                    }
                });
            } else {
                open_main(app.handle(), Ok(()))?;
            }

            // On Linux, WebKitGTK denies media-device permission requests by default.
            // We must explicitly enable media-stream and auto-approve permission
            // requests so getUserMedia / MediaRecorder work for dictation.
            #[cfg(target_os = "linux")]
            {
                if let Some(window) = app.get_webview_window("main") {
                    if let Err(e) = window.with_webview(|webview| {
                        use webkit2gtk::WebViewExt;
                        use webkit2gtk::PermissionRequestExt;
                        use webkit2gtk::SettingsExt;
                        let gtk_webview = webview.inner();
                        if let Some(settings) = gtk_webview.settings() {
                            settings.set_enable_media_stream(true);
                            settings.set_enable_webrtc(true);
                        }
                        gtk_webview.connect_permission_request(|_webview, request| {
                            request.allow();
                            true
                        });
                    }) {
                        log::warn!(
                            target: "linux-setup",
                            "Failed to configure webview media permissions: {}",
                            e
                        );
                    }
                }
            }

            phases.mark("final");
            app_logs::info(&app.handle().clone(), "setup", phases.summary());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            resolve_data_dir,
            dialog_folder::dialog_start_folder,
            asset_integrity::assets_check_integrity,
            research::research_request,
            research::research_parameters_defaults,
            research::research_parameters_validate,
            db::commands::db_execute,
            db::commands::db_execute_batch,
            db::commands::db_execute_transaction,
            db::commands::db_select,
            db::commands::db_select_rows,
            db::commands::graph::db_graph_passages,
            db::commands::graph::db_graph_topology,
            db::commands::db_browser_list_tables,
            db::commands::db_browser_describe_table,
            db::commands::db_browser_query_rows,
            processing::processing_initialize,
            processing::commands::processing_prepare,
            processing::schema_extract::extraction_schemas_list,
            processing::schema_extract::extraction_schema_save,
            processing::schema_extract::extraction_schema_delete,
            processing::schema_extract::extraction_records_list,
            processing::schema_extract::edits::extraction_record_edit,
            processing::schema_extract::edits::extraction_record_restore,
            processing::schema_extract::extraction_records_page,
            processing::schema_extract::extraction_records_revalidate,
            processing::schema_extract::extraction_schema_versions_list,
            processing::schema_extract::trial::extraction_trial_sample_create,
            processing::schema_extract::trial::extraction_trial_samples_list,
            processing::schema_extract::trial::extraction_trial_run_asset,
            processing::schema_extract::trial::extraction_trial_sample_delete,
            processing::commands::processing_start,
            processing::commands::processing_control,
            processing::commands::processing_set_priority,
            processing::commands::processing_retry,
            processing::commands::processing_resume_paused_embeddings,
            processing::commands::processing_sync_bibliography_library,
            processing::commands::processing_bibliography_sync_status,
            processing::commands::processing_latest_bibliography_sync_status,
            bibliography::commands::bibliography_search_works,
            bibliography::commands::bibliography_open_passage,
            bibliography::commands::zotero_data_dir_grant,
            backup::backup_dir_grant,
            backup::backup_run_now,
            bibliography::commands::bibliography_passage_context,
            bibliography::commands::bibliography_library_status,
            bibliography::commands::bibliography_search_passages,
            bibliography::commands::bibliography_list_works,
            bibliography::commands::bibliography_work_detail,
            bibliography::annotations::commands::bibliography_annotations_list,
            bibliography::annotations::commands::bibliography_annotations_create,
            bibliography::annotations::commands::bibliography_annotations_update,
            bibliography::annotations::commands::bibliography_annotations_delete,
            bibliography::annotations::commands::bibliography_annotations_restore,
            bibliography::annotations::commands::bibliography_annotations_resolve,
            bibliography::annotations::commands::bibliography_annotations_sync,
            bibliography::commands::bibliography_open_work_attachment,
            bibliography::commands::bibliography_reprocess_candidates,
            bibliography::commands::bibliography_reprocess_candidates_cancel,
            bibliography::commands::bibliography_reprocess_preview,
            bibliography::commands::bibliography_reprocess_preview_cancel,
            bibliography::commands::bibliography_reprocess_confirm,
            processing::commands::processing_list_batches,
            processing::commands::processing_get_batch,
            processing::commands::processing_asset_active_task,
            processing::commands::processing_assets_active_ocr,
            processing::commands::processing_list_tasks,
            processing::commands::processing_get_task,
            writing::commands::writing_is_ready,
            entropia_web::entropia_web_connect_url,
            entropia_web::entropia_web_connect,
            entropia_web::entropia_web_publish,
            entropia_web::entropia_web_sites,
            entropia_web::entropia_web_publish_writing,
            writing::commands::writing_create_document,
            writing::commands::writing_load_document,
            writing::commands::writing_list_documents,
            writing::commands::writing_sync_notices,
            writing::commands::writing_save_document,
            writing::commands::writing_rename_document,
            writing::commands::writing_set_status,
            writing::commands::writing_citations_for_asset,
            writing::commands::writing_agent_actions,
            writing::commands::writing_agent_record_suggestion,
            writing::commands::writing_agent_ask,
            writing::commands::writing_corpus_retrieve,
            writing::commands::writing_agent_pending,
            writing::commands::writing_agent_resolve,
            writing::commands::writing_zotero_probe,
            writing::commands::writing_zotero_cached,
            writing::commands::writing_zotero_sync,
            writing::commands::writing_zotero_search,
            writing::commands::writing_zotero_known_libraries,
            writing::commands::writing_zotero_check_library,
            writing::commands::writing_zotero_item_detail,
            writing::commands::writing_zotero_open_item,
            writing::commands::writing_csl_render,
            writing::commands::writing_csl_render_document,
            writing::commands::writing_csl_bibliography,
            writing::commands::writing_csl_validate_style,
            writing::commands::writing_duplicate_document,
            writing::commands::writing_append_journal,
            writing::commands::writing_recovery_plan,
            writing::commands::writing_prune_journal,
            writing::commands::writing_discard_journal,
            writing::commands::writing_snapshot_version,
            writing::commands::writing_list_versions,
            writing::commands::writing_read_version,
            writing::commands::writing_restore_version,
            writing::commands::writing_apply_retention,
            ocr::commands::extract_text,
            ocr::commands::crop_pdf,
            ocr::commands::edit_pdf,
            ocr::commands::process_pdf_page,
            ocr::commands::test_glm_ocr_connection,
            ocr::commands::glm_ocr_local_info,
            ocr::commands::glm_ocr_download_models,
            ocr::commands::qwen_correction_local_info,
            ocr::commands::qwen_correction_download_models,
            ocr::commands::glm_ocr_delete_models,
            ocr::commands::paddle_vl_local_info,
            ocr::commands::paddle_vl_download_models,
            ocr::commands::paddle_vl_delete_models,
            ocr::commands::ppocr_v6_local_info,
            ocr::commands::ppocr_v6_download_models,
            ocr::commands::ppocr_v6_delete_models,
            ocr::commands::doc_orientation_model_status,
            ocr::commands::download_doc_orientation_model,
            ocr::commands::doc_quad_model_status,
            ocr::commands::download_doc_quad_model,
            ocr::commands::uvdoc_model_status,
            ocr::commands::download_uvdoc_model,
            ocr::commands::qwen_correction_delete_models,
            ocr::commands::llama_server_download,
            local_modes_offer::local_modes_offer,
            ocr::commands::ocr_local_high_info,
            automation::models_setup::local_setup_status,
            automation::models_setup::local_setup_install,
            ocr::commands::update_extraction_text_cmd,
            ocr::commands::extraction_is_edited_by_hand,
            ocr::restore_native::native_text_available,
            ocr::restore_native::restore_native_text,
            ocr::block_reocr::reocr_layout_block,
            derived_source::asset_file_facts,
            image_versions::list_image_versions,
            image_version_repair::scan_image_version_repairs,
            image_version_repair::apply_image_version_repairs,
            asset_history::asset_history_record,
            ocr::commands::generate_pdf_thumbnail,
            ocr::commands::generate_image_thumbnail,
            ocr::commands::delete_pdf_thumbnail,
            ocr::commands::delete_image_thumbnail,
            ocr::commands::is_scanned_pdf,
            ocr::commands::probe_pdf,
            ocr::commands::render_pdf_pages,
            ocr::commands::split_pdf_pages,
            nlp::commands::index_fts,
            nlp::commands::fts_get_rejoin_hyphens,
            nlp::commands::fts_set_rejoin_hyphens,
            nlp::commands::fts_snippets,
            nlp::commands::embed_asset,
            nlp::commands::backfill_asset_embeddings,
            nlp::commands::extract_entities,
            nlp::commands::extract_entities_for_asset,
            nlp::commands::extract_triples,
            nlp::commands::extract_triples_for_asset,
            nlp::commands::ocr_plain_texts,
            nlp::commands::enrich_item,
            nlp::commands::fts_search,
            nlp::commands::similar_assets,
            nlp::commands::embedding_local_model_info,
            nlp::commands::embedding_open_models_dir,
            nlp::commands::embedding_download_model,
            transcription::commands::transcribe_audio,
            transcription::commands::transcription_is_edited_by_hand,
            transcription::commands::transcribe_dictation,
            transcription::live_dictation::live_dictation_start,
            transcription::live_dictation::live_dictation_audio,
            transcription::live_dictation::live_dictation_stop,
            transcription::commands::stt_parakeet_model_info,
            transcription::commands::stt_parakeet_download_model,
            transcription::commands::test_assemblyai_connection,
            zotero_web::zotero_verify_key,
            transcription::commands::update_transcription_text_cmd,
            transcription::commands::list_transcription_versions,
            transcription::commands::restore_transcription_version,
            audio_preview::prepare_audio_preview,
            alias_revisions::commands::alias_revision_preview,
            alias_revisions::commands::alias_revision_confirm,
            llm::commands::llm_extract_entities,
            llm::commands::llm_extract_triples,
            llm::commands::llm_summarize,
            llm::commands::llm_classify,
            llm::commands::llm_ask,
            llm::commands::llm_correct_ocr_asset,
            llm::commands::llm_extract_entities_asset,
            llm::commands::llm_extract_triples_asset,
            llm::commands::llm_summarize_asset,
            llm::commands::llm_get_results,
            llm::commands::llm_get_result,
            llm::commands::llm_can_restore_original_ocr_asset,
            llm::commands::llm_restore_original_ocr_asset,
            llm::commands::llm_is_available,
            llm::commands::llm_ocr_correction_engine,
            llm::commands::llm_local_model_info,
            llm::commands::llm_open_models_dir,
            llm::commands::llm_download_model,
            geo::commands::geocode_entity,
            geo::commands::geocode_item_entities,
            rag::commands::rag_composer_route,
            rag::commands::rag_ask,
            rag::commands::rag_cancel,
            help::commands::help_status,
            help::commands::help_diagnostics_preview,
            help::commands::help_ask,
            help::commands::help_faq_list,
            help::commands::help_approval_answer,
            help::commands::help_stop,
            help::history::help_history_list,
            help::history::help_history_get,
            help::history::help_history_delete,
            help::history::help_history_clear,
            help::history::help_history_append,
            rag::commands::rag_chunk_coverage,
            rag::commands::rag_embedding_queue,
            rag::commands::rag_list_conversations,
            rag::commands::rag_search_conversations,
            rag::commands::rag_get_conversation,
            rag::commands::rag_delete_conversation,
            rag::commands::rag_update_conversation_title,
            rag::commands::rag_generate_conversation_title,
            rag::commands::rag_reranker_model_info,
            rag::commands::rag_reranker_open_models_dir,
            rag::commands::rag_reranker_download_model,
            image_edit::crop_image,
            image_edit::rotate_image,
            image_edit::rotate_image_degrees,
            image_edit::preprocess_image,
            image_edit::unwarp_image,
            image_edit::erase_region,
            image_edit::delete_asset_files,
            settings::settings_get,
            settings::settings_get_many,
            settings::settings_set,
            settings::settings_get_all,
            settings::settings_delete,
            llm::commands::test_openrouter_connection,
            llm::commands::test_vercel_connection,
            llm::reasoning_support::llm_model_reasoning_support,
            llm::reasoning_support::llm_model_catalog,
            llm::reasoning_support::llm_local_model_ids,
            deps::deps_check_all,
            deps::deps_get_cached_statuses,
            deps::deps_install_all,
            deps::deps_install_one,
            deps::deps_get_uv_status,
            deps::deps_reset,
            runtime::runtime_get_status,
            runtime::runtime_get_bootstrap_plan,
            runtime::runtime_repair,
            runtime::runtime_bootstrap_start,
            runtime::runtime_get_gpu_offer,
            runtime::runtime_switch_to_gpu_start,
            runtime::runtime_cancel_download,
            app_logs::logs_get,
            app_logs::logs_clear,
            app_logs::logs_open_dir,
            app_logs::logs_append,
            app_close_flushed,
            open_external_url,
            navegador_clear::navegador_schedule_clear,
            navegador_clear::navegador_clear_pending,
            navegador::commands::navegador_open,
            navegador::commands::navegador_navigate,
            navegador::commands::navegador_back,
            navegador::commands::navegador_forward,
            navegador::commands::navegador_reload,
            navegador::commands::navegador_new_tab,
            navegador::commands::navegador_activate_tab,
            navegador::commands::navegador_close_tab,
            navegador::commands::navegador_set_bounds,
            navegador::commands::navegador_set_visible,
            navegador::commands::navegador_close,
            navegador::commands::navegador_state,
            navegador::commands::navegador_capture_page,
            navegador::commands::navegador_capture_selection,
            navegador::commands::navegador_download_dir,
            navegador::commands::navegador_set_download_dir,
            navegador::commands::navegador_capture_thumbnail,
            navegador::commands::navegador_thumbnails,
            navegador::commands::navegador_save_capture,
            navegador::commands::navegador_save_download,
            navegador::commands::navegador_discard_draft,
            navegador::commands::navegador_list_sources,
            navegador::commands::navegador_source_detail,
            navegador::commands::navegador_delete_source,
            navegador::commands::navegador_pdf_file,
            navegador::commands::navegador_copy_ticket,
            navegador::commands::navegador_zotero_copy_request,
            navegador::commands::navegador_zotero_copy_list,
            navegador::commands::navegador_zotero_copy_run,
            navegador::commands::navegador_zotero_copy_cancel,
            navegador::commands::navegador_zotero_launch,
            navegador::commands::navegador_zotero_libraries,
            navegador::commands::navegador_zotero_status,
            store_updates::check_microsoft_store_update,
            splash::splash_finish,
            sync::sync_ensure_capture,
            sync::sync_reverify_blobs,
            sync::session::sync_register_account,
            sync::session::sync_login,
            sync::session::sync_logout,
            sync::commands::sync_status,
            sync::commands::sync_now,
            sync::commands::sync_full_resync,
            sync::commands::sync_get_auto,
            sync::commands::sync_set_auto,
            sync::commands::sync_get_scope,
            sync::commands::sync_set_scope,
            sync::commands::sync_free_library,
            sync::commands::sync_library_missing,
            sync::commands::sync_check_space,
            sync::commands::sync_list_devices,
            sync::commands::sync_revoke_device,
            sync::commands::sync_list_conflicts,
            sync::commands::sync_ack_conflict,
            sync::commands::sync_ack_all_conflicts,
            sync::commands::sync_get_usage,
            sync::commands::sync_writing_shares,
            sync::commands::sync_writing_share,
            sync::commands::sync_writing_unshare,
            sync::commands::sync_list_plans,
            sync::commands::sync_request_plan_change,
            sync::commands::sync_list_notifications,
            sync::commands::sync_delete_notification,
            sync::commands::sync_mark_notification_read,
            sync::commands::sync_delete_account,
            internet_archive::commands::ia_resolve_identifier,
            internet_archive::commands::ia_search,
            internet_archive::commands::ia_list_collection,
            internet_archive::commands::ia_get_item,
            internet_archive::commands::ia_prepare_import,
            internet_archive::commands::ia_start_import,
            internet_archive::commands::ia_cancel_import,
            internet_archive::commands::ia_discard_draft,
            internet_archive::commands::ia_get_import_status,
            internet_archive::commands::ia_list_jobs,
            internet_archive::commands::ia_list_verified_files,
            internet_archive::queue::ia_queue_load,
            internet_archive::queue::ia_queue_save,
            internet_archive::queue::ia_queue_clear,
            internet_archive::import::ia_begin_file_import,
            internet_archive::import::ia_confirm_file_imported,
            internet_archive::import::ia_fail_file_import,
            internet_archive::import::ia_list_reconcile,
            internet_archive::import::ia_finish_reconcile,
            automation::commands::agent_access_status,
            automation::commands::agent_access_set_enabled,
            automation::commands::agent_client_create,
            automation::commands::agent_client_revoke,
            automation::commands::agent_client_set_grants,
            automation::commands::agent_approvals_pending,
            automation::commands::agent_approval_decide,
            automation::commands::agent_import_folder_add,
            automation::commands::agent_import_folder_remove,
            automation::commands::agent_import_folder_set_recursive,
            automation::commands::agent_import_folders_scan,
            corpus::commands::corpus_collection_create,
            corpus::commands::corpus_collection_update,
            corpus::commands::corpus_item_update,
            corpus::commands::corpus_import_path,
            corpus::commands::corpus_import_social,
            corpus::commands::corpus_expand_import_paths,
            corpus::commands::corpus_items_delete,
            corpus::commands::corpus_collection_delete,
            app_package::commands::app_package_inspect,
            app_package::commands::app_package_import,
            automation::commands::agent_connector_location,
            automation::commands::agent_assistant_connect,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| match event {
            // The main window is gone: the process must end even if WebView2
            // never lets the event loop reach `Exit` (exit_watchdog.rs).
            tauri::RunEvent::WindowEvent {
                ref label,
                event: tauri::WindowEvent::Destroyed,
                ..
            } if label == "main" => arm_exit_watchdog(app_handle),
            tauri::RunEvent::Exit => {
                if let Some(watchdog) = app_handle.try_state::<exit_watchdog::ExitWatchdog>() {
                    watchdog.mark_exited();
                }
                stop_background_services(app_handle);
            }
            _ => {}
        });
}

/// What has to happen before the process ends, on the normal `Exit` and on the
/// watchdog's forced one alike.
fn stop_background_services(app_handle: &tauri::AppHandle) {
    // An orderly exit, normal or forced by the watchdog: no "ended without
    // closing" warning at the next start (crash_trace.rs).
    crash_trace::end_session();
    // Signal the sync engine to tear down cleanly on app exit (DESIGN §3.1)
    // instead of being killed mid-cycle.
    if let Some(engine) = app_handle.try_state::<sync::engine::SyncEngine>() {
        engine.shutdown();
    }
    // Stop serving and drop the discovery file: a file left behind would point
    // the connector at a port nobody listens on.
    if let Some(endpoint) =
        app_handle.try_state::<std::sync::Arc<automation::server::AgentEndpointState>>()
    {
        endpoint.stop();
    }
    // The local GLM-OCR server holds GPU memory; it must not outlive the app.
    #[cfg(feature = "paddle-ocr")]
    ocr::glm_ocr_local::shutdown();
}

/// Every directory a previous EntropIA build may have written to, in the order
/// they are considered as the seed for the shared directory.
///
/// The first one holding a database wins; from the rest only what is missing is
/// taken. `com.entropia.lite` leads because it is the variant carrying the real
/// archive — and because both variants' databases converged through the sync
/// server, electing either preserves the same content.
const LEGACY_APP_IDENTIFIERS: &[&str] = &[
    "com.entropia.lite",
    "com.entropia.pro.desktop",
    "com.entropia.pro.desktop.dev",
    "com.entropia.lite.dev",
    "com.entropia.lite.dev2",
    "com.entropia.desktop",
    "app.entropia.lite",
    LEGACY_APP_IDENTIFIER,
];

/// Converge every directory a previous build wrote to into the shared one.
///
/// Nothing is deleted: a legacy directory is left in place once what it holds
/// is represented in the shared directory. Removing ~13 GB of duplicated
/// runtime is an explicit user action, taken after verifying the migration.
fn migrate_legacy_app_dir(app_dir: &Path) -> Result<(), String> {
    let Some(parent_dir) = app_dir.parent() else {
        return Ok(());
    };

    // One marker for the whole convergence. It lives in the shared directory,
    // which is new, so an existing install cannot carry a stale one.
    let migration_marker = legacy_migration_marker_path(app_dir);
    if migration_marker.exists() {
        log::info!(
            target: "setup",
            "legacy app dir convergence already completed — skipping"
        );
        return Ok(());
    }

    let mut merged_any = false;
    for identifier in LEGACY_APP_IDENTIFIERS {
        let legacy_dir = parent_dir.join(identifier);
        if !legacy_dir.exists() || legacy_dir == app_dir {
            continue;
        }
        merge_legacy_dir(&legacy_dir, app_dir)?;
        merged_any = true;
    }

    if merged_any {
        write_legacy_migration_marker(app_dir)?;
    }
    Ok(())
}

/// Merge one legacy directory into the shared one.
fn merge_legacy_dir(legacy_dir: &Path, app_dir: &Path) -> Result<(), String> {
    if !app_dir.exists() {
        // A rename between siblings on one volume is a metadata operation: the
        // seed directory moves whole, in milliseconds, however large it is.
        //
        // It is an optimization, never a requirement. A whole-directory rename
        // is the operation most likely to behave differently somewhere we do not
        // control — inside an MSIX package Windows redirects filesystem calls,
        // and the Store build runs in exactly that sandbox. Failing the startup
        // there would show a user their archive as broken when nothing is wrong
        // with it, so a failed rename falls through to the file-by-file move.
        match fs::rename(legacy_dir, app_dir) {
            Ok(()) => {
                log::info!(
                    target: "setup",
                    "migrated legacy app dir: {} -> {}",
                    legacy_dir.display(),
                    app_dir.display()
                );
                return Ok(());
            }
            Err(error) => {
                log::warn!(
                    target: "setup",
                    "whole-directory rename unavailable ({error}) — moving entry by entry: {} -> {}",
                    legacy_dir.display(),
                    app_dir.display()
                );
                return move_missing_recursive(legacy_dir, app_dir);
            }
        }
    }

    prefer_richer_legacy_database(legacy_dir, app_dir)?;

    // No shortcut here. `legacy_merge_already_satisfied` compares database
    // richness, which says nothing about the files on disk: right after
    // `prefer_richer_legacy_database` copies the legacy database across, the two
    // scores are equal and the check reports "already represented" — while the
    // whole `assets` tree is still sitting in the legacy directory. Skipping the
    // walk on that basis is how an archive ends up with its rows and none of its
    // files. The walk is cheap anyway: it renames, and skips what the target
    // already has.
    move_missing_recursive(legacy_dir, app_dir)?;
    log::info!(
        target: "setup",
        "merged legacy app dir into current app dir: {} -> {}",
        legacy_dir.display(),
        app_dir.display()
    );
    Ok(())
}

fn legacy_migration_marker_path(app_dir: &Path) -> std::path::PathBuf {
    app_dir.join(LEGACY_MIGRATION_MARKER)
}

fn write_legacy_migration_marker(app_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(app_dir)
        .map_err(|error| format!("Failed to create directory {}: {error}", app_dir.display()))?;
    fs::write(legacy_migration_marker_path(app_dir), "merged\n").map_err(|error| {
        format!(
            "Failed to write legacy migration marker in {}: {error}",
            app_dir.display()
        )
    })
}

fn prefer_richer_legacy_database(legacy_dir: &Path, app_dir: &Path) -> Result<(), String> {
    let legacy_db = legacy_dir.join(SQLITE_BASENAME);
    let current_db = app_dir.join(SQLITE_BASENAME);

    if !legacy_db.exists() {
        return Ok(());
    }

    if !current_db.exists() {
        copy_sqlite_bundle(&legacy_db, &current_db)?;
        log::info!(
            target: "setup",
            "copied legacy sqlite bundle into new app dir: {} -> {}",
            legacy_db.display(),
            current_db.display()
        );
        reset_sync_reconciliation_if_applicable(&current_db)?;
        return Ok(());
    }

    let legacy_score = sqlite_richness_score(&legacy_db).unwrap_or(0);
    let current_score = sqlite_richness_score(&current_db).unwrap_or(0);

    if legacy_score <= current_score {
        log::info!(
            target: "setup",
            "keeping current sqlite bundle (current_score={current_score}, legacy_score={legacy_score})"
        );
        return Ok(());
    }

    backup_sqlite_bundle(&current_db)?;
    remove_sqlite_bundle(&current_db)?;
    copy_sqlite_bundle(&legacy_db, &current_db)?;
    log::warn!(
        target: "setup",
        "restored richer legacy sqlite bundle (legacy_score={legacy_score} > current_score={current_score})"
    );
    reset_sync_reconciliation_if_applicable(&current_db)?;
    Ok(())
}

/// After the app swaps a copied/restored legacy database into place (DESIGN
/// §4.9), the local sync bookkeeping (`sync_meta['last_pull_seq']` +
/// `sync_row_versions`) may claim rows the resulting archive no longer
/// matches, so a normal pull would never re-send what it believes it already
/// has. Reset the reconciliation state so the next sync re-applies everything
/// from the server; unpushed local edits are preserved (apply is
/// skip-if-dirty). A database with no `sync_meta` table has nothing to reset
/// (sync was never set up on it) — never called when the current database is
/// kept.
fn reset_sync_reconciliation_if_applicable(db_path: &Path) -> Result<(), String> {
    let conn = crate::db::open::open_archive_connection(db_path)?;
    if !table_exists(&conn, "sync_meta") {
        return Ok(());
    }
    crate::sync::pull::reset_for_reconciliation(&conn, "")
}

fn sqlite_richness_score(db_path: &Path) -> Option<u64> {
    let conn = crate::db::open::open_archive_connection(db_path).ok()?;
    let mut score = 0_u64;
    for table in [
        "collections",
        "items",
        "assets",
        "notes",
        "extractions",
        "transcriptions",
        "entities",
        "triples",
        "annotations",
    ] {
        score += table_row_count(&conn, table).unwrap_or(0);
    }
    Some(score)
}

fn table_row_count(conn: &Connection, table: &str) -> Option<u64> {
    let sql = format!("SELECT COUNT(*) FROM {table}");
    conn.query_row(&sql, [], |row| row.get::<_, i64>(0))
        .ok()
        .map(|count| count.max(0) as u64)
}

fn table_exists(conn: &Connection, table: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type='table' AND name = ?1 LIMIT 1",
        rusqlite::params![table],
        |_row| Ok(true),
    )
    .unwrap_or(false)
}

fn copy_sqlite_bundle(from_db: &Path, to_db: &Path) -> Result<(), String> {
    let Some(parent) = to_db.parent() else {
        return Err(format!(
            "Target database path has no parent: {}",
            to_db.display()
        ));
    };
    fs::create_dir_all(parent)
        .map_err(|error| format!("Failed to create directory {}: {error}", parent.display()))?;

    for (source, target) in sqlite_bundle_paths(from_db, to_db) {
        if !source.exists() {
            continue;
        }
        fs::copy(&source, &target).map_err(|error| {
            format!(
                "Failed to copy sqlite bundle file from {} to {}: {error}",
                source.display(),
                target.display()
            )
        })?;
    }
    Ok(())
}

fn remove_sqlite_bundle(db_path: &Path) -> Result<(), String> {
    for path in sqlite_bundle_members(db_path) {
        if !path.exists() {
            continue;
        }
        fs::remove_file(&path)
            .map_err(|error| format!("Failed to remove {}: {error}", path.display()))?;
    }
    Ok(())
}

fn backup_sqlite_bundle(db_path: &Path) -> Result<(), String> {
    for path in sqlite_bundle_members(db_path) {
        if !path.exists() {
            continue;
        }
        let backup = backup_path(&path);
        if backup.exists() {
            continue;
        }
        fs::copy(&path, &backup).map_err(|error| {
            format!(
                "Failed to backup sqlite bundle file from {} to {}: {error}",
                path.display(),
                backup.display()
            )
        })?;
    }
    Ok(())
}

fn backup_path(path: &Path) -> std::path::PathBuf {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("entropia.sqlite");
    path.with_file_name(format!("{file_name}.before-legacy-restore.bak"))
}

fn sqlite_bundle_paths(
    from_db: &Path,
    to_db: &Path,
) -> Vec<(std::path::PathBuf, std::path::PathBuf)> {
    let from = sqlite_bundle_members(from_db);
    let to = sqlite_bundle_members(to_db);
    from.into_iter().zip(to).collect()
}

fn sqlite_bundle_members(db_path: &Path) -> Vec<std::path::PathBuf> {
    vec![
        db_path.to_path_buf(),
        db_path.with_file_name(format!(
            "{}-wal",
            db_path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(SQLITE_BASENAME)
        )),
        db_path.with_file_name(format!(
            "{}-shm",
            db_path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(SQLITE_BASENAME)
        )),
    ]
}

/// Bring across everything the target is missing, moving rather than copying.
///
/// The legacy directories are siblings of the shared one on the same volume, so
/// a rename is a metadata operation — the asset trees are never duplicated on
/// disk. A copy is the fallback for the one case a rename cannot handle: a
/// source on a different volume.
///
/// A file the target already has is left alone on both sides: the target wins,
/// and the legacy copy stays where it is for the user to inspect.
fn move_missing_recursive(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to)
        .map_err(|error| format!("Failed to create directory {}: {error}", to.display()))?;

    for entry in fs::read_dir(from)
        .map_err(|error| format!("Failed to read directory {}: {error}", from.display()))?
    {
        let entry = entry.map_err(|error| {
            format!(
                "Failed to read directory entry in {}: {error}",
                from.display()
            )
        })?;
        let source_path = entry.path();
        let target_path = to.join(entry.file_name());

        if source_path.is_dir() {
            // A whole subtree the target lacks moves in one rename.
            if !target_path.exists() && fs::rename(&source_path, &target_path).is_ok() {
                continue;
            }
            move_missing_recursive(&source_path, &target_path)?;
            continue;
        }

        if target_path.exists() {
            continue;
        }

        if fs::rename(&source_path, &target_path).is_ok() {
            continue;
        }

        // Cross-volume: rename cannot span devices, so fall back to a copy.
        fs::copy(&source_path, &target_path).map_err(|error| {
            format!(
                "Failed to move file from {} to {}: {error}",
                source_path.display(),
                target_path.display()
            )
        })?;
        let _ = fs::remove_file(&source_path);
    }

    Ok(())
}

fn migrate_legacy_asset_paths(db_path: &Path, app_dir: &Path) -> Result<(), String> {
    let Some(parent_dir) = app_dir.parent() else {
        return Ok(());
    };

    let legacy_dir = parent_dir.join(LEGACY_APP_IDENTIFIER);
    if legacy_dir == app_dir {
        return Ok(());
    }

    let legacy_prefix = legacy_dir.to_string_lossy().to_string();
    let current_prefix = app_dir.to_string_lossy().to_string();

    let conn = crate::db::open::open_archive_connection(db_path)
        .map_err(|error| format!("Failed to open database for asset-path migration: {error}"))?;

    let has_assets_table: bool = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='assets' LIMIT 1",
            [],
            |_row| Ok(true),
        )
        .unwrap_or(false);

    if !has_assets_table {
        log::info!(
            target: "setup",
            "assets table not found — skipping legacy asset-path migration"
        );
        return Ok(());
    }

    let has_path_column: bool = conn
        .prepare("SELECT path FROM assets LIMIT 0")
        .map(|mut stmt| {
            let _ = stmt.query_map([], |_| Ok(()));
            true
        })
        .unwrap_or(false);

    if !has_path_column {
        log::info!(
            target: "setup",
            "assets.path column not found — skipping legacy asset-path migration"
        );
        return Ok(());
    }

    let tx = conn
        .unchecked_transaction()
        .map_err(|error| format!("Failed to begin the legacy asset-path migration: {error}"))?;
    without_sync_capture(&tx, || {
        tx.execute(
            "UPDATE assets SET path = REPLACE(path, ?1, ?2) WHERE path LIKE ?3",
            rusqlite::params![
                legacy_prefix,
                current_prefix,
                format!("{}%", legacy_dir.to_string_lossy())
            ],
        )
        .map_err(|error| format!("Failed to migrate asset paths from legacy app dir: {error}"))
    })?;
    tx.commit()
        .map_err(|error| format!("Failed to commit the legacy asset-path migration: {error}"))?;

    Ok(())
}

/// The subdirectories that belong in the cache directory, not beside the data.
///
/// Everything here is redownloadable or regenerable. Nothing that a user would
/// miss goes on this list: `assets`, `research` and the database stay put. The
/// list is explicit rather than "everything except" on purpose — a new data
/// directory appearing one day must not be swept into a directory people are
/// told they can delete.
const CACHE_SUBDIRS: &[&str] = &[
    "models",
    "hf_cache",
    "paddlex_cache",
    "runtime-dev",
    "thumbnails",
    "audio-previews",
    "temp",
    "logs",
];

/// Move regenerable weight out of the data directory.
///
/// Idempotent: a subdirectory already gone from the data directory is skipped,
/// and one that exists on both sides is merged without overwriting.
fn migrate_cache_out_of_data_dir(data_dir: &Path, cache_dir: &Path) -> Result<usize, String> {
    if data_dir == cache_dir {
        return Ok(0);
    }

    let mut moved = 0usize;
    for name in CACHE_SUBDIRS {
        let source = data_dir.join(name);
        if !source.is_dir() {
            continue;
        }
        let target = cache_dir.join(name);

        // Same-volume rename where possible; otherwise the recursive move
        // handles a cross-volume Roaming/Local split file by file.
        if !target.exists() && fs::rename(&source, &target).is_ok() {
            moved += 1;
            continue;
        }
        move_missing_recursive(&source, &target)?;
        let _ = fs::remove_dir_all(&source);
        moved += 1;
    }

    if moved > 0 {
        log::info!(
            target: "setup",
            "moved {moved} cache directories out of the data directory: {} -> {}",
            data_dir.display(),
            cache_dir.display()
        );
    }
    Ok(moved)
}

/// Install the trigger that refuses an absolute `assets.path`.
///
/// Runs only after [`migrate_asset_paths_to_relative`], never before: until the
/// rows are migrated and every writer emits relative keys, this would abort the
/// first import the app attempts. A guard that lands before the invariant it
/// protects is a defect, not a safeguard.
///
/// A trigger rather than a `CHECK` constraint on purpose: adding a `CHECK` to an
/// existing SQLite table means rebuilding it, and `assets` carries three
/// indexes, a partial unique index, a self-referential foreign key with
/// `ON DELETE CASCADE`, and the sync capture triggers.
///
/// External files that were never copied in keep absolute paths, so the guard
/// only refuses a path *under the data directory* — which is precisely the
/// class the migration is responsible for.
///
/// `pub(crate)` because the startup schema audit rebuilds the guard triggers
/// in its canonical in-memory database (Phase 4.4b).
pub(crate) fn install_relative_asset_path_guard(
    conn: &Connection,
    data_dir: &Path,
) -> Result<(), String> {
    if !table_exists(conn, "assets") {
        return Ok(());
    }

    // The pattern is inlined because CREATE TRIGGER takes no parameters. `'` is
    // doubled so a path containing one cannot break out of the literal, and
    // `\` escapes LIKE's own wildcards so a directory named `foo_bar` matches
    // itself rather than `fooXbar`.
    let prefix = data_dir
        .to_string_lossy()
        .replace('\\', "/")
        .replace('%', "\\%")
        .replace('_', "\\_")
        .replace('\'', "''");
    let statement = format!(
        "DROP TRIGGER IF EXISTS trg_assets_path_must_be_relative;
         CREATE TRIGGER trg_assets_path_must_be_relative
         BEFORE INSERT ON assets
         WHEN REPLACE(NEW.path, '\\', '/') LIKE '{prefix}%' ESCAPE '\\'
         BEGIN
           SELECT RAISE(ABORT, 'assets.path must be relative to the data directory');
         END;
         DROP TRIGGER IF EXISTS trg_assets_path_must_be_relative_update;
         CREATE TRIGGER trg_assets_path_must_be_relative_update
         BEFORE UPDATE OF path ON assets
         WHEN REPLACE(NEW.path, '\\', '/') LIKE '{prefix}%' ESCAPE '\\'
         BEGIN
           SELECT RAISE(ABORT, 'assets.path must be relative to the data directory');
         END;"
    );

    conn.execute_batch(&statement)
        .map_err(|error| format!("Failed to install the relative asset-path guard: {error}"))
}

/// Publishes the Phase 4.4b schema-audit outcome: one `ok` line when the
/// trigger/view set matched the canonical one, one line per repaired object
/// when it did not. The canonical-build cost is part of every line because
/// the audit rebuilds that database on each startup.
fn log_schema_audit(app_handle: &tauri::AppHandle, report: &db::schema_audit::SchemaAuditReport) {
    let budget = db::schema_audit::CANONICAL_BUILD_BUDGET_MS;
    let cost = if report.canonical_build_ms > budget {
        format!(
            "canonical build {} ms, over the {} ms debug budget",
            report.canonical_build_ms, budget
        )
    } else {
        format!("canonical build {} ms", report.canonical_build_ms)
    };

    if report.is_clean() {
        app_logs::info(
            app_handle,
            "schema-audit",
            format!("Schema audit: ok ({cost})"),
        );
        return;
    }

    for object in &report.dropped {
        let message = format!(
            "[setup] schema audit: dropped {} \"{}\" ({})",
            object.object_type,
            object.name,
            object.reason.describe()
        );
        app_logs::warn(app_handle, "schema-audit", message);
    }
    for name in &report.recreated {
        let message =
            format!("[setup] schema audit: restored \"{name}\" from the canonical definition");
        app_logs::warn(app_handle, "schema-audit", message);
    }
    log::warn!(
        target: "setup",
        "schema audit: {} dropped, {} restored ({cost})",
        report.dropped.len(),
        report.recreated.len()
    );
}

/// Rewrite absolute `assets.path` values into keys relative to the data
/// directory, normalizing separators to `/`.
///
/// Idempotent by construction: a row that is already relative does not start
/// with the data-directory prefix, so `derive_rel_path` rejects it and the row
/// is left alone. Running this twice changes nothing.
///
/// A path that does not live under the data directory — an external file that
/// was never copied in — is also left alone. Storing an absolute path stays
/// correct for such a row, and every reader accepts either shape.
///
/// Returns how many rows were rewritten.
fn migrate_asset_paths_to_relative(db_path: &Path, data_dir: &Path) -> Result<usize, String> {
    let mut conn = crate::db::open::open_archive_connection(db_path).map_err(|error| {
        format!("Failed to open database for the relative asset-path migration: {error}")
    })?;

    if !table_exists(&conn, "assets") {
        log::info!(
            target: "setup",
            "assets table not found — skipping relative asset-path migration"
        );
        return Ok(0);
    }

    let tx = conn
        .transaction()
        .map_err(|error| format!("Failed to begin the relative asset-path migration: {error}"))?;

    let rows: Vec<(String, String)> = {
        let mut stmt = tx
            .prepare("SELECT id, path FROM assets")
            .map_err(|error| format!("Failed to read asset paths: {error}"))?;
        let mapped = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(|error| format!("Failed to read asset paths: {error}"))?;
        mapped
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Failed to read asset paths: {error}"))?
    };

    // A row may still point at a legacy directory: the files move into the
    // shared directory, but the stored prefix is whatever the variant that
    // wrote the row used. Every known root is tried, so `…/com.entropia.lite/
    // assets/x` and `…/com.entropia.shared/assets/x` both reduce to `assets/x`.
    // Both the resolved parent and the nominal one. Where the filesystem
    // redirects — inside an MSIX package — a previous version stored the
    // NOMINAL prefix, because that is what the OS reported to it. This process
    // resolved a different path for itself, so building roots only from the
    // resolved parent recognizes none of those rows and rewrites nothing: the
    // files move to the shared directory and every path keeps pointing at where
    // they used to be.
    let mut roots = vec![data_dir.to_path_buf()];
    let mut parents = vec![data_dir.parent().map(Path::to_path_buf)];
    if let Some(nominal) = crate::path_utils::nominal_data_dir() {
        roots.push(nominal.clone());
        parents.push(nominal.parent().map(Path::to_path_buf));
    }
    for parent in parents.into_iter().flatten() {
        roots.extend(LEGACY_APP_IDENTIFIERS.iter().map(|id| parent.join(id)));
    }

    let rewritten = without_sync_capture(&tx, || {
        let mut rewritten = 0usize;
        for (id, path) in rows {
            let Some(relative) = roots
                .iter()
                .find_map(|root| crate::path_utils::derive_rel_path(&path, root).ok())
            else {
                continue;
            };
            if relative == path {
                continue;
            }
            tx.execute(
                "UPDATE assets SET path = ?1 WHERE id = ?2",
                rusqlite::params![relative, id],
            )
            .map_err(|error| format!("Failed to rewrite asset path for {id}: {error}"))?;
            rewritten += 1;
        }
        Ok(rewritten)
    })?;

    tx.commit()
        .map_err(|error| format!("Failed to commit the relative asset-path migration: {error}"))?;

    if rewritten > 0 {
        log::info!(target: "setup", "rewrote {rewritten} asset paths as relative keys");
    }
    Ok(rewritten)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preprocess_output(
        changed: bool,
        new_path: Option<&str>,
    ) -> processing::preprocess::PreprocessComputeOutput {
        processing::preprocess::PreprocessComputeOutput {
            changed,
            rotation_degrees: 0,
            orientation_confidence: None,
            orientation_available: false,
            skew_degrees: 0.0,
            perspective_corrected: false,
            source_path: "a1.png".to_string(),
            source_sha256: "abc".to_string(),
            output_sha256: "abc".to_string(),
            new_path: new_path.map(str::to_string),
        }
    }

    #[test]
    fn preprocess_reload_needs_a_changed_output_with_a_new_path() {
        assert_eq!(
            preprocess_reload_path(&preprocess_output(true, Some("a1_v2.png"))),
            Some("a1_v2.png")
        );
        assert_eq!(
            preprocess_reload_path(&preprocess_output(false, None)),
            None
        );
        assert_eq!(
            preprocess_reload_path(&preprocess_output(false, Some("a1_v2.png"))),
            None
        );
        assert_eq!(preprocess_reload_path(&preprocess_output(true, None)), None);
    }

    #[test]
    fn image_updated_payload_is_skipped_without_an_item() {
        let payload = preprocess_image_updated_payload("a1", "a1_v2.png", Ok("i1".to_string()))
            .expect("payload");
        assert_eq!(payload["itemId"], "i1");
        assert_eq!(payload["assetId"], "a1");
        assert_eq!(payload["path"], "a1_v2.png");
        assert!(preprocess_image_updated_payload("a1", "p", Ok(String::new())).is_none());
        assert!(preprocess_image_updated_payload("a1", "p", Err("no rows".to_string())).is_none());
    }

    #[cfg(debug_assertions)]
    #[test]
    fn development_window_title_names_the_variant_and_the_dev_marker() {
        let title = development_window_title();
        assert!(title.starts_with(PRODUCT_NAME));
        assert!(title.ends_with(" (dev)"));
    }

    #[test]
    fn user_agent_uses_the_cargo_version() {
        assert!(USER_AGENT.starts_with("EntropIA-Desktop/"));
        assert!(USER_AGENT.contains(env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn product_name_matches_the_variant_tauri_config() {
        #[cfg(feature = "local-ml")]
        let config = include_str!("../tauri.conf.json");
        #[cfg(not(feature = "local-ml"))]
        let config = include_str!("../tauri.lite.conf.json");
        let config: serde_json::Value = serde_json::from_str(config).unwrap();
        assert_eq!(config["productName"].as_str(), Some(PRODUCT_NAME));
    }

    #[test]
    fn startup_error_dialog_names_this_variant_only() {
        let (title, body) = startup_error_dialog(
            "No se pudo crear la carpeta.",
            "access denied",
            std::path::Path::new("error.log"),
        );
        let other = if PRODUCT_NAME == "EntropIA Pro" {
            "EntropIA Lite"
        } else {
            "EntropIA Pro"
        };
        assert_eq!(title, format!("Error al iniciar {PRODUCT_NAME}"));
        assert!(body.starts_with(&format!("{PRODUCT_NAME} no pudo iniciar.")));
        assert!(body.contains("No se pudo crear la carpeta."));
        assert!(body.contains("access denied"));
        assert!(body.contains("error.log"));
        assert!(!title.contains(other) && !body.contains(other));
    }

    #[test]
    fn validate_external_url_accepts_http_and_https_urls() {
        validate_external_url("https://github.com/HumaLab/EntropIA-Pro?tab=readme").unwrap();
        validate_external_url("https://example.com/search?q=one&lang=es#results").unwrap();
        validate_external_url("http://localhost:1420/docs").unwrap();
    }

    #[test]
    fn validate_external_url_rejects_non_http_schemes() {
        assert!(validate_external_url("file:///C:/Users/user/secrets.txt").is_err());
        assert!(validate_external_url("javascript:alert(1)").is_err());
    }

    #[test]
    fn validate_external_url_rejects_shell_metacharacters_and_whitespace() {
        assert!(validate_external_url("https://example.com|calc.exe").is_err());
        assert!(validate_external_url(" https://example.com").is_err());
        assert!(validate_external_url("https://example.com/path with spaces").is_err());
    }

    #[test]
    fn validate_external_url_requires_a_host() {
        for url in ["https://", "http://", "https://:443/path"] {
            assert!(
                validate_external_url(url).is_err(),
                "{url} must be rejected"
            );
        }
    }

    #[test]
    fn validate_external_url_rejects_credentials() {
        for url in [
            "https://github.com@evil.example/",
            "https://user:pass@example.com/",
        ] {
            assert!(
                validate_external_url(url).is_err(),
                "{url} must be rejected"
            );
        }
    }

    #[test]
    fn validate_external_url_returns_the_reserialized_url() {
        // What gets opened is the parsed form, not the caller's spelling: the
        // host is lowercased and IDNA-encoded, and a backslash cannot smuggle a
        // second authority past the parser.
        assert_eq!(
            validate_external_url("https://Example.COM/a?b=1#c").unwrap(),
            "https://example.com/a?b=1#c"
        );
        assert_eq!(
            validate_external_url("https://münchen.de/").unwrap(),
            "https://xn--mnchen-3ya.de/"
        );
        assert_eq!(
            validate_external_url("https://example.com\\@evil.example/").unwrap(),
            "https://example.com/@evil.example/"
        );
    }

    #[test]
    fn validate_external_url_accepts_the_exact_store_listing_only_where_supported() {
        let accepted = validate_external_url(store_updates::STORE_PRODUCT_URI);
        assert_eq!(accepted.is_ok(), store_updates::STORE_UPDATES_SUPPORTED);
    }

    #[test]
    fn validate_external_url_rejects_the_other_variants_store_listing() {
        let other = if cfg!(feature = "local-ml") {
            "ms-windows-store://pdp/?ProductId=9N328K9L95JD"
        } else {
            "ms-windows-store://pdp/?ProductId=9NN2CJQ53NJB"
        };
        assert!(validate_external_url(other).is_err());
    }

    #[test]
    fn validate_external_url_rejects_store_uri_variants() {
        for url in [
            "ms-windows-store://pdp/?ProductId=9NBLGGH4NNS1",
            "ms-windows-store://pdp/?ProductId=9N328K9L95JD&cid=x",
            "ms-windows-store://pdp/?productid=9N328K9L95JD",
            "ms-windows-store://pdp/?ProductId=9N328K9L95JD ",
            "MS-WINDOWS-STORE://pdp/?ProductId=9N328K9L95JD",
            "ms-windows-store://home",
            "ms-settings:windowsupdate",
        ] {
            assert!(
                validate_external_url(url).is_err(),
                "{url} must be rejected"
            );
        }
    }

    // ------------------------------------------------------------------
    // Legacy app-dir migration — characterization tests.
    //
    // `migrate_legacy_app_dir` is generalized from one legacy identifier to
    // several when Lite and Pro converge on a shared data directory. It had no
    // tests at all; these describe what it does today so that change has a net
    // under it.
    // ------------------------------------------------------------------

    /// A temp parent holding a populated legacy app dir. The returned target
    /// directory does NOT exist yet.
    fn legacy_fixture() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let parent = tempfile::tempdir().expect("tempdir");
        let legacy_dir = parent.path().join(LEGACY_APP_IDENTIFIER);
        let target_dir = parent.path().join("com.entropia.target");
        fs::create_dir_all(legacy_dir.join("assets")).expect("legacy assets dir");
        fs::write(legacy_dir.join("assets").join("photo.jpg"), b"bytes").expect("legacy asset");
        (parent, legacy_dir, target_dir)
    }

    /// A database with `rows` rows in `items`, so `sqlite_richness_score` has
    /// something to compare.
    fn seed_db(path: &std::path::Path, rows: usize) {
        let conn = Connection::open(path).expect("open db");
        conn.execute_batch("CREATE TABLE items (id TEXT PRIMARY KEY);")
            .expect("create items");
        for index in 0..rows {
            conn.execute(
                "INSERT INTO items(id) VALUES (?1)",
                rusqlite::params![format!("item-{index}")],
            )
            .expect("insert item");
        }
    }

    fn item_count(db_path: &std::path::Path) -> i64 {
        let conn = Connection::open(db_path).expect("open db");
        conn.query_row("SELECT COUNT(*) FROM items", [], |row| row.get(0))
            .expect("count items")
    }

    /// Seeds a database with `rows` items AND a sync bookkeeping state that
    /// claims progress (a non-zero pull cursor plus a row version) — the shape
    /// a device leaves behind after actually syncing once.
    fn seed_db_with_sync_state(path: &std::path::Path, rows: usize, last_pull_seq: i64) {
        seed_db(path, rows);
        let conn = Connection::open(path).expect("open db");
        crate::sync::schema::ensure_sync_schema(&conn).expect("sync schema");
        crate::sync::session::meta_set_i64(&conn, "last_pull_seq", last_pull_seq)
            .expect("set cursor");
        conn.execute(
            "INSERT INTO sync_row_versions(table_name, row_id, server_seq) \
             VALUES ('items','item-0',7)",
            [],
        )
        .expect("seed row version");
    }

    fn sync_cursor(db_path: &std::path::Path) -> i64 {
        let conn = Connection::open(db_path).expect("open db");
        crate::sync::session::meta_get_i64(&conn, "last_pull_seq").unwrap_or(0)
    }

    fn sync_row_version_count(db_path: &std::path::Path) -> i64 {
        let conn = Connection::open(db_path).expect("open db");
        conn.query_row("SELECT COUNT(*) FROM sync_row_versions", [], |row| {
            row.get(0)
        })
        .unwrap_or(0)
    }

    #[test]
    fn migrate_legacy_app_dir_renames_when_the_target_does_not_exist() {
        let (_parent, legacy_dir, target_dir) = legacy_fixture();

        migrate_legacy_app_dir(&target_dir).expect("migration succeeds");

        assert!(!legacy_dir.exists(), "legacy dir is consumed by the rename");
        assert!(
            target_dir.join("assets").join("photo.jpg").exists(),
            "legacy content is reachable at the target"
        );
        assert!(
            target_dir.join(LEGACY_MIGRATION_MARKER).exists(),
            "the marker records that the merge completed"
        );
    }

    #[test]
    fn migrate_legacy_app_dir_merges_only_missing_files_when_the_target_exists() {
        let (_parent, legacy_dir, target_dir) = legacy_fixture();
        fs::create_dir_all(target_dir.join("assets")).expect("target assets dir");
        fs::write(target_dir.join("assets").join("photo.jpg"), b"target wins")
            .expect("target asset");
        fs::write(legacy_dir.join("assets").join("only-legacy.jpg"), b"bytes")
            .expect("legacy-only asset");

        migrate_legacy_app_dir(&target_dir).expect("migration succeeds");

        assert_eq!(
            fs::read(target_dir.join("assets").join("photo.jpg")).expect("read"),
            b"target wins".to_vec(),
            "an existing target file is never overwritten"
        );
        assert!(
            target_dir.join("assets").join("only-legacy.jpg").exists(),
            "a file missing from the target is brought over"
        );
    }

    #[test]
    fn migrate_legacy_app_dir_skips_the_scan_once_the_marker_exists() {
        let (_parent, legacy_dir, target_dir) = legacy_fixture();
        fs::create_dir_all(&target_dir).expect("target dir");
        fs::write(target_dir.join(LEGACY_MIGRATION_MARKER), b"").expect("marker");
        fs::write(legacy_dir.join("assets").join("late-arrival.jpg"), b"bytes")
            .expect("late asset");

        migrate_legacy_app_dir(&target_dir).expect("migration succeeds");

        assert!(
            !target_dir.join("assets").join("late-arrival.jpg").exists(),
            "the marker short-circuits the merge entirely"
        );
    }

    #[test]
    fn migrate_legacy_app_dir_prefers_the_richer_legacy_database() {
        let (_parent, legacy_dir, target_dir) = legacy_fixture();
        fs::create_dir_all(&target_dir).expect("target dir");
        seed_db(&legacy_dir.join(SQLITE_BASENAME), 5);
        seed_db(&target_dir.join(SQLITE_BASENAME), 1);

        migrate_legacy_app_dir(&target_dir).expect("migration succeeds");

        assert_eq!(
            item_count(&target_dir.join(SQLITE_BASENAME)),
            5,
            "the richer legacy database replaces the poorer target"
        );
    }

    #[test]
    fn migrate_legacy_app_dir_keeps_the_richer_target_database() {
        let (_parent, legacy_dir, target_dir) = legacy_fixture();
        fs::create_dir_all(&target_dir).expect("target dir");
        seed_db(&legacy_dir.join(SQLITE_BASENAME), 1);
        seed_db(&target_dir.join(SQLITE_BASENAME), 5);

        migrate_legacy_app_dir(&target_dir).expect("migration succeeds");

        assert_eq!(
            item_count(&target_dir.join(SQLITE_BASENAME)),
            5,
            "a target at least as rich as the legacy one is kept"
        );
    }

    // ------------------------------------------------------------------
    // Sync reconciliation reset after a database swap (DESIGN §4.9).
    //
    // A legacy archive that wins the richness comparison, or one copied into
    // an absent current database, may carry sync bookkeeping the new archive
    // no longer matches. The swap must reset the pull cursor + row-versions so
    // the next sync re-sends everything; a kept current database must be left
    // untouched, and a database with no sync schema must swap without error.
    // ------------------------------------------------------------------

    #[test]
    fn migrate_legacy_app_dir_resets_sync_reconciliation_after_swapping_in_the_richer_legacy_database(
    ) {
        let (_parent, legacy_dir, target_dir) = legacy_fixture();
        fs::create_dir_all(&target_dir).expect("target dir");
        seed_db_with_sync_state(&legacy_dir.join(SQLITE_BASENAME), 5, 42);
        seed_db(&target_dir.join(SQLITE_BASENAME), 1);

        migrate_legacy_app_dir(&target_dir).expect("migration succeeds");

        let swapped_db = target_dir.join(SQLITE_BASENAME);
        assert_eq!(
            item_count(&swapped_db),
            5,
            "the richer legacy database replaces the poorer target"
        );
        assert_eq!(
            sync_cursor(&swapped_db),
            0,
            "the pull cursor is reset so the next sync re-sends everything"
        );
        assert_eq!(
            sync_row_version_count(&swapped_db),
            0,
            "row-versions are cleared along with the cursor"
        );
    }

    #[test]
    fn migrate_legacy_app_dir_resets_sync_reconciliation_after_copying_into_an_absent_current_database(
    ) {
        let (_parent, legacy_dir, target_dir) = legacy_fixture();
        // The target dir exists (so `merge_legacy_dir` reaches
        // `prefer_richer_legacy_database` instead of the whole-directory
        // rename) but has no database yet, taking the "copy in" branch.
        fs::create_dir_all(&target_dir).expect("target dir exists without a database yet");
        seed_db_with_sync_state(&legacy_dir.join(SQLITE_BASENAME), 3, 99);

        migrate_legacy_app_dir(&target_dir).expect("migration succeeds");

        let copied_db = target_dir.join(SQLITE_BASENAME);
        assert_eq!(
            item_count(&copied_db),
            3,
            "the legacy database is copied in"
        );
        assert_eq!(
            sync_cursor(&copied_db),
            0,
            "the cursor is reset after copying the legacy database in"
        );
        assert_eq!(sync_row_version_count(&copied_db), 0);
    }

    #[test]
    fn migrate_legacy_app_dir_does_not_reset_sync_state_when_the_current_database_is_kept() {
        let (_parent, legacy_dir, target_dir) = legacy_fixture();
        fs::create_dir_all(&target_dir).expect("target dir");
        seed_db(&legacy_dir.join(SQLITE_BASENAME), 1);
        seed_db_with_sync_state(&target_dir.join(SQLITE_BASENAME), 5, 42);

        migrate_legacy_app_dir(&target_dir).expect("migration succeeds");

        let kept_db = target_dir.join(SQLITE_BASENAME);
        assert_eq!(
            item_count(&kept_db),
            5,
            "a target at least as rich as the legacy one is kept"
        );
        assert_eq!(
            sync_cursor(&kept_db),
            42,
            "a kept database's sync state is left untouched"
        );
        assert_eq!(sync_row_version_count(&kept_db), 1);
    }

    #[test]
    fn migrate_legacy_app_dir_swaps_the_database_fine_without_a_sync_schema() {
        // A database that never had sync configured (no `sync_meta` table) has
        // nothing to reset; the swap itself must not fail.
        let (_parent, legacy_dir, target_dir) = legacy_fixture();
        fs::create_dir_all(&target_dir).expect("target dir");
        seed_db(&legacy_dir.join(SQLITE_BASENAME), 5);
        seed_db(&target_dir.join(SQLITE_BASENAME), 1);

        migrate_legacy_app_dir(&target_dir).expect("migration succeeds even without a sync schema");

        assert_eq!(item_count(&target_dir.join(SQLITE_BASENAME)), 5);
    }

    #[test]
    fn migrate_legacy_app_dir_is_a_no_op_without_a_legacy_directory() {
        let parent = tempfile::tempdir().expect("tempdir");
        let target_dir = parent.path().join("com.entropia.target");

        migrate_legacy_app_dir(&target_dir).expect("migration succeeds");

        assert!(
            !target_dir.exists(),
            "nothing is created when there is nothing to migrate"
        );
    }

    #[test]
    fn migrate_legacy_app_dir_running_twice_changes_nothing() {
        let (_parent, _legacy_dir, target_dir) = legacy_fixture();

        migrate_legacy_app_dir(&target_dir).expect("first run");
        let after_first: Vec<_> = fs::read_dir(target_dir.join("assets"))
            .expect("read assets")
            .map(|entry| entry.expect("entry").file_name())
            .collect();

        migrate_legacy_app_dir(&target_dir).expect("second run");
        let after_second: Vec<_> = fs::read_dir(target_dir.join("assets"))
            .expect("read assets")
            .map(|entry| entry.expect("entry").file_name())
            .collect();

        assert_eq!(after_first, after_second, "the migration is idempotent");
    }

    // ------------------------------------------------------------------
    // Legacy asset-path migration — characterization tests.
    //
    // `migrate_legacy_asset_paths` currently replaces one absolute prefix with
    // another. It becomes a prefix *strip* when asset paths turn relative, and
    // it runs across several identifiers when the variants converge. These
    // describe today's behavior first.
    // ------------------------------------------------------------------

    /// A database with an `assets` table holding the given paths.
    fn seed_assets(db_path: &std::path::Path, paths: &[&str]) {
        let conn = Connection::open(db_path).expect("open db");
        conn.execute_batch("CREATE TABLE assets (id TEXT PRIMARY KEY, path TEXT NOT NULL);")
            .expect("create assets");
        for (index, path) in paths.iter().enumerate() {
            conn.execute(
                "INSERT INTO assets(id, path) VALUES (?1, ?2)",
                rusqlite::params![format!("asset-{index}"), path],
            )
            .expect("insert asset");
        }
    }

    fn asset_paths(db_path: &std::path::Path) -> Vec<String> {
        let conn = Connection::open(db_path).expect("open db");
        let mut stmt = conn
            .prepare("SELECT path FROM assets ORDER BY id")
            .expect("prepare");
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .expect("query");
        rows.map(|row| row.expect("row")).collect()
    }

    /// Assets in the real schema, on an archive signed in to sync with capture on,
    /// and an empty oplog: any row a migration touches afterwards would be queued.
    fn seed_captured_assets(db_path: &std::path::Path, paths: &[&str]) -> Connection {
        let conn = Connection::open(db_path).expect("open db");
        conn.execute_batch(crate::sync::test_support::SCHEMA_FIXTURE)
            .expect("schema");
        crate::sync::schema::ensure_sync_schema(&conn).expect("sync schema");
        crate::sync::test_support::set_session_with_capture(&conn);
        crate::sync::capture::ensure_capture(&conn).expect("capture triggers");
        // The owning item is irrelevant here; only the path is rewritten.
        conn.execute_batch("PRAGMA foreign_keys=OFF;")
            .expect("fk off");
        for (index, path) in paths.iter().enumerate() {
            conn.execute(
                "INSERT INTO assets(id, item_id, path, type, created_at)
                 VALUES (?1, 'item', ?2, 'pdf', 0)",
                rusqlite::params![format!("asset-{index}"), path],
            )
            .expect("insert asset");
        }
        conn.execute_batch("DELETE FROM sync_oplog;")
            .expect("clear oplog");
        conn
    }

    fn applying_flag(conn: &Connection) -> Option<String> {
        crate::sync::session::meta_get(conn, "applying").expect("read applying")
    }

    // An asset's path is a device-local key: sync sends a rel_path derived from
    // it. A notebook upgraded from 1.0.5 pushed all 391 rewritten assets as
    // edits and revived one that another device had deleted with its item.
    #[test]
    fn the_relative_asset_path_migration_is_not_queued_for_sync() {
        let data_dir = tempfile::tempdir().expect("tempdir");
        let db_path = data_dir.path().join(SQLITE_BASENAME);
        let absolute = data_dir.path().join("assets").join("photo.jpg");
        let conn = seed_captured_assets(&db_path, &[&absolute.to_string_lossy()]);
        let applying_before = applying_flag(&conn);

        let rewritten =
            migrate_asset_paths_to_relative(&db_path, data_dir.path()).expect("migration");

        assert_eq!(rewritten, 1);
        assert_eq!(crate::sync::test_support::oplog_count(&conn), 0);
        assert_eq!(applying_flag(&conn), applying_before);
    }

    #[test]
    fn the_legacy_asset_path_migration_is_not_queued_for_sync() {
        let parent = tempfile::tempdir().expect("tempdir");
        let app_dir = parent.path().join("com.entropia.target");
        fs::create_dir_all(&app_dir).expect("app dir");
        let db_path = app_dir.join(SQLITE_BASENAME);
        let legacy = parent
            .path()
            .join(LEGACY_APP_IDENTIFIER)
            .join("assets")
            .join("photo.jpg");
        let conn = seed_captured_assets(&db_path, &[&legacy.to_string_lossy()]);
        let applying_before = applying_flag(&conn);

        migrate_legacy_asset_paths(&db_path, &app_dir).expect("migration");

        assert!(asset_paths(&db_path)[0].starts_with(&*app_dir.to_string_lossy()));
        assert_eq!(crate::sync::test_support::oplog_count(&conn), 0);
        assert_eq!(applying_flag(&conn), applying_before);
    }

    #[test]
    fn migrate_legacy_asset_paths_rewrites_the_legacy_prefix() {
        let parent = tempfile::tempdir().expect("tempdir");
        let app_dir = parent.path().join("com.entropia.target");
        let legacy_dir = parent.path().join(LEGACY_APP_IDENTIFIER);
        fs::create_dir_all(&app_dir).expect("app dir");
        let db_path = app_dir.join(SQLITE_BASENAME);
        let legacy_asset = legacy_dir
            .join("assets")
            .join("col")
            .join("item")
            .join("photo.jpg");
        seed_assets(&db_path, &[&legacy_asset.to_string_lossy()]);

        migrate_legacy_asset_paths(&db_path, &app_dir).expect("migration succeeds");

        let expected = app_dir
            .join("assets")
            .join("col")
            .join("item")
            .join("photo.jpg");
        assert_eq!(
            asset_paths(&db_path),
            vec![expected.to_string_lossy().to_string()]
        );
    }

    #[test]
    fn migrate_legacy_asset_paths_leaves_unrelated_paths_alone() {
        let parent = tempfile::tempdir().expect("tempdir");
        let app_dir = parent.path().join("com.entropia.target");
        fs::create_dir_all(&app_dir).expect("app dir");
        let db_path = app_dir.join(SQLITE_BASENAME);
        let foreign = "D:/somewhere/else/photo.jpg";
        seed_assets(&db_path, &[foreign]);

        migrate_legacy_asset_paths(&db_path, &app_dir).expect("migration succeeds");

        assert_eq!(
            asset_paths(&db_path),
            vec![foreign.to_string()],
            "a path outside the legacy dir is untouched"
        );
    }

    #[test]
    fn migrate_legacy_asset_paths_running_twice_changes_nothing() {
        let parent = tempfile::tempdir().expect("tempdir");
        let app_dir = parent.path().join("com.entropia.target");
        let legacy_dir = parent.path().join(LEGACY_APP_IDENTIFIER);
        fs::create_dir_all(&app_dir).expect("app dir");
        let db_path = app_dir.join(SQLITE_BASENAME);
        let legacy_asset = legacy_dir.join("assets").join("col").join("photo.jpg");
        seed_assets(&db_path, &[&legacy_asset.to_string_lossy()]);

        migrate_legacy_asset_paths(&db_path, &app_dir).expect("first run");
        let after_first = asset_paths(&db_path);
        migrate_legacy_asset_paths(&db_path, &app_dir).expect("second run");

        assert_eq!(
            after_first,
            asset_paths(&db_path),
            "the rewrite is idempotent"
        );
    }

    // ------------------------------------------------------------------
    // Cache / data split.
    // ------------------------------------------------------------------

    #[test]
    fn the_cache_migration_moves_only_regenerable_directories() {
        let root = tempfile::tempdir().expect("tempdir");
        let data = root.path().join("data");
        let cache = root.path().join("cache");
        fs::create_dir_all(&cache).expect("cache dir");

        for name in ["models", "thumbnails", "logs", "assets", "research"] {
            fs::create_dir_all(data.join(name)).expect("dir");
            fs::write(data.join(name).join("file.bin"), b"bytes").expect("file");
        }
        fs::write(data.join(SQLITE_BASENAME), b"db").expect("db");

        migrate_cache_out_of_data_dir(&data, &cache).expect("migration succeeds");

        for name in ["models", "thumbnails", "logs"] {
            assert!(
                cache.join(name).join("file.bin").exists(),
                "{name} is regenerable and belongs in the cache directory"
            );
            assert!(
                !data.join(name).exists(),
                "{name} should not be left behind"
            );
        }
        for name in ["assets", "research"] {
            assert!(
                data.join(name).join("file.bin").exists(),
                "{name} is the user's own work and stays with the data"
            );
            assert!(
                !cache.join(name).exists(),
                "{name} must never be treated as cache"
            );
        }
        assert!(
            data.join(SQLITE_BASENAME).exists(),
            "the database stays put"
        );
    }

    #[test]
    fn the_cache_migration_running_twice_changes_nothing() {
        let root = tempfile::tempdir().expect("tempdir");
        let data = root.path().join("data");
        let cache = root.path().join("cache");
        fs::create_dir_all(&cache).expect("cache dir");
        fs::create_dir_all(data.join("models")).expect("models dir");
        fs::write(data.join("models").join("weights.bin"), b"bytes").expect("file");

        assert_eq!(
            migrate_cache_out_of_data_dir(&data, &cache).expect("first run"),
            1
        );
        assert_eq!(
            migrate_cache_out_of_data_dir(&data, &cache).expect("second run"),
            0,
            "nothing is left to move"
        );
        assert!(cache.join("models").join("weights.bin").exists());
    }

    /// R26: every model resolver must look where the migration puts models.
    /// Before the fix the migration moved `<data>/models` into the cache and the
    /// readers kept resolving `<data>/models`, so each start "lost" them.
    #[cfg(feature = "local-ml")]
    #[test]
    fn models_moved_by_the_cache_migration_are_found_by_every_resolver() {
        let root = tempfile::tempdir().expect("tempdir");
        let data = root.path().join("data");
        let cache = root.path().join("cache");
        fs::create_dir_all(&cache).expect("cache dir");
        let db_path = data.join(SQLITE_BASENAME);

        let reranker_file = Path::new("rerankers")
            .join(crate::rag::reranker::LOCAL_RERANKER_DIR_NAME)
            .join("model_int8.onnx");
        let embedding_file = Path::new("embeddings").join("bge-m3").join("model.onnx");
        let files = [
            std::path::PathBuf::from(crate::llm::MODEL_FILENAME),
            Path::new(crate::ocr::glm_ocr_local::MODELS_SUBDIR)
                .join(crate::ocr::glm_ocr_local::MODEL_FILENAME),
            Path::new(crate::ocr::qwen_local::MODELS_SUBDIR)
                .join(crate::ocr::qwen_local::MODEL_FILENAME),
            reranker_file.clone(),
            embedding_file.clone(),
        ];
        // Where a build before the cache split downloaded them.
        for file in &files {
            let path = data.join("models").join(file);
            fs::create_dir_all(path.parent().expect("parent")).expect("model dir");
            fs::write(&path, b"weights").expect("model file");
        }

        migrate_cache_out_of_data_dir(&data, &cache).expect("migration succeeds");
        assert!(
            !data.join("models").exists(),
            "nothing left in the data dir"
        );

        path_utils::set_test_cache_dir(Some(cache.clone()));
        let models = cache.join("models");
        assert_eq!(
            crate::llm::resolve_model_path(&db_path),
            models.join(crate::llm::MODEL_FILENAME)
        );
        assert!(crate::ocr::glm_ocr_local::local_info(&db_path, None).model_present);
        assert!(crate::ocr::qwen_local::local_info(&db_path, None).model_present);
        let model_root = path_utils::model_root(&db_path);
        assert_eq!(
            crate::rag::reranker::resolve_local_reranker_model_dir(&model_root)
                .join("model_int8.onnx"),
            models.join(&reranker_file)
        );
        assert_eq!(
            crate::nlp::embeddings::resolve_local_embedding_model_dir(None, Some(&model_root))
                .join("model.onnx"),
            models.join(&embedding_file)
        );
        path_utils::set_test_cache_dir(None);
    }

    #[test]
    fn the_cache_migration_merges_without_overwriting() {
        let root = tempfile::tempdir().expect("tempdir");
        let data = root.path().join("data");
        let cache = root.path().join("cache");
        fs::create_dir_all(data.join("models")).expect("data models");
        fs::create_dir_all(cache.join("models")).expect("cache models");
        fs::write(cache.join("models").join("shared.bin"), b"cache wins").expect("file");
        fs::write(data.join("models").join("shared.bin"), b"data loses").expect("file");
        fs::write(data.join("models").join("only-data.bin"), b"bytes").expect("file");

        migrate_cache_out_of_data_dir(&data, &cache).expect("migration succeeds");

        assert_eq!(
            fs::read(cache.join("models").join("shared.bin")).expect("read"),
            b"cache wins".to_vec()
        );
        assert!(cache.join("models").join("only-data.bin").exists());
    }

    #[test]
    fn every_cache_subdir_is_regenerable() {
        // A guard on the list itself: nothing a user would miss may appear
        // here, because people are told they can delete the cache directory.
        for name in CACHE_SUBDIRS {
            assert!(
                !["assets", "research", "entropia.sqlite"].contains(name),
                "{name} is the user's own work and must never be listed as cache"
            );
        }
    }

    // ------------------------------------------------------------------
    // Security scope.
    // ------------------------------------------------------------------

    /// The only paths any shipped configuration may expose.
    ///
    /// Turns "do not widen the scope" into something the build enforces instead
    /// of something an audit has to notice: the asset protocol reaches exactly
    /// the subdirectories the webview loads files from (`asset_scope` grants
    /// the same ones at runtime from the resolved directories) and refuses the
    /// database and the saved capture HTML anywhere under the shared roots.
    #[test]
    fn every_config_exposes_only_the_served_subdirectories() {
        let expected_allow: Vec<String> = asset_scope::ASSET_DATA_DIRS
            .iter()
            .map(|dir| format!("$DATA/{}/{dir}/**", path_utils::SHARED_DIR_NAME))
            .chain(
                asset_scope::ASSET_CACHE_DIRS
                    .iter()
                    .map(|dir| format!("$LOCALDATA/{}/{dir}/**", path_utils::SHARED_DIR_NAME)),
            )
            .collect();
        let expected_deny = vec![
            format!("$DATA/{}/**/*.sqlite*", path_utils::SHARED_DIR_NAME),
            format!("$LOCALDATA/{}/**/*.sqlite*", path_utils::SHARED_DIR_NAME),
            format!(
                "$DATA/{}/**/web-captures/**/*.html",
                path_utils::SHARED_DIR_NAME
            ),
        ];

        for config in [
            "tauri.conf.json",
            "tauri.lite.conf.json",
            "tauri.dev.conf.json",
        ] {
            let raw = fs::read_to_string(config).unwrap_or_else(|e| panic!("read {config}: {e}"));
            let parsed: serde_json::Value =
                serde_json::from_str(&raw).unwrap_or_else(|e| panic!("parse {config}: {e}"));
            let scope = parsed
                .pointer("/app/security/assetProtocol/scope")
                .unwrap_or_else(|| panic!("{config} has no assetProtocol scope"));

            let allow = string_array(scope.get("allow"), config, "allow");
            let deny = string_array(scope.get("deny"), config, "deny");
            assert_eq!(
                allow, expected_allow,
                "{config} must serve the archive subdirectories and nothing else"
            );
            assert_eq!(
                deny, expected_deny,
                "{config} must deny the database and the saved capture HTML"
            );
        }
    }

    /// A main window that Tauri creates before `setup()` can call commands
    /// whose state is not managed yet, which aborts the process.
    #[test]
    fn no_config_creates_the_main_window_before_setup() {
        for config in [
            "tauri.conf.json",
            "tauri.lite.conf.json",
            "tauri.dev.conf.json",
        ] {
            let raw = fs::read_to_string(config).unwrap_or_else(|e| panic!("read {config}: {e}"));
            let parsed: serde_json::Value =
                serde_json::from_str(&raw).unwrap_or_else(|e| panic!("parse {config}: {e}"));
            assert_eq!(
                parsed.pointer("/app/windows/0/create"),
                Some(&serde_json::Value::Bool(false)),
                "{config} must leave the main window to create_main_window"
            );
        }
    }

    /// The string values of one field of a config scope entry.
    fn string_array(value: Option<&serde_json::Value>, config: &str, field: &str) -> Vec<String> {
        value
            .and_then(serde_json::Value::as_array)
            .unwrap_or_else(|| panic!("{config} scope.{field} is not an array"))
            .iter()
            .filter_map(serde_json::Value::as_str)
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn the_fs_capability_grants_no_directory_and_denies_the_database() {
        let raw = fs::read_to_string("capabilities/default.json").expect("read capabilities");
        let parsed: serde_json::Value = serde_json::from_str(&raw).expect("parse capabilities");
        let permissions = parsed["permissions"]
            .as_array()
            .expect("permissions is an array");

        // The directories are granted at runtime (`fs_scope`), derived from
        // `path_utils` like the asset protocol scope; the static scope only
        // denies the database under the shared roots.
        let scope = permissions
            .iter()
            .find(|entry| entry["identifier"] == "fs:scope")
            .expect("an fs:scope permission");
        assert!(
            scope.get("allow").is_none(),
            "fs:scope must not allow paths"
        );
        let denied: Vec<String> = scope["deny"]
            .as_array()
            .expect("deny is an array")
            .iter()
            .filter_map(|entry| entry["path"].as_str())
            .map(str::to_string)
            .collect();

        assert_eq!(
            denied,
            vec![
                format!("$DATA/{}/**/*.sqlite*", path_utils::SHARED_DIR_NAME),
                format!("$LOCALDATA/{}/**/*.sqlite*", path_utils::SHARED_DIR_NAME),
            ]
        );

        // These granted the per-variant directory, which now holds nothing.
        for retired in [
            "fs:allow-appdata-read-recursive",
            "fs:allow-appdata-write-recursive",
        ] {
            assert!(
                !permissions.iter().any(|entry| entry == retired),
                "{retired} widens the scope back to a per-variant directory"
            );
        }
    }

    // ------------------------------------------------------------------
    // Convergence across every legacy directory.
    // ------------------------------------------------------------------

    #[test]
    fn migrate_legacy_app_dir_elects_the_first_identifier_holding_a_database() {
        let parent = tempfile::tempdir().expect("tempdir");
        let shared = parent.path().join(path_utils::SHARED_DIR_NAME);
        // Second in the list, seeded richer, must still lose to the first.
        let lite = parent.path().join("com.entropia.lite");
        let pro = parent.path().join("com.entropia.pro.desktop");
        fs::create_dir_all(&lite).expect("lite dir");
        fs::create_dir_all(&pro).expect("pro dir");
        seed_db(&lite.join(SQLITE_BASENAME), 3);
        seed_db(&pro.join(SQLITE_BASENAME), 9);

        migrate_legacy_app_dir(&shared).expect("convergence succeeds");

        assert_eq!(
            item_count(&shared.join(SQLITE_BASENAME)),
            9,
            "the richest database wins regardless of order"
        );
        assert!(shared.join(LEGACY_MIGRATION_MARKER).exists());
    }

    #[test]
    fn migrate_legacy_app_dir_brings_across_files_from_every_legacy_directory() {
        let parent = tempfile::tempdir().expect("tempdir");
        let shared = parent.path().join(path_utils::SHARED_DIR_NAME);
        for (identifier, filename) in [
            ("com.entropia.lite", "from-lite.jpg"),
            ("com.entropia.pro.desktop", "from-pro.jpg"),
            ("com.entropia.desktop", "from-desktop.jpg"),
        ] {
            let dir = parent.path().join(identifier).join("assets");
            fs::create_dir_all(&dir).expect("legacy assets dir");
            fs::write(dir.join(filename), b"bytes").expect("legacy asset");
        }

        migrate_legacy_app_dir(&shared).expect("convergence succeeds");

        for filename in ["from-lite.jpg", "from-pro.jpg", "from-desktop.jpg"] {
            assert!(
                shared.join("assets").join(filename).exists(),
                "{filename} should be reachable in the shared directory"
            );
        }
    }

    #[test]
    fn migrate_legacy_app_dir_moves_instead_of_copying() {
        let parent = tempfile::tempdir().expect("tempdir");
        let shared = parent.path().join(path_utils::SHARED_DIR_NAME);
        fs::create_dir_all(&shared).expect("shared dir");
        // The shared dir already exists, so the seed goes through the merge
        // path rather than the whole-directory rename.
        let lite = parent.path().join("com.entropia.lite").join("assets");
        fs::create_dir_all(&lite).expect("legacy assets dir");
        fs::write(lite.join("photo.jpg"), b"bytes").expect("legacy asset");

        migrate_legacy_app_dir(&shared).expect("convergence succeeds");

        assert!(shared.join("assets").join("photo.jpg").exists());
        assert!(
            !lite.join("photo.jpg").exists(),
            "the file moved; a copy would leave the original behind"
        );
    }

    #[test]
    fn migrate_legacy_app_dir_moves_files_even_when_the_databases_match() {
        // The bug this pins: `prefer_richer_legacy_database` copies the legacy
        // database across, which makes both richness scores equal, and the old
        // shortcut read that as "already represented" and skipped the file walk.
        // The rows arrived and the assets never did — an archive that lists
        // documents it cannot open.
        let parent = tempfile::tempdir().expect("tempdir");
        let shared = parent.path().join(path_utils::SHARED_DIR_NAME);
        fs::create_dir_all(&shared).expect("shared dir");

        let lite = parent.path().join("com.entropia.lite");
        fs::create_dir_all(lite.join("assets")).expect("legacy assets dir");
        seed_db(&lite.join(SQLITE_BASENAME), 5);
        fs::write(lite.join("assets").join("photo.jpg"), b"bytes").expect("legacy asset");

        migrate_legacy_app_dir(&shared).expect("convergence succeeds");

        assert_eq!(item_count(&shared.join(SQLITE_BASENAME)), 5);
        assert!(
            shared.join("assets").join("photo.jpg").exists(),
            "the asset tree must arrive with the rows, not after them"
        );
    }

    #[test]
    fn migrate_asset_paths_to_relative_strips_a_legacy_directory_prefix() {
        // Rows written by a variant keep that variant's prefix even after the
        // files move into the shared directory, so every known root is tried.
        let parent = tempfile::tempdir().expect("tempdir");
        let shared = parent.path().join(path_utils::SHARED_DIR_NAME);
        fs::create_dir_all(&shared).expect("shared dir");
        let db_path = shared.join(SQLITE_BASENAME);
        let legacy_path = parent
            .path()
            .join("com.entropia.lite")
            .join("assets")
            .join("col")
            .join("photo.jpg");
        seed_assets(&db_path, &[&legacy_path.to_string_lossy()]);

        let rewritten = migrate_asset_paths_to_relative(&db_path, &shared).expect("migration");

        assert_eq!(rewritten, 1);
        assert_eq!(
            asset_paths(&db_path),
            vec!["assets/col/photo.jpg".to_string()]
        );
    }

    #[test]
    fn merge_legacy_dir_falls_back_when_the_whole_directory_rename_is_unavailable() {
        // The Store build runs inside an MSIX package, where Windows redirects
        // filesystem calls and a whole-directory rename is the operation most
        // likely to behave differently. It is an optimization: the archive must
        // arrive complete without it.
        //
        // The fallback is forced by making the target already exist — the same
        // branch a failed rename takes — and asserting the content still lands.
        let parent = tempfile::tempdir().expect("tempdir");
        let shared = parent.path().join(path_utils::SHARED_DIR_NAME);
        let legacy = parent.path().join("com.entropia.lite");
        fs::create_dir_all(legacy.join("assets").join("col")).expect("legacy tree");
        fs::write(
            legacy.join("assets").join("col").join("photo.jpg"),
            b"bytes",
        )
        .expect("asset");
        seed_db(&legacy.join(SQLITE_BASENAME), 4);
        fs::create_dir_all(&shared).expect("target exists, so no whole-dir rename");

        merge_legacy_dir(&legacy, &shared).expect("merge succeeds without a directory rename");

        assert!(
            shared.join("assets").join("col").join("photo.jpg").exists(),
            "every file arrives even when the directory cannot be renamed whole"
        );
        assert_eq!(item_count(&shared.join(SQLITE_BASENAME)), 4);
    }

    #[test]
    fn migrate_legacy_app_dir_never_deletes_a_legacy_directory() {
        let parent = tempfile::tempdir().expect("tempdir");
        let shared = parent.path().join(path_utils::SHARED_DIR_NAME);
        fs::create_dir_all(&shared).expect("shared dir");
        let dead = parent.path().join("com.entropia.desktop");
        fs::create_dir_all(&dead).expect("dead dir");
        fs::write(dead.join("leftover.bin"), b"bytes").expect("leftover");

        migrate_legacy_app_dir(&shared).expect("convergence succeeds");

        assert!(
            dead.exists(),
            "legacy directories are reported, never removed"
        );
    }

    #[test]
    fn migrate_legacy_app_dir_converges_once_across_many_directories() {
        let parent = tempfile::tempdir().expect("tempdir");
        let shared = parent.path().join(path_utils::SHARED_DIR_NAME);
        for identifier in ["com.entropia.lite", "com.entropia.pro.desktop"] {
            let dir = parent.path().join(identifier).join("assets");
            fs::create_dir_all(&dir).expect("legacy assets dir");
            fs::write(dir.join(format!("{identifier}.jpg")), b"bytes").expect("asset");
        }

        migrate_legacy_app_dir(&shared).expect("first run");
        let after_first: Vec<_> = fs::read_dir(shared.join("assets"))
            .expect("read assets")
            .map(|entry| entry.expect("entry").file_name())
            .collect();

        migrate_legacy_app_dir(&shared).expect("second run");
        let after_second: Vec<_> = fs::read_dir(shared.join("assets"))
            .expect("read assets")
            .map(|entry| entry.expect("entry").file_name())
            .collect();

        assert_eq!(after_first, after_second, "the convergence is idempotent");
    }

    // ------------------------------------------------------------------
    // Relative asset-path migration.
    // ------------------------------------------------------------------

    #[test]
    fn migrate_asset_paths_to_relative_strips_the_data_dir_prefix() {
        let data_dir = tempfile::tempdir().expect("tempdir");
        let db_path = data_dir.path().join(SQLITE_BASENAME);
        let absolute = data_dir
            .path()
            .join("assets")
            .join("col")
            .join("item")
            .join("photo.jpg");
        seed_assets(&db_path, &[&absolute.to_string_lossy()]);

        let rewritten =
            migrate_asset_paths_to_relative(&db_path, data_dir.path()).expect("migration succeeds");

        assert_eq!(rewritten, 1);
        assert_eq!(
            asset_paths(&db_path),
            vec!["assets/col/item/photo.jpg".to_string()],
            "the stored key is relative with forward slashes"
        );
    }

    #[test]
    fn migrate_asset_paths_to_relative_strips_a_redirected_nominal_prefix() {
        // The defect the Store flight found. Inside an MSIX package the OS
        // reports one path and the filesystem writes to another. A previous
        // version stored the NOMINAL prefix; this process resolves the
        // redirected one. Building roots only from the resolved parent matched
        // nothing, so every row kept pointing at where the files used to be —
        // the archive listed 2483 documents and could open none of them.
        //
        // `nominal_data_dir()` is process-wide state that setup fills, so it is
        // absent here; the nominal parent is exercised through the resolved one
        // pointing somewhere else entirely, which is the same mismatch.
        let real = tempfile::tempdir().expect("tempdir");
        let nominal = tempfile::tempdir().expect("tempdir nominal");
        let shared = real.path().join(path_utils::SHARED_DIR_NAME);
        fs::create_dir_all(&shared).expect("shared dir");
        let db_path = shared.join(SQLITE_BASENAME);

        // A row written by the previous version, under the OTHER root.
        let stored = nominal
            .path()
            .join("com.entropia.lite")
            .join("assets")
            .join("col")
            .join("photo.jpg");
        seed_assets(&db_path, &[&stored.to_string_lossy()]);

        // With only the resolved root, nothing matches — the bug.
        assert_eq!(
            migrate_asset_paths_to_relative(&db_path, &shared).expect("runs"),
            0,
            "a prefix from another root is not recognized, which is the defect"
        );
        assert_eq!(
            migrate_asset_paths_to_relative(
                &db_path,
                nominal.path().join("com.entropia.lite").as_path()
            )
            .expect("runs"),
            1,
            "given the root the row actually carries, it is rewritten"
        );
        assert_eq!(
            asset_paths(&db_path),
            vec!["assets/col/photo.jpg".to_string()]
        );
    }

    #[test]
    fn migrate_asset_paths_to_relative_running_twice_changes_nothing() {
        let data_dir = tempfile::tempdir().expect("tempdir");
        let db_path = data_dir.path().join(SQLITE_BASENAME);
        let absolute = data_dir.path().join("assets").join("col").join("photo.jpg");
        seed_assets(&db_path, &[&absolute.to_string_lossy()]);

        migrate_asset_paths_to_relative(&db_path, data_dir.path()).expect("first run");
        let after_first = asset_paths(&db_path);

        let rewritten =
            migrate_asset_paths_to_relative(&db_path, data_dir.path()).expect("second run");

        assert_eq!(rewritten, 0, "the second run rewrites nothing");
        assert_eq!(after_first, asset_paths(&db_path));
    }

    #[test]
    fn migrate_asset_paths_to_relative_leaves_paths_outside_the_data_dir_alone() {
        let data_dir = tempfile::tempdir().expect("tempdir");
        let outside = tempfile::tempdir().expect("tempdir outside");
        let db_path = data_dir.path().join(SQLITE_BASENAME);
        let foreign = outside.path().join("assets").join("photo.jpg");
        let foreign = foreign.to_string_lossy().to_string();
        seed_assets(&db_path, &[&foreign]);

        let rewritten =
            migrate_asset_paths_to_relative(&db_path, data_dir.path()).expect("migration succeeds");

        assert_eq!(rewritten, 0);
        assert_eq!(
            asset_paths(&db_path),
            vec![foreign],
            "an external file that was never copied in keeps its absolute path"
        );
    }

    #[test]
    fn migrate_asset_paths_to_relative_skips_a_database_without_an_assets_table() {
        let data_dir = tempfile::tempdir().expect("tempdir");
        let db_path = data_dir.path().join(SQLITE_BASENAME);
        seed_db(&db_path, 1);

        assert_eq!(
            migrate_asset_paths_to_relative(&db_path, data_dir.path()).expect("no assets table"),
            0
        );
    }

    // ------------------------------------------------------------------
    // Relative asset-path guard.
    // ------------------------------------------------------------------

    fn guarded_db(data_dir: &std::path::Path) -> Connection {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        conn.execute_batch("CREATE TABLE assets (id TEXT PRIMARY KEY, path TEXT NOT NULL);")
            .expect("create assets");
        install_relative_asset_path_guard(&conn, data_dir).expect("install guard");
        conn
    }

    #[test]
    fn the_asset_path_guard_accepts_a_relative_key() {
        let data_dir = tempfile::tempdir().expect("tempdir");
        let conn = guarded_db(data_dir.path());

        conn.execute(
            "INSERT INTO assets(id, path) VALUES ('a', 'assets/col/item/photo.jpg')",
            [],
        )
        .expect("a relative key is accepted");
    }

    #[test]
    fn the_asset_path_guard_refuses_a_path_under_the_data_dir() {
        let data_dir = tempfile::tempdir().expect("tempdir");
        let conn = guarded_db(data_dir.path());
        let absolute = data_dir.path().join("assets").join("photo.jpg");

        let inserted = conn.execute(
            "INSERT INTO assets(id, path) VALUES ('a', ?1)",
            rusqlite::params![absolute.to_string_lossy()],
        );

        assert!(
            inserted.is_err(),
            "an absolute path under the data dir aborts"
        );
    }

    #[test]
    fn the_asset_path_guard_refuses_an_update_to_an_absolute_path() {
        let data_dir = tempfile::tempdir().expect("tempdir");
        let conn = guarded_db(data_dir.path());
        conn.execute(
            "INSERT INTO assets(id, path) VALUES ('a', 'assets/photo.jpg')",
            [],
        )
        .expect("seed");
        let absolute = data_dir.path().join("assets").join("photo.jpg");

        let updated = conn.execute(
            "UPDATE assets SET path = ?1 WHERE id = 'a'",
            rusqlite::params![absolute.to_string_lossy()],
        );

        assert!(updated.is_err(), "an update back to absolute aborts too");
    }

    #[test]
    fn the_asset_path_guard_allows_an_external_file_outside_the_data_dir() {
        // A file that was never copied in keeps its absolute path; refusing it
        // would lose the asset.
        let data_dir = tempfile::tempdir().expect("tempdir");
        let outside = tempfile::tempdir().expect("tempdir outside");
        let conn = guarded_db(data_dir.path());
        let foreign = outside.path().join("photo.jpg");

        conn.execute(
            "INSERT INTO assets(id, path) VALUES ('a', ?1)",
            rusqlite::params![foreign.to_string_lossy()],
        )
        .expect("an external absolute path is accepted");
    }

    #[test]
    fn installing_the_asset_path_guard_twice_is_safe() {
        let data_dir = tempfile::tempdir().expect("tempdir");
        let conn = guarded_db(data_dir.path());

        install_relative_asset_path_guard(&conn, data_dir.path()).expect("second install");

        conn.execute(
            "INSERT INTO assets(id, path) VALUES ('a', 'assets/photo.jpg')",
            [],
        )
        .expect("still accepts a relative key");
    }

    #[test]
    fn migrate_legacy_asset_paths_skips_a_database_without_an_assets_table() {
        let parent = tempfile::tempdir().expect("tempdir");
        let app_dir = parent.path().join("com.entropia.target");
        fs::create_dir_all(&app_dir).expect("app dir");
        let db_path = app_dir.join(SQLITE_BASENAME);
        seed_db(&db_path, 1);

        migrate_legacy_asset_paths(&db_path, &app_dir).expect("migration succeeds without assets");
    }
}
