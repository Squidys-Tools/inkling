//! Screenshots: capturing a region of the screen, and finding new ones in watched folders.

pub mod capture;
pub mod import;

use inkling_media::{ImageHash, decode_image_checked};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::io::Read as _;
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

#[inline]
#[must_use]
fn is_screenshot_file_name(file_name: &OsStr) -> bool {
    let Some(name) = file_name.to_str() else {
        return false;
    };
    let bytes = name.as_bytes();
    let len = bytes.len();
    if len < 5 || bytes[0] == b'.' || bytes[0] == b'~' {
        return false;
    }
    if bytes[len - 4] == b'.' {
        let ext = &bytes[len - 3..];
        return ext.eq_ignore_ascii_case(b"png") || ext.eq_ignore_ascii_case(b"jpg");
    }
    if len >= 6 && bytes[len - 5] == b'.' {
        let ext = &bytes[len - 4..];
        return ext.eq_ignore_ascii_case(b"jpeg") || ext.eq_ignore_ascii_case(b"webp");
    }
    false
}

/// Returns `true` if a filename looks like a supported raster screenshot image.
///
/// Rejects hidden dotfiles and in-progress download or temporary files.
#[must_use]
pub fn is_screenshot_candidate(path: &Path) -> bool {
    path.file_name().is_some_and(is_screenshot_file_name)
}

/// Scans configured directories for new, non-duplicate screenshots.
///
/// Skips empty directory lists, non-existent folders, hidden dotfiles, temp files, and symlinks.
///
/// # Errors
/// Returns [`ScreenshotError`] if an unreadable directory causes a fatal I/O failure.
pub fn scan_new_screenshots<S: std::hash::BuildHasher>(
    config: &ScreenshotConfig,
    seen_paths: &mut HashSet<PathBuf, S>,
    seen_hashes: &mut Vec<ImageHash>,
) -> Result<Vec<DiscoveredScreenshot>, ScreenshotError> {
    if !config.enabled || config.directories.is_empty() {
        return Ok(Vec::new());
    }
    let mut found = Vec::with_capacity(config.directories.len().saturating_mul(4));
    let mut scanned_dirs = HashSet::with_capacity(config.directories.len());
    for dir in &config.directories {
        if dir.as_os_str().is_empty() || !dir.is_dir() {
            continue;
        }
        let Ok(canonical) = fs::canonicalize(dir) else {
            continue;
        };
        if !scanned_dirs.insert(canonical.clone()) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&canonical) else {
            continue;
        };
        for entry in entries.flatten() {
            if let Some(discovered) = inspect_dir_entry(&entry, &canonical, seen_paths, seen_hashes)
            {
                found.push(discovered);
            }
        }
    }
    found.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

/// Returns `true` only when `candidate` is a non-symlink regular file whose canonical path
/// remains strictly inside `canonical_watched_dir`.
#[must_use]
pub fn is_contained_screenshot_file(canonical_watched_dir: &Path, candidate: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(candidate) else {
        return false;
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return false;
    }
    let Ok(canonical_candidate) = fs::canonicalize(candidate) else {
        return false;
    };
    canonical_candidate.starts_with(canonical_watched_dir)
}

fn read_bounded_screenshot_bytes(path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
    let file = fs::File::open(path).ok()?;
    let file_meta = file.metadata().ok()?;
    if !file_meta.is_file() || file_meta.len() == 0 || file_meta.len() > max_bytes {
        return None;
    }
    let initial_cap = usize::try_from(file_meta.len().min(max_bytes)).unwrap_or(0);
    let mut bytes = Vec::with_capacity(initial_cap);
    file.take(max_bytes + 1).read_to_end(&mut bytes).ok()?;
    let actual_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if actual_len == 0 || actual_len > max_bytes {
        return None;
    }
    Some(bytes)
}

fn inspect_dir_entry<S: std::hash::BuildHasher>(
    entry: &fs::DirEntry,
    canonical_watched_dir: &Path,
    seen_paths: &mut HashSet<PathBuf, S>,
    seen_hashes: &mut Vec<ImageHash>,
) -> Option<DiscoveredScreenshot> {
    let file_name_os = entry.file_name();
    if !is_screenshot_file_name(&file_name_os) {
        return None;
    }
    let file_type = entry.file_type().ok()?;
    // `DirEntry::file_type` does not follow symlinks, so non-regular files and symlinks are skipped.
    if !file_type.is_file() || file_type.is_symlink() {
        return None;
    }
    let path = entry.path();
    if seen_paths.contains(&path) {
        return None;
    }
    if !is_contained_screenshot_file(canonical_watched_dir, &path) {
        return None;
    }
    let bytes = read_bounded_screenshot_bytes(&path, MAX_SCREENSHOT_BYTES)?;
    let byte_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let decoded = decode_image_checked(&bytes).ok()?;
    let fp = ImageHash::compute(&decoded);
    let is_dup = seen_hashes
        .iter()
        .any(|&h| h.hamming_distance(fp) <= DUPLICATE_HAMMING_THRESHOLD);
    if is_dup {
        seen_paths.insert(path);
        return None;
    }
    seen_paths.insert(path.clone());
    seen_hashes.push(fp);
    let file_name = file_name_os.to_str().unwrap_or("screenshot.png").to_owned();
    Some(DiscoveredScreenshot {
        path,
        file_name,
        dhash: fp.0,
        byte_len,
    })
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

    fn make_patterned_png(seed: u32) -> Vec<u8> {
        let img = ImageBuffer::from_fn(32, 32, |x, y| {
            let luma = match seed {
                0 => 255_u8.saturating_sub(u8::try_from(x * 7).unwrap_or(0)),
                1 => u8::try_from(x * 7).unwrap_or(0),
                _ if y < 16 => 255_u8.saturating_sub(u8::try_from(x * 7).unwrap_or(0)),
                _ => u8::try_from(x * 7).unwrap_or(0),
            };
            Rgb([luma, luma, luma])
        });
        let mut out = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(img)
            .write_to(&mut out, image::ImageFormat::Png)
            .expect("png");
        out.into_inner()
    }

    #[test]
    fn matches_supported_extensions_case_insensitively() {
        assert!(is_screenshot_candidate(Path::new("shot.PNG")));
        assert!(is_screenshot_candidate(Path::new("shot.JpG")));
        assert!(is_screenshot_candidate(Path::new("shot.JPEG")));
        assert!(is_screenshot_candidate(Path::new("shot.WebP")));
        assert!(!is_screenshot_candidate(Path::new("shot.tmp")));
        assert!(!is_screenshot_candidate(Path::new("shot.download")));
        assert!(!is_screenshot_candidate(Path::new("~temp.png")));
        assert!(!is_screenshot_candidate(Path::new("no_extension")));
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
    fn returns_distinct_screenshots_in_deterministic_sorted_order() {
        let dir = tempdir().expect("tempdir");
        fs::write(dir.path().join("c-shot.png"), make_patterned_png(0)).expect("write c");
        fs::write(dir.path().join("a-shot.png"), make_patterned_png(1)).expect("write a");
        fs::write(dir.path().join("b-shot.png"), make_patterned_png(2)).expect("write b");

        let cfg = ScreenshotConfig {
            enabled: true,
            directories: vec![dir.path().to_path_buf()],
        };
        let mut seen_paths = HashSet::new();
        let mut seen_hashes = Vec::new();
        let batch = scan_new_screenshots(&cfg, &mut seen_paths, &mut seen_hashes).expect("scan");
        let names: Vec<&str> = batch.iter().map(|s| s.file_name.as_str()).collect();
        assert_eq!(names, vec!["a-shot.png", "b-shot.png", "c-shot.png"]);
    }

    #[test]
    fn skips_hidden_dotfiles_temp_files_and_symlinks() {
        assert!(!is_screenshot_candidate(Path::new(".DS_Store")));
        assert!(!is_screenshot_candidate(Path::new(".hidden.png")));
        assert!(!is_screenshot_candidate(Path::new("capture.png.part")));
        assert!(!is_screenshot_candidate(Path::new("capture.crdownload")));
        assert!(is_screenshot_candidate(Path::new("capture.png")));
        assert!(!is_screenshot_file_name(OsStr::new("notes.txt")));
        assert!(is_screenshot_file_name(OsStr::new("capture.png")));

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

    #[test]
    fn handles_empty_directory_lists_nonexistent_and_duplicate_folders_gracefully() {
        let mut seen_paths = HashSet::new();
        let mut seen_hashes = Vec::new();

        let empty_cfg = ScreenshotConfig {
            enabled: true,
            directories: Vec::new(),
        };
        let empty =
            scan_new_screenshots(&empty_cfg, &mut seen_paths, &mut seen_hashes).expect("empty");
        assert_eq!(empty.len(), 0);

        let dir = tempdir().expect("tempdir");
        let regular_file = dir.path().join("not-a-folder.txt");
        fs::write(&regular_file, b"plain text").expect("write file");
        let missing_dir = dir.path().join("does-not-exist");

        let invalid_cfg = ScreenshotConfig {
            enabled: true,
            directories: vec![PathBuf::new(), missing_dir.clone(), regular_file.clone()],
        };
        let invalid =
            scan_new_screenshots(&invalid_cfg, &mut seen_paths, &mut seen_hashes).expect("invalid");
        assert_eq!(invalid.len(), 0);

        fs::write(dir.path().join("shot.png"), make_png([90, 140, 220])).expect("write shot");
        let mixed_cfg = ScreenshotConfig {
            enabled: true,
            directories: vec![
                missing_dir,
                regular_file,
                dir.path().to_path_buf(),
                dir.path().to_path_buf(),
            ],
        };
        let mixed =
            scan_new_screenshots(&mixed_cfg, &mut seen_paths, &mut seen_hashes).expect("mixed");
        assert_eq!(mixed.len(), 1);
        assert_eq!(mixed[0].file_name, "shot.png");
    }

    #[test]
    fn rejects_escaping_symlinks_and_enforces_bounded_screenshot_file_size() {
        let watched = tempdir().expect("watched");
        let outside = tempdir().expect("outside");
        let canonical_watched = fs::canonicalize(watched.path()).expect("canonical");

        let valid_path = watched.path().join("ok.png");
        let png = make_png([30, 90, 210]);
        fs::write(&valid_path, &png).expect("write ok");
        assert!(is_contained_screenshot_file(
            &canonical_watched,
            &valid_path
        ));
        assert!(read_bounded_screenshot_bytes(&valid_path, MAX_SCREENSHOT_BYTES).is_some());
        assert!(read_bounded_screenshot_bytes(&valid_path, 16).is_none());

        #[cfg(unix)]
        {
            let outside_img = outside.path().join("secret.png");
            fs::write(&outside_img, &png).expect("write outside");
            let escape_link = watched.path().join("escape.png");
            std::os::unix::fs::symlink(&outside_img, &escape_link).expect("symlink");
            assert!(!is_contained_screenshot_file(
                &canonical_watched,
                &escape_link
            ));
        }
    }
}
