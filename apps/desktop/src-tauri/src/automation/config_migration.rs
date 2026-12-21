//! Pure, fail-closed migration: returns changed text, never reads or writes a config.

use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;
use std::collections::HashMap;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assistant {
    Claude,
    OpenCode,
    Codex,
    Pi,
    Antigravity,
    Gemini,
    Copilot,
    Cursor,
}

// Unlike serde_json::Value, reject duplicate keys on every object we inspect.
pub(super) struct Object<'a>(pub(super) HashMap<String, &'a RawValue>);
impl<'de> Deserialize<'de> for Object<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ObjectVisitor;
        impl<'de> Visitor<'de> for ObjectVisitor {
            type Value = Object<'de>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("an object with unique keys")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut fields = HashMap::new();
                while let Some((key, value)) = map.next_entry::<String, &'de RawValue>()? {
                    if fields.insert(key, value).is_some() {
                        return Err(serde::de::Error::custom("duplicate key"));
                    }
                }
                Ok(Object(fields))
            }
        }
        deserializer.deserialize_map(ObjectVisitor)
    }
}

pub(super) fn object(input: &str) -> Option<Object<'_>> {
    serde_json::from_str(input).ok()
}
fn field<'a>(object: &Object<'a>, name: &str) -> Option<&'a str> {
    Some(object.0.get(name)?.get())
}
fn string(input: &str) -> Option<String> {
    serde_json::from_str(input).ok()
}
pub(super) fn json_span(input: &str, raw: &str) -> Range<usize> {
    let start = raw.as_ptr() as usize - input.as_ptr() as usize;
    start..start + raw.len()
}

fn json_entry(input: &str, assistant: Assistant) -> Option<(String, Vec<String>, Range<usize>)> {
    let root = object(input)?;
    let servers = object(field(
        &root,
        match assistant {
            Assistant::OpenCode => "mcp",
            Assistant::Codex => return None,
            _ => "mcpServers",
        },
    )?)?;
    let entry = object(field(&servers, "entropia")?)?;
    if entry.0.contains_key("url") {
        return None;
    }
    let (command, args) = match assistant {
        Assistant::Codex => return None,
        Assistant::OpenCode => {
            if string(field(&entry, "type")?)? != "local" {
                return None;
            }
            let commands: Vec<&RawValue> = serde_json::from_str(field(&entry, "command")?).ok()?;
            let (first, rest) = commands.split_first()?;
            (
                first.get(),
                rest.iter()
                    .map(|v| string(v.get()))
                    .collect::<Option<Vec<_>>>()?,
            )
        }
        // Claude's shape: `command` string plus `args` array.
        _ => {
            if let Some(kind) = entry.0.get("type") {
                // Copilot CLI names a stdio server `local`.
                match string(kind.get())?.as_str() {
                    "stdio" => {}
                    "local" if assistant == Assistant::Copilot => {}
                    _ => return None,
                }
            }
            let command = field(&entry, "command")?;
            (
                command,
                serde_json::from_str::<Vec<String>>(field(&entry, "args")?).ok()?,
            )
        }
    };
    Some((string(command)?, args, json_span(input, command)))
}

fn toml_entry(input: &str) -> Option<(String, Vec<String>, Range<usize>)> {
    let doc = input.parse::<toml_edit::Document<String>>().ok()?;
    let entry = doc.get("mcp_servers")?.get("entropia")?;
    if entry.get("url").is_some() {
        return None;
    }
    let command = entry.get("command")?.as_value()?;
    let args = entry
        .get("args")?
        .as_array()?
        .iter()
        .map(|v| v.as_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()?;
    Some((command.as_str()?.to_owned(), args, command.span()?))
}

/// `paired_ids` is the current profile's verified paired client IDs. `old_paths`
/// contains trusted absolute bundled paths for this variant; `new_command` comes
/// from staging. Unsupported or ambiguous inputs return None.
pub fn migrate(
    assistant: Assistant,
    input: &str,
    new_command: &str,
    profile: Option<&str>,
    paired_ids: &[&str],
    old_paths: &[&str],
) -> Option<String> {
    migrate_with_generation(
        assistant,
        input,
        new_command,
        profile,
        paired_ids,
        old_paths,
        None,
    )
}

pub fn migrate_with_generation(
    assistant: Assistant,
    input: &str,
    new_command: &str,
    profile: Option<&str>,
    paired_ids: &[&str],
    old_paths: &[&str],
    generation: Option<&super::connector_copy::VerifiedGeneration>,
) -> Option<String> {
    crate::dev_profile::parse_name(profile).ok()?;
    let (old, args, span) = match assistant {
        Assistant::Codex => toml_entry(input)?,
        _ => json_entry(input, assistant)?,
    };
    let alias = crate::automation::connector::CONNECTOR_ALIAS;
    // The alias or an absolute Windows path to this variant's bundled binary.
    let path = old.replace('/', "\\");
    let absolute = path.as_bytes().get(1..3) == Some(b":\\")
        && path.as_bytes().first().is_some_and(u8::is_ascii_alphabetic);
    if old != alias
        && !(absolute
            && path.rsplit('\\').next() == Some(alias)
            && old_paths.contains(&old.as_str()))
        && !generation.is_some_and(|verified| verified.matches(&old, profile))
    {
        return None;
    }
    let expected_len = if profile.is_some() { 4 } else { 2 };
    if args.len() != expected_len
        || args[0] != "--client"
        || !paired_ids.contains(&args[1].as_str())
        || args[1].is_empty()
    {
        return None;
    }
    if let Some(name) = profile {
        if args[2] != "--profile" || args[3] != name {
            return None;
        }
    }
    // JSON string escaping is also valid for TOML basic strings.
    let replacement = serde_json::to_string(new_command).ok()?;
    let mut output = input.to_owned();
    output.replace_range(span, &replacement);
    Some(output)
}

/// What happened to one assistant's configuration. Nothing here is fatal to startup.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The new bytes were written (migration: the `entropia` command now names the staged connector).
    Migrated,
    /// Nothing to change: not an `entropia` entry we may rewrite, or already current.
    Unchanged,
    /// The assistant has no configuration file.
    Absent,
    /// The file changed after it was read; it was left exactly as the other writer left it.
    Modified,
    /// The file could not be read or written safely; it was left as found.
    Failed(String),
}

/// Where each assistant keeps the user-level `entropia` entry `setup::install` writes.
/// Claude's local scope and OpenCode's `.jsonc` are deliberately not targets.
#[cfg(any(windows, test))]
pub struct ConfigTargets {
    pub claude: std::path::PathBuf,
    pub opencode: std::path::PathBuf,
    pub codex: std::path::PathBuf,
    pub pi: std::path::PathBuf,
    pub antigravity: std::path::PathBuf,
    pub gemini: std::path::PathBuf,
    pub copilot: std::path::PathBuf,
    pub cursor: std::path::PathBuf,
}

#[cfg(any(windows, test))]
impl ConfigTargets {
    /// `paths` are the directories pairing writes to, overrides included.
    pub fn from_paths(home: &std::path::Path, paths: &super::setup::ConfigPaths) -> Self {
        Self {
            claude: home.join(".claude.json"),
            opencode: home.join(".config").join("opencode").join("opencode.json"),
            codex: home.join(".codex").join("config.toml"),
            pi: paths.pi.join("mcp.json"),
            antigravity: paths.antigravity.join("mcp_config.json"),
            gemini: paths.gemini.join("settings.json"),
            copilot: paths.copilot.join("mcp-config.json"),
            cursor: paths.cursor.join("mcp.json"),
        }
    }

    #[cfg(test)]
    pub fn from_home(home: &std::path::Path) -> Self {
        Self::from_paths(home, &super::setup::ConfigPaths::from_home(home, |_| None))
    }

    /// Every target, in the order startup migrates and scans them.
    fn all(&self) -> [(Assistant, &std::path::Path); 8] {
        [
            (Assistant::Claude, &self.claude),
            (Assistant::OpenCode, &self.opencode),
            (Assistant::Codex, &self.codex),
            (Assistant::Pi, &self.pi),
            (Assistant::Antigravity, &self.antigravity),
            (Assistant::Gemini, &self.gemini),
            (Assistant::Copilot, &self.copilot),
            (Assistant::Cursor, &self.cursor),
        ]
    }
}

struct CommitFailure {
    operation: &'static str,
    source: std::io::Error,
}

impl CommitFailure {
    fn new(operation: &'static str, source: std::io::Error) -> Self {
        Self { operation, source }
    }

    fn permanent(operation: &'static str, message: impl ToString) -> Self {
        Self::new(
            operation,
            std::io::Error::new(std::io::ErrorKind::InvalidData, message.to_string()),
        )
    }

    fn is_retryable(&self) -> bool {
        // A failed write is not retried: in place (the migration) it may have
        // partially written the file. `write_all` already handles Interrupted.
        if self.operation == "write" || self.operation == "plan" {
            return false;
        }
        if matches!(
            self.source.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
        ) {
            return true;
        }
        #[cfg(windows)]
        if matches!(self.source.raw_os_error(), Some(32 | 33)) {
            return true;
        }
        false
    }

    fn into_outcome(self) -> Outcome {
        Outcome::Failed(format!("{}: {}", self.operation, self.source))
    }
}

const COMMIT_RETRY_ATTEMPTS: usize = 3;
const COMMIT_RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(40);

fn retry_commit(mut attempt: impl FnMut() -> Result<Outcome, CommitFailure>) -> Outcome {
    for index in 0..COMMIT_RETRY_ATTEMPTS {
        match attempt() {
            Ok(outcome) => return outcome,
            Err(error) if error.is_retryable() && index + 1 < COMMIT_RETRY_ATTEMPTS => {
                std::thread::sleep(COMMIT_RETRY_DELAY);
            }
            Err(error) => return error.into_outcome(),
        }
    }
    unreachable!("the bounded retry loop always returns")
}

/// Replace `path`'s bytes with `new` only if they are still exactly `expected`.
///
/// Opens the target with exclusive access on Windows (`share_mode(0)`), verifies
/// its bytes while holding that lock, and rewrites/truncates/syncs in place
/// before releasing the handle so no concurrent writer can land between verify
/// and commit. A file that differs or is held open is never modified.
pub fn commit_if_unchanged(path: &std::path::Path, expected: &[u8], new: &[u8]) -> Outcome {
    retry_commit(|| commit_once(path, expected, new))
}

fn commit_once(
    path: &std::path::Path,
    expected: &[u8],
    new: &[u8],
) -> Result<Outcome, CommitFailure> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let meta =
        std::fs::symlink_metadata(path).map_err(|error| CommitFailure::new("inspect", error))?;
    if !meta.file_type().is_file() {
        return Err(CommitFailure::permanent("inspect", "not a regular file"));
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(0);
    }
    let mut file = options
        .open(path)
        .map_err(|error| CommitFailure::new("lock", error))?;
    let mut current = Vec::new();
    file.read_to_end(&mut current)
        .map_err(|error| CommitFailure::new("re-read", error))?;
    if current != expected {
        return Ok(Outcome::Modified);
    }
    file.seek(SeekFrom::Start(0))
        .and_then(|_| file.write_all(new))
        .and_then(|()| file.set_len(new.len() as u64))
        .and_then(|()| file.sync_all())
        .map_err(|error| CommitFailure::new("write", error))?;
    Ok(Outcome::Migrated)
}

/// Pairing's edit: read `path` (None when absent), let `plan` compute the new
/// bytes, then write them only if nobody changed the file meanwhile. The new
/// bytes are staged in a synced sibling temp file and published whole (rename
/// over an existing file, hard link for an absent one, which never clobbers a
/// file that appeared since), so the target holds either its old or its new
/// bytes and a failure leaves no temp file. A file that vanished meanwhile is
/// `Modified`. `plan` refusing leaves the file as found. Transient read/lock
/// failures are retried like the migration; `Modified` never is.
pub fn edit_if_unchanged<E>(
    path: &std::path::Path,
    plan: impl FnMut(Option<&[u8]>) -> Result<Vec<u8>, E>,
) -> Result<Outcome, E> {
    use std::io::Write;
    edit_with(path, plan, &mut |file, bytes| file.write_all(bytes))
}

/// Fills the staged temp file; tests inject a failing one.
type WriteTemp<'a> = &'a mut dyn FnMut(&mut std::fs::File, &[u8]) -> std::io::Result<()>;

fn edit_with<E>(
    path: &std::path::Path,
    mut plan: impl FnMut(Option<&[u8]>) -> Result<Vec<u8>, E>,
    write: WriteTemp,
) -> Result<Outcome, E> {
    let mut refused = None;
    let outcome = retry_commit(|| {
        let original = match std::fs::read(path) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(CommitFailure::new("read", error)),
        };
        let new = match plan(original.as_deref()) {
            Ok(new) => new,
            Err(error) => {
                refused = Some(error);
                return Ok(Outcome::Unchanged);
            }
        };
        match original {
            Some(original) => replace_once(path, &original, &new, &mut *write),
            None => create_once(path, &new, &mut *write),
        }
    });
    match refused {
        Some(error) => Err(error),
        None => Ok(outcome),
    }
}

fn create_once(
    path: &std::path::Path,
    new: &[u8],
    write: WriteTemp,
) -> Result<Outcome, CommitFailure> {
    let temp = stage(path, new, None, write)?;
    // A hard link publishes the complete file and fails if `path` exists.
    // Dropping `temp` then removes only its own name.
    match std::fs::hard_link(&temp, path) {
        Ok(()) => Ok(Outcome::Migrated),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(Outcome::Modified),
        Err(error) => Err(CommitFailure::new("publish", error)),
    }
}

/// Replace `path` with `new` only if it still holds `expected`. The verifying
/// handle stays open until the rename: on Windows it shares read and delete
/// only, so no other writer can open the file but the replace goes through.
fn replace_once(
    path: &std::path::Path,
    expected: &[u8],
    new: &[u8],
    write: WriteTemp,
) -> Result<Outcome, CommitFailure> {
    use std::io::Read;
    let not_found = |error: &std::io::Error| error.kind() == std::io::ErrorKind::NotFound;
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if not_found(&error) => return Ok(Outcome::Modified),
        Err(error) => return Err(CommitFailure::new("inspect", error)),
    };
    if !meta.file_type().is_file() {
        return Err(CommitFailure::permanent("inspect", "not a regular file"));
    }
    // A rename would replace a read-only file that an in-place write cannot.
    if meta.permissions().readonly() {
        return Err(CommitFailure::new(
            "inspect",
            std::io::Error::new(std::io::ErrorKind::PermissionDenied, "read-only file"),
        ));
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x1;
        const FILE_SHARE_DELETE: u32 = 0x4;
        options.share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE);
    }
    let mut file = match options.open(path) {
        Ok(file) => file,
        Err(error) if not_found(&error) => return Ok(Outcome::Modified),
        Err(error) => return Err(CommitFailure::new("lock", error)),
    };
    let mut current = Vec::new();
    file.read_to_end(&mut current)
        .map_err(|error| CommitFailure::new("re-read", error))?;
    if current != expected {
        return Ok(Outcome::Modified);
    }
    let mut temp = stage(path, new, Some(meta.permissions()), write)?;
    std::fs::rename(&temp, path).map_err(|error| CommitFailure::new("replace", error))?;
    temp.disable_cleanup(true);
    drop(file);
    Ok(Outcome::Migrated)
}

/// A synced sibling of `path` holding `new`, deleted on drop unless published.
/// On Unix it takes `permissions` (the replaced file's mode).
fn stage(
    path: &std::path::Path,
    new: &[u8],
    permissions: Option<std::fs::Permissions>,
    write: WriteTemp,
) -> Result<tempfile::TempPath, CommitFailure> {
    let dir = path
        .parent()
        .ok_or_else(|| CommitFailure::permanent("stage", "no parent directory"))?;
    let mut temp = tempfile::Builder::new()
        .prefix(".entropia-pair-")
        .make_in(dir, |temp| {
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(temp)
        })
        .map_err(|error| CommitFailure::new("stage", error))?;
    #[cfg(unix)]
    if let Some(permissions) = permissions {
        temp.as_file()
            .set_permissions(permissions)
            .map_err(|error| CommitFailure::new("stage", error))?;
    }
    #[cfg(not(unix))]
    let _ = permissions;
    let written = write(temp.as_file_mut(), new).and_then(|()| temp.as_file().sync_all());
    // Close the handle first so the temp file can be deleted on every platform.
    let temp = temp.into_temp_path();
    written.map_err(|error| CommitFailure::new("write", error))?;
    Ok(temp)
}

/// Stage the connector and move each recognized `entropia` entry to it. Every
/// assistant is independent: one failure never stops the others.
#[cfg(any(windows, test))]
pub fn migrate_configs(
    home: &std::path::Path,
    payload: &std::path::Path,
    profile: Option<&str>,
    access: &super::access::AgentAccess,
    targets: &ConfigTargets,
) -> Vec<(Assistant, Outcome)> {
    targets
        .all()
        .into_iter()
        .map(|(assistant, path)| {
            let outcome = retry_commit(|| {
                migrate_config_once(home, payload, profile, access, assistant, path)
            });
            (assistant, outcome)
        })
        .collect()
}

#[cfg(any(windows, test))]
fn migrate_config_once(
    home: &std::path::Path,
    payload: &std::path::Path,
    profile: Option<&str>,
    access: &super::access::AgentAccess,
    assistant: Assistant,
    path: &std::path::Path,
) -> Result<Outcome, CommitFailure> {
    let original = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Outcome::Absent);
        }
        Err(error) => return Err(CommitFailure::new("read", error)),
    };
    let text = std::str::from_utf8(&original)
        .map_err(|_| CommitFailure::permanent("parse", "not UTF-8"))?;
    let changed = stage_and_plan(home, payload, profile, access, assistant, text)
        .map_err(|error| CommitFailure::permanent("plan", error))?;
    match changed {
        Some(changed) => commit_once(path, &original, changed.as_bytes()),
        None => Ok(Outcome::Unchanged),
    }
}

/// A dev profile never rewrites the real assistant configurations: it returns
/// without staging or reading anything. Tests and tools targeting isolated paths
/// call [`migrate_configs`] directly.
#[cfg(any(windows, test))]
pub fn migrate_at_startup(
    home: &std::path::Path,
    payload: &std::path::Path,
    profile: Option<&str>,
    access: &super::access::AgentAccess,
    targets: &ConfigTargets,
) -> Result<Vec<(Assistant, Outcome)>, String> {
    if profile.is_some() {
        return Ok(Vec::new());
    }
    let current = super::connector_copy::stage(home, None, payload)?;
    let outcomes = migrate_configs(home, payload, None, access, targets);
    if outcomes
        .iter()
        .all(|(_, outcome)| !matches!(outcome, Outcome::Modified | Outcome::Failed(_)))
    {
        match startup_config_commands(targets) {
            Ok(referenced) => {
                super::connector_copy::prune_generations(home, profile, &current, &referenced);
            }
            Err((assistant, path, reason)) => {
                log::warn!(target: "automation", "connector copy cleanup skipped: {assistant:?} config {} {reason}", path.display());
            }
        }
    }
    Ok(outcomes)
}

#[cfg(any(windows, test))]
/// The `entropia` command of every config `setup::install` writes, including
/// entries startup left unchanged, so a generation any of them still launches is
/// never pruned. Fails with the assistant, file and reason when an existing
/// config cannot be read, or cannot be parsed while its text mentions `entropia`:
/// a text that never mentions it cannot launch a connector copy.
fn startup_config_commands(
    targets: &ConfigTargets,
) -> Result<Vec<String>, (Assistant, std::path::PathBuf, &'static str)> {
    let mut commands = Vec::new();
    for (assistant, path) in targets.all() {
        let blocked = |reason| (assistant, path.to_path_buf(), reason);
        match std::fs::symlink_metadata(path) {
            Ok(metadata) if metadata.file_type().is_file() => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Ok(_) => return Err(blocked("is not a regular file")),
            Err(_) => return Err(blocked("cannot be inspected")),
        }
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return Err(blocked("cannot be read")),
        };
        let text = std::str::from_utf8(&bytes).map_err(|_| blocked("is not UTF-8"))?;
        let command = match assistant {
            Assistant::OpenCode => json_config_command(text, "mcp", true),
            Assistant::Codex => toml_config_command(text),
            // Every other target has Claude's shape (`mcpServers.entropia.command`).
            _ => json_config_command(text, "mcpServers", false),
        };
        match command {
            Ok(Some(command)) => commands.push(command),
            Ok(None) => {}
            Err(()) if !text.contains("entropia") => {}
            Err(()) => return Err(blocked("cannot be parsed and mentions entropia")),
        }
    }
    Ok(commands)
}

#[cfg(any(windows, test))]
fn json_config_command(
    input: &str,
    servers_key: &str,
    command_is_array: bool,
) -> Result<Option<String>, ()> {
    let root = object(input).ok_or(())?;
    let Some(servers) = root.0.get(servers_key) else {
        return Ok(None);
    };
    let servers = object(servers.get()).ok_or(())?;
    let Some(entry) = servers.0.get("entropia") else {
        return Ok(None);
    };
    let entry = object(entry.get()).ok_or(())?;
    let Some(command) = entry.0.get("command") else {
        return Ok(None);
    };
    if command_is_array {
        let parts: Vec<&RawValue> = serde_json::from_str(command.get()).map_err(|_| ())?;
        let Some(first) = parts.first() else {
            return Ok(None);
        };
        Ok(Some(string(first.get()).ok_or(())?))
    } else {
        Ok(Some(string(command.get()).ok_or(())?))
    }
}

#[cfg(any(windows, test))]
fn toml_config_command(input: &str) -> Result<Option<String>, ()> {
    let document = input
        .parse::<toml_edit::Document<String>>()
        .map_err(|_| ())?;
    let Some(entry) = document
        .get("mcp_servers")
        .and_then(|servers| servers.get("entropia"))
    else {
        return Ok(None);
    };
    let Some(command) = entry.get("command") else {
        return Ok(None);
    };
    Ok(Some(command.as_str().ok_or(())?.to_owned()))
}

/// Startup entry: never fatal; every outcome is only logged.
#[cfg(windows)]
pub fn run_at_startup(app: &tauri::AppHandle, access: &super::access::AgentAccess) {
    use tauri::Manager;
    let (home, exe) = match (app.path().home_dir(), std::env::current_exe()) {
        (Ok(home), Ok(exe)) => (home, exe),
        _ => {
            log::warn!(target: "automation", "connector migration skipped: cannot resolve home or executable");
            return;
        }
    };
    let Some(directory) = exe.parent() else {
        return;
    };
    let payload = directory.join(super::connector::connector_file_name());
    if !payload.is_file() {
        return;
    }
    let paths = super::setup::ConfigPaths::from_home(&home, |name| std::env::var_os(name));
    let targets = ConfigTargets::from_paths(&home, &paths);
    let outcomes = match migrate_at_startup(
        &home,
        &payload,
        crate::dev_profile::active(),
        access,
        &targets,
    ) {
        Ok(outcomes) => outcomes,
        Err(error) => {
            log::warn!(target: "automation", "connector staging skipped: {error}");
            return;
        }
    };
    for (assistant, outcome) in outcomes {
        match outcome {
            Outcome::Migrated => {
                log::info!(target: "automation", "{assistant:?} now launches the staged connector")
            }
            Outcome::Unchanged | Outcome::Absent => {}
            Outcome::Modified => {
                log::warn!(target: "automation", "{assistant:?} config changed while migrating; left as is")
            }
            Outcome::Failed(error) => {
                log::warn!(target: "automation", "{assistant:?} connector migration skipped: {error}")
            }
        }
    }
}

#[cfg(any(windows, test))]
fn msix_family_parts(path: &str) -> Option<(String, String, String, String)> {
    let lower = path.replace('/', "\\").to_ascii_lowercase();
    let marker = "\\windowsapps\\";
    let idx = lower.find(marker)?;
    let rest = &lower[idx + marker.len()..];
    let (pkg, tail) = rest.split_once('\\')?;
    let (name, after_name) = pkg.split_once('_')?;
    let (_, pub_id) = after_name.rsplit_once("__")?;
    if name.is_empty() || pub_id.is_empty() || tail.is_empty() {
        return None;
    }
    Some((
        lower[..idx].to_string(),
        name.to_string(),
        pub_id.to_string(),
        tail.to_string(),
    ))
}

#[cfg(any(windows, test))]
fn same_msix_family_connector(candidate: &str, payload_path: &str) -> bool {
    matches!((msix_family_parts(candidate), msix_family_parts(payload_path)), (Some(a), Some(b)) if a == b)
}

#[cfg(any(windows, test))]
fn stage_and_plan(
    home: &std::path::Path,
    payload: &std::path::Path,
    profile: Option<&str>,
    access: &super::access::AgentAccess,
    assistant: Assistant,
    input: &str,
) -> Result<Option<String>, String> {
    let staged = super::connector_copy::stage(home, profile, payload)?;
    let new_command = staged
        .to_str()
        .ok_or("staged connector path is not UTF-8")?;
    super::connector_copy::verify_generation(home, profile, new_command)
        .ok_or("staged connector verification failed")?;
    let clients = access.view()?.clients;
    let ids: Vec<&str> = clients.iter().map(|client| client.id.as_str()).collect();
    let old = match assistant {
        Assistant::Codex => toml_entry(input),
        _ => json_entry(input, assistant),
    }
    .map(|entry| entry.0);
    let generation = old
        .as_deref()
        .and_then(|command| super::connector_copy::verify_generation(home, profile, command));
    let payload_path = payload
        .to_str()
        .ok_or("bundled connector path is not UTF-8")?;
    let mut extra_paths = vec![payload_path];
    if let Some(old_cmd) = old
        .as_deref()
        .filter(|cmd| same_msix_family_connector(cmd, payload_path))
    {
        extra_paths.push(old_cmd);
    }
    Ok(migrate_with_generation(
        assistant,
        input,
        new_command,
        profile,
        &ids,
        &extra_paths,
        generation.as_ref(),
    )
    .filter(|changed| changed != input))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::connector::CONNECTOR_ALIAS;
    use sha2::Digest;

    fn fixtures() -> Vec<(Assistant, String)> {
        let alias = CONNECTOR_ALIAS;
        vec![
            (Assistant::Claude, format!("{{\n  \"other\": 1, \"mcpServers\": {{\"other\": {{\"command\":\"x\"}}, \"entropia\": {{\"type\": \"stdio\", \"command\": \"{alias}\", \"args\": [\"--client\", \"cl_123\", \"--profile\", \"lab\"]}}}}\n}}\n")),
            (Assistant::OpenCode, format!("{{\n \"mcp\": {{\"other\": {{\"type\":\"remote\"}}, \"entropia\": {{\"type\":\"local\", \"command\":[\"{alias}\", \"--client\", \"cl_123\", \"--profile\", \"lab\"]}}}}, \"theme\":\"dark\"\n}}\n")),
            (Assistant::Codex, format!("# keep\n[mcp_servers.other]\ncommand = 'x'\n\n[mcp_servers.entropia]\ncommand = \"{alias}\" # retain\nargs = [\"--client\", \"cl_123\", \"--profile\", \"lab\"]\n")),
            (Assistant::Pi, format!("{{\"mcpServers\": {{\"entropia\": {{\"command\": \"{alias}\", \"args\": [\"--client\", \"cl_123\", \"--profile\", \"lab\"]}}}}, \"settings\": {{\"x\": 1}}}}\n")),
            (Assistant::Antigravity, format!("{{\n  \"mcpServers\": {{\n    \"github\": {{\"serverUrl\": \"https://x\"}},\n    \"entropia\": {{\"command\": \"{alias}\", \"args\": [\"--client\", \"cl_123\", \"--profile\", \"lab\"], \"env\": {{}}}}\n  }}\n}}\n")),
            (Assistant::Gemini, format!("{{\"theme\": \"GitHub\", \"mcpServers\": {{\"entropia\": {{\"command\": \"{alias}\", \"args\": [\"--client\", \"cl_123\", \"--profile\", \"lab\"], \"trust\": false}}}}}}")),
            (Assistant::Copilot, format!("{{\"mcpServers\": {{\"entropia\": {{\"type\": \"local\", \"command\": \"{alias}\", \"args\": [\"--client\", \"cl_123\", \"--profile\", \"lab\"], \"tools\": [\"*\"]}}}}}}\n")),
            (Assistant::Cursor, format!("{{\"mcpServers\": {{\"other\": {{\"url\": \"https://x\"}}, \"entropia\": {{\"type\": \"stdio\", \"command\": \"{alias}\", \"args\": [\"--client\", \"cl_123\", \"--profile\", \"lab\"]}}}}}}\n")),
        ]
    }

    #[test]
    fn every_assistant_has_a_fixture() {
        let covered: Vec<Assistant> = fixtures().into_iter().map(|(a, _)| a).collect();
        assert_eq!(
            covered,
            vec![
                Assistant::Claude,
                Assistant::OpenCode,
                Assistant::Codex,
                Assistant::Pi,
                Assistant::Antigravity,
                Assistant::Gemini,
                Assistant::Copilot,
                Assistant::Cursor,
            ]
        );
    }

    #[test]
    fn entry_type_is_accepted_only_where_the_assistant_documents_it() {
        let entry = |kind: Option<&str>| {
            let kind = kind.map_or(String::new(), |k| format!("\"type\":\"{k}\","));
            format!(
                r#"{{"mcpServers":{{"entropia":{{{kind}"command":"{CONNECTOR_ALIAS}","args":["--client","cl_123"]}}}}}}"#
            )
        };
        let run = |assistant, input: &str| migrate(assistant, input, "new", None, &["cl_123"], &[]);
        for assistant in [
            Assistant::Claude,
            Assistant::Pi,
            Assistant::Antigravity,
            Assistant::Gemini,
            Assistant::Copilot,
            Assistant::Cursor,
        ] {
            for kind in [None, Some("stdio")] {
                assert!(
                    run(assistant, &entry(kind)).is_some(),
                    "{assistant:?} {kind:?}"
                );
            }
            for kind in ["http", "sse", "streamable-http"] {
                assert_eq!(
                    run(assistant, &entry(Some(kind))),
                    None,
                    "{assistant:?} {kind}"
                );
            }
            let local = run(assistant, &entry(Some("local")));
            assert_eq!(
                local.is_some(),
                assistant == Assistant::Copilot,
                "{assistant:?}"
            );
            let remote = format!(
                r#"{{"mcpServers":{{"entropia":{{"url":"https://x","command":"{CONNECTOR_ALIAS}","args":["--client","cl_123"]}}}}}}"#
            );
            assert_eq!(run(assistant, &remote), None, "{assistant:?} url");
        }
    }

    #[test]
    fn migrates_only_command_bytes_for_each_client() {
        for (assistant, input) in fixtures() {
            let expected = input.replacen(
                &format!("\"{CONNECTOR_ALIAS}\""),
                "\"C:\\\\staged\\\\connector.exe\"",
                1,
            );
            assert_eq!(
                migrate(
                    assistant,
                    &input,
                    r"C:\staged\connector.exe",
                    Some("lab"),
                    &["cl_123"],
                    &[]
                ),
                Some(expected)
            );
        }
    }

    #[test]
    fn rejects_nonmatching_pair_profile_variant_and_invalid_input() {
        for (assistant, input) in fixtures() {
            assert_eq!(
                migrate(assistant, &input, "new", Some("lab"), &["cl_other"], &[]),
                None
            );
            assert_eq!(
                migrate(assistant, &input, "new", None, &["cl_123"], &[]),
                None
            );
            assert_eq!(
                migrate(
                    assistant,
                    &input,
                    "new",
                    Some("../escape"),
                    &["cl_123"],
                    &[]
                ),
                None
            );
            assert_eq!(
                migrate(
                    assistant,
                    &input.replace(CONNECTOR_ALIAS, "another-connector.exe"),
                    "new",
                    Some("lab"),
                    &["cl_123"],
                    &[]
                ),
                None
            );
            assert_eq!(
                migrate(
                    assistant,
                    &input.replace("--profile", "--unknown"),
                    "new",
                    Some("lab"),
                    &["cl_123"],
                    &[]
                ),
                None
            );
            assert_eq!(
                migrate(assistant, "invalid", "new", Some("lab"), &["cl_123"], &[]),
                None
            );
        }
    }

    #[test]
    fn shared_profile_and_only_trusted_old_paths_are_accepted() {
        let old = format!(r"C:\Program Files\EntropIA\{CONNECTOR_ALIAS}");
        let encoded = serde_json::to_string(&old).unwrap();
        let input = format!(
            r#"{{"mcpServers":{{"entropia":{{"command":{encoded},"args":["--client","cl_123"]}}}}}}"#
        );
        assert_eq!(
            migrate(Assistant::Claude, &input, "new", None, &["cl_123"], &[]),
            None
        );
        assert_eq!(
            migrate(Assistant::Claude, &input, "new", None, &["cl_123"], &[&old]),
            Some(input.replacen(&encoded, "\"new\"", 1))
        );
    }

    #[test]
    fn migrates_a_verified_staged_generation_on_second_update() {
        let dir = tempfile::tempdir().unwrap();
        let payload = dir.path().join("payload");
        std::fs::write(&payload, b"first").unwrap();
        let first =
            crate::automation::connector_copy::stage(dir.path(), Some("lab"), &payload).unwrap();
        std::fs::write(&payload, b"second").unwrap();
        let second =
            crate::automation::connector_copy::stage(dir.path(), Some("lab"), &payload).unwrap();
        let first = first.to_str().unwrap();
        let second = second.to_str().unwrap();
        let verified =
            crate::automation::connector_copy::verify_generation(dir.path(), Some("lab"), first)
                .unwrap();
        assert!(
            crate::automation::connector_copy::verify_generation(dir.path(), None, first).is_none()
        );
        for (assistant, input) in fixtures() {
            let first_config =
                migrate(assistant, &input, first, Some("lab"), &["cl_123"], &[]).unwrap();
            let expected = first_config.replacen(
                &serde_json::to_string(first).unwrap(),
                &serde_json::to_string(second).unwrap(),
                1,
            );
            assert_eq!(
                migrate_with_generation(
                    assistant,
                    &first_config,
                    second,
                    Some("lab"),
                    &["cl_123"],
                    &[],
                    Some(&verified)
                ),
                Some(expected)
            );
            assert_eq!(
                migrate_with_generation(
                    assistant,
                    &first_config,
                    second,
                    Some("other"),
                    &["cl_123"],
                    &[],
                    Some(&verified)
                ),
                None
            );
            let unknown =
                first_config.replace(&serde_json::to_string(first).unwrap(), "\"unknown\"");
            assert_eq!(
                migrate_with_generation(
                    assistant,
                    &unknown,
                    second,
                    Some("lab"),
                    &["cl_123"],
                    &[],
                    Some(&verified)
                ),
                None
            );
        }
        std::fs::write(first, b"tampered").unwrap();
        assert!(crate::automation::connector_copy::verify_generation(
            dir.path(),
            Some("lab"),
            first
        )
        .is_none());
    }

    #[test]
    fn orchestration_stages_before_planning_fixture_changes() {
        use crate::automation::access::{AgentAccess, SecretStore};
        use std::sync::Arc;
        struct Secrets;
        impl SecretStore for Secrets {
            fn set(&self, _: &str, _: &str) -> Result<(), String> {
                Ok(())
            }
            fn delete(&self, _: &str) -> Result<(), String> {
                Ok(())
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let access = AgentAccess::load(dir.path(), Arc::new(Secrets));
        let id = access.create_client("fixture").unwrap().id;
        let payload = dir.path().join("payload");
        let config = dir.path().join("claude.json");
        let original = format!(
            r#"{{"mcpServers":{{"entropia":{{"command":"{CONNECTOR_ALIAS}","args":["--client","{id}","--profile","lab"]}}}}}}"#
        );
        std::fs::write(&config, &original).unwrap();
        assert!(plan_fixture(
            dir.path(),
            &payload,
            Some("lab"),
            &access,
            Assistant::Claude,
            &config
        )
        .is_err());
        assert_eq!(std::fs::read_to_string(&config).unwrap(), original);
        std::fs::write(&payload, b"connector fixture").unwrap();
        let changed = plan_fixture(
            dir.path(),
            &payload,
            Some("lab"),
            &access,
            Assistant::Claude,
            &config,
        )
        .unwrap()
        .unwrap();
        let staged =
            crate::automation::connector_copy::stage(dir.path(), Some("lab"), &payload).unwrap();
        let expected = original.replacen(
            &format!("\"{CONNECTOR_ALIAS}\""),
            &serde_json::to_string(staged.to_str().unwrap()).unwrap(),
            1,
        );
        assert_eq!(changed, expected);
        assert_eq!(std::fs::read_to_string(&config).unwrap(), original);
        assert!(plan_fixture(
            dir.path(),
            &payload,
            Some("other"),
            &access,
            Assistant::Claude,
            &config
        )
        .unwrap()
        .is_none());
        assert_eq!(std::fs::read_to_string(&config).unwrap(), original);
        let nonmatching = original.replace(
            CONNECTOR_ALIAS,
            if cfg!(feature = "local-ml") {
                "entropia-agent-connector.exe"
            } else {
                "entropia-pro-agent-connector.exe"
            },
        );
        std::fs::write(&config, &nonmatching).unwrap();
        assert!(plan_fixture(
            dir.path(),
            &payload,
            Some("lab"),
            &access,
            Assistant::Claude,
            &config
        )
        .unwrap()
        .is_none());
        assert_eq!(std::fs::read_to_string(&config).unwrap(), nonmatching);
    }

    fn plan_fixture(
        home: &std::path::Path,
        payload: &std::path::Path,
        profile: Option<&str>,
        access: &crate::automation::access::AgentAccess,
        assistant: Assistant,
        config: &std::path::Path,
    ) -> Result<Option<String>, String> {
        let input = std::fs::read_to_string(config).map_err(|e| e.to_string())?;
        stage_and_plan(home, payload, profile, access, assistant, &input)
    }

    #[test]
    fn refuses_duplicate_target_fields() {
        let input = format!(
            r#"{{"mcpServers":{{"entropia":{{"command":"{CONNECTOR_ALIAS}","command":"{CONNECTOR_ALIAS}","args":["--client","cl_123"]}}}}}}"#
        );
        assert_eq!(
            migrate(Assistant::Claude, &input, "new", None, &["cl_123"], &[]),
            None
        );
    }

    struct NoSecrets;
    impl crate::automation::access::SecretStore for NoSecrets {
        fn set(&self, _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn delete(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
    }

    fn access_with_client(
        dir: &std::path::Path,
    ) -> (crate::automation::access::AgentAccess, String) {
        let access =
            crate::automation::access::AgentAccess::load(dir, std::sync::Arc::new(NoSecrets));
        let id = access.create_client("fixture").unwrap().id;
        (access, id)
    }

    #[test]
    fn a_config_changed_by_someone_else_is_refused_and_left_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("claude.json");
        std::fs::write(&config, b"{\"a\":1}").unwrap();
        std::fs::write(&config, b"{\"a\":1,\"external\":true}").unwrap();
        assert_eq!(
            commit_if_unchanged(&config, b"{\"a\":1}", b"{\"a\":2}"),
            Outcome::Modified
        );
        assert_eq!(
            std::fs::read(&config).unwrap(),
            b"{\"a\":1,\"external\":true}"
        );
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            1,
            "no replacement file is left behind"
        );
        assert_eq!(
            commit_if_unchanged(&config, b"{\"a\":1,\"external\":true}", b"{\"a\":2}"),
            Outcome::Migrated
        );
        assert_eq!(std::fs::read(&config).unwrap(), b"{\"a\":2}");
        assert!(matches!(
            commit_if_unchanged(&dir.path().join("gone.json"), b"x", b"y"),
            Outcome::Failed(_)
        ));
    }

    #[test]
    fn a_failed_publish_leaves_the_config_and_its_folder_as_found() {
        use std::io::Write;
        for existed in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let config = dir.path().join("mcp.json");
            if existed {
                std::fs::write(&config, b"{\"a\":1}").unwrap();
            }
            let mut writes = 0;
            let outcome = edit_with(
                &config,
                |_| Ok::<_, ()>(b"XXXXXXXXXXXX".to_vec()),
                &mut |file, bytes| {
                    writes += 1;
                    file.write_all(&bytes[..4])?;
                    Err(std::io::Error::other("disk full"))
                },
            )
            .unwrap();
            assert!(
                matches!(outcome, Outcome::Failed(_)),
                "existed {existed}: {outcome:?}"
            );
            assert_eq!(writes, 1, "a failed write is not retried");
            if existed {
                assert_eq!(std::fs::read(&config).unwrap(), b"{\"a\":1}");
            } else {
                assert!(!config.exists(), "nothing is published");
            }
            assert_eq!(
                std::fs::read_dir(dir.path()).unwrap().count(),
                usize::from(existed),
                "existed {existed}: no temp file left"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_verifying_handle_blocks_other_writers_and_lets_the_replace_through() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("mcp.json");
        std::fs::write(&config, b"{\"a\":1}").unwrap();
        let outcome = edit_with(
            &config,
            |_| Ok::<_, ()>(b"{\"a\":2}".to_vec()),
            &mut |file, bytes| {
                // Runs while the verified handle is held.
                let writer = std::fs::OpenOptions::new().write(true).open(&config);
                assert_eq!(writer.err().and_then(|e| e.raw_os_error()), Some(32));
                file.write_all(bytes)
            },
        )
        .unwrap();
        assert_eq!(outcome, Outcome::Migrated);
        assert_eq!(std::fs::read(&config).unwrap(), b"{\"a\":2}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn a_writer_holding_the_config_open_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("claude.json");
        std::fs::write(&config, b"original").unwrap();
        let _writer = std::fs::OpenOptions::new()
            .write(true)
            .open(&config)
            .unwrap();
        assert!(matches!(
            commit_if_unchanged(&config, b"original", b"changed"),
            Outcome::Failed(_)
        ));
        assert_eq!(std::fs::read(&config).unwrap(), b"original");
    }

    #[test]
    fn startup_prunes_only_unreferenced_generations_for_the_migrated_profile() {
        let home = tempfile::tempdir().unwrap();
        let (access, _) = access_with_client(home.path());
        let payload = home.path().join("payload.exe");
        std::fs::write(&payload, b"referenced generation").unwrap();
        let referenced =
            crate::automation::connector_copy::stage(home.path(), None, &payload).unwrap();
        std::fs::write(&payload, b"unreferenced generation").unwrap();
        let unreferenced =
            crate::automation::connector_copy::stage(home.path(), None, &payload).unwrap();
        let other_profile =
            crate::automation::connector_copy::stage(home.path(), Some("lab"), &payload).unwrap();
        std::fs::write(&payload, b"current generation").unwrap();
        let targets = ConfigTargets::from_home(home.path());
        std::fs::create_dir_all(targets.claude.parent().unwrap()).unwrap();
        let config = format!(
            r#"{{"mcpServers":{{"entropia":{{"command":{},"args":["--client","cl_unpaired"]}}}}}}"#,
            serde_json::to_string(referenced.to_str().unwrap()).unwrap()
        );
        std::fs::write(&targets.claude, &config).unwrap();

        let outcomes = migrate_at_startup(
            home.path(),
            &payload,
            None,
            &access,
            &ConfigTargets::from_home(home.path()),
        )
        .unwrap();
        let current =
            crate::automation::connector_copy::stage(home.path(), None, &payload).unwrap();
        let record = |generation: &std::path::Path| {
            generation.with_file_name(format!(
                "{}.published",
                generation.file_stem().unwrap().to_string_lossy()
            ))
        };

        assert_eq!(outcomes[0], (Assistant::Claude, Outcome::Unchanged));
        assert!(!unreferenced.exists(), "unreferenced generation remains");
        assert!(!record(&unreferenced).exists(), "orphaned record remains");
        assert!(referenced.is_file(), "referenced generation was removed");
        assert!(
            record(&referenced).is_file(),
            "referenced record was removed"
        );
        assert!(current.is_file(), "current generation was removed");
        assert!(record(&current).is_file(), "current record was removed");
        assert!(other_profile.is_file(), "another profile was touched");
        assert_eq!(std::fs::read_to_string(&targets.claude).unwrap(), config);
    }

    /// Targets whose Pi directory is `custom`, as PI_CODING_AGENT_DIR allows.
    fn targets_with_pi_dir(home: &std::path::Path, custom: &std::path::Path) -> ConfigTargets {
        let custom = custom.as_os_str().to_owned();
        ConfigTargets::from_paths(
            home,
            &crate::automation::setup::ConfigPaths::from_home(home, |name| {
                (name == "PI_CODING_AGENT_DIR").then(|| custom.clone())
            }),
        )
    }

    #[test]
    fn startup_migrates_pi_under_its_custom_directory() {
        let home = tempfile::tempdir().unwrap();
        let (access, id) = access_with_client(home.path());
        let payload = home.path().join("payload.exe");
        std::fs::write(&payload, b"connector").unwrap();
        let pi_dir = home.path().join("custom-pi");
        std::fs::create_dir_all(&pi_dir).unwrap();
        let targets = targets_with_pi_dir(home.path(), &pi_dir);
        assert_eq!(targets.pi, pi_dir.join("mcp.json"));
        let pi_config = format!(
            r#"{{"mcpServers":{{"entropia":{{"command":"{CONNECTOR_ALIAS}","args":["--client","{id}"]}}}}}}"#
        );
        std::fs::write(&targets.pi, &pi_config).unwrap();

        let outcomes = migrate_at_startup(home.path(), &payload, None, &access, &targets).unwrap();

        assert!(
            outcomes.contains(&(Assistant::Pi, Outcome::Migrated)),
            "{outcomes:?}"
        );
        let staged = crate::automation::connector_copy::stage(home.path(), None, &payload).unwrap();
        assert_eq!(
            std::fs::read_to_string(&targets.pi).unwrap(),
            pi_config.replacen(
                &format!("\"{CONNECTOR_ALIAS}\""),
                &serde_json::to_string(staged.to_str().unwrap()).unwrap(),
                1
            )
        );
        assert!(
            !home.path().join(".pi").exists(),
            "the default Pi directory was created"
        );
    }

    #[test]
    fn startup_keeps_a_generation_an_unpaired_pi_entry_still_launches() {
        let home = tempfile::tempdir().unwrap();
        let (access, _) = access_with_client(home.path());
        let payload = home.path().join("payload.exe");
        std::fs::write(&payload, b"generation pi launches").unwrap();
        let pi_generation =
            crate::automation::connector_copy::stage(home.path(), None, &payload).unwrap();
        std::fs::write(&payload, b"current generation").unwrap();
        let pi_dir = home.path().join("custom-pi");
        std::fs::create_dir_all(&pi_dir).unwrap();
        let targets = targets_with_pi_dir(home.path(), &pi_dir);
        let pi_config = format!(
            r#"{{"mcpServers":{{"entropia":{{"command":{},"args":["--client","cl_unpaired"]}}}}}}"#,
            serde_json::to_string(pi_generation.to_str().unwrap()).unwrap()
        );
        std::fs::write(&targets.pi, &pi_config).unwrap();

        let outcomes = migrate_at_startup(home.path(), &payload, None, &access, &targets).unwrap();

        assert!(
            outcomes.contains(&(Assistant::Pi, Outcome::Unchanged)),
            "{outcomes:?}"
        );
        assert!(
            pi_generation.is_file(),
            "the generation Pi launches was pruned"
        );
        assert_eq!(std::fs::read_to_string(&targets.pi).unwrap(), pi_config);
    }

    #[test]
    fn startup_skips_pruning_when_pi_config_is_unreadable() {
        let home = tempfile::tempdir().unwrap();
        let (access, _) = access_with_client(home.path());
        let payload = home.path().join("payload.exe");
        std::fs::write(&payload, b"old generation").unwrap();
        let old = crate::automation::connector_copy::stage(home.path(), None, &payload).unwrap();
        std::fs::write(&payload, b"current generation").unwrap();
        let targets = ConfigTargets::from_home(home.path());
        // A directory where the file should be cannot be read as a config.
        std::fs::create_dir_all(&targets.pi).unwrap();
        assert_eq!(
            startup_config_commands(&targets),
            Err((Assistant::Pi, targets.pi.clone(), "is not a regular file"))
        );

        migrate_at_startup(home.path(), &payload, None, &access, &targets).unwrap();

        assert!(
            old.is_file(),
            "pruned although Pi's config could not be read"
        );
    }

    #[test]
    fn startup_scans_gemini_under_gemini_cli_home() {
        let home = tempfile::tempdir().unwrap();
        let custom = home.path().join("gh").into_os_string();
        let paths = crate::automation::setup::ConfigPaths::from_home(home.path(), |name| {
            (name == "GEMINI_CLI_HOME").then(|| custom.clone())
        });
        let targets = ConfigTargets::from_paths(home.path(), &paths);
        assert_eq!(
            targets.gemini,
            home.path().join("gh").join(".gemini").join("settings.json")
        );
        std::fs::create_dir_all(targets.gemini.parent().unwrap()).unwrap();
        std::fs::write(
            &targets.gemini,
            b"// comment\n{\"mcpServers\":{\"entropia\":{}}}",
        )
        .unwrap();
        let blocked = |reason| Err((Assistant::Gemini, targets.gemini.clone(), reason));
        assert_eq!(
            startup_config_commands(&targets),
            blocked("cannot be parsed and mentions entropia")
        );
        std::fs::write(&targets.gemini, b"{\"theme\":\"\xff\"}").unwrap();
        assert_eq!(startup_config_commands(&targets), blocked("is not UTF-8"));
    }

    #[test]
    fn a_commented_config_of_any_new_assistant_blocks_pruning_and_stays_byte_identical() {
        let new_targets = |t: &ConfigTargets| {
            [
                (Assistant::Pi, t.pi.clone()),
                (Assistant::Antigravity, t.antigravity.clone()),
                (Assistant::Gemini, t.gemini.clone()),
                (Assistant::Copilot, t.copilot.clone()),
                (Assistant::Cursor, t.cursor.clone()),
            ]
        };
        for index in 0..5 {
            let home = tempfile::tempdir().unwrap();
            let (access, id) = access_with_client(home.path());
            let payload = home.path().join("payload.exe");
            std::fs::write(&payload, b"old generation").unwrap();
            let old =
                crate::automation::connector_copy::stage(home.path(), None, &payload).unwrap();
            std::fs::write(&payload, b"current generation").unwrap();
            let targets = ConfigTargets::from_home(home.path());
            let (assistant, path) = new_targets(&targets)[index].clone();
            let commented = format!(
                "// mine\n{{\"mcpServers\":{{\"entropia\":{{\"command\":\"{CONNECTOR_ALIAS}\",\"args\":[\"--client\",\"{id}\"]}}}}}}\n"
            );
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &commented).unwrap();
            // The text mentions entropia, so it may launch a copy: pruning stops and says which.
            assert_eq!(
                startup_config_commands(&targets),
                Err((
                    assistant,
                    path.clone(),
                    "cannot be parsed and mentions entropia"
                ))
            );

            let outcomes =
                migrate_at_startup(home.path(), &payload, None, &access, &targets).unwrap();

            assert!(
                outcomes.contains(&(assistant, Outcome::Unchanged)),
                "{assistant:?}: {outcomes:?}"
            );
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                commented,
                "{assistant:?}"
            );
            assert!(
                old.is_file(),
                "{assistant:?}: pruned past an unreadable config"
            );
        }
    }

    #[test]
    fn a_commented_config_without_entropia_does_not_block_pruning() {
        for assistant in [Assistant::Gemini, Assistant::Cursor] {
            let home = tempfile::tempdir().unwrap();
            let (access, _) = access_with_client(home.path());
            let payload = home.path().join("payload.exe");
            std::fs::write(&payload, b"old generation").unwrap();
            let old =
                crate::automation::connector_copy::stage(home.path(), None, &payload).unwrap();
            std::fs::write(&payload, b"current generation").unwrap();
            let targets = ConfigTargets::from_home(home.path());
            let path = match assistant {
                Assistant::Gemini => targets.gemini.clone(),
                _ => targets.cursor.clone(),
            };
            let commented =
                "// mine\n{\"theme\": \"dark\", \"mcpServers\": {\"other\": {\"command\": \"x\"}}}\n";
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, commented).unwrap();

            let outcomes =
                migrate_at_startup(home.path(), &payload, None, &access, &targets).unwrap();

            assert!(
                outcomes.contains(&(assistant, Outcome::Unchanged)),
                "{assistant:?}: {outcomes:?}"
            );
            assert!(
                !old.exists(),
                "{assistant:?}: an unreferenced generation was kept"
            );
            assert_eq!(std::fs::read_to_string(&path).unwrap(), commented);
        }
    }

    #[cfg(windows)]
    #[test]
    fn startup_skips_a_locked_generation_then_prunes_it_on_a_later_start() {
        use std::os::windows::fs::OpenOptionsExt;
        let home = tempfile::tempdir().unwrap();
        let (access, _) = access_with_client(home.path());
        let payload = home.path().join("payload.exe");
        std::fs::write(&payload, b"old generation").unwrap();
        let old = crate::automation::connector_copy::stage(home.path(), None, &payload).unwrap();
        let _lock = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&old)
            .unwrap();
        std::fs::write(&payload, b"current generation").unwrap();

        migrate_at_startup(
            home.path(),
            &payload,
            None,
            &access,
            &ConfigTargets::from_home(home.path()),
        )
        .unwrap();
        assert!(old.is_file(), "a locked generation must be skipped");
        drop(_lock);
        migrate_at_startup(
            home.path(),
            &payload,
            None,
            &access,
            &ConfigTargets::from_home(home.path()),
        )
        .unwrap();
        assert!(
            !old.exists(),
            "the later startup should prune the unlocked file"
        );
        assert!(!old
            .with_file_name(format!(
                "{}.published",
                old.file_stem().unwrap().to_string_lossy()
            ))
            .exists());
    }

    #[test]
    fn modified_is_not_retried() {
        let mut attempts = 0;
        let outcome = retry_commit(|| {
            attempts += 1;
            Ok(Outcome::Modified)
        });
        assert_eq!(outcome, Outcome::Modified);
        assert_eq!(attempts, 1);
    }

    #[test]
    fn a_persistent_transient_failure_stays_failed_after_the_retry_bound() {
        let mut attempts = 0;
        let outcome = retry_commit(|| {
            attempts += 1;
            Err(CommitFailure::new(
                "read",
                std::io::Error::new(std::io::ErrorKind::Interrupted, "still held"),
            ))
        });
        assert!(matches!(outcome, Outcome::Failed(_)));
        assert_eq!(attempts, COMMIT_RETRY_ATTEMPTS);
    }

    #[cfg(windows)]
    #[test]
    fn retries_a_held_config_until_the_writer_releases_it() {
        use std::os::windows::fs::OpenOptionsExt;
        let home = tempfile::tempdir().unwrap();
        let (access, id) = access_with_client(home.path());
        let payload = home.path().join("payload.exe");
        std::fs::write(&payload, b"connector payload").unwrap();
        let targets = ConfigTargets::from_home(home.path());
        std::fs::create_dir_all(targets.claude.parent().unwrap()).unwrap();
        let original = format!(
            r#"{{"mcpServers":{{"entropia":{{"command":"{CONNECTOR_ALIAS}","args":["--client","{id}"]}}}}}}"#
        );
        std::fs::write(&targets.claude, &original).unwrap();
        let writer = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&targets.claude)
            .unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(30));
            drop(writer);
        });

        let outcomes = migrate_configs(home.path(), &payload, None, &access, &targets);
        release.join().unwrap();
        assert_eq!(outcomes[0], (Assistant::Claude, Outcome::Migrated));
        let migrated = std::fs::read_to_string(&targets.claude).unwrap();
        assert_ne!(migrated, original);
        assert!(migrated.contains(&hex::encode(sha2::Sha256::digest(b"connector payload"))));
    }

    #[test]
    fn startup_stages_and_migrates_only_entropia_entries_then_is_idempotent() {
        let home = tempfile::tempdir().unwrap();
        let (access, id) = access_with_client(home.path());
        let payload = home.path().join("payload.exe");
        std::fs::write(&payload, b"v1").unwrap();
        let targets = ConfigTargets::from_home(home.path());
        let alias = CONNECTOR_ALIAS;
        let claude = format!("{{\n  \"keep\": [1, 2],\n  \"mcpServers\": {{\"other\": {{\"command\": \"x\"}}, \"entropia\": {{\"command\": \"{alias}\", \"args\": [\"--client\", \"{id}\"]}}}}\n}}\n");
        let opencode = format!("{{\"theme\":\"dark\",\"mcp\":{{\"entropia\":{{\"type\":\"local\",\"command\":[\"{alias}\",\"--client\",\"{id}\"]}}}}}}");
        let codex = format!("# mine\n[mcp_servers.entropia]\ncommand = \"{alias}\" # keep\nargs = [\"--client\", \"{id}\"]\n[other]\nx = 1\n");
        let pi = format!("{{\"mcpServers\":{{\"entropia\":{{\"command\":\"{alias}\",\"args\":[\"--client\",\"{id}\"]}}}}}}");
        let antigravity = format!("{{\n  \"mcpServers\": {{\"other\": {{\"command\": \"x\"}}, \"entropia\": {{\"command\": \"{alias}\", \"args\": [\"--client\", \"{id}\"]}}}}\n}}\n");
        let gemini = format!("{{\"theme\":\"GitHub\",\"mcpServers\":{{\"entropia\":{{\"command\":\"{alias}\",\"args\":[\"--client\",\"{id}\"]}}}}}}");
        let copilot = format!("{{\"mcpServers\":{{\"entropia\":{{\"type\":\"stdio\",\"command\":\"{alias}\",\"args\":[\"--client\",\"{id}\"],\"tools\":[\"*\"]}}}}}}");
        let cursor = format!("{{\"mcpServers\":{{\"entropia\":{{\"type\":\"stdio\",\"command\":\"{alias}\",\"args\":[\"--client\",\"{id}\"]}}}}}}");
        let jsonc = format!("// comment\n{opencode}");
        let configs = [
            (&targets.claude, &claude),
            (&targets.opencode, &opencode),
            (&targets.codex, &codex),
            (&targets.pi, &pi),
            (&targets.antigravity, &antigravity),
            (&targets.gemini, &gemini),
            (&targets.copilot, &copilot),
            (&targets.cursor, &cursor),
        ];
        for (path, text) in configs {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let jsonc_path = targets.opencode.with_file_name("opencode.jsonc");
        std::fs::write(&jsonc_path, &jsonc).unwrap();

        let first = migrate_at_startup(
            home.path(),
            &payload,
            None,
            &access,
            &ConfigTargets::from_home(home.path()),
        )
        .unwrap();
        assert_eq!(first.len(), 8, "{first:?}");
        assert!(
            first
                .iter()
                .all(|(_, outcome)| *outcome == Outcome::Migrated),
            "{first:?}"
        );
        let staged = crate::automation::connector_copy::stage(home.path(), None, &payload).unwrap();
        let encoded = serde_json::to_string(staged.to_str().unwrap()).unwrap();
        for (path, text) in configs {
            assert_eq!(
                std::fs::read_to_string(path).unwrap(),
                text.replacen(&format!("\"{alias}\""), &encoded, 1)
            );
        }
        assert_eq!(
            std::fs::read_to_string(&jsonc_path).unwrap(),
            jsonc,
            "JSONC is left alone"
        );

        let migrated: Vec<Vec<u8>> = configs
            .iter()
            .map(|(p, _)| std::fs::read(p).unwrap())
            .collect();
        let second = migrate_at_startup(
            home.path(),
            &payload,
            None,
            &access,
            &ConfigTargets::from_home(home.path()),
        )
        .unwrap();
        assert!(
            second
                .iter()
                .all(|(_, outcome)| *outcome == Outcome::Unchanged),
            "{second:?}"
        );
        let after: Vec<Vec<u8>> = configs
            .iter()
            .map(|(p, _)| std::fs::read(p).unwrap())
            .collect();
        assert_eq!(migrated, after);

        std::fs::write(&payload, b"v2").unwrap();
        let update = migrate_at_startup(
            home.path(),
            &payload,
            None,
            &access,
            &ConfigTargets::from_home(home.path()),
        )
        .unwrap();
        assert!(
            update
                .iter()
                .all(|(_, outcome)| *outcome == Outcome::Migrated),
            "{update:?}"
        );
        assert!(std::fs::read_to_string(&targets.claude)
            .unwrap()
            .contains(&hex::encode(sha2::Sha256::digest(b"v2"))));
    }

    #[test]
    fn startup_skips_absent_clients_and_a_dev_profile_never_touches_real_configs() {
        let home = tempfile::tempdir().unwrap();
        let (access, id) = access_with_client(home.path());
        let payload = home.path().join("payload.exe");
        std::fs::write(&payload, b"v1").unwrap();
        let targets = ConfigTargets::from_home(home.path());
        let claude = format!(
            r#"{{"mcpServers":{{"entropia":{{"command":"{CONNECTOR_ALIAS}","args":["--client","{id}","--profile","lab"]}}}}}}"#
        );
        std::fs::write(&targets.claude, &claude).unwrap();
        let others = [
            &targets.pi,
            &targets.antigravity,
            &targets.gemini,
            &targets.copilot,
            &targets.cursor,
        ];
        for path in others {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, &claude).unwrap();
        }
        let outcomes = migrate_at_startup(
            home.path(),
            &payload,
            Some("lab"),
            &access,
            &ConfigTargets::from_home(home.path()),
        )
        .unwrap();
        assert!(outcomes.is_empty());
        assert_eq!(std::fs::read_to_string(&targets.claude).unwrap(), claude);
        for path in others {
            assert_eq!(std::fs::read_to_string(path).unwrap(), claude, "{path:?}");
        }
        assert!(
            !home.path().join(".entropia").exists(),
            "a dev profile stages nothing at startup"
        );
        // An isolated test path may still use a profile directly.
        let direct = migrate_configs(home.path(), &payload, Some("lab"), &access, &targets);
        assert_eq!(direct[0], (Assistant::Claude, Outcome::Migrated));
        assert_eq!(direct[1], (Assistant::OpenCode, Outcome::Absent));
        assert_eq!(direct[2], (Assistant::Codex, Outcome::Absent));
        assert_eq!(
            direct[3..].iter().map(|(a, _)| *a).collect::<Vec<_>>(),
            vec![
                Assistant::Pi,
                Assistant::Antigravity,
                Assistant::Gemini,
                Assistant::Copilot,
                Assistant::Cursor
            ]
        );
        assert!(
            direct[3..].iter().all(|(_, o)| *o == Outcome::Migrated),
            "{direct:?}"
        );
        // A missing payload is reported, not fatal, and nothing is rewritten.
        let shared = format!(
            r#"{{"mcpServers":{{"entropia":{{"command":"{CONNECTOR_ALIAS}","args":["--client","{id}"]}}}}}}"#
        );
        std::fs::write(&targets.claude, &shared).unwrap();
        assert!(migrate_at_startup(
            home.path(),
            &home.path().join("missing.exe"),
            None,
            &access,
            &ConfigTargets::from_home(home.path())
        )
        .is_err());
        assert_eq!(std::fs::read_to_string(&targets.claude).unwrap(), shared);
    }

    // Only Windows drive-letter paths are rewritten, so this fixture needs a
    // Windows temp dir; the production migration runs on Windows only.
    #[cfg(windows)]
    #[test]
    fn migrates_retired_same_family_msix_path_and_refuses_other_packages() {
        let home = tempfile::tempdir().unwrap();
        let (access, id) = access_with_client(home.path());
        let new_dir = home
            .path()
            .join("WindowsApps")
            .join("HumaLab.EntropIALite_1.9.18.0_x64__abc123")
            .join("app");
        std::fs::create_dir_all(&new_dir).unwrap();
        let payload = new_dir.join(CONNECTOR_ALIAS);
        std::fs::write(&payload, b"v2").unwrap();
        let retired = home
            .path()
            .join("WindowsApps")
            .join("HumaLab.EntropIALite_1.9.17.0_x64__abc123")
            .join("app")
            .join(CONNECTOR_ALIAS);
        let other = home
            .path()
            .join("WindowsApps")
            .join("HumaLab.EntropIAPro_1.9.17.0_x64__abc123")
            .join("app")
            .join(CONNECTOR_ALIAS);
        let retired_json = serde_json::to_string(retired.to_str().unwrap()).unwrap();
        let other_json = serde_json::to_string(other.to_str().unwrap()).unwrap();
        let targets = ConfigTargets::from_home(home.path());
        std::fs::write(&targets.claude, format!(r#"{{"mcpServers":{{"entropia":{{"command":{retired_json},"args":["--client","{id}"]}}}}}}"#)).unwrap();
        assert_eq!(
            migrate_configs(home.path(), &payload, None, &access, &targets)[0],
            (Assistant::Claude, Outcome::Migrated)
        );
        std::fs::write(&targets.claude, format!(r#"{{"mcpServers":{{"entropia":{{"command":{other_json},"args":["--client","{id}"]}}}}}}"#)).unwrap();
        assert_eq!(
            migrate_configs(home.path(), &payload, None, &access, &targets)[0],
            (Assistant::Claude, Outcome::Unchanged)
        );
    }
}
