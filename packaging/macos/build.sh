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
cargo build --release -p inkling-desktop -p inkling-service -p inkling-cli

if command -v cargo-tauri >/dev/null 2>&1; then
  APPLE_SIGNING_IDENTITY="-" bash -c 'cd crates/inkling-desktop && cargo tauri build --bundles app,dmg'
  BUNDLE_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/release/bundle"
  find "$BUNDLE_DIR/macos" -maxdepth 1 -name '*.app' -exec codesign --force --deep --sign - {} \;
  find "$BUNDLE_DIR" -type f -name '*.dmg' -exec cp {} "$OUT_DIR/" \;
fi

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
echo "macOS ad-hoc packages ready in $OUT_DIR"
