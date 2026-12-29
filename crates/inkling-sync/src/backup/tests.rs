use super::manifest::*;
use super::zip_guard::*;
use super::*;
use crate::SyncError;
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_protocol::SpaceColor;
use inkling_protocol::rpc::{CreateNoteInput, CreateSpaceInput, UpdateItemInput};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::tempdir;

#[test]
fn normalizes_space_colors_without_intermediate_lowercase_allocations() {
    assert_eq!(normalize_space_color_str("  ORANGE "), "orange");
    assert_eq!(normalize_space_color_str("Green"), "green");
    assert_eq!(normalize_space_color_str("pInK"), "pink");
    assert_eq!(normalize_space_color_str("PURPLE"), "purple");
    assert_eq!(normalize_space_color_str("yellow"), "yellow");
    assert_eq!(normalize_space_color_str("unknown"), "blue");
    assert_eq!(normalize_space_color_str(""), "blue");
}

#[tokio::test]
async fn exports_empty_library_and_skips_missing_asset_files_without_aborting() {
    let src_dir = tempdir().expect("src");
    let empty_export = tempdir().expect("empty_export");
    let missing_export = tempdir().expect("missing_export");
    let paths = LibraryPaths::new(src_dir.path());
    paths.ensure_dirs().expect("dirs");

    let db = LibraryDb::open_in_memory().await.expect("db");
    let empty_report = export_library(&db, &paths, empty_export.path(), 0)
        .await
        .expect("empty export");
    assert_eq!(empty_report.items, 0);
    assert_eq!(empty_report.spaces, 0);
    assert_eq!(empty_report.asset_files, 0);
    assert_eq!(empty_report.skipped_assets, 0);
    let manifest_meta =
        fs::metadata(Path::new(&empty_report.directory).join("manifest.json")).expect("meta");
    assert_eq!(empty_report.database_bytes, manifest_meta.len());

    let created = db
        .create_note(CreateNoteInput {
            title: Some("With Missing Asset".to_owned()),
            body: "still exports".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("create note");
    let _ = db
        .update_item(UpdateItemInput {
            id: created.detail.id,
            title: None,
            description: None,
            body: None,
            body_format: None,
            note: None,
            source_url: None,
            source_label: None,
            local_asset_path: Some("assets/items/nonexistent/missing.png".to_owned()),
            thumbnail_path: Some(String::new()),
            metadata: None,
            metadata_patch: None,
        })
        .await
        .expect("update item");

    let report = export_library(&db, &paths, missing_export.path(), 0)
        .await
        .expect("export with missing asset");
    assert_eq!(report.items, 1);
    assert_eq!(report.asset_files, 0);
    assert_eq!(report.skipped_assets, 1);
}

#[tokio::test]
async fn preserves_space_order_and_colors_across_export_import_round_trip() {
    let src_dir = tempdir().expect("src");
    let export_dir = tempdir().expect("export");
    let paths = LibraryPaths::new(src_dir.path());
    paths.ensure_dirs().expect("dirs");

    let src_db = LibraryDb::open_in_memory().await.expect("src db");
    let first = src_db
        .create_space(CreateSpaceInput {
            name: "Reading".to_owned(),
            color: Some(SpaceColor::Orange),
            query: None,
            kind: None,
        })
        .await
        .expect("first space");
    let second = src_db
        .create_space(CreateSpaceInput {
            name: "Design".to_owned(),
            color: Some(SpaceColor::Purple),
            query: None,
            kind: None,
        })
        .await
        .expect("second space");
    let third = src_db
        .create_space(CreateSpaceInput {
            name: "Recipes".to_owned(),
            color: Some(SpaceColor::Green),
            query: None,
            kind: None,
        })
        .await
        .expect("third space");

    // Reorder so final order is Recipes (Green), Design (Purple), Reading (Orange).
    let _ = src_db
        .swap_spaces(&first.id, &third.id)
        .await
        .expect("swap spaces");
    let expected_before = src_db.list_spaces().await.expect("list src");
    assert_eq!(expected_before.len(), 3);
    assert_eq!(expected_before[0].id, third.id);
    assert_eq!(expected_before[1].id, second.id);
    assert_eq!(expected_before[2].id, first.id);

    let exp = export_library(&src_db, &paths, export_dir.path(), 0)
        .await
        .expect("export");
    assert_eq!(exp.spaces, 3);

    let dst_dir = tempdir().expect("dst");
    let dst_paths = LibraryPaths::new(dst_dir.path());
    dst_paths.ensure_dirs().expect("dirs");
    let dst_db = LibraryDb::open_in_memory().await.expect("dst db");
    let imp = import_library(&dst_db, &dst_paths, Path::new(&exp.directory))
        .await
        .expect("import");
    assert_eq!(imp.imported_spaces, 3);
    assert_eq!(imp.skipped_duplicate_spaces, 0);

    let restored = dst_db.list_spaces().await.expect("list dst");
    let restored_summary: Vec<(&str, SpaceColor, i64)> = restored
        .iter()
        .map(|s| (s.name.as_str(), s.color, s.position))
        .collect();
    let expected_summary: Vec<(&str, SpaceColor, i64)> = expected_before
        .iter()
        .map(|s| (s.name.as_str(), s.color, s.position))
        .collect();
    assert_eq!(restored_summary, expected_summary);

    let second_imp = import_library(&dst_db, &dst_paths, Path::new(&exp.directory))
        .await
        .expect("re-import");
    assert_eq!(second_imp.imported_spaces, 0);
    assert_eq!(second_imp.skipped_duplicate_spaces, 3);
}

#[tokio::test]
async fn streams_manifest_bytes_accurately_and_exports_shared_asset_dir() {
    let src_dir = tempdir().expect("src");
    let export_dir = tempdir().expect("export");
    let paths = LibraryPaths::new(src_dir.path());
    paths.ensure_dirs().expect("dirs");

    let asset_dir = src_dir.path().join("assets").join("shared");
    fs::create_dir_all(&asset_dir).expect("asset dir");
    fs::write(asset_dir.join("a.bin"), b"payload-a").expect("write a");
    fs::write(asset_dir.join("b.bin"), b"payload-b-longer").expect("write b");

    let db = LibraryDb::open_in_memory().await.expect("db");
    let note = db
        .create_note(CreateNoteInput {
            title: Some("Asset Note".to_owned()),
            body: "with two files".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("note");
    let _ = db
        .update_item(UpdateItemInput {
            id: note.detail.id,
            title: None,
            description: None,
            body: None,
            body_format: None,
            note: None,
            source_url: None,
            source_label: None,
            local_asset_path: Some("assets/shared/a.bin".to_owned()),
            thumbnail_path: Some("assets/shared/b.bin".to_owned()),
            metadata: None,
            metadata_patch: None,
        })
        .await
        .expect("update");

    let report = export_library(&db, &paths, export_dir.path(), 0)
        .await
        .expect("export");
    assert_eq!(report.asset_files, 2);
    assert_eq!(report.assets_bytes, 9 + 16);
    let folder = PathBuf::from(&report.directory);
    let on_disk = fs::metadata(folder.join("manifest.json"))
        .expect("manifest meta")
        .len();
    assert_eq!(report.database_bytes, on_disk);
    assert!(folder.join("assets/shared/a.bin").exists());
    assert!(folder.join("assets/shared/b.bin").exists());
}

#[tokio::test]
async fn import_deduplicates_duplicate_entries_within_single_manifest() {
    let export_dir = tempdir().expect("export");
    let manifest = ExportManifest {
        version: 1,
        items: vec![
            ExportedItem {
                id: "item-dup".to_owned(),
                kind: "note".to_owned(),
                title: Some("First".to_owned()),
                description: None,
                body: "one".to_owned(),
                body_format: "plain".to_owned(),
                note: String::new(),
                source_url: None,
                source_label: None,
                local_asset_path: None,
                thumbnail_path: None,
                ocr_text: String::new(),
                metadata: "{}".to_owned(),
                created_at: 100,
                updated_at: 100,
                archived: 0,
                favorite: 0,
            },
            ExportedItem {
                id: "item-dup".to_owned(),
                kind: "note".to_owned(),
                title: Some("Second".to_owned()),
                description: None,
                body: "two".to_owned(),
                body_format: "plain".to_owned(),
                note: String::new(),
                source_url: None,
                source_label: None,
                local_asset_path: None,
                thumbnail_path: None,
                ocr_text: String::new(),
                metadata: "{}".to_owned(),
                created_at: 101,
                updated_at: 101,
                archived: 0,
                favorite: 0,
            },
        ],
        spaces: Vec::new(),
        ..ExportManifest::default()
    };
    let _ = write_manifest_file(export_dir.path(), &manifest).expect("write manifest");

    let dst_paths = LibraryPaths::new(export_dir.path().join("restored"));
    dst_paths.ensure_dirs().expect("dirs");
    let db = LibraryDb::open_in_memory().await.expect("db");
    let report = import_library(&db, &dst_paths, export_dir.path())
        .await
        .expect("import");
    assert_eq!(report.imported_items, 1);
    assert_eq!(report.skipped_duplicate_items, 1);
}

fn build_synthetic_zip(entries: &[(&str, u32, u32)]) -> Vec<u8> {
    let mut cd = Vec::new();
    for &(name, compressed, uncompressed) in entries {
        let name_bytes = name.as_bytes();
        cd.extend_from_slice(&ZIP_CDFH_SIG);
        cd.extend_from_slice(&[0u8; 16]);
        cd.extend_from_slice(&compressed.to_le_bytes());
        cd.extend_from_slice(&uncompressed.to_le_bytes());
        let name_len = u16::try_from(name_bytes.len()).expect("short name");
        cd.extend_from_slice(&name_len.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&[0u8; 12]);
        cd.extend_from_slice(name_bytes);
    }
    let cd_size = u32::try_from(cd.len()).expect("cd size");
    let count = u16::try_from(entries.len()).expect("entry count");
    let mut out = cd;
    out.extend_from_slice(&ZIP_EOCD_SIG);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[tokio::test]
async fn enforces_zip_ratio_entry_limit_and_zip_slip_rejection_on_import() {
    let valid_zip = build_synthetic_zip(&[
        ("manifest.json", 512, 1024),
        ("assets/items/1/photo.png", 4096, 8192),
    ]);
    let summary = validate_zip_import_bytes(&valid_zip).expect("valid zip");
    assert_eq!(summary.entry_count, 2);
    assert_eq!(summary.total_uncompressed_bytes, 9216);

    let bomb_zip = build_synthetic_zip(&[("assets/bomb.bin", 100, 50_000_000)]);
    assert!(matches!(
        validate_zip_import_bytes(&bomb_zip),
        Err(SyncError::ImportLimitExceeded(_))
    ));

    let slip_zip = build_synthetic_zip(&[("../escape.txt", 10, 10)]);
    assert!(matches!(
        validate_zip_import_bytes(&slip_zip),
        Err(SyncError::UnsafePath(_))
    ));

    let abs_zip = build_synthetic_zip(&[("/etc/passwd", 10, 10)]);
    assert!(matches!(
        validate_zip_import_bytes(&abs_zip),
        Err(SyncError::UnsafePath(_))
    ));

    assert!(matches!(
        validate_zip_import_bytes_with_limits(&valid_zip, 1, MAX_ZIP_UNCOMPRESSED_BYTES, 100),
        Err(SyncError::ImportLimitExceeded(_))
    ));

    let export_dir = tempdir().expect("export");
    let malicious = ExportManifest {
        version: 1,
        items: vec![ExportedItem {
            id: "item-slip".to_owned(),
            kind: "note".to_owned(),
            title: Some("Slip".to_owned()),
            description: None,
            body: String::new(),
            body_format: "plain".to_owned(),
            note: String::new(),
            source_url: None,
            source_label: None,
            local_asset_path: Some("../../etc/passwd".to_owned()),
            thumbnail_path: None,
            ocr_text: String::new(),
            metadata: "{}".to_owned(),
            created_at: 1,
            updated_at: 1,
            archived: 0,
            favorite: 0,
        }],
        spaces: Vec::new(),
        ..ExportManifest::default()
    };
    let _ = write_manifest_file(export_dir.path(), &malicious).expect("write");
    let db = LibraryDb::open_in_memory().await.expect("db");
    assert!(matches!(
        import_library(
            &db,
            &LibraryPaths::new(export_dir.path()),
            export_dir.path()
        )
        .await,
        Err(SyncError::UnsafePath(_))
    ));
}

#[tokio::test]
async fn rejects_traversal_and_escaping_symlinks_during_export_and_restore() {
    let src_dir = tempdir().expect("src");
    let export_dir = tempdir().expect("export");
    let outside_dir = tempdir().expect("outside");
    let paths = LibraryPaths::new(src_dir.path());
    paths.ensure_dirs().expect("dirs");

    let secret = outside_dir.path().join("secret.txt");
    fs::write(&secret, b"top-secret").expect("secret");

    let db = LibraryDb::open_in_memory().await.expect("db");
    let note = db
        .create_note(CreateNoteInput {
            title: Some("Traversal".to_owned()),
            body: "x".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("note");
    let _ = db
        .update_item(UpdateItemInput {
            id: note.detail.id.clone(),
            title: None,
            description: None,
            body: None,
            body_format: None,
            note: None,
            source_url: None,
            source_label: None,
            local_asset_path: Some("../outside/secret.txt".to_owned()),
            thumbnail_path: None,
            metadata: None,
            metadata_patch: None,
        })
        .await
        .expect("update traversal");

    assert!(matches!(
        export_library(&db, &paths, export_dir.path(), 0).await,
        Err(SyncError::UnsafePath(_))
    ));

    #[cfg(unix)]
    {
        let link_path = src_dir.path().join("assets").join("leak.txt");
        std::os::unix::fs::symlink(&secret, &link_path).expect("symlink");
        let _ = db
            .update_item(UpdateItemInput {
                id: note.detail.id,
                title: None,
                description: None,
                body: None,
                body_format: None,
                note: None,
                source_url: None,
                source_label: None,
                local_asset_path: Some("assets/leak.txt".to_owned()),
                thumbnail_path: None,
                metadata: None,
                metadata_patch: None,
            })
            .await
            .expect("update symlink");

        assert!(matches!(
            export_library(&db, &paths, export_dir.path(), 0).await,
            Err(SyncError::UnsafePath(_))
        ));
        assert!(matches!(
            validate_restore_asset_path(src_dir.path(), "assets/leak.txt"),
            Err(SyncError::UnsafePath(_))
        ));

        let linked_export = tempdir().expect("linked export");
        std::os::unix::fs::symlink(&secret, linked_export.path().join("manifest.json"))
            .expect("manifest symlink");
        let restore_db = LibraryDb::open_in_memory().await.expect("restore db");
        assert!(matches!(
            import_library(&restore_db, &paths, linked_export.path()).await,
            Err(SyncError::UnsafePath(_))
        ));
    }
}
