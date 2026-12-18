//! The Linux package (packaging/linux, LX6) names the app the way the app
//! names itself: the desktop entry, its icon and the AppStream metadata carry
//! `identity::APP_ID` (the Wayland app id, which a desktop matches to the
//! entry's file name), and the copyright holder is `identity::AUTHOR`.

use std::path::{Path, PathBuf};
use ui::identity::{APP_ID, APP_NAME, AUTHOR};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    let p = root().join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// The `key=value` lines of the desktop entry's main group.
fn entry(text: &str) -> Vec<(String, String)> {
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("[Desktop Entry]"));
    lines
        .take_while(|l| !l.starts_with('['))
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let (k, v) = l.split_once('=').unwrap_or_else(|| panic!("not key=value: {l}"));
            (k.to_string(), v.to_string())
        })
        .collect()
}

#[test]
fn the_desktop_entry_is_named_by_the_app_id() {
    let e = entry(&read(&format!("packaging/linux/{APP_ID}.desktop")));
    let get = |k: &str| e.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str());
    assert_eq!(get("Type"), Some("Application"));
    assert_eq!(get("Name"), Some(APP_NAME));
    assert_eq!(get("Icon"), Some(APP_ID));
    // The binary the AppImage installs (crates/app/Cargo.toml [[bin]]), with one file.
    assert_eq!(get("Exec"), Some("cartwave %f"));
    assert_eq!(get("Terminal"), Some("false"));
    let keys: Vec<&str> = e.iter().map(|(k, _)| k.as_str()).collect();
    let mut unique = keys.clone();
    unique.dedup();
    assert_eq!(keys.len(), unique.len(), "a key twice: {keys:?}");
}

#[test]
fn the_metadata_names_the_app_and_its_author() {
    let m = read(&format!("packaging/linux/{APP_ID}.metainfo.xml"));
    assert!(m.contains(&format!("<id>{APP_ID}</id>")));
    assert!(m.contains(&format!("<name>{APP_NAME}</name>")));
    assert!(m.contains(&format!("<name>{AUTHOR}</name>")), "the developer is {AUTHOR}");
    assert!(m.contains(&format!("<launchable type=\"desktop-id\">{APP_ID}.desktop</launchable>")));
    assert!(m.contains("<project_license>MIT OR Apache-2.0</project_license>"));
}

#[test]
fn the_build_script_installs_what_the_entry_names() {
    let s = read("packaging/linux/build-appimage.sh");
    assert!(s.contains(&format!("ID={APP_ID}\n")), "build-appimage.sh's ID is the app id");
    assert!(s.contains("assets/icons/hicolor/*/apps/cartwave."), "build-appimage.sh installs the hicolor set");
    // The app icon's Linux set (docs/ASSETS.md): every size, and the scalable drawing.
    let hicolor = root().join("assets/icons/hicolor");
    for px in [16, 22, 24, 32, 48, 64, 128, 256, 512] {
        let png = std::fs::read(hicolor.join(format!("{px}x{px}/apps/cartwave.png"))).unwrap();
        assert_eq!(&png[1..4], b"PNG", "{px} px");
        let (w, h) = (u32::from_be_bytes(png[16..20].try_into().unwrap()), u32::from_be_bytes(png[20..24].try_into().unwrap()));
        assert_eq!((w, h), (px, px), "{px} px icon's size");
    }
    assert!(read("assets/icons/hicolor/scalable/apps/cartwave.svg").starts_with("<svg "));
    let run = read("packaging/linux/AppRun");
    assert!(run.starts_with("#!/bin/sh\n"));
    assert!(run.contains("exec \"$HERE/usr/bin/cartwave\" \"$@\""));
}

/// What the AppImage's runtime contains is in THIRD_PARTY_NOTICES, with a
/// link to its source (d-2026-12-10-34).
#[test]
fn the_notices_list_the_appimage_runtime() {
    let n = read("THIRD_PARTY_NOTICES.md");
    for part in ["AppImage type2 runtime", "libfuse", "LGPL-2.1", "squashfuse", "musl", "zstd", "zlib", "https://github.com/AppImage/type2-runtime"] {
        assert!(n.contains(part), "THIRD_PARTY_NOTICES.md names {part}");
    }
    assert!(read("packaging/linux/build-appimage.sh").contains("type2-runtime"));
}

/// The project file type (MIME): the desktop opens a double-clicked project
/// in Cartwave. One type, `application/x-cartwave`, for both extensions the
/// app opens (`file::EXTENSIONS`), named by the desktop entry and the
/// AppStream metadata and installed by the build script.
#[test]
fn the_project_file_type_is_declared_and_installed() {
    const TYPE: &str = "application/x-cartwave";
    let mime = read(&format!("packaging/linux/{APP_ID}.mime.xml"));
    assert!(mime.contains(&format!("<mime-type type=\"{TYPE}\">")));
    for ext in ui::file::EXTENSIONS {
        assert!(mime.contains(&format!("<glob pattern=\"*.{ext}\"/>")), "the type covers .{ext}");
    }
    let e = entry(&read(&format!("packaging/linux/{APP_ID}.desktop")));
    let get = |k: &str| e.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
    assert_eq!(get("MimeType").as_deref(), Some(&*format!("{TYPE};")), "the desktop entry opens the type");
    let m = read(&format!("packaging/linux/{APP_ID}.metainfo.xml"));
    assert!(m.contains(&format!("<mediatype>{TYPE}</mediatype>")), "the metadata provides the type");
    let s = read("packaging/linux/build-appimage.sh");
    assert!(s.contains("install -m 644 \"$HERE/$ID.mime.xml\" \"$APPDIR/usr/share/mime/packages/$ID.xml\""));
}

/// The licenses travel inside the AppImage (owner, 1.0): Cartwave's two and
/// the third-party notices, in usr/share/doc/cartwave.
#[test]
fn the_appimage_carries_the_licenses() {
    let s = read("packaging/linux/build-appimage.sh");
    assert!(s.contains("for f in LICENSE-MIT LICENSE-APACHE THIRD_PARTY_NOTICES.md; do"));
    assert!(s.contains("\"$APPDIR/usr/share/doc/cartwave/$f\""));
    for f in ["LICENSE-MIT", "LICENSE-APACHE", "THIRD_PARTY_NOTICES.md"] {
        assert!(root().join(f).is_file(), "{f}");
    }
    assert!(read("LICENSE-MIT").contains(&format!("Copyright (c) 2026 {AUTHOR}")));
}

/// appimagetool and the runtime are pinned releases, and the hash check is
/// not optional: no "continuous" download, no way around the pinned SHA-256.
#[test]
fn the_appimage_tools_are_pinned_by_hash() {
    let s = read("packaging/linux/build-appimage.sh");
    assert!(!s.contains("/continuous/"), "never the moving continuous release");
    for k in ["APPIMAGETOOL_SHA256=", "RUNTIME_SHA256="] {
        let line = s.lines().find(|l| l.starts_with(k)).unwrap_or_else(|| panic!("{k} pinned"));
        let hash = &line[k.len()..];
        assert!(hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()), "{line}");
    }
    assert!(s.contains("APPIMAGETOOL_VERSION=1.9.1") && s.contains("RUNTIME_VERSION=20251108"));
    assert!(s.contains("if [ \"$got\" != \"$want\" ]; then"), "the check always runs");
    assert!(!s.contains("-n \"$want\""), "no empty-hash escape");
    // The notices name the runtime release that ships.
    assert!(read("THIRD_PARTY_NOTICES.md").contains("20251108"));
}

/// The release entry: the app's version, and a date set on tag day in one
/// marked place; the build refuses until then (only a clearly named draft
/// builds), validates the metadata and the desktop entry, and writes a
/// checksum file beside the AppImage.
#[test]
fn the_release_entry_gates_the_build() {
    let m = read(&format!("packaging/linux/{APP_ID}.metainfo.xml"));
    let version = env!("CARGO_PKG_VERSION");
    let line = m.lines().find(|l| l.contains("<release ")).expect("a release entry");
    assert!(line.contains(&format!("version=\"{version}\"")), "{line}");
    let date = line.split("date=\"").nth(1).and_then(|r| r.split('"').next()).expect("a date attribute");
    let real = date.len() == 10 && date.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() });
    assert!(real || date == "TAG-DAY", "the date is YYYY-MM-DD or the marked placeholder: {date}");
    assert!(m.contains("RELEASE DATE: fill in on tag day"), "the place to fill in is marked");
    assert!(m.contains("<url type=\"bugtracker\">https://github.com/jeffreyfrederick/cartwave/issues</url>"));
    let s = read("packaging/linux/build-appimage.sh");
    assert!(s.contains("the release date is not set"), "the build refuses an unset date");
    assert!(s.contains("--draft) draft=1"), "only a draft builds before it");
    assert!(s.contains("-draft-$ARCH.AppImage"), "a draft is named as one");
    assert!(s.contains("appstreamcli validate --no-net"), "the metadata is validated");
    assert!(s.contains("desktop-file-validate"), "the desktop entry is validated");
    assert!(s.contains("sha256sum \"$NAME\" >\"$NAME.sha256\""), "a checksum file beside the AppImage");
}

/// 1.0: every crate carries the same version, the one the AppImage's name,
/// `cartwave --version` and the Mac bundle take from crates/app.
#[test]
fn every_crate_has_the_release_version() {
    for c in ["app", "chip", "engine", "ui"] {
        let t = read(&format!("crates/{c}/Cargo.toml"));
        assert!(t.lines().any(|l| l == "version = \"1.0.0\""), "crates/{c} is 1.0.0");
    }
}

/// The AppStream screenshots are the README's pictures (owner, 1.0): each
/// link names a file in docs/screens/readme, at the size it says.
#[test]
fn the_metadata_screenshots_are_the_readme_pictures() {
    const BASE: &str = "https://raw.githubusercontent.com/jeffreyfrederick/cartwave/main/";
    let m = read(&format!("packaging/linux/{APP_ID}.metainfo.xml"));
    let readme = read("README.md");
    let mut n = 0;
    for line in m.lines().filter(|l| l.contains("<image ")) {
        let url = line.split('>').nth(1).and_then(|r| r.split('<').next()).unwrap();
        let rel = url.strip_prefix(BASE).unwrap_or_else(|| panic!("served from the repo's main: {url}"));
        assert!(rel.starts_with("docs/screens/readme/"), "{rel}");
        assert!(readme.contains(&format!("({rel})")), "the README shows {rel}");
        let png = std::fs::read(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
        let (w, h) = (u32::from_be_bytes(png[16..20].try_into().unwrap()), u32::from_be_bytes(png[20..24].try_into().unwrap()));
        assert!(line.contains(&format!("width=\"{w}\" height=\"{h}\"")), "{rel} is {w}x{h}: {line}");
        n += 1;
    }
    assert!(n >= 3, "screenshots: {n}");
    assert_eq!(m.matches("<screenshot type=\"default\">").count(), 1, "one default screenshot");
}

/// A release refuses while README.md keeps a "DRAFT" note, as it refuses an
/// unset date (owner, 1.0); a draft build only lists them. Run on a copy of
/// the script in a temporary tree whose release date is set, so the README
/// gate is the one that answers.
#[test]
fn a_release_refuses_while_the_readme_has_draft_notes() {
    let run = |readme: &str, args: &[&str]| {
        let t = std::env::temp_dir().join(format!("cw-readme-gate-{}-{}", std::process::id(), readme.len()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(t.join("packaging/linux")).unwrap();
        std::fs::create_dir_all(t.join("crates/app")).unwrap();
        std::fs::copy(root().join("packaging/linux/build-appimage.sh"), t.join("packaging/linux/build-appimage.sh")).unwrap();
        let meta = read(&format!("packaging/linux/{APP_ID}.metainfo.xml")).replace("date=\"TAG-DAY\"", "date=\"2026-12-31\"");
        std::fs::write(t.join(format!("packaging/linux/{APP_ID}.metainfo.xml")), meta).unwrap();
        std::fs::write(t.join("crates/app/Cargo.toml"), read("crates/app/Cargo.toml")).unwrap();
        std::fs::write(t.join("README.md"), readme).unwrap();
        let o = std::process::Command::new("bash").arg(t.join("packaging/linux/build-appimage.sh")).args(args).output().unwrap();
        let _ = std::fs::remove_dir_all(&t);
        (o.status.code(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
    };
    if !cfg!(target_os = "linux") || std::env::consts::ARCH != "x86_64" {
        return; // the script builds on x86_64 Linux only and refuses elsewhere first
    }
    let drafty = "# Cartwave\n\n<!-- DRAFT, TO CONFIRM: something -->\nText.\n";
    let (code, out) = run(drafty, &["--no-build"]);
    assert_eq!(code, Some(2), "{out}");
    assert!(out.contains("README.md still has DRAFT notes") && out.contains("3:<!-- DRAFT"), "names the note and its line: {out}");
    // A draft build goes past it (and stops at the missing binary here).
    let (code, out) = run(drafty, &["--no-build", "--draft"]);
    assert_eq!(code, Some(2), "{out}");
    assert!(out.contains("Draft: README.md still has DRAFT notes") && out.contains("no binary at"), "{out}");
    // A final README passes the gate (and stops at the missing binary here).
    let (code, out) = run("# Cartwave\n\nFinal text.\n", &["--no-build"]);
    assert_eq!(code, Some(2), "{out}");
    assert!(!out.contains("DRAFT") && out.contains("no binary at"), "{out}");
}

