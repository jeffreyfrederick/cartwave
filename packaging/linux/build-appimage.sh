#!/bin/bash
# Builds Cartwave's AppImage for x86_64 Linux: target/appimage/Cartwave-<version>-x86_64.AppImage.
#
#   packaging/linux/build-appimage.sh            builds the release binary, then the AppImage
#   packaging/linux/build-appimage.sh --no-build packages the binary already at target/release/cartwave
#   packaging/linux/build-appimage.sh --old-base builds the binary on Ubuntu 22.04 (build-oldbase.sh), so the
#                                                AppImage needs glibc 2.35, not the build machine's (releases)
#   packaging/linux/build-appimage.sh --draft    builds before the release date is set: the file is named
#                                                Cartwave-<version>-draft-x86_64.AppImage and is not a release
#
# The release date is set in one place, the <release> entry of the AppStream metadata
# (packaging/linux/com.jeffreyscottfrederick.cartwave.metainfo.xml), on tag day. Until it is a real date
# (YYYY-MM-DD), and while its version differs from crates/app/Cargo.toml, the build refuses (except --draft).
#
# Needs: a Rust toolchain (unless --no-build) and curl for the first run. appimagetool and the AppImage
# runtime are pinned releases of the AppImage project (https://github.com/AppImage/appimagetool,
# https://github.com/AppImage/type2-runtime), downloaded into target/appimage/tools/ once; the build refuses
# any file whose SHA-256 is not the pinned one, local copies (APPIMAGETOOL, RUNTIME) included. The runtime
# ships inside every AppImage: its licenses are in THIRD_PARTY_NOTICES.md.
#
# The AppStream metadata and the desktop entry are validated (appstreamcli, desktop-file-validate) and the
# build refuses on an error. Where this machine has no appstreamcli, the old base's is used (build-oldbase.sh
# --run, which sets the base up on its first run).
#
# The image holds the cartwave binary, its desktop entry, AppStream metadata, the project file type
# (shared-mime-info), icons, and the licenses (LICENSE-MIT, LICENSE-APACHE, THIRD_PARTY_NOTICES.md, in
# usr/share/doc/cartwave). Next to it the build writes <file>.sha256 (sha256sum's format). It uses the
# system's libraries, which every Linux desktop has: glibc, ALSA (PipeWire and PulseAudio reach it
# through their ALSA plugins), fontconfig, FreeType, OpenGL/EGL, X11 or Wayland. The binary needs the
# glibc it was built against or newer: the script prints that version. Releases use --old-base.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
HERE="$ROOT/packaging/linux"
ID=com.jeffreyscottfrederick.cartwave
OUT="$ROOT/target/appimage"
TOOLS="$OUT/tools"
APPDIR="$OUT/Cartwave.AppDir"
BIN="$ROOT/target/release/cartwave"
ARCH=x86_64

build=1
draft=0
for a in "$@"; do
    case "$a" in
        --no-build) build=0 ;;
        --old-base) build=old; BIN="$ROOT/target/oldbase/target/release/cartwave" ;;
        --draft) draft=1 ;;
        -h|--help) sed -n '2,32p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "build-appimage: unknown option $a" >&2; exit 2 ;;
    esac
done
[ "$(uname -m)" = "$ARCH" ] || { echo "build-appimage: builds for $ARCH only (this machine: $(uname -m))" >&2; exit 2; }

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/crates/app/Cargo.toml" | head -n1)
[ -n "$VERSION" ] || { echo "build-appimage: no version in crates/app/Cargo.toml" >&2; exit 2; }

# The release entry: its version is the app's, and its date is real unless this is a draft.
META="$HERE/$ID.metainfo.xml"
REL_VERSION=$(sed -n 's/.*<release version="\([^"]*\)".*/\1/p' "$META" | head -n1)
REL_DATE=$(sed -n 's/.*<release version="[^"]*" date="\([^"]*\)".*/\1/p' "$META" | head -n1)
[ "$REL_VERSION" = "$VERSION" ] || { echo "build-appimage: the metadata's release is '$REL_VERSION', the app is $VERSION" >&2; exit 2; }
if ! [[ "$REL_DATE" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]]; then
    if [ "$draft" = 1 ]; then
        echo "Draft: the release date is not set yet ('$REL_DATE'); this AppImage is not a release, and its metadata"
        echo "carries the build date instead."
    else
        echo "build-appimage: the release date is not set: fill in <release date=...> in $(basename "$META") (YYYY-MM-DD) on tag day, or build a --draft" >&2
        exit 2
    fi
fi

# The README is final: a release refuses while any "DRAFT" note is left in README.md (a draft build lists them).
README_DRAFTS=$(grep -n "DRAFT" "$ROOT/README.md" || true)
if [ -n "$README_DRAFTS" ]; then
    if [ "$draft" = 1 ]; then
        echo "Draft: README.md still has DRAFT notes:"
        echo "$README_DRAFTS"
    else
        echo "build-appimage: README.md still has DRAFT notes; settle them before a release build, or build a --draft:" >&2
        echo "$README_DRAFTS" >&2
        exit 2
    fi
fi

if [ "$build" = 1 ]; then
    (cd "$ROOT" && cargo build --release -p app)
elif [ "$build" = old ]; then
    "$HERE/build-oldbase.sh"
fi
[ -x "$BIN" ] || { echo "build-appimage: no binary at $BIN (build it, or drop --no-build)" >&2; exit 2; }

# The pinned tools: a release of each (never the moving "continuous" one) and the SHA-256 GitHub publishes for it.
APPIMAGETOOL_VERSION=1.9.1
APPIMAGETOOL_SHA256=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
RUNTIME_VERSION=20251108
RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

# fetch <url> <file> <sha256>: downloads once, then refuses the file unless its hash is the pinned one.
fetch() {
    local url=$1 file=$2 want=$3
    if [ ! -s "$file" ]; then
        mkdir -p "$(dirname "$file")"
        curl -fsSL -o "$file.part" "$url"
        mv "$file.part" "$file"
    fi
    local got
    got=$(sha256sum "$file" | cut -d' ' -f1)
    echo "  $(basename "$file") sha256 $got"
    if [ "$got" != "$want" ]; then
        echo "build-appimage: $(basename "$file") is not the pinned file (want $want)" >&2
        exit 1
    fi
}
echo "Tools:"
TOOL=${APPIMAGETOOL:-$TOOLS/appimagetool-$APPIMAGETOOL_VERSION-$ARCH.AppImage}
RT=${RUNTIME:-$TOOLS/runtime-$RUNTIME_VERSION-$ARCH}
fetch "https://github.com/AppImage/appimagetool/releases/download/$APPIMAGETOOL_VERSION/appimagetool-$ARCH.AppImage" "$TOOL" "$APPIMAGETOOL_SHA256"
fetch "https://github.com/AppImage/type2-runtime/releases/download/$RUNTIME_VERSION/runtime-$ARCH" "$RT" "$RUNTIME_SHA256"
chmod +x "$TOOL"

# The metadata that ships: the file itself, or for a draft a copy dated today (AppStream needs a real date).
mkdir -p "$OUT"
SHIP_META="$META"
if ! [[ "$REL_DATE" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]]; then
    SHIP_META="$OUT/$ID.metainfo.xml"
    sed "s/<release version=\"$VERSION\" date=\"[^\"]*\"/<release version=\"$VERSION\" date=\"$(date -u +%F)\"/" "$META" >"$SHIP_META"
fi

# Validation: the AppStream metadata (no network: the screenshot links are checked by the tests) and the desktop
# entry. An error refuses the build.
echo "Validate:"
if command -v appstreamcli >/dev/null; then
    appstreamcli validate --no-net --explain "$SHIP_META"
else
    "$HERE/build-oldbase.sh" --run appstreamcli validate --no-net --explain "/src/${SHIP_META#"$ROOT"/}"
fi
if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "$HERE/$ID.desktop"
else
    "$HERE/build-oldbase.sh" --run desktop-file-validate "/src/packaging/linux/$ID.desktop"
fi
echo "  metadata and desktop entry valid"

# The AppDir, from scratch each time.
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/metainfo" \
    "$APPDIR/usr/share/mime/packages" "$APPDIR/usr/share/doc/cartwave"
install -m 755 "$BIN" "$APPDIR/usr/bin/cartwave"
install -m 755 "$HERE/AppRun" "$APPDIR/AppRun"
install -m 644 "$HERE/$ID.desktop" "$APPDIR/usr/share/applications/$ID.desktop"
install -m 644 "$SHIP_META" "$APPDIR/usr/share/metainfo/$ID.metainfo.xml"
install -m 644 "$HERE/$ID.mime.xml" "$APPDIR/usr/share/mime/packages/$ID.xml"
# The licenses travel with the program: Cartwave's own, and every third party's (the runtime's LGPL-2.1 libfuse
# included).
for f in LICENSE-MIT LICENSE-APACHE THIRD_PARTY_NOTICES.md; do
    install -m 644 "$ROOT/$f" "$APPDIR/usr/share/doc/cartwave/$f"
done
ln -s "usr/share/applications/$ID.desktop" "$APPDIR/$ID.desktop"

# Icons: Cartwave's hicolor set (assets/icons/hicolor, docs/ASSETS.md), installed under the app id, the name the
# desktop entry's Icon= gives.
for src in "$ROOT"/assets/icons/hicolor/*/apps/cartwave.*; do
    size=$(basename "$(dirname "$(dirname "$src")")")
    dir="$APPDIR/usr/share/icons/hicolor/$size/apps"
    mkdir -p "$dir"
    install -m 644 "$src" "$dir/$ID.${src##*.}"
done
ln -s "usr/share/icons/hicolor/256x256/apps/$ID.png" "$APPDIR/$ID.png"
ln -s "$ID.png" "$APPDIR/.DirIcon"

if [ "$draft" = 1 ]; then NAME="Cartwave-$VERSION-draft-$ARCH.AppImage"; else NAME="Cartwave-$VERSION-$ARCH.AppImage"; fi
FILE="$OUT/$NAME"
rm -f "$FILE" "$FILE.sha256"
# APPIMAGE_EXTRACT_AND_RUN: appimagetool runs without FUSE (many build machines and containers have none).
# --no-appstream: appimagetool's own check would look for appstreamcli on this machine only; the metadata was
# validated above, where an error already refused the build.
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=$ARCH "$TOOL" --no-appstream --runtime-file "$RT" "$APPDIR" "$FILE" >"$OUT/appimagetool.out" 2>&1 \
    || { cat "$OUT/appimagetool.out" >&2; exit 1; }

# The checksum, published beside the download: `sha256sum -c Cartwave-....AppImage.sha256` checks it.
(cd "$OUT" && sha256sum "$NAME" >"$NAME.sha256")
echo "Built $FILE ($(du -h "$FILE" | cut -f1))"
echo "  $(cat "$FILE.sha256")"
if command -v objdump >/dev/null; then
    echo "Needs glibc $(objdump -T "$BIN" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -Vu | tail -n1) or newer."
fi
