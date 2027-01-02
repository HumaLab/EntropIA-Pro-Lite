//! Thumbnails of the start page's sites: a small PNG of the page as the person
//! last saw it, one per site, kept in the cache (rebuilt by visiting again).
//!
//! The site is the address's host without `www.`, the same key the start page
//! shows under each tile (`shortcutHost` in `navegador-shortcuts.ts`). Only that
//! key reaches the disk, checked here, so a name from the renderer can never
//! leave the thumbnails' folder.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use base64::Engine;
use image::imageops::FilterType;
use image::ImageFormat;

/// The cache root is shared, but authenticated page previews belong to one edition.
pub const DIR: &str = if cfg!(feature = "local-ml") {
    "navegador-thumbs/pro"
} else {
    "navegador-thumbs/lite"
};
/// The tile's picture: 16:10, small enough to read a dozen at once.
pub const WIDTH: u32 = 320;
pub const HEIGHT: u32 = 200;
/// More than the start page can hold (24 tiles), as a bound on one request.
pub const MAX_KEYS: usize = 64;

/// The site key of a web address: its host, lowercase, without `www.`.
pub fn host_key(address: &str) -> Option<String> {
    let url = url::Url::parse(address).ok()?;
    if url.scheme() != "https" && url.scheme() != "http" {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    valid_key(host.strip_prefix("www.").unwrap_or(&host))
}

/// The key itself when it is a plain host name; `None` for anything else.
pub fn valid_key(key: &str) -> Option<String> {
    let plain = !key.is_empty()
        && key.len() <= 253
        && !key.starts_with('.')
        && !key.contains("..")
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-');
    plain.then(|| key.to_string())
}

/// The top of the page, cut to 16:10 and scaled to the tile, as a PNG.
pub fn shrink(png: &[u8]) -> Result<Vec<u8>, String> {
    let page = image::load_from_memory(png).map_err(|e| format!("Unreadable capture: {e}"))?;
    let (width, height) = (page.width(), page.height());
    if width == 0 || height == 0 {
        return Err("Empty capture".to_string());
    }
    // As wide as the page when it is tall enough; else as wide as 16:10 allows.
    let tall_enough = u64::from(height) * 16 >= u64::from(width) * 10;
    let (crop_w, crop_h) = if tall_enough {
        (width, (u64::from(width) * 10 / 16) as u32)
    } else {
        ((u64::from(height) * 16 / 10) as u32, height)
    };
    let left = (width - crop_w) / 2;
    let top_of_page = page
        .crop_imm(left, 0, crop_w.max(1), crop_h.max(1))
        .resize_exact(WIDTH, HEIGHT, FilterType::Triangle);
    let mut out = Cursor::new(Vec::new());
    top_of_page
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|e| format!("Could not encode the thumbnail: {e}"))?;
    Ok(out.into_inner())
}

fn file_for(dir: &Path, key: &str) -> PathBuf {
    dir.join(format!("{key}.png"))
}

/// Keep `png` as the thumbnail of `key`, replacing the previous one whole.
pub fn write(dir: &Path, key: &str, png: &[u8]) -> Result<(), String> {
    let key = valid_key(key).ok_or_else(|| "Not a site name".to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let partial = dir.join(format!("{key}.png.part"));
    std::fs::write(&partial, png).map_err(|e| e.to_string())?;
    std::fs::rename(&partial, file_for(dir, &key)).map_err(|e| {
        let _ = std::fs::remove_file(&partial);
        e.to_string()
    })
}

/// The saved thumbnails of `keys` as `data:` URLs; a site without one is absent.
pub fn read_data_urls(dir: &Path, keys: &[String]) -> HashMap<String, String> {
    keys.iter()
        .take(MAX_KEYS)
        .filter_map(|key| valid_key(key))
        .filter_map(|key| {
            let bytes = std::fs::read(file_for(dir, &key)).ok()?;
            let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
            Some((key, format!("data:image/png;base64,{encoded}")))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    fn png(width: u32, height: u32) -> Vec<u8> {
        let page = ImageBuffer::from_fn(width, height, |_, y| {
            if y < 10 {
                Rgba([200u8, 0, 0, 255])
            } else {
                Rgba([0u8, 0, 200, 255])
            }
        });
        let mut out = Cursor::new(Vec::new());
        page.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn the_key_is_the_host_without_www_as_the_start_page_shows_it() {
        assert_eq!(
            host_key("https://www.europeana.eu/es/collections").as_deref(),
            Some("europeana.eu")
        );
        assert_eq!(
            host_key("https://Scholar.Google.com/").as_deref(),
            Some("scholar.google.com")
        );
        assert_eq!(
            host_key("http://localhost:8080/").as_deref(),
            Some("localhost")
        );
        assert_eq!(host_key("about:blank"), None);
        assert_eq!(host_key("file:///C:/x"), None);
    }

    #[test]
    fn a_key_from_outside_never_names_another_folder() {
        assert_eq!(valid_key("archive.org").as_deref(), Some("archive.org"));
        for bad in [
            "../x",
            "a/b",
            "a\\b",
            "..",
            ".hidden",
            "",
            "UPPER.com",
            "a..b",
        ] {
            assert_eq!(valid_key(bad), None, "{bad}");
        }
    }

    #[test]
    fn shrinks_the_top_of_the_page_to_the_tile() {
        for (w, h) in [(1200, 700), (1200, 3000), (800, 200)] {
            let small = image::load_from_memory(&shrink(&png(w, h)).unwrap()).unwrap();
            assert_eq!((small.width(), small.height()), (WIDTH, HEIGHT), "{w}x{h}");
        }
        assert!(shrink(b"not a png").is_err());
    }

    #[test]
    fn writes_and_reads_back_only_the_asked_sites() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "archive.org", b"PNG1").unwrap();
        write(dir.path(), "archive.org", b"PNG2").unwrap();
        assert!(write(dir.path(), "../evil", b"x").is_err());

        let found = read_data_urls(
            dir.path(),
            &["archive.org".into(), "missing.org".into(), "../evil".into()],
        );
        assert_eq!(found.len(), 1);
        let expected = base64::engine::general_purpose::STANDARD.encode(b"PNG2");
        assert_eq!(
            found["archive.org"],
            format!("data:image/png;base64,{expected}")
        );
        assert!(!dir.path().join("archive.org.png.part").exists());
    }
}
