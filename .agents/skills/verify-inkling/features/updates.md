# Updates

Settings, Updates shows Stable/Beta channel choice, automatic updates, current status, Check now, download progress, Cancel download, and Restart to update when staged. The sidebar can show an update row. Failed installs warn that the previous update did not apply. Builds that cannot replace themselves direct the user to the download page instead of offering a broken install button. A nightly packaged by the release workflow carries its own build version for update comparison; the workspace version is only the fallback.

## User path

- Settings, Updates, or `app.updates` native-menu action.
- Channel radios: `update-channel-Stable`, `update-channel-Beta`; action buttons: `settings-update-action-btn`, `settings-update-cancel-btn`, `settings-check-updates-btn`.

## Prove it live

Do not contact the real update feed or install over a real app. Free-form MCP proves static controls only.

1. Open Settings, Updates. Inspect channel radios, automatic toggle, status text, and Check now. Snapshot and audit.
2. Toggle channel/automatic updates and inspect state.
3. Use the host and updater tests below for staged update state transitions.

## Automated coverage

- `cargo test -p inkling-app host::tests::offers_download_then_install_and_a_retry_after_a_failure`: error recovery, download offer, progress, non-installable build copy, missed install warning, and install offer.
- `cargo test -p inkling-updater`: release selection, checksums, download/staging, channel behavior, and failure recovery. There is no dedicated current test that a build-time `INKLING_BUILD_VERSION` reaches the embedded server updater; say so when changing release-version injection.
- `cargo test -p inkling-xtask`: release planning, build versions, channel promotion flags, metadata generation, and upload ordering. These are unit tests, not workflow or packaged-binary proof.
- Static scenes `update-available` and `update-downloading` cover status, progress, missed-install warning, and Settings presentation. `stress_180_cards_and_native_menus` does not prove update UI.

## Left out

Real network feed, signing/notarization, restarting into a staged binary, and OS-specific replacement are machine-level. Use a disposable packaged install for those proofs.
