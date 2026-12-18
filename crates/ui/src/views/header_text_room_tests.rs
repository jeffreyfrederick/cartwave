//! WS1 (website shots, 1600 px window): the Night Drive song's preset names
//! ("Bright Lead", "String Pad", "Standard Kit  (kit)") and Main's device
//! ("Default Audio Device") ended in "…" though the header had room; the
//! mixer's Main strip cut "OUT · DEFAULT AUDIO DEVICE" mid-word. The badge
//! line now runs to 4 px before column A (it shares no line with the Arm
//! key), and the mixer's line ends on a whole word and "…".

use super::super::gfx::{self, Face};
use super::super::header_layout::{HeaderLayout, LINE2_END_GAP};
use super::{badge_rect, preset_span, PRESET_PX};

/// The header at 1600 px: the default (narrowest) width, 8 tracks.
fn night_drive() -> HeaderLayout {
    HeaderLayout::default().with_tracks(8)
}

#[test]
fn the_badge_line_runs_to_column_a_unless_mirrored() {
    for (right, by_clips) in [(false, false), (false, true), (true, false), (true, true)] {
        for w in [crate::file::HEADER_W_MIN, 452.0, crate::file::HEADER_W_MAX] {
            let l = HeaderLayout { w, right, by_clips, ..Default::default() }.with_tracks(64);
            let name_end = l.name_x() + l.name_w();
            if l.mirrored() {
                // The big number sits right after the name column there.
                assert_eq!(l.line2_right(), name_end, "{right} {by_clips} {w}");
            } else {
                assert_eq!(l.line2_right(), l.col_a() - LINE2_END_GAP, "{right} {by_clips} {w}");
                assert!(l.line2_right() > name_end, "{right} {by_clips} {w}: more room than the name column");
            }
        }
    }
}

#[test]
fn night_drive_preset_names_show_whole_at_1600() {
    let l = night_drive();
    let f = gfx::font(Face::Medium, PRESET_PX);
    let songs = [
        ("Pulse 1", "Square Lead"),
        ("Pulse 2", "Pluck"),
        ("Triangle", "Punch Bass"),
        ("Noise", "Standard Kit  (kit)"),
        ("Samples", "Sample Kit"),
        ("Extra pulse 1", "Bright Lead"),
        ("Extra pulse 2", "String Pad"),
        ("Saw", "Brass"),
    ];
    for (badge, preset) in songs {
        let b = badge_rect(&l, &(badge, false, false), 0.0, 1.0);
        let (_, room) = preset_span(&l, b, 1.0);
        let fitted = gfx::fitted_width(preset, room, &f);
        assert_eq!(fitted, gfx::text_width(&f, preset), "{preset} after {badge}: {room} px room");
    }
}

#[test]
fn mains_default_device_shows_whole_at_1600() {
    let l = night_drive();
    let (dx, room) = super::super::main_track::device_span(&l, 1.0);
    let f = super::super::main_track::device_font(1.0);
    let name = "Default Audio Device";
    assert_eq!(gfx::fitted_width(name, room, &f), gfx::text_width(&f, name), "from x {dx}: {room} px room");
}

#[test]
fn the_mixer_main_line_ends_on_a_whole_word() {
    let (f, tr, room) = super::super::mixer::main_badge_font_room(1.0);
    let full = super::super::mixer::main_badge("Default audio device");
    let t = gfx::fit_tracked(&full, room, &f, tr);
    assert!(gfx::tracked_width(&t, &f, tr) <= room, "{t:?} fits {room} px");
    if t != full {
        let kept = t.strip_suffix('\u{2026}').expect("cut text ends in …");
        assert!(full[kept.len()..].starts_with(' '), "{t:?}: cut at a word's end");
        assert!(!kept.ends_with(' ') && !kept.ends_with('\u{B7}'), "{t:?}: no trailing space or dot");
    }
    // What fits stays as it is; one long word still ends in "…".
    assert_eq!(gfx::fit_tracked("USB", room, &f, tr), "USB");
    let long = gfx::fit_tracked("ABCDEFGHIJKLMNOPQRSTUVWXYZABCDEFGHIJ", room, &f, tr);
    assert!(long.ends_with('\u{2026}') && gfx::tracked_width(&long, &f, tr) <= room, "{long:?}");
}
