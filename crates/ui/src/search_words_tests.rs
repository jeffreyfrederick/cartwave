//! Browser search finds a clip, a sample, a band or one of your presets by
//! its name and what it is, not by the words of its help line (MS8; MS4's
//! finding: "load" or "drag" matched every clip and sample). Presets keep
//! their own words (name, tags, description, voice).

use vizia::backend::BackendContext;
use vizia::prelude::*;

use crate::bank::{self, Item};
use crate::views::browser::item_matches;
use crate::AppState;

fn words(q: &str) -> Vec<String> {
    q.split_whitespace().map(|w| w.to_lowercase()).collect()
}

const CHILD: &str = "CARTWAVE_TEST_SEARCH_WORDS_CHILD";

/// Runs `test` in a process of its own with a temporary data folder: the
/// whole app is built, and it never touches the user's real folder.
fn in_child(test: &str) {
    let dir = std::env::temp_dir().join(format!("cartwave-{}-{}", test.replace("::", "-"), std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env("CARTWAVE_DATA_DIR", &dir)
        .env(CHILD, "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success() && text.contains("1 passed"), "{text}");
}

#[test]
fn clips_samples_and_bands_match_their_name_and_kind_only() {
    in_child("search_words_tests::match_in_its_own_process");
}

#[test]
fn match_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let mut cx = BackendContext::new(crate::headless::app());
    let s = cx.context().data::<AppState>().s;
    let items: Vec<Item> = (0..bank::PHRASES.len())
        .map(Item::Clip)
        .chain((0..chip::samples::BUILTIN_COUNT).map(Item::Sample))
        .chain((0..chip::presets::LAYOUTS.len()).map(Item::Band))
        .collect();
    assert!(items.len() > 4);
    for it in items {
        // Help-line words: never a match.
        for q in ["load", "drag", "double-click", "onto", "click to hear"] {
            assert!(!item_matches(&s, it, &words(q)), "{it:?} matched '{q}' (its help line)");
        }
        let kind = match it {
            Item::Clip(_) => "clip",
            Item::Sample(_) => "sample",
            _ => "band",
        };
        assert!(item_matches(&s, it, &words(kind)), "{it:?}: its kind '{kind}'");
    }
    // By name.
    let kick = chip::samples::NAMES.iter().position(|n| *n == "Kick").unwrap();
    assert!(item_matches(&s, Item::Sample(kick), &words("kick")));
    assert!(item_matches(&s, Item::Sample(kick), &words("kick sample")));
    let p = &bank::PHRASES[0];
    assert!(item_matches(&s, Item::Clip(0), &words(&p.name.to_lowercase())));
    assert!(item_matches(&s, Item::Clip(0), &words("midi clip")));
    let l = &chip::presets::LAYOUTS[0];
    assert!(item_matches(&s, Item::Band(0), &words(&l.name.to_lowercase())));
}
