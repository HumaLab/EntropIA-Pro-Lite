//! Remaining sync Tauri commands (DESIGN §11). The status/control surface the
//! Settings card binds to: status snapshot, manual sync, auto-sync toggle, device
//! management, conflict journal, usage, and account deletion. None of these touch
//! `app_settings`/`SETTINGS_KEYS` — sync config lives ONLY in `sync_meta` + the
//! keyring (DESIGN §11).
//!
//! Every command that talks to the server reads the device token from the keyring
//! (NEVER logged, DESIGN §8) and builds an [`HttpSyncApi`] from the persisted
//! `server_url` (TLS re-validated). Long-running / blocking SQLite work runs on
//! the blocking pool with the engine's own-connection discipline (never `ui_conn`).

use rusqlite::Connection;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::db::state::AppDbState;
use crate::sync::apply::known_version;
use crate::sync::engine::{engine_snapshot, read_schema_tag, SyncEngine, SyncRequest, SyncStatus};
use crate::sync::http::{
    DeleteAccountRequest, DeviceInfo, FreedLibrary, HttpSyncApi, NotificationItem, PlanCatalogItem,
    PlanChangeRequestResponse, SyncApi, UsageResponse, WritingShare,
};
use crate::sync::open_sync_connection;
use crate::sync::research_capture::RECEIVE_PREFIX;
use crate::sync::session::{
    clear_sync_state, delete_token, meta_get, meta_get_i64, meta_set, read_token,
    LIBRARY_PULL_OPEN_KEY,
};

const LOG_SOURCE: &str = "sync";

/// Reads the persisted `server_url` and the keyring token, erroring when either is
/// missing (the user is not logged in). The token is never logged.
async fn session_creds(db_path: std::path::PathBuf) -> Result<(String, String), String> {
    crate::dev_profile::require_sync()?;
    let url = tokio::task::spawn_blocking(move || -> Result<Option<String>, String> {
        let conn = open_sync_connection(&db_path)?;
        meta_get(&conn, "server_url")
    })
    .await
    .map_err(|e| format!("[sync] creds read task failed: {e}"))??
    .ok_or_else(|| "No hay una sesión de sync configurada".to_string())?;

    let token = tokio::task::spawn_blocking(read_token)
        .await
        .map_err(|e| format!("[sync] token read task failed: {e}"))??
        .ok_or_else(|| "No hay token de dispositivo".to_string())?;

    Ok((url, token))
}

// ---------------------------------------------------------------------------
// Status + manual sync + auto-sync toggle
// ---------------------------------------------------------------------------

/// Returns the current sync status snapshot for UI bootstrap (DESIGN §11). Reads
/// the engine's last-published status when available, else derives one from the DB.
#[tauri::command]
pub async fn sync_status(
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<SyncStatus, String> {
    let db_path = db.db_path.clone();
    let handle = app_handle.clone();
    tokio::task::spawn_blocking(move || engine_snapshot(&handle, &db_path))
        .await
        .map_err(|e| format!("[sync] status task failed: {e}"))
}

/// Triggers a manual sync run (DESIGN §3.1). Returns the current status
/// immediately; the engine coalesces concurrent requests into at most one pending
/// run. A no-op (returns the current snapshot) when the engine is not running.
#[tauri::command]
pub async fn sync_now(
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<SyncStatus, String> {
    crate::dev_profile::require_sync()?;
    if let Some(engine) = app_handle.try_state::<SyncEngine>() {
        engine.request(SyncRequest::SyncNow);
    }
    let db_path = db.db_path.clone();
    let handle = app_handle.clone();
    tokio::task::spawn_blocking(move || engine_snapshot(&handle, &db_path))
        .await
        .map_err(|e| format!("[sync] sync_now task failed: {e}"))
}

/// Triggers a full reconciliation resync (DESIGN §4.9): the engine resets the
/// local pull cursor + row-versions on its own connection, then runs a cycle as
/// soon as possible, like `sync_now`. Repairs a device whose bookkeeping claims
/// rows an archive restored/replaced from an older copy no longer matches.
/// Unpushed local edits are preserved (apply is skip-if-dirty). Returns the
/// current status immediately, same as `sync_now`.
#[tauri::command]
pub async fn sync_full_resync(
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<SyncStatus, String> {
    crate::dev_profile::require_sync()?;
    if let Some(engine) = app_handle.try_state::<SyncEngine>() {
        engine.request(SyncRequest::FullResync);
    }
    let db_path = db.db_path.clone();
    let handle = app_handle.clone();
    tokio::task::spawn_blocking(move || engine_snapshot(&handle, &db_path))
        .await
        .map_err(|e| format!("[sync] full_resync task failed: {e}"))
}

/// The auto-sync toggle and interval as stored, defaults included, so the
/// Settings card and Escritura show what the engine will actually do.
#[derive(serde::Serialize)]
pub struct AutoSync {
    pub enabled: bool,
    pub interval_min: u64,
}

#[tauri::command]
pub async fn sync_get_auto(db: State<'_, AppDbState>) -> Result<AutoSync, String> {
    crate::dev_profile::require_sync()?;
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || -> Result<AutoSync, String> {
        let conn = open_sync_connection(&db_path)?;
        Ok(AutoSync {
            enabled: super::engine::auto_enabled(&conn),
            interval_min: super::engine::auto_interval(&conn).as_secs() / 60,
        })
    })
    .await
    .map_err(|e| format!("[sync] get_auto task failed: {e}"))?
}

/// Sets the auto-sync toggle + interval (DESIGN §11). Persists to `sync_meta`
/// (`auto_sync_enabled`, `auto_sync_interval_min`) and nudges the engine so the
/// new cadence applies. `interval_min` is clamped to ≥ 1.
#[tauri::command]
pub async fn sync_set_auto(
    enabled: bool,
    interval_min: i64,
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<(), String> {
    crate::dev_profile::require_sync()?;
    let db_path = db.db_path.clone();
    let interval = interval_min.max(1);
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let conn = open_sync_connection(&db_path)?;
        meta_set(&conn, "auto_sync_enabled", if enabled { "1" } else { "0" })?;
        meta_set(&conn, "auto_sync_interval_min", &interval.to_string())?;
        Ok(())
    })
    .await
    .map_err(|e| format!("[sync] set_auto task failed: {e}"))??;

    // Poke the engine so an enable takes effect without waiting for the ticker.
    if enabled {
        if let Some(engine) = app_handle.try_state::<SyncEngine>() {
            engine.request(SyncRequest::Tick);
        }
    }
    crate::app_logs::info(
        &app_handle,
        LOG_SOURCE,
        format!(
            "Auto-sync {} (cada {interval} min)",
            if enabled { "activado" } else { "desactivado" }
        ),
    );
    Ok(())
}

/// What the account syncs, as this device last saw it: `writings` (the default)
/// or `all`.
#[tauri::command]
pub async fn sync_get_scope(db: State<'_, AppDbState>) -> Result<String, String> {
    crate::dev_profile::require_sync()?;
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || Ok(scope(&open_sync_connection(&db_path)?).to_string()))
        .await
        .map_err(|e| format!("[sync] get_scope task failed: {e}"))?
}

/// Changes what the account syncs, on every device: this one with the sync it
/// requests here when auto-sync is on, the others on their next one.
#[tauri::command]
pub async fn sync_set_scope(
    scope: String,
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<(), String> {
    let (url, token) = session_creds(db.db_path.clone()).await?;
    let api = HttpSyncApi::new(&url).map_err(String::from)?;
    if scope == "all" {
        let data_dir = crate::path_utils::data_dir(&app_handle)?;
        super::space::require_room(&api, &token, db.db_path.clone(), data_dir).await?;
    }
    if change_scope(&api, &token, db.db_path.clone(), &scope).await? {
        if let Some(engine) = app_handle.try_state::<SyncEngine>() {
            engine.request(SyncRequest::SyncNow);
        }
    }
    crate::app_logs::info(
        &app_handle,
        LOG_SOURCE,
        format!("Alcance de la sincronización: {scope}"),
    );
    Ok(())
}

/// How much each choice would upload from this device, and whether it fits.
#[tauri::command]
pub async fn sync_check_space(
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<super::space::SpaceCheck, String> {
    let (url, token) = session_creds(db.db_path.clone()).await?;
    let api = HttpSyncApi::new(&url).map_err(String::from)?;
    let data_dir = crate::path_utils::data_dir(&app_handle)?;
    super::space::check_space(&api, &token, db.db_path.clone(), data_dir).await
}

fn scope(conn: &Connection) -> &'static str {
    if super::engine::writings_only(conn) {
        "writings"
    } else {
        "all"
    }
}

/// Changes the scope on the server and, only once it accepted, in this device's
/// copy. A server without the endpoint (404) leaves the choice on this device.
/// Returns whether auto-sync is on.
async fn change_scope<A: SyncApi>(
    api: &A,
    token: &str,
    db_path: std::path::PathBuf,
    scope: &str,
) -> Result<bool, String> {
    if !matches!(scope, "writings" | "all") {
        return Err(format!("[sync] unknown sync scope {scope:?}"));
    }
    match api.put_sync_scope(token, scope).await {
        Err(error) if error.status() != Some(404) => return Err(error.into()),
        _ => {}
    }
    let scope = scope.to_string();
    tokio::task::spawn_blocking(move || -> Result<bool, String> {
        let conn = open_sync_connection(&db_path)?;
        meta_set(&conn, "sync_scope", &scope)?;
        Ok(super::engine::auto_enabled(&conn))
    })
    .await
    .map_err(|e| format!("[sync] set_scope task failed: {e}"))?
}

// ---------------------------------------------------------------------------
// Devices
// ---------------------------------------------------------------------------

/// Lists the account's devices (PROTOCOL `GET /v1/devices`).
#[tauri::command]
pub async fn sync_list_devices(db: State<'_, AppDbState>) -> Result<Vec<DeviceInfo>, String> {
    let (url, token) = session_creds(db.db_path.clone()).await?;
    let api = HttpSyncApi::new(&url).map_err(String::from)?;
    let response = api.devices(&token).await.map_err(String::from)?;
    Ok(response.devices)
}

/// Revokes another device by id (PROTOCOL `DELETE /v1/devices/{id}`). A device
/// cannot revoke itself here — the UI uses `sync_logout` for that.
#[tauri::command]
pub async fn sync_revoke_device(
    device_id: String,
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<(), String> {
    let (url, token) = session_creds(db.db_path.clone()).await?;
    let api = HttpSyncApi::new(&url).map_err(String::from)?;
    api.revoke(&token, &device_id).await.map_err(String::from)?;
    crate::app_logs::info(&app_handle, LOG_SOURCE, "Dispositivo revocado");
    Ok(())
}

// ---------------------------------------------------------------------------
// Conflicts journal
// ---------------------------------------------------------------------------

/// One conflict journal entry surfaced to the UI (DESIGN §6 schema).
#[derive(Debug, Clone, Serialize)]
pub struct ConflictEntry {
    pub id: String,
    pub table_name: String,
    pub row_id: String,
    pub reason: String,
    pub loser_payload: Option<String>,
    pub winner_summary: Option<String>,
    pub created_at: i64,
    pub acknowledged: bool,
}

/// Lists conflict journal entries newest-first, paginated (DESIGN §11). `limit` is
/// clamped to a sane window; `offset` paginates. Returns unacknowledged + ack'd
/// (the UI filters); newest first by `created_at`.
#[tauri::command]
pub async fn sync_list_conflicts(
    limit: Option<i64>,
    offset: Option<i64>,
    db: State<'_, AppDbState>,
) -> Result<Vec<ConflictEntry>, String> {
    let db_path = db.db_path.clone();
    let limit = limit.unwrap_or(50).clamp(1, 500);
    let offset = offset.unwrap_or(0).max(0);
    tokio::task::spawn_blocking(move || -> Result<Vec<ConflictEntry>, String> {
        let conn = open_sync_connection(&db_path)?;
        let mut stmt = conn
            .prepare(
                "SELECT id, table_name, row_id, reason, loser_payload, winner_summary,
                        created_at, acknowledged
                 FROM sync_conflicts
                 ORDER BY created_at DESC, id DESC
                 LIMIT ?1 OFFSET ?2",
            )
            .map_err(|e| format!("[sync] failed to prepare conflicts query: {e}"))?;
        let rows = stmt
            .query_map(rusqlite::params![limit, offset], |row| {
                Ok(ConflictEntry {
                    id: row.get(0)?,
                    table_name: row.get(1)?,
                    row_id: row.get(2)?,
                    reason: row.get(3)?,
                    loser_payload: row.get(4)?,
                    winner_summary: row.get(5)?,
                    created_at: row.get(6)?,
                    acknowledged: row.get::<_, i64>(7)? != 0,
                })
            })
            .map_err(|e| format!("[sync] failed to query conflicts: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("[sync] failed to read conflict: {e}"))?);
        }
        Ok(out)
    })
    .await
    .map_err(|e| format!("[sync] list_conflicts task failed: {e}"))?
}

/// Acknowledges a conflict by id (DESIGN §11): sets `acknowledged=1` so it drops
/// out of the unacknowledged count surfaced in the status event.
#[tauri::command]
pub async fn sync_ack_conflict(
    conflict_id: String,
    db: State<'_, AppDbState>,
) -> Result<(), String> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let conn = open_sync_connection(&db_path)?;
        conn.execute(
            "UPDATE sync_conflicts SET acknowledged = 1 WHERE id = ?1",
            [&conflict_id],
        )
        .map(|_| ())
        .map_err(|e| format!("[sync] failed to ack conflict {conflict_id}: {e}"))
    })
    .await
    .map_err(|e| format!("[sync] ack_conflict task failed: {e}"))?
}

/// Marks every unacknowledged conflict as seen in one statement, so the card's
/// "Marcar vistos" action is not limited to the page of entries it happened to
/// have loaded (DESIGN §11). Returns the number of rows changed.
fn acknowledge_all_conflicts(conn: &Connection) -> Result<usize, String> {
    conn.execute(
        "UPDATE sync_conflicts SET acknowledged = 1 WHERE acknowledged = 0",
        [],
    )
    .map_err(|e| format!("[sync] failed to ack all conflicts: {e}"))
}

/// Acknowledges every unacknowledged conflict (DESIGN §11), independent of how
/// many pages of the journal the UI has loaded.
#[tauri::command]
pub async fn sync_ack_all_conflicts(db: State<'_, AppDbState>) -> Result<usize, String> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || -> Result<usize, String> {
        let conn = open_sync_connection(&db_path)?;
        acknowledge_all_conflicts(&conn)
    })
    .await
    .map_err(|e| format!("[sync] ack_all_conflicts task failed: {e}"))?
}

// ---------------------------------------------------------------------------
// Usage + account deletion
// ---------------------------------------------------------------------------

/// Returns the account's storage usage (PROTOCOL `GET /v1/usage`).
#[tauri::command]
pub async fn sync_get_usage(db: State<'_, AppDbState>) -> Result<UsageResponse, String> {
    let (url, token) = session_creds(db.db_path.clone()).await?;
    let api = HttpSyncApi::new(&url).map_err(String::from)?;
    api.usage(&token).await.map_err(String::from)
}

// ---------------------------------------------------------------------------
// Plans + plan-change request + notifications (NOTIFICATIONS.md)
// ---------------------------------------------------------------------------

/// Lists the plan catalog (PROTOCOL `GET /v1/plans`). Powers the upgrade modal's
/// `<select>`; ordered ascending by price/quota by the server. No subscription
/// gating: an expired/suspended account still sees the catalog.
#[tauri::command]
pub async fn sync_list_plans(db: State<'_, AppDbState>) -> Result<Vec<PlanCatalogItem>, String> {
    let (url, token) = session_creds(db.db_path.clone()).await?;
    let api = HttpSyncApi::new(&url).map_err(String::from)?;
    api.list_plans(&token).await.map_err(String::from)
}

/// Requests a plan change (PROTOCOL `POST /v1/plan-change-request`). Returns the
/// created request. A `409 plan_request_pending` surfaces as a clear String error
/// ("Ya tenés una solicitud de cambio de plan en revisión.") so the UI can guide
/// the user instead of showing a raw API code; other API errors pass through.
#[tauri::command]
pub async fn sync_request_plan_change(
    requested_plan_id: String,
    note: Option<String>,
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<PlanChangeRequestResponse, String> {
    let (url, token) = session_creds(db.db_path.clone()).await?;
    let api = HttpSyncApi::new(&url).map_err(String::from)?;
    let result = api
        .request_plan_change(&token, &requested_plan_id, note.as_deref())
        .await
        .map_err(|error| {
            // Translate the pending-request conflict to a user-facing message; other
            // errors keep their uniform `String` rendering.
            if error.api_code() == Some("plan_request_pending") {
                "Ya tenés una solicitud de cambio de plan en revisión.".to_string()
            } else {
                String::from(error)
            }
        });
    match &result {
        Ok(_) => crate::app_logs::info(
            &app_handle,
            LOG_SOURCE,
            "Solicitud de cambio de plan enviada",
        ),
        Err(error) => crate::app_logs::warn(
            &app_handle,
            LOG_SOURCE,
            format!("Solicitud de cambio de plan falló: {error}"),
        ),
    }
    result
}

// ---------------------------------------------------------------------------
// Shared Escritura documents (EntropIA-Cloud PROTOCOL "Documentos compartidos")
// ---------------------------------------------------------------------------

fn check_document_id(document_id: &str) -> Result<(), String> {
    if document_id.is_empty()
        || !document_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!("invalid document id {document_id:?}"));
    }
    Ok(())
}

/// Lists shared documents, or `None` when the server predates sharing (the UI
/// then hides the Share button).
#[tauri::command]
pub async fn sync_writing_shares(
    db: State<'_, AppDbState>,
) -> Result<Option<Vec<WritingShare>>, String> {
    let (url, token) = session_creds(db.db_path.clone()).await?;
    let api = HttpSyncApi::new(&url).map_err(String::from)?;
    match api.list_writing_shares(&token).await {
        Ok(shares) => Ok(Some(shares)),
        Err(error) if error.status() == Some(404) => Ok(None),
        Err(error) => Err(String::from(error)),
    }
}

#[tauri::command]
pub async fn sync_writing_share(
    document_id: String,
    email: String,
    db: State<'_, AppDbState>,
) -> Result<WritingShare, String> {
    check_document_id(&document_id)?;
    let (url, token) = session_creds(db.db_path.clone()).await?;
    let api = HttpSyncApi::new(&url).map_err(String::from)?;
    api.share_writing(&token, &document_id, email.trim())
        .await
        .map_err(|error| match error.api_code() {
            Some("not_found") => {
                "Ese documento todavía no llegó al servidor: sincronizá y volvé a probar."
                    .to_string()
            }
            _ => String::from(error),
        })
}

#[tauri::command]
pub async fn sync_writing_unshare(
    document_id: String,
    email: String,
    db: State<'_, AppDbState>,
) -> Result<(), String> {
    check_document_id(&document_id)?;
    let (url, token) = session_creds(db.db_path.clone()).await?;
    let api = HttpSyncApi::new(&url).map_err(String::from)?;
    api.unshare_writing(&token, &document_id, email.trim())
        .await
        .map_err(String::from)
}

/// Lists the user's in-app notifications (PROTOCOL `GET /v1/notifications`).
/// `since` is an exclusive id cursor (empty/`"0"` ⇒ from the start); `limit` is
/// capped at 100 server-side.
#[tauri::command]
pub async fn sync_list_notifications(
    since: Option<String>,
    limit: Option<i64>,
    db: State<'_, AppDbState>,
) -> Result<Vec<NotificationItem>, String> {
    let (url, token) = session_creds(db.db_path.clone()).await?;
    let api = HttpSyncApi::new(&url).map_err(String::from)?;
    api.list_notifications(&token, since.as_deref(), limit)
        .await
        .map_err(String::from)
}

/// Marks a notification as read (PROTOCOL `POST /v1/notifications/{id}/read`).
/// Idempotent; a 404 surfaces as a String error.
#[tauri::command]
pub async fn sync_mark_notification_read(
    id: String,
    db: State<'_, AppDbState>,
) -> Result<(), String> {
    let (url, token) = session_creds(db.db_path.clone()).await?;
    let api = HttpSyncApi::new(&url).map_err(String::from)?;
    api.mark_notification_read(&token, &id)
        .await
        .map_err(String::from)
}

/// Deletes a notification from the user's in-app inbox (PROTOCOL `DELETE /v1/notifications/{id}`).
/// A 404 surfaces as a String error.
#[tauri::command]
pub async fn sync_delete_notification(id: String, db: State<'_, AppDbState>) -> Result<(), String> {
    let (url, token) = session_creds(db.db_path.clone()).await?;
    let api = HttpSyncApi::new(&url).map_err(String::from)?;
    api.delete_notification(&token, &id)
        .await
        .map_err(String::from)
}

/// Removes from the server everything but the writings (PROTOCOL
/// `DELETE /v1/sync/library`, re-auth with password; the server refuses it unless
/// the account syncs writings only). Nothing local is deleted. The sync requested
/// here, even with auto-sync off, notices the free like on any other device and
/// forgets that the server had the library (`engine::refresh_scope`). The
/// password is never logged.
#[tauri::command]
pub async fn sync_free_library(
    password: String,
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<FreedLibrary, String> {
    let (url, token) = session_creds(db.db_path.clone()).await?;
    let api = HttpSyncApi::new(&url).map_err(String::from)?;
    let sync_now = || {
        if let Some(engine) = app_handle.try_state::<SyncEngine>() {
            engine.request(SyncRequest::SyncNow);
        }
    };
    let freed = api
        .free_library(&token, DeleteAccountRequest { password })
        .await
        .map_err(|error| {
            // Another device chose "Todo": adopt it, so Settings shows it.
            if error.api_code() == Some("scope_not_writings") {
                sync_now();
            }
            crate::app_logs::warn(
                &app_handle,
                LOG_SOURCE,
                format!("Liberar espacio en la nube falló: {error}"),
            );
            String::from(error)
        })?;
    sync_now();
    crate::app_logs::info(
        &app_handle,
        LOG_SOURCE,
        format!("Espacio liberado en la nube: {} bytes", freed.freed_bytes),
    );
    Ok(freed)
}

/// What this device lacks of the account's library.
#[derive(Debug, Serialize)]
pub struct MissingLibrary {
    /// Files still to be downloaded.
    pub files: i64,
    /// False when this device may not have every row, or that cannot be told.
    pub complete: bool,
}

/// Tells, before freeing the cloud copy, whether this device has all of it.
#[tauri::command]
pub async fn sync_library_missing(db: State<'_, AppDbState>) -> Result<MissingLibrary, String> {
    let (url, token) = session_creds(db.db_path.clone()).await?;
    let api = HttpSyncApi::new(&url).map_err(String::from)?;
    library_missing(&api, &token, db.db_path.clone()).await
}

pub(crate) async fn library_missing<A: SyncApi>(
    api: &A,
    token: &str,
    db_path: std::path::PathBuf,
) -> Result<MissingLibrary, String> {
    let path = db_path.clone();
    let (files, since, schema_tag) = tokio::task::spawn_blocking(move || {
        let conn = open_sync_connection(&db_path)?;
        // Downloaded: seeded (which follows a full pull), no later cycle stopped
        // halfway, and no row waiting to be applied.
        let (files, downloaded) = conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM sync_pending_blobs)
                      + (SELECT COUNT(*) FROM sync_web_pending_blobs),
                        EXISTS (SELECT 1 FROM sync_meta s JOIN sync_meta a
                                 ON a.key = 'account_id' AND a.value = s.value
                                WHERE s.key = 'seeded_account')
                    AND NOT EXISTS (SELECT 1 FROM sync_meta WHERE key = ?1)
                    AND NOT EXISTS (SELECT 1 FROM sync_pending_rows)
                    AND NOT EXISTS (SELECT 1 FROM sync_meta
                                     WHERE substr(key, 1, length(?2)) = ?2)",
                [LIBRARY_PULL_OPEN_KEY, RECEIVE_PREFIX],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(|e| format!("[sync] failed to read the pending library: {e}"))?;
        // What came down whole is not asked again.
        let since = if downloaded {
            meta_get_i64(&conn, "last_pull_seq")?
        } else {
            0
        };
        Ok::<(i64, i64, String), String>((files, since, read_schema_tag(&conn)?))
    })
    .await
    .map_err(|e| format!("[sync] library_missing task failed: {e}"))??;
    // Nothing may be left to download even so: a new account, or a freed library.
    let complete = holds_all_since(api, token, path, &schema_tag, since)
        .await
        .unwrap_or(false);
    Ok(MissingLibrary { files, complete })
}

/// True when this device applied every live library row the server holds after
/// `since` (an ordinary pull never shows writings).
async fn holds_all_since<A: SyncApi>(
    api: &A,
    token: &str,
    db_path: std::path::PathBuf,
    schema_tag: &str,
    mut since: i64,
) -> Result<bool, String> {
    loop {
        let page = api
            .pull(token, schema_tag, since, 1000)
            .await
            .map_err(String::from)?;
        let more = page.has_more && page.next_since > since;
        since = page.next_since;
        let path = db_path.clone();
        let applied = tokio::task::spawn_blocking(move || -> Result<bool, String> {
            let conn = open_sync_connection(&path)?;
            for row in page.rows.iter().filter(|row| !row.deleted) {
                if known_version(&conn, &row.table, &row.row_id)? < row.server_seq {
                    return Ok(false);
                }
            }
            Ok(true)
        })
        .await
        .map_err(|e| format!("[sync] library_missing task failed: {e}"))??;
        if !applied || !more {
            return Ok(applied);
        }
    }
}

/// Deletes the account's server-side data (PROTOCOL `DELETE /v1/account`,
/// re-auth with password). On a 204 the local sync state is wiped (the same
/// procedure as logout, DESIGN §6.3) since every device token just died; local
/// APP data is untouched. The password is never logged.
#[tauri::command]
pub async fn sync_delete_account(
    password: String,
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<(), String> {
    let (url, token) = session_creds(db.db_path.clone()).await?;
    let api = HttpSyncApi::new(&url).map_err(String::from)?;

    api.delete_account(&token, DeleteAccountRequest { password })
        .await
        .map_err(|error| {
            crate::app_logs::warn(
                &app_handle,
                LOG_SOURCE,
                format!("Borrado de cuenta falló: {error}"),
            );
            String::from(error)
        })?;

    // 204: every device token is dead. Run the local logout procedure (DESIGN
    // §6.3) — wipe sync state + remove the keyring token. App data stays.
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let conn = open_sync_connection(&db_path)?;
        clear_sync_state(&conn)
    })
    .await
    .map_err(|e| format!("[sync] delete_account wipe task failed: {e}"))??;

    tokio::task::spawn_blocking(delete_token)
        .await
        .map_err(|e| format!("[sync] token delete task failed: {e}"))??;

    crate::app_logs::info(
        &app_handle,
        LOG_SOURCE,
        "Datos del servidor borrados; sesión local limpiada",
    );
    Ok(())
}

#[cfg(test)]
mod tests;
