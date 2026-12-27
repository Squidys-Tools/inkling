#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT_DIR="${OUT_DIR:-$ROOT_DIR/dist/packages/linux}"
ARCH="$(uname -m)"
VERSION="$(tr -d '[:space:]' < "$ROOT_DIR/VERSION")"

mkdir -p "$OUT_DIR"
cd "$ROOT_DIR"

bun run --cwd apps/renderer build
cargo build --release -p inkling-desktop -p inkling-service -p inkling-cli

if command -v cargo-tauri >/dev/null 2>&1; then
  (cd crates/inkling-desktop && cargo tauri build --bundles deb,appimage)
  find "${CARGO_TARGET_DIR:-$ROOT_DIR/target}/release/bundle" \
    -type f \( -name '*.deb' -o -name '*.AppImage' \) \
    -exec cp {} "$OUT_DIR/" \;
fi

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT
BIN_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/release"
mkdir -p "$STAGE_DIR/inkling-linux-${ARCH}"
cp "$BIN_DIR/inkling-desktop" "$BIN_DIR/inkling-service" "$BIN_DIR/inkling-cli" "$STAGE_DIR/inkling-linux-${ARCH}/"
tar -C "$STAGE_DIR" -czf "$OUT_DIR/inkling-${VERSION}-linux-${ARCH}.tar.gz" "inkling-linux-${ARCH}"

(cd "$OUT_DIR" && sha256sum * > SHA256SUMS.txt)
echo "Linux packages ready in $OUT_DIR"
