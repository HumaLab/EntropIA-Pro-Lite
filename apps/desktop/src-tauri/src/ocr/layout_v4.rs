// License: MIT OR Apache-2.0
// Official PaddlePaddle PP-DocLayoutV4 (D2RO + quad) detector, adapted from
// odd/research/ocrl-v4/f0-bench/src/layout.rs and src/mnn_multi.rs.

use image::{imageops::FilterType, DynamicImage};
use std::{ffi::c_int, ptr::NonNull};

#[cfg(test)]
pub(crate) mod tests;

const SIDE: u32 = 800;
const QUERIES: usize = 300;
const BOX_VALUES: usize = 10;
const SCORE_THRESHOLD: f32 = 0.4;
const MIN_SIDE: f32 = 4.0;
// The reference uses class-aware NMS at 50% IoU. Use the same threshold
// across compatible text classes, but retain separate metadata-only blocks.
const DUPLICATE_IOU: f32 = 0.5;
// Catch nested fragments missed by IoU; tolerate loose borders while leaving
// neighboring columns (which may overlap at their margins) separate.
const DUPLICATE_CONTAINMENT: f32 = 0.85;
// Near-identical boxes can be V4 aliases even under dissimilar labels, as in
// IMG_9120. A stricter IoU avoids conflating distinct neighboring regions.
const LABEL_ALIAS_IOU: f32 = 0.9;
// A title must span a majority of each column, not just graze the next one;
// allow slightly overlapping column boxes, but not two boxes in the same column.
const TITLE_COLUMN_COVERAGE: f32 = 0.5;
const COLUMN_MAX_OVERLAP: f32 = 0.2;
// Detected borders can touch or overlap slightly, as on IMG_9120.
const TITLE_COLUMN_MAX_VERTICAL_OVERLAP: f32 = 0.1;

const LABELS: &[&str] = &[
    "abstract",
    "algorithm",
    "aside_text",
    "chart",
    "content",
    "display_formula",
    "doc_title",
    "figure_title",
    "footer",
    "footer_image",
    "footnote",
    "formula_number",
    "header",
    "header_image",
    "image",
    "inline_formula",
    "number",
    "paragraph_title",
    "reference",
    "reference_content",
    "seal",
    "table",
    "text",
    "vertical_text",
    "vision_footnote",
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutBlock {
    /// Zero-based reading order, also the index in the returned block list.
    pub order: usize,
    pub label: &'static str,
    /// `[left, top, right, bottom]` in original image pixels.
    pub bbox: [f32; 4],
    /// Four `(x, y)` corners in model order, in original image pixels.
    pub quad: [f32; 8],
    /// Whether this entry owns a Tiny crop; the overlay always uses `bbox`.
    pub is_text: bool,
    pub ocr_bbox: [f32; 4],
    pub is_inset: bool,
}

#[repr(C)]
struct NativeSession {
    _opaque: [u8; 0],
}

unsafe extern "C" {
    fn entropia_layout_v4_create(
        model: *const u8,
        size: usize,
        threads: c_int,
    ) -> *mut NativeSession;
    fn entropia_layout_v4_destroy(session: *mut NativeSession);
    fn entropia_layout_v4_run(
        session: *mut NativeSession,
        pixels: *const f32,
        scale: *const f32,
        boxes: *mut f32,
        queries: *mut i32,
        relative: *mut f32,
        successor: *mut f32,
    ) -> c_int;
}

pub struct LayoutV4Engine {
    session: NonNull<NativeSession>,
}

// SAFETY: the engine is the only owner of its native handle, an
// `MNN::Interpreter` with one CPU session, and MNN ties neither to the thread
// that created it: MNN 3.4.1's core and CPU backend keep no thread-local
// state, and its worker threads belong to a process-wide pool a session joins,
// under the pool's mutex, only while it runs. Creating, running and destroying
// the session on different threads is therefore sound as long as the calls do
// not overlap, which `&mut self` and `Drop` ensure. Overlapping calls are not:
// they would share the session's input and output tensors. So the engine is
// `Send` and must never be `Sync`.
unsafe impl Send for LayoutV4Engine {}

impl LayoutV4Engine {
    /// Loads the official self-contained PP-DocLayoutV4 MNN model on CPU.
    pub(crate) fn from_bytes(model: &[u8], threads: usize) -> Result<Self, String> {
        let threads = match threads {
            0 => 4,
            n => c_int::try_from(n).map_err(|_| "PP-DocLayoutV4: invalid thread count")?,
        };
        // SAFETY: MNN copies the model before returning; the returned
        // handle (if non-null) is owned by this engine alone.
        let session = unsafe { entropia_layout_v4_create(model.as_ptr(), model.len(), threads) };
        let session = NonNull::new(session).ok_or("PP-DocLayoutV4: load model with MNN")?;
        Ok(Self { session })
    }

    /// Detects both text and non-text blocks, in reading order. Callers should
    /// send only blocks marked `is_text` to the text reader.
    pub fn detect(&mut self, image: &DynamicImage) -> Result<Vec<LayoutBlock>, String> {
        let (width, height) = (image.width() as f32, image.height() as f32);
        if width == 0.0 || height == 0.0 {
            return Err("PP-DocLayoutV4: empty image".into());
        }
        let pixels = preprocess(image);
        let scale = [SIDE as f32 / height, SIDE as f32 / width];
        let mut boxes = vec![0.0; QUERIES * BOX_VALUES];
        let mut queries = [0; QUERIES];
        let mut relative = vec![0.0; QUERIES * QUERIES];
        let mut successor = vec![0.0; QUERIES * QUERIES];
        // SAFETY: &mut self gives exclusive access to the live session. Each
        // buffer is distinct and sized to the corresponding native tensor.
        let count = unsafe {
            entropia_layout_v4_run(
                self.session.as_ptr(),
                pixels.as_ptr(),
                scale.as_ptr(),
                boxes.as_mut_ptr(),
                queries.as_mut_ptr(),
                relative.as_mut_ptr(),
                successor.as_mut_ptr(),
            )
        };
        let count = match count {
            count if (0..=QUERIES as c_int).contains(&count) => count as usize,
            -1 => return Err("PP-DocLayoutV4: could not copy MNN inputs".into()),
            -2 => return Err("PP-DocLayoutV4: MNN runSession failed".into()),
            -3 => return Err("PP-DocLayoutV4: unexpected MNN output tensors".into()),
            _ => return Err("PP-DocLayoutV4: unexpected MNN inference failure".into()),
        };
        postprocess(
            &boxes[..count * BOX_VALUES],
            &queries[..count],
            &relative,
            &successor,
            width,
            height,
        )
    }
}

impl Drop for LayoutV4Engine {
    fn drop(&mut self) {
        // SAFETY: This is the matching destructor for the owned handle.
        unsafe { entropia_layout_v4_destroy(self.session.as_ptr()) };
    }
}

fn preprocess(image: &DynamicImage) -> Vec<f32> {
    let rgb = image
        .resize_exact(SIDE, SIDE, FilterType::CatmullRom)
        .to_rgb8();
    let plane = (SIDE * SIDE) as usize;
    let mut out = vec![0.0; 3 * plane];
    for (i, pixel) in rgb.pixels().enumerate() {
        out[i] = f32::from(pixel[0]) / 255.0;
        out[plane + i] = f32::from(pixel[1]) / 255.0;
        out[2 * plane + i] = f32::from(pixel[2]) / 255.0;
    }
    out
}

struct Detection {
    query: usize,
    score: f32,
    block: LayoutBlock,
}

fn postprocess(
    boxes: &[f32],
    queries: &[i32],
    relative: &[f32],
    successor: &[f32],
    width: f32,
    height: f32,
) -> Result<Vec<LayoutBlock>, String> {
    if boxes.len() != queries.len() * BOX_VALUES
        || relative.len() != QUERIES * QUERIES
        || successor.len() != relative.len()
    {
        return Err("PP-DocLayoutV4: inconsistent output tensor dimensions".into());
    }
    let mut detections = Vec::new();
    for (row, &query) in boxes.chunks_exact(BOX_VALUES).zip(queries) {
        if !row.iter().all(|v| v.is_finite()) || row[1] < SCORE_THRESHOLD {
            continue;
        }
        let Some(&label) = LABELS.get(row[0] as usize).filter(|_| row[0] >= 0.0) else {
            continue;
        };
        let query = query.max(0) as usize;
        if query >= QUERIES {
            return Err("PP-DocLayoutV4: invalid D2RO query index".into());
        }
        let mut quad = [0.0; 8];
        let mut bbox = [width, height, 0.0, 0.0];
        for (dst, src) in quad.chunks_exact_mut(2).zip(row[2..].chunks_exact(2)) {
            let x = src[0].clamp(0.0, width);
            let y = src[1].clamp(0.0, height);
            dst.copy_from_slice(&[x, y]);
            bbox = [
                bbox[0].min(x),
                bbox[1].min(y),
                bbox[2].max(x),
                bbox[3].max(y),
            ];
        }
        if bbox[2] - bbox[0] < MIN_SIDE || bbox[3] - bbox[1] < MIN_SIDE {
            continue;
        }
        detections.push(Detection {
            query,
            score: row[1],
            block: LayoutBlock {
                order: 0,
                label,
                bbox,
                quad,
                is_text: !matches!(
                    label,
                    "image" | "header_image" | "footer_image" | "chart" | "seal"
                ),
                ocr_bbox: bbox,
                is_inset: matches!(label, "aside_text" | "footnote" | "seal"),
            },
        });
    }
    let kept = suppress_duplicates(detections);
    let kept_queries: Vec<usize> = kept.iter().map(|d| d.query).collect();
    let mut blocks: Vec<LayoutBlock> = decode_d2ro(relative, successor, &kept_queries)
        .into_iter()
        .map(|i| kept[i].block)
        .collect();
    move_spanning_titles(&mut blocks);
    for (order, block) in blocks.iter_mut().enumerate() {
        block.order = order;
    }
    Ok(blocks)
}

fn axis_overlap(a: [f32; 4], b: [f32; 4], axis: usize) -> f32 {
    (a[axis + 2].min(b[axis + 2]) - a[axis].max(b[axis])).max(0.0)
}

fn area([x1, y1, x2, y2]: [f32; 4]) -> f32 {
    (x2 - x1) * (y2 - y1)
}

fn overlap_area(a: [f32; 4], b: [f32; 4]) -> f32 {
    axis_overlap(a, b, 0) * axis_overlap(a, b, 1)
}

pub(crate) fn pixel_bbox([left, top, right, bottom]: [f32; 4]) -> [u32; 4] {
    [
        left.floor() as u32,
        top.floor() as u32,
        right.ceil() as u32,
        bottom.ceil() as u32,
    ]
}

fn pixel_intersection(a: [u32; 4], b: [u32; 4]) -> [u32; 4] {
    [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]
}

fn pixel_area([left, top, right, bottom]: [u32; 4]) -> u64 {
    u64::from(right.saturating_sub(left)) * u64::from(bottom.saturating_sub(top))
}

fn is_title(label: &str) -> bool {
    matches!(label, "doc_title" | "paragraph_title")
}

fn is_body(label: &str) -> bool {
    matches!(
        label,
        "text" | "vertical_text" | "abstract" | "content" | "reference_content"
    )
}

fn compatible_text(a: LayoutBlock, b: LayoutBlock) -> bool {
    a.is_text && b.is_text && (a.label == b.label || (is_body(a.label) && is_body(b.label)))
}

fn alias_priority(block: LayoutBlock) -> u8 {
    match block.label {
        "doc_title" => 1,
        "paragraph_title" => 2,
        "header" => 3,
        _ => 4,
    }
}

fn suppress_duplicates(mut detections: Vec<Detection>) -> Vec<Detection> {
    detections.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Detection> = Vec::new();
    for d in detections {
        if kept.iter().all(|k| {
            let a = k.block;
            let b = d.block;
            if a.label != b.label && !compatible_text(a, b) {
                return true;
            }
            let overlap = overlap_area(a.bbox, b.bbox);
            // Enclosures are handled below, without score taking precedence.
            (a.is_text
                && b.is_text
                && overlap >= DUPLICATE_CONTAINMENT * area(a.bbox).min(area(b.bbox)))
                || overlap < DUPLICATE_IOU * (area(a.bbox) + area(b.bbox) - overlap)
        }) {
            kept.push(d);
        }
    }

    // Only NMS survivors can suppress aliases, and metadata is not a text alias.
    let mut priority: Vec<usize> = kept
        .iter()
        .enumerate()
        .filter_map(|(i, d)| d.block.is_text.then_some(i))
        .collect();
    priority.sort_by(|&i, &j| {
        let (a, b) = (kept[i].block, kept[j].block);
        alias_priority(a)
            .cmp(&alias_priority(b))
            .then_with(|| area(b.bbox).total_cmp(&area(a.bbox)))
    });
    let mut suppressed = vec![false; kept.len()];
    for (pos, &outer) in priority.iter().enumerate() {
        if suppressed[outer] {
            continue;
        }
        let a = kept[outer].block;
        for &inner in &priority[pos + 1..] {
            let b = kept[inner].block;
            let overlap = overlap_area(a.bbox, b.bbox);
            if a.label != b.label
                && overlap >= LABEL_ALIAS_IOU * (area(a.bbox) + area(b.bbox) - overlap)
            {
                suppressed[inner] = true;
            }
        }
    }
    let mut kept: Vec<_> = kept
        .into_iter()
        .zip(suppressed)
        .filter_map(|(d, suppress)| (!suppress).then_some(d))
        .collect();

    // Only a surviving OCR crop can take ownership of a smaller region.
    let mut largest: Vec<_> = (0..kept.len()).collect();
    largest.sort_by(|&i, &j| area(kept[j].block.bbox).total_cmp(&area(kept[i].block.bbox)));
    let mut hidden = vec![false; kept.len()];
    for (pos, &i) in largest.iter().enumerate() {
        let a = kept[i].block;
        if !a.is_text {
            continue;
        }
        for &j in &largest[pos + 1..] {
            let b = kept[j].block;
            if !b.is_text {
                continue;
            }
            let crop = kept[i].block.ocr_bbox;
            let crop_pixels = pixel_bbox(crop);
            let inset_pixels = pixel_bbox(b.bbox);
            let shared = pixel_intersection(crop_pixels, inset_pixels);
            let min_overlap = DUPLICATE_CONTAINMENT * area(b.bbox);
            if pixel_area(shared) != pixel_area(inset_pixels)
                && overlap_area(crop, b.bbox) < min_overlap
            {
                continue;
            }

            let [l, t, r, bot] = crop;
            let [bl, bt, br, bb] = b.bbox;
            let expanded = [l.min(bl), t.min(bt), r.max(br), bot.max(bb)];
            let expanded_pixels = pixel_bbox(expanded);
            // A rectangular union can add L-corner pixels that neither crop read.
            // Leave both original crops alone if those pixels cover separate text.
            if expanded_pixels != crop_pixels
                && kept.iter().enumerate().any(|(k, other)| {
                    if k == i || k == j || !other.block.is_text {
                        return false;
                    }
                    let other = pixel_bbox(other.block.ocr_bbox);
                    let covered = pixel_area(pixel_intersection(other, crop_pixels))
                        - pixel_area(pixel_intersection(other, shared))
                        + pixel_area(pixel_intersection(other, inset_pixels));
                    pixel_area(pixel_intersection(other, expanded_pixels)) > covered
                })
            {
                continue;
            }
            // Include protruding pixels without changing the displayed boxes.
            kept[i].block.ocr_bbox = expanded;
            kept[j].block.is_text = false;
            // Newly covered fragments still belong in the overlay.
            hidden[j] = a.label == b.label && overlap_area(a.bbox, b.bbox) >= min_overlap;
        }
    }
    kept.into_iter()
        .zip(hidden)
        .filter_map(|(d, hide)| (!hide).then_some(d))
        .collect()
}

fn move_spanning_titles(blocks: &mut Vec<LayoutBlock>) {
    let mut destinations: Vec<usize> = (0..blocks.len()).collect();
    for (idx, title) in blocks.iter().enumerate().filter(|(_, b)| is_title(b.label)) {
        let columns: Vec<usize> = blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.is_text
                    && !b.is_inset
                    && !is_title(b.label)
                    && b.bbox[1]
                        >= title.bbox[3]
                            - TITLE_COLUMN_MAX_VERTICAL_OVERLAP
                                * (b.bbox[3] - b.bbox[1]).min(title.bbox[3] - title.bbox[1])
                    && axis_overlap(b.bbox, title.bbox, 0)
                        >= TITLE_COLUMN_COVERAGE * (b.bbox[2] - b.bbox[0])
            })
            .map(|(i, _)| i)
            .collect();
        for (pos, &a) in columns.iter().enumerate() {
            let ab = blocks[a].bbox;
            for &b in &columns[pos + 1..] {
                let bb = blocks[b].bbox;
                let narrow = (ab[2] - ab[0]).min(bb[2] - bb[0]);
                if axis_overlap(ab, bb, 0) <= COLUMN_MAX_OVERLAP * narrow
                    && axis_overlap(ab, bb, 1) > 0.0
                {
                    destinations[idx] = destinations[idx].min(a).min(b);
                }
            }
        }
    }
    let mut order: Vec<usize> = (0..blocks.len()).collect();
    // Ties put moved titles immediately before the first affected block; the
    // stable sort preserves D2RO between titles sharing a destination.
    order.sort_by_key(|&i| (destinations[i], destinations[i] == i));
    *blocks = order.into_iter().map(|i| blocks[i]).collect();
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x.clamp(-50.0, 50.0)).exp())
}

fn decode_d2ro(relative: &[f32], successor: &[f32], queries: &[usize]) -> Vec<usize> {
    let n = queries.len();
    if n <= 1 {
        return (0..n).collect();
    }
    let mut p_rel = vec![vec![0.0; n]; n];
    let mut p_succ = vec![vec![0.0; n]; n];
    for (i, &qi) in queries.iter().enumerate() {
        for (j, &qj) in queries.iter().enumerate() {
            if i != j {
                p_rel[i][j] = sigmoid(relative[qi * QUERIES + qj]);
                p_succ[i][j] = sigmoid(successor[qi * QUERIES + qj]);
            }
        }
    }
    let mut remaining: Vec<usize> = (0..n).collect();
    let mut order: Vec<usize> = Vec::with_capacity(n);
    while !remaining.is_empty() {
        let prev = order.last().copied();
        let mut best_pos = 0;
        let mut best_score = f32::NEG_INFINITY;
        for (pos, &i) in remaining.iter().enumerate() {
            let global = if remaining.len() > 1 {
                remaining
                    .iter()
                    .filter(|&&j| j != i)
                    .map(|&j| p_rel[i][j] - p_rel[j][i])
                    .sum::<f32>()
                    / (remaining.len() - 1) as f32
            } else {
                0.0
            };
            let score = global + 0.5 * prev.map_or(0.0, |p| p_succ[p][i]);
            if score > best_score {
                best_score = score;
                best_pos = pos;
            }
        }
        order.push(remaining.remove(best_pos));
    }
    order
}
