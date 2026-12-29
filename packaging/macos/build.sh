#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT_DIR="${OUT_DIR:-$ROOT_DIR/dist/packages/macos}"
ARCH="$(uname -m)"
if [[ "$ARCH" == "arm64" ]]; then
  ARCH="aarch64"
fi
VERSION="$(tr -d '[:space:]' < "$ROOT_DIR/VERSION")"
BIN_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/release"
source "$ROOT_DIR/packaging/rune.sh"

mkdir -p "$OUT_DIR"
cd "$ROOT_DIR"

export MACOSX_DEPLOYMENT_TARGET=13.4
cargo build --release -p inkling-app -p inkling-service -p inkling-cli
install_rune_cli

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

# Builds `Inkling.app` and a disk image, both ad-hoc signed.
"$RUNE" bundle \
  --manifest-path crates/inkling-app/Cargo.toml \
  --bin-path "$BIN_DIR/inkling-app" \
  --version "$VERSION" \
  --icon "$ROOT_DIR/packaging/icons/icon.icns" \
  --category public.app-category.productivity \
  --min-macos "$MACOSX_DEPLOYMENT_TARGET" \
  --sign-identity - \
  --format app,dmg \
  --out-dir "$STAGE_DIR/bundle"

APP_PATH="$STAGE_DIR/bundle/Inkling.app"
codesign --verify --strict "$APP_PATH"
tar -C "$STAGE_DIR/bundle" -czf "$OUT_DIR/Inkling-${VERSION}-macos-${ARCH}.app.tar.gz" Inkling.app
cp "$OUT_DIR/Inkling-${VERSION}-macos-${ARCH}.app.tar.gz" "$OUT_DIR/inkling-macos-${ARCH}.app.tar.gz"

DMG_PATH="$(find "$STAGE_DIR/bundle" -maxdepth 1 -type f -name '*.dmg' | head -n 1)"
test -n "$DMG_PATH"
cp "$DMG_PATH" "$OUT_DIR/Inkling-${VERSION}-macos-${ARCH}.dmg"
cp "$DMG_PATH" "$OUT_DIR/inkling-macos-${ARCH}.dmg"

mkdir -p "$STAGE_DIR/inkling-macos-${ARCH}"
cp "$BIN_DIR/inkling-app" "$BIN_DIR/inkling-library" "$BIN_DIR/inkling-command" "$STAGE_DIR/inkling-macos-${ARCH}/"
codesign --force --sign - "$STAGE_DIR/inkling-macos-${ARCH}/inkling-app"

VERSIONED="inkling-${VERSION}-macos-${ARCH}.tar.gz"
CANONICAL="inkling-macos-${ARCH}.tar.gz"
tar -C "$STAGE_DIR" -czf "$OUT_DIR/$VERSIONED" "inkling-macos-${ARCH}"
cp "$OUT_DIR/$VERSIONED" "$OUT_DIR/$CANONICAL"
echo "macOS ad-hoc packages (.app, .dmg, CLI tarball) ready in $OUT_DIR"
