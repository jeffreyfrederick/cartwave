//! The README and the changelog hold for the release (owner, 1.0): American
//! spelling, every relative link and picture present, every in-page link on a
//! heading, and every shortcut the README names is the app's own key for what
//! it says.

use std::path::{Path, PathBuf};
use ui::shortcuts::{self, Action, Chord};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

const DOCS: [&str; 2] = ["README.md", "CHANGELOG.md"];

/// Common British forms and their American spelling. Stems, matched
/// case-blind anywhere in a word ("notaris" catches notarised, notarisation).
const BRITISH: &[(&str, &str)] = &[
    ("notaris", "notariz"),
    ("recognis", "recogniz"),
    ("organis", "organiz"),
    ("realis", "realiz"),
    ("customis", "customiz"),
    ("optimis", "optimiz"),
    ("initialis", "initializ"),
    ("normalis", "normaliz"),
    ("prioritis", "prioritiz"),
    ("minimis", "minimiz"),
    ("maximis", "maximiz"),
    ("serialis", "serializ"),
    ("visualis", "visualiz"),
    ("authoris", "authoriz"),
    ("apologis", "apologiz"),
    ("colour", "color"),
    ("behaviour", "behavior"),
    ("favour", "favor"),
    ("honour", "honor"),
    ("flavour", "flavor"),
    ("neighbour", "neighbor"),
    ("harbour", "harbor"),
    ("centre", "center"),
    ("metre", "meter"),
    ("licence", "license"),
    ("defence", "defense"),
    ("offence", "offense"),
    ("catalogue", "catalog"),
    ("analogue", "analog"),
    ("programme", "program"),
    ("analysed", "analyzed"),
    ("analyser", "analyzer"),
    ("travell", "travel"),
    ("cancell", "cancel"),
    ("labell", "label"),
    ("modell", "model"),
    ("signall", "signal"),
    ("grey", "gray"),
    ("judgement", "judgment"),
    ("artefact", "artifact"),
    ("whilst", "while"),
    ("amongst", "among"),
];

#[test]
fn the_readme_and_changelog_use_american_spelling() {
    let mut found = Vec::new();
    for doc in DOCS {
        for (n, line) in read(doc).lines().enumerate() {
            for word in line.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
                let w = word.to_lowercase();
                for (gb, us) in BRITISH {
                    if w.contains(gb) {
                        found.push(format!("{doc}:{}: {word} (American: {us}…)", n + 1));
                    }
                }
            }
        }
    }
    assert!(found.is_empty(), "British spellings:\n{}", found.join("\n"));
}

#[test]
fn the_spelling_check_catches_british_forms() {
    for (gb, us) in BRITISH {
        assert_ne!(gb, us);
    }
    let caught = |w: &str| BRITISH.iter().any(|(gb, _)| w.to_lowercase().contains(gb));
    for w in ["notarised", "Notarisation", "recognise", "colour", "behaviour", "licence", "grey"] {
        assert!(caught(w), "{w}");
    }
    for w in ["notarized", "recognize", "color", "behavior", "license", "gray", "otherwise", "noise", "analysis", "parameter"] {
        assert!(!caught(w), "{w}");
    }
}

/// Every `[text](target)` and `![alt](target)` link target, with its line.
fn links(doc: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut in_code = false;
    for (n, line) in read(doc).lines().enumerate() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        let mut rest = line;
        while let Some(i) = rest.find("](") {
            let after = &rest[i + 2..];
            let Some(end) = after.find(')') else { break };
            out.push((n + 1, after[..end].trim().to_string()));
            rest = &after[end..];
        }
        let mut rest = line;
        while let Some(i) = rest.find("src=\"") {
            let after = &rest[i + 5..];
            let Some(end) = after.find('"') else { break };
            out.push((n + 1, after[..end].to_string()));
            rest = &after[end..];
        }
    }
    out
}

/// GitHub's anchor for a heading: lower case, punctuation dropped, spaces to hyphens.
fn anchor(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

fn anchors(doc: &str) -> Vec<String> {
    read(doc).lines().filter(|l| l.starts_with('#')).map(|l| anchor(l.trim_start_matches('#'))).collect()
}

#[test]
fn every_relative_link_and_picture_exists() {
    let mut checked = 0;
    let mut missing = Vec::new();
    for doc in DOCS {
        let base = root().join(doc).parent().unwrap().to_path_buf();
        for (line, target) in links(doc) {
            if target.starts_with("http://") || target.starts_with("https://") || target.starts_with("mailto:") {
                continue;
            }
            let (path, frag) = target.split_once('#').map_or((target.as_str(), None), |(p, f)| (p, Some(f)));
            if !path.is_empty() && !base.join(path).exists() {
                missing.push(format!("{doc}:{line}: {path}"));
            }
            if let Some(f) = frag {
                let in_doc = if path.is_empty() { doc } else { path };
                if in_doc.ends_with(".md") && !anchors(in_doc).iter().any(|a| a == f) {
                    missing.push(format!("{doc}:{line}: #{f} is no heading in {in_doc}"));
                }
            }
            checked += 1;
        }
    }
    assert!(missing.is_empty(), "broken links:\n{}", missing.join("\n"));
    assert!(checked >= 20, "the links were read: {checked}");
}

#[test]
fn the_readme_pictures_are_all_used() {
    let readme = read("README.md");
    for e in std::fs::read_dir(root().join("docs/screens/readme")).unwrap() {
        let name = e.unwrap().file_name().into_string().unwrap();
        assert!(readme.contains(&format!("(docs/screens/readme/{name})")), "README shows {name}");
    }
}

#[test]
fn the_anchor_rule_is_githubs() {
    assert_eq!(anchor(" macOS: why Cartwave isn't notarized by Apple (yet)"), "macos-why-cartwave-isnt-notarized-by-apple-yet");
    assert_eq!(anchor(" Hear it on the NES"), "hear-it-on-the-nes");
}

/// Each shortcut the README names, as it writes it on Linux and Windows, and
/// the action the README says it does.
const README_KEYS: &[(&str, Action)] = &[
    ("Space", Action::PlayStop),
    ("F9", Action::Record),
    ("M", Action::ComputerKeyboard),
    ("Tab", Action::ToggleMixer),
    ("Shift+Tab", Action::ToggleDetail),
    ("Ctrl+Alt+B", Action::ToggleBrowser),
    ("B", Action::DrawMode),
    ("Ctrl+L", Action::LoopSelection),
    ("Ctrl+Z", Action::Undo),
    ("Ctrl+Shift+R", Action::ExportAudio),
];

/// The README's key chords: backticked key names joined by `+` ("`Ctrl`+`L`"),
/// or one backticked key name. Lone modifier names ("`Cmd` stands for `Ctrl`")
/// are words, not shortcuts.
fn readme_chords() -> Vec<String> {
    const MODS: [&str; 5] = ["Ctrl", "Alt", "Shift", "Cmd", "Option"];
    let is_key = |t: &str| {
        MODS.contains(&t)
            || (t.len() == 1 && t.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()))
            || (t.starts_with('F') && t.len() <= 3 && t[1..].chars().all(|c| c.is_ascii_digit()) && t.len() > 1)
            || ["Space", "Tab", "Enter", "Esc", "Del", "Backspace", "Home", "End"].contains(&t)
    };
    let text = read("README.md");
    let mut out = Vec::new();
    let mut in_code = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        let parts: Vec<&str> = line.split('`').collect();
        let mut i = 1;
        while i < parts.len() {
            let mut chord = vec![parts[i]];
            while i + 2 < parts.len() && parts[i + 1] == "+" {
                i += 2;
                chord.push(parts[i]);
            }
            if chord.iter().all(|t| is_key(t)) && !(chord.len() == 1 && MODS.contains(&chord[0])) {
                out.push(chord.join("+"));
            }
            i += 2;
        }
    }
    out
}

fn same(a: &Chord, b: &Chord) -> bool {
    a.code == b.code && a.cmd == b.cmd && a.shift == b.shift && a.alt == b.alt
}

#[test]
fn every_shortcut_the_readme_names_is_the_apps_own() {
    let named = readme_chords();
    assert!(named.len() >= 10, "the README's keys were read: {named:?}");
    for chord in &named {
        assert!(README_KEYS.iter().any(|(k, _)| k == chord), "the README names `{chord}`: add it to README_KEYS with its action");
    }
    for (keys, action) in README_KEYS {
        assert!(named.contains(&keys.to_string()), "README_KEYS lists {keys}, which the README no longer names");
        let s = shortcuts::get(*action);
        let win: Vec<String> = s.win.iter().map(|c| shortcuts::chord_text(c, false)).collect();
        assert!(win.contains(&keys.to_string()), "{action:?} ({}) is {win:?} on Linux and Windows, the README says {keys}", s.name);
        // "On macOS, Cmd stands for Ctrl and Option for Alt": the Mac key is the same chord.
        let w = s.win.iter().find(|c| shortcuts::chord_text(c, false) == *keys).unwrap();
        assert!(s.mac.iter().any(|m| same(m, w)), "{action:?} on macOS is not {keys} with Cmd for Ctrl and Option for Alt");
        assert!(!s.dev && !s.system, "{action:?} is an ordinary key");
    }
}
