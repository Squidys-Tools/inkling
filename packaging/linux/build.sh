#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT_DIR="${OUT_DIR:-$ROOT_DIR/dist/packages/linux}"
ARCH="$(uname -m)"
VERSION="$(tr -d '[:space:]' < "$ROOT_DIR/VERSION")"

mkdir -p "$OUT_DIR"
cd "$ROOT_DIR"

bun run --cwd apps/renderer build
cargo build --release -p inkling-service -p inkling-cli

export APPIMAGE_EXTRACT_AND_RUN=1
(
  cd crates/inkling-desktop
  if command -v cargo-tauri >/dev/null 2>&1; then
    cargo tauri build --bundles deb,appimage --features tauri-gui
  else
    bun x @tauri-apps/cli@2 build --bundles deb,appimage --features tauri-gui
  fi
)

BUNDLE_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/release/bundle"
DEB_PATH="$(find "$BUNDLE_DIR/deb" -type f -name '*.deb' | head -n 1)"
test -n "$DEB_PATH"
cp "$DEB_PATH" "$OUT_DIR/inkling-${VERSION}-linux-${ARCH}.deb"
cp "$DEB_PATH" "$OUT_DIR/inkling-linux-${ARCH}.deb"

APPIMAGE_PATH="$(find "$BUNDLE_DIR/appimage" -type f -name '*.AppImage' | head -n 1)"
test -n "$APPIMAGE_PATH"
cp "$APPIMAGE_PATH" "$OUT_DIR/inkling-${VERSION}-linux-${ARCH}.AppImage"
cp "$APPIMAGE_PATH" "$OUT_DIR/inkling-linux-${ARCH}.AppImage"

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT
BIN_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/release"
mkdir -p "$STAGE_DIR/inkling-linux-${ARCH}"
cp "$BIN_DIR/inkling-desktop" "$BIN_DIR/inkling-library" "$BIN_DIR/inkling-command" "$STAGE_DIR/inkling-linux-${ARCH}/"

VERSIONED="inkling-${VERSION}-linux-${ARCH}.tar.gz"
CANONICAL="inkling-linux-${ARCH}.tar.gz"
tar -C "$STAGE_DIR" -czf "$OUT_DIR/$VERSIONED" "inkling-linux-${ARCH}"
cp "$OUT_DIR/$VERSIONED" "$OUT_DIR/$CANONICAL"
echo "Linux unsigned packages (.AppImage, .deb, CLI tarball) ready in $OUT_DIR"
