//! The Windows executable's resources, written in plain Rust (no resource
//! compiler, no extra crate): the app icon (`assets/icons/Cartwave.ico`) and
//! the version details Explorer shows under Properties > Details.
//!
//! `build.rs` includes this file and writes `cartwave.res`, which the MSVC
//! linker (link.exe or lld-link) takes as an input next to the manifest it
//! embeds. The app's tests include it too, to check what it writes.
//!
//! Formats (Microsoft's documentation): ICO files (ICONDIR and ICONDIRENTRY),
//! RES files (RESOURCEHEADER), RT_GROUP_ICON (GRPICONDIR, GRPICONDIRENTRY) and
//! RT_VERSION (VS_VERSIONINFO, VS_FIXEDFILEINFO, StringFileInfo, VarFileInfo).

#![allow(dead_code)] // build.rs and the tests each use a part

pub const RT_ICON: u16 = 3;
pub const RT_GROUP_ICON: u16 = 14;
pub const RT_VERSION: u16 = 16;
/// English (United States): the language of the resources and of the version strings.
pub const LANG_EN_US: u16 = 0x0409;
/// Unicode (UTF-16LE): the version strings' code page.
pub const CP_UNICODE: u16 = 1200;

/// One image of an icon: its size in pixels (1-256) and its PNG file.
#[derive(Clone, Debug, PartialEq)]
pub struct IconImage {
    pub size: u32,
    pub png: Vec<u8>,
}

/// The PNG's width and height, from its IHDR chunk.
pub fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    if png.len() < 24 || &png[..8] != b"\x89PNG\r\n\x1a\n" || &png[12..16] != b"IHDR" {
        return None;
    }
    let be = |i: usize| u32::from_be_bytes([png[i], png[i + 1], png[i + 2], png[i + 3]]);
    Some((be(16), be(20)))
}

/// An ICO file holding each image as a PNG (Windows Vista and later read PNG
/// images at every size), smallest first.
pub fn ico_from_pngs(images: &[IconImage]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type: icon
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for img in images {
        let side = if img.size >= 256 { 0 } else { img.size as u8 }; // 0 means 256
        out.extend_from_slice(&[side, side, 0, 0]); // width, height, palette colors, reserved
        out.extend_from_slice(&1u16.to_le_bytes()); // planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        out.extend_from_slice(&(img.png.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += img.png.len() as u32;
    }
    for img in images {
        out.extend_from_slice(&img.png);
    }
    out
}

/// The images of an ICO file written by [`ico_from_pngs`] (PNG images only).
pub fn parse_ico(ico: &[u8]) -> Result<Vec<IconImage>, String> {
    let le16 = |i: usize| u16::from_le_bytes([ico[i], ico[i + 1]]);
    let le32 = |i: usize| u32::from_le_bytes([ico[i], ico[i + 1], ico[i + 2], ico[i + 3]]);
    if ico.len() < 6 || le16(0) != 0 || le16(2) != 1 {
        return Err("not an icon file".into());
    }
    let n = le16(4) as usize;
    if ico.len() < 6 + 16 * n {
        return Err("short directory".into());
    }
    let mut out = Vec::new();
    for k in 0..n {
        let e = 6 + 16 * k;
        let side = if ico[e] == 0 { 256 } else { ico[e] as u32 };
        let (len, off) = (le32(e + 8) as usize, le32(e + 12) as usize);
        let png = ico.get(off..off + len).ok_or("an image runs past the end")?.to_vec();
        match png_size(&png) {
            Some((w, h)) if w == side && h == side => {}
            other => return Err(format!("image {k}: the directory says {side} px, the PNG is {other:?}")),
        }
        out.push(IconImage { size: side, png });
    }
    Ok(out)
}

/// What Properties > Details shows, and the version numbers.
#[derive(Clone, Debug)]
pub struct VersionInfo<'a> {
    /// (major, minor, patch), from the package version.
    pub version: (u16, u16, u16),
    pub version_text: &'a str,
    pub product: &'a str,
    pub description: &'a str,
    pub company: &'a str,
    pub copyright: &'a str,
    pub internal_name: &'a str,
    pub original_filename: &'a str,
}

impl VersionInfo<'_> {
    /// The version strings, in the order they are written.
    pub fn strings(&self) -> Vec<(&str, &str)> {
        vec![
            ("CompanyName", self.company),
            ("FileDescription", self.description),
            ("FileVersion", self.version_text),
            ("InternalName", self.internal_name),
            ("LegalCopyright", self.copyright),
            ("OriginalFilename", self.original_filename),
            ("ProductName", self.product),
            ("ProductVersion", self.version_text),
        ]
    }
}

/// "1.0.0" as (1, 0, 0); a pre-release or build suffix is dropped.
pub fn version_numbers(v: &str) -> Option<(u16, u16, u16)> {
    let core = v.split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u16>().ok());
    let t = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(t)
}

fn utf16z(s: &str) -> Vec<u8> {
    s.encode_utf16().chain(Some(0)).flat_map(|u| u.to_le_bytes()).collect()
}

fn pad4(b: &mut Vec<u8>) {
    while !b.len().is_multiple_of(4) {
        b.push(0);
    }
}

/// One node of the version tree: wLength, wValueLength, wType, the key, then
/// the value and the children, each on a 32-bit boundary. `value_len` is in
/// bytes for binary values and in 16-bit units for text (wType 1).
fn node(key: &str, kind: u16, value: &[u8], value_len: u16, children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0, 0];
    b.extend_from_slice(&value_len.to_le_bytes());
    b.extend_from_slice(&kind.to_le_bytes());
    b.extend_from_slice(&utf16z(key));
    pad4(&mut b);
    b.extend_from_slice(value);
    for c in children {
        pad4(&mut b);
        b.extend_from_slice(c);
    }
    let len = b.len() as u16;
    b[..2].copy_from_slice(&len.to_le_bytes());
    b
}

/// The RT_VERSION resource (VS_VERSIONINFO).
pub fn version_resource(v: &VersionInfo) -> Vec<u8> {
    let (ma, mi, pa) = v.version;
    let ms = ((ma as u32) << 16) | mi as u32;
    let ls = (pa as u32) << 16;
    let mut fixed = Vec::new();
    for d in [
        0xFEEF_04BDu32, // signature
        0x0001_0000,    // structure version 1.0
        ms,             // file version
        ls,
        ms, // product version
        ls,
        0x3F,        // the flags below that are valid: all
        0,           // flags: a release (not debug, not pre-release, not patched)
        0x0004_0004, // VOS_NT_WINDOWS32
        1,           // VFT_APP
        0,           // subtype
        0,           // date
        0,
    ] {
        fixed.extend_from_slice(&d.to_le_bytes());
    }
    let strings: Vec<Vec<u8>> = v
        .strings()
        .into_iter()
        .map(|(k, s)| node(k, 1, &utf16z(s), s.encode_utf16().count() as u16 + 1, &[]))
        .collect();
    let table = node(&format!("{LANG_EN_US:04X}{CP_UNICODE:04X}"), 1, &[], 0, &strings);
    let string_info = node("StringFileInfo", 1, &[], 0, &[table]);
    let mut translation = LANG_EN_US.to_le_bytes().to_vec();
    translation.extend_from_slice(&CP_UNICODE.to_le_bytes());
    let var = node("Translation", 0, &translation, 4, &[]);
    let var_info = node("VarFileInfo", 1, &[], 0, &[var]);
    node("VS_VERSION_INFO", 0, &fixed, fixed.len() as u16, &[string_info, var_info])
}

/// The RT_GROUP_ICON resource: the icon's directory, its images named 1..=n.
pub fn group_icon_resource(images: &[IconImage]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&0u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&(images.len() as u16).to_le_bytes());
    for (k, img) in images.iter().enumerate() {
        let side = if img.size >= 256 { 0 } else { img.size as u8 };
        b.extend_from_slice(&[side, side, 0, 0]);
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&32u16.to_le_bytes());
        b.extend_from_slice(&(img.png.len() as u32).to_le_bytes());
        b.extend_from_slice(&(k as u16 + 1).to_le_bytes());
    }
    b
}

/// One entry of a RES file, its type and name given as numbers.
fn res_entry(out: &mut Vec<u8>, kind: u16, name: u16, flags: u16, lang: u16, data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes()); // header size
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&name.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // data version
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&lang.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // version
    out.extend_from_slice(&0u32.to_le_bytes()); // characteristics
    out.extend_from_slice(data);
    pad4(out);
}

/// The icon is resource 1, the first icon in the file: Explorer shows it for
/// the .exe, and `LoadIcon(module, 1)` finds it.
pub const ICON_ID: u16 = 1;

/// A RES file: the empty entry every RES file starts with, the icon's images
/// (RT_ICON 1..=n), its directory (RT_GROUP_ICON 1) and the version (RT_VERSION 1).
pub fn res_file(icon: &[IconImage], version: &VersionInfo) -> Vec<u8> {
    const MOVEABLE_PURE_DISCARDABLE: u16 = 0x1030;
    const MOVEABLE_DISCARDABLE: u16 = 0x1010;
    const MOVEABLE_PURE: u16 = 0x0030;
    let mut out = Vec::new();
    res_entry(&mut out, 0, 0, 0, 0, &[]);
    for (k, img) in icon.iter().enumerate() {
        res_entry(&mut out, RT_ICON, k as u16 + 1, MOVEABLE_DISCARDABLE, LANG_EN_US, &img.png);
    }
    res_entry(&mut out, RT_GROUP_ICON, ICON_ID, MOVEABLE_PURE_DISCARDABLE, LANG_EN_US, &group_icon_resource(icon));
    res_entry(&mut out, RT_VERSION, 1, MOVEABLE_PURE, LANG_EN_US, &version_resource(version));
    out
}

/// One entry read back from a RES file: (type, name, language, data).
pub type ResEntry = (u16, u16, u16, Vec<u8>);

/// The entries of a RES file whose types and names are numbers (what
/// [`res_file`] writes), the leading empty one left out.
pub fn parse_res(res: &[u8]) -> Result<Vec<ResEntry>, String> {
    let le16 = |i: usize| u16::from_le_bytes([res[i], res[i + 1]]);
    let le32 = |i: usize| u32::from_le_bytes([res[i], res[i + 1], res[i + 2], res[i + 3]]);
    let mut out = Vec::new();
    let mut i = 0;
    while i < res.len() {
        if res.len() < i + 32 {
            return Err(format!("a short header at {i}"));
        }
        let (size, header) = (le32(i) as usize, le32(i + 4) as usize);
        if header != 32 || le16(i + 8) != 0xFFFF || le16(i + 12) != 0xFFFF {
            return Err(format!("an entry at {i} is not numbered"));
        }
        let (kind, name, lang) = (le16(i + 10), le16(i + 14), le16(i + 22));
        let data = res.get(i + 32..i + 32 + size).ok_or("data runs past the end")?.to_vec();
        if !(i == 0 && kind == 0 && size == 0) {
            out.push((kind, name, lang, data));
        }
        i += 32 + size;
        i += (4 - i % 4) % 4;
    }
    Ok(out)
}
