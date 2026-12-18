//! MT10 (batch 5 spec §3.3): where scale input puts a note. The rules the
//! piano roll's pointer and keys use, in A Minor and in C Major Pentatonic
//! (two-note gaps); the gestures themselves are in
//! `views/piano_roll_input_tests.rs`.

use super::*;
use crate::scales::{Key, ALL, MINOR};

fn a_minor() -> Key {
    Key::new(9, &ALL[MINOR])
}

fn c_pentatonic() -> Key {
    assert_eq!(ALL[9].name, "Major Pentatonic");
    Key::new(0, &ALL[9])
}

fn pulse() -> RowKind {
    RowKind::for_lane(0)
}

fn row(p: u8) -> u32 {
    pulse().row_of(p)
}

fn n(id: u32, start: u32, pitch: u8) -> Note {
    Note::new(id, start, PPQ / 2, pitch)
}

#[test]
fn a_note_drawn_on_a_dimmed_row_lands_on_the_nearer_scale_row_the_lower_on_a_tie() {
    let k = pulse();
    let at = |key, p| k.pitch_of(scale_row(k, key, row(p)));
    // A Minor: in the scale stays; G#4 is a tie (G4, A4): G4; A#4 a tie: A4.
    assert_eq!(at(a_minor(), 69), 69);
    assert_eq!(at(a_minor(), 68), 67);
    assert_eq!(at(a_minor(), 70), 69);
    // C Major Pentatonic: F4 is nearer E4, F#4 nearer G4; A#4 nearer A4, B4 nearer C5.
    assert_eq!(at(c_pentatonic(), 65), 64);
    assert_eq!(at(c_pentatonic(), 66), 67);
    assert_eq!(at(c_pentatonic(), 70), 69);
    assert_eq!(at(c_pentatonic(), 71), 72);
    // Only playable rows: below the pulse's lowest playable row nothing is
    // offered, so the nearest playable scale row is above.
    let RowKind::Piano { play_lo, play_hi, .. } = k else { unreachable!() };
    for key in [a_minor(), c_pentatonic()] {
        for r in 0..k.rows() {
            let to = scale_row(k, key, r);
            if k.playable_row(r) {
                assert!(k.playable_row(to) && crate::scales::contains(key, k.pitch_of(to)), "{} row {r}", key.name());
                assert!((to as i32 - r as i32).abs() <= 2, "{}: never more than two rows away", key.name());
            }
        }
        assert!(k.pitch_of(scale_row(k, key, row(play_lo))) >= play_lo);
        assert!(k.pitch_of(scale_row(k, key, row(play_hi))) <= play_hi);
    }
    // Drum and sample rows aren't notes: they never move.
    for kind in [RowKind::Noise, RowKind::Dpcm] {
        for r in 0..kind.rows() {
            assert_eq!(scale_row(kind, a_minor(), r), r);
        }
    }
}

#[test]
fn a_drag_counts_scale_rows_to_the_one_nearest_the_pointer() {
    let k = a_minor();
    // A4 pointed at D5: B C D, three steps; at C#5 (nearest C5): two.
    assert_eq!(scale_steps_to(k, 69, 74), 3);
    assert_eq!(scale_steps_to(k, 69, 73), 2);
    assert_eq!(scale_steps_to(k, 69, 69), 0);
    assert_eq!(scale_steps_to(k, 69, 70), 0, "A#3 is nearest A3 (a tie)");
    assert_eq!(scale_steps_to(k, 69, 64), -3);
    // From outside the scale: pointed at itself it stays; nearby goes to the
    // nearest scale row, one step.
    assert_eq!(scale_steps_to(k, 68, 68), 0);
    assert_eq!(scale_steps_to(k, 68, 69), 1);
    assert_eq!(scale_steps_to(k, 68, 67), -1);
    let p = c_pentatonic();
    // A4 pointed at E5: C D E; at F5 (nearest E5): the same.
    assert_eq!(scale_steps_to(p, 69, 76), 3);
    assert_eq!(scale_steps_to(p, 69, 77), 3);
    assert_eq!(scale_steps_to(p, 69, 57), -5);
}

#[test]
fn arrows_move_one_scale_step_and_a_note_outside_to_the_next_scale_note() {
    let kind = pulse();
    for (key, out, up, down) in [(a_minor(), 68, 69, 67), (c_pentatonic(), 65, 67, 64)] {
        let mut v = vec![n(1, 0, 69), n(2, PPQ, out), n(3, 2 * PPQ, 64)];
        let mut next = 4;
        assert_eq!(transpose_in_scale(&mut v, &[2], 1, kind, key, &mut next), 1);
        assert_eq!(v[1].pitch, up, "{}: ↑ from outside", key.name());
        v[1].pitch = out;
        assert_eq!(transpose_in_scale(&mut v, &[2], -1, kind, key, &mut next), -1);
        assert_eq!(v[1].pitch, down, "{}: ↓ from outside", key.name());
        // Several notes: each one scale step (intervals in scale steps kept).
        let mut v = vec![n(1, 0, 69), n(2, PPQ, 64)];
        transpose_in_scale(&mut v, &[1, 2], 1, kind, key, &mut next);
        assert_eq!((v[0].pitch, v[1].pitch), (crate::scales::step(key, 69, 1).unwrap(), crate::scales::step(key, 64, 1).unwrap()));
        // The octave keys stay 12 rows (as before), in or out of the scale.
        let mut v = vec![n(1, 0, out)];
        transpose(&mut v, &[1], kind.octave_rows(), kind, &mut next);
        assert_eq!(v[0].pitch, out + 12);
    }
}

#[test]
fn scale_steps_stop_at_the_playable_rows_for_the_whole_selection() {
    let kind = pulse();
    let RowKind::Piano { play_hi, .. } = kind else { unreachable!() };
    let k = a_minor();
    let top = crate::scales::nearest(k, play_hi);
    let top = if top > play_hi { crate::scales::step(k, top, -1).unwrap() } else { top };
    // The top scale note can't go up; nor can a selection holding it.
    let mut v = vec![n(1, 0, top), n(2, PPQ, 60)];
    let mut next = 3;
    assert_eq!(transpose_in_scale(&mut v, &[1, 2], 1, kind, k, &mut next), 0);
    assert_eq!((v[0].pitch, v[1].pitch), (top, 60));
    // A drag of five steps with that note shrinks to what fits.
    let below = crate::scales::step(k, top, -2).unwrap();
    assert_eq!(scale_shift(&[below, 60], 5, kind, k), 2);
    // A note already outside the rows: nothing moves (as `transpose`).
    assert_eq!(scale_shift(&[play_hi + 1], -1, kind, k), 0);
}

#[test]
fn drum_rows_go_through_the_row_transpose() {
    for kind in [RowKind::Noise, RowKind::Dpcm] {
        let mut a = vec![n(1, 0, kind.pitch_of(2))];
        let mut b = a.clone();
        let (mut na, mut nb) = (2, 2);
        assert_eq!(transpose_in_scale(&mut a, &[1], 1, kind, a_minor(), &mut na), transpose(&mut b, &[1], 1, kind, &mut nb));
        assert_eq!(a, b);
    }
}
