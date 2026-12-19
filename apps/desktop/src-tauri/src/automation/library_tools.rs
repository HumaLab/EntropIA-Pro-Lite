//! Read-only MCP projections for the synced Zotero catalog.
//!
//! These DTOs mirror the bibliography's read models without exposing local
//! attachment paths or adding writes to the MCP surface.

use schemars::JsonSchema;
use serde::Serialize;

use super::read::ReadError;
use crate::bibliography::work_view::{WorkDetail, WorkListEntry};
use crate::rag::scope::{PassageResult, RagLibraryRef};
use rusqlite::Connection;

const REMOTE_EMBEDDING_REFUSAL: &str =
    "Se necesita remote_spend para consultar embeddings de un proveedor remoto.";

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryStatusReport {
    pub libraries: Vec<LibraryStatusEntry>,
    pub vector_ready: bool,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryStatusEntry {
    pub library_type: String,
    pub library_id: String,
    pub name: String,
    pub works: i64,
    pub passages: i64,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryWorksPage {
    pub works: Vec<LibraryWorkListEntry>,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryWorkListEntry {
    pub item_id: String,
    pub item_key: String,
    pub library_row_id: String,
    pub title: String,
    pub authors: String,
    pub year: Option<i64>,
    pub library_name: String,
    pub library_type: String,
    pub library_native_id: String,
    pub csl_json: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPassages {
    pub passages: Vec<LibraryPassage>,
    pub notice: Option<String>,
    pub notice_detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPassage {
    pub chunk_id: String,
    pub item_id: String,
    pub item_key: String,
    pub title: String,
    pub authors: String,
    pub year: Option<i64>,
    pub library_name: String,
    pub library_type: String,
    pub library_native_id: String,
    pub csl_json: String,
    pub snippet: String,
    pub location: Option<LibraryPassageLocation>,
    pub score: f64,
    pub match_kind: String,
    pub match_terms: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPassageLocation {
    pub kind: String,
    pub from: i64,
    pub to: i64,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryWorkDetail {
    pub item_id: String,
    pub item_key: String,
    pub title: String,
    pub authors: String,
    pub year: Option<i64>,
    pub library_name: String,
    pub library_type: String,
    pub library_native_id: String,
    pub csl_json: String,
    pub item: LibraryWorkItem,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryWorkItem {
    pub item_key: String,
    pub item_type: Option<String>,
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creators: Option<Vec<LibraryCreator>>,
    pub publication_title: Option<String>,
    pub publisher: Option<String>,
    pub date: Option<String>,
    pub doi: Option<String>,
    pub isbn: Option<String>,
    #[serde(rename = "abstract")]
    pub abstract_text: Option<String>,
    pub language: Option<String>,
    pub url: Option<String>,
    pub item_version: Option<i64>,
    pub collections: Vec<String>,
    pub tags: Vec<String>,
    pub automatic_tags: Vec<String>,
    pub attachments: Vec<LibraryAttachment>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryCreator {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creator_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Catalog attachment metadata only. No local path or annotation is part of
/// this MCP projection.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryAttachment {
    pub attachment_id: String,
    pub attachment_key: String,
    pub content_type: Option<String>,
    pub link_mode: Option<String>,
    pub filename: Option<String>,
    pub url: Option<String>,
}

pub(crate) fn library_status(conn: &Connection) -> Result<LibraryStatusReport, ReadError> {
    let effective = crate::processing::eligibility::resolve_effective_embedding_contract(conn)
        .map_err(|error| unavailable("resolve the effective embedding contract", error))?;
    let status = crate::bibliography::retrieval::library_status(conn, &effective.hash)
        .map_err(|error| unavailable("read library status", error.message))?;
    Ok(LibraryStatusReport {
        libraries: status
            .libraries
            .into_iter()
            .map(|row| LibraryStatusEntry {
                library_type: row.library_type,
                library_id: row.library_native_id,
                name: row.name,
                works: row.works,
                passages: row.passages,
            })
            .collect(),
        vector_ready: status.vector_ready,
    })
}

pub(crate) fn validate_library_scope(
    library_type: Option<&str>,
    library_id: Option<&str>,
) -> Result<(), ReadError> {
    if library_type.is_some() != library_id.is_some() {
        return Err(ReadError::InvalidArgument(
            "zoteroLibraryType y zoteroLibraryId deben enviarse juntos o dejarse ambos vacíos."
                .to_string(),
        ));
    }
    Ok(())
}

pub(crate) fn library_works_list(
    conn: &Connection,
    offset: i64,
    limit: i64,
    query: Option<&str>,
    sort: Option<&str>,
    library_type: Option<&str>,
    library_id: Option<&str>,
) -> Result<LibraryWorksPage, ReadError> {
    validate_library_scope(library_type, library_id)?;
    if !(1..=200).contains(&limit) {
        return Err(ReadError::InvalidArgument(format!(
            "`limit` tiene que estar entre 1 y 200: llegó {limit}."
        )));
    }
    let sort = match sort {
        None | Some("title") => crate::bibliography::work_view::WorkListSort::Title,
        Some("recent") => crate::bibliography::work_view::WorkListSort::Recent,
        Some(other) => {
            return Err(ReadError::InvalidArgument(format!(
                "`sort` tiene que ser `title` o `recent`: llegó {other:?}."
            )))
        }
    };
    let page = crate::bibliography::work_view::list_works(
        conn,
        &crate::bibliography::work_view::WorkListRequest {
            library_type,
            library_native_id: library_id,
            query,
            sort,
            offset,
            limit,
        },
    )
    .map_err(|error| unavailable("list library works", error.message))?;
    Ok(LibraryWorksPage {
        works: page.works.into_iter().map(work_list_entry).collect(),
        total: page.total,
    })
}

pub(crate) fn library_work_detail(
    conn: &Connection,
    item_id: &str,
) -> Result<LibraryWorkDetail, ReadError> {
    let detail = crate::bibliography::work_view::work_detail(conn, item_id).map_err(|error| {
        if error.code == "unknown_work" {
            ReadError::NotFound(format!(
                "No existe una obra de Biblioteca con el id «{item_id}»."
            ))
        } else {
            unavailable("read a library work", error.message)
        }
    })?;
    Ok(work_detail(detail))
}

pub(crate) fn search_library_passages(
    conn: &Connection,
    query: &str,
    top_k: usize,
    library_type: Option<&str>,
    library_id: Option<&str>,
    db_path: std::path::PathBuf,
    may_use_remote: bool,
) -> LibraryPassages {
    let effective = match crate::processing::eligibility::resolve_effective_embedding_contract(conn)
    {
        Ok(effective) => effective,
        Err(error) => {
            log::warn!(target: "automation", "could not resolve the library embedding contract: {error}");
            return LibraryPassages {
                passages: Vec::new(),
                notice: Some("failed".to_string()),
                notice_detail: Some(crate::rag::scope::short_cause(&error)),
            };
        }
    };
    let mut params = crate::rag::params::rag_params_from_settings(conn);
    params.top_k = top_k.clamp(1, 50);
    let libraries = match (library_type, library_id) {
        (Some(library_type), Some(library_id)) => vec![RagLibraryRef {
            library_type: library_type.to_string(),
            library_id: library_id.to_string(),
        }],
        _ => Vec::new(),
    };
    let fuzzy = crate::nlp::fuzzy::fuzzy_enabled(conn);
    let may_embed = effective.provider == "local" || may_use_remote;
    let embedder =
        may_embed.then(|| crate::bibliography::processing::EngineProfileEmbedder::new(db_path));
    use crate::bibliography::processing::ProfileEmbedder as _;
    let found = crate::rag::scope::passage_search(
        conn,
        &effective.hash,
        query,
        &libraries,
        &params,
        fuzzy,
        &|text| match &embedder {
            Some(embedder) => embedder.embed(text),
            None => Err(REMOTE_EMBEDDING_REFUSAL.to_string()),
        },
    );
    if let (Some(notice), Some(detail)) = (found.notice, &found.detail) {
        log::warn!(
            target: "automation",
            "library passage search did not contribute ({}): {detail}",
            notice.code()
        );
    }
    LibraryPassages {
        passages: found.passages.into_iter().map(library_passage).collect(),
        notice: found.notice.map(|notice| notice.code().to_string()),
        notice_detail: found.detail,
    }
}

fn work_list_entry(work: WorkListEntry) -> LibraryWorkListEntry {
    LibraryWorkListEntry {
        item_id: work.item_id,
        item_key: work.item_key,
        library_row_id: work.library_row_id,
        title: work.title,
        authors: work.authors,
        year: work.year,
        library_name: work.library_name,
        library_type: work.library_type,
        library_native_id: work.library_native_id,
        csl_json: work.csl_json,
    }
}

fn work_detail(detail: WorkDetail) -> LibraryWorkDetail {
    let item = detail.item;
    LibraryWorkDetail {
        item_id: detail.item_id,
        item_key: detail.item_key,
        title: detail.title,
        authors: detail.authors,
        year: detail.year,
        library_name: detail.library_name,
        library_type: detail.library_type,
        library_native_id: detail.library_native_id,
        csl_json: detail.csl_json,
        item: LibraryWorkItem {
            item_key: item.item_key,
            item_type: item.item_type,
            title: item.title,
            creators: item.creators.map(|creators| {
                creators
                    .into_iter()
                    .map(|creator| LibraryCreator {
                        creator_type: creator.creator_type,
                        first_name: creator.first_name,
                        last_name: creator.last_name,
                        name: creator.name,
                    })
                    .collect()
            }),
            publication_title: item.publication_title,
            publisher: item.publisher,
            date: item.date,
            doi: item.doi,
            isbn: item.isbn,
            abstract_text: item.abstract_text,
            language: item.language,
            url: item.url,
            item_version: item.item_version,
            collections: item.collections,
            tags: item.tags,
            automatic_tags: item.automatic_tags,
            attachments: item
                .attachments
                .into_iter()
                .map(|attachment| LibraryAttachment {
                    attachment_id: attachment.attachment_id,
                    attachment_key: attachment.attachment_key,
                    content_type: attachment.content_type,
                    link_mode: attachment.link_mode,
                    filename: attachment.filename,
                    url: attachment.url,
                })
                .collect(),
        },
    }
}

fn library_passage(passage: PassageResult) -> LibraryPassage {
    LibraryPassage {
        chunk_id: passage.chunk_id,
        item_id: passage.item_id,
        item_key: passage.item_key,
        title: passage.title,
        authors: passage.authors,
        year: passage.year,
        library_name: passage.library_name,
        library_type: passage.library_type,
        library_native_id: passage.library_native_id,
        csl_json: passage.csl_json,
        snippet: passage.snippet,
        location: passage.location.map(|location| LibraryPassageLocation {
            kind: location.kind,
            from: location.from,
            to: location.to,
        }),
        score: passage.score,
        match_kind: passage.match_kind,
        match_terms: passage.match_terms,
    }
}

fn unavailable(operation: &str, error: impl std::fmt::Display) -> ReadError {
    log::warn!(target: "automation", "could not {operation}: {error}");
    ReadError::Unavailable(
        "No se pudo leer la Biblioteca en este momento. Reintentá en unos segundos; si el problema sigue, revisá el archivo desde EntropIA."
            .to_string(),
    )
}
