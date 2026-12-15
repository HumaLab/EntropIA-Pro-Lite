//! The optional PP-OCRv6 Tiny recognition profile for OCRL. Pro downloads
//! the Tiny files; Lite installs those and PP-DocLayoutV4 as one pinned package.
//!
//! The files are the MNN conversions `ocr-rs` publishes (Apache-2.0); Paddle
//! publishes only the original inference weights. v5 Latin stays bundled and
//! remains the default profile.

use std::path::{Path, PathBuf};

use crate::llm::download::ModelFile;
#[cfg(any(not(feature = "local-ml"), test))]
use crate::llm::download::{file_matches, verify_download};

/// Repository and commit the files download from, so a later push cannot
/// change them.
pub const REPO: &str = "zibo-chen/rust-paddle-ocr";
pub const REVISION: &str = "664a945953e46186b37203fa4902a20d60a32809";

pub const DET: ModelFile = ModelFile {
    filename: "PP-OCRv6_tiny_det.mnn",
    size: 901_896,
    sha256: "7fab7b858f136bc93a760bdca66aaf25f0ff10accabb31e6ef853a897fb9cfec",
};
pub const REC: ModelFile = ModelFile {
    filename: "PP-OCRv6_tiny_rec.mnn",
    size: 2_251_616,
    sha256: "0a43c3c979a98b905f5e84913209998f510189419b5a5d4152bbb01ce8d17a93",
};
pub const KEYS: ModelFile = ModelFile {
    filename: "ppocr_keys_v6_tiny.txt",
    size: 27_156,
    sha256: "c5cbe34ef40c29c4df07ed012bf96569cb69a2d2a01a07027e9f13cb832bd9cd",
};
pub const FILES: [ModelFile; 3] = [DET, REC, KEYS];

#[cfg(not(feature = "local-ml"))]
const LAYOUT_V4: ModelFile = ModelFile {
    filename: "PP-DocLayoutV4_official_fp16.mnn",
    size: 67_061_996,
    sha256: "0f3ff662a4e4bdc13e5b9330826c05aabdeab209c220c50bf883025a1c3d102d",
};

#[cfg(feature = "local-ml")]
pub const PACKAGE_FILES: [ModelFile; 3] = FILES;
#[cfg(not(feature = "local-ml"))]
pub const PACKAGE_FILES: [ModelFile; 4] = [DET, REC, KEYS, LAYOUT_V4];

/// Folder under the app models directory that holds the package.
pub const MODELS_SUBDIR: &str = "ppocr-v6-tiny";

/// Download URL of `file` from its pinned source.
pub fn url(file: &ModelFile) -> String {
    #[cfg(not(feature = "local-ml"))]
    if file.filename == LAYOUT_V4.filename {
        return format!(
            "https://github.com/HumaLab/EntropIA-Pro-Lite/releases/download/models-ocrl-v1/{}",
            file.filename
        );
    }
    format!(
        "https://raw.githubusercontent.com/{REPO}/{REVISION}/models/{}",
        file.filename
    )
}

/// `<cache>/models/ppocr-v6-tiny`, next to the other local models.
pub fn models_dir(db_path: &Path) -> PathBuf {
    crate::path_utils::models_dir(db_path).join(MODELS_SUBDIR)
}

/// Whether `file` is in `dir` at its pinned size. The hash is checked once,
/// right after the download.
fn installed(dir: &Path, file: &ModelFile) -> bool {
    std::fs::metadata(dir.join(file.filename))
        .is_ok_and(|meta| meta.is_file() && meta.len() == file.size)
}

/// Missing Tiny recognizer files, for the existing OCRL profile resolver.
#[cfg(any(feature = "paddle-ocr", test))]
pub fn missing_files(dir: &Path) -> Vec<ModelFile> {
    FILES
        .into_iter()
        .filter(|file| !installed(dir, file))
        .collect()
}

/// Bytes a download into `dir` still has to fetch.
#[cfg(any(feature = "local-ml", test))]
pub fn missing_bytes(dir: &Path) -> u64 {
    missing_files(dir).iter().map(|file| file.size).sum()
}

/// The files `dir` lacks or has with the wrong size or SHA-256. Read-only.
#[cfg(any(not(feature = "local-ml"), test))]
fn unverified_files(dir: &Path, files: &[ModelFile]) -> Vec<ModelFile> {
    files
        .iter()
        .copied()
        .filter(|file| {
            !installed(dir, file) || file_matches(&dir.join(file.filename), file).is_err()
        })
        .collect()
}

#[cfg(any(not(feature = "local-ml"), test))]
static PACKAGE_INSTALL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Lite's install: `fetch` downloads the files that fail their check into
/// `dir`, then every one of them must match its pinned size and SHA-256.
/// `"complete"` only after that check, `"already complete"` when every file
/// already passed it. A fetched file with other bytes is removed and refused.
#[cfg(any(not(feature = "local-ml"), test))]
pub(crate) fn install_verified(
    dir: &Path,
    files: &[ModelFile],
    fetch: impl FnOnce(&[ModelFile]) -> Result<(), String>,
) -> Result<&'static str, String> {
    let _guard = PACKAGE_INSTALL.lock().map_err(|error| error.to_string())?;
    let missing = unverified_files(dir, files);
    if missing.is_empty() {
        return Ok("already complete");
    }
    // The pinned downloader skips final paths that already exist. Clear only
    // invalid final files; leave any partials to the downloader.
    for file in &missing {
        let path = dir.join(file.filename);
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("No se pudo borrar {}: {error}", path.display())),
        }
    }
    fetch(&missing)?;
    for file in files {
        verify_download(&dir.join(file.filename), file)?;
    }
    Ok("complete")
}

/// Read the exact pinned bytes to pass to MNN, without staging a file.
#[cfg(not(feature = "local-ml"))]
pub(crate) fn read_layout_v4_model(dir: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read as _;

    let unavailable = |detail: &dyn std::fmt::Display| {
        format!("configuration: PP-DocLayoutV4 no está disponible: {detail}. Volvé a descargar el paquete de OCRL.")
    };
    let source = dir.join(LAYOUT_V4.filename);
    let mut input = std::fs::File::open(source)
        .map_err(|error| unavailable(&error))?
        .take(LAYOUT_V4.size + 1);
    let mut bytes = Vec::new();
    input
        .read_to_end(&mut bytes)
        .map_err(|error| unavailable(&error))?;
    if bytes.len() as u64 != LAYOUT_V4.size
        || crate::asset_history::sha256_hex(&bytes) != LAYOUT_V4.sha256
    {
        return Err(unavailable(&"tamaño o huella distintos"));
    }
    Ok(bytes)
}

pub(crate) fn delete_package(dir: &Path) -> Result<u64, String> {
    crate::llm::download::delete_model_files(dir, &PACKAGE_FILES.map(|file| file.filename))
}

/// What the Settings UI shows about the v6 Tiny install.
#[derive(Clone, Debug, serde::Serialize)]
pub struct PpocrV6LocalInfo {
    pub installed: bool,
    /// Total pinned package size, for the download button.
    pub download_bytes: u64,
    pub models_dir: String,
    pub repo_url: String,
}

/// Inspect the install without loading anything.
pub fn local_info(db_path: &Path) -> PpocrV6LocalInfo {
    let dir = models_dir(db_path);
    #[cfg(feature = "local-ml")]
    let installed = missing_files(&dir).is_empty();
    #[cfg(not(feature = "local-ml"))]
    let installed = unverified_files(&dir, &PACKAGE_FILES).is_empty();
    PpocrV6LocalInfo {
        installed,
        download_bytes: PACKAGE_FILES.iter().map(|file| file.size).sum(),
        models_dir: dir.display().to_string(),
        repo_url: format!("https://github.com/{REPO}/tree/{REVISION}/models"),
    }
}

#[cfg(test)]
mod tests {
    use super::super::paddle::RecProfile;
    use super::*;

    #[test]
    fn the_pinned_files_are_the_ones_the_v6_profile_loads() {
        assert_eq!(FILES.map(|file| file.filename), RecProfile::V6Tiny.files());
    }

    #[test]
    fn urls_point_at_the_pinned_commit() {
        assert_eq!(
            url(&DET),
            "https://raw.githubusercontent.com/zibo-chen/rust-paddle-ocr/664a945953e46186b37203fa4902a20d60a32809/models/PP-OCRv6_tiny_det.mnn"
        );
    }

    #[test]
    fn only_files_at_their_pinned_size_count_as_installed() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(missing_files(dir.path()).len(), 3);
        assert_eq!(missing_bytes(dir.path()), 901_896 + 2_251_616 + 27_156);

        std::fs::write(dir.path().join(KEYS.filename), vec![b'x'; 27_156]).unwrap();
        std::fs::write(dir.path().join(DET.filename), b"partial").unwrap();
        assert_eq!(
            missing_files(dir.path())
                .iter()
                .map(|file| file.filename)
                .collect::<Vec<_>>(),
            [DET.filename, REC.filename]
        );
    }

    #[test]
    fn info_reports_an_incomplete_install() {
        let dir = tempfile::tempdir().unwrap();
        let info = local_info(&dir.path().join("entropia.sqlite"));
        assert!(!info.installed);
        let expected_bytes = if cfg!(feature = "local-ml") {
            3_180_668
        } else {
            70_242_664
        };
        assert_eq!(info.download_bytes, expected_bytes);
        assert!(info.models_dir.ends_with(MODELS_SUBDIR));
    }

    const V4_FILENAME: &str = "PP-DocLayoutV4_official_fp16.mnn";

    #[test]
    fn the_download_package_keeps_the_tiny_pins_and_adds_v4_only_on_lite() {
        assert_eq!(&PACKAGE_FILES[..FILES.len()], &FILES);
        if cfg!(feature = "local-ml") {
            assert_eq!(PACKAGE_FILES.as_slice(), &FILES);
        } else {
            assert_eq!(PACKAGE_FILES.len(), 4);
            let layout = PACKAGE_FILES.last().unwrap();
            assert_eq!(layout.filename, V4_FILENAME);
            assert_eq!(layout.size, 67_061_996);
            assert_eq!(
                layout.sha256,
                "0f3ff662a4e4bdc13e5b9330826c05aabdeab209c220c50bf883025a1c3d102d"
            );
            assert_eq!(
                url(layout),
                "https://github.com/HumaLab/EntropIA-Pro-Lite/releases/download/models-ocrl-v1/PP-DocLayoutV4_official_fp16.mnn"
            );
        }
    }

    #[test]
    fn inventory_with_only_tiny_at_its_pinned_sizes_is_ready_only_on_pro() {
        let root = tempfile::tempdir().unwrap();
        let db = root.path().join("entropia.sqlite");
        let dir = models_dir(&db);
        std::fs::create_dir_all(&dir).unwrap();
        for file in FILES {
            std::fs::File::create(dir.join(file.filename))
                .unwrap()
                .set_len(file.size)
                .unwrap();
        }

        assert_eq!(local_info(&db).installed, cfg!(feature = "local-ml"));
        if !cfg!(feature = "local-ml") {
            assert!(unverified_files(&dir, &PACKAGE_FILES)
                .iter()
                .any(|file| file.filename == V4_FILENAME));
        }
        assert!(FILES.iter().all(|file| dir.join(file.filename).is_file()));
    }

    #[cfg(not(feature = "local-ml"))]
    #[test]
    fn reading_refuses_missing_or_invalid_layout_without_touching_the_install() {
        let root = tempfile::tempdir().unwrap();
        let db = root.path().join("entropia.sqlite");
        let dir = models_dir(&db);
        let layout = dir.join(V4_FILENAME);
        let error = read_layout_v4_model(&dir).unwrap_err();
        assert!(error.starts_with("configuration: PP-DocLayoutV4 no está disponible:"));
        assert!(!layout.exists());

        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&layout, b"partial").unwrap();
        assert_eq!(
            read_layout_v4_model(&dir).unwrap_err(),
            "configuration: PP-DocLayoutV4 no está disponible: tamaño o huella distintos. Volvé a descargar el paquete de OCRL."
        );
        assert_eq!(std::fs::read(&layout).unwrap(), b"partial");
    }

    /// A pinned file whose bytes are `b"abc"`.
    const ABC: ModelFile = ModelFile {
        filename: "abc.mnn",
        size: 3,
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    };

    #[test]
    fn a_verified_install_is_complete_and_then_already_complete() {
        let dir = tempfile::tempdir().unwrap();
        let mut fetched = Vec::new();

        let outcome = install_verified(dir.path(), &[ABC], |missing| {
            assert!(matches!(
                PACKAGE_INSTALL.try_lock(),
                Err(std::sync::TryLockError::WouldBlock)
            ));
            fetched.extend(missing.iter().map(|file| file.filename));
            std::fs::write(dir.path().join(ABC.filename), b"abc").map_err(|e| e.to_string())
        });

        assert_eq!(outcome, Ok("complete"));
        assert_eq!(fetched, [ABC.filename]);
        let again = install_verified(dir.path(), &[ABC], |_| panic!("nothing to fetch"));
        assert_eq!(again, Ok("already complete"));
        assert_eq!(
            std::fs::read(dir.path().join(ABC.filename)).unwrap(),
            b"abc"
        );
    }

    #[test]
    fn a_final_file_with_the_wrong_size_is_fetched_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(ABC.filename);
        std::fs::write(&path, b"partial").unwrap();

        let outcome = install_verified(dir.path(), &[ABC], |missing| {
            assert_eq!(missing, [ABC]);
            assert!(!path.exists(), "the downloader skips existing final paths");
            std::fs::write(&path, b"abc").map_err(|e| e.to_string())
        });

        assert_eq!(outcome, Ok("complete"));
        assert_eq!(std::fs::read(path).unwrap(), b"abc");
    }

    #[test]
    fn a_file_at_its_pinned_size_with_other_bytes_is_fetched_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(ABC.filename);
        std::fs::write(&path, b"abd").unwrap();

        let outcome = install_verified(dir.path(), &[ABC], |missing| {
            assert_eq!(missing, [ABC]);
            assert!(!path.exists(), "the mismatched file is removed first");
            std::fs::write(&path, b"abc").map_err(|e| e.to_string())
        });

        assert_eq!(outcome, Ok("complete"));
    }

    #[test]
    fn a_fetched_file_with_the_wrong_hash_is_refused_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(ABC.filename);

        let error = install_verified(dir.path(), &[ABC], |_| {
            std::fs::write(&path, b"abd").map_err(|e| e.to_string())
        })
        .unwrap_err();

        assert!(error.starts_with("abc.mnn no coincide"), "{error}");
        assert!(!path.exists());
    }

    #[test]
    fn a_failed_fetch_is_reported_without_completing() {
        let dir = tempfile::tempdir().unwrap();

        let outcome = install_verified(dir.path(), &FILES, |missing| {
            assert_eq!(missing, FILES);
            Err("sin red".to_string())
        });

        assert_eq!(outcome, Err("sin red".to_string()));
    }

    #[test]
    fn deleting_the_package_removes_its_files_and_partials_but_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(DET.filename), vec![0u8; 10]).unwrap();
        std::fs::write(
            dir.path().join("PP-OCRv6_tiny_rec.download.tmp"),
            vec![0u8; 4],
        )
        .unwrap();
        let layout = dir.path().join(V4_FILENAME);
        let layout_partial = layout.with_extension("download.tmp");
        std::fs::write(&layout, b"layout").unwrap();
        std::fs::write(&layout_partial, b"temp").unwrap();
        std::fs::write(dir.path().join("notes.txt"), b"kept").unwrap();

        let freed = delete_package(dir.path()).unwrap();

        assert_eq!(freed, if cfg!(feature = "local-ml") { 14 } else { 24 });
        assert!(!dir.path().join(DET.filename).exists());
        assert!(!dir.path().join("PP-OCRv6_tiny_rec.download.tmp").exists());
        assert_eq!(layout.exists(), cfg!(feature = "local-ml"));
        assert_eq!(layout_partial.exists(), cfg!(feature = "local-ml"));
        assert!(dir.path().join("notes.txt").is_file());
        assert_eq!(delete_package(dir.path()), Ok(0));
    }
}
