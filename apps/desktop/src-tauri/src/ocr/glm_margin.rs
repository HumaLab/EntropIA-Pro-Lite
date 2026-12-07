//! The paper-coloured margin remote GLM-OCR reads an image with.
//!
//! GLM-OCR's layout stage is trained on whole pages and misses most of the
//! body of an article cropped edge to edge: on one crop of a newspaper photo
//! the z.ai API read 1119 characters where local GLM-OCR, which already reads
//! with a margin, read 3253; on others it returned only the title. The local
//! Python paths add the margin in `scripts/layout_settings.py`
//! (`padded_page` / `unpadded_box`); this module does the same for the
//! request sent to z.ai, and moves every coordinate in the answer back onto
//! the original image.
//!
//! The margin never reaches the archive: the stored image, the layout boxes
//! and the `![](page=N,bbox=[...])` region references are all in the original
//! image's coordinates.

use super::glm_ocr::{GlmOcrLayoutDetail, GlmOcrResponse};
use crate::image_edit::JPEG_QUALITY;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use regex::Regex;
use std::io::Cursor;
use std::sync::LazyLock;

/// Margin added to each side, as a fraction of the image's width or height.
/// Must equal `LAYOUT_MARGIN` in `scripts/layout_settings.py`: both paths of
/// one engine must find the same boxes on the same page.
pub(crate) const LAYOUT_MARGIN: f64 = 0.10;

static REGION_REFERENCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"!\[\]\(page=(\d+),\s*bbox=\[\s*(-?[\d.]+)\s*,\s*(-?[\d.]+)\s*,\s*(-?[\d.]+)\s*,\s*(-?[\d.]+)\s*\]\)",
    )
    .expect("valid region reference regex")
});

/// Where the original image sits inside the padded one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PageMargin {
    pub dx: u32,
    pub dy: u32,
    /// Size of the original image.
    pub width: u32,
    pub height: u32,
}

impl PageMargin {
    fn padded_width(&self) -> u32 {
        self.width + 2 * self.dx
    }

    fn padded_height(&self) -> u32 {
        self.height + 2 * self.dy
    }

    /// A box found on the padded page, `(x1, y1, x2, y2)`, on the original
    /// image and clipped to it; `None` when nothing of it is left.
    fn unpad(&self, x1: f64, y1: f64, x2: f64, y2: f64) -> Option<(u32, u32, u32, u32)> {
        let (dx, dy) = (f64::from(self.dx), f64::from(self.dy));
        let x1 = (x1.round() - dx).max(0.0);
        let y1 = (y1.round() - dy).max(0.0);
        let x2 = (x2.round() - dx).min(f64::from(self.width));
        let y2 = (y2.round() - dy).min(f64::from(self.height));
        (x2 > x1 && y2 > y1).then_some((x1 as u32, y1 as u32, x2 as u32, y2 as u32))
    }
}

/// The horizontal and vertical margin, in pixels, for an image this size.
/// Rounds half to even, like Python's `round`.
fn page_margins(width: u32, height: u32) -> (u32, u32) {
    let margin = |side: u32| (f64::from(side) * LAYOUT_MARGIN).round_ties_even() as u32;
    (margin(width), margin(height))
}

/// Median of each channel, as Pillow's `ImageStat.Stat(...).median` computes
/// it: the paper's colour, since text covers far less of a page than the
/// background does.
fn median_colour(image: &RgbImage) -> Rgb<u8> {
    let mut histograms = [[0_u64; 256]; 3];
    for pixel in image.pixels() {
        for (channel, value) in pixel.0.iter().enumerate() {
            histograms[channel][usize::from(*value)] += 1;
        }
    }
    let half = u64::from(image.width()) * u64::from(image.height()) / 2;
    let median = |histogram: &[u64; 256]| {
        let mut seen = 0;
        for (value, count) in histogram.iter().enumerate() {
            seen += count;
            if seen > half {
                return value as u8;
            }
        }
        255
    };
    Rgb([
        median(&histograms[0]),
        median(&histograms[1]),
        median(&histograms[2]),
    ])
}

/// The image GLM-OCR reads: `bytes` with a margin of its own paper colour on
/// every side, encoded as JPEG when the source is a JPEG and as PNG otherwise,
/// and where the original sits inside it.
///
/// `bytes` come from the OCR ingress, already upright
/// (`image_orient::upright_asset_bytes`); no orientation tag is read here.
pub(crate) fn padded_image(bytes: &[u8]) -> Result<(Vec<u8>, PageMargin), String> {
    let format = image::guess_format(bytes)
        .map_err(|e| format!("No pude detectar el formato de la imagen para GLM-OCR: {e}"))?;
    let source = image::load_from_memory_with_format(bytes, format)
        .map_err(|e| format!("No pude leer la imagen para GLM-OCR: {e}"))?
        .to_rgb8();
    let (width, height) = source.dimensions();
    let (dx, dy) = page_margins(width, height);
    let margin = PageMargin {
        dx,
        dy,
        width,
        height,
    };

    let mut padded = RgbImage::from_pixel(
        margin.padded_width(),
        margin.padded_height(),
        median_colour(&source),
    );
    image::imageops::replace(&mut padded, &source, i64::from(dx), i64::from(dy));

    let mut out = Cursor::new(Vec::new());
    let padded = DynamicImage::ImageRgb8(padded);
    if format == ImageFormat::Jpeg {
        padded.write_with_encoder(JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY))
    } else {
        padded.write_to(&mut out, ImageFormat::Png)
    }
    .map_err(|e| format!("No pude preparar la imagen para GLM-OCR: {e}"))?;
    Ok((out.into_inner(), margin))
}

/// Moves one layout detail back onto the original image: its box becomes
/// absolute pixels of the original, and its size the original's. `false` when
/// the box lies entirely in the margin and the detail should be dropped.
fn unpad_detail(detail: &mut GlmOcrLayoutDetail, margin: &PageMargin) -> bool {
    if let Some(content) = detail.content.as_mut() {
        *content = unpad_region_references(content, margin);
    }
    let had_box = detail.bbox_2d.len() == 4;
    let padded_box =
        super::normalized_bbox_to_pixels(detail, margin.padded_width(), margin.padded_height());
    detail.width = Some(margin.width);
    detail.height = Some(margin.height);
    let Some(padded_box) = padded_box else {
        // A detail the converter cannot place keeps no box, as before.
        detail.bbox_2d.clear();
        return !had_box;
    };
    let x1 = f64::from(padded_box.x);
    let y1 = f64::from(padded_box.y);
    let unpadded = margin.unpad(
        x1,
        y1,
        x1 + f64::from(padded_box.width),
        y1 + f64::from(padded_box.height),
    );
    match unpadded {
        // A box of at most one pixel in the corner would read as normalized.
        Some((x1, y1, x2, y2)) if x2 > 1 || y2 > 1 => {
            detail.bbox_2d = vec![x1 as f32, y1 as f32, x2 as f32, y2 as f32];
            true
        }
        _ => false,
    }
}

/// Every `![](page=N,bbox=[x1, y1, x2, y2])` region reference in `text`,
/// moved back onto the original image. A reference whose box lies entirely in
/// the margin is removed.
fn unpad_region_references(text: &str, margin: &PageMargin) -> String {
    REGION_REFERENCE
        .replace_all(text, |captures: &regex::Captures| {
            let value = |index: usize| captures[index].parse::<f64>().ok();
            match (value(2), value(3), value(4), value(5)) {
                (Some(x1), Some(y1), Some(x2), Some(y2)) => match margin.unpad(x1, y1, x2, y2) {
                    Some((x1, y1, x2, y2)) => {
                        format!("![](page={},bbox=[{x1}, {y1}, {x2}, {y2}])", &captures[1])
                    }
                    None => String::new(),
                },
                _ => captures[0].to_string(),
            }
        })
        .into_owned()
}

/// Moves a GLM-OCR answer for the padded image back onto the original one:
/// layout boxes, page sizes and region references in the markdown.
pub(crate) fn unpad_response(response: &mut GlmOcrResponse, margin: &PageMargin) {
    response.md_results = unpad_region_references(&response.md_results, margin);
    for page in &mut response.layout_details {
        page.retain_mut(|detail| unpad_detail(detail, margin));
    }
    if let Some(info) = response.data_info.as_mut() {
        for page in &mut info.pages {
            page.width = margin.width;
            page.height = margin.height;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ocr::glm_ocr::{GlmOcrDataInfo, GlmOcrPageInfo};

    const PAPER: Rgb<u8> = Rgb([230, 220, 200]);
    const INK: Rgb<u8> = Rgb([20, 20, 20]);

    /// A 100x50 page of paper with a block of ink covering a fifth of it.
    fn page() -> RgbImage {
        RgbImage::from_fn(100, 50, |x, y| {
            if (10..30).contains(&x) && (10..35).contains(&y) {
                INK
            } else {
                PAPER
            }
        })
    }

    fn encode(image: &RgbImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(image.clone())
            .write_to(&mut out, format)
            .expect("encode");
        out.into_inner()
    }

    fn margin() -> PageMargin {
        PageMargin {
            dx: 10,
            dy: 5,
            width: 100,
            height: 50,
        }
    }

    fn detail(bbox: Vec<f32>, content: &str) -> GlmOcrLayoutDetail {
        GlmOcrLayoutDetail {
            index: Some(1),
            label: Some("text".to_string()),
            bbox_2d: bbox,
            content: Some(content.to_string()),
            width: Some(120),
            height: Some(60),
        }
    }

    fn response(details: Vec<GlmOcrLayoutDetail>, markdown: &str) -> GlmOcrResponse {
        GlmOcrResponse {
            id: None,
            created: None,
            model: Some("glm-ocr".to_string()),
            md_results: markdown.to_string(),
            layout_details: vec![details],
            data_info: Some(GlmOcrDataInfo {
                num_pages: Some(1),
                pages: vec![GlmOcrPageInfo {
                    width: 120,
                    height: 60,
                }],
            }),
            request_id: None,
        }
    }

    #[test]
    fn the_margin_matches_the_local_layout_settings() {
        let settings = include_str!("../../scripts/layout_settings.py");
        assert!(
            settings.contains(&format!("LAYOUT_MARGIN = {LAYOUT_MARGIN:.2}")),
            "LAYOUT_MARGIN differs from scripts/layout_settings.py"
        );
    }

    #[test]
    fn the_margin_is_a_tenth_of_each_side_rounded_like_python() {
        assert_eq!(page_margins(100, 50), (10, 5));
        assert_eq!(page_margins(1967, 1568), (197, 157));
        // Python's round(2.5) is 2.
        assert_eq!(page_margins(25, 35), (2, 4));
    }

    #[test]
    fn a_png_page_is_padded_with_its_paper_colour_and_kept_intact() {
        let (bytes, margin) = padded_image(&encode(&page(), ImageFormat::Png)).expect("padded");

        assert_eq!(
            margin,
            PageMargin {
                dx: 10,
                dy: 5,
                width: 100,
                height: 50
            }
        );
        assert_eq!(image::guess_format(&bytes).unwrap(), ImageFormat::Png);
        let padded = image::load_from_memory(&bytes).unwrap().to_rgb8();
        assert_eq!(padded.dimensions(), (120, 60));
        for (x, y) in [(0, 0), (119, 59), (5, 30), (60, 2), (115, 30), (60, 57)] {
            assert_eq!(*padded.get_pixel(x, y), PAPER, "margin pixel ({x}, {y})");
        }
        let original = page();
        for (x, y, pixel) in original.enumerate_pixels() {
            assert_eq!(
                padded.get_pixel(x + 10, y + 5),
                pixel,
                "page pixel ({x}, {y})"
            );
        }
    }

    #[test]
    fn a_jpeg_page_is_sent_as_a_jpeg() {
        let (bytes, margin) = padded_image(&encode(&page(), ImageFormat::Jpeg)).expect("padded");

        assert_eq!(image::guess_format(&bytes).unwrap(), ImageFormat::Jpeg);
        let padded = image::load_from_memory(&bytes).unwrap().to_rgb8();
        assert_eq!(padded.dimensions(), (120, 60));
        assert_eq!((margin.dx, margin.dy), (10, 5));
    }

    #[test]
    fn something_that_is_not_an_image_is_refused() {
        assert!(padded_image(b"not an image").is_err());
    }

    #[test]
    fn layout_boxes_move_back_onto_the_original_image() {
        let mut answer = response(
            vec![
                // Absolute, x1 y1 x2 y2 on the padded page.
                detail(vec![20.0, 15.0, 40.0, 40.0], "body"),
                // Normalized on the padded page: 12..108 x 6..54 pixels.
                detail(vec![0.1, 0.1, 0.9, 0.9], "wide"),
                // Reaches into the margin: clipped to the page.
                detail(vec![2.0, 1.0, 50.0, 30.0], "edge"),
            ],
            "",
        );

        unpad_response(&mut answer, &margin());

        let boxes = answer.layout_details[0]
            .iter()
            .map(|detail| detail.bbox_2d.clone())
            .collect::<Vec<_>>();
        assert_eq!(
            boxes,
            vec![
                vec![10.0, 10.0, 30.0, 35.0],
                vec![2.0, 1.0, 98.0, 49.0],
                vec![0.0, 0.0, 40.0, 25.0],
            ]
        );
        assert!(answer.layout_details[0]
            .iter()
            .all(|detail| (detail.width, detail.height) == (Some(100), Some(50))));
        let page = &answer.data_info.as_ref().unwrap().pages[0];
        assert_eq!((page.width, page.height), (100, 50));
    }

    #[test]
    fn a_box_entirely_in_the_margin_is_dropped() {
        let mut answer = response(
            vec![
                detail(vec![0.0, 0.0, 8.0, 60.0], "left margin"),
                detail(vec![111.0, 2.0, 119.0, 58.0], "right margin"),
                detail(vec![20.0, 15.0, 40.0, 40.0], "body"),
            ],
            "",
        );

        unpad_response(&mut answer, &margin());

        let kept = answer.layout_details[0]
            .iter()
            .map(|detail| detail.content.as_deref().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(kept, vec!["body"]);
    }

    #[test]
    fn a_detail_without_a_box_is_kept_without_one() {
        let mut answer = response(vec![detail(Vec::new(), "# Title")], "");

        unpad_response(&mut answer, &margin());

        assert_eq!(answer.layout_details[0].len(), 1);
        assert!(answer.layout_details[0][0].bbox_2d.is_empty());
    }

    #[test]
    fn region_references_move_back_and_those_in_the_margin_go() {
        let markdown = "# Title\n\n![](page=0,bbox=[20, 15, 40, 40])\n\nText\n\n![](page=0,bbox=[0,0,8,60])\n\n![](page=0,bbox=[5, 2, 50, 30])";
        let mut answer = response(
            vec![{
                let mut figure = detail(
                    vec![20.0, 15.0, 40.0, 40.0],
                    "![](page=0,bbox=[20, 15, 40, 40])",
                );
                figure.label = Some("image".to_string());
                figure
            }],
            markdown,
        );

        unpad_response(&mut answer, &margin());

        assert_eq!(
            answer.md_results,
            "# Title\n\n![](page=0,bbox=[10, 10, 30, 35])\n\nText\n\n\n\n![](page=0,bbox=[0, 0, 40, 25])"
        );
        assert_eq!(
            answer.layout_details[0][0].content.as_deref(),
            Some("![](page=0,bbox=[10, 10, 30, 35])")
        );
    }

    #[test]
    fn a_reference_with_alt_text_or_three_numbers_is_left_alone() {
        let text = "![alt](page=0,bbox=[20,15,40,40]) ![](page=0,bbox=[1,2,3])";
        assert_eq!(unpad_region_references(text, &margin()), text);
    }
}
