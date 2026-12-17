//! DocQuadNet-256 v4 MNN inference and its fixed RGB letterbox contract.
//!
//! The model is optional at call sites. It is only opened from a file whose
//! pinned bytes have been verified by `doc_quad_local`; inference failures are
//! returned so preprocessing can retain the classic detector's fallback.

use image::{imageops::FilterType, DynamicImage, GenericImageView};
use std::{ffi::c_int, io::Read, path::Path, ptr::NonNull};

const SIDE: u32 = 256;
const GRID: usize = 64;
const INPUT_VALUES: usize = 3 * SIDE as usize * SIDE as usize;
const CORNER_VALUES: usize = 4 * GRID * GRID;
const MASK_VALUES: usize = GRID * GRID;
const THREADS: c_int = 4;
pub(crate) const CONFIDENCE_FLOOR: f32 = 0.40;

#[repr(C)]
struct NativeSession {
    _opaque: [u8; 0],
}

unsafe extern "C" {
    fn doc_quad_create(model: *const u8, size: usize, threads: c_int) -> *mut NativeSession;
    fn doc_quad_destroy(session: *mut NativeSession);
    fn doc_quad_run(
        session: *mut NativeSession,
        pixels: *const f32,
        corner_heatmaps: *mut f32,
        mask_logits: *mut f32,
    ) -> c_int;
}

/// Letterbox geometry for mapping model coordinates back to source pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Letterbox {
    pub scale: f32,
    pub ox: f32,
    pub oy: f32,
    pub width: u32,
    pub height: u32,
}

/// A decoded page quad and the confidence components from both model heads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DocQuadPrediction {
    /// TL, TR, BR, BL in source-image pixels.
    pub quad: [(f32, f32); 4],
    pub confidence: f32,
    pub min_peak_probability: f32,
    pub corner_mask_iou: f32,
}

/// An owned MNN session. The native bridge is CPU-only and each call has
/// exclusive access to its session through `&mut self`.
pub(crate) struct DocQuadNet {
    session: NonNull<NativeSession>,
}

impl DocQuadNet {
    /// Open the pinned model without downloading or changing any files.
    pub(crate) fn open(path: &Path) -> Option<Self> {
        let mut file = match std::fs::File::open(path) {
            Ok(file) => file,
            Err(error) => {
                log::debug!(target: "OCR", "DocQuadNet model unavailable at {}: {error}", path.display());
                return None;
            }
        };
        let mut bytes = Vec::new();
        if let Err(error) = file
            .by_ref()
            .take(super::doc_quad_local::MODEL.size + 1)
            .read_to_end(&mut bytes)
        {
            log::warn!(target: "OCR", "Could not read DocQuadNet model at {}: {error}", path.display());
            return None;
        }
        if bytes.len() as u64 != super::doc_quad_local::MODEL.size
            || crate::asset_history::sha256_hex(&bytes) != super::doc_quad_local::MODEL.sha256
        {
            log::warn!(target: "OCR", "DocQuadNet model at {} does not match its pinned size and SHA-256", path.display());
            return None;
        }
        match Self::from_bytes(&bytes) {
            Ok(model) => Some(model),
            Err(error) => {
                log::warn!(target: "OCR", "DocQuadNet model at {} does not load: {error}", path.display());
                None
            }
        }
    }

    fn from_bytes(model: &[u8]) -> Result<Self, String> {
        // SAFETY: the native create function validates the byte buffer and MNN
        // copies/owns the model before returning the session handle.
        let session = unsafe { doc_quad_create(model.as_ptr(), model.len(), THREADS) };
        let session = NonNull::new(session).ok_or("DocQuadNet: load model with MNN")?;
        Ok(Self { session })
    }

    /// Predict the page corners and corner/mask agreement for an upright image.
    pub(crate) fn predict(&mut self, image: &DynamicImage) -> Result<DocQuadPrediction, String> {
        let (pixels, letterbox) = preprocess_input(image)?;
        let mut corner_heatmaps = vec![0.0; CORNER_VALUES];
        let mut mask_logits = vec![0.0; MASK_VALUES];
        // SAFETY: the live session is exclusively borrowed; all pointers refer
        // to fixed-size, initialized buffers which remain live for the call.
        let code = unsafe {
            doc_quad_run(
                self.session.as_ptr(),
                pixels.as_ptr(),
                corner_heatmaps.as_mut_ptr(),
                mask_logits.as_mut_ptr(),
            )
        };
        match code {
            0 => decode_outputs(&corner_heatmaps, &mask_logits, letterbox),
            -1 => Err("DocQuadNet: could not copy MNN input".into()),
            -2 => Err("DocQuadNet: MNN runSession failed".into()),
            -3 => Err("DocQuadNet: unexpected MNN output tensors".into()),
            _ => Err("DocQuadNet: unexpected MNN inference failure".into()),
        }
    }
}

impl Drop for DocQuadNet {
    fn drop(&mut self) {
        // SAFETY: this is the matching destructor for the uniquely owned handle.
        unsafe { doc_quad_destroy(self.session.as_ptr()) };
    }
}

/// Apply positive-coordinate half-up rounding, matching the F0 Pillow/Kotlin
/// preprocessing rather than Rust's ties-to-even `round` semantics.
fn round_pixel(value: f32) -> u32 {
    (value + 0.5).floor() as u32
}

/// RGB `[0,1]` NCHW input with a centered black 256x256 letterbox.
fn preprocess_input(image: &DynamicImage) -> Result<(Vec<f32>, Letterbox), String> {
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        return Err("DocQuadNet: empty image".into());
    }
    let scale = (SIDE as f32 / width as f32).min(SIDE as f32 / height as f32);
    let resized_width = round_pixel(width as f32 * scale).max(1);
    let resized_height = round_pixel(height as f32 * scale).max(1);
    let ox = (SIDE as f32 - width as f32 * scale) / 2.0;
    let oy = (SIDE as f32 - height as f32 * scale) / 2.0;
    let rgb = image.to_rgb8();
    let resized =
        image::imageops::resize(&rgb, resized_width, resized_height, FilterType::Triangle);
    let mut canvas = image::RgbImage::from_pixel(SIDE, SIDE, image::Rgb([0, 0, 0]));
    image::imageops::replace(
        &mut canvas,
        &resized,
        i64::from(round_pixel(ox)),
        i64::from(round_pixel(oy)),
    );

    let plane = SIDE as usize * SIDE as usize;
    let mut tensor = vec![0.0; INPUT_VALUES];
    for (index, pixel) in canvas.pixels().enumerate() {
        tensor[index] = f32::from(pixel[0]) / 255.0;
        tensor[plane + index] = f32::from(pixel[1]) / 255.0;
        tensor[2 * plane + index] = f32::from(pixel[2]) / 255.0;
    }
    Ok((
        tensor,
        Letterbox {
            scale,
            ox,
            oy,
            width,
            height,
        },
    ))
}

fn sigmoid(value: f32) -> f32 {
    1.0 / (1.0 + (-value.clamp(-80.0, 80.0)).exp())
}

/// REFINE_5X5_QUADRATIC heatmap peak, in 256-space.
fn refine_corner(heat: &[f32]) -> (f32, f32) {
    let best = heat
        .iter()
        .enumerate()
        .max_by(|(left_i, left), (right_i, right)| {
            left.total_cmp(right).then_with(|| right_i.cmp(left_i))
        })
        .map(|(index, _)| index)
        .unwrap_or(0);
    let (by, bx) = (best / GRID, best % GRID);
    let (mut dx, mut dy) = (0.0f32, 0.0f32);
    let (mut fitted_x, mut fitted_y) = (false, false);
    if bx > 0 && bx < GRID - 1 {
        let (left, center, right) = (
            heat[by * GRID + bx - 1],
            heat[best],
            heat[by * GRID + bx + 1],
        );
        let denominator = left - 2.0 * center + right;
        if denominator < -1e-12 {
            dx = (0.5 * (left - right) / denominator).clamp(-0.5, 0.5);
            fitted_x = true;
        }
    }
    if by > 0 && by < GRID - 1 {
        let (top, center, bottom) = (
            heat[(by - 1) * GRID + bx],
            heat[best],
            heat[(by + 1) * GRID + bx],
        );
        let denominator = top - 2.0 * center + bottom;
        if denominator < -1e-12 {
            dy = (0.5 * (top - bottom) / denominator).clamp(-0.5, 0.5);
            fitted_y = true;
        }
    }
    if fitted_x || fitted_y {
        return ((bx as f32 + 0.5 + dx) * 4.0, (by as f32 + 0.5 + dy) * 4.0);
    }

    let (x0, x1) = (bx.saturating_sub(2), (bx + 2).min(GRID - 1));
    let (y0, y1) = (by.saturating_sub(2), (by + 2).min(GRID - 1));
    let max = (y0..=y1)
        .flat_map(|y| (x0..=x1).map(move |x| heat[y * GRID + x]))
        .fold(f32::NEG_INFINITY, f32::max);
    let mut total = 0.0f64;
    let (mut weighted_x, mut weighted_y) = (0.0f64, 0.0f64);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let weight = f64::from((heat[y * GRID + x] - max).exp());
            total += weight;
            weighted_x += weight * (x as f64 + 0.5);
            weighted_y += weight * (y as f64 + 0.5);
        }
    }
    if total == 0.0 || !total.is_finite() {
        return ((bx as f32 + 0.5) * 4.0, (by as f32 + 0.5) * 4.0);
    }
    (
        (weighted_x / total * 4.0) as f32,
        (weighted_y / total * 4.0) as f32,
    )
}

fn orient(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> f32 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

fn polygon_area(quad: &[(f32, f32)]) -> f32 {
    quad.iter()
        .zip(quad.iter().cycle().skip(1))
        .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
        .sum::<f32>()
        .abs()
        / 2.0
}

fn segment_intersects(a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)) -> bool {
    fn sign(value: f32) -> i8 {
        if value.abs() <= 1e-9 {
            0
        } else if value > 0.0 {
            1
        } else {
            -1
        }
    }
    fn on_segment(start: (f32, f32), end: (f32, f32), point: (f32, f32)) -> bool {
        orient(start, end, point).abs() <= 1e-9
            && point.0 >= start.0.min(end.0) - 1e-9
            && point.0 <= start.0.max(end.0) + 1e-9
            && point.1 >= start.1.min(end.1) - 1e-9
            && point.1 <= start.1.max(end.1) + 1e-9
    }
    let signs = [
        sign(orient(a, b, c)),
        sign(orient(a, b, d)),
        sign(orient(c, d, a)),
        sign(orient(c, d, b)),
    ];
    (signs[0] == 0 && on_segment(a, b, c))
        || (signs[1] == 0 && on_segment(a, b, d))
        || (signs[2] == 0 && on_segment(c, d, a))
        || (signs[3] == 0 && on_segment(c, d, b))
        || (signs[0] != signs[1] && signs[2] != signs[3])
}

fn is_convex(quad: &[(f32, f32); 4]) -> bool {
    let mut turn = 0.0f32;
    for index in 0..4 {
        let cross = orient(quad[index], quad[(index + 1) % 4], quad[(index + 2) % 4]);
        if cross.abs() <= 1e-9 || (turn != 0.0 && cross.signum() != turn.signum()) {
            return false;
        }
        turn = cross;
    }
    true
}

/// Geometry penalty ported from the checked-in DocQuadNet F0 runner.
fn geometry_penalty(quad: &[(f32, f32); 4]) -> f32 {
    if !quad.iter().all(|(x, y)| x.is_finite() && y.is_finite()) {
        return 1e6;
    }
    let oob = |(x, y): (f32, f32)| {
        (-2.0 - x).max(0.0) + (x - 257.0).max(0.0) + (-2.0 - y).max(0.0) + (y - 257.0).max(0.0)
    };
    let oob_sum: f32 = quad.iter().copied().map(oob).sum();
    let oob_max = quad.iter().copied().map(oob).fold(0.0, f32::max);
    let mut penalty = 0.0;
    if oob_sum > 0.0 {
        penalty += oob_sum * 10.0;
    }
    if oob_max > 16.0 {
        penalty += 1e5 + (oob_max - 16.0) * 1000.0;
    }
    if segment_intersects(quad[0], quad[1], quad[2], quad[3])
        || segment_intersects(quad[1], quad[2], quad[3], quad[0])
        || !is_convex(quad)
        || polygon_area(quad) <= 1.0
    {
        return penalty + 1e6;
    }
    let edges = std::array::from_fn::<_, 4, _>(|index| {
        let a = quad[index];
        let b = quad[(index + 1) % 4];
        (a.0 - b.0).hypot(a.1 - b.1)
    });
    let shortest = edges.iter().copied().fold(f32::INFINITY, f32::min);
    let longest = edges.iter().copied().fold(0.0, f32::max);
    if shortest < 8.0 {
        penalty += (8.0 - shortest) * 1000.0;
    }
    let ratio = longest / shortest.max(1e-9);
    if ratio > 25.0 {
        penalty += (ratio - 25.0) * 100.0;
    }
    penalty
}

fn mask_quad(mask_logits: &[f32], fallback: &[(f32, f32); 4]) -> ([(f32, f32); 4], bool) {
    let points: Vec<(f64, f64)> = mask_logits
        .iter()
        .enumerate()
        .filter(|(_, value)| **value > 0.0)
        .map(|(index, _)| ((index % GRID) as f64 + 0.5, (index / GRID) as f64 + 0.5))
        .collect();
    if points.is_empty() {
        return (*fallback, true);
    }
    let (cx, cy) = (
        points.iter().map(|p| p.0).sum::<f64>() / points.len() as f64,
        points.iter().map(|p| p.1).sum::<f64>() / points.len() as f64,
    );
    let (sxx, sxy, syy) = points.iter().fold((0.0, 0.0, 0.0), |sum, point| {
        let (dx, dy) = (point.0 - cx, point.1 - cy);
        (sum.0 + dx * dx, sum.1 + dx * dy, sum.2 + dy * dy)
    });
    let (sxx, sxy, syy) = (
        sxx / points.len() as f64,
        sxy / points.len() as f64,
        syy / points.len() as f64,
    );
    let trace = sxx + syy;
    if !trace.is_finite() || trace < 1e-12 {
        return (*fallback, true);
    }
    let discriminant = (trace * trace / 4.0 - (sxx * syy - sxy * sxy))
        .max(0.0)
        .sqrt();
    let eigenvalue = trace / 2.0 + discriminant;
    let (mut vx, mut vy) = if sxy.abs() > 1e-12 {
        (eigenvalue - syy, sxy)
    } else if sxx >= syy {
        (1.0, 0.0)
    } else {
        (0.0, 1.0)
    };
    let norm = vx.hypot(vy);
    if norm == 0.0 || !norm.is_finite() {
        return (*fallback, true);
    }
    vx /= norm;
    vy /= norm;
    let (wx, wy) = (-vy, vx);
    let mut along = Vec::with_capacity(points.len());
    let mut across = Vec::with_capacity(points.len());
    for &(x, y) in &points {
        let (dx, dy) = (x - cx, y - cy);
        along.push(dx * vx + dy * vy);
        across.push(dx * wx + dy * wy);
    }
    let u0 = along.iter().copied().fold(f64::INFINITY, f64::min);
    let u1 = along.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let v0 = across.iter().copied().fold(f64::INFINITY, f64::min);
    let v1 = across.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if u1 - u0 < 1e-12 || v1 - v0 < 1e-12 {
        return (*fallback, true);
    }
    let q64 = [
        (cx + u1 * vx + v1 * wx, cy + u1 * vy + v1 * wy),
        (cx + u0 * vx + v1 * wx, cy + u0 * vy + v1 * wy),
        (cx + u0 * vx + v0 * wx, cy + u0 * vy + v0 * wy),
        (cx + u1 * vx + v0 * wx, cy + u1 * vy + v0 * wy),
    ];
    let center = (
        q64.iter().map(|p| p.0).sum::<f64>() / 4.0,
        q64.iter().map(|p| p.1).sum::<f64>() / 4.0,
    );
    let mut order = [0usize, 1, 2, 3];
    order.sort_by(|&a, &b| {
        (q64[a].1 - center.1)
            .atan2(q64[a].0 - center.0)
            .total_cmp(&(q64[b].1 - center.1).atan2(q64[b].0 - center.0))
            .then_with(|| a.cmp(&b))
    });
    let top_left = (0..4)
        .min_by(|&a, &b| {
            (q64[order[a]].0 + q64[order[a]].1)
                .total_cmp(&(q64[order[b]].0 + q64[order[b]].1))
                .then_with(|| a.cmp(&b))
        })
        .unwrap_or(0);
    let quad = std::array::from_fn(|index| {
        let (x, y) = q64[order[(top_left + index) % 4]];
        ((x * 4.0) as f32, (y * 4.0) as f32)
    });
    (quad, false)
}

fn corner_mask_iou(corners: &[(f32, f32); 4], mask_logits: &[f32]) -> f32 {
    let quad = corners.map(|(x, y)| (x / 4.0, y / 4.0));
    let mask: Vec<bool> = mask_logits.iter().map(|value| *value > 0.0).collect();
    let (mut intersection, mut union) = (0usize, 0usize);
    for y in 0..GRID {
        let center_y = y as f32 + 0.5;
        let mut cuts = Vec::with_capacity(4);
        for index in 0..4 {
            let a = quad[index];
            let b = quad[(index + 1) % 4];
            if (a.1 > center_y) != (b.1 > center_y) {
                cuts.push(a.0 + (center_y - a.1) * (b.0 - a.0) / (b.1 - a.1));
            }
        }
        cuts.sort_by(f32::total_cmp);
        let mut cut_index = 0;
        let mut inside = false;
        for x in 0..GRID {
            let center_x = x as f32 + 0.5;
            while cut_index < cuts.len() && cuts[cut_index] <= center_x {
                inside = !inside;
                cut_index += 1;
            }
            let is_mask = mask[y * GRID + x];
            if inside && is_mask {
                intersection += 1;
            }
            if inside || is_mask {
                union += 1;
            }
        }
    }
    if union == 0 {
        0.0
    } else {
        intersection as f32 / union as f32
    }
}

fn decode_outputs(
    heatmaps: &[f32],
    mask_logits: &[f32],
    letterbox: Letterbox,
) -> Result<DocQuadPrediction, String> {
    if heatmaps.len() != CORNER_VALUES || mask_logits.len() != MASK_VALUES {
        return Err("DocQuadNet: unexpected output tensor dimensions".into());
    }
    if !heatmaps
        .iter()
        .chain(mask_logits)
        .all(|value| value.is_finite())
    {
        return Err("DocQuadNet: output contains non-finite values".into());
    }
    if letterbox.width == 0
        || letterbox.height == 0
        || !letterbox.scale.is_finite()
        || letterbox.scale <= 0.0
    {
        return Err("DocQuadNet: invalid letterbox geometry".into());
    }

    let corner_quad: [(f32, f32); 4] = std::array::from_fn(|channel| {
        let plane = &heatmaps[channel * GRID * GRID..(channel + 1) * GRID * GRID];
        refine_corner(plane)
    });
    let (mask_candidate, used_fallback) = mask_quad(mask_logits, &corner_quad);
    let corner_penalty = geometry_penalty(&corner_quad);
    let chosen = if used_fallback {
        corner_quad
    } else {
        let mask_penalty = geometry_penalty(&mask_candidate);
        if corner_penalty >= 1e5 && mask_penalty < 1e5 {
            mask_candidate
        } else if mask_penalty >= 1e5 {
            corner_quad
        } else {
            let max_distance = corner_quad
                .iter()
                .zip(mask_candidate)
                .map(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1))
                .fold(0.0, f32::max);
            if max_distance > 32.0 || mask_penalty >= corner_penalty - 50.0 {
                corner_quad
            } else {
                mask_candidate
            }
        }
    };
    let corner_mask_iou = corner_mask_iou(&corner_quad, mask_logits);
    let min_peak_probability = (0..4)
        .map(|channel| {
            let plane = &heatmaps[channel * GRID * GRID..(channel + 1) * GRID * GRID];
            sigmoid(plane.iter().copied().fold(f32::NEG_INFINITY, f32::max))
        })
        .fold(1.0f32, f32::min);
    let confidence = min_peak_probability * corner_mask_iou;
    let quad = chosen.map(|(x, y)| {
        (
            (x - letterbox.ox) / letterbox.scale,
            (y - letterbox.oy) / letterbox.scale,
        )
    });
    if !quad.iter().all(|(x, y)| x.is_finite() && y.is_finite()) {
        return Err("DocQuadNet: decoded non-finite corner coordinates".into());
    }
    Ok(DocQuadPrediction {
        quad,
        confidence,
        min_peak_probability,
        corner_mask_iou,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, Rgb, RgbImage};

    #[test]
    fn input_is_rgb_float_nchw_with_a_centered_black_letterbox() {
        let mut image = RgbImage::new(2, 1);
        image.put_pixel(0, 0, Rgb([255, 0, 0]));
        image.put_pixel(1, 0, Rgb([0, 255, 0]));

        let (tensor, letterbox) = preprocess_input(&DynamicImage::ImageRgb8(image)).unwrap();

        assert_eq!(tensor.len(), 3 * 256 * 256);
        assert_eq!(letterbox.scale, 128.0);
        assert_eq!((letterbox.ox, letterbox.oy), (0.0, 64.0));
        let plane = 256 * 256;
        let pixel = |channel: usize, x: usize, y: usize| tensor[channel * plane + y * 256 + x];
        assert_eq!(pixel(0, 128, 10), 0.0);
        assert_eq!(pixel(1, 128, 10), 0.0);
        assert_eq!(pixel(2, 128, 10), 0.0);
        assert_eq!(pixel(0, 32, 128), 1.0);
        assert_eq!(pixel(1, 32, 128), 0.0);
        assert_eq!(pixel(1, 224, 128), 1.0);
        assert_eq!(pixel(0, 224, 128), 0.0);
    }

    #[test]
    fn quadratic_peak_refinement_returns_subpixel_coordinates() {
        let mut heat = vec![-10.0; GRID * GRID];
        let (x, y) = (20usize, 30usize);
        heat[y * GRID + x] = 10.0;
        heat[y * GRID + x - 1] = 8.0;
        heat[y * GRID + x + 1] = 7.0;
        heat[(y - 1) * GRID + x] = 8.0;
        heat[(y + 1) * GRID + x] = 7.0;

        let peak = refine_corner(&heat);

        assert!((peak.0 - 81.6).abs() < 0.001, "{peak:?}");
        assert!((peak.1 - 121.6).abs() < 0.001, "{peak:?}");
    }

    #[test]
    fn corner_mask_overlap_multiplies_peak_probability_for_confidence() {
        let mut heatmaps = vec![-10.0; 4 * GRID * GRID];
        let corners = [(10usize, 10usize), (53, 10), (53, 53), (10, 53)];
        for (channel, &(x, y)) in corners.iter().enumerate() {
            heatmaps[channel * GRID * GRID + y * GRID + x] = 10.0;
        }
        let mut mask = vec![-1.0; GRID * GRID];
        for y in 10..54 {
            for x in 10..54 {
                mask[y * GRID + x] = 1.0;
            }
        }
        let letterbox = Letterbox {
            scale: 1.0,
            ox: 0.0,
            oy: 0.0,
            width: 256,
            height: 256,
        };

        let result = decode_outputs(&heatmaps, &mask, letterbox).unwrap();

        assert!(result.min_peak_probability > 0.99);
        assert!(result.corner_mask_iou > 0.8);
        assert!(result.confidence >= 0.40, "{}", result.confidence);
        assert!(result
            .quad
            .iter()
            .all(|(x, y)| x.is_finite() && y.is_finite()));
    }

    #[test]
    fn confidence_below_the_floor_is_not_a_usable_prediction() {
        let mut heatmaps = vec![-10.0; 4 * GRID * GRID];
        for (channel, (x, y)) in [(10usize, 10usize), (53, 10), (53, 53), (10, 53)]
            .into_iter()
            .enumerate()
        {
            heatmaps[channel * GRID * GRID + y * GRID + x] = -8.0;
        }
        let mask = vec![1.0; GRID * GRID];
        let letterbox = Letterbox {
            scale: 1.0,
            ox: 0.0,
            oy: 0.0,
            width: 256,
            height: 256,
        };

        let result = decode_outputs(&heatmaps, &mask, letterbox).unwrap();

        assert!(result.confidence < 0.40);
    }

    #[test]
    #[ignore = "requires the pinned DocQuadNet MNN model at the supplied temp path"]
    fn real_mnn_bridge_loads_and_predicts_page_corners() {
        let model_path = std::env::var_os("ENTROPIA_DOC_QUAD_MODEL")
            .map(std::path::PathBuf::from)
            .expect("set ENTROPIA_DOC_QUAD_MODEL to the pinned .mnn file");
        let mut model = DocQuadNet::open(&model_path).expect("the real MNN model loads");

        let mut image = RgbImage::from_pixel(640, 800, Rgb([55, 52, 48]));
        for y in 90..710 {
            for x in 80..560 {
                image.put_pixel(x, y, Rgb([235, 230, 215]));
            }
        }
        for y in (130..670).step_by(42) {
            for x in 115..525 {
                for dy in 0..7 {
                    for dx in 0..((x * 13 + y * 3) % 70 + 20) {
                        let px = x + dx;
                        if px < 540 {
                            image.put_pixel(px, y + dy, Rgb([35, 35, 35]));
                        }
                    }
                }
            }
        }

        let result = model.predict(&DynamicImage::ImageRgb8(image)).unwrap();

        assert!(
            result.confidence >= CONFIDENCE_FLOOR,
            "{}",
            result.confidence
        );
        let expected = [(80.0, 90.0), (559.0, 90.0), (559.0, 709.0), (80.0, 709.0)];
        for (index, (got, want)) in result.quad.iter().zip(expected).enumerate() {
            let error = (got.0 - want.0).hypot(got.1 - want.1);
            assert!(
                error <= 60.0,
                "corner {index}: {got:?} vs {want:?}, error {error}"
            );
        }
        println!(
            "DocQuadNet MNN prediction: confidence={:.4}, corners={:?}",
            result.confidence, result.quad
        );
    }
}
