//! Automatic orientation and deskew for a loose image, before OCR.
//!
//! [`preprocess`] takes an upright (EXIF applied) picture and returns a new one
//! only when something changed: first a lossless 90/180/270 turn when the
//! PP-LCNet document orientation model agrees with itself across the four
//! turns of the picture, then a small-angle straightening estimated from the
//! horizontal projection of the page's letters.
//!
//! The module is not feature gated: `ocr_rs` is linked in Lite and Pro, and
//! the only difference between them is where the orientation model file lives
//! (see `doc_orientation_local`).

use super::paddle::rotate_image;
use crate::image_edit::rotate_on_expanded_canvas;
use image::imageops::FilterType;
use image::{DynamicImage, GrayImage, Rgba, RgbaImage};
use imageproc::region_labelling::{connected_components, Connectivity};
use std::path::Path;

/// The turns, clockwise, the picture is shown to the model in.
const ORIENTATION_TURNS: [i32; 4] = [0, 90, 180, 270];
/// Turns that must name the same orientation for it to be applied. On real
/// pages the model's confidence stays near 0.45 whatever the answer, so its
/// absolute value says nothing; its agreement with itself does.
const ORIENTATION_MIN_VOTES: u8 = 3;
/// The model resizes its input to a few hundred pixels, so the vote runs on a
/// copy whose long side is at most this.
const ORIENTATION_PROBE_LONG_SIDE: u32 = 1024;

/// The widest skew the search looks for, either way.
const DESKEW_MAX_DEGREES: f32 = 7.0;
/// A correction smaller than this is not worth a re-encode.
const DESKEW_APPLY_MIN_DEGREES: f32 = 0.3;
/// The estimate runs on a copy whose long side is at most this.
const DESKEW_WORKING_LONG_SIDE: u32 = 1200;
/// Angle grid, in tenths of a degree: a coarse sweep, then a fine one around
/// its winner.
const COARSE_STEP_TENTHS: i32 = 5;
const FINE_STEP_TENTHS: i32 = 1;
/// The outer share of the picture, on each side, that the skew estimate
/// ignores (page edges, the corners a rotation exposes).
const DESKEW_EDGE_MARGIN: f32 = 0.05;
/// A pixel is ink when it is darker than `INK_RATIO` times the mean of the
/// window around it (radius = short side / `INK_WINDOW_DIVISOR`) and by at
/// least `INK_MIN_CONTRAST` gray levels.
const INK_RATIO: f32 = 0.85;
const INK_MIN_CONTRAST: f32 = 12.0;
const INK_WINDOW_DIVISOR: u32 = 30;
/// Ink blobs counted as letters or words: at least this many pixels, and no
/// larger than this share of the picture's width and height (frames, photos
/// and shadows are not text).
const LETTER_MIN_PIXELS: u32 = 3;
const LETTER_MAX_WIDTH_SHARE: f32 = 0.3;
const LETTER_MAX_HEIGHT_SHARE: f32 = 0.1;

/// The document orientation classifier (PP-LCNet), loaded.
pub(crate) struct DocOrientation {
    model: ocr_rs::OriModel,
}

/// What the model says about a picture once it has seen all four turns of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OrientationVote {
    /// The turn, clockwise, the picture is in: 0 when upright, 90 when it was
    /// turned a quarter clockwise. The most voted one; the lowest on a tie.
    pub angle: i32,
    /// How many of the four turns named that orientation.
    pub votes: u8,
}

impl DocOrientation {
    /// Load the model at `path`. `None` when the file is absent or does not
    /// load: the caller then runs without orientation, as OCR does.
    pub(crate) fn open(path: &Path) -> Option<Self> {
        if !path.is_file() {
            return None;
        }
        match ocr_rs::OriModel::from_file(path, None) {
            Ok(model) => Some(Self { model }),
            Err(error) => {
                log::warn!(
                    target: "OCR",
                    "Orientation model at {} does not load: {error}",
                    path.display()
                );
                None
            }
        }
    }

    /// The orientation of `image` by vote across its four turns. `None` when
    /// the model fails on every turn.
    pub(crate) fn vote(&self, image: &DynamicImage) -> Option<OrientationVote> {
        vote_with(image, |turned| match self.model.classify(turned) {
            Ok(reading) => Some(reading.angle),
            Err(error) => {
                log::warn!(target: "OCR", "Orientation classification failed: {error}");
                None
            }
        })
    }
}

/// Show `classify` the picture turned 0, 90, 180 and 270° clockwise. It answers
/// with the turn it sees (0, 90, 180, 270); an answer for the turned copy maps
/// back to the original by subtracting the turn we added. `None` when it
/// answers for no copy.
fn vote_with(
    image: &DynamicImage,
    classify: impl Fn(&DynamicImage) -> Option<i32>,
) -> Option<OrientationVote> {
    let small;
    let probe = if image.width().max(image.height()) > ORIENTATION_PROBE_LONG_SIDE {
        small = image.resize(
            ORIENTATION_PROBE_LONG_SIDE,
            ORIENTATION_PROBE_LONG_SIDE,
            FilterType::Triangle,
        );
        &small
    } else {
        image
    };

    let mut tally = [0u8; 4];
    for added in ORIENTATION_TURNS {
        let seen = if added == 0 {
            classify(probe)
        } else {
            classify(&rotate_image(probe, added))
        };
        if let Some(seen) = seen.filter(|angle| angle % 90 == 0) {
            tally[((seen - added).rem_euclid(360) / 90) as usize] += 1;
        }
    }
    let mut best = 0;
    for (index, &votes) in tally.iter().enumerate() {
        if votes > tally[best] {
            best = index;
        }
    }
    (tally[best] > 0).then_some(OrientationVote {
        angle: best as i32 * 90,
        votes: tally[best],
    })
}

/// What [`preprocess`] found and did.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PreprocessReport {
    /// Turn applied, clockwise: 0, 90, 180 or 270.
    pub rotation_degrees: i32,
    /// The turn the model found the picture in (see [`OrientationVote`]),
    /// applied or not. `None` without a vote.
    pub orientation_angle: Option<i32>,
    /// Share of the four turns that agreed (votes / 4). `None` without a vote.
    pub orientation_confidence: Option<f32>,
    /// Whether the model was present and answered.
    pub orientation_available: bool,
    /// Clockwise correction applied, in degrees; 0 when none.
    pub skew_degrees: f32,
}

/// Run the pipeline on `image` given the model's vote (`None` when there is no
/// model or it failed): bring the page upright when at least
/// [`ORIENTATION_MIN_VOTES`] turns agree it is not, then straighten the turned
/// page. The image is `None` when nothing changed.
pub(crate) fn preprocess_with_vote(
    image: &DynamicImage,
    vote: Option<OrientationVote>,
) -> (Option<DynamicImage>, PreprocessReport) {
    let mut report = PreprocessReport {
        rotation_degrees: 0,
        orientation_angle: vote.map(|v| v.angle),
        orientation_confidence: vote.map(|v| f32::from(v.votes) / ORIENTATION_TURNS.len() as f32),
        orientation_available: vote.is_some(),
        skew_degrees: 0.0,
    };

    // A page found turned `angle` clockwise is brought back by the rest of
    // the circle.
    let mut current: Option<DynamicImage> = match vote {
        Some(v) if v.votes >= ORIENTATION_MIN_VOTES && v.angle != 0 => {
            report.rotation_degrees = (360 - v.angle) % 360;
            Some(rotate_image(image, report.rotation_degrees))
        }
        _ => None,
    };

    let skew = estimate_skew(current.as_ref().unwrap_or(image));
    if skew.abs() >= DESKEW_APPLY_MIN_DEGREES {
        report.skew_degrees = skew;
        current = Some(rotate_by(current.as_ref().unwrap_or(image), skew));
    }
    (current, report)
}

/// Orientation, then deskew. `model` is `None` when it is not installed.
pub(crate) fn preprocess(
    image: &DynamicImage,
    model: Option<&DocOrientation>,
) -> (Option<DynamicImage>, PreprocessReport) {
    preprocess_with_vote(image, model.and_then(|m| m.vote(image)))
}

/// `image` turned clockwise by `degrees` on a grown canvas whose corners take
/// the median colour of the picture's border. Transparency is kept only when
/// the source had it.
fn rotate_by(image: &DynamicImage, degrees: f32) -> DynamicImage {
    let source = image.to_rgba8();
    let turned = rotate_on_expanded_canvas(&source, degrees, border_median(&source));
    if image.color().has_alpha() {
        DynamicImage::ImageRgba8(turned)
    } else {
        DynamicImage::ImageRgba8(turned).to_rgb8().into()
    }
}

/// Median colour of the outer frame of `image` (about 1% of the short side
/// wide), opaque. The colour of the page's own margin, which a rotation
/// should extend instead of white.
fn border_median(image: &RgbaImage) -> Rgba<u8> {
    let (width, height) = image.dimensions();
    let frame = (width.min(height) / 100).max(1);
    let mut histograms = [[0u32; 256]; 3];
    let mut count = 0u64;
    for (x, y, pixel) in image.enumerate_pixels() {
        if x < frame || y < frame || x >= width - frame || y >= height - frame {
            for (channel, histogram) in histograms.iter_mut().enumerate() {
                histogram[usize::from(pixel[channel])] += 1;
            }
            count += 1;
        }
    }
    let median = |histogram: &[u32; 256]| {
        let mut seen = 0u64;
        for (value, &n) in histogram.iter().enumerate() {
            seen += u64::from(n);
            if seen * 2 >= count {
                return value as u8;
            }
        }
        255
    };
    Rgba([
        median(&histograms[0]),
        median(&histograms[1]),
        median(&histograms[2]),
        255,
    ])
}

/// Clockwise correction, in degrees, that makes the text lines of `image`
/// horizontal, in 0.1° steps within ±[`DESKEW_MAX_DEGREES`]; 0 when no angle
/// beats the picture as it is (a blank page, or a straight one).
pub(crate) fn estimate_skew(image: &DynamicImage) -> f32 {
    let points = letter_points(&working_copy(image));
    if points.is_empty() {
        return 0.0;
    }
    let max_tenths = (DESKEW_MAX_DEGREES * 10.0) as i32;
    let score = |tenths: i32| profile_score(&points, tenths as f32 / 10.0);

    // Candidates are tried nearest to zero first and replace the best only by
    // beating it, so a tie keeps the smaller correction.
    let best_of = |mut candidates: Vec<i32>| {
        candidates.sort_by_key(|tenths| tenths.abs());
        let mut best = (candidates[0], score(candidates[0]));
        for &tenths in &candidates[1..] {
            let value = score(tenths);
            if value > best.1 {
                best = (tenths, value);
            }
        }
        best.0
    };

    let coarse = best_of(
        (-max_tenths..=max_tenths)
            .step_by(COARSE_STEP_TENTHS as usize)
            .collect(),
    );
    let fine = best_of(
        (coarse - COARSE_STEP_TENTHS..=coarse + COARSE_STEP_TENTHS)
            .step_by(FINE_STEP_TENTHS as usize)
            .filter(|tenths| tenths.abs() <= max_tenths)
            .collect(),
    );
    fine as f32 / 10.0
}

/// A grayscale copy of `image` whose long side is at most
/// [`DESKEW_WORKING_LONG_SIDE`].
fn working_copy(image: &DynamicImage) -> GrayImage {
    let gray = image.to_luma8();
    let (width, height) = gray.dimensions();
    let long_side = width.max(height);
    if long_side <= DESKEW_WORKING_LONG_SIDE {
        return gray;
    }
    let scale = DESKEW_WORKING_LONG_SIDE as f32 / long_side as f32;
    image::imageops::resize(
        &gray,
        ((width as f32 * scale).round() as u32).max(1),
        ((height as f32 * scale).round() as u32).max(1),
        FilterType::Triangle,
    )
}

/// Ink pixels in the middle of the page: those clearly darker than the average
/// of their own neighbourhood, so uneven lighting, a dark table around the page
/// or a shadowed gutter do not count as text. The outer
/// [`DESKEW_EDGE_MARGIN`] is left out.
fn ink_mask(gray: &GrayImage) -> GrayImage {
    let (width, height) = gray.dimensions();
    let row_len = width as usize + 1;
    let mut integral = vec![0u64; row_len * (height as usize + 1)];
    for y in 0..height as usize {
        let mut running = 0u64;
        for x in 0..width as usize {
            running += u64::from(gray.as_raw()[y * width as usize + x]);
            integral[(y + 1) * row_len + x + 1] = integral[y * row_len + x + 1] + running;
        }
    }
    let radius = (width.min(height) / INK_WINDOW_DIVISOR).max(6);
    let mean_at = |x: u32, y: u32| -> f32 {
        let (x0, y0) = (
            x.saturating_sub(radius) as usize,
            y.saturating_sub(radius) as usize,
        );
        let (x1, y1) = (
            ((x + radius + 1).min(width)) as usize,
            ((y + radius + 1).min(height)) as usize,
        );
        let sum = integral[y1 * row_len + x1] + integral[y0 * row_len + x0]
            - integral[y0 * row_len + x1]
            - integral[y1 * row_len + x0];
        sum as f32 / ((x1 - x0) * (y1 - y0)) as f32
    };

    let margin_x = (width as f32 * DESKEW_EDGE_MARGIN) as u32;
    let margin_y = (height as f32 * DESKEW_EDGE_MARGIN) as u32;
    let mut mask = GrayImage::new(width, height);
    for y in margin_y..height.saturating_sub(margin_y) {
        for x in margin_x..width.saturating_sub(margin_x) {
            let value = f32::from(gray.as_raw()[(y * width + x) as usize]);
            let mean = mean_at(x, y);
            if mean - value >= INK_MIN_CONTRAST && value < mean * INK_RATIO {
                mask.put_pixel(x, y, image::Luma([255]));
            }
        }
    }
    mask
}

/// Centered centroids of the letter-sized ink blobs. One point per blob, so a
/// heavy headline, a rule or a dark photo weighs what a letter weighs instead
/// of drowning the text lines.
fn letter_points(gray: &GrayImage) -> Vec<(f32, f32)> {
    let (width, height) = gray.dimensions();
    let labels = connected_components(&ink_mask(gray), Connectivity::Eight, image::Luma([0u8]));
    let count = labels.pixels().map(|p| p[0]).max().unwrap_or(0) as usize + 1;

    struct Blob {
        pixels: u32,
        min_x: u32,
        max_x: u32,
        min_y: u32,
        max_y: u32,
        sum_x: u64,
        sum_y: u64,
    }
    let mut blobs: Vec<Blob> = (0..count)
        .map(|_| Blob {
            pixels: 0,
            min_x: u32::MAX,
            max_x: 0,
            min_y: u32::MAX,
            max_y: 0,
            sum_x: 0,
            sum_y: 0,
        })
        .collect();
    for (x, y, label) in labels.enumerate_pixels() {
        if label[0] == 0 {
            continue;
        }
        let blob = &mut blobs[label[0] as usize];
        blob.pixels += 1;
        blob.min_x = blob.min_x.min(x);
        blob.max_x = blob.max_x.max(x);
        blob.min_y = blob.min_y.min(y);
        blob.max_y = blob.max_y.max(y);
        blob.sum_x += u64::from(x);
        blob.sum_y += u64::from(y);
    }

    let (cx, cy) = (width as f32 / 2.0, height as f32 / 2.0);
    let (max_width, max_height) = (
        width as f32 * LETTER_MAX_WIDTH_SHARE,
        height as f32 * LETTER_MAX_HEIGHT_SHARE,
    );
    blobs
        .iter()
        .skip(1)
        .filter(|blob| {
            blob.pixels >= LETTER_MIN_PIXELS
                && ((blob.max_x - blob.min_x + 1) as f32) <= max_width
                && ((blob.max_y - blob.min_y + 1) as f32) <= max_height
        })
        .map(|blob| {
            (
                blob.sum_x as f32 / blob.pixels as f32 - cx,
                blob.sum_y as f32 / blob.pixels as f32 - cy,
            )
        })
        .collect()
}

/// How sharply the points stack into rows once turned clockwise by `degrees`:
/// the squared differences between neighbouring rows of their projection,
/// high when the text lines are horizontal and separate.
fn profile_score(points: &[(f32, f32)], degrees: f32) -> f64 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let reach = points
        .iter()
        .map(|(x, y)| (x * x + y * y).sqrt())
        .fold(0.0f32, f32::max)
        .ceil() as i64
        + 2;
    let mut rows = vec![0u32; (2 * reach + 1) as usize];
    for &(x, y) in points {
        let row = (x * sin + y * cos).round() as i64 + reach;
        rows[row as usize] += 1;
    }
    rows.windows(2)
        .map(|pair| {
            let step = f64::from(pair[1]) - f64::from(pair[0]);
            step * step
        })
        .sum()
}

#[cfg(test)]
#[path = "preprocess_tests.rs"]
mod tests;
