//! RC3: the Computer MIDI Keyboard's state and its place in the shortcut
//! table (the reference manual §17.3.2, §42.24). The whole app is driven by
//! keys in `keys_tests`.

use std::time::{Duration, Instant};

use vizia::prelude::{Code, Modifiers};

use crate::computer_keys::{self, key_of, volume_of, Event, Key, Keys, BASE, MAP, VELOCITIES};
use crate::shortcuts::{self, chord_text, lookup_with, overlaps, Action, Chord, Ctx, TABLE};

fn on() -> Keys {
    let mut k = Keys::default();
    k.set_on(true);
    k
}

/// A plays MIDI 60 at first: the manual's C3, and Cartwave names it C3 too
/// (d-2026-12-13b-5).
#[test]
fn a_plays_c3_in_live_s_naming() {
    let mut k = on();
    let now = Instant::now();
    assert_eq!(k.down(Code::KeyA, now), Some(Event::NoteOn { pitch: 60, velocity: 100 }));
    assert_eq!(BASE, 60);
    assert_eq!(crate::notes::note_name(60), "C3", "the manual's name for MIDI 60");
    assert_eq!(k.range_text(), "C3 to C4");
}

/// The manual's map: the middle row white keys from C, the row above the
/// black keys; Z X C V below.
#[test]
fn the_key_map_is_the_manual_s() {
    let mut k = on();
    let now = Instant::now();
    let want = [
        (Code::KeyA, 60),
        (Code::KeyW, 61),
        (Code::KeyS, 62),
        (Code::KeyE, 63),
        (Code::KeyD, 64),
        (Code::KeyF, 65),
        (Code::KeyT, 66),
        (Code::KeyG, 67),
        (Code::KeyY, 68),
        (Code::KeyH, 69),
        (Code::KeyU, 70),
        (Code::KeyJ, 71),
        (Code::KeyK, 72),
    ];
    for (code, pitch) in want {
        assert_eq!(k.down(code, now), Some(Event::NoteOn { pitch, velocity: 100 }), "{code:?}");
        assert_eq!(k.up(code), Some(Event::NoteOff { pitch }));
    }
    // The figure's grey keys play nothing: Q, R, I, O, P, L, and B N M.
    for code in [Code::KeyQ, Code::KeyR, Code::KeyI, Code::KeyO, Code::KeyP, Code::KeyL, Code::KeyB, Code::KeyN, Code::KeyM, Code::Semicolon] {
        assert_eq!(key_of(code), None, "{code:?}");
        assert_eq!(k.down(code, now), None);
    }
    assert_eq!(key_of(Code::KeyZ), Some(Key::OctaveDown));
    assert_eq!(key_of(Code::KeyX), Some(Key::OctaveUp));
    assert_eq!(key_of(Code::KeyC), Some(Key::VelocityDown));
    assert_eq!(key_of(Code::KeyV), Some(Key::VelocityUp));
}

/// Off, nothing plays.
#[test]
fn off_plays_nothing() {
    let mut k = Keys::default();
    assert!(!k.on());
    assert_eq!(k.down(Code::KeyA, Instant::now()), None);
    assert_eq!(k.sounding(), None);
}

/// Z and X move the range an octave, down to MIDI 0 and up to 120 at A;
/// keys above 127 play nothing.
#[test]
fn z_and_x_move_the_octave_within_the_range() {
    let mut k = on();
    let now = Instant::now();
    assert_eq!(k.down(Code::KeyX, now), Some(Event::Octave(1, true)));
    k.up(Code::KeyX);
    assert_eq!(k.down(Code::KeyA, now), Some(Event::NoteOn { pitch: 72, velocity: 100 }));
    k.up(Code::KeyA);
    for _ in 0..10 {
        k.down(Code::KeyZ, now);
        k.up(Code::KeyZ);
    }
    assert_eq!(k.octave(), computer_keys::OCTAVE_MIN);
    assert_eq!(k.down(Code::KeyZ, now), Some(Event::Octave(-5, false)), "already the lowest");
    k.up(Code::KeyZ);
    assert_eq!(k.down(Code::KeyA, now), Some(Event::NoteOn { pitch: 0, velocity: 100 }));
    k.up(Code::KeyA);
    for _ in 0..12 {
        k.down(Code::KeyX, now);
        k.up(Code::KeyX);
    }
    assert_eq!(k.octave(), computer_keys::OCTAVE_MAX);
    assert_eq!(k.down(Code::KeyG, now), Some(Event::NoteOn { pitch: 127, velocity: 100 }));
    assert_eq!(k.down(Code::KeyY, now), None, "128 is past MIDI's last note");
    assert_eq!(k.range_text(), "C8 to G8");
}

/// C and V step the velocity by 20 (then 127), starting at 100.
#[test]
fn c_and_v_step_the_velocity() {
    let mut k = on();
    let now = Instant::now();
    assert_eq!(k.velocity(), 100);
    let mut seen = vec![k.velocity()];
    loop {
        let Some(Event::Velocity(v, moved)) = k.down(Code::KeyV, now) else { panic!() };
        k.up(Code::KeyV);
        if !moved {
            break;
        }
        seen.push(v);
    }
    assert_eq!(seen, [100, 120, 127]);
    let mut down = Vec::new();
    loop {
        let Some(Event::Velocity(v, moved)) = k.down(Code::KeyC, now) else { panic!() };
        k.up(Code::KeyC);
        if !moved {
            break;
        }
        down.push(v);
    }
    assert_eq!(down, [120, 100, 80, 60, 40, 20]);
    assert_eq!(VELOCITIES.windows(2).filter(|w| w[1] - w[0] == 20).count(), 5, "intervals of twenty");
    assert_eq!(k.down(Code::KeyA, now), Some(Event::NoteOn { pitch: 60, velocity: 20 }));
}

/// Velocity to volume: MIDI import's rule (100 is volume 12, 127 is 15).
#[test]
fn the_volume_follows_midi_import_s_rule() {
    let got: Vec<u8> = VELOCITIES.iter().map(|&v| volume_of(v)).collect();
    assert_eq!(got, [2, 5, 7, 9, 12, 14, 15]);
    assert_eq!(volume_of(1), 1);
}

/// The system's key repeat isn't a new note, nor another octave step.
#[test]
fn a_repeat_is_not_a_new_press() {
    let mut k = on();
    let now = Instant::now();
    assert!(k.down(Code::KeyA, now).is_some());
    assert_eq!(k.down(Code::KeyA, now), None);
    assert!(k.down(Code::KeyX, now).is_some());
    assert_eq!(k.down(Code::KeyX, now), None);
    assert_eq!(k.octave(), 1);
}

/// One voice: the last key held sounds; releasing it goes back to the key
/// still held; a held key ends with the pitch it started, even after the
/// octave moved or the keyboard turned off.
#[test]
fn the_last_key_held_sounds_and_each_key_ends_its_own_note() {
    let mut k = on();
    let now = Instant::now();
    k.down(Code::KeyA, now);
    k.down(Code::KeyD, now);
    assert_eq!(k.sounding(), Some((64, 100)));
    assert_eq!(k.up(Code::KeyD), Some(Event::NoteOff { pitch: 64 }));
    assert_eq!(k.sounding(), Some((60, 100)));
    k.down(Code::KeyX, now);
    assert_eq!(k.up(Code::KeyA), Some(Event::NoteOff { pitch: 60 }), "the pitch it started");
    assert_eq!(k.sounding(), None);
    k.down(Code::KeyS, now);
    assert_eq!(k.set_on(false), vec![Event::NoteOff { pitch: 74 }], "off ends the held note");
    assert_eq!(k.up(Code::KeyS), None);
    k.set_on(true);
    k.down(Code::KeyF, now);
    k.down(Code::KeyG, now);
    assert_eq!(k.release_all().len(), 2, "the window lost the keyboard");
    assert_eq!(k.sounding(), None);
}

/// The MIDI light: on for a note, out after `midi_in::LIGHT`; Z X C V don't light it.
#[test]
fn a_note_lights_the_midi_light() {
    let mut k = on();
    let now = Instant::now();
    k.down(Code::KeyX, now);
    k.down(Code::KeyV, now);
    assert!(!k.lit(now), "settings keys don't light it");
    k.down(Code::KeyA, now);
    assert!(k.lit(now + Duration::from_millis(50)));
    assert!(!k.lit(now + crate::midi_in::LIGHT));
}

// ─────────────────────────── The shortcut table ───────────────────────────

fn plain(c: &Chord) -> bool {
    !c.cmd && !c.shift && !c.alt
}

fn keys_chords(mac: bool) -> Vec<(Chord, Action)> {
    TABLE
        .iter()
        .filter(|s| s.ctx.contains(&Ctx::Keys))
        .flat_map(|s| (if mac { s.mac } else { s.win }).iter().map(move |c| (*c, s.action)))
        .collect()
}

/// The table's `Keys` entries are exactly the manual's map, plain keys.
#[test]
fn the_table_lists_the_key_map() {
    for mac in [false, true] {
        let chords = keys_chords(mac);
        assert_eq!(chords.len(), MAP.len());
        for (code, key) in MAP {
            let (c, a) = chords.iter().find(|(c, _)| c.code == code).unwrap_or_else(|| panic!("{code:?} missing"));
            assert!(plain(c), "{code:?}");
            let want = match key {
                Key::Note(n) if [1, 3, 6, 8, 10].contains(&n) => Action::KeysBlack,
                Key::Note(_) => Action::KeysWhite,
                Key::OctaveDown => Action::KeysOctaveDown,
                Key::OctaveUp => Action::KeysOctaveUp,
                Key::VelocityDown => Action::KeysVelocityDown,
                Key::VelocityUp => Action::KeysVelocityUp,
            };
            assert_eq!(*a, want, "{code:?}");
            assert!(computer_keys::is_keys_action(*a));
        }
    }
}

/// M turns it on and off: plain M was free, the keyboard doesn't take it
/// (so M turns it off again), and Ctrl+Shift+M stays Insert MIDI Clip.
#[test]
fn m_toggles_it_and_was_free() {
    let m = shortcuts::get(Action::ComputerKeyboard);
    assert_eq!(chord_text(&m.win[0], false), "M");
    assert_eq!(chord_text(&m.mac[0], true), "M");
    assert!(!shortcuts::taken_by_keys(Code::KeyM));
    let none = Modifiers::empty();
    for keys in [false, true] {
        for ctx in [Ctx::Arrangement, Ctx::PianoRoll] {
            assert_eq!(lookup_with(Code::KeyM, &none, ctx, keys), Some(Action::ComputerKeyboard), "{ctx:?} {keys}");
        }
        assert_eq!(lookup_with(Code::KeyM, &none, Ctx::Text, keys), None, "M types an m in a field");
    }
    let others: Vec<&str> = TABLE.iter().filter(|s| s.action != Action::ComputerKeyboard).filter(|s| s.win.iter().chain(s.mac).any(|c| c.code == Code::KeyM && plain(c))).map(|s| s.id).collect();
    assert!(others.is_empty(), "plain M is used by {others:?}");
}

/// The keyboard on: no two actions share a key in either editor, on either
/// platform, once its keys are its own and the shortcuts they take have
/// moved to Shift (the manual's rule).
#[test]
fn no_conflicts_with_the_computer_keyboard_on() {
    for mac in [false, true] {
        for ctx in [Ctx::Arrangement, Ctx::PianoRoll] {
            let mut seen: Vec<(Chord, &str)> = Vec::new();
            let mut push = |c: Chord, id: &'static str| {
                if let Some((_, other)) = seen.iter().find(|(k, _)| *k == c) {
                    panic!("{other} and {id} share {} in {ctx:?} with the keyboard on (mac: {mac})", chord_text(&c, mac));
                }
                seen.push((c, id));
            };
            for s in TABLE.iter().filter(|s| s.ctx.contains(&Ctx::Keys)) {
                for c in if mac { s.mac } else { s.win } {
                    push(*c, s.id);
                }
            }
            for s in TABLE.iter().filter(|s| s.ctx.iter().any(|c| overlaps(*c, ctx))) {
                for c in if mac { s.mac } else { s.win } {
                    let c = if plain(c) && shortcuts::taken_by_keys(c.code) { Chord { shift: true, ..*c } } else { *c };
                    push(c, s.id);
                }
            }
        }
    }
}

/// While it is on its keys are its own in both editors, Shift gives a taken
/// key's usual action, chords with Ctrl / Cmd keep theirs, and text fields
/// and dialogs keep every key. Off, nothing changes.
#[test]
fn lookup_with_the_keyboard_on() {
    let none = Modifiers::empty();
    let shift = Modifiers::SHIFT;
    let cmd = if shortcuts::MACOS { Modifiers::SUPER } else { Modifiers::CTRL };
    for ctx in [Ctx::Arrangement, Ctx::PianoRoll] {
        assert_eq!(lookup_with(Code::KeyA, &none, ctx, true), Some(Action::KeysWhite));
        assert_eq!(lookup_with(Code::KeyW, &none, ctx, true), Some(Action::KeysBlack));
        assert_eq!(lookup_with(Code::KeyZ, &none, ctx, true), Some(Action::KeysOctaveDown));
        assert_eq!(lookup_with(Code::KeyV, &none, ctx, true), Some(Action::KeysVelocityUp));
        assert_eq!(lookup_with(Code::KeyA, &shift, ctx, true), Some(Action::AutomationMode), "Shift+A");
        assert_eq!(lookup_with(Code::KeyT, &shift, ctx, true), Some(Action::Tap), "Shift+T");
        assert_eq!(lookup_with(Code::KeyZ, &shift, ctx, true), Some(Action::ZoomToSelection), "Shift+Z");
        assert_eq!(lookup_with(Code::KeyX, &shift, ctx, true), Some(Action::ZoomBack), "Shift+X");
        assert_eq!(lookup_with(Code::KeyC, &shift, ctx, true), None, "C has no usual action");
        assert_eq!(lookup_with(Code::KeyZ, &cmd, ctx, true), Some(Action::Undo));
        assert_eq!(lookup_with(Code::KeyZ, &(cmd | shift), ctx, true), Some(Action::Redo), "not Undo");
        assert_eq!(lookup_with(Code::KeyC, &cmd, ctx, true), Some(Action::Copy));
        assert_eq!(lookup_with(Code::KeyB, &none, ctx, true), Some(Action::DrawMode), "B isn't taken");
        assert_eq!(lookup_with(Code::Space, &none, ctx, true), Some(Action::PlayStop));
        // Off: as before.
        assert_eq!(lookup_with(Code::KeyA, &none, ctx, false), Some(Action::AutomationMode));
        assert_eq!(lookup_with(Code::KeyA, &shift, ctx, false), None);
        assert_eq!(lookup_with(Code::KeyS, &none, ctx, false), None);
    }
    assert_eq!(lookup_with(Code::KeyW, &shift, Ctx::Arrangement, true), Some(Action::FitSong));
    assert_eq!(lookup_with(Code::KeyW, &shift, Ctx::PianoRoll, true), Some(Action::FitWidth));
    assert_eq!(lookup_with(Code::KeyH, &shift, Ctx::Arrangement, true), Some(Action::FitTracks));
    assert_eq!(lookup_with(Code::KeyH, &shift, Ctx::PianoRoll, true), Some(Action::FitHeight));
    for ctx in [Ctx::Text, Ctx::Modal] {
        assert_eq!(lookup_with(Code::KeyA, &none, ctx, true), None, "{ctx:?}");
    }
    if !shortcuts::MACOS {
        assert_eq!(lookup_with(Code::KeyD, &none, Ctx::Modal, true), shortcuts::lookup_with(Code::KeyD, &none, Ctx::Modal, false), "the save question keeps D");
    }
}

/// The words: the letters it takes, the sheet's Shift note, the status lines.
#[test]
fn the_words_name_the_taken_keys() {
    use crate::help_words::{computer_keys_change, computer_keys_shift, computer_keys_status, computer_keys_taken};
    assert_eq!(computer_keys_taken(), "A, H, T, W, X and Z");
    assert!(computer_keys_shift().contains("Shift"), "{}", computer_keys_shift());
    let mut k = on();
    let s = computer_keys_status(true, &k);
    assert!(s.contains("C3 to C4") && s.contains("Shift+A, H, T, W, X, Z"), "{s}");
    assert!(computer_keys_status(false, &k).contains("shortcuts again"));
    let ev = k.down(Code::KeyX, Instant::now()).unwrap();
    assert_eq!(computer_keys_change(ev, &k).unwrap(), "Computer MIDI Keyboard: A to K play C4 to C5");
    let ev = k.down(Code::KeyV, Instant::now()).unwrap();
    assert_eq!(computer_keys_change(ev, &k).unwrap(), "Computer MIDI Keyboard: velocity 120 (volume 14)");
}

/// Each status line fits the narrowest window's status bar.
#[test]
fn the_status_lines_fit_the_narrowest_status_bar() {
    use crate::help_words::{computer_keys_change, computer_keys_row, computer_keys_status};
    use crate::views::gfx::{self, Face};
    let room = crate::views::statusbar::help_room(crate::MIN_WINDOW_SIZE.0 as f32);
    let f = gfx::font(Face::Medium, crate::views::statusbar::TEXT_PX);
    let mut k = on();
    let mut lines = vec![computer_keys_status(true, &k), computer_keys_status(false, &k), computer_keys_row()];
    for _ in 0..6 {
        let ev = k.down(Code::KeyZ, Instant::now()).unwrap();
        k.up(Code::KeyZ);
        lines.extend(computer_keys_change(ev, &k));
    }
    for _ in 0..7 {
        let ev = k.down(Code::KeyC, Instant::now()).unwrap();
        k.up(Code::KeyC);
        lines.extend(computer_keys_change(ev, &k));
    }
    lines.push(computer_keys_status(true, &k));
    for l in lines {
        let w = gfx::text_width(&f, &l);
        assert!(w <= room, "{w:.0} > {room:.0}: {l}");
    }
}
