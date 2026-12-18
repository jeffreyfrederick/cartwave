#!/bin/bash
# Builds Cartwave's Windows download: target/windows/Cartwave-<version>-windows-x86_64.zip (under CARGO_TARGET_DIR when
# set), with its SHA-256 file beside it.
#
#   packaging/windows/build-zip.sh             builds the release executable, then the zip
#   packaging/windows/build-zip.sh --no-build  zips the executable already at target/release/cartwave.exe
#   packaging/windows/build-zip.sh --exe PATH  zips the executable at PATH (implies --no-build)
#
# The zip holds four files, flat (no folder): cartwave.exe, LICENSE-MIT, LICENSE-APACHE and THIRD_PARTY_NOTICES.md.
# The executable's icon and version details are linked in by crates/app/build.rs; it is not signed (README, "Windows").
# Before zipping, the executable's own `--version` must name the version in crates/app/Cargo.toml.
# Needs: bash (Git Bash on Windows), a Rust toolchain (unless --no-build), zip or the tar.exe that comes with Windows 10
# and later, and sha256sum.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
TARGET=${CARGO_TARGET_DIR:-$ROOT/target}
BIN="$TARGET/release/cartwave.exe"
OUT="$TARGET/windows"
ARCH=x86_64

build=1
while [ $# -gt 0 ]; do
    case "$1" in
        --no-build) build=0 ;;
        --exe) [ $# -ge 2 ] || { echo "build-zip: --exe needs a path" >&2; exit 2; }; BIN=$2; build=0; shift ;;
        -h|--help) sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "build-zip: unknown option $1" >&2; exit 2 ;;
    esac
    shift
done

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/crates/app/Cargo.toml" | head -n1)
[ -n "$VERSION" ] || { echo "build-zip: no version in crates/app/Cargo.toml" >&2; exit 2; }
NAME="Cartwave-$VERSION-windows-$ARCH.zip"
# No zip from an earlier run is left to pass for this one.
rm -f "$OUT/$NAME" "$OUT/$NAME.sha256"

if [ "$build" = 1 ]; then
    (cd "$ROOT" && cargo build --release --locked -p app)
fi
[ -f "$BIN" ] || { echo "build-zip: no executable at $BIN (build it, or drop --no-build)" >&2; exit 2; }

# The executable says which version it is (a release build prints through a pipe; main.rs).
SAYS=$("$BIN" --version | tr -d '\r')
[ "$SAYS" = "Cartwave $VERSION" ] || { echo "build-zip: $BIN --version says '$SAYS', crates/app/Cargo.toml says $VERSION" >&2; exit 2; }

# The four files, flat, from scratch each time.
FILES="cartwave.exe LICENSE-MIT LICENSE-APACHE THIRD_PARTY_NOTICES.md"
STAGE="$OUT/stage"
rm -rf "$STAGE"
mkdir -p "$STAGE"
cp "$BIN" "$STAGE/cartwave.exe"
for f in LICENSE-MIT LICENSE-APACHE THIRD_PARTY_NOTICES.md; do
    cp "$ROOT/$f" "$STAGE/$f"
done

WINTAR="${SYSTEMROOT:-${SystemRoot:-C:/Windows}}/System32/tar.exe"
if command -v cygpath >/dev/null; then WINTAR=$(cygpath -u "$WINTAR"); fi
if command -v zip >/dev/null; then
    # shellcheck disable=SC2086 # the names have no spaces
    (cd "$STAGE" && zip -q -X "../$NAME" $FILES)
    LISTED=$(unzip -Z1 "$OUT/$NAME" | tr -d '\r' | sort | tr '\n' ' ')
elif [ -x "$WINTAR" ] || [ -f "$WINTAR" ]; then
    # Windows' own tar (bsdtar) writes a zip with -a and a .zip name.
    # shellcheck disable=SC2086
    (cd "$STAGE" && "$WINTAR" -a -c -f "../$NAME" $FILES)
    LISTED=$("$WINTAR" -t -f "$OUT/$NAME" | tr -d '\r' | sort | tr '\n' ' ')
else
    echo "build-zip: needs zip, or Windows' tar.exe" >&2
    exit 2
fi
WANT=$(printf '%s\n' $FILES | sort | tr '\n' ' ')
[ "$LISTED" = "$WANT" ] || { echo "build-zip: the zip holds '$LISTED', not '$WANT'" >&2; exit 2; }
rm -rf "$STAGE"

(cd "$OUT" && sha256sum "$NAME" >"$NAME.sha256" && sha256sum -c "$NAME.sha256" >/dev/null)
echo "Built $OUT/$NAME ($VERSION, $(du -h "$OUT/$NAME" | cut -f1)), sha256 $(cut -d' ' -f1 "$OUT/$NAME.sha256")"
