#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT_DIR="${OUT_DIR:-$ROOT_DIR/dist/packages/macos}"
ARCH="$(uname -m)"
VERSION="$(tr -d '[:space:]' < "$ROOT_DIR/VERSION")"

mkdir -p "$OUT_DIR"
cd "$ROOT_DIR"

bun run --cwd apps/renderer build
cargo build --release -p inkling-desktop -p inkling-service -p inkling-cli

if command -v cargo-tauri >/dev/null 2>&1; then
  # Ad-hoc signing ("-") — unsigned distribution without an Apple Developer certificate.
  APPLE_SIGNING_IDENTITY="-" bash -c 'cd crates/inkling-desktop && cargo tauri build --bundles app,dmg'
  BUNDLE_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/release/bundle"
  find "$BUNDLE_DIR/macos" -maxdepth 1 -name '*.app' -exec codesign --force --deep --sign - {} \;
  find "$BUNDLE_DIR" -type f -name '*.dmg' -exec cp {} "$OUT_DIR/" \;
fi

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT
BIN_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/release"
mkdir -p "$STAGE_DIR/inkling-macos-${ARCH}"
cp "$BIN_DIR/inkling-desktop" "$BIN_DIR/inkling-service" "$BIN_DIR/inkling-cli" "$STAGE_DIR/inkling-macos-${ARCH}/"
tar -C "$STAGE_DIR" -czf "$OUT_DIR/inkling-${VERSION}-macos-${ARCH}.tar.gz" "inkling-macos-${ARCH}"

(cd "$OUT_DIR" && shasum -a 256 * > SHA256SUMS.txt)
echo "macOS unsigned/ad-hoc packages ready in $OUT_DIR"
