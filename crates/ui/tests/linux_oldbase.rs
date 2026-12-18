//! The release AppImage is built on an old base (RL1): the
//! binary is compiled in Ubuntu 22.04, so it needs glibc 2.35 and not the
//! build machine's. These keep the build script pinned to that base.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    let p = root().join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

#[test]
fn the_old_base_is_a_pinned_ubuntu_22_04() {
    let s = read("packaging/linux/build-oldbase.sh");
    assert!(s.contains("ubuntu-base-22.04.5-base-amd64.tar.gz"));
    // The SHA-256 Ubuntu publishes for that file (SHA256SUMS next to it); the script refuses any other.
    assert!(s.contains("242cd8898b33ea806ef5f13b1076ed7c76f9f989d18384452f7166692438ff1a"));
    assert!(s.contains("sha256sum -c"));
    // Rootless: bubblewrap, never Docker or sudo; the checkout is read-only inside.
    assert!(s.contains("bwrap") && s.contains("--ro-bind \"$ROOT\" /src"));
    assert!(!s.contains("sudo") && !s.contains("docker"));
    assert!(s.contains("--locked -p app"));
}

#[test]
fn the_appimage_script_builds_on_the_old_base() {
    let s = read("packaging/linux/build-appimage.sh");
    assert!(s.contains("--old-base"));
    assert!(s.contains("build-oldbase.sh"));
    assert!(s.contains("target/oldbase/target/release/cartwave"));
}
