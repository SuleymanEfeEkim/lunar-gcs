#!/bin/sh
# Lunar GCS — macOS package: universal (Apple Silicon + Intel) "Lunar GCS.app" in
# dist/LunarGCS-<version>-macos-universal.dmg. Run on macOS from any directory.
# The app is ad-hoc signed only (no Apple Developer ID): on first start use
# right click -> Open, or: xattr -dr com.apple.quarantine "/Applications/Lunar GCS.app"
set -eu

REPO_ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
cd "$REPO_ROOT"

if [ "$(uname -s)" != "Darwin" ]; then
    echo "Error: build-dmg.sh must run on macOS." >&2
    exit 1
fi

VERSION=$(awk '
    /^\[workspace\.package\]/ { in_sec = 1; next }
    /^\[/ { in_sec = 0 }
    in_sec && /^version[[:space:]]*=/ { gsub(/.*=[[:space:]]*"|".*/, ""); print; exit }
' Cargo.toml)
if [ -z "$VERSION" ]; then
    echo "Error: could not read [workspace.package] version from Cargo.toml" >&2
    exit 1
fi

BIN=lunaruav-gcs-native
APP_NAME="Lunar GCS"
TARGETS="aarch64-apple-darwin x86_64-apple-darwin"
export MACOSX_DEPLOYMENT_TARGET=11.0

echo "Building Lunar GCS v${VERSION} for macOS (universal)..."
for t in $TARGETS; do
    rustup target add "$t" >/dev/null
    cargo build --release --locked -p lunar-gcs --bin "$BIN" --target "$t"
done

STAGE="$REPO_ROOT/target/macos-dmg"
APP="$STAGE/$APP_NAME.app"
rm -rf "$STAGE"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

lipo -create \
    "target/aarch64-apple-darwin/release/$BIN" \
    "target/x86_64-apple-darwin/release/$BIN" \
    -output "$APP/Contents/MacOS/$BIN"
chmod 755 "$APP/Contents/MacOS/$BIN"
lipo -info "$APP/Contents/MacOS/$BIN"

# Icon: build an .icns from the 256 px PNG.
ICON_SRC="$REPO_ROOT/crates/lunar-gcs/assets/icon-256.png"
ICONSET="$STAGE/AppIcon.iconset"
mkdir -p "$ICONSET"
for s in 16 32 128 256; do
    sips -z "$s" "$s" "$ICON_SRC" --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
done
sips -z 32 32 "$ICON_SRC" --out "$ICONSET/icon_16x16@2x.png" >/dev/null
sips -z 64 64 "$ICON_SRC" --out "$ICONSET/icon_32x32@2x.png" >/dev/null
cp "$ICON_SRC" "$ICONSET/icon_128x128@2x.png"
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

sed "s/@VERSION@/$VERSION/g" "$REPO_ROOT/scripts/macos/Info.plist" > "$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist"
cp LICENSE "$APP/Contents/Resources/LICENSE"

# Ad-hoc signature: Apple Silicon refuses to run unsigned arm64 code.
codesign --force --deep --sign - "$APP"
codesign --verify --verbose "$APP"

# DMG with an Applications shortcut for drag-and-drop install.
DMG_ROOT="$STAGE/dmg"
mkdir -p "$DMG_ROOT"
cp -R "$APP" "$DMG_ROOT/"
ln -s /Applications "$DMG_ROOT/Applications"
mkdir -p "$REPO_ROOT/dist"
OUT="$REPO_ROOT/dist/LunarGCS-${VERSION}-macos-universal.dmg"
rm -f "$OUT"
hdiutil create -volname "Lunar GCS $VERSION" -srcfolder "$DMG_ROOT" -fs HFS+ -format UDZO "$OUT"
echo "DMG built: $OUT"
