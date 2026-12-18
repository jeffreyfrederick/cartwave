//! TS2 (d-2026-12-13-5): Show me ▸ Details… counts what sounds different on
//! the NES as the banner and the fix list do. The checker marks each note a
//! chord adds, so a three-note chord on one part was "2 things" in Details while
//! the banner and the fix list (one row per part and kind of problem) said
//! "1 thing". A chord is one thing to fix; Details now says so too, and its
//! rows still list each marked note.

use ui::checker::adapter::check_project;
use ui::checker::Severity;
use ui::fixes;
use ui::nes_marks;
use ui::notes::Note;
use ui::parts::Side;
use ui::state::{Arrangement, Target, TICKS_PER_BAR};
use ui::views::report;

const T: Target = Target::FamicomVrc6;
const MELODY: usize = 0;

fn note(id: u32, start: u32, len: u32, pitch: u8) -> Note {
    Note { id, start, len, pitch, volume: None, fx: Default::default() }
}

/// A chord of `pitches` on lane `lane` in bar 1, and a second chord a bar
/// later when `twice`.
fn chords(a: &mut Arrangement, lane: usize, pitches: &[u8], twice: bool) {
    let id = a.add_clip(lane, 0, 2 * TICKS_PER_BAR);
    let c = a.clip_mut(id).unwrap();
    let mut n = 1;
    for bar in 0..if twice { 2 } else { 1 } {
        for &p in pitches {
            c.notes.push(note(n, bar * TICKS_PER_BAR, 960, p));
            n += 1;
        }
    }
    c.next_note_id = n;
}

/// The banner's number, the fix list's and Details' head, for `a`.
fn counts(a: &Arrangement) -> (usize, usize, usize, String) {
    let c = check_project(a, T, 0.0, false);
    let marks = c.report.findings.iter().filter(|f| f.severity == Severity::Mark).count();
    let banner = nes_marks::of(a, &c, T, Side::Nes).rows;
    let fix_list = fixes::rows(a, &c).len();
    (marks, banner, fix_list, report::head(report::things(a, &c)))
}

#[test]
fn a_chord_is_one_thing_in_details_as_in_the_banner() {
    let mut a = Arrangement::empty();
    chords(&mut a, MELODY, &[60, 64, 67], false);
    let (marks, banner, fix_list, head) = counts(&a);
    assert_eq!(marks, 2, "the checker marks the two notes the chord adds (the old Details count)");
    assert_eq!((banner, fix_list), (1, 1), "the banner and the fix list: one thing");
    assert_eq!(head, "DETAILS · 1 thing sounds different on the NES");
    assert_eq!(nes_marks::banner_count(banner), "1 thing sounds different from Studio.");
}

#[test]
fn details_counts_what_the_banner_counts_with_more_marks_than_rows() {
    let mut a = Arrangement::empty();
    chords(&mut a, MELODY, &[60, 64, 67], true);
    let (marks, banner, fix_list, head) = counts(&a);
    assert!(marks > banner, "more marks than things: {marks} marks, banner {banner}");
    assert_eq!(banner, fix_list);
    assert_eq!(head, report::head(banner));
}

#[test]
fn nothing_marked_says_nothing_sounds_different() {
    let a = Arrangement::empty();
    let (marks, banner, _, head) = counts(&a);
    assert_eq!((marks, banner), (0, 0));
    assert_eq!(head, "DETAILS · nothing sounds different: the NES plays what you hear");
}

#[test]
fn the_head_reads_one_and_many() {
    assert_eq!(report::head(1), "DETAILS · 1 thing sounds different on the NES");
    assert_eq!(report::head(2), "DETAILS · 2 things sound different on the NES");
}
