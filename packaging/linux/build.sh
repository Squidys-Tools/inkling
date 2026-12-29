#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT_DIR="${OUT_DIR:-$ROOT_DIR/dist/packages/linux}"
ARCH="$(uname -m)"
VERSION="$(tr -d '[:space:]' < "$ROOT_DIR/VERSION")"
BIN_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/release"
source "$ROOT_DIR/packaging/rune.sh"

mkdir -p "$OUT_DIR"
cd "$ROOT_DIR"

cargo build --release -p inkling-app -p inkling-service -p inkling-cli
install_rune_cli

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

# appimagetool is pinned by checksum; APPIMAGETOOL points at a local copy instead.
if [[ -z "${APPIMAGETOOL:-}" ]]; then
  case "$ARCH" in
    x86_64) SHA256="46fdd785094c7f6e545b61afcfb0f3d98d8eab243f644b4b17698c01d06083d1" ;;
    *) echo "No pinned appimagetool for $ARCH; set APPIMAGETOOL" >&2; exit 1 ;;
  esac
  APPIMAGETOOL="$STAGE_DIR/appimagetool"
  curl -fsSL --retry 3 -o "$APPIMAGETOOL" \
    "https://github.com/AppImage/appimagetool/releases/download/1.9.0/appimagetool-${ARCH}.AppImage"
  echo "$SHA256  $APPIMAGETOOL" | sha256sum -c -
  chmod +x "$APPIMAGETOOL"
fi

# Lets appimagetool run on a host without FUSE.
export APPIMAGE_EXTRACT_AND_RUN=1
export ARCH
"$RUNE" bundle \
  --manifest-path crates/inkling-app/Cargo.toml \
  --bin-path "$BIN_DIR/inkling-app" \
  --version "$VERSION" \
  --icon "$ROOT_DIR/packaging/icons/icon.png" \
  --category Office \
  --format appimage \
  --appimagetool "$APPIMAGETOOL" \
  --out-dir "$STAGE_DIR/bundle"

APPIMAGE_PATH="$(find "$STAGE_DIR/bundle" -maxdepth 1 -type f -name '*.AppImage' | head -n 1)"
test -n "$APPIMAGE_PATH"
cp "$APPIMAGE_PATH" "$OUT_DIR/inkling-${VERSION}-linux-${ARCH}.AppImage"
cp "$APPIMAGE_PATH" "$OUT_DIR/inkling-linux-${ARCH}.AppImage"

mkdir -p "$STAGE_DIR/inkling-linux-${ARCH}"
cp "$BIN_DIR/inkling-app" "$BIN_DIR/inkling-library" "$BIN_DIR/inkling-command" "$STAGE_DIR/inkling-linux-${ARCH}/"

VERSIONED="inkling-${VERSION}-linux-${ARCH}.tar.gz"
CANONICAL="inkling-linux-${ARCH}.tar.gz"
tar -C "$STAGE_DIR" -czf "$OUT_DIR/$VERSIONED" "inkling-linux-${ARCH}"
cp "$OUT_DIR/$VERSIONED" "$OUT_DIR/$CANONICAL"
echo "Linux unsigned packages (.AppImage, CLI tarball) ready in $OUT_DIR"
