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

/// Returns true if a filename looks like a supported raster screenshot image,
/// rejecting hidden dotfiles and in-progress download/temp files.
#[must_use]
pub fn is_screenshot_candidate(path: &Path) -> bool {
    let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if file_name.is_empty() || file_name.starts_with('.') || file_name.starts_with('~') {
        return false;
    }
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    if ext.eq_ignore_ascii_case("part")
        || ext.eq_ignore_ascii_case("crdownload")
        || ext.eq_ignore_ascii_case("tmp")
        || ext.eq_ignore_ascii_case("download")
    {
        return false;
    }
    ext.eq_ignore_ascii_case("png")
        || ext.eq_ignore_ascii_case("jpg")
        || ext.eq_ignore_ascii_case("jpeg")
        || ext.eq_ignore_ascii_case("webp")
}

/// Scans configured directories for new, non-duplicate screenshots.
/// Skips hidden dotfiles, temporary files, directories, and symbolic links.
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
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            // `DirEntry::file_type` does not follow symlinks, so non-regular files and symlinks are skipped.
            if !file_type.is_file() || file_type.is_symlink() {
                continue;
            }
            let path = entry.path();
            if !is_screenshot_candidate(&path) || seen_paths.contains(&path) {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if !meta.file_type().is_file() || meta.len() == 0 || meta.len() > MAX_SCREENSHOT_BYTES {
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

    #[test]
    fn skips_hidden_dotfiles_temp_files_and_symlinks() {
        assert!(!is_screenshot_candidate(Path::new(".DS_Store")));
        assert!(!is_screenshot_candidate(Path::new(".hidden.png")));
        assert!(!is_screenshot_candidate(Path::new("capture.png.part")));
        assert!(!is_screenshot_candidate(Path::new("capture.crdownload")));
        assert!(is_screenshot_candidate(Path::new("capture.png")));

        let dir = tempdir().expect("tempdir");
        let outside = tempdir().expect("outside");
        let real_img = make_png([40, 120, 200]);
        let other_img = make_png([210, 60, 40]);

        fs::write(dir.path().join("valid.png"), &real_img).expect("valid");
        fs::write(dir.path().join(".DS_Store"), &other_img).expect("ds_store");
        fs::write(dir.path().join(".hidden-shot.png"), &other_img).expect("hidden");
        fs::write(dir.path().join("partial.png.part"), &other_img).expect("part");
        fs::write(dir.path().join("browser.crdownload"), &other_img).expect("crdownload");

        #[cfg(unix)]
        {
            let target = outside.path().join("external.png");
            fs::write(&target, &other_img).expect("target");
            std::os::unix::fs::symlink(&target, dir.path().join("linked.png")).expect("symlink");
        }

        let cfg = ScreenshotConfig {
            enabled: true,
            directories: vec![dir.path().to_path_buf()],
        };
        let mut seen_paths = HashSet::new();
        let mut seen_hashes = Vec::new();
        let batch = scan_new_screenshots(&cfg, &mut seen_paths, &mut seen_hashes).expect("scan");
        assert_eq!(batch.len(), 1);
        assert_eq!(batch[0].file_name, "valid.png");
    }
}
