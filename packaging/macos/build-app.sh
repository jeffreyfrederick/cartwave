#!/bin/bash
# Builds Cartwave's macOS download: target/macos/Cartwave.app (under CARGO_TARGET_DIR when set) (Apple silicon, the
# machine's own architecture), and the file people download, target/macos/Cartwave-<version>-macos-arm64.zip (the
# bundle, zipped with ditto so its signature and attributes survive), with its SHA-256 file beside it.
#
#   packaging/macos/build-app.sh            builds the release binary, then the bundle and the zip
#   packaging/macos/build-app.sh --no-build bundles and zips the binary already at target/release/cartwave
#
# The bundle is Contents/Info.plist (packaging/macos/Info.plist, the version from crates/app/Cargo.toml),
# Contents/PkgInfo, Contents/MacOS/cartwave (the binary) and Contents/Resources/Cartwave.icns (assets/icons/Cartwave.icns,
# docs/ASSETS.md). It is not signed with a developer identity and not notarized (d-2026-12-12-5): the bundle is sealed
# ad hoc ("codesign --sign -", no identity, no Apple account), as Apple silicon needs some signature on all code. The
# linker's own ad-hoc signature covers only the binary, and inside a bundle it reads as broken ("code has no resources
# but signature indicates they must be present"), which a downloaded copy shows as damaged. A downloaded copy is
# blocked by Gatekeeper on first open until the user allows it (README, "macOS").
# Before zipping, the bundled binary's own `--version` must name the version in crates/app/Cargo.toml.
# Needs: macOS, a Rust toolchain (unless --no-build), plutil, codesign, ditto and shasum (part of macOS).
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
HERE="$ROOT/packaging/macos"
TARGET=${CARGO_TARGET_DIR:-$ROOT/target}
BIN="$TARGET/release/cartwave"
OUT="$TARGET/macos"
APP="$OUT/Cartwave.app"
ARCH=arm64

build=1
for a in "$@"; do
    case "$a" in
        --no-build) build=0 ;;
        -h|--help) sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "build-app: unknown option $a" >&2; exit 2 ;;
    esac
done
[ "$(uname -s)" = Darwin ] || { echo "build-app: builds on macOS only" >&2; exit 2; }

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/crates/app/Cargo.toml" | head -n1)
[ -n "$VERSION" ] || { echo "build-app: no version in crates/app/Cargo.toml" >&2; exit 2; }
NAME="Cartwave-$VERSION-macos-$ARCH.zip"
# No zip from an earlier run is left to pass for this one.
rm -f "$OUT/$NAME" "$OUT/$NAME.sha256"

if [ "$build" = 1 ]; then
    (cd "$ROOT" && cargo build --release --locked -p app)
fi
[ -x "$BIN" ] || { echo "build-app: no binary at $BIN (build it, or drop --no-build)" >&2; exit 2; }

# The bundle, from scratch each time.
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
sed "s/@VERSION@/$VERSION/g" "$ROOT/packaging/macos/Info.plist" >"$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist" >/dev/null
printf 'APPL????' >"$APP/Contents/PkgInfo"
# A copy, not a link: the bundle must stand alone when it is zipped or moved. (A binary inside a .app runs as it
# is: the dev wrapper, crates/app/src/dev_bundle.rs, only wraps an unbundled one.)
cp "$BIN" "$APP/Contents/MacOS/cartwave"
cp "$ROOT/assets/icons/Cartwave.icns" "$APP/Contents/Resources/Cartwave.icns"
codesign --force --sign - "$APP"
codesign --verify --strict "$APP"
touch "$APP"

# The bundled binary says which version it is (--version prints before the app opens; main.rs).
SAYS=$("$APP/Contents/MacOS/cartwave" --version)
[ "$SAYS" = "Cartwave $VERSION" ] || { echo "build-app: the bundle's --version says '$SAYS', crates/app/Cargo.toml says $VERSION" >&2; exit 2; }

echo "Built $APP ($VERSION, $(du -sh "$APP" | cut -f1), $(lipo -archs "$APP/Contents/MacOS/cartwave" 2>/dev/null || uname -m))"

# The download: Cartwave.app at the top of the zip (--keepParent), its signature and extended attributes kept.
(cd "$OUT" && ditto -c -k --keepParent Cartwave.app "$NAME")
TOP=$(unzip -Z1 "$OUT/$NAME" | cut -d/ -f1 | sort -u)
[ "$TOP" = "Cartwave.app" ] || { echo "build-app: the zip's top level is '$TOP', not Cartwave.app" >&2; exit 2; }
# shasum's format is sha256sum's: `sha256sum -c` reads the file too.
(cd "$OUT" && shasum -a 256 "$NAME" >"$NAME.sha256" && shasum -a 256 -c "$NAME.sha256" >/dev/null)
echo "Built $OUT/$NAME ($VERSION, $(du -h "$OUT/$NAME" | cut -f1)), sha256 $(cut -d' ' -f1 "$OUT/$NAME.sha256")"
