//! Batch image preprocessing (T9a, S9/D9): orientation + deskew as queue work.
//!
//! One asset is one unit: read its file, run the same pipeline the viewer
//! button runs (`ocr::preprocess::preprocess` over `DocOrientation`), save a
//! new versioned file only when something changed, and publish inside the
//! commit transaction (guarded `assets.path` update + `asset_history` row).
//! The worker never downloads the orientation model: without it the pipeline
//! still deskews and reports `orientationAvailable: false`, under the same
//! contract.

use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::AppHandle;

use super::scheduler::{
    ClaimedTask, EngineOutput, ExecCtx, ExecOutput, ExecResult, Executor, StopFlag,
};
use crate::db::open::open_archive_connection;

/// Batch task kind for the operation (`"preprocess"` in the batch's
/// `operations` list).
pub const PREPROCESS_TASK_KIND: &str = "preprocess";

/// Pinned on every preprocess task; bump it when the pipeline changes shape.
pub const PREPROCESS_TASK_CONTRACT: &str = "preprocess:v1";

/// Whole-asset preprocessing result in plain data. Checkpoint-serializable.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreprocessComputeOutput {
    /// Whether the pipeline changed the image.
    pub changed: bool,
    /// Turn applied, clockwise: 0, 90, 180 or 270.
    pub rotation_degrees: i32,
    /// Share of the four test-time turns that agreed, if read.
    pub orientation_confidence: Option<f32>,
    /// Whether the orientation model was present and gave a reading.
    pub orientation_available: bool,
    /// Clockwise correction applied, in degrees; 0 when none.
    pub skew_degrees: f32,
    /// Whether the page was found in the photo and flattened.
    pub perspective_corrected: bool,
    /// The `assets.path` value worked on (the guard the publisher compares).
    pub source_path: String,
    /// SHA-256 of the source file bytes.
    pub source_sha256: String,
    /// SHA-256 of the output file (equal to the source when unchanged).
    pub output_sha256: String,
    /// The new versioned `assets.path` value, when something changed.
    pub new_path: Option<String>,
}

/// Publishes one preprocessed image inside the commit transaction: guarded
/// `assets.path` update (comparing the source path worked on) plus the
/// `image_preprocess` history row, or — when nothing changed — only the
/// history row with equal hashes. Runs inside the commit transaction (never
/// begins its own) so the path and the receipt confirm together. No manual
/// oplog insert: `trg_sync_assets_u` captures the sync row.
pub fn publish_preprocess_output(
    conn: &Connection,
    asset_id: &str,
    output: &PreprocessComputeOutput,
) -> Result<(), String> {
    let params = serde_json::json!({
        "contract": PREPROCESS_TASK_CONTRACT,
        "rotationDegrees": output.rotation_degrees,
        "orientationConfidence": output.orientation_confidence,
        "orientationAvailable": output.orientation_available,
        "skewDegrees": output.skew_degrees,
        "perspectiveCorrected": output.perspective_corrected,
        "changed": output.changed,
    });
    if let Some(new_path) = &output.new_path {
        let changed = conn
            .execute(
                "UPDATE assets SET path = ?1
                  WHERE id = ?2 AND path = ?3
                    AND type = 'image' AND parent_asset_id IS NULL",
                rusqlite::params![new_path, asset_id, output.source_path],
            )
            .map_err(|e| format!("Failed to publish preprocessed image of {asset_id}: {e}"))?;
        if changed != 1 {
            return Err(format!(
                "source_changed: file identity of {asset_id} moved mid-computation"
            ));
        }
    } else if output.source_path.is_empty() {
        return Err(format!(
            "Invalid preprocess output for {asset_id}: no source path"
        ));
    } else {
        // Unchanged: the asset must still point at the file worked on, or a
        // concurrent edit moved it under the computation.
        let current: String = conn
            .query_row("SELECT path FROM assets WHERE id = ?1", [asset_id], |row| {
                row.get(0)
            })
            .map_err(|e| format!("Failed to read path of {asset_id}: {e}"))?;
        if current != output.source_path {
            return Err(format!(
                "source_changed: file identity of {asset_id} moved mid-computation"
            ));
        }
    }
    let tool = "EntropIA preprocess (PP-LCNet orientation + deskew)";
    let mut event = crate::asset_history::ProcessEvent::new(asset_id, "image_preprocess", tool)
        .params(params)
        .input_sha256(Some(output.source_sha256.clone()))
        .output_sha256(Some(output.output_sha256.clone()));
    if output.orientation_available {
        event = event.model("PP-LCNet_x1_0_doc_ori");
    }
    crate::asset_history::record(conn, &event)?;
    Ok(())
}

/// Best-effort removal of the versioned file a computation wrote when its
/// publication was refused (for example `source_changed` after a viewer
/// edit moved the asset): nothing references it, so a retry would otherwise
/// leak a full-size orphan. The file the computation worked on is never
/// removed, and a missing file is not an error.
fn discard_unpublished_version(
    output: &PreprocessComputeOutput,
    resolve: impl Fn(&str) -> Option<PathBuf>,
) {
    let Some(new_path) = output.new_path.as_deref() else {
        return;
    };
    if new_path == output.source_path {
        return;
    }
    let Some(absolute) = resolve(new_path) else {
        return;
    };
    if let Err(error) = std::fs::remove_file(&absolute) {
        if error.kind() != std::io::ErrorKind::NotFound {
            log::warn!(
                target: "processing",
                "could not remove unpublished preprocess output {}: {error}",
                absolute.display()
            );
        }
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    use std::fmt::Write as _;
    for b in digest {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn is_alpha_capable(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            ["png", "webp", "gif"]
                .iter()
                .any(|f| ext.eq_ignore_ascii_case(f))
        })
}

fn save_preprocessed(img: &image::DynamicImage, source_absolute: &str) -> Result<String, String> {
    use image::codecs::jpeg::JpegEncoder;
    let new_absolute = if is_alpha_capable(source_absolute) {
        let p = crate::image_edit::next_version_path(source_absolute, Some("png"));
        img.save_with_format(&p, image::ImageFormat::Png)
            .map_err(|e| format!("Failed to save preprocessed image: {e}"))?;
        p
    } else {
        let p = crate::image_edit::next_version_path(source_absolute, None);
        let is_jpeg = Path::new(&p)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg"));
        if is_jpeg {
            let writer = std::io::BufWriter::new(
                std::fs::File::create(&p)
                    .map_err(|e| format!("Failed to save preprocessed image: {e}"))?,
            );
            img.write_with_encoder(JpegEncoder::new_with_quality(
                writer,
                crate::image_edit::JPEG_QUALITY,
            ))
            .map_err(|e| format!("Failed to save preprocessed image: {e}"))?;
        } else {
            img.save(&p)
                .map_err(|e| format!("Failed to save preprocessed image: {e}"))?;
        }
        p
    };
    Ok(new_absolute)
}

pub struct PreprocessExecutor {
    app: AppHandle,
    db_path: PathBuf,
}

impl PreprocessExecutor {
    pub fn new(app: AppHandle, db_path: PathBuf) -> Self {
        Self { app, db_path }
    }
}

impl Executor for PreprocessExecutor {
    fn kinds(&self) -> &[&str] {
        &[PREPROCESS_TASK_KIND]
    }

    fn on_publish_failed(&self, _task: &ClaimedTask, output: &EngineOutput) {
        if let EngineOutput::Preprocess(preprocess) = output {
            discard_unpublished_version(preprocess, |stored| {
                crate::path_utils::resolve_asset_path_at_boundary(stored, &self.app)
                    .ok()
                    .map(PathBuf::from)
            });
        }
    }

    fn run(&self, ctx: &ExecCtx, task: &ClaimedTask, stop: &StopFlag) -> ExecResult {
        let fatal = |code: &str, message: String| ExecResult {
            checkpoints: Vec::new(),
            progress_total: None,
            engine_output: None,
            output: ExecOutput::Fatal {
                code: code.to_string(),
                message,
            },
        };
        if stop.stopped() {
            return ExecResult {
                checkpoints: Vec::new(),
                progress_total: None,
                engine_output: None,
                output: ExecOutput::Stopped,
            };
        }
        let conn = match open_archive_connection(&self.db_path) {
            Ok(conn) => conn,
            Err(error) => return fatal("storage_unavailable", error),
        };
        let row: Option<(String, String, Option<String>)> = match conn.query_row(
            "SELECT path, type, parent_asset_id FROM assets WHERE id = ?1",
            [&task.asset_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ) {
            Ok(row) => Some(row),
            Err(rusqlite::Error::QueryReturnedNoRows) => None,
            Err(error) => return fatal("storage_unavailable", error.to_string()),
        };
        let Some((stored, asset_type, parent)) = row else {
            return fatal(
                "source_deleted",
                format!("Asset {} no longer exists", task.asset_id),
            );
        };
        drop(conn);
        if asset_type != "image" || parent.is_some() {
            return fatal(
                "unsupported_type",
                format!("Asset {} is not a loose image", task.asset_id),
            );
        }
        let absolute = match crate::path_utils::resolve_asset_path_at_boundary(&stored, &self.app) {
            Ok(path) => path,
            Err(error) => return fatal("file_missing", error),
        };
        let bytes = match std::fs::read(&absolute) {
            Ok(bytes) => bytes,
            Err(error) => {
                return fatal(
                    "file_missing",
                    format!("Failed to read {absolute}: {error}"),
                )
            }
        };
        let source_sha = sha256_hex(&bytes);
        let img = match crate::image_orient::decode_oriented(&absolute) {
            Ok(img) => img,
            Err(error) => return fatal("unreadable_image", error),
        };
        if stop.stopped() {
            return ExecResult {
                checkpoints: Vec::new(),
                progress_total: None,
                engine_output: None,
                output: ExecOutput::Stopped,
            };
        }
        // Worker never downloads: `model_path` only returns a file that is
        // already verified on disk (bundled on Pro, consented download on Lite).
        let orientation_model_path =
            crate::ocr::doc_orientation_local::model_path(&self.app, &self.db_path);
        let doc_quad_model_path = crate::ocr::doc_quad_local::model_path(&self.db_path);
        let orientation_model = orientation_model_path
            .as_deref()
            .and_then(crate::ocr::preprocess::DocOrientation::open);
        let mut doc_quad_model = doc_quad_model_path
            .as_deref()
            .and_then(crate::ocr::doc_quad::DocQuadNet::open);
        let (changed, report) = crate::ocr::preprocess::preprocess_with_models(
            &img,
            orientation_model.as_ref(),
            doc_quad_model.as_mut(),
        );
        let (new_stored, output_sha, changed_flag) = match changed {
            None => (None, source_sha.clone(), false),
            Some(result) => {
                let new_absolute = match save_preprocessed(&result, &absolute) {
                    Ok(path) => path,
                    Err(error) => return fatal("preprocess_failed", error),
                };
                let new_bytes = match std::fs::read(&new_absolute) {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        return fatal(
                            "preprocess_failed",
                            format!("Failed to read preprocessed file: {error}"),
                        )
                    }
                };
                let new_sha = sha256_hex(&new_bytes);
                let stored_new =
                    crate::path_utils::store_asset_path_at_boundary(&new_absolute, &self.app);
                (Some(stored_new), new_sha, true)
            }
        };
        let output = PreprocessComputeOutput {
            changed: changed_flag,
            rotation_degrees: report.rotation_degrees,
            orientation_confidence: report.orientation_confidence,
            orientation_available: report.orientation_available,
            skew_degrees: report.skew_degrees,
            perspective_corrected: report.perspective_corrected,
            source_path: stored,
            source_sha256: source_sha,
            output_sha256: output_sha,
            new_path: new_stored,
        };
        let outcome = if output.changed {
            "changed"
        } else {
            "no_change"
        }
        .to_string();
        let receipt = serde_json::json!({
            "changed": output.changed,
            "rotationDegrees": output.rotation_degrees,
            "skewDegrees": output.skew_degrees,
            "perspectiveCorrected": output.perspective_corrected,
        })
        .to_string();
        // One checkpoint so `progress_done` counts this file (the commit
        // deletes checkpoints but keeps the counted progress).
        let checkpoint = crate::processing::repository::NewCheckpoint {
            unit_key: "file".to_string(),
            input_fingerprint: task.input_fingerprint.clone(),
            contract_hash: task.contract_hash.clone(),
            payload: receipt.clone(),
            payload_checksum: sha256_hex(receipt.as_bytes()),
        };
        // Silence unused-ctx warning: preprocess stages in memory like the
        // correction executor (no fenced pre-persist).
        let _ = ctx;
        ExecResult {
            checkpoints: vec![checkpoint],
            progress_total: Some(1),
            engine_output: Some(EngineOutput::Preprocess(output)),
            output: ExecOutput::Success { outcome, receipt },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn_with_history() -> Connection {
        let conn = Connection::open_in_memory().expect("db");
        conn.execute_batch(
            "CREATE TABLE assets (id TEXT PRIMARY KEY, item_id TEXT NOT NULL, path TEXT NOT NULL, type TEXT NOT NULL, parent_asset_id TEXT, created_at INTEGER NOT NULL);\n             CREATE TABLE asset_process_events (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, process TEXT NOT NULL, tool TEXT NOT NULL, tool_version TEXT, model TEXT, model_version TEXT, app_version TEXT NOT NULL, params_json TEXT, input_sha256 TEXT, output_sha256 TEXT, created_at INTEGER NOT NULL);",
        )
        .expect("tables");
        conn
    }

    #[test]
    fn unchanged_output_only_records_history_with_equal_hashes() {
        let conn = conn_with_history();
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, created_at) VALUES ('a1', 'i1', 'a1.png', 'image', 1)",
            [],
        )
        .expect("asset");
        let output = PreprocessComputeOutput {
            changed: false,
            rotation_degrees: 0,
            orientation_confidence: None,
            orientation_available: false,
            skew_degrees: 0.0,
            perspective_corrected: false,
            source_path: "a1.png".to_string(),
            source_sha256: "abc".to_string(),
            output_sha256: "abc".to_string(),
            new_path: None,
        };
        publish_preprocess_output(&conn, "a1", &output).expect("publish no-change");
        let path: String = conn
            .query_row("SELECT path FROM assets WHERE id = 'a1'", [], |row| {
                row.get(0)
            })
            .expect("path");
        assert_eq!(path, "a1.png");
        let (input, out): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT input_sha256, output_sha256 FROM asset_process_events WHERE asset_id = 'a1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("history");
        assert_eq!(input, Some("abc".to_string()));
        assert_eq!(out, Some("abc".to_string()));
    }

    #[test]
    fn changed_output_moves_the_guarded_path() {
        let conn = conn_with_history();
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, created_at) VALUES ('a1', 'i1', 'a1.png', 'image', 1)",
            [],
        )
        .expect("asset");
        let output = PreprocessComputeOutput {
            changed: true,
            rotation_degrees: 90,
            orientation_confidence: Some(1.0),
            orientation_available: true,
            skew_degrees: 0.0,
            perspective_corrected: false,
            source_path: "a1.png".to_string(),
            source_sha256: "abc".to_string(),
            output_sha256: "def".to_string(),
            new_path: Some("a1_v2.png".to_string()),
        };
        publish_preprocess_output(&conn, "a1", &output).expect("publish change");
        let path: String = conn
            .query_row("SELECT path FROM assets WHERE id = 'a1'", [], |row| {
                row.get(0)
            })
            .expect("path");
        assert_eq!(path, "a1_v2.png");
    }

    #[test]
    fn a_moved_source_refuses_instead_of_overwriting() {
        let conn = conn_with_history();
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, created_at) VALUES ('a1', 'i1', 'a1_v2.png', 'image', 1)",
            [],
        )
        .expect("asset");
        let output = PreprocessComputeOutput {
            changed: true,
            rotation_degrees: 90,
            orientation_confidence: Some(1.0),
            orientation_available: true,
            skew_degrees: 0.0,
            perspective_corrected: false,
            source_path: "a1.png".to_string(),
            source_sha256: "abc".to_string(),
            output_sha256: "def".to_string(),
            new_path: Some("a1_v3.png".to_string()),
        };
        let error = publish_preprocess_output(&conn, "a1", &output).expect_err("must refuse");
        assert!(error.starts_with("source_changed"), "{error}");
    }

    #[test]
    fn a_refused_publish_removes_the_new_version_but_keeps_the_source() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("a1.png");
        let version = dir.path().join("a1_v3.png");
        std::fs::write(&source, b"original").expect("source");
        std::fs::write(&version, b"preprocessed").expect("version");
        let conn = conn_with_history();
        // A viewer edit moved the asset while the computation ran.
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, created_at) VALUES ('a1', 'i1', 'a1_v2.png', 'image', 1)",
            [],
        )
        .expect("asset");
        let output = PreprocessComputeOutput {
            changed: true,
            rotation_degrees: 90,
            orientation_confidence: Some(1.0),
            orientation_available: true,
            skew_degrees: 0.0,
            perspective_corrected: false,
            source_path: "a1.png".to_string(),
            source_sha256: "abc".to_string(),
            output_sha256: "def".to_string(),
            new_path: Some("a1_v3.png".to_string()),
        };
        let error = publish_preprocess_output(&conn, "a1", &output).expect_err("must refuse");
        assert!(error.starts_with("source_changed"), "{error}");
        discard_unpublished_version(&output, |stored| Some(dir.path().join(stored)));
        assert!(
            !version.exists(),
            "the unreferenced version must be removed"
        );
        assert_eq!(std::fs::read(&source).expect("source kept"), b"original");
    }

    #[test]
    fn discarding_never_touches_the_source_or_an_unchanged_output() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("a1.png");
        std::fs::write(&source, b"original").expect("source");
        let mut output = PreprocessComputeOutput {
            changed: false,
            rotation_degrees: 0,
            orientation_confidence: None,
            orientation_available: false,
            skew_degrees: 0.0,
            perspective_corrected: false,
            source_path: "a1.png".to_string(),
            source_sha256: "abc".to_string(),
            output_sha256: "abc".to_string(),
            new_path: None,
        };
        discard_unpublished_version(&output, |stored| Some(dir.path().join(stored)));
        assert!(source.exists());
        output.new_path = Some("a1.png".to_string());
        discard_unpublished_version(&output, |stored| Some(dir.path().join(stored)));
        assert!(source.exists());
    }
}
