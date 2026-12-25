//! Automatic orientation and deskew for a loose image, before OCR.
//!
//! [`preprocess`] takes an upright (EXIF applied) picture and returns a new one
//! only when something changed: first, for a photo of a page on a darker
//! background, the page is found as a quadrilateral and flattened to a
//! rectangle cropped to it; then a lossless 90/180/270 turn when the PP-LCNet
//! document orientation model agrees with itself across the four turns of the
//! picture; then a straightening of what skew is left, estimated from the
//! horizontal projection of the page's letters.
//!
//! The module is not feature gated: `ocr_rs` is linked in Lite and Pro, and
//! the only difference between them is where the orientation model file lives
//! (see `doc_orientation_local`).

use super::paddle::rotate_image;
use crate::image_edit::rotate_on_expanded_canvas;
use image::imageops::FilterType;
use image::{DynamicImage, GrayImage, Rgba, RgbaImage};
use imageproc::contrast::{otsu_level, threshold, ThresholdType};
use imageproc::filter::gaussian_blur_f32;
use imageproc::geometric_transformations::{warp_into, Border, Interpolation, Projection};
use imageproc::geometry::convex_hull;
use imageproc::point::Point;
use imageproc::region_labelling::{connected_components, Connectivity};
use std::path::Path;

/// The four corners of a page, in pixels: top-left, top-right, bottom-right,
/// bottom-left.
pub(crate) type Quad = [(f32, f32); 4];

/// Page detection runs on a copy whose long side is at most this.
const PAGE_WORKING_LONG_SIDE: u32 = 1000;
/// Blur applied before separating the page from its background, so the text
/// does not punch the page full of holes and sensor noise does not matter.
const PAGE_BLUR_SIGMA: f32 = 1.0;
/// The page and its background must differ by at least this many gray levels
/// on average (a light page on a light table is not found).
const PAGE_MIN_CONTRAST: f32 = 40.0;
/// Across each of the four sides of the page, the paper just inside must be
/// at least this many gray levels brighter than the background just outside.
/// Rejects gradual vignetting and printed inner frames where paper continues
/// outside the detected box.
const PAGE_MIN_EDGE_STEP: f32 = 35.0;
/// The page's share of the picture, as a quadrilateral. A smaller one is not
/// the subject; a larger one is a scan that fills the frame.
const PAGE_MIN_AREA_SHARE: f32 = 0.15;
const PAGE_MAX_AREA_SHARE: f32 = 0.97;
/// Every corner of a page seen in perspective stays within these angles.
const PAGE_MIN_CORNER_DEGREES: f32 = 45.0;
const PAGE_MAX_CORNER_DEGREES: f32 = 135.0;
/// The four corners must enclose at least this share of the area of the
/// shape's convex hull: otherwise the shape is not a quadrilateral.
const PAGE_MIN_HULL_FILL: f32 = 0.9;
/// A corner closer than this share of the long side to the picture's edge is
/// on the edge; two of them mean the frame cuts the page.
const PAGE_BORDER_MARGIN_SHARE: f32 = 0.005;

/// The turns, clockwise, the picture is shown to the model in.
const ORIENTATION_TURNS: [i32; 4] = [0, 90, 180, 270];
/// Turns that must name the same orientation for it to be applied. On real
/// pages the model's confidence stays near 0.45 whatever the answer, so its
/// absolute value says nothing; its agreement with itself does.
const ORIENTATION_MIN_VOTES: u8 = 3;
/// The model resizes its input to a few hundred pixels, so the vote runs on a
/// copy whose long side is at most this.
const ORIENTATION_PROBE_LONG_SIDE: u32 = 1024;

/// The widest skew the search looks for, either way. Wide enough for a page
/// photographed by hand, once the page has been flattened.
const DESKEW_MAX_DEGREES: f32 = 15.0;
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

impl OrientationVote {
    /// The clockwise turn that brings the picture upright: 0 when it already
    /// is, or when fewer than [`ORIENTATION_MIN_VOTES`] turns agree.
    pub(crate) fn correction(self) -> i32 {
        if self.votes >= ORIENTATION_MIN_VOTES {
            (360 - self.angle) % 360
        } else {
            0
        }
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
    /// Whether the page was found in the picture and flattened to a
    /// rectangle.
    pub perspective_corrected: bool,
}

/// The turn and the straightening, given the model's vote (`None` when there
/// is no model or it failed): bring the page upright when at least
/// [`ORIENTATION_MIN_VOTES`] turns agree it is not, then straighten the turned
/// page. The image is `None` when nothing changed. [`preprocess`] runs this on
/// the flattened page.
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
        perspective_corrected: false,
    };

    report.rotation_degrees = vote.map_or(0, OrientationVote::correction);
    let mut current: Option<DynamicImage> =
        (report.rotation_degrees != 0).then(|| rotate_image(image, report.rotation_degrees));

    let skew = estimate_skew(current.as_ref().unwrap_or(image));
    if skew.abs() >= DESKEW_APPLY_MIN_DEGREES {
        report.skew_degrees = skew;
        current = Some(rotate_by(current.as_ref().unwrap_or(image), skew));
    }
    (current, report)
}

/// Scale a DocQuadNet prediction into the page detector's working image and
/// apply the same page-shape and dark-surround gates used by the classic path.
fn model_quad_is_guarded_page(image: &DynamicImage, quad: Quad) -> bool {
    let gray = working_copy(image, PAGE_WORKING_LONG_SIDE);
    let (width, height) = gray.dimensions();
    if width < 8 || height < 8 || image.width() == 0 || image.height() == 0 {
        return false;
    }
    let scaled = quad.map(|(x, y)| {
        (
            x * width as f32 / image.width() as f32,
            y * height as f32 / image.height() as f32,
        )
    });
    let hull_area = polygon_area(&scaled);
    let blurred = gaussian_blur_f32(&gray, PAGE_BLUR_SIGMA);
    plausible_page(scaled, hull_area, width, height) && has_dark_surround(&blurred, scaled)
}

/// Two ordered quads agree when every corresponding corner is within 5% of
/// the source's long side. Both detectors emit TL, TR, BR, BL ordering.
fn page_quads_agree(left: Quad, right: Quad, image: &DynamicImage) -> bool {
    let tolerance = image.width().max(image.height()) as f32 * 0.05;
    left.iter()
        .zip(right)
        .all(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1) <= tolerance)
}

/// Use DocQuadNet as a guarded rescue and as an agreement check on classic
/// detections. A low-confidence or failed model leaves the classic result
/// untouched; a confident disagreement vetoes the crop; a model-only crop
/// must pass the same geometry and dark-surround gates as classic detection.
fn combine_page_quads(
    image: &DynamicImage,
    classic: Option<Quad>,
    model: Option<super::doc_quad::DocQuadPrediction>,
) -> Option<Quad> {
    let Some(model) = model.filter(|prediction| {
        prediction.confidence.is_finite()
            && prediction.confidence >= super::doc_quad::CONFIDENCE_FLOOR
    }) else {
        return classic;
    };

    if let Some(classic) = classic {
        return page_quads_agree(classic, model.quad, image).then_some(classic);
    }

    model_quad_is_guarded_page(image, model.quad).then_some(model.quad)
}

/// Page flattening, orientation, then deskew. `orientation_model` and
/// `doc_quad_model` are `None` when their verified model files are unavailable.
/// DocQuadNet is optional: inference failure keeps the classic fallback.
pub(crate) fn preprocess_with_models(
    image: &DynamicImage,
    orientation_model: Option<&DocOrientation>,
    mut doc_quad_model: Option<&mut super::doc_quad::DocQuadNet>,
) -> (Option<DynamicImage>, PreprocessReport) {
    let classic = detect_page_quad(image);
    let prediction = doc_quad_model
        .as_mut()
        .and_then(|model| model.predict(image).ok());
    let flat =
        combine_page_quads(image, classic, prediction).and_then(|quad| warp_page(image, quad));
    let page = flat.as_ref().unwrap_or(image);
    let (changed, mut report) =
        preprocess_with_vote(page, orientation_model.and_then(|model| model.vote(page)));
    report.perspective_corrected = flat.is_some();
    (changed.or(flat), report)
}

/// Page flattening, orientation, then deskew without the optional DocQuadNet
/// rescue. Existing callers without the downloaded model retain the classic
/// detection path unchanged.
#[cfg(test)]
pub(crate) fn preprocess(
    image: &DynamicImage,
    model: Option<&DocOrientation>,
) -> (Option<DynamicImage>, PreprocessReport) {
    preprocess_with_models(image, model, None)
}

/// `rgba` in the colour type of `source`: transparency is kept only when the
/// source had it.
fn like_source(source: &DynamicImage, rgba: RgbaImage) -> DynamicImage {
    match source.color() {
        image::ColorType::L8 => DynamicImage::ImageRgba8(rgba).to_luma8().into(),
        image::ColorType::La8 => DynamicImage::ImageRgba8(rgba).to_luma_alpha8().into(),
        color if color.has_alpha() => DynamicImage::ImageRgba8(rgba),
        _ => DynamicImage::ImageRgba8(rgba).to_rgb8().into(),
    }
}

/// `image` turned clockwise by `degrees` on a grown canvas whose corners take
/// the median colour of the picture's border. Transparency is kept only when
/// the source had it.
fn rotate_by(image: &DynamicImage, degrees: f32) -> DynamicImage {
    let source = image.to_rgba8();
    let turned = rotate_on_expanded_canvas(&source, degrees, border_median(&source));
    like_source(image, turned)
}

/// The page in `image`, when it is a photo of one on a clearly different
/// background: its four corners in full-resolution pixels. `None` for a scan
/// that fills the frame, a page on a background of similar brightness, or a
/// shape that is not a believable quadrilateral.
///
/// The picture is blurred and split in two by Otsu's threshold; the largest
/// light region is taken to be the page, and the extremes of its convex hull
/// along the diagonals are its corners.
pub(crate) fn detect_page_quad(image: &DynamicImage) -> Option<Quad> {
    let gray = working_copy(image, PAGE_WORKING_LONG_SIDE);
    let (width, height) = gray.dimensions();
    if width < 8 || height < 8 {
        return None;
    }
    let blurred = gaussian_blur_f32(&gray, PAGE_BLUR_SIGMA);
    let level = otsu_level(&blurred);

    let (mut light_sum, mut light_count, mut dark_sum, mut dark_count) = (0u64, 0u64, 0u64, 0u64);
    for pixel in blurred.pixels() {
        if pixel[0] > level {
            light_sum += u64::from(pixel[0]);
            light_count += 1;
        } else {
            dark_sum += u64::from(pixel[0]);
            dark_count += 1;
        }
    }
    if light_count == 0 || dark_count == 0 {
        return None;
    }
    let contrast = light_sum as f32 / light_count as f32 - dark_sum as f32 / dark_count as f32;
    if contrast < PAGE_MIN_CONTRAST {
        return None;
    }

    let mask = threshold(&blurred, level, ThresholdType::Binary);
    let labels = connected_components(&mask, Connectivity::Four, image::Luma([0u8]));
    let mut sizes = vec![0u32; labels.pixels().map(|p| p[0]).max().unwrap_or(0) as usize + 1];
    for label in labels.pixels() {
        sizes[label[0] as usize] += 1;
    }
    let page_label = (1..sizes.len()).max_by_key(|&label| sizes[label])? as u32;

    // Only the edge of the region shapes its hull.
    let inside = |x: i64, y: i64| {
        x >= 0
            && y >= 0
            && x < i64::from(width)
            && y < i64::from(height)
            && labels.get_pixel(x as u32, y as u32)[0] == page_label
    };
    let mut edge = Vec::new();
    for (x, y, label) in labels.enumerate_pixels() {
        let (xi, yi) = (i64::from(x), i64::from(y));
        if label[0] == page_label
            && !(inside(xi - 1, yi)
                && inside(xi + 1, yi)
                && inside(xi, yi - 1)
                && inside(xi, yi + 1))
        {
            edge.push(Point::new(x as i32, y as i32));
        }
    }
    let hull = convex_hull(edge);
    if hull.len() < 3 {
        return None;
    }

    // Top-left minimizes x+y, bottom-right maximizes it; top-right maximizes
    // x-y, bottom-left minimizes it.
    let by = |key: fn(&Point<i32>) -> i32, largest: bool| {
        let points = hull.iter();
        if largest {
            points.max_by_key(|p| key(p))
        } else {
            points.min_by_key(|p| key(p))
        }
        .map(|p| (p.x as f32, p.y as f32))
    };
    let corners = [
        by(|p| p.x + p.y, false)?,
        by(|p| p.x - p.y, true)?,
        by(|p| p.x + p.y, true)?,
        by(|p| p.x - p.y, false)?,
    ];

    let hull_area = polygon_area(
        &hull
            .iter()
            .map(|p| (p.x as f32, p.y as f32))
            .collect::<Vec<_>>(),
    );
    if !plausible_page(corners, hull_area, width, height) || !has_dark_surround(&blurred, corners) {
        return None;
    }
    let (scale_x, scale_y) = (
        image.width() as f32 / width as f32,
        image.height() as f32 / height as f32,
    );
    Some(corners.map(|(x, y)| (x * scale_x, y * scale_y)))
}

/// Whether all four sides of `corners` sit on a clear brightness drop from
/// paper (just inside) to a darker background (just outside). A full-frame
/// scan with vignetting or a printed inner border fails this check because
/// either the side runs flush with the image edge or paper continues outside.
fn has_dark_surround(blurred: &GrayImage, corners: Quad) -> bool {
    let (width, height) = blurred.dimensions();
    let max_x = (width - 1) as f32;
    let max_y = (height - 1) as f32;
    let offset = (width.min(height) as f32 * 0.025).clamp(6.0, 20.0);
    let cx = corners.iter().map(|c| c.0).sum::<f32>() / 4.0;
    let cy = corners.iter().map(|c| c.1).sum::<f32>() / 4.0;

    const SAMPLES: usize = 9;
    for index in 0..4 {
        let a = corners[index];
        let b = corners[(index + 1) % 4];
        let (ex, ey) = (b.0 - a.0, b.1 - a.1);
        let len = ex.hypot(ey);
        if len < 1.0 {
            return false;
        }
        let (mut nx, mut ny) = (ey / len, -ex / len);
        let (mx, my) = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
        if (mx - cx) * nx + (my - cy) * ny < 0.0 {
            nx = -nx;
            ny = -ny;
        }

        let mut inside = Vec::with_capacity(SAMPLES);
        let mut outside = Vec::with_capacity(SAMPLES);
        for k in 0..SAMPLES {
            let t = 0.15 + 0.70 * (k as f32 / (SAMPLES - 1) as f32);
            let px = a.0 + ex * t;
            let py = a.1 + ey * t;
            let (ix, iy) = (px - offset * nx, py - offset * ny);
            let (ox, oy) = (px + offset * nx, py + offset * ny);
            if ix < 0.0
                || iy < 0.0
                || ix > max_x
                || iy > max_y
                || ox < 0.0
                || oy < 0.0
                || ox > max_x
                || oy > max_y
            {
                continue;
            }
            inside.push(blurred.get_pixel(ix.round() as u32, iy.round() as u32)[0]);
            outside.push(blurred.get_pixel(ox.round() as u32, oy.round() as u32)[0]);
        }
        if inside.len() < SAMPLES.div_ceil(2) {
            return false;
        }
        inside.sort_unstable();
        outside.sort_unstable();
        let inside_p75 = f32::from(inside[(inside.len() * 3) / 4]);
        let outside_med = f32::from(outside[outside.len() / 2]);
        if inside_p75 - outside_med < PAGE_MIN_EDGE_STEP {
            return false;
        }
    }
    true
}

/// Area of the polygon through `points`, whatever its winding.
fn polygon_area(points: &[(f32, f32)]) -> f32 {
    let twice: f32 = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
        .sum();
    twice.abs() / 2.0
}

/// Whether `corners`, found in a `width` x `height` picture, are a page: a
/// convex quadrilateral that is most of its hull, takes 15-97 % of the
/// picture, has no corner sharper than 45° or wider than 135°, and is not
/// cut by the frame (no more than one corner on the picture's edge).
fn plausible_page(corners: Quad, hull_area: f32, width: u32, height: u32) -> bool {
    let area = polygon_area(&corners);
    let picture = (width * height) as f32;
    if area < PAGE_MIN_AREA_SHARE * picture
        || area > PAGE_MAX_AREA_SHARE * picture
        || area < PAGE_MIN_HULL_FILL * hull_area
    {
        return false;
    }

    let mut turn = 0.0f32;
    for index in 0..4 {
        let (previous, corner, next) = (
            corners[(index + 3) % 4],
            corners[index],
            corners[(index + 1) % 4],
        );
        let (ax, ay) = (previous.0 - corner.0, previous.1 - corner.1);
        let (bx, by) = (next.0 - corner.0, next.1 - corner.1);
        let cross = ax * by - ay * bx;
        if cross == 0.0 || (turn != 0.0 && cross.signum() != turn.signum()) {
            return false;
        }
        turn = cross;
        let angle = cross.abs().atan2(ax * bx + ay * by).to_degrees();
        if !(PAGE_MIN_CORNER_DEGREES..=PAGE_MAX_CORNER_DEGREES).contains(&angle) {
            return false;
        }
    }

    let margin = (width.max(height) as f32 * PAGE_BORDER_MARGIN_SHARE).max(2.0);
    let on_edge = corners
        .iter()
        .filter(|&&(x, y)| {
            x <= margin
                || y <= margin
                || x >= (width - 1) as f32 - margin
                || y >= (height - 1) as f32 - margin
        })
        .count();
    on_edge <= 1
}

/// The page inside `quad` as an upright rectangle: its width and height are
/// the means of the quadrilateral's opposite sides, and it is sampled
/// bilinearly. `None` when the corners do not define a projection.
fn warp_page(image: &DynamicImage, quad: Quad) -> Option<DynamicImage> {
    let [top_left, top_right, bottom_right, bottom_left] = quad;
    let length = |a: (f32, f32), b: (f32, f32)| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
    let width = ((length(top_left, top_right) + length(bottom_left, bottom_right)) / 2.0).round();
    let height = ((length(top_left, bottom_left) + length(top_right, bottom_right)) / 2.0).round();
    if width < 2.0 || height < 2.0 {
        return None;
    }
    let (right, bottom) = (width - 1.0, height - 1.0);
    let projection = Projection::from_control_points(
        quad,
        [(0.0, 0.0), (right, 0.0), (right, bottom), (0.0, bottom)],
    )?;
    let mut flat = RgbaImage::new(width as u32, height as u32);
    warp_into(
        &image.to_rgba8(),
        projection,
        Interpolation::Bilinear,
        Border::Replicate,
        &mut flat,
    );
    Some(like_source(image, flat))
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
    let points = letter_points(&working_copy(image, DESKEW_WORKING_LONG_SIDE));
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

    // A sharp peak can fall between coarse grid points, especially across the
    // wider range. Sample each coarse cell at fine resolution before choosing.
    let coarse = (-max_tenths..=max_tenths)
        .step_by(COARSE_STEP_TENTHS as usize)
        .map(|center| {
            best_of(
                (center - COARSE_STEP_TENTHS / 2..=center + COARSE_STEP_TENTHS / 2)
                    .filter(|tenths| tenths.abs() <= max_tenths)
                    .collect(),
            )
        })
        .max_by(|a, b| {
            score(*a)
                .total_cmp(&score(*b))
                .then_with(|| b.abs().cmp(&a.abs()))
        })
        .unwrap_or(0);
    let fine = best_of(
        (coarse - COARSE_STEP_TENTHS..=coarse + COARSE_STEP_TENTHS)
            .step_by(FINE_STEP_TENTHS as usize)
            .filter(|tenths| tenths.abs() <= max_tenths)
            .collect(),
    );
    fine as f32 / 10.0
}

/// A grayscale copy of `image` whose long side is at most `max_long_side`.
fn working_copy(image: &DynamicImage, max_long_side: u32) -> GrayImage {
    let gray = image.to_luma8();
    let (width, height) = gray.dimensions();
    let long_side = width.max(height);
    if long_side <= max_long_side {
        return gray;
    }
    let scale = max_long_side as f32 / long_side as f32;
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
