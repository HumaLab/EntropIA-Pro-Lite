//! The browser owns its store, outside the archive and the main webview's
//! app-local directory. Resolve it only after dev_profile has been activated.

#[cfg(any(target_os = "linux", windows, test))]
use std::path::{Path, PathBuf};

const EDITION: &str = if cfg!(feature = "local-ml") {
    "pro"
} else {
    "lite"
};

#[cfg(any(target_os = "linux", windows, test))]
fn directory(root: &Path, edition: &str, dev: Option<&str>, private: bool) -> PathBuf {
    let mut base = root.join("com.entropia.navegador").join(edition);
    if let Some(name) = dev {
        base = base.join(crate::dev_profile::PROFILES_DIR).join(name);
    }
    base.join(if private { "private" } else { "normal" })
}

#[cfg(any(target_os = "linux", windows))]
pub(crate) fn profile_dir(app: &tauri::AppHandle, private: bool) -> Result<PathBuf, String> {
    use tauri::Manager;
    let root = app.path().local_data_dir().map_err(|e| e.to_string())?;
    let dir = directory(&root, EDITION, crate::dev_profile::active(), private);
    // Wry converts the path to text. Never silently alias another directory.
    if dir.to_str().is_none() {
        return Err("Invalid browser profile path".into());
    }
    Ok(dir)
}

#[cfg(any(target_os = "linux", windows))]
pub(super) fn data_directory(
    app: &tauri::AppHandle,
    private: bool,
) -> Result<Option<PathBuf>, String> {
    // WebKitGTK creates an ephemeral context without using a data directory.
    #[cfg(target_os = "linux")]
    if private {
        return Ok(None);
    }
    // Older WebView2 engines silently ignore InPrivate controller options.
    #[cfg(windows)]
    if private
        && !crate::webview2_check::installed_version()
            .and_then(|v| v.split('.').next()?.parse::<u32>().ok())
            .is_some_and(|major| major >= 101)
    {
        return Err("Private tabs require WebView2 Runtime 101 or newer".into());
    }
    profile_dir(app, private).map(Some)
}

#[cfg(any(target_os = "macos", test))]
fn store_id(edition: &str, dev: Option<&str>) -> [u8; 16] {
    use sha2::{Digest, Sha256};
    let name = format!(
        "com.entropia.navegador/{edition}/{}",
        dev.unwrap_or_default()
    );
    let mut id = [0; 16];
    id.copy_from_slice(&Sha256::digest(name.as_bytes())[..16]);
    id
}

#[cfg(target_os = "macos")]
pub(crate) fn store_identifier() -> [u8; 16] {
    store_id(EDITION, crate::dev_profile::active())
}

#[cfg(any(target_os = "macos", test))]
fn mac_store_support(version: Option<&str>) -> Option<bool> {
    Some(version?.split('.').next()?.parse::<u32>().ok()? >= 14)
}

#[cfg(target_os = "macos")]
pub(crate) fn named_store_support() -> Option<bool> {
    static SUPPORT: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    *SUPPORT.get_or_init(|| {
        let output = std::process::Command::new("/usr/bin/sw_vers")
            .arg("-productVersion")
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        mac_store_support(Some(std::str::from_utf8(&output.stdout).ok()?.trim()))
    })
}

#[cfg(any(target_os = "macos", test))]
fn mac_private(requested: bool, support: Option<bool>) -> bool {
    requested || support != Some(true)
}

pub(crate) fn effective_private(requested: bool) -> bool {
    #[cfg(target_os = "macos")]
    {
        mac_private(requested, named_store_support())
    }
    #[cfg(not(target_os = "macos"))]
    {
        requested
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_is_stable_and_separate_by_edition_development_profile_and_mode() {
        let root = std::path::Path::new("/local");
        let normal = directory(root, "pro", None, false);
        assert_eq!(normal, directory(root, "pro", None, false));
        assert_ne!(normal, root);
        assert_ne!(normal, directory(root, "lite", None, false));
        assert_ne!(normal, directory(root, "pro", None, true));
        let dev = directory(root, "pro", Some("a"), false);
        assert_ne!(dev, normal);
        assert_ne!(dev, directory(root, "pro", Some("b"), false));
    }

    #[test]
    fn cleanup_distinguishes_unsupported_from_unknown_macos() {
        assert_eq!(mac_store_support(Some("13.6")), Some(false));
        assert_eq!(mac_store_support(Some("14.1")), Some(true));
        assert_eq!(mac_store_support(None), None);
        assert_eq!(mac_store_support(Some("bad")), None);
    }

    #[test]
    fn unsupported_or_unknown_macos_never_uses_the_default_store() {
        for version in [None, Some("bad"), Some("13.6")] {
            assert!(mac_private(false, mac_store_support(version)));
        }
        assert!(!mac_private(false, mac_store_support(Some("14.0"))));
        assert!(mac_private(true, mac_store_support(Some("14.0"))));
        assert_ne!(store_id("pro", None), store_id("lite", None));
        assert_ne!(store_id("pro", None), store_id("pro", Some("a")));
    }
}
