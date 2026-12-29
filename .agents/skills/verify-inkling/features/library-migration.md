# Bring forward an earlier library

When Inkling uses its default library folder, launch looks in the earlier 0.1.x app's library folder for `library.sqlite3` beside `assets/`. If one is waiting, onboarding is marked complete and the earlier library is imported before the first library read. The original folder is only read and stays untouched. Items, Spaces, memberships, assets, metadata, and unfinished work are carried into current names; existing rows are preserved and duplicates skipped. Because the adoption marker is written only after completion, an interrupted or failed migration is tried again on a later launch. Passing an explicit `--library` folder disables this automatic lookup. Settings, Library, Restore Backup also accepts current exports, earlier-app exports, and an earlier library folder.

## User path

- Install and launch the current app with the default library location while an earlier Inkling library exists.
- Or open Settings, Library, Restore Backup and choose an earlier export or library folder.

## Prove it live

The free-form harness does not boot the embedded host, default user library path, or first-launch migration task. Never point this proof at the user's real current or earlier library.

1. Use disposable copies of an earlier library and current library under the scratch area for any manual host proof.
2. Launch the real host against the disposable current library and inspect that earlier cards and Spaces appear while the source folder remains unchanged.
3. For Restore Backup compatibility, use the automated import coverage below rather than a real folder picker.

## Automated coverage

- Intended focused gate: `cargo test -p inkling-sync earlier::tests` covers adoption once, the source folder staying unchanged, earlier exports, and direct earlier-library restore. On this Windows GNU pass those three tests fail while creating their fixture because the test-only `sqlite://C:\...` connection string uses backslashes; they do not reach the migration assertions. Treat migration behavior as not cleanly verified on Windows until that product test is fixed.
- `cargo test -p inkling-sync backup::tests` covers the shared additive import/export machinery, asset safety, duplicates, ordering, and archive hardening. It does not prove automatic first-launch discovery or startup ordering.
- There is no dedicated current `inkling-server` or `inkling-app` host test for default-library discovery, onboarding completion, or waiting for migration before the first library read; say so when changing that path.

## Left out

File permissions, cloud-synced library folders, partial disks, very large libraries, and simultaneous copies of old and new apps are machine-level. Test them only with disposable libraries.
