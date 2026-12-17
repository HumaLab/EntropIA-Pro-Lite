use super::*;
use crate::image_edit::rotate_on_expanded_canvas;
use image::{GenericImageView, Rgb, RgbImage, Rgba};
use std::path::PathBuf;

/// A paper colour that is not white, so a white fill would show.
const PAPER: Rgb<u8> = Rgb([236, 228, 210]);
const INK: Rgb<u8> = Rgb([25, 25, 30]);

/// A page of text-like lines: dark word blocks of varying width on paper,
/// perfectly horizontal. Deterministic.
fn straight_page() -> RgbImage {
    let (width, height) = (1000u32, 1300u32);
    let mut page = RgbImage::from_pixel(width, height, PAPER);
    let mut seed = 0x2545_f491_u32;
    let mut next = move |modulus: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) % modulus
    };
    let mut top = 110;
    while top + 16 < height - 110 {
        let mut left = 90;
        while left < width - 90 {
            let word = 25 + next(90);
            for y in top..top + 14 {
                for x in left..(left + word).min(width - 90) {
                    page.put_pixel(x, y, INK);
                }
            }
            left += word + 12 + next(10);
        }
        top += 38;
    }
    page
}

/// `page` turned clockwise by `degrees` on a grown canvas filled with paper.
fn skewed(page: &RgbImage, degrees: f32) -> DynamicImage {
    let rgba = DynamicImage::ImageRgb8(page.clone()).to_rgba8();
    let turned =
        rotate_on_expanded_canvas(&rgba, degrees, Rgba([PAPER[0], PAPER[1], PAPER[2], 255]));
    DynamicImage::ImageRgba8(turned)
}

fn assert_close(actual: f32, expected: f32, tolerance: f32, what: &str) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{what}: {actual} is not within {tolerance} of {expected}"
    );
}

#[test]
fn deskew_recovers_a_clockwise_skew_as_a_counter_clockwise_correction() {
    let image = skewed(&straight_page(), 2.5);
    assert_close(estimate_skew(&image), -2.5, 0.2, "skew of a +2.5° page");
}

#[test]
fn deskew_recovers_a_counter_clockwise_skew_as_a_clockwise_correction() {
    let image = skewed(&straight_page(), -1.2);
    assert_close(estimate_skew(&image), 1.2, 0.2, "skew of a -1.2° page");
}

#[test]
fn a_straight_page_has_no_skew() {
    let image = DynamicImage::ImageRgb8(straight_page());
    assert_eq!(estimate_skew(&image), 0.0);
}

#[test]
fn a_blank_page_has_no_skew() {
    let image = DynamicImage::ImageRgb8(RgbImage::from_pixel(600, 800, PAPER));
    assert_eq!(estimate_skew(&image), 0.0);
}

#[test]
fn a_straight_page_comes_back_unchanged_and_reports_nothing_done() {
    let image = DynamicImage::ImageRgb8(straight_page());

    let (changed, report) = preprocess(&image, None);

    assert!(changed.is_none());
    assert_eq!(
        report,
        PreprocessReport {
            rotation_degrees: 0,
            orientation_angle: None,
            orientation_confidence: None,
            orientation_available: false,
            skew_degrees: 0.0,
            perspective_corrected: false,
        }
    );
}

#[test]
fn a_skew_below_the_threshold_is_left_alone() {
    let image = skewed(&straight_page(), 0.2);
    let (changed, report) = preprocess(&image, None);
    assert!(changed.is_none(), "0.2° is under the 0.3° threshold");
    assert_eq!(report.skew_degrees, 0.0);
}

#[test]
fn without_the_orientation_model_the_page_is_still_straightened() {
    let image = skewed(&straight_page(), 2.5);

    let (changed, report) = preprocess(&image, None);

    let straightened = changed.expect("a 2.5° skew is corrected");
    assert!(!report.orientation_available);
    assert_eq!(report.orientation_confidence, None);
    assert_eq!(report.rotation_degrees, 0);
    assert_close(report.skew_degrees, -2.5, 0.2, "reported correction");
    // The correction is the one that straightens the page.
    assert_close(estimate_skew(&straightened), 0.0, 0.2, "residual skew");
    // The canvas grew to hold the turn, and its corners are paper, not white.
    let (w, h) = straightened.dimensions();
    assert!(w > image.width() - 5 && h > image.height() - 5);
    let corner = straightened.to_rgb8().get_pixel(0, 0).0;
    for channel in 0..3 {
        assert!(
            (i32::from(corner[channel]) - i32::from(PAPER[channel])).abs() <= 2,
            "corner {corner:?} is not the paper colour"
        );
    }
}

#[test]
fn an_image_without_transparency_stays_without_it() {
    let image = skewed(&straight_page(), 2.5);
    let rgb = DynamicImage::ImageRgb8(image.to_rgb8());
    let (changed, _) = preprocess(&rgb, None);
    assert!(matches!(changed, Some(DynamicImage::ImageRgb8(_))));
}

/// A small picture whose top-left quadrant is red and the rest is not: where
/// the red sits tells how far the picture has been turned.
fn marked() -> DynamicImage {
    let mut image = RgbImage::from_pixel(40, 60, Rgb([240, 240, 240]));
    for y in 0..30 {
        for x in 0..20 {
            image.put_pixel(x, y, Rgb([220, 20, 20]));
        }
    }
    DynamicImage::ImageRgb8(image)
}

fn turned(image: &DynamicImage, degrees: i32) -> DynamicImage {
    match degrees {
        0 => image.clone(),
        d => crate::ocr::paddle::rotate_image(image, d),
    }
}

/// A model that never errs on `marked()`: the clockwise turn it sees, from the
/// corner the red quadrant is in.
fn turn_seen(image: &DynamicImage) -> Option<i32> {
    let rgb = image.to_rgb8();
    let (w, h) = rgb.dimensions();
    let is_red = |x: u32, y: u32| rgb.get_pixel(x, y)[1] < 100;
    [
        (0, w / 4, h / 4),
        (90, 3 * w / 4, h / 4),
        (180, 3 * w / 4, 3 * h / 4),
        (270, w / 4, 3 * h / 4),
    ]
    .into_iter()
    .find(|&(_, x, y)| is_red(x, y))
    .map(|(turn, _, _)| turn)
}

#[test]
fn a_model_that_reads_every_turn_brings_the_page_back_upright() {
    let upright = marked();
    for turn in [0, 90, 180, 270] {
        let page = turned(&upright, turn);

        let vote = vote_with(&page, turn_seen).expect("a vote");
        let (changed, report) = preprocess_with_vote(&page, Some(vote));

        assert_eq!(
            vote,
            OrientationVote {
                angle: turn,
                votes: 4
            }
        );
        assert_eq!(report.rotation_degrees, (360 - turn) % 360, "turned {turn}");
        assert_eq!(report.orientation_angle, Some(turn));
        assert_eq!(report.orientation_confidence, Some(1.0));
        assert!(report.orientation_available);
        assert_eq!(report.skew_degrees, 0.0);
        let result = changed.unwrap_or(page);
        assert_eq!(
            result.to_rgb8().into_raw(),
            upright.to_rgb8().into_raw(),
            "turned {turn}"
        );
    }
}

#[test]
fn three_agreeing_turns_are_enough() {
    let page = turned(&marked(), 90);
    let calls = std::cell::Cell::new(0);
    // The third look is wrong; the other three still name 90.
    let flaky = |image: &DynamicImage| {
        calls.set(calls.get() + 1);
        if calls.get() == 3 {
            Some(90)
        } else {
            turn_seen(image)
        }
    };

    let vote = vote_with(&page, flaky).expect("a vote");
    let (changed, report) = preprocess_with_vote(&page, Some(vote));

    assert_eq!(
        vote,
        OrientationVote {
            angle: 90,
            votes: 3
        }
    );
    assert_eq!(report.rotation_degrees, 270);
    assert_eq!(report.orientation_confidence, Some(0.75));
    assert_eq!(
        changed.expect("turned").to_rgb8().into_raw(),
        marked().to_rgb8().into_raw()
    );
}

#[test]
fn two_agreeing_turns_are_reported_but_not_applied() {
    let page = turned(&marked(), 90);
    let calls = std::cell::Cell::new(0);
    // Two looks answer 0, which map back to two different orientations.
    let unsure = |image: &DynamicImage| {
        calls.set(calls.get() + 1);
        if matches!(calls.get(), 2 | 3) {
            Some(0)
        } else {
            turn_seen(image)
        }
    };

    let vote = vote_with(&page, unsure).expect("a vote");
    let (changed, report) = preprocess_with_vote(&page, Some(vote));

    assert_eq!(
        vote,
        OrientationVote {
            angle: 90,
            votes: 2
        }
    );
    assert!(changed.is_none());
    assert_eq!(report.rotation_degrees, 0);
    assert_eq!(report.orientation_angle, Some(90));
    assert_eq!(report.orientation_confidence, Some(0.5));
    assert!(report.orientation_available);
}

#[test]
fn a_model_that_answers_the_same_whatever_it_sees_is_not_believed() {
    let page = turned(&marked(), 180);

    let vote = vote_with(&page, |_| Some(0)).expect("a vote");
    let (changed, report) = preprocess_with_vote(&page, Some(vote));

    assert_eq!(vote.votes, 1);
    assert!(changed.is_none());
    assert_eq!(report.rotation_degrees, 0);
    assert_eq!(report.orientation_confidence, Some(0.25));
}

#[test]
fn answers_that_are_not_quarter_turns_do_not_vote() {
    let page = marked();
    assert_eq!(vote_with(&page, |_| Some(45)), None);
    assert_eq!(vote_with(&page, |_| None), None);
}

#[test]
fn the_model_is_shown_a_small_copy_of_a_large_page() {
    let page = DynamicImage::ImageRgb8(RgbImage::from_pixel(3000, 2000, PAPER));
    let seen = std::cell::RefCell::new(Vec::new());

    let _ = vote_with(&page, |image| {
        seen.borrow_mut().push(image.dimensions());
        Some(0)
    });

    let seen = seen.into_inner();
    assert_eq!(seen.len(), 4);
    assert!(seen.iter().all(|&(w, h)| w.max(h) == 1024), "{seen:?}");
}

#[test]
fn an_upright_vote_changes_nothing() {
    let image = DynamicImage::ImageRgb8(straight_page());
    let (changed, report) =
        preprocess_with_vote(&image, Some(OrientationVote { angle: 0, votes: 4 }));
    assert!(changed.is_none());
    assert_eq!(report.rotation_degrees, 0);
    assert_eq!(report.orientation_confidence, Some(1.0));
}

#[test]
fn the_turn_comes_first_and_the_straightening_runs_on_the_turned_page() {
    // A skewed page lying a quarter turn clockwise: the turn back makes its
    // lines horizontal again, and the skew is found on that page.
    let sideways = DynamicImage::ImageRgb8(skewed(&straight_page(), 2.5).to_rgb8()).rotate90();
    let vote = OrientationVote {
        angle: 90,
        votes: 4,
    };

    let (changed, report) = preprocess_with_vote(&sideways, Some(vote));

    let result = changed.expect("turned and straightened");
    assert_eq!(report.rotation_degrees, 270);
    assert_close(report.skew_degrees, -2.5, 0.2, "skew after the turn");
    assert_close(estimate_skew(&result), 0.0, 0.2, "residual skew");
}

/// A dark table, as the photo of a page lies on it.
const TABLE: Rgb<u8> = Rgb([38, 34, 30]);

/// `page` as a photo: its corners (top-left, top-right, bottom-right,
/// bottom-left) land on `quad` in a `canvas`-sized picture of `table`.
fn photographed(page: &RgbImage, quad: Quad, canvas: (u32, u32), table: Rgb<u8>) -> DynamicImage {
    let (right, bottom) = ((page.width() - 1) as f32, (page.height() - 1) as f32);
    let projection = Projection::from_control_points(
        [(0.0, 0.0), (right, 0.0), (right, bottom), (0.0, bottom)],
        quad,
    )
    .expect("a projection");
    let mut photo = RgbImage::from_pixel(canvas.0, canvas.1, table);
    warp_into(
        page,
        projection,
        Interpolation::Bilinear,
        Border::Constant(table),
        &mut photo,
    );
    DynamicImage::ImageRgb8(photo)
}

/// A page tilted 20° clockwise whose top is narrower than its bottom
/// (keystone), centred on a 1600 x 1600 canvas shifted down by `drop`.
fn tilted_keystone_quad(drop: f32) -> Quad {
    let (sin, cos) = 20f32.to_radians().sin_cos();
    [
        (-370.0, -520.0),
        (370.0, -520.0),
        (400.0, 520.0),
        (-400.0, 520.0),
    ]
    .map(|(x, y)| (x * cos - y * sin + 800.0, x * sin + y * cos + 800.0 + drop))
}

fn side(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

#[test]
fn a_page_on_a_dark_table_is_found_at_its_corners() {
    let quad = tilted_keystone_quad(0.0);
    let photo = photographed(&straight_page(), quad, (1600, 1600), TABLE);

    let found = detect_page_quad(&photo).expect("the page is found");

    for (index, (got, want)) in found.iter().zip(quad).enumerate() {
        assert!(
            side(*got, want) <= 5.0,
            "corner {index}: found {got:?}, expected {want:?}"
        );
    }
}

#[test]
fn the_page_is_flattened_to_a_straight_rectangle_of_the_right_shape() {
    let quad = tilted_keystone_quad(0.0);
    let photo = photographed(&straight_page(), quad, (1600, 1600), TABLE);

    let flat = warp_page(&photo, detect_page_quad(&photo).expect("found")).expect("warped");

    let wanted_width = (side(quad[0], quad[1]) + side(quad[3], quad[2])) / 2.0;
    let wanted_height = (side(quad[0], quad[3]) + side(quad[1], quad[2])) / 2.0;
    let (width, height) = flat.dimensions();
    assert_close(width as f32, wanted_width, wanted_width * 0.02, "width");
    assert_close(height as f32, wanted_height, wanted_height * 0.02, "height");
    // The mean of the sides keeps the page's shape within a keystone's error.
    assert_close(
        width as f32 / height as f32,
        1000.0 / 1300.0,
        1000.0 / 1300.0 * 0.05,
        "aspect",
    );
    assert_close(estimate_skew(&flat), 0.0, 0.5, "residual skew");
    assert!(matches!(flat, DynamicImage::ImageRgb8(_)));
    // The page's own paper is at the corners, not the table.
    let rgb = flat.to_rgb8();
    for (x, y) in [
        (6, 6),
        (width - 7, 6),
        (width - 7, height - 7),
        (6, height - 7),
    ] {
        let pixel = rgb.get_pixel(x, y).0;
        assert!(pixel[0] > 180, "({x}, {y}) is {pixel:?}, not paper");
    }
}

#[test]
fn a_photographed_page_is_flattened_by_the_pipeline_and_reported() {
    let photo = photographed(
        &straight_page(),
        tilted_keystone_quad(0.0),
        (1600, 1600),
        TABLE,
    );

    let (changed, report) = preprocess(&photo, None);

    let result = changed.expect("the page is flattened");
    assert!(report.perspective_corrected);
    assert_eq!(report.rotation_degrees, 0);
    assert!(report.skew_degrees.abs() <= 0.5, "{}", report.skew_degrees);
    assert_close(estimate_skew(&result), 0.0, 0.5, "residual skew");
    assert!(result.width() < photo.width() && result.height() < photo.height());
}

#[test]
fn a_scan_that_fills_the_frame_has_no_page_quad() {
    assert_eq!(
        detect_page_quad(&DynamicImage::ImageRgb8(straight_page())),
        None
    );
    assert_eq!(detect_page_quad(&skewed(&straight_page(), 12.0)), None);
    assert_eq!(
        detect_page_quad(&DynamicImage::ImageRgb8(RgbImage::from_pixel(
            600, 800, PAPER
        ))),
        None
    );
}

#[test]
fn a_page_on_a_background_of_similar_brightness_has_no_page_quad() {
    let light_table = Rgb([208, 206, 196]);
    let photo = photographed(
        &straight_page(),
        tilted_keystone_quad(0.0),
        (1600, 1600),
        light_table,
    );
    assert_eq!(detect_page_quad(&photo), None);
    let (_, report) = preprocess(&photo, None);
    assert!(!report.perspective_corrected);
}

#[test]
fn a_page_cut_by_the_frame_has_no_page_quad() {
    // Pushed down until its bottom corners fall outside the picture.
    let photo = photographed(
        &straight_page(),
        tilted_keystone_quad(700.0),
        (1600, 1600),
        TABLE,
    );
    assert_eq!(detect_page_quad(&photo), None);
}

#[test]
fn a_page_flattened_keeps_the_transparency_of_its_source() {
    let photo = photographed(
        &straight_page(),
        tilted_keystone_quad(0.0),
        (1600, 1600),
        TABLE,
    );
    let quad = detect_page_quad(&photo).expect("found");
    let rgba = DynamicImage::ImageRgba8(photo.to_rgba8());
    assert!(matches!(
        warp_page(&rgba, quad),
        Some(DynamicImage::ImageRgba8(_))
    ));
}

#[test]
fn a_page_tilted_twelve_degrees_without_a_background_is_straightened_by_the_wide_search() {
    let image = skewed(&straight_page(), 12.0);
    assert_close(estimate_skew(&image), -12.0, 0.5, "skew of a +12° page");

    let (changed, report) = preprocess(&image, None);

    let result = changed.expect("a 12° skew is corrected");
    assert!(!report.perspective_corrected);
    assert_close(report.skew_degrees, -12.0, 0.5, "reported correction");
    assert_close(estimate_skew(&result), 0.0, 0.5, "residual skew");
}

#[test]
fn a_vignetted_full_frame_page_has_no_page_quad() {
    // Full-bleed scan whose left/right margins darken smoothly (vignetting).
    // Global Otsu splits the bright centre from the shaded margins, but there
    // is no dark background outside the detected quad.
    let mut img = straight_page();
    let (w, h) = img.dimensions();
    for y in 0..h {
        let dy = (y as f32 / (h - 1) as f32 - 0.5).abs() * 2.0;
        for x in 0..w {
            let dx = (x as f32 / (w - 1) as f32 - 0.5).abs() * 2.0;
            let shade = (1.0 - 0.45 * dx * dx - 0.25 * dy * dy).max(0.25);
            let p = img.get_pixel_mut(x, y);
            for c in &mut p.0 {
                *c = (*c as f32 * shade).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    assert!(detect_page_quad(&DynamicImage::ImageRgb8(img)).is_none());
}

#[test]
fn a_full_frame_page_with_a_printed_border_has_no_page_quad() {
    // Full-frame page with a dark printed box inset ~10 % from the edges.
    // Outside the box is still bright paper, not a dark background.
    let mut img = straight_page();
    let (w, h) = img.dimensions();
    let (x0, x1) = (w / 10, w - w / 10);
    let (y0, y1) = (h / 10, h - h / 10);
    let thickness = 10;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let on_border = x < x0 + thickness
                || x > x1 - thickness
                || y < y0 + thickness
                || y > y1 - thickness;
            if on_border {
                img.put_pixel(x, y, Rgb([25, 25, 25]));
            }
        }
    }
    assert!(detect_page_quad(&DynamicImage::ImageRgb8(img)).is_none());
}

fn vendored_model() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("models")
        .join("ocr")
        .join(crate::ocr::paddle::ORI_MODEL_FILENAME)
}

#[test]
fn an_absent_model_file_is_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    assert!(DocOrientation::open(&dir.path().join("missing.mnn")).is_none());
}

#[test]
fn a_file_that_is_not_a_model_is_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fake.mnn");
    std::fs::write(&path, b"not a model").unwrap();
    assert!(DocOrientation::open(&path).is_none());
}

#[test]
fn the_vendored_model_votes_on_a_page() {
    let model = DocOrientation::open(&vendored_model()).expect("the vendored model loads");
    let image = DynamicImage::ImageRgb8(straight_page());

    let vote = model.vote(&image).expect("a vote");

    assert!([0, 90, 180, 270].contains(&vote.angle), "{}", vote.angle);
    assert!((1..=4).contains(&vote.votes));
    let (_, report) = preprocess(&image, Some(&model));
    assert!(report.orientation_available);
    assert_eq!(report.orientation_angle, Some(vote.angle));
    assert_eq!(
        report.orientation_confidence,
        Some(f32::from(vote.votes) / 4.0)
    );
}

/// F0 measurement over real pages. Needs `ENTROPIA_DOC_ORI_MODEL` (a model
/// file) and `ENTROPIA_PREPROCESS_PAGES` (a folder of jpg/png pages):
/// `cargo test --lib preprocess -- --ignored --nocapture f0_measurement`.
///
/// Every page is run upright, turned 90/180/270 and skewed by ±2°. The score
/// is on the final image: an orientation counts as restored when the result is
/// pixel-identical to the upright page's own result (for a photo whose page was
/// flattened, when it was turned back the right way and came out the same size
/// within 2 %: the warp resamples, so it is never pixel-identical). A skewed copy's correction
/// is scored two ways: against the nominal −skew, and against the page's own
/// correction (real pages are rarely perfectly straight), `own − skew`; photos
/// whose page was flattened are not scored for skew (the tilt is the warp's).
///
/// Also prints whether a page quad was found and its corners, and, when
/// `ENTROPIA_PREPROCESS_OUT` names a folder, writes each upright page's result
/// there as `<name>.jpg`.
#[test]
#[ignore = "needs ENTROPIA_DOC_ORI_MODEL and ENTROPIA_PREPROCESS_PAGES"]
fn f0_measurement_over_real_pages() {
    use std::time::Instant;

    let model_path = PathBuf::from(std::env::var("ENTROPIA_DOC_ORI_MODEL").expect("model path"));
    let pages_dir =
        PathBuf::from(std::env::var("ENTROPIA_PREPROCESS_PAGES").expect("folder of pages"));
    let model = DocOrientation::open(&model_path).expect("the model loads");

    let mut pages: Vec<PathBuf> = std::fs::read_dir(&pages_dir)
        .expect("read the pages folder")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                ["jpg", "jpeg", "png"]
                    .iter()
                    .any(|k| e.eq_ignore_ascii_case(k))
            })
        })
        .collect();
    pages.sort();
    assert!(!pages.is_empty(), "no jpg/png in {}", pages_dir.display());

    let rgb_bytes = |image: DynamicImage| (image.dimensions(), image.to_rgb8().into_raw());
    let (mut turned_cases, mut restored, mut wrong_way, mut missed) = (0u32, 0u32, 0u32, 0u32);
    let (mut spurious_turns, mut original_cases, mut original_within_1) = (0u32, 0u32, 0u32);
    let (mut skew_cases, mut nominal_ok, mut own_ok) = (0u32, 0u32, 0u32);
    let (mut nominal_sum, mut own_sum) = (0f32, 0f32);
    for page in &pages {
        let name = page.file_name().unwrap().to_string_lossy().to_string();
        let upright = crate::image_orient::decode_oriented(page).expect("decode page");

        let started = Instant::now();
        let (base_changed, base) = preprocess(&upright, Some(&model));
        let base_ms = started.elapsed().as_millis();
        let base_image = base_changed.unwrap_or_else(|| upright.clone());
        if let Ok(out_dir) = std::env::var("ENTROPIA_PREPROCESS_OUT") {
            std::fs::create_dir_all(&out_dir).expect("create the output folder");
            let stem = page.file_stem().unwrap().to_string_lossy();
            base_image
                .to_rgb8()
                .save(PathBuf::from(&out_dir).join(format!("{stem}.jpg")))
                .expect("write the result");
        }
        let quad = detect_page_quad(&upright);
        let base_dims = base_image.dimensions();
        let base_result = rgb_bytes(base_image);
        original_cases += 1;
        if base.skew_degrees.abs() <= 1.0 {
            original_within_1 += 1;
        }
        if base.rotation_degrees != 0 {
            spurious_turns += 1;
        }
        println!(
            "{name}\toriginal\tpage quad {}\tperspective {}\tvote {:?} x{:?}\tturn {}\tskew {:+.1}\t{base_ms} ms",
            quad.map_or("not found".to_string(), |q| format!(
                "found {:?}",
                q.map(|(x, y)| (x.round() as i32, y.round() as i32))
            )),
            base.perspective_corrected,
            base.orientation_angle,
            base.orientation_confidence.map(|c| (c * 4.0) as u8),
            base.rotation_degrees,
            base.skew_degrees,
        );

        for turn in [90, 180, 270] {
            let copy = turned(&upright, turn);
            let started = Instant::now();
            let (changed, report) = preprocess(&copy, Some(&model));
            let ms = started.elapsed().as_millis();
            let wanted = (360 - turn) % 360;
            let result = changed.unwrap_or(copy);
            let close = |a: u32, b: u32| a.abs_diff(b) as f32 <= b as f32 * 0.02;
            let ok = if base.perspective_corrected {
                report.perspective_corrected
                    && report.rotation_degrees == wanted
                    && close(result.width(), base_dims.0)
                    && close(result.height(), base_dims.1)
            } else {
                rgb_bytes(result) == base_result
            };
            turned_cases += 1;
            if ok {
                restored += 1;
            } else if report.rotation_degrees == 0 {
                missed += 1;
            } else if report.rotation_degrees != wanted {
                wrong_way += 1;
            }
            println!(
                "{name}\tturned {turn}\tvote {:?} x{:?}\tturn {} (needs {wanted})\tskew {:+.1}\t{}\t{ms} ms",
                report.orientation_angle,
                report.orientation_confidence.map(|c| (c * 4.0) as u8),
                report.rotation_degrees,
                report.skew_degrees,
                if ok { "restored" } else { "NOT restored" },
            );
        }

        for skew in [2.0f32, -2.0] {
            let fill = Rgba([255, 255, 255, 255]);
            let copy = DynamicImage::ImageRgba8(rotate_on_expanded_canvas(
                &upright.to_rgba8(),
                skew,
                fill,
            ));
            let started = Instant::now();
            let (_, report) = preprocess(&copy, Some(&model));
            let ms = started.elapsed().as_millis();
            if report.rotation_degrees != 0 {
                spurious_turns += 1;
            }
            let nominal = (report.skew_degrees + skew).abs();
            let own = (report.skew_degrees - (base.skew_degrees - skew)).abs();
            if !base.perspective_corrected {
                skew_cases += 1;
                nominal_ok += u32::from(nominal <= 0.5);
                own_ok += u32::from(own <= 0.5);
                nominal_sum += nominal;
                own_sum += own;
            }
            println!(
                "{name}\tskewed {skew:+.1}\tfound {:+.1}\terror vs nominal {nominal:.1}\terror vs own {own:.1}\tturn {}\t{ms} ms",
                report.skew_degrees, report.rotation_degrees,
            );
        }
    }
    println!(
        "SUMMARY pages {} | orientation restored {restored}/{turned_cases}, wrong way {wrong_way}, missed {missed}, turns applied to upright or skewed copies {spurious_turns}",
        pages.len(),
    );
    println!(
        "SUMMARY skew: originals within 1° {original_within_1}/{original_cases} | skewed copies within 0.5° of nominal {nominal_ok}/{skew_cases} (mean error {:.2}°), of own {own_ok}/{skew_cases} (mean error {:.2}°)",
        nominal_sum / skew_cases as f32,
        own_sum / skew_cases as f32,
    );
}

fn orient(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> f32 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

fn model_prediction(quad: Quad, confidence: f32) -> crate::ocr::doc_quad::DocQuadPrediction {
    crate::ocr::doc_quad::DocQuadPrediction {
        quad,
        confidence,
        min_peak_probability: confidence,
        corner_mask_iou: 1.0,
    }
}

#[test]
fn doc_quad_rescues_a_patterned_background_the_classic_detector_misses() {
    let quad = tilted_keystone_quad(0.0);
    let mut photo = photographed(&straight_page(), quad, (1600, 1600), TABLE).to_rgb8();
    for y in 0..photo.height() {
        for x in 0..photo.width() {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let inside = (0..4)
                .all(|index| orient(quad[index], quad[(index + 1) % 4], (px, py)) >= 0.0)
                || (0..4).all(|index| orient(quad[index], quad[(index + 1) % 4], (px, py)) <= 0.0);
            if !inside {
                let weave = ((x / 11 + y / 9) % 2) as u8;
                let value = 190 + weave * 8;
                photo.put_pixel(x, y, Rgb([value, value, value]));
            }
        }
    }
    let photo = DynamicImage::ImageRgb8(photo);
    assert!(
        detect_page_quad(&photo).is_none(),
        "classic detector must miss the textured scene"
    );

    let selected = combine_page_quads(&photo, None, Some(model_prediction(quad, 0.9)));

    let found = selected.expect("the confident model quad is a guarded rescue");
    for (got, expected) in found.iter().zip(quad) {
        assert!(side(*got, expected) < 1.0, "{got:?} vs {expected:?}");
    }
}

#[test]
fn a_confident_strong_disagreement_rejects_the_classic_false_positive() {
    let actual = tilted_keystone_quad(0.0);
    let photo = photographed(&straight_page(), actual, (1600, 1600), TABLE);
    let classic = detect_page_quad(&photo).expect("classic candidate");
    let conflicting = [
        (50.0, 100.0),
        (750.0, 100.0),
        (750.0, 1100.0),
        (50.0, 1100.0),
    ];

    let selected = combine_page_quads(
        &photo,
        Some(classic),
        Some(model_prediction(conflicting, 0.9)),
    );

    assert_eq!(
        selected, None,
        "the disagreeing model quad has no dark surround, so neither crop is safe"
    );
}

#[test]
fn a_confident_agreeing_model_keeps_the_classic_detection() {
    let photo = photographed(
        &straight_page(),
        tilted_keystone_quad(0.0),
        (1600, 1600),
        TABLE,
    );
    let classic = detect_page_quad(&photo).expect("classic candidate");

    let selected = combine_page_quads(&photo, Some(classic), Some(model_prediction(classic, 0.9)));

    assert_eq!(selected, Some(classic));
}

#[test]
fn a_low_confidence_model_does_not_veto_the_classic_detector() {
    let quad = tilted_keystone_quad(0.0);
    let photo = photographed(&straight_page(), quad, (1600, 1600), TABLE);
    let classic = detect_page_quad(&photo).expect("classic candidate");

    let selected = combine_page_quads(
        &photo,
        Some(classic),
        Some(model_prediction([(0.0, 0.0); 4], 0.1)),
    );

    assert_eq!(selected, Some(classic));
}

#[test]
fn without_doc_quad_the_pipeline_keeps_the_classic_fallback_unchanged() {
    let photo = photographed(
        &straight_page(),
        tilted_keystone_quad(0.0),
        (1600, 1600),
        TABLE,
    );

    let (classic_image, classic_report) = preprocess(&photo, None);
    let (fallback_image, fallback_report) = preprocess_with_models(&photo, None, None);

    assert_eq!(fallback_report, classic_report);
    assert_eq!(
        fallback_image.map(|image| image.to_rgba8().into_raw()),
        classic_image.map(|image| image.to_rgba8().into_raw())
    );
}
