//! A1: a held key on the Computer MIDI Keyboard is one note, even when the
//! system's repeat arrives as a release and a press (fcitx5 on Wayland
//! sends it so): the key-up waits `LINGER`, and a press of the same key in
//! that time is the repeat.

use std::time::{Duration, Instant};

use vizia::prelude::Code;

use crate::computer_keys::{Event, Keys, Lingering, LINGER};

fn on() -> Keys {
    let mut k = Keys::default();
    k.set_on(true);
    k
}

/// A repeat's release and press: the key-up is forgotten, nothing is due.
#[test]
fn a_press_while_the_key_up_waits_is_a_repeat() {
    let mut l = Lingering::default();
    let t = Instant::now();
    l.up(Code::KeyA, t, 1);
    assert!(l.down(Code::KeyA), "the same key: the repeat");
    assert!(l.is_empty());
    assert!(l.due(t + LINGER * 10).0.is_empty());
}

/// A key-up nobody follows is a release once a check has seen it, its
/// marker has come back and it has waited `LINGER`, with the stamp it came
/// up with; another key's press doesn't cancel it.
#[test]
fn a_key_up_that_waited_is_a_release() {
    let mut l = Lingering::default();
    let t = Instant::now();
    l.up(Code::KeyA, t, 7);
    assert!(!l.down(Code::KeyD), "another key");
    let (out, mark) = l.due(t);
    assert!(out.is_empty());
    let mark = mark.expect("seen: a marker to send");
    l.passed(mark);
    assert_eq!(l.next_check(t), Some(t + LINGER), "the next check when it has waited");
    assert!(l.due(t + LINGER - Duration::from_millis(1)).0.is_empty(), "not yet");
    assert_eq!(l.due(t + LINGER), (vec![(Code::KeyA, 7)], None));
    assert!(l.is_empty());
    assert_eq!(l.next_check(t), None);
    assert!(!l.down(Code::KeyA), "a later press is a new press");
}

/// Checks before the marker comes back, however late, only see a key-up:
/// in the pass that reads a press a frame later, the checks come first, the
/// press next, the marker last.
#[test]
fn checks_before_the_marker_only_see_it() {
    let mut l = Lingering::default();
    let t = Instant::now();
    l.up(Code::KeyA, t, 1);
    let later = t + LINGER * 3;
    let (out, mark) = l.due(later);
    assert!(out.is_empty());
    assert_eq!(l.due(later).1, None, "already marked: no second marker");
    assert!(l.due(later + LINGER).0.is_empty(), "the marker hasn't come back");
    assert_eq!(l.next_check(later), Some(later), "checked again at once");
    assert!(l.down(Code::KeyA), "the press: still the repeat");
    l.passed(mark.unwrap());
    assert!(l.is_empty());
}

/// A marker passes only the key-ups it was sent for: a key-up that came up
/// after the check waits for its own.
#[test]
fn a_marker_passes_only_its_own_key_ups() {
    let mut l = Lingering::default();
    let t = Instant::now();
    l.up(Code::KeyA, t, 1);
    let m1 = l.due(t).1.unwrap();
    l.up(Code::KeyS, t, 2);
    l.passed(m1);
    let late = t + LINGER;
    let (out, m2) = l.due(late);
    assert_eq!(out, vec![(Code::KeyA, 1)], "A's marker came back");
    let m2 = m2.expect("S is seen now");
    assert_ne!(m1, m2);
    assert!(l.due(late).0.is_empty(), "S waits for its marker");
    l.passed(m2);
    assert_eq!(l.due(late).0, vec![(Code::KeyS, 2)]);
}

/// Releases come out oldest first; `all` ends every waiting one at once.
#[test]
fn releases_come_out_in_order_and_all_ends_them() {
    let mut l = Lingering::default();
    let t = Instant::now();
    l.up(Code::KeyA, t, 1);
    l.up(Code::KeyS, t + Duration::from_millis(2), 2);
    let m = l.due(t + Duration::from_millis(3)).1.unwrap();
    l.passed(m);
    l.up(Code::KeyD, t + Duration::from_millis(20), 3);
    assert_eq!(l.due(t + Duration::from_millis(12)).0, vec![(Code::KeyA, 1), (Code::KeyS, 2)]);
    l.up(Code::KeyF, t + Duration::from_millis(21), 4);
    assert_eq!(l.all(), vec![(Code::KeyD, 3), (Code::KeyF, 4)]);
    assert!(l.is_empty());
}

/// `take` ends one waiting key-up at once (a new note of the same pitch);
/// `waiting` lists them with their stamps.
#[test]
fn take_and_waiting() {
    let mut l = Lingering::default();
    let t = Instant::now();
    l.up(Code::KeyK, t, 5);
    l.up(Code::KeyJ, t, 6);
    assert_eq!(l.codes().collect::<Vec<_>>(), vec![Code::KeyK, Code::KeyJ]);
    assert_eq!(l.waiting().map(|(c, s)| (c, *s)).collect::<Vec<_>>(), vec![(Code::KeyK, 5), (Code::KeyJ, 6)]);
    assert_eq!(l.take(Code::KeyK), Some(5));
    assert_eq!(l.take(Code::KeyK), None);
    assert_eq!(l.all(), vec![(Code::KeyJ, 6)]);
}

/// The pitch a key would play, and the one a held key sounds.
#[test]
fn pitch_of_and_held_pitch() {
    let mut k = on();
    let t = Instant::now();
    assert_eq!(k.pitch_of(Code::KeyK), Some(72));
    assert_eq!(k.pitch_of(Code::KeyZ), None, "not a note");
    k.down(Code::KeyK, t);
    k.down(Code::KeyX, t);
    assert_eq!(k.pitch_of(Code::KeyA), Some(72), "an octave up, A plays K's note");
    assert_eq!(k.held_pitch(Code::KeyK), Some(72), "K keeps the pitch it started");
    assert_eq!(k.held_pitch(Code::KeyA), None);
}

/// The keyboard and the waiting key-ups together, as the app drives them: a
/// key held through 30 repeats, each a release then a press, plays one
/// note, and ends it once, when it really comes up.
#[test]
fn a_held_key_with_release_press_repeats_is_one_note() {
    let mut k = on();
    let mut l: Lingering<u32> = Lingering::default();
    let t = Instant::now();
    let mut events = Vec::new();
    // The app's check: releases end, the marker comes back after.
    let check = |l: &mut Lingering<u32>, k: &mut Keys, at: Instant, events: &mut Vec<Event>| {
        let (out, mark) = l.due(at);
        for (c, _) in out {
            events.extend(k.up(c));
        }
        mark
    };
    events.extend(k.down(Code::KeyA, t));
    for i in 1..=30u32 {
        let at = t + Duration::from_millis(250 + 25 * i as u64);
        assert!(k.holds(Code::KeyA));
        if i % 3 == 0 {
            // A frame apart: the next pass's check comes before the press.
            l.up(Code::KeyA, at, i);
            let mark = check(&mut l, &mut k, at + LINGER * 2, &mut events);
            if !l.down(Code::KeyA) {
                events.extend(k.down(Code::KeyA, at));
            }
            if let Some(m) = mark {
                l.passed(m);
            }
        } else {
            l.up(Code::KeyA, at, i);
            if !l.down(Code::KeyA) {
                events.extend(k.down(Code::KeyA, at));
            }
        }
        // The app's ticks between repeats.
        for ms in [4, 8, 12, 16, 20] {
            if let Some(m) = check(&mut l, &mut k, at + Duration::from_millis(ms), &mut events) {
                l.passed(m);
            }
        }
    }
    let end = t + Duration::from_secs(2);
    l.up(Code::KeyA, end, 99);
    let m = check(&mut l, &mut k, end, &mut events).unwrap();
    l.passed(m);
    let (due, _) = l.due(end + LINGER);
    assert_eq!(due, vec![(Code::KeyA, 99)], "the real release, with its stamp");
    events.extend(k.up(due[0].0));
    assert_eq!(events, vec![Event::NoteOn { pitch: 60, velocity: 100 }, Event::NoteOff { pitch: 60 }]);
}

/// Z X C V too: a repeat sent as a release and a press steps the octave once.
#[test]
fn an_octave_key_s_repeat_steps_once() {
    let mut k = on();
    let mut l = Lingering::default();
    let t = Instant::now();
    k.down(Code::KeyX, t);
    for _ in 0..5 {
        assert!(k.holds(Code::KeyX));
        l.up(Code::KeyX, t, ());
        assert!(l.down(Code::KeyX));
    }
    assert_eq!(k.octave(), 1);
}
