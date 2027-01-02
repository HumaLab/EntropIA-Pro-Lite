//! Image editing commands: crop, rotate, erase region.
//!
//! All operations write a NEW versioned file (never in-place) to force
//! browser cache invalidation and support undo. The previous file is
//! kept on disk so undo can restore it by pointing the asset path back.
//!
//! The viewer sends every coordinate in the upright picture it displays, so
//! the editors decode through [`decode_oriented`], which applies the EXIF
//! orientation. The saved version carries no tag: it is upright as stored.

use crate::image_orient::decode_oriented;
use crate::path_utils::{ensure_within_dir, validate_existing_file};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, GenericImageView, ImageBuffer, Pixel, Rgb, Rgba, RgbaImage};
use imageproc::geometric_transformations::{rotate_about_center, Border, Interpolation};
use std::path::{Path, PathBuf};

/// Result of an image edit operation. Returned to the frontend so it can
/// update asset paths and dimensions, and maintain an undo history.
#[derive(serde::Serialize)]
pub struct ImageEditResult {
    /// New path of the edited image (always a new versioned file)
    pub path: String,
    /// Width in pixels after the edit
    pub width: u32,
    /// Height in pixels after the edit
    pub height: u32,
    /// True when the file format changed (e.g. JPEG → PNG for transparency)
    pub format_changed: bool,
    /// Path of the file before the edit (kept on disk for undo)
    pub previous_path: String,
}

/// Generate a new versioned path for an image file.
///
/// Finds the next available version number by checking the filesystem,
/// so undo paths that are still on disk won't be overwritten.
///
/// Examples:
///   `photo.jpg` → `photo_v2.jpg` (if _v2 doesn't exist)
///   `photo_v2.jpg` → `photo_v3.jpg` (if _v3 doesn't exist)
///   `photo_v2.jpg` → `photo_v4.jpg` (if _v3 exists but _v4 doesn't)
pub(crate) fn next_version_path(path: &str, force_extension: Option<&str>) -> String {
    let p = Path::new(path);
    let ext =
        force_extension.unwrap_or_else(|| p.extension().and_then(|e| e.to_str()).unwrap_or(""));
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
    let dir = p.parent().unwrap_or(Path::new("."));

    // Parse existing version suffix: "photo" → (photo, 2), "photo_v2" → (photo, 3)
    let (base_stem, first_version) = if let Some(idx) = stem.rfind("_v") {
        let suffix = &stem[idx + 2..];
        if let Ok(v) = suffix.parse::<u32>() {
            (&stem[..idx], v + 1)
        } else {
            (stem, 2u32)
        }
    } else {
        (stem, 2u32)
    };

    // Find the next available version number
    let mut version = first_version;
    loop {
        let new_stem = format!("{base_stem}_v{version}");
        let new_filename = if !ext.is_empty() {
            format!("{new_stem}.{ext}")
        } else {
            new_stem
        };
        let new_path = dir.join(new_filename);
        if !new_path.exists() {
            return new_path.to_string_lossy().to_string();
        }
        version += 1;
    }
}

/// The data directory used to scope-check asset paths.
fn resolve_app_data_dir(app_handle: &tauri::AppHandle) -> Result<PathBuf, String> {
    crate::path_utils::data_dir(app_handle)
}

/// Resolve an image-edit source path at the IPC boundary and scope-check it: it
/// must be an existing file inside the data directory (imported assets are
/// always copied under `{data_dir}/assets/…` by the frontend import flow).
///
/// The incoming string may be an absolute path — rows written before the
/// relative-path migration — or a key relative to the data directory. It is
/// resolved first, and the resolved path is returned so the caller operates on
/// the same path that was validated.
///
/// The returned path is stripped of Windows' `\\?\` verbatim prefix. The
/// callers write it into `ImageEditResult`, which reaches `assets.path`
/// through `store.assets.updatePath`, and a verbatim prefix there would end up
/// stored in the database and handed to `convertFileSrc`.
fn resolve_source_image_path(path: &str, data_dir: &Path) -> Result<PathBuf, String> {
    if path.trim().is_empty() {
        return Err("Path must not be empty".to_string());
    }
    let resolved = crate::path_utils::resolve_asset_path(path, data_dir);
    let canonical = validate_existing_file(&resolved.to_string_lossy())?;
    ensure_within_dir(&canonical, data_dir)?;
    Ok(crate::path_utils::normalize_windows_path(canonical))
}

/// Relativize the paths an edit returns.
///
/// `ImageEditResult.path` and `previous_path` go straight back into
/// `assets.path` through `store.assets.updatePath`, so a command that resolves
/// on the way in must store the relative key on the way out.
fn store_edit_result(
    mut result: ImageEditResult,
    app_handle: &tauri::AppHandle,
) -> ImageEditResult {
    result.path = crate::path_utils::store_asset_path_at_boundary(&result.path, app_handle);
    result.previous_path =
        crate::path_utils::store_asset_path_at_boundary(&result.previous_path, app_handle);
    result
}

/// JPEG quality used when re-encoding edited images. `DynamicImage::save`
/// uses the image crate's default of 75, which compounds visible generational
/// loss when edits are chained (each edit re-encodes the previous output).
pub(crate) const JPEG_QUALITY: u8 = 92;

/// Save an image inferring the format from the path, but encoding JPEG
/// targets at [`JPEG_QUALITY`] instead of the encoder default of 75.
fn save_image(img: &DynamicImage, path: &str) -> image::ImageResult<()> {
    let is_jpeg = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg"));
    if is_jpeg {
        let writer = std::io::BufWriter::new(std::fs::File::create(path)?);
        img.write_with_encoder(JpegEncoder::new_with_quality(writer, JPEG_QUALITY))
    } else {
        img.save(path)
    }
}

/// Crop an image to the specified pixel region.
///
/// Saves the result as a NEW versioned file (never in-place).
/// The original file is kept on disk for undo.
#[tauri::command]
pub async fn crop_image(
    path: String,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    app_handle: tauri::AppHandle,
) -> Result<ImageEditResult, String> {
    let app_data_dir = resolve_app_data_dir(&app_handle)?;
    let path = resolve_source_image_path(&path, &app_data_dir)?
        .to_string_lossy()
        .into_owned();
    let result = tokio::task::spawn_blocking(move || crop_image_file(path, x, y, width, height))
        .await
        .map_err(|e| format!("Image crop task panicked: {e}"))??;
    Ok(store_edit_result(result, &app_handle))
}

fn crop_image_file(
    path: String,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> Result<ImageEditResult, String> {
    let img = decode_oriented(&path)?;
    let (orig_w, orig_h) = img.dimensions();

    // Clamp crop region to image bounds
    let cx = x.min(orig_w);
    let cy = y.min(orig_h);
    let cw = width.min(orig_w.saturating_sub(cx));
    let ch = height.min(orig_h.saturating_sub(cy));

    if cw == 0 || ch == 0 {
        return Err("Crop region is outside image bounds or has zero dimensions".to_string());
    }

    // crop_imm returns an owned cropped image preserving the source colour type
    let result = img.crop_imm(cx, cy, cw, ch);

    let new_path = next_version_path(&path, None);
    save_image(&result, &new_path).map_err(|e| format!("Failed to save cropped image: {e}"))?;

    Ok(ImageEditResult {
        path: new_path,
        width: cw,
        height: ch,
        format_changed: false,
        previous_path: path,
    })
}

/// Rotate an image 90° in the specified direction.
///
/// Saves the result as a NEW versioned file (never in-place).
/// The original file is kept on disk for undo.
///
/// - `"left"` = 90° counter-clockwise (270° CW)
/// - `"right"` = 90° clockwise
#[tauri::command]
pub async fn rotate_image(
    path: String,
    direction: String,
    app_handle: tauri::AppHandle,
) -> Result<ImageEditResult, String> {
    let app_data_dir = resolve_app_data_dir(&app_handle)?;
    let path = resolve_source_image_path(&path, &app_data_dir)?
        .to_string_lossy()
        .into_owned();
    let result = tokio::task::spawn_blocking(move || rotate_image_file(path, direction))
        .await
        .map_err(|e| format!("Image rotation task panicked: {e}"))??;
    Ok(store_edit_result(result, &app_handle))
}

fn rotate_image_file(path: String, direction: String) -> Result<ImageEditResult, String> {
    let img = decode_oriented(&path)?;

    let rotated = match direction.as_str() {
        "left" => img.rotate270(), // 90° counter-clockwise
        "right" => img.rotate90(), // 90° clockwise
        _ => {
            return Err(format!(
                "Invalid direction: '{direction}'. Use 'left' or 'right'."
            ))
        }
    };

    let (w, h) = rotated.dimensions();
    let new_path = next_version_path(&path, None);
    save_image(&rotated, &new_path).map_err(|e| format!("Failed to save rotated image: {e}"))?;

    Ok(ImageEditResult {
        path: new_path,
        width: w,
        height: h,
        format_changed: false,
        previous_path: path,
    })
}

/// Rotate an image by an arbitrary number of degrees.
///
/// Saves the result as a NEW versioned file with an expanded canvas so the
/// corners are not clipped by the rotation. The source format is preserved:
/// JPEG (and other non-alpha formats) fill the exposed corners with opaque white
/// and stay JPEG, keeping the file small and within downstream OCR upload limits;
/// alpha-capable sources (PNG/WebP/GIF) keep transparent corners and stay PNG.
#[tauri::command]
pub async fn rotate_image_degrees(
    path: String,
    degrees: f32,
    app_handle: tauri::AppHandle,
) -> Result<ImageEditResult, String> {
    let app_data_dir = resolve_app_data_dir(&app_handle)?;
    let path = resolve_source_image_path(&path, &app_data_dir)?
        .to_string_lossy()
        .into_owned();
    let result = tokio::task::spawn_blocking(move || rotate_image_degrees_file(path, degrees))
        .await
        .map_err(|e| format!("Fine image rotation task panicked: {e}"))??;
    Ok(store_edit_result(result, &app_handle))
}

/// True for the formats an edit saves as PNG when it needs a lossless,
/// alpha-capable file (PNG, WebP, GIF sources).
fn is_alpha_capable(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            ["png", "webp", "gif"]
                .iter()
                .any(|f| ext.eq_ignore_ascii_case(f))
        })
}

/// Rotate `source` clockwise by `degrees` on a canvas grown so no corner is
/// clipped; the exposed corners take `background`.
pub(crate) fn rotate_on_expanded_canvas(
    source: &RgbaImage,
    degrees: f32,
    background: Rgba<u8>,
) -> RgbaImage {
    let (orig_w, orig_h) = source.dimensions();
    let radians = degrees.to_radians();
    let sin = radians.sin().abs();
    let cos = radians.cos().abs();
    let expanded_w = ((orig_w as f32 * cos) + (orig_h as f32 * sin)).ceil() as u32;
    let expanded_h = ((orig_w as f32 * sin) + (orig_h as f32 * cos)).ceil() as u32;
    let mut canvas = RgbaImage::from_pixel(expanded_w.max(1), expanded_h.max(1), background);
    let offset_x = ((canvas.width() - orig_w) / 2) as i64;
    let offset_y = ((canvas.height() - orig_h) / 2) as i64;
    image::imageops::overlay(&mut canvas, source, offset_x, offset_y);

    rotate_about_center(
        &canvas,
        radians,
        Interpolation::Bilinear,
        Border::Constant(background),
    )
}

fn rotate_image_degrees_file(path: String, degrees: f32) -> Result<ImageEditResult, String> {
    if !degrees.is_finite() {
        return Err("Rotation degrees must be finite".to_string());
    }
    if degrees.abs() < f32::EPSILON {
        return Err("Rotation degrees must be non-zero".to_string());
    }
    if degrees.abs() > 360.0 {
        return Err("Rotation degrees must be between -360 and 360".to_string());
    }

    let img = decode_oriented(&path)?;

    // Preserve the source format. Formats without an alpha channel (JPEG, BMP, TIFF)
    // fill the corners exposed by the rotation with opaque white and keep their
    // extension, so a rotated scan stays a small JPEG instead of ballooning into a
    // lossless RGBA PNG (which also blows past downstream OCR upload limits).
    // Alpha-capable sources (PNG/WebP/GIF) keep transparent corners and stay PNG.
    let alpha_capable = is_alpha_capable(&path);
    let background = if alpha_capable {
        Rgba([255, 255, 255, 0]) // transparent
    } else {
        Rgba([255, 255, 255, 255]) // opaque white
    };

    let rotated = rotate_on_expanded_canvas(&img.to_rgba8(), degrees, background);
    let (out_w, out_h) = rotated.dimensions();

    let new_path = if alpha_capable {
        let new_path = next_version_path(&path, Some("png"));
        DynamicImage::ImageRgba8(rotated)
            .save_with_format(&new_path, image::ImageFormat::Png)
            .map_err(|e| format!("Failed to save fine-rotated image: {e}"))?;
        new_path
    } else {
        // Corners are opaque white: drop the (now-uniform) alpha channel and
        // re-encode in the source format (JPEG at high quality) to keep it small.
        let new_path = next_version_path(&path, None);
        let rgb = DynamicImage::ImageRgba8(rotated).to_rgb8();
        save_image(&DynamicImage::ImageRgb8(rgb), &new_path)
            .map_err(|e| format!("Failed to save fine-rotated image: {e}"))?;
        new_path
    };

    Ok(ImageEditResult {
        path: new_path,
        width: out_w,
        height: out_h,
        format_changed: false,
        previous_path: path,
    })
}

/// What `preprocess_image` did, as the viewer reads it.
#[derive(Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreprocessImageResult {
    /// The new versioned file; `None` when the image was already upright and
    /// nothing was written.
    pub path: Option<String>,
    /// Turn applied, clockwise: 0, 90, 180 or 270.
    pub rotation_degrees: i32,
    /// Share of the four test-time turns that agreed (0.25, 0.5, 0.75 or 1);
    /// `None` without a reading.
    pub orientation_confidence: Option<f32>,
    /// Whether the orientation model was present and gave a reading.
    pub orientation_available: bool,
    /// Clockwise correction applied, in degrees; 0 when none.
    pub skew_degrees: f32,
    /// Whether the page was found in the photo and flattened to a rectangle
    /// cropped to it.
    pub perspective_corrected: bool,
    /// Wall time of the whole operation.
    pub elapsed_ms: u64,
}

/// Result of the explicit UVDoc image-unwarp action.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnwarpImageResult {
    /// The new versioned file; the original remains untouched.
    pub path: String,
    /// Wall time of inference and saving.
    pub elapsed_ms: u64,
}

/// Unwarp one image only after the user explicitly requests it in the viewer.
/// This command never downloads the optional model.
#[tauri::command]
pub async fn unwarp_image(
    path: String,
    db: tauri::State<'_, crate::db::state::AppDbState>,
    app_handle: tauri::AppHandle,
) -> Result<UnwarpImageResult, String> {
    let app_data_dir = resolve_app_data_dir(&app_handle)?;
    let path = resolve_source_image_path(&path, &app_data_dir)?
        .to_string_lossy()
        .into_owned();
    let model_path = crate::ocr::uvdoc_local::model_path(&db.db_path);
    let result =
        tokio::task::spawn_blocking(move || unwarp_image_file(path, model_path.as_deref()))
            .await
            .map_err(|error| format!("Image unwarp task panicked: {error}"))??;
    Ok(UnwarpImageResult {
        path: crate::path_utils::store_asset_path_at_boundary(&result.path, &app_handle),
        ..result
    })
}

pub(crate) fn require_uvdoc_model(model_path: Option<&Path>) -> Result<&Path, String> {
    model_path.ok_or_else(|| {
        "El modelo UVDoc no está instalado. Descargalo desde Configuración antes de descurvar imágenes."
            .to_string()
    })
}

fn unwarp_image_file(path: String, model_path: Option<&Path>) -> Result<UnwarpImageResult, String> {
    let started = std::time::Instant::now();
    let model_path = require_uvdoc_model(model_path)?;
    let image = decode_oriented(&path)?;
    let unwarped = crate::ocr::uvdoc::unwarp(&image, model_path)?;
    let new_path = next_version_path(&path, None);
    save_image(&unwarped, &new_path)
        .map_err(|error| format!("Failed to save unwarped image: {error}"))?;

    Ok(UnwarpImageResult {
        path: new_path,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

/// Straighten an image automatically: flatten a photographed page to a
/// rectangle, the orientation model's 90/180/270 turn when it is sure, then
/// deskew what skew is left.
///
/// Saves a NEW versioned file only when something changed, and reports
/// `path: null` otherwise. The original is never touched. Without the
/// orientation model (Lite, not downloaded) it still deskews and reports
/// `orientationAvailable: false`.
#[tauri::command]
pub async fn preprocess_image(
    path: String,
    db: tauri::State<'_, crate::db::state::AppDbState>,
    app_handle: tauri::AppHandle,
) -> Result<PreprocessImageResult, String> {
    let app_data_dir = resolve_app_data_dir(&app_handle)?;
    let path = resolve_source_image_path(&path, &app_data_dir)?
        .to_string_lossy()
        .into_owned();
    let db_path = db.db_path.clone();
    let worker_handle = app_handle.clone();
    let mut result = tokio::task::spawn_blocking(move || {
        let orientation_model =
            crate::ocr::doc_orientation_local::model_path(&worker_handle, &db_path);
        let doc_quad_model = crate::ocr::doc_quad_local::model_path(&db_path);
        preprocess_image_file(
            path,
            orientation_model.as_deref(),
            doc_quad_model.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("Image preprocessing task panicked: {e}"))??;
    result.path = result
        .path
        .map(|new_path| crate::path_utils::store_asset_path_at_boundary(&new_path, &app_handle));
    Ok(result)
}

fn preprocess_image_file(
    path: String,
    orientation_model_path: Option<&Path>,
    doc_quad_model_path: Option<&Path>,
) -> Result<PreprocessImageResult, String> {
    let started = std::time::Instant::now();
    let img = decode_oriented(&path)?;
    let (changed, mut report) =
        preprocess_pixels(&img, orientation_model_path, doc_quad_model_path);

    // Nothing changed: no file, so the asset keeps pointing at the original.
    let new_path = match changed {
        None => None,
        Some(result) => {
            let new_path = if is_alpha_capable(&path) {
                let new_path = next_version_path(&path, Some("png"));
                result
                    .save_with_format(&new_path, image::ImageFormat::Png)
                    .map_err(|e| format!("Failed to save preprocessed image: {e}"))?;
                new_path
            } else {
                let new_path = next_version_path(&path, None);
                save_image(&result, &new_path)
                    .map_err(|e| format!("Failed to save preprocessed image: {e}"))?;
                new_path
            };
            Some(new_path)
        }
    };

    report.path = new_path;
    report.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(report)
}

pub(crate) fn preprocess_pixels(
    img: &DynamicImage,
    orientation_model_path: Option<&Path>,
    doc_quad_model_path: Option<&Path>,
) -> (Option<DynamicImage>, PreprocessImageResult) {
    let orientation_model =
        orientation_model_path.and_then(crate::ocr::preprocess::DocOrientation::open);
    let mut doc_quad_model = doc_quad_model_path.and_then(crate::ocr::doc_quad::DocQuadNet::open);
    let (changed, report) = crate::ocr::preprocess::preprocess_with_models(
        img,
        orientation_model.as_ref(),
        doc_quad_model.as_mut(),
    );
    (
        changed,
        PreprocessImageResult {
            rotation_degrees: report.rotation_degrees,
            orientation_confidence: report.orientation_confidence,
            orientation_available: report.orientation_available,
            skew_degrees: report.skew_degrees,
            perspective_corrected: report.perspective_corrected,
            ..Default::default()
        },
    )
}

/// Fill a rectangular region of an image buffer with a solid colour.
///
/// Writes contiguous row slices instead of calling bounds-checked
/// `put_pixel` once per pixel. The region must be within bounds.
fn fill_rect<P: Pixel>(
    buf: &mut ImageBuffer<P, Vec<P::Subpixel>>,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    color: P,
) {
    let channels = P::CHANNEL_COUNT as usize;
    let stride = buf.width() as usize * channels;
    let color_channels = color.channels().to_vec();
    let raw: &mut [P::Subpixel] = buf;
    for row in y..y + height {
        let start = row as usize * stride + x as usize * channels;
        let row_slice = &mut raw[start..start + width as usize * channels];
        for px in row_slice.chunks_exact_mut(channels) {
            px.copy_from_slice(&color_channels);
        }
    }
}

/// Erase (fill) a rectangular region of an image with a solid or transparent color.
///
/// Saves the result as a NEW versioned file (never in-place).
/// When `fill` is `"transparent"` and the source format doesn't support alpha
/// (e.g. JPEG), the output is converted to PNG.
/// The original file is kept on disk for undo.
#[tauri::command]
pub async fn erase_region(
    path: String,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    fill: String,
    app_handle: tauri::AppHandle,
) -> Result<ImageEditResult, String> {
    let app_data_dir = resolve_app_data_dir(&app_handle)?;
    let path = resolve_source_image_path(&path, &app_data_dir)?
        .to_string_lossy()
        .into_owned();
    let result =
        tokio::task::spawn_blocking(move || erase_region_file(path, x, y, width, height, fill))
            .await
            .map_err(|e| format!("Image erase task panicked: {e}"))??;
    Ok(store_edit_result(result, &app_handle))
}

fn erase_region_file(
    path: String,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    fill: String,
) -> Result<ImageEditResult, String> {
    let img = decode_oriented(&path)?;
    let (orig_w, orig_h) = img.dimensions();

    // Clamp region to image bounds
    let ex = x.min(orig_w);
    let ey = y.min(orig_h);
    let ew = width.min(orig_w.saturating_sub(ex));
    let eh = height.min(orig_h.saturating_sub(ey));

    if ew == 0 || eh == 0 {
        return Err("Erase region is outside image bounds or has zero dimensions".to_string());
    }

    // Determine if format supports alpha channel
    let ext = Path::new(&path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let supports_alpha = !matches!(ext.as_str(), "jpg" | "jpeg");
    let needs_conversion = fill == "transparent" && !supports_alpha;

    // Determine fill colour
    let fill_color: Rgba<u8> = match fill.as_str() {
        "transparent" => Rgba([0, 0, 0, 0]),
        "white" => Rgba([255, 255, 255, 255]),
        "black" => Rgba([0, 0, 0, 255]),
        _ => {
            return Err(format!(
                "Invalid fill: '{fill}'. Use 'transparent', 'white', or 'black'."
            ))
        }
    };

    // Opaque fills on 8-bit RGB/RGBA sources are applied in place, keeping the
    // source colour type. Anything else (transparent fill, other colour types)
    // goes through an RGBA copy so the fill and alpha channel are well-defined.
    let result = match img {
        DynamicImage::ImageRgb8(mut buf) if fill_color[3] == 255 => {
            let rgb_fill = Rgb([fill_color[0], fill_color[1], fill_color[2]]);
            fill_rect(&mut buf, ex, ey, ew, eh, rgb_fill);
            DynamicImage::ImageRgb8(buf)
        }
        DynamicImage::ImageRgba8(mut buf) => {
            fill_rect(&mut buf, ex, ey, ew, eh, fill_color);
            DynamicImage::ImageRgba8(buf)
        }
        other => {
            let mut rgba_img = other.to_rgba8();
            fill_rect(&mut rgba_img, ex, ey, ew, eh, fill_color);
            DynamicImage::ImageRgba8(rgba_img)
        }
    };

    let (w, h) = result.dimensions();

    // Generate versioned path with the appropriate extension
    let forced_ext = if needs_conversion { Some("png") } else { None };
    let new_path = next_version_path(&path, forced_ext);

    if needs_conversion {
        result
            .save_with_format(&new_path, image::ImageFormat::Png)
            .map_err(|e| format!("Failed to save image as PNG: {e}"))?;
    } else {
        save_image(&result, &new_path).map_err(|e| format!("Failed to save erased image: {e}"))?;
    }

    Ok(ImageEditResult {
        path: new_path,
        width: w,
        height: h,
        format_changed: needs_conversion,
        previous_path: path,
    })
}

/// Delete an asset file AND its versioned edit siblings.
///
/// Image edits always write a NEW versioned file (`photo.jpg` → `photo_v2.jpg`
/// → `photo_v3.png` …) and keep the previous versions on disk for undo, so
/// deleting only the asset's current file leaks the older versions forever.
///
/// Conservative family match — only files in the same directory whose name
/// matches exactly `^{base}(_v\d+)?\.{image-ext}$`, where `base` is the given
/// file's stem with any `_vN` suffix stripped and `{image-ext}` is ANY known
/// raster image extension ([`ASSET_IMAGE_EXTENSIONS`]). Matching every image
/// extension — not just the current file's — is required because
/// format-converting edits change the extension across versions (a fine
/// rotation turns `photo.jpg` into `photo_v2.png`, and the DB then points at
/// the `.png`). `photo_final.png` is NOT part of the `photo` family.
///
/// Returns the number of files deleted. The given file may already be gone
/// (its siblings are still cleaned up); a missing directory deletes nothing.
#[tauri::command]
pub async fn delete_asset_files(
    asset_path: String,
    app_handle: tauri::AppHandle,
) -> Result<u32, String> {
    // delete_asset_file_family scope-checks with ensure_within_dir, which
    // canonicalizes against the process working directory for a relative value.
    let asset_path = crate::path_utils::resolve_asset_path_at_boundary(&asset_path, &app_handle)?;
    let app_data_dir = resolve_app_data_dir(&app_handle)?;
    tokio::task::spawn_blocking(move || delete_asset_file_family(&asset_path, &app_data_dir))
        .await
        .map_err(|e| format!("Asset deletion task panicked: {e}"))?
}

/// Strip a trailing `_v{digits}` version suffix from a file stem.
/// Mirrors the suffix produced by [`next_version_path`].
pub(crate) fn strip_version_suffix(stem: &str) -> &str {
    if let Some(idx) = stem.rfind("_v") {
        let suffix = &stem[idx + 2..];
        if !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()) {
            return &stem[..idx];
        }
    }
    stem
}

/// Raster image extensions the app can ingest (frontend import flow, see
/// `SUPPORTED_IMAGES` in `apps/desktop/src/lib/file-import.ts`) or produce
/// via the `image` crate. Used to match an asset's whole version family,
/// whatever format each version was saved in.
const ASSET_IMAGE_EXTENSIONS: &[&str] =
    &["jpg", "jpeg", "png", "webp", "bmp", "tif", "tiff", "gif"];

/// True when `file_name` matches exactly `^{base}(_v\d+)?\.{image-ext}$`,
/// where `{image-ext}` is any extension in [`ASSET_IMAGE_EXTENSIONS`].
/// Extensions compare case-insensitively; stems compare exactly so families
/// with shared prefixes (`photo` vs `photo_final`) never overlap. The match
/// deliberately spans ALL known image extensions: format-converting edits
/// (e.g. fine rotation forces PNG output) leave older versions on disk with
/// a different extension than the asset's current file.
pub(crate) fn file_belongs_to_asset_family(file_name: &str, base: &str) -> bool {
    let candidate = Path::new(file_name);
    let Some(stem) = candidate.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    let Some(ext) = candidate.extension().and_then(|e| e.to_str()) else {
        return false;
    };

    if !ASSET_IMAGE_EXTENSIONS
        .iter()
        .any(|known| ext.eq_ignore_ascii_case(known))
    {
        return false;
    }

    if stem == base {
        return true;
    }

    let Some(version) = stem
        .strip_prefix(base)
        .and_then(|rest| rest.strip_prefix("_v"))
    else {
        return false;
    };
    !version.is_empty() && version.bytes().all(|b| b.is_ascii_digit())
}

fn delete_asset_file_family(asset_path: &str, app_data_dir: &Path) -> Result<u32, String> {
    if asset_path.trim().is_empty() {
        return Err("Asset path must not be empty".to_string());
    }

    let canonical = ensure_within_dir(asset_path, app_data_dir)?;
    if canonical.exists() && !canonical.is_file() {
        return Err(format!("Asset path is not a file: {asset_path}"));
    }

    let Some(parent) = canonical.parent() else {
        return Err(format!("Asset path has no parent directory: {asset_path}"));
    };
    let stem = canonical
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("Asset path has no file name: {asset_path}"))?;
    let base = strip_version_suffix(stem);

    if !parent.is_dir() {
        return Ok(0);
    }

    let mut deleted = 0u32;
    for entry in
        std::fs::read_dir(parent).map_err(|e| format!("Failed to read asset directory: {e}"))?
    {
        let entry = entry.map_err(|e| format!("Failed to read asset directory entry: {e}"))?;
        let entry_path = entry.path();
        if !entry_path.is_file() {
            continue;
        }
        let file_name = entry.file_name();
        let Some(file_name) = file_name.to_str() else {
            continue;
        };
        if file_belongs_to_asset_family(file_name, base) {
            std::fs::remove_file(&entry_path).map_err(|e| {
                format!(
                    "Failed to delete asset file '{}': {e}",
                    entry_path.display()
                )
            })?;
            deleted += 1;
        }
    }

    Ok(deleted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, ImageFormat};

    #[test]
    fn rotate_image_degrees_keeps_jpeg_source_as_jpeg() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source_path = dir.path().join("sample.jpg");
        let img = ImageBuffer::from_pixel(10, 4, Rgba([255, 0, 0, 255]));
        DynamicImage::ImageRgba8(img)
            .save_with_format(&source_path, ImageFormat::Jpeg)
            .expect("save source");

        let result = rotate_image_degrees_file(source_path.to_string_lossy().to_string(), 45.0)
            .expect("fine rotate image");

        assert_eq!(result.previous_path, source_path.to_string_lossy());
        // A JPEG source must stay JPEG (white corners), not balloon into a lossless PNG.
        assert!(result.path.ends_with("sample_v2.jpg"));
        assert!(Path::new(&result.path).exists());
        assert!(!result.format_changed);
        assert!(result.width >= 10);
        assert!(result.height > 4);
        // The rotated output decodes as an opaque RGB JPEG (no alpha channel).
        let out = image::open(&result.path).expect("open rotated output");
        assert!(out.color().channel_count() <= 3 || !out.color().has_alpha());
    }

    #[test]
    fn rotate_image_degrees_keeps_png_source_as_png() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source_path = dir.path().join("sample.png");
        let img = ImageBuffer::from_pixel(10, 4, Rgba([0, 0, 255, 255]));
        DynamicImage::ImageRgba8(img)
            .save_with_format(&source_path, ImageFormat::Png)
            .expect("save source");

        let result = rotate_image_degrees_file(source_path.to_string_lossy().to_string(), 30.0)
            .expect("fine rotate image");

        // Alpha-capable sources keep transparent corners and stay PNG.
        assert!(result.path.ends_with("sample_v2.png"));
        assert!(Path::new(&result.path).exists());
        assert!(!result.format_changed);
    }

    #[test]
    fn rotate_image_degrees_rejects_invalid_degrees() {
        assert!(rotate_image_degrees_file("missing.png".to_string(), 0.0).is_err());
        assert!(rotate_image_degrees_file("missing.png".to_string(), f32::NAN).is_err());
        assert!(rotate_image_degrees_file("missing.png".to_string(), 361.0).is_err());
    }

    /// A white page of dark text-like bars, `degrees` clockwise (0 = straight).
    fn write_text_page(path: &Path, degrees: f32) {
        let mut page = ImageBuffer::from_pixel(900, 1100, Rgba([255, 255, 255, 255]));
        let mut seed = 7u32;
        let mut top = 100;
        while top + 14 < 1000 {
            let mut left = 80;
            while left < 820 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let word = 25 + (seed >> 8) % 80;
                fill_rect(
                    &mut page,
                    left,
                    top,
                    word.min(820 - left),
                    12,
                    Rgba([20, 20, 20, 255]),
                );
                left += word + 14;
            }
            top += 36;
        }
        let page = if degrees == 0.0 {
            page
        } else {
            rotate_on_expanded_canvas(&page, degrees, Rgba([255, 255, 255, 255]))
        };
        DynamicImage::ImageRgba8(page)
            .to_rgb8()
            .save(path)
            .expect("save page");
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .expect("read dir")
            .map(|e| e.expect("entry").file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn pdf_edit_pixels_deskew_without_models_and_skip_a_straight_viewport() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("viewport.png");
        for degrees in [0.0, 2.5] {
            write_text_page(&path, degrees);
            let page = image::open(&path).unwrap();
            let (changed, report) = preprocess_pixels(&page, None, None);
            assert_eq!(changed.is_some(), degrees != 0.0);
            assert!((report.skew_degrees + degrees).abs() <= 0.2);
            assert!(!report.orientation_available);
            assert_eq!(report.orientation_confidence, None);
            assert_eq!(report.rotation_degrees, 0);
        }
    }

    #[test]
    fn preprocess_image_file_writes_the_next_version_and_keeps_the_original() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("page.png");
        write_text_page(&source, 2.5);
        let original = std::fs::read(&source).expect("read source");

        let result = preprocess_image_file(source.to_string_lossy().to_string(), None, None)
            .expect("preprocess");

        let new_path = result.path.clone().expect("a version was written");
        assert!(new_path.ends_with("page_v2.png"), "{new_path}");
        assert!(Path::new(&new_path).is_file());
        assert_eq!(files_in(dir.path()), ["page.png", "page_v2.png"]);
        assert_eq!(std::fs::read(&source).expect("reread"), original);
        assert_eq!(result.rotation_degrees, 0);
        assert!(!result.orientation_available);
        assert_eq!(result.orientation_confidence, None);
        assert!(
            (result.skew_degrees + 2.5).abs() <= 0.2,
            "{}",
            result.skew_degrees
        );
    }

    #[test]
    fn preprocess_image_file_keeps_a_jpeg_as_a_jpeg_version() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("page.jpg");
        write_text_page(&source, -1.8);

        let result = preprocess_image_file(source.to_string_lossy().to_string(), None, None)
            .expect("preprocess");

        let new_path = result.path.expect("a version was written");
        assert!(new_path.ends_with("page_v2.jpg"), "{new_path}");
        assert!(image::open(&new_path).is_ok());
    }

    #[test]
    fn preprocess_image_file_writes_nothing_for_a_straight_page() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("page.png");
        write_text_page(&source, 0.0);
        let original = std::fs::read(&source).expect("read source");

        let result = preprocess_image_file(source.to_string_lossy().to_string(), None, None)
            .expect("preprocess");

        assert_eq!(result.path, None);
        assert_eq!(result.rotation_degrees, 0);
        assert_eq!(result.skew_degrees, 0.0);
        assert_eq!(files_in(dir.path()), ["page.png"]);
        assert_eq!(std::fs::read(&source).expect("reread"), original);
    }

    #[test]
    fn preprocess_image_file_deskews_when_the_model_file_is_absent() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("page.png");
        write_text_page(&source, 2.0);
        let missing = dir.path().join("models").join("PP-LCNet_x1_0_doc_ori.mnn");

        let result =
            preprocess_image_file(source.to_string_lossy().to_string(), Some(&missing), None)
                .expect("preprocess");

        assert!(result.path.is_some());
        assert!(!result.orientation_available);
        assert!((result.skew_degrees + 2.0).abs() <= 0.2);
    }

    #[test]
    fn preprocess_image_file_reports_the_model_reading_when_the_model_loads() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("page.png");
        write_text_page(&source, 0.0);
        let model = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("models")
            .join("ocr")
            .join("PP-LCNet_x1_0_doc_ori.mnn");

        let result =
            preprocess_image_file(source.to_string_lossy().to_string(), Some(&model), None)
                .expect("preprocess");

        assert!(result.orientation_available);
        let confidence = result.orientation_confidence.expect("a confidence");
        assert!((0.0..=1.0).contains(&confidence));
    }

    #[test]
    fn preprocess_image_file_rejects_a_file_that_is_not_an_image() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("notes.png");
        std::fs::write(&source, b"not an image").expect("write");

        assert!(preprocess_image_file(source.to_string_lossy().to_string(), None, None).is_err());
        assert_eq!(files_in(dir.path()), ["notes.png"]);
    }

    #[test]
    fn the_preprocess_result_serializes_with_the_contract_keys() {
        let json = serde_json::to_value(PreprocessImageResult {
            path: None,
            rotation_degrees: 180,
            orientation_confidence: Some(0.5),
            orientation_available: true,
            skew_degrees: -1.5,
            perspective_corrected: true,
            elapsed_ms: 12,
        })
        .expect("serialize");

        assert_eq!(
            json,
            serde_json::json!({
                "path": null,
                "rotationDegrees": 180,
                "orientationConfidence": 0.5,
                "orientationAvailable": true,
                "skewDegrees": -1.5,
                "perspectiveCorrected": true,
                "elapsedMs": 12,
            })
        );
    }

    #[test]
    fn uvdoc_unwarp_image_serializes_the_renderer_contract() {
        let json = serde_json::to_value(UnwarpImageResult {
            path: "assets/page_v2.png".to_string(),
            elapsed_ms: 18,
        })
        .expect("serialize");

        assert_eq!(
            json,
            serde_json::json!({
                "path": "assets/page_v2.png",
                "elapsedMs": 18,
            })
        );
    }

    #[test]
    fn uvdoc_unwarp_image_refuses_a_missing_model_without_touching_the_source() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source_path = dir.path().join("page.png");
        DynamicImage::ImageRgb8(image::RgbImage::from_pixel(3, 2, Rgb([20, 40, 60])))
            .save(&source_path)
            .expect("save source");
        let original = std::fs::read(&source_path).expect("read original");

        let error = unwarp_image_file(source_path.to_string_lossy().to_string(), None).unwrap_err();

        assert_eq!(
            error,
            "El modelo UVDoc no está instalado. Descargalo desde Configuración antes de descurvar imágenes."
        );
        assert_eq!(files_in(dir.path()), ["page.png"]);
        assert_eq!(
            std::fs::read(&source_path).expect("reread source"),
            original
        );
    }

    #[test]
    fn crop_image_file_writes_cropped_versioned_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source_path = dir.path().join("sample.png");
        let img = ImageBuffer::from_pixel(10, 4, Rgba([255, 0, 0, 255]));
        DynamicImage::ImageRgba8(img)
            .save_with_format(&source_path, ImageFormat::Png)
            .expect("save source");

        let result = crop_image_file(source_path.to_string_lossy().to_string(), 2, 1, 4, 2)
            .expect("crop image");

        assert!(result.path.ends_with("sample_v2.png"));
        assert_eq!((result.width, result.height), (4, 2));
        assert!(!result.format_changed);
        let cropped = image::open(&result.path).expect("open cropped");
        assert_eq!(cropped.dimensions(), (4, 2));
        assert_eq!(cropped.get_pixel(0, 0), Rgba([255, 0, 0, 255]));
    }

    #[test]
    fn crop_image_file_reencodes_jpeg_sources_as_jpeg() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source_path = dir.path().join("sample.jpg");
        let img = ImageBuffer::from_pixel(16, 16, Rgba([0, 128, 255, 255]));
        DynamicImage::ImageRgba8(img)
            .save_with_format(&source_path, ImageFormat::Jpeg)
            .expect("save source");

        let result = crop_image_file(source_path.to_string_lossy().to_string(), 0, 0, 8, 8)
            .expect("crop image");

        assert!(result.path.ends_with("sample_v2.jpg"));
        assert!(!result.format_changed);
        let cropped = image::open(&result.path).expect("open cropped");
        assert_eq!(cropped.dimensions(), (8, 8));
    }

    #[test]
    fn crop_image_file_cuts_the_displayed_area_of_a_camera_photo() {
        use crate::image_orient::test_support::{
            assert_upright_quadrants, camera_jpeg, close_to, upright_quadrants, BLUE, GREEN, RED,
            WHITE,
        };

        // A phone photo: the file holds 4000×3000 pixels tagged orientation 6,
        // and the viewer shows it 3000×4000.
        let dir = tempfile::tempdir().expect("tempdir");
        let source_path = dir.path().join("photo.jpg");
        let displayed = upright_quadrants(3000, 4000);
        std::fs::write(&source_path, camera_jpeg(&displayed, 6)).expect("write fixture");
        assert_eq!(
            image::image_dimensions(&source_path).expect("stored dimensions"),
            (4000, 3000)
        );

        // The upper half, in the coordinates the viewer works with.
        let result = crop_image_file(source_path.to_string_lossy().to_string(), 0, 0, 3000, 2000)
            .expect("crop image");

        assert_eq!((result.width, result.height), (3000, 2000));
        assert_eq!(crate::image_orient::exif_orientation(&result.path), 1);
        // Plain decode, on purpose: the saved file itself must be upright.
        let cropped = image::open(&result.path).expect("open cropped").to_rgb8();
        assert_eq!(cropped.dimensions(), (3000, 2000));
        // The displayed upper half is red on the left and green on the right.
        for (x, y, expected) in [
            (200, 200, RED),
            (1300, 1800, RED),
            (1700, 200, GREEN),
            (2800, 1800, GREEN),
        ] {
            let actual = *cropped.get_pixel(x, y);
            assert!(
                close_to(actual, expected),
                "({x}, {y}) is {actual:?}, expected about {expected:?}"
            );
            assert!(!close_to(actual, BLUE) && !close_to(actual, WHITE));
        }

        // A selection in the lower half used to fall outside the sideways file.
        let lower = crop_image_file(
            source_path.to_string_lossy().to_string(),
            0,
            2000,
            3000,
            2000,
        )
        .expect("crop lower half");
        assert_eq!((lower.width, lower.height), (3000, 2000));
        let lower_img = image::open(&lower.path).expect("open lower").to_rgb8();
        assert!(close_to(*lower_img.get_pixel(200, 1800), BLUE));
        assert!(close_to(*lower_img.get_pixel(2800, 1800), WHITE));

        // The source is still the camera's file.
        let source = crate::image_orient::decode_oriented(&source_path).expect("decode source");
        assert_upright_quadrants(&source, 3000, 4000, "source after the edits");
        assert_eq!(crate::image_orient::exif_orientation(&source_path), 6);
    }

    #[test]
    fn rotate_and_erase_work_on_the_displayed_picture_of_a_camera_photo() {
        use crate::image_orient::test_support::{
            camera_jpeg, close_to, upright_quadrants, BLUE, GREEN, RED, WHITE,
        };

        let dir = tempfile::tempdir().expect("tempdir");
        let source_path = dir.path().join("photo.jpg");
        // Displayed 48×64; stored 64×48 with orientation 6.
        std::fs::write(&source_path, camera_jpeg(&upright_quadrants(48, 64), 6))
            .expect("write fixture");
        let source = source_path.to_string_lossy().to_string();

        // Rotating right turns the displayed picture, so the left column
        // (red over blue) becomes the top row (blue, then red).
        let rotated = rotate_image_file(source.clone(), "right".to_string()).expect("rotate");
        assert_eq!((rotated.width, rotated.height), (64, 48));
        let img = image::open(&rotated.path).expect("open rotated").to_rgb8();
        assert!(close_to(*img.get_pixel(16, 12), BLUE));
        assert!(close_to(*img.get_pixel(48, 12), RED));
        assert!(close_to(*img.get_pixel(16, 36), WHITE));
        assert!(close_to(*img.get_pixel(48, 36), GREEN));

        // A 1° fine rotation keeps the displayed proportions (taller than wide).
        let fine = rotate_image_degrees_file(source.clone(), 1.0).expect("fine rotate");
        assert!(fine.height > fine.width);

        // Erasing the displayed top-left quadrant blanks red, nothing else.
        let erased =
            erase_region_file(source, 0, 0, 24, 32, "black".to_string()).expect("erase region");
        assert_eq!((erased.width, erased.height), (48, 64));
        let img = image::open(&erased.path).expect("open erased").to_rgb8();
        assert!(close_to(*img.get_pixel(12, 16), Rgb([0, 0, 0])));
        assert!(close_to(*img.get_pixel(36, 16), GREEN));
        assert!(close_to(*img.get_pixel(12, 48), BLUE));
        assert!(close_to(*img.get_pixel(36, 48), WHITE));
    }

    #[test]
    fn erase_region_file_fills_white_without_rgba_promotion() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source_path = dir.path().join("sample.png");
        let img = ImageBuffer::from_pixel(8, 8, Rgb([10, 20, 30]));
        DynamicImage::ImageRgb8(img)
            .save_with_format(&source_path, ImageFormat::Png)
            .expect("save source");

        let result = erase_region_file(
            source_path.to_string_lossy().to_string(),
            2,
            2,
            4,
            4,
            "white".to_string(),
        )
        .expect("erase region");

        assert!(!result.format_changed);
        let erased = image::open(&result.path).expect("open erased");
        // Opaque fills keep the source colour type (no RGBA promotion)
        assert!(matches!(erased, DynamicImage::ImageRgb8(_)));
        assert_eq!(erased.get_pixel(3, 3), Rgba([255, 255, 255, 255]));
        assert_eq!(erased.get_pixel(0, 0), Rgba([10, 20, 30, 255]));
    }

    #[test]
    fn erase_region_file_transparent_fill_converts_jpeg_to_png() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source_path = dir.path().join("sample.jpg");
        let img = ImageBuffer::from_pixel(8, 8, Rgba([200, 50, 50, 255]));
        DynamicImage::ImageRgba8(img)
            .save_with_format(&source_path, ImageFormat::Jpeg)
            .expect("save source");

        let result = erase_region_file(
            source_path.to_string_lossy().to_string(),
            0,
            0,
            4,
            4,
            "transparent".to_string(),
        )
        .expect("erase region");

        assert!(result.format_changed);
        assert!(result.path.ends_with("sample_v2.png"));
        let erased = image::open(&result.path).expect("open erased");
        assert_eq!(erased.get_pixel(1, 1)[3], 0);
    }

    #[test]
    fn resolve_source_image_path_accepts_files_inside_app_data_dir() {
        let app_data = tempfile::tempdir().expect("tempdir");
        let item_dir = app_data.path().join("assets").join("col-1").join("item-1");
        std::fs::create_dir_all(&item_dir).expect("create item dir");
        let file_path = item_dir.join("photo.png");
        std::fs::write(&file_path, b"data").expect("write file");

        let resolved =
            resolve_source_image_path(&file_path.to_string_lossy(), app_data.path()).expect("ok");
        assert!(resolved.ends_with("photo.png"));
    }

    #[test]
    fn resolve_source_image_path_accepts_a_relative_key() {
        let app_data = tempfile::tempdir().expect("tempdir");
        let item_dir = app_data.path().join("assets").join("col-1").join("item-1");
        std::fs::create_dir_all(&item_dir).expect("create item dir");
        std::fs::write(item_dir.join("photo.png"), b"data").expect("write file");

        let resolved = resolve_source_image_path("assets/col-1/item-1/photo.png", app_data.path())
            .expect("ok");
        assert!(resolved.ends_with("photo.png"));
    }

    #[test]
    fn resolve_source_image_path_returns_a_path_without_the_windows_verbatim_prefix() {
        // The result reaches `assets.path` through `store.assets.updatePath`, so
        // a `\\?\` prefix here would be stored in the database.
        let app_data = tempfile::tempdir().expect("tempdir");
        let item_dir = app_data.path().join("assets");
        std::fs::create_dir_all(&item_dir).expect("create dir");
        let file_path = item_dir.join("photo.png");
        std::fs::write(&file_path, b"data").expect("write file");

        let resolved =
            resolve_source_image_path(&file_path.to_string_lossy(), app_data.path()).expect("ok");
        assert!(
            !resolved.to_string_lossy().starts_with(r"\\?\"),
            "resolved path must not carry the verbatim prefix: {}",
            resolved.display()
        );
    }

    #[test]
    fn resolve_source_image_path_rejects_missing_outside_and_directories() {
        let app_data = tempfile::tempdir().expect("tempdir");
        let outside = tempfile::tempdir().expect("tempdir outside");
        let outside_file = outside.path().join("photo.png");
        std::fs::write(&outside_file, b"data").expect("write outside file");
        let inside_dir = app_data.path().join("assets");
        std::fs::create_dir_all(&inside_dir).expect("create inside dir");

        assert!(resolve_source_image_path("", app_data.path()).is_err());
        assert!(resolve_source_image_path(
            &app_data.path().join("missing.png").to_string_lossy(),
            app_data.path()
        )
        .is_err());
        assert!(
            resolve_source_image_path(&outside_file.to_string_lossy(), app_data.path()).is_err()
        );
        assert!(resolve_source_image_path(&inside_dir.to_string_lossy(), app_data.path()).is_err());
    }

    #[test]
    fn strip_version_suffix_strips_only_numeric_versions() {
        assert_eq!(strip_version_suffix("photo"), "photo");
        assert_eq!(strip_version_suffix("photo_v2"), "photo");
        assert_eq!(strip_version_suffix("photo_v12"), "photo");
        assert_eq!(strip_version_suffix("photo_v2_final"), "photo_v2_final");
        assert_eq!(strip_version_suffix("photo_vX"), "photo_vX");
        assert_eq!(strip_version_suffix("photo_v"), "photo_v");
    }

    #[test]
    fn file_belongs_to_asset_family_matches_exact_family_only() {
        // Family members: base and _vN versions, in ANY known image format
        // (format-converting edits change the extension across versions).
        assert!(file_belongs_to_asset_family("photo.jpg", "photo"));
        assert!(file_belongs_to_asset_family("photo_v2.jpg", "photo"));
        assert!(file_belongs_to_asset_family("photo_v3.png", "photo"));
        assert!(file_belongs_to_asset_family("photo_v10.PNG", "photo"));
        assert!(file_belongs_to_asset_family("photo.webp", "photo"));
        assert!(file_belongs_to_asset_family("photo.jpeg", "photo"));
        assert!(file_belongs_to_asset_family("photo_v2.TIFF", "photo"));

        // Near-miss prefixes must NOT match.
        assert!(!file_belongs_to_asset_family("photo_final.png", "photo"));
        assert!(!file_belongs_to_asset_family("photography.jpg", "photo"));
        assert!(!file_belongs_to_asset_family("photo_v2x.jpg", "photo"));
        assert!(!file_belongs_to_asset_family("photo_vX.jpg", "photo"));

        // Non-image extensions must NOT match.
        assert!(!file_belongs_to_asset_family("photo.pdf", "photo"));
        assert!(!file_belongs_to_asset_family("photo.json", "photo"));
        assert!(!file_belongs_to_asset_family("photo", "photo"));
    }

    #[test]
    fn delete_asset_file_family_removes_versioned_siblings_only() {
        let app_data = tempfile::tempdir().expect("tempdir");
        let item_dir = app_data.path().join("assets").join("col-1").join("item-1");
        std::fs::create_dir_all(&item_dir).expect("create item dir");

        let family = [
            "photo.jpg",
            "photo_v2.jpg",
            "photo_v3.jpg",
            "photo_v4.png",
            "photo.webp",
        ];
        let survivors = [
            "photo_final.png",
            "photography.jpg",
            "photo_v2x.jpg",
            "photo.pdf",
            "other.png",
        ];
        for name in family.iter().chain(survivors.iter()) {
            std::fs::write(item_dir.join(name), b"data").expect("write file");
        }

        let deleted = delete_asset_file_family(
            &item_dir.join("photo_v3.jpg").to_string_lossy(),
            app_data.path(),
        )
        .expect("delete family");

        assert_eq!(deleted, family.len() as u32);
        for name in family {
            assert!(!item_dir.join(name).exists(), "{name} should be deleted");
        }
        for name in survivors {
            assert!(item_dir.join(name).exists(), "{name} should survive");
        }
    }

    #[test]
    fn delete_asset_file_family_removes_original_format_after_conversion() {
        // Regression: a fine rotation converts photo.jpg → photo_v2.png and
        // the DB path moves to the .png. Deleting via the CURRENT .png path
        // must still remove the original-format .jpg (the largest file).
        let app_data = tempfile::tempdir().expect("tempdir");
        let item_dir = app_data.path().join("assets").join("col-1").join("item-1");
        std::fs::create_dir_all(&item_dir).expect("create item dir");
        std::fs::write(item_dir.join("photo.jpg"), b"data").expect("write original");
        std::fs::write(item_dir.join("photo_v2.png"), b"data").expect("write converted v2");
        std::fs::write(item_dir.join("photo_final.png"), b"data").expect("write near miss");
        std::fs::write(item_dir.join("photography.jpg"), b"data").expect("write near miss");

        let deleted = delete_asset_file_family(
            &item_dir.join("photo_v2.png").to_string_lossy(),
            app_data.path(),
        )
        .expect("delete family");

        assert_eq!(deleted, 2);
        assert!(
            !item_dir.join("photo.jpg").exists(),
            "original-format file must not leak after a format-converting edit"
        );
        assert!(!item_dir.join("photo_v2.png").exists());
        assert!(item_dir.join("photo_final.png").exists());
        assert!(item_dir.join("photography.jpg").exists());
    }

    #[test]
    fn delete_asset_file_family_cleans_siblings_when_given_file_is_gone() {
        let app_data = tempfile::tempdir().expect("tempdir");
        let item_dir = app_data.path().join("assets").join("col-1").join("item-1");
        std::fs::create_dir_all(&item_dir).expect("create item dir");
        std::fs::write(item_dir.join("scan.png"), b"data").expect("write base");
        std::fs::write(item_dir.join("scan_v2.png"), b"data").expect("write v2");

        // The DB-referenced version was already removed; siblings remain.
        let deleted = delete_asset_file_family(
            &item_dir.join("scan_v3.png").to_string_lossy(),
            app_data.path(),
        )
        .expect("delete family");

        assert_eq!(deleted, 2);
        assert!(!item_dir.join("scan.png").exists());
        assert!(!item_dir.join("scan_v2.png").exists());
    }

    #[test]
    fn delete_asset_file_family_rejects_paths_outside_app_data_dir() {
        let app_data = tempfile::tempdir().expect("tempdir");
        let outside = tempfile::tempdir().expect("tempdir outside");
        let outside_file = outside.path().join("photo.jpg");
        std::fs::write(&outside_file, b"data").expect("write outside file");

        let result = delete_asset_file_family(&outside_file.to_string_lossy(), app_data.path());

        assert!(result.is_err());
        assert!(outside_file.exists());
    }

    #[test]
    fn delete_asset_file_family_rejects_empty_and_handles_missing_dir() {
        let app_data = tempfile::tempdir().expect("tempdir");

        assert!(delete_asset_file_family("", app_data.path()).is_err());

        let missing = app_data
            .path()
            .join("assets")
            .join("ghost")
            .join("photo.jpg");
        let deleted = delete_asset_file_family(&missing.to_string_lossy(), app_data.path())
            .expect("missing dir should be a no-op");
        assert_eq!(deleted, 0);
    }
}
