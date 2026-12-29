# Screenshot auto-import

When auto-capture is enabled, Inkling polls configured screenshot folders. New supported image files are imported once after they settle, deduplicated by content, checkpointed across restarts, and shown as screenshot-sourced cards. Save failures are logged and retried rather than dropped; they are not shown as a UI toast in current source.

## User path

- Settings, General, `setting-auto-screenshots` toggles automatic screenshot import.
- With no configured folder, current code uses the conventional `~/Pictures/Screenshots` path rather than an OS screenshot-folder API. There is no folder picker in the current Settings UI.

## Prove it live

Free-form MCP can toggle the setting and inspect persistence, but it must not watch or write the person's real screenshot folder.

1. In fixture `demo`, open Settings with Ctrl/Cmd+, and inspect `setting-auto-screenshots`.
2. Toggle it, close Settings, reopen Settings, and inspect the same state.
3. Snapshot and audit.
4. Use the automated tests for real folder behavior.

## Automated coverage

- `cargo test -p inkling-app host::tests::auto_import_saves_what_arrives_in_the_watched_folder`: a file appearing in a watched test folder becomes a screenshot-sourced card in the open app.
- `cargo test -p inkling-screenshots`: supported extensions, deterministic scans, content dedupe, hidden/temp/symlink rejection, empty/missing folders, bounded file size, settling, and one-time import.
- `inkling-qa run`: `settings_persistence_roundtrip` covers Settings write-through and reload.

## Left out

The real OS screenshot directory discovery, cloud-sync partial writes, antivirus timing, and long-running polling behavior are machine-level. Use disposable folders only.
