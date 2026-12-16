#!/bin/sh
set -eu

# Build an x86_64 AppImage for Lunar GCS: dist/LunarGCS-<version>-x86_64.AppImage.
# Uses $APPIMAGETOOL (default: appimagetool on PATH); never downloads tools.

SCRIPT_DIR=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
REPO_ROOT=$(CDPATH='' cd -- "$SCRIPT_DIR/../.." && pwd)
APPIMAGETOOL_BIN=${APPIMAGETOOL:-appimagetool}

if ! command -v "$APPIMAGETOOL_BIN" >/dev/null 2>&1 && [ ! -x "$APPIMAGETOOL_BIN" ]; then
    echo "Error: appimagetool not found (checked '$APPIMAGETOOL_BIN')." >&2
    echo "Install appimagetool or set APPIMAGETOOL=/path/to/appimagetool." >&2
    exit 1
fi

VERSION=$(awk '
    /^\[workspace\.package\]/ { in_sec = 1; next }
    /^\[/ { in_sec = 0 }
    in_sec && /^version[[:space:]]*=/ {
        sub(/^[^"]*"/, "")
        sub(/".*$/, "")
        print
        exit
    }
' "$REPO_ROOT/Cargo.toml")

if [ -z "$VERSION" ]; then
    echo "Error: could not read [workspace.package] version from $REPO_ROOT/Cargo.toml" >&2
    exit 1
fi

echo "Building Lunar GCS v${VERSION} (release)..."
(cd "$REPO_ROOT" && cargo build -p lunar-gcs --release --locked)

BIN_PATH="$REPO_ROOT/target/release/lunaruav-gcs-native"
ICON_PATH="$REPO_ROOT/crates/lunar-gcs/assets/icon-256.png"
DESKTOP_PATH="$SCRIPT_DIR/lunar-gcs.desktop"

if [ ! -f "$BIN_PATH" ]; then
    echo "Error: expected binary not found at $BIN_PATH" >&2
    exit 1
fi
if [ ! -f "$ICON_PATH" ]; then
    echo "Error: expected icon not found at $ICON_PATH" >&2
    exit 1
fi
if [ ! -f "$DESKTOP_PATH" ]; then
    echo "Error: expected desktop file not found at $DESKTOP_PATH" >&2
    exit 1
fi

APPDIR="$REPO_ROOT/target/appimage/LunarGCS.AppDir"
rm -rf "$APPDIR"
mkdir -p \
    "$APPDIR/usr/bin" \
    "$APPDIR/usr/share/applications" \
    "$APPDIR/usr/share/icons/hicolor/256x256/apps"

install -m 0755 "$BIN_PATH" "$APPDIR/usr/bin/lunaruav-gcs-native"
install -m 0644 "$DESKTOP_PATH" "$APPDIR/lunar-gcs.desktop"
install -m 0644 "$DESKTOP_PATH" "$APPDIR/usr/share/applications/lunar-gcs.desktop"
install -m 0644 "$ICON_PATH" "$APPDIR/lunar-gcs.png"
install -m 0644 "$ICON_PATH" "$APPDIR/usr/share/icons/hicolor/256x256/apps/lunar-gcs.png"
ln -s usr/bin/lunaruav-gcs-native "$APPDIR/AppRun"

mkdir -p "$REPO_ROOT/dist"
OUT_PATH="$REPO_ROOT/dist/LunarGCS-${VERSION}-x86_64.AppImage"
rm -f "$OUT_PATH"

ARCH=${ARCH:-x86_64} "$APPIMAGETOOL_BIN" "$APPDIR" "$OUT_PATH"
chmod +x "$OUT_PATH"

echo "AppImage created: $OUT_PATH"
