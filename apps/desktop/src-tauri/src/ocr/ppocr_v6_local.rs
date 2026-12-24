//! The downloaded models of the OCRL engine Lite and Pro share: PP-OCRv6 Tiny
//! and PP-DocLayoutV4, one pinned package that only downloads when the user
//! asks for it. See `shared_engine` for the engine itself.
//!
//! The Tiny files are the MNN conversions `ocr-rs` publishes (Apache-2.0);
//! Paddle publishes only the original inference weights.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use crate::llm::download::{file_matches, verify_download, ModelFile};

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

pub const LAYOUT_V4: ModelFile = ModelFile {
    filename: "PP-DocLayoutV4_official_fp16.mnn",
    size: 67_061_996,
    sha256: "0f3ff662a4e4bdc13e5b9330826c05aabdeab209c220c50bf883025a1c3d102d",
};

/// Everything the shared engine loads, the same in both variants.
pub const PACKAGE_FILES: [ModelFile; 4] = [DET, REC, KEYS, LAYOUT_V4];

/// Folder under the app models directory that holds the package.
pub const MODELS_SUBDIR: &str = "ppocr-v6-tiny";

/// Download URL of `file` from its pinned source.
pub fn url(file: &ModelFile) -> String {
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

/// What the last whole read of each model file said, and the date the file had
/// then. Kept in memory: a status call reads the package once per run of the
/// app, and again only if a file changes.
static CHECKED: Mutex<Option<HashMap<PathBuf, (SystemTime, bool)>>> = Mutex::new(None);

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

fn record_check(path: &Path, matches: bool) {
    let Some(date) = modified(path) else { return };
    CHECKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_default()
        .insert(path.to_path_buf(), (date, matches));
}

/// Whether `file` is in `dir` with its pinned size and SHA-256, hashing it
/// only when this process has not yet, or the file changed since. Loading
/// checks the bytes again, so a stale answer never runs a damaged model.
fn installed(dir: &Path, file: &ModelFile) -> bool {
    let path = dir.join(file.filename);
    let right_size =
        std::fs::metadata(&path).is_ok_and(|meta| meta.is_file() && meta.len() == file.size);
    if !right_size {
        return false;
    }
    let checked = CHECKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|checked| checked.get(&path).copied());
    match checked {
        Some((date, matches)) if modified(&path) == Some(date) => matches,
        _ => unverified_files(dir, std::slice::from_ref(file)).is_empty(),
    }
}

/// The files `dir` lacks or has with the wrong size or SHA-256. Read-only,
/// and always reads them whole.
pub(crate) fn unverified_files(dir: &Path, files: &[ModelFile]) -> Vec<ModelFile> {
    files
        .iter()
        .copied()
        .filter(|file| {
            let path = dir.join(file.filename);
            let matches = file_matches(&path, file).is_ok();
            record_check(&path, matches);
            !matches
        })
        .collect()
}

static PACKAGE_INSTALL: Mutex<()> = Mutex::new(());

/// Install pinned files on either build: `fetch` downloads the files that fail
/// their check into `dir`, then every one must match its pinned size and
/// SHA-256. `"complete"` only after that check, `"already complete"` when
/// every file already passed it. A fetched file with other bytes is removed
/// and refused.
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
        let path = dir.join(file.filename);
        verify_download(&path, file)?;
        record_check(&path, true);
    }
    Ok("complete")
}

/// The bytes of `file` in `dir` when they are exactly the pinned ones, or
/// `None` when the size or the hash differs. Models load from these bytes, so
/// what runs is what was checked.
pub(crate) fn read_pinned(dir: &Path, file: &ModelFile) -> std::io::Result<Option<Vec<u8>>> {
    use std::io::Read as _;

    let mut bytes = Vec::new();
    std::fs::File::open(dir.join(file.filename))?
        .take(file.size + 1)
        .read_to_end(&mut bytes)?;
    let matches =
        bytes.len() as u64 == file.size && crate::asset_history::sha256_hex(&bytes) == file.sha256;
    // A damaged file the status still trusts must be offered again.
    record_check(&dir.join(file.filename), matches);
    Ok(matches.then_some(bytes))
}

/// Whether every file of the package is in `dir` with its pinned bytes.
pub(crate) fn package_installed(dir: &Path) -> bool {
    PACKAGE_FILES.iter().all(|file| installed(dir, file))
}

pub(crate) fn delete_package(dir: &Path) -> Result<u64, String> {
    crate::llm::download::delete_model_files(dir, &PACKAGE_FILES.map(|file| file.filename))
}

/// What the UI shows about the package.
#[derive(Clone, Debug, serde::Serialize)]
pub struct PpocrV6LocalInfo {
    pub installed: bool,
    /// Total pinned package size, for the download button. In Lite it counts
    /// the orientation model too while that one is missing.
    pub download_bytes: u64,
    /// Whether pages scanned turned are read upright. Lite downloads that
    /// model apart; Pro ships it.
    pub orientation_installed: bool,
    pub orientation_bytes: u64,
    pub models_dir: String,
    pub repo_url: String,
}

/// Inspect the install without loading anything. The first call of a run reads
/// the whole package: keep it off the async threads.
pub fn local_info(db_path: &Path) -> PpocrV6LocalInfo {
    let dir = models_dir(db_path);
    let orientation = super::doc_orientation_local::status(db_path);
    let missing_orientation = if orientation.installed {
        0
    } else {
        orientation.bytes
    };
    PpocrV6LocalInfo {
        installed: package_installed(&dir),
        download_bytes: PACKAGE_FILES.iter().map(|file| file.size).sum::<u64>()
            + missing_orientation,
        orientation_installed: orientation.installed,
        orientation_bytes: orientation.bytes,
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
    fn info_reports_an_incomplete_install() {
        let dir = tempfile::tempdir().unwrap();
        let info = local_info(&dir.path().join("entropia.sqlite"));
        assert!(!info.installed);
        // The package, plus the orientation model the first install brings in Lite.
        let orientation = if cfg!(feature = "local-ml") {
            0
        } else {
            info.orientation_bytes
        };
        assert!(!info.orientation_installed);
        assert_eq!(info.download_bytes, 70_242_664 + orientation);
        assert!(info.models_dir.ends_with(MODELS_SUBDIR));
    }

    const V4_FILENAME: &str = "PP-DocLayoutV4_official_fp16.mnn";

    #[test]
    fn both_variants_download_the_tiny_files_and_v4() {
        assert_eq!(PACKAGE_FILES.as_slice(), [DET, REC, KEYS, LAYOUT_V4]);
        assert_eq!(LAYOUT_V4.filename, V4_FILENAME);
        assert_eq!(LAYOUT_V4.size, 67_061_996);
        assert_eq!(
            LAYOUT_V4.sha256,
            "0f3ff662a4e4bdc13e5b9330826c05aabdeab209c220c50bf883025a1c3d102d"
        );
        assert_eq!(
            url(&LAYOUT_V4),
            "https://github.com/HumaLab/EntropIA-Pro-Lite/releases/download/models-ocrl-v1/PP-DocLayoutV4_official_fp16.mnn"
        );
    }

    #[test]
    fn a_package_of_only_the_three_tiny_files_is_incomplete() {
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

        assert!(!local_info(&db).installed);
        assert!(FILES.iter().all(|file| dir.join(file.filename).is_file()));
    }

    #[test]
    fn only_the_missing_files_of_a_package_are_fetched() {
        const LAYOUT: ModelFile = ModelFile {
            filename: "layout.mnn",
            ..ABC
        };
        let dir = tempfile::tempdir().unwrap();
        let kept = dir.path().join(ABC.filename);
        std::fs::write(&kept, b"abc").unwrap();
        let before = std::fs::metadata(&kept).unwrap().modified().unwrap();

        let outcome = install_verified(dir.path(), &[ABC, LAYOUT], |missing| {
            assert_eq!(missing, [LAYOUT]);
            std::fs::write(dir.path().join(LAYOUT.filename), b"abc").map_err(|e| e.to_string())
        });

        assert_eq!(outcome, Ok("complete"));
        assert_eq!(
            std::fs::metadata(&kept).unwrap().modified().unwrap(),
            before
        );
    }

    #[test]
    fn a_status_hashes_a_file_once_and_again_only_when_it_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(ABC.filename);
        let write_at = |bytes: &[u8], seconds: u64| {
            std::fs::write(&path, bytes).unwrap();
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds))
                .unwrap();
        };
        assert!(!installed(dir.path(), &ABC));
        write_at(b"abc", 1_000);
        assert!(installed(dir.path(), &ABC));
        // Other bytes behind the same size and date: only a hash could tell.
        write_at(b"abd", 1_000);
        assert!(installed(dir.path(), &ABC), "the status hashed again");
        write_at(b"abd", 2_000);
        assert!(!installed(dir.path(), &ABC));
        write_at(b"abc", 3_000);
        assert!(installed(dir.path(), &ABC));
    }

    #[test]
    fn a_damaged_file_found_while_loading_is_no_longer_installed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(ABC.filename);
        std::fs::write(&path, b"abc").unwrap();
        assert!(installed(dir.path(), &ABC));
        assert_eq!(read_pinned(dir.path(), &ABC).unwrap().unwrap(), b"abc");
        let date = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::fs::write(&path, b"abd").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(date)
            .unwrap();

        assert_eq!(read_pinned(dir.path(), &ABC).unwrap(), None);
        assert!(!installed(dir.path(), &ABC));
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

        assert_eq!(freed, 24);
        assert!(!dir.path().join(DET.filename).exists());
        assert!(!dir.path().join("PP-OCRv6_tiny_rec.download.tmp").exists());
        assert!(!layout.exists());
        assert!(!layout_partial.exists());
        assert!(dir.path().join("notes.txt").is_file());
        assert_eq!(delete_package(dir.path()), Ok(0));
    }
}
