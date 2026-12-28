//! Import of a validated package into the archive.
//!
//! Mapping (`odd/tasks/app-package-import.md` S4): the batch becomes one
//! collection, reused on reimport; each item one `items` row; each page or
//! photo one image asset in list order, its original copied byte for byte and
//! its edited version stored beside it as `<stem>_vN` (the image-version
//! family the editor uses), the interview audio one `audio` asset. What the
//! archive has no column for lives under the reserved metadata key
//! [`PACKAGE_KEY`]. No migration.
//!
//! Nothing is written for a package-scope error. Each item is written on its
//! own: its files are copied first, then its rows commit in one transaction,
//! and a failure removes what that item created.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use super::digest::{ack, item_digest};
use super::validate::{validate, Issue, ItemStatus, Limits, Report};

/// Identity, revision and everything the archive has no column for.
pub const PACKAGE_KEY: &str = "__entropia_app_package";
/// Marks the item that keeps the pages a later revision removed.
pub const REMOVED_KEY: &str = "__entropia_app_package_removed";

const TOOL: &str = "EntropIA (paquete de EntropIA App)";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Not in the archive yet: created.
    New,
    /// A newer revision of an item already imported: updated.
    Update,
    /// Already in the archive at this revision with this content.
    Unchanged,
    /// No granted consent, or older than the imported revision.
    Skipped,
    Rejected,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemLine {
    pub id: String,
    pub title: Option<String>,
    pub kind: Option<String>,
    pub revision: Option<i64>,
    pub outcome: Outcome,
    /// The contract's error code, or `no_consent` / `older_revision`.
    pub code: Option<String>,
    pub detail: Option<String>,
    /// `pending` / `denied` for an interview without granted consent.
    pub consent: Option<String>,
    /// An interview's permissions: `false` keeps the audio off sync, or
    /// away from transcription services.
    pub allow_cloud_storage: Option<bool>,
    pub allow_transcription_service: Option<bool>,
    /// Pages a new revision dropped, kept apart.
    pub removed_pages: usize,
    /// The archive item, once there is one.
    pub item_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingLine {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub fingerprint: Option<String>,
    pub batch_id: Option<String>,
    pub batch_name: Option<String>,
    /// The collection the batch goes to (existing), or `None` before a first
    /// import creates it.
    pub collection_id: Option<String>,
    pub package_errors: Vec<Issue>,
    pub items: Vec<ItemLine>,
    /// Items imported before that this package no longer carries: kept.
    pub missing: Vec<MissingLine>,
    /// The acknowledgement code, when the package is not rejected.
    pub ack: Option<String>,
}

/// One page (or the photo) as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StoredPage {
    page_id: Option<String>,
    asset_id: String,
    original_path: String,
    original_sha256: String,
    edited_sha256: Option<String>,
}

#[derive(Debug, Clone)]
struct Stored {
    /// `item.id` in the package.
    key: String,
    item_id: String,
    collection_id: String,
    title: String,
    revision: i64,
    digest: String,
    pages: Vec<StoredPage>,
    audio_sha256: Option<String>,
}

enum Work {
    New,
    Update(Stored),
}

struct Plan {
    summary: Summary,
    /// `(index in the manifest, work)` for the items to write.
    work: Vec<(usize, usize, Work)>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

fn str_at<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn files_of(value: &Value) -> Vec<&Value> {
    value
        .get("files")
        .and_then(Value::as_array)
        .map(|list| list.iter().collect())
        .unwrap_or_default()
}

fn file_with_role<'a>(files: &[&'a Value], role: &str) -> Option<&'a Value> {
    files
        .iter()
        .copied()
        .find(|f| str_at(f, "role") == Some(role))
}

/// `(page_id, files)` of every page: a photo is one page without an id.
fn pages_of(item: &Value) -> Vec<(Option<String>, Vec<&Value>)> {
    match str_at(item, "type") {
        Some("document") => item
            .get("pages")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|page| (str_at(page, "page_id").map(str::to_string), files_of(page)))
            .collect(),
        Some("photo") => vec![(None, files_of(item))],
        _ => Vec::new(),
    }
}

fn read_stored(
    row_item_id: String,
    collection_id: String,
    title: String,
    metadata: &str,
) -> Option<Stored> {
    let value: Value = serde_json::from_str(metadata).ok()?;
    let package = value.get(PACKAGE_KEY)?;
    let key = str_at(package, "itemId")?.to_string();
    let pages = package
        .get("pages")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|page| {
                    Some(StoredPage {
                        page_id: str_at(page, "pageId").map(str::to_string),
                        asset_id: str_at(page, "assetId")?.to_string(),
                        original_path: str_at(page, "originalPath")?.to_string(),
                        original_sha256: str_at(page, "originalSha256")?.to_string(),
                        edited_sha256: str_at(page, "editedSha256").map(str::to_string),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Stored {
        key,
        item_id: row_item_id,
        collection_id,
        title,
        revision: package.get("revision").and_then(Value::as_i64)?,
        digest: str_at(package, "digest")?.to_string(),
        pages,
        audio_sha256: package
            .get("audio")
            .and_then(|audio| str_at(audio, "sha256"))
            .map(str::to_string),
    })
}

/// Every item of the batch already in the archive, by `item.id`.
fn stored_items(conn: &Connection, batch_id: &str) -> Result<BTreeMap<String, Stored>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, collection_id, title, metadata FROM items
             WHERE CASE WHEN json_valid(metadata)
                   THEN json_extract(metadata, '$.__entropia_app_package.batchId') END = ?1",
        )
        .map_err(|error| format!("unavailable: could not read the archive: {error}"))?;
    let rows = statement
        .query_map([batch_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                row.get::<_, Option<String>>(3)?.unwrap_or_default(),
            ))
        })
        .map_err(|error| format!("unavailable: could not read the archive: {error}"))?;
    let mut out = BTreeMap::new();
    for row in rows {
        let (id, collection, title, metadata) =
            row.map_err(|error| format!("unavailable: could not read the archive: {error}"))?;
        if let Some(stored) = read_stored(id, collection, title, &metadata) {
            out.insert(stored.key.clone(), stored);
        }
    }
    Ok(out)
}

/// Why a newer revision cannot replace the stored one, if it cannot.
fn revision_conflict(stored: &Stored, item: &Value) -> Option<(&'static str, String)> {
    for (page_id, files) in pages_of(item) {
        let Some(original) = file_with_role(&files, "original") else {
            continue;
        };
        let sha = str_at(original, "sha256").unwrap_or("");
        if let Some(page) = stored.pages.iter().find(|page| page.page_id == page_id) {
            if page.original_sha256 != sha {
                let which = page_id.as_deref().unwrap_or("photo");
                return Some((
                    "original_changed",
                    format!("the original of {which} changed between revisions"),
                ));
            }
        }
    }
    if str_at(item, "type") == Some("interview") {
        let files = files_of(item);
        let sha = file_with_role(&files, "audio").and_then(|f| str_at(f, "sha256"));
        if stored.audio_sha256.is_some() && stored.audio_sha256.as_deref() != sha {
            return Some((
                "audio_changed",
                "the audio changed between revisions".into(),
            ));
        }
    }
    None
}

fn plan(conn: &Connection, report: &Report) -> Result<Plan, String> {
    let manifest = report.manifest.as_ref();
    let batch_id = manifest
        .and_then(|m| m["batch"]["id"].as_str())
        .map(str::to_string);
    let batch_name = manifest
        .and_then(|m| m["batch"]["name"].as_str())
        .map(str::to_string);
    let mut summary = Summary {
        fingerprint: report.fingerprint.clone(),
        batch_id: batch_id.clone(),
        batch_name,
        collection_id: None,
        package_errors: report.package_errors.clone(),
        items: Vec::new(),
        missing: Vec::new(),
        ack: None,
    };
    let mut work = Vec::new();
    if report.package_rejected() {
        return Ok(Plan { summary, work });
    }
    let (Some(manifest), Some(batch_id)) = (manifest, batch_id) else {
        return Ok(Plan { summary, work });
    };
    let items = manifest["items"].as_array().cloned().unwrap_or_default();
    let stored = stored_items(conn, &batch_id)?;
    summary.collection_id = stored.values().next().map(|s| s.collection_id.clone());

    for (line_index, entry) in report.items.iter().enumerate() {
        let item = &items[entry.index];
        let mut line = ItemLine {
            id: entry.id.clone(),
            title: item["metadata"]["title"].as_str().map(str::to_string),
            kind: str_at(item, "type").map(str::to_string),
            revision: item["revision"].as_i64(),
            outcome: Outcome::Rejected,
            code: None,
            detail: None,
            consent: entry.consent.clone(),
            allow_cloud_storage: item["consent"]["allow_cloud_storage"].as_bool(),
            allow_transcription_service: item["consent"]["allow_transcription_service"].as_bool(),
            removed_pages: 0,
            item_id: None,
        };
        match entry.status {
            ItemStatus::Rejected => {
                line.code = entry.code().map(str::to_string);
                line.detail = entry.errors.first().map(|issue| issue.detail.clone());
            }
            ItemStatus::Skipped => {
                line.outcome = Outcome::Skipped;
                line.code = Some("no_consent".into());
            }
            ItemStatus::Ok => {
                let revision = line.revision.unwrap_or(0);
                match stored.get(&entry.id) {
                    None => {
                        line.outcome = Outcome::New;
                        work.push((line_index, entry.index, Work::New));
                    }
                    Some(existing) => {
                        line.item_id = Some(existing.item_id.clone());
                        if existing.revision == revision {
                            if existing.digest == item_digest(item) {
                                line.outcome = Outcome::Unchanged;
                            } else {
                                line.code = Some("revision_content_conflict".into());
                                line.detail = Some(format!(
                                    "revision {revision} is already imported with other content"
                                ));
                            }
                        } else if existing.revision > revision {
                            line.outcome = Outcome::Skipped;
                            line.code = Some("older_revision".into());
                            line.detail = Some(format!(
                                "revision {revision} is older than the imported {}",
                                existing.revision
                            ));
                        } else if let Some((code, detail)) = revision_conflict(existing, item) {
                            line.code = Some(code.into());
                            line.detail = Some(detail);
                        } else {
                            line.outcome = Outcome::Update;
                            let removed = existing
                                .pages
                                .iter()
                                .filter(|page| {
                                    !pages_of(item).iter().any(|(id, _)| *id == page.page_id)
                                })
                                .count();
                            line.removed_pages = removed;
                            work.push((line_index, entry.index, Work::Update(existing.clone())));
                        }
                    }
                }
            }
        }
        summary.items.push(line);
    }
    let present: BTreeSet<&str> = summary.items.iter().map(|line| line.id.as_str()).collect();
    summary.missing = stored
        .iter()
        .filter(|(id, _)| !present.contains(id.as_str()))
        .map(|(id, s)| MissingLine {
            id: id.clone(),
            title: s.title.clone(),
        })
        .collect();
    summary.ack = Some(ack_of(&summary));
    Ok(Plan { summary, work })
}

/// The acknowledgement over the items present at their revision.
fn ack_of(summary: &Summary) -> String {
    ack(summary
        .items
        .iter()
        .filter(|line| {
            matches!(
                line.outcome,
                Outcome::New | Outcome::Update | Outcome::Unchanged
            )
        })
        .map(|line| (line.id.as_str(), line.revision.unwrap_or(0))))
}

/// What importing would do, without writing anything.
pub fn inspect(conn: &Connection, path: &Path, limits: &Limits) -> Result<Summary, String> {
    let report = validate(path, limits);
    Ok(plan(conn, &report)?.summary)
}

/// Validate again, then write. `expected_fingerprint` is the one the person
/// compared with the phone: a package that changed since is refused.
pub fn import(
    conn: &Connection,
    data_dir: &Path,
    path: &Path,
    limits: &Limits,
    expected_fingerprint: Option<&str>,
) -> Result<Summary, String> {
    let report = validate(path, limits);
    if let Some(expected) = expected_fingerprint {
        if report.fingerprint.as_deref() != Some(expected) {
            return Err("package_changed: the package is not the one that was inspected".into());
        }
    }
    let Plan { mut summary, work } = plan(conn, &report)?;
    if report.package_rejected() || work.is_empty() {
        return Ok(summary);
    }
    let manifest = report
        .manifest
        .as_ref()
        .expect("a planned package has a manifest");
    let context = Context {
        batch_id: summary.batch_id.clone().unwrap_or_default(),
        batch_name: summary.batch_name.clone().unwrap_or_default(),
        fingerprint: summary.fingerprint.clone().unwrap_or_default(),
        app_version: manifest["app"]["version"]
            .as_str()
            .unwrap_or("")
            .to_string(),
    };
    let collection_id = match summary.collection_id.clone() {
        Some(id) => id,
        None => {
            crate::corpus::create_collection(conn, &context.batch_name, None, None)
                .map_err(|error| error.to_string())?
                .id
        }
    };
    summary.collection_id = Some(collection_id.clone());
    let mut archive = zip::ZipArchive::new(File::open(path).map_err(|e| e.to_string())?)
        .map_err(|error| format!("unavailable: could not reopen the package: {error}"))?;
    let items = manifest["items"].as_array().cloned().unwrap_or_default();
    for (line_index, index, job) in work {
        let item = &items[index];
        let result = match job {
            Work::New => write_new(conn, data_dir, &mut archive, &context, &collection_id, item),
            Work::Update(stored) => {
                write_update(conn, data_dir, &mut archive, &context, &stored, item)
            }
        };
        let line = &mut summary.items[line_index];
        match result {
            Ok(item_id) => line.item_id = Some(item_id),
            Err(error) => {
                line.outcome = Outcome::Rejected;
                line.code = Some("write_failed".into());
                line.detail = Some(error);
            }
        }
    }
    summary.ack = Some(ack_of(&summary));
    Ok(summary)
}

struct Context {
    batch_id: String,
    batch_name: String,
    fingerprint: String,
    app_version: String,
}

/// Copy one zip entry to `destination`, checking its sha256 as it streams.
fn copy_entry(
    archive: &mut zip::ZipArchive<File>,
    rel: &str,
    destination: &Path,
    sha256: &str,
) -> Result<u64, String> {
    let mut entry = archive
        .by_name(&format!("data/{rel}"))
        .map_err(|error| format!("could not read {rel}: {error}"))?;
    let mut out = File::create(destination)
        .map_err(|error| format!("could not create {}: {error}", destination.display()))?;
    let mut hasher = Sha256::new();
    let mut size = 0u64;
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let read = entry.read(&mut buf).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
        out.write_all(&buf[..read])
            .map_err(|error| error.to_string())?;
        size += read as u64;
    }
    out.sync_all().map_err(|error| error.to_string())?;
    if hex::encode(hasher.finalize()) != sha256 {
        return Err(format!("{rel} changed while it was copied"));
    }
    Ok(size)
}

fn rel_key(absolute: &Path, data_dir: &Path) -> Result<String, String> {
    crate::path_utils::derive_rel_path(&absolute.to_string_lossy(), data_dir)
        .map_err(|error| format!("could not store {}: {error:?}", absolute.display()))
}

/// The base name of `rel` (`items/<id>/page-001.jpg` → `page-001.jpg`).
fn base_name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

fn stem_and_ext(name: &str) -> (&str, &str) {
    name.rsplit_once('.').unwrap_or((name, ""))
}

/// The highest `N` of `<stem>_vN.*` in `dir`.
fn last_version(dir: &Path, stem: &str) -> u64 {
    let prefix = format!("{stem}_v");
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
        .filter_map(|name| {
            let rest = name.strip_prefix(&prefix)?;
            stem_and_ext(rest).0.parse::<u64>().ok()
        })
        .max()
        .unwrap_or(0)
}

/// One page or photo copied in: the original and, if any, its edited file.
struct CopiedPage {
    page_id: Option<String>,
    original_path: PathBuf,
    original_sha256: String,
    edited: Option<(PathBuf, String)>,
}

impl CopiedPage {
    /// The file the asset shows: the edited one when there is one.
    fn current(&self) -> &Path {
        self.edited
            .as_ref()
            .map_or(&self.original_path, |(path, _)| path)
    }
}

fn copy_page(
    archive: &mut zip::ZipArchive<File>,
    dir: &Path,
    page_id: Option<String>,
    files: &[&Value],
) -> Result<CopiedPage, String> {
    let original = file_with_role(files, "original").ok_or("a page without its original")?;
    let rel = str_at(original, "path").unwrap_or("");
    let sha = str_at(original, "sha256").unwrap_or("");
    let stored_name = format!("{}_{}", uuid::Uuid::new_v4(), base_name(rel));
    let original_path = dir.join(&stored_name);
    copy_entry(archive, rel, &original_path, sha)?;
    let edited = match file_with_role(files, "edited") {
        Some(edited) => {
            let (stem, ext) = stem_and_ext(&stored_name);
            let path = dir.join(format!("{stem}_v1.{ext}"));
            let edited_sha = str_at(edited, "sha256").unwrap_or("");
            copy_entry(
                archive,
                str_at(edited, "path").unwrap_or(""),
                &path,
                edited_sha,
            )?;
            Some((path, edited_sha.to_string()))
        }
        None => None,
    };
    Ok(CopiedPage {
        page_id,
        original_path,
        original_sha256: sha.to_string(),
        edited,
    })
}

fn insert_asset(
    conn: &Connection,
    item_id: &str,
    path: &str,
    kind: &str,
    size: u64,
    sort_index: i64,
) -> Result<String, String> {
    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO assets (id, item_id, path, type, sort_index, size, parent_asset_id, page_number, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, NULL, ?7)",
        params![id, item_id, path, kind, sort_index, size as i64, now_ms()],
    )
    .map_err(|error| format!("could not record the file: {error}"))?;
    Ok(id)
}

fn record_import(conn: &Connection, asset_id: &str, context: &Context, params: Value, sha: &str) {
    crate::asset_history::record_best_effort(
        conn,
        &crate::asset_history::ProcessEvent::new(
            asset_id,
            crate::asset_history::PROCESS_IMPORT,
            TOOL,
        )
        .params(json!({
            "batchId": context.batch_id,
            "fingerprint": context.fingerprint,
            "file": params,
        }))
        .input_sha256(Some(sha.to_string()))
        .output_sha256(Some(sha.to_string())),
    );
}

/// The Dublin Core fields that apply to the item's type, as the app's
/// metadata fields (plain strings).
fn dublin_core(item: &Value) -> Map<String, Value> {
    let kind = str_at(item, "type").unwrap_or("");
    let metadata = &item["metadata"];
    let mut out = Map::new();
    for field in [
        "description",
        "date",
        "creator",
        "coverage",
        "language",
        "source",
        "rights",
    ] {
        let applies = match field {
            "creator" | "source" => kind != "interview",
            "language" => kind != "photo",
            _ => true,
        };
        if let (true, Some(value)) = (applies, metadata[field].as_str()) {
            out.insert(field.into(), Value::from(value));
        }
    }
    if let Some(subject) = metadata["subject"].as_array() {
        let joined: Vec<&str> = subject.iter().filter_map(Value::as_str).collect();
        out.insert("subject".into(), Value::from(joined.join("; ")));
    }
    if kind == "interview" {
        let contributors: Vec<String> = item["participants"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some(format!("{} ({})", str_at(p, "name")?, str_at(p, "role")?)))
            .collect();
        if !contributors.is_empty() {
            out.insert("contributor".into(), Value::from(contributors.join("; ")));
        }
    }
    out
}

fn page_json(page: &CopiedPage, asset_id: &str, data_dir: &Path) -> Result<Value, String> {
    Ok(json!({
        "pageId": page.page_id,
        "assetId": asset_id,
        "originalPath": rel_key(&page.original_path, data_dir)?,
        "originalSha256": page.original_sha256,
        "editedSha256": page.edited.as_ref().map(|(_, sha)| sha.clone()),
    }))
}

/// The reserved key's content for `item`.
fn package_json(item: &Value, context: &Context, pages: Vec<Value>, audio: Option<Value>) -> Value {
    let mut out = json!({
        "batchId": context.batch_id,
        "batchName": context.batch_name,
        "itemId": item["id"],
        "type": item["type"],
        "revision": item["revision"],
        "digest": item_digest(item),
        "capturedAt": item["captured_at"],
        "appVersion": context.app_version,
        "fingerprint": context.fingerprint,
        "importedAt": now_ms(),
        "pages": pages,
    });
    if let Some(audio) = audio {
        out["audio"] = audio;
        out["consent"] = item["consent"].clone();
        out["participants"] = item.get("participants").cloned().unwrap_or(json!([]));
        out["markers"] = item.get("markers").cloned().unwrap_or(json!([]));
    }
    out
}

/// The item's metadata: Dublin Core fields, kept fields of the app, the key.
fn item_metadata(base: Option<&str>, item: &Value, package: Value) -> String {
    let mut out: Map<String, Value> = base
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    for (key, value) in dublin_core(item) {
        out.insert(key, value);
    }
    out.insert(PACKAGE_KEY.into(), package);
    Value::Object(out).to_string()
}

fn begin(conn: &Connection) -> Result<(), String> {
    conn.execute_batch("BEGIN IMMEDIATE")
        .map_err(|error| format!("unavailable: could not begin: {error}"))
}

fn finish<T>(conn: &Connection, result: Result<T, String>) -> Result<T, String> {
    match result {
        Ok(value) => {
            conn.execute_batch("COMMIT")
                .map_err(|error| format!("unavailable: could not commit: {error}"))?;
            Ok(value)
        }
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
}

fn write_new(
    conn: &Connection,
    data_dir: &Path,
    archive: &mut zip::ZipArchive<File>,
    context: &Context,
    collection_id: &str,
    item: &Value,
) -> Result<String, String> {
    let item_id = uuid::Uuid::new_v4().to_string();
    let dir = data_dir.join("assets").join(collection_id).join(&item_id);
    let copied = (|| {
        std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        let mut pages = Vec::new();
        for (page_id, files) in pages_of(item) {
            pages.push(copy_page(archive, &dir, page_id, &files)?);
        }
        let audio = if str_at(item, "type") == Some("interview") {
            let files = files_of(item);
            let file = file_with_role(&files, "audio").ok_or("an interview without audio")?;
            let rel = str_at(file, "path").unwrap_or("");
            let path = dir.join(format!("{}_{}", uuid::Uuid::new_v4(), base_name(rel)));
            copy_entry(archive, rel, &path, str_at(file, "sha256").unwrap_or(""))?;
            Some((path, file.clone()))
        } else {
            None
        };
        Ok::<_, String>((pages, audio))
    })();
    let (pages, audio) = match copied {
        Ok(copied) => copied,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(error);
        }
    };
    begin(conn)?;
    let written = finish(
        conn,
        (|| {
            let title = item["metadata"]["title"].as_str().unwrap_or("").to_string();
            let now = now_ms();
            conn.execute(
                "INSERT INTO items (id, title, collection_id, metadata, created_at, updated_at)
                 VALUES (?1, ?2, ?3, '{}', ?4, ?4)",
                params![item_id, title, collection_id, now],
            )
            .map_err(|error| format!("could not create the item: {error}"))?;
            let mut page_entries = Vec::new();
            for (index, page) in pages.iter().enumerate() {
                let current = page.current();
                let asset_id = insert_asset(
                    conn,
                    &item_id,
                    &rel_key(current, data_dir)?,
                    "image",
                    file_size(current),
                    index as i64,
                )?;
                let sha = page
                    .edited
                    .as_ref()
                    .map_or(&page.original_sha256, |(_, sha)| sha);
                record_import(
                    conn,
                    &asset_id,
                    context,
                    json!({"pageId": page.page_id}),
                    sha,
                );
                page_entries.push(page_json(page, &asset_id, data_dir)?);
            }
            let audio_entry = match &audio {
                Some((path, file)) => {
                    let asset_id = insert_asset(
                        conn,
                        &item_id,
                        &rel_key(path, data_dir)?,
                        "audio",
                        file_size(path),
                        0,
                    )?;
                    let sha = str_at(file, "sha256").unwrap_or("");
                    record_import(conn, &asset_id, context, json!({"role": "audio"}), sha);
                    Some(json!({
                        "assetId": asset_id,
                        "sha256": sha,
                        "durationMs": file["duration_ms"],
                    }))
                }
                None => None,
            };
            let metadata = item_metadata(
                None,
                item,
                package_json(item, context, page_entries, audio_entry),
            );
            conn.execute(
                "UPDATE items SET metadata = ?1 WHERE id = ?2",
                params![metadata, item_id],
            )
            .map_err(|error| format!("could not record the metadata: {error}"))?;
            crate::nlp::fts::index_item_from_db(conn, &item_id)
                .map_err(|error| format!("could not index the item: {error}"))?;
            Ok(())
        })(),
    );
    match written {
        Ok(()) => Ok(item_id),
        Err(error) => {
            let _ = conn.execute("DELETE FROM assets WHERE item_id = ?1", [&item_id]);
            let _ = conn.execute("DELETE FROM items WHERE id = ?1", [&item_id]);
            let _ = std::fs::remove_dir_all(&dir);
            Err(error)
        }
    }
}

/// The item that keeps the pages later revisions removed from `stored`,
/// created on first use in the same collection.
fn removed_pages_item(
    conn: &Connection,
    context: &Context,
    stored: &Stored,
) -> Result<String, String> {
    let existing: Option<String> = conn
        .query_row(
            "SELECT id FROM items
             WHERE CASE WHEN json_valid(metadata) THEN
                   json_extract(metadata, '$.__entropia_app_package_removed.batchId') = ?1
               AND json_extract(metadata, '$.__entropia_app_package_removed.itemId') = ?2 END",
            params![context.batch_id, stored.key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let id = uuid::Uuid::new_v4().to_string();
    let now = now_ms();
    let metadata = json!({ REMOVED_KEY: {
        "batchId": context.batch_id,
        "itemId": stored.key,
        "fromItem": stored.item_id,
    }});
    conn.execute(
        "INSERT INTO items (id, title, collection_id, metadata, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![
            id,
            format!("Páginas quitadas — {}", stored.title),
            stored.collection_id,
            metadata.to_string(),
            now
        ],
    )
    .map_err(|error| format!("could not create the removed-pages item: {error}"))?;
    Ok(id)
}

/// The file family of a stored page: its original and every `_vN` beside it.
fn family(original: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(name)) = (
        original.parent(),
        original.file_name().and_then(|n| n.to_str()),
    ) else {
        return Vec::new();
    };
    let (stem, _) = stem_and_ext(name);
    let prefix = format!("{stem}_v");
    let mut out = vec![original.to_path_buf()];
    for entry in std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
    {
        if let Some(other) = entry.file_name().to_str() {
            let is_version = other
                .strip_prefix(&prefix)
                .is_some_and(|rest| stem_and_ext(rest).0.parse::<u64>().is_ok());
            if is_version {
                out.push(entry.path());
            }
        }
    }
    out
}

fn write_update(
    conn: &Connection,
    data_dir: &Path,
    archive: &mut zip::ZipArchive<File>,
    context: &Context,
    stored: &Stored,
    item: &Value,
) -> Result<String, String> {
    let dir = data_dir
        .join("assets")
        .join(&stored.collection_id)
        .join(&stored.item_id);
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let current_of = |asset_id: &str| -> Result<String, String> {
        conn.query_row("SELECT path FROM assets WHERE id = ?1", [asset_id], |row| {
            row.get(0)
        })
        .map_err(|error| format!("could not read a page of the item: {error}"))
    };

    // Files first: new pages, new edited versions. Track them to undo.
    let mut created: Vec<PathBuf> = Vec::new();
    enum PageWork {
        Keep {
            page: StoredPage,
            path_change: Option<(PathBuf, Option<String>)>,
        },
        Add(CopiedPage),
    }
    let prepared = (|| {
        let mut out = Vec::new();
        for (page_id, files) in pages_of(item) {
            let existing = stored.pages.iter().find(|page| page.page_id == page_id);
            match existing {
                None => {
                    let page = copy_page(archive, &dir, page_id, &files)?;
                    created.push(page.original_path.clone());
                    if let Some((path, _)) = &page.edited {
                        created.push(path.clone());
                    }
                    out.push(PageWork::Add(page));
                }
                Some(page) => {
                    let new_edited = file_with_role(&files, "edited");
                    let new_sha = new_edited
                        .and_then(|f| str_at(f, "sha256"))
                        .map(str::to_string);
                    let path_change = if new_sha == page.edited_sha256 {
                        None
                    } else if let (Some(edited), Some(sha)) = (new_edited, new_sha.clone()) {
                        let original = data_dir.join(&page.original_path);
                        let name = original.file_name().and_then(|n| n.to_str()).unwrap_or("");
                        let (stem, ext) = stem_and_ext(name);
                        let target_dir = original.parent().unwrap_or(&dir).to_path_buf();
                        let next = last_version(&target_dir, stem) + 1;
                        let path = target_dir.join(format!("{stem}_v{next}.{ext}"));
                        copy_entry(archive, str_at(edited, "path").unwrap_or(""), &path, &sha)?;
                        created.push(path.clone());
                        Some((path, Some(sha)))
                    } else {
                        // The edited version is gone: the page shows its original.
                        Some((data_dir.join(&page.original_path), None))
                    };
                    out.push(PageWork::Keep {
                        page: page.clone(),
                        path_change,
                    });
                }
            }
        }
        Ok::<_, String>(out)
    })();
    let prepared = match prepared {
        Ok(prepared) => prepared,
        Err(error) => {
            for path in &created {
                let _ = std::fs::remove_file(path);
            }
            return Err(error);
        }
    };
    let new_ids: BTreeSet<Option<String>> = pages_of(item).into_iter().map(|(id, _)| id).collect();
    let removed: Vec<&StoredPage> = stored
        .pages
        .iter()
        .filter(|page| !new_ids.contains(&page.page_id))
        .collect();

    begin(conn)?;
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let written = finish(
        conn,
        (|| {
            let mut page_entries = Vec::new();
            // Row triggers observe intermediate page order. Move earlier pages
            // from the front and defer later moves until we can walk backwards.
            let mut later = Vec::new();
            for (index, work) in prepared.iter().enumerate() {
                match work {
                    PageWork::Add(page) => {
                        let current = page.current();
                        let asset_id = insert_asset(
                            conn,
                            &stored.item_id,
                            &rel_key(current, data_dir)?,
                            "image",
                            file_size(current),
                            index as i64,
                        )?;
                        let sha = page
                            .edited
                            .as_ref()
                            .map_or(&page.original_sha256, |(_, sha)| sha);
                        record_import(
                            conn,
                            &asset_id,
                            context,
                            json!({"pageId": page.page_id}),
                            sha,
                        );
                        page_entries.push(page_json(page, &asset_id, data_dir)?);
                    }
                    PageWork::Keep { page, path_change } => {
                        let target = index as i64;
                        let updated = conn
                            .execute(
                                "UPDATE assets SET sort_index = ?1
                                     WHERE id = ?2 AND sort_index >= ?1",
                                params![target, page.asset_id],
                            )
                            .map_err(|error| error.to_string())?;
                        if updated == 0 {
                            later.push((target, &page.asset_id));
                        }
                        let mut edited = page.edited_sha256.clone();
                        if let Some((path, sha)) = path_change {
                            conn.execute(
                                "UPDATE assets SET path = ?1, size = ?2 WHERE id = ?3",
                                params![
                                    rel_key(path, data_dir)?,
                                    file_size(path) as i64,
                                    page.asset_id
                                ],
                            )
                            .map_err(|error| error.to_string())?;
                            if let Some(sha) = sha {
                                record_import(
                                    conn,
                                    &page.asset_id,
                                    context,
                                    json!({"pageId": page.page_id, "role": "edited"}),
                                    sha,
                                );
                            }
                            edited = sha.clone();
                        }
                        page_entries.push(json!({
                            "pageId": page.page_id,
                            "assetId": page.asset_id,
                            "originalPath": page.original_path,
                            "originalSha256": page.original_sha256,
                            "editedSha256": edited,
                        }));
                    }
                }
            }
            for (target, asset_id) in later.into_iter().rev() {
                conn.execute(
                    "UPDATE assets SET sort_index = ?1 WHERE id = ?2",
                    params![target, asset_id],
                )
                .map_err(|error| error.to_string())?;
            }
            if !removed.is_empty() {
                let keeper = removed_pages_item(conn, context, stored)?;
                let keeper_dir = data_dir
                    .join("assets")
                    .join(&stored.collection_id)
                    .join(&keeper);
                std::fs::create_dir_all(&keeper_dir).map_err(|error| error.to_string())?;
                let mut next: i64 = conn
                    .query_row(
                        "SELECT COALESCE(MAX(sort_index) + 1, 0) FROM assets WHERE item_id = ?1",
                        [&keeper],
                        |row| row.get(0),
                    )
                    .map_err(|error| error.to_string())?;
                for page in &removed {
                    let current = data_dir.join(current_of(&page.asset_id)?);
                    let current_name = current.file_name().map(|n| n.to_os_string());
                    for path in family(&data_dir.join(&page.original_path)) {
                        let target = keeper_dir.join(path.file_name().unwrap_or_default());
                        std::fs::rename(&path, &target).map_err(|error| error.to_string())?;
                        moved.push((path, target));
                    }
                    let new_current = keeper_dir.join(current_name.unwrap_or_default());
                    // Relocating local inference must not opt it into sync.
                    // Keep capture enabled as usual for the asset move itself.
                    crate::sync::capture::without_sync_capture(conn, || {
                        crate::alias_revisions::move_package_page(
                            conn,
                            &stored.item_id,
                            &keeper,
                            &page.asset_id,
                        )
                        .map_err(|error| error.to_string())
                    })?;
                    conn.execute(
                        "UPDATE assets SET item_id = ?1, path = ?2, sort_index = ?3 WHERE id = ?4",
                        params![
                            keeper,
                            rel_key(&new_current, data_dir)?,
                            next,
                            page.asset_id
                        ],
                    )
                    .map_err(|error| error.to_string())?;
                    next += 1;
                }
                crate::nlp::fts::index_item_from_db(conn, &keeper)
                    .map_err(|error| format!("could not index the item: {error}"))?;
            }
            let audio_entry = if str_at(item, "type") == Some("interview") {
                let current: String = conn
                    .query_row(
                        "SELECT metadata FROM items WHERE id = ?1",
                        [&stored.item_id],
                        |row| row.get(0),
                    )
                    .map_err(|error| error.to_string())?;
                serde_json::from_str::<Value>(&current)
                    .ok()
                    .and_then(|v| v[PACKAGE_KEY].get("audio").cloned())
            } else {
                None
            };
            let base: Option<String> = conn
                .query_row(
                    "SELECT metadata FROM items WHERE id = ?1",
                    [&stored.item_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|error| error.to_string())?;
            let metadata = item_metadata(
                base.as_deref(),
                item,
                package_json(item, context, page_entries, audio_entry),
            );
            conn.execute(
                "UPDATE items SET title = ?1, metadata = ?2, updated_at = ?3 WHERE id = ?4",
                params![
                    item["metadata"]["title"].as_str().unwrap_or(""),
                    metadata,
                    now_ms(),
                    stored.item_id
                ],
            )
            .map_err(|error| error.to_string())?;
            crate::nlp::fts::index_item_from_db(conn, &stored.item_id)
                .map_err(|error| format!("could not index the item: {error}"))?;
            Ok(())
        })(),
    );
    match written {
        Ok(()) => Ok(stored.item_id.clone()),
        Err(error) => {
            for (from, to) in moved.iter().rev() {
                let _ = std::fs::rename(to, from);
            }
            for path in &created {
                let _ = std::fs::remove_file(path);
            }
            Err(error)
        }
    }
}
