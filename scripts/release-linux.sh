#!/usr/bin/env bash
# Builds the Linux release of the version in Cargo.toml (run scripts/release.sh first, or set the
# new version there: every delivered build needs its own number). Build on Ubuntu 24.04. Needs
# libwebkit2gtk-4.1-dev libgtk-layer-shell-dev libayatana-appindicator3-dev libasound2-dev protobuf-compiler
# squashfs-tools gstreamer1.0-plugins-base gstreamer1.0-plugins-good. Output in dist/linux-<version>/: tarball, PKGBUILD, AppImage, README.txt.
set -euo pipefail
cd "$(dirname "$0")/.."
ver=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=sc-telemetry-dashboard
fetch() { # URL SHA256 FILE
  [ -f "$3" ] || { mkdir -p "$(dirname "$3")"; curl -fsSL -o "$3.part" "$1"; echo "$2  $3.part" | sha256sum -c - >/dev/null; mv "$3.part" "$3"; }
}
ORT_VER=1.29.0
fetch "https://github.com/microsoft/onnxruntime/releases/download/v$ORT_VER/onnxruntime-linux-x64-$ORT_VER.tgz" c3fddc4f139a045b0c4902c57410f0694f1c2fdf9b6939fbe38b1aeae7cd14ba "vendor/onnxruntime-linux-x64-$ORT_VER.tgz"
# AppImage's own start-up program (MIT). "continuous" moves: check and update the sum when it does.
fetch https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64 617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46 vendor/appimage-runtime-x86_64
cargo build -q --release -p scdash -p $app

work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
out=dist/linux-$ver; rm -rf "$out"; mkdir -p "$out"

# ---- the program, laid out as it is installed
top="$work/VerseLink-$ver"; usr="$top/usr"; lib="$usr/lib/$app"; doc="$usr/share/doc/$app"
mkdir -p "$lib" "$usr/bin" "$doc" "$usr/share/applications" "$usr/share/licenses/$app"
strip -o "$lib/$app" target/release/$app; strip -o "$lib/scdash" target/release/scdash
tar xzf "vendor/onnxruntime-linux-x64-$ORT_VER.tgz" -C "$work"
o="$work/onnxruntime-linux-x64-$ORT_VER"
cp -L "$o/lib/libonnxruntime.so" "$o/lib/libonnxruntime_providers_shared.so" "$lib/"
ln -s "../lib/$app/$app" "$usr/bin/$app"; ln -s "../lib/$app/scdash" "$usr/bin/scdash"
cp packaging/linux/$app.desktop "$usr/share/applications/"
for s in 32x32:32x32 128x128:128x128 128x128@2x:256x256; do
  install -Dm644 "src-tauri/icons/${s%%:*}.png" "$usr/share/icons/hicolor/${s##*:}/apps/$app.png"
done
L="$usr/share/licenses/$app"
cp proto/LicenseRef-StarCitizen-Developer-Terms.txt packaging/THIRD-PARTY.txt web/fonts/OFL-*.txt "$L/"
cp "$o/LICENSE" "$L/onnxruntime-LICENSE.txt"; cp "$o/ThirdPartyNotices.txt" "$L/onnxruntime-ThirdPartyNotices.txt"
sed "s/@VERSION@/$ver/g" packaging/linux/README.txt > "$out/README.txt"; cp "$out/README.txt" "$doc/"
tarball="VerseLink-$ver-linux-x86_64.tar.gz"
tar -C "$work" --owner=0 --group=0 -czf "$out/$tarball" "VerseLink-$ver"
sed "s/@VERSION@/$ver/; s/@SHA256@/$(sha256sum "$out/$tarball" | cut -d' ' -f1)/" packaging/linux/PKGBUILD > "$out/PKGBUILD"

# ---- the AppImage: the same, plus the libraries a system may lack
A="$work/AppDir"; mkdir -p "$A"; cp -a "$usr" "$A/usr"
install -m755 packaging/linux/AppRun "$A/AppRun"
cp packaging/linux/$app.desktop "$A/"; cp "src-tauri/icons/128x128@2x.png" "$A/$app.png"; ln -s $app.png "$A/.DirIcon"
sys=/usr/lib/x86_64-linux-gnu; wk=webkit2gtk-4.1
mkdir -p "$A/usr/lib/x86_64-linux-gnu"; cp -a "$sys/$wk" "$A/usr/lib/x86_64-linux-gnu/"
mkdir -p "$A/usr/lib/gio"; cp -L $sys/gio/modules/libgiognutls.so "$A/usr/lib/gio/"
# Sound in the pages: voice preview, and the player's own music (MP3, FLAC, Ogg, Opus, WAV). No AAC or H.264:
# their decoders come under other licences.
gst=(); for n in app apetag audioconvert audioparsers audioresample autodetect coreelements flac id3demux mpg123 ogg opus playback pulseaudio typefindfunctions volume vorbis wavparse; do gst+=("$sys/gstreamer-1.0/libgst$n.so"); done
mkdir -p "$A/usr/lib/gst"; cp -L "${gst[@]}" "$A/usr/lib/gst/"
# Left to the system: the C library, graphics drivers and what they share with us (Wayland, X11,
# DRM), and sound, which must match the system's own.
skip='^(ld-linux.*|libc|libm|libdl|librt|libpthread|libresolv|libutil|libanl|libnss_.*|libstdc\+\+|libgcc_s|libGL.*|libEGL.*|libOpenGL|libgbm|libdrm.*|libwayland-.*|libX.*|libxcb.*|libasound|libpulse.*|libz|libexpat|libfontconfig|libfreetype|libudev|libsystemd|libdbus-1|libp11-kit|libglapi)\.so'
want() { ldd "$@" 2>/dev/null | awk '$2=="=>" && $3 ~ /^\// {print $3}' | sort -u; }
{ want "$lib/$app" "$sys/libwebkit2gtk-4.1.so.0" "$sys/$wk"/WebKit* "$sys/$wk"/injected-bundle/*.so $sys/libayatana-appindicator3.so.1 $sys/gio/modules/libgiognutls.so "${gst[@]}"; echo $sys/libayatana-appindicator3.so.1; } | sort -u > "$work/libs"
while read -r f; do
  n=$(basename "$f"); [[ "$n" =~ $skip ]] && continue
  cp -L "$f" "$A/usr/lib/$n"; echo "$f"
done < "$work/libs" > "$work/bundled"
printf '%s\n' "${gst[@]}" >> "$work/bundled"
# WebKit looks for its helper programs at a fixed path: make it relative to where AppRun starts it.
# The new text must be exactly as long as the old one.
for f in "$A"/usr/lib/libwebkit2gtk-4.1.so.0 "$A"/usr/lib/libjavascriptcoregtk-4.1.so.0; do
  sed -i 's#/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1#././/lib/x86_64-linux-gnu/webkit2gtk-4.1#g' "$f"
done
# Licences of the bundled libraries, with where their source is.
B="$A/usr/share/licenses/bundled"; mkdir -p "$B"
{ echo "Unchanged libraries from Ubuntu $(. /etc/os-release; echo $VERSION_ID) (WebKitGTK: one built-in path changed). Source: https://packages.ubuntu.com/source/noble/<package>"; echo; } > "$B/SOURCES.txt"
for p in $(while read -r f; do dpkg -S "$(readlink -f "$f")" 2>/dev/null || dpkg -S "$f" 2>/dev/null || dpkg -S "$(readlink -f "$f" | sed 's#^/usr##')" 2>/dev/null; done < "$work/bundled" | grep -v diversion | cut -d: -f1 | sort -u); do
  dpkg-query -W -f '${Package} ${Version} (source: ${source:Package} ${source:Version})\n' "$p" | head -1 >> "$B/SOURCES.txt"
  cp -L "/usr/share/doc/$p/copyright" "$B/$p.txt" 2>/dev/null || true
done
mksquashfs "$A" "$work/fs" -root-owned -noappend -comp zstd -b 256K -quiet -no-progress
ai="$out/VerseLink-$ver-x86_64.AppImage"
cat vendor/appimage-runtime-x86_64 "$work/fs" > "$ai"; chmod +x "$ai"
# The last line tells the updater the version, and that the file is complete (crates/core/src/update.rs).
echo "VERSELINK-APPIMAGE $ver $(sha256sum "$ai" | cut -d' ' -f1)" >> "$ai"
# For the update address of the AppImage: publish it next to the file. NOTES="..." says what's new.
base=${RELEASE_URL_BASE:-"https://github.com/kryptorian/verselink/releases/download/v$ver"}
target/release/scdash --make-update-manifest "$ai" "$ver" "$base/$(basename "$ai")" "${NOTES:-Version $ver}" > "$out/latest-linux.json"
ls -lh "$out"
