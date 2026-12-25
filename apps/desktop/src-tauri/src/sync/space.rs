//! Tells, before a sync starts, how much this device would upload and whether
//! the account has room for it. Only files count towards a plan: the server
//! keeps rows and derived data out of the quota (PROTOCOL `GET /v1/usage`).
//!
//! It answers for this device alone: what other devices still have to upload is
//! unknown here, so the server's 507 stays as the final limit.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde::Serialize;

use super::blobs::{
    advertised_blob_bytes, blob_uploaded, derive_rel_path, hash_file, resolve_blob_digest,
};
use super::http::SyncApi;
use super::web_blobs::INDEX_PREFIX;
use crate::sync::open_sync_connection;
use crate::writing::sync_envelope::snapshot_document;
use crate::writing::sync_files::attachment_files;

/// Error code of a scope the account has no room for.
pub(crate) const SCOPE_WITHOUT_ROOM: &str = "sync_scope_without_room";

/// How many files the server is asked about at the same time.
const PROBES_AT_ONCE: usize = 8;

/// What one choice of scope still has to upload from this device.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ScopeSpace {
    pub files: i64,
    pub bytes: i64,
    pub fits: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpaceCheck {
    pub used_bytes: i64,
    /// `0` = unlimited, as the server reports it.
    pub quota_bytes: i64,
    pub writings: ScopeSpace,
    pub all: ScopeSpace,
}

#[derive(Debug, Clone)]
struct LocalFile {
    path: PathBuf,
    size: i64,
    /// Row whose digest is cached in `sync_blob_index`.
    asset_id: Option<String>,
    sha256: Option<String>,
    uploaded: bool,
    writing: bool,
}

/// Reads the account's usage and compares it with the files of this device.
pub(crate) async fn check_space<A: SyncApi>(
    api: &A,
    token: &str,
    db_path: PathBuf,
    app_data_dir: PathBuf,
) -> Result<SpaceCheck, String> {
    let usage = api.usage(token).await.map_err(String::from)?;
    let health = api.health().await.map_err(String::from)?;
    // A file over the server's own limit is set aside by the sync, never sent.
    let max_file = advertised_blob_bytes(&health.limits);
    let path = db_path.clone();
    let mut files = blocking(move || {
        let conn = open_sync_connection(&path)?;
        let mut files = local_files(&conn, &app_data_dir)?;
        files.retain(|file| max_file.is_none_or(|max| file.size as u64 <= max));
        Ok(without_repeats(&conn, files))
    })
    .await?;

    let (used, quota) = (usage.blobs_bytes.max(0), usage.quota_bytes.max(0));
    // Files the server holds but nothing here confirms (a new login, another
    // device) would be counted twice. That only changes the answer when they
    // do not fit in what is free but would fit in the whole plan.
    let in_doubt = |space: &ScopeSpace| !space.fits && used > 0 && space.bytes <= quota;
    let all_in_doubt = in_doubt(&scope_space(&files, false, used, quota));
    if all_in_doubt || in_doubt(&scope_space(&files, true, used, quota)) {
        files = confirm_on_server(api, token, db_path, files, !all_in_doubt).await?;
    }
    Ok(SpaceCheck {
        used_bytes: used,
        quota_bytes: quota,
        writings: scope_space(&files, true, used, quota),
        all: scope_space(&files, false, used, quota),
    })
}

/// Refuses «everything» when its files do not fit in the account.
pub(crate) async fn require_room<A: SyncApi>(
    api: &A,
    token: &str,
    db_path: PathBuf,
    app_data_dir: PathBuf,
) -> Result<(), String> {
    let check = check_space(api, token, db_path, app_data_dir).await?;
    if check.all.fits {
        return Ok(());
    }
    Err(format!(
        "{SCOPE_WITHOUT_ROOM}: {} bytes to upload, {} of {} used",
        check.all.bytes, check.used_bytes, check.quota_bytes
    ))
}

fn scope_space(files: &[LocalFile], writings_only: bool, used: i64, quota: i64) -> ScopeSpace {
    let mut space = ScopeSpace::default();
    for file in files {
        if !file.uploaded && (file.writing || !writings_only) {
            space.files += 1;
            space.bytes += file.size;
        }
    }
    // With nothing to upload there is nothing to refuse, even in a full account.
    space.fits = quota == 0 || space.bytes == 0 || used.saturating_add(space.bytes) <= quota;
    space
}

/// Every file on this device that a sync of everything would send.
fn local_files(conn: &Connection, app_data_dir: &Path) -> Result<Vec<LocalFile>, String> {
    let mut files = asset_files(conn, app_data_dir)?;
    files.extend(capture_files(conn, app_data_dir)?);
    files.extend(report_files(
        &app_data_dir.join("research").join("artifacts"),
    ));
    files.extend(writing_files(conn, app_data_dir)?);
    Ok(files)
}

fn asset_files(conn: &Connection, app_data_dir: &Path) -> Result<Vec<LocalFile>, String> {
    let rows = read_rows(conn, "SELECT id, path, NULL FROM assets")?;
    let mut files = Vec::new();
    for (id, stored, _) in rows {
        let path = crate::path_utils::resolve_asset_path(
            stored.as_deref().unwrap_or_default(),
            app_data_dir,
        );
        // The same files the push leaves out.
        let Some(size) = file_size(&path) else {
            continue;
        };
        if derive_rel_path(&path.to_string_lossy(), app_data_dir).is_err()
            || crate::app_package::consent::cloud_storage_refused(conn, &id)?
            || super::push::is_sample_row(conn, "assets", &id)?
        {
            continue;
        }
        // The digest is cached, and a file changed since its upload counts again.
        let uploaded = blob_uploaded(conn, &id)?
            && resolve_blob_digest(conn, &id, &path).is_ok()
            && blob_uploaded(conn, &id)?;
        files.push(LocalFile {
            path,
            size,
            asset_id: Some(id),
            sha256: None,
            uploaded,
            writing: false,
        });
    }
    Ok(files)
}

fn capture_files(conn: &Connection, app_data_dir: &Path) -> Result<Vec<LocalFile>, String> {
    let mut files = Vec::new();
    for (id, file, text) in read_rows(conn, "SELECT id, rel_path, text_rel_path FROM web_captures")?
    {
        let uploaded = blob_uploaded(conn, &format!("{INDEX_PREFIX}{id}"))?;
        for rel in [file, text]
            .into_iter()
            .flatten()
            .filter(|rel| !rel.is_empty())
        {
            let path = app_data_dir.join(rel);
            if let Some(size) = file_size(&path) {
                files.push(LocalFile {
                    path,
                    size,
                    asset_id: None,
                    sha256: None,
                    uploaded,
                    writing: false,
                });
            }
        }
    }
    Ok(files)
}

/// The report of every investigation (`research/artifacts/<job>/report.md`).
fn report_files(artifacts: &Path) -> Vec<LocalFile> {
    let Ok(jobs) = std::fs::read_dir(artifacts) else {
        return Vec::new();
    };
    jobs.flatten()
        .filter_map(|job| {
            let path = job
                .path()
                .join(super::research_envelope::REPORT_FILE_REL_PATH);
            Some(LocalFile {
                size: file_size(&path)?,
                path,
                asset_id: None,
                sha256: None,
                uploaded: false,
                writing: false,
            })
        })
        .collect()
}

/// The images of every Escritura document. One that cannot be read is left out:
/// its files stay on this device until it can.
fn writing_files(conn: &Connection, app_data_dir: &Path) -> Result<Vec<LocalFile>, String> {
    let mut files = Vec::new();
    for (id, _, _) in read_rows(conn, "SELECT id, NULL, NULL FROM writing_documents")? {
        let envelope = match snapshot_document(conn, &id) {
            Ok(envelope) => envelope,
            Err(error) => {
                log::warn!(target: "sync", "the images of writing {id} are not counted: {error:?}");
                continue;
            }
        };
        for file in attachment_files(
            &envelope.content_json,
            &super::writing_blobs::source_regions(&envelope),
            app_data_dir,
        ) {
            files.push(LocalFile {
                path: app_data_dir.join(&file.rel_path),
                size: i64::try_from(file.size).unwrap_or(i64::MAX),
                asset_id: None,
                sha256: Some(file.sha256),
                uploaded: false,
                writing: true,
            });
        }
    }
    Ok(files)
}

type Row = (String, Option<String>, Option<String>);

fn read_rows(conn: &Connection, sql: &str) -> Result<Vec<Row>, String> {
    conn.prepare(sql)
        .and_then(|mut statement| {
            let rows =
                statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
            rows.collect()
        })
        .map_err(|e| format!("[sync] failed to list the files to sync: {e}"))
}

fn file_size(path: &Path) -> Option<i64> {
    let meta = std::fs::metadata(path).ok().filter(|meta| meta.is_file())?;
    i64::try_from(meta.len()).ok()
}

/// The server keeps one copy of equal files. Only files of the same size can be
/// equal, so the rest are not read.
fn without_repeats(conn: &Connection, mut files: Vec<LocalFile>) -> Vec<LocalFile> {
    let mut same_size: HashMap<i64, usize> = HashMap::new();
    for file in &files {
        *same_size.entry(file.size).or_default() += 1;
    }
    for file in &mut files {
        if same_size[&file.size] > 1 {
            resolve_digest(conn, file);
        }
    }
    merge_equal(files)
}

/// A file that cannot be read keeps no digest and counts on its own.
fn resolve_digest(conn: &Connection, file: &mut LocalFile) {
    if file.sha256.is_some() {
        return;
    }
    file.sha256 = match &file.asset_id {
        Some(id) => resolve_blob_digest(conn, id, &file.path).map(|digest| digest.sha256),
        None => hash_file(&file.path).map(|(sha256, _)| sha256),
    }
    .ok();
}

fn merge_equal(files: Vec<LocalFile>) -> Vec<LocalFile> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut unique: Vec<LocalFile> = Vec::new();
    for file in files {
        if let Some(sha256) = &file.sha256 {
            if let Some(&at) = seen.get(sha256) {
                unique[at].uploaded |= file.uploaded;
                unique[at].writing |= file.writing;
                continue;
            }
            seen.insert(sha256.clone(), unique.len());
        }
        unique.push(file);
    }
    unique
}

/// Asks the server which of the unconfirmed files it already holds.
async fn confirm_on_server<A: SyncApi>(
    api: &A,
    token: &str,
    db_path: PathBuf,
    files: Vec<LocalFile>,
    writings_only: bool,
) -> Result<Vec<LocalFile>, String> {
    let asked = move |file: &LocalFile| !file.uploaded && (file.writing || !writings_only);
    let mut files = blocking(move || {
        let conn = open_sync_connection(&db_path)?;
        let mut files = files;
        for file in files.iter_mut().filter(|file| asked(file)) {
            resolve_digest(&conn, file);
        }
        Ok(files)
    })
    .await?;
    let pending: Vec<(usize, String)> = files
        .iter()
        .enumerate()
        .filter(|(_, file)| asked(file))
        .filter_map(|(at, file)| Some((at, file.sha256.clone()?)))
        .collect();
    for group in pending.chunks(PROBES_AT_ONCE) {
        let answers = futures_util::future::join_all(
            group.iter().map(|(_, sha256)| api.blob_head(token, sha256)),
        )
        .await;
        for ((at, _), answer) in group.iter().zip(answers) {
            files[*at].uploaded = answer.map_err(String::from)?;
        }
    }
    Ok(files)
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| format!("[sync] space check task failed: {e}"))?
}
