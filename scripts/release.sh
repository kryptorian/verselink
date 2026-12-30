#!/usr/bin/env bash
# Builds a new portable Windows release with a NEW version number every time.
#   scripts/release.sh [VERSION] [NOTES...]    (no VERSION: bumps the last number, 0.4.1 -> 0.4.2)
# Output in dist/: VerseLink-<version>-windows-portable.zip, latest.json, and the same zip under the
# old names, because an old version only looks for its own in Downloads: VerseDeck-to-VerseLink-…
# (0.4.87 to 0.4.110) and SC-Telemetry-Dashboard-… (up to 0.4.86).
# Set RELEASE_URL_BASE to where the zip will be downloadable (default: a GitHub release URL to edit).
set -euo pipefail
cd "$(dirname "$0")/.."
cur=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
new=${1:-$(echo "$cur" | awk -F. '{print $1"."$2"."$3+1}')}
shift || true
notes=${*:-"Version $new"}
sed -i "0,/^version = \"$cur\"/s//version = \"$new\"/" Cargo.toml
sed -i "s/\"version\": \"$cur\"/\"version\": \"$new\"/" src-tauri/tauri.conf.json
echo "version $cur -> $new"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
cargo build -q --release --target x86_64-pc-windows-gnu -p scdash -p sc-telemetry-dashboard -p versedeck-oldname
cargo build -q -p scdash
R=target/x86_64-pc-windows-gnu/release
stage=$(mktemp -d); D="$stage/VerseLink"; mkdir -p "$D"
x86_64-w64-mingw32-strip -o "$D/VerseLink.exe" $R/sc-telemetry-dashboard.exe
# Old versions restart into these names after an update, and old shortcuts point to them: they open VerseLink.exe.
x86_64-w64-mingw32-strip -o "$D/VerseDeck.exe" $R/versedeck-oldname.exe
cp "$D/VerseDeck.exe" "$D/SC Telemetry Dashboard.exe"
x86_64-w64-mingw32-strip -o "$D/scdash.exe" $R/scdash.exe
cp $R/WebView2Loader.dll web/fonts/OFL-*.txt "$D/"
cp proto/LicenseRef-StarCitizen-Developer-Terms.txt packaging/THIRD-PARTY.txt "$D/"
# ONNX Runtime for the neural voice (official Microsoft build, checked by SHA-256).
ORT_VER=1.29.0; ORT_SHA=c9b4b7086b529ad814f428c1bad028e20a25d7dc0699836775faace4ab5b78b2
ORT=vendor/onnxruntime-win-x64-$ORT_VER
if [ ! -f "$ORT/lib/onnxruntime.dll" ]; then
  mkdir -p vendor; z=vendor/ort-win.zip
  curl -fsSL -o "$z" "https://github.com/microsoft/onnxruntime/releases/download/v$ORT_VER/onnxruntime-win-x64-$ORT_VER.zip"
  echo "$ORT_SHA  $z" | sha256sum -c - >/dev/null
  (cd vendor && unzip -qo ort-win.zip) && rm -f "$z"
fi
cp "$ORT/lib/onnxruntime.dll" "$ORT/lib/onnxruntime_providers_shared.dll" "$D/"
cp "$ORT/LICENSE" "$D/onnxruntime-LICENSE.txt"; cp "$ORT/ThirdPartyNotices.txt" "$D/onnxruntime-ThirdPartyNotices.txt"
printf '%s\r\n' "$new" > "$D/version.txt"
# The small server for expressive voices, for people who installed CosyVoice themselves.
mkdir -p "$D/cosyvoice"; cp packaging/cosyvoice/verselink_cosyvoice.py "$D/cosyvoice/"; sed 's/$/\r/' packaging/cosyvoice/COSYVOICE.txt > "$D/cosyvoice/COSYVOICE.txt"
sed "s/@VERSION@/$new/" packaging/README.txt | sed 's/$/\r/' > "$D/README.txt"
mkdir -p dist; zip_name="VerseLink-$new-windows-portable.zip"
rm -f "dist/$zip_name"; (cd "$stage" && zip -qr9 "$OLDPWD/dist/$zip_name" VerseLink)
cp "dist/$zip_name" "dist/VerseDeck-to-VerseLink-$new-windows-portable.zip"
cp "dist/$zip_name" "dist/SC-Telemetry-Dashboard-$new-windows-portable.zip"
base=${RELEASE_URL_BASE:-"https://github.com/YOUR-NAME/YOUR-REPO/releases/download/v$new"}
./target/debug/scdash --make-update-manifest "dist/$zip_name" "$new" "$base/$zip_name" "$notes" > dist/latest.json
rm -rf "$stage"
echo "dist/$zip_name"; cat dist/latest.json
