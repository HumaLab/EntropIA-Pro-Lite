//! Manual layout correction: re-recognize ONE layout block after the user
//! moved or resized its box (or drew a new box before or after it).
//!
//! A layout pass sometimes misses a box or cuts a paragraph short, and
//! the text under the missing part never reaches the extraction. The viewer
//! lets the user fix the box geometry; this command then:
//!
//! 1. crops the page image to the corrected box,
//! 2. recognizes only that crop with local OCRL (in Pro, with PP-OCRv5 Latin
//!    while the shared engine is not chosen or not installed),
//! 3. writes the new geometry and content back into the stored layout, keeping
//!    the block's reading-order position (a new box goes before or after its
//!    reference, shifting later blocks on that page by one),
//! 4. splices the recognized text into the extraction at the same position:
//!    it replaces the block's previous text, or, when that text cannot be
//!    found (the block was empty, or the user edited it), anchors on the
//!    nearest neighbor block of the reading order.
//!
//! OCRL runs with the database released; the write re-checks that
//! the block still has the geometry the user edited, so a layout that changed
//! meanwhile (a re-OCR finished) is never overwritten with a stale index.
//!
//! A layout of an image that was computed on another version of the file is
//! refused before anything is cut: its boxes are in the other file's
//! coordinates, and the write below would stamp it as belonging to this one.

use super::paddle::RecProfile;
#[cfg(any(feature = "local-ml", test))]
use super::shared_engine::OcrlEngine;
use crate::db::commands::run_blocking_db_task;
use crate::db::state::AppDbState;
use crate::derived_source::{
    layout_version, AssetFileFacts, LayoutSource, LayoutVersion, SourceStamp,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, State};

/// Pixels of page context kept around the box, in rendered-image pixels, so
/// glyphs that touch the edge of the box survive the crop.
const CROP_PADDING_PX: u32 = 6;
/// Upscale small crops before recognition.
const MIN_CROP_SIDE_PX: u32 = 64;
/// A box smaller than this (in layout pixels) is a slip of the mouse.
const MIN_BOX_SIDE: f64 = 4.0;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LayoutBoxInput {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LayoutBlockEditMode {
    /// The block keeps its position in the reading order; its box and text change.
    Replace,
    /// A new block is created right before the referenced one.
    InsertBefore,
    /// A new block is created right after the referenced one.
    InsertAfter,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutBlockReocrRequest {
    pub asset_id: String,
    /// Index of the block in the stored `layouts.blocks` JSON array (the
    /// frontend's `layout-block-<index>` id).
    pub block_index: usize,
    /// The block's box as the frontend loaded it; a mismatch means the layout
    /// changed under the user and the edit is refused.
    pub expected_bbox: LayoutBoxInput,
    /// The corrected box, in the block's own `image_width`/`image_height` space.
    pub bbox: LayoutBoxInput,
    pub mode: LayoutBlockEditMode,
    /// The extraction text the user currently sees (it may carry manual
    /// edits not persisted yet); the recognized text is spliced into it.
    pub current_text: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LayoutBlockReocrResult {
    /// The full extraction text after the splice, already persisted.
    pub text_content: String,
    /// The text recognized inside the corrected box.
    pub block_content: String,
    /// Index of the edited (or created) block in the stored blocks array.
    pub block_index: usize,
    /// `false` when no neighbor could be located in the text and the block
    /// text was appended at the end instead.
    pub anchored: bool,
}

// ── Pure helpers ────────────────────────────────────────────────────────────

fn bbox_of(value: &Value) -> Option<LayoutBoxInput> {
    let bbox = value.get("bbox")?;
    Some(LayoutBoxInput {
        x: bbox.get("x")?.as_f64()?,
        y: bbox.get("y")?.as_f64()?,
        width: bbox.get("width")?.as_f64()?,
        height: bbox.get("height")?.as_f64()?,
    })
}

fn same_box(a: &LayoutBoxInput, b: &LayoutBoxInput) -> bool {
    const TOLERANCE: f64 = 0.5;
    (a.x - b.x).abs() <= TOLERANCE
        && (a.y - b.y).abs() <= TOLERANCE
        && (a.width - b.width).abs() <= TOLERANCE
        && (a.height - b.height).abs() <= TOLERANCE
}

fn int_field(value: &Value, key: &str) -> Option<i64> {
    value.get(key).and_then(|v| {
        v.as_i64()
            .or_else(|| v.as_f64().map(|float| float.round() as i64))
    })
}

fn page_of(value: &Value) -> i64 {
    int_field(value, "page")
        .filter(|page| *page >= 1)
        .unwrap_or(1)
}

fn order_of(value: &Value) -> i64 {
    int_field(value, "order").unwrap_or(0)
}

fn bbox_json(bbox: &LayoutBoxInput) -> Value {
    json!({
        "x": bbox.x.round() as i64,
        "y": bbox.y.round() as i64,
        "width": bbox.width.round().max(1.0) as i64,
        "height": bbox.height.round().max(1.0) as i64,
    })
}

/// Clamps a box to its `[0, w] × [0, h]` image and refuses degenerate ones.
fn clamp_box(bbox: &LayoutBoxInput, width: f64, height: f64) -> Result<LayoutBoxInput, String> {
    if ![bbox.x, bbox.y, bbox.width, bbox.height]
        .iter()
        .all(|value| value.is_finite())
    {
        return Err("La caja editada tiene coordenadas inválidas.".to_string());
    }
    let (limit_w, limit_h) = if width > 0.0 && height > 0.0 {
        (width, height)
    } else {
        (f64::MAX, f64::MAX)
    };
    let x1 = bbox.x.clamp(0.0, limit_w);
    let y1 = bbox.y.clamp(0.0, limit_h);
    let x2 = (bbox.x + bbox.width).clamp(0.0, limit_w);
    let y2 = (bbox.y + bbox.height).clamp(0.0, limit_h);
    if x2 - x1 < MIN_BOX_SIDE || y2 - y1 < MIN_BOX_SIDE {
        return Err("La caja editada es demasiado chica para reconocer texto.".to_string());
    }
    Ok(LayoutBoxInput {
        x: x1,
        y: y1,
        width: x2 - x1,
        height: y2 - y1,
    })
}

/// Maps a box from layout space (`layout_w × layout_h`) onto a rendered image
/// of `image_w × image_h`, padded and clamped. Returns `(x, y, w, h)` pixels.
fn crop_rect(
    bbox: &LayoutBoxInput,
    layout_w: f64,
    layout_h: f64,
    image_w: u32,
    image_h: u32,
) -> Option<(u32, u32, u32, u32)> {
    if image_w == 0 || image_h == 0 {
        return None;
    }
    let (scale_x, scale_y) = if layout_w > 0.0 && layout_h > 0.0 {
        (image_w as f64 / layout_w, image_h as f64 / layout_h)
    } else {
        (1.0, 1.0)
    };
    let pad = CROP_PADDING_PX as f64;
    let x1 = (bbox.x * scale_x - pad).floor().clamp(0.0, image_w as f64);
    let y1 = (bbox.y * scale_y - pad).floor().clamp(0.0, image_h as f64);
    let x2 = ((bbox.x + bbox.width) * scale_x + pad)
        .ceil()
        .clamp(0.0, image_w as f64);
    let y2 = ((bbox.y + bbox.height) * scale_y + pad)
        .ceil()
        .clamp(0.0, image_h as f64);
    let width = (x2 - x1) as u32;
    let height = (y2 - y1) as u32;
    (width > 0 && height > 0).then_some((x1 as u32, y1 as u32, width, height))
}

// Match layouts.ts sortBlocks: the final tie-break is a string id, not a
// numeric index (layout-block-10 precedes layout-block-2).
fn viewer_tie_key(block: &Value, index: usize) -> (i64, String) {
    (int_field(block, "group_id").unwrap_or(0), index.to_string())
}

/// Contents of the blocks before (nearest first) and after (nearest first)
/// `index` in reading order (page, then order), skipping empty ones.
fn reading_order_neighbors(
    blocks: &[Value],
    index: usize,
    mode: LayoutBlockEditMode,
) -> (Vec<String>, Vec<String>) {
    let mut ordered: Vec<usize> = (0..blocks.len()).collect();
    ordered.sort_by_cached_key(|&i| {
        let block = &blocks[i];
        let tie = (mode == LayoutBlockEditMode::InsertBefore).then(|| viewer_tie_key(block, i));
        (page_of(block), order_of(block), tie)
    });
    let position = ordered.iter().position(|&i| i == index).unwrap_or(0);
    let content = |i: &usize| {
        blocks[*i]
            .get("content")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };
    let before = ordered[..position]
        .iter()
        .rev()
        .filter_map(content)
        .collect();
    let after = ordered[position + 1..].iter().filter_map(content).collect();
    (before, after)
}

/// Splices `new_text` into `text` at the block's place in the reading order.
///
/// - reference found → replace it or insert immediately before/after it;
/// - otherwise inserted after the nearest previous neighbor found, or before
///   the nearest next neighbor found;
/// - nothing to anchor on → appended (the second value is then `false`).
pub(crate) fn splice_block_text(
    text: &str,
    mode: LayoutBlockEditMode,
    reference: Option<&str>,
    before: &[String],
    after: &[String],
    new_text: &str,
) -> (String, bool) {
    let new_text = new_text.trim();
    let reference = reference.map(str::trim).filter(|s| !s.is_empty());
    let insert_before = mode == LayoutBlockEditMode::InsertBefore;
    let line_start = |at: usize| text[..at].rfind('\n').map_or(0, |i| i + 1);
    let mut limit = text.len();
    let previous_end = if insert_before {
        // Reserve successors from the end before looking for predecessors
        // or the reference, so neither can match a later block's text.
        for anchor in after.iter().rev() {
            if let Some(start) = text[..limit].rfind(anchor.as_str()) {
                limit = line_start(start);
            }
        }
        // Consume predecessors in reading order so identical blocks cannot
        // all anchor to the first occurrence.
        let mut end = None;
        for anchor in before.iter().rev() {
            let from = end.unwrap_or(0);
            if let Some(offset) = text[from..limit].find(anchor.as_str()) {
                end = Some(from + offset + anchor.len());
            }
        }
        end
    } else {
        reference
            .filter(|_| mode == LayoutBlockEditMode::InsertAfter)
            .into_iter()
            .chain(before.iter().map(String::as_str))
            .find_map(|anchor| text.find(anchor).map(|start| start + anchor.len()))
    };

    if let Some(old) = reference.filter(|_| mode != LayoutBlockEditMode::InsertAfter) {
        let from = previous_end.unwrap_or(0);
        let mut start = text[from..limit].find(old).map(|offset| from + offset);
        if start.is_none() && mode == LayoutBlockEditMode::Replace {
            start = text.find(old);
        }
        if insert_before {
            // Insert outside any Markdown or HTML surrounding the raw text.
            start = start.map(line_start).filter(|&line| line >= from);
            // Only an exact paragraph can outrank a bounded line match.
            // Edited neighbors can otherwise steer us to a later duplicate.
            let paragraphs: Vec<_> = text.trim_end_matches('\n').split("\n\n").collect();
            let index = before.len();
            if paragraphs.len() == index + 1 + after.len() {
                let fallback = start.is_none()
                    && (paragraphs[index].contains(old)
                        || before
                            .first()
                            .is_some_and(|s| paragraphs[index - 1].contains(s.as_str()))
                        || after
                            .first()
                            .is_some_and(|s| paragraphs[index + 1].contains(s.as_str())));
                if paragraphs[index] == old || fallback {
                    start = Some(paragraphs[..index].iter().map(|p| p.len() + 2).sum());
                }
            }
        }
        if let Some(start) = start {
            let mut spliced = String::with_capacity(text.len() + new_text.len());
            spliced.push_str(&text[..start]);
            spliced.push_str(new_text);
            if mode == LayoutBlockEditMode::InsertBefore {
                spliced.push_str("\n\n");
                spliced.push_str(&text[start..]);
            } else {
                spliced.push_str(&text[start + old.len()..]);
            }
            return (spliced, true);
        }
    }

    if let Some(end) = previous_end {
        let end = if insert_before {
            text[end..].find('\n').map_or(text.len(), |i| end + i)
        } else {
            end
        };
        let mut spliced = String::with_capacity(text.len() + new_text.len() + 2);
        spliced.push_str(&text[..end]);
        spliced.push_str("\n\n");
        spliced.push_str(new_text);
        spliced.push_str(&text[end..]);
        return (spliced, true);
    }

    let next = if insert_before {
        (limit < text.len()).then_some(limit)
    } else {
        after.iter().find_map(|anchor| text.find(anchor.as_str()))
    };
    if let Some(start) = next {
        let mut spliced = String::with_capacity(text.len() + new_text.len() + 2);
        spliced.push_str(&text[..start]);
        spliced.push_str(new_text);
        spliced.push_str("\n\n");
        spliced.push_str(&text[start..]);
        return (spliced, true);
    }

    if text.trim().is_empty() {
        return (new_text.to_string(), true);
    }
    (format!("{}\n\n{new_text}", text.trim_end()), false)
}

// Mirror LayoutRepo.changeBlockLabel: V4 and GLM store raw labels, while
// earlier Paddle layouts normalize their region categories.
fn region_category<'a>(model: &str, label: &'a str) -> &'a str {
    match model {
        "paddle_vl" => match label {
            "doc_title" | "paragraph_title" => "title",
            "image" => "figure",
            "table" | "table_caption" => label,
            "vision_footnote" => "abandoned",
            _ => "plain_text",
        },
        "paddle" | "glm_ocr_local" => match label {
            "doc_title" | "paragraph_title" => "title",
            "chart" | "image" => "figure",
            "algorithm" => "code",
            "figure_title" => "caption",
            "footer" | "footer_image" | "number" => "footer",
            "footnote" | "vision_footnote" => "footnote",
            "header" | "header_image" => "header",
            "reference" | "reference_content" => "reference",
            "table" => "table",
            _ => "plain_text",
        },
        _ => label,
    }
}

fn region_matches(model: &str, region: &Value, block: &Value) -> bool {
    let Some(label) = block["label"].as_str() else {
        return false;
    };
    page_of(region) == page_of(block)
        && (region["group_id"].is_null() || region["group_id"] == block["group_id"])
        && (region["category"] == label || region["category"] == region_category(model, label))
        && bbox_of(block).is_some_and(|bbox| bbox_of(region) == Some(bbox))
}

/// Writes the edit into the stored blocks/regions arrays. Returns the index
/// of the edited or created block.
fn apply_block_edit(
    blocks: &mut Vec<Value>,
    regions: &mut [Value],
    index: usize,
    mode: LayoutBlockEditMode,
    bbox: &LayoutBoxInput,
    content: &str,
    model: &str,
) -> Result<usize, String> {
    let source = blocks
        .get(index)
        .cloned()
        .ok_or_else(|| "El bloque de layout ya no existe.".to_string())?;
    let page = page_of(&source);
    match mode {
        LayoutBlockEditMode::Replace => {
            // Neither direction may be ambiguous. Test the old geometry before
            // changing the block, regardless of the order of the regions.
            let mut matches = regions
                .iter_mut()
                .filter(|r| region_matches(model, r, &source));
            if let Some(region) = matches.next() {
                if matches.next().is_none()
                    && !blocks
                        .iter()
                        .enumerate()
                        .any(|(i, other)| i != index && region_matches(model, region, other))
                {
                    region["bbox"] = bbox_json(bbox);
                }
            }
            blocks[index]["bbox"] = bbox_json(bbox);
            blocks[index]["content"] = json!(content);
            Ok(index)
        }
        LayoutBlockEditMode::InsertBefore | LayoutBlockEditMode::InsertAfter => {
            let after = mode == LayoutBlockEditMode::InsertAfter;
            let source_order = order_of(&source);
            let created_index = index + usize::from(after);
            let order = source_order + i64::from(after);
            let mut created = json!({
                "page": page,
                "label": "text",
                "content": content,
                "bbox": bbox_json(bbox),
                "order": order,
                "group_id": source.get("group_id").cloned().unwrap_or(json!(page)),
            });
            for key in ["image_width", "image_height"] {
                if let Some(value) = source.get(key) {
                    created[key] = value.clone();
                }
            }
            if after {
                for block in blocks.iter_mut() {
                    if page_of(block) == page && order_of(block) > source_order {
                        block["order"] = json!(order_of(block) + 1);
                    }
                }
                blocks.insert(created_index, created);
            } else {
                // Capture the viewer sequence before insertion changes the ids.
                let mut indices: Vec<_> = (0..blocks.len())
                    .filter(|&i| page_of(&blocks[i]) == page)
                    .collect();
                indices
                    .sort_by_cached_key(|&i| (order_of(&blocks[i]), viewer_tie_key(&blocks[i], i)));
                let position = indices
                    .iter()
                    .position(|&i| i == index)
                    .ok_or_else(|| "El bloque de layout ya no existe.".to_string())?;
                for i in &mut indices {
                    *i += usize::from(*i >= index);
                }
                indices.insert(position, created_index);
                blocks.insert(created_index, created);

                // Keep the ordinary +1 shift and any gaps, raising only orders
                // that would otherwise tie or reverse the original sequence.
                let mut previous = None;
                for (pos, i) in indices.into_iter().enumerate() {
                    let shifted = order_of(&blocks[i]) + i64::from(pos > position);
                    let next = previous.map_or(shifted, |last| shifted.max(last + 1));
                    blocks[i]["order"] = json!(next);
                    previous = Some(next);
                }
            }
            Ok(created_index)
        }
    }
}

fn push_region_for_created_block(regions: &mut Vec<Value>, block: &Value, model: &str) {
    let mut region = json!({
        "page": page_of(block),
        "category": region_category(model, "text"),
        "bbox": block.get("bbox").cloned().unwrap_or(Value::Null),
        "confidence": 1.0,
    });
    for key in ["image_width", "image_height"] {
        if let Some(value) = block.get(key) {
            region[key] = value.clone();
        }
    }
    regions.push(region);
}

fn parse_json_array(raw: &str, field: &str) -> Result<Vec<Value>, String> {
    serde_json::from_str::<Vec<Value>>(raw)
        .map_err(|e| format!("No pude leer layouts.{field}: {e}"))
}

fn crop_image(
    page: &image::DynamicImage,
    bbox: &LayoutBoxInput,
    layout_w: f64,
    layout_h: f64,
) -> Result<image::DynamicImage, String> {
    let (x, y, width, height) = crop_rect(bbox, layout_w, layout_h, page.width(), page.height())
        .ok_or_else(|| "La caja editada queda fuera de la página.".to_string())?;
    let mut crop = page.crop_imm(x, y, width, height);
    let shortest = crop.width().min(crop.height());
    if shortest < MIN_CROP_SIDE_PX {
        let factor = (MIN_CROP_SIDE_PX as f64 / shortest.max(1) as f64).ceil() as u32;
        crop = crop.resize(
            crop.width() * factor,
            crop.height() * factor,
            image::imageops::FilterType::Lanczos3,
        );
    }
    Ok(crop)
}

// ── Command ─────────────────────────────────────────────────────────────────

struct LoadedBlock {
    /// `assets.path` as the row held it when the block was loaded.
    stored_path: String,
    asset_path: String,
    asset_type: String,
    page: i64,
    /// The space the block's box is in: the block's own size when it records
    /// one, the row's otherwise.
    layout_w: f64,
    layout_h: f64,
    /// `layouts.image_width`, `image_height` and `source_sha256`: what the row
    /// says about the file it was computed from.
    layout_row_width: i64,
    layout_row_height: i64,
    layout_sha256: Option<String>,
}

/// The layout was computed on another file than the one the asset shows now:
/// its boxes are in that file's coordinates, and a box cut from the current
/// one would land somewhere else.
const LAYOUT_FROM_OTHER_VERSION: &str =
    "El layout corresponde a otra versión de la imagen; volvé a correr el layout antes de corregir cajas.";

/// Refuses a layout that does not belong to the file that was just read. The
/// rule is the one every reader of a layout applies:
/// [`crate::derived_source::layout_version`].
fn ensure_layout_of_current_file(
    loaded: &LoadedBlock,
    facts: &AssetFileFacts,
) -> Result<(), String> {
    let layout = LayoutSource {
        source_sha256: loaded.layout_sha256.as_deref(),
        image_width: loaded.layout_row_width,
        image_height: loaded.layout_row_height,
    };
    match layout_version(&loaded.asset_type, &layout, Some(facts)) {
        LayoutVersion::Matches => Ok(()),
        LayoutVersion::OtherVersion => Err(LAYOUT_FROM_OTHER_VERSION.to_string()),
    }
}

fn load_block(
    db: &AppDbState,
    request: &LayoutBlockReocrRequest,
) -> Result<(LoadedBlock, String), String> {
    let conn = db
        .ui_conn
        .lock()
        .map_err(|e| format!("DB lock poisoned: {e}"))?;
    let (stored_path, asset_type): (String, String) = conn
        .query_row(
            "SELECT path, type FROM assets WHERE id = ?1",
            [&request.asset_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|e| format!("No encontré el asset {}: {e}", request.asset_id))?;
    let (blocks_json, layout_row_width, layout_row_height, layout_sha256): (
        String,
        i64,
        i64,
        Option<String>,
    ) = conn
        .query_row(
            "SELECT blocks, image_width, image_height, source_sha256 FROM layouts WHERE asset_id = ?1",
            [&request.asset_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .map_err(|e| format!("El asset no tiene layout guardado: {e}"))?;
    drop(conn);

    let blocks = parse_json_array(&blocks_json, "blocks")?;
    let block = blocks
        .get(request.block_index)
        .ok_or_else(|| "El bloque de layout ya no existe; recargá el layout.".to_string())?;
    ensure_expected_bbox(block, &request.expected_bbox)?;
    let layout_w = int_field(block, "image_width").unwrap_or(layout_row_width) as f64;
    let layout_h = int_field(block, "image_height").unwrap_or(layout_row_height) as f64;
    Ok((
        LoadedBlock {
            stored_path: stored_path.clone(),
            asset_path: String::new(),
            asset_type,
            page: page_of(block),
            layout_w,
            layout_h,
            layout_row_width,
            layout_row_height,
            layout_sha256,
        },
        stored_path,
    ))
}

fn cut_block(
    loaded: &LoadedBlock,
    bbox: &LayoutBoxInput,
) -> Result<(image::DynamicImage, SourceStamp), String> {
    let (page, source) = render_page(loaded)?;
    let crop = crop_image(&page, bbox, loaded.layout_w, loaded.layout_h)?;
    Ok((crop, source))
}

fn ensure_expected_bbox(block: &Value, expected: &LayoutBoxInput) -> Result<(), String> {
    match bbox_of(block) {
        Some(current) if same_box(&current, expected) => Ok(()),
        _ => Err(
            "El layout cambió mientras lo editabas; recargá el layout y volvé a intentar."
                .to_string(),
        ),
    }
}

/// The page the box is cut from, and the stamp of the file it was read from.
/// The stamp is taken over the bytes as read, before anything decodes them.
///
/// This is the only place the file is read, and it refuses a layout that was
/// computed on another file ([`ensure_layout_of_current_file`]). The check is made
/// on the bytes the box would be cut from, not on a second read of the path.
fn render_page(loaded: &LoadedBlock) -> Result<(image::DynamicImage, SourceStamp), String> {
    let bytes = std::fs::read(&loaded.asset_path)
        .map_err(|e| format!("Failed to read {}: {e}", loaded.asset_path))?;
    let source = SourceStamp::of(&loaded.stored_path, &bytes);
    let is_pdf = loaded.asset_type == "pdf" || bytes.starts_with(b"%PDF-");
    let page = if is_pdf {
        let page_index = usize::try_from(loaded.page - 1).unwrap_or(0);
        super::pdf::render_pdf_page_to_unrotated_image(&bytes, page_index)?
    } else {
        // Upright, as the viewer draws it: the layout box is in that system.
        crate::image_orient::decode_oriented_bytes(&bytes)
            .map_err(|e| format!("No pude abrir la imagen: {e}"))?
    };
    // The same facts `derived_source::file_facts` reports for this file: a PDF
    // has no orientation and no pixel size, whatever its asset row says.
    let facts = AssetFileFacts {
        orientation: if is_pdf {
            1
        } else {
            crate::image_orient::exif_orientation_bytes(&bytes)
        },
        width: (!is_pdf).then(|| page.width()),
        height: (!is_pdf).then(|| page.height()),
        sha256: Some(source.sha256.clone()),
    };
    ensure_layout_of_current_file(loaded, &facts)?;
    Ok((page, source))
}

/// Writes the new layout and extraction text in one transaction. Both rows
/// take `source`, the stamp of the file the box was cut from.
fn persist_edit(
    db: &AppDbState,
    request: &LayoutBlockReocrRequest,
    bbox: &LayoutBoxInput,
    block_content: &str,
    profile: RecProfile,
    source: &SourceStamp,
) -> Result<LayoutBlockReocrResult, String> {
    let block_content = block_content.trim();
    if block_content.is_empty() {
        return Err("OCRL no encontró texto dentro de la caja editada.".to_string());
    }
    let conn = db
        .ui_conn
        .lock()
        .map_err(|e| format!("DB lock poisoned: {e}"))?;
    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin layout edit: {e}"))?;
    let (regions_json, blocks_json, model): (String, String, String) = tx
        .query_row(
            "SELECT regions, blocks, model FROM layouts WHERE asset_id = ?1",
            [&request.asset_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|e| format!("El asset no tiene layout guardado: {e}"))?;
    let mut blocks = parse_json_array(&blocks_json, "blocks")?;
    let mut regions = parse_json_array(&regions_json, "regions")?;
    let block = blocks
        .get(request.block_index)
        .ok_or_else(|| "El bloque de layout ya no existe; recargá el layout.".to_string())?;
    ensure_expected_bbox(block, &request.expected_bbox)?;

    let (before, after) = reading_order_neighbors(&blocks, request.block_index, request.mode);
    let (text_content, anchored) = splice_block_text(
        &request.current_text,
        request.mode,
        block.get("content").and_then(Value::as_str),
        &before,
        &after,
        block_content,
    );

    let edited_index = apply_block_edit(
        &mut blocks,
        &mut regions,
        request.block_index,
        request.mode,
        bbox,
        block_content,
        &model,
    )?;
    if request.mode != LayoutBlockEditMode::Replace {
        push_region_for_created_block(&mut regions, &blocks[edited_index], &model);
    }

    let blocks_json = serde_json::to_string(&blocks)
        .map_err(|e| format!("Failed to serialize layout blocks: {e}"))?;
    let regions_json = serde_json::to_string(&regions)
        .map_err(|e| format!("Failed to serialize layout regions: {e}"))?;
    tx.execute(
        "UPDATE layouts SET blocks = ?1, regions = ?2, source_path = ?3, source_sha256 = ?4
         WHERE asset_id = ?5",
        rusqlite::params![
            blocks_json,
            regions_json,
            source.path,
            source.sha256,
            request.asset_id
        ],
    )
    .map_err(|e| format!("Failed to update layout: {e}"))?;
    super::replace_extraction_text(&tx, &request.asset_id, &text_content, Some(source))?;
    crate::asset_history::record_best_effort(
        &tx,
        &crate::asset_history::ProcessEvent::new(
            &request.asset_id,
            crate::asset_history::PROCESS_LAYOUT_BOX_OCR,
            "PaddleOCR (local)",
        )
        .model("paddle")
        .params(json!({
            "recProfile": profile.id(),
            "mode": request.mode,
            "page": page_of(&blocks[edited_index]),
            "blockIndex": edited_index,
            "previousBbox": bbox_json(&request.expected_bbox),
            "bbox": bbox_json(bbox),
            "anchored": anchored,
        }))
        .input_sha256(Some(crate::asset_history::sha256_hex(
            request.current_text.as_bytes(),
        )))
        .output_text(&text_content),
    );
    tx.commit()
        .map_err(|e| format!("Failed to commit layout edit: {e}"))?;

    Ok(LayoutBlockReocrResult {
        text_content,
        block_content: block_content.to_string(),
        block_index: edited_index,
        anchored,
    })
}

/// The recognizer that reads a corrected box in Pro: the shared engine's when
/// it is the one chosen and its package is `installed`, PP-OCRv5 Latin (shipped
/// with the app) otherwise. A missing package never blocks an edit.
#[cfg(any(feature = "local-ml", test))]
fn crop_profile(engine: OcrlEngine, installed: impl FnOnce() -> bool) -> RecProfile {
    match engine {
        OcrlEngine::Tiny if installed() => RecProfile::V6Tiny,
        _ => RecProfile::V5Latin,
    }
}

/// Re-recognizes one layout block inside a user-corrected box with OCRL,
/// keeping its place in the reading order. See the module docs.
#[tauri::command]
pub async fn reocr_layout_block(
    request: LayoutBlockReocrRequest,
    app: AppHandle,
    db: State<'_, AppDbState>,
) -> Result<LayoutBlockReocrResult, String> {
    let db = db.inner().clone();

    let read_db = db.clone();
    let read_request = request.clone();
    let (mut loaded, stored_path) =
        run_blocking_db_task(move || load_block(&read_db, &read_request)).await?;
    loaded.asset_path = crate::path_utils::resolve_asset_path_at_boundary(&stored_path, &app)?;
    let bbox = clamp_box(&request.bbox, loaded.layout_w, loaded.layout_h)?;

    tauri::async_runtime::spawn_blocking(move || {
        if loaded.asset_type == "pdf" {
            super::pdf::ensure_pdfium_path_with_hydrated_runtime(&app);
        }
        let (crop, source) = cut_block(&loaded, &bbox)?;
        #[cfg(feature = "local-ml")]
        let engine = {
            let conn = db
                .ui_conn
                .lock()
                .map_err(|e| format!("DB lock poisoned: {e}"))?;
            OcrlEngine::chosen(&conn)
        };
        #[cfg(feature = "local-ml")]
        let (content, profile) = if crop_profile(engine, || engine.package_installed(&db.db_path))
            == RecProfile::V6Tiny
        {
            (
                crate::processing::ocr::recognize_tiny_crop(&db.db_path, &crop)?,
                RecProfile::V6Tiny,
            )
        } else {
            use super::provider::OcrProvider;
            let profile = RecProfile::V5Latin;
            // Crop recognition must never bootstrap the full AI runtime.
            let root = super::RuntimeManager::new()
                .hydrated_runtime_root(&app)
                .ok()
                .flatten();
            let models = super::installed_paddle_model_dir(&app, root.as_deref());
            let provider = super::light_provider_from_dir(models, &db.db_path, profile)
                .map_err(|e| format!("OCRL local no está disponible ({}): {e}", profile.id()))?;
            (provider.recognize_no_ori(&crop)?.text, profile)
        };
        #[cfg(not(feature = "local-ml"))]
        let (content, profile) = (
            crate::processing::ocr::recognize_tiny_crop(&db.db_path, &crop)?,
            RecProfile::V6Tiny,
        );
        persist_edit(&db, &request, &bbox, &content, profile, &source)
    })
    .await
    .map_err(|e| format!("Layout crop task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    // Like the PDFium resolver guard, cover the Pro call sites even in Lite CI
    // without ever invoking a bootstrap-capable runtime against a real profile.
    #[test]
    fn crop_resolvers_never_bootstrap_the_runtime() {
        let command = include_str!("block_reocr.rs")
            .split_once("pub async fn reocr_layout_block(")
            .unwrap()
            .1
            .split_once("#[cfg(test)]")
            .unwrap()
            .0;
        for call in [
            "build_light_provider(",
            "resolve_paddle_model_dir(",
            "managed_runtime_root_for_ocr(",
            "ensure_ready_or_bootstrap(",
            "init_pdfium_path(",
        ] {
            assert!(!command.contains(call), "crop can bootstrap through {call}");
        }
        assert!(command.contains("hydrated_runtime_root("));
        assert!(command.contains("ensure_pdfium_path_with_hydrated_runtime("));
    }

    #[test]
    fn missing_local_models_report_the_required_file_without_installing_it() {
        let dir = tempfile::tempdir().unwrap();
        let profile = RecProfile::V5Latin;
        let missing = dir.path().join(profile.files()[0]);
        let error = crate::ocr::light_provider_from_dir(
            dir.path().to_owned(),
            &dir.path().join("unused.db"),
            profile,
        )
        .unwrap_err();
        assert_eq!(
            error,
            format!("PaddleOCR model not found: {}", missing.display())
        );
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn a_corrected_box_is_read_with_v5_unless_the_shared_engine_is_chosen_and_installed() {
        use RecProfile::{V5Latin, V6Tiny};

        assert_eq!(crop_profile(OcrlEngine::Tiny, || true), V6Tiny);
        assert_eq!(crop_profile(OcrlEngine::Tiny, || false), V5Latin);
        // The package is not even looked at (70 MB to hash) for v5.
        assert_eq!(
            crop_profile(OcrlEngine::V5Latin, || panic!("hashed the package")),
            V5Latin
        );
    }

    #[test]
    fn a_corrected_box_is_read_with_v5_in_pro_until_the_shared_engine_is_chosen() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let profile = |conn: &rusqlite::Connection| crop_profile(OcrlEngine::chosen(conn), || true);
        let default = if cfg!(feature = "local-ml") {
            RecProfile::V5Latin
        } else {
            RecProfile::V6Tiny
        };
        assert_eq!(profile(&conn), default);
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO app_settings VALUES ('ocrl_engine', 'tiny');",
        )
        .unwrap();
        assert_eq!(profile(&conn), RecProfile::V6Tiny);
    }

    #[test]
    fn a_missing_package_is_neither_downloaded_nor_created_by_an_edit() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("entropia.sqlite");
        let engine = OcrlEngine::Tiny;
        assert_eq!(
            crop_profile(engine, || engine.package_installed(&db_path)),
            RecProfile::V5Latin
        );
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }

    fn bx(x: f64, y: f64, width: f64, height: f64) -> LayoutBoxInput {
        LayoutBoxInput {
            x,
            y,
            width,
            height,
        }
    }

    fn block(page: i64, order: i64, content: &str, bbox: (i64, i64, i64, i64)) -> Value {
        json!({
            "page": page,
            "image_width": 1000,
            "image_height": 2000,
            "label": "text",
            "content": content,
            "bbox": {"x": bbox.0, "y": bbox.1, "width": bbox.2, "height": bbox.3},
            "order": order,
            "group_id": page,
        })
    }

    #[test]
    fn replacing_a_block_keeps_its_place_in_the_text() {
        let text = "Uno.\n\nDos cortado\n\nTres.";
        let (spliced, anchored) = splice_block_text(
            text,
            LayoutBlockEditMode::Replace,
            Some("Dos cortado"),
            &["Uno.".to_string()],
            &["Tres.".to_string()],
            "Dos cortado y su final.",
        );
        assert!(anchored);
        assert_eq!(spliced, "Uno.\n\nDos cortado y su final.\n\nTres.");
    }

    #[test]
    fn a_repeated_block_text_is_replaced_after_its_previous_neighbor() {
        let text = "Nota\n\nA\n\nNota\n\nB";
        let (spliced, _) = splice_block_text(
            text,
            LayoutBlockEditMode::Replace,
            Some("Nota"),
            &["A".to_string()],
            &[],
            "Nota completa",
        );
        assert_eq!(spliced, "Nota\n\nA\n\nNota completa\n\nB");
    }

    #[test]
    fn a_block_whose_text_was_edited_is_inserted_after_the_previous_neighbor() {
        let text = "Uno.\n\nTres.";
        let (spliced, anchored) = splice_block_text(
            text,
            LayoutBlockEditMode::Replace,
            Some("texto que ya no está"),
            &["Uno.".to_string()],
            &["Tres.".to_string()],
            "Dos.",
        );
        assert!(anchored);
        assert_eq!(spliced, "Uno.\n\nDos.\n\nTres.");
    }

    #[test]
    fn a_first_block_is_inserted_before_the_next_neighbor() {
        let (spliced, anchored) = splice_block_text(
            "Dos.\n\nTres.",
            LayoutBlockEditMode::Replace,
            None,
            &[],
            &["Dos.".to_string()],
            "Uno.",
        );
        assert!(anchored);
        assert_eq!(spliced, "Uno.\n\nDos.\n\nTres.");
    }

    #[test]
    fn without_anchors_the_text_is_appended_and_reported() {
        let mode = LayoutBlockEditMode::Replace;
        let (spliced, anchored) = splice_block_text("Otra cosa", mode, None, &[], &[], "Nuevo");
        assert!(!anchored);
        assert_eq!(spliced, "Otra cosa\n\nNuevo");
        let (spliced, anchored) = splice_block_text("", mode, None, &[], &[], "Nuevo");
        assert!(anchored);
        assert_eq!(spliced, "Nuevo");
    }

    #[test]
    fn neighbors_follow_page_then_order_and_skip_empty_blocks() {
        let blocks = vec![
            block(1, 2, "B", (0, 0, 1, 1)),
            block(1, 1, "A", (0, 0, 1, 1)),
            block(1, 3, "", (0, 0, 1, 1)),
            block(2, 1, "D", (0, 0, 1, 1)),
            block(1, 4, "C", (0, 0, 1, 1)),
        ];
        let (before, after) = reading_order_neighbors(&blocks, 0, LayoutBlockEditMode::Replace);
        assert_eq!(before, vec!["A".to_string()]);
        assert_eq!(after, vec!["C".to_string(), "D".to_string()]);
    }

    #[test]
    fn replace_updates_the_block_and_its_region_only() {
        let mut blocks = vec![
            block(1, 1, "A", (10, 10, 100, 50)),
            block(1, 2, "B", (10, 80, 100, 50)),
        ];
        let mut regions = vec![
            json!({"page": 1, "category": "text", "bbox": {"x": 10, "y": 10, "width": 100, "height": 50}}),
            json!({"page": 1, "category": "text", "bbox": {"x": 10, "y": 80, "width": 100, "height": 50}}),
        ];
        let index = apply_block_edit(
            &mut blocks,
            &mut regions,
            1,
            LayoutBlockEditMode::Replace,
            &bx(10.0, 80.0, 100.0, 120.4),
            "B completo",
            "glm_ocr",
        )
        .expect("edit");
        assert_eq!(index, 1);
        assert_eq!(blocks[1]["content"], "B completo");
        assert_eq!(blocks[1]["label"], "text", "replace keeps the label");
        assert_eq!(blocks[1]["order"], 2, "replace keeps the reading order");
        assert_eq!(blocks[1]["bbox"]["height"], 120);
        assert_eq!(regions[1]["bbox"]["height"], 120);
        assert_eq!(regions[0]["bbox"]["height"], 50);
    }

    #[test]
    fn replace_requires_a_unique_block_and_region_pair() {
        let b = block(1, 1, "A", (10, 10, 100, 50));
        let r = json!({"category":"text", "bbox":b["bbox"]});
        for (mut blocks, mut regions) in [
            (vec![b.clone()], vec![r.clone(), r.clone()]),
            (vec![b.clone(), b.clone()], vec![r.clone()]),
            (
                vec![b.clone()],
                vec![json!({"category":"text", "bbox":b["bbox"], "group_id":2})],
            ),
        ] {
            let before = regions.clone();
            apply_block_edit(
                &mut blocks,
                &mut regions,
                0,
                LayoutBlockEditMode::Replace,
                &bx(10.0, 10.0, 100.0, 80.0),
                "Nuevo",
                "PP-DocLayoutV4",
            )
            .unwrap();
            assert_eq!(regions, before);
            assert_eq!(blocks[0]["content"], "Nuevo");
        }
    }

    #[test]
    fn normalized_regions_follow_their_block_without_relabeling_it() {
        for (model, category) in [
            ("paddle", "footnote"),
            ("glm_ocr_local", "footnote"),
            ("paddle_vl", "abandoned"),
        ] {
            let mut b = block(1, 1, "A", (10, 10, 100, 50));
            b["label"] = json!("vision_footnote");
            let mut regions = vec![json!({"category":category, "bbox":b["bbox"], "group_id":1})];
            let mut blocks = vec![b];
            apply_block_edit(
                &mut blocks,
                &mut regions,
                0,
                LayoutBlockEditMode::Replace,
                &bx(10.0, 10.0, 100.0, 80.0),
                "Nuevo",
                model,
            )
            .unwrap();
            assert_eq!(regions[0]["bbox"], blocks[0]["bbox"]);
            assert_eq!(blocks[0]["label"], "vision_footnote");
        }
    }

    #[test]
    fn insert_before_first_shifts_only_the_reference_page() {
        let mut blocks = vec![
            block(1, 0, "B", (10, 80, 100, 50)),
            block(1, 1, "C", (10, 150, 100, 50)),
            block(2, 0, "D", (10, 10, 100, 50)),
        ];
        let index = apply_block_edit(
            &mut blocks,
            &mut [],
            0,
            LayoutBlockEditMode::InsertBefore,
            &bx(10.0, 10.0, 100.0, 50.0),
            "A",
            "glm_ocr",
        )
        .expect("insert");
        assert_eq!(index, 0);
        assert_eq!(blocks[0]["label"], "text");
        assert_eq!(blocks[0]["content"], "A");
        assert_eq!(blocks[1]["content"], "B");
        assert_eq!(
            blocks.iter().map(order_of).collect::<Vec<_>>(),
            [0, 1, 2, 0]
        );
        assert_eq!(blocks[3], block(2, 0, "D", (10, 10, 100, 50)));
    }

    #[test]
    fn insert_before_anchors_on_the_reference_even_after_manual_text() {
        let mode = LayoutBlockEditMode::InsertBefore;
        let (first, anchored) = splice_block_text("B\n\nC", mode, Some("B"), &[], &[], "A");
        assert!(anchored);
        assert_eq!(first, "A\n\nB\n\nC");

        let (middle, anchored) = splice_block_text(
            "Nota\n\nA\n\nManual\n\nNota",
            mode,
            Some("Nota"),
            &["A".to_string()],
            &[],
            "B",
        );
        assert!(anchored);
        assert_eq!(middle, "Nota\n\nA\n\nManual\n\nB\n\nNota");
    }

    #[test]
    fn insert_before_keeps_inline_markdown_intact() {
        let result = splice_block_text(
            "**Title**",
            LayoutBlockEditMode::InsertBefore,
            Some("Title"),
            &[],
            &[],
            "Nuevo",
        );
        assert_eq!(result, ("Nuevo\n\n**Title**".to_string(), true));
    }

    #[test]
    fn insert_before_an_edited_reference_does_not_match_a_later_duplicate() {
        let result = splice_block_text(
            "A\n\nEditada\n\nB\n\nNota",
            LayoutBlockEditMode::InsertBefore,
            Some("Nota"),
            &["A".to_string()],
            &["B".to_string(), "Nota".to_string()],
            "Nuevo",
        );
        assert_eq!(
            result,
            ("A\n\nNuevo\n\nEditada\n\nB\n\nNota".to_string(), true)
        );
    }

    #[test]
    fn insert_before_a_duplicate_does_not_consume_it_as_an_edited_predecessor() {
        let result = splice_block_text(
            "Aviso\n\nNota\n\nNota",
            LayoutBlockEditMode::InsertBefore,
            Some("Nota"),
            &["Nota".to_string()],
            &["Nota".to_string()],
            "Nuevo",
        );
        assert_eq!(result, ("Aviso\n\nNuevo\n\nNota\n\nNota".to_string(), true));
    }

    #[test]
    fn insert_before_prefers_the_exact_paragraph_when_the_successor_is_missing() {
        let result = splice_block_text(
            "Aviso\n\nNota\n\nNota",
            LayoutBlockEditMode::InsertBefore,
            Some("Nota"),
            &["Nota".to_string()],
            &["Cierre".to_string()],
            "Nuevo",
        );
        assert_eq!(result, ("Aviso\n\nNuevo\n\nNota\n\nNota".to_string(), true));
    }

    #[test]
    fn insert_before_ignores_trailing_blank_lines_when_counting_duplicates() {
        let result = splice_block_text(
            "Aviso\n\nNota\n\nNota\n\n",
            LayoutBlockEditMode::InsertBefore,
            Some("Nota"),
            &["Nota".to_string()],
            &["Nota".to_string()],
            "Nuevo",
        );
        assert_eq!(
            result,
            ("Aviso\n\nNuevo\n\nNota\n\nNota\n\n".to_string(), true)
        );
    }

    #[test]
    fn insert_before_preserves_mixed_separators_around_the_reference() {
        let result = splice_block_text(
            "A\nNota\n\nB\n\n",
            LayoutBlockEditMode::InsertBefore,
            Some("Nota"),
            &["A".to_string()],
            &["B".to_string()],
            "Nuevo",
        );
        assert_eq!(result, ("A\nNuevo\n\nNota\n\nB\n\n".to_string(), true));
    }

    #[test]
    fn insert_before_keeps_the_markdown_heading_with_its_title() {
        let (text, anchored) = splice_block_text(
            "# Título\n\nTexto",
            LayoutBlockEditMode::InsertBefore,
            Some("Título"),
            &[],
            &["Texto".to_string()],
            "Nuevo",
        );
        assert!(anchored);
        assert_eq!(text, "Nuevo\n\n# Título\n\nTexto");
    }

    #[test]
    fn insert_before_counts_each_repeated_predecessor() {
        let (text, anchored) = splice_block_text(
            "Nota\n\nNota\n\nNota",
            LayoutBlockEditMode::InsertBefore,
            Some("Nota"),
            &["Nota".to_string(), "Nota".to_string()],
            &[],
            "Nuevo",
        );
        assert!(anchored);
        assert_eq!(text, "Nota\n\nNota\n\nNuevo\n\nNota");
    }

    #[test]
    fn insert_before_preserves_the_viewers_order_for_tied_blocks() {
        let a = block(1, 1, "A", (10, 10, 100, 50));
        let b = block(1, 1, "B", (10, 80, 100, 50));
        let c = block(1, 2, "C", (10, 150, 100, 50));
        let mut later_group = b.clone();
        later_group["group_id"] = json!(2);
        for (mut blocks, index) in [
            (vec![a.clone(), b, c.clone()], 1),
            (vec![later_group, a, c], 0),
        ] {
            let created = apply_block_edit(
                &mut blocks,
                &mut [],
                index,
                LayoutBlockEditMode::InsertBefore,
                &bx(10.0, 60.0, 100.0, 20.0),
                "Nuevo",
                "glm_ocr",
            )
            .expect("insert");
            assert_eq!(created, index);
            blocks.sort_by_key(order_of);
            assert_eq!(
                blocks.iter().map(order_of).collect::<Vec<_>>(),
                [1, 2, 3, 4]
            );
            let contents: Vec<_> = blocks
                .iter()
                .map(|b| b["content"].as_str().unwrap())
                .collect();
            assert_eq!(contents, ["A", "Nuevo", "B", "C"]);
        }
    }

    #[test]
    fn insert_before_keeps_the_centered_heading_wrapper_intact() {
        let heading = r#"<div align="center"> ## Trabajadores del Pescado </div>"#;
        for reference in ["Trabajadores del Pescado", "## Trabajadores del Pescado"] {
            let (text, anchored) = splice_block_text(
                heading,
                LayoutBlockEditMode::InsertBefore,
                Some(reference),
                &[],
                &[],
                "Nuevo",
            );
            assert!(anchored);
            assert_eq!(text, format!("Nuevo\n\n{heading}"));
        }
    }

    #[test]
    fn insert_before_an_edited_duplicate_never_moves_back_past_its_predecessor() {
        let (text, anchored) = splice_block_text(
            "Nota\n\nA\n\nEditada\n\nB",
            LayoutBlockEditMode::InsertBefore,
            Some("Nota"),
            &["A".to_string(), "Nota".to_string()],
            &["B".to_string()],
            "Nuevo",
        );
        assert!(anchored);
        assert_eq!(text, "Nota\n\nA\n\nNuevo\n\nEditada\n\nB");
    }

    #[test]
    fn insert_before_preserves_later_ties_when_their_ids_shift() {
        let mut blocks: Vec<_> = (0..9)
            .map(|i| block(1, i + 5, "Texto", (10, 10, 100, 50)))
            .collect();
        blocks.push(block(1, 20, "Nine", (10, 80, 100, 50)));
        blocks.push(block(1, 20, "Ten", (10, 150, 100, 50)));
        let index = apply_block_edit(
            &mut blocks,
            &mut [],
            1,
            LayoutBlockEditMode::InsertBefore,
            &bx(10.0, 60.0, 100.0, 20.0),
            "Nuevo",
            "glm_ocr",
        )
        .expect("insert");
        assert_eq!(index, 1);
        assert_eq!(blocks[0]["order"], 5);
        assert_eq!(blocks[1]["order"], 6);
        assert_eq!(blocks[2]["order"], 7);
        // Originally id 10 sorts before 9; after insertion 11 sorts after 10.
        assert_eq!(blocks[11]["content"], "Ten");
        assert_eq!(blocks[11]["order"], 21);
        assert_eq!(blocks[10]["content"], "Nine");
        assert_eq!(blocks[10]["order"], 22);
    }

    #[test]
    fn insert_after_keeps_the_reference_text() {
        let (text, anchored) = splice_block_text(
            "A\n\nC",
            LayoutBlockEditMode::InsertAfter,
            Some("A"),
            &[],
            &["C".to_string()],
            "B",
        );
        assert!(anchored);
        assert_eq!(text, "A\n\nB\n\nC");
    }

    #[test]
    fn insert_after_shifts_the_later_blocks_of_the_same_page() {
        let mut blocks = vec![
            block(1, 1, "A", (10, 10, 100, 50)),
            block(1, 2, "C", (10, 200, 100, 50)),
            block(2, 1, "D", (10, 10, 100, 50)),
        ];
        let mut regions = Vec::new();
        let index = apply_block_edit(
            &mut blocks,
            &mut regions,
            0,
            LayoutBlockEditMode::InsertAfter,
            &bx(10.0, 70.0, 100.0, 100.0),
            "B",
            "paddle",
        )
        .expect("insert");
        assert_eq!(index, 1);
        let orders: Vec<(String, i64, i64)> = blocks
            .iter()
            .map(|b| {
                (
                    b["content"].as_str().unwrap().to_string(),
                    page_of(b),
                    order_of(b),
                )
            })
            .collect();
        assert_eq!(
            orders,
            vec![
                ("A".to_string(), 1, 1),
                ("B".to_string(), 1, 2),
                ("C".to_string(), 1, 3),
                ("D".to_string(), 2, 1),
            ]
        );
        assert_eq!(blocks[1]["image_width"], 1000);
        push_region_for_created_block(&mut regions, &blocks[1], "paddle");
        assert_eq!(regions[0]["category"], "plain_text");
        assert_eq!(regions[0]["bbox"]["y"], 70);
    }

    #[test]
    fn crop_rect_scales_from_layout_space_and_pads() {
        // Layout space 1000×2000, rendered page 2000×4000 (×2).
        let rect =
            crop_rect(&bx(100.0, 200.0, 300.0, 50.0), 1000.0, 2000.0, 2000, 4000).expect("rect");
        let pad = CROP_PADDING_PX;
        assert_eq!(rect, (200 - pad, 400 - pad, 600 + 2 * pad, 100 + 2 * pad));
        // Clamped to the image.
        let rect =
            crop_rect(&bx(990.0, 1990.0, 50.0, 50.0), 1000.0, 2000.0, 1000, 2000).expect("rect");
        assert_eq!(rect.0 + rect.2, 1000);
        assert_eq!(rect.1 + rect.3, 2000);
    }

    #[test]
    fn clamp_box_refuses_degenerate_or_invalid_boxes() {
        assert!(clamp_box(&bx(0.0, 0.0, 2.0, 50.0), 100.0, 100.0).is_err());
        assert!(clamp_box(&bx(f64::NAN, 0.0, 20.0, 50.0), 100.0, 100.0).is_err());
        let clamped = clamp_box(&bx(-10.0, 90.0, 50.0, 50.0), 100.0, 100.0).expect("clamped");
        assert_eq!(clamped, bx(0.0, 90.0, 40.0, 10.0));
    }

    #[test]
    fn local_crop_text_keeps_line_order_in_the_block_and_extraction() {
        let (db, request, read) = edit_fixture();
        let result = persist_edit(
            &db,
            &request,
            &request.bbox,
            " primero\nsegundo\n",
            RecProfile::V5Latin,
            &read,
        )
        .unwrap();
        assert_eq!(result.block_content, "primero\nsegundo");
        assert_eq!(result.text_content, "Uno.\n\nprimero\nsegundo");
    }

    #[cfg(not(feature = "local-ml"))]
    #[test]
    #[ignore = "requires ENTROPIA_V4_TINY_MODELS and ENTROPIA_V4_LAYOUT_PAGE (la-capital-1965-03-26-0.jpg)"]
    fn real_local_crop() {
        use crate::ocr::ppocr_v6_local;
        use std::path::PathBuf;

        let models = PathBuf::from(std::env::var_os("ENTROPIA_V4_TINY_MODELS").unwrap());
        let temp = tempfile::tempdir().unwrap();
        let db_path = temp.path().join("unused.db");
        let dir = ppocr_v6_local::models_dir(&db_path);
        assert!(dir.starts_with(temp.path()));
        std::fs::create_dir_all(&dir).unwrap();
        for file in ppocr_v6_local::FILES {
            std::fs::copy(models.join(file.filename), dir.join(file.filename)).unwrap();
        }

        let page = image::open(std::env::var_os("ENTROPIA_V4_LAYOUT_PAGE").unwrap()).unwrap();
        // “Trabajadores telepostales” in the middle column of La Capital.
        let crop = crop_image(&page, &bx(620.0, 1810.0, 620.0, 70.0), 2200.0, 2933.0).unwrap();
        let text = crate::processing::ocr::recognize_tiny_crop(&db_path, &crop).unwrap();
        assert!(text.to_lowercase().contains("trabajadores"), "{text:?}");
    }

    #[test]
    fn crop_image_upscales_tiny_crops() {
        let page = image::DynamicImage::new_rgb8(400, 400);
        let decoded = crop_image(&page, &bx(10.0, 10.0, 100.0, 8.0), 400.0, 400.0).expect("crop");
        assert!(decoded.height() >= MIN_CROP_SIDE_PX);
    }

    #[test]
    fn the_crop_of_a_camera_photo_is_cut_from_the_upright_image() {
        use crate::image_orient::test_support::{camera_jpeg, close_to, upright_quadrants, RED};

        // What the person sees is 400×200, and so is the layout space. The
        // file holds it sideways (200×400) with orientation 6. The layout was
        // computed on this very file, so it carries its hash.
        let dir = tempfile::tempdir().expect("tempdir");
        let photo = camera_jpeg(&upright_quadrants(400, 200), 6);
        let path = dir.path().join("photo.jpg");
        std::fs::write(&path, &photo).expect("fixture");
        let loaded = LoadedBlock {
            stored_path: "assets/c1/photo_v3.jpg".to_string(),
            layout_sha256: Some(crate::asset_history::sha256_hex(&photo)),
            ..image_block(&path, 400, 200)
        };

        let (page, source) = render_page(&loaded).expect("page");
        // The stamp is the file on disk, whatever was done to decode it.
        assert_eq!(source.path, "assets/c1/photo_v3.jpg");
        assert_eq!(
            source.sha256,
            crate::sync::blobs::hash_file(&path).expect("hash").0
        );
        // A box well inside the top-left quadrant, which is red.
        let crop = crop_image(&page, &bx(20.0, 20.0, 100.0, 50.0), 400.0, 200.0)
            .expect("crop")
            .to_rgb8();
        let centre = *crop.get_pixel(crop.width() / 2, crop.height() / 2);
        assert!(
            close_to(centre, RED),
            "the crop shows {centre:?}, expected the red quadrant"
        );
        assert_eq!((page.width(), page.height()), (400, 200));
    }

    /// A block of an image asset whose layout row says `width × height` and
    /// carries no stamp.
    fn image_block(path: &std::path::Path, width: i64, height: i64) -> LoadedBlock {
        LoadedBlock {
            stored_path: "assets/c1/photo.jpg".to_string(),
            asset_path: path.to_string_lossy().into_owned(),
            asset_type: "image".to_string(),
            page: 1,
            layout_w: width as f64,
            layout_h: height as f64,
            layout_row_width: width,
            layout_row_height: height,
            layout_sha256: None,
        }
    }

    fn write_fixture(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).expect("fixture");
        path
    }

    #[test]
    fn a_block_of_a_layout_from_another_version_is_refused_before_anything_is_cut() {
        use crate::image_orient::test_support::{camera_jpeg, encode_jpeg, upright_quadrants};

        let dir = tempfile::tempdir().expect("tempdir");
        let scan = encode_jpeg(upright_quadrants(400, 200));
        let scan_path = write_fixture(&dir, "scan.jpg", &scan);
        let photo_path = write_fixture(
            &dir,
            "photo.jpg",
            &camera_jpeg(&upright_quadrants(400, 200), 6),
        );

        let refused = |loaded: LoadedBlock, why: &str| {
            let error = render_page(&loaded).err().unwrap_or_else(|| {
                panic!("{why}: the block was accepted");
            });
            assert_eq!(error, LAYOUT_FROM_OTHER_VERSION, "{why}");
        };

        refused(
            LoadedBlock {
                layout_sha256: Some("the hash of the file before the crop".to_string()),
                ..image_block(&scan_path, 400, 200)
            },
            "stamped with another hash, same size",
        );
        refused(
            image_block(&scan_path, 747, 1169),
            "no stamp, the file has another size",
        );
        refused(
            image_block(&photo_path, 400, 200),
            "no stamp on a tagged photo: computed in the sideways system",
        );
    }

    #[test]
    fn only_the_current_version_can_be_cut_without_credentials() {
        use crate::image_orient::test_support::{encode_jpeg, upright_quadrants};

        let dir = tempfile::tempdir().expect("tempdir");
        let scan_path = write_fixture(&dir, "scan.jpg", &encode_jpeg(upright_quadrants(400, 200)));
        let whole = bx(0.0, 0.0, 200.0, 100.0);

        let other_version = cut_block(&image_block(&scan_path, 747, 1169), &whole);
        assert_eq!(
            other_version.err().as_deref(),
            Some(LAYOUT_FROM_OTHER_VERSION)
        );

        cut_block(&image_block(&scan_path, 400, 200), &whole).expect("local crop");
    }

    #[test]
    fn a_block_of_a_layout_of_the_current_file_is_cut() {
        use crate::image_orient::test_support::{encode_jpeg, upright_quadrants};

        let dir = tempfile::tempdir().expect("tempdir");
        let scan = encode_jpeg(upright_quadrants(400, 200));
        let scan_path = write_fixture(&dir, "scan.jpg", &scan);

        // A row from before the stamps, on an untagged file of the same size.
        let (page, _) = render_page(&image_block(&scan_path, 400, 200)).expect("unstamped");
        assert_eq!((page.width(), page.height()), (400, 200));

        // A stamped row, whatever size it recorded: the hash decides.
        render_page(&LoadedBlock {
            layout_sha256: Some(crate::asset_history::sha256_hex(&scan)),
            ..image_block(&scan_path, 747, 1169)
        })
        .expect("stamped with the hash of the file");
    }

    #[test]
    fn a_pdf_asset_is_never_refused_by_the_version_check() {
        // Facts that agree with nothing in the row.
        let facts = AssetFileFacts {
            orientation: 6,
            width: Some(1),
            height: Some(1),
            sha256: Some("another file".to_string()),
        };
        let dir = tempfile::tempdir().expect("tempdir");
        let pdf = LoadedBlock {
            asset_type: "pdf".to_string(),
            layout_sha256: Some("the stamp".to_string()),
            ..image_block(&dir.path().join("acta.pdf"), 595, 842)
        };

        assert_eq!(ensure_layout_of_current_file(&pdf, &facts), Ok(()));
        assert_eq!(
            ensure_layout_of_current_file(
                &LoadedBlock {
                    asset_type: "image".to_string(),
                    ..pdf
                },
                &facts
            ),
            Err(LAYOUT_FROM_OTHER_VERSION.to_string())
        );
    }

    fn edit_fixture() -> (AppDbState, LayoutBlockReocrRequest, SourceStamp) {
        use crate::sync::test_support::new_synced_test_db;

        let conn = new_synced_test_db();
        let blocks = serde_json::to_string(&vec![
            block(1, 1, "Uno.", (10, 10, 100, 50)),
            block(1, 2, "Dos cortado", (10, 80, 100, 50)),
        ])
        .expect("blocks");
        conn.execute_batch(
            "INSERT INTO collections(id,name,created_at,updated_at) VALUES('c1','C',1,1);
             INSERT INTO items(id,title,collection_id,created_at,updated_at) VALUES('i1','I','c1',1,1);
             INSERT INTO assets(id,item_id,path,type,created_at)
             VALUES('a1','i1','assets/c1/photo_v4.jpg','image',1);
             INSERT INTO extractions(id,asset_id,text_content,method,created_at,source_path,source_sha256)
             VALUES('ext-a1','a1','Uno.\n\nDos cortado','glm_ocr',1,'assets/c1/photo_v3.jpg','old-sha');",
        )
        .expect("seed");
        conn.execute(
            "INSERT INTO layouts(id,asset_id,regions,blocks,model,image_width,image_height,created_at,source_path,source_sha256)
             VALUES('lay-a1','a1','[]',?1,'glm_ocr',1000,2000,1,'assets/c1/photo_v3.jpg','old-sha')",
            [&blocks],
        )
        .expect("seed layout");
        let db = AppDbState::new(
            conn,
            rusqlite::Connection::open_in_memory().expect("worker conn"),
            std::path::PathBuf::new(),
        );
        let request = LayoutBlockReocrRequest {
            asset_id: "a1".to_string(),
            block_index: 1,
            expected_bbox: bx(10.0, 80.0, 100.0, 50.0),
            bbox: bx(10.0, 80.0, 100.0, 120.0),
            mode: LayoutBlockEditMode::Replace,
            current_text: "Uno.\n\nDos cortado".to_string(),
        };
        let read = SourceStamp::of("assets/c1/photo_v4.jpg", b"the file the box was cut from");

        (db, request, read)
    }

    #[test]
    fn empty_or_stale_edits_leave_layout_extraction_and_history_intact() {
        let (db, mut request, read) = edit_fixture();
        let snapshot = || -> (String, String, String, i64) {
            db.ui_conn.lock().unwrap().query_row(
                "SELECT blocks, regions, text_content, (SELECT count(*) FROM asset_process_events)
                 FROM layouts JOIN extractions USING(asset_id)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            ).unwrap()
        };
        let before = snapshot();
        for (text, y) in [("  \n", 80.0), ("Nuevo", 90.0)] {
            request.expected_bbox.y = y;
            assert!(persist_edit(
                &db,
                &request,
                &request.bbox,
                text,
                RecProfile::V6Tiny,
                &read
            )
            .is_err());
            assert_eq!(snapshot(), before);
        }
    }

    #[test]
    fn local_insert_keeps_v4_and_records_the_recognition_profile() {
        let (db, mut request, read) = edit_fixture();
        db.ui_conn
            .lock()
            .unwrap()
            .execute("UPDATE layouts SET model = 'PP-DocLayoutV4'", [])
            .unwrap();
        request.mode = LayoutBlockEditMode::InsertBefore;
        let result = persist_edit(
            &db,
            &request,
            &request.bbox,
            "Nuevo",
            RecProfile::V6Tiny,
            &read,
        )
        .unwrap();
        assert_eq!(result.text_content, "Uno.\n\nNuevo\n\nDos cortado");
        let conn = db.ui_conn.lock().unwrap();
        let (model, blocks, regions, text): (String, String, String, String) = conn.query_row(
            "SELECT model, blocks, regions, text_content FROM layouts JOIN extractions USING(asset_id)",
            [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        ).unwrap();
        assert_eq!(model, "PP-DocLayoutV4");
        assert_eq!(text, result.text_content);
        let blocks = parse_json_array(&blocks, "blocks").unwrap();
        let regions = parse_json_array(&regions, "regions").unwrap();
        assert_eq!(blocks[1]["label"], "text");
        assert_eq!(blocks[1]["content"], "Nuevo");
        assert_eq!(regions[0]["category"], "text");
        assert_eq!(regions[0]["bbox"], blocks[1]["bbox"]);
        let (model, params): (String, String) = conn
            .query_row(
                "SELECT model, params_json FROM asset_process_events WHERE process = ?1",
                [crate::asset_history::PROCESS_LAYOUT_BOX_OCR],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(model, "paddle");
        assert_eq!(
            serde_json::from_str::<Value>(&params).unwrap()["recProfile"],
            "v6_tiny"
        );
    }

    #[test]
    fn a_block_re_ocr_stamps_the_layout_and_the_text_with_the_file_it_read() {
        let (db, request, read) = edit_fixture();
        let result = persist_edit(
            &db,
            &request,
            &request.bbox,
            "Dos cortado y su final.",
            RecProfile::V6Tiny,
            &read,
        )
        .expect("persist");

        assert_eq!(result.text_content, "Uno.\n\nDos cortado y su final.");
        let conn = db.ui_conn.lock().expect("conn");
        for table in ["layouts", "extractions"] {
            let stored: (Option<String>, Option<String>) = conn
                .query_row(
                    &format!(
                        "SELECT source_path, source_sha256 FROM {table} WHERE asset_id = 'a1'"
                    ),
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .expect("stamp");
            assert_eq!(
                stored,
                (Some(read.path.clone()), Some(read.sha256.clone())),
                "{table}"
            );
        }
    }
}
