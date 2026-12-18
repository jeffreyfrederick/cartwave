//! BS2 (review of BS1): the notes say "kept" only when true, a fallback
//! nobody picked never replaces the saved size, a late refusal changes
//! nothing.

use super::{refused_note, saves};
use engine::BufferRefused;

fn r(asked: Option<u32>, used: Option<u32>, frames: Option<u32>, picked: bool, stale: bool) -> BufferRefused {
    BufferRefused { asked, used, frames, reason: String::new(), picked, device_name: None, sample_rate: 48_000, stale }
}

#[test]
fn only_a_current_pick_that_kept_the_old_size_is_saved() {
    assert!(saves(&r(Some(64), Some(256), Some(256), true, false)));
    // A late refusal: a newer pick stands.
    assert!(!saves(&r(Some(64), Some(256), Some(256), true, true)));
    // At start, a device loss or a reroute: the saved size stays.
    assert!(!saves(&r(Some(64), None, Some(1024), false, false)));
    assert!(!saves(&r(Some(64), Some(128), Some(128), false, false)));
}

#[test]
fn a_fallback_nobody_picked_names_the_saved_size_as_theirs() {
    assert_eq!(refused_note(&r(Some(64), Some(128), Some(128), false, false)), "Buffer size: using 128 frames (your 64 was refused by this device).");
    assert_eq!(refused_note(&r(Some(64), None, Some(1024), false, false)), "Buffer size: using the device default, 1024 frames (your 64 was refused by this device).");
    let mut why = r(Some(64), None, None, false, false);
    why.reason = "it opened at 64 frames but never asked for sound".into();
    assert_eq!(refused_note(&why), "Buffer size: using the device default (your 64 was refused by this device): it opened at 64 frames but never asked for sound.");
}

#[test]
fn a_late_refusal_says_only_the_refusal() {
    let n = refused_note(&r(Some(64), Some(256), Some(256), true, true));
    assert_eq!(n, "Buffer size: the device refused 64 frames.");
    assert!(!n.contains("kept") && !n.contains("remembered"));
}

#[test]
fn no_note_says_remembered() {
    for (picked, stale) in [(true, false), (true, true), (false, false)] {
        assert!(!refused_note(&r(Some(64), Some(256), Some(256), picked, stale)).contains("remembered"));
    }
}
