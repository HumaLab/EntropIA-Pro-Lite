pub mod block_reocr;
pub mod commands;
pub mod doc_orientation_local;
pub mod doc_quad;
pub mod doc_quad_local;
pub(crate) mod glm_margin;
pub mod glm_ocr;
pub mod markup;
pub mod postprocess;
pub mod provider;
pub mod uvdoc;
pub mod uvdoc_local;

pub mod paddle;

#[cfg(feature = "paddle-ocr")]
pub mod glm_ocr_local;
#[cfg(feature = "local-ml")]
pub mod layout_onnx;
#[cfg(feature = "paddle-ocr")]
pub(crate) mod layout_server;
#[allow(dead_code)] // T3 wires the engine into OCR routing.
pub mod layout_v4;
#[cfg(feature = "paddle-ocr")]
pub(crate) mod llama_gpu;
#[cfg(feature = "local-ml")]
pub(crate) mod llama_server_download;
#[cfg(feature = "paddle-ocr")]
pub(crate) mod local_server;
#[cfg(feature = "paddle-ocr")]
pub mod paddle_vl;
#[cfg(feature = "paddle-ocr")]
pub mod paddle_vl_local;
pub mod paddle_vl_types;
pub(crate) mod pdf;
pub mod pdf_probe;
pub mod ppocr_v6_local;
pub(crate) mod preprocess;
#[cfg(feature = "paddle-ocr")]
pub mod qwen_local;
pub mod reading_order;
pub mod restore_native;
pub(crate) mod shared_engine;

pub(crate) fn init_pdfium_for_ocr_correction(app_handle: &AppHandle) {
    pdf::init_pdfium_path(app_handle);
}

pub(crate) fn render_pdf_first_page_for_ocr_correction(bytes: &[u8]) -> Result<Vec<u8>, String> {
    pdf::render_pdf_page_to_image(bytes, 0)
}

// Dev-only visualization helpers for debugging layout detection.
// Compiled in debug builds only; the call site is also gated by cfg!(debug_assertions).
#[cfg(debug_assertions)]
mod debug_viz;

use crate::derived_source::SourceStamp;
#[cfg(feature = "paddle-ocr")]
use crate::runtime::{managed_resource_path, RuntimeManager};
use base64::Engine;
use glm_ocr::{GlmOcrLayoutDetail, GlmOcrResponse};
use tauri::{AppHandle, Emitter};
// PaddleVlOutput is consumed only by the paddle-gated layout helpers.
#[cfg(feature = "paddle-ocr")]
use paddle_vl::PaddleVlEngine;
#[cfg(feature = "paddle-ocr")]
use paddle_vl_types::PaddleVlOutput;
#[cfg(feature = "paddle-ocr")]
use pdf::{extract_pdf_text, init_pdfium_path, is_quality_text, pdf_page_count};
use provider::LayoutCategory;
// The OcrProvider trait and Arc handle back the local engines owned by the
// batch queue's OCR executor; the lean GLM path calls the remote provider
// directly without them.
#[cfg(feature = "paddle-ocr")]
use provider::OcrProvider;
use serde::Serialize;
#[cfg(feature = "paddle-ocr")]
use std::sync::Arc;

pub(crate) const OCRH_MODE_LOCAL: &str = "local";
pub(crate) const OCRH_MODE_GLM_OCR: &str = "glm_ocr";
// `auto` mode (try local PaddleVL, fall back to GLM) only exists on the paddle
// High path. The lean worker always routes to GLM, so this constant is dead there.
#[cfg(feature = "paddle-ocr")]
pub(crate) const OCRH_MODE_AUTO: &str = "auto";
pub(crate) const OCRH_SETTING_MODE: &str = "ocrh_mode";
pub(crate) const OCRH_SETTING_GLM_OCR_API_KEY: &str = "glm_ocr_api_key";
/// Pages one GLM-OCR request may carry (docs.z.ai GLM-OCR guide: PDF up to
/// 100 pages and 50 MB).
#[cfg_attr(feature = "paddle-ocr", allow(dead_code))]
pub(crate) const MAX_GLM_PDF_PAGE_COUNT: usize = 100;
#[cfg_attr(feature = "paddle-ocr", allow(dead_code))]
const MAX_GLM_PDF_REQUEST_BYTES: usize = 50 * 1024 * 1024;

#[cfg(feature = "paddle-ocr")]
fn managed_runtime_root_for_ocr(
    app_handle: &AppHandle,
) -> Result<Option<std::path::PathBuf>, String> {
    managed_runtime_root_for_ocr_with(
        || RuntimeManager::new().ensure_ready_or_bootstrap(app_handle),
        || RuntimeManager::new().hydrated_runtime_root(app_handle),
    )
}

#[cfg(any(feature = "paddle-ocr", test))]
fn managed_runtime_root_for_ocr_with<E, H>(
    ensure_ready_or_bootstrap: E,
    hydrated_runtime_root: H,
) -> Result<Option<std::path::PathBuf>, String>
where
    E: FnOnce() -> Result<crate::runtime::status::RuntimeStatus, String>,
    H: FnOnce() -> Result<Option<std::path::PathBuf>, String>,
{
    let status = ensure_ready_or_bootstrap()?;
    if status.state != crate::runtime::status::RuntimeState::Healthy {
        return Ok(None);
    }

    hydrated_runtime_root()
}

// ── Event payloads ──────────────────────────────────────────────────────────

#[derive(Clone, Serialize)]
pub struct OcrProgressPayload {
    pub asset_id: String,
    pub pct: u8,
    pub stage: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct OcrCompletePayload {
    pub asset_id: String,
    pub method: String,
    pub text_length: usize,
    pub text_content: String,
    pub created_page_asset_count: Option<usize>,
    pub degradation_reason: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct OcrErrorPayload {
    pub asset_id: String,
    pub error: String,
}

#[derive(Debug, Clone)]
pub(crate) struct ProcessedOcrOutput {
    pub(crate) ocr: provider::OcrOutput,
    pub(crate) layout: Option<LayoutPersistencePayload>,
    pub(crate) degradation_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct LayoutPersistencePayload {
    pub(crate) model: String,
    pub(crate) image_width: u32,
    pub(crate) image_height: u32,
    regions: Vec<PersistedLayoutRegion>,
    blocks: Vec<PersistedLayoutBlock>,
}

#[derive(Debug, Clone, Serialize)]
struct PersistedLayoutRegion {
    page: u32,
    image_width: u32,
    image_height: u32,
    category: String,
    bbox: paddle_vl_types::PaddleVlBbox,
    confidence: f32,
}

#[derive(Debug, Clone, Serialize)]
struct PersistedLayoutBlock {
    page: u32,
    image_width: u32,
    image_height: u32,
    label: String,
    content: String,
    bbox: paddle_vl_types::PaddleVlBbox,
    order: i32,
    group_id: i32,
}

impl LayoutPersistencePayload {
    /// The layout was read on the page turned `turn` degrees clockwise: put
    /// its boxes and dimensions back over the page as it is stored.
    fn undo_turn(&mut self, turn: i32) {
        let (width, height) = (self.image_width as i32, self.image_height as i32);
        if turn % 180 != 0 {
            std::mem::swap(&mut self.image_width, &mut self.image_height);
        }
        let (image_width, image_height) = (self.image_width, self.image_height);
        for region in &mut self.regions {
            region.bbox.undo_turn(turn, width, height);
            (region.image_width, region.image_height) = (image_width, image_height);
        }
        for block in &mut self.blocks {
            block.bbox.undo_turn(turn, width, height);
            (block.image_width, block.image_height) = (image_width, image_height);
        }
    }
}

// `from_page`/`push_page` build layout payloads from PaddleVL subprocess output;
// only the paddle-gated High OCR path constructs them. The lean GLM worker builds
// `LayoutPersistencePayload` directly from the GLM response instead.
#[cfg(feature = "paddle-ocr")]
impl LayoutPersistencePayload {
    fn from_page(page: u32, output: &PaddleVlOutput) -> Self {
        let mut payload = Self {
            model: output.method.clone(),
            image_width: output.image_width,
            image_height: output.image_height,
            regions: Vec::new(),
            blocks: Vec::new(),
        };
        payload.push_page(page, output);
        payload
    }

    fn push_page(&mut self, page: u32, output: &PaddleVlOutput) {
        self.image_width = self.image_width.max(output.image_width);
        self.image_height = self.image_height.max(output.image_height);

        self.regions
            .extend(output.regions.iter().map(|region| PersistedLayoutRegion {
                page,
                image_width: output.image_width,
                image_height: output.image_height,
                category: region.category.clone(),
                bbox: region.bbox.clone(),
                confidence: region.confidence,
            }));

        self.blocks
            .extend(output.blocks.iter().map(|block| PersistedLayoutBlock {
                page,
                image_width: output.image_width,
                image_height: output.image_height,
                label: block.label.clone(),
                content: block.content.clone(),
                bbox: block.bbox.clone(),
                order: block.order,
                group_id: block.group_id,
            }));
    }
}

#[cfg(feature = "paddle-ocr")]
fn ocr_output_from_paddlevl(output: &PaddleVlOutput) -> provider::OcrOutput {
    provider::OcrOutput {
        text: output.text.clone(),
        regions: output
            .regions
            .iter()
            .map(|region| provider::OcrRegion {
                text: String::new(),
                confidence: region.confidence,
                bbox: Some(provider::BoundingBox {
                    x: region.bbox.x,
                    y: region.bbox.y,
                    width: region.bbox.width as u32,
                    height: region.bbox.height as u32,
                }),
                column: None,
            })
            .collect(),
        method: output.method.clone(),
    }
}

fn glm_label_to_layout_category(label: &str) -> Option<LayoutCategory> {
    match label {
        "title" => Some(LayoutCategory::Title),
        "text" => Some(LayoutCategory::PlainText),
        "table" => Some(LayoutCategory::Table),
        "image" => Some(LayoutCategory::Figure),
        "formula" => Some(LayoutCategory::PlainText),
        _ => None,
    }
}

///
/// Mirrors the Python-side mapping in `layout_v3.py` / `glm_ocr_local.py`, so
/// every engine agrees on what each box is. Unknown future labels fall back
/// to plain text rather than dropping content.
// Paddle-OCR layout path only; unit tests exercise it in every build.
#[cfg_attr(not(feature = "paddle-ocr"), allow(dead_code))]
fn layout_category_from_name(category: &str) -> LayoutCategory {
    match category {
        "title" => LayoutCategory::Title,
        "plain_text" => LayoutCategory::PlainText,
        "table" => LayoutCategory::Table,
        "figure" => LayoutCategory::Figure,
        "caption" => LayoutCategory::Caption,
        "footnote" => LayoutCategory::Footnote,
        "header" => LayoutCategory::Header,
        "footer" => LayoutCategory::Footer,
        "code" => LayoutCategory::Code,
        "reference" => LayoutCategory::Reference,
        "abandoned" => LayoutCategory::Abandoned,
        _ => LayoutCategory::PlainText,
    }
}

fn strip_html_tags(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    let mut inside_tag = false;

    for ch in value.chars() {
        match ch {
            '<' => inside_tag = true,
            '>' => {
                inside_tag = false;
                result.push(' ');
            }
            _ if !inside_tag => result.push(ch),
            _ => {}
        }
    }

    result
}

fn normalize_glm_text_fragment(value: &str) -> String {
    strip_html_tags(value)
        .replace("<br>", " ")
        .replace("<br/>", " ")
        .replace("<br />", " ")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_lowercase()
}

fn collect_glm_markdown_titles(markdown: &str) -> std::collections::HashSet<String> {
    let mut titles = std::collections::HashSet::new();
    let mut inside_centered_block = false;
    let mut centered_block_has_heading = false;
    let mut centered_lines: Vec<String> = Vec::new();

    let flush_centered_block = |titles: &mut std::collections::HashSet<String>,
                                centered_block_has_heading: bool,
                                centered_lines: &mut Vec<String>| {
        if centered_block_has_heading {
            for line in centered_lines.iter() {
                let normalized = normalize_glm_text_fragment(line);
                if !normalized.is_empty() {
                    titles.insert(normalized);
                }
            }
        }
        centered_lines.clear();
    };

    for raw_line in markdown.lines() {
        let line = raw_line.trim();
        let line_without_html = strip_html_tags(line);
        let normalized_line = line_without_html.trim();

        if line.starts_with("<div") && line.contains("align=\"center\"") {
            inside_centered_block = true;
            centered_block_has_heading = false;
            centered_lines.clear();
            continue;
        }

        if inside_centered_block {
            if line.starts_with("</div") {
                flush_centered_block(&mut titles, centered_block_has_heading, &mut centered_lines);
                inside_centered_block = false;
                centered_block_has_heading = false;
                continue;
            }

            if normalized_line.starts_with('#') {
                centered_block_has_heading = true;
            }

            let cleaned = normalized_line.trim_start_matches('#').trim();
            if !cleaned.is_empty() {
                centered_lines.push(cleaned.to_string());
            }
            continue;
        }

        if normalized_line.starts_with('#') {
            let title = normalized_line.trim_start_matches('#').trim();
            if !title.is_empty() {
                titles.insert(normalize_glm_text_fragment(title));
            }
        }
    }

    if inside_centered_block {
        flush_centered_block(&mut titles, centered_block_has_heading, &mut centered_lines);
    }

    titles
}

fn resolve_glm_effective_label(
    raw_label: &str,
    content: &str,
    markdown_titles: &std::collections::HashSet<String>,
) -> String {
    if raw_label == "text" {
        let normalized_content =
            normalize_glm_text_fragment(content.trim_start_matches('#').trim());
        if !normalized_content.is_empty() && markdown_titles.contains(&normalized_content) {
            return "title".to_string();
        }
        if content.trim_start().starts_with('#') {
            return "title".to_string();
        }
    }

    raw_label.to_string()
}

fn page_dimensions_from_glm_response(response: &GlmOcrResponse, page_index: usize) -> (u32, u32) {
    response
        .data_info
        .as_ref()
        .and_then(|info| info.pages.get(page_index))
        .map(|page| (page.width, page.height))
        .unwrap_or((0, 0))
}

fn normalized_bbox_to_pixels(
    detail: &GlmOcrLayoutDetail,
    fallback_width: u32,
    fallback_height: u32,
) -> Option<paddle_vl_types::PaddleVlBbox> {
    if detail.bbox_2d.len() != 4 {
        return None;
    }

    let width = detail.width.unwrap_or(fallback_width);
    let height = detail.height.unwrap_or(fallback_height);
    if width == 0 || height == 0 {
        return None;
    }

    let raw_x1 = detail.bbox_2d[0];
    let raw_y1 = detail.bbox_2d[1];
    let raw_3 = detail.bbox_2d[2];
    let raw_4 = detail.bbox_2d[3];

    let looks_normalized = [raw_x1, raw_y1, raw_3, raw_4]
        .iter()
        .all(|value| *value >= 0.0 && *value <= 1.0);

    let (x1, y1, x2, y2) = if looks_normalized {
        let norm_x1 = raw_x1.clamp(0.0, 1.0);
        let norm_y1 = raw_y1.clamp(0.0, 1.0);
        let norm_3 = raw_3.clamp(0.0, 1.0);
        let norm_4 = raw_4.clamp(0.0, 1.0);

        let x1 = (norm_x1 * width as f32).round() as i32;
        let y1 = (norm_y1 * height as f32).round() as i32;

        if norm_3 > norm_x1 && norm_4 > norm_y1 {
            (
                x1,
                y1,
                (norm_3 * width as f32).round() as i32,
                (norm_4 * height as f32).round() as i32,
            )
        } else {
            (
                x1,
                y1,
                ((norm_x1 + norm_3).clamp(0.0, 1.0) * width as f32).round() as i32,
                ((norm_y1 + norm_4).clamp(0.0, 1.0) * height as f32).round() as i32,
            )
        }
    } else {
        let x1 = raw_x1.round() as i32;
        let y1 = raw_y1.round() as i32;

        if raw_3 > raw_x1 && raw_4 > raw_y1 {
            (x1, y1, raw_3.round() as i32, raw_4.round() as i32)
        } else {
            (
                x1,
                y1,
                (raw_x1 + raw_3).round() as i32,
                (raw_y1 + raw_4).round() as i32,
            )
        }
    };

    Some(paddle_vl_types::PaddleVlBbox {
        x: x1,
        y: y1,
        width: (x2 - x1).max(0),
        height: (y2 - y1).max(0),
    })
}

fn glm_response_has_useful_content(response: &GlmOcrResponse) -> bool {
    if !response.md_results.trim().is_empty() {
        return true;
    }

    response.layout_details.iter().flatten().any(|detail| {
        let label = detail.label.as_deref().unwrap_or_default();
        let content = detail.content.as_deref().unwrap_or_default().trim();
        !content.is_empty() && matches!(label, "text" | "table" | "formula")
    })
}

fn glm_response_to_processed_output(
    response: &GlmOcrResponse,
    method: &str,
) -> Result<ProcessedOcrOutput, String> {
    let mut blocks = Vec::new();
    let mut regions = Vec::new();
    let mut ocr_regions = Vec::new();
    let mut max_width = 0_u32;
    let mut max_height = 0_u32;
    let markdown_titles = collect_glm_markdown_titles(&response.md_results);

    for (page_idx, page_details) in response.layout_details.iter().enumerate() {
        let page =
            u32::try_from(page_idx + 1).map_err(|_| "GLM-OCR page index overflow".to_string())?;
        let (fallback_width, fallback_height) =
            page_dimensions_from_glm_response(response, page_idx);

        for detail in page_details {
            let raw_label = detail.label.as_deref().unwrap_or("text");
            let content = detail.content.clone().unwrap_or_default();
            let trimmed = content.trim();
            let width = detail.width.unwrap_or(fallback_width);
            let height = detail.height.unwrap_or(fallback_height);
            let bbox = normalized_bbox_to_pixels(detail, fallback_width, fallback_height);
            max_width = max_width.max(width);
            max_height = max_height.max(height);
            let effective_label = resolve_glm_effective_label(raw_label, trimmed, &markdown_titles);

            let Some(mapped_category) = glm_label_to_layout_category(&effective_label) else {
                continue;
            };

            if let (Some(formatted_text), Some(bbox)) = (
                format_region_text(&mapped_category, &content),
                bbox.as_ref(),
            ) {
                ocr_regions.push(provider::OcrRegion {
                    text: formatted_text,
                    confidence: 1.0,
                    bbox: Some(provider::BoundingBox {
                        x: bbox.x,
                        y: bbox.y,
                        width: bbox.width as u32,
                        height: bbox.height as u32,
                    }),
                    column: None,
                });
            }

            if let Some(bbox) = bbox {
                let order = detail.index.unwrap_or((blocks.len() + 1) as i32);
                regions.push(PersistedLayoutRegion {
                    page,
                    image_width: width,
                    image_height: height,
                    category: effective_label.clone(),
                    bbox: bbox.clone(),
                    confidence: 1.0,
                });
                blocks.push(PersistedLayoutBlock {
                    page,
                    image_width: width,
                    image_height: height,
                    label: effective_label,
                    content: trimmed.to_string(),
                    bbox,
                    order,
                    group_id: page as i32,
                });
            }
        }
    }

    blocks.sort_by_key(|block| (block.page, block.order));

    let text = if !response.md_results.trim().is_empty() {
        response.md_results.trim().to_string()
    } else {
        blocks
            .iter()
            .filter_map(|block| {
                glm_label_to_layout_category(block.label.as_str())
                    .and_then(|category| format_region_text(&category, &block.content))
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    };

    Ok(ProcessedOcrOutput {
        ocr: provider::OcrOutput {
            text,
            regions: ocr_regions,
            method: method.to_string(),
        },
        layout: (!blocks.is_empty()).then_some(LayoutPersistencePayload {
            model: method.to_string(),
            image_width: max_width,
            image_height: max_height,
            regions,
            blocks,
        }),
        degradation_reason: None,
    })
}

pub(crate) const V4_LAYOUT_MODEL: &str = "PP-DocLayoutV4";

/// One page the shared engine read, its blocks in reading order.
fn v4_page_to_processed_output(
    (image_width, image_height): (u32, u32),
    recognized: Vec<shared_engine::PageBlock>,
) -> ProcessedOcrOutput {
    // This is one raster page. The PDF worker assigns the actual page number
    // when merging per-page checkpoints.
    let page = 1;
    let mut layout = LayoutPersistencePayload {
        model: V4_LAYOUT_MODEL.to_string(),
        image_width,
        image_height,
        regions: Vec::new(),
        blocks: Vec::new(),
    };
    for (order, block) in recognized.into_iter().enumerate() {
        layout.regions.push(PersistedLayoutRegion {
            page,
            image_width,
            image_height,
            category: block.label.to_string(),
            bbox: block.bbox.clone(),
            // The V4 block contract carries no score, like GLM layout details.
            confidence: 1.0,
        });
        layout.blocks.push(PersistedLayoutBlock {
            page,
            image_width,
            image_height,
            label: block.label.to_string(),
            content: block.text,
            bbox: block.bbox,
            order: order as i32,
            group_id: page as i32,
        });
    }
    let text = layout
        .blocks
        .iter()
        .map(|block| block.content.as_str())
        .filter(|content| !content.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    ProcessedOcrOutput {
        ocr: provider::OcrOutput {
            text,
            regions: Vec::new(), // The page-space regions live in the layout payload.
            method: "paddle".to_string(),
        },
        layout: Some(layout),
        degradation_reason: None,
    }
}

/// One output per page of a multi-page GLM-OCR response, each with its own
/// text and layout, as if the page had been read on its own. A page with no
/// page-local text blocks is `None`: the document-level markdown is never
/// split to fill it, and the caller reads that page on its own instead. A
/// response whose page count disagrees with `expected_page_count` is an
/// error, because guessing page boundaries would put text under the wrong page.
pub(crate) fn glm_window_page_outputs(
    response: &GlmOcrResponse,
    expected_page_count: usize,
    method: &str,
) -> Result<Vec<Option<ProcessedOcrOutput>>, String> {
    if expected_page_count == 0 || expected_page_count > MAX_GLM_PDF_PAGE_COUNT {
        return Err(format!(
            "GLM-OCR PDF page count must be between 1 and {MAX_GLM_PDF_PAGE_COUNT}; found {expected_page_count}"
        ));
    }

    if response.layout_details.len() != expected_page_count {
        return Err(format!(
            "GLM-OCR returned {} layout pages for a PDF with {expected_page_count} pages",
            response.layout_details.len()
        ));
    }

    if let Some(data_info) = response.data_info.as_ref() {
        if let Some(num_pages) = data_info.num_pages {
            if usize::try_from(num_pages).ok() != Some(expected_page_count) {
                return Err(format!(
                    "GLM-OCR reported {num_pages} pages for a PDF with {expected_page_count} pages"
                ));
            }
        }
        if !data_info.pages.is_empty() && data_info.pages.len() != expected_page_count {
            return Err(format!(
                "GLM-OCR returned {} page dimensions for a PDF with {expected_page_count} pages",
                data_info.pages.len()
            ));
        }
    }

    Ok(response
        .layout_details
        .iter()
        .enumerate()
        .map(|(page_idx, page_details)| {
            let (fallback_width, fallback_height) =
                page_dimensions_from_glm_response(response, page_idx);
            let mut blocks = Vec::new();
            let mut regions = Vec::new();
            let mut ocr_regions = Vec::new();
            let mut max_width = 0_u32;
            let mut max_height = 0_u32;

            for detail in page_details {
                let raw_label = detail.label.as_deref().unwrap_or("text");
                let content = detail.content.clone().unwrap_or_default();
                let trimmed = content.trim();
                let effective_label = if raw_label == "text" && trimmed.starts_with('#') {
                    "title"
                } else {
                    raw_label
                };
                let Some(category) = glm_label_to_layout_category(effective_label) else {
                    continue;
                };
                let Some(bbox) = normalized_bbox_to_pixels(detail, fallback_width, fallback_height)
                else {
                    continue;
                };
                let Some(formatted_text) = format_region_text(&category, &content) else {
                    continue;
                };

                let width = detail.width.unwrap_or(fallback_width);
                let height = detail.height.unwrap_or(fallback_height);
                max_width = max_width.max(width);
                max_height = max_height.max(height);
                let order = detail.index.unwrap_or((blocks.len() + 1) as i32);
                ocr_regions.push(provider::OcrRegion {
                    text: formatted_text,
                    confidence: 1.0,
                    bbox: Some(provider::BoundingBox {
                        x: bbox.x,
                        y: bbox.y,
                        width: bbox.width as u32,
                        height: bbox.height as u32,
                    }),
                    column: None,
                });
                regions.push(PersistedLayoutRegion {
                    page: 1,
                    image_width: width,
                    image_height: height,
                    category: effective_label.to_string(),
                    bbox: bbox.clone(),
                    confidence: 1.0,
                });
                blocks.push(PersistedLayoutBlock {
                    page: 1,
                    image_width: width,
                    image_height: height,
                    label: effective_label.to_string(),
                    content: trimmed.to_string(),
                    bbox,
                    order,
                    group_id: 1,
                });
            }

            blocks.sort_by_key(|block| block.order);
            let text = blocks
                .iter()
                .filter_map(|block| {
                    glm_label_to_layout_category(block.label.as_str())
                        .and_then(|category| format_region_text(&category, &block.content))
                })
                .collect::<Vec<_>>()
                .join("\n\n");

            if text.is_empty() || blocks.is_empty() {
                return None;
            }

            Some(ProcessedOcrOutput {
                ocr: provider::OcrOutput {
                    text,
                    regions: ocr_regions,
                    method: method.to_string(),
                },
                layout: Some(LayoutPersistencePayload {
                    model: method.to_string(),
                    image_width: max_width,
                    image_height: max_height,
                    regions,
                    blocks,
                }),
                degradation_reason: None,
            })
        })
        .collect())
}

#[cfg(test)]
fn glm_response_to_pdf_page_outputs(
    response: &GlmOcrResponse,
    expected_page_count: usize,
    method: &str,
) -> Result<Vec<ProcessedOcrOutput>, String> {
    glm_window_page_outputs(response, expected_page_count, method)?
        .into_iter()
        .enumerate()
        .map(|(page_idx, page)| {
            page.ok_or_else(|| {
                format!(
                    "GLM-OCR page {} has no page-local textual layout blocks; refusing to split document markdown",
                    page_idx + 1
                )
            })
        })
        .collect()
}

pub(crate) fn get_ocrh_mode(conn: &rusqlite::Connection) -> String {
    crate::settings::get_setting(conn, OCRH_SETTING_MODE)
        .unwrap_or_else(|| OCRH_MODE_LOCAL.to_string())
        .to_lowercase()
}

pub(crate) fn get_glm_ocr_api_key(conn: &rusqlite::Connection) -> String {
    crate::settings::get_setting(conn, OCRH_SETTING_GLM_OCR_API_KEY)
        .unwrap_or_default()
        .trim()
        .to_string()
}

pub(super) fn ensure_selected_cloud_key(conn: &rusqlite::Connection) -> Result<(), String> {
    let mode = get_ocrh_mode(conn);
    if mode == OCRH_MODE_GLM_OCR && get_glm_ocr_api_key(conn).is_empty() {
        return Err(
            "GLM-OCR no está configurado. Andá a Configuración > OCRH y cargá una API key antes de usar OCRH."
                .to_string(),
        );
    }

    Ok(())
}

/// [`ensure_selected_cloud_key`] for callers that share `AppDbState::ui_conn`
/// from an async command: the mode and the GLM-OCR key are read under one
/// connection acquisition, and the credential store resolves the key after the
/// connection is released, so a slow keyring never stalls renderer queries
/// (A-05b).
pub(super) fn ensure_selected_cloud_key_unlocked(
    ui_conn: &std::sync::Mutex<rusqlite::Connection>,
) -> Result<(), String> {
    let values = crate::settings::read_settings_unlocked(
        ui_conn,
        &[OCRH_SETTING_MODE, OCRH_SETTING_GLM_OCR_API_KEY],
        &crate::settings::KeyringSecretStore,
    )?;
    let mode = values[0]
        .as_deref()
        .unwrap_or(OCRH_MODE_LOCAL)
        .to_lowercase();
    let api_key = values[1].as_deref().unwrap_or_default().trim();
    if mode == OCRH_MODE_GLM_OCR && api_key.is_empty() {
        return Err(
            "GLM-OCR no está configurado. Andá a Configuración > OCRH y cargá una API key antes de usar OCRH."
                .to_string(),
        );
    }

    Ok(())
}

/// The error the bibliography page path used to raise when GLM-OCR answered
/// with no useful content for an asset. Whole-asset corpus OCR now keeps a
/// well-formed empty answer as a success (blank page, outcome `no_text`);
/// the bibliography page path maps it to an empty page all the same — the
/// provider answered, there was simply no text. Kept for the page path's
/// `is_empty_ocr_page_response` check and for already-stored receipts.
pub const GLM_OCR_EMPTY_RESPONSE_MESSAGE: &str =
    "GLM-OCR devolvió una respuesta vacía para este asset.";

fn encode_bytes_for_glm_ocr(bytes: &[u8]) -> Result<String, String> {
    let mime = if bytes.starts_with(b"%PDF-") {
        "application/pdf"
    } else {
        match image::guess_format(bytes)
            .map_err(|e| format!("No pude detectar el formato de la imagen para GLM-OCR: {e}"))?
        {
            image::ImageFormat::Png => "image/png",
            image::ImageFormat::Jpeg => "image/jpeg",
            other => {
                return Err(format!(
                    "GLM-OCR sólo acepta PDF, PNG o JPG/JPEG. Formato detectado no soportado: {other:?}"
                ))
            }
        }
    };

    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// What one GLM-OCR request sends for `bytes`: a PDF as it is, an image with
/// the layout margin around it ([`glm_margin`]), and in that case where the
/// image sits inside the padded one, to move the answer back onto it.
fn glm_ocr_payload(bytes: &[u8]) -> Result<(String, Option<glm_margin::PageMargin>), String> {
    if bytes.starts_with(b"%PDF-") {
        return Ok((encode_bytes_for_glm_ocr(bytes)?, None));
    }
    let (padded, margin) = glm_margin::padded_image(bytes)?;
    Ok((encode_bytes_for_glm_ocr(&padded)?, Some(margin)))
}

pub(crate) async fn process_with_glm_ocr_provider(
    bytes: &[u8],
    asset_id: &str,
    app_handle: &AppHandle,
    api_key: &str,
    method: &str,
) -> Result<ProcessedOcrOutput, String> {
    emit_progress(app_handle, asset_id, 55, "submitting_glm_ocr");
    let (payload, margin) = glm_ocr_payload(bytes)?;
    let client = glm_ocr::GlmOcrClient::new(api_key.to_string());
    emit_progress(app_handle, asset_id, 75, "waiting_glm_ocr");
    let mut response = if bytes.starts_with(b"%PDF-") {
        glm_pdf_single_file_response_with_1214_retry(&client, bytes, &payload, None).await?
    } else {
        client.parse_file(&payload).await?
    };
    if let Some(margin) = margin {
        glm_margin::unpad_response(&mut response, &margin);
    }

    #[cfg(debug_assertions)]
    {
        let _ = debug_viz::save_glm_ocr_response_debug(&response, method, asset_id);
    }

    // A well-formed answer with empty/whitespace-only content is a blank
    // page (cover, separator, verso), not a failure: publish it as an empty
    // success so the task completes with outcome `no_text` — no retries, no
    // error row, eligibility `AlreadyDone`, never re-admitted. Transport,
    // HTTP and malformed-shape errors already returned above and still
    // fail/retry exactly as before.
    if !glm_response_has_useful_content(&response) {
        log::info!(
            target: "OCR",
            "GLM-OCR returned no text for {asset_id}: blank page, publishing an empty success"
        );
    }

    emit_progress(app_handle, asset_id, 92, "parsing_glm_ocr");
    glm_response_to_processed_output(&response, method)
}

/// One text per page of a GLM-OCR layout response, in page order. A page
/// with no recognizable text maps to an empty string; a response whose page
/// count disagrees with the requested range is an error, because guessing
/// page boundaries would put passages under the wrong "p. N".
#[cfg_attr(feature = "paddle-ocr", allow(dead_code))]
fn glm_response_to_page_texts(
    response: &GlmOcrResponse,
    expected_pages: usize,
) -> Result<Vec<String>, String> {
    if response.layout_details.len() != expected_pages {
        return Err(format!(
            "provider_error: GLM-OCR returned {} layout pages for a range of {expected_pages}",
            response.layout_details.len()
        ));
    }
    if let Some(num_pages) = response.data_info.as_ref().and_then(|info| info.num_pages) {
        if usize::try_from(num_pages).ok() != Some(expected_pages) {
            return Err(format!(
                "provider_error: GLM-OCR reported {num_pages} pages for a range of {expected_pages}"
            ));
        }
    }
    Ok(response
        .layout_details
        .iter()
        .map(|details| {
            let mut ordered: Vec<(i32, String)> = details
                .iter()
                .enumerate()
                .filter_map(|(position, detail)| {
                    let content = detail.content.as_deref().unwrap_or_default();
                    let trimmed = content.trim();
                    let raw_label = detail.label.as_deref().unwrap_or("text");
                    let label = if raw_label == "text" && trimmed.starts_with('#') {
                        "title"
                    } else {
                        raw_label
                    };
                    let category = glm_label_to_layout_category(label)?;
                    // A markdown heading already carries its `#`; the title
                    // formatting adds its own marker.
                    let content = if label == "title" {
                        trimmed.trim_start_matches('#').trim()
                    } else {
                        content
                    };
                    let text = format_region_text(&category, content)?;
                    Some((detail.index.unwrap_or(position as i32), text))
                })
                .collect();
            ordered.sort_by_key(|(order, _)| *order);
            ordered
                .into_iter()
                .map(|(_, text)| text)
                .collect::<Vec<_>>()
                .join("\n\n")
        })
        .collect())
}

/// Recognizes pages `first_page..=last_page` of a PDF in ONE GLM-OCR request
/// and maps the answer to one text per page. The whole file goes up as is
/// (no page rendering); a window that is not the whole document is selected
/// with the API's page-range fields.
#[cfg_attr(feature = "paddle-ocr", allow(dead_code))]
pub(crate) async fn glm_recognize_pdf_pages(
    client: &glm_ocr::GlmOcrClient,
    pdf_bytes: &[u8],
    first_page: u32,
    last_page: u32,
) -> Result<Vec<String>, String> {
    let (response, expected) =
        glm_pdf_range_response(client, pdf_bytes, first_page, last_page).await?;
    glm_response_to_page_texts(&response, expected)
}

/// Reads pages `first_page..=last_page` of a PDF in ONE GLM-OCR request and
/// returns one output per page, with its own text and layout (see
/// [`glm_window_page_outputs`]): the shape a page read on its own produces.
pub(crate) async fn glm_recognize_pdf_window(
    client: &glm_ocr::GlmOcrClient,
    pdf_bytes: &[u8],
    first_page: u32,
    last_page: u32,
    method: &str,
) -> Result<Vec<Option<ProcessedOcrOutput>>, String> {
    let (response, expected) =
        glm_pdf_range_response(client, pdf_bytes, first_page, last_page).await?;
    glm_window_page_outputs(&response, expected, method)
}

/// Single-file GLM-OCR request with one scaled retry for oversized pages.
///
/// Sends `pdf_bytes` as-is first. If the provider rejects it with HTTP 400
/// business code 1214 (page image too large), asks [`pdf::scaled_glm_page`]
/// for a proportionally scaled copy and, when it returns one, submits that
/// copy once. Any other error, a missing scaled copy, or a retry failure
/// returns the ORIGINAL error; images, range requests, auth failures, and
/// over-limit files never retry.
async fn glm_pdf_single_file_response_with_1214_retry(
    client: &glm_ocr::GlmOcrClient,
    pdf_bytes: &[u8],
    payload: &str,
    range: Option<(u32, u32)>,
) -> Result<glm_ocr::GlmOcrResponse, String> {
    let original_error = match client.parse_file_pages(payload, range).await {
        Ok(response) => return Ok(response),
        Err(error) => error,
    };
    if range.is_some() {
        return Err(original_error);
    }
    if !pdf_bytes.starts_with(b"%PDF-") {
        return Err(original_error);
    }
    if pdf_bytes.len() > MAX_GLM_PDF_REQUEST_BYTES {
        return Err(original_error);
    }
    if !glm_ocr::is_glm_page_too_large_error(&original_error) {
        return Err(original_error);
    }
    let Some(scaled) = pdf::scaled_glm_page(pdf_bytes) else {
        return Err(original_error);
    };
    let scaled_payload = match encode_bytes_for_glm_ocr(&scaled) {
        Ok(payload) => payload,
        Err(_) => return Err(original_error),
    };
    match client.parse_file_pages(&scaled_payload, range).await {
        Ok(response) => Ok(response),
        Err(_) => Err(original_error),
    }
}

/// The GLM-OCR answer for pages `first_page..=last_page` of a PDF, and how
/// many pages it must hold. The whole file goes up as is (no page rendering);
/// a window that is not the whole document is selected with the API's
/// page-range fields.
async fn glm_pdf_range_response(
    client: &glm_ocr::GlmOcrClient,
    pdf_bytes: &[u8],
    first_page: u32,
    last_page: u32,
) -> Result<(GlmOcrResponse, usize), String> {
    if first_page == 0 || last_page < first_page {
        return Err(format!(
            "provider_error: invalid GLM-OCR page range {first_page}-{last_page}"
        ));
    }
    let expected = (last_page - first_page + 1) as usize;
    if expected > MAX_GLM_PDF_PAGE_COUNT {
        return Err(format!(
            "provider_error: a GLM-OCR request carries at most {MAX_GLM_PDF_PAGE_COUNT} pages; asked for {expected}"
        ));
    }
    if pdf_bytes.len() > MAX_GLM_PDF_REQUEST_BYTES {
        return Err("provider_error: PDF is over the GLM-OCR 50 MB request limit".to_string());
    }
    let total_pages = lopdf::Document::load_mem(pdf_bytes)
        .map(|document| document.get_pages().len())
        .map_err(|error| format!("provider_error: cannot count PDF pages: {error}"))?;
    let range = if first_page == 1 && last_page as usize == total_pages {
        None
    } else {
        Some((first_page, last_page))
    };
    let payload = encode_bytes_for_glm_ocr(pdf_bytes)?;
    let response =
        glm_pdf_single_file_response_with_1214_retry(client, pdf_bytes, &payload, range).await?;
    Ok((response, expected))
}

#[cfg(any(feature = "paddle-ocr", test))]
fn is_glm_pdf_page_asset_candidate(bytes: &[u8]) -> bool {
    bytes.starts_with(b"%PDF-")
}

#[cfg(any(feature = "paddle-ocr", test))]
fn initialize_pdfium_for_pdf<F>(bytes: &[u8], initialize: F) -> bool
where
    F: FnOnce(),
{
    if !is_glm_pdf_page_asset_candidate(bytes) {
        return false;
    }
    initialize();
    true
}

#[cfg(any(feature = "paddle-ocr", test))]
fn detect_image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    crate::image_orient::decode_oriented_bytes(bytes)
        .map(|img| (img.width(), img.height()))
        .ok()
}

#[cfg(feature = "paddle-ocr")]
fn rescale_paddlevl_bbox(bbox: &mut paddle_vl_types::PaddleVlBbox, scale_x: f64, scale_y: f64) {
    bbox.x = ((bbox.x as f64) * scale_x).round() as i32;
    bbox.y = ((bbox.y as f64) * scale_y).round() as i32;
    bbox.width = ((bbox.width as f64) * scale_x).round() as i32;
    bbox.height = ((bbox.height as f64) * scale_y).round() as i32;
}

#[cfg(feature = "paddle-ocr")]
fn rescale_paddlevl_output_to_dimensions(
    output: &mut PaddleVlOutput,
    target_width: u32,
    target_height: u32,
) {
    if output.image_width == 0 || output.image_height == 0 {
        return;
    }

    if output.image_width == target_width && output.image_height == target_height {
        return;
    }

    let scale_x = target_width as f64 / output.image_width as f64;
    let scale_y = target_height as f64 / output.image_height as f64;

    for region in &mut output.regions {
        rescale_paddlevl_bbox(&mut region.bbox, scale_x, scale_y);
    }

    for block in &mut output.blocks {
        rescale_paddlevl_bbox(&mut block.bbox, scale_x, scale_y);
    }

    output.image_width = target_width;
    output.image_height = target_height;
}

// ── Job ─────────────────────────────────────────────────────────────────────

/// A single OCR work unit owned by the durable batch queue. The queue's OCR
/// executor resolves the engine, computes it, checkpoints the output, and
/// publishes extraction/layout rows atomically with the task receipt.
#[cfg_attr(not(feature = "paddle-ocr"), allow(dead_code))]
pub struct OcrJob {
    pub asset_id: String,
    pub asset_type: String, // "pdf" | "image"
    pub mode: OcrMode,
    /// Run the engine even when the PDF already has a usable text layer.
    pub include_native: bool,
}

/// OCR processing mode.
///
/// - `Light`: Plain lightweight PaddleOCR only — no layout detection, no Python subprocess.
/// - `High`: PaddleOCR-VL Python subprocess only. Slower but layout-aware extraction.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum OcrMode {
    #[default]
    Light, // Plain lightweight PaddleOCR
    // Lite reaches OcrMode through native Tiny; only Pro builds OCRH requests.
    #[cfg_attr(not(feature = "paddle-ocr"), allow(dead_code))]
    High, // PaddleOCR-VL only
}

// ── Model directory resolution ──────────────────────────────────────────────

/// Resolve the PaddleOCR model directory, in order: the hydrated managed
/// runtime, the installed app's resource directory (every installer bundles
/// `resources/models/ocr`, so the light OCR works without the AI runtime),
/// and `CARGO_MANIFEST_DIR` for dev builds.
#[cfg(feature = "paddle-ocr")]
pub(crate) fn resolve_paddle_model_dir(app_handle: &AppHandle) -> std::path::PathBuf {
    let runtime_root = managed_runtime_root_for_ocr(app_handle).ok().flatten();
    installed_paddle_model_dir(app_handle, runtime_root.as_deref())
}

#[cfg(feature = "paddle-ocr")]
fn installed_paddle_model_dir(
    app_handle: &AppHandle,
    runtime_root: Option<&std::path::Path>,
) -> std::path::PathBuf {
    use tauri::Manager;
    let resource_dir = app_handle.path().resource_dir().ok();
    resolve_paddle_model_dir_from_roots(
        runtime_root,
        resource_dir.as_deref(),
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")),
    )
}

/// The profile `ocr:light` runs in Pro: always v5 Latin. PP-OCRv6 Tiny only
/// runs inside the shared engine (`shared_engine`), under its own contract.
#[cfg(feature = "paddle-ocr")]
pub(crate) fn desired_light_profile(_db_path: &std::path::Path) -> paddle::RecProfile {
    paddle::RecProfile::V5Latin
}

/// Build the light OCR engine for `profile`. The orientation model always
/// comes from the bundled OCR model directory.
#[cfg(feature = "paddle-ocr")]
pub(crate) fn build_light_provider(
    app_handle: &AppHandle,
    db_path: &std::path::Path,
    profile: paddle::RecProfile,
) -> Result<paddle::PaddleOcrProvider, String> {
    light_provider_from_dir(resolve_paddle_model_dir(app_handle), db_path, profile)
}

#[cfg(any(feature = "paddle-ocr", test))]
fn light_provider_from_dir(
    model_dir: std::path::PathBuf,
    db_path: &std::path::Path,
    profile: paddle::RecProfile,
) -> Result<paddle::PaddleOcrProvider, String> {
    let rec_dir = match profile {
        paddle::RecProfile::V5Latin => model_dir.clone(),
        paddle::RecProfile::V6Tiny => ppocr_v6_local::models_dir(db_path),
    };
    log::info!(target: "OCR", "OCRL profile {}: {}", profile.id(), rec_dir.display());
    paddle::PaddleOcrProvider::with_profile(profile, &rec_dir, model_dir)
}

#[cfg(feature = "paddle-ocr")]
fn resolve_paddle_model_dir_from_roots(
    managed_root: Option<&std::path::Path>,
    resource_dir: Option<&std::path::Path>,
    manifest_dir: &std::path::Path,
) -> std::path::PathBuf {
    if let Some(root) = managed_root {
        let managed = managed_resource_path(root, "models/ocr");
        if managed.exists() {
            return managed;
        }
    }

    if let Some(resource_dir) = resource_dir {
        let bundled = resource_dir.join("resources").join("models").join("ocr");
        if bundled.exists() {
            return bundled;
        }
    }

    let dev_path = manifest_dir.join("resources").join("models").join("ocr");
    if dev_path.exists() {
        return dev_path;
    }

    std::path::PathBuf::from("resources/models/ocr")
}

// ── Persistence ─────────────────────────────────────────────────────────────

/// Upsert an extraction row for the given asset_id without touching OCRC
/// state. Transaction callers that need deterministic invalidation ordering
/// (extraction, layout, then OCRC clear) use this row helper directly and
/// call [`crate::llm::ocr_correction::clear_asset_state`] afterwards.
///
/// Uses SQLite `ON CONFLICT(asset_id) DO UPDATE` semantics.
///
/// `source` is the file the text was read from. It replaces whatever stamp the
/// row had: `None` (origin unknown) writes `NULL`, so new text never keeps the
/// stamp of the text it replaces.
pub(crate) fn save_extraction_row(
    conn: &rusqlite::Connection,
    asset_id: &str,
    text_content: &str,
    method: &str,
    source: Option<&SourceStamp>,
) -> Result<(), String> {
    // Deterministic id: one extraction per asset (UNIQUE index on
    // extractions.asset_id), so derive the id from asset_id to converge
    // duplicates across devices. The UPSERT keyed by `asset_id` re-asserts
    // `id = excluded.id` so the row stays on the deterministic id, and it
    // fires only an UPDATE (no DELETE+INSERT tombstone in sync_oplog).
    let id = format!("ext-{asset_id}");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    let (source_path, source_sha256) = crate::derived_source::stamp_columns(source);
    conn.execute(
        "INSERT INTO extractions(id, asset_id, text_content, method, confidence, created_at,
                                 source_path, source_sha256, edited_by_hand_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL)
         ON CONFLICT(asset_id) DO UPDATE SET
           id = excluded.id,
           text_content = excluded.text_content,
           method = excluded.method,
           confidence = excluded.confidence,
           created_at = excluded.created_at,
           source_path = excluded.source_path,
           source_sha256 = excluded.source_sha256,
           edited_by_hand_at = NULL",
        rusqlite::params![
            id,
            asset_id,
            text_content,
            method,
            None::<f64>,
            now,
            source_path,
            source_sha256
        ],
    )
    .map_err(|e| format!("Failed to upsert extraction: {e}"))?;

    Ok(())
}

/// Upsert an extraction row and immediately invalidate prior OCRC state.
/// Production transactions use [`save_extraction_row`] so the layout write
/// lands before OCRC invalidation; this convenience wrapper remains for tests
/// that exercise the extraction+invalidation pair in isolation.
#[cfg(test)]
fn save_extraction(
    conn: &rusqlite::Connection,
    asset_id: &str,
    text_content: &str,
    method: &str,
) -> Result<(), String> {
    save_extraction_row(conn, asset_id, text_content, method, None)?;
    crate::llm::ocr_correction::clear_asset_state(conn, asset_id)?;

    Ok(())
}

/// Upserts one layout row from pre-serialized region/block JSON. The queue's
/// commit path publishes through here so canonical rows and the task receipt
/// share one transaction.
///
/// `source` is the file the layout was computed from; like the extraction's,
/// it always replaces the stamp of the row, with `NULL` when it is `None`.
// One argument per column of the row; grouping them would only move the list.
#[allow(clippy::too_many_arguments)]
pub(crate) fn save_layout_rows(
    conn: &rusqlite::Connection,
    asset_id: &str,
    regions_json: &str,
    blocks_json: &str,
    model: &str,
    image_width: u32,
    image_height: u32,
    source: Option<&SourceStamp>,
) -> Result<(), String> {
    let (source_path, source_sha256) = crate::derived_source::stamp_columns(source);
    conn.execute(
        "INSERT INTO layouts(id, asset_id, regions, blocks, model, image_width, image_height, created_at,
                             source_path, source_sha256)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(asset_id) DO UPDATE SET
           id = excluded.id,
           regions = excluded.regions,
           blocks = excluded.blocks,
           model = excluded.model,
           image_width = excluded.image_width,
           image_height = excluded.image_height,
           created_at = excluded.created_at,
           source_path = excluded.source_path,
           source_sha256 = excluded.source_sha256",
        rusqlite::params![
            format!("lay-{asset_id}"),
            asset_id,
            regions_json,
            blocks_json,
            model,
            image_width,
            image_height,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0),
            source_path,
            source_sha256,
        ],
    )
    .map_err(|e| format!("Failed to upsert layout: {e}"))?;

    Ok(())
}
/// Serializes a layout payload into its stored region/block JSON pair. The
/// queue checkpoints the opaque strings (never Pro-only types) and publishes
/// them back through [`save_layout_rows`] inside the commit transaction.
pub(crate) fn serialize_layout_payload(
    layout: &LayoutPersistencePayload,
) -> Result<(String, String), String> {
    let regions_json = serde_json::to_string(&layout.regions)
        .map_err(|e| format!("Failed to serialize layout regions: {e}"))?;
    let blocks_json = serde_json::to_string(&layout.blocks)
        .map_err(|e| format!("Failed to serialize layout blocks: {e}"))?;
    Ok((regions_json, blocks_json))
}

pub(crate) fn delete_layout(conn: &rusqlite::Connection, asset_id: &str) -> Result<(), String> {
    conn.execute(
        "DELETE FROM layouts WHERE asset_id = ?1",
        rusqlite::params![asset_id],
    )
    .map_err(|e| format!("Failed to delete stale layout: {e}"))?;
    Ok(())
}

/// The latest extraction of an asset, if it has one.
fn latest_extraction_id(conn: &rusqlite::Connection, asset_id: &str) -> Option<String> {
    conn.query_row(
        "SELECT id FROM extractions WHERE asset_id = ?1 ORDER BY created_at DESC LIMIT 1",
        [asset_id],
        |row| row.get(0),
    )
    .ok()
}

/// Update only the text_content of the latest extraction for an asset.
/// Preserves id, created_at, method, and confidence, and marks the text as
/// edited by hand. The file stamp remains valid because the correction is still
/// text of that file. Returns `Ok(())` when no extraction exists (no-op).
fn update_extraction_text(
    conn: &rusqlite::Connection,
    asset_id: &str,
    text_content: &str,
) -> Result<(), String> {
    let Some(id) = latest_extraction_id(conn, asset_id) else {
        return Ok(()); // no extraction exists — no-op
    };
    conn.execute(
        "UPDATE extractions
         SET text_content = ?1, edited_by_hand_at = strftime('%s', 'now') * 1000
         WHERE id = ?2",
        rusqlite::params![text_content, id],
    )
    .map_err(|e| format!("Failed to update extraction text: {e}"))?;
    Ok(())
}

/// [`update_extraction_text`] for text that was read again from a file: the
/// row takes the stamp of that read (`NULL` twice when `source` is `None`)
/// instead of keeping the one it had.
fn replace_extraction_text(
    conn: &rusqlite::Connection,
    asset_id: &str,
    text_content: &str,
    source: Option<&SourceStamp>,
) -> Result<(), String> {
    let Some(id) = latest_extraction_id(conn, asset_id) else {
        return Ok(()); // no extraction exists — no-op
    };
    let (source_path, source_sha256) = crate::derived_source::stamp_columns(source);
    conn.execute(
        "UPDATE extractions
         SET text_content = ?1, source_path = ?2, source_sha256 = ?3, edited_by_hand_at = NULL
         WHERE id = ?4",
        rusqlite::params![text_content, source_path, source_sha256, id],
    )
    .map_err(|e| format!("Failed to update extraction text: {e}"))?;
    Ok(())
}

// ── Layout-Aware Text Formatting ──────────────────────────────────────────

/// Format text based on the layout category of the region.
///
/// Returns `None` for categories that should be skipped (Figure, Header, Footer, Abandoned).
/// Returns `Some(formatted_text)` for categories that contribute to the output.
///
fn format_region_text(category: &LayoutCategory, text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }

    match category {
        LayoutCategory::Title => {
            let title = without_heading_mark(trimmed);
            (!title.is_empty()).then(|| format!("## {title}"))
        }
        LayoutCategory::PlainText => Some(trimmed.to_string()),
        LayoutCategory::Table => Some(format!("---\n{trimmed}\n---")),
        LayoutCategory::Figure => None, // Skip figures in text output
        LayoutCategory::Caption => Some(trimmed.to_string()),
        LayoutCategory::Footnote => Some(format!("Note: {trimmed}")),
        LayoutCategory::Header => None, // Skip headers (typically noise)
        LayoutCategory::Footer => None, // Skip footers (page numbers, etc.)
        LayoutCategory::Code => Some(format!("```\n{trimmed}\n```")),
        LayoutCategory::Reference => Some(trimmed.to_string()),
        LayoutCategory::Abandoned => None, // Skip abandoned content
    }
}

/// A title without the Markdown heading mark some engines already put on it.
/// Only a real mark goes: `#12 de octubre` is a title that starts with `#`.
fn without_heading_mark(title: &str) -> &str {
    let rest = title.trim_start_matches('#');
    let is_mark = title.len() - rest.len() <= 6 && (rest.is_empty() || rest.starts_with(' '));
    if is_mark {
        rest.trim()
    } else {
        title
    }
}

/// Maximum image dimension (longest side, in pixels) to feed into PaddleVL.
///
/// PaddleOCR-VL is a vision-language model that runs a VLM on the full image.
/// Inference time scales roughly with pixel count — on CPU, a 2200×2575 image
/// (5.67 MP) takes 15+ minutes, while a 1500×1756 image (2.63 MP) takes ~4 min.
///
/// We downscale images larger than this threshold (in either dimension) before
/// passing to PaddleVL. The aspect ratio is preserved. At 1000px longest side,
/// OCR accuracy on typical document images (scanned newspapers, book pages,
/// forms) may start to degrade for very small fonts — monitor results and
/// bump this up to 1500-2000 if needed.
#[cfg(feature = "paddle-ocr")]
const PADDLE_VL_MAX_DIMENSION: u32 = 1000;

/// Maximum total pixel count before triggering downscale.
///
/// Belt-and-suspenders check alongside PADDLE_VL_MAX_DIMENSION. Consistent with
/// MAX_DIMENSION=1000: a 1000×1000 square image is exactly at the limit.
/// Anything larger by area (e.g. 1100×1100 = 1.21 MP) triggers downscale.
/// We trigger downscale if EITHER condition is met.
#[cfg(feature = "paddle-ocr")]
const PADDLE_VL_MAX_PIXELS: u32 = 1_000_000; // 1 megapixel

/// Downscale an image if it exceeds PaddleVL's comfort zone.
///
/// Returns the (possibly reduced) image bytes as PNG. If no downscale is
/// needed (image fits comfortably within PADDLE_VL_MAX_DIMENSION and
/// PADDLE_VL_MAX_PIXELS), returns the original bytes verbatim.
///
/// On decode or re-encode failure, returns the original bytes — we never
/// want to block OCR because of a resize issue.
#[cfg(feature = "paddle-ocr")]
fn maybe_downscale_for_paddlevl(bytes: &[u8]) -> Vec<u8> {
    let img = match image::load_from_memory(bytes) {
        Ok(img) => img,
        Err(e) => {
            log::warn!(
                target: "OCRH",
                "Could not decode image for downscale check: {e}. Using original bytes."
            );
            return bytes.to_vec();
        }
    };

    let (w, h) = (img.width(), img.height());
    let total_pixels = (w as u64) * (h as u64);
    let max_dim = w.max(h);

    let exceeds_dim = max_dim > PADDLE_VL_MAX_DIMENSION;
    let exceeds_pixels = total_pixels > PADDLE_VL_MAX_PIXELS as u64;

    if !exceeds_dim && !exceeds_pixels {
        log::info!(
            target: "OCRH",
            "Image size {}x{} ({:.2} MP) OK, no downscale needed",
            w,
            h,
            total_pixels as f64 / 1_000_000.0
        );
        return bytes.to_vec();
    }

    // Compute target size: scale the longest side down to PADDLE_VL_MAX_DIMENSION
    // while preserving aspect ratio. This also addresses the PADDLE_VL_MAX_PIXELS
    // case because reducing the longest side also reduces total pixels.
    let scale = PADDLE_VL_MAX_DIMENSION as f32 / max_dim as f32;
    let new_w = ((w as f32) * scale).round().max(1.0) as u32;
    let new_h = ((h as f32) * scale).round().max(1.0) as u32;

    log::info!(
        target: "OCRH",
        "Downscaling {}x{} ({:.2} MP) → {}x{} ({:.2} MP) for PaddleVL",
        w,
        h,
        total_pixels as f64 / 1_000_000.0,
        new_w,
        new_h,
        (new_w as u64 * new_h as u64) as f64 / 1_000_000.0
    );

    // Triangle filter = good balance of quality vs speed for document images
    let resized = img.resize_exact(new_w, new_h, image::imageops::FilterType::Triangle);

    // Re-encode as PNG (lossless, preserves text sharpness)
    let mut out = Vec::with_capacity(bytes.len() / 2);
    if let Err(e) = resized.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png) {
        log::warn!(target: "OCRH", "Re-encode failed: {e}. Using original bytes.");
        return bytes.to_vec();
    }

    out
}

/// Decide whether the layout detection result is trustworthy, or whether we
/// should bypass per-region OCR and use the provider directly on the full image.
///
/// Heuristics (any triggers bypass):
///   1. Zero regions detected — nothing to work with
///   2. Only 1 region detected — layout model likely failed to segment the page;
///      a single "region" spanning most of the image is basically "OCR the whole
///      thing" anyway, but per-region cropping often loses text at the edges.
///   3. A single region covers > 60% of the image area — the layout model treated
///      the whole page as one block, which means we lose nothing by bypassing it
///      and OCR'ing the full image directly (and we gain the provider's internal
///      post-processing that we'd otherwise miss).
///
/// When bypassed, the caller falls through to `provider.recognize(full_image)`
/// which typically produces much better results on newspaper clippings, forms,
/// and other documents where PP-DocLayout-L gives sparse/wrong regions.
///
// Paddle-OCR layout path only; unit tests exercise it in every build.
#[cfg_attr(not(feature = "paddle-ocr"), allow(dead_code))]
fn should_bypass_layout(
    regions: &[provider::LayoutRegion],
    image_width: u32,
    image_height: u32,
) -> bool {
    if regions.len() < 2 {
        if regions.is_empty() {
            log::info!(target: "OCRL", "Bypassing layout: 0 regions detected");
        } else {
            log::info!(
                target: "OCRL",
                "Bypassing layout: only 1 region detected (insufficient segmentation)"
            );
        }
        return true;
    }

    // Check if any single region dominates the image (> 60% of total area)
    let total_area = (image_width as u64) * (image_height as u64);
    if total_area == 0 {
        return false;
    }
    for region in regions {
        let region_area = (region.bbox.width as u64) * (region.bbox.height as u64);
        let ratio = (region_area as f64) / (total_area as f64);
        if ratio > 0.60 {
            log::info!(
                target: "OCRL",
                "Bypassing layout: region {:?} covers {:.1}% of the image (>60% threshold)",
                region.label,
                ratio * 100.0
            );
            return true;
        }
    }

    false
}

/// Crops a layout-detected region from the image with a fixed 5px margin
/// on all sides (top, bottom, left, right).
///
/// The layout model (PP-DocLayout-L) produces tight bounding boxes that
/// closely match text boundaries, so minimal margin is needed.
///
/// Clamps to image bounds. Returns `None` if the cropped region is too small
/// (< 10px on either axis) — anything smaller cannot produce useful OCR.
///
// Paddle-OCR layout path only; unit tests exercise it in every build.
#[cfg_attr(not(feature = "paddle-ocr"), allow(dead_code))]
fn crop_region(
    image: &image::DynamicImage,
    bbox: &provider::BoundingBox,
) -> Option<image::DynamicImage> {
    let (img_w, img_h) = (image.width() as i32, image.height() as i32);
    const MARGIN: i32 = 5;

    let x1 = (bbox.x - MARGIN).max(0);
    let y1 = (bbox.y - MARGIN).max(0);
    let x2 = (bbox.x + bbox.width as i32 + MARGIN).min(img_w);
    let y2 = (bbox.y + bbox.height as i32 + MARGIN).min(img_h);

    let crop_w = (x2 - x1) as u32;
    let crop_h = (y2 - y1) as u32;

    // Skip regions that are too small — cannot produce useful OCR.
    if crop_w < 10 || crop_h < 10 {
        log::info!(target: "ocr", "Skipping region too small: {crop_w}x{crop_h} at ({x1},{y1})");
        return None;
    }

    Some(image.crop_imm(x1 as u32, y1 as u32, crop_w, crop_h))
}

// ── Job Processing ──────────────────────────────────────────────────────────

/// Process a single OCR job using any OcrProvider.
///
/// Returns OCR text plus optional layout persistence payload.
///
/// The `paddle_vl_engine` drives layout in both modes: High runs PaddleOCR-VL
/// on it, Light runs the layout-only script through it and recognizes each
/// box with the lightweight provider.
///
/// `file_bytes` is what the caller read for this job, already through the
/// single ingress (`image_orient::upright_asset_bytes`): an image is upright
/// and carries no orientation tag. The file is not read again here, so the
/// engines consume exactly the bytes the caller stamped the result with.
#[cfg(feature = "paddle-ocr")]
pub(crate) async fn process_job(
    provider: &Arc<dyn OcrProvider>,
    conn: &rusqlite::Connection,
    job: &OcrJob,
    file_bytes: &[u8],
    app_handle: &AppHandle,
    paddle_vl_engine: Option<&PaddleVlEngine>,
) -> Result<ProcessedOcrOutput, String> {
    let asset_id = job.asset_id.clone();

    // Stage 1 — reading file (25 %)
    emit_progress(app_handle, &asset_id, 25, "reading");

    match job.asset_type.as_str() {
        "pdf" => {
            process_pdf(
                provider,
                conn,
                file_bytes,
                &asset_id,
                app_handle,
                paddle_vl_engine,
                &job.mode,
                job.include_native,
            )
            .await
        }
        _ => {
            process_image(
                provider,
                conn,
                file_bytes,
                &asset_id,
                app_handle,
                paddle_vl_engine,
                &job.mode,
            )
            .await
        }
    }
}

/// PDF pipeline: try native text first, fall back to page-by-page OCR.
///
/// For text-based PDFs, the native text layer is extracted and quality-checked.
/// If it's insufficient (scanned PDFs, images), every page is rendered and OCR'd,
/// then the results are concatenated with page separators.
#[cfg(feature = "paddle-ocr")]
#[allow(clippy::too_many_arguments)]
async fn process_pdf(
    provider: &Arc<dyn OcrProvider>,
    conn: &rusqlite::Connection,
    bytes: &[u8],
    asset_id: &str,
    app_handle: &AppHandle,
    paddle_vl_engine: Option<&PaddleVlEngine>,
    mode: &OcrMode,
    include_native: bool,
) -> Result<ProcessedOcrOutput, String> {
    if mode == &OcrMode::High {
        let ocrh_mode = get_ocrh_mode(conn);
        let glm_ocr_api_key = get_glm_ocr_api_key(conn);
        match ocrh_mode.as_str() {
            OCRH_MODE_GLM_OCR => {
                return process_with_glm_ocr_provider(
                    bytes,
                    asset_id,
                    app_handle,
                    &glm_ocr_api_key,
                    "pdf_glm_ocr",
                )
                .await;
            }
            OCRH_MODE_AUTO if !glm_ocr_api_key.is_empty() => {
                match process_with_glm_ocr_provider(
                    bytes,
                    asset_id,
                    app_handle,
                    &glm_ocr_api_key,
                    "pdf_glm_ocr",
                )
                .await
                {
                    Ok(result) => return Ok(result),
                    Err(error) => {
                        log::warn!(target: "OCRH", "GLM-OCR failed in auto mode for {asset_id}, falling back to local OCRH: {error}");
                    }
                }
            }
            _ => {}
        }
    }

    // Stage 2 — extracting native text (50 %)
    emit_progress(app_handle, asset_id, 50, "extracting_native");

    let bytes_owned = bytes.to_vec();
    let native_text = if include_native {
        // The request asked for the engine's reading, not the text layer (#250).
        Err("native text excluded by the request".to_string())
    } else {
        tokio::task::spawn_blocking(move || extract_pdf_text(&bytes_owned))
            .await
            .map_err(|e| format!("PDF extraction task panicked: {e}"))?
    };

    match native_text {
        Ok(text) if is_quality_text(&text) => {
            emit_progress(app_handle, asset_id, 100, "done");
            Ok(ProcessedOcrOutput {
                ocr: provider::OcrOutput {
                    text: text.clone(),
                    regions: vec![provider::OcrRegion {
                        text,
                        confidence: 0.0,
                        bbox: None,
                        column: None,
                    }],
                    method: "native".to_string(),
                },
                layout: None,
                degradation_reason: None,
            })
        }
        _ => {
            // Native text failed quality check — render ALL pages and OCR them.
            log::warn!(
                target: "pdf",
                "Native text failed quality check, falling back to multi-page PDF→image→OCR"
            );

            initialize_pdfium_for_pdf(bytes, || init_pdfium_path(app_handle));

            // Get page count in a blocking task (pdfium interaction)
            let pdf_bytes_for_count = bytes.to_vec();
            let page_count =
                tokio::task::spawn_blocking(move || pdf_page_count(&pdf_bytes_for_count))
                    .await
                    .map_err(|e| format!("PDF page count task panicked: {e}"))?
                    .map_err(|e| format!("Failed to get PDF page count: {e}"))?;

            log::info!(target: "pdf", "Processing {page_count} page(s) via OCR fallback");

            let mut all_text = String::new();
            let mut all_regions: Vec<provider::OcrRegion> = Vec::new();
            let mut layout_payload: Option<LayoutPersistencePayload> = None;
            let mut method_suffix = String::new();

            for page_idx in 0..page_count {
                // Progress: 60% base + (page_idx / page_count) * 35% range
                let pct = 60 + ((page_idx as u8 * 35) / page_count.max(1) as u8);
                emit_progress(
                    app_handle,
                    asset_id,
                    pct.min(95),
                    &format!("ocr_page_{}", page_idx + 1),
                );

                // Render this page. Local GLM-OCR reads small print at full
                // resolution; the 10 MB shrink loop in the default render
                // only costs accuracy there (remote GLM-OCR still needs it).
                let full_res = paddle_vl_engine
                    .as_ref()
                    .is_some_and(|engine| engine.uses_glm_local());
                let pdf_bytes_for_render = bytes.to_vec();
                let page_image = tokio::task::spawn_blocking(move || {
                    if full_res {
                        pdf::render_pdf_page_to_image_full_res(&pdf_bytes_for_render, page_idx)
                    } else {
                        pdf::render_pdf_page_to_image(&pdf_bytes_for_render, page_idx)
                    }
                })
                .await
                .map_err(|e| format!("PDF render task panicked: {e}"))?
                .map_err(|e| format!("PDF page {} rendering failed: {e}", page_idx + 1))?;

                // OCR this page — mode-aware pipeline
                let provider_clone = Arc::clone(provider);
                let engine_clone = paddle_vl_engine.cloned();
                let mode_clone = mode.clone();
                let original_page_dimensions = detect_image_dimensions(&page_image);
                let app_handle_for_page = app_handle.clone();

                let output = tokio::task::spawn_blocking(move || {
                    match mode_clone {
                        OcrMode::Light => {
                            // Light mode with layout: PP-DocLayoutV3 boxes, one
                            // lightweight PaddleOCR pass per segment. Falls back
                            // to the full-page heuristic when layout is missing.
                            let (page_image, turn) = upright_page(provider_clone.as_ref(), page_image);
                            if let Some(ref engine) = engine_clone {
                                match recognize_image_with_layout(
                                    &provider_clone,
                                    &page_image,
                                    engine,
                                ) {
                                    Ok((ocr, mut vl_output)) => {
                                        vl_output.undo_turn(turn);
                                        Ok((ocr, Some(vl_output)))
                                    }
                                    Err(error) => {
                                        log::warn!(target: "OCRH", "Layout unavailable for OCRL PDF page {}: {error}; using full-page heuristic", page_idx + 1);
                                        provider_clone
                                            .recognize(&page_image)
                                            .map(|output| (output, None))
                                            .map_err(|e| format!("OCR page {} failed: {e}", page_idx + 1))
                                    }
                                }
                            } else {
                                provider_clone
                                    .recognize(&page_image)
                                    .map(|output| (output, None))
                                    .map_err(|e| format!("OCR page {} failed: {e}", page_idx + 1))
                            }
                        }
                        OcrMode::High => {
                            // High mode: try PaddleVL, fall back to lightweight PaddleOCR
                            if let Some(engine) = engine_clone {
                                let engine_name = engine.backend_kind().label();
                                // Downscale large PDF page renders before PaddleVL (same reason as images)
                                let vl_bytes = if engine.uses_glm_local() {
                                    page_image.clone()
                                } else {
                                    maybe_downscale_for_paddlevl(&page_image)
                                };

                                let temp_path = std::env::temp_dir().join(format!(
                                    "entropia_paddlevl_pdf_{}_{}.png",
                                    page_idx,
                                    uuid::Uuid::new_v4()
                                ));

                                if let Err(e) = std::fs::write(&temp_path, &vl_bytes) {
                                     log::warn!(target: "OCRH", "Failed to write temp file for PaddleVL on PDF page {}: {e}. Falling back to PaddleOCR light.", page_idx + 1);
                                     return provider_clone
                                         .recognize(&page_image)
                                         .map(|output| (output, None))
                                         .map_err(|e| format!("OCR page {} failed: {e}", page_idx + 1));
                                 }

                                let temp_path_str = match temp_path.to_str() {
                                    Some(s) => s.to_string(),
                                    None => {
                                         log::warn!(target: "OCRH", "Invalid temp path for PaddleVL on PDF page {}. Falling back.", page_idx + 1);
                                         return provider_clone
                                             .recognize(&page_image)
                                             .map(|output| (output, None))
                                             .map_err(|e| format!("OCR page {} failed: {e}", page_idx + 1));
                                     }
                                 };

                                let vl_result = engine.detect(&temp_path_str);
                                let _ = std::fs::remove_file(&temp_path);

                                match vl_result {
                                    Ok(mut vl_result) => {
                                        if let Some((original_width, original_height)) = original_page_dimensions {
                                            rescale_paddlevl_output_to_dimensions(
                                                &mut vl_result,
                                                original_width,
                                                original_height,
                                            );
                                        }
                                        Ok((
                                            ocr_output_from_paddlevl(&vl_result),
                                            Some(vl_result),
                                        ))
                                    }
                                    Err(e) => {
                                        crate::app_logs::warn(
                                            &app_handle_for_page,
                                            "OCRH",
                                            format!(
                                                "{engine_name} falló/agotó timeout en PDF página {}; usando PaddleOCR liviano: {e}",
                                                page_idx + 1
                                            ),
                                        );
                                        provider_clone
                                            .recognize(&page_image)
                                            .map(|output| (output, None))
                                            .map_err(|e| format!("OCR page {} failed: {e}", page_idx + 1))
                                    }
                                }
                            } else {
                                crate::app_logs::warn(
                                    &app_handle_for_page,
                                    "OCRH",
                                    format!(
                                        "OCRH local no disponible en PDF página {}; usando PaddleOCR liviano",
                                        page_idx + 1
                                    ),
                                );
                                provider_clone
                                    .recognize(&page_image)
                                    .map(|output| (output, None))
                                    .map_err(|e| format!("OCR page {} failed: {e}", page_idx + 1))
                            }
                        }
                    }
                })
                .await
                .map_err(|e| format!("OCR page {} task panicked: {e}", page_idx + 1))??;

                // Track method for reporting
                let (output, page_layout) = output;

                if let Some(vl_output) = page_layout {
                    let page_num = u32::try_from(page_idx + 1).map_err(|_| {
                        format!("PDF page index {} does not fit into u32", page_idx + 1)
                    })?;
                    if let Some(layout) = layout_payload.as_mut() {
                        layout.push_page(page_num, &vl_output);
                    } else {
                        layout_payload =
                            Some(LayoutPersistencePayload::from_page(page_num, &vl_output));
                    }
                }

                if method_suffix.is_empty() {
                    method_suffix = format!("pdf_{}", output.method);
                }

                // Accumulate results with page separators
                if !all_text.is_empty() {
                    all_text.push_str("\n\n---\n\n"); // Page separator
                }
                all_text.push_str(&output.text);
                all_regions.extend(output.regions);
            }

            let method = if !all_text.is_empty() {
                method_suffix
            } else {
                "pdf_unknown".to_string()
            };

            emit_progress(app_handle, asset_id, 100, "done");
            Ok(ProcessedOcrOutput {
                ocr: provider::OcrOutput {
                    text: all_text,
                    regions: all_regions,
                    method,
                },
                layout: layout_payload,
                degradation_reason: None,
            })
        }
    }
}

/// Image pipeline: mode-aware OCR with progressive fallback.
///
/// **Light mode** (OCRL): PP-DocLayoutV3 boxes, one lightweight PaddleOCR pass
/// per segment, assembled in reading order; falls back to the full-image
/// heuristic when layout is unavailable.
///
/// **High mode** (OCRH): PaddleVL Python subprocess with 900s timeout, then fallback to PaddleOCR.
#[cfg(feature = "paddle-ocr")]
async fn process_image(
    provider: &Arc<dyn OcrProvider>,
    conn: &rusqlite::Connection,
    bytes: &[u8],
    asset_id: &str,
    app_handle: &AppHandle,
    paddle_vl_engine: Option<&PaddleVlEngine>,
    mode: &OcrMode,
) -> Result<ProcessedOcrOutput, String> {
    match mode {
        OcrMode::Light => {
            process_image_light(provider, bytes, asset_id, app_handle, paddle_vl_engine).await
        }
        OcrMode::High => {
            process_image_high(
                provider,
                conn,
                bytes,
                asset_id,
                app_handle,
                paddle_vl_engine,
            )
            .await
        }
    }
}

/// Light mode with layout: PP-DocLayoutV3 boxes, one lightweight PaddleOCR
/// pass per segment, assembled in the model's reading order.
///
/// Falls back to the plain full-image heuristic when layout is unavailable
/// (no Python/PaddleX, model not cached) or untrustworthy — layout must
/// never break OCRL.
#[cfg(feature = "paddle-ocr")]
async fn process_image_light(
    provider: &Arc<dyn OcrProvider>,
    bytes: &[u8],
    asset_id: &str,
    app_handle: &AppHandle,
    paddle_vl_engine: Option<&PaddleVlEngine>,
) -> Result<ProcessedOcrOutput, String> {
    emit_progress(app_handle, asset_id, 50, "ocr_inference");

    let (upright, turn) = {
        let provider = Arc::clone(provider);
        let bytes = bytes.to_vec();
        tokio::task::spawn_blocking(move || upright_page(provider.as_ref(), bytes))
            .await
            .map_err(|e| format!("OCR orientation task panicked: {e}"))?
    };
    let bytes = upright.as_slice();

    if let Some(engine) = paddle_vl_engine {
        let engine = engine.clone();
        let provider_clone = Arc::clone(provider);
        let bytes_owned = bytes.to_vec();
        let asset = asset_id.to_string();
        let layout_outcome = tokio::task::spawn_blocking(move || {
            recognize_image_with_layout(&provider_clone, &bytes_owned, &engine)
        })
        .await
        .map_err(|e| format!("OCR layout task panicked: {e}"))?;
        match layout_outcome {
            Ok((ocr, mut vl_output)) => {
                vl_output.undo_turn(turn);
                log::info!(
                    target: "OCRH",
                    "OCRL layout: {} boxes for {asset}",
                    vl_output.blocks.len()
                );
                return Ok(ProcessedOcrOutput {
                    ocr,
                    layout: Some(LayoutPersistencePayload::from_page(1, &vl_output)),
                    degradation_reason: None,
                });
            }
            Err(error) => {
                log_layout_fallback(&format!("OCRL {asset}"), &error);
            }
        }
    }

    // Plain OCR fallback — no layout detection, just run the provider on the
    // full image. Fast and simple; reading order is heuristic.
    let provider_clone = Arc::clone(provider);
    let bytes_owned = bytes.to_vec();

    let mut output = tokio::task::spawn_blocking(move || provider_clone.recognize(&bytes_owned))
        .await
        .map_err(|e| format!("OCR task panicked: {e}"))?
        .map_err(|e| format!("OCR inference failed: {e}"))?;

    // Reorder regions by reading order (columns left-to-right, top-to-bottom)
    // This matches the algorithm in orden_lectura.py
    if output.regions.len() >= 2 && output.regions.iter().any(|r| r.bbox.is_some()) {
        // Decode image to get dimensions for reading order computation
        if let Ok(img) = image::load_from_memory(bytes) {
            let (img_w, img_h) = (img.width(), img.height());
            output.regions = reading_order::reorder_ocr_regions(&output.regions, img_w, img_h);
            // Rebuild text from reordered regions
            output.text = output
                .regions
                .iter()
                .map(|r| r.text.as_str())
                .collect::<Vec<_>>()
                .join("\n");
        }
        // If image decode fails, keep original order — don't fail OCR for this
    }

    // Dev-only: save debug visualization of detected OCR lines
    #[cfg(debug_assertions)]
    {
        if !output.regions.is_empty() {
            let method = output.method.clone();
            let regions_debug = output.regions.clone();
            let bytes_debug = bytes.to_vec();
            let aid = asset_id.to_string();
            // Best-effort — don't fail OCR if debug viz fails
            let _ = debug_viz::save_ocr_lines_debug(&bytes_debug, &regions_debug, &method, &aid);
        }
    }

    emit_progress(app_handle, asset_id, 100, "done");
    Ok(ProcessedOcrOutput {
        ocr: output,
        layout: None,
        degradation_reason: None,
    })
}

/// The `Err` of [`recognize_image_with_layout`] when the page has too few
/// boxes for layout to help: an expected outcome, not a failure.
#[cfg(feature = "paddle-ocr")]
const LAYOUT_TOO_SPARSE: &str = "Layout too sparse; falling back to full-image OCR";

/// Logs why a page fell back to full-image OCR: a sparse page is normal
/// (info), anything else is a real layout failure (warn).
#[cfg(feature = "paddle-ocr")]
fn log_layout_fallback(context: &str, error: &str) {
    if error == LAYOUT_TOO_SPARSE {
        log::info!(target: "OCRH", "Sparse page {context}: full-image OCR, no layout");
    } else {
        log::warn!(
            target: "OCRH",
            "Layout unavailable for {context}, using full-image heuristic: {error}"
        );
    }
}

/// The page brought upright, and the clockwise turn that did it. The layout
/// detector and the reader both need upright text, so this goes before either;
/// the page comes back untouched when it already stands or cannot be decoded.
#[cfg(feature = "paddle-ocr")]
fn upright_page(provider: &dyn OcrProvider, bytes: Vec<u8>) -> (Vec<u8>, i32) {
    let Ok(page) = image::load_from_memory(&bytes) else {
        return (bytes, 0);
    };
    let turn = provider.upright_turn(&page);
    if turn == 0 {
        return (bytes, 0);
    }
    let mut png = Vec::new();
    match paddle::rotate_image(&page, turn)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
    {
        Ok(()) => {
            log::info!(target: "OCR", "OCRL reads the page turned {turn} degrees clockwise");
            (png, turn)
        }
        Err(error) => {
            log::warn!(target: "OCR", "Could not turn the page upright: {error}");
            (bytes, 0)
        }
    }
}

/// Segment-by-segment light OCR: crop each PP-DocLayoutV3 box and read it
/// with the lightweight provider, assembling text in reading order.
///
/// Returns the provider output plus a PaddleVl-shaped payload for the shared
/// layout persistence path. Any failure is an `Err` for the caller to fall
/// back to full-image OCR.
#[cfg(feature = "paddle-ocr")]
fn recognize_image_with_layout(
    provider: &Arc<dyn OcrProvider>,
    bytes: &[u8],
    engine: &PaddleVlEngine,
) -> Result<(provider::OcrOutput, paddle_vl_types::PaddleVlOutput), String> {
    // Layout needs a file path: spill the bytes to a temp PNG.
    let temp_path =
        std::env::temp_dir().join(format!("entropia_layout_{}.png", uuid::Uuid::new_v4()));
    std::fs::write(&temp_path, bytes)
        .map_err(|e| format!("Failed to write temp file for layout: {e}"))?;
    let temp_str = temp_path
        .to_str()
        .ok_or_else(|| "Invalid temp path for layout".to_string())?
        .to_string();
    let layout = engine.detect_layout(&temp_str);
    let _ = std::fs::remove_file(&temp_path);
    let layout = layout?;

    let image = image::load_from_memory(bytes)
        .map_err(|e| format!("Could not decode image for layout OCR: {e}"))?;
    assemble_layout_output(provider, &image, &layout)
}

/// detection and its per-box recognitions.
///
/// Pure layout-to-text logic (no I/O, no subprocess): the unit-testable half
/// of [`recognize_image_with_layout`].
#[cfg(feature = "paddle-ocr")]
fn assemble_layout_output(
    provider: &Arc<dyn OcrProvider>,
    image: &image::DynamicImage,
    layout: &paddle_vl_types::LayoutV3Output,
) -> Result<(provider::OcrOutput, paddle_vl_types::PaddleVlOutput), String> {
    let (image_width, image_height) = (image.width(), image.height());
    let regions_for_check: Vec<provider::LayoutRegion> = layout
        .boxes
        .iter()
        .map(|b| provider::LayoutRegion {
            label: layout_category_from_name(&b.category),
            bbox: provider::BoundingBox {
                x: b.bbox.x,
                y: b.bbox.y,
                width: b.bbox.width.max(0) as u32,
                height: b.bbox.height.max(0) as u32,
            },
            confidence: b.confidence,
            order: b.order.max(0) as usize,
        })
        .collect();
    if should_bypass_layout(&regions_for_check, image_width, image_height) {
        return Err(LAYOUT_TOO_SPARSE.to_string());
    }

    let mut text_parts = Vec::new();
    let mut regions = Vec::new();
    let mut blocks = Vec::new();
    let mut vl_regions = Vec::new();
    // The script already emits reading order, but the contract does not
    // guarantee it: sort defensively so text and persisted layout agree.
    let mut boxes: Vec<paddle_vl_types::LayoutV3Box> = layout.boxes.clone();
    boxes.sort_by_key(|b| b.order);
    // Each entry carries the text already read for it, if any: only lines
    // added from the full-page pass have one.
    let mut ordered: Vec<(paddle_vl_types::LayoutV3Box, Option<String>)> =
        boxes.into_iter().map(|b| (b, None)).collect();
    let covered: Vec<paddle_vl_types::PaddleVlBbox> =
        ordered.iter().map(|(b, _)| b.bbox.clone()).collect();
    insert_uncovered_lines(
        provider.as_ref(),
        image,
        &mut ordered,
        &covered,
        |(b, _)| &b.bbox,
        |bbox, text, confidence| {
            (
                paddle_vl_types::LayoutV3Box {
                    label: "text".to_string(),
                    category: "plain_text".to_string(),
                    bbox,
                    confidence,
                    order: 0,
                },
                Some(text),
            )
        },
    );
    for (index, (b, known_text)) in ordered.iter().enumerate() {
        let category = layout_category_from_name(&b.category);
        let bbox = provider::BoundingBox {
            x: b.bbox.x,
            y: b.bbox.y,
            width: b.bbox.width.max(0) as u32,
            height: b.bbox.height.max(0) as u32,
        };
        let is_furniture = matches!(
            category,
            provider::LayoutCategory::Header | provider::LayoutCategory::Footer
        );
        // Figures, abandoned boxes and image headers or footers never reach
        // the OCR engine (an image header reads as noise), but they stay in
        // the persisted layout like the High path keeps them.
        let content = if let Some(text) = known_text {
            text.clone()
        } else if matches!(
            category,
            provider::LayoutCategory::Figure | provider::LayoutCategory::Abandoned
        ) || (is_furniture && b.label.ends_with("_image"))
        {
            String::new()
        } else {
            match crop_region(image, &bbox) {
                // The crop inherits the page's orientation: classifying it
                // again costs time and is unreliable on small crops.
                Some(crop) => provider
                    .recognize_no_ori(&crop)
                    .map(|o| o.text)
                    .unwrap_or_default(),
                None => String::new(),
            }
        };
        let content = content.trim().to_string();
        blocks.push(paddle_vl_types::PaddleVlBlock {
            label: b.label.clone(),
            content: content.clone(),
            bbox: b.bbox.clone(),
            // Renumbered so lines added between boxes keep text order.
            order: index as i32 + 1,
            group_id: 0,
        });
        vl_regions.push(paddle_vl_types::PaddleVlRegion {
            category: b.category.clone(),
            bbox: b.bbox.clone(),
            confidence: b.confidence,
        });
        // Headers and footers carry the journal name, date and page number:
        // metadata the RAG index needs, kept in the text like OCRH keeps it.
        // format_region_text drops them for the other OCR paths.
        let formatted = if is_furniture {
            (!content.is_empty()).then(|| content.clone())
        } else {
            format_region_text(&category, &content)
        };
        if let Some(formatted) = formatted {
            text_parts.push(formatted);
            regions.push(provider::OcrRegion {
                text: content,
                confidence: b.confidence,
                bbox: Some(bbox),
                column: None,
            });
        }
    }

    let text = text_parts.join("\n\n");
    Ok((
        provider::OcrOutput {
            text: text.clone(),
            regions,
            method: "paddle".to_string(),
        },
        paddle_vl_types::PaddleVlOutput {
            text,
            method: "paddle".to_string(),
            blocks,
            regions: vl_regions,
            image_width,
            image_height,
            actual_device: Some("cpu".to_string()),
        },
    ))
}

/// Whether a layout box already reads this detected line: its center falls
/// inside one.
fn line_is_covered(line: &provider::BoundingBox, boxes: &[paddle_vl_types::PaddleVlBbox]) -> bool {
    let x = line.x + line.width as i32 / 2;
    let y = line.y + line.height as i32 / 2;
    boxes
        .iter()
        .any(|b| x >= b.x && x <= b.x + b.width && y >= b.y && y <= b.y + b.height)
}

/// Share of the page width, at each side, where a detected line is taken for
/// a fragment the photo's edge cut off (usually from the facing page).
const SIDE_EDGE_FRACTION: f64 = 0.01;

/// Whether a detected line reaches into the left or right edge band.
fn touches_side_edge(line: &provider::BoundingBox, page_width: u32) -> bool {
    let margin = (f64::from(page_width) * SIDE_EDGE_FRACTION).ceil() as i32;
    line.x <= margin || line.x + line.width as i32 >= page_width as i32 - margin
}

/// Whether a line and a box overlap horizontally: they share a column.
fn shares_column(line: &provider::BoundingBox, b: &paddle_vl_types::PaddleVlBbox) -> bool {
    line.x.max(b.x) < (line.x + line.width as i32).min(b.x + b.width)
}

/// Adds to `ordered`, the boxes of a page in reading order, the lines the
/// full-page detector reads outside every `covered` box: the layout model can
/// leave a real line between its boxes, and OCR that only reads inside the
/// boxes would drop it. Lines that touch the page's left or right edge are
/// fragments and are not added.
///
/// Each added line goes before the first box of its column that starts below
/// it, or after the last box of its column. A line that shares no column
/// with any box goes before the first box that starts below it. Best effort:
/// if the full-page pass fails, the layout boxes stay as they are.
///
/// Both OCRL engines use it: `bbox_of` gives the box of an entry, `added`
/// builds the entry of a line from its box, text and confidence.
fn insert_uncovered_lines<T>(
    provider: &dyn provider::OcrProvider,
    image: &image::DynamicImage,
    ordered: &mut Vec<T>,
    covered: &[paddle_vl_types::PaddleVlBbox],
    bbox_of: impl Fn(&T) -> &paddle_vl_types::PaddleVlBbox,
    added: impl Fn(paddle_vl_types::PaddleVlBbox, String, f32) -> T,
) {
    let page_width = image.width();
    let uncovered = |line: &provider::BoundingBox| {
        !line_is_covered(line, covered) && !touches_side_edge(line, page_width)
    };
    let lines = match provider.read_lines_where(image, &uncovered) {
        Ok(lines) => lines,
        Err(error) => {
            log::warn!(target: "OCRL", "Full-page pass for uncovered lines failed: {error}");
            return;
        }
    };
    for line in lines {
        let Some(bbox) = line.bbox else { continue };
        if line.text.trim().is_empty() {
            continue;
        }
        log::info!(target: "OCRL", "Keeping a line outside every layout box at y={}", bbox.y);
        let position = ordered
            .iter()
            .position(|b| shares_column(&bbox, bbox_of(b)) && bbox_of(b).y > bbox.y)
            .or_else(|| {
                ordered
                    .iter()
                    .rposition(|b| shares_column(&bbox, bbox_of(b)))
                    .map(|last| last + 1)
            })
            .or_else(|| ordered.iter().position(|b| bbox_of(b).y > bbox.y))
            .unwrap_or(ordered.len());
        let page_bbox = paddle_vl_types::PaddleVlBbox {
            x: bbox.x,
            y: bbox.y,
            width: bbox.width as i32,
            height: bbox.height as i32,
        };
        ordered.insert(
            position,
            added(page_bbox, line.text.trim().to_string(), line.confidence),
        );
    }
}

/// High mode: PaddleVL Python subprocess first, lightweight PaddleOCR fallback.
///
/// Runs PaddleOCR-VL (layout + OCR in one pass) via Python subprocess.
/// Falls back to PaddleOCR light if PaddleVL is unavailable, fails, or times out.
#[cfg(feature = "paddle-ocr")]
async fn process_image_high(
    provider: &Arc<dyn OcrProvider>,
    conn: &rusqlite::Connection,
    bytes: &[u8],
    asset_id: &str,
    app_handle: &AppHandle,
    paddle_vl_engine: Option<&PaddleVlEngine>,
) -> Result<ProcessedOcrOutput, String> {
    let ocrh_mode = get_ocrh_mode(conn);
    let glm_ocr_api_key = get_glm_ocr_api_key(conn);

    match ocrh_mode.as_str() {
        OCRH_MODE_GLM_OCR => {
            return process_with_glm_ocr_provider(
                bytes,
                asset_id,
                app_handle,
                &glm_ocr_api_key,
                "glm_ocr",
            )
            .await;
        }
        OCRH_MODE_AUTO if !glm_ocr_api_key.is_empty() => {
            match process_with_glm_ocr_provider(
                bytes,
                asset_id,
                app_handle,
                &glm_ocr_api_key,
                "glm_ocr",
            )
            .await
            {
                Ok(result) => return Ok(result),
                Err(error) => {
                    log::warn!(target: "OCRH", "GLM-OCR failed in auto mode for {asset_id}, falling back to local OCRH: {error}");
                }
            }
        }
        _ => {}
    }

    emit_progress(app_handle, asset_id, 50, "ocr_inference");

    // Try PaddleVL (Python subprocess) if available
    if let Some(engine) = paddle_vl_engine {
        emit_progress(app_handle, asset_id, 55, "paddlevl_detection");

        let engine_clone = engine.clone();
        let engine_for_fallback = engine.clone();
        let provider_clone = Arc::clone(provider);
        let bytes_owned = bytes.to_vec();
        let asset_id_owned = asset_id.to_string();
        let original_image_dimensions = detect_image_dimensions(bytes);
        let app_handle_for_high = app_handle.clone();

        let output = tokio::task::spawn_blocking(move || {
            // Downscale large images before feeding to PaddleVL — inference time
            // scales with pixel count, and CPUs can take 10x longer on 2200x2575
            // images vs 1500x1756. The resized image is still sharp enough for
            // accurate OCR on typical document scans.
            // GLM-OCR reads each layout box at full resolution; shrinking the
            // page first only costs accuracy, and its layout runs fast on CPU.
            let engine_name = engine_clone.backend_kind().label();
            let vl_bytes = if engine_clone.uses_glm_local() {
                bytes_owned.clone()
            } else {
                maybe_downscale_for_paddlevl(&bytes_owned)
            };

            // Write bytes to a temp file for PaddleVL subprocess
            let temp_path = std::env::temp_dir()
                .join(format!("entropia_paddlevl_{}.png", uuid::Uuid::new_v4()));

            if let Err(e) = std::fs::write(&temp_path, &vl_bytes) {
                log::warn!(
                    target: "OCRH",
                    "Failed to write temp file for PaddleVL for {asset_id_owned}: {e}. \
                     Falling back to PaddleOCR light."
                );
                return provider_clone
                    .recognize(&bytes_owned)
                    .map(|ocr| ProcessedOcrOutput {
                        ocr,
                        layout: None,
                        degradation_reason: None,
                    })
                    .map_err(|e| format!("OCR inference failed: {e}"));
            }

            let temp_path_str = match temp_path.to_str() {
                Some(s) => s.to_string(),
                None => {
                    log::warn!(
                        target: "OCRH",
                        "Invalid temp path for PaddleVL for {asset_id_owned}. \
                         Falling back to PaddleOCR light."
                    );
                    return provider_clone
                        .recognize(&bytes_owned)
                        .map(|ocr| ProcessedOcrOutput {
                            ocr,
                            layout: None,
                            degradation_reason: None,
                        })
                        .map_err(|e| format!("OCR inference failed: {e}"));
                }
            };

            // Run PaddleVL detection via Python subprocess
            let vl_result = engine_clone.detect(&temp_path_str);
            let _ = std::fs::remove_file(&temp_path); // best-effort cleanup

            match vl_result {
                Ok(mut vl_output) => {
                    if let Some((original_width, original_height)) = original_image_dimensions {
                        rescale_paddlevl_output_to_dimensions(
                            &mut vl_output,
                            original_width,
                            original_height,
                        );
                    }
                    log::info!(
                        target: "OCRH",
                        "PaddleVL detected {} blocks for {asset_id_owned}",
                        vl_output.blocks.len()
                    );
                    Ok(ProcessedOcrOutput {
                        ocr: ocr_output_from_paddlevl(&vl_output),
                        layout: Some(LayoutPersistencePayload::from_page(1, &vl_output)),
                        degradation_reason: None,
                    })
                }
                Err(e) => {
                    crate::app_logs::warn(
                        &app_handle_for_high,
                        "OCRH",
                        format!(
                            "{engine_name} falló/agotó timeout en {asset_id_owned}; usando PaddleOCR liviano: {e}"
                        ),
                    );
                    match recognize_image_with_layout(&provider_clone, &bytes_owned, &engine_for_fallback) {
                        Ok((ocr, vl_output)) => Ok(ProcessedOcrOutput {
                            ocr,
                            layout: Some(LayoutPersistencePayload::from_page(1, &vl_output)),
                            degradation_reason: None,
                        }),
                        Err(layout_error) => {
                            log_layout_fallback(&format!("High fallback {asset_id_owned}"), &layout_error);
                            provider_clone
                                .recognize(&bytes_owned)
                                .map(|ocr| ProcessedOcrOutput {
                                    ocr,
                                    layout: None,
                                    degradation_reason: None,
                                })
                                .map_err(|e| format!("OCR inference failed: {e}"))
                        }
                    }
                }
            }
        })
        .await
        .map_err(|e| format!("OCR task panicked: {e}"))??;

        emit_progress(app_handle, asset_id, 100, "done");
        return Ok(output);
    }

    crate::app_logs::warn(
        app_handle,
        "OCRH",
        format!("OCRH local no disponible para {asset_id}; usando PaddleOCR liviano"),
    );
    process_image_light(provider, bytes, asset_id, app_handle, None).await
}

/// Emit an `ocr:progress` event to the frontend.
pub(crate) fn emit_progress(app_handle: &AppHandle, asset_id: &str, pct: u8, stage: &str) {
    let _ = app_handle.emit(
        "ocr:progress",
        OcrProgressPayload {
            asset_id: asset_id.to_string(),
            pct,
            stage: stage.to_string(),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ocr::paddle_vl_types::PaddleVlBbox;
    // PaddleVlBlock/PaddleVlOutput/PaddleVlRegion are consumed only by the
    // paddle-ocr-gated tests below; gate the import so the lean (--no-default-features)
    // test build stays warning-clean.
    #[cfg(feature = "paddle-ocr")]
    use crate::ocr::paddle_vl_types::{PaddleVlBlock, PaddleVlOutput, PaddleVlRegion};
    use crate::ocr::provider::{BoundingBox, LayoutCategory};
    use crate::runtime::status::{RuntimeCapability, RuntimeState, RuntimeStatus};
    use std::cell::RefCell;
    use std::path::PathBuf;

    #[test]
    fn layout_dimensions_of_a_camera_photo_are_the_upright_ones() {
        use crate::image_orient::test_support::{camera_jpeg, encode_jpeg, upright_quadrants};
        // What the person sees is 64 wide and 32 tall; the file stores 32x64.
        let photo = camera_jpeg(&upright_quadrants(64, 32), 6);
        assert_eq!(detect_image_dimensions(&photo), Some((64, 32)));

        let scan = encode_jpeg(upright_quadrants(64, 32));
        assert_eq!(detect_image_dimensions(&scan), Some((64, 32)));
        assert_eq!(detect_image_dimensions(b"not an image"), None);
    }

    fn atomic_ocr_layout(content: &str) -> LayoutPersistencePayload {
        LayoutPersistencePayload {
            model: "test-layout".to_string(),
            image_width: 100,
            image_height: 200,
            regions: Vec::new(),
            blocks: vec![PersistedLayoutBlock {
                page: 1,
                image_width: 100,
                image_height: 200,
                label: "plain_text".to_string(),
                content: content.to_string(),
                bbox: PaddleVlBbox {
                    x: 1,
                    y: 2,
                    width: 30,
                    height: 40,
                },
                order: 0,
                group_id: 0,
            }],
        }
    }

    fn atomic_ocr_output(
        text: &str,
        layout_content: &str,
    ) -> crate::processing::ocr::OcrComputeOutput {
        let layout = atomic_ocr_layout(layout_content);
        let (regions_json, blocks_json) = serialize_layout_payload(&layout).unwrap();
        crate::processing::ocr::OcrComputeOutput {
            text: text.to_string(),
            method: "test-ocr".to_string(),
            outcome: "text".to_string(),
            regions_json: Some(regions_json),
            blocks_json: Some(blocks_json),
            layout_model: layout.model.clone(),
            image_width: layout.image_width,
            image_height: layout.image_height,
            provider: "test".to_string(),
            page_count: 1,
            page_methods: Vec::new(),
            source: None,
            rec_profile: String::new(),
        }
    }

    fn atomic_ocr_db() -> rusqlite::Connection {
        use crate::sync::test_support::new_synced_test_db;

        let conn = new_synced_test_db();
        conn.execute_batch(
            "INSERT INTO collections(id,name,created_at,updated_at)
             VALUES('c1','Collection',1,1);
             INSERT INTO items(id,title,collection_id,created_at,updated_at)
             VALUES('i1','Item','c1',1,1);
             INSERT INTO assets(id,item_id,path,type,created_at)
             VALUES('asset-1','i1','/one','image',1),
                   ('asset-2','i1','/two','image',1);
             INSERT INTO extractions(id,asset_id,text_content,method,created_at)
             VALUES('ext-asset-1','asset-1','Corrección previa','ocr',1),
                   ('ext-asset-2','asset-2','Texto no relacionado','ocr',1);
             INSERT INTO llm_results(id,target_id,target_type,job_type,result,created_at)
             VALUES('llr-asset-asset-1-correct_ocr','asset-1','asset','correct_ocr','Corrección previa',1),
                   ('unrelated-result','asset-2','asset','summarize','Resumen ajeno',1);",
        )
        .unwrap();
        crate::llm::ocr_correction::ensure_schema(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO ocr_correction_backups(asset_id,original_text_content,created_at)
             VALUES('asset-1','Texto original',1),
                   ('asset-2','Original ajeno',1);",
        )
        .unwrap();
        let (regions, blocks) =
            serialize_layout_payload(&atomic_ocr_layout("layout anterior")).unwrap();
        save_layout_rows(
            &conn,
            "asset-1",
            &regions,
            &blocks,
            "test-layout",
            100,
            200,
            None,
        )
        .unwrap();
        let (regions, blocks) =
            serialize_layout_payload(&atomic_ocr_layout("layout ajeno")).unwrap();
        save_layout_rows(
            &conn,
            "asset-2",
            &regions,
            &blocks,
            "test-layout",
            100,
            200,
            None,
        )
        .unwrap();
        conn
    }

    fn atomic_ocr_state(conn: &rusqlite::Connection, asset_id: &str) -> (String, String, i64, i64) {
        let extraction = conn
            .query_row(
                "SELECT text_content FROM extractions WHERE asset_id = ?1",
                [asset_id],
                |row| row.get(0),
            )
            .unwrap();
        let layout = conn
            .query_row(
                "SELECT blocks FROM layouts WHERE asset_id = ?1",
                [asset_id],
                |row| row.get(0),
            )
            .unwrap();
        let correction_count = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_results
                 WHERE target_id = ?1 AND job_type = 'correct_ocr'",
                [asset_id],
                |row| row.get(0),
            )
            .unwrap();
        let backup_count = conn
            .query_row(
                "SELECT COUNT(*) FROM ocr_correction_backups WHERE asset_id = ?1",
                [asset_id],
                |row| row.get(0),
            )
            .unwrap();
        (extraction, layout, correction_count, backup_count)
    }

    #[test]
    fn atomic_ocr_contract_rolls_back_extraction_layout_and_ocrc_on_invalidation_failure() {
        let conn = atomic_ocr_db();
        let asset_before = atomic_ocr_state(&conn, "asset-1");
        let unrelated_before = atomic_ocr_state(&conn, "asset-2");
        conn.execute_batch(
            "CREATE TRIGGER fail_atomic_ocr_invalidation
             BEFORE DELETE ON ocr_correction_backups
             WHEN OLD.asset_id = 'asset-1'
             BEGIN
               SELECT CASE WHEN
                 (SELECT text_content FROM extractions WHERE asset_id = 'asset-1') != 'OCR nuevo'
                 THEN RAISE(ABORT, 'invalidation ran before extraction write')
               END;
               SELECT CASE WHEN
                 (SELECT blocks FROM layouts WHERE asset_id = 'asset-1') NOT LIKE '%layout nuevo%'
                 THEN RAISE(ABORT, 'invalidation ran before layout write')
               END;
               SELECT RAISE(ABORT, 'forced invalidation failure');
             END;",
        )
        .unwrap();

        let tx = conn.unchecked_transaction().unwrap();
        let error = crate::processing::ocr::publish_ocr_output(
            &tx,
            "asset-1",
            &atomic_ocr_output("OCR nuevo", "layout nuevo"),
        )
        .unwrap_err();

        assert!(error.contains("forced invalidation failure"), "{error}");
        tx.rollback().unwrap();
        assert_eq!(atomic_ocr_state(&conn, "asset-1"), asset_before);
        assert_eq!(atomic_ocr_state(&conn, "asset-2"), unrelated_before);
    }

    #[test]
    fn atomic_ocr_contract_commits_new_extraction_and_layout_with_ocrc_invalidated() {
        let conn = atomic_ocr_db();
        let unrelated_before = atomic_ocr_state(&conn, "asset-2");

        let tx = conn.unchecked_transaction().unwrap();
        crate::processing::ocr::publish_ocr_output(
            &tx,
            "asset-1",
            &atomic_ocr_output("OCR nuevo", "layout nuevo"),
        )
        .unwrap();
        tx.commit().unwrap();
        let state = atomic_ocr_state(&conn, "asset-1");

        assert_eq!(state.0, "OCR nuevo");
        assert!(state.1.contains("layout nuevo"));
        assert_eq!(state.2, 0);
        assert_eq!(state.3, 0);
        assert_eq!(atomic_ocr_state(&conn, "asset-2"), unrelated_before);
    }

    #[test]
    fn atomic_ocr_contract_clear_asset_state_uses_caller_transaction() {
        let conn = atomic_ocr_db();
        let before = atomic_ocr_state(&conn, "asset-1");
        let tx = conn.unchecked_transaction().unwrap();

        crate::llm::ocr_correction::clear_asset_state(&tx, "asset-1").unwrap();
        assert_eq!(
            tx.query_row(
                "SELECT COUNT(*) FROM llm_results
                 WHERE target_id = 'asset-1' AND job_type = 'correct_ocr'",
                [],
                |row| row.get::<_, i64>(0),
            )
            .unwrap(),
            0
        );
        tx.rollback().unwrap();

        assert_eq!(atomic_ocr_state(&conn, "asset-1"), before);
    }

    #[test]
    fn automatic_extraction_writers_clear_the_synced_manual_edit_marker() {
        let conn = atomic_ocr_db();
        let assert_hand_edited = |text: &str| {
            update_extraction_text(&conn, "asset-1", text).expect("mark manual text");
            assert!(
                crate::asset_history::text_is_edited_by_hand(&conn, "asset-1")
                    .expect("read manual marker")
            );
            let marker: Option<i64> = conn
                .query_row(
                    "SELECT edited_by_hand_at FROM extractions WHERE asset_id = 'asset-1'",
                    [],
                    |row| row.get(0),
                )
                .expect("read edit timestamp");
            assert!(marker.is_some_and(|timestamp| timestamp > 0));
        };

        assert_hand_edited("manual before OCR");
        save_extraction_row(&conn, "asset-1", "OCR output", "ocr", None)
            .expect("save automatic OCR");
        assert!(!crate::asset_history::text_is_edited_by_hand(&conn, "asset-1").unwrap());

        assert_hand_edited("manual before correction");
        crate::llm::ocr_correction::commit_asset_correction_if_current(
            &conn,
            "asset-1",
            "LLM correction",
            "manual before correction",
        )
        .expect("commit LLM correction");
        assert!(!crate::asset_history::text_is_edited_by_hand(&conn, "asset-1").unwrap());

        assert_hand_edited("manual before restore");
        crate::llm::ocr_correction::restore_original(&conn, "asset-1")
            .expect("restore original OCR");
        assert!(!crate::asset_history::text_is_edited_by_hand(&conn, "asset-1").unwrap());

        assert_hand_edited("manual before block re-OCR");
        replace_extraction_text(&conn, "asset-1", "Block re-OCR output", None)
            .expect("replace block OCR text");
        assert!(!crate::asset_history::text_is_edited_by_hand(&conn, "asset-1").unwrap());

        assert_hand_edited("manual before page replacement");
        let expected_hash =
            crate::asset_history::sha256_hex("manual before page replacement".as_bytes());
        crate::corpus::commands::replace_page_text(
            &conn,
            "asset-1",
            &expected_hash,
            "Agent replacement",
        )
        .expect("replace page text");
        assert!(!crate::asset_history::text_is_edited_by_hand(&conn, "asset-1").unwrap());
    }

    #[test]
    #[cfg(feature = "paddle-ocr")]
    fn layout_category_from_name_maps_v3_categories() {
        // Input is the mapped category (the script already maps raw labels).
        assert_eq!(layout_category_from_name("title"), LayoutCategory::Title);
        assert_eq!(
            layout_category_from_name("plain_text"),
            LayoutCategory::PlainText
        );
        assert_eq!(layout_category_from_name("table"), LayoutCategory::Table);
        assert_eq!(layout_category_from_name("figure"), LayoutCategory::Figure);
        assert_eq!(
            layout_category_from_name("caption"),
            LayoutCategory::Caption
        );
        assert_eq!(
            layout_category_from_name("footnote"),
            LayoutCategory::Footnote
        );
        assert_eq!(layout_category_from_name("header"), LayoutCategory::Header);
        assert_eq!(layout_category_from_name("footer"), LayoutCategory::Footer);
        assert_eq!(layout_category_from_name("code"), LayoutCategory::Code);
        assert_eq!(
            layout_category_from_name("reference"),
            LayoutCategory::Reference
        );
        assert_eq!(
            layout_category_from_name("abandoned"),
            LayoutCategory::Abandoned
        );
        // Unknown future labels keep their content instead of vanishing.
        assert_eq!(
            layout_category_from_name("diagram"),
            LayoutCategory::PlainText
        );
    }

    #[cfg(feature = "paddle-ocr")]
    struct FixedTextProvider;
    #[cfg(feature = "paddle-ocr")]
    impl provider::OcrProvider for FixedTextProvider {
        fn name(&self) -> &str {
            "stub"
        }
        fn recognize(&self, _bytes: &[u8]) -> Result<provider::OcrOutput, String> {
            Ok(provider::OcrOutput {
                text: "stub text".to_string(),
                regions: Vec::new(),
                method: "paddle".to_string(),
            })
        }
    }

    #[cfg(feature = "paddle-ocr")]
    fn test_box(label: &str, category: &str, order: i32) -> paddle_vl_types::LayoutV3Box {
        paddle_vl_types::LayoutV3Box {
            label: label.to_string(),
            category: category.to_string(),
            bbox: paddle_vl_types::PaddleVlBbox {
                x: 10,
                y: 10,
                width: 100,
                height: 40,
            },
            confidence: 0.9,
            order,
        }
    }

    #[test]
    #[cfg(feature = "paddle-ocr")]
    fn light_layout_reads_boxes_in_order_and_skips_figures() {
        let provider: std::sync::Arc<dyn provider::OcrProvider> =
            std::sync::Arc::new(FixedTextProvider);
        let image = image::DynamicImage::new_rgb8(400, 300);
        let layout = paddle_vl_types::LayoutV3Output {
            method: "layout_v3".to_string(),
            image_width: 400,
            image_height: 300,
            actual_device: Some("cpu".to_string()),
            boxes: vec![
                test_box("paragraph_title", "title", 2),
                test_box("text", "plain_text", 1),
                test_box("image", "figure", 3),
            ],
        };
        let (ocr, vl) = assemble_layout_output(&provider, &image, &layout).unwrap();
        // Reading order, not input order; titles get markdown; figures keep
        // their layout box but contribute no text.
        assert_eq!(ocr.text, "stub text\n\n## stub text");
        assert_eq!(ocr.regions.len(), 2);
        assert_eq!(vl.blocks.len(), 3);
        assert_eq!(vl.blocks[0].label, "text");
        assert_eq!(ocr.method, "paddle");
    }

    /// Reads a crop as "box text"; on the full page it reports one line
    /// inside the first layout box and one line no layout box covers.
    #[cfg(feature = "paddle-ocr")]
    struct PageAwareProvider;
    #[cfg(feature = "paddle-ocr")]
    impl provider::OcrProvider for PageAwareProvider {
        fn name(&self) -> &str {
            "stub"
        }
        fn recognize(&self, bytes: &[u8]) -> Result<provider::OcrOutput, String> {
            let image = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
            let line = |text: &str, y: i32| provider::OcrRegion {
                text: text.to_string(),
                confidence: 0.99,
                bbox: Some(provider::BoundingBox {
                    x: 20,
                    y,
                    width: 80,
                    height: 20,
                }),
                column: None,
            };
            let (text, regions) = if image.width() == 400 {
                (
                    "covered\nlost line".to_string(),
                    vec![line("covered", 20), line("lost line", 200)],
                )
            } else {
                ("box text".to_string(), Vec::new())
            };
            Ok(provider::OcrOutput {
                text,
                regions,
                method: "paddle".to_string(),
            })
        }
    }

    #[test]
    #[cfg(feature = "paddle-ocr")]
    fn light_layout_keeps_lines_outside_every_layout_box() {
        // Finding 15: a line the detector read with 0.99 confidence fell
        // between layout boxes and vanished from the OCRL text.
        let provider: std::sync::Arc<dyn provider::OcrProvider> =
            std::sync::Arc::new(PageAwareProvider);
        let image = image::DynamicImage::new_rgb8(400, 300);
        let mut second = test_box("text", "plain_text", 2);
        second.bbox.y = 60;
        let layout = paddle_vl_types::LayoutV3Output {
            method: "layout_v3".to_string(),
            image_width: 400,
            image_height: 300,
            actual_device: None,
            boxes: vec![test_box("text", "plain_text", 1), second],
        };
        let (ocr, vl) = assemble_layout_output(&provider, &image, &layout).unwrap();
        assert_eq!(ocr.text, "box text\n\nbox text\n\nlost line");
        assert_eq!(ocr.regions.len(), 3);
        assert_eq!(vl.text, ocr.text);
        assert_eq!(vl.blocks.len(), 3);
        assert_eq!(vl.blocks[2].content, "lost line");
        let orders: Vec<i32> = vl.blocks.iter().map(|b| b.order).collect();
        assert_eq!(orders, vec![1, 2, 3]);
    }

    #[test]
    #[cfg(feature = "paddle-ocr")]
    fn light_layout_reads_text_headers_and_footers_but_not_image_ones() {
        // OCRH keeps page furniture as RAG metadata (journal name, date,
        // page number); OCRL dropped it. Image headers read as noise.
        let provider: std::sync::Arc<dyn provider::OcrProvider> =
            std::sync::Arc::new(FixedTextProvider);
        let image = image::DynamicImage::new_rgb8(400, 300);
        let mut body = test_box("text", "plain_text", 2);
        body.bbox.y = 60;
        let mut number = test_box("number", "footer", 3);
        number.bbox.y = 200;
        let mut logo = test_box("header_image", "header", 4);
        logo.bbox.x = 200;
        let layout = paddle_vl_types::LayoutV3Output {
            method: "layout_v3".to_string(),
            image_width: 400,
            image_height: 300,
            actual_device: None,
            boxes: vec![test_box("header", "header", 1), body, number, logo],
        };
        let (ocr, vl) = assemble_layout_output(&provider, &image, &layout).unwrap();
        assert_eq!(ocr.text, "stub text\n\nstub text\n\nstub text");
        assert_eq!(ocr.regions.len(), 3);
        let contents: Vec<&str> = vl.blocks.iter().map(|b| b.content.as_str()).collect();
        assert_eq!(contents, vec!["stub text", "stub text", "stub text", ""]);
    }

    /// Reads a crop as "box text" and the 400 px page as the given lines.
    #[cfg(feature = "paddle-ocr")]
    struct PageLinesProvider(Vec<(&'static str, provider::BoundingBox)>);
    #[cfg(feature = "paddle-ocr")]
    impl provider::OcrProvider for PageLinesProvider {
        fn name(&self) -> &str {
            "stub"
        }
        fn recognize(&self, bytes: &[u8]) -> Result<provider::OcrOutput, String> {
            let image = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
            let regions = if image.width() == 400 {
                self.0
                    .iter()
                    .map(|(text, bbox)| provider::OcrRegion {
                        text: text.to_string(),
                        confidence: 0.99,
                        bbox: Some(bbox.clone()),
                        column: None,
                    })
                    .collect()
            } else {
                Vec::new()
            };
            Ok(provider::OcrOutput {
                text: "box text".to_string(),
                regions,
                method: "paddle".to_string(),
            })
        }
    }

    #[cfg(feature = "paddle-ocr")]
    fn page_line(x: i32, y: i32, width: u32) -> provider::BoundingBox {
        provider::BoundingBox {
            x,
            y,
            width,
            height: 20,
        }
    }

    #[cfg(feature = "paddle-ocr")]
    fn block_contents(vl: &paddle_vl_types::PaddleVlOutput) -> Vec<&str> {
        vl.blocks.iter().map(|b| b.content.as_str()).collect()
    }

    #[test]
    #[cfg(feature = "paddle-ocr")]
    fn an_uncovered_line_goes_into_its_own_column() {
        // Two columns, each with a box at the top and one lower down. Placed
        // by height alone, a right-column line landed in the left column.
        let provider: std::sync::Arc<dyn provider::OcrProvider> =
            std::sync::Arc::new(PageLinesProvider(vec![
                ("right middle", page_line(210, 100, 80)),
                ("left bottom", page_line(20, 260, 80)),
            ]));
        let image = image::DynamicImage::new_rgb8(400, 300);
        let at = |order: i32, x: i32, y: i32| {
            let mut b = test_box("text", "plain_text", order);
            b.bbox.x = x;
            b.bbox.y = y;
            b
        };
        let layout = paddle_vl_types::LayoutV3Output {
            method: "layout_v3".to_string(),
            image_width: 400,
            image_height: 300,
            actual_device: None,
            boxes: vec![
                at(1, 10, 10),
                at(2, 10, 200),
                at(3, 200, 10),
                at(4, 200, 200),
            ],
        };
        let (ocr, vl) = assemble_layout_output(&provider, &image, &layout).unwrap();
        assert_eq!(
            block_contents(&vl),
            vec![
                "box text",
                "box text",
                "left bottom",
                "box text",
                "right middle",
                "box text"
            ]
        );
        assert_eq!(vl.text, ocr.text);
    }

    #[test]
    #[cfg(feature = "paddle-ocr")]
    fn uncovered_lines_cut_by_the_side_edges_are_dropped() {
        // A photo of an open book or newspaper clips the facing page: those
        // fragments touch the left or right edge ("viv", "CEREA", "rew").
        let provider: std::sync::Arc<dyn provider::OcrProvider> =
            std::sync::Arc::new(PageLinesProvider(vec![
                ("left fragment", page_line(3, 150, 30)),
                ("right fragment", page_line(370, 150, 28)),
                ("real line", page_line(20, 150, 80)),
            ]));
        let image = image::DynamicImage::new_rgb8(400, 300);
        let mut second = test_box("text", "plain_text", 2);
        second.bbox.y = 60;
        let layout = paddle_vl_types::LayoutV3Output {
            method: "layout_v3".to_string(),
            image_width: 400,
            image_height: 300,
            actual_device: None,
            boxes: vec![test_box("text", "plain_text", 1), second],
        };
        let (_, vl) = assemble_layout_output(&provider, &image, &layout).unwrap();
        assert_eq!(
            block_contents(&vl),
            vec!["box text", "box text", "real line"]
        );
    }

    /// Records which entry point read each image, by width: 400 is the page.
    #[cfg(feature = "paddle-ocr")]
    #[derive(Default)]
    struct OrientationSpy {
        calls: std::sync::Mutex<Vec<(&'static str, u32)>>,
    }
    #[cfg(feature = "paddle-ocr")]
    impl OrientationSpy {
        fn read(&self, how: &'static str, width: u32) -> Result<provider::OcrOutput, String> {
            self.calls.lock().unwrap().push((how, width));
            Ok(provider::OcrOutput {
                text: how.to_string(),
                regions: Vec::new(),
                method: "paddle".to_string(),
            })
        }
    }
    #[cfg(feature = "paddle-ocr")]
    impl provider::OcrProvider for OrientationSpy {
        fn name(&self) -> &str {
            "stub"
        }
        fn recognize(&self, bytes: &[u8]) -> Result<provider::OcrOutput, String> {
            let width = image::load_from_memory(bytes)
                .map_err(|e| e.to_string())?
                .width();
            self.read("oriented", width)
        }
        // Crops and the page arrive as decoded pixels, not encoded bytes.
        fn recognize_no_ori(
            &self,
            image: &image::DynamicImage,
        ) -> Result<provider::OcrOutput, String> {
            self.read("upright", image.width())
        }
    }

    #[test]
    #[cfg(feature = "paddle-ocr")]
    fn light_layout_reads_boxes_and_page_without_orientation() {
        // A crop inherits the page's orientation; classifying every crop
        // cost 16-32 % of OCRL box time for the same text. The full-page
        // pass must also keep the layout's coordinates to compare lines
        // with boxes, so it does not rotate the page either.
        let spy = std::sync::Arc::new(OrientationSpy::default());
        let provider: std::sync::Arc<dyn provider::OcrProvider> = spy.clone();
        let image = image::DynamicImage::new_rgb8(400, 300);
        let mut second = test_box("paragraph_title", "title", 2);
        second.bbox.y = 60;
        let layout = paddle_vl_types::LayoutV3Output {
            method: "layout_v3".to_string(),
            image_width: 400,
            image_height: 300,
            actual_device: None,
            boxes: vec![test_box("text", "plain_text", 1), second],
        };
        let (ocr, _) = assemble_layout_output(&provider, &image, &layout).unwrap();
        assert_eq!(ocr.text, "upright\n\n## upright");
        assert_eq!(
            *spy.calls.lock().unwrap(),
            // Each 100 px box is cropped with crop_region's 5 px margin.
            vec![("upright", 400), ("upright", 110), ("upright", 110)]
        );
    }

    #[cfg(feature = "paddle-ocr")]
    struct TurnProvider(i32);
    #[cfg(feature = "paddle-ocr")]
    impl provider::OcrProvider for TurnProvider {
        fn name(&self) -> &str {
            "stub"
        }
        fn recognize(&self, _bytes: &[u8]) -> Result<provider::OcrOutput, String> {
            Err("not read here".to_string())
        }
        fn upright_turn(&self, _page: &image::DynamicImage) -> i32 {
            self.0
        }
    }

    #[test]
    #[cfg(feature = "paddle-ocr")]
    fn a_turned_page_is_straightened_before_layout_and_an_upright_one_keeps_its_bytes() {
        // Red marks the top left corner of the stored 40x20 page.
        let mut page = image::RgbImage::new(40, 20);
        page.put_pixel(0, 0, image::Rgb([255, 0, 0]));
        let mut bytes = Vec::new();
        page.write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();

        assert_eq!(
            upright_page(&TurnProvider(0), bytes.clone()),
            (bytes.clone(), 0)
        );
        for (turn, size, corner) in [
            (90, (20, 40), (19, 0)),
            (180, (40, 20), (39, 19)),
            (270, (20, 40), (0, 39)),
        ] {
            let (turned, applied) = upright_page(&TurnProvider(turn), bytes.clone());
            assert_eq!(applied, turn);
            let turned = image::load_from_memory(&turned).unwrap().to_rgb8();
            assert_eq!(turned.dimensions(), size, "{turn}");
            assert_eq!(turned.get_pixel(corner.0, corner.1).0, [255, 0, 0]);
        }
        // Bytes that are not an image go on as they came.
        assert_eq!(
            upright_page(&TurnProvider(90), vec![1, 2, 3]),
            (vec![1, 2, 3], 0)
        );
    }

    #[test]
    #[cfg(feature = "paddle-ocr")]
    fn a_line_is_covered_when_its_center_falls_inside_a_layout_box() {
        // test_box spans x 10..110, y 10..50.
        let boxes = vec![test_box("text", "plain_text", 1).bbox];
        let line = |x: i32, y: i32| provider::BoundingBox {
            x,
            y,
            width: 40,
            height: 10,
        };
        assert!(line_is_covered(&line(20, 20), &boxes));
        // Center (110, 25) on the right edge still counts as inside.
        assert!(line_is_covered(&line(90, 20), &boxes));
        assert!(!line_is_covered(&line(95, 20), &boxes));
        assert!(!line_is_covered(&line(20, 60), &boxes));
        assert!(!line_is_covered(&line(20, 20), &[]));
    }

    #[test]
    #[cfg(feature = "paddle-ocr")]
    fn the_default_line_reader_returns_only_the_wanted_lines() {
        // PageAwareProvider reads the 400 px page as one line at y=20 and
        // one at y=200.
        let image = image::DynamicImage::new_rgb8(400, 300);
        let below = |line: &provider::BoundingBox| line.y > 100;
        let lines =
            provider::OcrProvider::read_lines_where(&PageAwareProvider, &image, &below).unwrap();
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, vec!["lost line"]);
        assert_eq!(lines[0].bbox.as_ref().unwrap().y, 200);
    }

    #[test]
    #[cfg(feature = "paddle-ocr")]
    fn light_layout_bypass_matches_heuristic() {
        // A single box covering the page is "OCR the whole thing anyway".
        let provider: std::sync::Arc<dyn provider::OcrProvider> =
            std::sync::Arc::new(FixedTextProvider);
        let image = image::DynamicImage::new_rgb8(400, 300);
        let layout = paddle_vl_types::LayoutV3Output {
            method: "layout_v3".to_string(),
            image_width: 400,
            image_height: 300,
            actual_device: None,
            boxes: vec![test_box("text", "plain_text", 1)],
        };
        // Widen the single box to cover the page so the bypass triggers.
        let mut layout = layout;
        layout.boxes[0].bbox = paddle_vl_types::PaddleVlBbox {
            x: 0,
            y: 0,
            width: 400,
            height: 300,
        };
        assert!(assemble_layout_output(&provider, &image, &layout).is_err());
    }

    #[test]
    fn test_format_region_text_title() {
        let result = format_region_text(&LayoutCategory::Title, "Introduction");
        assert_eq!(result, Some("## Introduction".to_string()));
    }

    #[test]
    fn a_title_that_already_carries_its_mark_gets_only_one() {
        for content in ["## HUELGA", "# HUELGA", " ### HUELGA"] {
            let result = format_region_text(&LayoutCategory::Title, content);
            assert_eq!(result, Some("## HUELGA".to_string()), "{content:?}");
        }
        assert_eq!(format_region_text(&LayoutCategory::Title, "##"), None);
        // A number sign is part of the title, not a heading mark.
        assert_eq!(
            format_region_text(&LayoutCategory::Title, "#12 de octubre"),
            Some("## #12 de octubre".to_string())
        );
    }

    #[test]
    fn test_format_region_text_plain_text() {
        let result = format_region_text(&LayoutCategory::PlainText, "Some body text");
        assert_eq!(result, Some("Some body text".to_string()));
    }

    #[test]
    fn test_format_region_text_table() {
        let result = format_region_text(&LayoutCategory::Table, "col1 | col2\na | b");
        assert_eq!(result, Some("---\ncol1 | col2\na | b\n---".to_string()));
    }

    #[test]
    fn test_format_region_text_figure_skipped() {
        let result = format_region_text(&LayoutCategory::Figure, "image description");
        assert_eq!(result, None);
    }

    #[test]
    fn test_format_region_text_caption() {
        let result = format_region_text(&LayoutCategory::Caption, "Figure 1: Diagram");
        assert_eq!(result, Some("Figure 1: Diagram".to_string()));
    }

    #[test]
    fn test_format_region_text_footnote() {
        let result = format_region_text(&LayoutCategory::Footnote, "See reference 1");
        assert_eq!(result, Some("Note: See reference 1".to_string()));
    }

    #[test]
    fn test_format_region_text_header_skipped() {
        let result = format_region_text(&LayoutCategory::Header, "Page 1");
        assert_eq!(result, None);
    }

    #[test]
    fn test_format_region_text_footer_skipped() {
        let result = format_region_text(&LayoutCategory::Footer, "Page 1");
        assert_eq!(result, None);
    }

    #[test]
    fn test_format_region_text_code() {
        let result = format_region_text(&LayoutCategory::Code, "fn main() {}");
        assert_eq!(result, Some("```\nfn main() {}\n```".to_string()));
    }

    #[test]
    fn test_format_region_text_reference() {
        let result = format_region_text(&LayoutCategory::Reference, "[1] Smith 2024");
        assert_eq!(result, Some("[1] Smith 2024".to_string()));
    }

    #[test]
    fn test_format_region_text_abandoned_skipped() {
        let result = format_region_text(&LayoutCategory::Abandoned, "seal content");
        assert_eq!(result, None);
    }

    #[test]
    fn test_format_region_text_empty_skipped() {
        let result = format_region_text(&LayoutCategory::PlainText, "   ");
        assert_eq!(result, None);
    }

    #[test]
    fn test_crop_region_basic() {
        // Create a 200x200 white image
        let img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            200,
            200,
            image::Rgba([255, 255, 255, 255]),
        ));

        let bbox = BoundingBox {
            x: 50,
            y: 50,
            width: 100,
            height: 100,
        };
        let cropped = crop_region(&img, &bbox);

        assert!(cropped.is_some(), "Crop should succeed for valid bbox");
        let cropped = cropped.unwrap();
        // Should be larger than 100x100 due to 15% padding (now 30px on each side)
        // Total expected: 100 + 30 + 30 = 160 (or clamped to image bounds)
        assert!(
            cropped.width() >= 100,
            "Cropped width should be at least 100, got {}",
            cropped.width()
        );
        assert!(
            cropped.height() >= 100,
            "Cropped height should be at least 100, got {}",
            cropped.height()
        );
    }

    #[test]
    fn test_crop_region_at_edge() {
        let img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            200,
            200,
            image::Rgba([255, 255, 255, 255]),
        ));

        // Region near the top-left corner — padding should be clamped
        let bbox = BoundingBox {
            x: 0,
            y: 0,
            width: 50,
            height: 50,
        };
        let cropped = crop_region(&img, &bbox);

        assert!(cropped.is_some(), "Crop at edge should succeed");
    }

    #[test]
    fn test_crop_region_too_small() {
        // A region that after 5px margin on each side is still < 10px
        // should be skipped — too small for useful OCR.
        let _tiny_img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            15,
            15,
            image::Rgba([255, 255, 255, 255]),
        ));
        // 3x3 region + 5px margin each side in a 15x15 image:
        //   x1 = max(5-5, 0) = 0, x2 = min(5+3+5, 15) = 13 → width = 13
        // That's >= 10, so we need an even smaller image:
        let micro_img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            8,
            8,
            image::Rgba([255, 255, 255, 255]),
        ));
        // 2x2 region + 5px margin clamped to 8x8 image:
        //   x1 = max(3-5, 0) = 0, x2 = min(3+2+5, 8) = 8 → width = 8
        //   8 < 10 → skipped
        let bbox = BoundingBox {
            x: 3,
            y: 3,
            width: 2,
            height: 2,
        };
        let cropped = crop_region(&micro_img, &bbox);

        assert!(
            cropped.is_none(),
            "Region that crops to <10px after margin should be skipped"
        );
    }

    #[test]
    fn test_crop_region_margin_is_5px() {
        // Verify the margin is exactly 5px on each side.
        let img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            500,
            500,
            image::Rgba([255, 255, 255, 255]),
        ));

        // 50x50 region at center — 5px margin each side → 60x60 crop
        let bbox = BoundingBox {
            x: 200,
            y: 200,
            width: 50,
            height: 50,
        };
        let cropped = crop_region(&img, &bbox).expect("crop should succeed");

        assert_eq!(cropped.width(), 60, "50px + 5px + 5px = 60px width");
        assert_eq!(cropped.height(), 60, "50px + 5px + 5px = 60px height");
    }

    // Exercises the paddle-only layout payload builder (`from_page`).
    #[cfg(feature = "paddle-ocr")]
    #[test]
    fn test_layout_payload_tracks_page_metadata_and_blocks() {
        let output = PaddleVlOutput {
            text: "hola".to_string(),
            method: "paddle_vl".to_string(),
            blocks: vec![PaddleVlBlock {
                label: "title".to_string(),
                content: "Portada".to_string(),
                bbox: PaddleVlBbox {
                    x: 10,
                    y: 20,
                    width: 30,
                    height: 40,
                },
                order: 0,
                group_id: 1,
            }],
            regions: vec![PaddleVlRegion {
                category: "title".to_string(),
                bbox: PaddleVlBbox {
                    x: 10,
                    y: 20,
                    width: 30,
                    height: 40,
                },
                confidence: 0.98,
            }],
            image_width: 1200,
            image_height: 1800,
            actual_device: None,
        };

        let payload = LayoutPersistencePayload::from_page(2, &output);

        assert_eq!(payload.model, "paddle_vl");
        assert_eq!(payload.blocks.len(), 1);
        assert_eq!(payload.regions.len(), 1);
        assert_eq!(payload.blocks[0].page, 2);
        assert_eq!(payload.blocks[0].image_width, 1200);
        assert_eq!(payload.regions[0].page, 2);
        assert_eq!(payload.regions[0].image_height, 1800);
    }

    // Exercises the paddle-only bbox rescaling helper.
    #[cfg(feature = "paddle-ocr")]
    #[test]
    fn test_rescale_paddlevl_output_to_original_dimensions() {
        let mut output = PaddleVlOutput {
            text: "hola".to_string(),
            method: "paddle_vl".to_string(),
            blocks: vec![PaddleVlBlock {
                label: "title".to_string(),
                content: "Portada".to_string(),
                bbox: PaddleVlBbox {
                    x: 100,
                    y: 50,
                    width: 200,
                    height: 80,
                },
                order: 0,
                group_id: 1,
            }],
            regions: vec![PaddleVlRegion {
                category: "title".to_string(),
                bbox: PaddleVlBbox {
                    x: 100,
                    y: 50,
                    width: 200,
                    height: 80,
                },
                confidence: 0.98,
            }],
            image_width: 1000,
            image_height: 334,
            actual_device: None,
        };

        rescale_paddlevl_output_to_dimensions(&mut output, 2425, 809);

        assert_eq!(output.image_width, 2425);
        assert_eq!(output.image_height, 809);
        assert_eq!(output.blocks[0].bbox.x, 242);
        assert_eq!(output.blocks[0].bbox.y, 121);
        assert_eq!(output.blocks[0].bbox.width, 485);
        assert_eq!(output.blocks[0].bbox.height, 194);
        assert_eq!(output.regions[0].bbox.x, 242);
        assert_eq!(output.regions[0].bbox.height, 194);
    }

    #[test]
    fn test_save_layout_upserts_and_delete_layout_clears_row() {
        let conn = rusqlite::Connection::open_in_memory().expect("in-memory db");
        conn.execute_batch(
            "CREATE TABLE assets (id TEXT PRIMARY KEY);
             INSERT INTO assets(id) VALUES ('asset-1');
             CREATE TABLE layouts (
                id TEXT PRIMARY KEY,
                asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
                regions TEXT NOT NULL,
                blocks TEXT NOT NULL,
                model TEXT NOT NULL,
                image_width INTEGER NOT NULL,
                image_height INTEGER NOT NULL,
                created_at INTEGER NOT NULL,
                source_path TEXT,
                source_sha256 TEXT
             );
             CREATE UNIQUE INDEX idx_layouts_asset_id_unique ON layouts(asset_id);",
        )
        .expect("schema");

        let payload = LayoutPersistencePayload {
            model: "paddle_vl".to_string(),
            image_width: 900,
            image_height: 1400,
            regions: vec![PersistedLayoutRegion {
                page: 1,
                image_width: 900,
                image_height: 1400,
                category: "plain_text".to_string(),
                bbox: PaddleVlBbox {
                    x: 1,
                    y: 2,
                    width: 3,
                    height: 4,
                },
                confidence: 0.9,
            }],
            blocks: vec![PersistedLayoutBlock {
                page: 1,
                image_width: 900,
                image_height: 1400,
                label: "plain_text".to_string(),
                content: "texto".to_string(),
                bbox: PaddleVlBbox {
                    x: 1,
                    y: 2,
                    width: 3,
                    height: 4,
                },
                order: 0,
                group_id: 0,
            }],
        };

        let (regions_json, blocks_json) = serialize_layout_payload(&payload).unwrap();
        save_layout_rows(
            &conn,
            "asset-1",
            &regions_json,
            &blocks_json,
            &payload.model,
            payload.image_width,
            payload.image_height,
            None,
        )
        .expect("first upsert");
        save_layout_rows(
            &conn,
            "asset-1",
            &regions_json,
            &blocks_json,
            &payload.model,
            payload.image_width,
            payload.image_height,
            None,
        )
        .expect("second upsert");

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM layouts WHERE asset_id = ?1",
                ["asset-1"],
                |row| row.get(0),
            )
            .expect("count row");
        assert_eq!(count, 1, "layout upsert should keep one row per asset");

        let blocks_json: String = conn
            .query_row(
                "SELECT blocks FROM layouts WHERE asset_id = ?1",
                ["asset-1"],
                |row| row.get(0),
            )
            .expect("blocks json");
        assert!(blocks_json.contains("texto"));

        delete_layout(&conn, "asset-1").expect("delete layout");
        let remaining: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM layouts WHERE asset_id = ?1",
                ["asset-1"],
                |row| row.get(0),
            )
            .expect("remaining row count");
        assert_eq!(remaining, 0);
    }

    /// P5b forward-only deterministic sync ids: re-saving an extraction for the
    /// same asset must converge to ONE row keyed by the deterministic id
    /// `ext-{asset_id}` (UPDATE), and the sync_oplog must record an UPDATE
    /// (`op='U'`) with NO DELETE tombstone — the #21 regression guard that an
    /// `INSERT OR REPLACE` (DELETE+INSERT) would have tripped.
    #[test]
    fn save_extraction_uses_deterministic_id_and_updates_without_tombstone() {
        use crate::sync::capture::ensure_capture;
        use crate::sync::test_support::{new_synced_test_db, set_session_with_capture};

        let conn = new_synced_test_db();
        ensure_capture(&conn).expect("ensure capture");
        set_session_with_capture(&conn);

        // Seed the asset the extraction references (FK target).
        conn.execute(
            "INSERT INTO collections(id,name,created_at,updated_at) VALUES('c1','C',1,1)",
            [],
        )
        .expect("seed collection");
        conn.execute(
            "INSERT INTO items(id,title,collection_id,created_at,updated_at) VALUES('i1','A','c1',1,1)",
            [],
        )
        .expect("seed item");
        conn.execute(
            "INSERT INTO assets(id,item_id,path,type,created_at) VALUES('a1','i1','/p','image',1)",
            [],
        )
        .expect("seed asset");
        conn.execute(
            "INSERT INTO llm_results(id,target_id,target_type,job_type,result,created_at)
             VALUES('llm-a1','a1','asset','correct_ocr','corrected text',1)",
            [],
        )
        .expect("seed stale OCR correction");
        crate::llm::ocr_correction::ensure_schema(&conn).expect("ensure OCR backup schema");
        conn.execute(
            "INSERT INTO ocr_correction_backups(asset_id, original_text_content, created_at)
             VALUES('a1', 'original text', 1)",
            [],
        )
        .expect("seed stale OCR backup");
        // Start from a clean oplog so we only observe the save_extraction ops.
        conn.execute_batch("DELETE FROM sync_oplog;")
            .expect("clear oplog");

        // First save — INSERT.
        save_extraction(&conn, "a1", "first text", "ocr").expect("first save");
        // Second save for the SAME asset — must UPDATE the single row, not append.
        save_extraction(&conn, "a1", "second text", "ocr").expect("second save");

        // Exactly one row, carrying the deterministic id.
        let (id, text): (String, String) = conn
            .query_row(
                "SELECT id, text_content FROM extractions WHERE asset_id = 'a1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .expect("extraction row");
        assert_eq!(id, "ext-a1", "id must be deterministic ext-{{asset_id}}");
        assert_eq!(text, "second text", "second save must UPDATE the row");
        let row_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM extractions WHERE asset_id = 'a1'",
                [],
                |r| r.get(0),
            )
            .expect("count");
        assert_eq!(row_count, 1, "deterministic id must converge to one row");
        let correction_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_results
                 WHERE target_id = 'a1' AND target_type = 'asset' AND job_type = 'correct_ocr'",
                [],
                |r| r.get(0),
            )
            .expect("count stale OCR corrections");
        assert_eq!(
            correction_count, 0,
            "a new OCR extraction must invalidate its previous correction"
        );
        let backup_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM ocr_correction_backups WHERE asset_id = 'a1'",
                [],
                |row| row.get(0),
            )
            .expect("count stale OCR backups");
        assert_eq!(
            backup_count, 0,
            "a new OCR extraction must invalidate its original backup"
        );

        // sync_oplog must show an UPDATE for ext-a1 and NO DELETE tombstone:
        // ON CONFLICT(asset_id) DO UPDATE fires the AFTER UPDATE trigger ('U'),
        // never the AFTER DELETE trigger ('D') that INSERT OR REPLACE would.
        let deletes: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_oplog
                 WHERE table_name='extractions' AND row_id='ext-a1' AND op='D'",
                [],
                |r| r.get(0),
            )
            .expect("count deletes");
        assert_eq!(
            deletes, 0,
            "upsert must NOT emit a DELETE tombstone (#21 guard)"
        );
        let updates: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_oplog
                 WHERE table_name='extractions' AND row_id='ext-a1' AND op='U'",
                [],
                |r| r.get(0),
            )
            .expect("count updates");
        assert!(
            updates >= 1,
            "the second save must emit an UPDATE op for ext-a1"
        );
    }

    #[test]

    fn test_glm_response_to_processed_output_uses_markdown_and_maps_layout() {
        let response = GlmOcrResponse {
            id: Some("task-1".to_string()),
            created: Some(1),
            model: Some("GLM-OCR".to_string()),
            md_results: "# Título\n\nTexto".to_string(),
            layout_details: vec![vec![
                GlmOcrLayoutDetail {
                    index: Some(1),
                    label: Some("text".to_string()),
                    bbox_2d: vec![0.1, 0.2, 0.5, 0.4],
                    content: Some("Título".to_string()),
                    height: Some(1000),
                    width: Some(800),
                },
                GlmOcrLayoutDetail {
                    index: Some(2),
                    label: Some("table".to_string()),
                    bbox_2d: vec![0.2, 0.5, 0.8, 0.9],
                    content: Some("<table><tr><td>a</td></tr></table>".to_string()),
                    height: Some(1000),
                    width: Some(800),
                },
            ]],
            data_info: None,
            request_id: Some("req-1".to_string()),
        };

        let output = glm_response_to_processed_output(&response, "glm_ocr").expect("glm output");

        assert_eq!(output.ocr.text, "# Título\n\nTexto");
        assert_eq!(output.ocr.method, "glm_ocr");
        assert_eq!(output.layout.as_ref().expect("layout").blocks.len(), 2);
        assert_eq!(
            output.layout.as_ref().expect("layout").blocks[0].label,
            "title"
        );
        assert_eq!(
            output.layout.as_ref().expect("layout").blocks[1].label,
            "table"
        );
        assert_eq!(output.layout.as_ref().expect("layout").image_width, 800);
        assert_eq!(output.layout.as_ref().expect("layout").image_height, 1000);
    }

    fn decoded_payload(payload: &str) -> Vec<u8> {
        let (_, data) = payload.split_once(";base64,").expect("data url");
        base64::engine::general_purpose::STANDARD
            .decode(data)
            .expect("base64")
    }

    #[test]
    fn an_image_goes_to_glm_ocr_with_the_layout_margin() {
        let page = image::RgbImage::from_pixel(200, 100, image::Rgb([240, 240, 240]));
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(page)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();

        let (payload, margin) = glm_ocr_payload(png.get_ref()).expect("payload");

        assert!(payload.starts_with("data:image/png;base64,"));
        let sent = image::load_from_memory(&decoded_payload(&payload)).unwrap();
        assert_eq!((sent.width(), sent.height()), (240, 120));
        let margin = margin.expect("an image is padded");
        assert_eq!(
            (margin.dx, margin.dy, margin.width, margin.height),
            (20, 10, 200, 100)
        );
    }

    #[test]
    fn a_pdf_goes_to_glm_ocr_unchanged() {
        let pdf = b"%PDF-1.7\n%stub".to_vec();

        let (payload, margin) = glm_ocr_payload(&pdf).expect("payload");

        assert!(margin.is_none());
        assert_eq!(decoded_payload(&payload), pdf);
    }

    fn glm_pdf_page_response(page_texts: &[&str]) -> GlmOcrResponse {
        GlmOcrResponse {
            id: Some("task-pdf".to_string()),
            created: None,
            model: Some("glm-ocr".to_string()),
            md_results: "document-level markdown must never be split".to_string(),
            layout_details: page_texts
                .iter()
                .map(|text| {
                    vec![GlmOcrLayoutDetail {
                        index: Some(1),
                        label: Some("text".to_string()),
                        bbox_2d: vec![0.0, 0.0, 1.0, 1.0],
                        content: Some((*text).to_string()),
                        height: Some(100),
                        width: Some(80),
                    }]
                })
                .collect(),
            data_info: Some(glm_ocr::GlmOcrDataInfo {
                num_pages: Some(page_texts.len() as u32),
                pages: page_texts
                    .iter()
                    .map(|_| glm_ocr::GlmOcrPageInfo {
                        width: 80,
                        height: 100,
                    })
                    .collect(),
            }),
            request_id: None,
        }
    }

    #[test]
    fn glm_page_texts_map_one_text_per_page_in_order() {
        let mut response = glm_pdf_page_response(&["first page", "second page"]);
        response.layout_details[0].push(GlmOcrLayoutDetail {
            index: Some(0),
            label: Some("text".to_string()),
            bbox_2d: Vec::new(),
            content: Some("# Heading".to_string()),
            height: None,
            width: None,
        });
        // A page with only a figure has no text but still occupies its slot.
        response.layout_details.push(vec![GlmOcrLayoutDetail {
            index: Some(1),
            label: Some("image".to_string()),
            bbox_2d: Vec::new(),
            content: Some("![](page=2)".to_string()),
            height: None,
            width: None,
        }]);
        response.data_info = None;

        let texts = glm_response_to_page_texts(&response, 3).expect("page texts");

        assert_eq!(texts, vec!["## Heading\n\nfirst page", "second page", ""]);
    }

    #[test]
    fn glm_page_texts_refuse_a_range_that_disagrees_with_the_response() {
        let response = glm_pdf_page_response(&["only page"]);
        assert!(glm_response_to_page_texts(&response, 2).is_err());
        let mut lying = glm_pdf_page_response(&["a", "b"]);
        lying.data_info.as_mut().unwrap().num_pages = Some(5);
        assert!(glm_response_to_page_texts(&lying, 2).is_err());
    }

    #[test]
    fn glm_pdf_page_output_isolated_and_ordered_for_one_and_many_pages() {
        let one_page = glm_response_to_pdf_page_outputs(
            &glm_pdf_page_response(&["only page"]),
            1,
            "pdf_glm_ocr",
        )
        .expect("one page output");
        assert_eq!(one_page[0].ocr.text, "only page");
        assert_eq!(
            one_page[0].layout.as_ref().expect("layout").blocks[0].page,
            1
        );

        let pages = glm_response_to_pdf_page_outputs(
            &glm_pdf_page_response(&["first page", "second page", "third page"]),
            3,
            "pdf_glm_ocr",
        )
        .expect("multi-page output");
        assert_eq!(
            pages
                .iter()
                .map(|page| page.ocr.text.as_str())
                .collect::<Vec<_>>(),
            vec!["first page", "second page", "third page"]
        );
        assert!(pages
            .iter()
            .all(|page| !page.ocr.text.contains("document-level markdown")));
        assert!(pages
            .iter()
            .all(|page| page.layout.as_ref().expect("layout").blocks.len() == 1));
    }

    #[test]
    fn a_window_page_without_text_blocks_is_left_out_without_failing_the_window() {
        let response = glm_pdf_page_response(&["first page", "   ", "third page"]);

        let pages = glm_window_page_outputs(&response, 3, "pdf_glm_ocr").expect("window");

        assert_eq!(pages.len(), 3);
        assert_eq!(pages[0].as_ref().expect("page 1").ocr.text, "first page");
        assert!(pages[1].is_none(), "an empty page falls back on its own");
        assert_eq!(pages[2].as_ref().expect("page 3").ocr.text, "third page");
        let layout = pages[2].as_ref().unwrap().layout.as_ref().expect("layout");
        assert_eq!(layout.blocks[0].page, 1, "each page's layout is its own");
        assert_eq!(pages[2].as_ref().unwrap().ocr.method, "pdf_glm_ocr");
    }

    #[test]
    fn a_window_whose_page_count_disagrees_is_refused() {
        let response = glm_pdf_page_response(&["first page", "second page"]);
        assert!(glm_window_page_outputs(&response, 3, "pdf_glm_ocr").is_err());
    }

    #[test]
    fn glm_pdf_100_page_response_preserves_page_order() {
        let texts = (1..=100)
            .map(|page| format!("page {page}"))
            .collect::<Vec<_>>();
        let text_refs = texts.iter().map(String::as_str).collect::<Vec<_>>();
        let response = glm_pdf_page_response(&text_refs);
        let pages =
            glm_response_to_pdf_page_outputs(&response, MAX_GLM_PDF_PAGE_COUNT, "pdf_glm_ocr")
                .expect("100 page output");
        assert_eq!(pages.len(), MAX_GLM_PDF_PAGE_COUNT);
        assert_eq!(pages[0].ocr.text, "page 1");
        assert_eq!(pages[99].ocr.text, "page 100");
    }

    #[test]
    fn glm_pdf_page_output_rejects_count_and_page_local_content_mismatches() {
        let response = glm_pdf_page_response(&["first page", "second page"]);
        assert!(glm_response_to_pdf_page_outputs(&response, 1, "pdf_glm_ocr").is_err());

        let missing_local_content = glm_pdf_page_response(&["   "]);
        let error = glm_response_to_pdf_page_outputs(&missing_local_content, 1, "pdf_glm_ocr")
            .expect_err("document markdown must not fill an empty page");
        assert!(error.contains("page-local textual layout blocks"));

        let aggregate = glm_response_to_processed_output(&missing_local_content, "pdf_glm_ocr")
            .expect("valid GLM aggregate must remain available after split rejection");
        assert_eq!(
            aggregate.ocr.text,
            "document-level markdown must never be split"
        );
    }

    #[test]
    #[cfg(not(feature = "paddle-ocr"))]
    fn lean_glm_worker_initializes_pdfium_only_for_pdf_page_assets() {
        let initializations = std::cell::Cell::new(0);
        assert!(initialize_pdfium_for_pdf(b"%PDF-1.7", || {
            initializations.set(initializations.get() + 1)
        }));
        assert!(!initialize_pdfium_for_pdf(b"\x89PNG\r\n\x1a\n", || {
            initializations.set(initializations.get() + 1)
        }));
        assert_eq!(initializations.get(), 1);
    }

    #[test]
    #[cfg(feature = "paddle-ocr")]
    fn pro_local_pdf_fallback_initializes_pdfium_only_for_pdf_assets() {
        let initializations = std::cell::Cell::new(0);
        assert!(initialize_pdfium_for_pdf(b"%PDF-1.7", || {
            initializations.set(initializations.get() + 1)
        }));
        assert!(!initialize_pdfium_for_pdf(b"\x89PNG\r\n\x1a\n", || {
            initializations.set(initializations.get() + 1)
        }));
        assert_eq!(initializations.get(), 1);
    }

    #[test]
    fn test_glm_response_promotes_markdown_heading_inside_wrapped_html() {
        let response = GlmOcrResponse {
            id: None,
            created: None,
            model: None,
            md_results: "<div align=\"center\">\n\n# MAR DEL PLATA: Lucha en la industria del pescado\n\n</div>".to_string(),
            layout_details: vec![vec![GlmOcrLayoutDetail {
                index: Some(1),
                label: Some("text".to_string()),
                bbox_2d: vec![0.1, 0.1, 0.4, 0.1],
                content: Some("MAR DEL PLATA: Lucha en la industria del pescado".to_string()),
                height: Some(1000),
                width: Some(800),
            }]],
            data_info: None,
            request_id: None,
        };

        let output = glm_response_to_processed_output(&response, "glm_ocr").expect("glm output");
        assert_eq!(
            output.layout.as_ref().expect("layout").blocks[0].label,
            "title"
        );
        assert_eq!(
            output.layout.as_ref().expect("layout").regions[0].category,
            "title"
        );
    }

    #[test]
    fn test_glm_response_promotes_multiline_centered_heading_lines_to_title() {
        let response = GlmOcrResponse {
            id: None,
            created: None,
            model: None,
            md_results: "<div align=\"center\">\n\n# Trabajadores del Pescado\n\nRechazan una Impugnación\n\n</div>".to_string(),
            layout_details: vec![vec![
                GlmOcrLayoutDetail {
                    index: Some(1),
                    label: Some("text".to_string()),
                    bbox_2d: vec![0.1, 0.1, 0.4, 0.1],
                    content: Some("Trabajadores del Pescado".to_string()),
                    height: Some(1000),
                    width: Some(800),
                },
                GlmOcrLayoutDetail {
                    index: Some(2),
                    label: Some("text".to_string()),
                    bbox_2d: vec![0.1, 0.22, 0.45, 0.1],
                    content: Some("Rechazan una Impugnación".to_string()),
                    height: Some(1000),
                    width: Some(800),
                },
            ]],
            data_info: None,
            request_id: None,
        };

        let output = glm_response_to_processed_output(&response, "glm_ocr").expect("glm output");
        let layout = output.layout.as_ref().expect("layout");
        assert_eq!(layout.blocks[0].label, "title");
        assert_eq!(layout.blocks[1].label, "title");
        assert_eq!(layout.regions[0].category, "title");
        assert_eq!(layout.regions[1].category, "title");
    }

    #[test]
    fn test_glm_response_promotes_heading_when_html_precedes_markdown_on_same_line() {
        let response = GlmOcrResponse {
            id: None,
            created: None,
            model: None,
            md_results: "<div align=\"center\"> ## Trabajadores del Pescado </div>".to_string(),
            layout_details: vec![vec![GlmOcrLayoutDetail {
                index: Some(1),
                label: Some("text".to_string()),
                bbox_2d: vec![663.0, 521.0, 1323.0, 592.0],
                content: Some("## Trabajadores del Pescado".to_string()),
                height: Some(4950),
                width: Some(3825),
            }]],
            data_info: None,
            request_id: None,
        };

        let output = glm_response_to_processed_output(&response, "glm_ocr").expect("glm output");
        let layout = output.layout.as_ref().expect("layout");
        assert_eq!(layout.blocks[0].label, "title");
        assert_eq!(layout.regions[0].category, "title");
    }

    #[test]
    fn test_glm_bbox_conversion_supports_xywh_shape() {
        let bbox = normalized_bbox_to_pixels(
            &GlmOcrLayoutDetail {
                index: Some(1),
                label: Some("text".to_string()),
                bbox_2d: vec![0.1, 0.2, 0.05, 0.04],
                content: Some("Texto".to_string()),
                height: Some(1000),
                width: Some(800),
            },
            800,
            1000,
        )
        .expect("bbox");

        assert_eq!(bbox.x, 80);
        assert_eq!(bbox.y, 200);
        assert_eq!(bbox.width, 40);
        assert_eq!(bbox.height, 40);
    }

    #[test]
    fn test_glm_bbox_conversion_supports_absolute_xywh_shape() {
        let bbox = normalized_bbox_to_pixels(
            &GlmOcrLayoutDetail {
                index: Some(1),
                label: Some("text".to_string()),
                bbox_2d: vec![1726.0, 2880.0, 640.0, 180.0],
                content: Some("Texto".to_string()),
                height: Some(3508),
                width: Some(2480),
            },
            2480,
            3508,
        )
        .expect("bbox");

        assert_eq!(bbox.x, 1726);
        assert_eq!(bbox.y, 2880);
        assert_eq!(bbox.width, 640);
        assert_eq!(bbox.height, 180);
    }

    #[test]
    fn test_glm_response_has_useful_content_detects_empty_responses() {
        let empty = GlmOcrResponse {
            id: None,
            created: None,
            model: None,
            md_results: "   ".to_string(),
            layout_details: vec![vec![GlmOcrLayoutDetail {
                index: Some(1),
                label: Some("image".to_string()),
                bbox_2d: vec![0.0, 0.0, 1.0, 1.0],
                content: Some("https://example.com/image.png".to_string()),
                height: Some(10),
                width: Some(10),
            }]],
            data_info: None,
            request_id: None,
        };

        let useful = GlmOcrResponse {
            id: None,
            created: None,
            model: None,
            md_results: " ".to_string(),
            layout_details: vec![vec![GlmOcrLayoutDetail {
                index: Some(1),
                label: Some("text".to_string()),
                bbox_2d: vec![0.0, 0.0, 1.0, 1.0],
                content: Some("hola".to_string()),
                height: Some(10),
                width: Some(10),
            }]],
            data_info: None,
            request_id: None,
        };

        assert!(!glm_response_has_useful_content(&empty));
        assert!(glm_response_has_useful_content(&useful));
    }

    #[test]
    fn a_well_formed_empty_response_converts_to_an_empty_success() {
        // The batch path publishes this as outcome `no_text`: the task
        // completes (no retry), the batch counts it resolved, eligibility
        // reads it as done, and it is never re-admitted.
        for md in ["", "   ", "\n\t  \n"] {
            let response = GlmOcrResponse {
                id: None,
                created: None,
                model: Some("glm-ocr".to_string()),
                md_results: md.to_string(),
                layout_details: vec![vec![]],
                data_info: None,
                request_id: None,
            };
            assert!(!glm_response_has_useful_content(&response));
            let output =
                glm_response_to_processed_output(&response, "glm_ocr").expect("empty success");
            assert!(output.ocr.text.trim().is_empty());
            assert!(output.layout.is_none());
        }
    }

    #[cfg(feature = "paddle-ocr")]
    #[test]
    fn ocr_light_stays_on_v5_latin_whatever_the_settings_say() {
        use super::paddle::RecProfile::V5Latin;
        use super::ppocr_v6_local::{models_dir, FILES};
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("entropia.sqlite");
        rusqlite::Connection::open(&db_path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO app_settings VALUES ('ocrl_profile', 'v6_tiny'), ('ocrl_engine', 'tiny');",
            )
            .unwrap();
        let v6_dir = models_dir(&db_path);
        std::fs::create_dir_all(&v6_dir).unwrap();
        for file in FILES {
            std::fs::write(v6_dir.join(file.filename), vec![0_u8; file.size as usize]).unwrap();
        }
        assert_eq!(super::desired_light_profile(&db_path), V5Latin);
    }

    #[cfg(feature = "paddle-ocr")]
    #[test]
    fn resolve_paddle_model_dir_prefers_managed_runtime_assets() {
        let runtime_dir = tempfile::tempdir().expect("runtime dir");
        let manifest_dir = tempfile::tempdir().expect("manifest dir");
        let managed_models = runtime_dir
            .path()
            .join("resources")
            .join("models")
            .join("ocr");
        std::fs::create_dir_all(&managed_models).expect("create model dir");

        let resolved = resolve_paddle_model_dir_from_roots(
            Some(runtime_dir.path()),
            None,
            manifest_dir.path(),
        );

        assert_eq!(resolved, managed_models);
    }

    #[cfg(feature = "paddle-ocr")]
    #[test]
    fn resolve_paddle_model_dir_uses_installed_resources_without_runtime() {
        let install_dir = tempfile::tempdir().expect("install dir");
        let manifest_dir = tempfile::tempdir().expect("manifest dir");
        let bundled_models = install_dir
            .path()
            .join("resources")
            .join("models")
            .join("ocr");
        std::fs::create_dir_all(&bundled_models).expect("create model dir");

        let resolved = resolve_paddle_model_dir_from_roots(
            None,
            Some(install_dir.path()),
            manifest_dir.path(),
        );

        assert_eq!(resolved, bundled_models);
    }

    #[test]
    fn managed_runtime_root_for_ocr_bootstraps_before_resolving_assets() {
        let calls = RefCell::new(Vec::new());
        let expected = PathBuf::from("/tmp/runtime-ready");

        let resolved = managed_runtime_root_for_ocr_with(
            || {
                calls.borrow_mut().push("ensure_ready");
                Ok(RuntimeStatus {
                    state: RuntimeState::Healthy,
                    pack_version: Some("2026.05.0".to_string()),
                    repair_needed: false,
                    repair_available: true,
                    summary: "Runtime listo".to_string(),
                    blocked_capabilities: vec![],
                    details: vec![],
                    guidance: vec![],
                    bootstrap_eligible: false,
                    bootstrap_required: false,
                    blocked_reason: None,
                    active_operation: None,
                })
            },
            || {
                calls.borrow_mut().push("hydrated_root");
                Ok(Some(expected.clone()))
            },
        )
        .expect("runtime resolution should succeed");

        assert_eq!(resolved, Some(expected));
        assert_eq!(calls.into_inner(), vec!["ensure_ready", "hydrated_root"]);
    }

    #[test]
    fn managed_runtime_root_for_ocr_stays_blocked_when_bootstrap_cannot_prepare_runtime() {
        let calls = RefCell::new(Vec::new());

        let resolved = managed_runtime_root_for_ocr_with(
            || {
                calls.borrow_mut().push("ensure_ready");
                Ok(RuntimeStatus {
                    state: RuntimeState::BlockedSourceUnavailable,
                    pack_version: Some("2026.05.0".to_string()),
                    repair_needed: false,
                    repair_available: false,
                    summary: "No hay una fuente confiable disponible para bootstrap".to_string(),
                    blocked_capabilities: vec![RuntimeCapability::Ocr],
                    details: vec!["manifest remoto no publicado".to_string()],
                    guidance: vec!["Reintentá cuando exista una fuente firmada".to_string()],
                    bootstrap_eligible: false,
                    bootstrap_required: true,
                    blocked_reason: None,
                    active_operation: None,
                })
            },
            || {
                calls.borrow_mut().push("hydrated_root");
                Ok(Some(PathBuf::from("/tmp/stale-runtime")))
            },
        )
        .expect("blocked runtime should not raise transport errors");

        assert_eq!(resolved, None);
        assert_eq!(calls.into_inner(), vec!["ensure_ready"]);
    }

    // ── GLM 1214 single-file scaled retry ──────────────────────────────
    //
    // Controlled HTTP through the existing client mock endpoint
    // (`GlmOcrClient::with_endpoint`): a local TCP server answers with
    // canned statuses so the first request (original bytes) and the optional
    // second request (scaled copy) are both observed. Numeric and string
    // 1214 codes must both trigger the retry; anything else must leave the
    // single request standing.

    fn serve_glm_replies(
        replies: Vec<(u16, &'static str, &'static str)>,
    ) -> (String, std::thread::JoinHandle<Vec<String>>) {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let endpoint = format!("http://{}/layout_parsing", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let mut raws = Vec::new();
            for (index, (status, reason, body)) in replies.into_iter().enumerate() {
                if index > 0 {
                    listener.set_nonblocking(true).expect("nonblocking");
                    let deadline =
                        std::time::Instant::now() + std::time::Duration::from_millis(800);
                    let stream = loop {
                        match listener.accept() {
                            Ok((stream, _)) => break Some(stream),
                            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                                if std::time::Instant::now() >= deadline {
                                    break None;
                                }
                                std::thread::sleep(std::time::Duration::from_millis(10));
                            }
                            Err(error) => panic!("accept: {error}"),
                        }
                    };
                    let Some(mut stream) = stream else {
                        break;
                    };
                    stream.set_nonblocking(false).expect("back to blocking");
                    raws.push(read_glm_request(&mut stream));
                    let response = format!(
                        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    stream.write_all(response.as_bytes()).expect("write");
                } else {
                    let (mut stream, _) = listener.accept().expect("accept");
                    raws.push(read_glm_request(&mut stream));
                    let response = format!(
                        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    stream.write_all(response.as_bytes()).expect("write");
                }
            }
            raws
        });
        (endpoint, handle)
    }

    fn read_glm_request(stream: &mut std::net::TcpStream) -> String {
        use std::io::Read;
        let mut raw = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let read = stream.read(&mut chunk).expect("read");
            raw.extend_from_slice(&chunk[..read]);
            let text = String::from_utf8_lossy(&raw).to_string();
            if let Some(split) = text.find("\r\n\r\n") {
                let length: usize = text[..split]
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|value| value.trim().parse().unwrap())
                    })
                    .unwrap_or(0);
                if raw.len() >= split + 4 + length {
                    break;
                }
            }
            if read == 0 {
                break;
            }
        }
        String::from_utf8_lossy(&raw).to_string()
    }

    fn glm_request_json(raw: &str) -> serde_json::Value {
        let body = raw.split("\r\n\r\n").nth(1).expect("body");
        serde_json::from_str(body).expect("json body")
    }

    fn decode_glm_file_payload(file: &str) -> Vec<u8> {
        use base64::Engine;
        let prefix = "data:application/pdf;base64,";
        let encoded = file.strip_prefix(prefix).expect("pdf data url");
        base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .expect("base64 pdf")
    }

    fn test_single_page_pdf(width: i64, height: i64) -> Vec<u8> {
        use lopdf::{dictionary, Document, Object, Stream};
        let mut document = Document::with_version("1.5");
        let content_id = document.add_object(Stream::new(
            dictionary! {},
            b"BT /F1 12 Tf 10 10 Td (x) Tj ET".to_vec(),
        ));
        let pages_id = document.new_object_id();
        let page_id = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), Object::Integer(width), Object::Integer(height)],
            "Contents" => content_id,
        });
        document.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![Object::Reference(page_id)],
                "Count" => 1,
            }),
        );
        let catalog_id = document.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        document.trailer.set("Root", catalog_id);
        let mut bytes = Vec::new();
        document.save_to(&mut bytes).expect("serialize test pdf");
        bytes
    }

    fn test_two_page_pdf() -> Vec<u8> {
        use lopdf::{dictionary, Document, Object, Stream};
        let mut document = Document::with_version("1.5");
        let pages_id = document.new_object_id();
        let mut kids = Vec::new();
        for _ in 0..2 {
            let content_id = document.add_object(Stream::new(
                dictionary! {},
                b"BT /F1 12 Tf 10 10 Td (x) Tj ET".to_vec(),
            ));
            let page_id = document.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                "Contents" => content_id,
            });
            kids.push(Object::Reference(page_id));
        }
        document.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids,
                "Count" => 2,
            }),
        );
        let catalog_id = document.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        document.trailer.set("Root", catalog_id);
        let mut bytes = Vec::new();
        document.save_to(&mut bytes).expect("serialize test pdf");
        bytes
    }

    const GLM_SUCCESS: &str =
        r#"{"md_results":"hola","layout_details":[],"data_info":{"num_pages":1}}"#;

    #[test]
    fn glm_1214_retry_sends_original_first_then_scaled_once() {
        let original = test_single_page_pdf(3488, 4960);
        let scaled = crate::ocr::pdf::scaled_glm_page(&original).expect("scales");
        assert_ne!(original, scaled, "the retry must send different bytes");
        let first_error = r#"{"error":{"code":1214,"message":"page image too large original"}}"#;
        let (endpoint, server) = serve_glm_replies(vec![
            (400, "Bad Request", first_error),
            (200, "OK", GLM_SUCCESS),
        ]);
        let client = glm_ocr::GlmOcrClient::new("test-key".to_string()).with_endpoint(endpoint);

        let (response, expected) =
            tauri::async_runtime::block_on(glm_pdf_range_response(&client, &original, 1, 1))
                .expect("retry succeeds");

        assert_eq!(expected, 1);
        assert_eq!(response.md_results, "hola");
        let raws = server.join().expect("server");
        assert_eq!(raws.len(), 2, "original plus exactly one scaled retry");
        let first_json = glm_request_json(&raws[0]);
        let second_json = glm_request_json(&raws[1]);
        assert_eq!(first_json["model"], "glm-ocr");
        assert!(
            first_json.get("start_page_id").is_none() && first_json.get("end_page_id").is_none(),
            "single-file requests carry no page fields"
        );
        assert_eq!(
            decode_glm_file_payload(first_json["file"].as_str().expect("file")),
            original,
            "the 1st payload is the original bytes, unchanged"
        );
        assert_eq!(
            decode_glm_file_payload(second_json["file"].as_str().expect("file")),
            scaled,
            "the 2nd payload is the scaled copy"
        );
    }

    #[test]
    fn glm_1214_string_code_retries_once() {
        let original = test_single_page_pdf(3488, 4960);
        let scaled = crate::ocr::pdf::scaled_glm_page(&original).expect("scales");
        let (endpoint, server) = serve_glm_replies(vec![
            (
                400,
                "Bad Request",
                r#"{"error":{"code":"1214","message":"page image too large"}}"#,
            ),
            (200, "OK", GLM_SUCCESS),
        ]);
        let client = glm_ocr::GlmOcrClient::new("test-key".to_string()).with_endpoint(endpoint);

        tauri::async_runtime::block_on(glm_pdf_range_response(&client, &original, 1, 1))
            .expect("string 1214 retries");

        let raws = server.join().expect("server");
        assert_eq!(raws.len(), 2);
        assert_eq!(
            decode_glm_file_payload(glm_request_json(&raws[0])["file"].as_str().expect("file")),
            original
        );
        assert_eq!(
            decode_glm_file_payload(glm_request_json(&raws[1])["file"].as_str().expect("file")),
            scaled
        );
    }

    #[test]
    fn glm_1214_retry_failure_preserves_the_original_error() {
        let original = test_single_page_pdf(3488, 4960);
        let (endpoint, server) = serve_glm_replies(vec![
            (
                400,
                "Bad Request",
                r#"{"error":{"code":1214,"message":"original-too-large"}}"#,
            ),
            (
                400,
                "Bad Request",
                r#"{"error":{"code":"1214","message":"scaled-also-too-large"}}"#,
            ),
        ]);
        let client = glm_ocr::GlmOcrClient::new("test-key".to_string()).with_endpoint(endpoint);

        let error =
            tauri::async_runtime::block_on(glm_pdf_range_response(&client, &original, 1, 1))
                .expect_err("both attempts fail");

        assert!(error.contains("original-too-large"), "{error}");
        assert!(!error.contains("scaled-also-too-large"), "{error}");
        let raws = server.join().expect("server");
        assert_eq!(raws.len(), 2, "no loop: exactly one retry, then stop");
    }

    #[test]
    fn glm_range_requests_never_retry_on_1214() {
        let two = test_two_page_pdf();
        let (endpoint, server) = serve_glm_replies(vec![
            (
                400,
                "Bad Request",
                r#"{"error":{"code":1214,"message":"page image too large"}}"#,
            ),
            (200, "OK", GLM_SUCCESS),
        ]);
        let client = glm_ocr::GlmOcrClient::new("test-key".to_string()).with_endpoint(endpoint);

        let error = tauri::async_runtime::block_on(glm_pdf_range_response(&client, &two, 1, 1))
            .expect_err("range 1214 must fail");

        assert!(error.contains("1214"), "{error}");
        let raws = server.join().expect("server");
        assert_eq!(raws.len(), 1, "range requests send no further requests");
        let json = glm_request_json(&raws[0]);
        assert_eq!(json["start_page_id"], 1);
        assert_eq!(json["end_page_id"], 1);
    }

    #[test]
    fn glm_non_1214_errors_never_retry() {
        let small = test_single_page_pdf(595, 842);
        let (endpoint, server) = serve_glm_replies(vec![
            (
                400,
                "Bad Request",
                r#"{"error":{"code":"1001","message":"bad file"}}"#,
            ),
            (200, "OK", GLM_SUCCESS),
        ]);
        let client = glm_ocr::GlmOcrClient::new("test-key".to_string()).with_endpoint(endpoint);

        let error = tauri::async_runtime::block_on(glm_pdf_range_response(&client, &small, 1, 1))
            .expect_err("non-1214 must fail");

        assert!(!glm_ocr::is_glm_page_too_large_error(&error), "{error}");
        let raws = server.join().expect("server");
        assert_eq!(raws.len(), 1, "other errors send no further requests");
    }

    #[test]
    fn glm_1214_without_scalable_geometry_does_not_retry() {
        let small = test_single_page_pdf(595, 842);
        assert_eq!(
            crate::ocr::pdf::scaled_glm_page(&small),
            None,
            "a letter page has nothing to scale"
        );
        let (endpoint, server) = serve_glm_replies(vec![
            (
                400,
                "Bad Request",
                r#"{"error":{"code":1214,"message":"page image too large"}}"#,
            ),
            (200, "OK", GLM_SUCCESS),
        ]);
        let client = glm_ocr::GlmOcrClient::new("test-key".to_string()).with_endpoint(endpoint);

        let error = tauri::async_runtime::block_on(glm_pdf_range_response(&client, &small, 1, 1))
            .expect_err("helper None must fail");

        assert!(error.contains("1214"), "{error}");
        let raws = server.join().expect("server");
        assert_eq!(raws.len(), 1, "helper None sends no further requests");
    }

    #[test]
    fn glm_1214_multi_page_whole_file_does_not_retry_when_helper_refuses() {
        let two = test_two_page_pdf();
        assert_eq!(
            crate::ocr::pdf::scaled_glm_page(&two),
            None,
            "only single pages scale"
        );
        let (endpoint, server) = serve_glm_replies(vec![
            (
                400,
                "Bad Request",
                r#"{"error":{"code":1214,"message":"page image too large"}}"#,
            ),
            (200, "OK", GLM_SUCCESS),
        ]);
        let client = glm_ocr::GlmOcrClient::new("test-key".to_string()).with_endpoint(endpoint);

        let error = tauri::async_runtime::block_on(glm_pdf_range_response(&client, &two, 1, 2))
            .expect_err("multi-page helper None must fail");

        assert!(error.contains("1214"), "{error}");
        let raws = server.join().expect("server");
        assert_eq!(raws.len(), 1, "helper None sends no further requests");
    }

    #[test]
    fn glm_non_pdf_bytes_skip_without_any_request() {
        let client = glm_ocr::GlmOcrClient::new("test-key".to_string())
            .with_endpoint("http://127.0.0.1:1/layout_parsing".to_string());

        let error =
            tauri::async_runtime::block_on(glm_pdf_range_response(&client, b"not a pdf", 1, 1))
                .expect_err("non-PDF cannot count pages");

        assert!(error.contains("cannot count PDF pages"), "{error}");
    }

    #[test]
    fn glm_over_limit_pdfs_skip_without_any_request() {
        let mut oversized = vec![0u8; MAX_GLM_PDF_REQUEST_BYTES + 1];
        oversized[..5].copy_from_slice(b"%PDF-");
        let client = glm_ocr::GlmOcrClient::new("test-key".to_string())
            .with_endpoint("http://127.0.0.1:1/layout_parsing".to_string());

        let error =
            tauri::async_runtime::block_on(glm_pdf_range_response(&client, &oversized, 1, 1))
                .expect_err("over-limit must fail before any request");

        assert!(error.contains("over the GLM-OCR 50 MB"), "{error}");
    }
}
