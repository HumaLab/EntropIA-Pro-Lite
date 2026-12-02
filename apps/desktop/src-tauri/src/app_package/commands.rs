//! Tauri commands for EntropIA App packages. The interface first inspects
//! (validation and plan, nothing written), shows the fingerprint, and then
//! imports with that fingerprint so a package changed in between is refused.

use std::path::{Path, PathBuf};

use tauri::State;

use super::import::{import, inspect, Summary};
use super::validate::Limits;
use crate::db::state::AppDbState;

fn data_dir(db: &AppDbState) -> Result<PathBuf, String> {
    db.db_path
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "unavailable: the archive folder is unknown".to_string())
}

async fn blocking<F, T>(task: F) -> Result<T, String>
where
    F: FnOnce() -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(task)
        .await
        .map_err(|error| format!("app package task failed: {error}"))?
}

/// Validate a package and tell what importing it would do. Writes nothing.
#[tauri::command]
pub async fn app_package_inspect(
    path: String,
    db: State<'_, AppDbState>,
) -> Result<Summary, String> {
    let conn = crate::db::open::open_archive_connection(&db.db_path)?;
    blocking(move || inspect(&conn, Path::new(&path), &Limits::default())).await
}

/// Import a package inspected before; `fingerprint` is the one shown then.
#[tauri::command]
pub async fn app_package_import(
    path: String,
    fingerprint: String,
    db: State<'_, AppDbState>,
) -> Result<Summary, String> {
    let conn = crate::db::open::open_archive_connection(&db.db_path)?;
    let data_dir = data_dir(&db)?;
    blocking(move || {
        import(
            &conn,
            &data_dir,
            Path::new(&path),
            &Limits::default(),
            Some(&fingerprint),
        )
    })
    .await
}
