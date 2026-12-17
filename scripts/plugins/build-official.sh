#!/bin/sh
set -eu

INSTALL=0
for arg in "$@"; do
    case "$arg" in
        --install)
            INSTALL=1
            ;;
        -h|--help)
            echo "Kullanım / Usage: $0 [--install]"
            exit 0
            ;;
        *)
            echo "Bilinmeyen argüman / Unknown argument: $arg" >&2
            exit 1
            ;;
    esac
done

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
REPO_ROOT="$(CDPATH= cd -- "$SCRIPT_DIR/../.." && pwd)"

cd "$REPO_ROOT"
echo "Derleniyor / Building lunar-plugins-official (release)..."
cargo build --release -p lunar-plugins-official

TARGET_DIR="${CARGO_TARGET_DIR:-$REPO_ROOT/target}/release"
LUNAR_DATA_HOME="${LUNAR_HOME:-$HOME/.lunaruav}"
INSTALL_PLUGINS_DIR="$LUNAR_DATA_HOME/plugins"

for id in ucus-defteri uyari-kurallari telemetri-kaydedici; do
    DEST_BIN_DIR="$REPO_ROOT/plugins/$id/bin"
    mkdir -p "$DEST_BIN_DIR"

    if [ -f "$TARGET_DIR/$id.exe" ]; then
        SRC_BIN="$TARGET_DIR/$id.exe"
        DST_BIN="$DEST_BIN_DIR/$id.exe"
    elif [ -f "$TARGET_DIR/$id" ]; then
        SRC_BIN="$TARGET_DIR/$id"
        DST_BIN="$DEST_BIN_DIR/$id"
    else
        echo "Hata / Error: derlenen dosya bulunamadı: $TARGET_DIR/$id(.exe)" >&2
        exit 1
    fi

    cp "$SRC_BIN" "$DST_BIN"
    chmod +x "$DST_BIN" 2>/dev/null || true
    echo "Kopyalandı / Copied: $SRC_BIN -> $DST_BIN"

    if [ "$INSTALL" -eq 1 ]; then
        INST_DIR="$INSTALL_PLUGINS_DIR/$id"
        mkdir -p "$INST_DIR/bin"
        cp "$REPO_ROOT/plugins/$id/plugin.toml" "$INST_DIR/plugin.toml"
        cp "$DST_BIN" "$INST_DIR/bin/"
        echo "Kuruldu / Installed: $REPO_ROOT/plugins/$id -> $INST_DIR"
    fi
done
