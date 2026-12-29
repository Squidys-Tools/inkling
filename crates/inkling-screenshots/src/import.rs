//! Auto-import: new pictures in the watched screenshot folders, each handed over once.
//!
//! Files already in a folder when it starts being watched are never imported. What has been
//! seen is kept in a small file, so pictures that arrive while inkling is closed are imported
//! the next time it runs.

use crate::{
    MAX_SCREENSHOT_BYTES, is_contained_screenshot_file, is_screenshot_candidate,
    read_bounded_screenshot_bytes,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Folders watched at once.
pub const MAX_FOLDERS: usize = 16;
/// A folder larger than this is not a screenshots folder, and is left alone.
const MAX_FILES: usize = 4096;

/// What a file looked like when it was last read: its size and when it was written.
type Stamp = (u64, u128);

#[derive(Debug, Default, Serialize, Deserialize)]
struct Checkpoint {
    folders: BTreeMap<PathBuf, BTreeMap<String, Stamp>>,
    /// Hashes of what was imported, so a copy of a picture is not saved twice.
    imported: BTreeSet<String>,
}

/// A new picture, ready to be saved.
#[derive(Debug)]
pub struct NewShot {
    pub directory: PathBuf,
    pub name: String,
    pub bytes: Vec<u8>,
    stamp: Stamp,
    hash: String,
}

#[derive(Debug)]
pub struct FolderImport {
    file: PathBuf,
    checkpoint: Checkpoint,
    /// Files seen changing, with how they looked: imported once they look the same again.
    settling: BTreeMap<PathBuf, Stamp>,
}

/// The pictures in `directory` now. `None` when it cannot be read or is too large.
fn pictures(directory: &Path) -> Option<Vec<(String, PathBuf, Stamp)>> {
    let canonical = fs::canonicalize(directory).ok()?;
    let mut found = Vec::new();
    for (count, entry) in fs::read_dir(&canonical).ok()?.flatten().enumerate() {
        if count >= MAX_FILES {
            return None;
        }
        let path = entry.path();
        if !is_screenshot_candidate(&path) || !is_contained_screenshot_file(&canonical, &path) {
            continue;
        }
        let (Some(name), Ok(meta)) = (
            entry.file_name().to_str().map(str::to_owned),
            entry.metadata(),
        ) else {
            continue;
        };
        let written = meta
            .modified()
            .ok()
            .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |at| at.as_nanos());
        found.push((name, path, (meta.len(), written)));
    }
    found.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    Some(found)
}

impl FolderImport {
    /// Reads what was seen before from `file`; a missing or unreadable one starts afresh.
    #[must_use]
    pub fn open(file: PathBuf) -> Self {
        let checkpoint = fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            file,
            checkpoint,
            settling: BTreeMap::new(),
        }
    }

    /// Watches exactly `directories`. A folder new to the list keeps the files already in it.
    ///
    /// # Errors
    /// Returns the I/O error if what was seen cannot be written down.
    pub fn watch(&mut self, directories: &[PathBuf]) -> std::io::Result<()> {
        let wanted: BTreeSet<&PathBuf> = directories.iter().take(MAX_FOLDERS).collect();
        let mut changed = wanted.len() != self.checkpoint.folders.len();
        self.checkpoint
            .folders
            .retain(|directory, _| wanted.contains(directory));
        for directory in wanted {
            if self.checkpoint.folders.contains_key(directory) {
                continue;
            }
            // A folder that does not exist yet, as before the first screenshot, has nothing
            // to skip.
            let seen = if directory.exists() {
                let Some(found) = pictures(directory) else {
                    continue;
                };
                found
                    .into_iter()
                    .map(|(name, _, stamp)| (name, stamp))
                    .collect()
            } else {
                BTreeMap::new()
            };
            self.checkpoint.folders.insert(directory.clone(), seen);
            changed = true;
        }
        if changed {
            return self.save();
        }
        Ok(())
    }

    /// New pictures that have stopped changing. A file is offered again until [`Self::done`].
    pub fn poll(&mut self) -> Vec<NewShot> {
        let mut ready = Vec::new();
        let mut offered = BTreeSet::new();
        let mut settling = BTreeMap::new();
        for (directory, seen) in &mut self.checkpoint.folders {
            let Some(found) = pictures(directory) else {
                continue;
            };
            for (name, path, stamp) in found {
                if seen.get(&name) == Some(&stamp) {
                    continue;
                }
                if self.settling.get(&path) != Some(&stamp) {
                    settling.insert(path, stamp);
                    continue;
                }
                settling.insert(path.clone(), stamp);
                let Some(bytes) = read_bounded_screenshot_bytes(&path, MAX_SCREENSHOT_BYTES) else {
                    continue;
                };
                // Half a picture is not one yet.
                if u64::try_from(bytes.len()) != Ok(stamp.0)
                    || inkling_media::decode_image_checked(&bytes).is_err()
                {
                    continue;
                }
                let hash = Sha256::digest(&bytes)
                    .iter()
                    .fold(String::new(), |mut hex, byte| {
                        let _ = write!(hex, "{byte:02x}");
                        hex
                    });
                if self.checkpoint.imported.contains(&hash) || !offered.insert(hash.clone()) {
                    seen.insert(name, stamp);
                    continue;
                }
                ready.push(NewShot {
                    directory: directory.clone(),
                    name,
                    bytes,
                    stamp,
                    hash,
                });
            }
        }
        self.settling = settling;
        ready
    }

    /// `shot` is in the library.
    ///
    /// # Errors
    /// Returns the I/O error if what was seen cannot be written down.
    pub fn done(&mut self, shot: &NewShot) -> std::io::Result<()> {
        if let Some(seen) = self.checkpoint.folders.get_mut(&shot.directory) {
            seen.insert(shot.name.clone(), shot.stamp);
        }
        self.checkpoint.imported.insert(shot.hash.clone());
        self.save()
    }

    fn save(&self) -> std::io::Result<()> {
        let temporary = self.file.with_extension("json.tmp");
        fs::write(&temporary, serde_json::to_vec(&self.checkpoint)?)?;
        fs::rename(temporary, &self.file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageBuffer, Rgb};
    use std::io::Cursor;
    use tempfile::tempdir;

    fn png(shade: u8) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(ImageBuffer::from_pixel(8, 8, Rgb([shade, 0, 0])))
            .write_to(&mut out, image::ImageFormat::Png)
            .expect("png");
        out.into_inner()
    }

    fn take(import: &mut FolderImport) -> Vec<String> {
        import
            .poll()
            .into_iter()
            .map(|shot| {
                import.done(&shot).expect("checkpoint");
                shot.name
            })
            .collect()
    }

    #[test]
    fn imports_only_what_arrives_once_it_settles_and_only_once() {
        let library = tempdir().expect("library");
        let shots = tempdir().expect("shots");
        let file = library.path().join("auto-import.json");
        fs::write(shots.path().join("old.png"), png(1)).expect("old");
        let folders = [shots.path().to_path_buf()];

        let mut import = FolderImport::open(file.clone());
        import.watch(&folders).expect("watch");
        assert_eq!(take(&mut import), Vec::<String>::new());

        // Still being written: the first look only notes it.
        let whole = png(2);
        fs::write(shots.path().join("new.png"), &whole[..10]).expect("half");
        assert_eq!(take(&mut import), Vec::<String>::new());
        assert_eq!(take(&mut import), Vec::<String>::new(), "half a picture");
        fs::write(shots.path().join("new.png"), &whole).expect("whole");
        assert_eq!(take(&mut import), Vec::<String>::new());
        assert_eq!(take(&mut import), ["new.png"]);
        assert_eq!(take(&mut import), Vec::<String>::new());

        // A copy of it is the same picture.
        fs::write(shots.path().join("copy.png"), &whole).expect("copy");
        assert_eq!(take(&mut import), Vec::<String>::new());
        assert_eq!(take(&mut import), Vec::<String>::new());

        // What arrives while inkling is closed is imported when it runs again.
        drop(import);
        fs::write(shots.path().join("later.png"), png(3)).expect("later");
        let mut import = FolderImport::open(file);
        import.watch(&folders).expect("watch");
        assert_eq!(take(&mut import), Vec::<String>::new());
        assert_eq!(take(&mut import), ["later.png"]);
    }

    #[test]
    fn a_shot_that_was_not_saved_is_offered_again() {
        let library = tempdir().expect("library");
        let shots = tempdir().expect("shots");
        // The folder appears with the first screenshot.
        let folder = shots.path().join("Screenshots");
        let mut import = FolderImport::open(library.path().join("auto-import.json"));
        import.watch(std::slice::from_ref(&folder)).expect("watch");
        fs::create_dir(&folder).expect("folder");
        fs::write(folder.join("first.png"), png(4)).expect("first");
        assert_eq!(import.poll().len(), 0);
        assert_eq!(import.poll().len(), 1);
        assert_eq!(import.poll().len(), 1);
    }
}
