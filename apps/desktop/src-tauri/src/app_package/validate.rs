//! Whole-package validation, before anything is written.
//!
//! The order of the checks, the codes and their scopes follow the reference
//! validator (`spec/tools/validate-package.py`) one for one, so each package
//! reports the same primary code. One addition the contract asks of the
//! importer: every JPEG that passes the marker walk is decoded whole
//! (`jpeg_corrupt` when it does not decode).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

use super::adts::AdtsScanner;
use super::central;
use super::jpeg::{self, JpegError, JpegScanner};
use super::schema::{as_int, SchemaChecker};

const BUF_SIZE: usize = 1024 * 1024;
pub const TAG_FILES: [&str; 4] = [
    "bagit.txt",
    "bag-info.txt",
    "manifest-sha256.txt",
    "tagmanifest-sha256.txt",
];
pub const MANIFEST_PATH: &str = "data/entropia-package.json";
const KNOWN_SCHEMA_VERSION: i64 = 1;
const IMAGE_MAX_PIXELS: u64 = 100 * 1000 * 1000;
const DURATION_TOLERANCE_MS: i64 = 22;

/// The contract's limits («Límites»). Tests lower them, as the reference
/// validator's `--max-*` flags do, so tiny examples reach them.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_file_bytes: u64,
    pub max_manifest_bytes: u64,
    pub max_tag_file_bytes: u64,
    pub max_entries: u64,
    pub max_total_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_file_bytes: 1_073_741_824,
            max_manifest_bytes: 10 * 1024 * 1024,
            max_tag_file_bytes: 10 * 1024 * 1024,
            max_entries: 100_000,
            max_total_bytes: 100 * 1024 * 1024 * 1024,
        }
    }
}

/// One broken rule: a stable code of the contract and what was seen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    pub code: &'static str,
    pub detail: String,
}

fn issue(code: &'static str, detail: impl Into<String>) -> Issue {
    Issue {
        code,
        detail: detail.into(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus {
    Ok,
    /// An interview without granted consent: listed, never an error.
    Skipped,
    Rejected,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemReport {
    pub index: usize,
    /// `item.id`, or `#<index>` when the item has none.
    pub id: String,
    pub status: ItemStatus,
    /// `pending` / `denied` for a skipped interview.
    pub consent: Option<String>,
    /// Every broken rule; the first is the item's code.
    pub errors: Vec<Issue>,
}

impl ItemReport {
    pub fn code(&self) -> Option<&'static str> {
        self.errors.first().map(|issue| issue.code)
    }
}

/// What the real bytes of one zip entry were.
#[derive(Debug, Clone)]
pub struct EntryFacts {
    pub size: u64,
    pub sha256: String,
    /// The entry could not be decompressed.
    pub error: Option<String>,
}

#[derive(Debug, Default)]
pub struct Report {
    /// First 8 hex of the sha256 of `manifest-sha256.txt`, when present.
    pub fingerprint: Option<String>,
    pub package_errors: Vec<Issue>,
    pub items: Vec<ItemReport>,
    pub manifest: Option<Value>,
    /// Facts of every file entry by name.
    pub entries: BTreeMap<String, EntryFacts>,
}

impl Report {
    /// Package scope: nothing may be imported.
    pub fn package_rejected(&self) -> bool {
        !self.package_errors.is_empty()
    }
}

fn hex_sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// NFC then a full case fold for the names a person would read as one.
fn fold(name: &str) -> String {
    name.nfc()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'ς' => 'σ',
            other => other,
        })
        .collect::<String>()
        .replace('ß', "ss")
}

fn is_absolute(name: &str) -> bool {
    let bytes = name.as_bytes();
    name.contains('\\')
        || name.starts_with('/')
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}

/// Stream an entry through `sink` in 1 MiB chunks.
fn stream_entry(
    archive: &mut zip::ZipArchive<File>,
    index: usize,
    mut sink: impl FnMut(&[u8]) -> bool,
) -> Result<(), String> {
    let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
    let mut buf = vec![0u8; BUF_SIZE];
    loop {
        let read = entry.read(&mut buf).map_err(|error| error.to_string())?;
        if read == 0 {
            return Ok(());
        }
        if !sink(&buf[..read]) {
            return Ok(());
        }
    }
}

/// One `<sha256>  <name>` line, split the way BagIt tools write it.
fn split_line(line: &str) -> (&str, &str) {
    if let Some((digest, name)) = line.split_once("  ") {
        return (digest, name);
    }
    let parts: Vec<&str> = line.split_whitespace().collect();
    match parts.as_slice() {
        [first, .., last] => (first, last),
        [only] => (only, ""),
        [] => ("", ""),
    }
}

fn is_sha(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Validate the package at `path` without writing anything.
pub fn validate(path: &Path, limits: &Limits) -> Report {
    let mut report = Report::default();
    let reject = |report: &mut Report, code, detail: String| {
        report.package_errors.push(issue(code, detail));
    };

    // -- entry count from the end record, before the index -----------------
    let directory = match central::read(path, limits.max_entries) {
        Ok(directory) => directory,
        Err(error) => {
            reject(
                &mut report,
                "missing_tag_file",
                format!("cannot read package: {error}"),
            );
            return report;
        }
    };
    if directory.declared_count > limits.max_entries
        || directory.entries.len() as u64 > limits.max_entries
    {
        let count = directory.declared_count.max(directory.entries.len() as u64);
        reject(
            &mut report,
            "too_many_entries",
            format!("{count} entries exceed cap {}", limits.max_entries),
        );
        return report;
    }
    let mut archive = match File::open(path)
        .map_err(|error| error.to_string())
        .and_then(|file| zip::ZipArchive::new(file).map_err(|error| error.to_string()))
    {
        Ok(archive) => archive,
        Err(_) => {
            reject(&mut report, "missing_tag_file", "not a zip file".into());
            return report;
        }
    };
    // The crate's index for each raw name (it keeps one entry per name).
    let mut index_of: HashMap<Vec<u8>, usize> = HashMap::new();
    for index in 0..archive.len() {
        if let Ok(entry) = archive.by_index_raw(index) {
            index_of.entry(entry.name_raw().to_vec()).or_insert(index);
        }
    }

    let mut seen_exact = BTreeSet::new();
    let mut seen_folded: HashMap<String, String> = HashMap::new();
    let mut file_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut total: u64 = 0;
    for entry in &directory.entries {
        let name = entry.name.clone();
        if !seen_exact.insert(name.clone()) {
            reject(
                &mut report,
                "duplicate_entry",
                format!("duplicate entry {name:?}"),
            );
            continue;
        }
        let folded = fold(&name);
        match seen_folded.get(&folded) {
            Some(first) if *first != name => reject(
                &mut report,
                "case_collision",
                format!("names collide after NFC+casefold: {first:?} vs {name:?}"),
            ),
            Some(_) => {}
            None => {
                seen_folded.insert(folded, name.clone());
            }
        }
        if is_absolute(&name) {
            reject(
                &mut report,
                "absolute_path",
                format!("absolute or backslash path {name:?}"),
            );
        }
        if name.split('/').any(|segment| segment == "..") {
            reject(
                &mut report,
                "path_traversal",
                format!("dot-dot segment in {name:?}"),
            );
        }
        if entry.is_dir() {
            continue;
        }
        if entry.is_symlink() {
            reject(
                &mut report,
                "symlink_entry",
                format!("symlink entry {name:?}"),
            );
        }
        if entry.is_encrypted() {
            reject(
                &mut report,
                "encrypted_entry",
                format!("encrypted entry {name:?}"),
            );
        }
        let base = name.rsplit('/').next().unwrap_or(&name);
        if base == "fetch.txt" {
            reject(
                &mut report,
                "fetch_txt_present",
                format!("fetch.txt present at {name:?}"),
            );
        } else if !(TAG_FILES.contains(&name.as_str()) || name.starts_with("data/")) {
            reject(
                &mut report,
                "unexpected_entry",
                format!("unexpected entry outside data/: {name:?}"),
            );
        }
        let Some(&index) = index_of.get(&entry.raw_name) else {
            reject(
                &mut report,
                "checksum_mismatch",
                format!("cannot locate {name:?}"),
            );
            continue;
        };
        file_index.insert(name.clone(), index);
        // Stream the real bytes once: hash and size, never zip metadata.
        let mut hasher = Sha256::new();
        let mut size: u64 = 0;
        let over_total = total > limits.max_total_bytes;
        let read = if over_total {
            // Past the package ceiling: already rejected, nothing more is read.
            Err("not read: the package is over its size ceiling".to_string())
        } else {
            stream_entry(&mut archive, index, |chunk| {
                hasher.update(chunk);
                size += chunk.len() as u64;
                // A decompression bomb stops here; the error below says why.
                size <= limits.max_file_bytes
            })
        };
        let error = match read {
            Ok(()) => None,
            Err(error) => {
                if !over_total {
                    reject(
                        &mut report,
                        "checksum_mismatch",
                        format!("cannot decompress {name:?}: {error}"),
                    );
                }
                Some(error)
            }
        };
        if size > limits.max_file_bytes {
            reject(
                &mut report,
                "file_too_large",
                format!(
                    "{name:?} exceeds {} bytes decompressed",
                    limits.max_file_bytes
                ),
            );
        }
        total += size;
        report.entries.insert(
            name,
            EntryFacts {
                size,
                sha256: hex::encode(hasher.finalize()),
                error,
            },
        );
    }
    if total > limits.max_total_bytes {
        reject(
            &mut report,
            "package_too_large",
            format!(
                "total decompressed {total} bytes exceed {}",
                limits.max_total_bytes
            ),
        );
    }

    // -- tag files -----------------------------------------------------------
    for tag in TAG_FILES {
        if !file_index.contains_key(tag) {
            reject(&mut report, "missing_tag_file", format!("missing {tag}"));
        }
    }
    let read_capped = |archive: &mut zip::ZipArchive<File>, index: usize, cap: u64| {
        let mut data = Vec::new();
        let mut over = false;
        let result = stream_entry(archive, index, |chunk| {
            data.extend_from_slice(chunk);
            over = data.len() as u64 > cap;
            !over
        });
        (result.ok().map(|()| data), over)
    };
    let mut tag_data: BTreeMap<&str, Vec<u8>> = BTreeMap::new();
    for tag in TAG_FILES {
        let Some(&index) = file_index.get(tag) else {
            continue;
        };
        let (data, over) = read_capped(&mut archive, index, limits.max_tag_file_bytes);
        if over {
            reject(
                &mut report,
                "tag_file_too_large",
                format!("{tag} exceeds {} bytes", limits.max_tag_file_bytes),
            );
            continue;
        }
        if let Some(data) = data {
            tag_data.insert(tag, data);
        }
    }
    if let Some(bagit) = tag_data.get("bagit.txt") {
        let text = String::from_utf8_lossy(bagit);
        if !text.contains("BagIt-Version: 1.0")
            || !text.contains("Tag-File-Character-Encoding: UTF-8")
        {
            reject(
                &mut report,
                "invalid_bagit_declaration",
                "bagit.txt lacks required declaration lines".into(),
            );
        }
    }

    // -- manifest-sha256.txt ------------------------------------------------
    let mut manifest_map: BTreeMap<String, String> = BTreeMap::new();
    if let Some(bytes) = tag_data.get("manifest-sha256.txt") {
        report.fingerprint = Some(hex_sha(bytes)[..8].to_string());
        match std::str::from_utf8(bytes) {
            Err(_) => reject(
                &mut report,
                "checksum_mismatch",
                "manifest-sha256.txt is not UTF-8".into(),
            ),
            Ok(text) => {
                for (lineno, line) in text.lines().enumerate() {
                    if line.trim().is_empty() {
                        continue;
                    }
                    let (digest, name) = split_line(line);
                    if !is_sha(digest) || !name.starts_with("data/") {
                        reject(
                            &mut report,
                            "checksum_mismatch",
                            format!("manifest-sha256.txt line {} malformed", lineno + 1),
                        );
                        continue;
                    }
                    manifest_map.insert(name.to_string(), digest.to_string());
                }
                for name in file_index.keys() {
                    if name.starts_with("data/") && !manifest_map.contains_key(name) {
                        reject(
                            &mut report,
                            "checksum_mismatch",
                            format!("manifest-sha256.txt entry missing for {name:?}"),
                        );
                    }
                }
                for name in manifest_map.keys() {
                    if !file_index.contains_key(name) {
                        reject(
                            &mut report,
                            "checksum_mismatch",
                            format!("manifest-sha256.txt lists absent {name:?}"),
                        );
                    }
                }
                let differing: Vec<String> = manifest_map
                    .iter()
                    .filter(|(name, digest)| {
                        report
                            .entries
                            .get(*name)
                            .is_some_and(|facts| facts.error.is_none() && facts.sha256 != **digest)
                    })
                    .map(|(name, _)| name.clone())
                    .collect();
                for name in differing {
                    let detail = format!("{name:?} bytes differ from manifest-sha256.txt");
                    reject(&mut report, "checksum_mismatch", detail);
                }
            }
        }
    }

    // -- tagmanifest-sha256.txt ---------------------------------------------
    if let Some(bytes) = tag_data.get("tagmanifest-sha256.txt") {
        match std::str::from_utf8(bytes) {
            Err(_) => reject(
                &mut report,
                "tagmanifest_mismatch",
                "tagmanifest-sha256.txt is not UTF-8".into(),
            ),
            Ok(text) => {
                let mut seen: HashMap<&str, &str> = HashMap::new();
                let mut malformed = false;
                for line in text.lines() {
                    if line.trim().is_empty() {
                        continue;
                    }
                    let (digest, name) = split_line(line);
                    if name.is_empty() {
                        malformed = true;
                        continue;
                    }
                    seen.insert(name, digest);
                }
                if malformed {
                    reject(
                        &mut report,
                        "tagmanifest_mismatch",
                        "tagmanifest-sha256.txt malformed line".into(),
                    );
                }
                for tag in ["bagit.txt", "bag-info.txt", "manifest-sha256.txt"] {
                    if let Some(data) = tag_data.get(tag) {
                        if seen.get(tag).copied() != Some(hex_sha(data).as_str()) {
                            reject(
                                &mut report,
                                "tagmanifest_mismatch",
                                format!("tagmanifest entry wrong for {tag}"),
                            );
                        }
                    }
                }
            }
        }
    }

    // -- Payload-Oxum ---------------------------------------------------------
    if let Some(bytes) = tag_data.get("bag-info.txt") {
        let oxum = std::str::from_utf8(bytes).ok().and_then(|text| {
            text.lines()
                .filter_map(|line| line.strip_prefix("Payload-Oxum:"))
                .next_back()
                .map(|value| value.trim().to_string())
        });
        let payload: Vec<&String> = file_index
            .keys()
            .filter(|n| n.starts_with("data/"))
            .collect();
        let bytes: u64 = payload
            .iter()
            .filter_map(|name| report.entries.get(*name))
            .map(|facts| facts.size)
            .sum();
        let actual = format!("{bytes}.{}", payload.len());
        if oxum.as_deref() != Some(actual.as_str()) {
            reject(
                &mut report,
                "payload_oxum_mismatch",
                format!("Payload-Oxum {oxum:?}, actual {actual}"),
            );
        }
    }

    // -- entropia-package.json ------------------------------------------------
    let mut manifest: Option<Value> = None;
    match file_index.get(MANIFEST_PATH) {
        Some(&index) => {
            let (data, over) = read_capped(&mut archive, index, limits.max_manifest_bytes);
            if over {
                reject(
                    &mut report,
                    "manifest_too_large",
                    format!(
                        "entropia-package.json exceeds {} bytes",
                        limits.max_manifest_bytes
                    ),
                );
            } else if let Some(data) = data {
                match std::str::from_utf8(&data)
                    .ok()
                    .and_then(|text| serde_json::from_str::<Value>(text).ok())
                {
                    Some(value) => manifest = Some(value),
                    None => reject(
                        &mut report,
                        "invalid_manifest",
                        "entropia-package.json is not valid JSON".into(),
                    ),
                }
            }
        }
        None => reject(
            &mut report,
            "missing_file",
            format!("missing {MANIFEST_PATH}"),
        ),
    }
    if manifest.as_ref().is_some_and(|value| !value.is_object()) {
        reject(
            &mut report,
            "invalid_manifest",
            "manifest root must be an object".into(),
        );
        manifest = None;
    }
    let mut future = false;
    if let Some(version) = manifest
        .as_ref()
        .and_then(|m| m.get("schema_version"))
        .and_then(as_int)
    {
        if version > KNOWN_SCHEMA_VERSION {
            reject(
                &mut report,
                "future_schema_version",
                format!("schema_version {version} newer than {KNOWN_SCHEMA_VERSION}"),
            );
            future = true;
        }
    }
    let mut checker = SchemaChecker::default();
    if let (Some(value), false) = (&manifest, future) {
        checker.check(value);
        for (pointer, message) in checker.package_errors.clone() {
            let pointer = if pointer.is_empty() {
                "/".to_string()
            } else {
                pointer
            };
            reject(
                &mut report,
                "schema_violation",
                format!("{pointer}: {message}"),
            );
        }
    }

    // -- per-item checks ----------------------------------------------------
    if let Some(items) = manifest
        .as_ref()
        .and_then(|m| m.get("items"))
        .and_then(Value::as_array)
    {
        let ctx = ItemContext {
            report_entries: &report.entries,
            file_index: &file_index,
            manifest_map: &manifest_map,
        };
        let (items_out, package_issues) = check_items(items, &checker, &ctx, &mut archive);
        report.items = items_out;
        report.package_errors.extend(package_issues);
    }
    report.manifest = manifest;
    report
}

struct ItemContext<'a> {
    report_entries: &'a BTreeMap<String, EntryFacts>,
    file_index: &'a BTreeMap<String, usize>,
    manifest_map: &'a BTreeMap<String, String>,
}

/// Every file an item declares, however invalid the item is.
fn declared_files(item: &Value) -> Vec<&Value> {
    let mut out = Vec::new();
    if let Some(pages) = item.get("pages").and_then(Value::as_array) {
        for page in pages {
            if let Some(files) = page.get("files").and_then(Value::as_array) {
                out.extend(files.iter().filter(|f| f.is_object()));
            }
        }
    }
    if let Some(files) = item.get("files").and_then(Value::as_array) {
        out.extend(files.iter().filter(|f| f.is_object()));
    }
    out
}

fn role_of(entry: &Value) -> Option<&str> {
    entry.get("role").and_then(Value::as_str)
}

fn check_items(
    items: &[Value],
    checker: &SchemaChecker,
    ctx: &ItemContext<'_>,
    archive: &mut zip::ZipArchive<File>,
) -> (Vec<ItemReport>, Vec<Issue>) {
    let mut package_issues = Vec::new();
    let mut out = Vec::new();

    let mut id_positions: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    let mut page_positions: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (index, item) in items.iter().enumerate() {
        if let Some(id) = item.get("id").and_then(Value::as_str) {
            id_positions.entry(id).or_default().push(index);
        }
        for page in item
            .get("pages")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(page_id) = page.get("page_id").and_then(Value::as_str) {
                page_positions.entry(page_id).or_default().push(index);
            }
        }
    }
    let dup_items: BTreeSet<usize> = id_positions
        .values()
        .filter(|positions| positions.len() > 1)
        .flatten()
        .copied()
        .collect();
    let dup_pages: BTreeSet<usize> = page_positions
        .values()
        .filter(|positions| positions.len() > 1)
        .flatten()
        .copied()
        .collect();

    let mut path_owner: HashMap<String, usize> = HashMap::new();
    for (index, item) in items.iter().enumerate() {
        let item_id = item.get("id").and_then(Value::as_str);
        let label = item_id.map_or_else(|| format!("#{index}"), str::to_string);
        let mut errors: Vec<Issue> = Vec::new();
        let schema_errors = checker.item_errors.get(&index);
        if let Some(violations) = schema_errors {
            for entry in declared_files(item) {
                if let Some(rel) = entry.get("path").and_then(Value::as_str) {
                    path_owner.entry(format!("data/{rel}")).or_insert(index);
                }
            }
            for (pointer, message) in violations {
                let code = if pointer.ends_with("/path") && item.is_object() {
                    "extension_role_mismatch"
                } else {
                    "schema_violation"
                };
                errors.push(issue(code, format!("{pointer}: {message}")));
            }
        }
        let consent_status = item
            .get("consent")
            .filter(|c| c.is_object())
            .and_then(|c| c.get("status"))
            .and_then(Value::as_str);
        if let Some(status @ ("pending" | "denied")) = consent_status {
            if dup_items.contains(&index) {
                errors.push(issue(
                    "duplicate_item_id",
                    format!("duplicate item id {label:?}"),
                ));
            }
            if dup_pages.contains(&index) {
                errors.push(issue(
                    "duplicate_page_id",
                    format!("duplicate page_id in item {label:?}"),
                ));
            }
            // A skipped interview still owns its files; nothing else is checked.
            for entry in declared_files(item) {
                if let Some(rel) = entry.get("path").and_then(Value::as_str) {
                    path_owner.entry(format!("data/{rel}")).or_insert(index);
                }
            }
            out.push(ItemReport {
                index,
                id: label,
                status: if errors.is_empty() {
                    ItemStatus::Skipped
                } else {
                    ItemStatus::Rejected
                },
                consent: Some(status.to_string()),
                errors,
            });
            continue;
        }

        let kind = item.get("type").and_then(Value::as_str);
        let mut file_entries: Vec<&Value> = Vec::new();
        if item.is_object() && schema_errors.is_none() {
            if dup_items.contains(&index) {
                errors.push(issue(
                    "duplicate_item_id",
                    format!("duplicate item id {label:?}"),
                ));
            }
            if dup_pages.contains(&index) {
                errors.push(issue(
                    "duplicate_page_id",
                    format!("duplicate page_id in item {label:?}"),
                ));
            }
            match kind {
                Some("document") => {
                    for page in item
                        .get("pages")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        if !page.is_object() {
                            continue;
                        }
                        let page_id = page.get("page_id").cloned().unwrap_or(Value::Null);
                        let files: Vec<&Value> = page
                            .get("files")
                            .and_then(Value::as_array)
                            .map(|list| list.iter().filter(|f| f.is_object()).collect())
                            .unwrap_or_default();
                        let roles: Vec<Option<&str>> = files.iter().map(|f| role_of(f)).collect();
                        let originals = roles.iter().filter(|r| **r == Some("original")).count();
                        if originals > 1 {
                            errors.push(issue(
                                "page_two_originals",
                                format!("page {page_id} has two originals"),
                            ));
                        }
                        if roles.contains(&Some("edited")) && originals == 0 {
                            errors.push(issue(
                                "edited_without_original",
                                format!("page {page_id} edited without original"),
                            ));
                        }
                        file_entries.extend(files);
                    }
                }
                Some("photo" | "interview") => {
                    if let Some(files) = item.get("files").and_then(Value::as_array) {
                        file_entries.extend(files.iter().filter(|f| f.is_object()));
                    }
                }
                _ => {}
            }
            if kind == Some("interview") {
                if let Some(files) = item.get("files").and_then(Value::as_array) {
                    let audios = files.iter().filter(|f| role_of(f) == Some("audio")).count();
                    if audios != 1 || files.len() != 1 {
                        errors.push(issue(
                            "extension_role_mismatch",
                            "interview must carry exactly one audio file",
                        ));
                    }
                }
            }
            if matches!(kind, Some("document" | "photo")) {
                for entry in &file_entries {
                    if !matches!(role_of(entry), Some("original" | "edited")) {
                        errors.push(issue(
                            "extension_role_mismatch",
                            format!(
                                "{} role not original/edited",
                                entry.get("path").unwrap_or(&Value::Null)
                            ),
                        ));
                    }
                }
            }
            for entry in &file_entries {
                let (Some(rel), role) = (entry.get("path").and_then(Value::as_str), role_of(entry))
                else {
                    continue;
                };
                let lower = rel.to_lowercase();
                let wrong = match role {
                    Some("original" | "edited") => !lower.ends_with(".jpg"),
                    Some("audio") => !lower.ends_with(".aac"),
                    _ => false,
                };
                if wrong {
                    errors.push(issue(
                        "extension_role_mismatch",
                        format!("{rel:?} extension does not match role {role:?}"),
                    ));
                }
            }
        }

        // Cross-checks files[] ↔ zip ↔ manifest, then the formats.
        let mut counted_duration: Option<i64> = None;
        let mut audio_ok = true;
        for entry in &file_entries {
            let Some(rel) = entry.get("path").and_then(Value::as_str) else {
                continue;
            };
            let zip_path = format!("data/{rel}");
            if path_owner.contains_key(&zip_path) {
                package_issues.push(issue(
                    "duplicate_file_reference",
                    format!("{zip_path:?} referenced twice"),
                ));
            } else {
                path_owner.insert(zip_path.clone(), index);
            }
            let Some(facts) = ctx.report_entries.get(&zip_path) else {
                package_issues.push(issue(
                    "missing_file",
                    format!("{zip_path:?} referenced but absent"),
                ));
                continue;
            };
            let unreadable = facts.error.is_some();
            if !unreadable {
                if let Some(listed) = ctx.manifest_map.get(&zip_path) {
                    if entry.get("sha256").and_then(Value::as_str) != Some(listed.as_str()) {
                        errors.push(issue(
                            "manifest_sha_mismatch",
                            format!("{rel:?} files[].sha256 differs from manifest-sha256.txt"),
                        ));
                    }
                }
                if let Some(declared) = entry.get("bytes").and_then(as_int) {
                    if declared < 0 || declared as u64 != facts.size {
                        errors.push(issue(
                            "byte_count_mismatch",
                            format!("{rel:?} files[].bytes {declared}, real {}", facts.size),
                        ));
                    }
                }
            }
            let Some(&zip_index) = ctx.file_index.get(&zip_path) else {
                continue;
            };
            let role = role_of(entry);
            if !unreadable && matches!(role, Some("original" | "edited")) {
                if let Some(error) = check_jpeg(archive, zip_index, rel) {
                    errors.push(error);
                }
            }
            if !unreadable && role == Some("audio") {
                match scan_audio(archive, zip_index) {
                    Ok(Ok(info)) => {
                        if info.trailing_bytes > 0 {
                            errors.push(issue(
                                "not_aac_lc",
                                format!(
                                    "{rel:?}: {} trailing bytes after frames",
                                    info.trailing_bytes
                                ),
                            ));
                            audio_ok = false;
                            continue;
                        }
                        if info.sample_rate != 48_000 || info.channels != 1 {
                            errors.push(issue(
                                "not_aac_lc",
                                format!(
                                    "{rel:?}: {} Hz {}ch, want 48000 Hz mono",
                                    info.sample_rate, info.channels
                                ),
                            ));
                            audio_ok = false;
                            continue;
                        }
                        let counted = info.duration_ms as i64;
                        counted_duration = Some(counted);
                        if let Some(declared) = entry.get("duration_ms").and_then(as_int) {
                            if (declared - counted).abs() > DURATION_TOLERANCE_MS {
                                errors.push(issue(
                                    "duration_mismatch",
                                    format!("{rel:?} declared {declared} ms, counted {counted} ms"),
                                ));
                            }
                        }
                    }
                    Ok(Err(error)) => {
                        errors.push(issue("not_aac_lc", format!("{rel:?}: {error}")));
                        audio_ok = false;
                    }
                    Err(_) => audio_ok = false,
                }
            }
        }
        if kind == Some("interview") && item.is_object() && schema_errors.is_none() {
            if let (Some(consent), Some(counted), true) =
                (item.get("consent"), counted_duration, audio_ok)
            {
                if consent.get("status").and_then(Value::as_str) == Some("granted") {
                    let start = consent.get("start_ms").and_then(as_int);
                    let end = consent.get("end_ms").and_then(as_int);
                    let inside = matches!((start, end), (Some(s), Some(e)) if 0 <= s && s < e && e <= counted);
                    if !inside {
                        errors.push(issue(
                            "consent_out_of_bounds",
                            format!("consent window [{start:?}, {end:?}] outside 0..{counted}"),
                        ));
                    }
                    for marker in item
                        .get("markers")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        if let Some(ms) = marker.get("ms").and_then(as_int) {
                            if !(0..=counted).contains(&ms) {
                                errors.push(issue(
                                    "marker_out_of_bounds",
                                    format!("marker ms {ms} outside 0..{counted}"),
                                ));
                            }
                        }
                    }
                }
            }
        }
        out.push(ItemReport {
            index,
            id: label,
            status: if errors.is_empty() {
                ItemStatus::Ok
            } else {
                ItemStatus::Rejected
            },
            consent: None,
            errors,
        });
    }

    // data/ content no files[] references.
    for name in ctx.file_index.keys() {
        if name.starts_with("data/") && name != MANIFEST_PATH && !path_owner.contains_key(name) {
            package_issues.push(issue(
                "unreferenced_file",
                format!("{name:?} referenced by no files[]"),
            ));
        }
    }
    (out, package_issues)
}

/// The marker walk, the 100 MP cap, then a whole decode.
fn check_jpeg(archive: &mut zip::ZipArchive<File>, index: usize, rel: &str) -> Option<Issue> {
    let mut scanner = JpegScanner::default();
    let mut bytes = Vec::new();
    let mut failure: Option<JpegError> = None;
    let read = stream_entry(archive, index, |chunk| {
        bytes.extend_from_slice(chunk);
        match scanner.feed(chunk, false) {
            Ok(()) => true,
            Err(error) => {
                failure = Some(error);
                false
            }
        }
    });
    if read.is_err() {
        // Unreadable here too: the package error already covers it.
        return None;
    }
    if failure.is_none() {
        failure = scanner.feed(&[], true).err();
    }
    match failure {
        Some(JpegError::NoSignature(detail)) => {
            return Some(issue(
                "content_extension_mismatch",
                format!("{rel:?}: {detail}"),
            ))
        }
        Some(JpegError::Truncated(detail)) => {
            return Some(issue("jpeg_truncated", format!("{rel:?}: {detail}")))
        }
        Some(JpegError::Corrupt(detail)) => {
            return Some(issue("jpeg_corrupt", format!("{rel:?}: {detail}")))
        }
        None => {}
    }
    if let Some(pixels) = scanner.pixels() {
        if pixels > IMAGE_MAX_PIXELS {
            return Some(issue(
                "image_too_large",
                format!(
                    "{rel:?} is {}x{} (> 100 MP)",
                    scanner.width.unwrap_or(0),
                    scanner.height.unwrap_or(0)
                ),
            ));
        }
    }
    jpeg::decodes(&bytes)
        .err()
        .map(|error| issue("jpeg_corrupt", format!("{rel:?}: does not decode: {error}")))
}

fn scan_audio(
    archive: &mut zip::ZipArchive<File>,
    index: usize,
) -> Result<Result<super::adts::AdtsInfo, String>, String> {
    let mut scanner = AdtsScanner::default();
    let mut failure = None;
    stream_entry(archive, index, |chunk| match scanner.feed(chunk) {
        Ok(()) => true,
        Err(error) => {
            failure = Some(error);
            false
        }
    })?;
    if let Some(error) = failure {
        return Ok(Err(error));
    }
    Ok(scanner.finish())
}
