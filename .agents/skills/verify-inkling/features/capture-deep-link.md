# Capture by deep link

`inkling://` links can save a URL, note, or quote, open an item or Space, or focus search. The parser bounds URL length and parameter count, rejects control characters and dangerous target schemes, deduplicates saved pages, and reports invalid links as an error toast instead of crashing. Release builds register the scheme with the OS.

## User path

- Another app or browser opens a link such as `inkling://save?url=https%3A%2F%2Fexample.org%2Fpage`.
- Other forms include `inkling://note?body=...`, `inkling://quote?body=...&author=...`, `inkling://item/<id>`, `inkling://space/<id>`, and `inkling://search?q=...`.

## Prove it live

Do not register or invoke the user's OS scheme handler. Use the embedded host test for behavior. In free-form MCP, prove only that an invalid external handoff has no UI entry point by omission.

1. Run `cargo test -p inkling-app host::tests::a_link_saves_what_it_carries_and_then_points_at_it` when changing deep-link behavior.
2. Run `cargo test -p inkling-deeplink` when changing parser hardening.
3. Record the test outputs as evidence; there is no safe free-form MCP substitute for an OS handoff.

## Automated coverage

- `cargo test -p inkling-app host::tests::a_link_saves_what_it_carries_and_then_points_at_it`: startup inbox pickup, quote save, duplicate page opens, search focus, and invalid-link error toast in a real app host.
- `cargo test -p inkling-deeplink`: parser routes, bounds, decoding, dangerous schemes, duplicate parameters, and malformed input.
- Server-side deep-link handling has no dedicated current `inkling-server` test; say so when changing `crates/inkling-server/src/deeplink.rs` or its desktop RPC handler.

## Left out

OS URL-scheme registration, single-instance handoff, browser prompts, and shell encoding differ by platform. They need a disposable packaged install, not the interactive QA fixture.
