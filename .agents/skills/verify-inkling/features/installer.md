# Installer and update handoff

Inkling has a transactional installer helper and a self-extracting setup bundle format. The installer swaps a staged directory into the live install atomically and recovers interrupted swaps. The setup packer appends bounded HTML and NSIS payloads with an `INKSETUP` trailer and can inspect them. Windows packaging requires `makensis`; its absence is a package build error, not a skipped installer. The generated per-user Windows installer writes Add/Remove Programs registry entries and its uninstaller removes them. Packaging scripts or packaging directories must be read from current source before being described.

## User path

- End users run the platform installer or update flow. There is no in-app QA UI for installation.
- `inkling-installer apply` performs the transactional swap; `inkling-setup pack` and `inspect` are maintainer tools.

## Prove it live

Never run installer code against the real installed Inkling or system directories.

1. Use temporary directories under the scratch area for any manual CLI proof.
2. Run unit tests for installer and setup when changing packaging.
3. A full end-to-end installer proof needs a disposable VM or nested user account, a packaged build, and explicit user approval.

## Automated coverage

- `cargo test -p inkling-installer`: clean replacement, fresh install, interrupted-swap recovery, and stale artifact cleanup.
- `cargo test -p inkling-setup`: trailer encode/decode, bundle packing/reading, HTML size bound, and invalid-trailer rejection. The pack/inspect CLI process itself has no dedicated current test.
- `cargo test -p inkling-updater`: handoff into staged updates and failure states.
- `cargo test -p inkling-xtask renders_package_metadata_cleanly`: package metadata and the Windows uninstall registry script. It does not build or run NSIS.

## Left out

Real installer UX, OS signing, privilege prompts, file-in-use behavior, antivirus interference, shell shortcuts, uninstall behavior, and the release workflow's NSIS installation are machine-level. The old Electron/TypeScript installer driver no longer applies.
