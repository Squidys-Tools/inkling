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

cargo build --release -p inkling-app -p inkling-service -p inkling-cli

BIN_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/release"
STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

APP_DIR="$STAGE_DIR/dmg/Inkling.app"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

cp "$BIN_DIR/inkling-app" "$APP_DIR/Contents/MacOS/inkling-app"
cp "$BIN_DIR/inkling-library" "$APP_DIR/Contents/MacOS/inkling-library"
cp "$BIN_DIR/inkling-command" "$APP_DIR/Contents/MacOS/inkling-command"
chmod +x "$APP_DIR/Contents/MacOS/inkling-app" \
         "$APP_DIR/Contents/MacOS/inkling-library" \
         "$APP_DIR/Contents/MacOS/inkling-command"

if [[ -f "$ROOT_DIR/packaging/icons/icon.icns" ]]; then
  cp "$ROOT_DIR/packaging/icons/icon.icns" "$APP_DIR/Contents/Resources/icon.icns"
fi

cat > "$APP_DIR/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>Inkling</string>
  <key>CFBundleExecutable</key>
  <string>inkling-app</string>
  <key>CFBundleIconFile</key>
  <string>icon.icns</string>
  <key>CFBundleIdentifier</key>
  <string>dev.getinkling.desktop</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>Inkling</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key>
  <string>12.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
PLIST

codesign --force --deep --sign - "$APP_DIR"

tar -C "$STAGE_DIR/dmg" -czf "$OUT_DIR/Inkling-${VERSION}-macos-${ARCH}.app.tar.gz" "Inkling.app"
cp "$OUT_DIR/Inkling-${VERSION}-macos-${ARCH}.app.tar.gz" "$OUT_DIR/inkling-macos-${ARCH}.app.tar.gz"

ln -s /Applications "$STAGE_DIR/dmg/Applications"
DMG_OUT="$OUT_DIR/Inkling-${VERSION}-macos-${ARCH}.dmg"
rm -f "$DMG_OUT"
hdiutil create -volname "Inkling" -srcfolder "$STAGE_DIR/dmg" -ov -format UDZO "$DMG_OUT"
cp "$DMG_OUT" "$OUT_DIR/inkling-macos-${ARCH}.dmg"

mkdir -p "$STAGE_DIR/inkling-macos-${ARCH}"
cp "$BIN_DIR/inkling-app" "$BIN_DIR/inkling-library" "$BIN_DIR/inkling-command" "$STAGE_DIR/inkling-macos-${ARCH}/"
codesign --force --sign - "$STAGE_DIR/inkling-macos-${ARCH}/inkling-app" || true

VERSIONED="inkling-${VERSION}-macos-${ARCH}.tar.gz"
CANONICAL="inkling-macos-${ARCH}.tar.gz"
tar -C "$STAGE_DIR" -czf "$OUT_DIR/$VERSIONED" "inkling-macos-${ARCH}"
cp "$OUT_DIR/$VERSIONED" "$OUT_DIR/$CANONICAL"
echo "macOS native Rune packages (.app, .dmg, CLI tarball) ready in $OUT_DIR"
