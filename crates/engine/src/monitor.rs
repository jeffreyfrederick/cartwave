//! Monitoring (RC4; batch 6 spec §2.2; the Live 12 manual §17.1, §19.2 and
//! §40.3): what you play is heard through the tracks that listen, while the
//! song is stopped and while it plays.
//!
//! - **Which tracks listen** ([`Targets`]) is the UI's choice, sent with
//!   [`crate::Command::Monitor`]: every armed track (Live's Auto monitoring,
//!   §17.1, §19.2), or with none armed the selected one (spec question 8:
//!   it plays, it never records). A locked track listens on its console
//!   channel, a studio track by its id.
//! - **The input** is every MIDI port's events (RC2's rings, popped at the
//!   start of each callback) and the Computer MIDI Keyboard's
//!   ([`crate::Command::Live`], stamped by the UI on the engine's clock).
//! - **A fixed delay, one buffer** (spec §2.2; §40.3: latency, never jitter).
//!   An event played at engine time `t` is mixed at the frame rendered one
//!   callback's length after `t`: in the callback that starts at `t0`, at
//!   `frames − (t0 − t) × rate`. Anything that waited less than a callback
//!   lands inside it at the same distance from its moment; one that waited
//!   longer is mixed at the callback's first frame and counted
//!   (`Shared::monitor_late`). You hear it one buffer plus the output
//!   latency after you played it (`Shared::monitor_ns`).
//! - **Where it starts.** Everything in Cartwave starts a note on a frame
//!   tick (the hardware's resolution, VISION "Time signatures"), so a live
//!   note sounds at the first frame tick at or after its frame: the render
//!   is split at that frame and the held notes change there.
//! - **What plays.** On a console channel the newest held note wins the
//!   channel while held (N-01's rule), over the song's note and over an
//!   audition. On a studio track every held note takes a voice of the
//!   track's own pool, in the track's instrument (chords play). A muted
//!   track is silent, as its output is (§18.1).
//! - **The sustain pedal** (CC 64 at 64 or more is down) holds released
//!   notes until it comes up, as the recorder does (RC5).
//!
//! No allocation and no lock: fixed arrays, filled and emptied inside each
//! callback.

use crate::midi::MidiEvent;
use chip::driver::{Driver, Note, LANES};
use chip::instrument::NONE;

/// Notes held at once (the oldest goes when a 17th is played).
pub const HELD: usize = 16;
/// Events waiting to be mixed in one callback (the rest are counted).
pub const PENDING: usize = 512;
/// Studio tracks that listen at once.
pub const STUDIO_TARGETS: usize = 8;
/// Live notes' starts: far above any song tick, so a live note is never
/// taken for a song note (the driver and the voices tell notes apart by
/// start and pitch).
pub const LIVE_START: u32 = 0xF000_0000;
/// The port number the Computer MIDI Keyboard's events carry.
pub const KEYS_PORT: u16 = u16::MAX;

/// The tracks that listen: console channels (a bit per lane) and studio
/// tracks (by id).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Targets {
    pub lanes: u8,
    studio: [u32; STUDIO_TARGETS],
    studio_n: u8,
}

impl Targets {
    pub const NONE: Targets = Targets { lanes: 0, studio: [0; STUDIO_TARGETS], studio_n: 0 };

    pub fn add_lane(&mut self, lane: usize) {
        if lane < LANES {
            self.lanes |= 1 << lane;
        }
    }

    /// Adds studio track `id`; `false` when [`STUDIO_TARGETS`] already listen.
    pub fn add_studio(&mut self, id: u32) -> bool {
        if self.studio().contains(&id) {
            return true;
        }
        let n = self.studio_n as usize;
        if n >= STUDIO_TARGETS {
            return false;
        }
        self.studio[n] = id;
        self.studio_n += 1;
        true
    }

    pub fn studio(&self) -> &[u32] {
        &self.studio[..self.studio_n as usize]
    }

    pub fn is_empty(&self) -> bool {
        self.lanes == 0 && self.studio_n == 0
    }
}

/// What a MIDI message does to monitoring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    On { pitch: u8, volume: u8 },
    Off { pitch: u8 },
    Pedal(bool),
}

impl Input {
    /// Note-on (velocity 0 is a note-off), note-off and the sustain pedal
    /// (CC 64), on any channel; anything else is `None`.
    pub fn of(bytes: &[u8]) -> Option<Input> {
        let (&status, rest) = bytes.split_first()?;
        match (status & 0xF0, rest) {
            (0x90, &[pitch, v, ..]) if v > 0 => Some(Input::On { pitch: pitch & 0x7F, volume: volume_of(v) }),
            (0x90 | 0x80, &[pitch, ..]) => Some(Input::Off { pitch: pitch & 0x7F }),
            (0xB0, &[64, v, ..]) => Some(Input::Pedal(v >= 64)),
            _ => None,
        }
    }
}

/// A MIDI velocity's 4-bit volume: MIDI import's rule (RC3, RC5).
pub fn volume_of(velocity: u8) -> u8 {
    ((velocity as u32 * 15 + 63) / 127).clamp(1, 15) as u8
}

#[derive(Clone, Copy, Debug, Default)]
struct Held {
    pitch: u8,
    volume: u8,
    serial: u32,
    /// The key is down (else the pedal holds it).
    down: bool,
}

impl Held {
    fn note(&self) -> Note {
        Note { start: LIVE_START | (self.serial & !LIVE_START), end: u32::MAX, pitch: self.pitch, volume: Some(self.volume), inst: NONE }
    }
}

#[derive(Clone, Copy, Debug)]
struct Pending {
    /// The frame of this callback it is mixed at.
    at: u32,
    input: Input,
}

const NO_PENDING: Pending = Pending { at: 0, input: Input::Pedal(false) };

/// The live notes each listening studio track plays (set by the monitor,
/// read by the rack's allocator at every frame tick).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveNotes {
    ids: [u32; STUDIO_TARGETS],
    n_ids: u8,
    notes: [Note; HELD],
    n: u8,
}

impl Default for LiveNotes {
    fn default() -> Self {
        Self { ids: [0; STUDIO_TARGETS], n_ids: 0, notes: [Note::new(0, 0, 0); HELD], n: 0 }
    }
}

impl LiveNotes {
    /// Track `id`'s live notes (oldest first); empty unless it listens.
    pub fn of(&self, id: u32) -> &[Note] {
        if self.ids[..self.n_ids as usize].contains(&id) {
            &self.notes[..self.n as usize]
        } else {
            &[]
        }
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    /// The newest live note (any track's).
    pub fn newest(&self) -> Option<Note> {
        self.notes[..self.n as usize].last().copied()
    }
}

/// The audio thread's monitoring state (owned by `Core`).
pub struct Monitor {
    targets: Targets,
    held: [Held; HELD],
    n: usize,
    pedal: bool,
    serial: u32,
    pending: Box<[Pending; PENDING]>,
    /// Waiting: `pending[next..len]`, in the order they are mixed.
    next: usize,
    len: usize,
    /// The driver and the rack need the held notes again.
    dirty: bool,
    /// Console lanes given a live note at the last write (to clear them).
    written: u8,
}

impl Default for Monitor {
    fn default() -> Self {
        Self::new()
    }
}

impl Monitor {
    /// Made with the core (its one allocation).
    pub fn new() -> Self {
        Self {
            targets: Targets::NONE,
            held: [Held::default(); HELD],
            n: 0,
            pedal: false,
            serial: 0,
            pending: Box::new([NO_PENDING; PENDING]),
            next: 0,
            len: 0,
            dirty: false,
            written: 0,
        }
    }

    pub fn targets(&self) -> Targets {
        self.targets
    }

    /// Whether any track listens.
    pub fn on(&self) -> bool {
        !self.targets.is_empty()
    }

    pub fn set_targets(&mut self, t: Targets) {
        if t != self.targets {
            self.targets = t;
            self.dirty = true;
        }
    }

    /// The frame of a callback of `frames` frames that started at `t0_ns`,
    /// at which an event played at `at_ns` is mixed: one callback's length
    /// later, and whether it waited longer than that (late: frame 0). One
    /// played in the last sample before the callback goes on its last frame.
    pub fn frame_for(at_ns: u64, t0_ns: u64, frames: u32, rate: u32) -> (u32, bool) {
        let waited = t0_ns as i128 - at_ns as i128;
        let back = (waited * rate as i128).div_euclid(1_000_000_000);
        let f = frames as i128 - back;
        if f < 0 {
            (0, true)
        } else {
            (f.min(frames.saturating_sub(1) as i128) as u32, false)
        }
    }

    /// Queues `e` to be mixed at frame `at` of this callback (frames rise
    /// with the order they come in, or it is put in its place). `Err(false)`:
    /// not a note or the pedal; `Err(true)`: no room (the caller counts it).
    pub fn schedule(&mut self, e: &MidiEvent, at: u32) -> Result<(), bool> {
        let Some(input) = Input::of(e.data()) else { return Err(false) };
        if self.len >= PENDING {
            return Err(true);
        }
        // Insertion from the end: in order unless an earlier frame comes late.
        let mut i = self.len;
        while i > self.next && self.pending[i - 1].at > at {
            self.pending[i] = self.pending[i - 1];
            i -= 1;
        }
        self.pending[i] = Pending { at, input };
        self.len += 1;
        Ok(())
    }

    /// The frame of the next event waiting, if any.
    pub fn next_at(&self) -> Option<u32> {
        (self.next < self.len).then(|| self.pending[self.next].at)
    }

    /// Plays every waiting event at or before frame `f` into the held notes.
    pub fn apply_until(&mut self, f: u32) {
        while self.next < self.len && self.pending[self.next].at <= f {
            let input = self.pending[self.next].input;
            self.next += 1;
            self.input(input);
        }
        if self.next == self.len {
            self.next = 0;
            self.len = 0;
        }
    }

    /// Plays every event still waiting (the end of a callback).
    pub fn apply_all(&mut self) {
        self.apply_until(u32::MAX);
    }

    /// One input, at once.
    pub fn input(&mut self, input: Input) {
        match input {
            Input::On { pitch, volume } => {
                // Striking a held key again starts it again.
                self.remove(pitch);
                if self.n == HELD {
                    self.held.copy_within(1.., 0);
                    self.n -= 1;
                }
                self.serial = self.serial.wrapping_add(1);
                self.held[self.n] = Held { pitch, volume, serial: self.serial, down: true };
                self.n += 1;
            }
            Input::Off { pitch } => {
                let Some(i) = self.held[..self.n].iter().position(|h| h.pitch == pitch && h.down) else { return };
                if self.pedal {
                    self.held[i].down = false;
                } else {
                    self.remove_at(i);
                }
            }
            Input::Pedal(down) => {
                self.pedal = down;
                if !down {
                    let mut k = 0;
                    for i in 0..self.n {
                        if self.held[i].down {
                            self.held[k] = self.held[i];
                            k += 1;
                        }
                    }
                    self.n = k;
                }
            }
        }
        self.dirty = true;
    }

    fn remove(&mut self, pitch: u8) {
        if let Some(i) = self.held[..self.n].iter().position(|h| h.pitch == pitch) {
            self.remove_at(i);
        }
    }

    fn remove_at(&mut self, i: usize) {
        self.held.copy_within(i + 1..self.n, i);
        self.n -= 1;
    }

    /// The notes held now (oldest first), as notes.
    pub fn held(&self) -> impl Iterator<Item = Note> + '_ {
        self.held[..self.n].iter().map(Held::note)
    }

    /// The newest held note: a console channel plays it.
    pub fn newest(&self) -> Option<Note> {
        self.n.checked_sub(1).map(|i| self.held[i].note())
    }

    /// Hands the held notes to the driver (each listening console lane
    /// plays the newest) and to the rack (each listening studio track plays
    /// them all), when they or the targets changed.
    pub fn write(&mut self, driver: &mut Driver, live: &mut LiveNotes) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let newest = self.newest();
        for (lane, live) in driver.live.iter_mut().enumerate() {
            let bit = 1u8 << lane;
            if self.targets.lanes & bit != 0 {
                *live = newest;
            } else if self.written & bit != 0 {
                *live = None;
            }
        }
        self.written = self.targets.lanes;
        let ids = self.targets.studio();
        live.ids[..ids.len()].copy_from_slice(ids);
        live.n_ids = ids.len() as u8;
        for (k, h) in self.held[..self.n].iter().enumerate() {
            live.notes[k] = h.note();
        }
        live.n = self.n as u8;
    }
}

#[cfg(test)]
#[path = "monitor_tests.rs"]
mod tests;
