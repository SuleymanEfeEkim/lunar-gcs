#!/bin/sh
# Builds the official plugins and zips them for a release:
#   dist/LunarGCS-plugins-<version>-<platform>.zip
# Usage: sh scripts/plugins/package-official.sh <platform>   (windows | linux | macos)
# Zips with python, zip or PowerShell (first one that works).
set -eu

PLATFORM="${1:?platform missing (windows | linux | macos)}"
SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
REPO_ROOT="$(CDPATH= cd -- "$SCRIPT_DIR/../.." && pwd)"
cd "$REPO_ROOT"

sh scripts/plugins/build-official.sh

VER="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
OUT="dist/LunarGCS-plugins-$VER-$PLATFORM.zip"
STAGE="target/plugin-package"
rm -rf "$STAGE"
mkdir -p "$STAGE" dist

for id in ucus-defteri uyari-kurallari telemetri-kaydedici; do
    mkdir -p "$STAGE/$id/bin"
    cp "plugins/$id/plugin.toml" "$STAGE/$id/"
    cp plugins/$id/bin/* "$STAGE/$id/bin/"
done

cat > "$STAGE/KURULUM-INSTALL.txt" <<'EOF'
Lunar GCS - resmi eklentiler / official plugins

TR: Bu zip'teki uc klasoru su klasore kopyalayin, sonra Lunar GCS'yi yeniden baslatin:
    Windows:      %USERPROFILE%\.lunaruav\plugins\
    Linux/macOS:  ~/.lunaruav/plugins/
    Eklentiler sadece telemetri okur; araca komut gondermez.
    Veri dosyalari: ~/.lunaruav/plugin-data/<eklenti>/files/

EN: Copy the three folders in this zip into the folder below, then restart Lunar GCS:
    Windows:      %USERPROFILE%\.lunaruav\plugins\
    Linux/macOS:  ~/.lunaruav/plugins/
    The plugins only read telemetry; they never send vehicle commands.
    Data files: ~/.lunaruav/plugin-data/<plugin>/files/
EOF

ITEMS="ucus-defteri uyari-kurallari telemetri-kaydedici KURULUM-INSTALL.txt"
rm -f "$OUT"
PY=""
for cand in python3 python; do
    # Windows ships "python" Store stubs that exist but do not run: test before use.
    if command -v "$cand" >/dev/null 2>&1 && "$cand" -c "import zipfile" >/dev/null 2>&1; then
        PY="$cand"
        break
    fi
done
if [ -n "$PY" ]; then
    (cd "$STAGE" && "$PY" -m zipfile -c "$REPO_ROOT/$OUT" $ITEMS)
elif command -v zip >/dev/null 2>&1; then
    (cd "$STAGE" && zip -qr "$REPO_ROOT/$OUT" $ITEMS)
elif command -v powershell.exe >/dev/null 2>&1; then
    (cd "$STAGE" && powershell.exe -NoProfile -Command "Compress-Archive -Path ucus-defteri,uyari-kurallari,telemetri-kaydedici,KURULUM-INSTALL.txt -DestinationPath \"$(cygpath -w "$REPO_ROOT/$OUT" 2>/dev/null || echo "$REPO_ROOT/$OUT")\"")
else
    echo "no zip tool found (python, zip or powershell)" >&2
    exit 1
fi
echo "Paket / Package: $OUT"
