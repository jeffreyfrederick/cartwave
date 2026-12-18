//! TB1 (owner's note 9): a track is armed, the song plays, notes come in
//! and Record is off: the status line says once per play that nothing is
//! being kept, and how to keep it.
//!
//! The reference records only with its Record button (manual §19.3.1) and
//! offers a Capture button for what was played without it (§19.10); it
//! shows no message. The message is ours; since CM1 it points at Capture.

use crate::shortcuts::{self, Action};

/// The status line's words.
pub fn text() -> String {
    format!("Not recording. Capture keeps what you just played; Record ({}) records from now.", shortcuts::label(Action::Record))
}

/// Whether the message was said in this play.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hint {
    said: bool,
}

impl Hint {
    /// Once per tick: while the song is stopped the next play may say it again.
    pub fn tick(&mut self, playing: bool) {
        if !playing {
            self.said = false;
        }
    }

    /// A note came in (a port's or the Computer MIDI Keyboard's). True when
    /// the status line should say `text()` now: the song plays, a track is
    /// armed, Record is off (neither recording nor waiting) and it wasn't
    /// said yet in this play.
    pub fn note(&mut self, playing: bool, armed: bool, record_on: bool) -> bool {
        if playing && armed && !record_on && !self.said {
            self.said = true;
            return true;
        }
        false
    }
}
