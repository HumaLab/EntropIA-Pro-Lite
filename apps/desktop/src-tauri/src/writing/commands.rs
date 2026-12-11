//! Tauri surface for the writing workspace.
//!
//! These commands return `Result<T, WritingError>` rather than the
//! `Result<T, String>` the rest of the backend uses. §20 asks for typed,
//! actionable errors, and the one the frontend must branch on — a stale save
//! losing to a concurrent one — is impossible to distinguish reliably by
//! matching message text. `WritingError` serialises as `{ code, message }`,
//! so the caller switches on `code` and shows `message`.

use tauri::State;

use super::repository::{
    self, DocumentRow, NewDocument, SaveDocument, WritingError, WritingResult,
};
use super::zotero::{Library, LibraryType};
use super::{journal, recovery, sync_conflict, versions};

// Re-exported so the command's answer type is publicly reachable from the
// command surface, like every other type these commands return.
pub use super::sync_conflict::WritingSyncNotice;
use crate::db::open::open_archive_connection;
use crate::db::state::AppDbState;

fn open(db_path: &std::path::Path) -> WritingResult<rusqlite::Connection> {
    open_archive_connection(db_path).map_err(|e| WritingError::new("db_unavailable", e))
}

fn joined(context: &str, e: tokio::task::JoinError) -> WritingError {
    WritingError::new("task_failed", format!("{context}: {e}"))
}

/// Whether the writing schema has been migrated. The frontend calls this after
/// `initStore()` resolves and keeps the section disabled until it reports true,
/// exactly as the batch queue gates on `processing_initialize`.
#[tauri::command]
pub async fn writing_is_ready(db: State<'_, AppDbState>) -> WritingResult<bool> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || repository::is_schema_ready(&open(&db_path)?))
        .await
        .map_err(|e| joined("writing_is_ready", e))?
}

#[tauri::command]
pub async fn writing_create_document(
    db: State<'_, AppDbState>,
    input: NewDocument,
) -> WritingResult<DocumentRow> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || repository::create_document(&open(&db_path)?, input))
        .await
        .map_err(|e| joined("writing_create_document", e))?
}

#[tauri::command]
pub async fn writing_load_document(
    db: State<'_, AppDbState>,
    id: String,
) -> WritingResult<DocumentRow> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || repository::load_document(&open(&db_path)?, &id))
        .await
        .map_err(|e| joined("writing_load_document", e))?
}

/// The section's document list (§6.1). `statuses` filters by lifecycle state;
/// an empty list means every state, so the trash view and the active view are
/// the same call with different arguments.
#[tauri::command]
pub async fn writing_list_documents(
    db: State<'_, AppDbState>,
    statuses: Vec<String>,
) -> WritingResult<Vec<DocumentRow>> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || repository::list_documents(&open(&db_path)?, &statuses))
        .await
        .map_err(|e| joined("writing_list_documents", e))?
}

/// What the manuscript list should say about writing sync: which existing
/// manuscripts are conflict copies and which still have work moving (an outbox
/// entry, pending assets, a queued receive), plus the error already stored with
/// a queued receive. Only manuscripts with something to report get a row, so
/// quiet sync state adds no notice at all. Read-only: no documents are created
/// and no sync state is touched.
#[tauri::command]
pub async fn writing_sync_notices(
    db: State<'_, AppDbState>,
) -> WritingResult<Vec<WritingSyncNotice>> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || sync_conflict::sync_notices(&open(&db_path)?))
        .await
        .map_err(|e| joined("writing_sync_notices", e))?
}

/// Advances the manuscript one revision. Returns the new revision, so the UI
/// can only ever confirm "Guardado" against a number persistence acknowledged
/// (§16.1). A `revision_conflict` here means another window won; the caller
/// reloads and merges rather than retrying blindly.
#[tauri::command]
pub async fn writing_save_document(
    db: State<'_, AppDbState>,
    save: SaveDocument,
) -> WritingResult<i64> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = open(&db_path)?;
        let document_id = save.document_id.clone();
        let revision = repository::save_document(&mut conn, save)?;
        // The history is a safety net, never a reason to fail a save.
        if let Err(error) = versions::auto_snapshot_after_save(&conn, &document_id) {
            log::warn!(target: "writing", "automatic version skipped: {}", error.message);
        }
        Ok(revision)
    })
    .await
    .map_err(|e| joined("writing_save_document", e))?
}

/// A title is metadata, so this does not advance the content revision: renaming
/// while an edit is in flight must not turn that edit into a conflict.
#[tauri::command]
pub async fn writing_rename_document(
    db: State<'_, AppDbState>,
    id: String,
    title: String,
) -> WritingResult<()> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || repository::rename_document(&open(&db_path)?, &id, &title))
        .await
        .map_err(|e| joined("writing_rename_document", e))?
}

/// Moves a document between `active`, `archived` and `trashed` (§9.1). One
/// command rather than three, because they are one transition with three
/// destinations; an unknown value answers `invalid_status` without touching
/// the database.
#[tauri::command]
pub async fn writing_set_status(
    db: State<'_, AppDbState>,
    id: String,
    status: String,
) -> WritingResult<()> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || repository::set_status(&open(&db_path)?, &id, &status))
        .await
        .map_err(|e| joined("writing_set_status", e))?
}

/// Appends one delta to the recovery journal and returns its **sequence
/// number** — never a revision. §16.2 draws the line hard: persisting here
/// leaves the UI on "Cambios pendientes"; only `writing_save_document`
/// advancing the revision earns "Guardado".
#[tauri::command]
pub async fn writing_append_journal(
    db: State<'_, AppDbState>,
    entry: journal::AppendJournal,
) -> WritingResult<i64> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || journal::append(&open(&db_path)?, entry))
        .await
        .map_err(|e| joined("writing_append_journal", e))?
}

/// What can be recovered for a document, and what cannot (§16.3). Read-only:
/// building a plan changes nothing, so it is safe to call on every open.
#[tauri::command]
pub async fn writing_recovery_plan(
    db: State<'_, AppDbState>,
    document_id: String,
) -> WritingResult<recovery::RecoveryPlan> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || recovery::plan(&open(&db_path)?, &document_id))
        .await
        .map_err(|e| joined("writing_recovery_plan", e))?
}

/// Drops journal entries a confirmed revision already contains. Deliberately
/// not automatic on save: §16.1 requires the journal protecting a sequence to
/// survive until a canonical version containing it exists, so the caller prunes
/// once it has seen the new revision come back.
#[tauri::command]
pub async fn writing_prune_journal(
    db: State<'_, AppDbState>,
    document_id: String,
    confirmed_revision: i64,
) -> WritingResult<usize> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || {
        journal::prune_confirmed(&open(&db_path)?, &document_id, confirmed_revision)
    })
    .await
    .map_err(|e| joined("writing_prune_journal", e))?
}

/// Discards a recovery offer outright. §16.3 asks for a confirmation before
/// this runs and for the copy to stay recoverable for a while; both belong to
/// the caller, because only it knows the human said yes.
#[tauri::command]
pub async fn writing_discard_journal(
    db: State<'_, AppDbState>,
    document_id: String,
) -> WritingResult<usize> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || journal::discard_all(&open(&db_path)?, &document_id))
        .await
        .map_err(|e| joined("writing_discard_journal", e))?
}

/// Writes a snapshot of the document as it stands (§9.3). `reason` records why:
/// only "auto" is ever compacted by retention.
#[tauri::command]
pub async fn writing_snapshot_version(
    db: State<'_, AppDbState>,
    document_id: String,
    reason: String,
) -> WritingResult<i64> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || versions::snapshot(&open(&db_path)?, &document_id, &reason))
        .await
        .map_err(|e| joined("writing_snapshot_version", e))?
}

/// The history panel's list, newest first (§16.4).
#[tauri::command]
pub async fn writing_list_versions(
    db: State<'_, AppDbState>,
    document_id: String,
) -> WritingResult<Vec<versions::VersionSummary>> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || versions::list(&open(&db_path)?, &document_id))
        .await
        .map_err(|e| joined("writing_list_versions", e))?
}

/// One version's content plus the settings that rendered it, so the caller can
/// preview it and derive the projections a restore will need.
#[tauri::command]
pub async fn writing_read_version(
    db: State<'_, AppDbState>,
    document_id: String,
    version_number: i64,
) -> WritingResult<versions::VersionContent> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || {
        versions::read(&open(&db_path)?, &document_id, version_number)
    })
    .await
    .map_err(|e| joined("writing_read_version", e))?
}

/// Reinstates an earlier version as a NEW revision (§16.4). The history after
/// it survives, and the state being replaced is snapshotted first.
#[tauri::command]
pub async fn writing_restore_version(
    db: State<'_, AppDbState>,
    restore: versions::RestoreVersion,
) -> WritingResult<i64> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = open(&db_path)?;
        versions::restore(&mut conn, restore)
    })
    .await
    .map_err(|e| joined("writing_restore_version", e))?
}

/// Compacts automatic snapshots, keeping the most recent `keep` (§9.3). A
/// checkpoint, a close, a restore or a migration records a human decision and
/// is never a candidate.
#[tauri::command]
pub async fn writing_apply_retention(
    db: State<'_, AppDbState>,
    document_id: String,
    keep: usize,
) -> WritingResult<usize> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || {
        versions::apply_retention(&open(&db_path)?, &document_id, keep)
    })
    .await
    .map_err(|e| joined("writing_apply_retention", e))?
}

/// The ficha for one work: confirmed catalog metadata, the tombstone with
/// the last snapshot, or the explicit state telling the UI to render from
/// its held CSL (E1c-3).
///
/// Read-only except the best-effort bookkeeping that records the open (by
/// the work's `bibliographic_items` row id) for the "opened works first"
/// order. A blank library is `invalid_library` like every other command
/// taking one; a blank item key is `invalid_item_key`. An archive that cannot
/// be opened reads `catalog_unavailable` rather than failing: a ficha must
/// not break because the database is busy.
#[tauri::command]
pub async fn writing_zotero_item_detail(
    db: State<'_, AppDbState>,
    library_type: LibraryType,
    library_id: String,
    item_key: String,
) -> WritingResult<crate::bibliography::detail::ItemDetail> {
    let library = resolve_library(library_type, library_id)?;
    let item_key = resolve_item_key(item_key)?;
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || read_item_detail(&db_path, &library, &item_key))
        .await
        .map_err(|e| joined("writing_zotero_item_detail", e))?
}

/// Opens one item in Zotero via its select URI (E1c-4, live-verified).
///
/// Identity resolves exactly like the other commands: a blank library is
/// `invalid_library`, a blank item key is `invalid_item_key`. When
/// [`super::zotero::OPEN_ITEM_ENABLED`] is false the command still fails closed
/// with `open_item_disabled` — an honest state, never a Zotero diagnosis.
/// With the gate on after live verification against group prueba (6680944,
/// item 7EMV3G8H), a key or id that cannot build a select URI answers
/// `invalid_item_key`; otherwise the OS opener is spawned and `Ok(())`
/// reports only that the open was launched.
#[tauri::command]
pub async fn writing_zotero_open_item(
    library_type: LibraryType,
    library_id: String,
    item_key: String,
) -> WritingResult<()> {
    let library = resolve_library(library_type, library_id)?;
    let item_key = resolve_item_key(item_key)?;
    if !super::zotero::OPEN_ITEM_ENABLED {
        return Err(WritingError::new(
            "open_item_disabled",
            "opening in Zotero is disabled until live verification",
        ));
    }
    let Some(uri) = super::zotero::select_uri(&library, &item_key) else {
        return Err(WritingError::new(
            "invalid_item_key",
            "the item key cannot address a Zotero item",
        ));
    };
    super::zotero::open_select_uri(&uri)
        .map_err(|detail| WritingError::new("open_item_failed", detail))
}

/// A blank item key addresses nothing, so it is rejected before any read.
fn resolve_item_key(item_key: String) -> WritingResult<String> {
    if item_key.trim().is_empty() {
        return Err(WritingError::new(
            "invalid_item_key",
            "the item key must not be empty",
        ));
    }
    Ok(item_key)
}

/// One blocking detail read. Only an archive that cannot be opened falls back
/// here; a confirmed catalog that fails to read is reported, because silent
/// metadata would be worse than an explicit error once the database answered.
fn read_item_detail(
    db_path: &std::path::Path,
    library: &Library,
    item_key: &str,
) -> WritingResult<crate::bibliography::detail::ItemDetail> {
    let conn = match open(db_path) {
        Ok(conn) => conn,
        Err(_) => return Ok(crate::bibliography::detail::ItemDetail::CatalogUnavailable),
    };
    crate::bibliography::detail::item_detail_recording_open(
        &conn,
        library,
        item_key,
        crate::processing::repository::now_ms(),
    )
    .map_err(|error| WritingError::new(&error.code, error.message))
}

/// The Zotero client, built once. `reqwest` pools connections, so rebuilding it
/// per call would open a fresh socket for every page of the library and every
/// search. A client that failed to build is not remembered, so the next call
/// tries again.
fn zotero_client() -> WritingResult<reqwest::Client> {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client.clone());
    }
    let client = reqwest::Client::builder()
        .build()
        .map_err(|e| WritingError::new("http_unavailable", format!("{e}")))?;
    Ok(CLIENT.get_or_init(|| client).clone())
}

/// What can honestly be said about Zotero right now (§11.3).
///
/// Never fails: an unreachable Zotero is a state to report, not an error. §11.3
/// is explicit that Zotero's problems must not block editing or saving, and a
/// command that returned `Err` here would make the panel look broken rather
/// than the library look absent.
#[tauri::command]
pub async fn writing_zotero_probe() -> WritingResult<super::zotero::ZoteroState> {
    Ok(super::zotero::connector::probe(&zotero_client()?).await)
}

/// Builds the typed library from the camelCase wire params (`libraryType` /
/// `libraryId` on the wire, `library_type` / `library_id` here). An empty id
/// is an error, never a silent personal library; an unknown kind never
/// reaches this code because it already failed to parse as [`LibraryType`].
fn resolve_library(library_type: LibraryType, library_id: String) -> WritingResult<Library> {
    Library::new(library_type, library_id)
        .map_err(|detail| WritingError::new("invalid_library", detail))
}

/// The confirmed catalog is the personal namespace only. Group libraries
/// always read the on-disk mirror, even when a catalog exists.
fn confirmed_catalog_applies(library: &Library) -> bool {
    library.is_user()
}

fn zotero_mirror_path(
    app: &tauri::AppHandle,
    library: &Library,
) -> WritingResult<std::path::PathBuf> {
    let cache =
        crate::path_utils::cache_dir(app).map_err(|e| WritingError::new("cache_unavailable", e))?;
    Ok(super::zotero::mirror::path_for(&cache, library))
}

fn catalog_item_to_zotero_item(
    item: crate::bibliography::repository::BibliographicItem,
) -> Option<super::zotero::mirror::ZoteroItem> {
    let item_version = item
        .item_version
        .and_then(|version| u64::try_from(version).ok())?;
    Some(super::zotero::mirror::ZoteroItem {
        key: item.identity.item_key,
        item_version,
        library_type: "user".to_string(),
        library_id: item.identity.library_id,
        csl_json: item.csl_json_snapshot,
    })
}

fn project_confirmed_catalog(
    catalog: crate::bibliography::repository::BibliographyResult<
        Option<Vec<crate::bibliography::repository::BibliographicItem>>,
    >,
    fallback: super::zotero::mirror::MirrorView,
) -> super::zotero::mirror::MirrorView {
    let Ok(Some(items)) = catalog else {
        return fallback;
    };
    let Some(items) = items
        .into_iter()
        .map(catalog_item_to_zotero_item)
        .collect::<Option<Vec<_>>>()
    else {
        return fallback;
    };

    super::zotero::mirror::MirrorView {
        items,
        version: None,
    }
}

fn load_cached_zotero_view(
    mirror_path: &std::path::Path,
    db_path: &std::path::Path,
    library: &Library,
) -> super::zotero::mirror::MirrorView {
    let fallback = || super::zotero::mirror::Mirror::load(mirror_path, library).view(library);
    if !confirmed_catalog_applies(library) {
        return fallback();
    }
    let conn = match open(db_path) {
        Ok(conn) => conn,
        Err(_) => return fallback(),
    };
    let catalog = match crate::bibliography::repository::confirmed_local_personal_catalog(
        &conn,
        &library.library_id,
    ) {
        Ok(catalog) => catalog,
        Err(_) => return fallback(),
    };

    project_confirmed_catalog(Ok(catalog), fallback())
}

/// The copy of the library read last time, without asking Zotero (§11.2).
///
/// What lets the panel list the library at once — and at all while Zotero is
/// closed. Empty when there is no copy yet.
#[tauri::command]
pub async fn writing_zotero_cached(
    app: tauri::AppHandle,
    db: State<'_, AppDbState>,
    library_type: LibraryType,
    library_id: String,
) -> WritingResult<super::zotero::mirror::MirrorView> {
    let library = resolve_library(library_type, library_id)?;
    let path = zotero_mirror_path(&app, &library)?;
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || Ok(load_cached_zotero_view(&path, &db_path, &library)))
        .await
        .map_err(|e| joined("writing_zotero_cached", e))?
}

/// Brings the copy of the library up to date with Zotero (§11.2).
///
/// One small request when nothing changed; otherwise only the works that did.
/// Returns the whole library only when it changed.
#[tauri::command]
pub async fn writing_zotero_sync(
    app: tauri::AppHandle,
    library_type: LibraryType,
    library_id: String,
) -> WritingResult<super::zotero::mirror::SyncOutcome> {
    // One sync at a time: two would read the same changes and race to write
    // the same file.
    static SYNCING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _turn = SYNCING.lock().await;

    let library = resolve_library(library_type, library_id)?;
    let path = zotero_mirror_path(&app, &library)?;
    super::zotero::mirror::sync(&zotero_client()?, &path, &library)
        .await
        .map_err(zotero_error)
}

/// What Zotero's own search finds, as works to cite (§11.2).
///
/// Full text and notes included: a match inside a PDF comes back as the work
/// the PDF belongs to, never as the attachment.
#[tauri::command]
pub async fn writing_zotero_search(
    library_type: LibraryType,
    library_id: String,
    query: String,
) -> WritingResult<super::zotero::connector::LibraryPage> {
    let library = resolve_library(library_type, library_id)?;
    let client = zotero_client()?;
    super::zotero::connector::search_works(&client, &library, &query)
        .await
        .map_err(zotero_error)
}

/// Every library the UI can offer (E1c-2).
///
/// Personal is always first; mirror files and catalog rows follow with the
/// catalog winning over the mirror for the same library. Never fails on a
/// missing cache directory or a missing catalog: those contribute no entries.
/// Groups the catalog does not name take the name Zotero gives them; a Zotero
/// that does not answer leaves them unnamed, never an error.
#[tauri::command]
pub async fn writing_zotero_known_libraries(
    app: tauri::AppHandle,
    db: State<'_, AppDbState>,
) -> WritingResult<Vec<super::zotero::KnownLibrary>> {
    let cache = crate::path_utils::cache_dir(&app)
        .map_err(|e| WritingError::new("cache_unavailable", e))?;
    let db_path = db.db_path.clone();
    let mut known = tokio::task::spawn_blocking(move || known_libraries(&cache, &db_path))
        .await
        .map_err(|e| joined("writing_zotero_known_libraries", e))?;
    let unnamed_group = known
        .iter()
        .any(|library| library.library_type == LibraryType::Group && library.name.is_none());
    if unnamed_group {
        if let Ok(client) = zotero_client() {
            if let Ok(names) = super::zotero::connector::group_names(&client).await {
                super::zotero::name_known_groups(&mut known, &names);
            }
        }
    }
    Ok(known)
}

/// Whether Zotero answers for one library (E1c-2).
///
/// A state, never an error: `unverifiable` keeps adding the library allowed,
/// and only a definitive 404 is `not_found`. A blank id is `invalid_library`,
/// like every other command taking a library.
#[tauri::command]
pub async fn writing_zotero_check_library(
    library_type: LibraryType,
    library_id: String,
) -> WritingResult<super::zotero::CheckLibrary> {
    let library = resolve_library(library_type, library_id)?;
    let version = super::zotero::connector::library_version(&zotero_client()?, &library).await;
    Ok(super::zotero::CheckLibrary::from_result(version))
}

/// The libraries mirror files name, read from filenames alone.
///
/// The filename already encodes the storage key, so payloads are never read —
/// and an unreadable or missing cache directory simply means no entries.
fn mirror_libraries(cache_dir: &std::path::Path) -> Vec<Library> {
    let mut libraries = Vec::new();
    let entries = match std::fs::read_dir(cache_dir.join("zotero")) {
        Ok(entries) => entries,
        Err(_) => return libraries,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if let Some(library) = super::zotero::library_from_mirror_filename(name) {
            libraries.push(library);
        }
    }
    libraries
}

/// The libraries the archive catalog trusts, when it exists.
///
/// A missing `zotero_libraries` table — or a row that no longer parses —
/// contributes nothing instead of failing: there is simply no catalog yet.
fn catalog_libraries(conn: &rusqlite::Connection) -> Vec<(Library, String)> {
    let installed: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'zotero_libraries'",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);
    if installed != 1 {
        return Vec::new();
    }
    let mut statement = match conn.prepare(
        "SELECT library_type, library_id, name FROM zotero_libraries ORDER BY library_type, library_id",
    ) {
        Ok(statement) => statement,
        Err(_) => return Vec::new(),
    };
    let rows = match statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    }) {
        Ok(rows) => rows,
        Err(_) => return Vec::new(),
    };
    let mut libraries = Vec::new();
    for row in rows.flatten() {
        let (kind, id, name) = row;
        let library_type = match kind.as_str() {
            "user" => LibraryType::User,
            "group" => LibraryType::Group,
            _ => continue,
        };
        if let Ok(library) = Library::new(library_type, id) {
            libraries.push((library, name));
        }
    }
    libraries
}

/// Personal, mirror and catalog merged into the offered list. An archive that
/// cannot be opened contributes no catalog rows, like a missing table.
fn known_libraries(
    cache_dir: &std::path::Path,
    db_path: &std::path::Path,
) -> Vec<super::zotero::KnownLibrary> {
    let mirror = mirror_libraries(cache_dir);
    let catalog = open(db_path)
        .ok()
        .map(|conn| catalog_libraries(&conn))
        .unwrap_or_default();
    super::zotero::merge_known_libraries(mirror, catalog)
}

/// The state is the diagnosis; the code is what the frontend branches on. Both
/// travel, because "api_disabled" needs different words on screen than
/// "timeout".
fn zotero_error(state: super::zotero::ZoteroState) -> WritingError {
    let code = match state {
        super::zotero::ZoteroState::ApiDisabled => "zotero_api_disabled",
        super::zotero::ZoteroState::Timeout => "zotero_timeout",
        super::zotero::ZoteroState::EndpointUnavailable => "zotero_unavailable",
        _ => "zotero_invalid_response",
    };
    WritingError::new(code, format!("{state:?}"))
}

/// Renders one citation cluster (§11.5).
///
/// Nothing is stored: the text is derived from the cluster's CSL data every
/// time, which is what makes a change of style re-render the whole manuscript
/// instead of leaving old strings behind.
#[tauri::command]
pub async fn writing_csl_render(
    items: Vec<super::csl::render::ClusterItem>,
    style: super::csl::render::StyleSource,
) -> Result<super::csl::render::RenderedCluster, super::csl::render::CslError> {
    tokio::task::spawn_blocking(move || super::csl::render::render_cluster(&items, &style))
        .await
        .map_err(|e| super::csl::render::CslError {
            code: "task_failed".into(),
            message: format!("writing_csl_render: {e}"),
        })?
}

/// Renders every citation of a manuscript together (§11.5).
///
/// Disambiguation is a property of the manuscript: which of two works by one
/// author in one year reads `2015a` depends on all the others. Rendering one
/// citation at a time can only ever produce `2015` twice, so the whole document
/// goes through one engine.
#[tauri::command]
pub async fn writing_csl_render_document(
    clusters: Vec<Vec<super::csl::render::ClusterItem>>,
    style: super::csl::render::StyleSource,
) -> Result<Vec<super::csl::render::RenderedCluster>, super::csl::render::CslError> {
    tokio::task::spawn_blocking(move || super::csl::render::render_document(&clusters, &style))
        .await
        .map_err(|e| super::csl::render::CslError {
            code: "task_failed".into(),
            message: format!("writing_csl_render_document: {e}"),
        })?
}

/// The bibliography of a manuscript: a derived view of what it cites (§11.6).
#[tauri::command]
pub async fn writing_csl_bibliography(
    cited: Vec<String>,
    style: super::csl::render::StyleSource,
) -> Result<Vec<String>, super::csl::render::CslError> {
    tokio::task::spawn_blocking(move || super::csl::render::render_bibliography(&cited, &style))
        .await
        .map_err(|e| super::csl::render::CslError {
            code: "task_failed".into(),
            message: format!("writing_csl_bibliography: {e}"),
        })?
}

/// Checks a `.csl` file before it is ever chosen (§11.6).
#[tauri::command]
pub async fn writing_csl_validate_style(
    xml: String,
) -> Result<super::csl::render::StyleInfo, super::csl::render::CslError> {
    tokio::task::spawn_blocking(move || super::csl::render::validate_style(&xml))
        .await
        .map_err(|e| super::csl::render::CslError {
            code: "task_failed".into(),
            message: format!("writing_csl_validate_style: {e}"),
        })?
}

/// What the agent can actually do here (§14.1, gap G9).
///
/// Published before any action is offered, and an action that cannot run is
/// listed as such rather than hidden. Offering one and failing at the moment of
/// use is the worst outcome: the writer has already chosen a passage and formed
/// an intention.
#[tauri::command]
pub async fn writing_agent_actions(
    has_chat: bool,
    has_retrieval: bool,
) -> WritingResult<Vec<super::agent_actions::AgentAction>> {
    Ok(super::agent_actions::matrix(has_chat, has_retrieval))
}

/// Records a proposal. Nothing is written into the manuscript (§14.2).
#[tauri::command]
pub async fn writing_agent_record_suggestion(
    db: State<'_, AppDbState>,
    input: super::agent::NewSuggestion,
) -> WritingResult<super::agent::SuggestionRow> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || super::agent::record(&open(&db_path)?, input))
        .await
        .map_err(|e| joined("writing_agent_record_suggestion", e))?
}

/// What the frontend asks the agent for (§14.3).
///
/// The passage and its context arrive already assembled and already shown to
/// the writer — `agent-context.ts` builds one object that the preview renders,
/// the request carries and the record reports, so the three cannot disagree.
/// This command adds nothing to it.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct AgentAsk {
    pub id: String,
    pub document_id: String,
    pub action_type: String,
    /// The passage itself. What the agent is asked about, and nothing more.
    pub selection: String,
    pub selection_anchor_json: Option<String>,
    pub source_revision: i64,
    /// Hashed by the frontend, which also computes the hash it will be compared
    /// against when the proposal is resolved. One hashing authority, so the
    /// guard in [`super::agent::resolve`] compares like with like.
    pub selected_content_hash: String,
    pub context: Vec<super::agent_prompt::ContextPiece>,
    pub evidence_json: Option<String>,
}

/// No OpenRouter credential is configured. Nameable, because the fix is a
/// setting and the panel can say which one.
pub const NO_CREDENTIAL: &str = "agent_no_credential";

/// Maps the resolved `writingAgent` flow route to the client inputs
/// (ENT-004b D1): the model and endpoint come from the pinned provider's
/// own slot, never mixed across providers. A missing OpenRouter key keeps
/// the credential prompt (`agent_no_credential`, which the panel branches
/// on); a `local` pin is a loud `agent_unavailable` (the agent has no local
/// engine); every other routing failure travels with its code up front. On
/// a custom pin the client key stays empty: the agent client always sends a
/// Bearer header, and an empty one keeps the OpenRouter key from leaving
/// this machine.
fn writing_llm_route(
    route: Result<crate::llm::route::FlowRoute, crate::llm::route::RouteError>,
) -> WritingResult<(
    crate::llm::route::FlowProvider,
    String,
    String,
    Option<String>,
)> {
    let resolved = match route {
        Ok(resolved) => resolved,
        Err(error) if error.code == crate::llm::route::OPENROUTER_KEY_MISSING => {
            return Err(WritingError::new(
                NO_CREDENTIAL,
                "Configura la credencial OpenRouter en Configuración",
            ));
        }
        Err(error) => {
            return Err(WritingError::new("agent_unavailable", error.to_string()));
        }
    };
    if resolved.provider == crate::llm::route::FlowProvider::Local {
        return Err(WritingError::new(
            "agent_unavailable",
            format!(
                "{}: the writing agent has no local engine",
                crate::llm::route::PROVIDER_UNAVAILABLE
            ),
        ));
    }
    let key = match resolved.provider {
        crate::llm::route::FlowProvider::Custom => String::new(),
        _ => resolved.api_key,
    };
    Ok((resolved.provider, key, resolved.model, resolved.endpoint))
}

/// Asks the model, and records what it answered as a pending proposal (§14).
///
/// # Why this ends in a record and not in the manuscript
///
/// §14.2's first rule is that the agent never silently changes the text, so
/// there is deliberately no path from here into the document. The answer
/// becomes a row with status `pending`, which is what the Agente tab shows and
/// what [`writing_agent_resolve`] later applies exactly once.
///
/// # Why the round trip is not streamed
///
/// A proposal is judged whole — against what it would replace and what it rests
/// on. Streaming it would put half a suggestion on screen, which invites
/// accepting something before having read it.
#[tauri::command]
pub async fn writing_agent_ask(
    db: State<'_, AppDbState>,
    input: AgentAsk,
) -> WritingResult<super::agent::SuggestionRow> {
    use entropia_agent::cliente_llm::{ClienteLlm, ClienteLlmOpenRouter, TurnoAgente};

    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || {
        let conn = open(&db_path)?;

        // ENT-004b D1: provider, credential, model and endpoint come from
        // the `writingAgent` flow's pin (or the legacy route when
        // unpinned). A missing OpenRouter key keeps the credential prompt
        // (`agent_no_credential`); every other routing failure is explicit.
        let route =
            crate::llm::route::resolve_flow_route(&conn, crate::llm::route::Flow::WritingAgent);
        let (provider, llm_key, model, endpoint) = writing_llm_route(route)?;
        let (_, parametros) =
            super::agent_prompt::agent_settings(|k| crate::settings::get_setting(&conn, k));
        let llm = match provider {
            crate::llm::route::FlowProvider::Custom => ClienteLlmOpenRouter::con_parametros_en(
                llm_key,
                model,
                endpoint.unwrap_or_default(),
                &parametros,
            ),
            _ => ClienteLlmOpenRouter::con_parametros(llm_key, model, &parametros),
        };

        let project_context =
            crate::llm::project_context::for_manuscript(&conn, &input.document_id);
        let messages = super::agent_prompt::messages_with_settings(
            &project_context,
            &input.action_type,
            &input.selection,
            &input.context,
            |k| crate::settings::get_setting(&conn, k),
        );

        // No tools. A writing action is one question about one passage, and a
        // tool loop here would let the agent reach for material the writer
        // never saw in the preview — which is exactly what §14.4 rules out.
        let turn = llm
            .turno_agente(&messages, &[])
            .map_err(|e| WritingError::new("agent_unavailable", e))?;

        let answer = match turn {
            TurnoAgente::Texto(text) => text,
            // Unreachable while no tools are offered, and reported rather than
            // unwrapped so that it stays unreachable by evidence, not by hope.
            TurnoAgente::Herramientas(_) => {
                return Err(WritingError::new(
                    "agent_unexpected_tools",
                    "el modelo pidió herramientas que esta acción no ofrece",
                ))
            }
        };

        let proposal = super::agent_prompt::parse(&answer);
        if proposal.suggested_text.trim().is_empty() {
            // An empty proposal would sit in the pending list looking like a
            // suggestion and replace the passage with nothing if accepted.
            return Err(WritingError::new(
                "agent_empty_answer",
                "el modelo no devolvió ninguna propuesta",
            ));
        }

        super::agent::record(
            &conn,
            super::agent::NewSuggestion {
                id: input.id,
                document_id: input.document_id,
                selection_anchor_json: input.selection_anchor_json,
                source_revision: input.source_revision,
                selected_content_hash: input.selected_content_hash,
                action_type: input.action_type,
                // Kept so the panel can show the proposal beside what it would
                // replace: §14.2 asks for the comparison, not just the result.
                original_text: Some(input.selection),
                suggested_text: Some(proposal.suggested_text),
                rationale: proposal.rationale,
                evidence_json: input.evidence_json,
                provider: Some(provider.as_str().into()),
                // Asked of the client rather than of the settings, so the record
                // names the model that actually answered.
                model: Some(llm.modelo().to_string()),
            },
        )
    })
    .await
    .map_err(|e| joined("writing_agent_ask", e))?
}

/// Corpus passages relevant to a passage of the manuscript (§14.1, §14.3).
///
/// # Why this exists beside `rag_ask`
///
/// `rag_ask` retrieves, reranks, builds a prompt and generates a reply. The
/// four evidence actions of §14.1 want none of that: they want the passages, so
/// that a proposal rests on something the writer can open and check. Asking
/// `rag_ask` and discarding its answer would pay for a generation nobody reads.
///
/// So the retrieval is the one that already exists — the same hybrid legs, the
/// same parameters from the same settings — stopped before the part that costs
/// a model call. The rerank is skipped deliberately: it is a provider call per
/// retrieval, and these are pressed while writing.
///
/// # Why a failed vector leg is not a failure
///
/// The embedding engine may be unavailable, and `rag_ask` already treats that
/// as "use the lexical leg only" rather than as an error. Evidence found by
/// words alone is still evidence, and a writer mid-sentence is better served by
/// fewer passages than by a dialog.
#[tauri::command]
pub async fn writing_corpus_retrieve(
    db: State<'_, AppDbState>,
    passage: String,
    limit: usize,
) -> WritingResult<Vec<super::retrieval::RetrievedPassage>> {
    let db_path = db.db_path.clone();
    let worker = db.worker_conn.clone();

    tokio::task::spawn_blocking(move || {
        let settings = open(&db_path)?;
        super::retrieval::corpus_evidence(&settings, &worker, &passage, limit, |query| {
            crate::rag::commands::embed_query_for_writing(&db_path, query)
        })
    })
    .await
    .map_err(|e| joined("writing_corpus_retrieve", e))?
}

/// The proposals still waiting on a document.
#[tauri::command]
pub async fn writing_agent_pending(
    db: State<'_, AppDbState>,
    document_id: String,
) -> WritingResult<Vec<super::agent::SuggestionRow>> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || super::agent::pending(&open(&db_path)?, &document_id))
        .await
        .map_err(|e| joined("writing_agent_pending", e))?
}

/// Resolves a proposal and says whether its text should now be applied (§14.2).
///
/// The status change *is* the decision, so the answer and the record are one
/// write. A second acceptance of the same suggestion changes no row and is told
/// to apply nothing, which is what keeps a double click from inserting a
/// paragraph twice.
#[tauri::command]
pub async fn writing_agent_resolve(
    db: State<'_, AppDbState>,
    id: String,
    status: String,
    current_content_hash: Option<String>,
) -> WritingResult<super::agent::Resolution> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || {
        super::agent::resolve(
            &open(&db_path)?,
            &id,
            &status,
            current_content_hash.as_deref(),
        )
    })
    .await
    .map_err(|e| joined("writing_agent_resolve", e))?
}

/// Which manuscripts cite an asset, so a deletion can announce what it costs
/// (§10.3).
///
/// A warning, never a veto: §29.1 settled the policy as deletion with
/// confirmation and a preserved snapshot. The citation keeps its quoted text
/// and metadata and goes on existing, which is why `asset_id` is a snapshot
/// column with no foreign key behind it.
#[tauri::command]
pub async fn writing_citations_for_asset(
    db: State<'_, AppDbState>,
    asset_id: String,
) -> WritingResult<Vec<repository::AssetDependency>> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || {
        repository::citations_for_asset(&open(&db_path)?, &asset_id)
    })
    .await
    .map_err(|e| joined("writing_citations_for_asset", e))?
}

/// Duplicates a document per §8.4: own identity, own citation occurrences, a
/// recorded origin, and none of the original's pending suggestions or history.
#[tauri::command]
pub async fn writing_duplicate_document(
    db: State<'_, AppDbState>,
    source_id: String,
    new_id: String,
    new_title: String,
) -> WritingResult<DocumentRow> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = open(&db_path)?;
        repository::duplicate_document(&mut conn, &source_id, &new_id, &new_title)
    })
    .await
    .map_err(|e| joined("writing_duplicate_document", e))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writing::zotero::mirror::{Mirror, MirrorItem};

    /// ENT-004b D1: the route error for a missing OpenRouter key keeps the
    /// credential prompt (`agent_no_credential`); every other routing
    /// failure is an explicit `agent_unavailable` with its code up front.
    #[test]
    fn writing_route_keeps_the_credential_prompt_for_a_missing_key() {
        use crate::llm::route::{
            FlowProvider, FlowRoute, RouteError, NO_MODEL_FOR_PROVIDER, OPENROUTER_KEY_MISSING,
        };
        let missing = writing_llm_route(Err(RouteError {
            code: OPENROUTER_KEY_MISSING,
            message: "detail".to_string(),
        }));
        assert_eq!(missing.expect_err("missing key").code, NO_CREDENTIAL);

        let no_model = writing_llm_route(Err(RouteError {
            code: NO_MODEL_FOR_PROVIDER,
            message: "detail".to_string(),
        }))
        .expect_err("no model");
        assert_eq!(no_model.code, "agent_unavailable");
        assert!(no_model.message.starts_with(NO_MODEL_FOR_PROVIDER));

        // A custom route never carries the OpenRouter credential: the agent
        // client always sends a Bearer header, and an empty one keeps the
        // key from leaving this machine.
        let (provider, key, model, endpoint) = writing_llm_route(Ok(FlowRoute {
            provider: FlowProvider::Custom,
            model: "custom/writing".to_string(),
            endpoint: Some("http://127.0.0.1:11434/v1/chat/completions".to_string()),
            api_key: "sk-or-should-not-travel".to_string(),
        }))
        .expect("custom route");
        assert_eq!(provider, FlowProvider::Custom);
        assert!(key.is_empty());
        assert_eq!(model, "custom/writing");
        assert_eq!(
            endpoint.as_deref(),
            Some("http://127.0.0.1:11434/v1/chat/completions")
        );
    }

    /// ENT-004b D1: the writing agent has no local engine, so an explicit
    /// `local` pin is a loud error, not a silent fallback.
    #[test]
    fn writing_route_rejects_the_local_pin() {
        use crate::llm::route::{FlowProvider, FlowRoute};
        let error = writing_llm_route(Ok(FlowRoute {
            provider: FlowProvider::Local,
            model: "local-model".to_string(),
            endpoint: None,
            api_key: String::new(),
        }))
        .expect_err("local pin");
        assert_eq!(error.code, "agent_unavailable");
        assert!(error
            .message
            .starts_with(crate::llm::route::PROVIDER_UNAVAILABLE));
    }
    use std::path::{Path, PathBuf};

    fn saved_mirror(dir: &Path) -> (PathBuf, Mirror) {
        let mirror_path = dir.join("library.json");
        let mirror = Mirror {
            library: "0".to_string(),
            version: Some(7),
            items: vec![MirrorItem {
                key: "CACHED".to_string(),
                version: 7,
                csl: r#"{"id":"cached","type":"book"}"#.to_string(),
            }],
        };
        mirror.save(&mirror_path).expect("save mirror");
        (mirror_path, mirror)
    }

    #[test]
    fn confirmed_empty_catalog_overrides_filesystem_mirror() {
        let dir = tempfile::tempdir().expect("temporary directory");
        let (_, mirror) = saved_mirror(dir.path());

        let personal = super::super::zotero::Library::user("0");
        let projected = project_confirmed_catalog(Ok(Some(Vec::new())), mirror.view(&personal));

        assert!(projected.items.is_empty());
        assert_eq!(projected.version, None);
    }

    #[test]
    fn cached_view_falls_back_when_archive_db_cannot_open() {
        let dir = tempfile::tempdir().expect("temporary directory");
        let (mirror_path, mirror) = saved_mirror(dir.path());
        let missing_db_path = dir.path().join("missing").join("archive.sqlite");
        let personal = super::super::zotero::Library::user("0");

        assert_eq!(
            load_cached_zotero_view(&mirror_path, &missing_db_path, &personal),
            mirror.view(&personal)
        );
    }

    /// E1c-1 RED: an empty id is invalid rather than silently personal.
    #[test]
    fn e1c1_empty_library_id_is_invalid() {
        assert!(
            resolve_library(super::super::zotero::LibraryType::User, "   ".to_string()).is_err()
        );
        assert!(resolve_library(super::super::zotero::LibraryType::Group, String::new()).is_err());
    }

    /// E1c-1 TRIANGULATE: valid ids of either kind resolve verbatim.
    #[test]
    fn e1c1_valid_library_ids_resolve_verbatim() {
        let user = resolve_library(super::super::zotero::LibraryType::User, "0".to_string())
            .expect("personal default must resolve");
        assert_eq!(user, super::super::zotero::Library::personal());
        let group = resolve_library(
            super::super::zotero::LibraryType::Group,
            "6680944".to_string(),
        )
        .expect("group test library must resolve");
        assert_eq!(group, super::super::zotero::Library::group("6680944"));
    }

    /// E1c-1 RED: the confirmed catalog stays personal-only; groups read the mirror.
    #[test]
    fn e1c1_confirmed_catalog_applies_to_user_only() {
        let user = super::super::zotero::Library::user("0");
        let group = super::super::zotero::Library::group("6680944");
        assert!(confirmed_catalog_applies(&user));
        assert!(!confirmed_catalog_applies(&group));
    }

    /// E1c-1 RED: the wire speaks camelCase `libraryType`/`libraryId`.
    #[test]
    fn e1c1_wire_params_use_camel_case_library_type_and_id() {
        let parsed: super::super::zotero::Library = serde_json::from_value(serde_json::json!({
            "libraryType": "group",
            "libraryId": "6680944"
        }))
        .unwrap();
        assert_eq!(parsed.library_id, "6680944");
        assert!(
            serde_json::from_value::<super::super::zotero::Library>(serde_json::json!({
                "libraryType": "team",
                "libraryId": "6680944"
            }))
            .is_err()
        );
    }

    #[test]
    fn cached_view_falls_back_when_confirmed_catalog_read_fails() {
        let dir = tempfile::tempdir().expect("temporary directory");
        let (mirror_path, mirror) = saved_mirror(dir.path());
        let db_path = dir.path().join("archive.sqlite");
        let conn = rusqlite::Connection::open(&db_path).expect("open malformed archive");
        for table in [
            "zotero_connections",
            "zotero_libraries",
            "bibliographic_items",
            "zotero_reconciliation_runs",
            "zotero_reconciliation_seen",
            "zotero_item_tombstones",
        ] {
            conn.execute(&format!("CREATE TABLE {table} (id TEXT)"), [])
                .expect("create malformed catalog table");
        }
        drop(conn);

        let personal = super::super::zotero::Library::user("0");
        assert_eq!(
            load_cached_zotero_view(&mirror_path, &db_path, &personal),
            mirror.view(&personal)
        );
    }

    /// E1c-2 RED: personal is always listed first, even with no cache and no catalog.
    #[test]
    fn e1c2_known_libraries_always_lists_personal_first() {
        let dir = tempfile::tempdir().expect("temporary directory");
        let missing_db = dir.path().join("missing").join("archive.sqlite");

        assert_eq!(
            known_libraries(dir.path(), &missing_db),
            vec![super::super::zotero::KnownLibrary {
                library_type: super::super::zotero::LibraryType::User,
                library_id: "0".to_string(),
                name: None,
                source: super::super::zotero::KnownLibrarySource::Personal,
            }]
        );
    }

    fn e1c2_mirror_fixture(dir: &Path, file_name: &str, contents: &str) {
        let cache = dir.join("zotero");
        std::fs::create_dir_all(&cache).expect("create mirror cache");
        std::fs::write(cache.join(file_name), contents).expect("write mirror fixture");
    }

    fn e1c2_catalog_db(db_path: &Path, rows: &[(&str, &str, &str)]) {
        let conn = rusqlite::Connection::open(db_path).expect("open temp catalog");
        conn.execute_batch(
            "CREATE TABLE zotero_libraries (
               id TEXT PRIMARY KEY,
               connection_id TEXT NOT NULL,
               library_type TEXT NOT NULL,
               library_id TEXT NOT NULL,
               name TEXT NOT NULL
             )",
        )
        .expect("create catalog table");
        for (index, (library_type, library_id, name)) in rows.iter().enumerate() {
            conn.execute(
                "INSERT INTO zotero_libraries (id, connection_id, library_type, library_id, name)
                 VALUES (?1, 'c', ?2, ?3, ?4)",
                rusqlite::params![format!("l{index}"), library_type, library_id, name],
            )
            .expect("insert catalog row");
        }
    }

    /// E1c-2 RED: mirror files and catalog rows merge with catalog winning,
    /// filenames alone identify libraries, bad names are skipped.
    #[test]
    fn e1c2_known_libraries_merges_mirror_and_catalog() {
        let dir = tempfile::tempdir().expect("temporary directory");
        // The group payload is garbage on purpose: scanning reads filenames,
        // never item payloads.
        e1c2_mirror_fixture(dir.path(), "library-group-6680944.json", "{ not json");
        e1c2_mirror_fixture(
            dir.path(),
            "library-123.json",
            r#"{"library":"123","version":null,"items":[]}"#,
        );
        e1c2_mirror_fixture(dir.path(), "library-.json", "{}");
        e1c2_mirror_fixture(dir.path(), "notes.txt", "{}");
        let db_path = dir.path().join("archive.sqlite");
        e1c2_catalog_db(&db_path, &[("group", "6680944", "Test Group")]);

        assert_eq!(
            known_libraries(dir.path(), &db_path),
            vec![
                super::super::zotero::KnownLibrary {
                    library_type: super::super::zotero::LibraryType::User,
                    library_id: "0".to_string(),
                    name: None,
                    source: super::super::zotero::KnownLibrarySource::Personal,
                },
                super::super::zotero::KnownLibrary {
                    library_type: super::super::zotero::LibraryType::Group,
                    library_id: "6680944".to_string(),
                    name: Some("Test Group".to_string()),
                    source: super::super::zotero::KnownLibrarySource::Catalog,
                },
                super::super::zotero::KnownLibrary {
                    library_type: super::super::zotero::LibraryType::User,
                    library_id: "123".to_string(),
                    name: None,
                    source: super::super::zotero::KnownLibrarySource::Mirror,
                },
            ]
        );
    }

    /// E1c-2 RED: a catalog table that is absent or malformed contributes
    /// nothing instead of failing.
    #[test]
    fn e1c2_known_libraries_tolerates_missing_catalog_tables() {
        let dir = tempfile::tempdir().expect("temporary directory");
        e1c2_mirror_fixture(
            dir.path(),
            "library-123.json",
            r#"{"library":"123","version":null,"items":[]}"#,
        );
        let db_path = dir.path().join("archive.sqlite");
        rusqlite::Connection::open(&db_path)
            .expect("open temp archive")
            .execute_batch("CREATE TABLE zotero_libraries (id TEXT)")
            .expect("create malformed catalog table");

        assert_eq!(
            known_libraries(dir.path(), &db_path),
            vec![
                super::super::zotero::KnownLibrary {
                    library_type: super::super::zotero::LibraryType::User,
                    library_id: "0".to_string(),
                    name: None,
                    source: super::super::zotero::KnownLibrarySource::Personal,
                },
                super::super::zotero::KnownLibrary {
                    library_type: super::super::zotero::LibraryType::User,
                    library_id: "123".to_string(),
                    name: None,
                    source: super::super::zotero::KnownLibrarySource::Mirror,
                },
            ]
        );
    }

    /// E1c-2 RED: blank ids are `invalid_library`, never a silent personal check.
    #[tokio::test]
    async fn e1c2_check_library_rejects_blank_ids() {
        let error = writing_zotero_check_library(
            super::super::zotero::LibraryType::User,
            "   ".to_string(),
        )
        .await
        .expect_err("blank id must be invalid");
        assert_eq!(error.code, "invalid_library");
    }

    /// E1c-2 TRIANGULATE: personal is never displaced by a mirror file or a
    /// catalog row for user/0; directories, unknown kinds and blank ids are
    /// skipped rather than listed.
    #[test]
    fn e1c2_known_libraries_personal_wins_and_junk_is_skipped() {
        let dir = tempfile::tempdir().expect("temporary directory");
        e1c2_mirror_fixture(
            dir.path(),
            "library-0.json",
            r#"{"library":"0","version":null,"items":[]}"#,
        );
        std::fs::create_dir_all(dir.path().join("zotero").join("library-999.json"))
            .expect("create mirror directory fixture");
        let db_path = dir.path().join("archive.sqlite");
        e1c2_catalog_db(
            &db_path,
            &[
                ("user", "0", "Should Not Win"),
                ("team", "1", "Unknown Kind"),
                ("user", "", "Blank Id"),
            ],
        );

        assert_eq!(
            known_libraries(dir.path(), &db_path),
            vec![super::super::zotero::KnownLibrary {
                library_type: super::super::zotero::LibraryType::User,
                library_id: "0".to_string(),
                name: None,
                source: super::super::zotero::KnownLibrarySource::Personal,
            }]
        );
    }

    /// E1c-3 RED: a blank item key is `invalid_item_key`, never a lookup.
    #[test]
    fn e1c3_item_detail_rejects_blank_item_keys() {
        for blank in [String::new(), "   ".to_string()] {
            let error = resolve_item_key(blank).expect_err("blank item key must be invalid");
            assert_eq!(error.code, "invalid_item_key");
        }
        assert_eq!(
            resolve_item_key("DETAIL1".to_string()).expect("non-blank key"),
            "DETAIL1"
        );
    }

    /// E1c-3 RED: a ficha must not fail because the archive is busy — an
    /// archive that cannot be opened reads `catalog_unavailable`.
    #[test]
    fn e1c3_item_detail_is_unavailable_when_archive_cannot_open() {
        let dir = tempfile::tempdir().expect("temporary directory");
        let missing_db_path = dir.path().join("missing").join("archive.sqlite");
        let personal = super::super::zotero::Library::user("0");

        assert_eq!(
            read_item_detail(&missing_db_path, &personal, "DETAIL1")
                .expect("busy archive must not fail"),
            crate::bibliography::detail::ItemDetail::CatalogUnavailable
        );
    }

    /// E1c-4: with the gate on, URI validation refuses before any open — a
    /// syntactically invalid key is `invalid_item_key`, never a spawn; blank
    /// library ids still resolve first as `invalid_library`.
    #[tokio::test]
    async fn e1c4_open_item_rejects_invalid_key_before_open() {
        let error = writing_zotero_open_item(
            super::super::zotero::LibraryType::Group,
            "6680944".to_string(),
            "nope".to_string(),
        )
        .await
        .expect_err("invalid key must be rejected before any open");
        assert_eq!(error.code, "invalid_item_key");
        let error = writing_zotero_open_item(
            super::super::zotero::LibraryType::Group,
            "   ".to_string(),
            "nope".to_string(),
        )
        .await
        .expect_err("blank library id must be invalid first");
        assert_eq!(error.code, "invalid_library");
    }

    /// E1c-4 RED: identity resolves before the gate — blanks are library/key
    /// errors, not the disabled state.
    #[tokio::test]
    async fn e1c4_open_item_rejects_blank_params() {
        let error = writing_zotero_open_item(
            super::super::zotero::LibraryType::User,
            "   ".to_string(),
            "7EMV3G8H".to_string(),
        )
        .await
        .expect_err("blank library id must be invalid");
        assert_eq!(error.code, "invalid_library");
        let error = writing_zotero_open_item(
            super::super::zotero::LibraryType::User,
            "0".to_string(),
            "   ".to_string(),
        )
        .await
        .expect_err("blank item key must be invalid");
        assert_eq!(error.code, "invalid_item_key");
    }

    /// E1c-4 RED: the command is registered on the Tauri wire (same handler
    /// list that serves `writing_zotero_item_detail`).
    #[test]
    fn e1c4_open_item_is_wired_as_tauri_command() {
        // Fails to compile until the command exists; pins the symbol so a
        // rename breaks here, not in the frontend. Registration itself is
        // verified by `cargo check` on the `generate_handler!` list in lib.rs.
        let handler = writing_zotero_open_item;
        let _ = handler;
    }
}
