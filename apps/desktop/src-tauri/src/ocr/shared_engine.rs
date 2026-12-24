//! The OCRL engine Lite and Pro share (`tiny`): PP-DocLayoutV4 finds the
//! blocks of a page and PP-OCRv6 Tiny reads them.
//!
//! Loading it reads and hashes about 70 MB and builds three MNN sessions, so
//! one loaded engine serves every task of the process. It is released after
//! [`IDLE_TIMEOUT`] without pages, and when its models are deleted.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use image::DynamicImage;

use super::layout_v4::{pixel_bbox, LayoutBlock, LayoutV4Engine};
use super::paddle::{PaddleOcrProvider, RecProfile};
use super::paddle_vl_types::PaddleVlBbox;
use super::ppocr_v6_local::{self, FILES, LAYOUT_V4};
use super::preprocess::{DocOrientation, OrientationVote};
use super::provider::OcrProvider;
use super::ProcessedOcrOutput;

// ── Choice of engine ────────────────────────────────────────────────────────

/// Setting that chooses the OCRL engine in Pro (`v5_latin`, the default, or
/// `tiny`). The older `ocrl_profile` is not read: Settings stored it on
/// every save, so it does not tell a choice from a default.
pub(crate) const OCRL_SETTING_ENGINE: &str = "ocrl_engine";

/// The engines OCRL can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OcrlEngine {
    /// PP-DocLayoutV4 + PP-OCRv6 Tiny, from the downloaded package.
    Tiny,
    /// PP-DocLayoutV3 + PP-OCRv5 Latin. Pro only.
    V5Latin,
}

impl OcrlEngine {
    /// The value stored in the `ocrl_engine` setting.
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Tiny => "tiny",
            Self::V5Latin => "v5_latin",
        }
    }

    /// The engine the user chose for OCRL. Lite only has the shared one. Pro
    /// runs it only when the setting says exactly `tiny`: anything else is the
    /// engine it ships with, the one OCRL started with before this setting. Who
    /// had picked the old `v6_tiny` profile picks again: this Tiny needs
    /// another download, and nobody should find their batches waiting for it.
    pub(crate) fn chosen(conn: &rusqlite::Connection) -> Self {
        if !cfg!(feature = "local-ml") {
            return Self::Tiny;
        }
        match crate::settings::get_raw_setting(conn, OCRL_SETTING_ENGINE) {
            Some(value) if value == Self::Tiny.id() => Self::Tiny,
            _ => Self::V5Latin,
        }
    }

    /// Whether this engine's models are ready to load. The v5 ones ship with
    /// Pro; the shared ones are the downloaded package.
    pub(crate) fn package_installed(self, db_path: &Path) -> bool {
        match self {
            Self::Tiny => ppocr_v6_local::package_installed(&ppocr_v6_local::models_dir(db_path)),
            Self::V5Latin => cfg!(feature = "local-ml"),
        }
    }
}

// ── The loaded engine ───────────────────────────────────────────────────────

/// How long the engine stays loaded without reading a page.
const IDLE_TIMEOUT: Duration = Duration::from_secs(300);

pub(crate) struct SharedEngine {
    pub(crate) provider: PaddleOcrProvider,
    pub(crate) layout: LayoutV4Engine,
    /// `None` when the model is missing: pages are then read as they come.
    pub(crate) orientation: Option<DocOrientation>,
}

static SHARED: EngineHolder<SharedEngine> = EngineHolder::new();

/// One engine for the whole process. The lock is held while a page is read:
/// the MNN sessions take one caller at a time.
struct EngineHolder<E> {
    slot: Mutex<Slot<E>>,
}

struct Slot<E> {
    loaded: Option<Loaded<E>>,
    /// Whether a thread is already waiting to release an idle engine.
    watched: bool,
}

struct Loaded<E> {
    engine: E,
    /// The folder the models came from.
    dir: PathBuf,
    last_used: Instant,
}

impl<E> EngineHolder<E> {
    const fn new() -> Self {
        Self {
            slot: Mutex::new(Slot {
                loaded: None,
                watched: false,
            }),
        }
    }

    /// A reader that panicked may have left the engine half-way through a
    /// page: the next caller loads it again.
    fn lock(&self) -> MutexGuard<'_, Slot<E>> {
        self.slot.lock().unwrap_or_else(|poisoned| {
            let mut slot = poisoned.into_inner();
            slot.loaded = None;
            self.slot.clear_poison();
            slot
        })
    }

    /// Runs `read` on the engine of `dir`, loading it only when it is not the
    /// one already loaded. A failed load leaves nothing loaded.
    fn with<R>(
        &self,
        dir: &Path,
        load: impl FnOnce(&Path) -> Result<E, String>,
        read: impl FnOnce(&mut E) -> Result<R, String>,
    ) -> Result<R, String> {
        let mut slot = self.lock();
        // Dropped before another one loads: two engines are never in memory.
        slot.loaded.take_if(|loaded| loaded.dir != dir);
        let loaded = match &mut slot.loaded {
            Some(loaded) => loaded,
            empty => empty.insert(Loaded {
                engine: load(dir)?,
                dir: dir.to_path_buf(),
                last_used: Instant::now(),
            }),
        };
        let result = read(&mut loaded.engine);
        loaded.last_used = Instant::now();
        result
    }

    /// Unloads the engine if by `now` it has gone [`IDLE_TIMEOUT`] without a
    /// page. Returns how long to wait before asking again, or `None` when
    /// nothing is loaded any more and the watching ends.
    fn release_if_idle(&self, now: Instant) -> Option<Duration> {
        let mut slot = self.lock();
        let left = slot.loaded.as_ref().and_then(|loaded| {
            IDLE_TIMEOUT
                .checked_sub(now.saturating_duration_since(loaded.last_used))
                .filter(|left| !left.is_zero())
        });
        if left.is_none() {
            slot.loaded = None;
            slot.watched = false;
        }
        left
    }

    /// Starts the thread that releases the idle engine, once per stay in
    /// memory.
    fn watch_idle(&'static self)
    where
        E: Send,
    {
        let mut slot = self.lock();
        if slot.loaded.is_none() || slot.watched {
            return;
        }
        slot.watched = true;
        drop(slot);
        std::thread::spawn(move || {
            while let Some(left) = self.release_if_idle(Instant::now()) {
                std::thread::sleep(left);
            }
        });
    }

    /// Unloads the engine, waiting for the page being read, if any.
    fn release(&self) {
        self.lock().loaded = None;
    }
}

/// Runs `read` on the engine of the archive at `db_path`.
fn with_engine<R>(
    db_path: &Path,
    read: impl FnOnce(&mut SharedEngine) -> Result<R, String>,
) -> Result<R, String> {
    let load = |dir: &Path| {
        let mut engine = load_engine(dir)?;
        engine.orientation = super::doc_orientation_local::engine_model_path(db_path)
            .and_then(|path| DocOrientation::open(&path));
        if engine.orientation.is_none() {
            log::warn!(
                target: "OCR",
                "OCRL has no orientation model: turned pages are read as they come"
            );
        }
        Ok(engine)
    };
    let result = SHARED.with(&ppocr_v6_local::models_dir(db_path), load, read);
    SHARED.watch_idle();
    result
}

/// Loads the shared engine when it is not loaded yet. Fails with a
/// `configuration:` error when a model is missing or damaged.
pub(crate) fn ensure_loaded(db_path: &Path) -> Result<(), String> {
    with_engine(db_path, |_| Ok(()))
}

/// Reads one page image with the shared engine. A page scanned sideways or
/// upside down is read upright, and its boxes come back over the stored image.
pub(crate) fn read_page(db_path: &Path, image: &[u8]) -> Result<ProcessedOcrOutput, String> {
    let page = image::load_from_memory(image)
        .map_err(|error| format!("Failed to decode image for OCRL: {error}"))?;
    with_engine(
        db_path,
        |SharedEngine {
             provider,
             layout,
             orientation,
         }| {
            let turn = orientation
                .as_ref()
                .and_then(|model| model.vote(&page))
                .map_or(0, OrientationVote::correction);
            if turn != 0 {
                log::info!(target: "OCR", "OCRL reads the page turned {turn} degrees clockwise");
            }
            recognize_turned_page(provider, |page| layout.detect(page), &page, turn)
        },
    )
}

/// [`recognize_page`] over `page` turned `turn` degrees clockwise, with every
/// box mapped back to `page` as it is.
fn recognize_turned_page(
    provider: &dyn OcrProvider,
    detect: impl FnOnce(&DynamicImage) -> Result<Vec<LayoutBlock>, String>,
    page: &DynamicImage,
    turn: i32,
) -> Result<ProcessedOcrOutput, String> {
    if turn == 0 {
        return recognize_page(provider, detect, page);
    }
    let mut output = recognize_page(provider, detect, &super::paddle::rotate_image(page, turn))?;
    if let Some(layout) = &mut output.layout {
        layout.undo_turn(turn);
    }
    Ok(output)
}

/// Unloads the shared engine; the next page loads it again. For the model
/// manager, after it deletes the files.
pub(crate) fn release() {
    SHARED.release();
}

// ── Loading ─────────────────────────────────────────────────────────────────

fn tiny_configuration_error(detail: impl std::fmt::Display) -> String {
    format!("configuration: PP-OCRv6 Tiny no está disponible: {detail}. Descargá los modelos en Configuración. Si ya figuran instalados, eliminalos antes de volver a descargarlos.")
}

fn layout_configuration_error(detail: impl std::fmt::Display) -> String {
    format!("configuration: PP-DocLayoutV4 no está disponible: {detail}. Volvé a descargar el paquete de OCRL.")
}

/// The exact pinned PP-DocLayoutV4 bytes to pass to MNN.
pub(crate) fn read_layout_model(dir: &Path) -> Result<Vec<u8>, String> {
    ppocr_v6_local::read_pinned(dir, &LAYOUT_V4)
        .map_err(layout_configuration_error)?
        .ok_or_else(|| layout_configuration_error("tamaño o huella distintos"))
}

/// Give the path-based provider a private copy of exactly the bytes checked
/// against the pinned release, not paths the model manager can replace.
pub(crate) fn stage_tiny_models(dir: &Path) -> Result<tempfile::TempDir, String> {
    let staged = tempfile::tempdir().map_err(tiny_configuration_error)?;
    for file in FILES {
        let bytes = ppocr_v6_local::read_pinned(dir, &file)
            .map_err(|error| tiny_configuration_error(format_args!("{}: {error}", file.filename)))?
            .ok_or_else(|| {
                tiny_configuration_error(format_args!(
                    "{} no coincide con la versión publicada (tamaño o huella distintos)",
                    file.filename
                ))
            })?;
        std::fs::write(staged.path().join(file.filename), bytes)
            .map_err(tiny_configuration_error)?;
    }
    Ok(staged)
}

/// Loads Tiny from verified bytes. The provider reads its files whole while
/// it is built, so the private copy is gone when this returns.
pub(crate) fn load_tiny_provider(dir: &Path) -> Result<PaddleOcrProvider, String> {
    let models = stage_tiny_models(dir)?;
    // Tiny has no pinned orientation-classifier file; don't resolve the runtime.
    PaddleOcrProvider::with_profile(
        RecProfile::V6Tiny,
        models.path(),
        models.path().to_path_buf(),
    )
    .map_err(tiny_configuration_error)
}

pub(crate) fn load_engine(dir: &Path) -> Result<SharedEngine, String> {
    let layout_model = read_layout_model(dir)?;
    let provider = load_tiny_provider(dir)?;
    let layout = LayoutV4Engine::from_bytes(&layout_model, 0).map_err(|error| {
        format!("configuration: {error}. Volvé a descargar el paquete de OCRL.")
    })?;
    Ok(SharedEngine {
        provider,
        layout,
        orientation: None,
    })
}

// ── Reading a page ──────────────────────────────────────────────────────────

/// One block of a page as it is stored: its V4 label, its box in page pixels
/// and the text read in it (empty for images).
#[derive(Debug, Clone)]
pub(crate) struct PageBlock {
    pub(crate) label: &'static str,
    pub(crate) bbox: PaddleVlBbox,
    pub(crate) text: String,
}

fn page_box(bbox: [f32; 4]) -> PaddleVlBbox {
    let [x, y, right, bottom] = pixel_bbox(bbox);
    PaddleVlBbox {
        x: x as i32,
        y: y as i32,
        width: (right - x) as i32,
        height: (bottom - y) as i32,
    }
}

/// Every line the reader finds on the page as one text block, or `None` when
/// the page has no text.
fn read_whole_page(
    provider: &dyn OcrProvider,
    page: &DynamicImage,
) -> Result<Option<PageBlock>, String> {
    let (page_width, page_height) = (page.width(), page.height());
    let lines = super::reading_order::reorder_ocr_regions(
        &provider.recognize_no_ori(page)?.regions,
        page_width,
        page_height,
    );
    let text = lines
        .iter()
        .map(|line| line.text.trim())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if text.is_empty() {
        return Ok(None);
    }
    let bbox = lines
        .iter()
        .filter_map(|line| line.bbox.as_ref())
        .map(|b| [b.x, b.y, b.x + b.width as i32, b.y + b.height as i32])
        .reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
        .unwrap_or([0, 0, page_width as i32, page_height as i32]);
    Ok(Some(PageBlock {
        label: "text",
        bbox: PaddleVlBbox {
            x: bbox[0],
            y: bbox[1],
            width: bbox[2] - bbox[0],
            height: bbox[3] - bbox[1],
        },
        text,
    }))
}

/// Reads the text blocks `detect` finds, plus the lines it left outside every
/// block. When no block has text, the whole page is read instead: the layout
/// can take a page for a picture. The blocks `detect` found are always kept.
pub(crate) fn recognize_page(
    provider: &dyn OcrProvider,
    detect: impl FnOnce(&DynamicImage) -> Result<Vec<LayoutBlock>, String>,
    page: &DynamicImage,
) -> Result<ProcessedOcrOutput, String> {
    let mut blocks = Vec::new();
    // A crop can be wider than the box drawn for it: the lines it read are
    // the ones inside the crop.
    let mut covered = Vec::new();
    for block in detect(page)? {
        covered.push(page_box(block.ocr_bbox));
        let text = if block.is_text {
            let [x, y, right, bottom] = pixel_bbox(block.ocr_bbox);
            provider
                .recognize_no_ori(&page.crop_imm(x, y, right - x, bottom - y))?
                .text
                .trim()
                .to_string()
        } else {
            String::new()
        };
        blocks.push(PageBlock {
            label: block.label,
            bbox: page_box(block.bbox),
            text,
        });
    }
    if blocks.iter().any(|block| !block.text.is_empty()) {
        super::insert_uncovered_lines(
            provider,
            page,
            &mut blocks,
            &covered,
            |block| &block.bbox,
            |bbox, text, _confidence| PageBlock {
                label: "text",
                bbox,
                text,
            },
        );
    } else if let Some(block) = read_whole_page(provider, page)? {
        blocks.push(block);
    }
    Ok(super::v4_page_to_processed_output(
        (page.width(), page.height()),
        blocks,
    ))
}

#[cfg(test)]
mod tests {
    use super::super::layout_v4::tests::{decode, row};
    use super::super::provider::{BoundingBox, OcrOutput, OcrRegion};
    use super::*;

    // ── Holder ──

    fn page(_: &mut u32) -> Result<(), String> {
        Ok(())
    }

    #[test]
    fn one_engine_reads_several_pages_and_loads_again_after_a_release() {
        let holder = EngineHolder::<u32>::new();
        let dir = Path::new("models");
        let mut loads = 0;
        let mut read = |holder: &EngineHolder<u32>| {
            holder.with(
                dir,
                |from| {
                    assert_eq!(from, dir);
                    loads += 1;
                    Ok(loads)
                },
                |engine| Ok(*engine),
            )
        };

        assert_eq!([read(&holder), read(&holder)], [Ok(1), Ok(1)]);
        holder.release();
        assert_eq!([read(&holder), read(&holder)], [Ok(2), Ok(2)]);
    }

    #[test]
    fn the_engine_is_released_only_once_it_has_been_idle_long_enough() {
        let holder = EngineHolder::<u32>::new();
        let dir = Path::new("models");
        assert_eq!(holder.release_if_idle(Instant::now()), None);
        let before = Instant::now();
        holder.with(dir, |_| Ok(1), page).unwrap();
        let after = Instant::now();

        let left = holder
            .release_if_idle(before + IDLE_TIMEOUT / 2)
            .expect("still loaded");
        assert!(left >= IDLE_TIMEOUT / 2);
        holder
            .with(dir, |_| panic!("still loaded"), page)
            .expect("the same engine reads the next page");

        assert_eq!(holder.release_if_idle(after + 2 * IDLE_TIMEOUT), None);
        assert_eq!(holder.with(dir, |_| Ok(2), |engine| Ok(*engine)), Ok(2));
    }

    #[test]
    fn a_failed_load_or_another_folder_loads_again() {
        let holder = EngineHolder::<u32>::new();
        let load_error = holder.with(Path::new("a"), |_| Err("damaged".into()), page);
        assert_eq!(load_error, Err("damaged".to_string()));
        assert_eq!(holder.with(Path::new("a"), |_| Ok(1), |e| Ok(*e)), Ok(1));
        assert_eq!(holder.with(Path::new("b"), |_| Ok(2), |e| Ok(*e)), Ok(2));
        // A page that fails says nothing about the engine.
        let page_error = holder.with(
            Path::new("b"),
            |_| panic!("loaded"),
            |_| Err::<(), _>("bad page".into()),
        );
        assert_eq!(page_error, Err("bad page".to_string()));
        assert_eq!(
            holder.with(Path::new("b"), |_| panic!("loaded"), |e| Ok(*e)),
            Ok(2)
        );
    }

    #[test]
    fn an_engine_whose_reader_panicked_is_not_used_again() {
        let holder = EngineHolder::<u32>::new();
        let dir = Path::new("models");
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            holder.with(dir, |_| Ok(1), |_| -> Result<(), String> { panic!("page") })
        }))
        .unwrap_err();
        assert_eq!(holder.with(dir, |_| Ok(2), |e| Ok(*e)), Ok(2));
    }

    // ── Page ──

    /// Tiny on a 300 px page: every crop reads as `crop`, and the detector
    /// sees `lines` on the page itself.
    struct FakeTiny {
        crop: &'static str,
        lines: Vec<(&'static str, [i32; 4])>,
    }

    impl FakeTiny {
        fn page_lines(&self) -> Vec<OcrRegion> {
            self.lines
                .iter()
                .map(|(text, [x, y, right, bottom])| OcrRegion {
                    text: text.to_string(),
                    confidence: 0.9,
                    bbox: Some(BoundingBox {
                        x: *x,
                        y: *y,
                        width: (right - x) as u32,
                        height: (bottom - y) as u32,
                    }),
                    column: None,
                })
                .collect()
        }
    }

    impl OcrProvider for FakeTiny {
        fn recognize(&self, _: &[u8]) -> Result<OcrOutput, String> {
            panic!("OCRL reads decoded pages, without orientation correction")
        }

        fn recognize_no_ori(&self, image: &DynamicImage) -> Result<OcrOutput, String> {
            let regions = if image.width() == 300 {
                self.page_lines()
            } else {
                Vec::new()
            };
            let text = if image.width() == 300 {
                regions
                    .iter()
                    .map(|line| line.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            } else {
                self.crop.to_string()
            };
            Ok(OcrOutput {
                text,
                regions,
                method: "paddle".to_string(),
            })
        }

        fn name(&self) -> &str {
            "paddle"
        }
    }

    const TEXT: u8 = 22;
    const IMAGE: u8 = 14;

    fn read(tiny: &FakeTiny, detections: &[(u8, [f32; 4])]) -> ProcessedOcrOutput {
        let rows: Vec<_> = detections
            .iter()
            .map(|(class, bbox)| row(*class, 0.9, *bbox))
            .collect();
        let order: Vec<usize> = (0..rows.len()).collect();
        recognize_page(
            tiny,
            |_| Ok(decode(&rows, &order)),
            &DynamicImage::new_rgb8(300, 300),
        )
        .unwrap()
    }

    /// `(label, [x, y, width, height], content, order)` of every stored block.
    fn stored(output: &ProcessedOcrOutput) -> Vec<(&str, [i32; 4], &str, i32)> {
        let layout = output.layout.as_ref().expect("V4 layout");
        assert_eq!(layout.model, "PP-DocLayoutV4");
        assert_eq!((layout.image_width, layout.image_height), (300, 300));
        assert_eq!(layout.regions.len(), layout.blocks.len());
        layout
            .blocks
            .iter()
            .zip(&layout.regions)
            .map(|(block, region)| {
                let b = &block.bbox;
                let bbox = [b.x, b.y, b.width, b.height];
                let r = &region.bbox;
                assert_eq!(bbox, [r.x, r.y, r.width, r.height]);
                assert_eq!(block.label, region.category);
                (
                    block.label.as_str(),
                    bbox,
                    block.content.as_str(),
                    block.order,
                )
            })
            .collect()
    }

    #[test]
    fn a_line_outside_every_block_is_kept_in_its_own_column() {
        let tiny = FakeTiny {
            crop: "block",
            lines: vec![
                ("inside a block", [20, 20, 100, 40]),
                ("right middle", [170, 100, 280, 120]),
                ("edge fragment", [0, 150, 30, 170]),
            ],
        };
        let output = read(
            &tiny,
            &[
                (TEXT, [10.0, 10.0, 140.0, 80.0]),
                (TEXT, [10.0, 180.0, 140.0, 280.0]),
                (TEXT, [160.0, 10.0, 290.0, 80.0]),
                (TEXT, [160.0, 180.0, 290.0, 280.0]),
            ],
        );
        assert_eq!(
            output.ocr.text,
            "block\n\nblock\n\nblock\n\nright middle\n\nblock"
        );
        assert_eq!(
            stored(&output),
            [
                ("text", [10, 10, 130, 70], "block", 0),
                ("text", [10, 180, 130, 100], "block", 1),
                ("text", [160, 10, 130, 70], "block", 2),
                ("text", [170, 100, 110, 20], "right middle", 3),
                ("text", [160, 180, 130, 100], "block", 4),
            ]
        );
    }

    #[test]
    fn a_line_read_through_a_wider_crop_is_not_added_twice() {
        // The inset sticks out of the paragraph: V4 widens the paragraph's
        // crop to read it, but both boxes stay as they were drawn. The line
        // lies outside both, in the part only the wider crop reads.
        let tiny = FakeTiny {
            crop: "paragraph with inset",
            lines: vec![("beside", [142, 190, 154, 210])],
        };
        const FOOTNOTE: u8 = 10;
        let output = read(
            &tiny,
            &[
                (TEXT, [10.0, 50.0, 140.0, 250.0]),
                (FOOTNOTE, [40.0, 100.0, 155.0, 150.0]),
            ],
        );
        assert_eq!(output.ocr.text, "paragraph with inset");
        assert_eq!(stored(&output).len(), 2);
    }

    #[test]
    fn a_page_without_a_useful_text_block_is_read_whole() {
        let tiny = FakeTiny {
            crop: " ",
            lines: vec![
                ("second line", [20, 60, 200, 80]),
                ("first line", [20, 30, 220, 50]),
            ],
        };
        // The layout took the page for a picture, or found an empty block, or
        // nothing at all.
        for detections in [
            &[(IMAGE, [10.0, 10.0, 290.0, 290.0])][..],
            &[(TEXT, [10.0, 200.0, 290.0, 290.0])],
            &[],
        ] {
            let output = read(&tiny, detections);
            assert_eq!(output.ocr.text, "first line\nsecond line");
            assert_eq!(output.ocr.method, "paddle");
            let blocks = stored(&output);
            assert_eq!(blocks.len(), detections.len() + 1);
            assert_eq!(
                *blocks.last().unwrap(),
                (
                    "text",
                    [20, 30, 200, 50],
                    "first line\nsecond line",
                    detections.len() as i32
                )
            );
        }
    }

    #[test]
    fn a_turned_page_is_read_upright_and_its_boxes_come_back_over_the_original() {
        // A 300x200 page. `detect` sees it turned, with one block at
        // [10, 20, 60, 50] of what it is given.
        let tiny = FakeTiny {
            crop: "upright",
            lines: Vec::new(),
        };
        let page = DynamicImage::new_rgb8(300, 200);
        for (turn, seen, back) in [
            (0, (300, 200), [10, 20, 50, 30]),
            (90, (200, 300), [20, 140, 30, 50]),
            (180, (300, 200), [240, 150, 50, 30]),
            (270, (200, 300), [250, 10, 30, 50]),
        ] {
            let output = recognize_turned_page(
                &tiny,
                |given| {
                    assert_eq!((given.width(), given.height()), seen, "{turn}");
                    Ok(decode(&[row(TEXT, 0.9, [10.0, 20.0, 60.0, 50.0])], &[0]))
                },
                &page,
                turn,
            )
            .unwrap();
            assert_eq!(output.ocr.text, "upright", "{turn}");
            let layout = output.layout.unwrap();
            let b = &layout.blocks[0].bbox;
            assert_eq!([b.x, b.y, b.width, b.height], back, "{turn}");
            let r = &layout.regions[0].bbox;
            assert_eq!([r.x, r.y, r.width, r.height], back, "{turn}");
            assert_eq!((layout.image_width, layout.image_height), (300, 200));
        }
    }

    #[test]
    fn a_page_with_only_images_and_no_text_stays_empty() {
        let tiny = FakeTiny {
            crop: "",
            lines: Vec::new(),
        };
        let output = read(&tiny, &[(IMAGE, [10.0, 10.0, 290.0, 290.0])]);
        assert_eq!(output.ocr.text, "");
        assert_eq!(stored(&output), [("image", [10, 10, 280, 280], "", 0)]);
        assert!(stored(&read(&tiny, &[])).is_empty());
    }

    /// The engine crosses threads for real: each page is read, and the engine
    /// dropped, on a thread that did not load it.
    #[test]
    #[ignore = "requires ENTROPIA_V4_PACKAGE (the four model files) and ENTROPIA_V4_LAYOUT_PAGE"]
    fn the_real_engine_reads_the_same_text_from_any_thread() {
        let models = PathBuf::from(std::env::var_os("ENTROPIA_V4_PACKAGE").unwrap());
        let page = image::open(std::env::var_os("ENTROPIA_V4_LAYOUT_PAGE").unwrap()).unwrap();
        let holder = EngineHolder::<SharedEngine>::new();
        let read = |load: fn(&Path) -> Result<SharedEngine, String>| {
            holder.with(
                &models,
                load,
                |SharedEngine {
                     provider, layout, ..
                 }| recognize_page(provider, |page| layout.detect(page), &page),
            )
        };
        let on_a_thread =
            |load| std::thread::scope(|scope| scope.spawn(|| read(load)).join().unwrap()).unwrap();
        let first = on_a_thread(load_engine);
        let second = on_a_thread(|_| panic!("already loaded"));
        println!("{}", first.ocr.text);
        assert!(!first.ocr.text.is_empty());
        assert_eq!(first.ocr.text, second.ocr.text);
        assert_eq!(first.layout.unwrap().model, "PP-DocLayoutV4");
        holder.release();
    }

    // ── Setting ──

    #[test]
    fn pro_starts_with_v5_and_only_the_exact_choice_changes_it() {
        let default = if cfg!(feature = "local-ml") {
            OcrlEngine::V5Latin
        } else {
            OcrlEngine::Tiny
        };
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        // A settings table that cannot be read is the default too.
        assert_eq!(OcrlEngine::chosen(&conn), default);
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO app_settings VALUES ('ocrl_profile', 'v6_tiny');",
        )
        .unwrap();
        assert_eq!(OcrlEngine::chosen(&conn), default);

        for (value, engine) in [
            ("tiny", OcrlEngine::Tiny),
            ("v5_latin", default),
            ("", default),
            ("  ", default),
            ("v6_tiny", default),
            ("TINY", default),
            (" tiny\n", default),
        ] {
            conn.execute(
                "INSERT OR REPLACE INTO app_settings VALUES (?1, ?2)",
                [OCRL_SETTING_ENGINE, value],
            )
            .unwrap();
            assert_eq!(OcrlEngine::chosen(&conn), engine, "{value:?}");
        }
        assert_eq!(OcrlEngine::Tiny.id(), "tiny");
        assert_eq!(OcrlEngine::V5Latin.id(), "v5_latin");
    }

    #[test]
    fn only_the_shared_engine_needs_the_downloaded_package() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("entropia.sqlite");
        assert!(!OcrlEngine::Tiny.package_installed(&db_path));
        assert_eq!(
            OcrlEngine::V5Latin.package_installed(&db_path),
            cfg!(feature = "local-ml")
        );
    }
}
