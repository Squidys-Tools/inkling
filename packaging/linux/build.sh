#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT_DIR="${OUT_DIR:-$ROOT_DIR/dist/packages/linux}"
ARCH="$(uname -m)"
VERSION="$(tr -d '[:space:]' < "$ROOT_DIR/VERSION")"

mkdir -p "$OUT_DIR"
cd "$ROOT_DIR"

cargo build --release -p inkling-app -p inkling-service -p inkling-cli

BIN_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/release"
STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

APPDIR="$STAGE_DIR/Inkling.AppDir"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/icons/hicolor/512x512/apps"
cp "$BIN_DIR/inkling-app" "$APPDIR/usr/bin/inkling-app"
cp "$BIN_DIR/inkling-library" "$APPDIR/usr/bin/inkling-library"
cp "$BIN_DIR/inkling-command" "$APPDIR/usr/bin/inkling-command"
chmod +x "$APPDIR/usr/bin/inkling-app" "$APPDIR/usr/bin/inkling-library" "$APPDIR/usr/bin/inkling-command"

if [[ -f "$ROOT_DIR/packaging/icons/icon.png" ]]; then
  cp "$ROOT_DIR/packaging/icons/icon.png" "$APPDIR/inkling.png"
  cp "$ROOT_DIR/packaging/icons/icon.png" "$APPDIR/usr/share/icons/hicolor/512x512/apps/inkling.png"
fi

cat > "$APPDIR/inkling.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Inkling
Comment=Private, local-first visual library and reader
Exec=inkling-app
Icon=inkling
Categories=Utility;Office;
Terminal=false
StartupWMClass=inkling-app
DESKTOP
cp "$APPDIR/inkling.desktop" "$APPDIR/usr/share/applications/inkling.desktop"

cat > "$APPDIR/AppRun" <<'APPRUN'
#!/usr/bin/env bash
set -euo pipefail
HERE="$(dirname "$(readlink -f "${0}")")"
export PATH="${HERE}/usr/bin:${PATH}"
exec "${HERE}/usr/bin/inkling-app" "$@"
APPRUN
chmod +x "$APPDIR/AppRun"

APPIMAGETOOL="${APPIMAGETOOL:-}"
if [[ -z "$APPIMAGETOOL" ]]; then
  if command -v appimagetool >/dev/null 2>&1; then
    APPIMAGETOOL="$(command -v appimagetool)"
  else
    APPIMAGETOOL="$STAGE_DIR/appimagetool-${ARCH}.AppImage"
    curl -fsSL "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage" -o "$APPIMAGETOOL"
    chmod +x "$APPIMAGETOOL"
  fi
fi

export APPIMAGE_EXTRACT_AND_RUN=1
export ARCH
APPIMAGE_OUT="$OUT_DIR/inkling-${VERSION}-linux-${ARCH}.AppImage"
"$APPIMAGETOOL" "$APPDIR" "$APPIMAGE_OUT"
chmod +x "$APPIMAGE_OUT"
cp "$APPIMAGE_OUT" "$OUT_DIR/inkling-linux-${ARCH}.AppImage"

mkdir -p "$STAGE_DIR/inkling-linux-${ARCH}"
cp "$BIN_DIR/inkling-app" "$BIN_DIR/inkling-library" "$BIN_DIR/inkling-command" "$STAGE_DIR/inkling-linux-${ARCH}/"

VERSIONED="inkling-${VERSION}-linux-${ARCH}.tar.gz"
CANONICAL="inkling-linux-${ARCH}.tar.gz"
tar -C "$STAGE_DIR" -czf "$OUT_DIR/$VERSIONED" "inkling-linux-${ARCH}"
cp "$OUT_DIR/$VERSIONED" "$OUT_DIR/$CANONICAL"
echo "Linux native Rune packages (.AppImage, CLI tarball) ready in $OUT_DIR"
