# Keep running

General Settings offers Launch Inkling at login and Keep running in the tray. When keep-in-tray is on and the OS lets Inkling create its tray icon, closing the window hides it and leaves the embedded loopback receiver alive so browser saves still arrive. When the preference is off, or no tray icon can be created, closing the window quits the app. The OS may reject or lack a login-item API; the saved preference must still behave predictably.

## User path

- Settings, General: `setting-launch-login` and `setting-keep-in-tray`.
- Close the window using the OS window control in the real app.

## Prove it live

The in-process QA fixture has no real tray icon, window close button, login item, or second launch. Do not toggle the user's real login item.

1. Open Settings, General in free-form MCP.
2. Toggle both settings and inspect visible state. Snapshot and audit.
3. Use host/platform tests for OS behavior. Record what remains machine-level.

## Automated coverage

- `cargo test -p inkling-app host::login`: login-item capability detection, saved-choice fallback, and systems that cannot report support.
- `inkling-qa run`: `settings_persistence_roundtrip` covers preference persistence.
- `crates/inkling-app/src/host` tests cover receiver lifecycle where the embedded host is present.

## Left out

Real tray icon, close-to-tray window behavior, login item registration, restart after logout, and browser capture while no window is visible are machine-level. They need a disposable packaged install and must not be tested against the user's daily app.
