//! Portable directory export and import with duplicate skipping, manifest validation,
//! and ZIP safety guardrails.

mod assets;
mod export;
mod import;
mod manifest;
mod zip_guard;

#[cfg(test)]
mod tests;

pub use export::{LastExport, export_library, last_export};
pub(crate) use import::apply;
pub use import::import_library;
pub(crate) use manifest::{
    ExportManifest, ExportedColor, ExportedItem, ExportedMember, ExportedSpace,
    normalize_space_color_str,
};
pub use manifest::{MAX_IMPORT_ENTRIES, MAX_IMPORT_MANIFEST_BYTES, validate_restore_asset_path};
pub use zip_guard::{ZipArchiveSummary, validate_archive_entry_path, validate_zip_import_bytes};

/// Maximum number of entries permitted inside an imported ZIP archive.
pub const MAX_ZIP_ENTRIES: usize = 10_000;
/// Maximum cumulative uncompressed bytes permitted across a ZIP archive (512 MiB).
pub const MAX_ZIP_UNCOMPRESSED_BYTES: u64 = 512 * 1024 * 1024;
/// Maximum uncompressed-to-compressed ratio permitted for large ZIP entries.
pub const MAX_ZIP_DECOMPRESSION_RATIO: u64 = 100;
const MIN_ZIP_RATIO_CHECK_BYTES: u64 = 64 * 1024;
const ZIP_EOCD_SIG: [u8; 4] = [0x50, 0x4B, 0x05, 0x06];
const ZIP_CDFH_SIG: [u8; 4] = [0x50, 0x4B, 0x01, 0x02];
