#!/bin/sh
set -eu

# Build a Debian/Ubuntu .deb package for Lunar GCS using cargo-deb.

SCRIPT_DIR=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
REPO_ROOT=$(CDPATH='' cd -- "$SCRIPT_DIR/../.." && pwd)

if ! cargo deb --version >/dev/null 2>&1; then
    echo "Error: cargo-deb is not installed." >&2
    echo "Install it with: cargo install cargo-deb --locked" >&2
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

echo "Building Lunar GCS v${VERSION} (.deb)..."
(cd "$REPO_ROOT" && cargo build -p lunar-gcs --release --locked)
(cd "$REPO_ROOT" && cargo deb -p lunar-gcs --no-build)

mkdir -p "$REPO_ROOT/dist"
DEB_COUNT=0
for deb_file in "$REPO_ROOT"/target/debian/lunar-gcs_*.deb; do
    if [ -f "$deb_file" ]; then
        cp -f "$deb_file" "$REPO_ROOT/dist/"
        echo "Package created: $REPO_ROOT/dist/$(basename "$deb_file")"
        DEB_COUNT=$((DEB_COUNT + 1))
    fi
done

if [ "$DEB_COUNT" -eq 0 ]; then
    echo "Error: cargo-deb produced no .deb file in $REPO_ROOT/target/debian" >&2
    exit 1
fi
