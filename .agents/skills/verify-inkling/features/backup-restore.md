# Backup and restore

Settings, Library can export the local library into a chosen backup folder and restore a backup into another library. Restore is additive: missing items and Spaces are imported and duplicates are skipped rather than replacing the destination. A backup is a new export folder containing `manifest.json` plus copied item assets, not a raw SQLite-file copy. The Settings label reports the last backup. Restore failures surface as error toasts and must not destroy the current library. Earlier-app exports and earlier library folders belong to [library migration](./library-migration.md).

## User path

- Settings, Library, `settings-export-backup-btn` chooses a destination folder.
- `settings-restore-backup-btn` chooses a backup folder.
- `settings-show-library-btn` reveals the library folder when persistence exists.

## Prove it live

Free-form MCP cannot answer native folder pickers. Do not export into or restore over the user's real library.

1. Open Settings, Library in fixture `demo`.
2. Inspect the backup buttons and last-backup label if present. Snapshot and audit.
3. Run the integration test below for real export/restore behavior and record it.

## Automated coverage

- `cargo test -p inkling-qa --test backup_restore`: boots two real temporary libraries, creates a note, exports through the actual Settings button and folder-picker answer, verifies the label and reveal request, restores into the second library, and shows the card.
- `cargo test -p inkling-sync backup::tests`: manifest shape, asset packing, duplicate skipping, ordering, zip-slip protection, and additive restore behavior.
- `crates/inkling-app-state/src/state/backup.rs` has no dedicated current unit tests; use the `backup_restore` integration test for UI-state behavior.

## Left out

Real OS folder picker, permissions, partial-disk failure, cloud-synced folders, and reveal-in-file-manager behavior are machine-level. Never restore into a real user library during verification. The whole `inkling-sync` suite currently has three unrelated Windows-only `earlier::tests` URL-construction failures; use the `backup::tests` filter rather than treating the package-wide command as a clean gate.
