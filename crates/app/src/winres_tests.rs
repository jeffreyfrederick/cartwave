//! The Windows icon and version details (`winres.rs`, `build.rs`): the icon
//! file is the app's existing icon art, and the resource file build.rs writes
//! holds that icon and the version, company and copyright the app names.

use crate::winres::{self, IconImage, RT_GROUP_ICON, RT_ICON, RT_VERSION};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The sizes in the .ico: the hicolor set's, up to the largest an icon holds (256).
const SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

fn hicolor() -> Vec<IconImage> {
    SIZES
        .iter()
        .map(|&s| {
            let p = root().join(format!("assets/icons/hicolor/{s}x{s}/apps/cartwave.png"));
            IconImage { size: s, png: std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())) }
        })
        .collect()
}

/// `assets/icons/Cartwave.ico` is the hicolor PNGs, byte for byte, smallest
/// first. `CARTWAVE_WRITE_ICO=1` writes it from them.
#[test]
fn the_ico_is_the_hicolor_icon_set() {
    let want = winres::ico_from_pngs(&hicolor());
    let path = root().join("assets/icons/Cartwave.ico");
    if std::env::var_os("CARTWAVE_WRITE_ICO").is_some() {
        std::fs::write(&path, &want).unwrap();
    }
    let have = std::fs::read(&path).expect("assets/icons/Cartwave.ico (CARTWAVE_WRITE_ICO=1 cargo test -p app writes it)");
    assert!(have == want, "Cartwave.ico differs from the hicolor PNGs: CARTWAVE_WRITE_ICO=1 cargo test -p app the_ico");
    let images = winres::parse_ico(&have).unwrap();
    assert_eq!(images.iter().map(|i| i.size).collect::<Vec<_>>(), SIZES);
}

#[test]
fn the_version_numbers_come_from_the_package_version() {
    assert_eq!(winres::version_numbers("1.0.0"), Some((1, 0, 0)));
    assert_eq!(winres::version_numbers("1.2.30-rc.1"), Some((1, 2, 30)));
    assert_eq!(winres::version_numbers("1.0"), None);
    assert_eq!(winres::version_numbers("1.0.0.0"), None);
    assert!(winres::version_numbers(env!("CARGO_PKG_VERSION")).is_some());
}

/// The resource file build.rs wrote for this build.
fn res() -> Vec<(u16, u16, u16, Vec<u8>)> {
    winres::parse_res(include_bytes!(concat!(env!("OUT_DIR"), "/cartwave.res"))).unwrap()
}

#[test]
fn the_res_holds_the_icon_images_and_their_directory() {
    let r = res();
    let icons: Vec<_> = r.iter().filter(|e| e.0 == RT_ICON).collect();
    let ico = hicolor();
    assert_eq!(icons.len(), ico.len());
    for (k, (e, img)) in icons.iter().zip(&ico).enumerate() {
        assert_eq!(e.1, k as u16 + 1, "icon images are numbered from 1");
        assert!(e.3 == img.png, "image {k} is the {} px PNG", img.size);
    }
    let groups: Vec<_> = r.iter().filter(|e| e.0 == RT_GROUP_ICON).collect();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].1, ui::identity::EXE_ICON_ID, "the icon the app loads at run time");
    assert_eq!(groups[0].1, winres::ICON_ID);
    let g = &groups[0].3;
    let le16 = |i: usize| u16::from_le_bytes([g[i], g[i + 1]]);
    let le32 = |i: usize| u32::from_le_bytes([g[i], g[i + 1], g[i + 2], g[i + 3]]);
    assert_eq!((le16(0), le16(2), le16(4) as usize), (0, 1, ico.len()));
    assert_eq!(g.len(), 6 + 14 * ico.len());
    for (k, img) in ico.iter().enumerate() {
        let e = 6 + 14 * k;
        assert_eq!(g[e] as u32, img.size % 256, "width");
        assert_eq!(le16(e + 6), 32, "bits per pixel");
        assert_eq!(le32(e + 8) as usize, img.png.len());
        assert_eq!(le16(e + 12), k as u16 + 1, "names its image");
    }
}

/// A version-tree node read back: key, wType, value bytes, children.
struct Node {
    key: String,
    kind: u16,
    value: Vec<u8>,
    children: Vec<Node>,
}

fn read_node(b: &[u8]) -> Node {
    let le16 = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let (len, vlen, kind) = (le16(0) as usize, le16(2) as usize, le16(4));
    assert!(len <= b.len(), "wLength {len} fits ({} bytes)", b.len());
    let mut i = 6;
    let mut key = Vec::new();
    while le16(i) != 0 {
        key.push(le16(i));
        i += 2;
    }
    i += 2;
    i += (4 - i % 4) % 4;
    let vbytes = if kind == 1 { vlen * 2 } else { vlen };
    let value = b[i..i + vbytes].to_vec();
    i += vbytes;
    let mut children = Vec::new();
    loop {
        i += (4 - i % 4) % 4;
        if i >= len {
            break;
        }
        let c = read_node(&b[i..len]);
        i += u16::from_le_bytes([b[i], b[i + 1]]) as usize;
        children.push(c);
    }
    Node { key: String::from_utf16(&key).unwrap(), kind, value, children }
}

fn text(v: &[u8]) -> String {
    let u: Vec<u16> = v.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16(u.strip_suffix(&[0]).expect("NUL-terminated")).unwrap()
}

#[test]
fn the_res_holds_the_version_details() {
    let r = res();
    let v: Vec<_> = r.iter().filter(|e| e.0 == RT_VERSION).collect();
    assert_eq!(v.len(), 1);
    assert_eq!((v[0].1, v[0].2), (1, winres::LANG_EN_US));
    let root = read_node(&v[0].3);
    assert_eq!(u16::from_le_bytes([v[0].3[0], v[0].3[1]]) as usize, v[0].3.len(), "wLength is the whole tree");
    assert_eq!(root.key, "VS_VERSION_INFO");
    // VS_FIXEDFILEINFO: signature, then the file and product versions.
    let d = |i: usize| u32::from_le_bytes(root.value[i * 4..i * 4 + 4].try_into().unwrap());
    assert_eq!(root.value.len(), 52);
    assert_eq!(d(0), 0xFEEF_04BD);
    let (ma, mi, pa) = winres::version_numbers(env!("CARGO_PKG_VERSION")).unwrap();
    let (ms, ls) = (((ma as u32) << 16) | mi as u32, (pa as u32) << 16);
    assert_eq!((d(2), d(3), d(4), d(5)), (ms, ls, ms, ls), "file and product version {}", env!("CARGO_PKG_VERSION"));
    assert_eq!(d(9), 1, "an application");
    // StringFileInfo > 040904B0 > the strings Explorer shows.
    let sfi = root.children.iter().find(|c| c.key == "StringFileInfo").expect("StringFileInfo");
    assert_eq!(sfi.children.len(), 1);
    let table = &sfi.children[0];
    assert_eq!(table.key, "040904B0");
    let get = |k: &str| {
        let n = table.children.iter().find(|c| c.key == k).unwrap_or_else(|| panic!("{k}"));
        assert_eq!(n.kind, 1);
        text(&n.value)
    };
    assert_eq!(get("ProductName"), ui::identity::APP_NAME);
    assert_eq!(get("FileDescription"), ui::identity::APP_NAME);
    assert_eq!(get("ProductVersion"), env!("CARGO_PKG_VERSION"));
    assert_eq!(get("FileVersion"), env!("CARGO_PKG_VERSION"));
    assert_eq!(get("CompanyName"), ui::identity::AUTHOR);
    assert_eq!(get("LegalCopyright"), ui::identity::COPYRIGHT);
    assert_eq!(get("OriginalFilename"), "cartwave.exe");
    assert_eq!(get("InternalName"), "cartwave");
    // VarFileInfo > Translation: US English, Unicode.
    let vfi = root.children.iter().find(|c| c.key == "VarFileInfo").expect("VarFileInfo");
    assert_eq!(vfi.children[0].key, "Translation");
    assert_eq!(vfi.children[0].value, [0x09, 0x04, 0xB0, 0x04]);
}

/// build.rs links the resource file into the Windows (MSVC) executable only,
/// next to the manifest it already embeds.
#[test]
fn build_rs_links_the_res_on_windows() {
    let b = std::fs::read_to_string(root().join("crates/app/build.rs")).unwrap();
    assert!(b.contains("cargo:rustc-link-arg-bin=cartwave={}\", res_path.display()"), "links cartwave.res");
    assert!(b.contains("/MANIFEST:EMBED"), "keeps the manifest");
    assert!(b.contains("const COPYRIGHT: &str = \"© 2026 Jeffrey Scott Frederick\""));
    assert!(b.contains(&format!("const COPYRIGHT: &str = \"{}\"", ui::identity::COPYRIGHT)));
    assert!(b.contains(&format!("const AUTHOR: &str = \"{}\"", ui::identity::AUTHOR)));
}

/// A release build is a "windows" subsystem program (no console window);
/// debug builds and the test harness keep the console.
#[test]
fn release_builds_on_windows_open_no_console() {
    let m = std::fs::read_to_string(root().join("crates/app/src/main.rs")).unwrap();
    assert!(m.contains("#![cfg_attr(all(windows, not(debug_assertions), not(test)), windows_subsystem = \"windows\")]"));
    assert!(m.contains("if cli.prints() {\n        #[cfg(windows)]\n        attach_parent_console();"), "attaches before printing");
}
