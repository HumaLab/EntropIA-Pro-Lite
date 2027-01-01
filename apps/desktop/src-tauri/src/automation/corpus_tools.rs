//! The corpus edit tools' adapter: the services of [`crate::corpus`] under the
//! agent tool contract.
//!
//! Like [`super::jobs`] for processing, no corpus rule lives here: validation,
//! revision fencing and the reserved metadata keys belong to the services the
//! app's own views use. This module adds what only the agent path needs: a
//! required revision on every update, idempotent creation keyed by the
//! client's request id, stable error codes, and the announcement that lets the
//! app's views refresh after a write they did not make (S6).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use rusqlite::{params, params_from_iter, Connection, OptionalExtension};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::approvals::{
    Approval, ApprovalAction, ApprovalRequest, ApprovalStore, DeletePlan, DeleteTarget,
};
use super::jobs::JobsError;
use crate::corpus::{self, CollectionDto, CollectionPatch, CorpusError, ItemPatch};
use crate::processing::repository;
use crate::processing::schema_extract::{self, ExtractionSchema, SchemaField};

/// Longest request id an assistant may send.
const REQUEST_ID_MAX_CHARS: usize = 128;

/// What changed, for the app's views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CorpusChange {
    /// `collection` or `item` for a write to a record that still exists;
    /// `collection_deleted` or `item_deleted` after an approved delete, which
    /// also takes the record's screen away.
    pub kind: &'static str,
    pub id: String,
    /// The collection the changed record belongs to (itself for a collection).
    pub collection_id: String,
}

/// Called after every successful write; installed by the app (an event the
/// views listen to). Never called while a connection is open in a transaction.
pub type CorpusNotifier = Arc<dyn Fn(CorpusChange) + Send + Sync>;

/// The endpoint's announcer of corpus writes.
#[derive(Default)]
pub struct CorpusEvents {
    notifier: Mutex<Option<CorpusNotifier>>,
}

impl CorpusEvents {
    pub fn set_notifier(&self, notifier: CorpusNotifier) {
        if let Ok(mut slot) = self.notifier.lock() {
            *slot = Some(notifier);
        }
    }

    pub fn notify(&self, change: CorpusChange) {
        let notifier = self.notifier.lock().ok().and_then(|slot| slot.clone());
        if let Some(notifier) = notifier {
            notifier(change);
        }
    }
}

/// `collections_create`'s payload.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreatedCollection {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub created_at: i64,
    /// The revision `collections_update` names.
    pub updated_at: i64,
    /// False when this request id already created this collection.
    pub created: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CreatedSchema {
    /// Use `schema:<id>` to process documents with this schema.
    pub id: String,
    pub name: String,
    pub created: bool,
}

/// An item after `items_update`, in the shape `items_get` uses.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdatedItem {
    pub id: String,
    pub title: String,
    pub collection_id: String,
    pub metadata: serde_json::Value,
    pub created_at: i64,
    /// The revision the next update names.
    pub updated_at: i64,
}

fn refusal(code: &'static str, message: impl Into<String>) -> JobsError {
    JobsError {
        code,
        message: message.into(),
    }
}

/// The stable code and Spanish sentence for a refused corpus write. The
/// service's detail names only ids and limits; an unavailable archive's
/// detail may name a path, so it stays in the log.
fn from_corpus(error: CorpusError) -> JobsError {
    match error {
        CorpusError::InvalidArgument(detail) => refusal(
            "invalid_argument",
            format!("La petición no es válida: {detail}."),
        ),
        CorpusError::NotFound(detail) => {
            refusal("not_found", format!("No existe en este archivo: {detail}."))
        }
        CorpusError::RevisionConflict(detail) => refusal(
            super::jobs::ERROR_REVISION_CONFLICT,
            format!("Cambió desde la última lectura ({detail}). Volvé a leerlo y reintentá con su `updatedAt` como `revision`."),
        ),
        CorpusError::Unavailable(detail) => {
            log::warn!(target: "automation", "a corpus write failed: {detail}");
            JobsError::unavailable()
        }
    }
}

fn check_request_id(request_id: &str) -> Result<(), JobsError> {
    if request_id.trim().is_empty()
        || request_id.chars().count() > REQUEST_ID_MAX_CHARS
        || request_id.chars().any(char::is_control)
    {
        return Err(refusal(
            "invalid_argument",
            format!(
                "`requestId` tiene que tener entre 1 y {REQUEST_ID_MAX_CHARS} caracteres visibles."
            ),
        ));
    }
    Ok(())
}

fn payload_hash(parts: &[&str]) -> String {
    hex::encode(Sha256::digest(parts.join("\u{0}").as_bytes()))
}

/// What an assistant proposes for one page.
pub struct TextReplacement {
    pub item_id: String,
    pub asset_id: String,
    /// The page's `textHash` as the assistant read it.
    pub text_hash: String,
    pub text: String,
}

/// Most files one import request may list.
pub const MAX_IMPORT_FILES: usize = 200;

/// Most documents one delete request may name (D11 e).
pub const MAX_DELETE_ITEMS: usize = 200;

/// Document titles a delete approval lists; `files` carries the total.
pub const MAX_DELETE_TITLES: usize = 20;

/// Most files `import_sources_list` shows per folder (per page).
pub const MAX_LISTED_FILES: usize = 500;

/// What `import_sources_list` asks: every field is optional. Without any, each
/// enabled folder answers with its first page (D3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportSourcesQuery {
    /// One of the folders the tool lists, as it returned it. Without it every
    /// folder answers; with it only that one does, and `cursor` and `subfolder`
    /// apply to it.
    pub folder: Option<String>,
    /// A relative path below `folder` (only when the folder includes its
    /// subfolders): only that subtree answers.
    pub subfolder: Option<String>,
    /// The `nextCursor` of a previous answer, to continue that folder's list.
    pub cursor: Option<String>,
    /// Files per page, 1 to [`MAX_LISTED_FILES`].
    pub limit: Option<usize>,
}

/// One importable file, as the assistant sees it.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceSummary {
    pub name: String,
    /// The path below the folder's root, `/`-separated
    /// (`Fondo/Caja 2/f2.jpg`); the file's own name when it sits directly
    /// inside the folder. An entry of `documents_import` may carry it back.
    pub relative_path: String,
    pub kind: crate::corpus::ingest::FileKind,
    pub size_bytes: u64,
    pub modified_at: Option<i64>,
}

/// One direct subfolder and how many supported files it holds beneath it
/// (`Fondo`, 4): the per-subfolder counts D3 asks for.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceSubfolder {
    /// The path below the folder's root, `/`-separated, as `subfolder` takes
    /// it back (only when the folder includes its subfolders).
    pub path: String,
    pub files: usize,
}

/// One enabled folder and its importable files: the page of files the query
/// asked for, plus what the whole view holds (D3).
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceFolder {
    pub path: String,
    /// Whether the folder includes its subfolders.
    pub recursive: bool,
    pub files: Vec<SourceSummary>,
    /// Supported files the whole view holds (the folder, or the subtree
    /// `subfolder` named). At most [`crate::corpus::ingest::MAX_FOLDER_IMPORT_FILES`].
    pub total: usize,
    /// The walk hit its cap: more supported files exist than were counted.
    pub truncated: bool,
    /// When more pages follow the files listed here, the `cursor` that asks
    /// for them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// Each direct subfolder that holds supported files, with its count.
    pub subfolders: Vec<SourceSubfolder>,
    /// Supported files in subfolders the folder does not include (always `0`
    /// for a recursive folder): the hint to offer turning the option on.
    pub nested_outside: usize,
}

/// `import_sources_list`'s payload.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportSources {
    pub folders: Vec<SourceFolder>,
}

/// What an assistant asks to import.
pub struct ImportRequest {
    pub collection_id: String,
    pub folder: String,
    pub files: Vec<String>,
}

/// What the in-app help chat asks to import: each entry of `files` is a full
/// path the owner wrote in the chat, a relative path below a folder that
/// includes its subfolders (as `import_sources_list` names nested ones), or
/// the name of a file directly inside one enabled folder.
pub struct NamedImportRequest {
    pub collection_id: String,
    /// An optional folder for the plain names; the help chat only sees
    /// enabled folders as `[carpeta]`, so a folder that is not a real path is
    /// ignored and the name is looked up in every enabled folder.
    pub folder: Option<String>,
    pub files: Vec<String>,
}

/// The data directory of the archive at `db_path`: it holds the database and
/// `assets/`.
fn data_dir_of(db_path: &std::path::Path) -> Result<PathBuf, JobsError> {
    db_path
        .parent()
        .map(std::path::Path::to_path_buf)
        .ok_or_else(JobsError::unavailable)
}

fn placeholders(count: usize) -> String {
    (1..=count)
        .map(|index| format!("?{index}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The opaque `cursor` of one folder's list: the offset to resume and the
/// total the answer was counted with, so the next page only serves the same
/// snapshot (`p20of5`).
fn encode_cursor(offset: usize, total: usize) -> String {
    format!("p{offset}of{total}")
}

/// Read a cursor back. Anything but a cursor this app wrote is refused, so
/// garbage never becomes an offset (D3).
fn decode_cursor(cursor: &str) -> Result<(usize, usize), JobsError> {
    let invalid = || {
        refusal(
            "invalid_argument",
            "`cursor` no es válido: usá el `nextCursor` que devolvió la respuesta anterior, sin cambiarlo.",
        )
    };
    let rest = cursor.strip_prefix('p').ok_or_else(invalid)?;
    let (offset, total) = rest.split_once("of").ok_or_else(invalid)?;
    let number = |part: &str| -> Option<usize> {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    let offset = number(offset).ok_or_else(invalid)?;
    let total = number(total).ok_or_else(invalid)?;
    if offset > total {
        return Err(invalid());
    }
    Ok((offset, total))
}

/// One folder's answer (D3): the page `offset..offset + limit` of its
/// supported files, checked like any import source, with the whole view's
/// `total` and the per-subfolder counts beside it. `subtree` restricts the
/// view (`None` for the whole folder) and the cursor resumes a previous
/// answer of the same snapshot; a changed folder refuses the stale cursor.
fn list_source_folder(
    folder: &crate::corpus::ingest::ImportFolder,
    subtree: Option<&(std::path::PathBuf, String)>,
    cursor: Option<(usize, usize)>,
    limit: usize,
    folders: &[crate::corpus::ingest::ImportFolder],
    data_dir: &std::path::Path,
) -> Result<SourceFolder, JobsError> {
    use crate::corpus::ingest::{check_source, SourceLimits};
    let (walk_root, prefix) = subtree
        .map(|(root, prefix)| (root.clone(), prefix.clone()))
        .unwrap_or((folder.path.clone(), String::new()));
    let walk = crate::corpus::ingest::walk_import_folder(
        &walk_root,
        folder.recursive,
        crate::corpus::ingest::MAX_FOLDER_IMPORT_FILES,
    );
    let limits = SourceLimits::default();
    let mut files: Vec<(crate::corpus::ingest::SourceFile, String)> = Vec::new();
    for (path, relative) in &walk.files {
        // A file the import could not read (it vanished, it stopped being
        // allowed) is not offered; the rest keep the walk's relative path.
        if let Ok(source) = check_source(&path.to_string_lossy(), folders, data_dir, &limits) {
            files.push((source, format!("{prefix}{relative}")));
        }
    }
    let total = files.len();
    let truncated = walk.truncated;
    let (offset, cursor_total) = cursor.unwrap_or((0, total));
    if cursor_total != total || offset > total {
        return Err(refusal(
            "invalid_argument",
            "La carpeta cambió desde que te di ese `cursor`: pedila de nuevo sin `cursor` para empezar la lista de nuevo.",
        ));
    }
    let page_end = (offset + limit).min(total);
    let next_cursor = (page_end < total).then(|| encode_cursor(page_end, total));
    let subfolders = if folder.recursive {
        // The walk already named every file from the root down: its first
        // component is the direct subfolder it came from.
        let mut counts: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for (_, relative) in &files {
            if let Some((head, _)) = relative.split_once('/') {
                *counts.entry(head.to_string()).or_default() += 1;
            }
        }
        counts
            .into_iter()
            .map(|(path, count)| SourceSubfolder { path, files: count })
            .collect()
    } else {
        crate::corpus::ingest::subfolders_of(&folder.path)
            .into_iter()
            .filter_map(|name| {
                let (count, _) = crate::corpus::ingest::count_supported_files(
                    &folder.path.join(&name),
                    crate::corpus::ingest::MAX_FOLDER_IMPORT_FILES,
                );
                (count > 0).then_some(SourceSubfolder {
                    path: name,
                    files: count,
                })
            })
            .collect()
    };
    Ok(SourceFolder {
        path: folder.path.to_string_lossy().to_string(),
        recursive: folder.recursive,
        files: files[offset..page_end]
            .iter()
            .map(|(source, relative)| SourceSummary {
                name: source.name.clone(),
                relative_path: relative.clone(),
                kind: source.kind,
                size_bytes: source.size_bytes,
                modified_at: source.modified_at,
            })
            .collect(),
        total,
        truncated,
        next_cursor,
        subfolders,
        nested_outside: walk.nested_outside,
    })
}

/// Collections the documents belong to, by name, each with one of them, so the
/// app can refresh every collection a delete touches.
fn delete_targets(
    conn: &Connection,
    item_ids: &[String],
) -> Result<(Vec<String>, Vec<DeleteTarget>), JobsError> {
    let sql = format!(
        "SELECT c.id, c.name, MIN(i.id) FROM items i
         JOIN collections c ON c.id = i.collection_id
         WHERE i.id IN ({})
         GROUP BY c.id, c.name
         ORDER BY c.name COLLATE NOCASE, c.id",
        placeholders(item_ids.len())
    );
    let mut statement = conn.prepare(&sql).map_err(|_| JobsError::unavailable())?;
    let rows = statement
        .query_map(params_from_iter(item_ids), |row| {
            Ok((
                row.get::<_, String>(1)?,
                DeleteTarget {
                    collection_id: row.get(0)?,
                    item_id: row.get(2)?,
                },
            ))
        })
        .map_err(|_| JobsError::unavailable())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| JobsError::unavailable())?;
    Ok(rows.into_iter().unzip())
}

/// The first `limit` titles of these documents, so the dialog can name them.
fn delete_titles(
    conn: &Connection,
    item_ids: &[String],
    limit: usize,
) -> Result<Vec<String>, JobsError> {
    let sql = format!(
        "SELECT title FROM items WHERE id IN ({})
         ORDER BY title COLLATE NOCASE, id LIMIT {limit}",
        placeholders(item_ids.len())
    );
    let mut statement = conn.prepare(&sql).map_err(|_| JobsError::unavailable())?;
    let titles = statement
        .query_map(params_from_iter(item_ids), |row| row.get::<_, String>(0))
        .map_err(|_| JobsError::unavailable())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| JobsError::unavailable())?;
    Ok(titles)
}

/// The first `limit` titles of a collection's documents.
fn collection_titles(
    conn: &Connection,
    collection_id: &str,
    limit: usize,
) -> Result<Vec<String>, JobsError> {
    let mut statement = conn
        .prepare(
            "SELECT title FROM items WHERE collection_id = ?1
             ORDER BY title COLLATE NOCASE, id LIMIT ?2",
        )
        .map_err(|_| JobsError::unavailable())?;
    let titles = statement
        .query_map(params![collection_id, limit as i64], |row| {
            row.get::<_, String>(0)
        })
        .map_err(|_| JobsError::unavailable())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| JobsError::unavailable())?;
    Ok(titles)
}

/// One document of a collection, for the app to refresh it afterwards.
fn first_item_id(conn: &Connection, collection_id: &str) -> Result<Option<String>, JobsError> {
    conn.query_row(
        "SELECT id FROM items WHERE collection_id = ?1 ORDER BY id LIMIT 1",
        [collection_id],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .map_err(|_| JobsError::unavailable())
}

/// Characters of a proposed text the owner's dialog shows.
const PREVIEW_CHARS: usize = 400;

/// `documents_index`'s payload.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct IndexedItem {
    pub item_id: String,
    pub indexed: bool,
}

fn sha256_hex(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

/// The corpus of one archive, as the edit tools see it.
#[derive(Clone)]
pub struct CorpusArchive {
    db_path: PathBuf,
    events: Arc<CorpusEvents>,
}

impl CorpusArchive {
    pub fn new(db_path: impl Into<PathBuf>, events: Arc<CorpusEvents>) -> Self {
        Self {
            db_path: db_path.into(),
            events,
        }
    }

    fn connection(&self) -> Result<Connection, JobsError> {
        crate::db::open::open_archive_connection(&self.db_path).map_err(|error| {
            log::warn!(target: "automation", "could not open the archive for a corpus write: {error}");
            JobsError::unavailable()
        })
    }

    /// Create a collection once per client request id: a retry with the same
    /// arguments returns the same collection, other arguments are refused.
    pub fn create_collection(
        &self,
        client_id: &str,
        request_id: &str,
        name: &str,
        description: Option<&str>,
    ) -> Result<CreatedCollection, JobsError> {
        let hash = payload_hash(&["collection_create", name, description.unwrap_or("")]);
        let (mut answer, created) =
            self.create_once(client_id, request_id, "collection_create", &hash, |tx| {
                let created: CollectionDto =
                    corpus::create_collection(tx, name, description, None).map_err(from_corpus)?;
                Ok(CreatedCollection {
                    id: created.id,
                    name: created.name,
                    description: created.description,
                    created_at: created.created_at,
                    updated_at: created.updated_at,
                    created: true,
                })
            })?;
        answer.created = created;
        if created {
            self.events.notify(CorpusChange {
                kind: "collection",
                id: answer.id.clone(),
                collection_id: answer.id.clone(),
            });
        }
        Ok(answer)
    }

    pub fn create_schema(
        &self,
        client_id: &str,
        request_id: &str,
        name: String,
        fields: Vec<SchemaField>,
    ) -> Result<CreatedSchema, JobsError> {
        let payload =
            serde_json::to_string(&(&name, &fields)).map_err(|_| JobsError::unavailable())?;
        let kind = "extraction_schema_create";
        let hash = payload_hash(&[kind, &payload]);
        let (mut answer, created) = self.create_once(client_id, request_id, kind, &hash, |tx| {
            let mut schema = ExtractionSchema {
                id: String::new(),
                name,
                fields,
                model: String::new(),
                clarifications: None,
                output_example_json: None,
            };
            schema_extract::prepare_schema(&mut schema);
            schema_extract::store_schema_in_transaction(tx, &schema, repository::now_ms())
                .map_err(|detail| {
                    if detail.starts_with("invalid_schema:") {
                        from_corpus(CorpusError::InvalidArgument(detail))
                    } else {
                        from_corpus(CorpusError::Unavailable(detail))
                    }
                })?;
            Ok(CreatedSchema {
                id: schema.id,
                name: schema.name,
                created: true,
            })
        })?;
        answer.created = created;
        Ok(answer)
    }

    /// Serialize lookup, creation and response recording across concurrent callers.
    fn create_once<T: Serialize + serde::de::DeserializeOwned>(
        &self,
        client_id: &str,
        request_id: &str,
        kind: &str,
        hash: &str,
        create: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<T, JobsError>,
    ) -> Result<(T, bool), JobsError> {
        check_request_id(request_id)?;
        let key = format!("agent:{client_id}:{request_id}");
        let mut conn = self.connection()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|_| JobsError::unavailable())?;
        let (answer, created) = if let Some(previous) = repository::find_request(&tx, &key)
            .map_err(|error| from_corpus(CorpusError::Unavailable(error)))?
        {
            if previous.payload_hash != hash {
                return Err(refusal(
                    "invalid_argument",
                    format!(
                        "El pedido {request_id} ya se usó con otros datos: usá otro `requestId`."
                    ),
                ));
            }
            let stored = previous
                .response_json
                .as_deref()
                .and_then(|json| serde_json::from_str(json).ok())
                .ok_or_else(JobsError::unavailable)?;
            (stored, false)
        } else {
            let answer = create(&tx)?;
            let json = serde_json::to_string(&answer).map_err(|_| JobsError::unavailable())?;
            repository::record_request(&tx, &key, kind, None, hash, &json, repository::now_ms())
                .map_err(|error| from_corpus(CorpusError::Unavailable(error)))?;
            (answer, true)
        };
        tx.commit().map_err(|_| JobsError::unavailable())?;
        Ok((answer, created))
    }

    /// Ask the owner to replace one page's recognized text. Everything that
    /// can be refused is refused here, before a dialog opens: an unknown or
    /// foreign file, a page without recognized text (audio), a text that
    /// changed since it was read, an empty or unchanged proposal.
    pub fn request_text_replacement(
        &self,
        approvals: &ApprovalStore,
        client_id: &str,
        client_name: &str,
        proposal: &TextReplacement,
    ) -> Result<Approval, JobsError> {
        let TextReplacement {
            item_id,
            asset_id,
            text_hash,
            text,
        } = proposal;
        let (item_id, asset_id, text_hash, text) = (
            item_id.as_str(),
            asset_id.as_str(),
            text_hash.as_str(),
            text.as_str(),
        );
        let max = corpus::MAX_PAGE_TEXT_CHARS;
        if text.trim().is_empty() || text.chars().count() > max {
            return Err(refusal(
                "invalid_argument",
                format!("El texto nuevo tiene que tener entre 1 y {max} caracteres."),
            ));
        }
        let conn = self.connection()?;
        let collection: Option<String> = conn
            .query_row(
                "SELECT c.name FROM assets a
                 JOIN items i ON i.id = a.item_id
                 JOIN collections c ON c.id = i.collection_id
                 WHERE a.id = ?1 AND a.item_id = ?2",
                params![asset_id, item_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|_| JobsError::unavailable())?;
        let collection = collection.ok_or_else(|| {
            refusal(
                "not_found",
                format!("El ítem «{item_id}» no tiene un archivo con el id «{asset_id}»."),
            )
        })?;
        let current: Option<String> = conn
            .query_row(
                "SELECT text_content FROM extractions WHERE asset_id = ?1
                 ORDER BY created_at DESC, id DESC LIMIT 1",
                params![asset_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|_| JobsError::unavailable())?;
        let Some(current) = current.filter(|text| !text.trim().is_empty()) else {
            return Err(refusal(
                "invalid_argument",
                "Esta página no tiene texto reconocido que reemplazar (una transcripción de audio no se puede reemplazar así).",
            ));
        };
        if sha256_hex(&current) != text_hash {
            return Err(refusal(
                super::jobs::ERROR_REVISION_CONFLICT,
                "El texto de la página cambió desde que lo leíste: volvé a leerlo con documents_get_text y usá su `textHash`.",
            ));
        }
        if current == text {
            return Err(refusal(
                "invalid_argument",
                "El texto nuevo es igual al actual: no hay nada que reemplazar.",
            ));
        }
        Ok(approvals.request(ApprovalRequest {
            client_id: client_id.to_string(),
            client_name: client_name.to_string(),
            action: ApprovalAction::ReplaceText {
                item_id: item_id.to_string(),
                asset_id: asset_id.to_string(),
                text_hash: text_hash.to_string(),
                new_text_hash: sha256_hex(text),
            },
            job_id: String::new(),
            revision: 0,
            operations: vec!["replace_text".to_string()],
            collections: vec![collection],
            files: 1,
            preview: Some(text.chars().take(PREVIEW_CHARS).collect()),
            text: Some(text.to_string()),
            import_plan: None,
            import_folders: Vec::new(),
            delete: None,
            research_request: None,
        }))
    }

    /// The supported files of the enabled folders, as the query asks: without
    /// arguments, the first page of every folder; with `folder`, that folder
    /// only (restricted to `subfolder` when it includes its subfolders),
    /// paged with `limit` and `cursor` (D3). Everything that can be refused is
    /// refused before any folder is read.
    pub fn import_sources(
        &self,
        folders: &[crate::corpus::ingest::ImportFolder],
        query: &ImportSourcesQuery,
    ) -> Result<ImportSources, JobsError> {
        let limit = match query.limit {
            None => MAX_LISTED_FILES,
            Some(limit) if (1..=MAX_LISTED_FILES).contains(&limit) => limit,
            Some(_) => {
                return Err(refusal(
                    "invalid_argument",
                    format!("`limit` tiene que estar entre 1 y {MAX_LISTED_FILES}."),
                ))
            }
        };
        let named = query
            .folder
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(|name| {
                let real = std::fs::canonicalize(name)
                    .ok()
                    .map(crate::path_utils::normalize_windows_path);
                folders
                    .iter()
                    .find(|folder| {
                        real.as_deref().is_some_and(|real| {
                            crate::corpus::ingest::same_folder(&folder.path, real)
                        })
                    })
                    .ok_or_else(|| {
                        refusal(
                            "invalid_argument",
                            "Esa carpeta no está habilitada para importar: usá una de las que lista import_sources_list.",
                        )
                    })
            })
            .transpose()?;
        if query.subfolder.is_some() && named.is_none() {
            return Err(refusal(
                "invalid_argument",
                "`subfolder` necesita también `folder`: una subcarpeta se pide de una carpeta habilitada.",
            ));
        }
        let cursor = query
            .cursor
            .as_deref()
            .map(str::trim)
            .filter(|cursor| !cursor.is_empty())
            .map(decode_cursor)
            .transpose()?;
        if cursor.is_some() && named.is_none() {
            return Err(refusal(
                "invalid_argument",
                "`cursor` necesita también `folder`: sigue la lista de una carpeta puntual.",
            ));
        }
        let data_dir = data_dir_of(&self.db_path)?;
        // The subtree the query restricted the view to, still named from the
        // folder's root down so its entries feed `documents_import` back.
        let subtree = match (
            named,
            query
                .subfolder
                .as_deref()
                .map(str::trim)
                .filter(|sub| !sub.is_empty()),
        ) {
            (Some(folder), Some(sub)) => {
                if !folder.recursive {
                    return Err(refusal(
                        "invalid_argument",
                        format!(
                            "«{}» no incluye subcarpetas: el dueño puede activar «Incluir subcarpetas» para esa carpeta en Configuración › Asistentes.",
                            folder.path.display()
                        ),
                    ));
                }
                let subtree =
                    crate::corpus::ingest::resolve_relative(folder, sub).map_err(|_| {
                        refusal(
                            "invalid_argument",
                            format!("«{sub}» no es una ruta relativa válida dentro de la carpeta."),
                        )
                    })?;
                if !subtree.is_dir() {
                    return Err(refusal(
                        "invalid_argument",
                        format!("«{sub}» no es una subcarpeta de la carpeta habilitada."),
                    ));
                }
                Some((subtree, format!("{sub}/")))
            }
            _ => None,
        };
        let mut listed = Vec::new();
        for folder in folders {
            if let Some(named) = named {
                if !std::ptr::eq(folder, named) {
                    continue;
                }
            }
            // Only a stale cursor refuses here; a folder that vanished lists
            // as empty, like one that cannot be read.
            listed.push(list_source_folder(
                folder,
                subtree.as_ref(),
                cursor,
                limit,
                folders,
                &data_dir,
            )?);
        }
        Ok(ImportSources { folders: listed })
    }

    /// Ask the owner to import files from one enabled folder into a
    /// collection. Every file is checked first; one that cannot be imported
    /// refuses the whole request, so the dialog only ever lists real files.
    pub fn request_import(
        &self,
        approvals: &ApprovalStore,
        client_id: &str,
        client_name: &str,
        folders: &[crate::corpus::ingest::ImportFolder],
        request: &ImportRequest,
    ) -> Result<Approval, JobsError> {
        use crate::corpus::ingest::{check_source, SourceLimits};
        if request.files.is_empty() || request.files.len() > MAX_IMPORT_FILES {
            return Err(refusal(
                "invalid_argument",
                format!("`files` tiene que nombrar entre 1 y {MAX_IMPORT_FILES} archivos."),
            ));
        }
        let collection = self.collection_name(&request.collection_id)?;
        let folder = std::fs::canonicalize(&request.folder)
            .ok()
            .map(crate::path_utils::normalize_windows_path)
            .and_then(|real| {
                folders
                    .iter()
                    .find(|folder| crate::corpus::ingest::same_folder(&folder.path, &real))
            })
            .ok_or_else(|| {
                refusal(
                    "invalid_argument",
                    "Esa carpeta no está habilitada para importar: usá una de las que lista import_sources_list.",
                )
            })?;
        let data_dir = data_dir_of(&self.db_path)?;
        let mut names = request.files.clone();
        names.sort();
        names.dedup();
        let mut plan = Vec::with_capacity(names.len());
        for name in &names {
            let source = if name.contains('/') || name.contains('\\') {
                // A relative entry (S3): only below a folder that includes its
                // subfolders, and only as a plain path of file names (D2).
                let nested = crate::corpus::ingest::resolve_relative(folder, name).map_err(|_| {
                    refusal(
                        "invalid_argument",
                        format!(
                            "«{name}» no es una ruta relativa válida dentro de la carpeta: subcarpetas solo si «{}» tiene «Incluir subcarpetas» activo, y sin `..`, sin `.`, sin rutas absolutas ni unidades.",
                            folder.path.display()
                        ),
                    )
                })?;
                check_source(
                    &nested.to_string_lossy(),
                    folders,
                    &data_dir,
                    &SourceLimits::default(),
                )
            } else {
                let plain = !name.is_empty() && name != "." && name != "..";
                if !plain {
                    return Err(refusal(
                        "invalid_argument",
                        format!("«{name}» no es un nombre de archivo de la carpeta (sin subcarpetas ni rutas)."),
                    ));
                }
                check_source(
                    &folder.path.join(name).to_string_lossy(),
                    folders,
                    &data_dir,
                    &SourceLimits::default(),
                )
            };
            let source = source.map_err(|reason| {
                let code = reason.split(':').next().unwrap_or("invalid");
                refusal(
                    "invalid_argument",
                    format!("«{name}» no se puede importar ({code}): revisá la lista de import_sources_list."),
                )
            })?;
            plan.push(source);
        }
        Ok(approvals.request(import_approval_request(
            client_id,
            client_name,
            &request.collection_id,
            collection,
            plan,
            folders,
        )))
    }

    /// Ask the owner to import files the in-app help chat named (never an
    /// external assistant: the MCP tool keeps its enabled-folder rule). A full
    /// path is taken as the owner wrote it; a plain name must match exactly
    /// one file directly inside the enabled folders. Every file is checked
    /// first and one that cannot be imported refuses the whole request, so the
    /// dialog only ever lists real files; the owner approves that list.
    pub fn request_named_import(
        &self,
        approvals: &ApprovalStore,
        client_id: &str,
        client_name: &str,
        folders: &[crate::corpus::ingest::ImportFolder],
        request: &NamedImportRequest,
    ) -> Result<Approval, JobsError> {
        use crate::corpus::ingest::{check_named_source, SourceLimits};
        if request.files.is_empty() || request.files.len() > MAX_IMPORT_FILES {
            return Err(refusal(
                "invalid_argument",
                format!("`files` tiene que nombrar entre 1 y {MAX_IMPORT_FILES} archivos."),
            ));
        }
        let collection = self.collection_name(&request.collection_id)?;
        let folder = request
            .folder
            .as_deref()
            .map(str::trim)
            .filter(|folder| std::path::Path::new(folder).is_absolute())
            .map(PathBuf::from);
        let data_dir = data_dir_of(&self.db_path)?;
        let limits = SourceLimits::default();
        let mut plan: Vec<crate::corpus::ingest::SourceFile> =
            Vec::with_capacity(request.files.len());
        for entry in &request.files {
            let path = resolve_named_file(entry.trim(), folder.as_deref(), folders)?;
            let source = check_named_source(&path.to_string_lossy(), &data_dir, &limits)
                .map_err(|reason| {
                    let code = reason.split(':').next().unwrap_or("invalid");
                    let name = path
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_default();
                    refusal(
                        "invalid_argument",
                        format!("«{name}» no se puede importar ({code}): tiene que ser un PDF, una imagen o un audio que exista y que no sea parte del archivo de EntropIA."),
                    )
                })?;
            if !plan.iter().any(|planned| planned.path == source.path) {
                plan.push(source);
            }
        }
        plan.sort_by(|a, b| a.path.cmp(&b.path));
        // The owner named every path itself, so the dialog never shows a
        // relative path for a help-chat import.
        Ok(approvals.request_named_import(import_approval_request(
            client_id,
            client_name,
            &request.collection_id,
            collection,
            plan,
            &[],
        )))
    }

    /// The name of one collection, or the refusal for an unknown id.
    fn collection_name(&self, collection_id: &str) -> Result<String, JobsError> {
        let conn = self.connection()?;
        let collection: Option<String> = conn
            .query_row(
                "SELECT name FROM collections WHERE id = ?1",
                params![collection_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|_| JobsError::unavailable())?;
        collection.ok_or_else(|| {
            refusal(
                "not_found",
                format!("No existe una colección con el id «{collection_id}»."),
            )
        })
    }

    /// Ask the owner to delete documents (D11 e). Everything that can be
    /// refused is refused here, before a dialog opens: an empty or oversized
    /// list, a blank id and an unknown one. The approval carries the exact set
    /// (ids sorted, and the fence over each one's revision and asset count),
    /// the impact, the collections and the first titles, never a path.
    pub fn request_items_deletion(
        &self,
        approvals: &ApprovalStore,
        client_id: &str,
        client_name: &str,
        item_ids: &[String],
    ) -> Result<Approval, JobsError> {
        if item_ids.is_empty() || item_ids.len() > MAX_DELETE_ITEMS {
            return Err(refusal(
                "invalid_argument",
                format!("`itemIds` tiene que nombrar entre 1 y {MAX_DELETE_ITEMS} documentos."),
            ));
        }
        let conn = self.connection()?;
        // The service dedupes and checks the ids; sorting makes the set
        // canonical, so any order is the same request.
        let mut item_ids = corpus::normalized_item_ids(item_ids).map_err(from_corpus)?;
        item_ids.sort();
        let scope = corpus::DeleteScope::Items(item_ids.clone());
        let impact = corpus::delete_impact(&conn, &scope).map_err(from_corpus)?;
        let set_hash = corpus::delete_fence(&conn, &scope).map_err(from_corpus)?;
        let (collections, targets) = delete_targets(&conn, &item_ids)?;
        let titles = delete_titles(&conn, &item_ids, MAX_DELETE_TITLES)?;
        Ok(approvals.request(ApprovalRequest {
            client_id: client_id.to_string(),
            client_name: client_name.to_string(),
            action: ApprovalAction::DeleteItems { item_ids, set_hash },
            job_id: String::new(),
            revision: 0,
            operations: vec!["delete_items".to_string()],
            collections,
            files: impact.documents,
            preview: None,
            text: None,
            import_plan: None,
            import_folders: Vec::new(),
            delete: Some(DeletePlan {
                impact,
                titles,
                targets,
            }),
            research_request: None,
        }))
    }

    /// Ask the owner to delete one collection and everything it holds. An
    /// unknown collection is a `not_found` refusal and opens no dialog.
    pub fn request_collection_deletion(
        &self,
        approvals: &ApprovalStore,
        client_id: &str,
        client_name: &str,
        collection_id: &str,
    ) -> Result<Approval, JobsError> {
        let conn = self.connection()?;
        let scope = corpus::DeleteScope::Collection(collection_id.to_string());
        let impact = corpus::delete_impact(&conn, &scope).map_err(from_corpus)?;
        let set_hash = corpus::delete_fence(&conn, &scope).map_err(from_corpus)?;
        let name: String = conn
            .query_row(
                "SELECT name FROM collections WHERE id = ?1",
                params![collection_id],
                |row| row.get(0),
            )
            .map_err(|_| JobsError::unavailable())?;
        let titles = collection_titles(&conn, collection_id, MAX_DELETE_TITLES)?;
        let first = first_item_id(&conn, collection_id)?.unwrap_or_default();
        Ok(approvals.request(ApprovalRequest {
            client_id: client_id.to_string(),
            client_name: client_name.to_string(),
            action: ApprovalAction::DeleteCollection {
                collection_id: collection_id.to_string(),
                set_hash,
            },
            job_id: String::new(),
            revision: 0,
            operations: vec!["delete_collection".to_string()],
            collections: vec![name],
            files: impact.documents,
            preview: None,
            text: None,
            import_plan: None,
            import_folders: Vec::new(),
            delete: Some(DeletePlan {
                impact,
                titles,
                targets: vec![DeleteTarget {
                    collection_id: collection_id.to_string(),
                    item_id: first,
                }],
            }),
            research_request: None,
        }))
    }

    /// Refresh one item's search entry.
    pub fn reindex(&self, item_id: &str) -> Result<IndexedItem, JobsError> {
        let conn = self.connection()?;
        corpus::reindex_item(&conn, item_id).map_err(from_corpus)?;
        Ok(IndexedItem {
            item_id: item_id.to_string(),
            indexed: true,
        })
    }

    /// Rename or re-describe a collection at the revision the assistant read.
    pub fn update_collection(
        &self,
        collection_id: &str,
        revision: i64,
        patch: &CollectionPatch,
    ) -> Result<CollectionDto, JobsError> {
        let conn = self.connection()?;
        let updated = corpus::update_collection(&conn, collection_id, patch, Some(revision))
            .map_err(from_corpus)?;
        self.events.notify(CorpusChange {
            kind: "collection",
            id: updated.id.clone(),
            collection_id: updated.id.clone(),
        });
        Ok(updated)
    }

    /// Retitle an item or replace its metadata fields at the revision the
    /// assistant read; the app's reserved keys are kept and cannot be written.
    pub fn update_item(
        &self,
        item_id: &str,
        revision: i64,
        title: Option<String>,
        metadata: Option<BTreeMap<String, String>>,
    ) -> Result<UpdatedItem, JobsError> {
        let conn = self.connection()?;
        let patch = ItemPatch {
            title,
            metadata,
            metadata_json: None,
        };
        let updated =
            corpus::update_item(&conn, item_id, &patch, Some(revision)).map_err(from_corpus)?;
        self.events.notify(CorpusChange {
            kind: "item",
            id: updated.id.clone(),
            collection_id: updated.collection_id.clone(),
        });
        let metadata = updated
            .metadata
            .as_deref()
            .and_then(|json| serde_json::from_str(json).ok())
            .unwrap_or(serde_json::Value::Null);
        Ok(UpdatedItem {
            id: updated.id,
            title: updated.title,
            collection_id: updated.collection_id,
            metadata: visible_metadata(metadata),
            created_at: updated.created_at,
            updated_at: updated.updated_at,
        })
    }
}

/// What an assistant sees of an item's metadata after an edit: its own
/// fields. The reserved keys are the app's bookkeeping and stay stored.
fn visible_metadata(metadata: serde_json::Value) -> serde_json::Value {
    match metadata {
        serde_json::Value::Object(map) => serde_json::Value::Object(
            map.into_iter()
                .filter(|(key, _)| !key.starts_with(corpus::commands::RESERVED_METADATA_PREFIX))
                .collect(),
        ),
        other => other,
    }
}

/// The approval request for one checked import plan, bound to the exact
/// files (path, size, modification time) it lists.
fn import_approval_request(
    client_id: &str,
    client_name: &str,
    collection_id: &str,
    collection: String,
    plan: Vec<crate::corpus::ingest::SourceFile>,
    folders: &[crate::corpus::ingest::ImportFolder],
) -> ApprovalRequest {
    let mut digest = Sha256::new();
    digest.update(collection_id.as_bytes());
    for file in &plan {
        digest.update(b"\0");
        digest.update(file.path.to_string_lossy().as_bytes());
        digest.update(format!("|{}|{:?}", file.size_bytes, file.modified_at).as_bytes());
    }
    let plan_hash = hex::encode(digest.finalize());
    ApprovalRequest {
        client_id: client_id.to_string(),
        client_name: client_name.to_string(),
        action: ApprovalAction::ImportFiles {
            collection_id: collection_id.to_string(),
            files: plan.len(),
            plan_hash,
        },
        job_id: String::new(),
        revision: 0,
        operations: vec!["import_files".to_string()],
        collections: vec![collection],
        files: plan.len() as i64,
        preview: None,
        text: None,
        import_plan: Some(plan),
        import_folders: folders.to_vec(),
        delete: None,
        research_request: None,
    }
}

/// Where one entry of a help-chat import points: a full path as written, a
/// plain name inside `folder` when that is a real path, a relative path below
/// a folder that includes its subfolders (S7: the chat sees `relativePath`
/// entries from import_sources_list), or else the one enabled folder that
/// holds a file with that name.
fn resolve_named_file(
    entry: &str,
    folder: Option<&std::path::Path>,
    folders: &[crate::corpus::ingest::ImportFolder],
) -> Result<PathBuf, JobsError> {
    if entry.is_empty() || entry == "." || entry == ".." {
        return Err(refusal(
            "invalid_argument",
            "Cada entrada de `files` tiene que ser una ruta completa o el nombre de un archivo.",
        ));
    }
    let as_path = std::path::Path::new(entry);
    if as_path.is_absolute() {
        return Ok(as_path.to_path_buf());
    }
    if entry.contains('/') || entry.contains('\\') {
        // A relative path below an enabled root: only a folder that includes
        // its subfolders can hold it, resolved by the same rules the listing
        // names files with (D2), and kept only when its real path stays
        // below that root: a link inside the folder must not lead outside.
        let matches: Vec<PathBuf> = folders
            .iter()
            .filter(|folder| folder.recursive)
            .filter_map(|folder| {
                crate::corpus::ingest::resolve_relative(folder, entry)
                    .ok()
                    .filter(|candidate| crate::corpus::ingest::within_folder(candidate, folder))
            })
            .filter(|candidate| candidate.is_file())
            .collect();
        return match matches.len() {
            1 => Ok(matches.into_iter().next().expect("one match")),
            0 => Err(refusal(
                "not_found",
                format!(
                    "«{entry}» no está debajo de ninguna carpeta de entrada con «Incluir subcarpetas» activo: pedile a la persona la ruta completa del archivo."
                ),
            )),
            _ => Err(refusal(
                "invalid_argument",
                format!(
                    "Hay más de un «{entry}» debajo de las carpetas de entrada: pedile a la persona la ruta completa del que quiere importar."
                ),
            )),
        };
    }
    if let Some(folder) = folder {
        return Ok(folder.join(entry));
    }
    let matches: Vec<PathBuf> = folders
        .iter()
        .map(|folder| folder.path.join(entry))
        .filter(|candidate| candidate.is_file())
        .collect();
    match matches.len() {
        1 => Ok(matches.into_iter().next().expect("one match")),
        0 => Err(refusal(
            "not_found",
            format!("«{entry}» no está en ninguna carpeta de entrada habilitada: pedile a la persona la ruta completa del archivo."),
        )),
        _ => Err(refusal(
            "invalid_argument",
            format!("Hay más de un «{entry}» en las carpetas de entrada: pedile a la persona la ruta completa del que quiere importar."),
        )),
    }
}
