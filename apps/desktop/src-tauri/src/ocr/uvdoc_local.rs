//! Pinned, on-demand UVDoc model shared by Pro and Lite.
//!
//! UVDoc is only run after an explicit image-viewer action. The model is never
//! downloaded by the unwarp command itself.

use std::path::{Path, PathBuf};

use crate::llm::download::ModelFile;

/// HeOCR UVDoc FP32 MNN model, pinned to the release artifact (MIT).
pub const MODEL: ModelFile = ModelFile {
    filename: "uvdoc-heocr-fp32.mnn",
    size: 31_584_176,
    sha256: "e10cfcee8c3e2b1cd92ef78a8c454195ae72d7237fc83a83e0cc7d007cd5a22a",
};

/// Folder under the app models directory that holds the download.
pub const MODELS_SUBDIR: &str = "uvdoc";

/// Scope used by the pinned downloader for its progress/completion events.
pub const EVENT_SCOPE: &str = "uvdoc";

/// Pinned release URL for the MNN model.
pub fn url() -> String {
    format!(
        "https://github.com/HumaLab/EntropIA-Pro-Lite/releases/download/models-preprocess-v1/{}",
        MODEL.filename
    )
}

/// `<cache>/models/uvdoc`.
pub fn models_dir(db_path: &Path) -> PathBuf {
    crate::path_utils::models_dir(db_path).join(MODELS_SUBDIR)
}

/// What the image viewer needs to offer the optional model download.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UvdocStatus {
    /// The model is on disk and matches its pinned size and SHA-256.
    pub installed: bool,
    /// Bytes in the pinned model download.
    pub bytes: u64,
}

fn verified(path: &Path) -> bool {
    crate::llm::download::file_matches(path, &MODEL).is_ok()
}

/// Read-only status for the model belonging to `db_path`.
pub fn status(db_path: &Path) -> UvdocStatus {
    UvdocStatus {
        installed: verified(&models_dir(db_path).join(MODEL.filename)),
        bytes: MODEL.size,
    }
}

/// The model path only when its bytes still match the release pin.
pub(crate) fn model_path(db_path: &Path) -> Option<PathBuf> {
    let path = models_dir(db_path).join(MODEL.filename);
    verified(&path).then_some(path)
}

/// Install a verified copy into `dir`, fetching only files that fail the pin.
pub(crate) fn install(
    dir: &Path,
    fetch: impl FnOnce(&[ModelFile]) -> Result<(), String>,
) -> Result<&'static str, String> {
    super::ppocr_v6_local::install_verified(dir, &[MODEL], fetch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::download::ModelFile;

    #[test]
    fn the_model_pin_matches_the_release_contract() {
        assert_eq!(MODEL.filename, "uvdoc-heocr-fp32.mnn");
        assert_eq!(MODEL.size, 31_584_176);
        assert_eq!(
            MODEL.sha256,
            "e10cfcee8c3e2b1cd92ef78a8c454195ae72d7237fc83a83e0cc7d007cd5a22a"
        );
        assert_eq!(
            url(),
            "https://github.com/HumaLab/EntropIA-Pro-Lite/releases/download/models-preprocess-v1/uvdoc-heocr-fp32.mnn"
        );
    }

    #[test]
    fn absent_model_status_offers_the_pinned_download() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("entropia.sqlite");

        assert_eq!(
            status(&db_path),
            UvdocStatus {
                installed: false,
                bytes: MODEL.size,
            }
        );
        assert_eq!(model_path(&db_path), None);
        assert!(
            models_dir(&db_path).ends_with("models/uvdoc")
                || models_dir(&db_path).ends_with(r"models\uvdoc")
        );
    }

    #[test]
    fn wrong_hash_status_is_read_only_and_does_not_claim_installed() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("entropia.sqlite");
        let model_dir = models_dir(&db_path);
        std::fs::create_dir_all(&model_dir).unwrap();
        let path = model_dir.join(MODEL.filename);
        std::fs::File::create(&path)
            .unwrap()
            .set_len(MODEL.size)
            .unwrap();

        assert!(!status(&db_path).installed);
        assert_eq!(model_path(&db_path), None);
        assert!(path.is_file(), "status must not remove an invalid file");
    }

    #[test]
    fn install_refuses_wrong_size_and_wrong_hash() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(MODEL.filename);

        let error = install(dir.path(), |_| {
            std::fs::write(&path, b"truncated").map_err(|error| error.to_string())
        })
        .unwrap_err();
        assert!(error.contains("no coincide"), "{error}");
        assert!(!path.exists());

        const WRONG_HASH: ModelFile = ModelFile {
            filename: "wrong-hash.mnn",
            size: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        };
        let mismatch =
            super::super::ppocr_v6_local::install_verified(dir.path(), &[WRONG_HASH], |_| {
                std::fs::write(dir.path().join(WRONG_HASH.filename), b"abd")
                    .map_err(|error| error.to_string())
            })
            .unwrap_err();
        assert!(mismatch.contains("no coincide"), "{mismatch}");
        assert!(!dir.path().join(WRONG_HASH.filename).exists());
    }

    #[test]
    fn install_refuses_a_wrong_hash_for_the_uvdoc_pin() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(MODEL.filename);

        let error = install(dir.path(), |_| {
            std::fs::File::create(&path)
                .and_then(|file| file.set_len(MODEL.size))
                .map_err(|error| error.to_string())
        })
        .unwrap_err();

        assert!(error.contains("no coincide"), "{error}");
        assert!(!path.exists());
    }

    #[test]
    fn progress_and_completion_events_use_the_uvdoc_scope() {
        assert_eq!(EVENT_SCOPE, "uvdoc");
        assert_eq!(
            format!("{EVENT_SCOPE}:download_progress"),
            "uvdoc:download_progress"
        );
        assert_eq!(
            format!("{EVENT_SCOPE}:download_complete"),
            "uvdoc:download_complete"
        );
    }
}
