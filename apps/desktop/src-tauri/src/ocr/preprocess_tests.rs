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
/// pixel-identical to the upright page's own result. A skewed copy's correction
/// is scored two ways: against the nominal −skew, and against the page's own
/// correction (real pages are rarely perfectly straight), `own − skew`.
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
        let base_result = rgb_bytes(base_changed.unwrap_or_else(|| upright.clone()));
        original_cases += 1;
        if base.skew_degrees.abs() <= 1.0 {
            original_within_1 += 1;
        }
        if base.rotation_degrees != 0 {
            spurious_turns += 1;
        }
        println!(
            "{name}\toriginal\tvote {:?} x{:?}\tturn {}\tskew {:+.1}\t{base_ms} ms",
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
            let ok = rgb_bytes(changed.unwrap_or(copy)) == base_result;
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
            skew_cases += 1;
            nominal_ok += u32::from(nominal <= 0.5);
            own_ok += u32::from(own <= 0.5);
            nominal_sum += nominal;
            own_sum += own;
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
