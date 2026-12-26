//! Where a file dialog starts.
//!
//! Windows remembers the last folder per app, but with nothing to remember it
//! falls back to the working directory, and a Microsoft Store app starts in
//! `C:\Windows\System32`.

use std::path::{Path, PathBuf};

use tauri::Manager;

/// The last folder the person used while it still exists, else Documents.
fn start_folder(last: Option<&Path>, documents: Option<PathBuf>) -> Option<PathBuf> {
    last.filter(|folder| folder.is_absolute() && folder.is_dir())
        .map(Path::to_path_buf)
        .or_else(|| documents.filter(|folder| folder.is_dir()))
}

/// Asked before every file dialog. Runs off the main thread: the last folder
/// may be on a network drive that is slow to answer.
#[tauri::command]
pub(crate) async fn dialog_start_folder(
    last: Option<String>,
    app_handle: tauri::AppHandle,
) -> Option<String> {
    let documents = app_handle.path().document_dir().ok();
    tokio::task::spawn_blocking(move || {
        start_folder(last.as_deref().map(Path::new), documents)
            .map(|folder| folder.to_string_lossy().into_owned())
    })
    .await
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_folder_wins_while_it_exists() {
        let last = tempfile::tempdir().unwrap();
        let documents = tempfile::tempdir().unwrap();
        assert_eq!(
            start_folder(Some(last.path()), Some(documents.path().into())),
            Some(last.path().into())
        );
    }

    #[test]
    fn documents_replaces_a_folder_that_is_gone_or_was_never_used() {
        let documents = tempfile::tempdir().unwrap();
        let gone = documents.path().join("gone");
        let expected = Some(documents.path().to_path_buf());
        assert_eq!(start_folder(Some(&gone), expected.clone()), expected);
        assert_eq!(start_folder(None, expected.clone()), expected);
    }

    #[test]
    fn a_relative_folder_never_resolves_against_the_working_directory() {
        assert_eq!(start_folder(Some(Path::new(".")), None), None);
    }
}
