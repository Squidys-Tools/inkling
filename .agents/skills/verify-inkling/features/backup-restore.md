# Backup and restore

Settings, Library exports the whole library into a new `inkling-export-<timestamp>` folder inside a user-chosen destination, adding a numeric suffix when that name is already taken. The folder holds `manifest.json`, with items, Spaces, memberships and exclusions, measured colors, and metadata, plus copied item assets including recorded thumbnails when present. It is not a raw SQLite-file copy, and it does not export application settings or pending background-job queue records. Restore is additive: missing items and Spaces are imported, duplicate rows are skipped rather than replacing destination rows, and only missing asset files are copied. Because older backups can encode posts, videos, or books as plain articles, backup import also runs link-kind restoration after import.

Export and restore both use native folder/file pickers in the real app. Backup labels report what happened. Import failure surfaces an error and does not replace existing rows or files.

## User path

- Open Settings, Library: `settings-export-backup-btn`, `settings-restore-backup-btn`.
- Related import undo controls are `settings-import-file-btn` and `settings-undo-import-btn` for bookmark imports; they are not backup restore.
- The native File menu item `file.export` opens this Library tab as Library Backup & Export.

## Prove it live

Free-form MCP cannot resolve native pickers and must not write outside the disposable fixture. Prove entry points visually, then rely on integration coverage for file behavior.

1. Open Settings, Library in fixture `demo`.
2. Inspect `settings-export-backup-btn` and `settings-restore-backup-btn`, kind counts, and explanatory copy.
3. Click each button only if the QA host can safely cancel or isolate the picker. Do not choose a real user folder. In current free-form MCP the picker cannot be resolved, so record that the click path is not proven live.
4. Audit and snapshot the tab.
5. When changing backup contents or restore semantics, run the integration tests below and inspect a disposable exported folder directly.

## Automated coverage

- `cargo test -p inkling-qa --test backup_restore`: boots two real temporary libraries, creates a note, exports through the actual Settings button and folder-picker answer, verifies the label and reveal request, restores into the second library, and shows the card.
- `cargo test -p inkling-sync backup::tests`: export contents, additive import and deduplication, Space order/color round-trips, zip/path safety, asset copying, and manifest streaming/safety. Run the whole module rather than assuming one test covers every branch.
- `crates/inkling-app-state/src/state/backup.rs` has no dedicated current unit tests; use the `backup_restore` integration test for UI-state behavior.
- Current backup test names include `exports_empty_library_and_skips_missing_asset_files_without_aborting`, `preserves_space_order_and_colors_across_export_import_round_trip`, `streams_manifest_bytes_accurately_and_exports_shared_asset_dir`, `import_deduplicates_duplicate_entries_within_single_manifest`, `enforces_zip_ratio_entry_limit_and_zip_slip_rejection_on_import`, and `rejects_traversal_and_escaping_symlinks_during_export_and_restore`.
- `cargo test -p inkling-app host::tests` where relevant for sink-side entry points; the picker itself is host integration.

## Left out

Native picker behavior, permissions, external-drive failures, antivirus interference, and partial power loss are machine-level. Do not use the person's real library or Documents/Desktop folders for backup proof. Link-kind repair behavior overlaps [library-migration](./library-migration.md), whose focused Windows GNU tests currently fail before assertions because their fixture connection string uses backslashes; do not treat that overlap as cleanly verified by the migration tests. Use the `backup::tests` filter rather than treating the package-wide `inkling-sync` command as a clean gate.
