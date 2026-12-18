//! THIRD_PARTY_NOTICES.md keeps up with what ships (RL1): its crate list
//! (written by tools/notices/cargo_deps.py) names every third-party package in
//! Cargo.lock at its locked version, once, and every bundled font is listed.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    let p = root().join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// Cargo.lock's packages that come from a registry or git (the workspace's own crates have no `source`).
fn locked() -> BTreeSet<(String, String)> {
    let lock = read("Cargo.lock");
    let mut out = BTreeSet::new();
    for block in lock.split("[[package]]").skip(1) {
        let field = |k: &str| {
            block.lines().find_map(|l| l.strip_prefix(&format!("{k} = \"")).map(|v| v.trim_end_matches('"').to_string()))
        };
        if field("source").is_some() {
            out.insert((field("name").expect("name"), field("version").expect("version")));
        }
    }
    out
}

#[test]
fn the_crate_list_matches_cargo_lock() {
    let text = read("THIRD_PARTY_NOTICES.md");
    let section = text
        .split("<!-- cargo-deps:begin")
        .nth(1)
        .and_then(|s| s.split("<!-- cargo-deps:end -->").next())
        .expect("the cargo-deps section");
    let mut listed = Vec::new();
    for l in section.lines() {
        let cells: Vec<&str> = l.split('|').map(str::trim).collect();
        if cells.len() == 7 && cells[1] != "Crate" && !cells[1].starts_with("---") {
            assert!(!cells[3].is_empty() && cells[3] != "none declared", "{} has no license", cells[1]);
            listed.push((cells[1].to_string(), cells[2].to_string()));
        }
    }
    let others = section.lines().rev().find(|l| !l.trim().is_empty()).expect("the other-platforms line");
    if others.trim() != "none." {
        for item in others.trim().trim_end_matches('.').split(", ") {
            let (name, version) = item.rsplit_once(' ').unwrap_or_else(|| panic!("not 'name version': {item}"));
            listed.push((name.to_string(), version.to_string()));
        }
    }
    let set: BTreeSet<_> = listed.iter().cloned().collect();
    assert_eq!(set.len(), listed.len(), "a crate is listed twice");
    let lock = locked();
    let missing: Vec<_> = lock.difference(&set).collect();
    let stale: Vec<_> = set.difference(&lock).collect();
    assert!(
        missing.is_empty() && stale.is_empty(),
        "THIRD_PARTY_NOTICES.md is out of date (run python3 tools/notices/cargo_deps.py): missing {missing:?}, stale {stale:?}"
    );
}

#[test]
fn every_bundled_font_is_listed() {
    let text = read("THIRD_PARTY_NOTICES.md");
    for e in std::fs::read_dir(root().join("assets/fonts")).expect("assets/fonts") {
        let name = e.expect("entry").file_name().to_string_lossy().to_string();
        if let Some(stem) = name.strip_suffix(".ttf") {
            let (family, _) = stem.split_once('-').expect("Family-Style.ttf");
            let family = if family == "JetBrainsMono" { "JetBrains Mono" } else { family };
            assert!(text.contains(&format!("| {family} (")), "{name}: its family isn't in THIRD_PARTY_NOTICES.md");
        } else if name.ends_with("-OFL.txt") {
            assert!(text.contains(&format!("`assets/fonts/{name}`")), "{name} isn't named");
        }
    }
}
