# Native Unsigned Packaging (Tauri v2)

Inkling ships as a single native Tauri v2 desktop application embedding the Rust
ConnectRPC library engine, official `rmcp` `/mcp` server, multi-lane background
jobs worker, and scheduled GitHub Releases updater (`inkling-updater`).

## Release Artifacts

All release builds are currently **unsigned** (macOS bundles receive an ad-hoc
`codesign --force --deep --sign -` signature so Gatekeeper allows local open
without an Apple Developer certificate):

| Platform | Script | Outputs |
| --- | --- | --- |
| Linux (`x86_64`) | `packaging/linux/build.sh` | `.deb`, `.AppImage`, `.tar.gz`, `SHA256SUMS.txt` |
| macOS (`aarch64` / `x86_64`) | `packaging/macos/build.sh` | ad-hoc `.app`, `.dmg`, `.tar.gz`, `SHA256SUMS.txt` |
| Windows (`x86_64`) | `packaging/windows/build.ps1` | unsigned NSIS `.exe`, `.zip`, `SHA256SUMS.txt` |

The in-app updater (`crates/inkling-updater`) polls GitHub Releases on schedule,
selects the matching platform asset, verifies its SHA-256 digest against
`SHA256SUMS.txt`, and prompts the user to install.
