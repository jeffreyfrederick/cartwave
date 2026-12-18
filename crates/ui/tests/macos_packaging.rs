//! The macOS bundle (packaging/macos, RL1) names the app the way the app names
//! itself: the Info.plist template carries `identity::APP_ID` as the bundle
//! identifier, `identity::APP_NAME` as its name and `identity::COPYRIGHT`, and
//! the build script puts the binary and MC3's icon where the plist says, then
//! zips the bundle into the download with its checksum.

use std::path::{Path, PathBuf};
use ui::identity::{APP_ID, APP_NAME, COPYRIGHT};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    let p = root().join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// The plist's `<key>k</key><string>v</string>` pairs (the template is flat: one dict, string and bool values).
fn strings(plist: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = plist;
    while let Some(i) = rest.find("<key>") {
        rest = &rest[i + 5..];
        let k_end = rest.find("</key>").expect("</key>");
        let key = rest[..k_end].to_string();
        rest = &rest[k_end + 6..];
        let value = rest.trim_start();
        if let Some(v) = value.strip_prefix("<string>") {
            let v_end = v.find("</string>").expect("</string>");
            out.push((key, v[..v_end].to_string()));
        } else if value.starts_with("<true/>") {
            out.push((key, "true".to_string()));
        }
    }
    out
}

fn get<'a>(pairs: &'a [(String, String)], k: &str) -> Option<&'a str> {
    pairs.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str())
}

#[test]
fn the_info_plist_names_the_app_by_its_identity() {
    let p = strings(&read("packaging/macos/Info.plist"));
    assert_eq!(get(&p, "CFBundleIdentifier"), Some(APP_ID));
    assert_eq!(get(&p, "CFBundleName"), Some(APP_NAME));
    assert_eq!(get(&p, "CFBundleDisplayName"), Some(APP_NAME));
    assert_eq!(get(&p, "CFBundlePackageType"), Some("APPL"));
    // The binary crates/app/Cargo.toml [[bin]] builds, and MC3's icon.
    assert_eq!(get(&p, "CFBundleExecutable"), Some("cartwave"));
    assert_eq!(get(&p, "CFBundleIconFile"), Some("Cartwave.icns"));
    assert_eq!(get(&p, "NSHumanReadableCopyright"), Some(COPYRIGHT));
    assert_eq!(get(&p, "NSHighResolutionCapable"), Some("true"));
    // The version comes from crates/app/Cargo.toml at build time.
    assert_eq!(get(&p, "CFBundleShortVersionString"), Some("@VERSION@"));
    assert_eq!(get(&p, "CFBundleVersion"), Some("@VERSION@"));
    // Rust's aarch64-apple-darwin target builds for macOS 11 and later.
    assert_eq!(get(&p, "LSMinimumSystemVersion"), Some("11.0"));
}

#[test]
fn the_build_script_assembles_the_bundle_from_the_repo() {
    let s = read("packaging/macos/build-app.sh");
    for needed in [
        "packaging/macos/Info.plist",
        "assets/icons/Cartwave.icns",
        "Contents/MacOS/cartwave",
        "Contents/Resources/Cartwave.icns",
        "Contents/PkgInfo",
        "@VERSION@",
        "crates/app/Cargo.toml",
        "plutil -lint",
    ] {
        assert!(s.contains(needed), "build-app.sh doesn't mention {needed}");
    }
    // No developer identity for now (d-2026-12-12-5): only the ad-hoc seal ("-"), which Apple silicon needs.
    assert!(s.contains("codesign --force --sign - \"$APP\""), "build-app.sh doesn't seal the bundle ad hoc");
    assert!(!s.contains("Developer ID") && !s.contains("notarytool"), "build-app.sh signs with an identity");
    assert!(root().join("assets/icons/Cartwave.icns").is_file());
}

/// The file people download: the bundle zipped with ditto (Cartwave.app at the
/// zip's top, its signature and attributes kept), named by the app's version
/// and architecture, with its checksum beside it; the script refuses a bundle
/// whose `--version` names another version, and the README names the file.
#[test]
fn the_build_script_zips_the_download_and_the_readme_names_it() {
    let s = read("packaging/macos/build-app.sh");
    for needed in [
        "ARCH=arm64",
        "NAME=\"Cartwave-$VERSION-macos-$ARCH.zip\"",
        "rm -f \"$OUT/$NAME\" \"$OUT/$NAME.sha256\"",
        "\"$APP/Contents/MacOS/cartwave\" --version",
        "[ \"$SAYS\" = \"Cartwave $VERSION\" ]",
        "ditto -c -k --keepParent Cartwave.app \"$NAME\"",
        "shasum -a 256 \"$NAME\" >\"$NAME.sha256\" && shasum -a 256 -c \"$NAME.sha256\"",
    ] {
        assert!(s.contains(needed), "build-app.sh doesn't mention {needed}");
    }
    // The version check comes before the zip, and the seal before both.
    let at = |t: &str| s.find(t).unwrap_or_else(|| panic!("{t}"));
    assert!(at("codesign --verify --strict") < at("--version)"));
    assert!(at("--version)") < at("ditto -c -k"));
    let name = format!("Cartwave-{}-macos-arm64.zip", env!("CARGO_PKG_VERSION"));
    let readme = read("README.md");
    assert!(readme.contains(&format!("`{name}`")), "the README names {name}");
    assert!(readme.contains(&format!("shasum -a 256 -c {name}.sha256")), "the README shows how to check {name}");
}
