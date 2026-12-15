use super::{postprocess, LayoutBlock, LayoutV4Engine};
use std::path::Path;

pub(crate) fn row(class: u8, score: f32, [x1, y1, x2, y2]: [f32; 4]) -> [f32; 10] {
    [f32::from(class), score, x1, y1, x2, y1, x2, y2, x1, y2]
}

pub(crate) fn decode(rows: &[[f32; 10]], d2ro: &[usize]) -> Vec<LayoutBlock> {
    let queries: Vec<i32> = (0..rows.len() as i32).map(|i| 299 - 3 * i).collect();
    let mut rel = vec![0.0; 300 * 300];
    for (i, &a) in d2ro.iter().enumerate() {
        for &b in &d2ro[i + 1..] {
            rel[queries[a] as usize * 300 + queries[b] as usize] = 10.0;
            rel[queries[b] as usize * 300 + queries[a] as usize] = -10.0;
        }
    }
    postprocess(
        rows.as_flattened(),
        &queries,
        &rel,
        &vec![0.0; rel.len()],
        300.0,
        300.0,
    )
    .unwrap()
}

#[test]
fn decodes_quads_in_original_pixels_and_flags_nontext_and_insets() {
    let rows = [
        [2.0, 0.4, -8.0, 90.0, 120.0, 100.0, 129.0, 301.0, 5.0, 299.0],
        row(22, 0.39, [140.0, 20.0, 190.0, 48.0]),
        row(22, 0.8, [295.0, 20.0, 298.0, 48.0]),
        row(21, 0.92, [155.0, 100.0, 295.0, 200.0]),
        row(12, 0.95, [0.0, 0.0, 295.0, 25.0]),
    ];
    let blocks = decode(&rows, &[0, 1, 2, 3, 4]);
    assert_eq!(blocks.len(), 3);
    assert_eq!(
        blocks[0],
        LayoutBlock {
            order: 0,
            label: "aside_text",
            bbox: [0.0, 90.0, 129.0, 300.0],
            quad: [0.0, 90.0, 120.0, 100.0, 129.0, 300.0, 5.0, 299.0],
            is_text: true,
            ocr_bbox: [0.0, 90.0, 129.0, 300.0],
            is_inset: true,
        }
    );
    assert_eq!(
        (
            blocks[1].order,
            blocks[1].label,
            blocks[1].is_text,
            blocks[1].is_inset
        ),
        (1, "table", true, false)
    );
    assert_eq!(
        (
            blocks[2].order,
            blocks[2].label,
            blocks[2].is_text,
            blocks[2].is_inset
        ),
        (2, "header", true, false)
    );
}

#[test]
fn keeps_fragments_outside_the_quarter_offset_nms_winner() {
    let left = [10.0, 50.0, 145.0, 250.0];
    let right = [140.0, 50.0, 280.0, 250.0];
    let image = [25.0, 65.0, 80.0, 95.0];
    let fragment = [15.0, 255.0, 80.0, 290.0];
    let blocks = decode(
        &[
            row(22, 0.85, left),
            row(22, 0.96, [15.0, 55.0, 80.0, 141.0]),
            row(22, 0.9, right),
            row(14, 0.98, image),
            row(22, 0.80, [10.0, 100.0, 145.0, 300.0]),
            row(22, 0.70, fragment),
        ],
        &[1, 0, 2, 3, 4, 5],
    );
    assert_eq!(
        blocks
            .iter()
            .map(|b| (b.order, b.bbox, b.is_text))
            .collect::<Vec<_>>(),
        [
            (0, left, true),
            (1, right, true),
            (2, image, false),
            (3, fragment, true)
        ]
    );
}

#[test]
fn suppresses_aliases_under_different_labels() {
    let headline = [10.0, 65.0, 290.0, 95.0];
    let header = [10.0, 10.0, 290.0, 36.0];
    let blocks = decode(
        &[
            row(6, 0.78, headline),
            row(17, 0.89, headline),
            row(22, 0.87, headline),
            row(22, 0.99, header),
            row(12, 0.77, header),
        ],
        &[4, 3, 1, 0, 2],
    );
    assert_eq!(
        blocks
            .iter()
            .map(|b| (b.order, b.label, b.bbox, b.is_text))
            .collect::<Vec<_>>(),
        [
            (0, "header", header, true),
            (1, "doc_title", headline, true)
        ]
    );
}

#[test]
fn keeps_alternate_label_when_its_alias_loses_nms() {
    let left = [10.0, 50.0, 110.0, 150.0];
    let right = [40.0, 50.0, 140.0, 150.0];
    let alternate = [6.0, 50.0, 106.0, 150.0];
    let blocks = decode(
        &[
            row(22, 0.85, left),
            row(22, 0.9, right),
            row(2, 0.8, alternate),
        ],
        &[0, 2, 1],
    );
    assert_eq!(
        blocks
            .iter()
            .map(|b| (b.order, b.label, b.bbox, b.is_text, b.ocr_bbox))
            .collect::<Vec<_>>(),
        [
            (0, "aside_text", alternate, true, alternate),
            (1, "text", right, true, right),
        ]
    );
}

#[test]
fn expanded_crop_owns_small_text_in_the_protruding_strip() {
    let body = [20.0, 20.0, 120.0, 120.0];
    let inset = [90.0, 65.0, 125.2, 115.0];
    // The rounded crop already reads the whole fragment, although the float
    // intersection with the expanded crop is below the containment threshold.
    let fragment = [121.9, 75.0, 125.95, 95.0];
    let blocks = decode(
        &[
            row(22, 0.9, body),
            row(2, 0.85, inset),
            row(22, 0.8, fragment),
        ],
        &[0, 1, 2],
    );
    assert_eq!(
        blocks
            .iter()
            .map(|b| (b.order, b.label, b.bbox, b.is_text))
            .collect::<Vec<_>>(),
        [
            (0, "text", body, true),
            (1, "aside_text", inset, false),
            (2, "text", fragment, false),
        ]
    );
    let [left, top, right, bottom] = blocks[0].ocr_bbox;
    assert_eq!(
        [left.floor(), top.floor(), right.ceil(), bottom.ceil()],
        [20.0, 20.0, 126.0, 120.0]
    );
}

#[test]
fn does_not_expand_into_separate_text_in_the_l_corner() {
    let body = [20.0, 20.0, 120.0, 120.0];
    let inset = [90.0, 65.0, 125.0, 115.0];
    let corner = [121.0, 25.0, 125.0, 45.0];
    let blocks = decode(
        &[
            row(22, 0.9, body),
            row(2, 0.85, inset),
            row(10, 0.8, corner),
        ],
        &[0, 2, 1],
    );
    assert_eq!(
        blocks
            .iter()
            .map(|b| (b.order, b.label, b.bbox, b.is_text, b.ocr_bbox))
            .collect::<Vec<_>>(),
        [
            (0, "text", body, true, body),
            (1, "footnote", corner, true, corner),
            (2, "aside_text", inset, true, inset),
        ]
    );
}

#[test]
fn moves_only_spanning_titles_before_the_columns_below() {
    let blocks = decode(
        &[
            row(22, 0.95, [20.0, 121.0, 125.0, 270.0]),
            row(22, 0.86, [155.0, 140.0, 280.0, 270.0]),
            row(6, 0.78, [10.0, 65.0, 290.0, 95.0]),
            row(17, 0.78, [20.0, 100.0, 280.0, 123.0]),
            row(17, 0.79, [30.0, 126.0, 100.0, 138.0]),
            row(22, 0.85, [15.0, 10.0, 270.0, 55.0]),
        ],
        &[5, 1, 0, 2, 3, 4],
    );
    assert_eq!(
        blocks
            .iter()
            .map(|b| (b.order, b.label, b.bbox[0]))
            .collect::<Vec<_>>(),
        [
            (0, "text", 15.0),
            (1, "doc_title", 10.0),
            (2, "paragraph_title", 20.0),
            (3, "text", 155.0),
            (4, "text", 20.0),
            (5, "paragraph_title", 30.0),
        ]
    );
}

#[test]
fn preserves_d2ro_order_without_a_spanning_title() {
    let blocks = decode(
        &[
            row(22, 0.87, [20.0, 50.0, 125.0, 120.0]),
            row(14, 0.86, [155.0, 140.0, 280.0, 270.0]),
            row(22, 0.98, [15.0, 10.0, 270.0, 40.0]),
            row(22, 0.89, [20.0, 150.0, 130.0, 270.0]),
        ],
        &[1, 0, 3, 2],
    );
    assert_eq!(
        blocks
            .iter()
            .map(|b| (b.order, b.label, b.bbox[1]))
            .collect::<Vec<_>>(),
        [
            (0, "image", 140.0),
            (1, "text", 50.0),
            (2, "text", 150.0),
            (3, "text", 10.0)
        ]
    );
}

#[test]
#[ignore = "requires ENTROPIA_V4_LAYOUT_MODEL and ENTROPIA_V4_LAYOUT_PAGE"]
fn detects_real_page_in_reading_order() {
    let model = std::env::var_os("ENTROPIA_V4_LAYOUT_MODEL").expect("set ENTROPIA_V4_LAYOUT_MODEL");
    let page = std::env::var_os("ENTROPIA_V4_LAYOUT_PAGE").expect("set ENTROPIA_V4_LAYOUT_PAGE");
    let page = Path::new(&page);
    let image = image::open(page).expect("open layout test page");
    let model = std::fs::read(model).expect("read V4 model");
    let mut engine = LayoutV4Engine::from_bytes(&model, 4).expect("load official V4 model");
    let blocks = engine.detect(&image).expect("detect V4 layout");
    let text_blocks = blocks.iter().filter(|block| block.is_text).count();
    println!("V4 found {} blocks ({text_blocks} text)", blocks.len());
    assert!(text_blocks > 0);
    assert!(blocks.iter().enumerate().all(|(i, block)| block.order == i));

    if page.file_name().and_then(|name| name.to_str()) == Some("IMG_9120.JPG") {
        for block in blocks.iter().filter(|block| block.is_text) {
            assert_eq!(
                blocks
                    .iter()
                    .filter(|other| other.is_text && other.bbox == block.bbox)
                    .count(),
                1,
                "duplicated text crop at order {}",
                block.order
            );
        }
        let headline = blocks
            .iter()
            .find(|block| block.label == "doc_title")
            .expect("detect headline");
        let mid = (headline.bbox[0] + headline.bbox[2]) / 2.0;
        let first = |left: bool| {
            blocks
                .iter()
                .find(|b| {
                    b.label == "text"
                        && b.bbox[1] > headline.bbox[1]
                        && b.bbox[3] > headline.bbox[3]
                        && (b.bbox[0] + b.bbox[2] < 2.0 * mid) == left
                })
                .expect("detect text column")
                .order
        };
        let (left, right) = (first(true), first(false));
        assert!(
            headline.order < left && headline.order < right,
            "headline {}, left column {left}, right column {right}",
            headline.order
        );
        println!(
            "IMG_9120 headline {} before columns {left} and {right} (zero-based)",
            headline.order
        );
    }
}
