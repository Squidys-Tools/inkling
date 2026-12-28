use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Canonical directory layout for a single local inkling library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryPaths {
    root: PathBuf,
}

#[derive(Debug, Error)]
pub enum PathError {
    #[error("i/o error: {0}")]
    Io(#[from] io::Error),
    #[error("path escapes library boundary: {0}")]
    EscapesBoundary(String),
    #[error("invalid relative asset path: {0}")]
    InvalidRelativePath(String),
}

impl LibraryPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn database(&self) -> PathBuf {
        self.root.join("library.sqlite")
    }

    pub fn assets_dir(&self) -> PathBuf {
        self.root.join("assets")
    }

    pub fn item_assets_dir(&self, item_id: &str) -> Result<PathBuf, PathError> {
        validate_single_segment(item_id)?;
        Ok(self.assets_dir().join("items").join(item_id))
    }

    pub fn inbox_dir(&self) -> PathBuf {
        self.root.join("inbox")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }

    pub fn models_dir(&self) -> PathBuf {
        self.root.join("models")
    }

    /// Creates the library root and standard subdirectories if missing.
    pub fn ensure_dirs(&self) -> Result<(), PathError> {
        fs::create_dir_all(self.assets_dir().join("items"))?;
        fs::create_dir_all(self.inbox_dir())?;
        fs::create_dir_all(self.logs_dir())?;
        fs::create_dir_all(self.models_dir())?;
        Ok(())
    }

    /// Resolves a relative asset path stored in SQLite (e.g. `assets/items/<id>/file.png`)
    /// and guarantees the canonical target stays strictly inside the library's `assets/` tree.
    pub fn resolve_existing_asset(&self, relative: &str) -> Result<PathBuf, PathError> {
        self.resolve_contained_asset(relative)
    }

    /// Resolves a strictly validated relative asset path inside the library's `assets/` tree,
    /// rejecting empty segments, null bytes, backslashes, and boundary escapes.
    pub fn resolve_contained_asset(&self, relative: &str) -> Result<PathBuf, PathError> {
        validate_relative_asset(relative)?;
        let candidate = self.root.join(relative);
        let canonical_assets = fs::canonicalize(self.assets_dir())?;
        let canonical_target = fs::canonicalize(&candidate)?;
        if !canonical_target.starts_with(&canonical_assets) {
            return Err(PathError::EscapesBoundary(relative.to_owned()));
        }
        Ok(canonical_target)
    }

    /// Computes a safe target path for writing a new asset under `assets/items/<item_id>/<file>`.
    pub fn plan_item_asset(&self, item_id: &str, file_name: &str) -> Result<PathBuf, PathError> {
        validate_single_segment(item_id)?;
        validate_single_segment(file_name)?;
        Ok(self
            .assets_dir()
            .join("items")
            .join(item_id)
            .join(file_name))
    }
}

fn validate_single_segment(segment: &str) -> Result<(), PathError> {
    if segment.is_empty()
        || segment == "."
        || segment == ".."
        || segment.bytes().any(|b| matches!(b, b'/' | b'\\' | 0))
    {
        return Err(PathError::InvalidRelativePath(segment.to_owned()));
    }
    Ok(())
}

/// Validates a relative asset path in a single pass without intermediate `PathBuf` allocations.
fn validate_relative_asset(relative: &str) -> Result<(), PathError> {
    if relative.is_empty() {
        return Err(PathError::InvalidRelativePath(String::new()));
    }
    let mut has_backslash = false;
    for &byte in relative.as_bytes() {
        if byte == 0 {
            return Err(PathError::InvalidRelativePath(relative.to_owned()));
        }
        if byte == b'\\' {
            has_backslash = true;
        }
    }
    if has_backslash {
        return if relative.contains("..") {
            Err(PathError::EscapesBoundary(relative.to_owned()))
        } else {
            Err(PathError::InvalidRelativePath(relative.to_owned()))
        };
    }
    if relative.starts_with('/') {
        return Err(PathError::EscapesBoundary(relative.to_owned()));
    }

    let mut starts_with_assets = false;
    for (idx, segment) in relative.split('/').enumerate() {
        if segment == ".." {
            return Err(PathError::EscapesBoundary(relative.to_owned()));
        }
        if segment.is_empty() || segment == "." {
            return Err(PathError::InvalidRelativePath(relative.to_owned()));
        }
        if idx == 0 {
            starts_with_assets = segment == "assets";
        }
    }
    if !starts_with_assets {
        return Err(PathError::EscapesBoundary(relative.to_owned()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn resolves_contained_asset_and_blocks_traversal() {
        let dir = tempdir().expect("tempdir");
        let paths = LibraryPaths::new(dir.path());
        paths.ensure_dirs().expect("dirs");

        let item_dir = paths.item_assets_dir("item-1").expect("item dir");
        fs::create_dir_all(&item_dir).expect("mkdir");
        let file = item_dir.join("photo.png");
        fs::write(&file, b"png").expect("write");

        let resolved = paths
            .resolve_existing_asset("assets/items/item-1/photo.png")
            .expect("resolve");
        assert_eq!(resolved, fs::canonicalize(&file).expect("canon"));

        assert!(matches!(
            paths.resolve_existing_asset("../secret.txt"),
            Err(PathError::EscapesBoundary(_))
        ));
        assert!(matches!(
            paths.resolve_existing_asset("assets/../../etc/passwd"),
            Err(PathError::EscapesBoundary(_))
        ));
        assert!(matches!(
            paths.resolve_existing_asset("library.sqlite"),
            Err(PathError::EscapesBoundary(_))
        ));
    }

    #[test]
    fn rejects_empty_segments_null_bytes_and_backslashes_in_contained_asset() {
        let dir = tempdir().expect("tempdir");
        let paths = LibraryPaths::new(dir.path());
        paths.ensure_dirs().expect("dirs");

        let item_dir = paths.item_assets_dir("item-1").expect("item dir");
        fs::create_dir_all(&item_dir).expect("mkdir");
        fs::write(item_dir.join("photo.png"), b"png").expect("write");

        for invalid in [
            "",
            "assets//items/item-1/photo.png",
            "assets/items//item-1/photo.png",
            "assets/items/item-1/photo.png/",
            "assets/./items/item-1/photo.png",
            "assets/items/item-1/photo.png\0.jpg",
            "assets/items/\0/photo.png",
            r"assets\items\item-1\photo.png",
        ] {
            assert!(
                matches!(
                    paths.resolve_contained_asset(invalid),
                    Err(PathError::InvalidRelativePath(_))
                ),
                "expected InvalidRelativePath for `{invalid:?}`"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn blocks_symlink_escape_outside_assets() {
        use std::os::unix::fs::symlink;

        let dir = tempdir().expect("tempdir");
        let outside = tempdir().expect("outside");
        let secret = outside.path().join("secret.txt");
        fs::write(&secret, b"top-secret").expect("write");

        let paths = LibraryPaths::new(dir.path());
        paths.ensure_dirs().expect("dirs");
        let item_dir = paths.item_assets_dir("item-2").expect("item dir");
        fs::create_dir_all(&item_dir).expect("mkdir");
        symlink(&secret, item_dir.join("escape.txt")).expect("symlink");

        assert!(matches!(
            paths.resolve_existing_asset("assets/items/item-2/escape.txt"),
            Err(PathError::EscapesBoundary(_))
        ));
    }

    #[test]
    fn single_pass_validator_classifies_boundary_escapes_and_invalid_segments() {
        assert!(validate_relative_asset("assets/items/item-1/photo.png").is_ok());
        for escape in [
            "/assets/items/item-1/photo.png",
            "assets/../secret.txt",
            r"assets\..\secret.txt",
            "other/file.png",
        ] {
            assert!(
                matches!(
                    validate_relative_asset(escape),
                    Err(PathError::EscapesBoundary(_))
                ),
                "expected EscapesBoundary for `{escape}`"
            );
        }
        for invalid in [
            "",
            "assets/",
            "assets//a.png",
            "assets/./a.png",
            "assets/a .png",
            r"assets\a.png",
        ] {
            assert!(
                matches!(
                    validate_relative_asset(invalid),
                    Err(PathError::InvalidRelativePath(_))
                ),
                "expected InvalidRelativePath for `{invalid:?}`"
            );
        }
    }
}
