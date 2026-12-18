//! The built `cartwave` executable itself: `--version` and `--help` print
//! when piped (on Windows a release build is a "windows" subsystem program,
//! and piped output must still arrive), and on Windows the .exe carries the
//! right subsystem, the icon and the version details.

use std::process::{Command, Stdio};

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_cartwave")
}

fn run(args: &[&str]) -> std::process::Output {
    let data = std::env::temp_dir().join(format!("cw-exe-test-{}", std::process::id()));
    let o = Command::new(exe())
        .args(args)
        .env("CARTWAVE_DATA_DIR", &data)
        .env("CARTWAVE_NO_DIALOGS", "1")
        .env("CARTWAVE_NO_AUDIO_DEVICE", "1")
        .env("CARTWAVE_NO_MIDI_PORTS", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert!(!data.exists(), "printing touched no data folder");
    o
}

#[test]
fn version_and_help_print_when_piped() {
    let v = run(&["--version"]);
    assert!(v.status.success());
    assert_eq!(String::from_utf8_lossy(&v.stdout), format!("Cartwave {}\n", env!("CARGO_PKG_VERSION")));
    let h = run(&["--help"]);
    assert!(h.status.success());
    assert!(String::from_utf8_lossy(&h.stdout).starts_with("Usage: cartwave"));
    let e = run(&["--nope"]);
    assert_eq!(e.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&e.stderr).contains("unknown option '--nope'"));
}

/// The PE optional header's Subsystem: 2 a window program, 3 a console one.
fn pe_subsystem(b: &[u8]) -> u16 {
    let pe = u32::from_le_bytes(b[0x3C..0x40].try_into().unwrap()) as usize;
    assert_eq!(&b[pe..pe + 4], b"PE\0\0");
    let opt = pe + 24;
    u16::from_le_bytes([b[opt + 68], b[opt + 69]])
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
}

#[test]
fn the_windows_exe_has_its_subsystem_icon_and_details() {
    if !cfg!(all(windows, target_env = "msvc")) {
        return; // a PE file only on Windows (MSVC builds link the resources)
    }
    let b = std::fs::read(exe()).unwrap();
    let want = if cfg!(debug_assertions) { 3 } else { 2 };
    assert_eq!(pe_subsystem(&b), want, "subsystem (2 window, 3 console) for this profile");
    let has = |s: &str| b.windows(utf16(s).len()).any(|w| w == utf16(s));
    for s in ["VS_VERSION_INFO", "Jeffrey Scott Frederick", "© 2026 Jeffrey Scott Frederick", "cartwave.exe", env!("CARGO_PKG_VERSION")] {
        assert!(has(s), "the exe's version details hold {s:?}");
    }
    let png = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/icons/hicolor/256x256/apps/cartwave.png")).unwrap();
    assert!(b.windows(png.len()).any(|w| w == png.as_slice()), "the exe holds the 256 px icon");
}
