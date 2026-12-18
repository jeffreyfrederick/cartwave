//! MT4: the marker lane's model and words: moving a change, the time
//! commands moving markers (spec §2.5), short bars and their words (§2.2,
//! §4), the hit tests.

use super::*;
use crate::state::meter::{Change, MeterMap, Sig};
use crate::state::{Viewport, MAX_SONG_TICKS, TICKS_PER_BAR};

const BAR: u32 = TICKS_PER_BAR;
const BEAT: u32 = TICKS_PER_BAR / 4;

fn sig(n: u8, d: u8) -> Sig {
    Sig::new(n, d).unwrap()
}

fn map(ch: &[(u32, Sig)]) -> MeterMap {
    MeterMap::new(Sig::FOUR_FOUR, ch.iter().map(|&(tick, sig)| Change { tick, sig }).collect())
}

fn ticks(m: &MeterMap) -> Vec<(u32, Sig)> {
    m.changes().iter().map(|c| (c.tick, c.sig)).collect()
}

#[test]
fn a_change_moves_and_replaces_one_where_it_lands() {
    let mut m = map(&[(4 * BAR, sig(3, 4)), (8 * BAR, sig(7, 8))]);
    assert!(m.move_change(4 * BAR, 5 * BAR));
    assert_eq!(ticks(&m), vec![(5 * BAR, sig(3, 4)), (8 * BAR, sig(7, 8))]);
    // Dropped on the other: it replaces it (spec §2.1).
    assert!(m.move_change(5 * BAR, 8 * BAR));
    assert_eq!(ticks(&m), vec![(8 * BAR, sig(3, 4))]);
    // Never onto tick 0 (the song's own), past the song's end, or from a
    // tick with no change.
    assert!(!m.move_change(8 * BAR, 0));
    assert!(!m.move_change(8 * BAR, MAX_SONG_TICKS + 1));
    assert!(!m.move_change(7, BAR));
    assert_eq!(ticks(&m), vec![(8 * BAR, sig(3, 4))]);
}

#[test]
fn a_change_past_the_songs_end_is_never_kept() {
    // MT1 review M2: the file reader refuses such a change, so the map
    // never holds one (a save would not reopen).
    let mut m = map(&[(MAX_SONG_TICKS + 1, sig(3, 4))]);
    assert!(m.changes().is_empty());
    m.insert(Change { tick: MAX_SONG_TICKS, sig: sig(3, 4) });
    assert_eq!(m.changes().len(), 1, "at the end itself it is kept, as the reader keeps it");
    m.insert_time(BAR, BAR);
    assert!(m.changes().is_empty(), "pushed past the end, it is dropped");
}

#[test]
fn insert_time_moves_markers_at_and_after_it() {
    let mut m = map(&[(2 * BAR, sig(3, 4)), (6 * BAR, sig(7, 8))]);
    m.insert_time(2 * BAR, 2 * BEAT);
    assert_eq!(ticks(&m), vec![(2 * BAR + 2 * BEAT, sig(3, 4)), (6 * BAR + 2 * BEAT, sig(7, 8))]);
    m.insert_time(4 * BAR, BAR);
    assert_eq!(ticks(&m), vec![(2 * BAR + 2 * BEAT, sig(3, 4)), (7 * BAR + 2 * BEAT, sig(7, 8))]);
}

#[test]
fn delete_time_deletes_markers_inside_and_moves_later_ones() {
    let mut m = map(&[(2 * BAR, sig(3, 4)), (3 * BAR, sig(5, 4)), (6 * BAR, sig(7, 8))]);
    m.delete_time(2 * BAR, 4 * BAR);
    assert_eq!(ticks(&m), vec![(4 * BAR, sig(7, 8))], "the two inside are gone, the later one moved 2 bars earlier");
    // One that lands on tick 0 becomes the song's signature.
    let mut m = map(&[(BAR, sig(3, 4))]);
    m.delete_time(0, BAR);
    assert!(m.changes().is_empty());
    assert_eq!(m.song(), sig(3, 4));
}

#[test]
fn duplicate_time_copies_markers_and_keeps_both_seams() {
    // 4/4, 3/4 from bar 3: duplicate bars 2-3 (one 4/4 bar, one 3/4 bar).
    let three = 2 * BAR;
    let mut m = map(&[(three, sig(3, 4))]);
    let (start, end) = (BAR, three + 3 * BEAT);
    m.duplicate_time(start, end);
    let len = end - start;
    // The copy starts in 4/4 (as the original span did), has its own 3/4
    // change, and what followed keeps its 3/4.
    assert_eq!(m.sig_at(end as i64), sig(4, 4));
    assert_eq!(m.sig_at((three + len) as i64), sig(3, 4));
    assert_eq!(m.sig_at((end + len) as i64), sig(3, 4));
    assert_eq!(m.sig_at(three as i64), sig(3, 4));
    // A span with no change in a plain song adds none.
    let mut m = MeterMap::default();
    m.duplicate_time(0, 2 * BAR);
    assert!(m.changes().is_empty());
}

#[test]
fn a_short_bar_in_words() {
    // A 3/4 change at 4.3.1 in 4/4: bar 4 is two beats long (spec §2.2).
    let m = map(&[(3 * BAR + 2 * BEAT, sig(3, 4))]);
    let short = m.short_bars();
    assert_eq!(short.len(), 1);
    let b = short[0];
    assert_eq!((b.number, b.len), (4, 2 * BEAT));
    assert_eq!(short_words(&b), "Short bar: 2 of 4 beats. The next meter starts before this bar is full.");
    assert_eq!(complete_label(&b), "Complete the Short Bar (adds 2 beats at its start)");
    assert_eq!(remove_label(&b), "Remove the Short Bar's Time (2 beats)");
    // Bar 5 starts at the change.
    assert_eq!(m.bar_start(5), (3 * BAR + 2 * BEAT) as i64);
    // One beat, and a part of one.
    let m = map(&[(3 * BAR + 3 * BEAT, sig(3, 4))]);
    let b = m.short_bars()[0];
    assert_eq!(complete_label(&b), "Complete the Short Bar (adds 1 beat at its start)");
    // The owner's example (d-2026-12-10-61): a 3/4 bar cut after 2 beats.
    let m = MeterMap::new(sig(3, 4), vec![Change { tick: 3 * 3 * BEAT + 2 * BEAT, sig: sig(4, 4) }]);
    assert_eq!(short_words(&m.short_bars()[0]), "Short bar: 2 of 3 beats. The next meter starts before this bar is full.");
    let m = map(&[(3 * BAR + BEAT + BEAT / 2, sig(3, 4))]);
    let b = m.short_bars()[0];
    assert_eq!(remove_label(&b), "Remove the Short Bar's Time (1.5 beats)");
}

#[test]
fn the_two_fixes_leave_whole_bars() {
    let at = 3 * BAR + 2 * BEAT;
    // Complete: the missing two beats inserted at the bar's start.
    let mut m = map(&[(at, sig(3, 4))]);
    let b = m.short_bars()[0];
    m.insert_time(b.start as u32, b.sig.bar_ticks() - b.len);
    assert!(m.short_bars().is_empty());
    assert_eq!(ticks(&m), vec![(4 * BAR, sig(3, 4))]);
    // Remove: its two beats deleted.
    let mut m = map(&[(at, sig(3, 4))]);
    let b = m.short_bars()[0];
    m.delete_time(b.start as u32, b.end() as u32);
    assert!(m.short_bars().is_empty());
    assert_eq!(ticks(&m), vec![(3 * BAR, sig(3, 4))]);
}

#[test]
fn hits_find_markers_and_short_bars() {
    let view = Viewport { px_per_tick: 92.0 / BAR as f64, scroll_ticks: 0.0 };
    let m = map(&[(4 * BAR, sig(3, 4))]);
    let x5 = view.tick_to_x((4 * BAR) as f64) as f32;
    assert_eq!(marker_at(&view, &m, x5 + 10.0).map(|c| c.tick), Some(4 * BAR), "its chip");
    assert_eq!(marker_at(&view, &m, x5 - 2.0).map(|c| c.tick), Some(4 * BAR), "just left of its line");
    assert_eq!(marker_at(&view, &m, 2.0).map(|c| c.tick), Some(0), "the song's own");
    assert_eq!(marker_at(&view, &m, x5 - 40.0), None);
    let m = map(&[(3 * BAR + 2 * BEAT, sig(3, 4))]);
    let x = view.tick_to_x((3 * BAR + BEAT) as f64) as f32;
    assert_eq!(short_bar_at(&view, &m, x).map(|b| b.number), Some(4));
    assert_eq!(short_bar_at(&view, &m, view.tick_to_x(BAR as f64) as f32 + 1.0), None);
}

#[test]
fn marker_help_names_the_keys() {
    let m = map(&[(4 * BAR, sig(3, 4))]);
    let h = marker_help(&m, Change { tick: 4 * BAR, sig: sig(3, 4) });
    assert!(h.starts_with("Time signature 3/4 from bar 5: drag"), "{h}");
    let h = marker_help(&m, Change { tick: 0, sig: Sig::FOUR_FOUR });
    assert!(h.contains("can't be moved or deleted"), "{h}");
}

#[test]
fn undo_keeps_the_selected_marker() {
    // A move undone: the same marker (by its place) is selected where it is now.
    let before = map(&[(4 * BAR, sig(3, 4)), (8 * BAR, sig(7, 8))]);
    let after = map(&[(5 * BAR, sig(3, 4)), (8 * BAR, sig(7, 8))]);
    assert_eq!(keep_selection(&after, &before, Some(5 * BAR)), Some(4 * BAR));
    assert_eq!(keep_selection(&after, &before, Some(0)), Some(0));
    // A delete undone: the count differs; a tick still there stays.
    let fewer = map(&[(8 * BAR, sig(7, 8))]);
    assert_eq!(keep_selection(&before, &fewer, Some(8 * BAR)), Some(8 * BAR));
    assert_eq!(keep_selection(&before, &fewer, Some(4 * BAR)), None);
    assert_eq!(keep_selection(&before, &after, None), None);
}
