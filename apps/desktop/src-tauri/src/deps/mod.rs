//! Dependency manager for EntropIA.
//!
//! Tracks the status of Python and Python-package dependencies required by the
//! AI pipeline (OCR, embeddings, transcription, NER). Provides probe/check,
//! install, and uv-binary management sub-modules.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use crate::runtime::status::RuntimeState;
use crate::runtime::RuntimeManager;
use serde::{Deserialize, Serialize};
use tauri::Emitter;
use tokio::sync::Mutex;

const UV_STATUS_CACHE_TTL: Duration = Duration::from_secs(30);
static UV_STATUS_CACHE: OnceLock<Mutex<Option<(Instant, UvStatusResult)>>> = OnceLock::new();

fn uv_status_cache() -> &'static Mutex<Option<(Instant, UvStatusResult)>> {
    UV_STATUS_CACHE.get_or_init(|| Mutex::new(None))
}

async fn invalidate_uv_status_cache() {
    let mut cached = uv_status_cache().lock().await;
    *cached = None;
}

pub mod checks;
pub mod install;
pub mod registry;
pub mod uv;

// Re-export checks so lib.rs can access them directly via `deps::checks`.
pub use checks::resolve_probe_python;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Identifies a single managed dependency.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum DependencyId {
    Python,
    PaddlePaddle,
    PaddleOcr,
    FasterWhisper,
    Spacy,
}

/// The runtime status of a single dependency.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DependencyStatus {
    /// Status has never been checked.
    Unknown,
    /// A probe is currently running.
    Checking,
    /// Dependency is present and (optionally) at a known version.
    Installed { version: Option<String> },
    /// Dependency was probed and was not found.
    Missing,
    /// An installation is in progress.
    Installing { percent: u8 },
    /// The last install attempt failed with this message.
    Failed { message: String },
}

/// Shared, async-safe map of dependency statuses.
///
/// Wrapped in `Arc<Mutex<…>>` so it can be cloned cheaply and shared between
/// the Tauri command layer and background workers.
#[derive(Debug, Default)]
pub struct DepsStateData {
    pub statuses: HashMap<DependencyId, DependencyStatus>,
    pub cached_probe_python: Option<PathBuf>,
    pub cached_probe_results: Option<HashMap<DependencyId, DependencyStatus>>,
    /// The managed runtime the cached results were probed against: `None`
    /// when no healthy runtime was active then.
    pub cached_probe_runtime_root: Option<PathBuf>,
    pub probe_in_flight: bool,
    pub probe_generation: u64,
}

/// The cached probe results, while the managed runtime they were probed
/// against is still the active one. A runtime downloaded or activated since
/// (or one that stopped being healthy) makes them stale: they describe the
/// previous runtime's Python, so the next probe must run again.
fn cached_results_for(
    data: &DepsStateData,
    current_runtime_root: Option<&std::path::Path>,
) -> Option<HashMap<DependencyId, DependencyStatus>> {
    if data.cached_probe_runtime_root.as_deref() != current_runtime_root {
        return None;
    }
    data.cached_probe_results.clone()
}

#[derive(Clone, Debug)]
pub struct DepsState(pub Arc<Mutex<DepsStateData>>);

fn default_dependency_statuses() -> HashMap<DependencyId, DependencyStatus> {
    use DependencyId::*;

    let mut map = HashMap::new();
    for id in [Python, PaddlePaddle, PaddleOcr, FasterWhisper, Spacy] {
        map.insert(id, DependencyStatus::Unknown);
    }
    map
}

fn missing_dependency_statuses() -> HashMap<DependencyId, DependencyStatus> {
    registry::all_deps()
        .iter()
        .map(|dep| (dep.id.clone(), DependencyStatus::Missing))
        .collect()
}

fn dep_results_from_map(
    results_map: HashMap<DependencyId, DependencyStatus>,
) -> Vec<DepCheckResult> {
    registry::all_deps()
        .iter()
        .filter_map(|dep| {
            results_map.get(&dep.id).cloned().map(|status| {
                let version = match &status {
                    DependencyStatus::Installed { version } => version.clone(),
                    _ => None,
                };
                DepCheckResult {
                    id: dep.id.clone(),
                    status,
                    version,
                }
            })
        })
        .collect()
}

/// Remove a directory tree, retrying transient Windows file locks
/// (ERROR_SHARING_VIOLATION / ACCESS_DENIED held by a closing ML child or an AV
/// scan) with backoff before giving up. `NotFound` counts as success.
async fn remove_dir_all_with_retry(path: &std::path::Path) -> Result<(), String> {
    const ATTEMPTS: u32 = 5;
    let mut last_err = String::new();
    for attempt in 0..ATTEMPTS {
        let target = path.to_path_buf();
        let outcome =
            tokio::task::spawn_blocking(move || crate::path_utils::remove_dir_all_robust(&target))
                .await
                .unwrap_or_else(|join_error| Err(std::io::Error::other(join_error.to_string())));
        match outcome {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = e.to_string();
                tokio::time::sleep(std::time::Duration::from_millis(
                    200 * u64::from(attempt + 1),
                ))
                .await;
            }
        }
    }
    Err(last_err)
}

fn reset_candidate_paths(app_data_dir: &std::path::Path) -> Vec<PathBuf> {
    let mut reset_paths: Vec<PathBuf> = Vec::new();
    if let Some(managed_root) =
        RuntimeManager::new().discover_hydrated_runtime_root_for_tests(app_data_dir)
    {
        reset_paths.push(install::venv_path(&managed_root));
    }
    let runtime_dir = crate::runtime::paths::runtime_root(app_data_dir);
    if let Ok(entries) = std::fs::read_dir(&runtime_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                reset_paths.push(install::venv_path(&path));
            }
        }
    }
    reset_paths.push(install::dev_fallback_root(app_data_dir));
    reset_paths.push(app_data_dir.join("cache"));
    reset_paths.sort();
    reset_paths.dedup();
    reset_paths
}

/// The locked paths that make a reset fail. Only the venv of the runtime the
/// app runs now matters: a leftover dev fallback, an old runtime's venv or the
/// cache is never used again once the Python settings are cleared, so failing
/// on it left the user retrying a reset that could never finish.
fn reset_blocking_paths(
    locked: &[(PathBuf, String)],
    active_venv: Option<&std::path::Path>,
) -> Vec<String> {
    locked
        .iter()
        .filter(|(path, _)| Some(path.as_path()) == active_venv)
        .map(|(path, error)| format!("{} ({error})", path.display()))
        .collect()
}

impl DepsState {
    /// Create a new state map with all dependencies initialised to `Unknown`.
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(DepsStateData {
            statuses: default_dependency_statuses(),
            cached_probe_python: None,
            cached_probe_results: None,
            cached_probe_runtime_root: None,
            probe_in_flight: false,
            probe_generation: 0,
        })))
    }
}

impl Default for DepsState {
    fn default() -> Self {
        Self::new()
    }
}

/// The outcome of probing a single dependency.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DepCheckResult {
    pub id: DependencyId,
    pub status: DependencyStatus,
    pub version: Option<String>,
}

/// Result returned by `deps_get_uv_status`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UvStatusResult {
    pub uv_ready: bool,
    pub uv_path: Option<String>,
    pub uv_version: Option<String>,
    pub uv_source: Option<String>,
    pub uv_compatible_for_dev: bool,
    pub venv_exists: bool,
    pub venv_path: Option<String>,
    pub uv_warning: Option<String>,
    pub release_runtime_ready: bool,
    pub release_runtime_state: Option<String>,
    pub dev_fallback_available: bool,
    pub dev_fallback_reason: Option<String>,
}

pub fn should_invalidate_cache_for_setting(key: &str) -> bool {
    matches!(
        key,
        "deps_venv_python_path"
            | "python.runtime_selection"
            | "python.paddle_vl.path"
            | "python.faster_whisper.path"
    )
}

pub async fn invalidate_probe_cache(state: &DepsState) {
    let mut data = state.0.lock().await;
    data.cached_probe_python = None;
    data.cached_probe_results = None;
    data.cached_probe_runtime_root = None;
    data.probe_in_flight = false;
    data.probe_generation = data.probe_generation.saturating_add(1);
    drop(data);
    checks::invalidate_resolved_probe_python_log();
}

pub async fn cache_current_statuses(state: &DepsState, probe_python: Option<PathBuf>) {
    let mut data = state.0.lock().await;
    data.cached_probe_python = probe_python;
    data.cached_probe_results = Some(data.statuses.clone());
    data.probe_in_flight = false;
}

async fn finish_probe_attempt(
    state: &DepsState,
    probe_generation: u64,
    probe_python: Option<PathBuf>,
    results: Option<HashMap<DependencyId, DependencyStatus>>,
    runtime_root: Option<PathBuf>,
) {
    let mut data = state.0.lock().await;
    if data.probe_generation != probe_generation {
        return;
    }
    data.cached_probe_python = probe_python;
    data.cached_probe_results = results.clone();
    data.cached_probe_runtime_root = runtime_root;
    data.probe_in_flight = false;
    if let Some(results_map) = results {
        for (id, status) in results_map {
            data.statuses.insert(id, status);
        }
    }
}

/// The healthy hydrated runtime, as the dependency probe sees it.
struct ManagedRuntimeProbe {
    /// The runtime's root folder, only when it is healthy.
    root: Option<PathBuf>,
    /// The runtime's venv Python, only when it is healthy.
    python: Option<PathBuf>,
    status: Option<crate::runtime::status::RuntimeStatus>,
}

fn managed_runtime_probe_context(app_data_dir: &std::path::Path) -> ManagedRuntimeProbe {
    let none = ManagedRuntimeProbe {
        root: None,
        python: None,
        status: None,
    };
    let manager = crate::runtime::RuntimeManager::new();
    let Some(managed_root) = manager.discover_hydrated_runtime_root_for_tests(app_data_dir) else {
        return none;
    };
    let Ok(manifest) = crate::runtime::manifest::RuntimeManifest::load_from_path(
        &managed_root.join("manifest.json"),
    ) else {
        return none;
    };
    let Some(status) =
        manager.inspect_hydrated_runtime_for_tests(app_data_dir, &managed_root, &manifest)
    else {
        return none;
    };

    if status.state != RuntimeState::Healthy {
        return ManagedRuntimeProbe {
            status: Some(status),
            ..none
        };
    }

    ManagedRuntimeProbe {
        python: Some(crate::runtime::managed_venv_python_path(&managed_root)),
        root: Some(managed_root),
        status: Some(status),
    }
}

/// The folder the dependency probe looks for hydrated runtimes in.
///
/// The runtime is cache, not data: it lives under the cache directory, which
/// the installed app keeps apart from the archive's folder. Looking beside the
/// database never found it, so the probe kept an old runtime's venv and never
/// forgot its paths. Without a recorded cache directory (unit tests, a process
/// that never ran setup) it is the database's folder, the layout before the
/// split, as in `python_discovery::hydrated_runtime_python_path`.
fn probe_runtime_dir(db_path: &std::path::Path) -> PathBuf {
    crate::path_utils::remembered_cache_dir()
        .or_else(|| db_path.parent().map(std::path::Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub async fn probe_all_once(
    state: &DepsState,
    db: &crate::db::state::AppDbState,
) -> Result<HashMap<DependencyId, DependencyStatus>, String> {
    loop {
        let probe_generation = {
            let mut data = state.0.lock().await;

            if let Some(results) = &data.cached_probe_results {
                return Ok(results.clone());
            }

            if data.probe_in_flight {
                None
            } else {
                data.probe_in_flight = true;
                for dep in registry::all_deps() {
                    data.statuses
                        .insert(dep.id.clone(), DependencyStatus::Checking);
                }
                Some(data.probe_generation)
            }
        };

        if let Some(probe_generation) = probe_generation {
            let runtime = managed_runtime_probe_context(&probe_runtime_dir(&db.db_path));
            // The settings read is SQL: run it on the blocking pool so the
            // async worker never locks `ui_conn` (A-05b).
            let db = db.clone();
            let active_runtime_root = runtime.root.clone();
            let probe_settings = tokio::task::spawn_blocking(move || -> Result<_, String> {
                let conn = db
                    .ui_conn
                    .lock()
                    .map_err(|err| format!("DB lock error: {err}"))?;
                for message in forget_stale_python_paths(&conn, active_runtime_root.as_deref()) {
                    log::warn!(target: "deps", "{message}");
                }
                Ok(checks::load_probe_python_settings(&conn))
            })
            .await
            .map_err(|err| format!("DB task failed: {err}"))?;

            let probe_settings = if let Ok(settings) = probe_settings {
                settings
            } else {
                finish_probe_attempt(state, probe_generation, None, None, None).await;
                return Err(probe_settings
                    .err()
                    .unwrap_or_else(|| "DB lock error".to_string()));
            };

            let python_path = checks::resolve_probe_python_with_runtime(
                probe_settings,
                checks::ProbePythonMode::DependencyManager,
                runtime.python.as_deref(),
                runtime.status.as_ref(),
            );

            let results_map = match python_path.clone() {
                Some(python) => checks::probe_all(&python).await,
                None => missing_dependency_statuses(),
            };

            finish_probe_attempt(
                state,
                probe_generation,
                python_path,
                Some(results_map.clone()),
                runtime.root,
            )
            .await;

            return Ok(results_map);
        }

        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
}

/// Every setting that stores the path of a Python interpreter the AI
/// features run. `python.spacy_ner_es.path` is the discovery cache of the NER
/// engine (`python_discovery::python_setting_key`).
const PYTHON_PATH_SETTING_KEYS: [&str; 4] = [
    "deps_venv_python_path",
    "python.paddle_vl.path",
    "python.faster_whisper.path",
    "python.spacy_ner_es.path",
];

/// Forget the Python paths the app should no longer run. A runtime update or
/// a manual cleanup removes the old venv; a path left pointing at it kept the
/// dependencies looking installed, so the new venv was never built.
///
/// Two kinds of path go:
/// - an interpreter that is gone;
/// - with a healthy runtime active (`active_runtime_root`), an interpreter
///   inside another version of that runtime folder. Windows can refuse to
///   delete the old version (a file in use), and its venv then still exists.
///
/// A Python outside the runtime folder is the user's own and stays. With no
/// healthy runtime, the old venv is still the best Python there is and stays
/// too. Returns one message per setting it removed.
fn forget_stale_python_paths(
    conn: &rusqlite::Connection,
    active_runtime_root: Option<&std::path::Path>,
) -> Vec<String> {
    let runtime_folder = active_runtime_root.and_then(std::path::Path::parent);
    let mut messages = Vec::new();
    for key in PYTHON_PATH_SETTING_KEYS {
        let Some(raw) = crate::settings::get_raw_setting(conn, key) else {
            continue;
        };
        let path = std::path::Path::new(raw.trim());
        if raw.trim().is_empty() {
            continue;
        }
        let reason = if !path.is_file() {
            "missing"
        } else if runtime_folder.is_some_and(|folder| path.starts_with(folder))
            && active_runtime_root.is_some_and(|active| !path.starts_with(active))
        {
            "another runtime version's"
        } else {
            continue;
        };
        match crate::settings::delete_setting(conn, key) {
            Ok(()) => messages.push(format!("Forgot {reason} Python path {key}: {raw}")),
            Err(error) => messages.push(format!("Could not forget {key}: {error}")),
        }
    }
    messages
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

fn all_critical_installed(results: &HashMap<DependencyId, DependencyStatus>) -> bool {
    registry::all_deps()
        .iter()
        .filter(|dep| dep.critical)
        .all(|dep| {
            matches!(
                results.get(&dep.id),
                Some(DependencyStatus::Installed { .. })
            )
        })
}

/// The log line for a finished probe. Without a ready runtime the count
/// describes whatever Python answered (after an update, the previous
/// runtime's venv while the new one downloads), so the line names it.
fn probe_summary(
    results: &HashMap<DependencyId, DependencyStatus>,
    probed_python: Option<&std::path::Path>,
    runtime_ready: bool,
) -> String {
    let failed = results
        .values()
        .filter(|status| matches!(status, DependencyStatus::Failed { .. }))
        .count();
    let missing = results
        .values()
        .filter(|status| matches!(status, DependencyStatus::Missing))
        .count();
    let count = format!(
        "Verificación completada: {} dependencias, {missing} faltantes, {failed} fallidas",
        results.len()
    );
    match probed_python {
        Some(python) if !runtime_ready => format!(
            "{count} (sin runtime de IA listo: respondió el Python de {})",
            python.display()
        ),
        _ => count,
    }
}

pub async fn emit_probe_complete(
    app: &tauri::AppHandle,
    state: &DepsState,
    results: &HashMap<DependencyId, DependencyStatus>,
) {
    let (probed_python, runtime_ready) = {
        let data = state.0.lock().await;
        (
            data.cached_probe_python.clone(),
            data.cached_probe_runtime_root.is_some(),
        )
    };
    crate::app_logs::info(
        app,
        "deps",
        probe_summary(results, probed_python.as_deref(), runtime_ready),
    );

    let payload = install::DepsCompletePayload {
        results: dep_results_from_map(results.clone()),
        all_critical_installed: all_critical_installed(results),
    };

    if let Err(error) = app.emit("deps://complete", payload) {
        log::warn!(target: "deps", "Failed to emit dependency completion event: {error}");
    }
}

/// Probe all registered dependencies and update the shared DepsState.
///
/// - Reads the venv Python path from app_settings via the UI DB connection.
/// - If no Python is available, returns all deps as `Missing`.
/// - Otherwise runs all probes concurrently and updates `DepsState`.
#[tauri::command]
pub async fn deps_check_all(
    app: tauri::AppHandle,
    state: tauri::State<'_, DepsState>,
    db: tauri::State<'_, crate::db::state::AppDbState>,
) -> Result<Vec<DepCheckResult>, String> {
    crate::app_logs::info(&app, "deps", "Verificando dependencias de IA");
    let results_map = probe_all_once(state.inner(), db.inner()).await?;
    emit_probe_complete(&app, state.inner(), &results_map).await;
    Ok(dep_results_from_map(results_map))
}

#[tauri::command]
pub async fn deps_get_cached_statuses(
    state: tauri::State<'_, DepsState>,
) -> Result<Vec<DepCheckResult>, String> {
    let data = state.0.lock().await;
    Ok(dep_results_from_map(data.statuses.clone()))
}

/// Why the automatic dependency install did not start. The three gate
/// reasons are the runtime auto-bootstrap's own (`StartupBootstrapGate`), so
/// debug builds, dev profiles and tests never install anything by themselves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DepsAutoInstallSkip {
    Gate(crate::runtime::manager::StartupBootstrapSkip),
    RuntimeNotReady,
    AlreadyInstalled,
    AlreadyAttempted,
}

/// Pure decision for the automatic install: `None` means "install now".
/// It runs only on a healthy managed runtime (its offline wheelhouse is what
/// the install reads), only while some dependency is still missing or failed,
/// and at most once per process; a failure is then retried by the user from
/// the banner or the Dependencias tab, never in a loop.
pub(crate) fn deps_auto_install_skip_reason(
    runtime_state: RuntimeState,
    statuses: &HashMap<DependencyId, DependencyStatus>,
    gate: crate::runtime::manager::StartupBootstrapGate,
    already_attempted: bool,
) -> Option<DepsAutoInstallSkip> {
    use crate::runtime::manager::StartupBootstrapSkip;

    if !gate.release_runtime {
        return Some(DepsAutoInstallSkip::Gate(
            StartupBootstrapSkip::NotReleaseBuild,
        ));
    }
    if gate.dev_profile_active {
        return Some(DepsAutoInstallSkip::Gate(
            StartupBootstrapSkip::DevProfileActive,
        ));
    }
    if gate.automated_test {
        return Some(DepsAutoInstallSkip::Gate(
            StartupBootstrapSkip::AutomatedTest,
        ));
    }
    if runtime_state != RuntimeState::Healthy {
        return Some(DepsAutoInstallSkip::RuntimeNotReady);
    }
    let all_installed = registry::all_deps_in_install_order().iter().all(|dep| {
        matches!(
            statuses.get(&dep.id),
            Some(DependencyStatus::Installed { .. })
        )
    });
    if all_installed {
        return Some(DepsAutoInstallSkip::AlreadyInstalled);
    }
    if already_attempted {
        return Some(DepsAutoInstallSkip::AlreadyAttempted);
    }
    None
}

static DEPS_AUTO_INSTALL_ATTEMPTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// `app_settings` key holding the last automatic install that ended with
/// dependencies still missing, as [`auto_install_signature`] (R4).
const DEPS_AUTO_INSTALL_FAILED_KEY: &str = "deps_auto_install_failed";

/// This build's version plus the dependencies still missing or failed,
/// sorted: `None` when everything is installed. An automatic install that
/// left the same set behind on this same version is not retried at every
/// launch (R4); a new version, or a different set, tries again.
pub(crate) fn auto_install_signature(
    statuses: &HashMap<DependencyId, DependencyStatus>,
) -> Option<String> {
    let mut missing: Vec<String> = registry::all_deps_in_install_order()
        .iter()
        .filter(|dep| {
            !matches!(
                statuses.get(&dep.id),
                Some(DependencyStatus::Installed { .. })
            )
        })
        .map(|dep| format!("{:?}", dep.id))
        .collect();
    if missing.is_empty() {
        return None;
    }
    missing.sort();
    Some(format!(
        "{}|{}",
        env!("CARGO_PKG_VERSION"),
        missing.join(",")
    ))
}

fn read_auto_install_failure(db_path: &std::path::Path) -> Option<String> {
    let conn = crate::db::open::open_archive_connection(db_path).ok()?;
    crate::settings::get_raw_setting(&conn, DEPS_AUTO_INSTALL_FAILED_KEY)
}

/// Records (or clears, with `None`) the set an automatic install left behind.
fn write_auto_install_failure(db_path: &std::path::Path, signature: Option<&str>) {
    let result = crate::db::open::open_archive_connection(db_path).and_then(|conn| {
        match signature {
            Some(value) => crate::settings::set_setting(&conn, DEPS_AUTO_INSTALL_FAILED_KEY, value),
            None => crate::settings::delete_setting(&conn, DEPS_AUTO_INSTALL_FAILED_KEY),
        }
        .map_err(|error| error.to_string())
    });
    if let Err(error) = result {
        log::warn!(target: "deps", "could not record the auto-install outcome: {error}");
    }
}

/// Installs the AI dependencies on its own once the managed runtime is ready,
/// so a fresh Pro install needs no trip to the Dependencias tab. Called after
/// the startup probe and after a bootstrap download finishes; returns at once
/// and does the work on the async runtime. Progress reaches the UI through
/// the same `deps://progress` / `deps://complete` events as the manual
/// "Instalar todo".
pub fn trigger_deps_auto_install(app: tauri::AppHandle) {
    use std::sync::atomic::Ordering;
    use tauri::Manager;

    tauri::async_runtime::spawn(async move {
        let runtime_state = match app.state::<RuntimeManager>().status(&app) {
            Ok(status) => status.state,
            Err(error) => {
                log::warn!(target: "deps", "auto-install skipped: runtime status unavailable: {error}");
                return;
            }
        };
        // A probe before the runtime is ready cannot pass (R4): the bootstrap
        // completion triggers this again once it is.
        if runtime_state != RuntimeState::Healthy {
            log::debug!(target: "deps", "auto-install skipped: runtime not ready");
            return;
        }
        let db = app.state::<crate::db::state::AppDbState>();
        let state = app.state::<DepsState>();
        // A runtime that finished downloading after the startup probe is not
        // the one that probe ran against: probe again on the new one, so its
        // stale Python paths are forgotten and its venv gets installed.
        let runtime_dir = probe_runtime_dir(&db.db_path);
        let active_runtime_root =
            tokio::task::spawn_blocking(move || managed_runtime_probe_context(&runtime_dir).root)
                .await
                .ok()
                .flatten();
        let cache_is_stale = {
            let data = state.0.lock().await;
            data.cached_probe_results.is_some()
                && cached_results_for(&data, active_runtime_root.as_deref()).is_none()
        };
        if cache_is_stale {
            log::info!(target: "deps", "active runtime changed since the last probe; probing again");
            crate::python_discovery::invalidate_probe_cache();
            invalidate_probe_cache(state.inner()).await;
        }
        let statuses = match probe_all_once(state.inner(), db.inner()).await {
            Ok(statuses) => statuses,
            Err(error) => {
                log::warn!(target: "deps", "auto-install skipped: probe failed: {error}");
                return;
            }
        };
        let already_attempted = DEPS_AUTO_INSTALL_ATTEMPTED.load(Ordering::SeqCst);
        if let Some(reason) = deps_auto_install_skip_reason(
            runtime_state,
            &statuses,
            crate::runtime::manager::StartupBootstrapGate::live(),
            already_attempted,
        ) {
            log::debug!(target: "deps", "auto-install skipped: {reason:?}");
            return;
        }
        let db_path = db.db_path.clone();
        let signature = auto_install_signature(&statuses);
        let previous = {
            let db_path = db_path.clone();
            tokio::task::spawn_blocking(move || read_auto_install_failure(&db_path))
                .await
                .ok()
                .flatten()
        };
        if signature.is_some() && previous == signature {
            crate::app_logs::info(
                &app,
                "deps",
                "Instalación automática omitida: en el arranque anterior quedaron las mismas dependencias sin instalar. Reintentá desde Dependencias de IA.",
            );
            return;
        }
        // Two triggers can race (startup probe and bootstrap completion):
        // only the one that flips the flag installs.
        if DEPS_AUTO_INSTALL_ATTEMPTED
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        crate::app_logs::info(&app, "deps", "Instalación automática de dependencias de IA");
        if let Err(error) =
            run_install_all(&app, state.inner(), &db_path, "deps_auto_install").await
        {
            log::warn!(target: "deps", "auto-install failed: {error}");
        }
        let left = probe_all_once(state.inner(), db.inner())
            .await
            .ok()
            .and_then(|statuses| auto_install_signature(&statuses));
        let _ = tokio::task::spawn_blocking(move || {
            write_auto_install_failure(&db_path, left.as_deref())
        })
        .await;
    });
}

/// Serializes "install everything" (R4): a request that arrives while one is
/// running waits for it and reports its result instead of running a second
/// full install right after it.
static INSTALL_ALL_GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static INSTALL_ALL_RUNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static INSTALL_ALL_LAST: std::sync::Mutex<Option<Result<(), String>>> = std::sync::Mutex::new(None);

/// Shared body of the manual and automatic "install everything" paths.
async fn run_install_all(
    app: &tauri::AppHandle,
    state: &DepsState,
    db_path: &std::path::Path,
    operation: &str,
) -> Result<(), String> {
    use std::sync::atomic::Ordering;

    let seen = INSTALL_ALL_RUNS.load(Ordering::SeqCst);
    let _single = INSTALL_ALL_GATE.lock().await;
    if INSTALL_ALL_RUNS.load(Ordering::SeqCst) != seen {
        if let Some(result) = INSTALL_ALL_LAST.lock().ok().and_then(|last| last.clone()) {
            log::info!(target: "deps", "{operation}: joined the install that just finished");
            return result;
        }
    }
    let result = run_install_all_now(app, state, db_path, operation).await;
    if let Ok(mut last) = INSTALL_ALL_LAST.lock() {
        *last = Some(result.clone());
    }
    INSTALL_ALL_RUNS.fetch_add(1, Ordering::SeqCst);
    result
}

/// One full install, under the runtime ops lock.
async fn run_install_all_now(
    app: &tauri::AppHandle,
    state: &DepsState,
    db_path: &std::path::Path,
    operation: &str,
) -> Result<(), String> {
    let _guard = crate::runtime::ops_lock::acquire_with_timeout(operation).await?;
    let app_data_dir = crate::path_utils::cache_dir(app)
        .map_err(|e| format!("Error obteniendo directorio de datos de la app: {e}"))?;
    crate::app_logs::info(
        app,
        "deps",
        "Inicio de instalación completa de dependencias",
    );
    invalidate_uv_status_cache().await;
    let result = install::install_all(app, state, db_path, &app_data_dir).await;
    invalidate_uv_status_cache().await;
    match &result {
        Ok(()) => crate::app_logs::info(
            app,
            "deps",
            "Instalación completa de dependencias finalizada",
        ),
        Err(error) => crate::app_logs::error(
            app,
            "deps",
            format!("Instalación completa de dependencias falló: {error}"),
        ),
    }
    result
}

/// Install all registered dependencies into the managed venv.
///
/// - Ensures the uv binary (bundled/dev/system fallback, downloads only if needed).
/// - Creates the venv (idempotent).
/// - Persists venv Python paths in app_settings.
/// - Emits `deps://progress` events per dep, `deps://complete` when done.
#[tauri::command]
pub async fn deps_install_all(
    app: tauri::AppHandle,
    state: tauri::State<'_, DepsState>,
    db: tauri::State<'_, crate::db::state::AppDbState>,
) -> Result<(), String> {
    run_install_all(&app, &state, &db.db_path, "deps_install_all").await
}

/// Install a single dependency by id string.
///
/// - The `id` must match a `DependencyId` variant in snake_case (e.g. `"paddle_ocr"`).
/// - Pre-flight: uv and venv must already exist.
/// - Emits `deps://progress` Installing → Installed/Failed.
#[tauri::command]
pub async fn deps_install_one(
    id: String,
    app: tauri::AppHandle,
    state: tauri::State<'_, DepsState>,
    db: tauri::State<'_, crate::db::state::AppDbState>,
) -> Result<DepCheckResult, String> {
    let _guard = crate::runtime::ops_lock::acquire_with_timeout("deps_install_one").await?;
    // Parse the id string into a DependencyId using serde_json round-trip.
    let dep_id: DependencyId = serde_json::from_value(serde_json::Value::String(id.clone()))
        .map_err(|_| format!("ID de dependencia desconocido: '{id}'"))?;

    let app_data_dir = crate::path_utils::cache_dir(&app)
        .map_err(|e| format!("Error obteniendo directorio de datos de la app: {e}"))?;
    let db_path = db.db_path.clone();
    crate::app_logs::info(
        &app,
        "deps",
        format!("Inicio de instalación individual: {dep_id:?}"),
    );
    invalidate_uv_status_cache().await;
    let result = install::install_one(&dep_id, &app, &state, &db_path, &app_data_dir).await;
    invalidate_uv_status_cache().await;
    match &result {
        Ok(_) => crate::app_logs::info(
            &app,
            "deps",
            format!("Instalación individual finalizada: {dep_id:?}"),
        ),
        Err(error) => crate::app_logs::error(
            &app,
            "deps",
            format!("Instalación individual falló ({dep_id:?}): {error}"),
        ),
    }
    result
}

/// Return the current status of the managed uv binary and venv.
#[tauri::command]
pub async fn deps_get_uv_status(app: tauri::AppHandle) -> Result<UvStatusResult, String> {
    let mut cached = uv_status_cache().lock().await;
    if let Some((cached_at, result)) = cached.as_ref() {
        if cached_at.elapsed() < UV_STATUS_CACHE_TTL {
            return Ok(result.clone());
        }
    }

    let app_data_dir = crate::path_utils::cache_dir(&app)
        .map_err(|e| format!("Error obteniendo directorio de datos de la app: {e}"))?;

    let runtime_status = RuntimeManager::new().status(&app).ok();
    let managed_runtime = install::load_managed_runtime_context(&app).ok().flatten();

    let uv_inspection = uv::UvBinary::inspect_with_runtime(
        Some(&app),
        &app_data_dir,
        managed_runtime
            .as_ref()
            .map(|runtime| runtime.managed_uv())
            .as_deref(),
        managed_runtime.as_ref().map(|runtime| &runtime.status),
    );
    let uv_ready = uv_inspection.ready.is_some();
    let uv_compatible_for_dev =
        uv_ready || uv::dev_system_uv_relaxed_allowed() && uv_inspection.detected_path.is_some();
    let uv_path = uv_inspection
        .ready
        .as_ref()
        .map(|b| b.path.to_string_lossy().into_owned())
        .or_else(|| {
            uv_inspection
                .detected_path
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned())
        });
    let uv_version = uv_inspection
        .ready
        .as_ref()
        .map(|b| b.version.clone())
        .or_else(|| uv_inspection.detected_version.clone());
    let release_runtime_ready = runtime_status
        .as_ref()
        .map(|status| status.state == RuntimeState::Healthy)
        .unwrap_or(false);
    let release_runtime_state = runtime_status
        .as_ref()
        .map(|status| format!("{:?}", status.state).to_ascii_lowercase());
    let dev_prerequisites = install::inspect_dev_fallback_prerequisites(&app_data_dir);
    let dev_fallback_available = install::dev_fallback_allowed()
        && uv_compatible_for_dev
        && dev_prerequisites.python.is_some();
    let dev_fallback_reason = if dev_fallback_available {
        Some(install::dev_fallback_available_reason().to_string())
    } else if install::dev_fallback_allowed() {
        match (dev_prerequisites.python.is_some(), uv_compatible_for_dev) {
            (false, false) => Some(
                "Fallback de desarrollo no disponible: falta Python 3.11+ y también falta un uv del sistema utilizable."
                    .to_string(),
            ),
            (false, true) => Some(
                "Fallback de desarrollo no disponible: detectamos uv, pero falta Python 3.11+ en el sistema."
                    .to_string(),
            ),
            (true, false) => Some(
                "Fallback de desarrollo no disponible: detectamos Python 3.11+, pero falta un uv del sistema utilizable."
                    .to_string(),
            ),
            (true, true) => None,
        }
    } else if !release_runtime_ready && cfg!(debug_assertions) {
        // Release users already get the runtime banner; a dev-fallback note
        // would only add jargon about a path their build does not have.
        Some(install::dev_fallback_platform_hint().to_string())
    } else {
        None
    };
    let uv_source = match (release_runtime_ready, uv_ready, uv_path.as_ref()) {
        (true, true, Some(_)) => Some("managed-runtime".to_string()),
        (_, true, Some(_)) => Some("strict-compatible".to_string()),
        (_, false, Some(_)) if dev_fallback_available => Some("system-dev-fallback".to_string()),
        _ => None,
    };

    let venv_python = managed_runtime
        .as_ref()
        .map(|runtime| runtime.venv_python())
        .unwrap_or_else(|| {
            install::dev_fallback_python_path(&install::dev_fallback_root(&app_data_dir))
        });
    let venv_exists = venv_python.is_file();
    let venv_path = if venv_exists {
        Some(
            venv_python
                .parent()
                .and_then(|parent| parent.parent())
                .unwrap_or_else(|| std::path::Path::new(""))
                .to_string_lossy()
                .into_owned(),
        )
    } else {
        None
    };

    let result = UvStatusResult {
        uv_ready,
        uv_path,
        uv_version,
        uv_source,
        uv_compatible_for_dev,
        venv_exists,
        venv_path,
        uv_warning: uv_inspection.warning,
        release_runtime_ready,
        release_runtime_state,
        dev_fallback_available,
        dev_fallback_reason,
    };

    *cached = Some((Instant::now(), result.clone()));
    Ok(result)
}

/// Reset the dependency manager: delete the venv, clear settings, invalidate caches.
///
/// After this, `deps_install_all` must be run again to restore Python functionality.
#[tauri::command]
pub async fn deps_reset(
    state: tauri::State<'_, DepsState>,
    db: tauri::State<'_, crate::db::state::AppDbState>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let _guard = crate::runtime::ops_lock::try_acquire("deps_reset")?;
    let app_data_dir = crate::path_utils::cache_dir(&app)
        .map_err(|e| format!("Error obteniendo directorio de datos de la app: {e}"))?;

    // ── 1. Delete actual managed/dev venvs and transient dependency caches ───
    // Continue past a locked path instead of aborting the whole reset on the
    // first one (a live OCR/transcription child or AV can hold a venv DLL). Each
    // path is retried with backoff; persistent failures are collected and
    // reported at the end so the settings/state are still cleared.
    let active_venv = RuntimeManager::new()
        .discover_hydrated_runtime_root_for_tests(&app_data_dir)
        .map(|root| install::venv_path(&root));
    let mut locked_paths: Vec<(PathBuf, String)> = Vec::new();
    for path in reset_candidate_paths(&app_data_dir) {
        if !path.exists() {
            continue;
        }
        match remove_dir_all_with_retry(&path).await {
            Ok(()) => {
                crate::app_logs::warn(
                    &app,
                    "deps",
                    format!("Reset eliminó entorno/caché: {}", path.display()),
                );
            }
            Err(e) => {
                crate::app_logs::warn(
                    &app,
                    "deps",
                    format!("Reset no pudo eliminar {}: {e}", path.display()),
                );
                locked_paths.push((path, e));
            }
        }
    }

    // ── 2. Delete Python-path settings from app_settings ─────────────────────
    {
        // SQL on the blocking pool: an async command must not lock `ui_conn`
        // on its own thread (A-05b).
        let db = db.inner().clone();
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            let conn = db
                .ui_conn
                .lock()
                .map_err(|e| format!("DB lock error: {e}"))?;
            let keys = PYTHON_PATH_SETTING_KEYS
                .iter()
                .copied()
                .chain(["python.runtime_selection"]);
            for key in keys {
                crate::settings::delete_setting(&conn, key)
                    .map_err(|e| format!("Error eliminando configuración '{key}': {e}"))?;
            }
            Ok(())
        })
        .await
        .map_err(|e| format!("DB task failed: {e}"))??;
    }

    // ── 3. Invalidate the Python discovery probe cache ────────────────────────
    crate::python_discovery::invalidate_probe_cache();
    invalidate_uv_status_cache().await;
    invalidate_probe_cache(state.inner()).await;

    // ── 4. Reset DepsState without caching synthetic Missing ─────────────────
    {
        let mut map = state.0.lock().await;
        map.statuses = default_dependency_statuses();
        map.cached_probe_python = None;
        map.cached_probe_results = None;
        map.probe_in_flight = false;
        map.probe_generation = map.probe_generation.saturating_add(1);
    }

    let blocking = reset_blocking_paths(&locked_paths, active_venv.as_deref());
    if !blocking.is_empty() {
        let detail = blocking.join("; ");
        crate::app_logs::warn(&app, "deps", format!("Reset: rutas bloqueadas: {detail}"));
        return Err(format!(
            "El reset limpió la configuración pero no pudo eliminar el entorno de Python \
             (otro proceso lo tiene abierto: un trabajo de OCR o transcripción en curso, o el \
             antivirus): {detail}. Esperá a que termine el trabajo y volvé a intentar."
        ));
    }
    if !locked_paths.is_empty() {
        crate::app_logs::warn(
            &app,
            "deps",
            format!(
                "Reset: {} ruta(s) en desuso quedaron sin borrar; no afectan al entorno",
                locked_paths.len()
            ),
        );
    }

    crate::app_logs::warn(&app, "deps", "Reset de dependencias completado");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use tempfile::tempdir;

    fn all_installed() -> HashMap<DependencyId, DependencyStatus> {
        registry::all_deps()
            .iter()
            .map(|dep| {
                (
                    dep.id.clone(),
                    DependencyStatus::Installed { version: None },
                )
            })
            .collect()
    }

    #[test]
    fn the_probe_summary_with_a_ready_runtime_is_the_plain_count() {
        let python = PathBuf::from("/runtime/2026.11.10/venv/python");

        assert_eq!(
            probe_summary(&all_installed(), Some(&python), true),
            "Verificación completada: 5 dependencias, 0 faltantes, 0 fallidas"
        );
    }

    /// 1.8.6 after an update: the new runtime was still downloading and the
    /// log said everything was there, because the previous venv answered.
    #[test]
    fn the_probe_summary_names_the_python_that_answered_without_a_ready_runtime() {
        let python = PathBuf::from("/runtime/2026.11.6/venv/python");

        let summary = probe_summary(&all_installed(), Some(&python), false);

        assert_eq!(
            summary,
            format!(
                "Verificación completada: 5 dependencias, 0 faltantes, 0 fallidas \
                 (sin runtime de IA listo: respondió el Python de {})",
                python.display()
            )
        );
    }

    #[test]
    fn the_probe_summary_without_any_python_is_the_plain_count() {
        assert_eq!(
            probe_summary(&missing_dependency_statuses(), None, false),
            "Verificación completada: 5 dependencias, 5 faltantes, 0 fallidas"
        );
    }

    #[test]
    fn clear_missing_python_paths_forgets_only_paths_that_no_longer_exist() {
        let dir = tempfile::tempdir().expect("temp dir");
        let live = dir.path().join("python.exe");
        std::fs::write(&live, b"python").expect("write python");
        let gone = dir.path().join("old-runtime").join("python.exe");
        let conn = rusqlite::Connection::open_in_memory().expect("db");
        conn.execute_batch("CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .expect("settings table");
        let insert = |key: &str, value: &str| {
            conn.execute(
                "INSERT INTO app_settings(key, value) VALUES (?1, ?2)",
                rusqlite::params![key, value],
            )
            .expect("insert");
        };
        insert("deps_venv_python_path", &gone.to_string_lossy());
        insert("python.paddle_vl.path", &gone.to_string_lossy());
        insert("python.faster_whisper.path", &live.to_string_lossy());
        insert("python.spacy_ner_es.path", &gone.to_string_lossy());
        insert("stt_local_engine", "parakeet");

        let messages = forget_stale_python_paths(&conn, None);

        assert_eq!(messages.len(), 3, "{messages:?}");
        let get = |key: &str| crate::settings::get_raw_setting(&conn, key);
        assert_eq!(get("deps_venv_python_path"), None);
        assert_eq!(get("python.paddle_vl.path"), None);
        assert_eq!(get("python.spacy_ner_es.path"), None);
        assert_eq!(
            get("python.faster_whisper.path").as_deref(),
            Some(live.to_string_lossy().as_ref())
        );
        assert_eq!(get("stt_local_engine").as_deref(), Some("parakeet"));
    }

    /// Store 1.8.2: the new runtime hydrated next to an old one Windows would
    /// not let the app delete. The saved paths still named the old runtime's
    /// venv, so the dependencies looked installed and the new venv was never
    /// built. With a healthy runtime active, a path inside another runtime
    /// version is as stale as a missing one.
    #[test]
    fn forget_stale_python_paths_drops_paths_into_another_runtime_version() {
        let dir = tempfile::tempdir().expect("temp dir");
        let runtime = dir.path().join("runtime");
        let active = runtime.join("2026.11.6");
        let old_python = runtime.join("2026.11.5/venv/entropia-env/Scripts/python.exe");
        let active_python = active.join("venv/entropia-env/Scripts/python.exe");
        let custom_python = dir.path().join("custom/python.exe");
        for path in [&old_python, &active_python, &custom_python] {
            std::fs::create_dir_all(path.parent().unwrap()).expect("create parent");
            std::fs::write(path, b"python").expect("write python");
        }
        let conn = rusqlite::Connection::open_in_memory().expect("db");
        conn.execute_batch("CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .expect("settings table");
        let set = |key: &str, path: &std::path::Path| {
            conn.execute(
                "INSERT OR REPLACE INTO app_settings(key, value) VALUES (?1, ?2)",
                rusqlite::params![key, path.to_string_lossy()],
            )
            .expect("insert");
        };
        let get = |key: &str| crate::settings::get_raw_setting(&conn, key);
        let seed = || {
            set("deps_venv_python_path", &old_python);
            set("python.paddle_vl.path", &old_python);
            set("python.faster_whisper.path", &custom_python);
            set("python.spacy_ner_es.path", &active_python);
        };

        // No healthy runtime: the old venv is still the best Python there is.
        seed();
        assert!(forget_stale_python_paths(&conn, None).is_empty());
        assert!(get("deps_venv_python_path").is_some());

        seed();
        let messages = forget_stale_python_paths(&conn, Some(&active));

        assert_eq!(messages.len(), 2, "{messages:?}");
        assert_eq!(get("deps_venv_python_path"), None);
        assert_eq!(get("python.paddle_vl.path"), None);
        assert_eq!(
            get("python.faster_whisper.path").as_deref(),
            Some(custom_python.to_string_lossy().as_ref()),
            "a Python outside the runtime folder is the user's own"
        );
        assert_eq!(
            get("python.spacy_ner_es.path").as_deref(),
            Some(active_python.to_string_lossy().as_ref())
        );
    }

    fn write_file(root: &std::path::Path, relpath: &str, bytes: &[u8]) -> String {
        let path = root.join(relpath);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent");
        }
        std::fs::write(&path, bytes).expect("write file");
        hex::encode(Sha256::digest(bytes))
    }

    #[test]
    fn reset_fails_only_when_the_active_venv_stays_locked() {
        let active = PathBuf::from("runtime/2026.11.5/venv/entropia-env");
        let dev = PathBuf::from("runtime-dev");
        let locked = vec![(dev.clone(), "os error 32".to_string())];

        assert!(reset_blocking_paths(&locked, Some(&active)).is_empty());
        assert!(reset_blocking_paths(&locked, None).is_empty());

        let locked = vec![
            (dev, "os error 32".to_string()),
            (active.clone(), "os error 32".to_string()),
        ];
        let blocking = reset_blocking_paths(&locked, Some(&active));
        assert_eq!(blocking.len(), 1);
        assert!(blocking[0].contains("entropia-env"), "{blocking:?}");
    }

    #[test]
    fn reset_candidate_paths_include_real_managed_venv_and_dev_state() {
        let app_data_dir = tempdir().expect("app data dir");
        let managed_root = app_data_dir.path().join("runtime").join("2026.05.0");
        std::fs::create_dir_all(install::venv_path(&managed_root)).expect("create venv");
        std::fs::create_dir_all(install::dev_fallback_root(app_data_dir.path()))
            .expect("create dev fallback");
        std::fs::create_dir_all(app_data_dir.path().join("cache")).expect("create cache");

        let paths = reset_candidate_paths(app_data_dir.path());

        assert!(paths.contains(&install::venv_path(&managed_root)));
        assert!(paths.contains(&install::dev_fallback_root(app_data_dir.path())));
        assert!(paths.contains(&app_data_dir.path().join("cache")));
        assert!(!paths.contains(&install::venv_path(app_data_dir.path())));
    }

    /// Writes a healthy hydrated runtime under `<dir>/runtime/2026.05.0`, with
    /// its venv Python, and returns its root.
    fn write_healthy_runtime(dir: &std::path::Path) -> PathBuf {
        let managed_root = dir.join("runtime").join("2026.05.0");
        let python_relpath = if cfg!(windows) {
            "python/python.exe"
        } else {
            "python/bin/python3"
        };
        let venv_python_relpath = if cfg!(windows) {
            "venv/entropia-env/Scripts/python.exe"
        } else {
            "venv/entropia-env/bin/python"
        };
        let uv_relpath = if cfg!(windows) {
            "uv/uv.exe"
        } else {
            "uv/bin/uv"
        };
        let python_sha = write_file(&managed_root, python_relpath, b"python");
        let uv_sha = write_file(&managed_root, uv_relpath, b"uv");
        write_file(&managed_root, venv_python_relpath, b"venv-python");
        std::fs::write(
            managed_root.join("manifest.json"),
            serde_json::to_vec_pretty(&crate::runtime::manifest::RuntimeManifest {
                pack_version: "2026.05.0".to_string(),
                app_version: env!("CARGO_PKG_VERSION").to_string(),
                platform: crate::runtime::paths::current_runtime_platform(),
                payload_profile: "release".to_string(),
                release_injection_required: false,
                external_artifacts_required: vec![],
                python_relpath: python_relpath.to_string(),
                uv_relpath: uv_relpath.to_string(),
                python_files: vec![crate::runtime::manifest::ManifestEntry {
                    path: python_relpath.to_string(),
                    sha256: python_sha,
                    size: 6,
                    executable: !cfg!(windows),
                }],
                uv_files: vec![crate::runtime::manifest::ManifestEntry {
                    path: uv_relpath.to_string(),
                    sha256: uv_sha,
                    size: 2,
                    executable: true,
                }],
                script_files: vec![],
                wheelhouse: vec![],
                caches: vec![],
                native_assets: vec![],
                runtime_abi: None,
            })
            .expect("serialize manifest"),
        )
        .expect("write manifest");
        managed_root
    }

    #[test]
    fn cached_probe_results_are_dropped_when_the_active_runtime_changes() {
        // At startup the new runtime was still downloading: the probe ran on
        // the previous runtime's venv and found everything installed.
        let installed: HashMap<DependencyId, DependencyStatus> = registry::all_deps()
            .iter()
            .map(|dep| {
                (
                    dep.id.clone(),
                    DependencyStatus::Installed { version: None },
                )
            })
            .collect();
        let new_root = PathBuf::from("runtime").join("2026.11.8");
        let data = DepsStateData {
            cached_probe_results: Some(installed.clone()),
            cached_probe_runtime_root: None,
            ..DepsStateData::default()
        };

        // The download finished and the new runtime is now the active one.
        assert_eq!(cached_results_for(&data, Some(&new_root)), None);
        // Same runtime as when probed: the cache still answers.
        assert_eq!(cached_results_for(&data, None), Some(installed.clone()));
        let probed_on_new = DepsStateData {
            cached_probe_results: Some(installed.clone()),
            cached_probe_runtime_root: Some(new_root.clone()),
            ..DepsStateData::default()
        };
        assert_eq!(
            cached_results_for(&probed_on_new, Some(&new_root)),
            Some(installed)
        );
    }

    #[test]
    fn the_dependency_probe_looks_for_the_runtime_in_the_cache_dir() {
        // The installed app keeps the archive in the data directory and the
        // hydrated runtime in the cache directory: two different folders.
        let data_dir = tempdir().expect("data dir");
        let cache_dir = tempdir().expect("cache dir");
        let db_path = data_dir.path().join("entropia.sqlite");
        let managed_root = write_healthy_runtime(cache_dir.path());

        crate::path_utils::set_test_cache_dir(Some(cache_dir.path().to_path_buf()));
        let probe = managed_runtime_probe_context(&probe_runtime_dir(&db_path));
        crate::path_utils::set_test_cache_dir(None);

        assert_eq!(probe.root, Some(managed_root));
        assert_eq!(
            probe.status.map(|status| status.state),
            Some(RuntimeState::Healthy)
        );
        // Without a recorded cache directory it is the database's folder,
        // the layout before the split.
        assert_eq!(probe_runtime_dir(&db_path), data_dir.path());
    }

    #[test]
    fn managed_runtime_probe_context_prefers_hydrated_runtime_python() {
        let app_data_dir = tempdir().expect("app data dir");
        let managed_root = write_healthy_runtime(app_data_dir.path());

        let probe = managed_runtime_probe_context(app_data_dir.path());

        assert_eq!(
            probe.status.map(|status| status.state),
            Some(RuntimeState::Healthy)
        );
        assert_eq!(
            probe.python,
            Some(crate::runtime::managed_venv_python_path(&managed_root))
        );
        assert_eq!(probe.root, Some(managed_root));
    }

    #[test]
    fn default_dependency_statuses_includes_paddlepaddle() {
        let statuses = default_dependency_statuses();
        assert!(
            statuses.contains_key(&DependencyId::PaddlePaddle),
            "default statuses must include PaddlePaddle"
        );
        assert_eq!(
            statuses[&DependencyId::PaddlePaddle],
            DependencyStatus::Unknown
        );
    }

    #[test]
    fn should_invalidate_cache_for_runtime_selection_escape_hatch() {
        assert!(should_invalidate_cache_for_setting(
            "python.runtime_selection"
        ));
    }

    #[test]
    fn uv_status_result_serializes_new_dev_fallback_fields() {
        let status = UvStatusResult {
            uv_ready: false,
            uv_path: Some("/usr/bin/uv".to_string()),
            uv_version: Some("0.10.3".to_string()),
            uv_source: Some("system-dev-fallback".to_string()),
            uv_compatible_for_dev: true,
            venv_exists: false,
            venv_path: None,
            uv_warning: Some("warning".to_string()),
            release_runtime_ready: false,
            release_runtime_state: Some("fixture".to_string()),
            dev_fallback_available: true,
            dev_fallback_reason: Some("reason".to_string()),
        };

        let json = serde_json::to_value(&status).expect("serialize uv status");

        assert_eq!(
            json.get("uv_source").and_then(|value| value.as_str()),
            Some("system-dev-fallback")
        );
        assert_eq!(
            json.get("dev_fallback_available")
                .and_then(|value| value.as_bool()),
            Some(true)
        );
    }

    #[test]
    fn dependency_failed_status_serializes_as_stable_tagged_object() {
        let status = DependencyStatus::Failed {
            message: "probe failed".to_string(),
        };

        let json = serde_json::to_value(&status).expect("serialize failed status");

        assert_eq!(
            json,
            serde_json::json!({
                "type": "failed",
                "message": "probe failed"
            })
        );
    }

    #[test]
    fn deps_complete_payload_serializes_failed_status_without_error() {
        let payload = install::DepsCompletePayload {
            results: vec![DepCheckResult {
                id: DependencyId::PaddleOcr,
                status: DependencyStatus::Failed {
                    message: "blocked because PaddlePaddle failed".to_string(),
                },
                version: None,
            }],
            all_critical_installed: false,
        };

        let json = serde_json::to_value(&payload).expect("serialize complete payload");

        assert_eq!(
            json["results"][0]["status"],
            serde_json::json!({
                "type": "failed",
                "message": "blocked because PaddlePaddle failed"
            })
        );
        assert_eq!(json["all_critical_installed"], serde_json::json!(false));
    }
}

#[cfg(test)]
mod auto_install_tests {
    use super::*;
    use crate::runtime::manager::{StartupBootstrapGate, StartupBootstrapSkip};

    fn release_gate() -> StartupBootstrapGate {
        StartupBootstrapGate {
            release_runtime: true,
            dev_profile_active: false,
            automated_test: false,
        }
    }

    fn statuses(missing: &[DependencyId]) -> HashMap<DependencyId, DependencyStatus> {
        default_dependency_statuses()
            .into_keys()
            .map(|id| {
                let status = if missing.contains(&id) {
                    DependencyStatus::Missing
                } else {
                    DependencyStatus::Installed { version: None }
                };
                (id, status)
            })
            .collect()
    }

    #[test]
    fn the_failure_signature_names_version_and_sorted_missing_set() {
        assert_eq!(auto_install_signature(&statuses(&[])), None);
        let one_order = auto_install_signature(&statuses(&[
            DependencyId::Spacy,
            DependencyId::FasterWhisper,
        ]))
        .expect("missing deps");
        let other_order = auto_install_signature(&statuses(&[
            DependencyId::FasterWhisper,
            DependencyId::Spacy,
        ]))
        .expect("missing deps");
        assert_eq!(one_order, other_order);
        assert!(
            one_order.starts_with(env!("CARGO_PKG_VERSION")),
            "{one_order}"
        );
        assert_ne!(
            one_order,
            auto_install_signature(&statuses(&[DependencyId::Spacy])).unwrap(),
            "a different set is a different failure and retries"
        );
    }

    #[test]
    fn installs_when_the_runtime_is_ready_and_a_dependency_is_missing() {
        let decision = deps_auto_install_skip_reason(
            RuntimeState::Healthy,
            &statuses(&[DependencyId::PaddleOcr]),
            release_gate(),
            false,
        );
        assert_eq!(decision, None);
    }

    #[test]
    fn a_failed_dependency_also_triggers_the_install() {
        let mut map = statuses(&[]);
        map.insert(
            DependencyId::Spacy,
            DependencyStatus::Failed {
                message: "x".to_string(),
            },
        );
        assert_eq!(
            deps_auto_install_skip_reason(RuntimeState::Healthy, &map, release_gate(), false),
            None
        );
    }

    #[test]
    fn skips_with_the_same_release_dev_profile_and_test_gates_as_the_bootstrap() {
        let missing = statuses(&[DependencyId::Python]);
        let cases = [
            (
                StartupBootstrapGate {
                    release_runtime: false,
                    ..release_gate()
                },
                DepsAutoInstallSkip::Gate(StartupBootstrapSkip::NotReleaseBuild),
            ),
            (
                StartupBootstrapGate {
                    dev_profile_active: true,
                    ..release_gate()
                },
                DepsAutoInstallSkip::Gate(StartupBootstrapSkip::DevProfileActive),
            ),
            (
                StartupBootstrapGate {
                    automated_test: true,
                    ..release_gate()
                },
                DepsAutoInstallSkip::Gate(StartupBootstrapSkip::AutomatedTest),
            ),
        ];
        for (gate, expected) in cases {
            assert_eq!(
                deps_auto_install_skip_reason(RuntimeState::Healthy, &missing, gate, false),
                Some(expected)
            );
        }
    }

    #[test]
    fn the_live_gate_never_installs_from_a_test_binary() {
        assert!(matches!(
            deps_auto_install_skip_reason(
                RuntimeState::Healthy,
                &statuses(&[DependencyId::Python]),
                StartupBootstrapGate::live(),
                false,
            ),
            Some(DepsAutoInstallSkip::Gate(_))
        ));
    }

    #[test]
    fn waits_until_the_runtime_is_healthy() {
        for state in [
            RuntimeState::Fixture,
            RuntimeState::Downloading,
            RuntimeState::Damaged,
        ] {
            assert_eq!(
                deps_auto_install_skip_reason(
                    state,
                    &statuses(&[DependencyId::Python]),
                    release_gate(),
                    false,
                ),
                Some(DepsAutoInstallSkip::RuntimeNotReady)
            );
        }
    }

    #[test]
    fn does_nothing_when_everything_is_installed() {
        assert_eq!(
            deps_auto_install_skip_reason(
                RuntimeState::Healthy,
                &statuses(&[]),
                release_gate(),
                false
            ),
            Some(DepsAutoInstallSkip::AlreadyInstalled)
        );
    }

    #[test]
    fn runs_at_most_once_per_process() {
        assert_eq!(
            deps_auto_install_skip_reason(
                RuntimeState::Healthy,
                &statuses(&[DependencyId::Python]),
                release_gate(),
                true,
            ),
            Some(DepsAutoInstallSkip::AlreadyAttempted)
        );
    }
}
