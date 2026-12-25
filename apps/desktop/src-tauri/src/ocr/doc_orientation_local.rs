//! Where the PP-LCNet document orientation model lives, for the image
//! preprocessing command.
//!
//! Pro ships it inside the installer (`resources/models/ocr`), found the same
//! way the light OCR finds it. Lite ships no copy: it downloads the upstream
//! file pinned below into `<models>/doc-orientation/`, with the user's consent,
//! and only trusts it once its size and SHA-256 match.
//!
//! Pro bundles the very same file (`resources/models/ocr`, pinned in
//! `binary-provenance.json`), so both variants classify alike.

use std::path::{Path, PathBuf};

use crate::llm::download::ModelFile;

#[cfg(any(not(feature = "local-ml"), test))]
use super::ppocr_v6_local::{REPO, REVISION};

/// Upstream `PP-LCNet_x1_0_doc_ori.mnn` (Apache-2.0), pinned by size and hash.
pub const MODEL: ModelFile = ModelFile {
    filename: super::paddle::ORI_MODEL_FILENAME,
    size: 6_714_052,
    sha256: "0c1af790779b9b40f89687c96a0b3f64b75a93eb59e2b53e8d223c80c5061474",
};

/// Folder under the app models directory that holds the Lite download.
#[cfg(any(not(feature = "local-ml"), test))]
pub const MODELS_SUBDIR: &str = "doc-orientation";

/// Scope of the download events: `doc-orientation:download_progress` and
/// `doc-orientation:download_complete`, with the payloads the PP-OCRv6 Tiny
/// download emits under `ppocr-v6:`.
#[cfg(any(not(feature = "local-ml"), test))]
pub const EVENT_SCOPE: &str = "doc-orientation";

/// Download URL of the pinned model.
#[cfg(any(not(feature = "local-ml"), test))]
pub fn url() -> String {
    format!(
        "https://raw.githubusercontent.com/{REPO}/{REVISION}/models/{}",
        MODEL.filename
    )
}

/// `<cache>/models/doc-orientation`, next to the other local models.
#[cfg(any(not(feature = "local-ml"), test))]
pub fn models_dir(db_path: &Path) -> PathBuf {
    crate::path_utils::models_dir(db_path).join(MODELS_SUBDIR)
}

/// What the viewer needs to offer the preprocessing button.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocOrientationStatus {
    /// The model is on disk and usable.
    pub installed: bool,
    /// It ships inside the installer (Pro), so there is nothing to download.
    pub bundled: bool,
    /// Bytes a download fetches: the pinned size on Lite, 0 when bundled.
    pub bytes: u64,
}

/// Whether `file` is in `dir` with its pinned size and SHA-256. Read-only.
#[cfg(any(not(feature = "local-ml"), test))]
fn verified(dir: &Path, file: &ModelFile) -> bool {
    crate::llm::download::file_matches(&dir.join(file.filename), file).is_ok()
}

/// The status of the model for the database at `db_path`.
pub fn status(db_path: &Path) -> DocOrientationStatus {
    #[cfg(feature = "local-ml")]
    {
        let _ = db_path;
        DocOrientationStatus {
            installed: true,
            bundled: true,
            bytes: 0,
        }
    }
    #[cfg(not(feature = "local-ml"))]
    {
        DocOrientationStatus {
            installed: verified(&models_dir(db_path), &MODEL),
            bundled: false,
            bytes: MODEL.size,
        }
    }
}

/// The model file to load, or `None` when the build has no usable copy.
///
/// Pro resolves the bundled directory like the light OCR provider does; Lite
/// uses the download once it verifies.
pub(crate) fn model_path(app_handle: &tauri::AppHandle, db_path: &Path) -> Option<PathBuf> {
    #[cfg(feature = "local-ml")]
    {
        let _ = db_path;
        let path = super::resolve_paddle_model_dir(app_handle).join(MODEL.filename);
        path.is_file().then_some(path)
    }
    #[cfg(not(feature = "local-ml"))]
    {
        let _ = app_handle;
        engine_model_path(db_path)
    }
}

/// The app whose bundled model the shared OCRL engine uses in Pro. That engine
/// only knows the archive path, and the bundled folder needs the app.
#[cfg(feature = "local-ml")]
static APP: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();

/// Called once at startup.
#[cfg(feature = "local-ml")]
pub(crate) fn register_app(app_handle: &tauri::AppHandle) {
    let _ = APP.set(app_handle.clone());
}

/// [`model_path`] for a caller that has no app handle.
pub(crate) fn engine_model_path(db_path: &Path) -> Option<PathBuf> {
    #[cfg(feature = "local-ml")]
    {
        model_path(APP.get()?, db_path)
    }
    #[cfg(not(feature = "local-ml"))]
    {
        let dir = models_dir(db_path);
        verified(&dir, &MODEL).then(|| dir.join(MODEL.filename))
    }
}

/// Lite's install: `fetch` downloads the model when it is missing or does not
/// match, then it must match its pinned size and SHA-256. A fetched file with
/// other bytes is removed and refused. `"complete"` after a download,
/// `"already complete"` when it was already good.
#[cfg(any(not(feature = "local-ml"), test))]
pub(crate) fn install(
    dir: &Path,
    fetch: impl FnOnce(&[ModelFile]) -> Result<(), String>,
) -> Result<&'static str, String> {
    super::ppocr_v6_local::install_verified(dir, &[MODEL], fetch)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pinned file whose bytes are `b"abc"`.
    const ABC: ModelFile = ModelFile {
        filename: "abc.mnn",
        size: 3,
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    };

    #[test]
    fn the_pin_is_the_upstream_file_the_decision_names() {
        assert_eq!(MODEL.filename, "PP-LCNet_x1_0_doc_ori.mnn");
        assert_eq!(MODEL.size, 6_714_052);
        assert_eq!(
            MODEL.sha256,
            "0c1af790779b9b40f89687c96a0b3f64b75a93eb59e2b53e8d223c80c5061474"
        );
        assert_eq!(
            url(),
            "https://raw.githubusercontent.com/zibo-chen/rust-paddle-ocr/664a945953e46186b37203fa4902a20d60a32809/models/PP-LCNet_x1_0_doc_ori.mnn"
        );
    }

    #[test]
    fn the_bundled_model_is_the_pinned_upstream_file() {
        let bundled = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("models")
            .join("ocr");
        assert_eq!(
            crate::llm::download::file_matches(&bundled.join(MODEL.filename), &MODEL),
            Ok(())
        );
    }

    #[test]
    fn progress_is_emitted_under_the_doc_orientation_scope() {
        assert_eq!(
            format!("{EVENT_SCOPE}:download_progress"),
            "doc-orientation:download_progress"
        );
    }

    #[test]
    fn the_lite_download_goes_next_to_the_other_local_models() {
        let root = tempfile::tempdir().unwrap();
        let dir = models_dir(&root.path().join("entropia.sqlite"));
        assert!(
            dir.ends_with("models/doc-orientation") || dir.ends_with(r"models\doc-orientation")
        );
    }

    #[test]
    fn the_status_serializes_with_the_contract_keys() {
        let json = serde_json::to_value(DocOrientationStatus {
            installed: true,
            bundled: false,
            bytes: 7,
        })
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "installed": true, "bundled": false, "bytes": 7 })
        );
    }

    #[test]
    fn without_a_model_on_disk_the_status_offers_the_download_on_lite_only() {
        let root = tempfile::tempdir().unwrap();
        let status = status(&root.path().join("entropia.sqlite"));
        if cfg!(feature = "local-ml") {
            assert_eq!(
                status,
                DocOrientationStatus {
                    installed: true,
                    bundled: true,
                    bytes: 0
                }
            );
        } else {
            assert_eq!(
                status,
                DocOrientationStatus {
                    installed: false,
                    bundled: false,
                    bytes: 6_714_052
                }
            );
        }
    }

    #[cfg(not(feature = "local-ml"))]
    #[test]
    fn a_file_of_the_pinned_size_with_other_bytes_is_not_installed() {
        let root = tempfile::tempdir().unwrap();
        let db = root.path().join("entropia.sqlite");
        let dir = models_dir(&db);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::File::create(dir.join(MODEL.filename))
            .unwrap()
            .set_len(MODEL.size)
            .unwrap();

        assert!(!status(&db).installed);
        // Reading the status never deletes anything.
        assert!(dir.join(MODEL.filename).is_file());
    }

    #[test]
    fn only_a_file_matching_size_and_hash_counts_as_installed() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!verified(dir.path(), &ABC));
        std::fs::write(dir.path().join(ABC.filename), b"abd").unwrap();
        assert!(!verified(dir.path(), &ABC));
        std::fs::write(dir.path().join(ABC.filename), b"abc").unwrap();
        assert!(verified(dir.path(), &ABC));
    }

    #[test]
    fn a_download_that_does_not_match_the_pin_is_refused_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(MODEL.filename);

        // Wrong size.
        let error = install(dir.path(), |missing| {
            assert_eq!(missing, [MODEL]);
            std::fs::write(&path, b"truncated").map_err(|e| e.to_string())
        })
        .unwrap_err();
        assert!(error.contains("no coincide"), "{error}");
        assert!(!path.exists());

        // Right size, other bytes.
        let error = install(dir.path(), |_| {
            std::fs::File::create(&path)
                .and_then(|file| file.set_len(MODEL.size))
                .map_err(|e| e.to_string())
        })
        .unwrap_err();
        assert!(error.contains("no coincide"), "{error}");
        assert!(!path.exists());
    }

    #[test]
    fn a_failed_download_is_reported_and_leaves_nothing_installed() {
        let dir = tempfile::tempdir().unwrap();

        let outcome = install(dir.path(), |_| Err("sin red".to_string()));

        assert_eq!(outcome, Err("sin red".to_string()));
        assert!(!dir.path().join(MODEL.filename).exists());
    }
}
