//! Opt-in UVDoc MNN inference and grid-based image remapping.
//!
//! The pinned HeOCR model takes RGB `[1, 3, 712, 488]` input and returns an
//! `(x, y)` sampling grid `[1, 2, 45, 31]`. The grid is expanded with
//! `align_corners=true`, then used to bilinearly sample the upright source.

use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, RgbImage, RgbaImage};
use ocr_rs::mnn::InferenceEngine;
use std::io::Read;
use std::path::Path;

const INPUT_WIDTH: u32 = 488;
const INPUT_HEIGHT: u32 = 712;
const GRID_WIDTH: usize = 31;
const GRID_HEIGHT: usize = 45;
const INPUT_SHAPE: [usize; 4] = [1, 3, INPUT_HEIGHT as usize, INPUT_WIDTH as usize];
const OUTPUT_SHAPE: [usize; 4] = [1, 2, GRID_HEIGHT, GRID_WIDTH];

/// Pack the source as RGB float32 NCHW `[1,3,712,488]`, with values in `[0,1]`.
fn pack_input(image: &DynamicImage) -> Vec<f32> {
    let rgb = image.to_rgb8();
    let resized = image::imageops::resize(&rgb, INPUT_WIDTH, INPUT_HEIGHT, FilterType::Triangle);
    let plane = INPUT_WIDTH as usize * INPUT_HEIGHT as usize;
    let mut input = vec![0.0; 3 * plane];
    for (index, pixel) in resized.pixels().enumerate() {
        input[index] = f32::from(pixel[0]) / 255.0;
        input[plane + index] = f32::from(pixel[1]) / 255.0;
        input[2 * plane + index] = f32::from(pixel[2]) / 255.0;
    }
    input
}

/// Read only a model that still matches the UVDoc release pin.
fn read_verified_model(path: &Path) -> Result<Vec<u8>, String> {
    let mut file = std::fs::File::open(path)
        .map_err(|error| {
            format!(
                "UVDoc: no se pudo abrir el modelo {}: {error}",
                path.display()
            )
        })?
        .take(super::uvdoc_local::MODEL.size + 1);
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(|error| {
        format!(
            "UVDoc: no se pudo leer el modelo {}: {error}",
            path.display()
        )
    })?;
    if bytes.len() as u64 != super::uvdoc_local::MODEL.size
        || crate::asset_history::sha256_hex(&bytes) != super::uvdoc_local::MODEL.sha256
    {
        return Err("UVDoc: el modelo no coincide con el tamaño y SHA-256 fijados".to_string());
    }
    Ok(bytes)
}

/// Bilinearly expand channel-first normalized `(x,y)` coordinates using the
/// same endpoint alignment as UVDoc's `align_corners=true` interpolation.
fn upsample_grid(
    grid: &[f32],
    grid_width: usize,
    grid_height: usize,
    width: u32,
    height: u32,
) -> Result<Vec<f32>, String> {
    let source_plane = grid_width
        .checked_mul(grid_height)
        .ok_or_else(|| "UVDoc: grid dimensions overflow".to_string())?;
    let expected = source_plane
        .checked_mul(2)
        .ok_or_else(|| "UVDoc: grid dimensions overflow".to_string())?;
    if grid_width == 0 || grid_height == 0 || grid.len() != expected {
        return Err("UVDoc: unexpected grid dimensions".to_string());
    }
    if width == 0 || height == 0 {
        return Err("UVDoc: empty image".to_string());
    }
    if !grid.iter().all(|value| value.is_finite()) {
        return Err("UVDoc: grid contains non-finite values".to_string());
    }
    let output_plane = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| "UVDoc: image dimensions overflow".to_string())?;
    let mut full = vec![0.0; output_plane * 2];

    for y in 0..height as usize {
        let (y0, y1, fy) = interpolation_axis(y, height as usize, grid_height);
        for x in 0..width as usize {
            let (x0, x1, fx) = interpolation_axis(x, width as usize, grid_width);
            let source_indices = [
                y0 * grid_width + x0,
                y0 * grid_width + x1,
                y1 * grid_width + x0,
                y1 * grid_width + x1,
            ];
            let target = y * width as usize + x;
            for channel in 0..2 {
                let source_channel = channel * source_plane;
                let top = lerp(
                    grid[source_channel + source_indices[0]],
                    grid[source_channel + source_indices[1]],
                    fx,
                );
                let bottom = lerp(
                    grid[source_channel + source_indices[2]],
                    grid[source_channel + source_indices[3]],
                    fx,
                );
                full[channel * output_plane + target] = lerp(top, bottom, fy);
            }
        }
    }
    Ok(full)
}

fn interpolation_axis(index: usize, output_len: usize, input_len: usize) -> (usize, usize, f32) {
    if output_len <= 1 || input_len <= 1 {
        return (0, 0, 0.0);
    }
    let position = index as f32 * (input_len - 1) as f32 / (output_len - 1) as f32;
    let low = position.floor() as usize;
    let high = (low + 1).min(input_len - 1);
    (low, high, position - low as f32)
}

fn lerp(left: f32, right: f32, amount: f32) -> f32 {
    left * (1.0 - amount) + right * amount
}

/// Remap an image using its full-resolution normalized `(x,y)` sampling grid.
/// Out-of-bounds samples use the zero padding from `grid_sample`.
fn remap(image: &DynamicImage, grid: &[f32]) -> Result<DynamicImage, String> {
    let (width, height) = image.dimensions();
    let plane = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| "UVDoc: image dimensions overflow".to_string())?;
    if width == 0 || height == 0 || grid.len() != plane * 2 {
        return Err("UVDoc: unexpected full-resolution grid dimensions".to_string());
    }
    if !grid.iter().all(|value| value.is_finite()) {
        return Err("UVDoc: grid contains non-finite values".to_string());
    }

    if image.color().has_alpha() {
        let source = image.to_rgba8();
        let remapped = remap_pixels(source.as_raw(), width, height, 4, grid);
        let pixels = RgbaImage::from_raw(width, height, remapped)
            .ok_or_else(|| "UVDoc: could not construct remapped RGBA image".to_string())?;
        Ok(DynamicImage::ImageRgba8(pixels))
    } else {
        let source = image.to_rgb8();
        let remapped = remap_pixels(source.as_raw(), width, height, 3, grid);
        let pixels = RgbImage::from_raw(width, height, remapped)
            .ok_or_else(|| "UVDoc: could not construct remapped RGB image".to_string())?;
        Ok(DynamicImage::ImageRgb8(pixels))
    }
}

fn remap_pixels(source: &[u8], width: u32, height: u32, channels: usize, grid: &[f32]) -> Vec<u8> {
    let plane = width as usize * height as usize;
    let mut output = vec![0; plane * channels];
    for y in 0..height as usize {
        for x in 0..width as usize {
            let target = y * width as usize + x;
            let source_x = (grid[target] + 1.0) * 0.5 * (width.saturating_sub(1) as f32);
            let source_y = (grid[plane + target] + 1.0) * 0.5 * (height.saturating_sub(1) as f32);
            if source_x < 0.0
                || source_x > width.saturating_sub(1) as f32
                || source_y < 0.0
                || source_y > height.saturating_sub(1) as f32
            {
                continue;
            }

            let (x0, x1, fx) = pixel_axis(source_x, width as usize);
            let (y0, y1, fy) = pixel_axis(source_y, height as usize);
            for channel in 0..channels {
                let top_left = source[(y0 * width as usize + x0) * channels + channel] as f32;
                let top_right = source[(y0 * width as usize + x1) * channels + channel] as f32;
                let bottom_left = source[(y1 * width as usize + x0) * channels + channel] as f32;
                let bottom_right = source[(y1 * width as usize + x1) * channels + channel] as f32;
                let top = lerp(top_left, top_right, fx);
                let bottom = lerp(bottom_left, bottom_right, fx);
                output[target * channels + channel] =
                    lerp(top, bottom, fy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    output
}

fn pixel_axis(position: f32, length: usize) -> (usize, usize, f32) {
    if length <= 1 {
        return (0, 0, 0.0);
    }
    let low = (position.floor() as usize).min(length - 2);
    (low, low + 1, position - low as f32)
}

/// Run UVDoc on an upright image and return its bilinearly unwarped pixels.
pub fn unwarp(image: &DynamicImage, model_path: &Path) -> Result<DynamicImage, String> {
    let model = read_verified_model(model_path)?;
    let engine = InferenceEngine::from_buffer(&model, None)
        .map_err(|error| format!("UVDoc: no se pudo cargar el modelo MNN: {error}"))?;
    if engine.input_shape() != INPUT_SHAPE {
        return Err(format!(
            "UVDoc: forma de entrada MNN inesperada: {:?}",
            engine.input_shape()
        ));
    }
    let input = pack_input(image);
    let (grid, output_shape) = engine
        .run_dynamic_raw(&input, &INPUT_SHAPE)
        .map_err(|error| format!("UVDoc: falló la inferencia MNN: {error}"))?;
    if output_shape != OUTPUT_SHAPE {
        return Err(format!(
            "UVDoc: forma de salida MNN inesperada: {output_shape:?}"
        ));
    }
    let (width, height) = image.dimensions();
    let full_grid = upsample_grid(&grid, GRID_WIDTH, GRID_HEIGHT, width, height)?;
    remap(image, &full_grid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, Rgba};

    fn identity_grid(width: u32, height: u32) -> Vec<f32> {
        let plane = width as usize * height as usize;
        let mut grid = vec![0.0; plane * 2];
        for y in 0..height as usize {
            for x in 0..width as usize {
                let index = y * width as usize + x;
                grid[index] = if width <= 1 {
                    0.0
                } else {
                    2.0 * x as f32 / (width - 1) as f32 - 1.0
                };
                grid[plane + index] = if height <= 1 {
                    0.0
                } else {
                    2.0 * y as f32 / (height - 1) as f32 - 1.0
                };
            }
        }
        grid
    }

    #[test]
    fn input_packing_is_rgb_float_nchw_at_the_pinned_model_size() {
        let image = DynamicImage::ImageRgb8(RgbImage::from_pixel(1, 1, Rgb([12, 34, 56])));
        let input = pack_input(&image);
        let plane = INPUT_WIDTH as usize * INPUT_HEIGHT as usize;

        assert_eq!(INPUT_SHAPE, [1, 3, 712, 488]);
        assert_eq!(input.len(), 3 * plane);
        assert_eq!(input[0], 12.0 / 255.0);
        assert_eq!(input[plane], 34.0 / 255.0);
        assert_eq!(input[2 * plane], 56.0 / 255.0);
        assert!(input.iter().all(|value| (0.0..=1.0).contains(value)));
    }

    #[test]
    fn grid_upsampling_is_bilinear_and_aligns_both_endpoints() {
        let grid = [0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0];
        let upsampled = upsample_grid(&grid, 2, 2, 3, 3).unwrap();

        assert_eq!(
            &upsampled[..9],
            &[0.0, 1.0, 2.0, 2.0, 3.0, 4.0, 4.0, 5.0, 6.0]
        );
        assert_eq!(
            &upsampled[9..],
            &[8.0, 9.0, 10.0, 10.0, 11.0, 12.0, 12.0, 13.0, 14.0]
        );
    }

    #[test]
    fn identity_grid_remap_returns_identical_image() {
        let image = DynamicImage::ImageRgb8(RgbImage::from_fn(4, 3, |x, y| {
            Rgb([
                (x * 31 + y * 7) as u8,
                (x * 11 + y * 43) as u8,
                (x * 19 + y * 17) as u8,
            ])
        }));
        let grid = identity_grid(4, 3);

        assert_eq!(remap(&image, &grid).unwrap(), image);
    }

    #[test]
    fn shifted_grid_shifts_pixels_and_uses_zero_padding_outside_the_image() {
        let image = DynamicImage::ImageRgb8(RgbImage::from_fn(4, 2, |x, y| {
            Rgb([(x * 50) as u8, (y * 70) as u8, 0])
        }));
        let plane = 8;
        let mut grid = identity_grid(4, 2);
        for value in &mut grid[..plane] {
            *value += 2.0 / 3.0;
        }

        let shifted = remap(&image, &grid).unwrap().to_rgb8();
        assert_eq!(*shifted.get_pixel(0, 0), Rgb([50, 0, 0]));
        assert_eq!(*shifted.get_pixel(2, 1), Rgb([150, 70, 0]));
        assert_eq!(*shifted.get_pixel(3, 0), Rgb([0, 0, 0]));
    }

    #[test]
    fn remapping_preserves_alpha_only_for_alpha_sources() {
        let rgba = DynamicImage::ImageRgba8(RgbaImage::from_pixel(2, 2, Rgba([20, 40, 60, 80])));
        let rgb = DynamicImage::ImageRgb8(RgbImage::from_pixel(2, 2, Rgb([20, 40, 60])));
        let grid = identity_grid(2, 2);

        assert!(matches!(
            remap(&rgba, &grid).unwrap(),
            DynamicImage::ImageRgba8(_)
        ));
        assert!(matches!(
            remap(&rgb, &grid).unwrap(),
            DynamicImage::ImageRgb8(_)
        ));
        assert_eq!(
            remap(&rgba, &grid).unwrap().get_pixel(0, 0),
            Rgba([20, 40, 60, 80])
        );
    }

    #[test]
    #[ignore = "requires the pinned UVDoc MNN model and F0 real-image fixtures in the supplied temp paths"]
    fn real_mnn_model_loads_and_unwarps_an_f0_page() {
        let model_path = std::env::var_os("ENTROPIA_UVDOC_MODEL")
            .map(std::path::PathBuf::from)
            .expect("set ENTROPIA_UVDOC_MODEL to the pinned .mnn file");
        let f0_root = model_path
            .ancestors()
            .nth(3)
            .expect("the model lives under the F0 temp directory");
        let image_path = f0_root.join("f0-pages").join("DSC00375.jpg");
        let image = crate::image_orient::decode_oriented(&image_path)
            .expect("the F0 real-page image is available");

        let unwarped = unwarp(&image, &model_path).expect("the real MNN model unwarps the page");

        assert_eq!(unwarped.dimensions(), image.dimensions());
        assert_ne!(
            unwarped, image,
            "the UVDoc model must change the real page pixels"
        );
        println!(
            "UVDoc MNN unwarped {} ({}x{})",
            image_path.display(),
            unwarped.width(),
            unwarped.height()
        );
    }
}
