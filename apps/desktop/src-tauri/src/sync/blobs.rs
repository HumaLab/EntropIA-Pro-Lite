//! Blob upload side of the sync client (DESIGN §7, PROTOCOL "Blobs" +
//! "Transformación de assets"). Covers, for the PUSH direction only (download
//! lives in a later slice):
//!
//! - `rel_path` derivation from the stored `assets.path` — absolute for rows
//!   written before the relative-path migration, a relative key after it. The
//!   stored value is resolved first, then the data-dir prefix is stripped,
//!   separators are normalized to `/`, and an `assets/` prefix is required.
//!   Paths outside the data dir are rejected so the caller can skip the row and
//!   journal `apply_error`.
//! - SHA-256 hashing of the local file, cached in `sync_blob_index` and
//!   invalidated by file mtime.
//! - The asset wire transformation: the payload's absolute `path` key is OMITTED
//!   and replaced with `rel_path` + `sha256` + `size` (PROTOCOL).
//!
//! This module's surface is driven by the engine slice (next slice); here it is
//! exercised only by unit tests, so the forward-looking API carries a
//! module-level `allow(dead_code)` (removed once the engine wires it up — same
//! convention as the C1 foundations).
#![allow(dead_code)]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rusqlite::Connection;
use sha2::{Digest, Sha256};

use crate::sync::http::{HealthLimits, SyncError};

/// Lowercase hex encoding of raw bytes (mirrors `audio_preview::hex_lower`; kept
/// local to avoid a cross-module dependency on a private helper).
fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

// The asset-path representation is shared storage vocabulary, not a sync
// concern: it lives in `path_utils` and is re-exported here so this module
// and its tests keep their existing surface.
pub use crate::path_utils::{derive_rel_path, RelPathError};

/// Result of resolving a blob's hash/size for push, after consulting (and
/// refreshing) the `sync_blob_index` mtime cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobDigest {
    pub sha256: String,
    pub size: i64,
    /// Whether the cached entry was reused without re-hashing the file.
    pub from_cache: bool,
}

/// Returns the file's mtime in ms since the Unix epoch, or `0` if unavailable.
fn file_mtime_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Hashes `path` with SHA-256 and returns the lowercase hex digest + byte size.
/// Streams the file in chunks so large blobs do not load fully into memory.
pub fn hash_file(path: &Path) -> Result<(String, i64), String> {
    let mut file = std::fs::File::open(path)
        .map_err(|e| format!("[sync] failed to open blob {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total: i64 = 0;
    loop {
        let read = std::io::Read::read(&mut file, &mut buf)
            .map_err(|e| format!("[sync] failed to read blob {}: {e}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
        total += read as i64;
    }
    Ok((hex_lower(&hasher.finalize()), total))
}

/// Resolves the SHA-256 + size for an asset's file, using the `sync_blob_index`
/// mtime cache (DESIGN §7). When the cached `file_mtime_ms` matches the file's
/// current mtime the cached hash is trusted; otherwise the file is re-hashed and
/// the cache row is upserted with `uploaded` left untouched on a cache hit and
/// reset to `0` on a re-hash (a changed file means the old blob is stale).
pub fn resolve_blob_digest(
    conn: &Connection,
    asset_id: &str,
    abs_path: &Path,
) -> Result<BlobDigest, String> {
    let meta = std::fs::metadata(abs_path)
        .map_err(|e| format!("[sync] failed to stat blob {}: {e}", abs_path.display()))?;
    let mtime = file_mtime_ms(&meta);

    let cached: Option<(String, i64, i64)> = conn
        .query_row(
            "SELECT sha256, size, file_mtime_ms FROM sync_blob_index WHERE asset_id = ?1",
            [asset_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .ok();

    if let Some((sha256, size, cached_mtime)) = cached {
        if cached_mtime == mtime {
            return Ok(BlobDigest {
                sha256,
                size,
                from_cache: true,
            });
        }
    }

    // Cache miss or stale mtime: re-hash and refresh the cache. A re-hash means
    // the file changed under us, so the previously-uploaded blob no longer
    // matches — reset uploaded=0 to force a fresh HEAD/PUT (DESIGN §7).
    let (sha256, size) = hash_file(abs_path)?;
    conn.execute(
        "INSERT INTO sync_blob_index(asset_id, sha256, size, file_mtime_ms, uploaded)
         VALUES (?1, ?2, ?3, ?4, 0)
         ON CONFLICT(asset_id) DO UPDATE SET
           sha256 = excluded.sha256,
           size = excluded.size,
           file_mtime_ms = excluded.file_mtime_ms,
           uploaded = 0",
        rusqlite::params![asset_id, sha256, size, mtime],
    )
    .map_err(|e| format!("[sync] failed to update blob index for {asset_id}: {e}"))?;

    Ok(BlobDigest {
        sha256,
        size,
        from_cache: false,
    })
}

/// Reads the `uploaded` flag for an asset from `sync_blob_index` (DESIGN §6.3).
/// `uploaded=1` is only trusted after a HEAD re-confirm before a row push.
#[allow(dead_code)]
pub fn blob_uploaded(conn: &Connection, asset_id: &str) -> Result<bool, String> {
    let flag: Option<i64> = conn
        .query_row(
            "SELECT uploaded FROM sync_blob_index WHERE asset_id = ?1",
            [asset_id],
            |row| row.get(0),
        )
        .ok();
    Ok(flag == Some(1))
}

/// Marks an asset's blob as uploaded (`uploaded=1`) after a confirmed PUT/HEAD.
#[allow(dead_code)]
pub fn mark_blob_uploaded(conn: &Connection, asset_id: &str) -> Result<(), String> {
    conn.execute(
        "UPDATE sync_blob_index SET uploaded = 1 WHERE asset_id = ?1",
        [asset_id],
    )
    .map(|_| ())
    .map_err(|e| format!("[sync] failed to mark blob uploaded for {asset_id}: {e}"))
}

/// Resets an asset's blob `uploaded` flag to `0` (DESIGN §6.3): used when a HEAD
/// returns 404 for a blob we believed was uploaded (server restore), forcing a
/// re-PUT.
#[allow(dead_code)]
pub fn reset_blob_uploaded(conn: &Connection, asset_id: &str) -> Result<(), String> {
    conn.execute(
        "UPDATE sync_blob_index SET uploaded = 0 WHERE asset_id = ?1",
        [asset_id],
    )
    .map(|_| ())
    .map_err(|e| format!("[sync] failed to reset blob uploaded for {asset_id}: {e}"))
}

/// Transforms a raw `assets` row payload (read from the local table) into the
/// wire shape (PROTOCOL "Transformación de assets"): the absolute `path` key is
/// REMOVED and replaced with `rel_path` + `sha256` + `size`. All other keys
/// (id, item_id, type, sort_index, created_at, …) are preserved.
///
/// `size` always reflects the actual file size from the hash pass, overriding
/// any stale `assets.size` column value.
pub fn asset_payload_to_wire(
    mut payload: serde_json::Value,
    rel_path: &str,
    sha256: &str,
    size: i64,
) -> serde_json::Value {
    if let Some(obj) = payload.as_object_mut() {
        obj.remove("path");
        obj.insert(
            "rel_path".to_string(),
            serde_json::Value::String(rel_path.to_string()),
        );
        obj.insert(
            "sha256".to_string(),
            serde_json::Value::String(sha256.to_string()),
        );
        obj.insert(
            "size".to_string(),
            serde_json::Value::Number(serde_json::Number::from(size)),
        );
    }
    payload
}

// ---------------------------------------------------------------------------
// Blob upload orchestration (DESIGN §7, PROTOCOL "Transformación de assets" —
// PUSH direction). The engine calls [`prepare_asset_push`] for each dirty asset
// `upsert` change BEFORE the row goes into a push batch: blob first, row after,
// so no device ever sees a row whose blob is absent.
// ---------------------------------------------------------------------------

/// What to do with an asset `upsert` change after the blob step (DESIGN §7).
#[derive(Debug, PartialEq, Eq)]
pub enum AssetPushOutcome {
    /// The blob is present on the server (HEAD/PUT confirmed); the change's
    /// payload was rewritten to the wire shape (`rel_path`/`sha256`/`size`).
    Ready,
    /// The row must NOT be pushed (local file missing and not confirmed
    /// uploaded, or path outside the app-data dir). The caller journals
    /// `apply_error`, purges the oplog entry, and skips the row.
    Skip(String),
    /// The server refused the file as too large (413 `blob_too_large`,
    /// PROTOCOL) or the advertised `max_blob_mb` already refuses it. The row
    /// stays out of this cycle's push with its oplog entries INTACT (the row
    /// is skipped, never purged: blob-before-row means it may only travel
    /// once its blob is accepted, and purging would lose the reference).
    /// The caller must NOT journal `apply_error` and must NOT schedule any
    /// retry: the rejection is persisted by [`record_blob_rejected`] and the
    /// row is retried only when the advertised limit grows or the file
    /// changes. Never an offline state.
    SetAside,
    /// The account has no room left for this file (507
    /// `insufficient_storage`); carries its size. Like [`Self::SetAside`] the
    /// row waits with its oplog entries intact, but nothing is recorded per
    /// file: the next cycle tries again, so it recovers once there is room.
    StorageFull(i64),
}

/// MiB factor for the server-advertised `max_blob_mb` limit (PROTOCOL `GET
/// /v1/health` → `limits`).
const BYTES_PER_MIB: u64 = 1024 * 1024;

/// The stable id of the conflict journal entry for a rejected file
/// (`sync_conflicts.id`): one per asset, refreshed on every rejection.
fn rejected_conflict_id(asset_id: &str) -> String {
    format!("blob_too_large-assets-{asset_id}")
}

/// True only for the stable `413 blob_too_large` rejection (PROTOCOL): the
/// file exceeds the server's `SYNC_MAX_BLOB_MB`. Every other error — including
/// other 413s such as `payload_too_large` — keeps its existing handling.
pub fn is_blob_too_large(error: &SyncError) -> bool {
    matches!(error, SyncError::Api { status: 413, code, .. } if code == "blob_too_large")
}

/// True when the account's storage quota is used up (507
/// `insufficient_storage`, PROTOCOL).
pub fn is_storage_full(error: &SyncError) -> bool {
    matches!(error, SyncError::Api { status: 507, .. })
}

/// The advertised `max_blob_mb` limit as bytes. Zero, negative or overflowing
/// advertisements fail closed to `None` (unknown): the caller then learns the
/// limit from the server's 413 instead of enforcing a bogus local cap (same
/// fail-closed shape as the writing/research blob paths).
pub fn advertised_blob_bytes(limits: &HealthLimits) -> Option<u64> {
    u64::try_from(limits.max_blob_mb)
        .ok()
        .filter(|value| *value > 0)?
        .checked_mul(BYTES_PER_MIB)
}

/// One file the server refused as too large: kept aside so every other change
/// keeps syncing, retried only when the advertised limit grows or the file
/// changes — never in a loop (S2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedBlob {
    pub sha256: String,
    pub size: i64,
    /// The advertised `max_blob_mb` seen at rejection; `None` when the server
    /// never advertised a usable limit.
    pub limit_mb: Option<i64>,
    /// Display name for the frontend notice (basename of the `rel_path`).
    pub file_name: String,
    pub rejected_at: i64,
}

/// Reads the set-aside record for an asset, if any.
pub fn blob_rejected(conn: &Connection, asset_id: &str) -> Result<Option<RejectedBlob>, String> {
    conn.query_row(
        "SELECT sha256, size, limit_mb, file_name, rejected_at FROM sync_blob_rejected WHERE asset_id = ?1",
        [asset_id],
        |row| {
            Ok(RejectedBlob {
                sha256: row.get(0)?,
                size: row.get(1)?,
                limit_mb: row.get(2)?,
                file_name: row.get(3)?,
                rejected_at: row.get(4)?,
            })
        },
    )
    .map(Some)
    .or_else(|error| match error {
        rusqlite::Error::QueryReturnedNoRows => Ok(None),
        other => Err(format!("[sync] failed to read blob rejection for {asset_id}: {other}")),
    })
}

/// The most recently rejected file, for the `sync:status` frontend notice (S1).
/// The conflicts count already covers the rest.
pub fn latest_rejected_blob(conn: &Connection) -> Result<Option<RejectedBlob>, String> {
    conn.query_row(
        "SELECT sha256, size, limit_mb, file_name, rejected_at FROM sync_blob_rejected
         ORDER BY rejected_at DESC, asset_id ASC LIMIT 1",
        [],
        |row| {
            Ok(RejectedBlob {
                sha256: row.get(0)?,
                size: row.get(1)?,
                limit_mb: row.get(2)?,
                file_name: row.get(3)?,
                rejected_at: row.get(4)?,
            })
        },
    )
    .map(Some)
    .or_else(|error| match error {
        rusqlite::Error::QueryReturnedNoRows => Ok(None),
        other => Err(format!(
            "[sync] failed to read latest blob rejection: {other}"
        )),
    })
}

/// Records (or refreshes) the set-aside for an asset and journals the
/// `blob_too_large` conflict the status badge counts (S1). Idempotent per
/// asset: a repeated rejection refreshes the row and the journal detail
/// instead of duplicating them.
///
/// This is the ONLY writer of the rejection state; the retry gate in
/// [`prepare_asset_push`] and the status notice both read it back.
pub fn record_blob_rejected(
    conn: &Connection,
    asset_id: &str,
    sha256: &str,
    size: i64,
    limit_mb: Option<i64>,
    file_name: &str,
) -> Result<(), String> {
    let now = now_ms();
    conn.execute(
        "INSERT INTO sync_blob_rejected(asset_id, sha256, size, limit_mb, file_name, rejected_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(asset_id) DO UPDATE SET
           sha256 = excluded.sha256, size = excluded.size, limit_mb = excluded.limit_mb,
           file_name = excluded.file_name, rejected_at = excluded.rejected_at",
        rusqlite::params![asset_id, sha256, size, limit_mb, file_name, now],
    )
    .map(|_| ())
    .map_err(|e| format!("[sync] failed to record blob rejection for {asset_id}: {e}"))?;
    let detail = match limit_mb {
        Some(limit) => format!(
            "{file_name} ({size} bytes) supera el límite del servidor ({limit} MB): \
             pedí al administrador que suba el límite o reemplazá el archivo por uno más chico"
        ),
        None => format!(
            "{file_name} ({size} bytes) fue rechazado por el servidor por exceder el tamaño máximo"
        ),
    };
    conn.execute(
        "INSERT INTO sync_conflicts(id, table_name, row_id, reason, loser_payload, winner_summary, created_at, acknowledged)
         VALUES (?1, 'assets', ?2, 'blob_too_large', NULL, ?3, ?4, 0)
         ON CONFLICT(id) DO UPDATE SET winner_summary = excluded.winner_summary, created_at = excluded.created_at",
        rusqlite::params![rejected_conflict_id(asset_id), asset_id, detail, now],
    )
    .map(|_| ())
    .map_err(|e| format!("[sync] failed to journal blob_too_large for {asset_id}: {e}"))
}

/// Drops the set-aside for an asset and resolves its `blob_too_large` conflict
/// (the file was accepted, replaced, or deleted): no stale badge, no stale
/// journal. Keeps any OTHER conflict on the asset untouched.
pub fn clear_blob_rejected(conn: &Connection, asset_id: &str) -> Result<(), String> {
    conn.execute(
        "DELETE FROM sync_blob_rejected WHERE asset_id = ?1",
        [asset_id],
    )
    .map(|_| ())
    .map_err(|e| format!("[sync] failed to clear blob rejection for {asset_id}: {e}"))?;
    conn.execute(
        "DELETE FROM sync_conflicts WHERE id = ?1",
        [rejected_conflict_id(asset_id)],
    )
    .map(|_| ())
    .map_err(|e| format!("[sync] failed to resolve blob_too_large conflict for {asset_id}: {e}"))
}

/// Why the files of a row could not be made available on the server.
#[derive(Debug)]
pub enum UploadError {
    Server(SyncError),
    /// Database or file error on this device.
    Local(String),
}

impl From<SyncError> for UploadError {
    fn from(error: SyncError) -> Self {
        Self::Server(error)
    }
}

impl From<String> for UploadError {
    fn from(detail: String) -> Self {
        Self::Local(detail)
    }
}

/// How a blob upload failed: a permanent per-file rejection vs. everything
/// else, which ends the cycle.
#[derive(Debug)]
enum BlobUploadError {
    /// `413 blob_too_large`: the file exceeds the server's cap for the
    /// advertised (or observed) limit. Set the file aside, never back off.
    TooLarge,
    /// `507 insufficient_storage`: the account has no room for this file.
    StorageFull,
    /// Network, other API, or local IO failure.
    Failed(UploadError),
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Prepares one asset `upsert` [`PushChange`](crate::sync::http::PushChange) for
/// the wire (DESIGN §7, PROTOCOL "Transformación de assets"). Mutates `change`
/// in place. Steps:
///
/// 1. Read the absolute `path` from the raw payload; derive `rel_path` (a path
///    outside the app-data dir ⇒ [`AssetPushOutcome::Skip`]).
/// 2. If the local file exists: hash (mtime cache), then HEAD the server
///    first — a blob it already holds pushes with no PUT and no cap check
///    (R4-001), resolving any previous rejection. Otherwise consult the
///    set-aside (a previous 413 for the same bytes and limit ⇒
///    [`AssetPushOutcome::SetAside`], no upload) and the advertised
///    `max_blob_mb` (a bigger file is set aside before any PUT). Only then
///    PUT (a 413 `blob_too_large` records the set-aside, never an error),
///    mark `uploaded=1`, then rewrite the payload to the wire shape. A retried
///    file (limit grew or bytes changed) PUTs again, resolving its conflict.
/// 3. If the local file is MISSING: only push when `uploaded=1` is confirmed by
///    a fresh HEAD (a HEAD 404 resets `uploaded=0`); otherwise skip (the row
///    would reference a blob no device can fetch).
///
/// `refused_size` is the size of the smallest file the account had no room for
/// earlier in this cycle: a file at least that big cannot fit either, so it
/// waits without a request (usage only grows while a cycle pushes). When the
/// server already has the row it may have the file too, so that is asked first.
///
/// Non-asset changes and `delete` ops must NOT be passed here.
pub async fn prepare_asset_push<A: crate::sync::http::SyncApi>(
    api: &A,
    token: &str,
    conn: &Connection,
    app_data_dir: &Path,
    change: &mut crate::sync::http::PushChange,
    limits: &HealthLimits,
    refused_size: Option<i64>,
) -> Result<AssetPushOutcome, UploadError> {
    let Some(payload) = change.payload.as_ref() else {
        return Ok(AssetPushOutcome::Skip(
            "asset upsert has no payload".to_string(),
        ));
    };
    let asset_id = change.row_id.clone();
    // An interview whose participants refused cloud storage stays on this
    // machine: neither its blob nor its row is pushed.
    if crate::app_package::consent::cloud_storage_refused(conn, &asset_id)? {
        return Ok(AssetPushOutcome::Skip(
            "consent does not allow cloud storage for this audio".to_string(),
        ));
    }
    let stored_path = payload
        .get("path")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    // The stored value may be an absolute path — rows written before the
    // relative-path migration — or a relative key. Resolve it first so both the
    // wire derivation and the file probe below see a real local path; a
    // relative key would otherwise derive as OutsideAppData and skip the row,
    // and `is_file()` would resolve against the process working directory.
    let resolved = crate::path_utils::resolve_asset_path(&stored_path, app_data_dir);
    let rel_path = match derive_rel_path(&resolved.to_string_lossy(), app_data_dir) {
        Ok(rel) => rel,
        Err(err) => return Ok(AssetPushOutcome::Skip(err.to_string())),
    };

    let local_path = resolved.as_path();
    if local_path.is_file() {
        // File present: hash (cache), then decide upload vs. set-aside.
        let digest = resolve_blob_digest(conn, &asset_id, local_path)?;
        let max_blob_bytes = advertised_blob_bytes(limits);
        let limit_mb = u64_to_i64_opt(limits.max_blob_mb);
        let file_name = rel_path.rsplit('/').next().unwrap_or(&rel_path).to_string();
        let no_room = refused_size.is_some_and(|refused| digest.size >= refused);
        if no_room
            && crate::sync::push::base_seq(conn, "assets", &asset_id)? == 0
            && !blob_marked_uploaded(conn, &asset_id)
            && blob_rejected(conn, &asset_id)?.is_none()
        {
            return Ok(AssetPushOutcome::StorageFull(digest.size));
        }
        // R4-001: existence first. A blob the server already holds (uploaded
        // before the cap was lowered, or by another device) needs no PUT, so
        // the advertised cap never applies to it and the row pushes as before.
        // The set-aside gate and the cap below only matter when a PUT would
        // actually be needed.
        if api.blob_head(token, &digest.sha256).await? {
            // Whatever was rejected before is resolved: the bytes are on the server.
            if blob_rejected(conn, &asset_id)?.is_some() {
                clear_blob_rejected(conn, &asset_id)?;
            }
            mark_blob_uploaded(conn, &asset_id)?;
            let wire = asset_payload_to_wire(
                change.payload.take().unwrap_or(serde_json::Value::Null),
                &rel_path,
                &digest.sha256,
                digest.size,
            );
            change.payload = Some(wire);
            return Ok(AssetPushOutcome::Ready);
        }
        // A previous rejection for the SAME bytes decides without any upload:
        // an unchanged limit (or a still-unknown one) skips the file silently —
        // this is what ends the retry loop. The file is retried only when the
        // advertised limit grows (or becomes known) or the bytes change.
        match blob_rejected(conn, &asset_id)? {
            Some(prior) if prior.sha256 == digest.sha256 && prior.size == digest.size => {
                if limit_mb == prior.limit_mb {
                    // Nothing changed: silent skip, no writes, no log line.
                    return Ok(AssetPushOutcome::SetAside);
                }
                let grew = match (limit_mb, prior.limit_mb) {
                    (Some(current), Some(stored)) => current > stored,
                    (Some(_), None) => true,
                    _ => false,
                };
                if grew {
                    // The server raised its cap: one fresh attempt below. The
                    // old record goes first so a success resolves cleanly
                    // and a fresh 413 re-records with the new limit.
                    clear_blob_rejected(conn, &asset_id)?;
                } else {
                    // The cap shrank or went unknown: refresh the record so
                    // the notice names the current conditions, keep waiting.
                    record_blob_rejected(
                        conn,
                        &asset_id,
                        &digest.sha256,
                        digest.size,
                        limit_mb,
                        &file_name,
                    )?;
                    return Ok(AssetPushOutcome::SetAside);
                }
            }
            Some(_) => {
                // The bytes changed: one fresh attempt below. The old record
                // goes first so a success resolves cleanly.
                clear_blob_rejected(conn, &asset_id)?;
            }
            None => {}
        }
        // No usable set-aside: a file bigger than the advertised cap never
        // reaches the server — the PUT would only come back 413. Record the
        // rejection so the row keeps its oplog entry and the notice is fresh.
        if max_blob_bytes.is_some_and(|max| digest.size as u64 > max) {
            record_blob_rejected(
                conn,
                &asset_id,
                &digest.sha256,
                digest.size,
                limit_mb,
                &file_name,
            )?;
            return Ok(AssetPushOutcome::SetAside);
        }
        if no_room {
            return Ok(AssetPushOutcome::StorageFull(digest.size));
        }
        match ensure_blob_on_server(api, token, conn, &asset_id, &digest, local_path).await {
            Ok(()) => {}
            Err(BlobUploadError::TooLarge) => {
                record_blob_rejected(
                    conn,
                    &asset_id,
                    &digest.sha256,
                    digest.size,
                    limit_mb,
                    &file_name,
                )?;
                return Ok(AssetPushOutcome::SetAside);
            }
            Err(BlobUploadError::StorageFull) => {
                return Ok(AssetPushOutcome::StorageFull(digest.size));
            }
            Err(BlobUploadError::Failed(error)) => return Err(error),
        }
        let wire = asset_payload_to_wire(
            change.payload.take().unwrap_or(serde_json::Value::Null),
            &rel_path,
            &digest.sha256,
            digest.size,
        );
        change.payload = Some(wire);
        Ok(AssetPushOutcome::Ready)
    } else {
        // File missing: only safe to push if a prior upload is HEAD-confirmed.
        let cached: Option<(String, i64, i64)> = conn
            .query_row(
                "SELECT sha256, size, uploaded FROM sync_blob_index WHERE asset_id = ?1",
                [&asset_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .ok();
        let Some((sha256, size, uploaded)) = cached else {
            return Ok(AssetPushOutcome::Skip(
                "asset file missing and never hashed".to_string(),
            ));
        };
        if uploaded != 1 {
            return Ok(AssetPushOutcome::Skip(
                "asset file missing and blob not uploaded".to_string(),
            ));
        }
        // Confirm with HEAD (uploaded=1 is only trusted post-HEAD, DESIGN §6.3).
        if api.blob_head(token, &sha256).await? {
            let wire = asset_payload_to_wire(
                change.payload.take().unwrap_or(serde_json::Value::Null),
                &rel_path,
                &sha256,
                size,
            );
            change.payload = Some(wire);
            Ok(AssetPushOutcome::Ready)
        } else {
            // Server lost the blob and we have no local file to re-upload.
            reset_blob_uploaded(conn, &asset_id)?;
            Ok(AssetPushOutcome::Skip(
                "asset file missing and server blob gone (HEAD 404)".to_string(),
            ))
        }
    }
}

/// The cached `uploaded` flag for an asset (not HEAD-confirmed).
fn blob_marked_uploaded(conn: &Connection, asset_id: &str) -> bool {
    conn.query_row(
        "SELECT uploaded = 1 FROM sync_blob_index WHERE asset_id = ?1",
        [asset_id],
        |row| row.get(0),
    )
    .unwrap_or(false)
}

/// HEAD → PUT the blob for `digest` if the server does not already have it, then
/// mark `uploaded=1` (DESIGN §7). `uploaded=1` is always re-confirmed by the
/// HEAD here, so a server restore that dropped the blob triggers a fresh PUT.
/// A `413 blob_too_large` surfaces as [`BlobUploadError::TooLarge`] (permanent
/// for this file+limit: the caller sets it aside), a `507` as
/// [`BlobUploadError::StorageFull`]; everything else is
/// [`BlobUploadError::Failed`].
async fn ensure_blob_on_server<A: crate::sync::http::SyncApi>(
    api: &A,
    token: &str,
    conn: &Connection,
    asset_id: &str,
    digest: &BlobDigest,
    local_path: &Path,
) -> Result<(), BlobUploadError> {
    let exists = api
        .blob_head(token, &digest.sha256)
        .await
        .map_err(|error| BlobUploadError::Failed(error.into()))?;
    if !exists {
        let bytes = std::fs::read(local_path).map_err(|e| {
            let detail = format!("[sync] failed to read blob {}: {e}", local_path.display());
            BlobUploadError::Failed(detail.into())
        })?;
        api.blob_put(token, &digest.sha256, bytes)
            .await
            .map_err(|error| {
                if is_blob_too_large(&error) {
                    BlobUploadError::TooLarge
                } else if is_storage_full(&error) {
                    BlobUploadError::StorageFull
                } else {
                    BlobUploadError::Failed(error.into())
                }
            })?;
    }
    mark_blob_uploaded(conn, asset_id).map_err(|detail| BlobUploadError::Failed(detail.into()))?;
    Ok(())
}

/// A positive `i64` advertisement as an `Option` (`None` = unknown).
fn u64_to_i64_opt(value: i64) -> Option<i64> {
    (value > 0).then_some(value)
}

// ---------------------------------------------------------------------------
// Blob download (DESIGN §7, PROTOCOL "Blobs" — PULL direction, C3)
// ---------------------------------------------------------------------------

/// Max download attempts before a 404 is journaled `blob_missing` and the entry
/// is dropped from the queue (PROTOCOL: bounded retries on 404).
pub const MAX_BLOB_DOWNLOAD_RETRIES: i64 = 5;

/// A queued blob download read from `sync_pending_blobs`.
#[derive(Debug, Clone)]
pub struct PendingBlob {
    pub asset_id: String,
    pub sha256: String,
    pub rel_path: String,
    pub size: i64,
    pub retry_count: i64,
}

/// Reads all queued blob downloads ordered by fewest retries first (so a
/// perpetually-failing blob does not starve the rest).
pub fn read_pending_blobs(conn: &Connection) -> Result<Vec<PendingBlob>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT asset_id, sha256, rel_path, size, retry_count
             FROM sync_pending_blobs ORDER BY retry_count ASC, asset_id ASC",
        )
        .map_err(|e| format!("[sync] failed to prepare pending blobs read: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok(PendingBlob {
                asset_id: row.get(0)?,
                sha256: row.get(1)?,
                rel_path: row.get(2)?,
                size: row.get(3)?,
                retry_count: row.get(4)?,
            })
        })
        .map_err(|e| format!("[sync] failed to query pending blobs: {e}"))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| format!("[sync] failed to read pending blob: {e}"))?);
    }
    Ok(out)
}

fn delete_pending_blob(conn: &Connection, asset_id: &str) -> Result<(), String> {
    conn.execute(
        "DELETE FROM sync_pending_blobs WHERE asset_id = ?1",
        [asset_id],
    )
    .map(|_| ())
    .map_err(|e| format!("[sync] failed to delete pending blob {asset_id}: {e}"))
}

fn record_blob_failure(conn: &Connection, asset_id: &str, error: &str) -> Result<(), String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    conn.execute(
        "UPDATE sync_pending_blobs
         SET retry_count = retry_count + 1, last_error = ?2, last_attempt_at = ?3
         WHERE asset_id = ?1",
        rusqlite::params![asset_id, error, now],
    )
    .map(|_| ())
    .map_err(|e| format!("[sync] failed to record blob failure for {asset_id}: {e}"))
}

/// The error of a single blob download attempt — distinguishes a not-found (404,
/// retry-then-journal) from a mismatch (journal + keep queued) from a transport
/// error (keep queued).
#[derive(Debug)]
pub enum BlobDownloadError {
    /// Server returned 404 — the blob is not (yet) on the server.
    NotFound,
    /// Downloaded bytes did not match the declared sha256/size.
    HashMismatch(String),
    /// Transport / IO failure during the stream.
    Transport(String),
}

/// Streams one blob from the server into `{final}.part`, feeding a hasher and a
/// byte counter; aborts if the stream exceeds the declared `size`. On a verified
/// match it fsyncs and atomically renames to the final path (DESIGN §7). The
/// final path is `{app_data_dir}/{rel_path}` (rel_path already validated at apply
/// time). The temp file is always removed on any failure.
pub async fn download_blob<A: crate::sync::http::SyncApi>(
    api: &A,
    token: &str,
    blob: &PendingBlob,
    app_data_dir: &Path,
) -> Result<(), BlobDownloadError> {
    let final_path = blob_local_path(app_data_dir, &blob.rel_path);
    let temp_path = part_path(&final_path);

    // Ensure the parent directory exists (rel_path is validated to live under
    // assets/; ensure_within_dir already ran at apply time).
    if let Some(parent) = final_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| BlobDownloadError::Transport(format!("mkdir failed: {e}")))?;
    }

    let response = match api.blob_get(token, &blob.sha256).await {
        Ok(resp) => resp,
        Err(crate::sync::http::SyncError::Api { status: 404, .. }) => {
            return Err(BlobDownloadError::NotFound);
        }
        Err(other) => return Err(BlobDownloadError::Transport(other.to_string())),
    };

    let result = stream_to_temp(response, &temp_path, blob.size).await;
    let (sha256, total) = match result {
        Ok(pair) => pair,
        Err(err) => {
            let _ = std::fs::remove_file(&temp_path);
            return Err(err);
        }
    };

    if sha256 != blob.sha256 || total != blob.size {
        let _ = std::fs::remove_file(&temp_path);
        return Err(BlobDownloadError::HashMismatch(format!(
            "expected {}/{} got {}/{}",
            blob.sha256, blob.size, sha256, total
        )));
    }

    // fsync the temp file, then atomically rename into place.
    fsync_and_rename(&temp_path, &final_path)
        .map_err(|e| BlobDownloadError::Transport(format!("rename failed: {e}")))?;
    Ok(())
}

/// Streams a reqwest response body into `temp_path`, returning the streamed
/// content's `(sha256, byte_count)`. Aborts (error) when the stream exceeds
/// `declared_size` bytes (PROTOCOL: abort over declared size).
async fn stream_to_temp(
    response: reqwest::Response,
    temp_path: &Path,
    declared_size: i64,
) -> Result<(String, i64), BlobDownloadError> {
    let mut file = std::fs::File::create(temp_path)
        .map_err(|e| BlobDownloadError::Transport(format!("create temp failed: {e}")))?;
    let mut hasher = Sha256::new();
    let mut total: i64 = 0;
    let mut response = response;
    loop {
        let chunk = response
            .chunk()
            .await
            .map_err(|e| BlobDownloadError::Transport(format!("stream read failed: {e}")))?;
        let Some(chunk) = chunk else { break };
        total += chunk.len() as i64;
        if total > declared_size {
            return Err(BlobDownloadError::HashMismatch(format!(
                "stream exceeded declared size {declared_size}"
            )));
        }
        hasher.update(&chunk);
        file.write_all(&chunk)
            .map_err(|e| BlobDownloadError::Transport(format!("temp write failed: {e}")))?;
    }
    Ok((hex_lower(&hasher.finalize()), total))
}

/// fsyncs `temp` and renames it to `final_path`. On Windows a rename over an
/// existing file fails, so the destination is removed first (a successful verify
/// means the bytes are identical anyway).
fn fsync_and_rename(temp: &Path, final_path: &Path) -> std::io::Result<()> {
    {
        let file = std::fs::OpenOptions::new().write(true).open(temp)?;
        file.sync_all()?;
    }
    if final_path.exists() {
        let _ = std::fs::remove_file(final_path);
    }
    std::fs::rename(temp, final_path)
}

/// The local absolute path for a blob from its validated `rel_path`.
fn blob_local_path(app_data_dir: &Path, rel_path: &str) -> PathBuf {
    let mut path = app_data_dir.to_path_buf();
    for component in rel_path.split('/') {
        path.push(component);
    }
    path
}

/// The `.part` temp companion of a final blob path.
fn part_path(final_path: &Path) -> PathBuf {
    let mut os = final_path.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}

/// Drains the `sync_pending_blobs` queue once (DESIGN §7, PROTOCOL step 7). For
/// each queued blob: download → verify → rename. Successes are removed from the
/// queue. A `HashMismatch` journals `blob_hash_mismatch` and keeps the entry
/// queued with bumped backoff. A `NotFound` bumps the retry count and, once
/// `MAX_BLOB_DOWNLOAD_RETRIES` is reached, journals `blob_missing` and drops it.
/// Transport errors keep the entry queued (transient). Returns the number of
/// blobs successfully downloaded.
pub async fn drain_pending_blobs<A: crate::sync::http::SyncApi>(
    api: &A,
    token: &str,
    conn: &Connection,
    app_data_dir: &Path,
) -> Result<usize, String> {
    let pending = read_pending_blobs(conn)?;
    let mut downloaded = 0usize;
    for blob in pending {
        match download_blob(api, token, &blob, app_data_dir).await {
            Ok(()) => {
                delete_pending_blob(conn, &blob.asset_id)?;
                confirm_downloaded(conn, &blob, app_data_dir)?;
                downloaded += 1;
            }
            // The account freed its library and no device sent the row again yet:
            // the file waits, it is not an error.
            Err(BlobDownloadError::NotFound)
                if crate::sync::push::base_seq(conn, "assets", &blob.asset_id)? == 0 =>
            {
                record_blob_failure(conn, &blob.asset_id, "not_found")?;
            }
            Err(BlobDownloadError::NotFound) => {
                if blob.retry_count + 1 >= MAX_BLOB_DOWNLOAD_RETRIES {
                    journal_blob_conflict(
                        conn,
                        &blob.asset_id,
                        "blob_missing",
                        "server returned 404 after bounded retries",
                    )?;
                    delete_pending_blob(conn, &blob.asset_id)?;
                } else {
                    record_blob_failure(conn, &blob.asset_id, "not_found")?;
                }
            }
            Err(BlobDownloadError::HashMismatch(detail)) => {
                journal_blob_conflict(conn, &blob.asset_id, "blob_hash_mismatch", &detail)?;
                record_blob_failure(conn, &blob.asset_id, &detail)?;
            }
            Err(BlobDownloadError::Transport(detail)) => {
                record_blob_failure(conn, &blob.asset_id, &detail)?;
            }
        }
    }
    Ok(downloaded)
}

/// A file that just came from the server needs no upload check.
fn confirm_downloaded(
    conn: &Connection,
    blob: &PendingBlob,
    app_data_dir: &Path,
) -> Result<(), String> {
    let path = blob_local_path(app_data_dir, &blob.rel_path);
    let meta = std::fs::metadata(&path)
        .map_err(|e| format!("[sync] failed to stat blob {}: {e}", path.display()))?;
    conn.execute(
        "INSERT INTO sync_blob_index(asset_id, sha256, size, file_mtime_ms, uploaded)
         VALUES (?1, ?2, ?3, ?4, 1)
         ON CONFLICT(asset_id) DO UPDATE SET
           sha256 = excluded.sha256, size = excluded.size,
           file_mtime_ms = excluded.file_mtime_ms, uploaded = 1",
        rusqlite::params![blob.asset_id, blob.sha256, blob.size, file_mtime_ms(&meta)],
    )
    .map(|_| ())
    .map_err(|e| format!("[sync] failed to confirm blob {}: {e}", blob.asset_id))
}

/// Journals a blob conflict (`blob_missing` / `blob_hash_mismatch`) for the
/// status UI (DESIGN §6 schema). Idempotent per `(asset_id, reason)`.
fn journal_blob_conflict(
    conn: &Connection,
    asset_id: &str,
    reason: &str,
    detail: &str,
) -> Result<(), String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let conflict_id = format!("{reason}-assets-{asset_id}");
    conn.execute(
        "INSERT INTO sync_conflicts(id, table_name, row_id, reason, loser_payload, winner_summary, created_at, acknowledged)
         VALUES (?1, 'assets', ?2, ?3, NULL, ?4, ?5, 0)
         ON CONFLICT(id) DO UPDATE SET winner_summary = excluded.winner_summary, created_at = excluded.created_at",
        rusqlite::params![conflict_id, asset_id, reason, detail, now],
    )
    .map(|_| ())
    .map_err(|e| format!("[sync] failed to journal {reason}: {e}"))
}

/// Removes orphaned `*.part` temp files under `{app_data_dir}/assets/` left by an
/// interrupted download (DESIGN §7 — `*.part` huérfanos se borran al arrancar).
/// Walks the assets subtree; best-effort (IO errors are ignored per file).
///
/// Only files last modified before `older_than` are removed: the sweep runs
/// beside the sync engine, and a `.part` written after the app started belongs
/// to a download still in progress.
pub fn cleanup_orphan_parts(app_data_dir: &Path, older_than: SystemTime) -> Result<usize, String> {
    let assets_dir = app_data_dir.join("assets");
    if !assets_dir.exists() {
        return Ok(0);
    }
    let mut removed = 0usize;
    let mut stack = vec![assets_dir];
    while let Some(dir) = stack.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            // The listing already carries the type: no extra stat per entry,
            // which is what made this walk slow on a large archive.
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if file_type.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|e| e.to_str()) == Some("part")
                && entry
                    .metadata()
                    .and_then(|meta| meta.modified())
                    .is_ok_and(|modified| modified < older_than)
                && std::fs::remove_file(&path).is_ok()
            {
                removed += 1;
            }
        }
    }
    Ok(removed)
}

/// Runs [`cleanup_orphan_parts`] on its own thread, so startup never waits for
/// the walk over `assets/`. The cutoff is taken here, before the sync engine
/// can start a download.
pub fn spawn_orphan_part_cleanup(app_data_dir: PathBuf) {
    let started = SystemTime::now();
    let spawned = std::thread::Builder::new()
        .name("orphan-part-cleanup".to_string())
        .spawn(move || match cleanup_orphan_parts(&app_data_dir, started) {
            Ok(0) => {}
            Ok(removed) => log::info!(target: "sync", "cleaned {removed} orphan .part file(s)"),
            Err(error) => log::warn!(target: "sync", "orphan .part cleanup failed: {error}"),
        });
    if let Err(error) = spawned {
        log::warn!(target: "sync", "orphan .part cleanup could not start: {error}");
    }
}

/// Resets `uploaded=0` for every asset the local device OWNS (i.e. has a row in
/// `sync_blob_index`), forcing a re-HEAD / re-PUT on the next push (DESIGN §7).
/// Backing the `sync_reverify_blobs` command — HEAD answers from the filesystem,
/// so this repopulates a restored server. Returns the number of rows reset.
pub fn reverify_all_blobs(conn: &Connection) -> Result<usize, String> {
    conn.execute("UPDATE sync_blob_index SET uploaded = 0", [])
        .map_err(|e| format!("[sync] failed to reverify blobs: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::http::{HealthLimits, SyncError};
    use crate::sync::test_support::new_synced_test_db;
    use std::path::PathBuf;
    use std::time::Duration;

    fn app_dir() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(r"C:\Users\ana\AppData\Roaming\com.entropia.lite")
        } else {
            PathBuf::from("/home/ana/.local/share/com.entropia.lite")
        }
    }

    fn abs(rel: &str) -> String {
        let mut p = app_dir().to_string_lossy().to_string();
        if cfg!(windows) {
            p.push('\\');
            p.push_str(&rel.replace('/', "\\"));
        } else {
            p.push('/');
            p.push_str(rel);
        }
        p
    }

    #[test]
    fn derive_rel_path_strips_prefix_and_normalizes() {
        let p = abs("assets/col-1/item-1/uuid_foto.png");
        let rel = derive_rel_path(&p, &app_dir()).expect("derive");
        assert_eq!(rel, "assets/col-1/item-1/uuid_foto.png");
    }

    #[test]
    fn derive_rel_path_handles_unicode_names() {
        let p = abs("assets/col-1/item-1/uuid_documentó_ñ.png");
        let rel = derive_rel_path(&p, &app_dir()).expect("derive");
        assert_eq!(rel, "assets/col-1/item-1/uuid_documentó_ñ.png");
    }

    #[test]
    fn derive_rel_path_rejects_outside_app_data() {
        let outside = if cfg!(windows) {
            r"D:\elsewhere\assets\x.png"
        } else {
            "/tmp/elsewhere/assets/x.png"
        };
        assert_eq!(
            derive_rel_path(outside, &app_dir()),
            Err(RelPathError::OutsideAppData)
        );
    }

    #[test]
    fn derive_rel_path_rejects_non_assets_subtree() {
        // Inside the app dir but not under assets/ (e.g. logs/).
        let p = abs("logs/entropia.log");
        assert_eq!(
            derive_rel_path(&p, &app_dir()),
            Err(RelPathError::NotUnderAssets)
        );
    }

    #[test]
    fn derive_rel_path_rejects_empty() {
        assert_eq!(derive_rel_path("", &app_dir()), Err(RelPathError::Empty));
        assert_eq!(derive_rel_path("   ", &app_dir()), Err(RelPathError::Empty));
    }

    #[test]
    fn resolving_first_derives_the_same_rel_path_from_either_stored_shape() {
        // What `prepare_asset_push` now does: resolve the stored value, then
        // derive. A row still holding an absolute path and a row already
        // migrated to a relative key must push the same wire `rel_path`.
        let dir = app_dir();
        let absolute = dir.join("assets").join("col-1").join("photo.jpg");
        let from_absolute =
            crate::path_utils::resolve_asset_path(&absolute.to_string_lossy(), &dir);
        let from_relative = crate::path_utils::resolve_asset_path("assets/col-1/photo.jpg", &dir);

        assert_eq!(
            derive_rel_path(&from_absolute.to_string_lossy(), &dir).expect("absolute"),
            derive_rel_path(&from_relative.to_string_lossy(), &dir).expect("relative")
        );
    }

    #[test]
    fn hash_file_matches_known_sha256() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("blob.bin");
        std::fs::write(&file, b"hello").expect("write");
        let (sha, size) = hash_file(&file).expect("hash");
        // sha256("hello")
        assert_eq!(
            sha,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
        assert_eq!(size, 5);
    }

    #[test]
    fn resolve_blob_digest_uses_cache_then_invalidates_on_mtime() {
        let conn = new_synced_test_db();
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("a.bin");
        std::fs::write(&file, b"hello").expect("write");

        // First call: cache miss → hashes and stores uploaded=0.
        let first = resolve_blob_digest(&conn, "asset-1", &file).expect("first");
        assert!(!first.from_cache);
        assert_eq!(
            first.sha256,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );

        // Pretend the blob got uploaded.
        mark_blob_uploaded(&conn, "asset-1").expect("mark uploaded");
        assert!(blob_uploaded(&conn, "asset-1").unwrap());

        // Second call without touching the file: cache HIT (mtime unchanged),
        // uploaded flag preserved.
        let second = resolve_blob_digest(&conn, "asset-1", &file).expect("second");
        assert!(second.from_cache, "unchanged mtime should hit cache");
        assert_eq!(second.sha256, first.sha256);
        assert!(
            blob_uploaded(&conn, "asset-1").unwrap(),
            "cache hit must not reset uploaded"
        );

        // Change the file content AND its mtime: cache must invalidate, re-hash,
        // and reset uploaded=0.
        std::thread::sleep(std::time::Duration::from_millis(15));
        std::fs::write(&file, b"world!!").expect("rewrite");
        // Force a newer mtime explicitly so the test is robust on coarse clocks.
        let new_mtime = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        filetime_set(&file, new_mtime);

        let third = resolve_blob_digest(&conn, "asset-1", &file).expect("third");
        assert!(!third.from_cache, "changed mtime must miss cache");
        assert_ne!(third.sha256, first.sha256, "content changed → new hash");
        assert!(
            !blob_uploaded(&conn, "asset-1").unwrap(),
            "re-hash must reset uploaded"
        );
    }

    /// Sets a file's mtime using only std (no `filetime` crate): re-open and use
    /// `set_modified` (stable since Rust 1.75 via `File::set_modified`).
    fn filetime_set(path: &Path, when: std::time::SystemTime) {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .expect("open for mtime");
        file.set_modified(when).expect("set mtime");
    }

    #[test]
    fn asset_payload_to_wire_omits_path_and_adds_integrity() {
        let payload = serde_json::json!({
            "id": "a1",
            "item_id": "i1",
            "path": "/abs/local/assets/c/i/x.png",
            "type": "image",
            "size": 0,
            "sort_index": 2,
            "created_at": 123
        });
        let wire = asset_payload_to_wire(payload, "assets/c/i/x.png", "deadbeef", 456);
        let obj = wire.as_object().expect("object");
        assert!(!obj.contains_key("path"), "absolute path must be omitted");
        assert_eq!(obj["rel_path"], "assets/c/i/x.png");
        assert_eq!(obj["sha256"], "deadbeef");
        assert_eq!(obj["size"], 456, "size reflects the real file size");
        // Untouched keys survive.
        assert_eq!(obj["id"], "a1");
        assert_eq!(obj["item_id"], "i1");
        assert_eq!(obj["type"], "image");
        assert_eq!(obj["sort_index"], 2);
    }

    #[test]
    fn reset_blob_uploaded_clears_flag() {
        let conn = new_synced_test_db();
        conn.execute(
            "INSERT INTO sync_blob_index(asset_id,sha256,size,file_mtime_ms,uploaded)
             VALUES('a1','h',1,1,1)",
            [],
        )
        .expect("seed");
        assert!(blob_uploaded(&conn, "a1").unwrap());
        reset_blob_uploaded(&conn, "a1").expect("reset");
        assert!(!blob_uploaded(&conn, "a1").unwrap());
    }

    // ---- blob download (C3) ----

    use crate::sync::test_support::MockSyncApi;

    /// sha256("hello") and its bytes, used across the download tests.
    const HELLO_SHA: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

    fn tmp_app_dir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("assets")).expect("assets dir");
        dir
    }

    fn enqueue(conn: &Connection, asset_id: &str, sha: &str, rel_path: &str, size: i64) {
        conn.execute(
            "INSERT INTO sync_pending_blobs(asset_id,sha256,rel_path,size) VALUES(?1,?2,?3,?4)",
            rusqlite::params![asset_id, sha, rel_path, size],
        )
        .expect("enqueue pending blob");
    }

    #[tokio::test]
    async fn drain_downloads_verified_blob_and_clears_queue() {
        let conn = new_synced_test_db();
        let dir = tmp_app_dir();
        let api = MockSyncApi::default();
        api.put_blob_bytes(HELLO_SHA, b"hello".to_vec());
        enqueue(&conn, "a1", HELLO_SHA, "assets/c1/i1/blob.bin", 5);

        let downloaded = drain_pending_blobs(&api, "tok", &conn, dir.path())
            .await
            .expect("drain");
        assert_eq!(downloaded, 1);

        // Final file present, verified, .part gone, queue empty.
        let final_path = dir.path().join("assets/c1/i1/blob.bin");
        assert!(final_path.exists(), "verified blob written");
        assert_eq!(std::fs::read(&final_path).unwrap(), b"hello");
        assert!(!part_path(&final_path).exists(), "temp removed");
        let queued: i64 = conn
            .query_row("SELECT COUNT(*) FROM sync_pending_blobs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(queued, 0);
    }

    #[tokio::test]
    async fn drain_rejects_wrong_bytes_no_final_file_journal_and_still_queued() {
        let conn = new_synced_test_db();
        let dir = tmp_app_dir();
        let api = MockSyncApi::default();
        // Server serves DIFFERENT bytes than the declared sha256.
        api.put_blob_bytes(HELLO_SHA, b"WRONG".to_vec());
        enqueue(&conn, "a1", HELLO_SHA, "assets/c1/i1/blob.bin", 5);

        let downloaded = drain_pending_blobs(&api, "tok", &conn, dir.path())
            .await
            .expect("drain");
        assert_eq!(downloaded, 0);

        let final_path = dir.path().join("assets/c1/i1/blob.bin");
        assert!(!final_path.exists(), "no final file on mismatch");
        assert!(!part_path(&final_path).exists(), "temp cleaned up");
        // Journaled blob_hash_mismatch, still queued with bumped retry.
        let mismatch: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_conflicts WHERE reason='blob_hash_mismatch' AND row_id='a1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(mismatch, 1);
        let (count, retry): (i64, i64) = conn
            .query_row(
                "SELECT COUNT(*), COALESCE(MAX(retry_count),0) FROM sync_pending_blobs WHERE asset_id='a1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(count, 1, "still queued");
        assert_eq!(retry, 1, "retry bumped");
    }

    #[tokio::test]
    async fn drain_aborts_oversize_stream_and_journals() {
        let conn = new_synced_test_db();
        let dir = tmp_app_dir();
        let api = MockSyncApi::default();
        // Declared size is smaller than the actual bytes → abort over declared.
        api.put_blob_bytes(HELLO_SHA, b"hello".to_vec());
        enqueue(&conn, "a1", HELLO_SHA, "assets/c1/i1/blob.bin", 2);

        let downloaded = drain_pending_blobs(&api, "tok", &conn, dir.path())
            .await
            .expect("drain");
        assert_eq!(downloaded, 0);
        let final_path = dir.path().join("assets/c1/i1/blob.bin");
        assert!(!final_path.exists());
        assert!(!part_path(&final_path).exists());
        assert_eq!(
            conn.query_row(
                "SELECT COUNT(*) FROM sync_conflicts WHERE reason='blob_hash_mismatch' AND row_id='a1'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap(),
            1
        );
    }

    #[tokio::test]
    async fn drain_404_journals_blob_missing_after_bounded_retries() {
        let conn = new_synced_test_db();
        let dir = tmp_app_dir();
        let api = MockSyncApi::default();
        // No bytes stored → blob_get returns 404. Pre-set retry to the threshold-1
        // so a single drain crosses MAX_BLOB_DOWNLOAD_RETRIES.
        enqueue(&conn, "a1", HELLO_SHA, "assets/c1/i1/blob.bin", 5);
        conn.execute(
            "UPDATE sync_pending_blobs SET retry_count = ?1 WHERE asset_id='a1'",
            [MAX_BLOB_DOWNLOAD_RETRIES - 1],
        )
        .unwrap();
        // The pull that queued it recorded the row's version.
        conn.execute(
            "INSERT INTO sync_row_versions(table_name,row_id,server_seq) VALUES('assets','a1',1)",
            [],
        )
        .unwrap();

        let downloaded = drain_pending_blobs(&api, "tok", &conn, dir.path())
            .await
            .expect("drain");
        assert_eq!(downloaded, 0);
        // Journaled blob_missing and removed from the queue.
        assert_eq!(
            conn.query_row(
                "SELECT COUNT(*) FROM sync_conflicts WHERE reason='blob_missing' AND row_id='a1'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap(),
            1
        );
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM sync_pending_blobs", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0,
            "dropped after bounded retries"
        );
    }

    #[tokio::test]
    async fn drain_404_keeps_queued_below_retry_threshold() {
        let conn = new_synced_test_db();
        let dir = tmp_app_dir();
        let api = MockSyncApi::default();
        enqueue(&conn, "a1", HELLO_SHA, "assets/c1/i1/blob.bin", 5);

        drain_pending_blobs(&api, "tok", &conn, dir.path())
            .await
            .expect("drain");
        let (count, retry): (i64, i64) = conn
            .query_row(
                "SELECT COUNT(*), COALESCE(MAX(retry_count),0) FROM sync_pending_blobs",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(count, 1, "still queued below threshold");
        assert_eq!(retry, 1);
    }

    #[test]
    fn cleanup_orphan_parts_removes_only_part_files() {
        let dir = tmp_app_dir();
        let nested = dir.path().join("assets/c1/i1");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("good.png"), b"keep").unwrap();
        std::fs::write(nested.join("good.png.part"), b"junk").unwrap();
        std::fs::write(nested.join("other.bin.part"), b"junk").unwrap();

        let later = SystemTime::now() + Duration::from_secs(60);
        let removed = cleanup_orphan_parts(dir.path(), later).expect("cleanup");
        assert_eq!(removed, 2, "two .part files removed");
        assert!(nested.join("good.png").exists(), "real file kept");
        assert!(!nested.join("good.png.part").exists());
        assert!(!nested.join("other.bin.part").exists());
    }

    #[test]
    fn cleanup_orphan_parts_keeps_a_download_started_after_the_cutoff() {
        // The sweep runs beside the sync engine: a `.part` written after the
        // app started belongs to a live download and must survive.
        let dir = tmp_app_dir();
        let nested = dir.path().join("assets/c1/i1");
        std::fs::create_dir_all(&nested).unwrap();
        let cutoff = SystemTime::now();
        let stale = nested.join("stale.png.part");
        std::fs::write(&stale, b"junk").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&stale)
            .unwrap()
            .set_modified(cutoff - Duration::from_secs(3600))
            .unwrap();
        let live = nested.join("live.png.part");
        std::fs::write(&live, b"half").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&live)
            .unwrap()
            .set_modified(cutoff + Duration::from_secs(5))
            .unwrap();

        let removed = cleanup_orphan_parts(dir.path(), cutoff).expect("cleanup");
        assert_eq!(removed, 1);
        assert!(!stale.exists(), "a .part older than the start is an orphan");
        assert!(live.exists(), "a download in progress is never touched");
    }

    #[test]
    fn reverify_all_blobs_resets_uploaded_flags() {
        let conn = new_synced_test_db();
        conn.execute_batch(
            "INSERT INTO sync_blob_index(asset_id,sha256,size,file_mtime_ms,uploaded) VALUES('a1','h1',1,1,1);
             INSERT INTO sync_blob_index(asset_id,sha256,size,file_mtime_ms,uploaded) VALUES('a2','h2',1,1,1);",
        )
        .unwrap();
        let reset = reverify_all_blobs(&conn).expect("reverify");
        assert_eq!(reset, 2);
        let any_uploaded: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_blob_index WHERE uploaded=1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(any_uploaded, 0, "all flags reset, hashes retained");
    }

    // ---- oversized blob set-aside (S1-S3) ----

    fn api_too_large() -> SyncError {
        SyncError::Api {
            status: 413,
            code: "blob_too_large".to_string(),
            message: "el blob supera el tamaño máximo permitido".to_string(),
        }
    }

    #[test]
    fn blob_too_large_matches_only_the_stable_413_rejection() {
        assert!(is_blob_too_large(&api_too_large()));
        // Another 413 (push batch too big) keeps its existing handling.
        assert!(!is_blob_too_large(&SyncError::Api {
            status: 413,
            code: "payload_too_large".to_string(),
            message: "batch too large".to_string(),
        }));
        assert!(!is_blob_too_large(&SyncError::Network("down".to_string())));
    }

    #[test]
    fn advertised_blob_bytes_converts_mb_and_fails_closed() {
        assert_eq!(
            advertised_blob_bytes(&HealthLimits {
                max_push_bytes: 1,
                max_blob_mb: 200
            }),
            Some(200 * 1024 * 1024)
        );
        // Zero, negative or overflowing advertisements are unknown, never a cap.
        for max_blob_mb in [0, -1, i64::MIN, i64::MAX] {
            assert_eq!(
                advertised_blob_bytes(&HealthLimits {
                    max_push_bytes: 1,
                    max_blob_mb
                }),
                None,
                "max_blob_mb={max_blob_mb} must be unknown"
            );
        }
    }

    #[test]
    fn rejected_blob_roundtrip_and_clear() {
        let conn = new_synced_test_db();
        assert_eq!(blob_rejected(&conn, "a1").expect("read"), None);
        record_blob_rejected(&conn, "a1", "abc", 261_000_000, Some(200), "huge.pdf")
            .expect("record");
        let stored = blob_rejected(&conn, "a1").expect("read").expect("stored");
        assert_eq!(stored.sha256, "abc");
        assert_eq!(stored.size, 261_000_000);
        assert_eq!(stored.limit_mb, Some(200));
        assert_eq!(stored.file_name, "huge.pdf");
        // Re-recording refreshes the row instead of duplicating it.
        record_blob_rejected(&conn, "a1", "def", 262_000_000, Some(200), "huge.pdf")
            .expect("re-record");
        let stored = blob_rejected(&conn, "a1").expect("read").expect("stored");
        assert_eq!(stored.sha256, "def");
        clear_blob_rejected(&conn, "a1").expect("clear");
        assert_eq!(blob_rejected(&conn, "a1").expect("read"), None);
    }

    #[test]
    fn recording_a_rejection_journals_a_blob_too_large_conflict() {
        let conn = new_synced_test_db();
        record_blob_rejected(&conn, "a1", "abc", 261_000_000, Some(200), "huge.pdf")
            .expect("record");
        let (reason, summary): (String, String) = conn
            .query_row(
                "SELECT reason, winner_summary FROM sync_conflicts WHERE id = 'blob_too_large-assets-a1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("conflict journaled");
        assert_eq!(reason, "blob_too_large");
        assert!(
            summary.contains("huge.pdf") && summary.contains("200"),
            "the journal names the file and the server limit, got: {summary}"
        );
        // Clearing the set-aside resolves its conflict too: no stale badge.
        clear_blob_rejected(&conn, "a1").expect("clear");
        let left: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_conflicts WHERE id = 'blob_too_large-assets-a1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(left, 0, "resolving the file clears its conflict");
    }
}
