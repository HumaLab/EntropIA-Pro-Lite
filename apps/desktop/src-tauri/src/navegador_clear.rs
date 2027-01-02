//! Settings requests a clear; only startup, under the instance guard and before
//! the main webview exists, may execute it. No path comes from IPC or the marker.
use crate::navegador::{profile, thumbs};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

struct Clear {
    marker: PathBuf,
    thumbnails: PathBuf,
    profiles: Vec<PathBuf>,
}

// Reject redirected ancestors as well as a redirected leaf. On Windows this
// includes junctions, which are not necessarily reported as symbolic links.
fn checked(path: &Path) -> io::Result<Option<fs::Metadata>> {
    if !path.is_absolute()
        || path
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    {
        return Err(io::Error::other("Invalid browser data path"));
    }
    let mut current = PathBuf::new();
    let mut result = None;
    for component in path.components() {
        current.push(component);
        if !matches!(component, std::path::Component::Normal(_)) {
            continue;
        }
        let metadata = match fs::symlink_metadata(&current) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        #[cfg(windows)]
        let redirected = {
            use std::os::windows::fs::MetadataExt;
            metadata.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT
        };
        #[cfg(not(windows))]
        let redirected = metadata.is_symlink();
        if redirected {
            return Err(io::Error::other("Refusing redirected browser data path"));
        }
        result = Some(metadata);
    }
    Ok(result)
}

impl Clear {
    fn for_app(app: &tauri::AppHandle) -> Result<Self, String> {
        // cache_dir already includes the selected development profile.
        let cache = crate::path_utils::cache_dir(app)?;
        let marker = if cfg!(feature = "local-ml") {
            "navegador-clear-pro"
        } else {
            "navegador-clear-lite"
        };
        Ok(Self {
            marker: cache.join(marker),
            thumbnails: cache.join(thumbs::DIR),
            #[cfg(any(windows, target_os = "linux"))]
            profiles: vec![
                profile::profile_dir(app, false)?,
                profile::profile_dir(app, true)?,
            ],
            #[cfg(not(any(windows, target_os = "linux")))]
            profiles: Vec::new(),
        })
    }

    fn schedule(&self) -> io::Result<()> {
        if !self.pending()? {
            fs::File::create_new(&self.marker)?;
        }
        Ok(())
    }

    fn pending(&self) -> io::Result<bool> {
        match checked(&self.marker)? {
            Some(m) if m.is_file() && m.len() == 0 => Ok(true),
            Some(_) => Err(io::Error::other("Invalid browser clear marker")),
            None => Ok(false),
        }
    }

    fn ready(&self, exclusive: bool) -> io::Result<bool> {
        let pending = self.pending()?;
        if pending && !exclusive {
            return Err(io::Error::other(
                "Cannot confirm exclusive access to the browser profile",
            ));
        }
        Ok(pending)
    }

    fn on_start(&self, exclusive: bool) -> io::Result<()> {
        if !self.ready(exclusive)? {
            return Ok(());
        }
        for path in &self.profiles {
            if let Some(metadata) = checked(path)? {
                if !metadata.is_dir() {
                    return Err(io::Error::other("Expected a browser profile directory"));
                }
                // std does not traverse symlinks inside the directory.
                fs::remove_dir_all(path)?;
            }
        }
        if checked(&self.thumbnails)?.is_some() {
            for entry in fs::read_dir(&self.thumbnails)? {
                let entry = entry?;
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                let key = name
                    .strip_suffix(".png")
                    .or_else(|| name.strip_suffix(".png.part"));
                if key.and_then(thumbs::valid_key).is_some() && entry.file_type()?.is_file() {
                    fs::remove_file(entry.path())?;
                }
            }
        }
        fs::remove_file(&self.marker)
    }
}

#[tauri::command]
pub fn navegador_schedule_clear(app: tauri::AppHandle) -> Result<(), String> {
    Clear::for_app(&app)?
        .schedule()
        .map_err(|e| format!("Cannot schedule browser cleanup: {e}"))
}

#[tauri::command]
pub fn navegador_clear_pending(app: tauri::AppHandle) -> Result<bool, String> {
    Clear::for_app(&app)?
        .pending()
        .map_err(|e| format!("Cannot check browser cleanup: {e}"))
}

#[cfg(not(target_os = "macos"))]
pub fn on_start(app: &tauri::AppHandle, exclusive: bool) -> Result<(), String> {
    Clear::for_app(app)?
        .on_start(exclusive)
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
pub async fn on_start(app: &tauri::AppHandle, exclusive: bool) -> Result<(), String> {
    let clear = Clear::for_app(app)?;
    if clear.ready(exclusive).map_err(|e| e.to_string())?
        && profile::named_store_support().ok_or("Cannot determine named browser store support")?
    {
        // Only macOS 14+ has named persistent WKWebsiteDataStores. Never
        // clear the default store, even when the named store is absent.
        let id = profile::store_identifier();
        if app
            .fetch_profile_identifiers()
            .await
            .map_err(|e| e.to_string())?
            .contains(&id)
        {
            app.remove_profile(id).await.map_err(|e| e.to_string())?;
        }
    }
    clear.on_start(exclusive).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(root: &Path) -> Clear {
        Clear {
            marker: root.join("clear-lite"),
            thumbnails: root.join(thumbs::DIR),
            profiles: vec![root.join("lite/normal"), root.join("lite/private")],
        }
    }

    #[test]
    fn only_a_scheduled_restart_clears_the_browser() {
        let tmp = tempfile::tempdir().unwrap();
        let clear = fixture(tmp.path());
        for path in &clear.profiles {
            fs::create_dir_all(path).unwrap();
            fs::write(path.join("Cookies"), b"session").unwrap();
        }
        thumbs::write(&clear.thumbnails, "example.org", b"png").unwrap();
        let other = if cfg!(feature = "local-ml") {
            "lite"
        } else {
            "pro"
        };
        let sibling = tmp.path().join("navegador-thumbs").join(other);
        assert_eq!(
            clear.thumbnails.parent().unwrap(),
            sibling.parent().unwrap()
        );
        thumbs::write(&sibling, "example.org", b"other").unwrap();
        let note = clear.thumbnails.join("notes.txt");
        fs::write(&note, b"keep").unwrap();
        let keep = [
            "pro/normal/Cookies",
            "lite/dev-profiles/a/normal/Cookies",
            "app/Cookies",
            "archive/sources",
            "downloads/doc.pdf",
            "thumbnails/doc.png",
            "clear-pro",
        ];
        for name in keep {
            let path = tmp.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"keep").unwrap();
        }
        clear.on_start(false).unwrap();
        assert!(!clear.pending().unwrap());
        clear.schedule().unwrap();
        clear.schedule().unwrap();
        let restarted = fixture(tmp.path());
        assert!(restarted.pending().unwrap());
        for path in &clear.profiles {
            assert!(path.join("Cookies").exists());
        }
        let thumbnail = clear.thumbnails.join("example.org.png");
        assert!(thumbnail.exists());
        assert!(restarted.on_start(false).is_err());
        assert!(restarted.pending().unwrap());
        assert!(thumbnail.exists());
        for path in &clear.profiles {
            assert!(path.join("Cookies").exists());
        }
        restarted.on_start(true).unwrap();
        assert!(!clear.pending().unwrap());
        for path in &clear.profiles {
            assert!(!path.exists());
        }
        assert!(!thumbnail.exists());
        assert_eq!(fs::read(sibling.join("example.org.png")).unwrap(), b"other");
        assert_eq!(fs::read(note).unwrap(), b"keep");
        for name in keep {
            assert_eq!(fs::read(tmp.path().join(name)).unwrap(), b"keep");
        }
    }

    #[test]
    fn unexpected_profile_file_keeps_the_request_pending() {
        let tmp = tempfile::tempdir().unwrap();
        let clear = fixture(tmp.path());
        fs::create_dir(tmp.path().join("lite")).unwrap();
        fs::write(&clear.profiles[1], b"keep").unwrap();
        clear.schedule().unwrap();
        assert!(clear.on_start(true).is_err());
        assert!(clear.pending().unwrap());
        assert_eq!(fs::read(&clear.profiles[1]).unwrap(), b"keep");
    }

    #[cfg(unix)]
    #[test]
    fn redirects_cannot_clear_another_store_or_overwrite_a_marker_target() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let clear = fixture(tmp.path());
        let other = tmp.path().join("other");
        fs::create_dir_all(other.join("normal")).unwrap();
        let protected = other.join("normal/Cookies");
        fs::write(&protected, b"keep").unwrap();
        symlink(&other, tmp.path().join("lite")).unwrap();
        clear.schedule().unwrap();
        assert!(clear.on_start(true).is_err());
        assert!(clear.pending().unwrap());
        let mut bad = fixture(tmp.path());
        bad.marker = tmp.path().join("link");
        symlink(&protected, &bad.marker).unwrap();
        assert!(bad.schedule().is_err());
        assert_eq!(fs::read(&protected).unwrap(), b"keep");
    }
}
