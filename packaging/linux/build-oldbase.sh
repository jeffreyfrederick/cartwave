#!/bin/bash
# Builds the Cartwave release binary on an older Linux base, so the AppImage runs on older distributions:
# target/oldbase/target/release/cartwave, linked against Ubuntu 22.04's glibc (2.35) instead of the build machine's.
#
#   packaging/linux/build-oldbase.sh          builds the binary (build-appimage.sh --old-base calls this)
#   packaging/linux/build-oldbase.sh --shell  opens a shell in the build root, for debugging
#   packaging/linux/build-oldbase.sh --run CMD...  runs a command in the build root, the checkout at /src
#                                              (build-appimage.sh validates its metadata this way)
#
# How: the official Ubuntu Base 22.04 root file system (https://cdimage.ubuntu.com/ubuntu-base/releases/22.04/release/,
# SHA-256 pinned below) is unpacked into target/oldbase/root/ and used as a rootless container through bubblewrap
# (bwrap, in every distribution's repositories): no root, no Docker, no display. The first run installs the build
# packages with apt and the Rust toolchain with rustup inside it (both need the network); later runs reuse them.
# The checkout is mounted read-only at /src; cargo writes only to target/oldbase/.
#
# RUST_TOOLCHAIN picks the toolchain (default below); CARGO_BUILD_JOBS the parallel jobs (default 4: more links at
# once stall a slow disk). The script prints the glibc the result needs.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
BASE_URL=https://cdimage.ubuntu.com/ubuntu-base/releases/22.04/release/ubuntu-base-22.04.5-base-amd64.tar.gz
BASE_SHA256=242cd8898b33ea806ef5f13b1076ed7c76f9f989d18384452f7166692438ff1a
TOOLCHAIN=${RUST_TOOLCHAIN:-1.100.1}
JOBS=${CARGO_BUILD_JOBS:-4}
WORK="$ROOT/target/oldbase"
RFS="$WORK/root"
PACKAGES="build-essential pkg-config curl ca-certificates git python3 libasound2-dev libfontconfig1-dev
  libfreetype6-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev libxkbcommon-dev libxkbcommon-x11-dev
  libwayland-dev libgl1-mesa-dev libegl1-mesa-dev"
# The release checks build-appimage.sh runs here when the build machine lacks them.
TOOLS="appstream desktop-file-utils"

shell=0
cmd=()
while [ $# -gt 0 ]; do
    case "$1" in
        --shell) shell=1 ;;
        --run) shift; cmd=("$@"); [ ${#cmd[@]} -gt 0 ] || { echo "build-oldbase: --run needs a command" >&2; exit 2; }; break ;;
        -h|--help) sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "build-oldbase: unknown option $1" >&2; exit 2 ;;
    esac
    shift
done
[ "$(uname -m)" = x86_64 ] || { echo "build-oldbase: builds for x86_64 only" >&2; exit 2; }
command -v bwrap >/dev/null || { echo "build-oldbase: needs bubblewrap (bwrap)" >&2; exit 2; }

# run <cmd...>: runs a command as root inside the build root (a user namespace: root only in there).
run() {
    bwrap --unshare-user --uid 0 --gid 0 --unshare-pid --unshare-ipc --unshare-uts --share-net --die-with-parent \
        --bind "$RFS" / --dev /dev --proc /proc --tmpfs /tmp \
        --ro-bind /etc/resolv.conf /etc/resolv.conf \
        --ro-bind "$ROOT" /src --bind "$WORK/target" /src/target/oldbase \
        --clearenv --setenv HOME /root --setenv PATH /root/.cargo/bin:/usr/local/sbin:/usr/sbin:/usr/bin:/sbin:/bin \
        --setenv LANG C.UTF-8 --setenv DEBIAN_FRONTEND noninteractive --chdir /src "$@"
}

if [ ! -f "$RFS/.ready" ]; then
    echo "Build root: Ubuntu Base 22.04.5 (first run)"
    tarball="$WORK/$(basename "$BASE_URL")"
    mkdir -p "$WORK"
    [ -s "$tarball" ] || { curl -fsSL -o "$tarball.part" "$BASE_URL"; mv "$tarball.part" "$tarball"; }
    echo "$BASE_SHA256  $tarball" | sha256sum -c --quiet - \
        || { echo "build-oldbase: $(basename "$tarball") is not the pinned file" >&2; exit 1; }
    rm -rf "$RFS"; mkdir -p "$RFS" "$WORK/target"
    tar -xzf "$tarball" -C "$RFS" --no-same-owner --exclude='./dev/*'
    mkdir -p "$RFS/src/target/oldbase"
    # apt drops to its own user to download; a one-user namespace has no other user, so it stays root.
    echo 'APT::Sandbox::User "root";' >"$RFS/etc/apt/apt.conf.d/99oldbase"
    # Nor can a file be given to another user or group (fontconfig's setup does that): such a chown is skipped.
    printf '#!/bin/sh\n/bin/chown "$@" 2>/dev/null || true\n' >"$RFS/usr/local/sbin/chown"
    chmod 755 "$RFS/usr/local/sbin/chown"
    echo 'DPkg::Path "/usr/local/sbin:/usr/sbin:/usr/bin:/sbin:/bin";' >>"$RFS/etc/apt/apt.conf.d/99oldbase"
    run sh -c "apt-get update -q && apt-get install -y -q --no-install-recommends $(echo $PACKAGES $TOOLS)"
    run sh -c "curl -fsSL https://sh.rustup.rs | sh -s -- -y -q --profile minimal --default-toolchain $TOOLCHAIN"
    touch "$RFS/.ready"
fi
mkdir -p "$WORK/target"
# A build root from before the release checks: add them (once).
run sh -c "dpkg -s $TOOLS >/dev/null 2>&1 || (apt-get update -q && apt-get install -y -q --no-install-recommends $TOOLS)" >&2
if [ "$shell" = 1 ]; then run bash; exit; fi
if [ ${#cmd[@]} -gt 0 ]; then run "${cmd[@]}"; exit; fi

run sh -c "rustup -q toolchain install --profile minimal $TOOLCHAIN >/dev/null && \
    rustc +$TOOLCHAIN -V && ldd --version | head -n1 && \
    CARGO_TARGET_DIR=/src/target/oldbase cargo +$TOOLCHAIN build -j $JOBS --release --locked -p app"

BIN="$WORK/target/release/cartwave"
echo "Built $BIN"
if command -v objdump >/dev/null; then
    echo "Needs glibc $(objdump -T "$BIN" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -Vu | tail -n1) or newer," \
        "libstdc++ GLIBCXX_$(objdump -T "$BIN" | grep -o 'GLIBCXX_[0-9.]*' | sed 's/GLIBCXX_//' | sort -Vu | tail -n1)."
fi
