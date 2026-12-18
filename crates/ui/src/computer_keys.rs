//! The Computer MIDI Keyboard (RC3; the reference manual §17.3.2 and its
//! shortcut table §42.24; batch 6 spec §1.3).
//!
//! M turns it on and off. While it is on, the middle row of letter keys plays
//! the white keys of a piano from A, and the row above plays the black keys,
//! as in the manual's key map: A S D F G H J K are C D E F G A B C, W E T Y U
//! are C# D# F# G# A#. Z and X move the range down and up an octave; C and V
//! lower and raise the velocity in steps of 20. Keys are physical positions
//! (`Code`), so the map keeps its shape on any layout, as the manual's U.S.
//! picture does.
//!
//! A plays MIDI note 60 at first: C3, as the manual names it (Cartwave's
//! note names are Live's, d-2026-12-13b-5).
//!
//! This module is the keyboard's state only: keys in, MIDI-like note events
//! out. The app (`lib.rs`) plays them on the existing audition path, lights
//! the display's MIDI light, and takes the keys from the shortcuts while it
//! is on (`shortcuts::lookup`).

use std::time::{Duration, Instant};

use vizia::prelude::Code;

/// The note A plays at octave 0: MIDI 60, C3 (as the manual names it).
pub const BASE: u8 = 60;
/// The octave range Z and X move through: A plays MIDI 0 at the bottom and
/// 120 at the top, the reference's note ruler C-2 to C8 (manual 10.1;
/// beyond that the manual is silent: ours). Keys above 127 don't play.
pub const OCTAVE_MIN: i8 = -5;
pub const OCTAVE_MAX: i8 = 5;
/// The velocities C and V step through: intervals of 20 (manual §17.3.2),
/// then 127 at the top so the loudest volume (15) can be played (ours).
pub const VELOCITIES: [u8; 7] = [20, 40, 60, 80, 100, 120, 127];
/// The velocity at first: 100 (volume 12, the batch 6 spec's start; the
/// manual doesn't say: ours).
pub const START_VELOCITY: usize = 4;

/// What a key does while the keyboard is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Semitones above the range's C (0 to 12).
    Note(u8),
    OctaveDown,
    OctaveUp,
    VelocityDown,
    VelocityUp,
}

/// The manual's key map (§17.3.2, its figure in §42.24): the middle row
/// from A to K, the row above for the black keys, Z X C V below.
pub const MAP: [(Code, Key); 17] = [
    (Code::KeyA, Key::Note(0)),
    (Code::KeyW, Key::Note(1)),
    (Code::KeyS, Key::Note(2)),
    (Code::KeyE, Key::Note(3)),
    (Code::KeyD, Key::Note(4)),
    (Code::KeyF, Key::Note(5)),
    (Code::KeyT, Key::Note(6)),
    (Code::KeyG, Key::Note(7)),
    (Code::KeyY, Key::Note(8)),
    (Code::KeyH, Key::Note(9)),
    (Code::KeyU, Key::Note(10)),
    (Code::KeyJ, Key::Note(11)),
    (Code::KeyK, Key::Note(12)),
    (Code::KeyZ, Key::OctaveDown),
    (Code::KeyX, Key::OctaveUp),
    (Code::KeyC, Key::VelocityDown),
    (Code::KeyV, Key::VelocityUp),
];

/// What `code` does while the keyboard is on (`None`: it isn't one of its keys).
pub fn key_of(code: Code) -> Option<Key> {
    MAP.iter().find(|(c, _)| *c == code).map(|(_, k)| *k)
}

/// Whether a shortcut-table action is one of the keyboard's own keys (the
/// table's `Ctx::Keys` entries, which `shortcuts::lookup` gives only while
/// the keyboard is on).
pub fn is_keys_action(a: crate::shortcuts::Action) -> bool {
    use crate::shortcuts::Action::*;
    matches!(a, KeysWhite | KeysBlack | KeysOctaveDown | KeysOctaveUp | KeysVelocityDown | KeysVelocityUp)
}

/// A note's volume (0-15) from a velocity: the rule MIDI import uses
/// (`midi_tracks`), so a keyboard and an imported file agree.
pub fn volume_of(velocity: u8) -> u8 {
    ((velocity as u32 * 15 + 63) / 127).clamp(1, 15) as u8
}

/// RC4: the MIDI messages that take the engine from the note the keyboard
/// played (`old`: pitch, volume) to the one it plays now (`new`: pitch,
/// velocity): a note-off for an old pitch that stops, a note-on for a new
/// pitch or volume (the engine starts a note struck again anew).
pub fn messages(old: Option<(u8, u8)>, new: Option<(u8, u8)>) -> (Option<[u8; 3]>, Option<[u8; 3]>) {
    let new_vol = new.map(|(p, v)| (p, volume_of(v)));
    if old == new_vol {
        return (None, None);
    }
    let off = old.filter(|o| new.is_none_or(|n| n.0 != o.0)).map(|(p, _)| [0x80, p, 0]);
    let on = new.map(|(p, v)| [0x90, p, v.max(1)]);
    (off, on)
}

/// What a key press or release did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    NoteOn { pitch: u8, velocity: u8 },
    NoteOff { pitch: u8 },
    /// The range moved (the new octave); `false`: already at the end.
    Octave(i8, bool),
    /// The velocity changed (the new one); `false`: already at the end.
    Velocity(u8, bool),
}

/// The keyboard's state.
#[derive(Clone, Debug)]
pub struct Keys {
    on: bool,
    octave: i8,
    velocity: usize,
    /// Held note keys in the order they went down, with the pitch and
    /// velocity each started with (a held key keeps its pitch when the
    /// octave moves under it).
    held: Vec<(Code, u8, u8)>,
    /// Held keys that aren't notes (Z X C V): a repeat isn't a new press.
    held_other: Vec<Code>,
    last_note: Option<Instant>,
}

impl Default for Keys {
    fn default() -> Self {
        Keys { on: false, octave: 0, velocity: START_VELOCITY, held: Vec::new(), held_other: Vec::new(), last_note: None }
    }
}

impl Keys {
    pub fn on(&self) -> bool {
        self.on
    }

    pub fn octave(&self) -> i8 {
        self.octave
    }

    pub fn velocity(&self) -> u8 {
        VELOCITIES[self.velocity]
    }

    /// The note A plays now.
    pub fn base(&self) -> u8 {
        (BASE as i16 + 12 * self.octave as i16) as u8
    }

    /// Turns the keyboard on or off. Off releases every held note (returned).
    pub fn set_on(&mut self, on: bool) -> Vec<Event> {
        self.on = on;
        if on {
            Vec::new()
        } else {
            self.release_all()
        }
    }

    /// Every held note ends (the window lost the keyboard, or it turned off).
    pub fn release_all(&mut self) -> Vec<Event> {
        self.held_other.clear();
        self.held.drain(..).map(|(_, pitch, _)| Event::NoteOff { pitch }).collect()
    }

    /// A key went down at `now`. `None`: not one of its keys, the keyboard
    /// is off, the key is already down (the system's repeat), or the note
    /// would be above 127.
    pub fn down(&mut self, code: Code, now: Instant) -> Option<Event> {
        if !self.on {
            return None;
        }
        let key = key_of(code)?;
        if self.held.iter().any(|(c, _, _)| *c == code) || self.held_other.contains(&code) {
            return None;
        }
        match key {
            Key::Note(n) => {
                let pitch = self.base() as u16 + n as u16;
                if pitch > 127 {
                    return None;
                }
                let pitch = pitch as u8;
                let velocity = self.velocity();
                self.held.push((code, pitch, velocity));
                self.last_note = Some(now);
                Some(Event::NoteOn { pitch, velocity })
            }
            Key::OctaveDown | Key::OctaveUp => {
                self.held_other.push(code);
                let want = self.octave + if key == Key::OctaveUp { 1 } else { -1 };
                let moved = (OCTAVE_MIN..=OCTAVE_MAX).contains(&want);
                if moved {
                    self.octave = want;
                }
                Some(Event::Octave(self.octave, moved))
            }
            Key::VelocityDown | Key::VelocityUp => {
                self.held_other.push(code);
                let want = self.velocity as i32 + if key == Key::VelocityUp { 1 } else { -1 };
                let moved = (0..VELOCITIES.len() as i32).contains(&want);
                if moved {
                    self.velocity = want as usize;
                }
                Some(Event::Velocity(self.velocity(), moved))
            }
        }
    }

    /// A key came up. A held note ends with the pitch it started, even if
    /// the keyboard was turned off or the octave moved meanwhile.
    pub fn up(&mut self, code: Code) -> Option<Event> {
        self.held_other.retain(|c| *c != code);
        let i = self.held.iter().position(|(c, _, _)| *c == code)?;
        let (_, pitch, _) = self.held.remove(i);
        Some(Event::NoteOff { pitch })
    }

    /// The pitch a press of `code` would play now (`None`: not a note key,
    /// or above 127).
    pub fn pitch_of(&self, code: Code) -> Option<u8> {
        match key_of(code)? {
            Key::Note(n) => u8::try_from(self.base() as u16 + n as u16).ok().filter(|p| *p <= 127),
            _ => None,
        }
    }

    /// The pitch held key `code` sounds (the one it started with).
    pub fn held_pitch(&self, code: Code) -> Option<u8> {
        self.held.iter().find(|(c, _, _)| *c == code).map(|(_, p, _)| *p)
    }

    /// A4: every note key held now, the pitch each started with, in the
    /// order they went down.
    pub fn held_pitches(&self) -> Vec<u8> {
        self.held.iter().map(|(_, p, _)| *p).collect()
    }

    /// Whether `code` is down on the keyboard now (a note or Z X C V).
    pub fn holds(&self, code: Code) -> bool {
        self.held.iter().any(|(c, _, _)| *c == code) || self.held_other.contains(&code)
    }

    /// The note a one-voice channel plays now, (pitch, velocity): the last
    /// key still held (a release goes back to the key held before it).
    pub fn sounding(&self) -> Option<(u8, u8)> {
        self.held.last().map(|(_, p, v)| (*p, *v))
    }

    /// Whether a note started within the MIDI light's time (`midi_in::LIGHT`).
    pub fn lit(&self, now: Instant) -> bool {
        self.last_note.is_some_and(|t| now.saturating_duration_since(t) < crate::midi_in::LIGHT)
    }

    /// The range the keys span now, in Live's note names ("C3 to C4").
    pub fn range_text(&self) -> String {
        let top = (self.base() as u16 + 12).min(127) as u8;
        format!("{} to {}", crate::notes::note_name(self.base()), crate::notes::note_name(top))
    }
}

/// How long a key-up waits at least to see whether it was the system's
/// repeat (A1): longer than the moment between a repeat's release and its
/// press, short enough that a release isn't heard late. It also waits for
/// the window events of the pass that saw it (`Lingering::due`).
pub const LINGER: Duration = Duration::from_millis(10);

/// Where a waiting key-up stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seen {
    /// No check has seen it yet.
    No,
    /// A check saw it; its pass marker (this number) is on its way.
    Marked(u32),
    /// The marker came: every window event read with that pass came before
    /// it, so a press read then has already cancelled it.
    Passed,
}

/// Key-ups held back (A1). An input method (fcitx5 on Wayland) sends each
/// repeat of a held key as a release and then a press, at once; a held key
/// would end its note and start a new one at every repeat. A key-down of the
/// same key while its key-up waits here is that repeat: both go, and the key
/// stays held. `S` is what the app keeps of the moment the key came up
/// (where the release is recorded).
///
/// A key-up ends its note on a check (`due`) once it has waited `LINGER`
/// and its pass marker has come back (`passed`). The toolkit handles a
/// pass's timers and scheduled events before the window events it read in
/// that pass, and an event sent while it handles them comes after all of
/// them: so when a release and its press arrive a frame apart, the checks
/// of the press's pass come before the press, but the marker comes after.
#[derive(Clone, Debug)]
pub struct Lingering<S> {
    /// (key, when it came up, its stamp, where it stands).
    ups: Vec<(Code, Instant, S, Seen)>,
    next_mark: u32,
}

impl<S> Default for Lingering<S> {
    fn default() -> Self {
        Lingering { ups: Vec::new(), next_mark: 0 }
    }
}

impl<S> Lingering<S> {
    /// `code` came up at `now`.
    pub fn up(&mut self, code: Code, now: Instant, stamp: S) {
        self.ups.retain(|(c, ..)| *c != code);
        self.ups.push((code, now, stamp, Seen::No));
    }

    /// `code` went down: `true` if its key-up was waiting (the system's
    /// repeat: the key never came up).
    pub fn down(&mut self, code: Code) -> bool {
        self.take(code).is_some()
    }

    /// `code`'s waiting key-up, taken out (its stamp).
    pub fn take(&mut self, code: Code) -> Option<S> {
        let i = self.ups.iter().position(|(c, ..)| *c == code)?;
        Some(self.ups.remove(i).2)
    }

    /// The keys whose key-ups wait.
    pub fn codes(&self) -> impl Iterator<Item = Code> + '_ {
        self.ups.iter().map(|(c, ..)| *c)
    }

    /// The waiting key-ups' keys and stamps.
    pub fn waiting(&self) -> impl Iterator<Item = (Code, &S)> + '_ {
        self.ups.iter().map(|(c, _, s, _)| (*c, s))
    }

    /// A check at `now` (a tick, or a key-up's scheduled check): the key-ups
    /// that have waited `LINGER` and whose marker came back are real
    /// releases (oldest first). Those no check saw yet are marked: the
    /// second value is the marker to send (`passed` when it comes back).
    pub fn due(&mut self, now: Instant) -> (Vec<(Code, S)>, Option<u32>) {
        let mark = self.next_mark;
        let mut marked = false;
        let mut out = Vec::new();
        let mut i = 0;
        while i < self.ups.len() {
            let (_, at, _, seen) = &mut self.ups[i];
            match *seen {
                Seen::Passed if now.saturating_duration_since(*at) >= LINGER => {
                    let (c, _, s, _) = self.ups.remove(i);
                    out.push((c, s));
                    continue;
                }
                Seen::No => {
                    *seen = Seen::Marked(mark);
                    marked = true;
                }
                _ => {}
            }
            i += 1;
        }
        if marked {
            self.next_mark = self.next_mark.wrapping_add(1);
        }
        (out, marked.then_some(mark))
    }

    /// Marker `mark` came back.
    pub fn passed(&mut self, mark: u32) {
        for (.., seen) in &mut self.ups {
            if *seen == Seen::Marked(mark) {
                *seen = Seen::Passed;
            }
        }
    }

    /// When the next check is needed (`None`: nothing waits): a key-up whose
    /// marker came back when it has waited `LINGER`, any other at once (the
    /// next pass).
    pub fn next_check(&self, now: Instant) -> Option<Instant> {
        self.ups.iter().map(|(_, at, _, seen)| if *seen == Seen::Passed { (*at + LINGER).max(now) } else { now }).min()
    }

    /// Every waiting key-up, now (the window lost the keyboard).
    pub fn all(&mut self) -> Vec<(Code, S)> {
        self.ups.drain(..).map(|(c, _, s, _)| (c, s)).collect()
    }

    /// No key-up waits.
    pub fn is_empty(&self) -> bool {
        self.ups.is_empty()
    }
}

/// A4: what the piano roll lights while Computer MIDI Keyboard keys are
/// held: the held pitches, and the tracks the keyboard plays (the armed
/// ones, else the selected one, as `keys_play` sends them). The roll lights
/// them on its keys only when its clip's track is one of those.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeldKeys {
    pub lanes: Vec<usize>,
    pub pitches: Vec<u8>,
}

impl HeldKeys {
    /// The pitches lit on `lane`'s keys (none if the keyboard plays another).
    pub fn on_lane(&self, lane: usize) -> &[u8] {
        if self.lanes.contains(&lane) { &self.pitches } else { &[] }
    }
}
