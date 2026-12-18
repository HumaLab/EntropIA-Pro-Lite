//! Going back to the native text of a PDF page (ENT-002).
//!
//! A forced OCR overwrites the one synced extraction row, so keeping a second
//! copy of the native text would have needed migration 0067 and a schema_tag
//! bump for every device. The native text needs no such copy: it is a function
//! of the stored source PDF's text layer, so «preservar… y su posibilidad de
//! recuperación» is met by re-deriving it from the file on demand. The forced
//! OCR becomes the current row, and this module reads the layer back and
//! saves it as the current row with method `native` — through the same atomic
//! publish path the queue uses, so extraction, layout, history and the OCRC
//! state stay consistent.
//!
//! Never available over a manual correction: the backend refuses it, and the
//! item view never offers it there.

use rusqlite::Connection;
use tauri::{AppHandle, State};

use crate::db::commands::run_blocking_db_task;
use crate::db::state::AppDbState;

/// Re-derives the native text of one stored PDF from its bytes and saves it
/// as the current extraction row with method `native`.
///
/// Refuses, in order: a page whose latest writer was a manual correction, a
/// page with no extraction yet, a page already showing its native text, and a
/// file whose text layer is missing or too poor to read. Reads rows only and
/// writes through the queue's atomic publish path; never touches the queue.
pub(crate) fn restore_native_text_in(
    conn: &Connection,
    asset_id: &str,
    stored_path: &str,
    file_bytes: &[u8],
) -> Result<String, String> {
    if crate::asset_history::text_is_edited_by_hand(conn, asset_id)? {
        return Err(
            "No se puede restaurar el texto nativo: la página tiene correcciones hechas a mano."
                .to_string(),
        );
    }
    let current: Option<String> = conn
        .query_row(
            "SELECT method FROM extractions WHERE asset_id = ?1",
            [asset_id],
            |row| row.get(0),
        )
        .map(Some)
        .or_else(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(format!(
                "Failed to read the extraction of {asset_id}: {other}"
            )),
        })?;
    match current.as_deref() {
        None => {
            return Err("Esta página todavía no tiene texto extraído.".to_string());
        }
        Some("native") => {
            return Err("Esta página ya muestra su texto nativo.".to_string());
        }
        Some(_) => {}
    }
    let text = super::pdf::extract_pdf_text(file_bytes)?;
    if !super::pdf::is_quality_text(&text) {
        return Err(
            "Este PDF no tiene una capa de texto aprovechable: está escaneado o su texto no se puede leer."
                .to_string(),
        );
    }
    let source = crate::derived_source::SourceStamp::of(stored_path, file_bytes);
    crate::processing::ocr::publish_ocr_output(
        conn,
        asset_id,
        &crate::processing::ocr::native_page_output(text.clone(), source),
    )?;
    Ok(text)
}

/// Whether raw PDF bytes hold a text layer worth going back to: it extracts
/// and passes the same quality bar the OCR fallback uses.
pub(crate) fn native_layer_available_in(file_bytes: &[u8]) -> bool {
    super::pdf::extract_pdf_text(file_bytes)
        .map(|text| super::pdf::is_quality_text(&text))
        .unwrap_or(false)
}

fn read_asset_identity(conn: &Connection, asset_id: &str) -> Result<(String, String), String> {
    conn.query_row(
        "SELECT path, type FROM assets WHERE id = ?1",
        [asset_id],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
    )
    .map_err(|_| format!("invalid_selection: unknown asset {asset_id}"))
}

/// Whether the stored PDF of an asset keeps a quality text layer. Never fails:
/// not knowing means no restore button, so every failure reads as `false`.
/// Only PDF pages can hold native text.
#[tauri::command]
pub async fn native_text_available(
    asset_id: String,
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<bool, String> {
    let db = db.inner().clone();
    let (stored_path, asset_type) = run_blocking_db_task(move || {
        let conn = db
            .ui_conn
            .lock()
            .map_err(|e| format!("DB lock poisoned: {e}"))?;
        read_asset_identity(&conn, &asset_id)
    })
    .await?;
    if asset_type != "pdf" {
        return Ok(false);
    }
    let asset_path = crate::path_utils::resolve_asset_path_at_boundary(&stored_path, &app_handle)?;
    let bytes = tokio::task::spawn_blocking(move || {
        std::fs::read(&asset_path).map_err(|e| format!("Failed to read {asset_path}: {e}"))
    })
    .await
    .map_err(|e| format!("PDF read task panicked: {e}"))??;
    tokio::task::spawn_blocking(move || native_layer_available_in(&bytes))
        .await
        .map_err(|e| format!("Native layer probe panicked: {e}"))
}

/// Re-derives the text of one PDF page from its stored file and saves it as
/// the current row with method `native`. Refuses over manual corrections.
#[tauri::command]
pub async fn restore_native_text(
    asset_id: String,
    db: State<'_, AppDbState>,
    app_handle: AppHandle,
) -> Result<(), String> {
    let db = db.inner().clone();
    let db_for_identity = db.clone();
    let asset_id_for_identity = asset_id.clone();
    let (stored_path, asset_type) = run_blocking_db_task(move || {
        let conn = db_for_identity
            .ui_conn
            .lock()
            .map_err(|e| format!("DB lock poisoned: {e}"))?;
        read_asset_identity(&conn, &asset_id_for_identity)
    })
    .await?;
    if asset_type != "pdf" {
        return Err("Solo las páginas PDF tienen texto nativo para restaurar.".to_string());
    }
    let asset_path = crate::path_utils::resolve_asset_path_at_boundary(&stored_path, &app_handle)?;
    let bytes = tokio::task::spawn_blocking(move || {
        std::fs::read(&asset_path).map_err(|e| format!("Failed to read {asset_path}: {e}"))
    })
    .await
    .map_err(|e| format!("PDF read task panicked: {e}"))??;
    run_blocking_db_task(move || {
        let conn = db
            .ui_conn
            .lock()
            .map_err(|e| format!("DB lock poisoned: {e}"))?;
        restore_native_text_in(&conn, &asset_id, &stored_path, &bytes)?;
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::OptionalExtension;

    const NATIVE_TEXT: &str = "Acta de la asamblea del puerto celebrada el doce de marzo con la presencia de los delegados de cada sección y la lectura del informe anual de la comisión directiva para su aprobación por unanimidad de los presentes en la sala.";

    /// One PDF page whose text layer holds `text`, built the way the pdf
    /// tests build theirs: lopdf with a Type1 font, so `pdf-extract` takes
    /// its normal path.
    fn text_layer_pdf(text: &str) -> Vec<u8> {
        use lopdf::{dictionary, Document, Object, Stream};
        let mut document = Document::with_version("1.5");
        let font_id = document.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });
        let resources_id = document.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
        });
        let content = document.add_object(Stream::new(
            dictionary! {},
            format!("BT /F1 12 Tf 20 100 Td ({text}) Tj ET").into_bytes(),
        ));
        let pages_id = document.new_object_id();
        let page_id = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Resources" => resources_id,
            "Contents" => content,
        });
        document.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Count" => 1,
                "Kids" => vec![page_id.into()],
            }),
        );
        let catalog_id = document.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        document.trailer.set("Root", catalog_id);
        let mut bytes = Vec::new();
        document.save_to(&mut bytes).expect("serialize text PDF");
        bytes
    }

    /// A valid one-page PDF with no text layer at all.
    fn empty_pdf() -> Vec<u8> {
        use lopdf::{dictionary, Document, Object};
        let mut document = Document::with_version("1.5");
        let pages_id = document.new_object_id();
        let page_id = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        });
        document.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Count" => 1,
                "Kids" => vec![page_id.into()],
            }),
        );
        let catalog_id = document.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        document.trailer.set("Root", catalog_id);
        let mut bytes = Vec::new();
        document.save_to(&mut bytes).expect("serialize empty PDF");
        bytes
    }

    fn memory_db() -> Connection {
        let conn = Connection::open_in_memory().expect("memory db");
        conn.execute_batch(
            "CREATE TABLE extractions (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, text_content TEXT NOT NULL, method TEXT NOT NULL, confidence REAL, created_at INTEGER NOT NULL, source_path TEXT, source_sha256 TEXT, edited_by_hand_at INTEGER);
             CREATE UNIQUE INDEX idx_extractions_asset_id_unique ON extractions(asset_id);
             CREATE TABLE layouts (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, regions TEXT NOT NULL, blocks TEXT NOT NULL, model TEXT NOT NULL, image_width INTEGER NOT NULL, image_height INTEGER NOT NULL, created_at INTEGER NOT NULL, source_path TEXT, source_sha256 TEXT);
             CREATE UNIQUE INDEX idx_layouts_asset_id_unique ON layouts(asset_id);
             CREATE TABLE llm_results (id TEXT PRIMARY KEY, target_id TEXT NOT NULL, target_type TEXT NOT NULL DEFAULT 'unknown', job_type TEXT NOT NULL, result TEXT NOT NULL, created_at INTEGER NOT NULL);
             CREATE TABLE ocr_correction_backups (asset_id TEXT PRIMARY KEY, text_content TEXT NOT NULL);
             CREATE TABLE asset_process_events (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, process TEXT NOT NULL, tool TEXT NOT NULL, tool_version TEXT, model TEXT, model_version TEXT, app_version TEXT NOT NULL, params_json TEXT, input_sha256 TEXT, output_sha256 TEXT, created_at INTEGER NOT NULL);",
        )
        .expect("restore fixture");
        conn
    }

    fn insert_extraction(conn: &Connection, asset_id: &str, method: &str, text: &str) {
        conn.execute(
            "INSERT INTO extractions(id, asset_id, text_content, method, created_at) VALUES (?1, ?2, ?3, ?4, 1)",
            [format!("ext-{asset_id}"), asset_id.to_string(), text.to_string(), method.to_string()],
        )
        .expect("insert extraction");
    }

    fn record_hand_edit(conn: &Connection, asset_id: &str) {
        conn.execute(
            "INSERT INTO asset_process_events(id, asset_id, process, tool, app_version, created_at) VALUES (?1, ?2, 'text_edit', 'test', 'test', 2)",
            [format!("ev-{asset_id}"), asset_id.to_string()],
        )
        .expect("insert hand edit");
    }

    fn extraction_method(conn: &Connection, asset_id: &str) -> Option<String> {
        conn.query_row(
            "SELECT method FROM extractions WHERE asset_id = ?1",
            [asset_id],
            |row| row.get(0),
        )
        .optional()
        .expect("read method")
    }

    #[test]
    fn restores_native_text_over_a_forced_ocr_result() {
        let conn = memory_db();
        insert_extraction(&conn, "p1", "paddle", "texto del ocr forzado");
        let bytes = text_layer_pdf(NATIVE_TEXT);

        let restored =
            restore_native_text_in(&conn, "p1", "assets/p1.pdf", &bytes).expect("restore native");

        assert!(
            restored.contains("unanimidad"),
            "the layer text comes back: {restored:?}"
        );
        assert_eq!(extraction_method(&conn, "p1").as_deref(), Some("native"));
        let text: String = conn
            .query_row(
                "SELECT text_content FROM extractions WHERE asset_id = 'p1'",
                [],
                |row| row.get(0),
            )
            .expect("read text");
        assert!(
            text.contains("unanimidad"),
            "the row holds the layer: {text:?}"
        );
        // The forced OCR stays traceable in the history, newest first.
        let latest: String = conn
            .query_row(
                "SELECT process FROM asset_process_events WHERE asset_id = 'p1' ORDER BY created_at DESC, rowid DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .expect("read history");
        assert_eq!(latest, crate::asset_history::PROCESS_OCR);
    }

    #[test]
    fn refuses_over_a_manual_correction() {
        let conn = memory_db();
        insert_extraction(&conn, "p1", "paddle", "texto corregido a mano");
        conn.execute(
            "UPDATE extractions SET edited_by_hand_at = 2 WHERE asset_id = 'p1'",
            [],
        )
        .expect("seed hand-edit marker");
        record_hand_edit(&conn, "p1");
        let bytes = text_layer_pdf(NATIVE_TEXT);

        let error =
            restore_native_text_in(&conn, "p1", "assets/p1.pdf", &bytes).expect_err("hand edit");

        assert!(error.contains("mano"), "unexpected error: {error}");
        assert_eq!(extraction_method(&conn, "p1").as_deref(), Some("paddle"));
    }

    #[test]
    fn refuses_when_the_page_already_shows_its_native_text() {
        let conn = memory_db();
        insert_extraction(&conn, "p1", "native", NATIVE_TEXT);
        let bytes = text_layer_pdf(NATIVE_TEXT);

        let error = restore_native_text_in(&conn, "p1", "assets/p1.pdf", &bytes)
            .expect_err("already native");

        assert!(error.contains("ya muestra"), "unexpected error: {error}");
    }

    #[test]
    fn refuses_when_there_is_no_quality_layer() {
        let conn = memory_db();
        insert_extraction(&conn, "p1", "glm_ocr", "texto del ocr de alta");
        let bytes = empty_pdf();

        let error =
            restore_native_text_in(&conn, "p1", "assets/p1.pdf", &bytes).expect_err("no layer");

        assert!(error.contains("capa"), "unexpected error: {error}");
        assert_eq!(extraction_method(&conn, "p1").as_deref(), Some("glm_ocr"));
    }

    #[test]
    fn refuses_when_there_is_no_extraction_yet() {
        let conn = memory_db();
        let bytes = text_layer_pdf(NATIVE_TEXT);

        let error = restore_native_text_in(&conn, "p1", "assets/p1.pdf", &bytes)
            .expect_err("no extraction");

        assert!(error.contains("todavía no"), "unexpected error: {error}");
    }

    #[test]
    fn the_layer_probe_reports_what_the_restore_would_find() {
        assert!(native_layer_available_in(&text_layer_pdf(NATIVE_TEXT)));
        assert!(!native_layer_available_in(&empty_pdf()));
        assert!(!native_layer_available_in(b"not a pdf at all"));
    }
}
