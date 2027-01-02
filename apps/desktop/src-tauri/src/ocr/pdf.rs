//! PDF text extraction and page rendering for OCR fallback.
//!
//! Two extraction strategies:
//! 1. **Native text** — `extract_pdf_text()` extracts embedded text via `pdf-extract`.
//!    Fast and accurate for text-based PDFs. Quality-checked with `is_quality_text()`.
//! 2. **Page rendering** — `render_pdf_page_to_image()` renders a PDF page as PNG
//!    bitmap via `pdfium-render`, enabling OCR fallback for scanned/image-based PDFs.
//!
//! Thumbnails:
//! - `render_pdf_thumbnail()` renders the first page at 400px width, suitable for
//!   card previews in the collection view.
//!
//! For multi-page PDFs, `pdf_page_count()` returns the total number of pages,
//! and `render_pdf_page_to_image()` accepts any page index (not just page 0).
//!
//! # Pdfium native library resolution
//!
//! The `pdfium-render` crate requires a native Pdfium shared library (`pdfium.dll`
//! on Windows, `libpdfium.so` on Linux, `libpdfium.dylib` on macOS).
//!
//! Resolution order:
//! 1. **Managed runtime** (Pro, `local-ml`) — `<runtime>/resources/lib/`
//! 2. **Bundled with the app** (macOS and Linux) — `Contents/Frameworks/` in the
//!    .app, `resources/pdfium/` under the .deb's resource dir
//!    ([`bundled_pdfium_candidate_paths`])
//! 3. **Dev fallback** — `CARGO_MANIFEST_DIR/resources/lib/` (for development)
//! 4. **System library** — OS default search paths (`PATH`, `/usr/lib`, etc.)
//!
//! Call `init_pdfium_path()` once during app startup (from OCR worker or command
//! handler) to cache the resolved path. If never called, falls back to current
//! directory + system library (original pdfium-render behavior).
//!
//! The bibliography pipeline resolves differently: [`ensure_pdfium_path_without_runtime`]
//! fills the same cache from the bundled library only — never from the ML
//! runtime — so a background sync cannot trigger a runtime bootstrap
//! (JD4-B-001). Where nothing is bundled the caller logs it and reads with
//! lopdf. The page RENDER may additionally fall back to an already-hydrated
//! managed runtime copy of the library ([`ensure_pdfium_path_with_hydrated_runtime`],
//! JD6-B-001) — still without bootstrapping.
//!
//! The no-bootstrap guarantee covers **PDFium resolution only**. The Pro
//! local Paddle OCR path resolves its model directory through
//! `resolve_paddle_model_dir` → `managed_runtime_root_for_ocr`, which does
//! call `RuntimeManager::ensure_ready_or_bootstrap`: that is pre-existing
//! behavior and outside part A (JD6-A-002).

#[cfg(feature = "local-ml")]
use crate::runtime::{managed_resource_path, RuntimeManager};
use image::{DynamicImage, GenericImageView, Rgba, RgbaImage};
use imageproc::geometric_transformations::{rotate_about_center, Border, Interpolation};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId};
use pdfium_render::prelude::*;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// Cached resolved path to the Pdfium native library.
///
/// - `Some(Some(path))` = initialized with a resolved DLL path
/// - `Some(None)` = initialized, but DLL not found in bundled paths (use system library)
/// - `None` = not yet initialized (fall back to CWD + system library)
static PDFIUM_PATH: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

/// Set by the first successful bind in this process, to the resolved path it
/// used (`None`: working directory or system library). pdfium-render 0.9
/// keeps that library for the life of the process, so it is never cleared.
static PDFIUM_BOUND: OnceLock<Option<PathBuf>> = OnceLock::new();

thread_local! {
    /// How many live Pdfium instances THIS thread holds right now. The batch
    /// lifecycle asserts on this: at most one instance at a time on the
    /// reading thread, and none alive while the selective OCR pass acquires
    /// its own, so every loaded document is released before the next stage.
    /// (pdfium-render 0.9's `thread_safe` bindings lock per call, not per
    /// instance, so an overlap would no longer deadlock; the discipline still
    /// bounds what stays loaded.) The counter is thread-scoped on purpose
    /// (JD6-A-007): a concurrently running test acquiring its own instance
    /// must not move the assertions of another.
    static PDFIUM_INSTANCES_ALIVE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Successful Pdfium acquisitions on this thread (the first bind in the
    /// process or an instance over the bound library) — the seam that proves
    /// PDFium was actually used instead of silently falling back to lopdf
    /// (JD6-A-006).
    static PDFIUM_BIND_COUNT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Page numbers this thread asked PDFium to read text from. A page the
    /// bomb-safe bound already refused must never appear here (JD6-A-004).
    static PDFIUM_TEXT_PAGES_REQUESTED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// One Pdfium instance, counted while alive. Derefs to [`Pdfium`]; the
/// counter drops when the instance goes.
pub(crate) struct GuardedPdfium {
    inner: Pdfium,
}

impl GuardedPdfium {
    fn new(inner: Pdfium) -> Self {
        PDFIUM_INSTANCES_ALIVE.with(|count| count.set(count.get() + 1));
        Self { inner }
    }
}

impl std::ops::Deref for GuardedPdfium {
    type Target = Pdfium;

    fn deref(&self) -> &Pdfium {
        &self.inner
    }
}

impl Drop for GuardedPdfium {
    fn drop(&mut self) {
        PDFIUM_INSTANCES_ALIVE.with(|count| count.set(count.get().saturating_sub(1)));
    }
}

/// Live Pdfium instances on this thread. A diagnostic seam: the bibliography
/// reader's batches and the OCR pass's page renders must never overlap. The
/// count is thread-scoped (JD6-A-007) so concurrently running tests cannot
/// move each other's assertions.
pub(crate) fn pdfium_instances_alive() -> usize {
    PDFIUM_INSTANCES_ALIVE.with(std::cell::Cell::get)
}

/// Successful Pdfium acquisitions on this thread (JD6-A-006): before/after
/// deltas prove a test exercised the real library instead of the lopdf
/// fallback.
pub(crate) fn pdfium_bind_count() -> u64 {
    PDFIUM_BIND_COUNT.with(std::cell::Cell::get)
}

/// Page numbers this thread asked PDFium for (JD6-A-004): a page refused by
/// the bomb-safe bound must never be requested.
pub(crate) fn pdfium_text_pages_requested() -> u64 {
    PDFIUM_TEXT_PAGES_REQUESTED.with(std::cell::Cell::get)
}

/// Whether a Pdfium instance binds at all right now — false means every
/// reader falls back to lopdf.
pub(crate) fn pdfium_loads() -> bool {
    get_pdfium().is_ok()
}

/// One batch of per-page texts (1-based page numbers) through ONE Pdfium
/// instance: `None` marks the pages Pdfium itself could not read (the caller
/// falls back to lopdf for those). The instance and its document are
/// released before this returns, so a long read never survives into
/// `maybe_ocr_pages`, whose page renders acquire their own instance.
pub(crate) const PDFIUM_TEXT_BATCH_PAGES: usize = 20;

pub(crate) fn read_pdfium_page_texts(
    bytes: &[u8],
    page_numbers: &[u32],
) -> Result<Vec<(u32, Option<String>)>, String> {
    PDFIUM_TEXT_PAGES_REQUESTED.with(|count| count.set(count.get() + page_numbers.len() as u64));
    let pdfium = get_pdfium()?;
    let document = pdfium
        .load_pdf_from_byte_slice(bytes, None)
        .map_err(|e| format!("Failed to load PDF for per-page text: {e}"))?;
    let pages = document.pages();
    let mut out = Vec::with_capacity(page_numbers.len());
    for &number in page_numbers {
        let index = number.saturating_sub(1);
        let text = match PdfPageIndex::try_from(index) {
            Err(_) => None,
            Ok(index) => match pages.get(index) {
                // `all()` clips to the page rect and silently drops text a
                // producer placed outside it — lopdf reads that text, and the
                // reader must never lose what the fallback finds. The full
                // coordinate space keeps every character.
                Ok(page) => page.text().ok().map(|text| text.inside_rect(PdfRect::MAX)),
                Err(_) => None,
            },
        };
        out.push((number, text));
    }
    drop(document);
    drop(pdfium);
    Ok(out)
}

/// A Pdfium page count as `usize`. pdfium-render 0.9 reports counts as a C
/// `int`; Pdfium never returns a negative one, and reading it as zero pages
/// keeps every caller's bounds check honest if it ever did.
pub(crate) fn pdfium_page_count(count: PdfPageIndex) -> usize {
    usize::try_from(count).unwrap_or(0)
}

/// A 0-based page index Pdfium can address (a C `int` since pdfium-render
/// 0.9), or an error instead of a silently wrapped index.
pub(crate) fn pdfium_page_index(index: usize) -> Result<PdfPageIndex, String> {
    PdfPageIndex::try_from(index)
        .map_err(|_| format!("Page index {index} is beyond what Pdfium can address"))
}

/// GLM-OCR rejects page images larger than 10 decimal megabytes.
pub const MAX_RENDERED_PAGE_IMAGE_BYTES: usize = 10_000_000;

pub(super) trait RenderedPageSource {
    fn page_count(&mut self) -> Result<usize, String>;
    fn render_page(&mut self, index: usize) -> Result<Vec<u8>, String>;
}

struct PdfiumPageSource<'a> {
    pages: &'a PdfPages<'a>,
}

impl RenderedPageSource for PdfiumPageSource<'_> {
    fn page_count(&mut self) -> Result<usize, String> {
        Ok(pdfium_page_count(self.pages.len()))
    }

    fn render_page(&mut self, index: usize) -> Result<Vec<u8>, String> {
        let page = self
            .pages
            .get(pdfium_page_index(index)?)
            .map_err(|e| format!("Failed to get page {index} from PDF: {e}"))?;

        render_pdf_page(&page, index)
            .map_err(|e| format!("Failed to render PDF page {}: {e}", index + 1))
    }
}

pub(super) fn visit_rendered_pages<S, V>(source: &mut S, mut visitor: V) -> Result<usize, String>
where
    S: RenderedPageSource,
    V: FnMut(usize, usize, &[u8]) -> Result<(), String>,
{
    let page_count = source.page_count()?;

    for page_index in 0..page_count {
        let png = source.render_page(page_index)?;
        if png.len() > MAX_RENDERED_PAGE_IMAGE_BYTES {
            return Err(format!(
                "Rendered PDF page {} image exceeds the {} byte limit",
                page_index + 1,
                MAX_RENDERED_PAGE_IMAGE_BYTES
            ));
        }
        visitor(page_index, page_count, &png)?;
    }

    Ok(page_count)
}

/// Resolve the Pdfium native library path using 3-tier resolution.
///
/// This function MUST be called once during app startup (from the OCR worker or
/// command handler) to cache the DLL path. It is safe to call multiple times —
/// only the first call sets the cached value.
///
/// # Resolution order
/// 1. Tauri resource path: `BaseDirectory::Resource` + `resources/lib/`
/// 2. CARGO_MANIFEST_DIR fallback: `<manifest>/resources/lib/`
/// 3. No bundled path found → falls back to system library at runtime
pub fn init_pdfium_path(app_handle: &tauri::AppHandle) {
    // The managed runtime root only exists when local inference is compiled in.
    // Without `local-ml`, fall through to the dev/system-library lookup below.
    #[cfg(feature = "local-ml")]
    let runtime_root = managed_runtime_root_for_pdfium(app_handle).ok().flatten();
    #[cfg(not(feature = "local-ml"))]
    let runtime_root: Option<PathBuf> = {
        let _ = app_handle;
        None
    };
    let bundled_resource_dir = bundled_resource_dir(app_handle);
    let resolved = resolve_pdfium_dll_path_from_roots(
        runtime_root.as_deref(),
        bundled_resource_dir.as_deref(),
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")),
    );

    let cache = PDFIUM_PATH.get_or_init(|| Mutex::new(None));
    let mut cached = cache.lock().expect("pdfium path cache poisoned");
    let should_update = match (&*cached, &resolved) {
        (None, Some(_)) => true,
        (Some(existing), Some(new_path)) => existing != new_path,
        _ => false,
    };

    if should_update {
        *cached = resolved.clone();
    }

    match cached.as_ref() {
        Some(path) => log::info!(
            target: "pdf",
            "✅ Pdfium native library resolved: {}",
            path.display()
        ),
        None => {
            log::warn!(
                target: "pdf",
                "ℹ️ Pdfium no se resolvió desde runtime/resources dev; se intentará la librería del sistema ({})",
                dll_name_display()
            )
        }
    }
}

#[cfg(feature = "local-ml")]
fn managed_runtime_root_for_pdfium(
    app_handle: &tauri::AppHandle,
) -> Result<Option<PathBuf>, String> {
    managed_runtime_root_for_pdfium_with(
        || RuntimeManager::new().ensure_ready_or_bootstrap(app_handle),
        || RuntimeManager::new().hydrated_runtime_root(app_handle),
    )
}

// Only the local-ml `managed_runtime_root_for_pdfium` wrapper and the unit tests
// call this; in the lean lib build (no local-ml, no tests) it is unreferenced.
#[cfg(any(feature = "local-ml", test))]
fn managed_runtime_root_for_pdfium_with<E, H>(
    ensure_ready_or_bootstrap: E,
    hydrated_runtime_root: H,
) -> Result<Option<PathBuf>, String>
where
    E: FnOnce() -> Result<crate::runtime::status::RuntimeStatus, String>,
    H: FnOnce() -> Result<Option<PathBuf>, String>,
{
    let status = ensure_ready_or_bootstrap()?;
    if status.state != crate::runtime::status::RuntimeState::Healthy {
        return Ok(None);
    }

    hydrated_runtime_root()
}

/// The installed app's resource directory, where every bundle carries its
/// Pdfium library. On Windows it is the exe's own directory; Tauri may report it
/// with the `\\?\` prefix, which the library loader does not need.
fn bundled_resource_dir(app_handle: &tauri::AppHandle) -> Option<PathBuf> {
    use tauri::Manager;
    app_handle
        .path()
        .resource_dir()
        .ok()
        .map(strip_windows_prefix)
}

fn resolve_pdfium_dll_path_from_roots(
    managed_root: Option<&std::path::Path>,
    bundled_resource_dir: Option<&std::path::Path>,
    manifest_dir: &std::path::Path,
) -> Option<PathBuf> {
    let dll_name = Pdfium::pdfium_platform_library_name();

    if let Some(root) = managed_root {
        // `managed_resource_path` lives in the local-ml-gated runtime module, but
        // its layout (`<root>/resources/<rel>`) is stable. Inline the same join in
        // the lean build so the bundled-pdfium lookup still resolves there.
        #[cfg(feature = "local-ml")]
        let managed = managed_resource_path(root, "lib").join(&dll_name);
        #[cfg(not(feature = "local-ml"))]
        let managed = root.join("resources").join("lib").join(&dll_name);
        if let Some(managed) = first_usable_candidate(std::iter::once(managed)) {
            return Some(managed);
        }
    }

    // The corpus/Pro chain keeps its pre-part-A candidate list and order
    // (JD6-A-005): one bundled layout for the current OS, then the dev
    // candidates. The runtime-free resolver probes the broader host-filtered
    // list instead (`resolve_bundled_pdfium_path`).
    if let Some(resource_dir) = bundled_resource_dir {
        if let Some(bundled) =
            first_usable_candidate(bundled_pdfium_candidate_paths(resource_dir, &dll_name))
        {
            return Some(strip_windows_prefix(bundled));
        }
    }

    if let Some(dev_path) = first_usable_candidate(dev_pdfium_candidate_paths(
        manifest_dir,
        dll_name.to_string_lossy().as_ref(),
    )) {
        return Some(strip_windows_prefix(dev_path));
    }

    None
}

/// The bundled/dev part of the lookup, with the resource dir injectable: the
/// app's resource dir at runtime, a fake installer layout in the tests. This
/// is the whole of the runtime-free resolver (`ensure_pdfium_path_without_runtime`)
/// used by the bibliography page reader — it must never reach the ML runtime
/// module, pinned by `the_bundled_resolver_never_calls_the_ml_runtime_bootstrap`.
/// It probes [`host_pdfium_candidate_paths`] — the host's own layouts only
/// (JD6-A-005).
fn resolve_bundled_pdfium_path(
    resource_dir: Option<&std::path::Path>,
    manifest_dir: &std::path::Path,
) -> Option<PathBuf> {
    first_usable_candidate(host_pdfium_candidate_paths(resource_dir, manifest_dir))
        .map(strip_windows_prefix)
}

/// The candidates [`resolve_bundled_pdfium_path`] may probe: the current
/// host's layouts only (JD6-A-005). A `<os>-<arch>` resource subdir for a
/// DIFFERENT host is never probed — a foreign-architecture library must not
/// shadow a host-compatible one (or the system-library fallback behind it).
/// The untagged layout dirs carry the host library's own name in every
/// installer that uses them:
/// - macOS: `Contents/Frameworks/libpdfium.dylib`, beside `Contents/Resources`
///   (`bundle.macOS.frameworks` in tauri.lite.macos.conf.json);
/// - Lite and Pro Linux: `resources/pdfium/libpdfium.so` under
///   `/usr/lib/<productName>` (`bundle.resources` in
///   tauri.lite.linux.conf.json and tauri.pro.linux.conf.json);
/// - Pro/Lite Windows installers, the Store MSIX repack and `tauri dev`
///   (whose resource dir is `target/debug`): `resources/lib/<dll>`
///   (`bundle.resources` in tauri.windows.conf.json / tauri.lite.windows.conf.json);
/// - an optional `<os>-<arch>` subdir under `resources/lib/`: the host's own
///   one only. No installer ships it anymore; per-arch packs and dev
///   checkouts may.
///
/// The dev candidates follow exactly where the pre-part-A code had them and
/// in its order (the flat host path first): `CARGO_MANIFEST_DIR/resources/lib`
/// plus the Linux-only per-arch and runtime-pack extras.
fn host_pdfium_candidate_paths(resource_dir: Option<&Path>, manifest_dir: &Path) -> Vec<PathBuf> {
    let dll_name = Pdfium::pdfium_platform_library_name();
    let mut candidates = Vec::new();

    if let Some(resource_dir) = resource_dir {
        // The .app's Frameworks dir sits beside the Contents/Resources dir
        // Tauri reports; for any other layout the parent probe just misses.
        #[cfg(target_os = "macos")]
        if let Some(contents) = resource_dir.parent() {
            candidates.push(contents.join("Frameworks").join(&dll_name));
        }
        // Lite resources: `resources/pdfium/<dll>`.
        candidates.push(
            resource_dir
                .join("resources")
                .join("pdfium")
                .join(&dll_name),
        );
        // Pro/Lite Windows, the MSIX repack and the dev resource dir:
        // `resources/lib/<dll>`.
        candidates.push(resource_dir.join("resources").join("lib").join(&dll_name));
        // Pro Linux (and any per-arch pack): `resources/lib/<os>-<arch>/<dll>`
        // — the HOST subdir only. No installer ships it anymore; this stays a
        // pack/dev fallback behind the resources/pdfium layout.
        if let Some(platform) = host_platform_resource_dir() {
            candidates.push(
                resource_dir
                    .join("resources")
                    .join("lib")
                    .join(platform)
                    .join(&dll_name),
            );
        }
    }

    candidates.extend(dev_pdfium_candidate_paths(
        manifest_dir,
        dll_name.to_string_lossy().as_ref(),
    ));
    candidates
}

/// The `<os>-<arch>` resource subdir that matches this host, when the host is
/// one of the layouts the installers ship. Foreign-architecture subdirs are
/// never candidates (JD6-A-005).
fn host_platform_resource_dir() -> Option<&'static str> {
    const PLATFORM_DIRS: &[&str] = &[
        "windows-x86_64",
        "windows-aarch64",
        "linux-x86_64",
        "linux-aarch64",
        "macos-x86_64",
        "macos-aarch64",
    ];
    let current = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    PLATFORM_DIRS.iter().copied().find(|dir| *dir == current)
}

/// Where the installers put the Pdfium library for THIS OS, relative to the
/// resource directory Tauri reports — the shared candidate list of
/// [`init_pdfium_path`] (the corpus/Pro chain). Pinned to its pre-part-A
/// shape by `the_corpus_candidate_list_keeps_its_pre_part_a_shape` (JD6-A-005):
/// - macOS: `Contents/Frameworks/libpdfium.dylib`, beside `Contents/Resources`
///   (`bundle.macOS.frameworks` in tauri.lite.macos.conf.json);
/// - Linux: `resources/pdfium/libpdfium.so` under `/usr/lib/<productName>`
///   (`bundle.resources` in tauri.lite.linux.conf.json and
///   tauri.pro.linux.conf.json);
/// - Windows: `resources\lib\pdfium.dll` beside the exe (`bundle.resources` in
///   tauri.windows.conf.json for NSIS/MSI, and repack-store-msix.ps1 for the
///   Store MSIX). Pro finds its managed runtime copy first; Lite has only this.
fn bundled_pdfium_candidate_paths(resource_dir: &Path, dll_name: &std::ffi::OsStr) -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        resource_dir
            .parent()
            .map(|contents| vec![contents.join("Frameworks").join(dll_name)])
            .unwrap_or_default()
    }

    #[cfg(target_os = "linux")]
    {
        vec![resource_dir.join("resources").join("pdfium").join(dll_name)]
    }

    #[cfg(target_os = "windows")]
    {
        vec![resource_dir.join("resources").join("lib").join(dll_name)]
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = (resource_dir, dll_name);
        Vec::new()
    }
}

fn dev_pdfium_candidate_paths(manifest_dir: &Path, dll_name: &str) -> Vec<PathBuf> {
    let base_candidate = manifest_dir.join("resources").join("lib").join(dll_name);

    #[cfg(target_os = "linux")]
    {
        let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
        let mut candidates = vec![base_candidate];
        candidates.push(
            manifest_dir
                .join("resources")
                .join("lib")
                .join(&platform)
                .join(dll_name),
        );
        candidates.push(
            manifest_dir
                .join("resources")
                .join("runtime-pack")
                .join(platform)
                .join("resources")
                .join("lib")
                .join(dll_name),
        );
        candidates
    }

    #[cfg(not(target_os = "linux"))]
    {
        vec![base_candidate]
    }
}

/// Strip the Windows `\\?\` UNC prefix from a path if present.
///
/// Tauri's `resolve()` on Windows may return paths with the `\\?\` prefix
/// (extended-length path prefix). Some native libraries and APIs don't handle
/// this prefix correctly, so we strip it for compatibility.
fn strip_windows_prefix(path: PathBuf) -> PathBuf {
    let s = path.to_string_lossy().into_owned();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path
    }
}

/// Answers from the cache when it already holds a resolved path; otherwise
/// runs `resolve` exactly once and records the decision. A populated cache is
/// never re-resolved: the app setup decides once and every later reader
/// (bibliography page reader, OCR page renders) trusts it.
fn ensure_cached_pdfium_path(
    cache: &Mutex<Option<PathBuf>>,
    resolve: impl FnOnce() -> Option<PathBuf>,
) -> Option<PathBuf> {
    let cached = cache.lock().expect("pdfium path cache poisoned");
    if let Some(path) = cached.as_ref() {
        return Some(path.clone());
    }
    drop(cached);
    let resolved = resolve();
    let mut cached = cache.lock().expect("pdfium path cache poisoned");
    if cached.is_none() {
        *cached = resolved.clone();
    }
    resolved
}

/// The minimum size of a plausible Pdfium build. The real library is tens of
/// megabytes; anything below this floor is a placeholder or a stub — the
/// 49-byte text file named `libpdfium.so` the Linux installer used to ship is
/// the reason this gate exists (E-02).
const MIN_NATIVE_LIBRARY_BYTES: u64 = 1024 * 1024;

/// The first four bytes of every native shared-object container
/// pdfium-render can load, read as a big-endian `u32`. PE (`MZ`) is only two
/// bytes and is matched separately.
const NATIVE_LIBRARY_MAGICS_BE: &[u32] = &[
    0x7f45_4c46, // ELF: \x7fELF
    0xfeed_face, // Mach-O 32-bit, big-endian file order
    0xfeed_facf, // Mach-O 64-bit, big-endian file order
    0xcefa_edfe, // Mach-O 32-bit, little-endian file order
    0xcffa_edfe, // Mach-O 64-bit, little-endian file order
    0xcafe_babe, // fat/universal
    0xbeba_feca, // fat/universal, byte-swapped
];

/// Whether `path` can be a real Pdfium shared library: an existing file, at
/// least [`MIN_NATIVE_LIBRARY_BYTES`] long, opening with one of the native
/// shared-object magics. A candidate that fails is logged and refused, so the
/// resolver walks on instead of binding a stub that would fail at `dlopen`
/// (E-02). Absent candidates are silent — most probed layouts are expected to
/// be missing.
fn usable_native_library(path: &Path) -> bool {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => metadata,
        _ => return false,
    };
    if metadata.len() < MIN_NATIVE_LIBRARY_BYTES {
        log::warn!(
            target: "pdf",
            "Skipping Pdfium candidate {}: {} bytes is below the {} byte minimum for a native shared library",
            path.display(),
            metadata.len(),
            MIN_NATIVE_LIBRARY_BYTES
        );
        return false;
    }

    let mut header = [0u8; 4];
    if let Err(error) = File::open(path).and_then(|mut file| file.read_exact(&mut header)) {
        log::warn!(
            target: "pdf",
            "Skipping Pdfium candidate {}: unreadable header ({error})",
            path.display()
        );
        return false;
    }
    if header[..2] == *b"MZ" || NATIVE_LIBRARY_MAGICS_BE.contains(&u32::from_be_bytes(header)) {
        true
    } else {
        log::warn!(
            target: "pdf",
            "Skipping Pdfium candidate {}: header {header:02x?} is not a native shared-library magic",
            path.display()
        );
        false
    }
}

/// The single candidate gate of every Pdfium lookup: the first candidate
/// [`usable_native_library`] accepts, in order. Invalid stubs are logged and
/// skipped there, so they cannot shadow a later valid candidate or the system
/// library.
fn first_usable_candidate(candidates: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    candidates
        .into_iter()
        .find(|candidate| usable_native_library(candidate))
}

/// Resolves the Pdfium library the bundle carries — and nothing else. Unlike
/// [`init_pdfium_path`] it never reaches the ML runtime: no background sync
/// and no bibliography extraction may trigger
/// `RuntimeManager::ensure_ready_or_bootstrap` (JD4-B-001). Used by the app
/// setup, before the bibliography page reader, and by
/// `ProductionSelectiveOcr::render_page` (which may follow it with
/// [`ensure_pdfium_path_with_hydrated_runtime`], JD6-B-001).
///
/// The guarantee covers PDFium resolution only: the Pro local Paddle OCR
/// model path still bootstraps the runtime (JD6-A-002, pre-existing).
///
/// Returns the resolved path, or `None` where nothing is bundled (Pro macOS):
/// the caller logs it and reads with lopdf instead.
pub fn ensure_pdfium_path_without_runtime(app_handle: &tauri::AppHandle) -> Option<PathBuf> {
    ensure_pdfium_path_without_runtime_dir(bundled_resource_dir(app_handle).as_deref())
}

/// [`ensure_pdfium_path_without_runtime`] with the resource dir injected: the
/// test seam for the resolver, and the reader's own last resort when no app
/// handle is available (native-only executors, direct reads).
pub(crate) fn ensure_pdfium_path_without_runtime_dir(
    resource_dir: Option<&std::path::Path>,
) -> Option<PathBuf> {
    let cache = PDFIUM_PATH.get_or_init(|| Mutex::new(None));
    ensure_cached_pdfium_path(cache, || {
        let resolved = resolve_bundled_pdfium_path(
            resource_dir,
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")),
        );
        match &resolved {
            Some(path) => log::info!(
                target: "pdf",
                "✅ Pdfium incluida resuelta sin runtime de ML: {}",
                path.display()
            ),
            None => log::warn!(
                target: "pdf",
                "ℹ️ Sin Pdfium incluida ({}) ni en el checkout de desarrollo; la lectura por página usa lopdf",
                dll_name_display()
            ),
        }
        resolved
    })
}

/// [`ensure_pdfium_path_without_runtime`] plus the one fallback the page
/// RENDER may take and the readers may not (JD6-B-001): an ALREADY-HYDRATED
/// managed runtime copy of the library, when one is on disk. Like the bundled
/// resolver this never calls `RuntimeManager::ensure_ready_or_bootstrap` — it
/// asks the runtime only for the root it has already hydrated
/// (`hydrated_runtime_root`) and keeps only a library file that exists there.
/// A missing copy is honest absence: the caller logs it and falls back.
pub fn ensure_pdfium_path_with_hydrated_runtime(app_handle: &tauri::AppHandle) -> Option<PathBuf> {
    let cache = PDFIUM_PATH.get_or_init(|| Mutex::new(None));
    ensure_cached_pdfium_path(cache, || {
        let resolved = resolve_bundled_pdfium_path(
            bundled_resource_dir(app_handle).as_deref(),
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")),
        );
        // The managed runtime copy only exists when local inference is
        // compiled in; the lean build has only the bundled library.
        #[cfg(feature = "local-ml")]
        let resolved = resolved.or_else(|| existing_managed_pdfium_path(app_handle));
        match &resolved {
            Some(path) => log::info!(
                target: "pdf",
                "✅ Pdfium resuelta para el render de páginas: {}",
                path.display()
            ),
            None => log::warn!(
                target: "pdf",
                "ℹ️ Sin Pdfium incluida ni copia hidratada del runtime ({})",
                dll_name_display()
            ),
        }
        resolved
    })
}

/// The managed-runtime half of the render fallback (JD6-B-001): the library
/// `init_pdfium_path` would use, but only when an already-hydrated managed
/// runtime root answers and the file is already on disk.
#[cfg(feature = "local-ml")]
fn existing_managed_pdfium_path(app_handle: &tauri::AppHandle) -> Option<PathBuf> {
    existing_managed_pdfium_path_with(|| RuntimeManager::new().hydrated_runtime_root(app_handle))
}

/// [`existing_managed_pdfium_path`] with the hydrated-root lookup injected:
/// one test proves a fixture runtime copy is resolved, another that absence
/// stays absence. The injected closure is the ONLY runtime call — nothing in
/// here may bootstrap (JD6-B-001), pinned by the source scan in
/// `the_bundled_resolver_never_calls_the_ml_runtime_bootstrap`.
#[cfg(any(feature = "local-ml", test))]
fn existing_managed_pdfium_path_with<H>(hydrated_runtime_root: H) -> Option<PathBuf>
where
    H: FnOnce() -> Result<Option<PathBuf>, String>,
{
    let root = hydrated_runtime_root().ok().flatten()?;
    let dll_name = Pdfium::pdfium_platform_library_name();
    // Same `<root>/resources/lib` layout `init_pdfium_path` uses (see
    // `resolve_pdfium_dll_path_from_roots`); the join is inlined so the lean
    // build compiles it too.
    #[cfg(feature = "local-ml")]
    let managed = managed_resource_path(&root, "lib").join(&dll_name);
    #[cfg(not(feature = "local-ml"))]
    let managed = root.join("resources").join("lib").join(&dll_name);
    first_usable_candidate(std::iter::once(managed)).map(strip_windows_prefix)
}

/// Initialize a Pdfium instance without panicking.
///
/// Uses the cached DLL path if `init_pdfium_path()` was called, otherwise
/// falls back to current directory + system library (original behavior).
///
/// # Errors
/// Returns `Err` with a human-readable message if the Pdfium native
/// library cannot be loaded (missing DLL/so/dylib, wrong architecture, etc.).
fn get_pdfium() -> Result<GuardedPdfium, String> {
    let cached_path = PDFIUM_PATH
        .get()
        .and_then(|cache| cache.lock().ok().and_then(|path| path.clone()));
    let attempted_resolved_path = cached_path.clone();

    // pdfium-render 0.9 binds ONE library per process: `Pdfium::new` stores
    // the bindings in a process-wide cell and never unloads them, and every
    // later `bind_to_*` answers `PdfiumLibraryBindingsAlreadyInitialized`
    // without loading anything. Once bound, hand out instances over it.
    if PDFIUM_BOUND.get().is_some() {
        return Ok(acquired(reuse_bound_pdfium(cached_path.as_deref())));
    }

    let bindings = match cached_path.as_ref() {
        // Initialized with a resolved DLL path — try that first, then system library
        Some(path) => Pdfium::bind_to_library(path).or_else(|path_err| {
            if matches!(
                path_err,
                PdfiumError::PdfiumLibraryBindingsAlreadyInitialized
            ) {
                return Err(path_err);
            }
            log::warn!(
                target: "pdf",
                "Failed to load pdfium from resolved path ({}): {path_err} — trying system library",
                path.display()
            );
            Pdfium::bind_to_system_library()
        }),
        // Initialized but no bundled DLL found — system library only
        None if PDFIUM_PATH.get().is_some() => Pdfium::bind_to_system_library(),
        // Not initialized — fall back to CWD + system library (original pdfium-render behavior)
        None => Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path("./"))
            .or_else(|cwd_err| match cwd_err {
                PdfiumError::PdfiumLibraryBindingsAlreadyInitialized => Err(cwd_err),
                _ => Pdfium::bind_to_system_library(),
            }),
    };
    let bindings = match bindings {
        // Bound meanwhile (another thread, or a caller outside this module):
        // the library in the cell is the one every instance uses.
        Err(PdfiumError::PdfiumLibraryBindingsAlreadyInitialized) => {
            return Ok(acquired(reuse_bound_pdfium(cached_path.as_deref())));
        }
        other => other,
    }
    .map_err(|e| {
        let resolved_path_note = attempted_resolved_path
            .as_ref()
            .map(|path| format!("- Resolved bundled/dev path attempted: {}\n", path.display()))
            .unwrap_or_default();

        format!(
            "Could not load Pdfium native library.\n\
             Error: {e}\n\n\
             Resolution tried:\n\
             {}\
             - Bundled resource: resources/lib/{}\n\
             - Development: CARGO_MANIFEST_DIR/resources/lib/{}\n\
             - Linux dev fallback: CARGO_MANIFEST_DIR/resources/lib/linux-x86_64/{}\n\
             - Runtime-pack dev fallback: CARGO_MANIFEST_DIR/resources/runtime-pack/<platform>/resources/lib/{}\n\
             - System library paths (PATH, /usr/lib, etc.)\n\n\
             Make sure the Pdfium shared library is installed and accessible.\n\
             On Windows, place pdfium.dll in resources/lib/ or install it globally.",
            resolved_path_note,
            dll_name_display(),
            dll_name_display(),
            dll_name_display(),
            dll_name_display(),
        )
    })?;

    // Only a successful bind is remembered: a failed one leaves the cell
    // empty, so a later call retries with whatever path is resolved by then.
    let pdfium = Pdfium::new(bindings);
    let source = cached_path
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "the working directory or the system library".to_string());
    if PDFIUM_BOUND.set(cached_path.clone()).is_ok() {
        log::info!(target: "pdf", "Pdfium bound for this process from {source}");
    }
    Ok(acquired(pdfium))
}

/// Counts one successful acquisition on this thread and wraps it.
fn acquired(pdfium: Pdfium) -> GuardedPdfium {
    PDFIUM_BIND_COUNT.with(|count| count.set(count.get() + 1));
    GuardedPdfium::new(pdfium)
}

/// A [`Pdfium`] over the library already bound in this process. Only call it
/// once the bindings exist: `Pdfium::default()` first asks `bind_to_library`
/// for `./`, which answers `PdfiumLibraryBindingsAlreadyInitialized` before
/// loading anything, and its handler for that error is the crate's only
/// public way to build an instance over the existing bindings
/// (pdfium-render 0.9.4, `src/pdfium.rs`, `impl Default for Pdfium`).
fn reuse_bound_pdfium(resolved_now: Option<&Path>) -> Pdfium {
    if let (Some(Some(bound)), Some(now)) = (PDFIUM_BOUND.get(), resolved_now) {
        if bound != now {
            log::debug!(
                target: "pdf",
                "Pdfium stays bound to {} for this process; {} is not loaded",
                bound.display(),
                now.display()
            );
        }
    }
    Pdfium::default()
}

/// Returns the platform-specific Pdfium library filename for error messages.
fn dll_name_display() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "pdfium.dll"
    }
    #[cfg(target_os = "linux")]
    {
        "libpdfium.so"
    }
    #[cfg(target_os = "macos")]
    {
        "libpdfium.dylib"
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        "pdfium"
    }
}

/// Why the progress-reporting whole-document extract
/// ([`extract_pdf_text_with_progress`]) stopped.
#[derive(Debug)]
pub enum ExtractPdfTextError {
    /// The caller's cancel flag fired at a page boundary: the pass stopped
    /// early and no text is kept.
    Cancelled,
    /// The read failed (locked file, parser error or panic): the same
    /// message [`extract_pdf_text`] has always returned.
    Failed(String),
}

/// How one whole-document pass over the parser ended. Text exists only on
/// `Text`; `Cancelled` and the failures carry no partial output.
#[derive(Debug)]
enum ExtractPassOutcome {
    Text(String),
    Cancelled,
    Failed(pdf_extract::OutputError),
    Panicked,
}

/// A delegating [`pdf_extract::OutputDev`] around
/// [`pdf_extract::PlainTextOutput`]: every method forwards unchanged — the
/// text must stay byte-identical to `pdf_extract::extract_text_from_mem` —
/// and `end_page` additionally reports the finished page and checks the
/// cancel flag, the only per-page boundary `output_doc` offers. On cancel it
/// answers an [`pdf_extract::OutputError`] so `output_doc` stops walking
/// pages at once.
struct PageProgressOutput<'a, 'b, 'c> {
    inner: pdf_extract::PlainTextOutput<&'a mut String>,
    page_total: i64,
    pages_done: i64,
    cancel: Option<&'b std::sync::atomic::AtomicBool>,
    on_page: Option<&'c mut dyn FnMut(i64, i64)>,
    cancelled: bool,
}

impl<'a, 'b, 'c> PageProgressOutput<'a, 'b, 'c> {
    fn new(
        writer: &'a mut String,
        page_total: i64,
        cancel: Option<&'b std::sync::atomic::AtomicBool>,
        on_page: Option<&'c mut dyn FnMut(i64, i64)>,
    ) -> Self {
        Self {
            inner: pdf_extract::PlainTextOutput::new(writer),
            page_total,
            pages_done: 0,
            cancel,
            on_page,
            cancelled: false,
        }
    }
}

impl pdf_extract::OutputDev for PageProgressOutput<'_, '_, '_> {
    fn begin_page(
        &mut self,
        page_num: u32,
        media_box: &pdf_extract::MediaBox,
        art_box: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), pdf_extract::OutputError> {
        self.inner.begin_page(page_num, media_box, art_box)
    }

    fn end_page(&mut self) -> Result<(), pdf_extract::OutputError> {
        self.inner.end_page()?;
        self.pages_done += 1;
        if let Some(on_page) = self.on_page.as_mut() {
            on_page(self.pages_done, self.page_total);
        }
        if self
            .cancel
            .is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed))
        {
            self.cancelled = true;
            return Err(cancelled_output_error());
        }
        Ok(())
    }

    fn output_character(
        &mut self,
        trm: &pdf_extract::Transform,
        width: f64,
        spacing: f64,
        font_size: f64,
        char: &str,
    ) -> Result<(), pdf_extract::OutputError> {
        self.inner
            .output_character(trm, width, spacing, font_size, char)
    }

    fn begin_word(&mut self) -> Result<(), pdf_extract::OutputError> {
        self.inner.begin_word()
    }

    fn end_word(&mut self) -> Result<(), pdf_extract::OutputError> {
        self.inner.end_word()
    }

    fn end_line(&mut self) -> Result<(), pdf_extract::OutputError> {
        self.inner.end_line()
    }

    fn stroke(
        &mut self,
        ctm: &pdf_extract::Transform,
        colorspace: &pdf_extract::ColorSpace,
        color: &[f64],
        path: &pdf_extract::Path,
    ) -> Result<(), pdf_extract::OutputError> {
        self.inner.stroke(ctm, colorspace, color, path)
    }

    fn fill(
        &mut self,
        ctm: &pdf_extract::Transform,
        colorspace: &pdf_extract::ColorSpace,
        color: &[f64],
        path: &pdf_extract::Path,
    ) -> Result<(), pdf_extract::OutputError> {
        self.inner.fill(ctm, colorspace, color, path)
    }
}

/// The sentinel `end_page` answers on cancel: any
/// [`pdf_extract::OutputError`] stops `output_doc`; which outcome it was is
/// read from the wrapper's `cancelled` flag, never parsed back out of the
/// error.
fn cancelled_output_error() -> pdf_extract::OutputError {
    pdf_extract::OutputError::IoError(std::io::Error::new(
        std::io::ErrorKind::Interrupted,
        "text extraction cancelled",
    ))
}

/// pdf-extract 0.12.1 keeps `maybe_decrypt` private; this is that step: a
/// permissions-only file opens with the empty user password, and a real user
/// password fails with the crate's own hint. The crate logs that hint through
/// `log::error!`; this copy keeps it on stderr.
fn maybe_decrypt_pdf_extract(
    doc: &mut pdf_extract::Document,
) -> Result<(), pdf_extract::OutputError> {
    if !doc.is_encrypted() {
        return Ok(());
    }
    if let Err(error) = doc.decrypt("") {
        if let pdf_extract::Error::Decryption(
            pdf_extract::encryption::DecryptionError::IncorrectPassword,
        ) = error
        {
            log::warn!(
                target: "pdf",
                "Encrypted documents must be decrypted with a password using \
                 {{extract_text|extract_text_from_mem|output_doc}}_encrypted"
            );
        }
        return Err(pdf_extract::OutputError::PdfError(error));
    }
    Ok(())
}

/// Mirrors pdf-extract 0.12.1's `extract_text_from_mem` exactly — same
/// [`pdf_extract::Document::load_mem`], same decrypt step
/// ([`maybe_decrypt_pdf_extract`]), same [`pdf_extract::output_doc`] over
/// [`pdf_extract::PlainTextOutput`] — with [`PageProgressOutput`] around the
/// writer. Progress and cancel ride on `end_page`; the text itself must come
/// out byte-identical. The panic containment callers rely on lives here too.
fn extract_text_from_mem_reported(
    bytes: &[u8],
    cancel: Option<&std::sync::atomic::AtomicBool>,
    on_page: Option<&mut dyn FnMut(i64, i64)>,
) -> ExtractPassOutcome {
    let mut text = String::new();
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut doc = match pdf_extract::Document::load_mem(bytes) {
            Ok(doc) => doc,
            Err(error) => {
                return ExtractPassOutcome::Failed(pdf_extract::OutputError::PdfError(error))
            }
        };
        if let Err(error) = maybe_decrypt_pdf_extract(&mut doc) {
            return ExtractPassOutcome::Failed(error);
        }
        let page_total = doc.get_pages().len() as i64;
        let mut output = PageProgressOutput::new(&mut text, page_total, cancel, on_page);
        match pdf_extract::output_doc(&doc, &mut output) {
            Ok(()) => {}
            Err(_) if output.cancelled => return ExtractPassOutcome::Cancelled,
            Err(error) => return ExtractPassOutcome::Failed(error),
        }
        ExtractPassOutcome::Text(std::mem::take(&mut text))
    })) {
        Ok(outcome) => outcome,
        Err(_) => ExtractPassOutcome::Panicked,
    }
}

/// [`extract_pdf_text`] with the reprocess preview's hooks: `on_page`, when
/// there is one, receives `(pages_done, pages_total)` after every finished
/// page of the whole-document parser, and `cancel`, when there is one, is
/// checked at the same boundaries — a flag set mid-extract stops the pass
/// with [`ExtractPdfTextError::Cancelled`] instead of running to the end.
/// With neither hook the read is exactly [`extract_pdf_text`].
pub fn extract_pdf_text_with_progress(
    bytes: &[u8],
    cancel: Option<&std::sync::atomic::AtomicBool>,
    on_page: Option<&mut dyn FnMut(i64, i64)>,
) -> Result<String, ExtractPdfTextError> {
    let bytes = open_with_empty_password(bytes).map_err(ExtractPdfTextError::Failed)?;
    // `pdf-extract` parses the file with its own, stricter lopdf: it reads the
    // header line as UTF-8 and wants `%PDF-` at byte 0.
    let normalized = normalize_pdf_header(&bytes);
    let bytes: &[u8] = normalized.as_deref().unwrap_or(&bytes);
    let text = match extract_text_from_mem_reported(bytes, cancel, on_page) {
        ExtractPassOutcome::Text(text) => text,
        ExtractPassOutcome::Cancelled => return Err(ExtractPdfTextError::Cancelled),
        ExtractPassOutcome::Failed(error) => {
            return Err(ExtractPdfTextError::Failed(format!(
                "PDF text extraction failed: {error}"
            )))
        }
        ExtractPassOutcome::Panicked => {
            return Err(ExtractPdfTextError::Failed(
                UNREADABLE_PDF_TEXT_MESSAGE.to_string(),
            ))
        }
    };
    // `pdf-extract` also fails silently: a page with an inline image
    // ahead of its text comes back as `Ok("")`. That is not "no text
    // layer", so ask the page layer before any caller treats the file as
    // a scan. An honest blank stays the original answer.
    Ok(if text.trim().is_empty() {
        page_layer_text(bytes).unwrap_or(text)
    } else {
        text
    })
}

/// Extract text from the native text layer of a PDF byte slice.
/// Returns the raw extracted text or an error message.
///
/// `pdf-extract` signals unsupported constructs (DeviceN spaces, missing
/// colour spaces, dangling references, fonts without a unicode map) with
/// `panic!` instead of an error, and that panic is contained here,
/// at the narrowest boundary, so every caller — bibliography extraction,
/// corpus import, OCR fallback — receives an ordinary `Err`. Containment
/// needs unwinding: `[profile.release]` must not set `panic = "abort"`.
pub fn extract_pdf_text(bytes: &[u8]) -> Result<String, String> {
    match extract_pdf_text_with_progress(bytes, None, None) {
        Ok(text) => Ok(text),
        Err(ExtractPdfTextError::Failed(message)) => Err(message),
        // Unreachable: no cancel flag travels this path.
        Err(ExtractPdfTextError::Cancelled) => Err("PDF text extraction cancelled".to_string()),
    }
}

/// Text of every page through lopdf's per-page decoder, joined in page order.
/// `None` when the file does not load or no page holds any text.
fn page_layer_text(bytes: &[u8]) -> Option<String> {
    let document = load_lopdf_document(bytes, "page text").ok()?;
    let mut pages: Vec<String> = Vec::new();
    for number in document.get_pages().keys() {
        let text: String = document
            .extract_text_chunks_with_limit(
                &[*number],
                crate::bibliography::processing::BIBLIOGRAPHY_PAGE_CONTENT_LIMIT_BYTES,
            )
            .into_iter()
            .filter_map(Result::ok)
            .collect();
        if !text.trim().is_empty() {
            pages.push(text);
        }
    }
    (!pages.is_empty()).then(|| {
        pages.join(
            "

",
        )
    })
}

/// How far into the file the spec lets `%PDF-` sit.
const PDF_HEADER_SEARCH_WINDOW: usize = 1024;

/// Tolerates the header shapes real producers emit and strict parsers refuse:
/// junk before `%PDF-` (the spec allows it within the first 1024 bytes) and
/// binary bytes on the header line itself (`%PDF-1.4` + two high bytes + EOL).
///
/// Leading junk is dropped, because xref offsets count from `%PDF-`. Bad bytes
/// on the header line are blanked in place, so the length and every offset
/// after it stay put. Returns `None` when the header is already clean or no
/// `%PDF-` marker exists in the window, leaving the parser's own error honest.
pub(crate) fn normalize_pdf_header(bytes: &[u8]) -> Option<Vec<u8>> {
    const MARKER: &[u8] = b"%PDF-";
    let window = &bytes[..bytes.len().min(PDF_HEADER_SEARCH_WINDOW)];
    let start = window
        .windows(MARKER.len())
        .position(|candidate| candidate == MARKER)?;
    let body = &bytes[start..];
    let line_len = body
        .iter()
        .position(|byte| matches!(byte, b'\r' | b'\n'))
        .unwrap_or(body.len());
    let is_clean = |byte: &u8| byte.is_ascii() && !byte.is_ascii_control();
    if start == 0 && body[..line_len].iter().all(is_clean) {
        return None;
    }
    let mut repaired = body.to_vec();
    for byte in &mut repaired[..line_len] {
        if !is_clean(byte) {
            *byte = b' ';
        }
    }
    Some(repaired)
}

/// Opens a PDF that is encrypted but readable with the EMPTY user password.
///
/// "Permissions only" protection (an owner password restricting printing or
/// copying, no user password) is how most journal articles ship: any reader
/// opens them, so refusing them as "password protected" is wrong. Returns the
/// input untouched when it is not encrypted, the same document re-serialised
/// without encryption when the empty password opens it — so every downstream
/// parser (`pdf-extract`, per-page `lopdf`, pdfium) sees plain objects — and
/// [`ENCRYPTED_PDF_MESSAGE`] only when a real user password is required.
pub fn open_with_empty_password(bytes: &[u8]) -> Result<std::borrow::Cow<'_, [u8]>, String> {
    use std::borrow::Cow;
    if !bytes
        .windows(b"/Encrypt".len())
        .any(|window| window == b"/Encrypt")
    {
        return Ok(Cow::Borrowed(bytes));
    }
    // `load_lopdf_document` authenticates with the empty user password while
    // loading and fails with the protected message when that does not open it.
    let mut document = load_lopdf_document(bytes, "decryption")?;
    if document.is_encrypted() {
        // Still carries the Encrypt entry: authentication did not run.
        document
            .decrypt("")
            .map_err(|_| ENCRYPTED_PDF_MESSAGE.to_string())?;
    } else if !document.was_encrypted() {
        // `/Encrypt` appeared only in content (a stream or a string).
        return Ok(Cow::Borrowed(bytes));
    }
    let mut plain = Vec::with_capacity(bytes.len());
    document
        .save_to(&mut plain)
        .map_err(|error| format!("Failed to rewrite PDF without encryption: {error}"))?;
    Ok(Cow::Owned(plain))
}

/// What a user reads when the PDF text parser gives up on a file's structure.
pub const UNREADABLE_PDF_TEXT_MESSAGE: &str =
    "No se pudo leer el texto de este PDF: su estructura interna no es compatible con el lector.";

/// Returns `true` if the text contains at least `MIN_ALPHANUM_CHARS` valid
/// UTF-8 alphanumeric characters and is not garbled (see [`is_garbled_text`]).
/// Used to decide whether native PDF text is rich enough or we should fall
/// back to OCR: raw glyph codes pass the character-count bar but are not
/// text a reader can use, so they route to OCR like a scanned page.
pub fn is_quality_text(text: &str) -> bool {
    const MIN_ALPHANUM_CHARS: usize = 50;
    text.chars().filter(|c| c.is_alphanumeric()).count() >= MIN_ALPHANUM_CHARS
        && !is_garbled_text(text)
}

/// True when the text looks like raw glyph codes instead of language.
///
/// Some PDFs embed fonts with a custom encoding and no ToUnicode map; every
/// parser then returns the raw glyph codes instead of the characters the
/// reader sees ("3FWJTUB" where the page says "Revista"). The codes are
/// deterministic per font — a constant shift, a symbol soup — but they are
/// not language, and letter statistics see that: shifted text is consonant
/// soup in capitals, with digits and symbols glued inside words.
///
/// Deterministic and language-light (Spanish/English/Portuguese primary).
/// Over letters it weighs the uppercase ratio, the vowel ratio (accented
/// vowels included), digits glued to letters, letters in tokens longer than
/// 24 characters, intrusive symbols like `[ @ ¨ ˇ ¡` inside words, and the
/// whitespace ratio. Tuned on two real garbled extractions from a user
/// library plus normal ES/EN academic text, an all-caps title page, short
/// all-caps headings, a table of numbers, references with DOIs/URLs/emails
/// and ligature text — none of which may flag.
pub fn is_garbled_text(text: &str) -> bool {
    let Some(stats) = GarbleStats::of(text) else {
        return false;
    };
    let letters = stats.letters as f64;
    let vowel_ratio = stats.vowel_letters as f64 / letters;
    let upper_ratio = stats.upper_letters as f64 / letters;
    let intrusion_ratio = stats.intrusive_symbols as f64 / letters;
    let glue_ratio = stats.glued_letters as f64 / letters;
    let long_token_ratio = stats.long_token_letters as f64 / letters;
    let whitespace_ratio = stats.whitespace_chars as f64 / stats.total_chars.max(1) as f64;

    // Vowel starvation: real Spanish/English/Portuguese prose never drops
    // this low over a paragraph (shifted glyph codes sit near 0.05-0.15,
    // because the vowel positions are filled by consonant codes).
    if stats.letters >= 24 && vowel_ratio < 0.15 {
        return true;
    }
    // The shift signature: capital consonant soup corroborated by digits
    // glued to letters, intrusive symbols inside words, or runaway tokens.
    if stats.letters >= 24
        && upper_ratio >= 0.60
        && vowel_ratio < 0.25
        && (intrusion_ratio >= 0.04 || glue_ratio >= 0.10 || long_token_ratio >= 0.25)
    {
        return true;
    }
    // Symbol soup around the words, whatever the case.
    if stats.letters >= 24 && intrusion_ratio >= 0.10 && vowel_ratio < 0.35 {
        return true;
    }
    // A page with no word separation at all is not language either.
    if stats.letters >= 40 && whitespace_ratio < 0.04 && vowel_ratio < 0.30 {
        return true;
    }
    // Short fragments (headings, captions) flag only on the full signature:
    // "STRENGTH" is a word, "3FWJTUB" is not.
    if stats.letters < 24
        && upper_ratio >= 0.90
        && vowel_ratio < 0.25
        && (intrusion_ratio >= 0.04 || glue_ratio >= 0.10 || long_token_ratio >= 0.15)
    {
        return true;
    }
    false
}

/// Vowel letters of Spanish/English/Portuguese, accented forms included.
fn is_vowel_letter(lower: char) -> bool {
    matches!(
        lower,
        'a' | 'e'
            | 'i'
            | 'o'
            | 'u'
            | 'á'
            | 'é'
            | 'í'
            | 'ó'
            | 'ú'
            | 'ü'
            | 'à'
            | 'è'
            | 'ì'
            | 'ò'
            | 'ù'
            | 'â'
            | 'ê'
            | 'î'
            | 'ô'
            | 'û'
            | 'ã'
            | 'õ'
            | 'ä'
            | 'ë'
            | 'ï'
            | 'ö'
            | 'ÿ'
            | 'å'
            | 'æ'
            | 'œ'
    )
}

/// Punctuation language actually uses. Anything else glued to a word is
/// evidence of a broken encoding (`[ @ ¨ ˇ ¡` and friends).
const COMMON_PUNCT: &[char] = &[
    '.', ',', ';', ':', '!', '?', '(', ')', '\'', '"', '-', '_', '/', '\\', '%', '&', '*', '+',
    '=', '<', '>', '#', '$', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2013}',
    '\u{2014}', '\u{2026}', '\u{00A7}', '\u{00B0}', '\u{00AB}', '\u{00BB}', '\u{2022}', '\u{00B7}',
];

/// Letter statistics [`is_garbled_text`] scores.
struct GarbleStats {
    letters: usize,
    upper_letters: usize,
    vowel_letters: usize,
    intrusive_symbols: usize,
    glued_letters: usize,
    long_token_letters: usize,
    whitespace_chars: usize,
    total_chars: usize,
}

impl GarbleStats {
    /// Collects the statistics in one pass over the (ligature-expanded) text.
    /// `None` when the text holds fewer than six letters: too little evidence
    /// for any verdict but "not garbled".
    fn of(text: &str) -> Option<Self> {
        const MIN_LETTERS: usize = 6;
        let mut chars: Vec<char> = Vec::with_capacity(text.len());
        for c in text.chars() {
            match c {
                '\u{FB00}' => chars.extend(['f', 'f']),
                '\u{FB01}' => chars.extend(['f', 'i']),
                '\u{FB02}' => chars.extend(['f', 'l']),
                '\u{FB03}' => chars.extend(['f', 'f', 'i']),
                '\u{FB04}' => chars.extend(['f', 'f', 'l']),
                other => chars.push(other),
            }
        }
        let mut stats = Self {
            letters: 0,
            upper_letters: 0,
            vowel_letters: 0,
            intrusive_symbols: 0,
            glued_letters: 0,
            long_token_letters: 0,
            whitespace_chars: 0,
            total_chars: 0,
        };
        // A maximal alphanumeric run with at least one digit and three
        // letters: digits glued into words ("3FWJTUB", "Table2shows").
        let mut run_letters = 0usize;
        let mut run_digits = 0usize;
        for (index, &c) in chars.iter().enumerate() {
            stats.total_chars += 1;
            if c.is_whitespace() {
                stats.whitespace_chars += 1;
            } else if c.is_alphabetic() {
                stats.letters += 1;
                if c.is_uppercase() {
                    stats.upper_letters += 1;
                }
                let mut lower = c.to_lowercase();
                if let (Some(first), None) = (lower.next(), lower.next()) {
                    if is_vowel_letter(first) {
                        stats.vowel_letters += 1;
                    }
                }
            }
            if c.is_alphanumeric() {
                if c.is_alphabetic() {
                    run_letters += 1;
                } else {
                    run_digits += 1;
                }
                continue;
            }
            flush_run(&mut stats, &mut run_letters, &mut run_digits);
            if c.is_whitespace() || COMMON_PUNCT.contains(&c) {
                continue;
            }
            let near_letter = chars
                .get(index.wrapping_sub(1))
                .is_some_and(|before| before.is_alphabetic())
                || chars
                    .get(index + 1)
                    .is_some_and(|after| after.is_alphabetic());
            if near_letter {
                stats.intrusive_symbols += 1;
            }
        }
        flush_run(&mut stats, &mut run_letters, &mut run_digits);
        // Letters sitting in whitespace-free tokens longer than 24 chars.
        for token in text.split_whitespace() {
            let token_letters = token.chars().filter(|c| c.is_alphabetic()).count();
            if token_letters > 24 {
                stats.long_token_letters += token_letters;
            }
        }
        (stats.letters >= MIN_LETTERS).then_some(stats)
    }
}

/// Books one maximal alphanumeric run into the glue counter and resets it.
fn flush_run(stats: &mut GarbleStats, run_letters: &mut usize, run_digits: &mut usize) {
    if *run_digits > 0 && *run_letters >= 3 {
        stats.glued_letters += *run_letters;
    }
    *run_letters = 0;
    *run_digits = 0;
}

/// Version of the bibliography garble detector. Bumped whenever a rule or a
/// threshold changes, so a stored measurement names the rules that produced
/// it (B2, plan-texto-nativo-parte-b 2.2).
///
/// v2 (detector-old-ocr-noise) widened rule 2 (digits and more separators
/// between letters, replacement-character noise, identifier tokens excluded,
/// 10 % over 10 judged tokens) and added rule 3, punctuation soup (15 % over
/// 20 whitespace tokens). Measured on the stored native rows of the
/// prueba-sync copy: 542 of the 911 Abulafia 1950 pages and 73 pages of other
/// works (24 works) flag, versus v1's 42 and 56. Born-digital false positives
/// are the risk to minimize: a flagged page leaves the regular extraction for
/// GLM-OCR. A case-soup clause ("PrelUlliIl") was measured and dropped: it
/// added 40 Abulafia pages but flagged camelCase code in 28 more works.
///
/// v3 (detector-shredded-text) adds rule 4, shredded text: pages whose
/// words came back shredded into 1-2 char fragments ("J.mport.a- Calen-
/// Impor- ciones") or spaced letters ("u n a t e s i s"), the Abulafia
/// 1950 rich rows v2 kept native. Measured on the stored native rows of
/// the prueba-sync copy: rule 4 flags 835 rows (Abulafia 1,204 PDFium
/// pages read by hand as garbage, plus spaced-letter damage in 3 more
/// works); accepted false positives are TOC dot-leader, math-symbol and
/// number-table pages, which GLM-OCR also reads well.
pub const BIBLIOGRAPHY_DETECTOR_VERSION: u32 = 3;

/// Which of the four bibliography-garble rules flag a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GarbledBibliographyFlags {
    /// Rule 1, glued words: at least half the Latin letters sit in tokens
    /// whose longest Latin-letter run is longer than 24 characters.
    pub glued_words: bool,
    /// Rule 2, old OCR noise: at least 10 % of the judged tokens (4+ Latin
    /// letters, identifier-like tokens excluded) carry noise inside the
    /// word — a U+FFFD, an intrusive digit or punctuation mark between two
    /// letters, or a lowercase-uppercase-lowercase run.
    pub old_ocr_noise: bool,
    /// Rule 3, punctuation soup: at least 15 % of the whitespace tokens are
    /// punctuation without one alphanumeric character — lone quote or tilde
    /// marks and mixed punctuation, the shape of an old typewritten scan
    /// whose OCR layer answers with punctuation soup and few whole words.
    pub punctuation_soup: bool,
    /// Rule 4, shredded text: with 30 or more whitespace tokens, when under
    /// 30 % of them are words (a run of 3+ Latin letters) and at least
    /// 15 % are shreds (2 or fewer chars, not a short word, not all
    /// digits) — the page's words came back shredded into fragments.
    pub shredded_text: bool,
}

/// True when the bibliography detector flags the text as garbled (B2). Used
/// to pick OCR candidates among pages whose native text LOOKS rich: the
/// lopdf page layer of old books glues every word together
/// ("ArrozElcultivodelarroz…"), and old recognizers leave dotted noise in
/// text that is otherwise spaced. Sibling of [`is_garbled_text`] (raw glyph
/// codes), not a replacement: the corpus rules of `is_garbled_text` and
/// [`is_quality_text`] are untouched.
///
/// Two independent rules over the eligible tokens (whitespace split minus
/// URL/DOI/email/domain tokens, punctuation stripped at the edges), plus a
/// third and a fourth over the raw whitespace tokens:
///
/// 1. **Glued words.** Needs 80 Latin letters (ASCII, Latin-1 Supplement,
///    Latin Extended-A/B — so spaceless scripts are never judged). Flags
///    when >= 50 % of those letters lie in tokens whose longest Latin-letter
///    run is longer than 24.
/// 2. **Old OCR noise.** Needs 10 judged tokens (4+ Latin letters, minus
///    identifier-like tokens: URL/DOI/file-name shapes, slashes, colons,
///    two digits). Flags when >= 10 % of them carry noise inside the word:
///    a U+FFFD, a digit or an intrusive `. ~ · " ; , : ! | ^ ` \ { } < >`
///    between two letters, or a lowercase-uppercase-lowercase run. Hyphens
///    and apostrophes never count, the Catalan geminate `l·l` is not noise,
///    and dotted abbreviations (`U.S.`, `U.S.A.`, `e.g.`, `i.e.`) are not
///    noise either.
/// 3. **Punctuation soup.** Needs 20 whitespace tokens (no edge stripping).
///    Flags when >= 15 % of them hold no alphanumeric character and either
///    carry a quote-or-tilde-like mark or mix punctuation.
/// 4. **Shredded text.** Needs 30 whitespace tokens. Flags when under
///    30 % of them are words (a run of 3+ Latin letters) and at least
///    15 % are shreds (2 or fewer chars, not a short function word, not
///    all ASCII digits) — the shape of a page whose words came back
///    shredded into 1-2 char fragments.
///
/// Measured on the 18 984-page prueba-sync copy (abulafia_soup/
/// abulafia_prose-class pages are the v2 target): rules 2+3 at these
/// thresholds flag 582 of the 911 Abulafia 1950 pages and 121 pages of
/// other works (52 works), versus v1's 42 and 56.
pub fn is_garbled_bibliography_text(text: &str) -> bool {
    let flags = garbled_bibliography_flags(text);
    flags.glued_words || flags.old_ocr_noise || flags.punctuation_soup || flags.shredded_text
}

/// The per-rule verdict behind [`is_garbled_bibliography_text`]: the
/// measurement report shows which rule flagged each page.
pub fn garbled_bibliography_flags(text: &str) -> GarbledBibliographyFlags {
    let tokens = eligible_bibliography_tokens(text);
    GarbledBibliographyFlags {
        glued_words: glued_words_flag(&tokens),
        old_ocr_noise: old_ocr_noise_flag(&tokens),
        punctuation_soup: punctuation_soup_flag(text),
        shredded_text: shredded_text_flag(text),
    }
}

/// Rule 1 needs this many Latin letters before it judges a page: below it
/// there is no evidence either way (spaceless scripts never reach it).
const BIBLIOGRAPHY_GLUED_MIN_LETTERS: usize = 80;
/// A Latin-letter run longer than this is a glued word.
const BIBLIOGRAPHY_GLUED_RUN: usize = 24;
/// Rule 2 needs this many judged tokens (4+ Latin letters, identifiers
/// excluded).
const BIBLIOGRAPHY_NOISE_MIN_TOKENS: usize = 10;
/// A token enters rule 2's judgement from this many Latin letters.
const BIBLIOGRAPHY_NOISE_MIN_TOKEN_LETTERS: usize = 4;
/// Rule 3 needs this many whitespace tokens before it judges a page.
const BIBLIOGRAPHY_SOUP_MIN_TOKENS: usize = 20;
/// Rule 4 needs this many whitespace tokens before it judges a page.
const BIBLIOGRAPHY_SHRED_MIN_TOKENS: usize = 30;
/// A token counts as a word for rule 4 from this Latin-letter run.
const BIBLIOGRAPHY_SHRED_WORD_RUN: usize = 3;
/// A shred token has at most this many characters.
const BIBLIOGRAPHY_SHRED_MAX_CHARS: usize = 2;

/// The letters rule 1 counts: ASCII, Latin-1 Supplement and Latin
/// Extended-A/B. `×` (U+00D7) and `÷` (U+00F7) sit inside Latin-1 but are
/// operators, not letters.
fn is_latin_letter(c: char) -> bool {
    c.is_ascii_alphabetic()
        || matches!(
            c,
            '\u{00C0}'..='\u{00D6}' | '\u{00D8}'..='\u{00F6}' | '\u{00F8}'..='\u{00FF}'
        )
        || matches!(c, '\u{0100}'..='\u{024F}')
}

/// Punctuation a producer hangs on token edges; stripped before the token
/// is classified, so "(U.S.A)," and "«riego»." keep their identity.
const BIBLIOGRAPHY_EDGE_PUNCT: &[char] = &[
    '.', ',', ';', ':', '!', '?', '(', ')', '[', ']', '{', '}', '\'', '"', '-', '_', '`', '~', '*',
    '+', '=', '<', '>', '/', '\\', '|', '@', '#', '$', '%', '^', '&', '\u{2018}', '\u{2019}',
    '\u{201C}', '\u{201D}', '\u{00AB}', '\u{00BB}', '\u{2013}', '\u{2014}', '\u{2026}',
];

fn starts_with_ascii_ignore_case(token: &str, prefix: &str) -> bool {
    token.len() >= prefix.len()
        && token.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

/// Whether the token is a URL, DOI, email or domain (with or without a
/// path): those are references, not words, and their long dotted runs must
/// never move either rule. Everything else is classified on the
/// punctuation-stripped token.
fn is_reference_token(token: &str) -> bool {
    if starts_with_ascii_ignore_case(token, "http://")
        || starts_with_ascii_ignore_case(token, "https://")
        || starts_with_ascii_ignore_case(token, "www.")
        || starts_with_ascii_ignore_case(token, "doi:")
    {
        return true;
    }
    if token.as_bytes().contains(&b'@') {
        return true;
    }
    // A DOI registrant prefix: `10.<digits>/…`.
    if starts_with_ascii_ignore_case(token, "10.") {
        let rest = &token[3..];
        if let Some((prefix, _)) = rest.split_once('/') {
            if prefix.len() >= 4 && prefix.bytes().all(|b| b.is_ascii_digit()) {
                return true;
            }
        }
    }
    // A domain, path suffix or not: `something.tld` where the TLD is one
    // of the usual ones or any two letters.
    let host = token.split('/').next().unwrap_or(token);
    if let Some(dot) = host.rfind('.') {
        if dot > 0 && dot + 1 < host.len() {
            let tld = &host[dot + 1..];
            if tld.bytes().all(|b| b.is_ascii_alphabetic()) {
                let tld_lower = tld.to_ascii_lowercase();
                if tld.len() == 2
                    || matches!(
                        tld_lower.as_str(),
                        "com" | "org" | "net" | "edu" | "gov" | "io"
                    )
                {
                    return true;
                }
            }
        }
    }
    false
}

/// The tokens both rules judge: whitespace split, edge punctuation
/// stripped, references dropped.
fn eligible_bibliography_tokens(text: &str) -> Vec<&str> {
    text.split_whitespace()
        .map(|raw| raw.trim_matches(|c: char| BIBLIOGRAPHY_EDGE_PUNCT.contains(&c)))
        .filter(|token| !token.is_empty() && !is_reference_token(token))
        .collect()
}

/// Rule 1, glued words: at least half the Latin letters sit in tokens whose
/// longest Latin-letter run is longer than 24 — the shape of a page layer
/// that never saw a space. Exact integer arithmetic at the 50 % line.
fn glued_words_flag(tokens: &[&str]) -> bool {
    let mut total = 0usize;
    let mut glued = 0usize;
    for token in tokens {
        let letters = token.chars().filter(|c| is_latin_letter(*c)).count();
        total += letters;
        let mut run = 0usize;
        let mut longest = 0usize;
        for c in token.chars() {
            if is_latin_letter(c) {
                run += 1;
                longest = longest.max(run);
            } else {
                run = 0;
            }
        }
        if longest > BIBLIOGRAPHY_GLUED_RUN {
            glued += letters;
        }
    }
    total >= BIBLIOGRAPHY_GLUED_MIN_LETTERS && glued * 2 >= total
}

/// Rule 2, old OCR noise: at least 10 % of the judged tokens carry noise
/// inside the word. Identifier-like tokens are dropped before the judgement
/// — their dots, slashes and digits are structure, not noise (a DOI stamp or
/// an `arXiv:…` line would otherwise read as noise). Exact integer
/// arithmetic at the 10 % line (5 of 50 flags; 4 of 50 does not).
fn old_ocr_noise_flag(tokens: &[&str]) -> bool {
    let mut judged = 0usize;
    let mut noisy = 0usize;
    for token in tokens {
        if token.chars().filter(|c| is_latin_letter(*c)).count()
            < BIBLIOGRAPHY_NOISE_MIN_TOKEN_LETTERS
        {
            continue;
        }
        if is_noise_excluded_identifier(token) {
            continue;
        }
        judged += 1;
        if token_has_old_ocr_noise(token) {
            noisy += 1;
        }
    }
    judged >= BIBLIOGRAPHY_NOISE_MIN_TOKENS && noisy * 100 >= judged * 10
}

/// Whether the token is identifier-like and stays out of rule 2's judgement:
/// a URL, DOI, domain, file name or code. Case-insensitive markers plus the
/// structural punctuation (`/`, `@`, `:`) and two-digit runs cover them.
fn is_noise_excluded_identifier(token: &str) -> bool {
    let lower = token.to_lowercase();
    if ["http", "www", "doi", "arxiv", ".pdf", ".htm"]
        .iter()
        .any(|marker| lower.contains(marker))
    {
        return true;
    }
    if token.contains('@') || token.contains('/') || token.contains(':') {
        return true;
    }
    token.chars().filter(|c| c.is_ascii_digit()).count() >= 2
}

/// The characters rule 2 counts between two Latin letters: the dotted and
/// tilde artifacts of old recognizers plus the punctuation a shifted glyph
/// map glues into words. Hyphens and apostrophes are not in the set at all:
/// real spelling ("state-of-the-art", "l'adquisició") never counts.
const BIBLIOGRAPHY_NOISE_SEPARATORS: &[char] = &[
    '.', '~', '\u{00B7}', '"', ';', ',', ':', '!', '|', '^', '`', '\\', '{', '}', '<', '>',
];

/// Whether the token carries one non-excluded noise occurrence: a U+FFFD, or
/// a digit or [`BIBLIOGRAPHY_NOISE_SEPARATORS`] character between two Latin
/// letters. Mixed case alone never counts: camelCase identifiers in
/// born-digital papers look like it. The separator checks
/// keep today's exclusions: hyphens and apostrophes never count, the Catalan
/// geminate "l·l" ("paral·lel", case-insensitive) is not noise, and dotted
/// abbreviations ("U.S.", "U.S.A.", "N.A.T.O.", "e.g.", "i.e.") are not
/// noise either.
fn token_has_old_ocr_noise(token: &str) -> bool {
    if token.contains('\u{FFFD}') {
        return true;
    }
    let chars: Vec<char> = token.chars().collect();
    for index in 1..chars.len().saturating_sub(1) {
        let sep = chars[index];
        if !(sep.is_ascii_digit() || BIBLIOGRAPHY_NOISE_SEPARATORS.contains(&sep)) {
            continue;
        }
        let before = chars[index - 1];
        let after = chars[index + 1];
        if !(is_latin_letter(before) && is_latin_letter(after)) {
            continue;
        }
        // The Catalan geminate "l·l" ("paral·lel", case-insensitive).
        if sep == '\u{00B7}'
            && before.eq_ignore_ascii_case(&'l')
            && after.eq_ignore_ascii_case(&'l')
        {
            continue;
        }
        // Dotted abbreviations: "U.S.", "U.S.A.", "N.A.T.O." — and the
        // lowercase scholarly pair "e.g." / "i.e." wherever it appears.
        if sep == '.' {
            if before.is_uppercase() && after.is_uppercase() {
                continue;
            }
            if matches!(
                (before.to_ascii_lowercase(), after.to_ascii_lowercase()),
                ('e', 'g') | ('i', 'e')
            ) {
                continue;
            }
        }
        return true;
    }
    false
}

/// The marks rule 3 reads as OCR punctuation soup: quote and tilde-like
/// characters, the replacement character and the inverted/angled quotes.
const BIBLIOGRAPHY_SOUP_MARKS: &[char] = &[
    '~', '\'', '"', '`', '^', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{FFFD}',
    '\u{00A1}', '\u{00BF}', '\u{00AB}', '\u{00BB}',
];

/// Rule 3, punctuation soup: at least 15 % of the raw whitespace tokens are
/// soup. Exact integer arithmetic at the 15 % line (3 of 20 flags; 2 of 20
/// does not).
fn punctuation_soup_flag(text: &str) -> bool {
    let mut tokens = 0usize;
    let mut soup = 0usize;
    for token in text.split_whitespace() {
        tokens += 1;
        if is_punctuation_soup_token(token) {
            soup += 1;
        }
    }
    tokens >= BIBLIOGRAPHY_SOUP_MIN_TOKENS && soup * 100 >= tokens * 15
}

/// A soup token: not one alphanumeric character, and either a quote-or-tilde
/// mark or punctuation mixing (2+ distinct characters). A lone paren,
/// comma, equals sign, dot leader, ellipsis of dots or hyphen run carries no
/// mark and only one distinct character — spacing, never soup.
fn is_punctuation_soup_token(token: &str) -> bool {
    if token.chars().any(char::is_alphanumeric) {
        return false;
    }
    if token.chars().any(|c| BIBLIOGRAPHY_SOUP_MARKS.contains(&c)) {
        return true;
    }
    let mut chars = token.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    chars.any(|c| c != first)
}

/// The short function words rule 4 never counts as shreds: the 1-2 char
/// words of the languages in the corpus (es/en/fr/de/pt), matched
/// case-insensitively.
const BIBLIOGRAPHY_SHRED_SHORT_WORDS: &[&str] = &[
    // Spanish
    "a", "e", "y", "o", "u", "de", "la", "el", "en", "al", "del", "los", "las", "un", "una", "su",
    "se", "lo", "le", "les", "me", "te", "no", "si", "ni", "que", // English
    "the", "and", "for", "are", "was", "its", "his", "her", "she", "not", "but", "with", "from",
    // French
    "les", "des", "une", "est", "aux", "par", "sur", "dans", // German
    "der", "die", "das", "und", "von", "mit", // Portuguese
    "que", "uma", "para", "com",
];

/// Rule 4, shredded text: at least 30 whitespace tokens, under 30 % words
/// and at least 15 % shreds — the shape of a page whose words came back
/// shredded into 1-2 char fragments ("J.mport.a- Calen- Impor- ciones")
/// or spaced letters ("u n a t e s i s"). Exact integer arithmetic at
/// both lines (the word line is strict: exactly 30 % does not flag).
fn shredded_text_flag(text: &str) -> bool {
    let mut tokens = 0usize;
    let mut words = 0usize;
    let mut shreds = 0usize;
    for token in text.split_whitespace() {
        tokens += 1;
        if is_shredded_word_token(token) {
            words += 1;
        }
        if is_shred_token(token) {
            shreds += 1;
        }
    }
    tokens >= BIBLIOGRAPHY_SHRED_MIN_TOKENS
        && words * 100 < tokens * 30
        && shreds * 100 >= tokens * 15
}

/// A word token for rule 4: it contains a run of 3 or more Latin letters.
fn is_shredded_word_token(token: &str) -> bool {
    let mut run = 0usize;
    for c in token.chars() {
        if is_latin_letter(c) {
            run += 1;
            if run >= BIBLIOGRAPHY_SHRED_WORD_RUN {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}

/// A shred token for rule 4: 2 or fewer chars, not a short function word
/// and not an all-digit number. The digit exclusion keeps number tables
/// quiet; the short-word list keeps prose function words out.
fn is_shred_token(token: &str) -> bool {
    token.chars().count() <= BIBLIOGRAPHY_SHRED_MAX_CHARS
        && !token.chars().all(|c| c.is_ascii_digit())
        && !BIBLIOGRAPHY_SHRED_SHORT_WORDS
            .iter()
            .any(|word| token.eq_ignore_ascii_case(word))
}

/// Build a conservative per-page profile for a PDF, synchronously.
///
/// Pro has no Pdfium render actor (unlike Lite); this binds the engine via the
/// same `get_pdfium()` path as `pdf_page_count`/`render_pdf_page_to_image`, then
/// delegates the per-page profiling to `pdf_probe::profile_pdf_with_engine`.
/// Pdfium work is blocking — call from a blocking-safe context.
pub(super) fn profile_pdf_sync(bytes: &[u8]) -> Result<super::pdf_probe::DocumentProfile, String> {
    let pdfium = get_pdfium()?;
    super::pdf_probe::profile_pdf_with_engine(&pdfium, bytes)
}

/// Get the number of pages in a PDF document.
///
/// Used by OCR and editing pipelines to validate page structure.
pub fn pdf_page_count(bytes: &[u8]) -> Result<usize, String> {
    let document = load_lopdf_document(bytes, "page count")?;
    Ok(document.get_pages().len())
}

/// The sentence a user reads when a PDF cannot be opened because it is locked.
///
/// It names the cause and the way out. The message it replaced — a complaint
/// about a document without pages — sent people looking at the file for damage
/// that was not there.
/// Shared with the bibliography extractor so locked files name the lock
/// and the way out in both pipelines.
pub const ENCRYPTED_PDF_MESSAGE: &str =
    "El PDF está protegido con contraseña y no se puede leer. Quitale la protección y volvé a importarlo.";

/// True when the document opened but stayed locked.
///
/// An encrypted PDF parses fine: the structure is readable, the object streams
/// are not. `get_pages()` then comes back empty and every caller downstream
/// blames the file for having no pages. Asking the document whether it is still
/// encrypted separates "locked" from "genuinely empty", which are different
/// problems with different answers.
fn is_locked(document: &lopdf::Document) -> bool {
    document.is_encrypted() && document.get_pages().is_empty()
}

fn load_lopdf_document(bytes: &[u8], operation: &str) -> Result<lopdf::Document, String> {
    match lopdf::Document::load_mem(bytes) {
        Ok(document) if is_locked(&document) => Err(ENCRYPTED_PDF_MESSAGE.to_string()),
        Ok(document) => Ok(document),
        // Matched by text because the library reports it as a plain message.
        // That is fragile on purpose-built strings: upgrading lopdf renamed this
        // exact failure from "invalid start value in Prev field" to "failed
        // parsing cross reference table", and the repair silently stopped
        // running. Both spellings are accepted so an upgrade cannot quietly
        // disable the recovery again.
        Err(error)
            if {
                let text = error.to_string();
                text.contains("invalid start value in Prev field")
                    || text.contains("failed parsing cross reference table")
            } =>
        {
            let repaired = neutralize_invalid_latest_prev(bytes)
                .ok_or_else(|| format!("Failed to load PDF for {operation}: {error}"))?;
            let document = lopdf::Document::load_mem(&repaired).map_err(|retry_error| {
                format!(
                    "Failed to load PDF for {operation} after ignoring invalid Prev pointer: {retry_error}"
                )
            })?;
            if is_locked(&document) {
                return Err(ENCRYPTED_PDF_MESSAGE.to_string());
            }
            Ok(document)
        }
        Err(error) => Err(format!("Failed to load PDF for {operation}: {error}")),
    }
}

fn neutralize_invalid_latest_prev(bytes: &[u8]) -> Option<Vec<u8>> {
    let startxref = bytes
        .windows(b"startxref".len())
        .rposition(|window| window == b"startxref")?;
    let xref_offset = std::str::from_utf8(&bytes[startxref + b"startxref".len()..])
        .ok()?
        .split_whitespace()
        .next()?
        .parse::<usize>()
        .ok()?;
    if xref_offset >= startxref {
        return None;
    }

    let latest_xref = &bytes[xref_offset..startxref];
    let prev_offset = latest_xref
        .windows(b"/Prev".len())
        .rposition(|window| window == b"/Prev")?;
    let value_start = prev_offset
        + b"/Prev".len()
        + latest_xref[prev_offset + b"/Prev".len()..]
            .iter()
            .take_while(|byte| byte.is_ascii_whitespace())
            .count();
    let value_len = latest_xref[value_start..]
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if value_len == 0 {
        return None;
    }

    let token_start = xref_offset + prev_offset;
    let token_end = xref_offset + value_start + value_len;
    let mut repaired = bytes.to_vec();
    repaired[token_start..token_end].fill(b' ');
    Some(repaired)
}

/// Split a PDF into one single-page PDF per page, preserving the original page
/// content without rasterizing or recompressing it.
///
/// Each returned tuple is `(page_number, pdf_bytes)` with 1-based page numbers.
/// The import flow uses this to decompose a multi-page PDF into one PDF asset
/// per page (each sent directly to GLM-OCR as a PDF), keeping the original
/// document as the parent asset. Parsing and serialization are pure Rust but
/// still blocking, so call this from a blocking-safe context.
pub fn split_pdf_to_single_page_bytes(bytes: &[u8]) -> Result<Vec<(u32, Vec<u8>)>, String> {
    let source = load_lopdf_document(bytes, "splitting")?;
    let page_numbers = source.get_pages().keys().copied().collect::<Vec<_>>();
    if page_numbers.is_empty() {
        return Err("Cannot split a PDF without pages".to_string());
    }

    let page_ids = source.get_pages();
    let mut pages = Vec::with_capacity(page_numbers.len());
    for (index, page_number) in page_numbers.iter().copied().enumerate() {
        let page_id = *page_ids
            .get(&page_number)
            .ok_or_else(|| format!("Missing page {page_number} while splitting"))?;

        let pdf_bytes = serialize_single_page(&source, page_id, index as u32 + 1)?;
        pages.push((index as u32 + 1, pdf_bytes));
    }

    Ok(pages)
}

/// Serializes one page of an already-loaded document, shared by the in-memory
/// and streaming splits so both produce identical bytes.
fn serialize_single_page(
    source: &lopdf::Document,
    page_id: ObjectId,
    display_number: u32,
) -> Result<Vec<u8>, String> {
    let mut single = extract_single_page(source, page_id)
        .map_err(|e| format!("Failed to extract page {display_number}: {e}"))?;

    let mut pdf_bytes = Vec::new();
    single
        .save_to(&mut pdf_bytes)
        .map_err(|e| format!("Failed to save single-page PDF for page {display_number}: {e}"))?;
    Ok(pdf_bytes)
}

/// Bounds for [`split_pdf_to_files`]: the total bytes it may write and how
/// long it may run. Both stop the split before the disk fills or the import
/// hangs on a pathological file.
pub struct SplitLimits {
    pub max_output_bytes: u64,
    pub max_duration: std::time::Duration,
}

/// Removes only the files this call wrote; a pre-existing file stays.
fn remove_split_files(written: &[(u32, PathBuf)]) {
    for (_, path) in written {
        let _ = std::fs::remove_file(path);
    }
}

/// Splits a PDF straight to `out_dir/{prefix}_page_{n}.pdf`, one page at a time.
///
/// Each page is extracted, measured against the running total BEFORE writing,
/// and flushed to disk immediately, so memory stays at one page instead of the
/// whole document. When a limit trips — or any page fails — the files this
/// call wrote are removed and the error is returned.
pub fn split_pdf_to_files(
    bytes: &[u8],
    out_dir: &Path,
    filename_prefix: &str,
    limits: &SplitLimits,
) -> Result<Vec<(u32, PathBuf)>, String> {
    let source = load_lopdf_document(bytes, "splitting")?;
    let page_numbers = source.get_pages().keys().copied().collect::<Vec<_>>();
    if page_numbers.is_empty() {
        return Err("Cannot split a PDF without pages".to_string());
    }

    let page_ids = source.get_pages();
    let started = std::time::Instant::now();
    let mut written: Vec<(u32, PathBuf)> = Vec::with_capacity(page_numbers.len());
    let mut running_total: u64 = 0;
    for (index, page_number) in page_numbers.iter().copied().enumerate() {
        // Checked between pages: a hung file aborts instead of blocking import.
        if started.elapsed() >= limits.max_duration {
            let budget = limits.max_duration.as_secs();
            remove_split_files(&written);
            return Err(format!(
                "PDF demasiado grande para dividir: split exceeded the time budget of {budget}s"
            ));
        }
        let page_id = *page_ids
            .get(&page_number)
            .ok_or_else(|| format!("Missing page {page_number} while splitting"))
            .inspect_err(|_| remove_split_files(&written))?;

        let pdf_bytes = serialize_single_page(&source, page_id, index as u32 + 1)
            .inspect_err(|_| remove_split_files(&written))?;
        // Accounted before writing: the exceeding page never touches the disk.
        if running_total.saturating_add(pdf_bytes.len() as u64) > limits.max_output_bytes {
            remove_split_files(&written);
            return Err(format!(
                "PDF demasiado grande para dividir: page {} would exceed the split budget of {} bytes",
                index as u32 + 1,
                limits.max_output_bytes
            ));
        }

        let page_number_out = index as u32 + 1;
        let file_path = out_dir.join(format!("{filename_prefix}_page_{page_number_out}.pdf"));
        if let Err(error) = std::fs::write(&file_path, &pdf_bytes) {
            remove_split_files(&written);
            return Err(format!(
                "Failed to write single-page PDF for page {page_number_out}: {error}"
            ));
        }
        running_total = running_total.saturating_add(pdf_bytes.len() as u64);
        written.push((page_number_out, file_path));
    }

    Ok(written)
}

/// GLM-OCR fallback for a single oversized scanned page.
///
/// A controlled A/B showed the same scanned content rejected as HTTP 400
/// business code 1214 at 3488x4960pt and accepted at the proportional
/// 436x620pt size (577 characters back). The provider never named a page-size
/// limit, so the guards below are heuristics, not provider limits: only a
/// single page whose longest side exceeds 1440pt is touched, and it is
/// normalized so its longest side becomes 620pt.
///
/// Narrow support on purpose: a directly-described scanned page (a direct
/// `MediaBox` array on the page, an optional direct `CropBox`, no
/// `ArtBox`/`BleedBox`/`TrimBox`, no `Rotate`, no unusual `UserUnit`).
/// Anything else returns `None` — the caller keeps the original bytes and
/// its existing error path.
///
/// Annotations are dropped from this retry-only copy (never the stored file):
/// popups and markup appearances are not page text, and their page-space
/// `Rect`s would move off-register under the content-matrix wrapper below.
/// Their objects and appearance streams are deleted so the retry stays minimal.
///
/// The visual content is preserved by geometry alone: `MediaBox` (and
/// `CropBox` when present) are scaled by the same factor as a `q s 0 0 s 0 0
/// cm` ... `Q` wrapper placed around the EXISTING content streams. Two new
/// streams hold the wrapper so the original streams — and every image
/// `XObject` they paint — stay byte-identical: no recompression, no text
/// removal, coordinate proportions unchanged.
///
/// Pure and isolated: bytes in, bytes out, no I/O, no network, no telemetry.
pub(super) fn scaled_glm_page(bytes: &[u8]) -> Option<Vec<u8>> {
    const LARGE_LONGEST_SIDE_PT: f64 = 1440.0;
    const SCALED_LONGEST_SIDE_PT: f64 = 620.0;

    let mut document = Document::load_mem(bytes).ok()?;
    let pages = document.get_pages();
    if pages.len() != 1 {
        return None;
    }
    let page_id = *pages.values().next()?;
    let page = document.get_dictionary(page_id).ok()?.clone();

    // Drop annotations from this retry-only copy: popups and markup
    // appearances are not page text, and their page-space `Rect`s would move
    // off-register under the content-matrix wrapper below. The stored file
    // and the first (original) request are untouched — only these in-memory
    // retry bytes lose `/Annots`. Their objects are deleted below so the
    // retry stays minimal.
    let annots_value = document.get_dictionary_mut(page_id).ok()?.remove(b"Annots");

    // `Rotate` and `UserUnit` are inheritable: walk the page tree. Any
    // rotation would compose with the wrapper matrix, and any unit other
    // than 1.0 would compose with the box scaling, so both fall outside the
    // narrow support.
    {
        let mut current = page_id;
        for _ in 0..32 {
            let dictionary = document.get_dictionary(current).ok()?;
            if let Ok(rotate) = dictionary.get(b"Rotate") {
                match rotate {
                    Object::Integer(0) => {}
                    _ => return None,
                }
            }
            if let Ok(unit) = dictionary.get(b"UserUnit") {
                let standard = match unit {
                    Object::Integer(value) => *value == 1,
                    Object::Real(value) => (*value - 1.0).abs() < f64::from(f32::EPSILON),
                    _ => false,
                };
                if !standard {
                    return None;
                }
            }
            match dictionary.get(b"Parent").and_then(Object::as_reference) {
                Ok(parent) if parent != current => current = parent,
                _ => break,
            }
        }
    }

    // Boxes this fallback does not model stay a refusal.
    for key in [
        b"ArtBox".as_slice(),
        b"BleedBox".as_slice(),
        b"TrimBox".as_slice(),
    ] {
        if page.has(key) {
            return None;
        }
    }

    // Direct page geometry only: the boxes must sit on the page itself as
    // four-number arrays. An inherited box lives on an ancestor the wrapper
    // does not touch, so scaling the page alone would misrepresent it.
    let media_objects = match page.get(b"MediaBox") {
        Ok(Object::Array(items)) => items.clone(),
        _ => return None,
    };
    let media = pdf_rect_numbers(&media_objects)?;
    let crop = match page.get(b"CropBox") {
        Err(_) => None,
        Ok(Object::Array(items)) => Some(pdf_rect_numbers(&items.clone())?),
        Ok(_) => return None,
    };
    if crop.is_none() {
        let mut ancestor = page.get(b"Parent").and_then(Object::as_reference).ok();
        for _ in 0..32 {
            let parent_id = match ancestor {
                Some(id) => id,
                None => break,
            };
            let dictionary = document.get_dictionary(parent_id).ok()?;
            for key in [
                b"CropBox".as_slice(),
                b"ArtBox".as_slice(),
                b"BleedBox".as_slice(),
                b"TrimBox".as_slice(),
            ] {
                if dictionary.has(key) {
                    return None;
                }
            }
            ancestor = dictionary
                .get(b"Parent")
                .and_then(Object::as_reference)
                .ok();
        }
    }

    let (width, height) = pdf_rect_size(media)?;
    let longest = width.max(height);
    if longest.is_nan() || longest <= LARGE_LONGEST_SIDE_PT {
        return None;
    }
    let scale = SCALED_LONGEST_SIDE_PT / longest;
    if !scale.is_finite() || scale <= 0.0 || scale >= 1.0 {
        return None;
    }

    // The wrapped streams: every `Contents` entry must be an indirect
    // reference to a stream, so the wrapper can surround them without
    // decoding or rewriting a single original byte.
    let content_ids: Vec<ObjectId> = match page.get(b"Contents") {
        Ok(Object::Reference(id)) => vec![*id],
        Ok(Object::Array(items)) => {
            if items.is_empty() {
                return None;
            }
            let mut ids = Vec::with_capacity(items.len());
            for item in items {
                ids.push(item.as_reference().ok()?);
            }
            ids
        }
        _ => return None,
    };
    for id in &content_ids {
        document.get_object(*id).and_then(Object::as_stream).ok()?;
    }

    // Delete the dropped annotation subtree: anything reachable only from
    // `/Annots` (annotation dictionaries, `/AP` appearance streams) leaves
    // with it. Objects still reachable from the page (shared resources, the
    // page itself via `/P`) stay.
    if let Some(annots_object) = annots_value {
        let annot_ids = collect_referenced_ids(&document, vec![annots_object]);
        if !annot_ids.is_empty() {
            if let Ok(root) = document.trailer.get(b"Root").cloned() {
                let live = collect_referenced_ids(&document, vec![root]);
                for id in annot_ids {
                    if !live.contains(&id) {
                        document.objects.remove(&id);
                    }
                }
            }
        }
    }

    let prefix = format!("q {scale} 0 0 {scale} 0 0 cm\n");
    let prefix_id = document.add_object(Object::Stream(lopdf::Stream::new(
        dictionary! {},
        prefix.into_bytes(),
    )));
    let suffix_id = document.add_object(Object::Stream(lopdf::Stream::new(
        dictionary! {},
        b"\nQ\n".to_vec(),
    )));
    let mut contents = Vec::with_capacity(content_ids.len() + 2);
    contents.push(Object::Reference(prefix_id));
    contents.extend(content_ids.into_iter().map(Object::Reference));
    contents.push(Object::Reference(suffix_id));

    if let Ok(dictionary) = document.get_dictionary_mut(page_id) {
        dictionary.set("Contents", Object::Array(contents));
        dictionary.set("MediaBox", scaled_rect_object(media, scale));
        if let Some(crop_rect) = crop {
            dictionary.set("CropBox", scaled_rect_object(crop_rect, scale));
        }
    } else {
        return None;
    }

    let mut scaled = Vec::new();
    document.save_to(&mut scaled).ok()?;
    Some(scaled)
}

/// Every indirect object transitively reachable from `roots`.
///
/// Follows `Reference`s through arrays, dictionaries and stream dictionaries
/// (never stream content). Cycles — a Popup's `/Parent` naming its Ink while
/// the Ink is also listed in `/Annots` — stop at the first visit.
fn collect_referenced_ids(document: &Document, roots: Vec<Object>) -> BTreeSet<ObjectId> {
    let mut seen = BTreeSet::new();
    let mut stack = roots;
    while let Some(object) = stack.pop() {
        match object {
            Object::Reference(id) => {
                if !seen.insert(id) {
                    continue;
                }
                if let Ok(target) = document.get_object(id) {
                    stack.push(target.clone());
                }
            }
            Object::Array(items) => stack.extend(items),
            Object::Dictionary(dictionary) => {
                stack.extend(dictionary.iter().map(|(_, object)| object.clone()));
            }
            Object::Stream(stream) => {
                stack.extend(stream.dict.iter().map(|(_, object)| object.clone()));
            }
            _ => {}
        }
    }
    seen
}

/// Four finite numbers of a direct box array, or `None` for any other shape.
fn pdf_rect_numbers(objects: &[Object]) -> Option<[f64; 4]> {
    if objects.len() != 4 {
        return None;
    }
    let mut rect = [0.0; 4];
    for (index, object) in objects.iter().enumerate() {
        rect[index] = match object {
            Object::Integer(value) => *value as f64,
            Object::Real(value) => *value,
            _ => return None,
        };
        if !rect[index].is_finite() {
            return None;
        }
    }
    Some(rect)
}

/// Positive `(width, height)` of a `[x0 y0 x1 y1]` rect, or `None` when the
/// rect is empty or inverted.
fn pdf_rect_size(rect: [f64; 4]) -> Option<(f64, f64)> {
    let width = rect[2] - rect[0];
    let height = rect[3] - rect[1];
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return None;
    }
    Some((width, height))
}

/// A box array scaled by `scale`, keeping integer-valued coordinates as
/// integers so the reported 3488x4960pt page normalizes to exactly 436x620pt.
fn scaled_rect_object(rect: [f64; 4], scale: f64) -> Object {
    Object::Array(
        rect.iter()
            .map(|value| {
                let scaled = *value * scale;
                if (scaled - scaled.round()).abs() < 1e-6 {
                    Object::Integer(scaled.round() as i64)
                } else {
                    Object::from(scaled as f32)
                }
            })
            .collect(),
    )
}

/// Attributes a page inherits from the page tree when it does not carry its own.
///
/// The extracted page loses its ancestors, so whatever it was inheriting has to
/// travel with it or the page renders wrong — a missing `MediaBox` alone changes
/// the page size.
const INHERITABLE_PAGE_KEYS: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

/// Builds a one-page document holding only what that page actually references.
///
/// The previous approach cloned the whole document once per page and then pruned
/// and renumbered every object in it, so the work grew with pages × objects: a
/// 518-page archival scan pinned a core for minutes. Copying only the reachable
/// subtree makes each page cost what that page weighs.
fn extract_single_page(source: &lopdf::Document, page_id: ObjectId) -> Result<Document, String> {
    let mut page_dict = source
        .get_dictionary(page_id)
        .map_err(|e| format!("page dictionary: {e}"))?
        .clone();

    // Resolve inheritance BEFORE dropping the parent chain, then cut it: with
    // `/Parent` still in place the traversal below would climb back into the
    // page tree and drag every sibling page along — which is the very cost this
    // function exists to avoid.
    for key in INHERITABLE_PAGE_KEYS {
        if !page_dict.has(key) {
            if let Some(value) = inherited_page_attribute(source, page_id, key) {
                page_dict.set(key.to_vec(), value);
            }
        }
    }
    page_dict.remove(b"Parent");

    let mut target = Document::with_version(source.version.clone());
    let mut copied = BTreeSet::new();
    copy_referenced_objects(source, &mut target, page_id, &page_dict, &mut copied)?;
    // Copied objects keep their source ids, but `add_object` numbers new ones
    // from `max_id`, which is still 0. Without this the page, page tree and
    // catalog below take ids 1-3 and overwrite whatever was copied there —
    // often a content stream, which leaves that page blank.
    target.max_id = copied.last().map_or(0, |(id, _)| *id);

    let new_page_id = target.add_object(Object::Dictionary(page_dict));
    let pages_id = target.add_object(dictionary! {
        "Type" => "Pages",
        "Count" => 1_i64,
        "Kids" => vec![new_page_id.into()],
    });
    // The page must point back at the tree it now belongs to.
    if let Ok(dictionary) = target.get_dictionary_mut(new_page_id) {
        dictionary.set("Parent", pages_id);
    }
    // Annotations name their page through `/P`: in the source that is the
    // original page object, deliberately left behind with the page tree, so
    // every such reference would dangle. Point them at the new page instead.
    repoint_annotation_page_refs(&mut target, new_page_id);
    let catalog_id = target.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    target.trailer.set("Root", catalog_id);

    Ok(target)
}

/// Walks up `/Parent` looking for an attribute the page did not define itself.
fn inherited_page_attribute(
    source: &lopdf::Document,
    page_id: ObjectId,
    key: &[u8],
) -> Option<Object> {
    let mut current = page_id;
    // Bounded so a malformed file with a cyclic parent chain cannot spin here.
    for _ in 0..32 {
        let dictionary = source.get_dictionary(current).ok()?;
        if let Ok(value) = dictionary.get(key) {
            return Some(value.clone());
        }
        current = match dictionary.get(b"Parent").and_then(Object::as_reference) {
            Ok(parent) => parent,
            Err(_) => return None,
        };
    }
    None
}

/// Whether the dictionary itself is a page-tree node (`/Type /Page` or
/// `/Type /Pages`), inline or referenced. Following one climbs back into the
/// tree the extracted page was cut from.
fn is_page_tree_dictionary(dictionary: &Dictionary) -> bool {
    matches!(
        dictionary.get(b"Type").ok(),
        Some(Object::Name(name)) if name.as_slice() == b"Page" || name.as_slice() == b"Pages"
    )
}

/// Whether following this reference would climb back into the page tree: the
/// extracted page itself (annotations name it through `/P`) or a page-tree
/// node (`/Type /Page` or `/Type /Pages`, reached through an annotation's
/// `/P` and its `/Parent`). Copying either drags every sibling page — with
/// its images — into the "single" page, which is the bloat this split exists
/// to avoid. The page's own content is seeded from its dictionary, and
/// annotation `/P` entries are re-pointed at the new page afterwards, so
/// nothing the single page needs is lost.
fn is_page_tree_object(object: &Object, id: ObjectId, page_id: ObjectId) -> bool {
    if id == page_id {
        // The extracted page itself, named back through annotation `/P`
        // entries: it travels as the new page object, never as a copy.
        return true;
    }
    match object {
        Object::Dictionary(dictionary) => is_page_tree_dictionary(dictionary),
        Object::Stream(stream) => is_page_tree_dictionary(&stream.dict),
        _ => false,
    }
}

/// Re-points annotation `/P` entries left dangling by the page-tree skip at
/// the page this extraction built. An annotation's `/P` names the page it
/// belongs to — in the source that is the original page object, deliberately
/// not copied — so point every such reference at the new page instead of
/// leaving a dangling one behind. Anything already pointing inside the new
/// document (a Popup's `/Parent` pointing at its Ink, appearances, XObjects)
/// is untouched.
fn repoint_annotation_page_refs(target: &mut Document, new_page_id: ObjectId) {
    let dangling: Vec<ObjectId> = target
        .objects
        .iter()
        .filter_map(|(id, object)| {
            let dictionary = match object {
                Object::Dictionary(dictionary) => dictionary,
                Object::Stream(stream) => &stream.dict,
                _ => return None,
            };
            match dictionary.get(b"P") {
                Ok(Object::Reference(target_id)) if !target.objects.contains_key(target_id) => {
                    Some(*id)
                }
                _ => None,
            }
        })
        .collect();
    for id in dangling {
        if let Ok(dictionary) = target.get_dictionary_mut(id) {
            dictionary.set("P", Object::Reference(new_page_id));
        } else if let Ok(stream) = target.get_object_mut(id).and_then(Object::as_stream_mut) {
            stream.dict.set("P", Object::Reference(new_page_id));
        }
    }
}

/// Copies every object the value transitively references, preserving object ids.
///
/// Ids are kept as they are in the source so the references inside the copied
/// objects stay valid without a renumbering pass. Page-tree objects are never
/// followed: see [`is_page_tree_object`].
fn copy_referenced_objects(
    source: &lopdf::Document,
    target: &mut Document,
    page_id: ObjectId,
    value: &Dictionary,
    copied: &mut BTreeSet<ObjectId>,
) -> Result<(), String> {
    let mut pending: Vec<Object> = value.iter().map(|(_, object)| object.clone()).collect();

    while let Some(object) = pending.pop() {
        match object {
            Object::Reference(id) => {
                if copied.contains(&id) {
                    continue;
                }
                let referenced = match source.get_object(id) {
                    Ok(referenced) => referenced.clone(),
                    // A dangling reference is the source's problem, not a reason
                    // to fail the whole split: the page still renders without it.
                    Err(_) => continue,
                };
                if is_page_tree_object(&referenced, id, page_id) {
                    continue;
                }
                copied.insert(id);
                pending.push(referenced.clone());
                target.objects.insert(id, referenced);
            }
            Object::Array(items) => pending.extend(items),
            Object::Dictionary(dictionary) => {
                // A page-tree node inlined instead of referenced (never
                // emitted, but legal enough to guard): its values lead back
                // into the tree the same way `/P` does.
                if is_page_tree_dictionary(&dictionary) {
                    continue;
                }
                pending.extend(dictionary.iter().map(|(_, object)| object.clone()))
            }
            Object::Stream(stream) => {
                if is_page_tree_dictionary(&stream.dict) {
                    continue;
                }
                pending.extend(stream.dict.iter().map(|(_, object)| object.clone()))
            }
            _ => {}
        }
    }

    Ok(())
}

fn normalized_crop_bounds(
    image_width: u32,
    image_height: u32,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(u32, u32, u32, u32), String> {
    if image_width == 0 || image_height == 0 {
        return Err("Cannot crop an empty PDF page".to_string());
    }
    if ![x, y, width, height].iter().all(|value| value.is_finite()) {
        return Err("PDF crop coordinates must be finite".to_string());
    }
    const NORMALIZED_EPSILON: f64 = 1e-9;
    if x < 0.0
        || y < 0.0
        || width <= 0.0
        || height <= 0.0
        || x + width > 1.0 + NORMALIZED_EPSILON
        || y + height > 1.0 + NORMALIZED_EPSILON
    {
        return Err("PDF crop coordinates must define a non-empty normalized region".to_string());
    }

    let left = (x * f64::from(image_width)).floor() as u32;
    let top = (y * f64::from(image_height)).floor() as u32;
    let right = ((x + width) * f64::from(image_width)).ceil() as u32;
    let bottom = ((y + height) * f64::from(image_height)).ceil() as u32;
    let crop_width = right.min(image_width).saturating_sub(left);
    let crop_height = bottom.min(image_height).saturating_sub(top);

    if crop_width == 0 || crop_height == 0 {
        return Err("PDF crop region is smaller than one rendered pixel".to_string());
    }

    Ok((left, top, crop_width, crop_height))
}

#[derive(Clone, Copy, Debug)]
pub struct NormalizedPdfRegion {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub enum PdfPageEdit {
    Crop(NormalizedPdfRegion),
    Erase(NormalizedPdfRegion),
    Rotate,
}

fn rotate_pdf_edit_image(image: DynamicImage, degrees: f32) -> Result<RgbaImage, String> {
    if !degrees.is_finite() {
        return Err("PDF rotation degrees must be finite".to_string());
    }

    let normalized = degrees.rem_euclid(360.0);
    if normalized.abs() < f32::EPSILON || (360.0 - normalized).abs() < f32::EPSILON {
        return Ok(image.to_rgba8());
    }
    if (normalized - 90.0).abs() < f32::EPSILON {
        return Ok(image.rotate90().to_rgba8());
    }
    if (normalized - 180.0).abs() < f32::EPSILON {
        return Ok(image.rotate180().to_rgba8());
    }
    if (normalized - 270.0).abs() < f32::EPSILON {
        return Ok(image.rotate270().to_rgba8());
    }

    let source = image.to_rgba8();
    let (source_width, source_height) = source.dimensions();
    let radians = degrees.to_radians();
    let sin = radians.sin().abs();
    let cos = radians.cos().abs();
    let expanded_width = ((source_width as f32 * cos) + (source_height as f32 * sin)).ceil() as u32;
    let expanded_height =
        ((source_width as f32 * sin) + (source_height as f32 * cos)).ceil() as u32;
    let background = Rgba([255, 255, 255, 255]);
    let mut canvas =
        RgbaImage::from_pixel(expanded_width.max(1), expanded_height.max(1), background);
    let offset_x = i64::from((canvas.width() - source_width) / 2);
    let offset_y = i64::from((canvas.height() - source_height) / 2);
    image::imageops::overlay(&mut canvas, &source, offset_x, offset_y);

    Ok(rotate_about_center(
        &canvas,
        radians,
        Interpolation::Bilinear,
        Border::Constant(background),
    ))
}

pub fn rotate_pdf_page_quarter_turns_to_bytes(
    bytes: &[u8],
    page_index: usize,
    degrees: i32,
) -> Result<Vec<u8>, String> {
    let mut document = load_lopdf_document(bytes, "rotating")?;
    let pages = document.get_pages();
    let page_id = pages.values().nth(page_index).copied().ok_or_else(|| {
        format!(
            "Page index {page_index} out of bounds (PDF has {} pages)",
            pages.len()
        )
    })?;
    let mut current_id = page_id;
    let mut visited = std::collections::HashSet::new();
    let current_rotation = loop {
        if !visited.insert(current_id) {
            break 0;
        }
        let dictionary = document
            .get_dictionary(current_id)
            .map_err(|error| format!("Failed to resolve PDF page rotation: {error}"))?;
        if let Ok(rotation) = dictionary.get(b"Rotate").and_then(lopdf::Object::as_i64) {
            break rotation;
        }
        match dictionary
            .get(b"Parent")
            .and_then(lopdf::Object::as_reference)
        {
            Ok(parent_id) if parent_id != current_id => current_id = parent_id,
            _ => break 0,
        }
    };
    let page = document
        .get_object_mut(page_id)
        .map_err(|error| format!("Failed to load PDF page for rotation: {error}"))?
        .as_dict_mut()
        .map_err(|error| format!("Failed to access PDF page dictionary: {error}"))?;
    page.set(
        "Rotate",
        lopdf::Object::Integer((current_rotation + i64::from(degrees)).rem_euclid(360)),
    );

    let mut output = Vec::new();
    document
        .save_to(&mut output)
        .map_err(|error| format!("Failed to save rotated PDF: {error}"))?;
    Ok(output)
}

fn erase_pdf_image_region(
    image: &mut RgbaImage,
    region: NormalizedPdfRegion,
) -> Result<(), String> {
    let (left, top, width, height) = normalized_crop_bounds(
        image.width(),
        image.height(),
        region.x,
        region.y,
        region.width,
        region.height,
    )?;
    for row in top..top + height {
        for column in left..left + width {
            image.put_pixel(column, row, Rgba([255, 255, 255, 255]));
        }
    }
    Ok(())
}

fn apply_pdf_page_edit(
    rendered: DynamicImage,
    rotation_degrees: f32,
    existing_crop: Option<NormalizedPdfRegion>,
    existing_erasures: &[NormalizedPdfRegion],
    edit: PdfPageEdit,
) -> Result<RgbaImage, String> {
    let mut source = rendered.to_rgba8();
    for erasure in existing_erasures {
        erase_pdf_image_region(&mut source, *erasure)?;
    }

    if let Some(region) = existing_crop {
        let (left, top, width, height) = normalized_crop_bounds(
            source.width(),
            source.height(),
            region.x,
            region.y,
            region.width,
            region.height,
        )?;
        source = image::imageops::crop_imm(&source, left, top, width, height).to_image();
    }

    let mut edited = rotate_pdf_edit_image(DynamicImage::ImageRgba8(source), rotation_degrees)?;
    if let PdfPageEdit::Erase(region) = edit {
        erase_pdf_image_region(&mut edited, region)?;
    }
    if let PdfPageEdit::Crop(region) = edit {
        let (left, top, width, height) = normalized_crop_bounds(
            edited.width(),
            edited.height(),
            region.x,
            region.y,
            region.width,
            region.height,
        )?;
        edited = image::imageops::crop_imm(&edited, left, top, width, height).to_image();
    }

    Ok(edited)
}

/// Materialize the current PDF viewport and one edit as a standalone PDF page.
/// Rotation and prior erasures are baked into the pixels before the new edit,
/// matching the versioned image-edit pipeline used by the frontend history.
pub fn edit_pdf_page_to_single_page_bytes(
    bytes: &[u8],
    page_index: usize,
    rotation_degrees: f32,
    existing_crop: Option<NormalizedPdfRegion>,
    existing_erasures: &[NormalizedPdfRegion],
    edit: PdfPageEdit,
) -> Result<Vec<u8>, String> {
    let (edited, points_per_pixel) = render_pdf_edit(
        bytes,
        page_index,
        rotation_degrees,
        existing_crop,
        existing_erasures,
        edit,
    )?;
    export_pdf_edit(&edited, points_per_pixel)
}

pub(super) fn render_pdf_edit(
    bytes: &[u8],
    page_index: usize,
    rotation_degrees: f32,
    existing_crop: Option<NormalizedPdfRegion>,
    existing_erasures: &[NormalizedPdfRegion],
    edit: PdfPageEdit,
) -> Result<(DynamicImage, f32), String> {
    let (rendered, page_width_pt, page_height_pt) = {
        let pdfium = get_pdfium()?;
        let document = pdfium
            .load_pdf_from_byte_slice(bytes, None)
            .map_err(|e| format!("Failed to load PDF for editing: {e}"))?;
        let pages = document.pages();
        let page_count = pdfium_page_count(pages.len());
        if page_index >= page_count {
            return Err(format!(
                "Page index {page_index} out of bounds (PDF has {page_count} pages)"
            ));
        }
        let page = pages
            .get(pdfium_page_index(page_index)?)
            .map_err(|e| format!("Failed to get page {page_index} from PDF: {e}"))?;
        let rotation = page.rotation().unwrap_or(PdfPageRenderRotation::None);
        let (page_width, page_height) = match rotation {
            PdfPageRenderRotation::Degrees90 | PdfPageRenderRotation::Degrees270 => {
                (page.height().value, page.width().value)
            }
            _ => (page.width().value, page.height().value),
        };
        (
            render_pdf_page_image(&page, page_index)?,
            page_width,
            page_height,
        )
    };

    let source_width = rendered.width();
    let source_height = rendered.height();
    let edited = apply_pdf_page_edit(
        rendered,
        rotation_degrees,
        existing_crop,
        existing_erasures,
        edit,
    )?;

    let points_per_pixel_x = page_width_pt / source_width as f32;
    let points_per_pixel_y = page_height_pt / source_height as f32;
    let points_per_pixel = (points_per_pixel_x + points_per_pixel_y) / 2.0;
    Ok((DynamicImage::ImageRgba8(edited), points_per_pixel))
}

pub(super) fn export_pdf_edit(
    edited: &DynamicImage,
    points_per_pixel: f32,
) -> Result<Vec<u8>, String> {
    let output_width = PdfPoints::new(edited.width() as f32 * points_per_pixel);
    let output_height = PdfPoints::new(edited.height() as f32 * points_per_pixel);

    let pdfium = get_pdfium()?;
    let mut derived = pdfium
        .create_new_pdf()
        .map_err(|e| format!("Failed to create edited PDF: {e}"))?;
    {
        let mut page = derived
            .pages_mut()
            .create_page_at_end(PdfPagePaperSize::new_custom(output_width, output_height))
            .map_err(|e| format!("Failed to create edited PDF page: {e}"))?;
        page.objects_mut()
            .create_image_object(
                PdfPoints::new(0.0),
                PdfPoints::new(0.0),
                edited,
                Some(output_width),
                Some(output_height),
            )
            .map_err(|e| format!("Failed to embed edited PDF page image: {e}"))?;
    }

    derived
        .save_to_bytes()
        .map_err(|e| format!("Failed to save edited PDF: {e}"))
}

/// Materialize one normalized page region as a standalone image-backed PDF.
///
/// The derived page intentionally has no inherited text layer. A CropBox-only
/// edit can leave out-of-crop text visible to native PDF extraction, while this
/// representation guarantees that every OCR provider sees only the crop.
///
/// The derived page keeps the source page's point-per-pixel mapping: its size
/// is the crop region scaled by `crop_pixels / rendered_pixels` against the
/// source page's size in points. A hardcoded DPI would shrink non-letter pages
/// (the crop render is a fixed 2550px wide, so the effective DPI varies with
/// the page size), leaving the crop visually reduced inside a canvas that no
/// longer matches the selected region — and misrepresenting its physical size
/// to downstream OCR renderers.
pub fn crop_pdf_to_single_page_bytes(
    bytes: &[u8],
    page_index: usize,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<Vec<u8>, String> {
    edit_pdf_page_to_single_page_bytes(
        bytes,
        page_index,
        0.0,
        None,
        &[],
        PdfPageEdit::Crop(NormalizedPdfRegion {
            x,
            y,
            width,
            height,
        }),
    )
}

/// Render a single PDF page to PNG bytes, suitable for OCR processing.
///
/// Uses `pdfium-render` to rasterize the page at 300 DPI equivalent
/// (target width ~2550px for letter-size). Returns raw PNG bytes that
/// can be fed directly to `OcrProvider::recognize()`.
///
/// # Arguments
/// * `bytes` — Raw PDF file bytes
/// * `page_index` — Zero-based page index (0 = first page)
///
/// # Errors
/// Returns `Err` if:
/// - Pdfium fails to initialize
/// - PDF cannot be loaded
/// - Page index is out of bounds
/// - Rendering or encoding fails
pub fn render_pdf_page_to_image(bytes: &[u8], page_index: usize) -> Result<Vec<u8>, String> {
    let pdfium = get_pdfium()?;
    let document = pdfium
        .load_pdf_from_byte_slice(bytes, None)
        .map_err(|e| format!("Failed to load PDF: {e}"))?;

    let pages = document.pages();
    let page_count = pdfium_page_count(pages.len());

    if page_index >= page_count {
        return Err(format!(
            "Page index {page_index} out of bounds (PDF has {page_count} pages)"
        ));
    }

    let page_idx = pdfium_page_index(page_index)?;
    let page = pages
        .get(page_idx)
        .map_err(|e| format!("Failed to get page {page_index} from PDF: {e}"))?;

    render_pdf_page(&page, page_index)
}

/// Render a single PDF page to PNG bytes at full OCR resolution.
///
/// Same 300-DPI-equivalent raster as [`render_pdf_page_to_image`] (target
/// width 2550px, page orientation kept), but WITHOUT the 10 MB shrink
/// loop: dense newspaper pages exceed 10 MB at full resolution, and shrinking
/// them to fit loses the small print local models could otherwise read
/// (measured: a 1965 newspaper page went from 93% to 100% reference recall
/// at full resolution, and half resolution also produced more spurious
/// text). Only local backends may use this — the remote GLM-OCR API rejects
/// images over [`MAX_RENDERED_PAGE_IMAGE_BYTES`].
#[cfg(feature = "paddle-ocr")]
pub fn render_pdf_page_to_image_full_res(
    bytes: &[u8],
    page_index: usize,
) -> Result<Vec<u8>, String> {
    let pdfium = get_pdfium()?;
    let document = pdfium
        .load_pdf_from_byte_slice(bytes, None)
        .map_err(|e| format!("Failed to load PDF: {e}"))?;

    let pages = document.pages();
    let page_count = pdfium_page_count(pages.len());

    if page_index >= page_count {
        return Err(format!(
            "Page index {page_index} out of bounds (PDF has {page_count} pages)"
        ));
    }

    let page_idx = pdfium_page_index(page_index)?;
    let page = pages
        .get(page_idx)
        .map_err(|e| format!("Failed to get page {page_index} from PDF: {e}"))?;

    let image = render_pdf_page_image(&page, page_index)?;
    let mut png_bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .map_err(|e| format!("Failed to encode rendered page as PNG: {e}"))?;
    Ok(png_bytes)
}

/// Renders one page at the OCR resolution as an image, in the page's own
/// orientation, so a layout box drawn over the viewer maps onto it by scaling
/// alone.
pub(crate) fn render_pdf_page_to_unrotated_image(
    bytes: &[u8],
    page_index: usize,
) -> Result<DynamicImage, String> {
    let pdfium = get_pdfium()?;
    let document = pdfium
        .load_pdf_from_byte_slice(bytes, None)
        .map_err(|e| format!("Failed to load PDF: {e}"))?;
    let pages = document.pages();
    let page_count = pdfium_page_count(pages.len());
    if page_index >= page_count {
        return Err(format!(
            "Page index {page_index} out of bounds (PDF has {page_count} pages)"
        ));
    }
    let page = pages
        .get(pdfium_page_index(page_index)?)
        .map_err(|e| format!("Failed to get page {page_index} from PDF: {e}"))?;
    render_pdf_page_image(&page, page_index)
}

/// Visit all PDF pages from one loaded Pdfium document.
///
/// Pdfium documents retain the source bytes internally, so this must complete
/// before the document is dropped. Pdfium work is blocking — call from a
/// blocking-safe context. The explicit Pdfium/document load intentionally
/// stays outside the shared traversal so only one document is loaded.
pub fn render_pdf_pages_with<V>(bytes: &[u8], visitor: V) -> Result<usize, String>
where
    V: FnMut(usize, usize, &[u8]) -> Result<(), String>,
{
    let pdfium = get_pdfium()?;
    let document = pdfium
        .load_pdf_from_byte_slice(bytes, None)
        .map_err(|e| format!("Failed to load PDF: {e}"))?;
    let mut source = PdfiumPageSource {
        pages: document.pages(),
    };

    visit_rendered_pages(&mut source, visitor)
}

fn render_pdf_page(page: &PdfPage<'_>, page_index: usize) -> Result<Vec<u8>, String> {
    let image = render_pdf_page_image(page, page_index)?;
    encode_png_with_max_size(&image, MAX_RENDERED_PAGE_IMAGE_BYTES)
}

/// Renders a page in its own orientation. A landscape page (a double-folio
/// scan, a wide newspaper spread) stays landscape: turning it 90° left its
/// text sideways for OCR, and the orientation model rarely turned it back.
fn render_pdf_page_image(page: &PdfPage<'_>, page_index: usize) -> Result<DynamicImage, String> {
    // Render at 300 DPI equivalent. A typical letter-size page is 8.5" × 11"
    // which at 300 DPI gives 2550 × 3300 pixels.
    let render_config = PdfRenderConfig::new().set_target_width(2550);
    let bitmap = page
        .render_with_config(&render_config)
        .map_err(|e| format!("Failed to render PDF page {page_index}: {e}"))?;

    bitmap
        .as_image()
        .map_err(|e| format!("Failed to convert rendered PDF page {page_index} to an image: {e}"))
}

fn encode_png_with_max_size(image: &DynamicImage, max_size: usize) -> Result<Vec<u8>, String> {
    let mut candidate = image.clone();

    loop {
        let mut png_bytes = Vec::new();
        candidate
            .write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .map_err(|e| format!("Failed to encode rendered page as PNG: {e}"))?;

        if png_bytes.len() <= max_size {
            return Ok(png_bytes);
        }

        let (width, height) = candidate.dimensions();
        if width == 1 && height == 1 {
            return Err(format!(
                "Rendered PDF page image exceeds the {max_size} byte limit even at 1x1 pixels"
            ));
        }

        candidate = candidate.resize(
            (width / 2).max(1),
            (height / 2).max(1),
            image::imageops::FilterType::Triangle,
        );
    }
}

/// Render the first page of a PDF to PNG bytes at thumbnail resolution (400px wide).
///
/// Intended for collection-view card previews. The output is a compact PNG
/// suitable for use as an `<img>` src via `convertFileSrc`.
///
/// Uses `pdfium-render` with a target width of 400px (roughly 50 DPI equivalent),
/// yielding small files that load fast in the UI.
pub fn render_pdf_thumbnail(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.is_empty() {
        return Err("PDF bytes are empty".to_string());
    }

    let pdfium = get_pdfium()?;
    let document = pdfium
        .load_pdf_from_byte_slice(bytes, None)
        .map_err(|e| format!("Failed to load PDF for thumbnail: {e}"))?;

    let pages = document.pages();
    if pages.is_empty() {
        return Err("PDF has no pages".to_string());
    }

    let page = pages
        .get(0)
        .map_err(|e| format!("Failed to get first page from PDF: {e}"))?;

    // The page keeps its own orientation, as in the viewer and the OCR render:
    // a landscape page (a newspaper spread) stays landscape on the card.
    let render_config = PdfRenderConfig::new().set_target_width(400);

    let bitmap = page
        .render_with_config(&render_config)
        .map_err(|e| format!("Failed to render PDF thumbnail: {e}"))?;

    let dynamic_image = bitmap
        .as_image()
        .map_err(|e| format!("Failed to convert PDF thumbnail to an image: {e}"))?;

    let mut png_bytes = Vec::new();
    dynamic_image
        .write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .map_err(|e| format!("Failed to encode thumbnail as PNG: {e}"))?;

    Ok(png_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Document, Object};

    /// A PDF carrying only an OWNER password, AES-128 (`/V 4 /R 4 /AESV2`) —
    /// byte-for-byte the encryption the reported archival scans use. It opens
    /// with an empty user password: the restriction is on printing or copying,
    /// not on reading.
    ///
    /// The first attempt at this fixture used RC4 and passed before any fix
    /// existed, because that is the one scheme the previous lopdf could already
    /// read. A fixture that cannot fail is not a test.
    const OWNER_PASSWORD_PDF: &[u8] =
        include_bytes!("../../tests/fixtures/pdf-aes128-owner-password.pdf");

    /// A PDF carrying a real USER password: it cannot be read without it.
    const USER_PASSWORD_PDF: &[u8] =
        include_bytes!("../../tests/fixtures/pdf-aes128-user-password.pdf");

    /// 816 bytes minimised from real library PDFs: a page whose colour space
    /// is a `Separation` with a PostScript-calculator (`/FunctionType 4`) tint
    /// transform. `pdf-extract` 0.7 answered it with `panic!("unhandled
    /// function type 4")`; 0.12 evaluates the function and reads the text.
    const TYPE4_TINT_PDF: &[u8] =
        include_bytes!("../../tests/fixtures/pdf-type4-tint-transform.pdf");

    /// A one-page PDF with `page_entries` added to the page dictionary and, when
    /// given, `content` as its content stream. The cross-reference table is
    /// correct, so the parser takes its normal path.
    fn one_page_pdf(page_entries: &str, content: Option<&str>) -> Vec<u8> {
        let contents = if content.is_some() {
            " /Contents 4 0 R"
        } else {
            ""
        };
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10]{contents} {page_entries} >>"
            ),
        ];
        if let Some(content) = content {
            objects.push(format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ));
        }
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (index, body) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", index + 1).as_bytes());
        }
        let xref = pdf.len();
        pdf.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
        );
        for offset in offsets {
            pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        pdf
    }

    /// RUSTSEC-2026-0187: lopdf before 0.42 parsed nested objects recursively
    /// with no depth limit, so a crafted PDF overflowed the stack. That aborts
    /// the process — `catch_unwind` cannot contain it — and PDFs arrive from
    /// the user, the Navegador and Zotero. The extraction must return.
    #[test]
    fn extract_pdf_text_survives_deeply_nested_objects() {
        let depth = 100_000;
        let nested = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        let pdf = one_page_pdf(&format!("/Nested {nested}"), None);

        let result = extract_pdf_text(&pdf);

        assert_eq!(result, Ok(String::new()), "the page holds no text");
    }

    /// A page that selects a colour space its resources never declare:
    /// `pdf-extract` answers it with `panic!("missing colorspace ...")`.
    fn parser_panic_pdf() -> Vec<u8> {
        one_page_pdf("/Resources << >>", Some("/CS0 cs"))
    }

    #[test]
    fn extract_pdf_text_turns_a_parser_panic_into_an_error() {
        // The same parser panics on other malformed inputs (DeviceN spaces,
        // dangling references, fonts without a unicode map). A panic must
        // never cross this boundary: callers get an honest Err they can
        // route, not an unwinding thread.
        let error =
            extract_pdf_text(&parser_panic_pdf()).expect_err("the parser panics on this file");

        assert_eq!(error, UNREADABLE_PDF_TEXT_MESSAGE);
    }

    #[test]
    fn extract_pdf_text_reads_a_page_with_a_type4_tint_transform() {
        let text = extract_pdf_text(TYPE4_TINT_PDF).expect("pdf-extract 0.12 reads this file");

        assert!(text.contains("Texto nativo legible"), "{text:?}");
    }

    /// Text PDFs with an owner password and an EMPTY user password — the
    /// "permissions only" protection journal articles ship with.
    const RC4_EMPTY_USER_TEXT_PDF: &[u8] =
        include_bytes!("../../tests/fixtures/pdf-rc4-128-empty-user-text.pdf");
    const AES_EMPTY_USER_TEXT_PDF: &[u8] =
        include_bytes!("../../tests/fixtures/pdf-aes128-empty-user-text.pdf");

    #[test]
    fn extract_pdf_text_reads_permissions_only_pdfs() {
        for (name, pdf) in [
            ("rc4", RC4_EMPTY_USER_TEXT_PDF),
            ("aes", AES_EMPTY_USER_TEXT_PDF),
        ] {
            let text = extract_pdf_text(pdf).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(text.contains("Permissions only"), "{name}: {text:?}");
        }
    }

    /// Dry run over real files: `ENTROPIA_PDF_SAMPLES_DIR=<dir> cargo test
    /// dry_run_encrypted_samples -- --ignored --nocapture`. Prints, per file,
    /// the decrypted whole-document text and the per-page lopdf text, plus how
    /// many pages fall below the selective-OCR threshold.
    #[test]
    #[ignore = "reads PDFs from ENTROPIA_PDF_SAMPLES_DIR"]
    fn dry_run_encrypted_samples() {
        let dir = std::env::var("ENTROPIA_PDF_SAMPLES_DIR").expect("set ENTROPIA_PDF_SAMPLES_DIR");
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .expect("dir")
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| path.extension().is_some_and(|ext| ext == "pdf"))
            .collect();
        files.sort();
        for path in files {
            let bytes = std::fs::read(&path).expect("read");
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let plain = match open_with_empty_password(&bytes) {
                Ok(plain) => plain,
                Err(error) => {
                    println!("{name}: OPEN FAILED: {error}");
                    continue;
                }
            };
            let document = lopdf::Document::load_mem(&plain).expect("plain parses");
            let pages: Vec<u32> = document.get_pages().keys().copied().collect();
            let mut per_page_chars = 0usize;
            let mut thin_pages = 0usize;
            for page in &pages {
                let text = document.extract_text(&[*page]).unwrap_or_default();
                per_page_chars += text.chars().count();
                if text.chars().filter(|c| c.is_alphanumeric()).count() < 50 {
                    thin_pages += 1;
                }
            }
            let whole = extract_pdf_text(&bytes);
            println!(
                "{name}: pages={} per_page_chars={per_page_chars} thin_pages={thin_pages} whole={}",
                pages.len(),
                match &whole {
                    Ok(text) => format!("{} chars", text.chars().count()),
                    Err(error) => format!("ERR {error}"),
                }
            );
        }
    }

    /// A readable text PDF whose header line carries two binary bytes before
    /// the line break, the shape some producers emit. Same length as the
    /// original, so every xref offset stays valid.
    fn pdf_with_binary_header_line() -> Vec<u8> {
        let plain = open_with_empty_password(AES_EMPTY_USER_TEXT_PDF)
            .expect("opens")
            .into_owned();
        assert!(plain.starts_with(b"%PDF-1.3\n%"), "fixture header shape");
        let mut bytes = plain;
        bytes[8] = 0xbe;
        bytes[9] = 0xad;
        bytes
    }

    #[test]
    fn extract_pdf_text_reads_a_pdf_whose_header_line_has_binary_bytes() {
        let bytes = pdf_with_binary_header_line();

        let text = extract_pdf_text(&bytes).expect("a binary header line is tolerated");

        assert!(text.contains("Permissions only"), "{text:?}");
    }

    #[test]
    fn extract_pdf_text_reads_a_pdf_with_junk_before_the_header() {
        let mut bytes = b"junk\r\n".to_vec();
        bytes.extend_from_slice(&pdf_with_binary_header_line());

        // Offsets are relative to `%PDF-`, so the junk is stripped, not kept.
        let text = extract_pdf_text(&bytes).expect("leading junk is tolerated");

        assert!(text.contains("Permissions only"), "{text:?}");
    }

    #[test]
    fn load_lopdf_document_opens_a_pdf_whose_header_line_has_binary_bytes() {
        let bytes = pdf_with_binary_header_line();

        let document = load_lopdf_document(&bytes, "page count").expect("opens");

        assert_eq!(document.get_pages().len(), 1);
    }

    #[test]
    fn extract_pdf_text_keeps_an_honest_error_for_a_file_that_is_not_a_pdf() {
        let error = extract_pdf_text(b"<html>not a pdf at all</html>").expect_err("not a pdf");

        assert!(error.contains("PDF"), "{error}");
    }

    /// RC4-40 permissions-only PDF whose text sits after an inline image
    /// (`BI ... ID <binary> EI`), in a subset TrueType font with a
    /// `Differences` encoding — the shape of a scanned-then-OCR'd report.
    const RC4_40_INLINE_IMAGE_TEXT_PDF: &[u8] =
        include_bytes!("../../tests/fixtures/pdf-rc4-40-inline-image-text.pdf");

    /// `pdf-extract` 0.7 answered `Ok("")` for a page with an inline image
    /// before its text, which is why `extract_pdf_text_with_progress` asks the
    /// page layer when the whole-document text is blank. 0.12 reads this page
    /// itself, so this fixture no longer reaches that fallback; no fixture
    /// does today.
    #[test]
    fn the_whole_document_parser_reads_a_page_with_an_inline_image() {
        let plain = open_with_empty_password(RC4_40_INLINE_IMAGE_TEXT_PDF).expect("opens");
        let text = pdf_extract::extract_text_from_mem(&plain).expect("no error");
        assert!(
            text.contains("Informe sociolaboral del Partido de General Pueyrredon"),
            "{text:?}"
        );
    }

    #[test]
    fn extract_pdf_text_falls_back_to_the_page_layer_when_the_parser_returns_nothing() {
        let text = extract_pdf_text(RC4_40_INLINE_IMAGE_TEXT_PDF).expect("reads");
        assert!(
            text.contains("Informe sociolaboral del Partido de General Pueyrredon"),
            "{text:?}"
        );
    }

    #[test]
    fn extract_pdf_text_keeps_the_protected_error_for_a_real_user_password() {
        let error = extract_pdf_text(USER_PASSWORD_PDF).expect_err("locked");
        assert_eq!(error, ENCRYPTED_PDF_MESSAGE);
    }

    /// A multi-page PDF with real text per page — the shape the byte-identity
    /// assertions need: several `end_page` boundaries and stable output.
    fn text_pdf_pages(count: u32) -> Vec<u8> {
        use lopdf::Stream;
        let mut document = Document::with_version("1.5");
        let font_id = document.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });
        let resources_id = document.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
        });
        let pages_id = document.new_object_id();
        let page_ids = (0..count)
            .map(|index| {
                let content = document.add_object(Stream::new(
                    dictionary! {},
                    format!("BT /F1 12 Tf 20 100 Td (Page {index} text) Tj ET").into_bytes(),
                ));
                document.add_object(dictionary! {
                    "Type" => "Page",
                    "Parent" => pages_id,
                    "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                    "Resources" => resources_id,
                    "Contents" => content,
                })
            })
            .collect::<Vec<_>>();
        document.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Count" => count as i64,
                "Kids" => page_ids.iter().map(|id| (*id).into()).collect::<Vec<Object>>(),
            }),
        );
        let catalog_id = document.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        document.trailer.set("Root", catalog_id);
        let mut bytes = Vec::new();
        document.save_to(&mut bytes).expect("serialize text PDF");
        bytes
    }

    /// The bytes the whole-document pass actually consumes: decrypted and
    /// header-normalized exactly as [`extract_pdf_text`] prepares them.
    fn preprocessed_pdf_bytes(bytes: &[u8]) -> std::borrow::Cow<'_, [u8]> {
        let plain = open_with_empty_password(bytes).expect("opens");
        match normalize_pdf_header(&plain) {
            Some(normalized) => std::borrow::Cow::Owned(normalized),
            None => plain,
        }
    }

    /// T4: the progress pass must not move one byte of the persisted text —
    /// same input, same output as `pdf_extract::extract_text_from_mem`, hook
    /// or no hook. The fixtures cover the multi-page and encrypted shapes.
    #[test]
    fn the_progress_pass_matches_pdf_extract_byte_for_byte() {
        let multi = text_pdf_pages(4);
        for (name, raw) in [
            ("owner", OWNER_PASSWORD_PDF.to_vec()),
            ("rc4", RC4_EMPTY_USER_TEXT_PDF.to_vec()),
            ("aes", AES_EMPTY_USER_TEXT_PDF.to_vec()),
            ("inline-image", RC4_40_INLINE_IMAGE_TEXT_PDF.to_vec()),
            ("multi-page", multi),
        ] {
            let plain = preprocessed_pdf_bytes(&raw);
            let expected = pdf_extract::extract_text_from_mem(&plain)
                .unwrap_or_else(|error| panic!("{name}: pdf-extract failed: {error}"));
            let mut pages: Vec<(i64, i64)> = Vec::new();
            let outcome = extract_text_from_mem_reported(
                &plain,
                None,
                Some(&mut |done: i64, total: i64| pages.push((done, total))),
            );
            let text = match outcome {
                ExtractPassOutcome::Text(text) => text,
                other => panic!("{name}: the progress pass failed: {other:?}"),
            };
            assert_eq!(text, expected, "{name}: the text must stay byte-identical");
        }
    }

    #[test]
    fn the_progress_pass_reports_one_unit_per_page() {
        let pdf = text_pdf_pages(4);
        let mut pages: Vec<(i64, i64)> = Vec::new();
        let outcome = extract_text_from_mem_reported(
            &pdf,
            None,
            Some(&mut |done: i64, total: i64| pages.push((done, total))),
        );

        assert!(matches!(outcome, ExtractPassOutcome::Text(_)));
        assert_eq!(pages, vec![(1, 4), (2, 4), (3, 4), (4, 4)]);
    }

    #[test]
    fn the_progress_pass_stops_on_cancel_at_the_next_page_boundary() {
        let pdf = text_pdf_pages(4);
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let mut pages: Vec<i64> = Vec::new();
        let outcome = extract_text_from_mem_reported(
            &pdf,
            Some(&cancel),
            Some(&mut |done: i64, _total: i64| {
                pages.push(done);
                if done == 1 {
                    cancel.store(true, std::sync::atomic::Ordering::SeqCst);
                }
            }),
        );

        assert!(
            matches!(&outcome, ExtractPassOutcome::Cancelled),
            "the flag set inside the pass stops it: {outcome:?}"
        );
        assert_eq!(
            pages,
            vec![1],
            "the pass stops at the first page boundary after the flag: {pages:?}"
        );
    }

    #[test]
    fn the_progress_pass_contains_the_parser_panic_like_the_plain_path() {
        let outcome = extract_text_from_mem_reported(&parser_panic_pdf(), None, None);

        assert!(
            matches!(outcome, ExtractPassOutcome::Panicked),
            "a parser panic must not cross the boundary"
        );
    }

    #[test]
    fn open_with_empty_password_hands_back_plain_bytes_for_permissions_only_pdfs() {
        for pdf in [RC4_EMPTY_USER_TEXT_PDF, AES_EMPTY_USER_TEXT_PDF] {
            let plain = open_with_empty_password(pdf).expect("opens");
            assert!(
                !plain.windows(b"/Encrypt".len()).any(|w| w == b"/Encrypt"),
                "the handed-back bytes must carry no encryption"
            );
            let document = lopdf::Document::load_mem(&plain).expect("parses");
            assert!(!document.is_encrypted());
            assert_eq!(document.get_pages().len(), 1);
        }
        let borrowed = open_with_empty_password(TYPE4_TINT_PDF).expect("plain pdf");
        assert!(matches!(borrowed, std::borrow::Cow::Borrowed(_)));
        assert_eq!(
            open_with_empty_password(USER_PASSWORD_PDF).expect_err("locked"),
            ENCRYPTED_PDF_MESSAGE
        );
    }

    #[test]
    fn load_lopdf_document_opens_a_pdf_with_an_owner_password_only() {
        // Archival scans routinely restrict printing while opening freely for
        // reading. Refusing those is refusing most digitised archives — and it
        // did not even fail loudly: the document parsed, reported zero pages,
        // and every caller blamed the file for being empty.
        let document = load_lopdf_document(OWNER_PASSWORD_PDF, "splitting").expect("opens");

        assert_eq!(
            document.get_pages().len(),
            2,
            "an owner-password PDF must yield its pages"
        );
    }

    #[test]
    fn splitting_an_owner_password_pdf_produces_its_pages() {
        let pages = split_pdf_to_single_page_bytes(OWNER_PASSWORD_PDF).expect("splits");
        assert_eq!(pages.len(), 2);
    }

    #[test]
    fn a_user_password_pdf_reports_encryption_not_missing_pages() {
        // The reported defect: eighteen archival files failed with a message
        // about absent pages. They were neither empty nor broken — they were
        // encrypted, and the message sent the user looking at the wrong thing.
        let error = split_pdf_to_single_page_bytes(USER_PASSWORD_PDF).expect_err("cannot split");

        assert!(
            error.contains("protegido") && error.contains("contraseña"),
            "the message must name encryption: {error}"
        );
        assert!(
            !error.contains("without pages"),
            "the misleading message must not appear: {error}"
        );
    }

    fn two_page_pdf_bytes() -> Vec<u8> {
        let mut document = Document::with_version("1.5");
        let pages_id = document.new_object_id();
        let page_ids = (0..2)
            .map(|index| {
                document.add_object(dictionary! {
                    "Type" => "Page",
                    "Parent" => pages_id,
                    "MediaBox" => vec![0.into(), 0.into(), (595 + index).into(), 842.into()],
                })
            })
            .collect::<Vec<_>>();
        document.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => page_ids.iter().copied().map(Object::Reference).collect::<Vec<_>>(),
                "Count" => 2,
            }),
        );
        let catalog_id = document.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        document.trailer.set("Root", catalog_id);

        let mut bytes = Vec::new();
        document.save_to(&mut bytes).expect("serialize fixture PDF");
        bytes
    }

    fn pdf_with_invalid_prev() -> Vec<u8> {
        let mut document = Document::load_mem(&two_page_pdf_bytes()).expect("parse fixture PDF");
        document.trailer.set("Prev", 9_999_999);
        let mut bytes = Vec::new();
        document
            .save_to(&mut bytes)
            .expect("serialize invalid Prev fixture");
        bytes
    }

    #[test]
    fn tolerates_an_invalid_prev_pointer_when_the_main_xref_is_readable() {
        let source = pdf_with_invalid_prev();

        assert_eq!(pdf_page_count(&source).expect("recover page count"), 2);
        assert_eq!(
            split_pdf_to_single_page_bytes(&source)
                .expect("recover split")
                .len(),
            2
        );
    }

    /// Builds a PDF with `count` pages, each with its own content stream, so the
    /// per-page object graph is realistic rather than a shared blank page.
    fn many_page_pdf_bytes(count: u32) -> Vec<u8> {
        use lopdf::Stream;
        let mut document = Document::with_version("1.5");
        let pages_id = document.new_object_id();
        let page_ids = (0..count)
            .map(|index| {
                let content = document.add_object(Stream::new(
                    dictionary! {},
                    format!("BT /F1 12 Tf 20 100 Td (Page {index}) Tj ET").into_bytes(),
                ));
                document.add_object(dictionary! {
                    "Type" => "Page",
                    "Parent" => pages_id,
                    "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                    "Contents" => content,
                })
            })
            .collect::<Vec<_>>();
        document.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Count" => count as i64,
                "Kids" => page_ids.iter().map(|id| (*id).into()).collect::<Vec<Object>>(),
            }),
        );
        let catalog_id = document.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        document.trailer.set("Root", catalog_id);
        let mut bytes = Vec::new();
        document
            .save_to(&mut bytes)
            .expect("save many-page fixture");
        bytes
    }

    #[test]
    fn splitting_keeps_every_page_own_content() {
        // The new page, page tree and catalog must not take the ids of copied
        // objects: this fixture keeps the first page's content in object 2.
        let pages = split_pdf_to_single_page_bytes(&many_page_pdf_bytes(3)).expect("splits");

        assert_eq!(pages.len(), 3);
        for (number, bytes) in pages {
            let single = Document::load_mem(&bytes).expect("parse split page");
            let page_id = *single.get_pages().get(&1).expect("one page");
            let content = single.get_page_content(page_id);
            assert_eq!(
                // get_page_content ends each stream with a newline.
                String::from_utf8_lossy(&content).trim_end(),
                format!("BT /F1 12 Tf 20 100 Td (Page {}) Tj ET", number - 1),
                "page {number} lost its content"
            );
        }
    }

    /// The marker filling page 2's stream: distinct from anything on page 1,
    /// so its absence in a split page 1 proves the sibling was not dragged in.
    const PAGE_TWO_MARKER: &[u8] = b"PAGE_TWO_UNIQUE_STREAM_MARKER_9f2c";

    fn contains_page_two_marker(bytes: &[u8]) -> bool {
        bytes
            .windows(PAGE_TWO_MARKER.len())
            .any(|window| window == PAGE_TWO_MARKER)
    }

    /// Page 1 of the reported GLM-OCR shape: an Ink annotation (with an
    /// appearance) whose `/P` points back at the original page 1 object, plus
    /// a Popup parented to the Ink — while page 2 holds a large distinct
    /// stream. Splitting page 1 must not pull page 2's stream along through
    /// the annotation's `/P` -> page `/Parent` -> page-tree chain.
    fn annotated_two_page_pdf_bytes() -> Vec<u8> {
        use lopdf::Stream;
        let mut document = Document::with_version("1.7");
        let pages_id = document.new_object_id();

        let appearance_id = document.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Form",
                "BBox" => vec![0.into(), 0.into(), 100.into(), 100.into()],
            },
            b"q 1 0 0 1 0 0 cm /Fm0 Do Q".to_vec(),
        ));
        let page_one_content = document.add_object(Stream::new(
            dictionary! {},
            b"BT /F1 12 Tf 20 100 Td (Page one) Tj ET".to_vec(),
        ));
        let page_one_id = document.new_object_id();
        let ink_id = document.add_object(dictionary! {
            "Type" => "Annot",
            "Subtype" => "Ink",
            "Rect" => vec![0.into(), 0.into(), 100.into(), 100.into()],
            "InkList" => vec![Object::Array(vec![0.into(), 0.into(), 50.into(), 50.into()])],
            "P" => page_one_id,
            "AP" => dictionary! { "N" => appearance_id },
        });
        let popup_id = document.add_object(dictionary! {
            "Type" => "Annot",
            "Subtype" => "Popup",
            "Rect" => vec![10.into(), 10.into(), 200.into(), 100.into()],
            "Parent" => ink_id,
        });
        document.objects.insert(
            page_one_id,
            Object::Dictionary(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                "Contents" => page_one_content,
                "Annots" => vec![Object::Reference(ink_id), Object::Reference(popup_id)],
            }),
        );

        let mut page_two_content = b"BT /F1 12 Tf 20 100 Td (Page two) Tj ET\n".to_vec();
        while page_two_content.len() < 1024 * 1024 {
            page_two_content.extend_from_slice(PAGE_TWO_MARKER);
            page_two_content.extend_from_slice(b"\n");
        }
        let page_two_stream = document.add_object(Stream::new(dictionary! {}, page_two_content));
        let page_two_id = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Contents" => page_two_stream,
        });
        document.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![Object::Reference(page_one_id), Object::Reference(page_two_id)],
                "Count" => 2,
            }),
        );
        let catalog_id = document.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        document.trailer.set("Root", catalog_id);
        let mut bytes = Vec::new();
        document
            .save_to(&mut bytes)
            .expect("serialize annotated fixture");
        bytes
    }

    #[test]
    fn splitting_an_annotated_page_does_not_drag_sibling_pages() {
        // The observed production case: a 146-page scanned PDF split into
        // one-PDF-per-page assets, where the one annotated page weighed as
        // much as the whole original and GLM-OCR rejected it with
        // `Request size exceeds the limit`. The Ink annotation's `/P`
        // pointed at the original page object, whose `/Parent` reached the
        // page tree and dragged every sibling page — with its image — into
        // the "single" page.
        let source = annotated_two_page_pdf_bytes();
        let pages = split_pdf_to_single_page_bytes(&source).expect("splits");
        assert_eq!(pages.len(), 2);
        let (_, page_one) = &pages[0];

        assert!(
            !contains_page_two_marker(page_one),
            "page 1 must not contain page 2's stream ({} bytes)",
            page_one.len(),
        );
        assert!(
            page_one.len() < 32 * 1024,
            "page 1 weighs {} bytes without its sibling's stream",
            page_one.len(),
        );

        let single = Document::load_mem(page_one).expect("parse split page");
        assert_eq!(single.get_pages().len(), 1);
        let new_page_id = *single.get_pages().values().next().expect("page id");

        // The split renders the same page content it was given.
        let source_document = Document::load_mem(&source).expect("parse source");
        let source_page_one = *source_document.get_pages().get(&1).expect("source page 1");
        assert_eq!(
            single.get_page_content(new_page_id),
            source_document.get_page_content(source_page_one),
        );

        // The annotation appearance travels with the page.
        assert!(
            single.objects.values().any(|object| matches!(
                object,
                Object::Stream(stream) if stream.content == b"q 1 0 0 1 0 0 cm /Fm0 Do Q".to_vec()
            )),
            "the Ink appearance must survive the split"
        );

        // Both annotations are kept: the Ink's `/P` points at the new page
        // (not the original object, which stays behind with the page tree)
        // and the Popup stays parented to the Ink.
        let annots = single
            .get_dictionary(new_page_id)
            .expect("page dictionary")
            .get(b"Annots")
            .expect("annots")
            .as_array()
            .expect("annots array")
            .clone();
        assert_eq!(annots.len(), 2, "both annotations must survive");
        let ink_id = annots[0].as_reference().expect("ink reference");
        let popup_id = annots[1].as_reference().expect("popup reference");
        let ink = single.get_dictionary(ink_id).expect("ink annotation");
        assert_eq!(
            ink.get(b"P").expect("/P"),
            &Object::Reference(new_page_id),
            "the Ink /P must point at the new page"
        );
        let popup = single.get_dictionary(popup_id).expect("popup annotation");
        assert_eq!(
            popup.get(b"Parent").expect("popup parent"),
            &Object::Reference(ink_id),
            "the Popup must stay parented to the Ink"
        );
    }

    /// A stored page as the old splitter left it: a one-page tree whose
    /// annotation's `/P` still names the ORIGINAL page object, which keeps
    /// its `/Parent` into the full two-page tree — so the sibling's stream
    /// is reachable from (and weighed into) the "single" page file.
    fn bloated_stored_page_bytes() -> Vec<u8> {
        use lopdf::Stream;
        let mut document = Document::with_version("1.7");

        // The full original tree, still reachable through the annotation.
        let old_tree_id = document.new_object_id();
        let mut page_two_content = b"BT /F1 12 Tf 20 100 Td (Page two) Tj ET\n".to_vec();
        while page_two_content.len() < 1024 * 1024 {
            page_two_content.extend_from_slice(PAGE_TWO_MARKER);
            page_two_content.extend_from_slice(b"\n");
        }
        let page_two_stream = document.add_object(Stream::new(dictionary! {}, page_two_content));
        let old_page_two_id = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => old_tree_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Contents" => page_two_stream,
        });
        let old_page_one_id = document.new_object_id();
        let ink_id = document.add_object(dictionary! {
            "Type" => "Annot",
            "Subtype" => "Ink",
            "Rect" => vec![0.into(), 0.into(), 100.into(), 100.into()],
            "InkList" => vec![Object::Array(vec![0.into(), 0.into(), 50.into(), 50.into()])],
            "P" => old_page_one_id,
        });
        let popup_id = document.add_object(dictionary! {
            "Type" => "Annot",
            "Subtype" => "Popup",
            "Rect" => vec![10.into(), 10.into(), 200.into(), 100.into()],
            "Parent" => ink_id,
        });
        let page_one_content = document.add_object(Stream::new(
            dictionary! {},
            b"BT /F1 12 Tf 20 100 Td (Page one) Tj ET".to_vec(),
        ));
        // The stored "single" page the old code wrote: Parent-less, but its
        // annotation reaches the original page object below.
        let stored_page_id = document.add_object(dictionary! {
            "Type" => "Page",
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Contents" => page_one_content,
            "Annots" => vec![Object::Reference(ink_id), Object::Reference(popup_id)],
        });
        // The original page 1 object the annotation still names.
        document.objects.insert(
            old_page_one_id,
            Object::Dictionary(dictionary! {
                "Type" => "Page",
                "Parent" => old_tree_id,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                "Contents" => page_one_content,
                "Annots" => vec![Object::Reference(ink_id), Object::Reference(popup_id)],
            }),
        );
        document.objects.insert(
            old_tree_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![Object::Reference(old_page_one_id), Object::Reference(old_page_two_id)],
                "Count" => 2,
            }),
        );
        // The stored file's own tree: exactly one page.
        let pages_id = document.add_object(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(stored_page_id)],
            "Count" => 1,
        });
        let catalog_id = document.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        document.trailer.set("Root", catalog_id);
        let mut bytes = Vec::new();
        document
            .save_to(&mut bytes)
            .expect("serialize bloated fixture");
        bytes
    }

    #[test]
    fn resplitting_a_bloated_stored_page_shrinks_it() {
        // Already-stored bloated pages are re-serialized through the same
        // splitter when the OCR worker reads them (processing/ocr.rs): the
        // resplit must drop the sibling's stream instead of copying the
        // bloat forward.
        let bloated = bloated_stored_page_bytes();
        assert_eq!(pdf_page_count(&bloated).expect("stored page count"), 1);
        assert!(
            contains_page_two_marker(&bloated),
            "the fixture must carry the sibling stream ({} bytes)",
            bloated.len(),
        );

        let pages = split_pdf_to_single_page_bytes(&bloated).expect("resplits");
        assert_eq!(pages.len(), 1);
        let (_, shrunk) = &pages[0];
        assert!(
            !contains_page_two_marker(shrunk),
            "the resplit must drop the sibling stream ({} bytes)",
            shrunk.len(),
        );
        assert!(
            shrunk.len() < 32 * 1024,
            "the resplit weighs {} bytes, was {} bytes",
            shrunk.len(),
            bloated.len(),
        );
        let single = Document::load_mem(shrunk).expect("parse resplit page");
        assert_eq!(single.get_pages().len(), 1);
        let new_page_id = *single.get_pages().values().next().expect("page id");
        let annots = single
            .get_dictionary(new_page_id)
            .expect("page dictionary")
            .get(b"Annots")
            .expect("annots")
            .as_array()
            .expect("annots array")
            .clone();
        assert_eq!(annots.len(), 2, "both annotations must survive");
        let ink_id = annots[0].as_reference().expect("ink reference");
        let ink = single.get_dictionary(ink_id).expect("ink annotation");
        assert_eq!(
            ink.get(b"P").expect("/P"),
            &Object::Reference(new_page_id),
            "the Ink /P must point at the new page"
        );
    }

    #[test]
    fn splitting_stays_linear_in_the_number_of_pages() {
        // The reported case: a 518-page, 63 MB archival scan pinned a core for
        // minutes. Splitting cloned the WHOLE document once per page and then
        // pruned and renumbered every object in it, so the work grew with
        // pages × objects.
        //
        // The ceiling is deliberately loose — this catches a quadratic blowup,
        // not a few milliseconds of drift.
        let source = many_page_pdf_bytes(200);

        let started = std::time::Instant::now();
        let pages = split_pdf_to_single_page_bytes(&source).expect("split");
        let elapsed = started.elapsed();

        assert_eq!(pages.len(), 200);
        assert!(
            elapsed < std::time::Duration::from_secs(10),
            "splitting 200 pages took {elapsed:?}; that is quadratic behaviour, not slowness"
        );
    }

    #[test]
    fn splits_each_pdf_page_without_a_native_pdfium_library() {
        let source = two_page_pdf_bytes();
        assert_eq!(pdf_page_count(&source).expect("source page count"), 2);
        let pages = split_pdf_to_single_page_bytes(&source).expect("split PDF");

        assert_eq!(pages.len(), 2);
        for (expected_page, (page_number, bytes)) in pages.iter().enumerate() {
            assert_eq!(*page_number, expected_page as u32 + 1);
            let page = Document::load_mem(bytes).expect("parse split page");
            assert_eq!(page.get_pages().len(), 1);
            assert_eq!(pdf_page_count(bytes).expect("split page count"), 1);
            let page_id = *page.get_pages().values().next().expect("page id");
            let media_box = page
                .get_dictionary(page_id)
                .expect("page dictionary")
                .get(b"MediaBox")
                .expect("media box")
                .as_array()
                .expect("media box array");
            assert_eq!(media_box[2], Object::Integer(595 + expected_page as i64));
        }
    }

    #[test]
    fn split_to_files_matches_in_memory_split() {
        // The streaming path must serialize each page exactly like the
        // in-memory split: same count, same bytes, files on disk.
        let source = many_page_pdf_bytes(3);
        let expected = split_pdf_to_single_page_bytes(&source).expect("in-memory split");
        let dir = tempfile::tempdir().expect("tempdir");
        let limits = SplitLimits {
            max_output_bytes: 100 * 1024 * 1024,
            max_duration: std::time::Duration::from_secs(60),
        };

        let written = split_pdf_to_files(&source, dir.path(), "doc", &limits).expect("streams");

        assert_eq!(written.len(), expected.len());
        for ((expected_number, expected_bytes), (page_number, path)) in
            expected.iter().zip(written.iter())
        {
            assert_eq!(page_number, expected_number);
            let on_disk = std::fs::read(path).expect("read split page");
            assert_eq!(&on_disk, expected_bytes, "page {page_number} bytes differ");
        }
    }

    #[test]
    fn split_to_files_byte_budget_aborts_and_cleans_up() {
        // A budget below the total must stop before writing the exceeding
        // page, remove what this call wrote, and keep unrelated files.
        let source = many_page_pdf_bytes(3);
        let expected = split_pdf_to_single_page_bytes(&source).expect("in-memory split");
        let total: u64 = expected.iter().map(|(_, bytes)| bytes.len() as u64).sum();
        let dir = tempfile::tempdir().expect("tempdir");
        let keeper = dir.path().join("keep.txt");
        std::fs::write(&keeper, b"keep").expect("write keeper");
        let limits = SplitLimits {
            max_output_bytes: total - 1,
            max_duration: std::time::Duration::from_secs(60),
        };

        let error =
            split_pdf_to_files(&source, dir.path(), "doc", &limits).expect_err("budget must abort");

        assert!(
            error.contains("demasiado grande para dividir"),
            "marker message missing: {error}"
        );
        let leftovers: Vec<_> = std::fs::read_dir(dir.path())
            .expect("read dir")
            .filter_map(|entry| entry.ok().map(|entry| entry.file_name()))
            .filter(|name| name.to_string_lossy().contains("_page_"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "page files left behind: {leftovers:?}"
        );
        assert_eq!(std::fs::read(&keeper).expect("keeper"), b"keep");
    }

    #[test]
    fn split_to_files_zero_duration_aborts_and_cleans_up() {
        // An already-elapsed budget stops between pages and still removes
        // the at-most-one page it may have written.
        let source = many_page_pdf_bytes(3);
        let dir = tempfile::tempdir().expect("tempdir");
        let limits = SplitLimits {
            max_output_bytes: u64::MAX,
            max_duration: std::time::Duration::ZERO,
        };

        let error =
            split_pdf_to_files(&source, dir.path(), "doc", &limits).expect_err("must abort");

        assert!(
            error.contains("demasiado grande para dividir"),
            "marker message missing: {error}"
        );
        let leftovers: Vec<_> = std::fs::read_dir(dir.path())
            .expect("read dir")
            .filter_map(|entry| entry.ok().map(|entry| entry.file_name()))
            .filter(|name| name.to_string_lossy().contains("_page_"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "page files left behind: {leftovers:?}"
        );
    }

    #[test]
    fn split_to_files_unwritable_output_returns_error() {
        // The parent is a regular file, so no page file can be created and
        // there is nothing of this call to leave behind.
        let source = many_page_pdf_bytes(2);
        let dir = tempfile::tempdir().expect("tempdir");
        let blocker = dir.path().join("blocker");
        std::fs::write(&blocker, b"x").expect("write blocker");
        let out_dir = blocker.join("out");
        let limits = SplitLimits {
            max_output_bytes: u64::MAX,
            max_duration: std::time::Duration::from_secs(60),
        };

        let result = split_pdf_to_files(&source, &out_dir, "doc", &limits);

        assert!(result.is_err(), "unwritable output must fail");
        assert!(!out_dir.exists(), "nothing of this call may exist");
        assert!(blocker.is_file(), "the blocker file stays");
    }
    use crate::runtime::status::{RuntimeCapability, RuntimeState, RuntimeStatus};
    use image::{Rgba, RgbaImage};
    use std::cell::RefCell;
    use std::rc::Rc;

    fn use_dev_pdfium() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("lib")
            .join(Pdfium::pdfium_platform_library_name());
        let cache = PDFIUM_PATH.get_or_init(|| Mutex::new(None));
        *cache.lock().expect("pdfium path cache") = Some(path);
    }

    fn one_page_pdf_bytes(width_pt: i64, height_pt: i64) -> Vec<u8> {
        let mut document = Document::with_version("1.5");
        let pages_id = document.new_object_id();
        let page_id = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), width_pt.into(), height_pt.into()],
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
        document.save_to(&mut bytes).expect("serialize fixture PDF");
        bytes
    }

    fn media_box_size(cropped_bytes: &[u8]) -> (f32, f32) {
        let out = Document::load_mem(cropped_bytes).expect("parse cropped PDF");
        assert_eq!(out.get_pages().len(), 1, "derived PDF must have one page");
        let page_id = *out.get_pages().values().next().expect("page id");
        let media_box = out
            .get_dictionary(page_id)
            .expect("page dict")
            .get(b"MediaBox")
            .expect("media box")
            .as_array()
            .expect("media box array");
        let values = media_box
            .iter()
            .map(|o| {
                o.as_float()
                    .unwrap_or_else(|_| o.as_i64().unwrap_or(0) as f32)
            })
            .collect::<Vec<_>>();
        (values[2], values[3])
    }

    #[test]
    fn ocr_render_keeps_landscape_pages_upright() {
        let dll = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("lib")
            .join(Pdfium::pdfium_platform_library_name());
        if !dll.exists() {
            println!("pdfium native library not available — skipping landscape render test");
            return;
        }
        use_dev_pdfium();

        // A double-folio scan is landscape. Turning it 90° leaves the text
        // sideways, and the orientation model rarely turns it back.
        let landscape = one_page_pdf_bytes(842, 595);
        let png = render_pdf_page_to_image(&landscape, 0).expect("render landscape page");
        let image = image::load_from_memory(&png).expect("decode render");
        assert!(
            image.width() > image.height(),
            "OCR render must keep the page landscape, got {}x{}",
            image.width(),
            image.height()
        );

        #[cfg(feature = "paddle-ocr")]
        {
            let png = render_pdf_page_to_image_full_res(&landscape, 0).expect("full-res render");
            let image = image::load_from_memory(&png).expect("decode full-res render");
            assert!(
                image.width() > image.height(),
                "full-res OCR render must keep the page landscape, got {}x{}",
                image.width(),
                image.height()
            );
        }
    }

    #[test]
    fn thumbnail_keeps_landscape_pages_upright() {
        let dll = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("lib")
            .join(Pdfium::pdfium_platform_library_name());
        if !dll.exists() {
            println!("pdfium native library not available — skipping landscape thumbnail test");
            return;
        }
        use_dev_pdfium();

        // The collection card showed a newspaper spread turned 90°, while the
        // viewer and the OCR text had it upright.
        let landscape = one_page_pdf_bytes(842, 595);
        let png = render_pdf_thumbnail(&landscape).expect("render landscape thumbnail");
        let image = image::load_from_memory(&png).expect("decode thumbnail");
        assert!(
            image.width() > image.height(),
            "thumbnail must keep the page landscape, got {}x{}",
            image.width(),
            image.height()
        );

        let portrait = one_page_pdf_bytes(595, 842);
        let png = render_pdf_thumbnail(&portrait).expect("render portrait thumbnail");
        let image = image::load_from_memory(&png).expect("decode thumbnail");
        assert!(
            image.height() > image.width(),
            "a portrait page stays portrait"
        );
        assert_eq!(image.width(), 400, "thumbnails stay 400px wide");
    }

    #[test]
    fn pdf_edit_processing_rejects_multiple_pages_and_missing_uvdoc_without_writes() {
        use crate::ocr::commands::{process_pdf_file, PdfProcessing};
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("page.pdf");
        for (bytes, operation, error) in [
            (two_page_pdf_bytes(), PdfProcessing::Preprocess(None, None), "PDF editing requires a single-page asset"),
            (one_page_pdf_bytes(600, 400), PdfProcessing::Unwarp(None), "El modelo UVDoc no está instalado. Descargalo desde Configuración antes de descurvar imágenes."),
        ] {
            std::fs::write(&source, &bytes).unwrap();
            assert_eq!(process_pdf_file(source.to_str().unwrap(), 0.0, None, &[], operation).unwrap_err(), error);
            assert_eq!(std::fs::read(&source).unwrap(), bytes);
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn pdf_edit_preprocess_versions_only_a_changed_viewport_at_source_scale() {
        use crate::ocr::commands::{process_pdf_file, PdfProcessing};
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let bundled = ensure_pdfium_path_without_runtime_dir(Some(root));
        if bundled.is_none() && !pdfium_loads() {
            println!("pdfium native library not available — skipping round trip");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("page.pdf");
        let run = || {
            process_pdf_file(
                source.to_str().unwrap(),
                0.0,
                Some(NormalizedPdfRegion {
                    x: 0.0,
                    y: 0.0,
                    width: 0.5,
                    height: 1.0,
                }),
                &[NormalizedPdfRegion {
                    x: 0.0,
                    y: 0.0,
                    width: 0.1,
                    height: 1.0,
                }],
                PdfProcessing::Preprocess(None, None),
            )
            .unwrap()
        };
        std::fs::write(&source, one_page_pdf_bytes(600, 400)).unwrap();
        let unchanged = serde_json::to_value(run()).unwrap();
        assert!(unchanged["path"].is_null());
        assert_eq!(unchanged["size"], 0);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        // A 0.04 rise per point tilts the baselines 2.29° counterclockwise.
        // Separate words: deskew deliberately excludes full-width rules.
        let mut content = String::from("1 0.04 0 1 0 0 cm\n");
        for row in 1..25 {
            let y = row as f32 * 0.36;
            let mut x = 0.1;
            for word in 0..24 {
                let width = 0.16 + ((row + word * 3) % 7) as f32 * 0.05;
                content.push_str(&format!("{x} {y} {width} 0.1 re f\n"));
                x += width + 0.1;
            }
        }
        let original = one_page_pdf("", Some(&content));
        std::fs::write(&source, &original).unwrap();
        let changed = serde_json::to_value(run()).unwrap();
        let skew = changed["skewDegrees"].as_f64().unwrap();
        assert!((skew - 2.29).abs() <= 0.2, "unexpected skew: {skew}");
        assert_eq!(changed["orientationAvailable"], false);
        let path = changed["path"].as_str().unwrap();
        assert!(path.ends_with("page_v2.pdf"));
        let output = std::fs::read(path).unwrap();
        assert_eq!(changed["size"], output.len());
        assert_eq!(std::fs::read(&source).unwrap(), original);
        let (w, h) = media_box_size(&output);
        assert!((5.0..5.6).contains(&w) && (10.0..10.4).contains(&h));
        let page = image::load_from_memory(&render_pdf_page_to_image(&output, 0).unwrap())
            .unwrap()
            .to_rgb8();
        let column_has_ink = |x| (0..page.height()).any(|y| page.get_pixel(x, y)[0] < 100);
        assert!(!column_has_ink(page.width() / 10));
        assert!(column_has_ink(page.width() / 2));
    }

    #[test]
    fn cropped_pdf_page_keeps_source_page_scale_for_any_page_size() {
        use pdfium_render::prelude::{PdfRenderConfig, Pdfium};

        let dll = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("lib")
            .join(Pdfium::pdfium_platform_library_name());
        if !dll.exists() {
            println!("pdfium native library not available — skipping crop geometry test");
            return;
        }
        use_dev_pdfium();

        // Newspaper-sized source pages (e.g. 17in x 22in at 72pt/in). The crop
        // render is a fixed 2550px wide, so a hardcoded 300 DPI would shrink the
        // derived page below the real crop size; the derived page must instead
        // keep the source page's point-per-pixel mapping so the crop becomes the
        // whole new canvas at the same visual scale.
        for (source_w, source_h) in [(595, 842), (1224, 1584), (850, 1150)] {
            let source = one_page_pdf_bytes(source_w, source_h);
            let cropped_bytes =
                crop_pdf_to_single_page_bytes(&source, 0, 0.25, 0.25, 0.5, 0.5).expect("crop PDF");
            let (derived_w, derived_h) = media_box_size(&cropped_bytes);

            let render_h = (2550.0 * source_h as f32 / source_w as f32).round() as u32;
            let crop_w_px = ((0.75f64 * 2550.0).ceil() - (0.25f64 * 2550.0).floor()) as f32;
            let crop_h_px =
                ((0.75f64 * render_h as f64).ceil() - (0.25f64 * render_h as f64).floor()) as f32;
            let expected_w = crop_w_px / 2550.0 * source_w as f32;
            let expected_h = crop_h_px / render_h as f32 * source_h as f32;

            assert!(
                (derived_w - expected_w).abs() < 2.0,
                "derived width {derived_w}pt must match the crop region at source scale {expected_w}pt (source {source_w}x{source_h}pt)"
            );
            assert!(
                (derived_h - expected_h).abs() < 2.0,
                "derived height {derived_h}pt must match the crop region at source scale {expected_h}pt (source {source_w}x{source_h}pt)"
            );

            // Re-rendering the derived page for OCR must never lose resolution:
            // at the 2550px target the render is >= the crop's native pixels and
            // preserves the derived page's aspect ratio.
            // Through `get_pdfium`: pdfium-render 0.9 binds one library per
            // process, and another test may have bound it already.
            let pdfium = get_pdfium().expect("acquire pdfium");
            let crop_doc = pdfium
                .load_pdf_from_byte_slice(&cropped_bytes, None)
                .expect("load cropped");
            let crop_page = crop_doc.pages().get(0).expect("crop page");
            let crop_render = crop_page
                .render_with_config(&PdfRenderConfig::new().set_target_width(2550i32))
                .expect("render crop");
            assert_eq!(crop_render.width(), 2550);
            assert!(
                (crop_render.width() as f32 / crop_render.height() as f32 - derived_w / derived_h)
                    .abs()
                    < 0.02,
                "derived render aspect must match its MediaBox"
            );
        }
    }
    use tempfile::tempdir;

    #[test]
    fn resolve_pdfium_prefers_managed_runtime_lib_dir() {
        let runtime_dir = tempdir().expect("runtime dir");
        let manifest_dir = tempdir().expect("manifest dir");
        let managed_dll = runtime_dir
            .path()
            .join("resources")
            .join("lib")
            .join(Pdfium::pdfium_platform_library_name());
        std::fs::create_dir_all(managed_dll.parent().expect("lib parent")).expect("create lib dir");
        write_fake_native_library(&managed_dll);

        let resolved =
            resolve_pdfium_dll_path_from_roots(Some(runtime_dir.path()), None, manifest_dir.path());

        assert_eq!(resolved, Some(managed_dll));
    }

    #[test]
    fn resolve_pdfium_finds_linux_arch_specific_dev_resource() {
        let manifest_dir = tempdir().expect("manifest dir");
        let arch_specific = manifest_dir
            .path()
            .join("resources")
            .join("lib")
            .join("linux-x86_64")
            .join(Pdfium::pdfium_platform_library_name());
        std::fs::create_dir_all(arch_specific.parent().expect("parent")).expect("mkdir");
        write_fake_native_library(&arch_specific);

        let resolved = resolve_pdfium_dll_path_from_roots(None, None, manifest_dir.path());

        #[cfg(target_os = "linux")]
        assert_eq!(resolved, Some(arch_specific));
        #[cfg(not(target_os = "linux"))]
        assert_eq!(resolved, None);
    }

    #[test]
    fn resolve_pdfium_finds_runtime_pack_dev_resource_on_linux() {
        let manifest_dir = tempdir().expect("manifest dir");
        let runtime_pack = manifest_dir
            .path()
            .join("resources")
            .join("runtime-pack")
            .join("linux-x86_64")
            .join("resources")
            .join("lib")
            .join(Pdfium::pdfium_platform_library_name());
        std::fs::create_dir_all(runtime_pack.parent().expect("parent")).expect("mkdir");
        write_fake_native_library(&runtime_pack);

        let resolved = resolve_pdfium_dll_path_from_roots(None, None, manifest_dir.path());

        #[cfg(target_os = "linux")]
        assert_eq!(resolved, Some(runtime_pack));
        #[cfg(not(target_os = "linux"))]
        assert_eq!(resolved, None);
    }

    /// Where the bundler puts Pdfium relative to the resource dir Tauri reports:
    /// `Contents/Frameworks/` next to `Contents/Resources/` in the macOS .app
    /// (`bundle.macOS.frameworks`), `resources/pdfium/` under
    /// `/usr/lib/<productName>/` in the Linux .deb (`bundle.resources`), and
    /// `resources/lib/` beside the exe on Windows (`bundle.resources` in
    /// tauri.windows.conf.json, and the Store MSIX repack).
    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    fn bundled_pdfium_fixture(resource_dir: &Path) -> PathBuf {
        let name = Pdfium::pdfium_platform_library_name();
        #[cfg(target_os = "macos")]
        let lib = resource_dir
            .parent()
            .expect("Contents")
            .join("Frameworks")
            .join(name);
        #[cfg(target_os = "linux")]
        let lib = resource_dir.join("resources").join("pdfium").join(name);
        #[cfg(target_os = "windows")]
        let lib = resource_dir.join("resources").join("lib").join(name);
        write_fake_native_library(&lib);
        lib
    }

    /// A ≥ 1 MiB file with an ELF header: a candidate the hardened resolver
    /// accepts. Nothing loads it — the bytes only need to pass the
    /// native-library gate, which ignores files that cannot be a real Pdfium.
    fn write_fake_native_library(path: &Path) {
        let mut bytes = vec![0u8; 1024 * 1024];
        bytes[..4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(path, bytes).expect("write fake native library");
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn resolve_pdfium_finds_the_library_bundled_with_the_installed_app() {
        let install = tempdir().expect("install dir");
        let manifest_dir = tempdir().expect("manifest dir");
        #[cfg(target_os = "macos")]
        let resource_dir = install
            .path()
            .join("EntropIA Lite.app")
            .join("Contents")
            .join("Resources");
        #[cfg(target_os = "linux")]
        let resource_dir = install.path().join("usr").join("lib").join("entropia-lite");
        // Windows reports the exe's own directory: the NSIS/MSI install dir, or
        // the package root of the Store MSIX.
        #[cfg(target_os = "windows")]
        let resource_dir = install.path().join("EntropIA Lite");
        std::fs::create_dir_all(&resource_dir).expect("mkdir resources");
        let bundled = bundled_pdfium_fixture(&resource_dir);

        let resolved =
            resolve_pdfium_dll_path_from_roots(None, Some(&resource_dir), manifest_dir.path());

        assert_eq!(resolved, Some(bundled));
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn resolve_pdfium_prefers_the_bundled_library_over_a_dev_checkout() {
        let install = tempdir().expect("install dir");
        let manifest_dir = tempdir().expect("manifest dir");
        let resource_dir = install.path().join("Contents").join("Resources");
        std::fs::create_dir_all(&resource_dir).expect("mkdir resources");
        let bundled = bundled_pdfium_fixture(&resource_dir);
        let dev = manifest_dir
            .path()
            .join("resources")
            .join("lib")
            .join(Pdfium::pdfium_platform_library_name());
        std::fs::create_dir_all(dev.parent().expect("parent")).expect("mkdir");
        write_fake_native_library(&dev);

        let resolved =
            resolve_pdfium_dll_path_from_roots(None, Some(&resource_dir), manifest_dir.path());

        assert_eq!(resolved, Some(bundled));
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn resolve_pdfium_keeps_the_managed_runtime_ahead_of_the_bundle() {
        let runtime_dir = tempdir().expect("runtime dir");
        let install = tempdir().expect("install dir");
        let manifest_dir = tempdir().expect("manifest dir");
        let managed = runtime_dir
            .path()
            .join("resources")
            .join("lib")
            .join(Pdfium::pdfium_platform_library_name());
        std::fs::create_dir_all(managed.parent().expect("parent")).expect("mkdir");
        write_fake_native_library(&managed);
        let resource_dir = install.path().join("Contents").join("Resources");
        std::fs::create_dir_all(&resource_dir).expect("mkdir resources");
        bundled_pdfium_fixture(&resource_dir);

        let resolved = resolve_pdfium_dll_path_from_roots(
            Some(runtime_dir.path()),
            Some(&resource_dir),
            manifest_dir.path(),
        );

        assert_eq!(resolved, Some(managed));
    }

    // ── A1: bundled resolution without the ML runtime ────────────────────

    /// The shared candidate list of the corpus/Pro chain (`init_pdfium_path`
    /// → `resolve_pdfium_dll_path_from_roots` → [`bundled_pdfium_candidate_paths`])
    /// must keep exactly its pre-part-A shape and order (JD6-A-005): one
    /// bundled layout for the current OS. The broader installer probing lives
    /// in the runtime-free resolver's own [`host_pdfium_candidate_paths`].
    #[test]
    fn the_corpus_candidate_list_keeps_its_pre_part_a_shape() {
        let dll = Pdfium::pdfium_platform_library_name();

        // macOS bundles put the library in `Contents/Frameworks`, beside the
        // `Contents/Resources` dir Tauri reports.
        #[cfg(target_os = "macos")]
        {
            let contents = PathBuf::from("install-root")
                .join("EntropIA Lite.app")
                .join("Contents");
            let mac_resource_dir = contents.join("Resources");
            assert_eq!(
                bundled_pdfium_candidate_paths(&mac_resource_dir, &dll),
                vec![contents.join("Frameworks").join(&dll)],
                "the macOS corpus list is the Frameworks layout, unchanged"
            );
        }
        // Lite/Pro Linux deb: `resources/pdfium/<dll>` under `/usr/lib/<productName>`.
        #[cfg(target_os = "linux")]
        {
            let flat_resource_dir = PathBuf::from("install-root");
            assert_eq!(
                bundled_pdfium_candidate_paths(&flat_resource_dir, &dll),
                vec![flat_resource_dir
                    .join("resources")
                    .join("pdfium")
                    .join(&dll)],
                "the Linux corpus list is the Lite layout, unchanged"
            );
        }
        // Pro + Lite Windows installers and the Store MSIX repack:
        // `resources/lib/<dll>` beside the exe.
        #[cfg(target_os = "windows")]
        {
            let flat_resource_dir = PathBuf::from("install-root");
            assert_eq!(
                bundled_pdfium_candidate_paths(&flat_resource_dir, &dll),
                vec![flat_resource_dir.join("resources").join("lib").join(&dll)],
                "the Windows corpus list is the resources/lib layout, unchanged"
            );
        }
    }

    /// The runtime-free resolver's own candidate list covers the layouts the
    /// installers ship for THIS host (JD5-B-005) — untagged dirs every host
    /// probes (`resources/pdfium/<dll>` Lite/Pro Linux, `resources/lib/<dll>`
    /// Pro Windows + `tauri dev`), the host's own `<os>-<arch>` subdir (legacy
    /// per-arch packs / dev checkouts), and the macOS Frameworks dir beside
    /// `Contents/Resources`.
    #[test]
    fn the_bundled_resolver_covers_the_host_layouts() {
        let dll = Pdfium::pdfium_platform_library_name();
        let contents = PathBuf::from("install-root")
            .join("EntropIA Lite.app")
            .join("Contents");
        let resource_dir = contents.join("Resources");
        let candidates = host_pdfium_candidate_paths(Some(&resource_dir), Path::new("manifest"));

        // Lite: `resources/pdfium/<dll>`.
        assert!(
            candidates.contains(&resource_dir.join("resources").join("pdfium").join(&dll)),
            "Lite layout resources/pdfium missing from {candidates:?}"
        );
        // Pro + Lite Windows installers and `tauri dev` (where the resource
        // dir is `target/debug`): `resources/lib/<dll>`.
        assert!(
            candidates.contains(&resource_dir.join("resources").join("lib").join(&dll)),
            "Pro Windows / dev layout resources/lib missing from {candidates:?}"
        );
        // Per-arch pack / dev checkout: `resources/lib/<host os>-<arch>/<dll>`
        // — the host's own subdir only. No installer ships it anymore.
        if let Some(platform) = host_platform_resource_dir() {
            assert!(
                candidates.contains(
                    &resource_dir
                        .join("resources")
                        .join("lib")
                        .join(platform)
                        .join(&dll)
                ),
                "per-arch pack layout resources/lib/{platform} missing from {candidates:?}"
            );
        }
        // macOS bundles put the library in `Contents/Frameworks`, beside the
        // `Contents/Resources` dir Tauri reports.
        #[cfg(target_os = "macos")]
        assert!(
            candidates.contains(&contents.join("Frameworks").join(&dll)),
            "macOS frameworks layout missing from {candidates:?}"
        );
    }

    /// One fake installer layout per host variant, injected as the resource
    /// dir: the resolver must return the library this host's variant ships.
    /// Nothing real is loaded — the fake files only need to exist.
    #[test]
    fn the_bundled_resolver_finds_the_host_layout_from_an_injected_resource_dir() {
        let dll = Pdfium::pdfium_platform_library_name();
        let manifest_dir = tempdir().expect("manifest dir");

        // Lite: resources/pdfium/<dll> under the resource dir.
        let lite = tempdir().expect("lite install");
        let lite_lib = lite.path().join("resources").join("pdfium").join(&dll);
        std::fs::create_dir_all(lite_lib.parent().expect("parent")).expect("mkdir");
        write_fake_native_library(&lite_lib);
        assert_eq!(
            resolve_bundled_pdfium_path(Some(lite.path()), manifest_dir.path()),
            Some(strip_windows_prefix(lite_lib)),
            "Lite layout"
        );

        // Pro Windows / dev (target/debug/resources/lib): resources/lib/<dll>.
        let windows = tempdir().expect("windows install");
        let windows_lib = windows.path().join("resources").join("lib").join(&dll);
        std::fs::create_dir_all(windows_lib.parent().expect("parent")).expect("mkdir");
        write_fake_native_library(&windows_lib);
        assert_eq!(
            resolve_bundled_pdfium_path(Some(windows.path()), manifest_dir.path()),
            Some(strip_windows_prefix(windows_lib)),
            "Pro Windows / dev layout"
        );

        // Per-arch pack / dev checkout: resources/lib/<host os>-<arch>/<dll>.
        if let Some(platform) = host_platform_resource_dir() {
            let linux = tempdir().expect("per-arch install");
            let linux_lib = linux
                .path()
                .join("resources")
                .join("lib")
                .join(platform)
                .join(&dll);
            std::fs::create_dir_all(linux_lib.parent().expect("parent")).expect("mkdir");
            write_fake_native_library(&linux_lib);
            assert_eq!(
                resolve_bundled_pdfium_path(Some(linux.path()), manifest_dir.path()),
                Some(strip_windows_prefix(linux_lib)),
                "per-arch pack layout"
            );
        }

        // Dev checkout: CARGO_MANIFEST_DIR/resources/lib/<dll>.
        let dev = tempdir().expect("dev checkout");
        let dev_lib = dev.path().join("resources").join("lib").join(&dll);
        std::fs::create_dir_all(dev_lib.parent().expect("parent")).expect("mkdir");
        write_fake_native_library(&dev_lib);
        assert_eq!(
            resolve_bundled_pdfium_path(None, dev.path()),
            Some(strip_windows_prefix(dev_lib)),
            "dev checkout layout"
        );
    }

    /// E-02: a text file named like the library (the 49-byte Linux fixture)
    /// must not be accepted just because it exists; the resolver logs it and
    /// keeps walking to the next candidate.
    #[test]
    fn the_bundled_resolver_skips_a_text_file_named_like_the_library() {
        let dll = Pdfium::pdfium_platform_library_name();
        let manifest_dir = tempdir().expect("manifest dir");
        let install = tempdir().expect("install dir");
        let text_stub = install.path().join("resources").join("pdfium").join(&dll);
        std::fs::create_dir_all(text_stub.parent().expect("parent")).expect("mkdir");
        std::fs::write(
            &text_stub,
            b"fixture bundled pdfium for linux resource audit\n",
        )
        .expect("write stub");
        let real = install.path().join("resources").join("lib").join(&dll);
        write_fake_native_library(&real);

        assert_eq!(
            resolve_bundled_pdfium_path(Some(install.path()), manifest_dir.path()),
            Some(strip_windows_prefix(real)),
            "the text stub must be skipped, not returned as the library"
        );
    }

    /// A native library (ELF magic, ≥ 1 MiB) is accepted in the first layout
    /// that carries one — later valid candidates never win over it.
    #[test]
    fn the_bundled_resolver_accepts_a_large_native_library() {
        let dll = Pdfium::pdfium_platform_library_name();
        let manifest_dir = tempdir().expect("manifest dir");
        let install = tempdir().expect("install dir");
        let lib = install.path().join("resources").join("pdfium").join(&dll);
        write_fake_native_library(&lib);
        write_fake_native_library(&install.path().join("resources").join("lib").join(&dll));

        assert_eq!(
            resolve_bundled_pdfium_path(Some(install.path()), manifest_dir.path()),
            Some(strip_windows_prefix(lib))
        );
    }

    /// A truncated native library (ELF magic but below the 1 MiB floor) is
    /// skipped like any other stub: the next candidate resolves.
    #[test]
    fn the_bundled_resolver_skips_a_truncated_native_library() {
        let dll = Pdfium::pdfium_platform_library_name();
        let manifest_dir = tempdir().expect("manifest dir");
        let install = tempdir().expect("install dir");
        let truncated = install.path().join("resources").join("pdfium").join(&dll);
        std::fs::create_dir_all(truncated.parent().expect("parent")).expect("mkdir");
        let mut bytes = vec![0u8; 4096];
        bytes[..4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
        std::fs::write(&truncated, bytes).expect("write truncated");

        let next = if let Some(platform) = host_platform_resource_dir() {
            install
                .path()
                .join("resources")
                .join("lib")
                .join(platform)
                .join(&dll)
        } else {
            install.path().join("resources").join("lib").join(&dll)
        };
        write_fake_native_library(&next);

        assert_eq!(
            resolve_bundled_pdfium_path(Some(install.path()), manifest_dir.path()),
            Some(strip_windows_prefix(next)),
            "a truncated ELF must be skipped for the next candidate"
        );
    }

    /// Every shared-object container pdfium-render can load passes the gate
    /// (ELF, PE, the four Mach-O orders and both fat orders); a short file or
    /// a text file never does.
    #[test]
    fn the_native_library_gate_recognizes_every_supported_container() {
        let dir = tempdir().expect("gate dir");
        let accepted: &[(&str, [u8; 4])] = &[
            ("elf", [0x7f, b'E', b'L', b'F']),
            ("pe", [b'M', b'Z', 0x90, 0x00]),
            ("macho32-be", [0xfe, 0xed, 0xfa, 0xce]),
            ("macho64-be", [0xfe, 0xed, 0xfa, 0xcf]),
            ("macho32-le", [0xce, 0xfa, 0xed, 0xfe]),
            ("macho64-le", [0xcf, 0xfa, 0xed, 0xfe]),
            ("fat-be", [0xca, 0xfe, 0xba, 0xbe]),
            ("fat-le", [0xbe, 0xba, 0xfe, 0xca]),
        ];
        for (name, magic) in accepted {
            let path = dir.path().join(name);
            let mut bytes = vec![0u8; MIN_NATIVE_LIBRARY_BYTES as usize];
            bytes[..4].copy_from_slice(magic);
            std::fs::write(&path, bytes).expect("write candidate");
            assert!(usable_native_library(&path), "{name} must pass the gate");
        }

        let text = dir.path().join("text");
        std::fs::write(&text, b"fixture bundled pdfium for linux resource audit\n")
            .expect("write text");
        assert!(
            !usable_native_library(&text),
            "a text file must not pass the gate"
        );

        let short = dir.path().join("short-elf");
        std::fs::write(&short, [0x7f, b'E', b'L', b'F']).expect("write short");
        assert!(
            !usable_native_library(&short),
            "an ELF below the size floor must not pass the gate"
        );

        let missing = dir.path().join("missing");
        assert!(
            !usable_native_library(&missing),
            "a missing candidate must not pass the gate"
        );
    }

    /// JD6-A-005: the runtime-free resolver must not shadow host-compatible
    /// libraries with foreign-architecture ones. In a mixed layout — an
    /// x86_64 platform-subdir lib beside the host's own — the host lib wins;
    /// where only the foreign lib exists the resolver reports absence (and
    /// the system library behind it), never the foreign path.
    #[test]
    fn the_bundled_resolver_prefers_the_host_lib_over_an_x86_64_one() {
        let dll = Pdfium::pdfium_platform_library_name();
        let manifest_dir = tempdir().expect("manifest dir");
        let host_platform = host_platform_resource_dir().expect("a host the installers ship");
        // A foreign platform dir that says x86_64: literally `linux-x86_64`
        // where the host is not that (the repo ships one), else
        // `windows-x86_64`.
        let foreign_platform = if host_platform == "linux-x86_64" {
            "windows-x86_64"
        } else {
            "linux-x86_64"
        };

        let mixed = tempdir().expect("mixed layout");
        let host_lib = mixed
            .path()
            .join("resources")
            .join("lib")
            .join(host_platform)
            .join(&dll);
        let foreign_lib = mixed
            .path()
            .join("resources")
            .join("lib")
            .join(foreign_platform)
            .join(&dll);
        for lib in [&host_lib, &foreign_lib] {
            write_fake_native_library(lib);
        }
        assert_eq!(
            resolve_bundled_pdfium_path(Some(mixed.path()), manifest_dir.path()),
            Some(strip_windows_prefix(host_lib)),
            "the host-architecture lib must win over the foreign x86_64 one"
        );

        let foreign_only = tempdir().expect("foreign-only layout");
        let foreign_only_lib = foreign_only
            .path()
            .join("resources")
            .join("lib")
            .join(foreign_platform)
            .join(&dll);
        std::fs::create_dir_all(foreign_only_lib.parent().expect("parent")).expect("mkdir");
        write_fake_native_library(&foreign_only_lib);
        assert_eq!(
            resolve_bundled_pdfium_path(Some(foreign_only.path()), manifest_dir.path()),
            None,
            "a foreign-architecture lib alone must not resolve: it would shadow the system library"
        );
    }

    /// Nothing bundled (Pro macOS ships no Pdfium): the resolver reports the
    /// absence — the reader then falls back to lopdf and logs it.
    #[test]
    fn the_resolver_reports_absence_when_nothing_is_bundled() {
        let install = tempdir().expect("install dir");
        let manifest_dir = tempdir().expect("manifest dir");
        let resource_dir = install.path().join("Contents").join("Resources");
        std::fs::create_dir_all(&resource_dir).expect("mkdir");

        assert_eq!(
            resolve_bundled_pdfium_path(Some(&resource_dir), manifest_dir.path()),
            None,
            "an empty install must report absence, not invent a path"
        );
        assert_eq!(
            resolve_bundled_pdfium_path(None, manifest_dir.path()),
            None,
            "an empty dev checkout must report absence too"
        );
    }

    /// JD6-B-001: where nothing is bundled the page render may fall back to
    /// an already-hydrated managed runtime copy of the library — and only
    /// that: the injected lookup is the single runtime call, the library must
    /// already be on disk, and nothing may bootstrap.
    #[test]
    fn the_page_render_falls_back_to_an_existing_managed_runtime_copy_without_bootstrapping() {
        let runtime_root = tempdir().expect("runtime root");
        let managed = runtime_root
            .path()
            .join("resources")
            .join("lib")
            .join(Pdfium::pdfium_platform_library_name());
        std::fs::create_dir_all(managed.parent().expect("parent")).expect("mkdir");
        write_fake_native_library(&managed);

        let calls = RefCell::new(Vec::new());
        let resolved = existing_managed_pdfium_path_with(|| {
            calls.borrow_mut().push("hydrated_runtime_root");
            Ok(Some(runtime_root.path().to_path_buf()))
        });
        assert_eq!(resolved, Some(strip_windows_prefix(managed)));
        assert_eq!(
            calls.borrow().as_slice(),
            &["hydrated_runtime_root"],
            "the hydrated root is the only runtime call — no bootstrap (JD6-B-001)"
        );

        // A runtime root without the library on disk: absence, not a path.
        let empty_root = tempdir().expect("empty runtime root");
        assert_eq!(
            existing_managed_pdfium_path_with(|| Ok(Some(empty_root.path().to_path_buf()))),
            None,
            "a runtime root without the library is absence"
        );
        assert_eq!(
            existing_managed_pdfium_path_with(|| Ok(None)),
            None,
            "no hydrated runtime at all is absence"
        );
        assert_eq!(
            existing_managed_pdfium_path_with(|| Err("runtime lookup failed".to_string())),
            None,
            "a runtime lookup error is absence, never a failure of the render path"
        );
    }

    /// The runtime-free resolver must never reach the ML runtime bootstrap:
    /// no background sync may trigger `RuntimeManager::ensure_ready_or_bootstrap`
    /// (JD4-B-001). Enforced by a source scan of the resolver chains.
    #[test]
    fn the_bundled_resolver_never_calls_the_ml_runtime_bootstrap() {
        let source =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/ocr/pdf.rs"))
                .expect("read pdf.rs");

        // The bundled resolver is strict: it does not reference the ML
        // runtime module at all.
        for fn_name in [
            "ensure_pdfium_path_without_runtime(",
            "ensure_pdfium_path_without_runtime_dir(",
            "ensure_cached_pdfium_path(",
            "resolve_bundled_pdfium_path(",
            "host_pdfium_candidate_paths(",
        ] {
            let body = rust_fn_body(&source, fn_name)
                .unwrap_or_else(|| panic!("{fn_name} must exist in ocr/pdf.rs"));
            for forbidden in ["RuntimeManager", "ensure_ready_or_bootstrap"] {
                assert!(
                    !body.contains(forbidden),
                    "{fn_name} must not reference {forbidden}:\n{body}"
                );
            }
        }
        // The page-render fallback may consult the ML runtime for an
        // already-hydrated copy, but never bootstrap (JD6-B-001).
        for fn_name in [
            "ensure_pdfium_path_with_hydrated_runtime(",
            "existing_managed_pdfium_path(",
            // No `(`: this one is generic (`<H>(...)`), and `rust_fn_body`
            // matches the signature prefix.
            "existing_managed_pdfium_path_with",
        ] {
            let body = rust_fn_body(&source, fn_name)
                .unwrap_or_else(|| panic!("{fn_name} must exist in ocr/pdf.rs"));
            assert!(
                !body.contains("ensure_ready_or_bootstrap"),
                "{fn_name} must not bootstrap the ML runtime:\n{body}"
            );
        }

        // The bibliography call sites must use the runtime-free resolver: the
        // selective OCR page renderer keeps its old pdfium path only through
        // the new resolver (JD5-A-001), with the hydrated-runtime fallback
        // (JD6-B-001) and never the runtime-bootstrapping one; app setup
        // resolves once at boot.
        let processing = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/bibliography/processing.rs"
        ))
        .expect("read processing.rs");
        let renderer = rust_fn_body(&processing, "render_page(&self")
            .expect("ProductionSelectiveOcr::render_page must exist");
        assert!(
            renderer.contains("ensure_pdfium_path_without_runtime"),
            "render_page must resolve pdfium through the runtime-free resolver:\n{renderer}"
        );
        assert!(
            renderer.contains("ensure_pdfium_path_with_hydrated_runtime"),
            "render_page may fall back to the hydrated managed runtime copy (JD6-B-001):\n{renderer}"
        );
        assert!(
            !renderer.contains("init_pdfium_path"),
            "render_page must not reach the runtime-bootstrapping resolver:\n{renderer}"
        );
        assert!(
            !renderer.contains("ensure_ready_or_bootstrap"),
            "render_page must never bootstrap the ML runtime:\n{renderer}"
        );

        let lib = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs"))
            .expect("read lib.rs");
        assert!(
            lib.contains("ensure_pdfium_path_without_runtime"),
            "app setup must resolve the bundled pdfium library at startup"
        );
    }

    /// A populated cache is answered as-is: the resolution runs once (app
    /// setup), and every later reader — the bibliography page reader, each
    /// rendered OCR page — trusts the cached decision without re-resolving.
    #[test]
    fn a_populated_pdfium_cache_is_never_resolved_again() {
        let cached_path = PathBuf::from("bundled").join("pdfium");
        let cache = Mutex::new(Some(cached_path.clone()));

        let resolved =
            ensure_cached_pdfium_path(&cache, || panic!("a populated cache must not re-resolve"));

        assert_eq!(resolved, Some(cached_path));
    }

    /// A cold cache resolves exactly once once a path is found and records
    /// it; where nothing exists the answer is honest absence, and the reader
    /// falls back.
    #[test]
    fn a_cold_pdfium_cache_resolves_once_and_reports_absence() {
        let calls = std::cell::Cell::new(0usize);
        let cache: Mutex<Option<PathBuf>> = Mutex::new(None);
        let found = PathBuf::from("bundled").join("pdfium");

        let first = ensure_cached_pdfium_path(&cache, || {
            calls.set(calls.get() + 1);
            Some(found.clone())
        });
        let second = ensure_cached_pdfium_path(&cache, || {
            calls.set(calls.get() + 1);
            Some(found.clone())
        });

        assert_eq!(first, Some(found.clone()));
        assert_eq!(second, Some(found), "the cached decision is answered");
        assert_eq!(calls.get(), 1, "the second read must not re-resolve");

        // Nothing bundled anywhere: absence is the answer, not an invented path.
        let empty: Mutex<Option<PathBuf>> = Mutex::new(None);
        assert_eq!(
            ensure_cached_pdfium_path(&empty, || None),
            None,
            "absence is the honest answer"
        );
    }

    /// Extracts the body of a top-level `fn` by brace depth. Good enough for
    /// rustfmt'd sources with no unbalanced braces in literals.
    fn rust_fn_body(source: &str, fn_signature: &str) -> Option<String> {
        let start = source.find(&format!("fn {fn_signature}"))?;
        let mut depth = 0usize;
        let mut opened = false;
        for (offset, ch) in source[start..].char_indices() {
            match ch {
                '{' => {
                    opened = true;
                    depth += 1;
                }
                '}' => {
                    depth = depth.saturating_sub(1);
                    if opened && depth == 0 {
                        return Some(source[start..start + offset + 1].to_string());
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// Loads the real library a bundle ships and renders a page with it. Opt-in:
    /// CI points `ENTROPIA_PDFIUM_PROBE_LIB` at the pinned download
    /// (apps/desktop/scripts/fetch-pdfium.sh) on every platform it bundles for.
    ///
    /// pdfium-render 0.9 binds one library per process, and an earlier test in
    /// this process may already have bound another copy; the probe therefore
    /// reruns itself in a fresh test process, where its bind is the first.
    #[test]
    fn pinned_pdfium_library_renders_a_pdf_page() {
        const CHILD_MARKER: &str = "ENTROPIA_PDFIUM_PROBE_CHILD";
        let Ok(lib) = std::env::var("ENTROPIA_PDFIUM_PROBE_LIB") else {
            println!("ENTROPIA_PDFIUM_PROBE_LIB unset; skipping");
            return;
        };
        if std::env::var_os(CHILD_MARKER).is_none() {
            let output = std::process::Command::new(std::env::current_exe().expect("test exe"))
                .args([
                    "ocr::pdf::tests::pinned_pdfium_library_renders_a_pdf_page",
                    "--exact",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(CHILD_MARKER, "1")
                .output()
                .expect("rerun the probe in a fresh process");
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                output.status.success() && stdout.contains("1 passed"),
                "pinned Pdfium probe failed in its own process
stdout:
{stdout}
stderr:
{stderr}"
            );
            return;
        }
        let bindings = Pdfium::bind_to_library(&lib).expect("bind pinned pdfium");
        let pdfium = Pdfium::new(bindings);
        let mut document = pdfium.create_new_pdf().expect("new pdf");
        document
            .pages_mut()
            .create_page_at_end(PdfPagePaperSize::a4())
            .expect("page 1");
        document
            .pages_mut()
            .create_page_at_end(PdfPagePaperSize::a4())
            .expect("page 2");
        let bytes = document.save_to_bytes().expect("save");
        drop(document);
        let loaded = pdfium.load_pdf_from_byte_slice(&bytes, None).expect("load");
        assert_eq!(loaded.pages().len(), 2);
        let page = loaded.pages().get(0).expect("page 0");
        let bitmap = page
            .render_with_config(&PdfRenderConfig::new().set_target_width(200))
            .expect("render");
        assert_eq!(bitmap.width(), 200);
    }

    #[test]
    fn empty_text_is_not_quality() {
        assert!(!is_quality_text(""));
    }

    #[test]
    fn short_garbled_text_is_not_quality() {
        let garbled = "!@#$%^&*()_+-=[]{}|;':\",./<>? abc 123";
        assert!(!is_quality_text(garbled));
    }

    #[test]
    fn normal_text_is_quality() {
        let text = "This is a perfectly normal paragraph of text that contains well over fifty alphanumeric characters and should pass the quality heuristic with ease.";
        assert!(is_quality_text(text));
    }

    // ── Garbled-text detector: custom-encoded fonts without ToUnicode ─────
    //
    // Two real garbled extractions from a user library: one font shifted by
    // a constant -31 ("3FWJTUB" = "Revista", "-VDIBZPSHBOJ[BDJO" =
    // "Luchayorganización"), one producing symbol soup
    // ("@QDK@BHlMDMSQDBK@RDNAQDQ@XONKgSHB@"). Both pages were classified
    // rich and embedded. The samples below are the garbled page texts,
    // with the quoted fragments verbatim.
    const GARBLED_SHIFTED_PAGE: &str = "3FWJTUB %JDJBMJ[BMF 4FQJFNCJ[BDJ %JSJF[B 1VCJPFT 4B[BDJ 4JFOUJGJDP -VDIBZPSHBOJ[BDJO 6PMJBM 1SJNFSB 4FSJF 5SBKBCPKP %FQBSBNFOUP %F 1TZDPMPHJ[BDJ";
    const GARBLED_SYMBOL_PAGE: &str = "@QDK@BHlMDMSQDBK@RDNAQDQ@XONKgSHB@ wKl@RDN@QDK@BHlMDMSQDBK gSHB@RDNAQDQ@XONK wDMSQDBK@RDN@BHlMDMSQDB";

    #[test]
    fn the_reported_garbled_pages_are_detected() {
        assert!(
            is_garbled_text(GARBLED_SHIFTED_PAGE),
            "the -31-shift page must be garbled: {GARBLED_SHIFTED_PAGE}"
        );
        assert!(
            is_garbled_text(GARBLED_SYMBOL_PAGE),
            "the symbol-soup page must be garbled: {GARBLED_SYMBOL_PAGE}"
        );
    }

    #[test]
    fn the_literal_garbled_fragments_are_detected() {
        assert!(is_garbled_text("3FWJTUB"));
        assert!(is_garbled_text("-VDIBZPSHBOJ[BDJO"));
        assert!(is_garbled_text("@QDK@BHlMDMSQDBK@RDNAQDQ@XONKgSHB@"));
    }

    #[test]
    fn normal_spanish_and_english_academic_text_is_not_garbled() {
        let spanish = "El presente trabajo analiza el efecto de la intervencion educativa sobre el rendimiento academico de los estudiantes de secundaria. Se utilizo un diseno cuasiexperimental con una muestra de 240 participantes distribuidos en dos grupos: control y experimental. Los resultados muestran mejoras significativas en comprension lectora (p < 0,01) y en motivacion escolar.";
        let english = "This paper presents a controlled study of bilingual reading comprehension across two instructional conditions. Participants completed standardized vocabulary and fluency measures before and after a twelve week intervention. Mixed effects models revealed a reliable main effect of condition, with no interaction involving prior proficiency (beta = 0.42, SE = 0.08).";
        assert!(!is_garbled_text(spanish), "{spanish}");
        assert!(!is_garbled_text(english), "{english}");
    }

    #[test]
    fn all_caps_titles_and_short_headings_are_not_garbled() {
        let title_page = "REVISTA DE PSICOLOGIA APLICADA A LA EDUCACION\nVOLUMEN XII - NUMERO 3 - SEPTIEMBRE 2019\nUNIVERSIDAD NACIONAL AUTONOMA DE MEXICO\nFACULTAD DE CIENCIAS SOCIALES";
        assert!(!is_garbled_text(title_page), "{title_page}");
        assert!(!is_garbled_text("STRENGTH AND LIMITS"));
        assert!(!is_garbled_text("RESULTADOS"));
    }

    #[test]
    fn tables_of_numbers_are_not_garbled() {
        let table = "Tabla 3\n12 45.6 789\n33 21.0 456\n17 90.2 321";
        assert!(!is_garbled_text(table), "{table}");
        assert!(!is_garbled_text("10.1016/j.bbr.2019.109315"));
    }

    #[test]
    fn references_with_dois_urls_and_emails_are_not_garbled() {
        let references = "Garcia, J. R., and Perez, M. (2019). Aprendizaje automatico en contextos educativos. Revista de Educacion, 45(2), 123-145. https://doi.org/10.1016/j.edurev.2019.05.003\nSmith, A. B., and Jones, C. D. (2021). Bilingual reading comprehension revisited. Journal of Applied Linguistics, 33(4), 512-530. https://doi.org/10.1080/02664623.2021.1876543\nCorrespondence: a.garcia@csic.es; see also https://www.sciencedirect.com/science/article/pii/S0149763419305291";
        assert!(!is_garbled_text(references), "{references}");
    }

    #[test]
    fn ligature_rich_text_is_not_garbled() {
        let ligatures = "The final flow of fluid in fluctuating fields (fluorine compounds) shows consistent effects; fissure patterns and flame dynamics were analysed with the aeolian model.";
        assert!(!is_garbled_text(ligatures), "{ligatures}");
    }

    #[test]
    fn garbled_text_is_never_quality_text() {
        assert!(!is_quality_text(GARBLED_SHIFTED_PAGE));
        assert!(!is_quality_text(GARBLED_SYMBOL_PAGE));
    }

    // ── Bibliography garble detector (B2, plan-texto-nativo 3.4) ──────────
    //
    // Three rules became four in v3 (detector-shredded-text), all pure
    // text statistics. Rule 1 (glued words) catches
    // the lopdf page layer that never saw a space; rule 2 (old OCR noise)
    // catches the dotted artifacts of old recognizers in SPACED text; rule
    // 3 (punctuation soup) catches the old typewritten-scan layers that
    // answer with punctuation instead of words; rule 4 (shredded text)
    // catches pages whose words came back shredded into 1-2 char fragments.
    // The p. 309 fixtures are
    // verbatim from one user library (Abulafia 1950, stored row and PDFium
    // read); the rest pin every false-positive shape the plan names.
    // `is_garbled_text`/`is_quality_text` above are a different detector for
    // raw glyph codes and must not change.

    /// Verbatim prefix of the stored `bibliographic_page_texts` row for
    /// Abulafia 1950, p. 309 (353 chars): lopdf glued the words.
    const GARBLED_BIBLIOGRAPHY_STORED_P309: &str =
        "ArrozElcultivodelarrozaligualqueeldelg\u{ed}.r'asoL haadquiridounincrementoe\
        xtraordinarioara\u{ed}zdela\u{fa}ltimaguerr-amundial;no a.l canaandolaproduc\
        ci\u{f3}nnacionalparacubrirlasnecesidadesdelconsumoin-terno,deb.\u{ed}.endo \
        r-ecur-r\u{ed}.r-ae\u{e9}l.laLmpor-tac\u{ed}.\u{f3}nparacu-br-\u{ed}.rlosd\
        \u{e9}ficitequeseproducen.Lasuperfi~iemediacultiv\u{e9}ldaconarrozparaelquin\
        quenio1939/40-1943/44fu\u{e9}de38.234Ha.";

    /// Verbatim 600-char excerpt of PDFium's read of the same page: the
    /// words are spaced again, but the old OCR layer leaves dotted noise
    /// behind ("g \u{ed}.r'as oL", "superfi~ie", "1943/4~\u{b7}").
    const GARBLED_BIBLIOGRAPHY_PDFIUM_P309: &str =
        "Arroz\u{a}El cultivo del arroz al igual que el del g \u{ed}.r'as oL\
        \u{a}ha adquirido un incremento extraordinario a ra\u{ed}z de\u{a}la \
        \u{fa}ltima gue rr-a mundial; no a.l canaando la producci\u{f3}n\u{a}n\
        acional para cubrir las necesidades del consumo in\u{2}terno, de b.\
        \u{ed}.endo r-ecur-r\u{ed}.r-ae \u{e9}l. la Lmpor-t ac \u{ed}.\u{f3}n \
        para cu\u{2}br-\u{ed}.r los d\u{e9}ficite que se producen.\u{a}La supe\
        rfi~ie media cultiv\u{e9}lda con arroz para el\u{a}quinquenio 1939/40 \
        - 1943/44 fu\u{e9} de 38.234 Ha ., y p_-\u{a}r a la cose cha 1943/44 d\
        e 52.272 hect\u{e1}reas; el rendi\u{2}miento medio del quinquenio indi\
        cado fu\u{e9} de 3.122 ki\u{2}logramos por hect\u{e1}rea, siendo del d\
        e le c os e cha 1943/4~\u{b7},\u{a}de 3.";

    /// Old OCR noise in text that still has its spaces: dotted and tilde
    /// artifacts inside words, on a real Spanish page shape.
    const OLD_OCR_NOISE_PARAGRAPH: &str = "Arroz El cultivo del arroz al igual que el del girasol ha adquirido un incremento extraordinario a raiz de la ultima guerra mundial; no al.cana.ndo la pro.ducc.ion nacional para cubrir las necesidades del consumo interno, deb.\u{ed}.endo r.ecu.rrir a la impor.tac.ion para cubrir los deficit que se producen. La superfi~ie media cultiv.ada con arroz para el quinquenio indicado fue de 38.234 Ha., y para la cosecha de 52.272 hectareas; el rendi.mien.to medio del quinquenio fue de 3.122 kilogramos por hectarea, siendodel de la cosecha 4~\u{b7}, de 3.340 kg. La produccion media fue de 104.230 toneladas, correspondiendo a la cosecha maxima de 161.000 toneladas. Ese volumen con alguna variacion se mantiene para las campafias siguientes, donde se ve que la campana siguientellega a 139,6 mil toneladas; en la 1945/46 el 157,9 mil toneladas; en la 1946/47 a 160,6 miltoneladas";

    #[test]
    fn the_stored_p309_page_is_flagged_by_the_glued_words_rule() {
        let flags = garbled_bibliography_flags(GARBLED_BIBLIOGRAPHY_STORED_P309);
        assert!(
            flags.glued_words,
            "rule 1 must flag the stored p. 309 text: {GARBLED_BIBLIOGRAPHY_STORED_P309}"
        );
        assert!(
            !flags.old_ocr_noise,
            "rule 2 is not what flags the stored p. 309 text"
        );
        assert!(is_garbled_bibliography_text(
            GARBLED_BIBLIOGRAPHY_STORED_P309
        ));
    }

    #[test]
    fn the_pdfium_read_of_p309_is_flagged_by_the_old_ocr_noise_rule() {
        // The plan's contract on the real pair: rule 1 flags the stored
        // glued text, rule 2 flags the same page once PDFium spaces it.
        let flags = garbled_bibliography_flags(GARBLED_BIBLIOGRAPHY_PDFIUM_P309);
        assert!(
            flags.old_ocr_noise,
            "rule 2 must flag the PDFium read of p. 309"
        );
        assert!(!flags.glued_words, "PDFium already spaced the words");
        assert!(is_garbled_bibliography_text(
            GARBLED_BIBLIOGRAPHY_PDFIUM_P309
        ));
    }

    #[test]
    fn old_ocr_noise_is_flagged_in_text_that_still_has_spaces() {
        let flags = garbled_bibliography_flags(OLD_OCR_NOISE_PARAGRAPH);
        assert!(
            flags.old_ocr_noise,
            "rule 2 must flag the dotted old-OCR paragraph"
        );
        assert!(!flags.glued_words, "the words here are not glued");
        assert!(is_garbled_bibliography_text(OLD_OCR_NOISE_PARAGRAPH));
    }

    #[test]
    fn clean_english_prose_with_compounds_and_contractions_is_not_flagged() {
        // Hyphens and apostrophes never count as noise, and no word run is
        // anywhere near 24 letters.
        let prose = "This state-of-the-art review examines how bilingual readers don't just translate words; they negotiate meaning across two lexical systems. Well-established findings -- e.g. the interaction between vocabulary size and reading fluency -- hold across the L1 and the L2, and it's been shown repeatedly that a reader's self-efficacy matters as much as raw comprehension. Section 3.2 discusses the trade-off between speed and accuracy; readers who slow down at clause boundaries make fewer inference errors, but they also report higher fatigue. The counter-argument, i.e. that speed drills damage comprehension, isn't supported by the controlled studies surveyed here. Overall, the evidence points to a balanced approach: extensive reading, targeted vocabulary work, and metacognitive strategy training, each contributing independently to the outcome measures.";
        assert!(!is_garbled_bibliography_text(prose), "{prose}");
    }

    #[test]
    fn reference_lists_with_links_dois_and_domains_are_not_flagged() {
        // Without the URL/DOI/email/domain drop the long link tokens would
        // drag rule 2 up past its threshold (the dotted host names).
        let references = "Garcia, J. R., and Perez, M. (2019). Aprendizaje automatico en contextos educativos. Revista de Educacion, 45(2), 123-145. https://doi.org/10.1016/j.edurev.2019.05.003\nSmith, A. B., and Jones, C. D. (2021). Bilingual reading comprehension revisited. Journal of Applied Linguistics, 33(4), 512-530. https://doi.org/10.1080/02664623.2021.1876543\nKumar, R. (2018). Archives and readers. Available at www.jstor.org/stable/26612345 (accessed 4 May 2022). doi:10.1086/26612345. Correspondence: a.garcia@csic.es.\nFurther data at https://dataverse.harvard.edu/dataset.xhtml?persistentId=hdl:1902.1/12345 and mirrored on en.wikipedia.org/wiki/Reading_comprehension; see also the repository at github.com/open-science/reading-corpus (documentation under docs/).";
        assert!(!is_garbled_bibliography_text(references), "{references}");
    }

    #[test]
    fn markdown_tables_are_not_flagged() {
        let table = "| Region | Yield (kg/ha) | Source |\n| --- | --- | --- |\n| Delta | 3.122 | jstor.org |\n| Coast | 3.340 | doi.org |\n| Valley | 2.980 | nara.gov |\n\nThe table above reports the survey averages; the row for Valley combines two seasons, 1939/40 and 1943/44, so the figures are not directly comparable with the others.";
        assert!(!is_garbled_bibliography_text(table), "{table}");
    }

    #[test]
    fn cjk_prose_without_spaces_is_not_flagged() {
        // Spaceless scripts have almost no Latin letters, so rule 1's
        // 80-letter floor keeps the detector away from them.
        let cjk = "\u{6c34}\u{7a3b}\u{683d}\u{57f9}\u{7684}\u{5386}\u{53f2}\u{53ef}\u{4ee5}\u{8ffd}\u{6eaf}\u{5230}\u{6570}\u{5343}\u{5e74}\u{524d}\u{3002}\u{957f}\u{6c5f}\u{4e2d}\u{4e0b}\u{6e38}\u{5730}\u{533a}\u{7684}\u{8003}\u{53e4}\u{8bc1}\u{636e}\u{8868}\u{660e}\u{ff0c}\u{53e4}\u{4eba}\u{5df2}\u{7ecf}\u{638c}\u{63e1}\u{4e86}\u{704c}\u{6e89}\u{4e0e}\u{80b2}\u{79cd}\u{6280}\u{672f}\u{3002}\u{65e5}\u{672c}\u{8a9e}\u{306e}\u{6587}\u{732e}\u{306b}\u{3088}\u{308c}\u{3070}\u{3001}\u{6c34}\u{7530}\u{306e}\u{7ba1}\u{7406}\u{306b}\u{306f}\u{7d30}\u{5fc3}\u{306e}\u{6ce8}\u{610f}\u{304c}\u{6c42}\u{3081}\u{3089}\u{308c}\u{308b}\u{3002}modern varieties \u{3068} traditional landraces \u{306f}\u{7523}\u{91cf}\u{3001}\u{6297}\u{75c5}\u{6027}\u{3068}\u{53e3}\u{611f}\u{306b}\u{660e}\u{697a}\u{306a}\u{5dee}\u{7570}\u{304c}\u{3042}\u{308b}\u{3002}";
        assert!(!is_garbled_bibliography_text(cjk), "{cjk}");
    }

    #[test]
    fn catalan_geminate_l_dot_l_is_not_flagged() {
        // Every l·l here is a Catalan geminate, not OCR noise; without that
        // exclusion this paragraph would flag rule 2.
        let catalan = "La confer\u{e8}ncia paral\u{b7}lela va presentar un excel\u{b7}lent treball sobre el paral\u{b7}lelisme cultural entre les comunitats costaneres. Els autors van argumentar que la traducci\u{f3} no \u{e9}s una operaci\u{f3} mec\u{e0}nica, sin\u{f3} un proc\u{e9}s de negociaci\u{f3} entre lleng\u{fc}es. La seva an\u{e0}lisi del paral\u{b7}lelisme textual va mostrar com els lectors catalans resolen les ambig\u{fc}itats l\u{e8}xiques amb estrat\u{e8}gies diferents de les dels castellans. Aquesta conclusi\u{f3} refor\u{e7}a la hip\u{f2}tesi inicial i obre noves l\u{ed}nies de recerca sobre l'adquisici\u{f3} l\u{e8}xica en entorns bilingues, on el contacte ling\u{fc}\u{ed}stic \u{e9}s constant i la interfer\u{e8}ncia es veu en paraules com col\u{b7}laboraci\u{f3}, il\u{b7}lustraci\u{f3}, paral\u{b7}lelament, excel\u{b7}lentment i col\u{b7}lecci\u{f3}.";
        assert!(!is_garbled_bibliography_text(catalan), "{catalan}");
    }

    #[test]
    fn dotted_abbreviations_are_not_flagged() {
        // Uppercase dotted abbreviations and e.g./i.e. never count as noise;
        // without those exclusions this page would flag rule 2.
        let abbreviations = "The N.A.T.O. council met in the U.S.A. to review the joint programme, e.g. the coastal survey, i.e. the 1952 transect, and the U.S. Navy archive kept in the capital. Delegations from the U.S.A., the N.A.T.O. offices and the E.U. commission attended. Notes were taken by the O.A.S. secretariat and the O.E.C.D. observers, who visited the U.S.A. again in June. The final report, circulated to the N.A.T.O. archives and the U.S. Navy library, summarises the programme, e.g. the survey results, i.e. the 1952 transect data. The U.S.A. delegation praised the O.E.C.D. review and the E.U. commission's contribution to the N.A.T.O. meeting held in the U.S.A. that autumn.";
        assert!(
            !is_garbled_bibliography_text(abbreviations),
            "{abbreviations}"
        );
    }

    #[test]
    fn each_rule_needs_its_minimum_evidence() {
        // Rule 1 below 80 Latin letters: silence.
        let short_glued = "ArrozElcultivodelarrozaligualqueeldelgirasoL";
        assert!(!garbled_bibliography_flags(short_glued).glued_words);
        // Rule 2 below its judged-token gate: silence (v2 judges from 10
        // tokens; v1 needed 40).
        let sparse_noise =
            "deb.\u{ed}.endo superfi~ie cultiv.ada r.ecu.rrir impor.tac.ion defi.cit cober.tura";
        assert!(!garbled_bibliography_flags(sparse_noise).old_ocr_noise);
        let doubled_noise = format!("{sparse_noise} {sparse_noise}");
        assert!(
            garbled_bibliography_flags(&doubled_noise).old_ocr_noise,
            "14 judged tokens clear the 10-token gate"
        );
        // Rule 3 below 20 whitespace tokens: silence, even at 15 % soup.
        let sparse_soup = format!("{} {}", ["\u{FFFD}"; 3].join(" "), ["x"; 16].join(" "));
        assert!(!is_garbled_bibliography_text(&sparse_soup));
    }

    #[test]
    fn the_rules_flag_exactly_at_their_thresholds() {
        // Rule 1: exactly half the Latin letters in a >24-letter run flags;
        // one letter less does not.
        let suffix = ["ab"; 25].join(" "); // 50 letters in short words
        assert!(garbled_bibliography_flags(&format!("{} {suffix}", "a".repeat(50))).glued_words);
        assert!(!garbled_bibliography_flags(&format!("{} {suffix} x", "a".repeat(49))).glued_words);
        // Rule 2 v2 thresholds at 10 % over judged tokens (v1 was 8 %):
        // 5 of 50 flags, one noisy token less does not. The clean tokens
        // carry no digits because v2 drops identifier-like tokens from the
        // judgement.
        let clean = ["palabralimpia"; 45].join(" ");
        let noisy = ["pq.rstu"; 5].join(" ");
        assert!(
            garbled_bibliography_flags(&format!("{noisy} {clean}")).old_ocr_noise,
            "5 of 50 is exactly 10 %"
        );
        let clean = ["palabralimpia"; 46].join(" ");
        let noisy = ["pq.rstu"; 4].join(" ");
        assert!(
            !garbled_bibliography_flags(&format!("{noisy} {clean}")).old_ocr_noise,
            "4 of 50 is below 10 %"
        );
        // Rule 3 thresholds at 15 % over whitespace tokens: 3 of 20 flags,
        // one soup token less does not.
        let soup = format!("{} {}", ["\u{FFFD}"; 3].join(" "), ["x"; 17].join(" "));
        assert!(
            garbled_bibliography_flags(&soup).punctuation_soup,
            "3 of 20 is exactly 15 %"
        );
        let soup = format!("{} {}", ["\u{FFFD}"; 2].join(" "), ["x"; 18].join(" "));
        assert!(
            !garbled_bibliography_flags(&soup).punctuation_soup,
            "2 of 20 is below 15 %"
        );
    }

    // ── Detector v2 sample corpus (odd/tasks/detector-old-ocr-noise) ─────
    //
    // Verbatim page samples from the prueba-sync archive: the old
    // typewritten-scan OCR layer of Abulafia 1950 (punctuation soup and
    // dotted noise with few whole words — v1's rule 2 never judged these
    // pages) and a shifted-glyph page fragment, plus the false-positive
    // shapes that must stay clean. Non-ASCII characters are written as Rust
    // escapes, exactly as the sample file records them.

    /// Abulafia 1950, p. 154 (verbatim sample): punctuation soup with few
    /// whole words.
    const ABULAFIA_PUNCTUATION_SOUP: &str = "154 . ' . , , . \" ......... , ..... .- ~,,,\" ... Q ~. \u{FFFD}Canad4.' \", .'. . .' .: ..... ..... \u{FFFD} _ ..... 1. . ~- ,... .... ~\"..' . ' . ~: \" ,.. . ,... 156 \" ~~. \" - \u{FFFD} ... ..,.- 4 r .'-;, . vador-e s Local.esy ,~\u{FFFD}t~rminq.l~5\u{FFFD} .deg~ano~: ~y,'~on un 'g'ran . .. 'volumen 'de manipuleo'.'";

    /// Abulafia 1950 (verbatim sample): old OCR noise in text that still has
    /// spaces and some whole words.
    const ABULAFIA_OLD_OCR_PROSE: &str = "Univeraiu4Naeicnt-.l de Buenos Aires Fa8ul~ad ~. Cien~ia' Eeom'.icaa \"EL PROBLEMA DEL YUTE\" Tesis para optar altiecterad.o 0-1'1 Ciencias Eeen'llicas David Abulafia Buenos Aires, agoste 1950. Aae del Libertaaer General Sa.n.~art!n Introduccion P~...rte PrelUlliIl~r Con~ideraciones~ener~les i 2 - Yute en r<>..n!a y .rpiller~. El yute en. el m~rc~do intorn~c~onal pueden estimarse en alrededor de l4millones de yardas de .rpillera";

    /// A shifted-glyph font's page fragment (verbatim sample): 15 whitespace
    /// tokens of punctuation soup.
    const SHIFTED_GLYPH_SOUP: &str =
        "\u{2019}% 7+ 0154+ . A 8; \u{2019} % -+ 7+ J+ G: 4 5E+ %A$$\u{2019}+$51+515=$9+";

    /// A page whose text decode failed (verbatim shape): replacement
    /// characters alone and glued inside words.
    const REPLACEMENT_CHARACTER_BODY: &str = "\u{FFFD} recei\u{FFFD}ed \u{FFFD} pro\u{FFFD}ramme \u{FFFD} docu\u{FFFD}ent \u{FFFD} la\u{FFFD}guage \u{FFFD} \u{FFFD}isible \u{FFFD} i\u{FFFD}age \u{FFFD} co\u{FFFD}plex \u{FFFD} te\u{FFFD}tual \u{FFFD} gra\u{FFFD}ar \u{FFFD} stru\u{FFFD}ture \u{FFFD} \u{FFFD}";

    /// TOC page line (verbatim sample): dot leaders must never count.
    const CLEAN_TOC_LINE: &str = "3.3.2 Contributors . . . . . . . . . . . . . . . . 32 / 3.3.3 Task Design . . . . . . . . . . . . . . 33";

    /// Math prose (verbatim sample): lone parens, commas and operators.
    const CLEAN_MATH_LINE: &str = "side of a i ) would incur a larger and more rapidly increasing loss. The objective is thus the sum of these surrogate losses at all points ( x i , c i ) . Let D = { z : f ( z ; w ) \u{2264} 0 } . According to";

    /// Reference-list fragment (verbatim sample): identifiers with slashes,
    /// colons, dots and digits.
    const CLEAN_REFS_LINE: &str = "CoRR abs/1609.04836. arXiv:1609.04836. (2016) 46. Krizhevsky, A.: One weird trick. doi: 10.1093/geronb/gbx014";

    /// Clean prose carrying every shape that must never count as noise
    /// (verbatim sample): dotted abbreviations, e.g./i.e., an apostrophe, a
    /// hyphenated compound, Mc/De names and the Catalan geminate.
    const CLEAN_PROSE_FRAGMENT: &str =
        "U.S.A., e.g., l'adquisici\u{00F3}, state-of-the-art, McDonald, DeLuca, paral\u{00B7}lel";

    #[test]
    fn the_abulafia_punctuation_soup_sample_is_flagged() {
        // One sample already clears rule 3's 20-whitespace-token gate; the
        // repeated page body flags the same way.
        let flags = garbled_bibliography_flags(ABULAFIA_PUNCTUATION_SOUP);
        assert!(flags.punctuation_soup, "{ABULAFIA_PUNCTUATION_SOUP}");
        let body = format!("{ABULAFIA_PUNCTUATION_SOUP} {ABULAFIA_PUNCTUATION_SOUP}");
        assert!(is_garbled_bibliography_text(&body), "{body}");
    }

    #[test]
    fn the_abulafia_old_ocr_prose_sample_is_flagged_by_the_noise_rule() {
        // One sample already clears rule 2 v2's 10-judged-token gate; v1
        // needed 40 and kept this page native.
        let flags = garbled_bibliography_flags(ABULAFIA_OLD_OCR_PROSE);
        assert!(flags.old_ocr_noise, "{ABULAFIA_OLD_OCR_PROSE}");
        let body = format!("{ABULAFIA_OLD_OCR_PROSE} {ABULAFIA_OLD_OCR_PROSE}");
        assert!(is_garbled_bibliography_text(&body), "{body}");
    }

    #[test]
    fn the_shifted_glyph_soup_sample_is_flagged() {
        // The sample holds 15 whitespace tokens; repeated it clears rule 3's
        // 20-token gate and flags.
        let body = format!("{SHIFTED_GLYPH_SOUP} {SHIFTED_GLYPH_SOUP}");
        assert!(garbled_bibliography_flags(&body).punctuation_soup, "{body}");
        assert!(is_garbled_bibliography_text(&body), "{body}");
    }

    #[test]
    fn a_replacement_character_heavy_body_is_flagged() {
        // Every word carries a U+FFFD (rule 2's replacement-character noise),
        // and the lone U+FFFD tokens are quote-or-tilde-like soup (rule 3).
        let flags = garbled_bibliography_flags(REPLACEMENT_CHARACTER_BODY);
        assert!(flags.old_ocr_noise, "every word carries a U+FFFD");
        assert!(flags.punctuation_soup, "the lone U+FFFD tokens are soup");
        assert!(is_garbled_bibliography_text(REPLACEMENT_CHARACTER_BODY));
    }

    #[test]
    fn toc_dot_leaders_are_rule_4s_documented_false_positive() {
        // Rules 1-3 stay silent on the dot-leader page, but every lone dot
        // is a shred token and rule 4 flags it: the documented accepted
        // false positive of odd/tasks/detector-shredded-text ("TOC
        // dot-leader and number-table pages as accepted false positives —
        // GLM reads those fine; the owner accepts the overtreatment").
        let page = [CLEAN_TOC_LINE; 8].join("\n");
        let flags = garbled_bibliography_flags(&page);
        assert!(!flags.glued_words, "{page}");
        assert!(!flags.old_ocr_noise, "{page}");
        assert!(!flags.punctuation_soup, "{page}");
        assert!(flags.shredded_text, "{page}");
        assert!(is_garbled_bibliography_text(&page), "{page}");
    }

    #[test]
    fn math_prose_stays_clean() {
        let page = [CLEAN_MATH_LINE; 3].join(" ");
        assert!(!is_garbled_bibliography_text(&page), "{page}");
    }

    #[test]
    fn reference_fragments_stay_clean() {
        let page = [CLEAN_REFS_LINE; 3].join(" ");
        assert!(!is_garbled_bibliography_text(&page), "{page}");
    }

    #[test]
    fn code_identifiers_in_born_digital_prose_stay_clean() {
        // Cut from a born-digital paper the v2 measurement flagged through
        // camelCase identifiers; such pages must stay native, not go to OCR.
        let page = "The model resets the accumulated income (accIncome) to zero, and increase by one their number of lootings (nmrOfLootings). Due to looting, however, an Enterprise may flee from the RebelGroup territory.";
        assert!(!is_garbled_bibliography_text(page), "{page}");
    }

    #[test]
    fn the_clean_prose_fragment_stays_clean_inside_spanish_and_english_paragraphs() {
        let spanish = format!("El estado de la cuesti\u{f3}n se mantiene estable desde entonces: {CLEAN_PROSE_FRAGMENT} aparecen en el mismo orden en que los cita el autor, y el lector no encuentra aqu\u{ed} m\u{e1}s que prosa acad\u{e9}mica corriente, con comas, puntos y par\u{e9}ntesis bien usados. La investigaci\u{f3}n sobre lectura biling\u{fc}e contin\u{fa}a, con muestras grandes y m\u{e9}todos claros, sin ruido de reconocimiento \u{f3}ptico ni palabras pegadas en ninguna l\u{ed}nea del cap\u{ed}tulo.");
        let english = format!("The state of the art remains steady: {CLEAN_PROSE_FRAGMENT} all appear here in the order the author cites them, and the reader finds nothing but ordinary academic prose, with commas, periods and parentheses used properly. Research on bilingual reading continues with large samples and clear methods, and no page of the chapter shows optical character recognition noise or glued words.");
        assert!(!is_garbled_bibliography_text(&spanish), "{spanish}");
        assert!(!is_garbled_bibliography_text(&english), "{english}");
    }

    // ── Detector v3 sample corpus (odd/tasks/detector-shredded-text) ────
    //
    // Pages whose words came back shredded into 1-2 char fragments: the
    // Abulafia 1950 rich rows v2 kept native (rule 2 never reached its
    // judged-token gate and rule 3 excludes single repeated chars), plus
    // the spaced-letter damage found in other works. Quoted fragments are
    // verbatim from the measurement samples.

    /// Abulafia 1950, p. 661 (verbatim sample): a shredded table page —
    /// garbage words ("CU<!Idro", "hilados.Producc/onh7…") in a stream of
    /// 1-2 char fragments. v2 kept it native (13 % soup, 0 noisy).
    const ABULAFIA_SHRED_P661: &str = "CU<!Idro N~ 9 YUTE Sogas hilados.Producc/onh7EnSLlslen/. /NI)/AB/?/lAN/CA Desd9 ABRIl. de /932 - MA~:Zo de /94.2. 1-:> I-=:::::: I~ <~ \"\"V --p. '--. L- - \u{a1} :2-===- V ----";

    /// Abulafia 1950, p. 601 (verbatim sample, the whole 29-token page):
    /// same damage with more shred than word. v2 kept it native (10 %
    /// soup, 0 noisy).
    const ABULAFIA_SHRED_P601: &str = "Cuadro Nf:14 I'.U .. .} Vl I YUTE $upe,.r/cie culfiv~oJ.:y en FORMOSA A\u{f1}os 1909-1.944 6/6 6()61 : \\ -<l-----~ 1\"--'r---r--r-, , I I I 1< -, /' \\ I~";

    /// The recognizable leftovers of shredded Abulafia pages (verbatim
    /// excerpts) between verbatim table rows of 1-2 char fragments ("tables
    /// of `r--- \u{a1} I , i -=\"`").
    const ABULAFIA_SHRED_LEFTOVERS: &str = "lJIanufacturas de yute: Importaciones, reexportaciones e Importaciones netas r--- \u{a1} I , i -=\" r--- \u{a1} I , i -=\" J.mport.a- Calen- Impor- ciones r--- \u{a1} I , i -=\" r--- \u{a1} I , i -=\" Cuadro N~7 G2Il yute: Producc/o'n r--- \u{a1} I , i -=\" r--- \u{a1} I , i -=\"";

    /// Spaced-letter damage (verbatim shape): a whole line comes back with
    /// every letter in its own token ("una tesis de licenciatura").
    const SPACED_LETTER_DAMAGE: &str = "u n a t e s i s d e l i c e n c i a t u r a";

    #[test]
    fn shredded_abulafia_fragments_are_flagged() {
        // Each fragment alone sits under rule 4's 30-token gate; repeated
        // the page reads as the shredded text it is.
        let body = format!("{ABULAFIA_SHRED_P661} {ABULAFIA_SHRED_P661}");
        assert!(garbled_bibliography_flags(&body).shredded_text, "{body}");
        assert!(is_garbled_bibliography_text(&body), "{body}");
        let body = format!("{ABULAFIA_SHRED_P601} {ABULAFIA_SHRED_P601}");
        assert!(garbled_bibliography_flags(&body).shredded_text, "{body}");
        assert!(is_garbled_bibliography_text(&body), "{body}");
        let flags = garbled_bibliography_flags(ABULAFIA_SHRED_LEFTOVERS);
        assert!(flags.shredded_text, "{ABULAFIA_SHRED_LEFTOVERS}");
        assert!(
            is_garbled_bibliography_text(ABULAFIA_SHRED_LEFTOVERS),
            "{ABULAFIA_SHRED_LEFTOVERS}"
        );
    }

    #[test]
    fn spaced_letter_damage_is_flagged() {
        // 22 shred tokens alone; repeated they clear the 30-token gate and
        // the page goes to OCR instead of staying native.
        let body = format!("{SPACED_LETTER_DAMAGE} {SPACED_LETTER_DAMAGE}");
        assert!(garbled_bibliography_flags(&body).shredded_text, "{body}");
        assert!(is_garbled_bibliography_text(&body), "{body}");
    }

    #[test]
    fn the_v2_flagged_glyph_shift_page_keeps_flagging() {
        // The shifted-glyph font page v2 flags via rule 3 must still flag
        // under v3.
        let body = format!("{SHIFTED_GLYPH_SOUP} {SHIFTED_GLYPH_SOUP}");
        assert!(is_garbled_bibliography_text(&body), "{body}");
    }

    #[test]
    fn ordinary_spanish_and_english_prose_are_not_shredded() {
        let spanish = "El presente trabajo analiza el efecto de la intervenci\u{f3}n educativa sobre el rendimiento acad\u{e9}mico de los estudiantes de secundaria. Se utiliz\u{f3} un dise\u{f1}o cuasiexperimental con una muestra de 240 participantes distribuidos en dos grupos: control y experimental. Los resultados muestran mejoras significativas en comprensi\u{f3}n lectora y en motivaci\u{f3}n escolar, con p < 0,01 en las dos medidas.";
        let english = "This paper presents a controlled study of bilingual reading comprehension across two instructional conditions. Participants completed standardized vocabulary and fluency measures before and after a twelve week intervention. Mixed effects models revealed a reliable main effect of condition, with no interaction involving prior proficiency (beta = 0.42, SE = 0.08).";
        assert!(
            !garbled_bibliography_flags(spanish).shredded_text,
            "{spanish}"
        );
        assert!(
            !garbled_bibliography_flags(english).shredded_text,
            "{english}"
        );
        assert!(!is_garbled_bibliography_text(spanish), "{spanish}");
        assert!(!is_garbled_bibliography_text(english), "{english}");
    }

    #[test]
    fn a_short_page_of_garbage_stays_unjudged() {
        // ABULAFIA_SHRED_P601 is the whole 29-token page: one token under
        // rule 4's 30-token gate, so it stays unjudged even though every
        // ratio would flag it.
        assert!(
            !garbled_bibliography_flags(ABULAFIA_SHRED_P601).shredded_text,
            "{ABULAFIA_SHRED_P601}"
        );
        assert!(
            !is_garbled_bibliography_text(ABULAFIA_SHRED_P601),
            "{ABULAFIA_SHRED_P601}"
        );
    }

    #[test]
    fn rule_4_flags_exactly_at_its_thresholds() {
        // Gate: 29 whitespace tokens stay unjudged, 30 judge.
        let short = ["x"; 29].join(" ");
        assert!(!garbled_bibliography_flags(&short).shredded_text);
        let long = ["x"; 30].join(" ");
        assert!(garbled_bibliography_flags(&long).shredded_text);
        // Word line, strict: 9 words of 30 is exactly 30 % and does not
        // flag; one word less does. The shred line is satisfied in both.
        let words = ["palabra"; 9].join(" ");
        let mixed = format!("{words} {}", ["x"; 21].join(" "));
        assert!(
            !garbled_bibliography_flags(&mixed).shredded_text,
            "9 of 30 words is exactly 30 %"
        );
        let words = ["palabra"; 8].join(" ");
        let mixed = format!("{words} {}", ["x"; 22].join(" "));
        assert!(
            garbled_bibliography_flags(&mixed).shredded_text,
            "8 of 30 words is under 30 %"
        );
        // Shred line: 5 shreds of 30 is past 15 % (500 >= 450), 4 is below
        // (400 < 450). `---` is neutral: 3 chars, no letters.
        let mixed = format!(
            "{} {} {}",
            ["palabra"; 8].join(" "),
            ["x"; 5].join(" "),
            ["---"; 17].join(" ")
        );
        assert!(
            garbled_bibliography_flags(&mixed).shredded_text,
            "5 shreds of 30 is past 15 %"
        );
        let mixed = format!(
            "{} {} {}",
            ["palabra"; 8].join(" "),
            ["x"; 4].join(" "),
            ["---"; 18].join(" ")
        );
        assert!(
            !garbled_bibliography_flags(&mixed).shredded_text,
            "4 shreds of 30 is below 15 %"
        );
    }

    #[test]
    fn digit_number_tables_stay_clean() {
        // Plain digit rows are no shreds (the all-digit exclusion) and no
        // words, so rule 4 stays quiet however long the table runs. (Rows
        // with lone punctuation separators between the figures are the
        // accepted false positive of the measurement, like the TOC dots.)
        let page = ["12 45.6 789 33 21.0 456"; 12].join("\n");
        assert!(!garbled_bibliography_flags(&page).shredded_text, "{page}");
        assert!(!is_garbled_bibliography_text(&page), "{page}");
    }

    /// get_pdfium() must never panic — it should return Err when the native
    /// library is unavailable. This test runs in CI where pdfium.dll is often
    /// absent, so it exercises the unhappy path.
    #[test]
    fn get_pdfium_returns_error_without_native_library() {
        // If pdfium is installed, this will succeed — that's fine, we only
        // assert that it doesn't panic. If it's not installed, it must return Err.
        let result = get_pdfium();
        // Either outcome is acceptable; the important thing is NO PANIC.
        // When the library is missing, the error message must mention Pdfium.
        if let Err(msg) = &result {
            assert!(
                msg.contains("Pdfium") || msg.contains("pdfium"),
                "Error message should reference the Pdfium library, got: {msg}"
            );
        }
    }

    /// pdf_page_count requires the pdfium native library which may not be
    /// available in unit test environments. Marked as ignored.
    #[test]
    #[ignore]
    fn pdf_page_count_invalid_bytes() {
        // Invalid PDF bytes should return an error, not panic
        let result = pdf_page_count(b"not a pdf");
        assert!(result.is_err(), "Expected error for invalid PDF bytes");
    }

    /// render_pdf_thumbnail requires the pdfium native library which may not be
    /// available in unit test environments. Marked as ignored.
    #[test]
    #[ignore]
    fn render_pdf_thumbnail_invalid_bytes() {
        // Invalid PDF bytes should return an error, not panic
        let result = render_pdf_thumbnail(b"not a pdf");
        assert!(
            result.is_err(),
            "Expected error for invalid PDF bytes in thumbnail"
        );
    }

    #[test]
    fn render_pdf_thumbnail_empty_bytes() {
        // Empty bytes should return an error (no pdfium needed for this check)
        let result = render_pdf_thumbnail(b"");
        assert!(result.is_err(), "Expected error for empty PDF bytes");
    }

    #[test]
    fn test_strip_windows_prefix() {
        // No prefix — should return unchanged
        let path = PathBuf::from(r"C:\Users\test\file.dll");
        assert_eq!(strip_windows_prefix(path.clone()), path);

        // With prefix — should strip it
        let prefixed = PathBuf::from(r"\\?\C:\Users\test\file.dll");
        let stripped = strip_windows_prefix(prefixed);
        assert_eq!(stripped, PathBuf::from(r"C:\Users\test\file.dll"));

        // Empty path — should be fine
        let empty = PathBuf::from("");
        assert_eq!(strip_windows_prefix(empty.clone()), empty);
    }

    #[test]
    fn test_dll_name_display() {
        // Just verify it returns a non-empty string
        let name = dll_name_display();
        assert!(
            !name.is_empty(),
            "dll_name_display should return a non-empty string"
        );
        assert!(
            name.contains("pdfium") || name.contains("Pdfium"),
            "dll_name_display should contain 'pdfium', got: {name}"
        );
    }

    #[test]
    fn pdfium_runtime_resolution_bootstraps_before_managed_lib_lookup() {
        let calls = RefCell::new(Vec::new());
        let expected = PathBuf::from("/tmp/runtime-ready");

        let resolved = managed_runtime_root_for_pdfium_with(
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
    fn pdfium_runtime_resolution_respects_blocked_bootstrap_status() {
        let calls = RefCell::new(Vec::new());

        let resolved = managed_runtime_root_for_pdfium_with(
            || {
                calls.borrow_mut().push("ensure_ready");
                Ok(RuntimeStatus {
                    state: RuntimeState::BlockedOffline,
                    pack_version: Some("2026.05.0".to_string()),
                    repair_needed: false,
                    repair_available: false,
                    summary: "Bootstrap offline".to_string(),
                    blocked_capabilities: vec![RuntimeCapability::Ocr],
                    details: vec!["offline".to_string()],
                    guidance: vec!["Reintentá".to_string()],
                    bootstrap_eligible: true,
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
        .expect("blocked bootstrap should degrade gracefully");

        assert_eq!(resolved, None);
        assert_eq!(calls.into_inner(), vec!["ensure_ready"]);
    }

    #[test]
    fn page_image_encoding_downscales_to_the_requested_limit() {
        let image = DynamicImage::ImageRgba8(RgbaImage::from_fn(128, 128, |x, y| {
            let value = ((x.wrapping_mul(31) ^ y.wrapping_mul(17)) & 0xff) as u8;
            Rgba([value, value.wrapping_add(79), value.wrapping_add(151), 255])
        }));

        let encoded = encode_png_with_max_size(&image, 1024).expect("bounded PNG");
        let decoded = image::load_from_memory(&encoded).expect("decode bounded PNG");

        assert!(encoded.len() <= 1024);
        assert!(decoded.width() < image.width());
        assert_eq!(decoded.width() * 128, decoded.height() * 128);
    }

    #[test]
    fn page_image_encoding_fails_when_no_valid_size_exists() {
        let image = DynamicImage::ImageRgba8(RgbaImage::new(1, 1));

        let error = encode_png_with_max_size(&image, 0).expect_err("zero-byte limit must fail");

        assert!(error.contains("0 byte limit even at 1x1 pixels"));
    }

    #[test]
    fn normalized_crop_bounds_rebase_the_visible_region_to_its_own_dimensions() {
        assert_eq!(
            normalized_crop_bounds(1000, 2000, 0.2, 0.25, 0.5, 0.4).expect("valid crop"),
            (200, 500, 500, 800)
        );
    }

    #[test]
    fn normalized_crop_bounds_reject_regions_outside_the_page() {
        let error = normalized_crop_bounds(1000, 2000, 0.8, 0.1, 0.3, 0.5)
            .expect_err("out-of-page crop must fail");

        assert!(error.contains("normalized region"));
    }

    #[test]
    fn pdf_edit_rotation_uses_the_viewport_orientation() {
        let image = DynamicImage::ImageRgba8(RgbaImage::from_pixel(4, 2, Rgba([10, 20, 30, 255])));

        let rotated = rotate_pdf_edit_image(image, 90.0).expect("quarter turn");

        assert_eq!(rotated.dimensions(), (2, 4));
    }

    #[test]
    fn quarter_turn_pdf_rotation_preserves_the_page_dictionary() {
        let source = one_page_pdf_bytes(595, 842);

        let rotated =
            rotate_pdf_page_quarter_turns_to_bytes(&source, 0, 450).expect("lossless quarter turn");
        let document = Document::load_mem(&rotated).expect("parse rotated PDF");
        let page_id = *document.get_pages().values().next().expect("page id");
        let page = document.get_dictionary(page_id).expect("page dictionary");

        assert_eq!(page.get(b"Rotate").expect("rotation"), &Object::Integer(90));
        assert_eq!(
            page.get(b"MediaBox").expect("media box"),
            &Object::Array(vec![0.into(), 0.into(), 595.into(), 842.into()])
        );
    }

    #[test]
    fn quarter_turn_pdf_rotation_composes_with_inherited_rotation() {
        let mut source = Document::load_mem(&one_page_pdf_bytes(595, 842)).expect("parse PDF");
        let page_id = *source.get_pages().values().next().expect("page id");
        let parent_id = source
            .get_dictionary(page_id)
            .expect("page dictionary")
            .get(b"Parent")
            .and_then(Object::as_reference)
            .expect("page parent");
        source
            .get_object_mut(parent_id)
            .expect("pages object")
            .as_dict_mut()
            .expect("pages dictionary")
            .set("Rotate", Object::Integer(90));
        let mut source_bytes = Vec::new();
        source.save_to(&mut source_bytes).expect("serialize PDF");

        let rotated = rotate_pdf_page_quarter_turns_to_bytes(&source_bytes, 0, 90)
            .expect("composed quarter turn");
        let document = Document::load_mem(&rotated).expect("parse rotated PDF");
        let page_id = *document.get_pages().values().next().expect("page id");

        assert_eq!(
            document
                .get_dictionary(page_id)
                .expect("page dictionary")
                .get(b"Rotate")
                .expect("page rotation"),
            &Object::Integer(180)
        );
    }

    #[test]
    fn pdf_edit_erasure_uses_normalized_viewport_coordinates() {
        let mut image = RgbaImage::from_pixel(4, 4, Rgba([10, 20, 30, 255]));

        erase_pdf_image_region(
            &mut image,
            NormalizedPdfRegion {
                x: 0.25,
                y: 0.5,
                width: 0.5,
                height: 0.25,
            },
        )
        .expect("erase region");

        assert_eq!(*image.get_pixel(0, 2), Rgba([10, 20, 30, 255]));
        assert_eq!(*image.get_pixel(1, 2), Rgba([255, 255, 255, 255]));
        assert_eq!(*image.get_pixel(2, 2), Rgba([255, 255, 255, 255]));
        assert_eq!(*image.get_pixel(3, 2), Rgba([10, 20, 30, 255]));
    }

    #[test]
    fn pdf_edit_composes_existing_crop_rotation_and_new_viewport_crop() {
        let image = DynamicImage::ImageRgba8(RgbaImage::from_pixel(8, 4, Rgba([10, 20, 30, 255])));

        let edited = apply_pdf_page_edit(
            image,
            90.0,
            Some(NormalizedPdfRegion {
                x: 0.25,
                y: 0.0,
                width: 0.5,
                height: 1.0,
            }),
            &[],
            PdfPageEdit::Crop(NormalizedPdfRegion {
                x: 0.0,
                y: 0.0,
                width: 0.5,
                height: 1.0,
            }),
        )
        .expect("composed PDF edit");

        assert_eq!(edited.dimensions(), (2, 4));
    }

    #[test]
    fn rendered_page_image_limit_is_ten_decimal_megabytes() {
        assert_eq!(MAX_RENDERED_PAGE_IMAGE_BYTES, 10_000_000);
    }

    struct FakeRenderedPageSource {
        pages: Vec<Vec<u8>>,
        count_calls: usize,
        render_calls: Vec<usize>,
        completed_pages: Rc<RefCell<Vec<usize>>>,
    }

    impl FakeRenderedPageSource {
        fn new(pages: Vec<Vec<u8>>) -> Self {
            Self {
                pages,
                count_calls: 0,
                render_calls: Vec::new(),
                completed_pages: Rc::new(RefCell::new(Vec::new())),
            }
        }
    }

    impl RenderedPageSource for FakeRenderedPageSource {
        fn page_count(&mut self) -> Result<usize, String> {
            self.count_calls += 1;
            Ok(self.pages.len())
        }

        fn render_page(&mut self, index: usize) -> Result<Vec<u8>, String> {
            if index > 0 && self.completed_pages.borrow().last() != Some(&(index - 1)) {
                return Err(format!(
                    "page {} rendered before page {} was consumed",
                    index,
                    index - 1
                ));
            }

            self.render_calls.push(index);
            Ok(self.pages[index].clone())
        }
    }

    #[test]
    fn visit_rendered_pages_counts_once_and_consumes_each_page_before_rendering_the_next() {
        let mut source = FakeRenderedPageSource::new(vec![vec![0], vec![1], vec![2]]);
        let mut observed = Vec::new();
        let completed_pages = Rc::clone(&source.completed_pages);

        let count = visit_rendered_pages(&mut source, |index, page_count, png| {
            observed.push((index, page_count, png[0]));
            completed_pages.borrow_mut().push(index);
            Ok(())
        })
        .expect("traversal succeeds");

        assert_eq!(count, 3);
        assert_eq!(source.count_calls, 1);
        assert_eq!(source.render_calls, vec![0, 1, 2]);
        assert_eq!(observed, vec![(0, 3, 0), (1, 3, 1), (2, 3, 2)]);
    }

    #[test]
    fn visit_rendered_pages_returns_zero_without_invoking_the_visitor_for_an_empty_source() {
        let mut source = FakeRenderedPageSource::new(vec![]);
        let mut visitor_calls = 0;

        let count = visit_rendered_pages(&mut source, |_, _, _| {
            visitor_calls += 1;
            Ok(())
        })
        .expect("empty traversal succeeds");

        assert_eq!(count, 0);
        assert_eq!(source.count_calls, 1);
        assert!(source.render_calls.is_empty());
        assert_eq!(visitor_calls, 0);
    }

    #[test]
    fn visit_rendered_pages_stops_before_rendering_later_pages_when_the_visitor_fails() {
        let mut source = FakeRenderedPageSource::new(vec![vec![0], vec![1], vec![2]]);
        let completed_pages = Rc::clone(&source.completed_pages);

        let error = visit_rendered_pages(&mut source, |index, _, _| {
            completed_pages.borrow_mut().push(index);
            if index == 1 {
                Err("visitor failed at page 2".to_string())
            } else {
                Ok(())
            }
        })
        .expect_err("visitor error is returned");

        assert_eq!(error, "visitor failed at page 2");
        assert_eq!(source.render_calls, vec![0, 1]);
    }

    #[test]
    fn visit_rendered_pages_delivers_a_payload_at_the_exact_byte_limit() {
        let mut source = FakeRenderedPageSource::new(vec![vec![7; MAX_RENDERED_PAGE_IMAGE_BYTES]]);
        let mut delivered_len = 0;

        let count = visit_rendered_pages(&mut source, |_, _, png| {
            delivered_len = png.len();
            Ok(())
        })
        .expect("boundary payload is delivered");

        assert_eq!(count, 1);
        assert_eq!(delivered_len, MAX_RENDERED_PAGE_IMAGE_BYTES);
    }

    #[test]
    fn visit_rendered_pages_rejects_an_oversized_payload_before_invoking_the_visitor() {
        let mut source =
            FakeRenderedPageSource::new(vec![vec![7; MAX_RENDERED_PAGE_IMAGE_BYTES + 1]]);
        let mut visitor_calls = 0;

        let error = visit_rendered_pages(&mut source, |_, _, _| {
            visitor_calls += 1;
            Ok(())
        })
        .expect_err("oversized payload is rejected");

        assert_eq!(
            error,
            format!(
                "Rendered PDF page 1 image exceeds the {MAX_RENDERED_PAGE_IMAGE_BYTES} byte limit"
            )
        );
        assert_eq!(visitor_calls, 0);
    }

    type RenderPdfPagesWithSignature =
        fn(&[u8], fn(usize, usize, &[u8]) -> Result<(), String>) -> Result<usize, String>;

    #[test]
    fn render_pdf_pages_with_exposes_the_borrowed_visitor_wrapper() {
        let _: RenderPdfPagesWithSignature = render_pdf_pages_with;
    }

    // ── scaled_glm_page: oversized single-page fallback (GLM 1214) ─────────
    //
    // Deterministic in-memory fixtures only: no stored files are written or
    // mutated. The large fixture mirrors the controlled A/B (3488x4960pt
    // rejected, proportional 436x620pt accepted) without touching the network.

    /// A simple scanned page: one page, a direct MediaBox, one content stream
    /// painting an image XObject plus a text line, and the image bytes it
    /// painted. Returns `(pdf, original_content, image_bytes)`.
    fn large_scanned_page_fixture() -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        use lopdf::Stream;
        let mut document = Document::with_version("1.5");
        let image_bytes = vec![0xABu8; 2048];
        let image_id = document.add_object(Object::Stream(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => 100_i64,
                "Height" => 100_i64,
                "ColorSpace" => "DeviceGray",
                "BitsPerComponent" => 8_i64,
            },
            image_bytes.clone(),
        )));
        let resources_id = document.add_object(dictionary! {
            "XObject" => dictionary! { "Im1" => image_id },
        });
        let content =
            b"q 3488 0 0 4960 0 0 cm /Im1 Do Q\nBT /F1 12 Tf 100 100 Td (Escaneo) Tj ET".to_vec();
        let content_id = document.add_object(Stream::new(dictionary! {}, content.clone()));
        let pages_id = document.new_object_id();
        let page_id = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 3488.into(), 4960.into()],
            "Resources" => resources_id,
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
        document
            .save_to(&mut bytes)
            .expect("serialize large fixture");
        (bytes, content, image_bytes)
    }

    fn scaled_page_rect(bytes: &[u8], key: &[u8]) -> [f64; 4] {
        let document = Document::load_mem(bytes).expect("parse scaled PDF");
        assert_eq!(
            document.get_pages().len(),
            1,
            "scaled PDF stays single-page"
        );
        let page_id = *document.get_pages().values().next().expect("page id");
        let items = document
            .get_dictionary(page_id)
            .expect("page dict")
            .get(key)
            .expect("box")
            .as_array()
            .expect("box array")
            .clone();
        pdf_rect_numbers(&items).expect("four numbers")
    }

    fn scaled_page_contents(document: &Document, page_id: ObjectId) -> Vec<ObjectId> {
        match document
            .get_dictionary(page_id)
            .expect("page dict")
            .get(b"Contents")
            .expect("contents")
            .clone()
        {
            Object::Reference(id) => vec![id],
            Object::Array(items) => items
                .iter()
                .map(|item| item.as_reference().expect("contents are references"))
                .collect(),
            other => panic!("unexpected Contents shape: {other:?}"),
        }
    }

    #[test]
    fn scaled_glm_page_normalizes_a_large_scanned_page_to_620pt_max() {
        let (bytes, original_content, _) = large_scanned_page_fixture();

        let scaled = scaled_glm_page(&bytes).expect("a 3488x4960pt scan scales");

        // Dimensions: longest side becomes exactly 620pt, proportions kept.
        assert_eq!(
            scaled_page_rect(&scaled, b"MediaBox"),
            [0.0, 0.0, 436.0, 620.0]
        );
        let scaled_doc = Document::load_mem(&scaled).expect("parse scaled PDF");
        let page_id = *scaled_doc.get_pages().values().next().expect("page id");

        // Visual equivalence: the wrapper surrounds the untouched original.
        let ids = scaled_page_contents(&scaled_doc, page_id);
        assert_eq!(ids.len(), 3, "prefix + original + suffix, nothing else");
        let prefix = scaled_doc
            .get_object(ids[0])
            .and_then(Object::as_stream)
            .expect("prefix stream");
        let prefix_text = String::from_utf8(prefix.content.clone()).expect("ascii prefix");
        assert!(
            prefix_text.contains("0.125"),
            "the wrapper scales by 620/4960: {prefix_text:?}"
        );
        assert!(prefix_text.trim_start().starts_with('q'), "{prefix_text:?}");
        let middle = scaled_doc
            .get_object(ids[1])
            .and_then(Object::as_stream)
            .expect("original stream");
        assert_eq!(
            middle.content, original_content,
            "the original content stream stays byte-identical"
        );
        let suffix = scaled_doc
            .get_object(ids[2])
            .and_then(Object::as_stream)
            .expect("suffix stream");
        assert_eq!(
            suffix.content, b"\nQ\n",
            "the wrapper closes the graphics state"
        );
        let joined = scaled_doc.get_page_content(page_id);
        let joined_text = String::from_utf8_lossy(&joined);
        assert!(
            joined_text.contains("Escaneo"),
            "no text is removed: {joined_text:?}"
        );
        assert!(
            joined_text.contains("/Im1 Do"),
            "the image paint stays: {joined_text:?}"
        );
    }

    #[test]
    fn scaled_glm_page_keeps_the_image_xobject_byte_identical() {
        let (bytes, _, image_bytes) = large_scanned_page_fixture();

        let scaled = scaled_glm_page(&bytes).expect("scales");
        let scaled_doc = Document::load_mem(&scaled).expect("parse scaled PDF");
        let page_id = *scaled_doc.get_pages().values().next().expect("page id");
        let resources = scaled_doc
            .get_dictionary(page_id)
            .expect("page dict")
            .get(b"Resources")
            .and_then(Object::as_reference)
            .expect("resources reference");
        let xobjects = scaled_doc
            .get_dictionary(resources)
            .expect("resources")
            .get(b"XObject")
            .and_then(Object::as_dict)
            .expect("xobjects")
            .clone();
        let image_id = xobjects
            .get(b"Im1")
            .and_then(Object::as_reference)
            .expect("Im1");
        let image = scaled_doc
            .get_object(image_id)
            .and_then(Object::as_stream)
            .expect("image stream");

        assert_eq!(
            image.content, image_bytes,
            "image bytes are never recompressed"
        );
    }

    #[test]
    fn scaled_glm_page_leaves_small_pages_untouched() {
        let small = one_page_pdf_bytes(595, 842);
        assert_eq!(
            scaled_glm_page(&small),
            None,
            "a letter page is far below the 1440pt guard"
        );
        // Exactly at the guard: not genuinely large, still untouched.
        let at_guard = one_page_pdf_bytes(1000, 1440);
        assert_eq!(scaled_glm_page(&at_guard), None);
    }

    #[test]
    fn scaled_glm_page_skips_multi_page_documents() {
        let two = many_page_pdf_bytes(2);
        assert_eq!(scaled_glm_page(&two), None, "only single pages scale");
    }

    #[test]
    fn scaled_glm_page_drops_annots_but_keeps_content() {
        use lopdf::Stream;
        let (bytes, original_content, image_bytes) = large_scanned_page_fixture();
        let mut annotated = Document::load_mem(&bytes).expect("parse fixture");
        let page_id = *annotated.get_pages().values().next().expect("page id");
        // Mirror the observed page 10: Ink annotations with /AP appearances
        // plus Popups parented to them, with Rects partly outside the MediaBox.
        let appearance_content = b"APPEARANCE-MARKER-12345".to_vec();
        let appearance_id = annotated.add_object(Object::Stream(Stream::new(
            dictionary! {},
            appearance_content.clone(),
        )));
        let ink_id = annotated.add_object(dictionary! {
            "Type" => "Annot",
            "Subtype" => "Ink",
            "Rect" => vec![3000.into(), 4900.into(), 4000.into(), 5500.into()],
            "InkList" => vec![Object::Array(vec![0.into(), 0.into(), 50.into(), 50.into()])],
            "AP" => dictionary! { "N" => appearance_id },
            "P" => page_id,
        });
        let popup_id = annotated.add_object(dictionary! {
            "Type" => "Annot",
            "Subtype" => "Popup",
            "Rect" => vec![3100.into(), 4950.into(), 4100.into(), 5600.into()],
            "Parent" => ink_id,
            "P" => page_id,
        });
        annotated
            .get_dictionary_mut(page_id)
            .expect("page dict")
            .set(
                "Annots",
                Object::Array(vec![Object::Reference(ink_id), Object::Reference(popup_id)]),
            );
        let mut annotated_bytes = Vec::new();
        annotated.save_to(&mut annotated_bytes).expect("serialize");

        let scaled = scaled_glm_page(&annotated_bytes).expect("annotated large page still scales");

        // MediaBox normalized to 620pt max, proportions kept.
        assert_eq!(
            scaled_page_rect(&scaled, b"MediaBox"),
            [0.0, 0.0, 436.0, 620.0]
        );
        let scaled_doc = Document::load_mem(&scaled).expect("parse scaled PDF");
        let scaled_page_id = *scaled_doc.get_pages().values().next().expect("page id");
        // The retry-only copy carries no annotations.
        assert!(
            scaled_doc
                .get_dictionary(scaled_page_id)
                .expect("page dict")
                .get(b"Annots")
                .is_err(),
            "the scaled retry copy must not carry /Annots"
        );
        // The dropped annotation objects and their appearance streams are not
        // left behind as orphans.
        assert!(
            !scaled_doc.objects.contains_key(&ink_id),
            "the Ink annotation must be gone"
        );
        assert!(
            !scaled_doc.objects.contains_key(&popup_id),
            "the Popup annotation must be gone"
        );
        assert!(
            !scaled_doc.objects.contains_key(&appearance_id),
            "the appearance stream must be gone"
        );
        assert!(
            !scaled_doc.objects.values().any(|object| {
                let dictionary = match object {
                    Object::Dictionary(dictionary) => dictionary,
                    Object::Stream(stream) => &stream.dict,
                    _ => return false,
                };
                matches!(
                    dictionary.get(b"Subtype").ok(),
                    Some(Object::Name(name))
                        if name.as_slice() == b"Ink" || name.as_slice() == b"Popup"
                )
            }),
            "no Ink/Popup annotation object may survive"
        );
        assert!(
            !scaled_doc.objects.values().any(|object| matches!(
                object,
                Object::Stream(stream) if stream.content == appearance_content
            )),
            "no appearance stream content may survive"
        );
        // The visual content is preserved: the wrapper surrounds the untouched
        // original stream and the image XObject stays byte-identical.
        let ids = scaled_page_contents(&scaled_doc, scaled_page_id);
        assert_eq!(ids.len(), 3, "prefix + original + suffix, nothing else");
        let middle = scaled_doc
            .get_object(ids[1])
            .and_then(Object::as_stream)
            .expect("original stream");
        assert_eq!(
            middle.content, original_content,
            "the original content stream stays byte-identical"
        );
        let resources = scaled_doc
            .get_dictionary(scaled_page_id)
            .expect("page dict")
            .get(b"Resources")
            .and_then(Object::as_reference)
            .expect("resources reference");
        let xobjects = scaled_doc
            .get_dictionary(resources)
            .expect("resources")
            .get(b"XObject")
            .and_then(Object::as_dict)
            .expect("xobjects")
            .clone();
        let image_id = xobjects
            .get(b"Im1")
            .and_then(Object::as_reference)
            .expect("Im1");
        let image = scaled_doc
            .get_object(image_id)
            .and_then(Object::as_stream)
            .expect("image stream");
        assert_eq!(
            image.content, image_bytes,
            "image bytes are never recompressed"
        );
    }

    #[test]
    fn scaled_glm_page_still_skips_rotation_or_userunit() {
        let (bytes, _, _) = large_scanned_page_fixture();
        let mut rotated = Document::load_mem(&bytes).expect("parse fixture");
        let page_id = *rotated.get_pages().values().next().expect("page id");
        rotated
            .get_dictionary_mut(page_id)
            .expect("page dict")
            .set("Rotate", Object::Integer(90));
        let mut rotated_bytes = Vec::new();
        rotated.save_to(&mut rotated_bytes).expect("serialize");
        assert_eq!(scaled_glm_page(&rotated_bytes), None);

        let mut unit = Document::load_mem(&bytes).expect("parse fixture");
        let page_id = *unit.get_pages().values().next().expect("page id");
        unit.get_dictionary_mut(page_id)
            .expect("page dict")
            .set("UserUnit", Object::Real(2.0));
        let mut unit_bytes = Vec::new();
        unit.save_to(&mut unit_bytes).expect("serialize");
        assert_eq!(scaled_glm_page(&unit_bytes), None);
    }

    #[test]
    fn scaled_glm_page_scales_cropbox_with_the_page() {
        use lopdf::Stream;
        let mut document = Document::with_version("1.5");
        let content_id = document.add_object(Stream::new(
            dictionary! {},
            b"BT /F1 12 Tf 10 10 Td (x) Tj ET".to_vec(),
        ));
        let pages_id = document.new_object_id();
        let page_id = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 3488.into(), 4960.into()],
            "CropBox" => vec![0.into(), 0.into(), 1744.into(), 2480.into()],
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
        document
            .save_to(&mut bytes)
            .expect("serialize crop fixture");

        let scaled = scaled_glm_page(&bytes).expect("a cropped large page scales");
        assert_eq!(
            scaled_page_rect(&scaled, b"MediaBox"),
            [0.0, 0.0, 436.0, 620.0]
        );
        assert_eq!(
            scaled_page_rect(&scaled, b"CropBox"),
            [0.0, 0.0, 218.0, 310.0]
        );
    }

    #[test]
    fn scaled_glm_page_skips_indirect_geometry() {
        let mut document = Document::with_version("1.5");
        let rect_id = document.add_object(Object::Array(vec![
            0.into(),
            0.into(),
            3488.into(),
            4960.into(),
        ]));
        let content_id = document.add_object(lopdf::Stream::new(
            dictionary! {},
            b"BT /F1 12 Tf 10 10 Td (x) Tj ET".to_vec(),
        ));
        let pages_id = document.new_object_id();
        let page_id = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => rect_id,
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
        document
            .save_to(&mut bytes)
            .expect("serialize indirect fixture");

        assert_eq!(
            scaled_glm_page(&bytes),
            None,
            "an indirect MediaBox is outside the narrow support"
        );
    }
}
