# Capture through the browser extension

The Chrome extension connects over loopback only after the user approves a pairing request in the app. The browser receives a capture-only token, never the app's full-access window token. It can save pages, selections as quotes, images, and notes. Disconnecting browsers revokes the extension token. The extension keeps a capture-failure ledger and reports those failures back to the app. A server-side save error returns before a row is created; later extraction degradation follows the normal partial-card capture rules.

## User path

- The extension asks to connect. Inkling shows a pairing approval prompt.
- Settings, Extension shows connection state and `extension-disconnect-btn`.
- Saves come from the extension's popup, page action, or context menus.

## Prove it live

The free-form harness cannot run Chrome or approve a real browser popup. Do not pair the user's browser or use the user's real loopback app.

1. Open Settings with Ctrl/Cmd+, click `settings-tab-Extension`, inspect the panel and snapshot it.
2. Audit the panel.
3. Use the server and host tests below for the actual pairing and capture proof.

## Automated coverage

- `cargo test -p inkling-server a_browser_extension_connects_saves_and_is_disconnected`: extension-origin request, user approval, one-time token handoff, capture-only permissions, page save, disconnect, and rejection after disconnect.
- `cargo test -p inkling-app host::tests::a_browser_connects_and_its_saves_show_in_the_open_window`: approval updates the open window, a saved note appears live, and disconnect updates Settings.
- `cargo test -p inkling-server` also covers loopback auth and capture-token boundaries. It has no dedicated CORS-header or capture-rate-limit test; say so when changing those paths.
- `bun test apps/extension` covers the failure ledger, page capture choices, deep-link fallback, loopback transport, and token validation that can run outside Chrome. It has no current popup-rendering test.
- Static scene `connect-browser` covers the approval prompt presentation.

## Left out

Real Chrome MV3 execution, popup rendering and behavior, context-menu integration, Firefox origin variants, and browser-to-loopback networking need extension tests or a disposable browser profile. Never use the user's browser profile.
