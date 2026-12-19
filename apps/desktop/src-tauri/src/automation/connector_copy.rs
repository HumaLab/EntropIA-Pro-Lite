//! Stage connector generations outside the package without replacing a running image.

use std::io::Write;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

fn directory(home: &Path, profile: Option<&str>) -> Result<PathBuf, String> {
    let profile = crate::dev_profile::parse_name(profile)?;
    let dir = home
        .join(".entropia")
        .join("connector")
        .join(crate::automation::connector::CONNECTOR_STEM);
    Ok(match profile {
        Some(name) => dir.join(crate::dev_profile::PROFILES_DIR).join(name),
        None => dir.join("shared"),
    })
}

/// Evidence is constructed only after checking the publication record and bytes.
pub struct VerifiedGeneration {
    path: String,
    profile: Option<String>,
}

impl VerifiedGeneration {
    pub(super) fn matches(&self, path: &str, profile: Option<&str>) -> bool {
        self.path == path && self.profile.as_deref() == profile
    }
}

/// Verify only the exact requested path; never discover or adopt files by scanning.
pub fn verify_generation(
    home: &Path,
    profile: Option<&str>,
    command: &str,
) -> Option<VerifiedGeneration> {
    let dir = directory(home, profile).ok()?;
    let path = Path::new(command);
    let name = path.file_name()?.to_str()?;
    if path.as_os_str() != dir.join(name).as_os_str() {
        return None;
    }
    let digest = name.strip_suffix(std::env::consts::EXE_SUFFIX)?;
    if digest.len() != 64
        || !digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    let record = dir.join(format!("{digest}.published"));
    if !std::fs::symlink_metadata(path).ok()?.file_type().is_file()
        || !std::fs::symlink_metadata(&record)
            .ok()?
            .file_type()
            .is_file()
    {
        return None;
    }
    if std::fs::read(&record).ok()? != digest.as_bytes() {
        return None;
    }
    if hex::encode(Sha256::digest(std::fs::read(path).ok()?)) != digest {
        return None;
    }
    Some(VerifiedGeneration {
        path: command.to_owned(),
        profile: profile.map(str::to_owned),
    })
}

/// `home` is the OS-resolved profile root; callers must not substitute AppData.
/// This helper does not change agent configuration or select the live launcher.
pub fn stage(home: &Path, profile: Option<&str>, payload: &Path) -> Result<PathBuf, String> {
    let dir = directory(home, profile)?;

    let bytes = std::fs::read(payload).map_err(|e| format!("read connector payload: {e}"))?;
    let digest = hex::encode(Sha256::digest(&bytes));
    let destination = dir.join(format!("{digest}{}", std::env::consts::EXE_SUFFIX));
    std::fs::create_dir_all(&dir).map_err(|e| format!("create connector directory: {e}"))?;

    // Publish a complete file without ever replacing an existing generation.
    let mut temp = tempfile::NamedTempFile::new_in(&dir)
        .map_err(|e| format!("create connector staging file: {e}"))?;
    temp.write_all(&bytes)
        .and_then(|()| temp.as_file().sync_all())
        .map_err(|e| format!("write connector staging file: {e}"))?;
    match temp.persist_noclobber(&destination) {
        Ok(_) => {}
        Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(format!("publish connector generation: {}", error.error)),
    }
    // A pre-existing file must actually be the generation its name identifies.
    let staged = std::fs::read(&destination).map_err(|e| format!("read staged connector: {e}"))?;
    if !std::fs::symlink_metadata(&destination)
        .map_err(|e| format!("inspect staged connector: {e}"))?
        .file_type()
        .is_file()
        || staged != bytes
    {
        return Err("existing connector generation differs from payload".into());
    }
    // One immutable record per generation avoids a shared read-modify-write list.
    let record = dir.join(format!("{digest}.published"));
    let mut temp = tempfile::NamedTempFile::new_in(&dir)
        .map_err(|e| format!("create publication record: {e}"))?;
    temp.write_all(digest.as_bytes())
        .and_then(|()| temp.as_file().sync_all())
        .map_err(|e| format!("write publication record: {e}"))?;
    match temp.persist_noclobber(&record) {
        Ok(_) => {}
        Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(format!("publish publication record: {}", error.error)),
    }
    if !std::fs::symlink_metadata(&record)
        .map_err(|e| format!("inspect publication record: {e}"))?
        .file_type()
        .is_file()
        || std::fs::read(&record).map_err(|e| format!("read publication record: {e}"))?
            != digest.as_bytes()
    {
        return Err("invalid connector publication record".into());
    }
    Ok(destination)
}

/// Remove verified generations in only this profile's staging directory when
/// neither the current app nor an assistant config can still launch them.
/// Files that cannot be removed (for example, a running Windows image) and all
/// other cleanup errors are left for a later startup.
pub fn prune_generations(
    home: &Path,
    profile: Option<&str>,
    current: &Path,
    referenced: &[String],
) {
    let Ok(dir) = directory(home, profile) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let Some(command) = path.to_str() else {
            continue;
        };
        if verify_generation(home, profile, command).is_none() {
            continue;
        }
        if same_path(&path, current)
            || referenced
                .iter()
                .any(|command| same_path(&path, Path::new(command)))
        {
            continue;
        }
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => continue,
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let digest = name
            .strip_suffix(std::env::consts::EXE_SUFFIX)
            .unwrap_or(name);
        let record = path.with_file_name(format!("{digest}.published"));
        if std::fs::symlink_metadata(&record).is_ok_and(|meta| meta.file_type().is_file()) {
            let _ = std::fs::remove_file(record);
        }
    }
}

fn same_path(left: &Path, right: &Path) -> bool {
    #[cfg(windows)]
    {
        left.to_string_lossy()
            .eq_ignore_ascii_case(&right.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        left == right
    }
}

/// The program a new pairing registers. On Windows it is the staged copy, which
/// survives a package update; elsewhere, or when staging fails, it is `current`
/// (the location the panel reports), so pairing never gets worse than before.
pub fn pairing_program(
    home: &Path,
    profile: Option<&str>,
    payload: &Path,
    current: Option<String>,
) -> Option<String> {
    if !cfg!(windows) {
        return current;
    }
    let staged = stage(home, profile, payload)
        .ok()
        .and_then(|path| path.to_str().map(str::to_owned))
        .filter(|path| verify_generation(home, profile, path).is_some());
    staged.or(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_immutable_generations_and_isolates_profiles() {
        let dir = tempfile::tempdir().unwrap();
        let payload = dir.path().join("bundled.exe");
        std::fs::write(&payload, b"first").unwrap();
        let first = stage(dir.path(), None, &payload).unwrap();
        assert_eq!(std::fs::read(&first).unwrap(), b"first");
        assert_eq!(stage(dir.path(), None, &payload).unwrap(), first);
        let profile = stage(dir.path(), Some("lab"), &payload).unwrap();
        assert_ne!(profile, first);
        assert_eq!(std::fs::read(&profile).unwrap(), b"first");
        std::fs::write(&payload, b"second").unwrap();
        let second = stage(dir.path(), None, &payload).unwrap();
        assert_ne!(second, first);
        assert_eq!(std::fs::read(&first).unwrap(), b"first");
        assert_eq!(std::fs::read(&second).unwrap(), b"second");
        assert!(stage(dir.path(), Some("../escape"), &payload).is_err());
    }

    #[test]
    fn verification_requires_the_publication_record_and_matching_root() {
        let dir = tempfile::tempdir().unwrap();
        let payload = dir.path().join("payload");
        std::fs::write(&payload, b"first").unwrap();
        let path = stage(dir.path(), Some("lab"), &payload).unwrap();
        let command = path.to_str().unwrap();
        assert!(verify_generation(dir.path(), Some("lab"), command).is_some());
        assert!(verify_generation(dir.path(), Some("other"), command).is_none());
        let other_variant = path.to_string_lossy().replace(
            crate::automation::connector::CONNECTOR_STEM,
            "other-variant",
        );
        assert!(verify_generation(dir.path(), Some("lab"), &other_variant).is_none());
        let digest = hex::encode(Sha256::digest(b"first"));
        let record = path.parent().unwrap().join(format!("{digest}.published"));
        std::fs::write(&record, b"invalid").unwrap();
        assert!(verify_generation(dir.path(), Some("lab"), command).is_none());
        let unrecorded = path.parent().unwrap().join(format!(
            "{}{}",
            hex::encode(Sha256::digest(b"unknown")),
            std::env::consts::EXE_SUFFIX
        ));
        std::fs::write(&unrecorded, b"unknown").unwrap();
        assert!(verify_generation(dir.path(), Some("lab"), unrecorded.to_str().unwrap()).is_none());
    }

    #[test]
    fn rejects_a_corrupt_generation_without_replacing_it() {
        let dir = tempfile::tempdir().unwrap();
        let payload = dir.path().join("bundled.exe");
        std::fs::write(&payload, b"first").unwrap();
        let staged = stage(dir.path(), None, &payload).unwrap();
        std::fs::write(&staged, b"corrupt").unwrap();
        assert!(stage(dir.path(), None, &payload).is_err());
        assert_eq!(std::fs::read(staged).unwrap(), b"corrupt");
    }

    #[test]
    fn a_new_pairing_registers_the_staged_path_on_windows() {
        let dir = tempfile::tempdir().unwrap();
        let payload = dir.path().join("bundled.exe");
        std::fs::write(&payload, b"first").unwrap();
        let alias = Some(crate::automation::connector::CONNECTOR_ALIAS.to_owned());
        let shared = pairing_program(dir.path(), None, &payload, alias.clone());
        let lab = pairing_program(dir.path(), Some("lab"), &payload, alias.clone());
        if cfg!(windows) {
            let shared = shared.unwrap();
            assert_eq!(
                shared,
                stage(dir.path(), None, &payload).unwrap().to_str().unwrap()
            );
            assert!(verify_generation(dir.path(), None, &shared).is_some());
            let lab = lab.unwrap();
            assert!(
                lab.contains("dev-profiles")
                    && verify_generation(dir.path(), Some("lab"), &lab).is_some()
            );
            assert_eq!(
                pairing_program(
                    dir.path(),
                    None,
                    &dir.path().join("missing.exe"),
                    alias.clone()
                ),
                alias
            );
            assert_eq!(
                pairing_program(dir.path(), Some("../escape"), &payload, None),
                None
            );
        } else {
            assert_eq!((shared, lab), (alias.clone(), alias));
        }
    }
}
