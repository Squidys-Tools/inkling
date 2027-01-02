# Bring forward an earlier library

When Inkling uses its default library folder, startup looks in the earlier 0.1.x app's library folder for `library.sqlite3` beside `assets/`. If one is waiting, onboarding is marked complete and the earlier library is copied forward before the first library read. Passing an explicit `--library` folder disables this automatic lookup. The original earlier folder is only read and stays unchanged.

Migration carries items, Spaces, memberships and exclusions, assets, metadata, measured colors, and unfinished work into current names. Existing rows are preserved and duplicates are skipped; application settings are not part of the migration manifest. It is idempotent because the adoption marker is written only after completion, so a library already repaired or imported is not duplicated, while an interrupted or failed migration is tried again on a later launch. Settings, Library, Restore Backup also accepts current exports, earlier-app exports, and an earlier library folder.

During migration, imported plain articles are reclassified as Post, Video, or Book when their URL or metadata supports that classification. Backup import runs the same link-kind restoration because older backups can encode those links as plain articles. The one-time repair marker is `repaired:earlier-link-kinds`.

## User path

There is no ordinary Settings button for first-launch adoption. It happens during application startup when an earlier library is discovered. Do not run migration against a real user library in a verification pass.

## Prove it live

This surface is backend integration coverage, not free-form MCP coverage.

1. Use disposable directories only.
2. Run the focused `inkling-sync earlier::tests` on the host platform.
3. Inspect the copied disposable library and the untouched original fixture when debugging migration behavior.
4. Do not claim live proof from the interactive QA fixture; it does not perform first-launch adoption.

## Automated coverage

- `cargo test -p inkling-sync earlier::tests`: adoption, first-launch behavior, original preservation, restore compatibility, files/memberships, and post/video/book link-kind repair.
- `cargo test -p inkling-sync backup::tests`: backup import also performs link-kind restoration.
- There is no dedicated current `inkling-server` or `inkling-app` host test for default-library discovery, onboarding completion, or waiting for migration before the first library read; say so when changing that path.
- `cargo test -p inkling-sync drains_inbox_intent_files_atomically` covers inbox import and is separate from earlier-library migration.

## Current Windows GNU verification caveat

In this pass on Windows GNU, all four focused `earlier::tests` fail before their migration assertions while creating fixtures: the test-only connection string is `sqlite://C:\...` with backslashes and cannot be parsed. The failing tests are `a_restore_brings_files_and_members_back`, `adopts_an_earlier_library_once_and_leaves_it_as_it_was`, `restores_the_earlier_apps_exports_and_its_library_folder`, and `saved_posts_and_videos_arrive_with_their_own_cards`. Treat migration and link-kind repair behavior as not cleanly verified on this Windows GNU host until that product test harness is fixed outside the verification-skill pass.

## Left out

Real first-launch UX, original-library permissions, partial-copy recovery, and machine-specific paths are host integration. Do not fix product migration bugs as part of a verification-skill documentation pass; record the blocker and exact failing layer.
