//! Cloud sync client module (DESIGN §3). Owns the local `sync_*` schema and the
//! capture triggers. The sync engine opens its OWN SQLite connection and never
//! contends on `ui_conn`.

pub mod apply;
pub(crate) mod asset_files;
pub mod blobs;
pub mod capture;
pub mod cascade;
pub mod commands;
pub mod derived;
pub mod derived_gate;
pub(crate) mod derived_transport;
#[cfg(test)]
mod derived_transport_tests;
pub mod engine;
pub(crate) mod entity_aliases;
#[cfg(test)]
mod entity_aliases_tests;
pub mod http;
pub mod pull;
pub mod push;
pub(crate) mod research_blobs;
pub(crate) mod research_capture;
pub(crate) mod research_cycle;
pub(crate) mod research_envelope;
pub(crate) mod research_pull;
pub(crate) mod research_receive;
pub(crate) mod research_transport;
pub mod schema;
#[cfg(test)]
mod scope_tests;
pub mod session;
pub(crate) mod space;
#[cfg(test)]
mod space_tests;
pub(crate) mod web_blobs;
pub(crate) mod web_capture;
pub(crate) mod writing_blobs;
pub(crate) mod writing_cycle;
pub(crate) mod writing_pull;
pub(crate) mod writing_push;
pub(crate) mod writing_receive;

#[cfg(test)]
mod research_blobs_tests;
#[cfg(test)]
mod research_capture_tests;
#[cfg(test)]
mod research_cycle_tests;
#[cfg(test)]
mod research_envelope_tests;
#[cfg(test)]
mod research_pull_tests;
#[cfg(test)]
mod research_receive_tests;
#[cfg(test)]
mod research_transport_tests;
#[cfg(test)]
pub mod test_support;
#[cfg(test)]
mod web_blobs_tests;
#[cfg(test)]
mod web_capture_tests;
#[cfg(test)]
mod writing_blobs_tests;
#[cfg(test)]
mod writing_cycle_tests;
#[cfg(test)]
mod writing_pull_tests;
#[cfg(test)]
mod writing_push_tests;
#[cfg(test)]
mod writing_receive_tests;

use rusqlite::Connection;
use tauri::{AppHandle, State};

use crate::db::state::AppDbState;

/// Opens a dedicated sync connection. The sync module must never share
/// `ui_conn`/`worker_conn` (DESIGN §3, house rules), so it gets its own — but
/// configured like every other one, by [`crate::db::open`]. Shared by the
/// capture bootstrap and the session/push commands.
pub(crate) fn open_sync_connection(db_path: &std::path::Path) -> Result<Connection, String> {
    crate::db::open::open_archive_connection(db_path)
        .map_err(|e| format!("[sync] failed to open sync connection: {e}"))
}

/// Ensures the sync schema and the 57 capture triggers on a fresh connection.
/// Shared by the Tauri command and the Rust `setup()` bootstrap so both paths
/// run identical logic.
pub fn ensure_capture_on_path(db_path: &std::path::Path) -> Result<(), String> {
    let conn = open_sync_connection(db_path)?;
    capture::ensure_capture(&conn)
}

/// Tauri command: ensure the sync schema + capture triggers are installed
/// (DESIGN §6.1). Called by the frontend right after `initStore()` resolves
/// (so JS migrations have finished) and by Rust `setup()` after all
/// `ensure_*`/`migrate_*` patches. Opens its own connection on the blocking
/// pool — it never touches `ui_conn`.
#[tauri::command]
pub async fn sync_ensure_capture(db: State<'_, AppDbState>) -> Result<(), String> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || ensure_capture_on_path(&db_path))
        .await
        .map_err(|e| format!("[sync] ensure_capture task failed: {e}"))?
}

/// Tauri command: resets `uploaded=0` for every owned asset so the next push
/// re-confirms each blob via HEAD/PUT (DESIGN §7). Repopulates a restored server
/// (HEAD answers from the filesystem). Opens its own connection on the blocking
/// pool. Returns the number of blob index rows reset.
#[tauri::command]
pub async fn sync_reverify_blobs(
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<usize, String> {
    let db_path = db.db_path.clone();
    let reset = tokio::task::spawn_blocking(move || -> Result<usize, String> {
        let conn = open_sync_connection(&db_path)?;
        blobs::reverify_all_blobs(&conn)
    })
    .await
    .map_err(|e| format!("[sync] reverify_blobs task failed: {e}"))??;
    crate::app_logs::info(
        &app_handle,
        "sync",
        format!("Re-verificación de blobs: {reset} marcados para re-subir"),
    );
    Ok(reset)
}
