//! Pinned, on-demand DocQuadNet model shared by Pro and Lite.
//!
//! Unlike the bundled orientation model, DocQuadNet is downloaded only when
//! requested. Both variants use `<models>/doc-quad/` and the same verified
//! install path; inference never opens an unverified file.

use std::path::{Path, PathBuf};

use crate::llm::download::ModelFile;

/// DocQuadNet-256 v4 FP32 MNN model, pinned to the release artifact.
pub const MODEL: ModelFile = ModelFile {
    filename: "docquadnet256-entropia-v4.mnn",
    size: 13_308_940,
    sha256: "dd2b9c726e06870ec12654885a5a1f4861649e8bcb6b63a95fa502cc127b3859",
};

/// Folder under the app models directory that holds the download.
pub const MODELS_SUBDIR: &str = "doc-quad";

/// Scope of the download events emitted by `download_pinned_file`.
pub const EVENT_SCOPE: &str = "doc-quad";

/// Pinned release URL for the MNN model.
pub fn url() -> String {
    format!(
        "https://github.com/HumaLab/EntropIA-Pro-Lite/releases/download/models-preprocess-v1/{}",
        MODEL.filename
    )
}

/// `<cache>/models/doc-quad`.
pub fn models_dir(db_path: &Path) -> PathBuf {
    crate::path_utils::models_dir(db_path).join(MODELS_SUBDIR)
}

/// What the viewer needs to offer the model download.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocQuadStatus {
    /// The model is on disk and matches its pinned size and SHA-256.
    pub installed: bool,
    /// Bytes in the pinned model download.
    pub bytes: u64,
}

fn verified(path: &Path) -> bool {
    crate::llm::download::file_matches(path, &MODEL).is_ok()
}

/// Read-only status for the model belonging to `db_path`.
pub fn status(db_path: &Path) -> DocQuadStatus {
    DocQuadStatus {
        installed: verified(&models_dir(db_path).join(MODEL.filename)),
        bytes: MODEL.size,
    }
}

/// The model path only when its bytes still match the release pin.
pub(crate) fn model_path(db_path: &Path) -> Option<PathBuf> {
    let path = models_dir(db_path).join(MODEL.filename);
    verified(&path).then_some(path)
}

/// Fetch only files that fail their pin, then verify the full install through
/// the same package installer used by PP-OCRv6 Tiny on both variants.
pub(crate) fn install(
    dir: &Path,
    fetch: impl FnOnce(&[ModelFile]) -> Result<(), String>,
) -> Result<&'static str, String> {
    install_with(dir, MODEL, fetch)
}

fn install_with(
    dir: &Path,
    model: ModelFile,
    fetch: impl FnOnce(&[ModelFile]) -> Result<(), String>,
) -> Result<&'static str, String> {
    super::ppocr_v6_local::install_verified(dir, &[model], fetch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::download::ModelFile;

    #[test]
    fn the_model_pin_matches_the_release_contract() {
        assert_eq!(MODEL.filename, "docquadnet256-entropia-v4.mnn");
        assert_eq!(MODEL.size, 13_308_940);
        assert_eq!(
            MODEL.sha256,
            "dd2b9c726e06870ec12654885a5a1f4861649e8bcb6b63a95fa502cc127b3859"
        );
        assert_eq!(
            url(),
            "https://github.com/HumaLab/EntropIA-Pro-Lite/releases/download/models-preprocess-v1/docquadnet256-entropia-v4.mnn"
        );
    }

    #[test]
    fn the_model_lives_under_models_doc_quad_for_every_variant() {
        let dir = tempfile::tempdir().unwrap();
        let path = models_dir(&dir.path().join("entropia.sqlite"));
        assert!(path.ends_with("models/doc-quad") || path.ends_with(r"models\doc-quad"));
        assert_eq!(model_path(&dir.path().join("entropia.sqlite")), None);
    }

    #[test]
    fn absent_model_status_offers_the_pinned_download() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            status(&dir.path().join("entropia.sqlite")),
            DocQuadStatus {
                installed: false,
                bytes: MODEL.size,
            }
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
    fn install_uses_the_pinned_model_and_is_idempotent() {
        const ABC: ModelFile = ModelFile {
            filename: "abc.mnn",
            size: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        };
        let dir = tempfile::tempdir().unwrap();
        let outcome = install_with(dir.path(), ABC, |missing| {
            assert_eq!(missing, [ABC]);
            std::fs::write(dir.path().join(ABC.filename), b"abc").map_err(|error| error.to_string())
        });
        assert_eq!(outcome, Ok("complete"));
        assert_eq!(
            install_with(dir.path(), ABC, |_| panic!("already installed")),
            Ok("already complete")
        );
    }

    #[test]
    fn progress_events_use_the_doc_quad_scope() {
        assert_eq!(EVENT_SCOPE, "doc-quad");
        assert_eq!(
            format!("{EVENT_SCOPE}:download_progress"),
            "doc-quad:download_progress"
        );
        assert_eq!(
            format!("{EVENT_SCOPE}:download_complete"),
            "doc-quad:download_complete"
        );
    }
}
