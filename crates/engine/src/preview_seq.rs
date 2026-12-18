//! A browser preview that is more than one held note (BP2): a clip, a band
//! preset, a MIDI effect through a default instrument. The UI builds the
//! notes (its own thread, its own allocation) and sends them boxed
//! (`Command::PreviewSeq`); the audio thread only walks them.
//!
//! The rules of the audio thread (RC2/RC4): no allocation, no lock, no free.
//! The core keeps the box it was given until a newer `PreviewSeq` replaces it
//! and the old one goes back to the UI as garbage; a finished, stopped or
//! cleared sequence only stops being walked. A sequence plays only while the
//! transport is stopped, through the driver's preview notes (`Driver::preview`),
//! so it never reaches the song, a render or an export.

/// One step of a preview: at `at_us` microseconds from its start, `lane`
/// starts `note` (pitch, volume) on bank instrument `inst`
/// (`chip::instrument::NONE`: the lane's), or releases (`None`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeqEvent {
    pub at_us: u32,
    pub lane: u8,
    pub note: Option<(u8, Option<u8>)>,
    pub inst: u8,
}

/// A preview's notes, in time order, and where it ends (every lane it used
/// is released there).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PreviewSeq {
    pub events: Vec<SeqEvent>,
    pub end_us: u32,
    /// It plays on the VRC6 (the engine turns the chip on while it plays).
    pub vrc6: bool,
    /// Walking state (the audio thread's): the next event and the time.
    next: usize,
    pos_us: u64,
    done: bool,
}

impl PreviewSeq {
    /// `events` sorted by time (stable: same-time events keep their order).
    pub fn new(mut events: Vec<SeqEvent>, end_us: u32, vrc6: bool) -> Self {
        events.sort_by_key(|e| e.at_us);
        Self { events, end_us, vrc6, next: 0, pos_us: 0, done: false }
    }

    /// The lanes it plays on (bit per lane).
    pub fn lanes(&self) -> u8 {
        self.events.iter().fold(0u8, |m, e| m | 1u8.checked_shl(e.lane as u32).unwrap_or(0))
    }

    pub fn done(&self) -> bool {
        self.done
    }

    /// Stops walking it (Play, a newer preview, a release).
    pub fn finish(&mut self) {
        self.done = true;
    }

    /// The events due before the next `us` microseconds, each given to `f`,
    /// then the time moves on. Returns true when the end is reached (once).
    pub fn step(&mut self, us: u64, mut f: impl FnMut(&SeqEvent)) -> bool {
        if self.done {
            return false;
        }
        let until = self.pos_us + us;
        while let Some(e) = self.events.get(self.next) {
            if e.at_us as u64 >= until {
                break;
            }
            f(e);
            self.next += 1;
        }
        self.pos_us = until;
        if self.pos_us >= self.end_us as u64 {
            self.done = true;
            return true;
        }
        false
    }
}
