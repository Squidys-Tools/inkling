//! Automatic screenshot directory scanner and perceptual `dHash` deduplicator.

use inkling_media::ImageHash;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Maximum screenshot image size imported automatically (32 MiB).
pub const MAX_SCREENSHOT_BYTES: u64 = 32 * 1024 * 1024;
/// Hamming distance threshold below which two screenshots are considered duplicates.
pub const DUPLICATE_HAMMING_THRESHOLD: u32 = 4;

#[derive(Debug, Error)]
pub enum ScreenshotError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("media inspection failed: {0}")]
    Media(#[from] inkling_media::MediaError),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenshotConfig {
    pub enabled: bool,
    pub directories: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredScreenshot {
    pub path: PathBuf,
    pub file_name: String,
    pub dhash: u64,
    pub byte_len: u64,
}

/// Returns true if a filename looks like a supported raster screenshot image.
#[must_use]
pub fn is_screenshot_candidate(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    ext.eq_ignore_ascii_case("png")
        || ext.eq_ignore_ascii_case("jpg")
        || ext.eq_ignore_ascii_case("jpeg")
        || ext.eq_ignore_ascii_case("webp")
}

/// Scans configured directories for new, non-duplicate screenshots.
///
/// # Errors
/// Returns [`ScreenshotError`] if an unreadable directory causes a fatal I/O failure.
pub fn scan_new_screenshots<S: std::hash::BuildHasher>(
    config: &ScreenshotConfig,
    seen_paths: &mut HashSet<PathBuf, S>,
    seen_hashes: &mut Vec<ImageHash>,
) -> Result<Vec<DiscoveredScreenshot>, ScreenshotError> {
    if !config.enabled {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for dir in &config.directories {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || !is_screenshot_candidate(&path) || seen_paths.contains(&path) {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.len() == 0 || meta.len() > MAX_SCREENSHOT_BYTES {
                continue;
            }
            let Ok(bytes) = fs::read(&path) else {
                continue;
            };
            let Ok(decoded) = image::load_from_memory(&bytes) else {
                continue;
            };
            let fp = ImageHash::compute(&decoded);
            seen_paths.insert(path.clone());
            let is_dup = seen_hashes
                .iter()
                .any(|&h| h.hamming_distance(fp) <= DUPLICATE_HAMMING_THRESHOLD);
            if is_dup {
                continue;
            }
            seen_hashes.push(fp);
            let file_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("screenshot.png")
                .to_owned();
            found.push(DiscoveredScreenshot {
                path,
                file_name,
                dhash: fp.0,
                byte_len: meta.len(),
            });
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageBuffer, Rgb};
    use std::io::Cursor;
    use tempfile::tempdir;

    fn make_png(color: [u8; 3]) -> Vec<u8> {
        let img = ImageBuffer::from_fn(32, 32, |x, y| {
            let delta = u8::try_from((x + y) % 40).unwrap_or(0);
            Rgb([
                color[0].saturating_add(delta),
                color[1],
                color[2].saturating_sub(delta),
            ])
        });
        let mut out = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(img)
            .write_to(&mut out, image::ImageFormat::Png)
            .expect("png");
        out.into_inner()
    }

    #[test]
    fn scans_screenshots_and_deduplicates_identical_captures() {
        let dir = tempdir().expect("tempdir");
        let img = make_png([40, 120, 200]);
        fs::write(dir.path().join("shot-1.png"), &img).expect("write 1");
        fs::write(dir.path().join("shot-1-copy.png"), &img).expect("write 2");
        fs::write(dir.path().join("notes.txt"), "ignore me").expect("write txt");

        let cfg = ScreenshotConfig {
            enabled: true,
            directories: vec![dir.path().to_path_buf()],
        };
        let mut seen_paths = HashSet::new();
        let mut seen_hashes = Vec::new();
        let batch = scan_new_screenshots(&cfg, &mut seen_paths, &mut seen_hashes).expect("scan");
        assert_eq!(batch.len(), 1);

        let batch2 = scan_new_screenshots(&cfg, &mut seen_paths, &mut seen_hashes).expect("scan 2");
        assert_eq!(batch2.len(), 0);
    }
}
