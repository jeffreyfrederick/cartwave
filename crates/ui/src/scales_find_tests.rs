//! MT13: `find`, the key that holds the most of some notes (batch 5 spec
//! §3.7, d-2026-12-10-64, -65): of those, the Major or Minor key with the
//! most time on its root (the last note breaks a tie); a mode only when its
//! root has at least twice the time of both the Major's and the Minor's
//! root. And `also`, the key that fits the same notes. A brute-force check
//! against a plain reading of the rule.

use super::*;

/// MIDI pitch of a note name in octave 4 (C4 = 60).
fn pitch(n: &str) -> u8 {
    60 + ROOTS.iter().position(|r| r.name == n).expect("a note name") as u8
}

/// Note names in octave 4, each one tick long, in time order.
fn notes(names: &[&str]) -> Vec<(u8, u32)> {
    names.iter().map(|n| (pitch(n), 1)).collect()
}

fn named(f: Option<Found>) -> (String, usize, usize) {
    let f = f.expect("found");
    (f.key.name(), f.held, f.of)
}

fn also(f: Option<Found>) -> Option<String> {
    f.expect("found").also.map(|k| k.name())
}

#[test]
fn no_notes_finds_nothing() {
    assert_eq!(find(&[]), None);
}

#[test]
fn the_white_keys_from_c_to_c_find_c_major_and_name_a_minor() {
    // Every mode holds all eight; C has the most time (two Cs, the last
    // counted twice).
    let f = find(&notes(&["C", "D", "E", "F", "G", "A", "B", "C"]));
    assert_eq!(named(f), ("C Major".into(), 8, 8));
    assert_eq!(also(f).as_deref(), Some("A Minor"), "Minor comes first of the keys with the same notes");
}

#[test]
fn the_specs_example_found_a_minor_c_major_fits_the_same_notes() {
    // The white keys with A most often: A Minor (the spec's "Found A
    // Minor"), and C Major holds the same notes (d-2026-12-10-64).
    let f = find(&notes(&["A", "A", "A", "B", "C", "D", "E", "F", "G"]));
    assert_eq!(named(f), ("A Minor".into(), 9, 9));
    assert_eq!(also(f).as_deref(), Some("C Major"));
}

#[test]
fn a_tune_centered_on_a_finds_a_minor() {
    // A C E D C B A: long As, starting and ending on A.
    let tune = [(pitch("A"), 4), (pitch("C"), 2), (pitch("E"), 2), (pitch("D"), 2), (pitch("C"), 2), (pitch("B"), 2), (pitch("A"), 8)];
    let f = find(&tune);
    assert_eq!(named(f), ("A Minor".into(), 7, 7));
    // C Major and G Major both hold A B C D E; C has more time on it.
    assert_eq!(also(f).as_deref(), Some("C Major"));
}

#[test]
fn long_as_with_quick_cs_find_a_minor_length_not_count() {
    // Four quick Cs (and ending on one) against two long As: by count C
    // would win; by time A does.
    let tune = [(pitch("A"), 8), (pitch("C"), 1), (pitch("C"), 1), (pitch("A"), 8), (pitch("C"), 1), (pitch("E"), 1), (pitch("C"), 1)];
    assert_eq!(named(find(&tune)), ("A Minor".into(), 7, 7));
    // The same with every note one tick: C has more time, so C Major.
    let even: Vec<(u8, u32)> = tune.iter().map(|&(p, _)| (p, 1)).collect();
    assert_eq!(named(find(&even)).0, "C Major");
}

#[test]
fn the_last_note_breaks_a_tie_between_major_and_minor() {
    // A C E G once each: ending on A, A Minor; ending on C, C Major.
    assert_eq!(named(find(&notes(&["C", "E", "G", "A"]))).0, "A Minor");
    assert_eq!(named(find(&notes(&["A", "E", "G", "C"]))).0, "C Major");
}

#[test]
fn a_c_to_b_run_of_equal_notes_is_c_major() {
    // d-2026-12-10-65: the last note (B) is no Major's or Minor's root
    // here, so the tie goes to Major; B Locrian has no more time on B.
    let f = find(&notes(&["C", "D", "E", "F", "G", "A", "B"]));
    assert_eq!(named(f), ("C Major".into(), 7, 7));
    assert_eq!(also(f).as_deref(), Some("A Minor"));
}

/// A tune sitting on D among the white keys: D for `d` ticks, each other
/// white key for one, ending on D.
fn on_d(d: u32) -> Vec<(u8, u32)> {
    let mut v = vec![(pitch("D"), d)];
    v.extend(["E", "F", "G", "A", "B", "C"].iter().map(|n| (pitch(n), 1)));
    v.push((pitch("D"), d));
    v
}

#[test]
fn a_tune_sitting_on_d_with_the_white_notes_is_d_dorian() {
    let f = find(&on_d(8));
    assert_eq!(named(f), ("D Dorian".into(), 8, 8));
    // The message names the Major or Minor with the same notes.
    assert_eq!(also(f).as_deref(), Some("C Major"));
}

#[test]
fn a_mode_needs_twice_the_time_of_both_the_major_and_the_minor_root() {
    assert_eq!(MODE_FACTOR, 2);
    // C and A one tick each: D needs 2 ticks in all, so one D of 1 tick
    // (plus the closing D of 1) is exactly twice: D Dorian.
    assert_eq!(named(find(&on_d(1))).0, "D Dorian");
    // A longer A (3 ticks): D needs 6; 2 × 2 = 4 isn't enough, so the Minor.
    let mut t = on_d(2);
    t[4].1 = 3;
    assert_eq!(t[4].0, pitch("A"));
    assert_eq!(named(find(&t)).0, "A Minor");
    // 2 × 3 = 6: exactly twice the A's 3, more than twice C's 1: Dorian.
    let mut t = on_d(3);
    t[4].1 = 3;
    assert_eq!(named(find(&t)).0, "D Dorian");
    // Without the closing D, one D of 1 tick: under twice: C Major (the
    // last note, C, breaks the C / A tie).
    let mut t = on_d(1);
    t.pop();
    assert_eq!(named(find(&t)).0, "C Major");
}

#[test]
fn on_one_root_major_then_minor_then_the_lists_order() {
    // A C D E G ending on A: A Minor, A Dorian, A Phrygian, A Minor
    // Pentatonic and A Blues hold them: Minor comes first.
    let f = find(&notes(&["A", "C", "D", "E", "G", "A"]));
    assert_eq!(named(f), ("A Minor".into(), 6, 6));
    assert_eq!(also(f).as_deref(), Some("C Major"), "C and G Major hold them; C has more time");
    // C D E G with C most: C Major, C Lydian, C Mixolydian hold them: Major.
    assert_eq!(named(find(&notes(&["C", "C", "C", "D", "E", "G"]))).0, "C Major");
    assert_eq!(named(find(&notes(&["C", "D", "E", "G", "G", "G"]))).0, "G Major");
    // A B C D E F G#: only A Harmonic Minor holds all seven; nothing else
    // fits the same notes.
    let f = find(&notes(&["A", "B", "C", "D", "E", "F", "G#"]));
    assert_eq!(named(f), ("A Harmonic Minor".into(), 7, 7));
    assert_eq!(also(f), None);
}

#[test]
fn with_as_much_time_on_two_roots_the_lowest_from_c() {
    // C and G two ticks each, then E (one tick, counted twice): C, E and G
    // all have 2. C Major and G Major hold them (E Major doesn't): C.
    assert_eq!(named(find(&[(pitch("C"), 2), (pitch("G"), 2), (pitch("E"), 1)])).0, "C Major");
}

#[test]
fn the_most_notes_held_win_over_everything_else() {
    // F# makes it G Major (8 of 8), not C Major.
    assert_eq!(named(find(&notes(&["G", "A", "B", "C", "D", "E", "F#", "G"]))), ("G Major".into(), 8, 8));
    // C# C E A: C# Harmonic Minor holds all six (C is its B#); C# Minor,
    // ahead of it in the list, holds five: the most held wins.
    assert_eq!(named(find(&notes(&["C#", "C#", "C#", "C", "E", "A"]))), ("C# Harmonic Minor".into(), 6, 6));
    // F# instead of C: now C# Minor holds all six and comes first.
    assert_eq!(named(find(&notes(&["C#", "C#", "C#", "F#", "E", "A"]))), ("C# Minor".into(), 6, 6));
}

#[test]
fn octaves_do_not_matter_and_chromatic_is_never_found() {
    let low: Vec<(u8, u32)> = notes(&["A", "B", "C", "D", "E", "F", "G#"]).iter().map(|&(p, l)| (p - 48, l)).collect();
    assert_eq!(named(find(&low)).0, "A Harmonic Minor");
    // All twelve, ending on B: every 7-note key holds 7 of 12 (Chromatic is
    // left out); every root has one tick; the last note, B, breaks the tie,
    // and Major comes first.
    let all: Vec<(u8, u32)> = (60..72).map(|p| (p, 1)).collect();
    assert_eq!(named(find(&all)), ("B Major".into(), 7, 12));
    for p in 0..=TOP {
        assert_ne!(find(&[(p, 1)]).unwrap().key.scale.key, "chromatic");
    }
}

/// Against a plain reading of the rule (d-2026-12-10-65), for random-ish
/// tunes: the most held; then the best Major or Minor key (most time, the
/// last note's root, Major, lowest root); a mode over it only with twice
/// the time of both its root and its relative's; `also` fits the same notes.
#[test]
fn the_rule_read_plainly_agrees_on_random_tunes() {
    let mut seed = 0x9e37_79b9u32;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    for _ in 0..3000 {
        let n = 1 + next() as usize % 24;
        // Pitches from a few octaves of 7 random pitch classes, so the
        // Major / Minor / mode cases all come up.
        let pcs: Vec<u8> = (0..7).map(|_| (next() % 12) as u8).collect();
        let ps: Vec<(u8, u32)> = (0..n).map(|_| (pcs[next() as usize % 7] + 12 * (3 + (next() % 4) as u8), 1 + next() % 8)).collect();
        let f = find(&ps).unwrap();
        let held = |k: Key| ps.iter().filter(|&&(p, _)| contains(k, p)).count();
        let time = |r: u8| ps.iter().filter(|&&(p, _)| p % 12 == r).map(|&(_, l)| l as u64).sum::<u64>();
        let last = ps.last().unwrap().0 % 12;
        let same = |a: Key, b: Key| ps.iter().all(|&(p, _)| contains(a, p) == contains(b, p));
        let place = |k: Key| ALL.iter().position(|s| s.key == k.scale.key).unwrap();
        let mut keys = Vec::new();
        for (i, s) in ALL.iter().enumerate() {
            if i != CHROMATIC {
                for r in 0..12u8 {
                    keys.push(Key::new(r, s));
                }
            }
        }
        let most = keys.iter().map(|&k| held(k)).max().unwrap();
        assert_eq!((f.held, f.of), (most, ps.len()));
        assert_eq!(held(f.key), most);
        let tops: Vec<Key> = keys.into_iter().filter(|&k| held(k) == most).collect();
        let better = |a: Key, b: Key| (std::cmp::Reverse(time(a.root)), a.root != last, place(a), a.root) < (std::cmp::Reverse(time(b.root)), b.root != last, place(b), b.root);
        let mut mm: Option<Key> = None;
        for &k in tops.iter().filter(|k| place(**k) <= MINOR) {
            if mm.is_none_or(|b| better(k, b)) {
                mm = Some(k);
            }
        }
        match mm {
            None => {
                for &k in &tops {
                    assert!(!better(k, f.key), "{} beats {}: {ps:?}", k.name(), f.key.name());
                }
            }
            Some(b) => {
                let rel = if place(b) == MAJOR { (b.root + 9) % 12 } else { (b.root + 3) % 12 };
                let bar = 2 * time(b.root).max(time(rel));
                let modes: Vec<Key> = tops.iter().copied().filter(|&k| place(k) > MINOR && same(k, b) && time(k.root) > 0 && time(k.root) >= bar).collect();
                if modes.is_empty() {
                    assert_eq!(f.key, b, "{ps:?}");
                } else {
                    assert!(modes.contains(&f.key), "{} is no mode that qualifies: {ps:?}", f.key.name());
                    assert!(modes.iter().all(|m| time(m.root) <= time(f.key.root)), "{ps:?}");
                    assert_eq!(f.also, Some(b), "a mode names its Major or Minor: {ps:?}");
                }
            }
        }
        if let Some(a) = f.also {
            assert!(a != f.key && same(a, f.key), "{ps:?}");
        }
    }
}
