#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT_DIR="${OUT_DIR:-$ROOT_DIR/dist/packages/macos}"
ARCH="$(uname -m)"
if [[ "$ARCH" == "arm64" ]]; then
  ARCH="aarch64"
fi
VERSION="$(tr -d '[:space:]' < "$ROOT_DIR/VERSION")"

mkdir -p "$OUT_DIR"
cd "$ROOT_DIR"

bun run --cwd apps/renderer build
cargo build --release -p inkling-service -p inkling-cli

run_tauri() {
  if command -v cargo-tauri >/dev/null 2>&1; then
    cargo tauri "$@"
  else
    bun x @tauri-apps/cli@2 "$@"
  fi
}

APPLE_SIGNING_IDENTITY="-" bash -c '
  set -euo pipefail
  cd crates/inkling-desktop
  if command -v cargo-tauri >/dev/null 2>&1; then
    cargo tauri build --bundles app,dmg --features tauri-gui
  else
    bun x @tauri-apps/cli@2 build --bundles app,dmg --features tauri-gui
  fi
'

BUNDLE_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/release/bundle"
APP_PATH="$(find "$BUNDLE_DIR/macos" -maxdepth 1 -name '*.app' | head -n 1)"
test -n "$APP_PATH"
codesign --force --deep --sign - "$APP_PATH"

APP_BASENAME="$(basename "$APP_PATH")"
APP_PARENT="$(dirname "$APP_PATH")"
tar -C "$APP_PARENT" -czf "$OUT_DIR/Inkling-${VERSION}-macos-${ARCH}.app.tar.gz" "$APP_BASENAME"
cp "$OUT_DIR/Inkling-${VERSION}-macos-${ARCH}.app.tar.gz" "$OUT_DIR/inkling-macos-${ARCH}.app.tar.gz"

DMG_PATH="$(find "$BUNDLE_DIR" -type f -name '*.dmg' | head -n 1)"
test -n "$DMG_PATH"
cp "$DMG_PATH" "$OUT_DIR/Inkling-${VERSION}-macos-${ARCH}.dmg"
cp "$DMG_PATH" "$OUT_DIR/inkling-macos-${ARCH}.dmg"

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT
BIN_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/release"
mkdir -p "$STAGE_DIR/inkling-macos-${ARCH}"
cp "$BIN_DIR/inkling-desktop" "$BIN_DIR/inkling-library" "$BIN_DIR/inkling-command" "$STAGE_DIR/inkling-macos-${ARCH}/"
codesign --force --sign - "$STAGE_DIR/inkling-macos-${ARCH}/inkling-desktop" || true

VERSIONED="inkling-${VERSION}-macos-${ARCH}.tar.gz"
CANONICAL="inkling-macos-${ARCH}.tar.gz"
tar -C "$STAGE_DIR" -czf "$OUT_DIR/$VERSIONED" "inkling-macos-${ARCH}"
cp "$OUT_DIR/$VERSIONED" "$OUT_DIR/$CANONICAL"
echo "macOS ad-hoc packages (.app, .dmg, CLI tarball) ready in $OUT_DIR"
