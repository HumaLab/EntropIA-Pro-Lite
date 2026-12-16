//! Shared eligibility predicates for batch admission (plan-lote.md §3.2–3.3).
//!
//! One predicate per operation decides whether an asset needs work, and why.
//! The batch classifier (Unidad 2), the repair sweep, and the manual
//! entry points must all ask the same question — that is what keeps a
//! finished asset from being recomputed by a different path. The repair
//! scheduler and the manual commands are migrated onto these predicates in
//! Unidad 4; until then this module is read-only and changes nothing.
//!
//! Conventions:
//! - An existing canonical extraction row means OCR is done, even when its
//!   text is empty: "no text recognized" is not "never executed". A native
//!   extraction (`method = 'native'`) satisfies the text need without
//!   rasterizing a PDF that already has text.
//! - A PDF root with page children is never OCRed itself: the pages are the
//!   work units. A partial import (fewer pages than the document declares) is
//!   not a complete document, so coverage is checked, not assumed.
//! - Embeddings are fresh only when the vector, the full chunk set, the
//!   source revision, and the contract all agree. `summarize`-style metadata
//!   counts are not freshness.

use rusqlite::Connection;
use sha2::{Digest, Sha256};

use crate::nlp::embeddings::{
    CANONICAL_EMBEDDING_CONTRACT_V1, CANONICAL_EMBEDDING_DIMENSIONS, CANONICAL_EMBEDDING_MODEL,
    DEFAULT_OPENROUTER_EMBEDDING_MODEL, EMBEDDING_PROVIDER_SETTING_KEY,
    OPENROUTER_EMBEDDING_MODEL_SETTING_KEY, RAG_CHUNKING_CONTRACT_V1,
};

/// Character window the RAG chunker slides over each source text. Mirrors
/// `RAG_CHUNK_MAX_CHARS` / `RAG_CHUNK_OVERLAP_CHARS` in `nlp::embeddings`;
/// `expected_chunk_count` is pinned against `plan_rag_chunks` by test.
const RAG_CHUNK_MAX_CHARS: usize = 800;
const RAG_CHUNK_OVERLAP_CHARS: usize = 100;

/// How many chunks `plan_rag_chunks` derives from a text of `char_count`
/// Unicode scalars. Empty text yields zero chunks and is never admitted.
pub fn expected_chunk_count(char_count: usize) -> usize {
    if char_count == 0 {
        return 0;
    }
    let mut count = 0;
    let mut start = 0;
    loop {
        let end = (start + RAG_CHUNK_MAX_CHARS).min(char_count);
        count += 1;
        if end == char_count {
            break;
        }
        start = end - RAG_CHUNK_OVERLAP_CHARS;
    }
    count
}

fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(output, "{byte:02x}");
    }
    output
}

/// Effective embedding contract admitted tasks are pinned to. A provider or
/// model change alters this hash, which blocks the remaining tasks with
/// `configuration_changed` instead of silently mixing contracts (Unidad 3+).
pub fn current_embedding_contract_hash() -> String {
    sha256_hex(
        format!(
            "{CANONICAL_EMBEDDING_MODEL}|{CANONICAL_EMBEDDING_CONTRACT_V1}|{CANONICAL_EMBEDDING_DIMENSIONS}|{RAG_CHUNKING_CONTRACT_V1}"
        )
        .as_bytes(),
    )
}

/// Settings-resolved effective embedding contract (E3a-WU1): the identity
/// a computed vector space is pinned, stamped, and gated by. Model,
/// dimensions, and chunking define the space; a custom model never shares
/// one with the canonical vectors.
///
/// The provider is not part of the canonical space: the API and the local
/// ONNX engine run the same BGE-M3 weights through the same chunking and
/// pooling ([`crate::nlp::embeddings`]), and measured on 60 archive assets
/// their vectors agree to cosine 1.00000. Both resolve to exactly
/// [`current_embedding_contract_hash`], so switching provider re-embeds
/// nothing. A custom model keeps hashing its provider, as before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveEmbeddingContract {
    pub provider: String,
    pub model: String,
    /// Row-stamp contract name: the canonical name for the canonical space,
    /// the space hash otherwise. Stored in vec_assets/rag_chunks and
    /// compared by the freshness rule, so every space reads back distinctly.
    pub contract: String,
    pub dimensions: usize,
    /// Task pin and gate value: the legacy hash for canonical settings, the
    /// space hash otherwise.
    pub hash: String,
}

/// Resolves the effective contract from settings alone: provider and model
/// names with their defaults, no key or engine required. Engine
/// availability stays gated at run time ([`crate::nlp::embeddings::config_from_settings`]);
/// this only names the space, so planning can pin work that a later engine
/// still has to accept. Unknown providers fail closed.
pub fn resolve_effective_embedding_contract(
    conn: &Connection,
) -> Result<EffectiveEmbeddingContract, String> {
    let provider = match crate::settings::get_setting(conn, EMBEDDING_PROVIDER_SETTING_KEY)
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
        .as_deref()
    {
        None | Some("api") | Some("openrouter") => "api".to_string(),
        Some("local") | Some("offline") | Some("onnx") => "local".to_string(),
        Some(other) => {
            return Err(format!(
                "Proveedor de embeddings no soportado: {other}. Usa api o local."
            ));
        }
    };
    let model = crate::settings::get_setting(conn, OPENROUTER_EMBEDDING_MODEL_SETTING_KEY)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_OPENROUTER_EMBEDDING_MODEL.to_string());
    let canonical = model == CANONICAL_EMBEDDING_MODEL;
    let hash = if canonical {
        current_embedding_contract_hash()
    } else {
        provider_space_hash(&provider, &model)
    };
    let contract = if canonical {
        CANONICAL_EMBEDDING_CONTRACT_V1.to_string()
    } else {
        hash.clone()
    };
    Ok(EffectiveEmbeddingContract {
        provider,
        model,
        contract,
        dimensions: CANONICAL_EMBEDDING_DIMENSIONS,
        hash,
    })
}

fn provider_space_hash(provider: &str, model: &str) -> String {
    sha256_hex(
        format!("{provider}|{model}|{CANONICAL_EMBEDDING_DIMENSIONS}|{RAG_CHUNKING_CONTRACT_V1}")
            .as_bytes(),
    )
}

/// The contract builds before the provider left the canonical identity
/// stamped on local BGE-M3 vectors (`54e7388f…`): the same space under
/// another name, which made every API vector look stale and the repair
/// sweep re-embed the archive (R15).
pub fn legacy_local_canonical_contract_hash() -> String {
    provider_space_hash("local", CANONICAL_EMBEDDING_MODEL)
}

/// Re-stamp vectors that carry [`legacy_local_canonical_contract_hash`] with
/// the canonical contract they always belonged to. Idempotent; returns the
/// rows changed. Runs without sync capture: every device repairs its own
/// copy at startup, and a pulled row with the old stamp is fixed on the next.
pub fn restamp_legacy_local_embedding_contract(conn: &Connection) -> Result<usize, String> {
    let legacy = legacy_local_canonical_contract_hash();
    let tables: Vec<&str> = ["vec_assets", "rag_chunks"]
        .into_iter()
        .filter(|table| {
            conn.query_row(
                "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |_| Ok(()),
            )
            .is_ok()
        })
        .collect();
    if tables.is_empty() {
        return Ok(0);
    }
    let tx = conn
        .unchecked_transaction()
        .map_err(|error| format!("Failed to start the embedding contract re-stamp: {error}"))?;
    let changed = crate::sync::capture::without_sync_capture(&tx, || {
        let mut changed = 0;
        for table in &tables {
            changed += tx
                .execute(
                    &format!(
                        "UPDATE {table} SET embedding_contract = ?1
                         WHERE embedding_contract = ?2 AND embedding_model = ?3"
                    ),
                    rusqlite::params![
                        CANONICAL_EMBEDDING_CONTRACT_V1,
                        legacy,
                        CANONICAL_EMBEDDING_MODEL
                    ],
                )
                .map_err(|error| format!("Failed to re-stamp {table}: {error}"))?;
        }
        Ok(changed)
    })?;
    tx.commit()
        .map_err(|error| format!("Failed to commit the embedding contract re-stamp: {error}"))?;
    Ok(changed)
}

/// Verdict for one asset under the OCR rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OcrDecision {
    /// Image/PDF without any canonical extraction row.
    Eligible,
    /// An extraction row already exists (any method, even empty text).
    AlreadyDone { method: String },
    /// Audio or any non-image/non-PDF type. Batch OCR never adds
    /// transcription; that is a different operation.
    UnsupportedType { asset_type: String },
    /// PDF root with page children: schedule the pages, not the container.
    ParentHasPages { page_count: i64 },
}

/// Verdict for one asset under the image-preprocessing rule (T9a, S9/D9).
///
/// Images only: PDFs and PDF pages are never preprocessed. `AlreadyDone`
/// is the durable dedupe — the current file SHA already matches a
/// successful `image_preprocess` output SHA for the same
/// pipeline/orientation-model contract — so a re-run would write nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreprocessDecision {
    /// An image that still needs the pipeline (or its file is unreadable
    /// here and the executor must fail honestly).
    Eligible,
    /// The current file is already the pipeline output for this contract.
    AlreadyDone,
    /// Any non-image type (pdf, audio, ...). Batch preprocessing never
    /// touches them.
    UnsupportedType { asset_type: String },
    /// A page child (`parent_asset_id IS NOT NULL`): loose images only.
    ParentPage,
}

/// Applies the preprocessing rule to one asset. Reads rows only, except for
/// hashing the current file to compare against the durable
/// `image_preprocess` output hashes. A missing file or a database without
/// the history table is `Eligible`: the executor fails honestly on a
/// missing file, and an archive predating the history has nothing to dedupe
/// against.
pub fn preprocess_decision(
    conn: &Connection,
    asset_id: &str,
) -> Result<PreprocessDecision, String> {
    let row: Option<(String, Option<String>, String)> = conn
        .query_row(
            "SELECT type, parent_asset_id, path FROM assets WHERE id = ?1",
            [asset_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(format!("Failed to read asset {asset_id}: {other}")),
        })?;
    let Some((asset_type, parent, stored)) = row else {
        return Err(format!("Asset {asset_id} no longer exists"));
    };
    if parent.is_some() {
        return Ok(PreprocessDecision::ParentPage);
    }
    if asset_type != "image" {
        return Ok(PreprocessDecision::UnsupportedType { asset_type });
    }
    let current_sha = match current_file_sha(conn, &stored) {
        Some(sha) => sha,
        None => return Ok(PreprocessDecision::Eligible),
    };
    let has_table: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'asset_process_events'",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to inspect history: {e}"))?;
    if has_table == 0 {
        return Ok(PreprocessDecision::Eligible);
    }
    let orientation_installed = conn
        .query_row("PRAGMA database_list", [], |row| row.get::<_, String>(2))
        .ok()
        .is_some_and(|db| {
            crate::ocr::doc_orientation_local::status(std::path::Path::new(&db)).installed
        });
    let mut stmt = conn
        .prepare(
            "SELECT params_json, model FROM asset_process_events
              WHERE asset_id = ?1 AND process = 'image_preprocess' AND output_sha256 = ?2",
        )
        .map_err(|e| format!("Failed to prepare preprocess history of {asset_id}: {e}"))?;
    let rows = stmt
        .query_map(rusqlite::params![asset_id, current_sha], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, Option<String>>(1)?,
            ))
        })
        .map_err(|e| format!("Failed to read preprocess history of {asset_id}: {e}"))?;
    for row in rows {
        let (params_json, model) =
            row.map_err(|e| format!("Failed to read preprocess history of {asset_id}: {e}"))?;
        let parsed = params_json
            .as_deref()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok());
        let contract_ok = parsed
            .as_ref()
            .and_then(|v| v.get("contract"))
            .and_then(|v| v.as_str())
            == Some(super::preprocess::PREPROCESS_TASK_CONTRACT);
        let orientation_ok = !orientation_installed
            || model.is_some()
            || parsed
                .as_ref()
                .and_then(|v| v.get("orientationAvailable"))
                .and_then(|v| v.as_bool())
                == Some(true);
        if contract_ok && orientation_ok {
            return Ok(PreprocessDecision::AlreadyDone);
        }
    }
    Ok(PreprocessDecision::Eligible)
}

/// SHA-256 of the file `stored` names, or `None` when it cannot be read.
/// Resolves the archive-relative key against the database directory (the
/// same root `ocr_decision` uses for its PDF page count), so unit-test
/// fixtures with fake paths simply hash nothing and stay eligible.
fn current_file_sha(conn: &Connection, stored: &str) -> Option<String> {
    let database: String = conn
        .query_row("PRAGMA database_list", [], |row| row.get(2))
        .ok()?;
    let root = std::path::Path::new(&database)
        .parent()
        .unwrap_or(std::path::Path::new("."));
    let path = crate::path_utils::resolve_asset_path(stored, root);
    let bytes = std::fs::read(path).ok()?;
    Some(sha256_hex(&bytes))
}

/// Verdict for one asset under the embeddings rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmbeddingDecision {
    /// Text exists but the stored result is missing or disagrees with it.
    Eligible { reason: EmbeddingStaleReason },
    /// Vector, chunk set, revision, and contract all agree.
    Fresh,
    /// No usable text in any extraction/transcription. Not a provider error.
    NoSourceText,
}

/// Why stored embeddings no longer satisfy the current input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmbeddingStaleReason {
    MissingVector,
    ContractMismatch,
    SourceChanged,
    IncompleteChunks,
    RepairMarked,
}

fn asset_type_and_parent(
    conn: &Connection,
    asset_id: &str,
) -> Result<Option<(String, Option<String>)>, String> {
    let mut stmt = conn
        .prepare("SELECT type, parent_asset_id FROM assets WHERE id = ?1")
        .map_err(|e| format!("Failed to read asset {asset_id}: {e}"))?;
    let mut rows = stmt
        .query_map([asset_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
        })
        .map_err(|e| format!("Failed to read asset {asset_id}: {e}"))?;
    match rows.next() {
        None => Ok(None),
        Some(row) => row
            .map(Some)
            .map_err(|e| format!("Failed to read asset {asset_id}: {e}")),
    }
}

/// Applies the OCR rule (§3.2) to one asset. Reads rows only; never opens the
/// file, so classification pages stay short transactions.
pub fn ocr_decision(conn: &Connection, asset_id: &str) -> Result<OcrDecision, String> {
    let Some((asset_type, _parent)) = asset_type_and_parent(conn, asset_id)? else {
        return Err(format!("Asset {asset_id} no longer exists"));
    };
    if asset_type != "image" && asset_type != "pdf" {
        return Ok(OcrDecision::UnsupportedType { asset_type });
    }
    let page_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM assets WHERE parent_asset_id = ?1",
            [asset_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to count pages of {asset_id}: {e}"))?;
    if page_count > 0 {
        let stored: String = conn
            .query_row("SELECT path FROM assets WHERE id=?1", [asset_id], |row| {
                row.get(0)
            })
            .map_err(|e| e.to_string())?;
        let database: String = conn
            .query_row("PRAGMA database_list", [], |row| row.get(2))
            .map_err(|e| e.to_string())?;
        let root = std::path::Path::new(&database)
            .parent()
            .unwrap_or(std::path::Path::new("."));
        let path = crate::path_utils::resolve_asset_path(&stored, root);
        let expected = std::fs::read(path)
            .ok()
            .and_then(|bytes| crate::ocr::pdf::pdf_page_count(&bytes).ok());
        if let Some(expected) = expected {
            let covered: i64 = conn.query_row(
                "SELECT COUNT(DISTINCT page_number) FROM assets WHERE parent_asset_id=?1 AND page_number BETWEEN 1 AND ?2",
                rusqlite::params![asset_id, expected as i64], |row| row.get(0),
            ).map_err(|e| e.to_string())?;
            if covered == expected as i64 {
                return Ok(OcrDecision::ParentHasPages { page_count });
            }
        }
        // Inconsistent imports must surface as a task error, not a false complete.
        return Ok(OcrDecision::Eligible);
    }
    let method: Option<String> = conn
        .query_row(
            "SELECT method FROM extractions WHERE asset_id = ?1",
            [asset_id],
            |row| row.get(0),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(format!("Failed to read extraction of {asset_id}: {other}")),
        })?;
    match method {
        Some(method) => Ok(OcrDecision::AlreadyDone { method }),
        None => Ok(OcrDecision::Eligible),
    }
}

/// One non-empty text source feeding the embedding input set.
#[derive(Debug, Clone)]
struct TextSource {
    kind: &'static str,
    id: String,
    text: String,
}

fn text_sources(conn: &Connection, asset_id: &str) -> Result<Vec<TextSource>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, 'extraction', text_content FROM extractions
             WHERE asset_id = ?1 AND LENGTH(TRIM(COALESCE(text_content, ''))) > 0
             UNION ALL
             SELECT id, 'transcription', text_content FROM transcriptions
             WHERE asset_id = ?1 AND LENGTH(TRIM(COALESCE(text_content, ''))) > 0
             ORDER BY 2, 1",
        )
        .map_err(|e| format!("Failed to read text sources of {asset_id}: {e}"))?;
    let rows = stmt
        .query_map([asset_id], |row| {
            Ok(TextSource {
                id: row.get(0)?,
                kind: if row.get::<_, String>(1)? == "extraction" {
                    "extraction"
                } else {
                    "transcription"
                },
                text: row.get(2)?,
            })
        })
        .map_err(|e| format!("Failed to read text sources of {asset_id}: {e}"))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read text sources of {asset_id}: {e}"))
}

/// Stable fingerprint of the embedding input set: every source id, its text
/// hash, and the effective contract. Stored on the task at admission and
/// re-compared before COMMIT, so a result computed from older text can never
/// clear a newer invalidation.
pub fn embedding_input_fingerprint(conn: &Connection, asset_id: &str) -> Result<String, String> {
    let sources = text_sources(conn, asset_id)?;
    let mut parts = Vec::with_capacity(sources.len() + 1);
    for source in &sources {
        parts.push(format!(
            "{}|{}|{}",
            source.kind,
            source.id,
            sha256_hex(source.text.as_bytes())
        ));
    }
    parts.push(resolve_effective_embedding_contract(conn)?.hash);
    Ok(sha256_hex(parts.join("\n").as_bytes()))
}

/// Applies the embeddings rule (§3.3) to one asset.
pub fn embedding_decision(conn: &Connection, asset_id: &str) -> Result<EmbeddingDecision, String> {
    let sources = text_sources(conn, asset_id)?;
    if sources.is_empty() {
        return Ok(EmbeddingDecision::NoSourceText);
    }
    // A newer source revision than the last completed embedding means the
    // text moved under us. Assets that predate revision tracking — or whose
    // text was imported but never embedded through the queue — have no
    // completion stamp and keep the contract/chunk checks below, so legacy
    // results are not recomputed just for lacking a marker.
    let revision: Option<(i64, Option<i64>)> = conn
        .query_row(
            "SELECT source_revision, embedding_completed_revision FROM processing_asset_revisions WHERE asset_id = ?1",
            [asset_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(format!("Failed to read revisions of {asset_id}: {other}")),
        })?;
    if let Some((source_revision, Some(completed))) = revision {
        if completed != source_revision {
            return Ok(EmbeddingDecision::Eligible {
                reason: EmbeddingStaleReason::SourceChanged,
            });
        }
    }
    let effective = resolve_effective_embedding_contract(conn)?;
    let vector_ok: bool = conn
        .query_row(
            "SELECT COUNT(*) FROM vec_assets WHERE asset_id = ?1 AND embedding_model = ?2 AND embedding_contract = ?3 AND dimensions = ?4",
            rusqlite::params![
                asset_id,
                effective.model,
                effective.contract,
                effective.dimensions as i64,
            ],
            |row| row.get::<_, i64>(0),
        )
        .map(|count| count > 0)
        .map_err(|e| format!("Failed to read vector of {asset_id}: {e}"))?;
    if !vector_ok {
        let legacy: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM vec_assets WHERE asset_id = ?1",
                [asset_id],
                |row| row.get(0),
            )
            .map_err(|e| format!("Failed to read vector of {asset_id}: {e}"))?;
        return Ok(EmbeddingDecision::Eligible {
            reason: if legacy > 0 {
                EmbeddingStaleReason::ContractMismatch
            } else {
                EmbeddingStaleReason::MissingVector
            },
        });
    }
    for source in &sources {
        let source_hash = sha256_hex(source.text.as_bytes());
        let matching: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM rag_chunks WHERE asset_id = ?1 AND source_kind = ?2 AND source_id = ?3 AND source_text_hash = ?4 AND embedding_model = ?5 AND embedding_contract = ?6 AND dimensions = ?7 AND chunking_contract = ?8",
                rusqlite::params![
                    asset_id,
                    source.kind,
                    source.id,
                    source_hash,
                    effective.model,
                    effective.contract,
                    effective.dimensions as i64,
                    RAG_CHUNKING_CONTRACT_V1,
                ],
                |row| row.get(0),
            )
            .map_err(|e| format!("Failed to read chunks of {asset_id}: {e}"))?;
        let expected = expected_chunk_count(source.text.chars().count()) as i64;
        if matching != expected {
            return Ok(EmbeddingDecision::Eligible {
                reason: EmbeddingStaleReason::IncompleteChunks,
            });
        }
    }
    if repair_marked(conn, asset_id)? {
        return Ok(EmbeddingDecision::Eligible {
            reason: EmbeddingStaleReason::RepairMarked,
        });
    }
    Ok(EmbeddingDecision::Fresh)
}

/// True when the legacy repair marker still flags this asset incomplete.
/// Read-only bridge until Unidad 4 migrates the marker into queue state.
fn repair_marked(conn: &Connection, asset_id: &str) -> Result<bool, String> {
    let table: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'rag_asset_embedding_state'",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to inspect repair state: {e}"))?;
    if table == 0 {
        return Ok(false);
    }
    conn.query_row(
        "SELECT COUNT(*) FROM rag_asset_embedding_state WHERE asset_id = ?1 AND rag_incomplete = 1",
        [asset_id],
        |row| row.get::<_, i64>(0),
    )
    .map(|count| count > 0)
    .map_err(|e| format!("Failed to read repair state of {asset_id}: {e}"))
}

/// Verdict for one asset under a batch text-extraction rule (entities, triples).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtractionDecision {
    /// Text exists and nothing was extracted from it yet.
    Eligible,
    /// The asset already carries automatic results.
    AlreadyDone,
    /// No usable text in any extraction/transcription.
    NoSourceText,
}

/// Verdict for one asset under the OCR-correction rule (S3–S6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CorrectionDecision {
    /// The last text writer was the person, not an automatic process.
    EditedByHand,
    /// Extraction text exists and no correction matches it.
    Eligible,
    /// The stored `correct_ocr` result already equals the current text: the
    /// page was corrected from exactly this extraction.
    AlreadyDone,
    /// No extraction text to correct (nothing at all, or a transcription only:
    /// the per-document command replaces an extraction row and nothing else).
    NoSourceText,
}

/// Applies the OCR-correction rule to one asset.
///
/// "Done" reads the same facts the per-document command writes in one
/// transaction: `extractions.text_content` is replaced by the corrected text
/// and `llm_results correct_ocr` stores that same text. Equality is therefore
/// the anti-stale proof. Manual edits are protected before comparing results;
/// a later automatic write (including restore) releases that protection.
pub fn correction_decision(
    conn: &Connection,
    asset_id: &str,
) -> Result<CorrectionDecision, String> {
    if crate::asset_history::text_is_edited_by_hand(conn, asset_id)? {
        return Ok(CorrectionDecision::EditedByHand);
    }
    let extraction: Option<String> = conn
        .query_row(
            "SELECT text_content FROM extractions WHERE asset_id = ?1 ORDER BY created_at DESC LIMIT 1",
            [asset_id],
            |row| row.get(0),
        )
        .map(Some)
        .or_else(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(format!(
                "Failed to read extraction of {asset_id}: {other}"
            )),
        })?;
    let Some(extraction) = extraction.filter(|text| !text.trim().is_empty()) else {
        return Ok(CorrectionDecision::NoSourceText);
    };
    let stored: Option<String> = conn
        .query_row(
            "SELECT result FROM llm_results
             WHERE target_id = ?1 AND target_type IN ('asset', 'unknown') AND job_type = 'correct_ocr'
             ORDER BY created_at DESC LIMIT 1",
            [asset_id],
            |row| row.get(0),
        )
        .map(Some)
        .or_else(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            // Archives that never ran the LLM layer have no llm_results: that
            // is "no correction stored", not a failure to read one.
            other if other.to_string().contains("no such") => Ok(None),
            other => Err(format!(
                "Failed to read correction of {asset_id}: {other}"
            )),
        })?;
    Ok(if stored.as_deref() == Some(extraction.as_str()) {
        CorrectionDecision::AlreadyDone
    } else {
        CorrectionDecision::Eligible
    })
}

/// Applies the per-page summary rule to one asset: one `llm_results`
/// `summarize` row for the asset itself. An item-level summary is not this
/// page's summary, so it never marks the page done.
pub fn summary_decision(conn: &Connection, asset_id: &str) -> Result<ExtractionDecision, String> {
    extraction_decision(
        conn,
        asset_id,
        "SELECT COUNT(*) FROM llm_results
          WHERE target_id = ?1 AND target_type IN ('asset', 'unknown') AND job_type = 'summarize'",
    )
}

/// Applies the batch NER rule to one asset. A batch never re-runs NER over an
/// asset that already has automatic entities: the per-item button stays the
/// way to refresh them.
// ponytail: "done" means "has automatic entities", not "entities match the
// current text"; stamp the source revision on success if re-OCR'd text must
// re-admit.
pub fn ner_decision(conn: &Connection, asset_id: &str) -> Result<ExtractionDecision, String> {
    extraction_decision(
        conn,
        asset_id,
        "SELECT COUNT(*) FROM entities
          WHERE (asset_id = ?1
                 OR (asset_id IS NULL AND item_id = (SELECT item_id FROM assets WHERE id = ?1)))
            AND COALESCE(source, '') NOT IN ('manual', 'manual_deleted')",
    )
}

/// Same rule for semantic triples: every stored triple is automatic.
pub fn triples_decision(conn: &Connection, asset_id: &str) -> Result<ExtractionDecision, String> {
    extraction_decision(
        conn,
        asset_id,
        "SELECT COUNT(*) FROM triples
          WHERE asset_id = ?1
             OR (asset_id IS NULL AND item_id = (SELECT item_id FROM assets WHERE id = ?1))",
    )
}

/// Same rule for a user-defined schema: done once the asset holds records of
/// that schema, or once the schema already ran on the asset for its current
/// content version — even when that run found nothing (`record_count = 0`).
/// A zero-result run for an older version does not count: the schema changed
/// since, so the asset is eligible again. Reuses `AlreadyDone`, so batch
/// counts keep reporting the skip as "Salteadas" with no UI/i18n change.
// ponytail: version-pinned since 0067 recorded every run; legacy assets
// with no run rows stay eligible exactly as before.
pub fn schema_decision(
    conn: &Connection,
    asset_id: &str,
    schema_id: &str,
) -> Result<ExtractionDecision, String> {
    let quoted = schema_id.replace('\'', "''");
    extraction_decision(
        conn,
        asset_id,
        &format!(
            "SELECT (EXISTS(SELECT 1 FROM extraction_records WHERE asset_id = ?1 AND schema_id = '{quoted}') \
              OR EXISTS(SELECT 1 FROM extraction_runs WHERE asset_id = ?1 AND schema_id = '{quoted}' \
              AND schema_version_id = (SELECT id FROM extraction_schema_versions \
               WHERE schema_id = '{quoted}' ORDER BY version_no DESC LIMIT 1)))"
        ),
    )
}

/// `done_sql` counts results already stored for `?1`. Item-level runs store
/// asset_id NULL and cover every asset of the item: running per asset on top
/// would duplicate them.
fn extraction_decision(
    conn: &Connection,
    asset_id: &str,
    done_sql: &str,
) -> Result<ExtractionDecision, String> {
    if text_sources(conn, asset_id)?.is_empty() {
        return Ok(ExtractionDecision::NoSourceText);
    }
    let done = conn
        .query_row(done_sql, [asset_id], |row| row.get::<_, i64>(0))
        .map(|count| count > 0)
        .or_else(|e| {
            // Archives that never ran the extraction may lack the table or its asset column.
            if e.to_string().contains("no such") {
                Ok(false)
            } else {
                Err(format!(
                    "Failed to read extraction results of {asset_id}: {e}"
                ))
            }
        })?;
    Ok(if done {
        ExtractionDecision::AlreadyDone
    } else {
        ExtractionDecision::Eligible
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings_db(pairs: &[(&str, &str)]) -> Connection {
        let conn = Connection::open_in_memory().expect("settings db");
        conn.execute_batch("CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .expect("settings table");
        for (key, value) in pairs {
            conn.execute(
                "INSERT INTO app_settings(key, value) VALUES (?1, ?2)",
                [key, value],
            )
            .expect("settings row");
        }
        conn
    }

    #[test]
    fn effective_contract_matches_legacy_for_canonical_settings() {
        for pairs in [
            vec![],
            vec![("embedding_provider", "api")],
            vec![
                ("embedding_provider", "api"),
                ("openrouter_embedding_model", "baai/bge-m3"),
            ],
        ] {
            let conn = settings_db(&pairs);
            let effective = resolve_effective_embedding_contract(&conn).expect("resolve");
            assert_eq!(effective.provider.as_str(), "api");
            assert_eq!(effective.model, CANONICAL_EMBEDDING_MODEL);
            assert_eq!(effective.dimensions, CANONICAL_EMBEDDING_DIMENSIONS);
            assert_eq!(
                effective.hash,
                current_embedding_contract_hash(),
                "canonical settings keep the legacy pin byte-identical"
            );
        }
    }

    #[test]
    fn local_and_api_bge_m3_share_the_canonical_space() {
        for pairs in [
            vec![("embedding_provider", "local")],
            vec![
                ("embedding_provider", "local"),
                ("openrouter_embedding_model", "baai/bge-m3"),
            ],
        ] {
            let local =
                resolve_effective_embedding_contract(&settings_db(&pairs)).expect("resolve");
            assert_eq!(local.provider.as_str(), "local");
            assert_eq!(local.hash, current_embedding_contract_hash());
            assert_eq!(local.contract, CANONICAL_EMBEDDING_CONTRACT_V1);
        }
    }

    #[test]
    fn effective_contract_separates_custom_models() {
        let legacy = current_embedding_contract_hash();
        let conn = settings_db(&[("openrouter_embedding_model", "custom/model")]);
        let custom = resolve_effective_embedding_contract(&conn).expect("resolve");
        assert_eq!(custom.provider.as_str(), "api");
        assert_ne!(
            custom.hash, legacy,
            "a custom model must not reuse the legacy space"
        );
        let conn = settings_db(&[("embedding_provider", "mystery")]);
        assert!(
            resolve_effective_embedding_contract(&conn).is_err(),
            "an unknown provider fails closed"
        );
    }

    #[test]
    fn schema_decision_skips_a_zero_record_run_on_the_latest_version() {
        let conn = schema_run_db();
        assert_eq!(
            schema_decision(&conn, "a_zero", "s-1").expect("decide"),
            ExtractionDecision::AlreadyDone,
            "a run with record_count 0 on the current version must not pay for the model again"
        );
    }

    #[test]
    fn schema_decision_readmits_a_zero_record_run_after_a_schema_edit() {
        let conn = schema_run_db();
        assert_eq!(
            schema_decision(&conn, "a_old", "s-1").expect("decide"),
            ExtractionDecision::Eligible,
            "a zero-result run for an older version is a new protocol, fair to retry"
        );
    }

    #[test]
    fn schema_decision_admits_legacy_assets_without_runs_or_records() {
        let conn = schema_run_db();
        assert_eq!(
            schema_decision(&conn, "a_fresh", "s-1").expect("decide"),
            ExtractionDecision::Eligible,
            "pre-0067 assets with no run rows keep today's behavior"
        );
    }

    #[test]
    fn schema_decision_skips_assets_with_records() {
        let conn = schema_run_db();
        assert_eq!(
            schema_decision(&conn, "a_done", "s-1").expect("decide"),
            ExtractionDecision::AlreadyDone,
            "records still mark the asset done"
        );
    }

    #[test]
    fn schema_decision_keeps_records_done_across_schema_edits() {
        let conn = schema_run_db();
        assert_eq!(
            schema_decision(&conn, "a_stale_records", "s-1").expect("decide"),
            ExtractionDecision::AlreadyDone,
            "records keep today's behavior even when the only run is for an older version"
        );
    }

    /// Minimal tables touched by [`schema_decision`]: text sources plus the
    /// 0067 version/run/record tables. Schema `s-1` has two versions (`v-1`,
    /// then current `v-2`); every asset carries text so only the done rule
    /// varies.
    fn schema_run_db() -> Connection {
        let conn = Connection::open_in_memory().expect("db");
        conn.execute_batch(
            "CREATE TABLE extractions(id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, text_content TEXT NOT NULL);\n             CREATE TABLE transcriptions(id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, text_content TEXT NOT NULL);\n             CREATE TABLE extraction_schemas(id TEXT PRIMARY KEY, name TEXT NOT NULL);\n             CREATE TABLE extraction_schema_versions(id TEXT PRIMARY KEY, schema_id TEXT NOT NULL,\n               version_no INTEGER NOT NULL, fields_json TEXT NOT NULL DEFAULT '[]',\n               model TEXT NOT NULL DEFAULT '', protocol_hash TEXT NOT NULL DEFAULT '',\n               created_at INTEGER NOT NULL DEFAULT 0, UNIQUE(schema_id, version_no));\n             CREATE TABLE extraction_records(id TEXT PRIMARY KEY, schema_id TEXT NOT NULL,\n               asset_id TEXT NOT NULL, item_id TEXT NOT NULL DEFAULT 'i-1',\n               record_json TEXT NOT NULL DEFAULT '{}', created_at INTEGER NOT NULL DEFAULT 0);\n             CREATE TABLE extraction_runs(id TEXT PRIMARY KEY, schema_id TEXT NOT NULL,\n               schema_version_id TEXT, asset_id TEXT NOT NULL, provider TEXT, model_id TEXT,\n               record_count INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL DEFAULT 0);",
        )
        .expect("schema tables");
        for asset in ["a_zero", "a_old", "a_fresh", "a_done", "a_stale_records"] {
            conn.execute(
                "INSERT INTO extractions (id, asset_id, text_content) VALUES (?1, ?2, 'texto con contenido')",
                [format!("e-{asset}"), asset.to_string()],
            )
            .expect("text");
        }
        conn.execute(
            "INSERT INTO extraction_schemas (id, name) VALUES ('s-1', 'Ficha')",
            [],
        )
        .expect("schema");
        conn.execute(
            "INSERT INTO extraction_schema_versions (id, schema_id, version_no) VALUES ('v-1', 's-1', 1), ('v-2', 's-1', 2)",
            [],
        )
        .expect("versions");
        // Zero records on the current version: billed once, must not run again.
        conn.execute(
            "INSERT INTO extraction_runs (id, schema_id, schema_version_id, asset_id, record_count)\n             VALUES ('r-zero', 's-1', 'v-2', 'a_zero', 0)",
            [],
        )
        .expect("current zero-result run");
        // Zero records on an older version: the schema changed since.
        conn.execute(
            "INSERT INTO extraction_runs (id, schema_id, schema_version_id, asset_id, record_count)\n             VALUES ('r-old', 's-1', 'v-1', 'a_old', 0)",
            [],
        )
        .expect("older zero-result run");
        // Records: done, with and without a current-version run.
        conn.execute(
            "INSERT INTO extraction_records (id, schema_id, asset_id) VALUES ('rec-1', 's-1', 'a_done')",
            [],
        )
        .expect("record");
        conn.execute(
            "INSERT INTO extraction_records (id, schema_id, asset_id) VALUES ('rec-2', 's-1', 'a_stale_records')",
            [],
        )
        .expect("stale record");
        conn.execute(
            "INSERT INTO extraction_runs (id, schema_id, schema_version_id, asset_id, record_count)\n             VALUES ('r-stale', 's-1', 'v-1', 'a_stale_records', 2)",
            [],
        )
        .expect("older run with records");
        conn
    }

    #[test]
    fn legacy_local_hash_matches_the_stamp_found_in_archives() {
        assert_eq!(
            legacy_local_canonical_contract_hash(),
            "54e7388f6c87b755ea281ef543ed5f2b24548a2412fdcbb2611c4b2c2442fba4"
        );
    }

    #[test]
    fn restamp_moves_legacy_local_rows_to_the_canonical_contract_only() {
        let conn = Connection::open_in_memory().expect("db");
        conn.execute_batch(
            "CREATE TABLE vec_assets(asset_id TEXT PRIMARY KEY, embedding_model TEXT NOT NULL, embedding_contract TEXT NOT NULL);
             CREATE TABLE rag_chunks(id TEXT PRIMARY KEY, embedding_model TEXT NOT NULL, embedding_contract TEXT NOT NULL);",
        )
        .expect("schema");
        let legacy = legacy_local_canonical_contract_hash();
        for (table, id, model, contract) in [
            (
                "vec_assets",
                "a",
                CANONICAL_EMBEDDING_MODEL,
                legacy.as_str(),
            ),
            (
                "vec_assets",
                "b",
                CANONICAL_EMBEDDING_MODEL,
                CANONICAL_EMBEDDING_CONTRACT_V1,
            ),
            ("vec_assets", "c", "custom/model", legacy.as_str()),
            (
                "rag_chunks",
                "a-0",
                CANONICAL_EMBEDDING_MODEL,
                legacy.as_str(),
            ),
            ("rag_chunks", "x-0", "custom/model", "other-space"),
        ] {
            let id_col = if table == "vec_assets" {
                "asset_id"
            } else {
                "id"
            };
            conn.execute(
                &format!("INSERT INTO {table}({id_col}, embedding_model, embedding_contract) VALUES (?1, ?2, ?3)"),
                [id, model, contract],
            )
            .expect("row");
        }

        assert_eq!(
            restamp_legacy_local_embedding_contract(&conn).expect("restamp"),
            2
        );
        assert_eq!(
            restamp_legacy_local_embedding_contract(&conn).expect("again"),
            0
        );

        let stamp = |table: &str, id_col: &str, id: &str| -> String {
            conn.query_row(
                &format!("SELECT embedding_contract FROM {table} WHERE {id_col} = ?1"),
                [id],
                |row| row.get(0),
            )
            .expect("stamp")
        };
        assert_eq!(
            stamp("vec_assets", "asset_id", "a"),
            CANONICAL_EMBEDDING_CONTRACT_V1
        );
        assert_eq!(
            stamp("rag_chunks", "id", "a-0"),
            CANONICAL_EMBEDDING_CONTRACT_V1
        );
        assert_eq!(
            stamp("vec_assets", "asset_id", "c"),
            legacy,
            "another model is untouched"
        );
        assert_eq!(stamp("rag_chunks", "id", "x-0"), "other-space");
    }

    #[test]
    fn chunk_counter_matches_the_chunker_on_boundaries() {
        for len in [
            0, 1, 799, 800, 801, 899, 900, 901, 1500, 1600, 1601, 2300, 10000,
        ] {
            let text = "a".repeat(len);
            let source = crate::nlp::embeddings::RagChunkSource {
                asset_id: "a".to_string(),
                item_id: "i".to_string(),
                source_kind: crate::nlp::embeddings::RagChunkSourceKind::Extraction,
                source_id: "e".to_string(),
                text: text.clone(),
            };
            let planned = if len == 0 {
                0
            } else {
                crate::nlp::embeddings::plan_rag_chunks(&source)
                    .expect("plan")
                    .len()
            };
            assert_eq!(
                expected_chunk_count(len),
                planned,
                "counter must agree with plan_rag_chunks at len {len}"
            );
        }
    }
}
