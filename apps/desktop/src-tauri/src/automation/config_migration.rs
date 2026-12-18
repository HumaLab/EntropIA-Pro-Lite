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
}

// Unlike serde_json::Value, reject duplicate keys on every object we inspect.
struct Object<'a>(HashMap<String, &'a RawValue>);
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

fn object(input: &str) -> Option<Object<'_>> {
    serde_json::from_str(input).ok()
}
fn field<'a>(object: &Object<'a>, name: &str) -> Option<&'a str> {
    Some(object.0.get(name)?.get())
}
fn string(input: &str) -> Option<String> {
    serde_json::from_str(input).ok()
}
fn json_span(input: &str, raw: &str) -> Range<usize> {
    let start = raw.as_ptr() as usize - input.as_ptr() as usize;
    start..start + raw.len()
}

fn json_entry(input: &str, assistant: Assistant) -> Option<(String, Vec<String>, Range<usize>)> {
    let root = object(input)?;
    let servers = object(field(
        &root,
        match assistant {
            Assistant::Claude => "mcpServers",
            Assistant::OpenCode => "mcp",
            Assistant::Codex => return None,
        },
    )?)?;
    let entry = object(field(&servers, "entropia")?)?;
    if entry.0.contains_key("url") {
        return None;
    }
    let (command, args) = match assistant {
        Assistant::Claude => {
            if let Some(kind) = entry.0.get("type") {
                if string(kind.get())?.as_str() != "stdio" {
                    return None;
                }
            }
            let command = field(&entry, "command")?;
            (
                command,
                serde_json::from_str::<Vec<String>>(field(&entry, "args")?).ok()?,
            )
        }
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
        Assistant::Codex => return None,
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
#[cfg(any(windows, test))]
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The `entropia` command now names the staged connector.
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
}

#[cfg(any(windows, test))]
impl ConfigTargets {
    pub fn from_home(home: &std::path::Path) -> Self {
        Self {
            claude: home.join(".claude.json"),
            opencode: home.join(".config").join("opencode").join("opencode.json"),
            codex: home.join(".codex").join("config.toml"),
        }
    }
}

/// Replace `path`'s bytes with `new` only if they are still exactly `expected`.
///
/// Opens the target with exclusive access on Windows (`share_mode(0)`), verifies
/// its bytes while holding that lock, and rewrites/truncates/syncs in place
/// before releasing the handle so no concurrent writer can land between verify
/// and commit. A file that differs or is held open is never modified.
#[cfg(any(windows, test))]
pub fn commit_if_unchanged(path: &std::path::Path, expected: &[u8], new: &[u8]) -> Outcome {
    use std::io::{Read, Seek, SeekFrom, Write};
    let attempt = || -> Result<Outcome, String> {
        let meta = std::fs::symlink_metadata(path).map_err(|e| format!("inspect: {e}"))?;
        if !meta.file_type().is_file() {
            return Err("not a regular file".into());
        }
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0);
        }
        let mut file = options.open(path).map_err(|e| format!("lock: {e}"))?;
        let mut current = Vec::new();
        file.read_to_end(&mut current)
            .map_err(|e| format!("re-read: {e}"))?;
        if current != expected {
            return Ok(Outcome::Modified);
        }
        file.seek(SeekFrom::Start(0))
            .and_then(|_| file.write_all(new))
            .and_then(|()| file.set_len(new.len() as u64))
            .and_then(|()| file.sync_all())
            .map_err(|e| format!("write: {e}"))?;
        Ok(Outcome::Migrated)
    };
    attempt().unwrap_or_else(Outcome::Failed)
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
    [
        (Assistant::Claude, &targets.claude),
        (Assistant::OpenCode, &targets.opencode),
        (Assistant::Codex, &targets.codex),
    ]
    .into_iter()
    .map(|(assistant, path)| {
        let outcome = (|| -> Result<Outcome, String> {
            let original = match std::fs::read(path) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Outcome::Absent),
                Err(e) => return Err(format!("read: {e}")),
            };
            let text = std::str::from_utf8(&original).map_err(|_| "not UTF-8".to_string())?;
            Ok(
                match stage_and_plan(home, payload, profile, access, assistant, text)? {
                    Some(changed) => commit_if_unchanged(path, &original, changed.as_bytes()),
                    None => Outcome::Unchanged,
                },
            )
        })()
        .unwrap_or_else(Outcome::Failed);
        (assistant, outcome)
    })
    .collect()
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
) -> Result<Vec<(Assistant, Outcome)>, String> {
    if profile.is_some() {
        return Ok(Vec::new());
    }
    super::connector_copy::stage(home, None, payload)?;
    Ok(migrate_configs(
        home,
        payload,
        None,
        access,
        &ConfigTargets::from_home(home),
    ))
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
    let outcomes = match migrate_at_startup(&home, &payload, crate::dev_profile::active(), access) {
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
        ]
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
        let jsonc = format!("// comment\n{opencode}");
        for (path, text) in [
            (&targets.claude, &claude),
            (&targets.opencode, &opencode),
            (&targets.codex, &codex),
        ] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let jsonc_path = targets.opencode.with_file_name("opencode.jsonc");
        std::fs::write(&jsonc_path, &jsonc).unwrap();

        let first = migrate_at_startup(home.path(), &payload, None, &access).unwrap();
        assert!(
            first
                .iter()
                .all(|(_, outcome)| *outcome == Outcome::Migrated),
            "{first:?}"
        );
        let staged = crate::automation::connector_copy::stage(home.path(), None, &payload).unwrap();
        let encoded = serde_json::to_string(staged.to_str().unwrap()).unwrap();
        for (path, text) in [
            (&targets.claude, &claude),
            (&targets.opencode, &opencode),
            (&targets.codex, &codex),
        ] {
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

        let migrated: Vec<Vec<u8>> = [&targets.claude, &targets.opencode, &targets.codex]
            .iter()
            .map(|p| std::fs::read(p).unwrap())
            .collect();
        let second = migrate_at_startup(home.path(), &payload, None, &access).unwrap();
        assert!(
            second
                .iter()
                .all(|(_, outcome)| *outcome == Outcome::Unchanged),
            "{second:?}"
        );
        let after: Vec<Vec<u8>> = [&targets.claude, &targets.opencode, &targets.codex]
            .iter()
            .map(|p| std::fs::read(p).unwrap())
            .collect();
        assert_eq!(migrated, after);

        std::fs::write(&payload, b"v2").unwrap();
        let update = migrate_at_startup(home.path(), &payload, None, &access).unwrap();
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
        let outcomes = migrate_at_startup(home.path(), &payload, Some("lab"), &access).unwrap();
        assert!(outcomes.is_empty());
        assert_eq!(std::fs::read_to_string(&targets.claude).unwrap(), claude);
        assert!(
            !home.path().join(".entropia").exists(),
            "a dev profile stages nothing at startup"
        );
        // An isolated test path may still use a profile directly.
        let direct = migrate_configs(home.path(), &payload, Some("lab"), &access, &targets);
        assert_eq!(direct[0], (Assistant::Claude, Outcome::Migrated));
        assert_eq!(direct[1], (Assistant::OpenCode, Outcome::Absent));
        assert_eq!(direct[2], (Assistant::Codex, Outcome::Absent));
        // A missing payload is reported, not fatal, and nothing is rewritten.
        let shared = format!(
            r#"{{"mcpServers":{{"entropia":{{"command":"{CONNECTOR_ALIAS}","args":["--client","{id}"]}}}}}}"#
        );
        std::fs::write(&targets.claude, &shared).unwrap();
        assert!(
            migrate_at_startup(home.path(), &home.path().join("missing.exe"), None, &access)
                .is_err()
        );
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
        let payload = new_dir.join("entropia-agent-connector.exe");
        std::fs::write(&payload, b"v2").unwrap();
        let retired = home
            .path()
            .join("WindowsApps")
            .join("HumaLab.EntropIALite_1.9.17.0_x64__abc123")
            .join("app")
            .join("entropia-agent-connector.exe");
        let other = home
            .path()
            .join("WindowsApps")
            .join("HumaLab.EntropIAPro_1.9.17.0_x64__abc123")
            .join("app")
            .join("entropia-agent-connector.exe");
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
