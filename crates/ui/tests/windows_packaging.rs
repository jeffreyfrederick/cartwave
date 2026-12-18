//! The Windows download (packaging/windows): a zip of cartwave.exe and the
//! license files, flat, named by the app's version, with its checksum; the
//! script refuses an executable whose `--version` names another version.
//! The executable's icon and version details are checked in the app crate
//! (`winres_tests.rs`, `tests/exe.rs`).

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    let p = root().join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

const SCRIPT: &str = "packaging/windows/build-zip.sh";

#[test]
fn the_script_zips_the_exe_and_the_licenses() {
    let s = read(SCRIPT);
    for needed in [
        "crates/app/Cargo.toml",
        "Cartwave-$VERSION-windows-$ARCH.zip",
        "ARCH=x86_64",
        "FILES=\"cartwave.exe LICENSE-MIT LICENSE-APACHE THIRD_PARTY_NOTICES.md\"",
        "\"$BIN\" --version",
        "cargo build --release --locked -p app",
        "sha256sum \"$NAME\" >\"$NAME.sha256\" && sha256sum -c \"$NAME.sha256\"",
    ] {
        assert!(s.contains(needed), "build-zip.sh doesn't mention {needed}");
    }
    for f in ["LICENSE-MIT", "LICENSE-APACHE", "THIRD_PARTY_NOTICES.md"] {
        assert!(root().join(f).is_file(), "{f}");
    }
    // Unsigned for 1.0 (README, "Windows").
    assert!(!s.contains("signtool"), "build-zip.sh signs");
}

/// Runs the real script on a stand-in executable that prints a version, in a
/// temporary target folder: where bash, zip and sha256sum are at hand (Linux
/// and macOS shells; the Windows gates check the real executable in tests/exe.rs).
#[test]
fn the_script_builds_a_flat_zip_and_refuses_a_wrong_version() {
    let have = |tool: &str| Command::new("sh").arg("-c").arg(format!("command -v {tool}")).output().is_ok_and(|o| o.status.success());
    if cfg!(windows) || !["bash", "zip", "unzip", "sha256sum"].iter().all(|t| have(t)) {
        return;
    }
    let version = env!("CARGO_PKG_VERSION");
    let tmp = std::env::temp_dir().join(format!("cw-zip-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let fake = |says: &str| {
        let p = tmp.join("cartwave.exe");
        std::fs::write(&p, format!("#!/bin/sh\nprintf 'Cartwave {says}\\r\\n'\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        p
    };
    let run = |exe: &Path| {
        Command::new("bash").arg(root().join(SCRIPT)).arg("--exe").arg(exe).env("CARGO_TARGET_DIR", tmp.join("target")).output().unwrap()
    };
    let o = run(&fake(version));
    let out = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{out}");
    let dir = tmp.join("target/windows");
    let name = format!("Cartwave-{version}-windows-x86_64.zip");
    let listed = Command::new("unzip").arg("-Z1").arg(dir.join(&name)).output().unwrap();
    let mut names: Vec<String> = String::from_utf8_lossy(&listed.stdout).lines().map(String::from).collect();
    names.sort();
    assert_eq!(names, ["LICENSE-APACHE", "LICENSE-MIT", "THIRD_PARTY_NOTICES.md", "cartwave.exe"], "flat, four files");
    let sum = std::fs::read_to_string(dir.join(format!("{name}.sha256"))).unwrap();
    assert!(sum.trim_end().ends_with(&format!("  {name}")), "{sum}");
    assert!(!dir.join("stage").exists(), "the staging folder is gone");
    // An executable that names another version is refused, and no zip is left.
    let o = run(&fake("0.9.0"));
    let out = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(2), "{out}");
    assert!(out.contains("--version says 'Cartwave 0.9.0'"), "{out}");
    assert!(!dir.join(&name).exists());
    let _ = std::fs::remove_dir_all(&tmp);
}
