# Capture through the inbox

The capture inbox is a durable folder of atomic JSON files left by companion or earlier-app capture paths. Current host source drains it once during startup; it does not watch the folder while the app is running. Supported payloads create notes, quotes, pages, or image-link cards without partial JSON files being imported. Malformed, oversized, symlinked, unreadable, wrong-version, or unsaved files are left in place unimported; they do not stop later inbox entries.

## User path

- Companion tools write a versioned JSON payload into `<library>/inbox/`.
- The next app launch picks it up.

## Prove it live

The free-form MCP fixture owns a temporary library but does not expose its inbox path. Do not write into the user's real `<library>/inbox`.

1. Use the embedded host test below for startup import behavior.
2. Use `inkling-capture-inbox` tests for atomic writer behavior and the focused `inkling-sync` inbox test for production drain behavior.
3. Record test output as evidence.

## Automated coverage

- `cargo test -p inkling-app host::tests::a_link_saves_what_it_carries_and_then_points_at_it`: its setup writes `inbox/left.json` before boot and asserts the card exists after startup.
- `cargo test -p inkling-capture-inbox`: atomic inbox writer and standalone helper-reader behavior, including malformed/oversized input, filename ordering, ignored names, and repeat drains returning empty. Its symlink rejection test is Unix-only. That helper reader is not the production drain path.
- `cargo test -p inkling-sync drains_inbox_intent_files_atomically`: one valid envelope is saved and removed by the production drain. Malformed, oversized, symlinked, unreadable, wrong-version, and failed-save production cases have no dedicated current test; say so when changing them.
- The whole current `cargo test -p inkling-sync` suite is not a clean Windows GNU gate: four `earlier::tests` fail before migration because their test-only `sqlite://C:\...` connection strings use backslashes. Do not mistake those unrelated failures for an inbox regression; use the focused inbox filter until the product tests are fixed.

## Left out

Cross-process second-instance handoff, file permissions, and crash timing are machine-level. Use disposable libraries only.
