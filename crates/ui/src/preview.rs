//! Browser previews (BP1): what a selected item plays, and the chip it needs.
//!
//! A preset previews on a console channel of the engine's chip. The VRC6
//! channels (two pulses and the saw) only sound while the engine has the
//! VRC6 on, which it has only for a "Famicom + VRC6" project on the NES side.
//! Every other project (File > New makes a project with no console, and the
//! Studio side hears none) had its VRC6 sounds preview nothing. A preview that
//! needs the VRC6 now turns it on for itself; it goes back to what the project
//! hears before the song plays and before a preview that doesn't need it
//! (not on the release, so the sound's own release isn't cut off).

use crate::target::Target;
use crate::AppState;
use engine::Command;

/// Whether a preview on console channel `lane` needs the VRC6 turned on for
/// it, with the engine hearing `heard`.
pub(crate) fn needs_vrc6(lane: usize, heard: Target) -> bool {
    lane >= chip::driver::LANE_V1 && !heard.vrc6()
}

/// The note a preset previews on `lane`: a middle C, an octave lower on the
/// triangle (its bass range), the snare zone of the drum kits on the noise.
pub(crate) fn audition_pitch(lane: usize) -> u8 {
    match lane {
        chip::driver::LANE_TRI => 48,
        chip::driver::LANE_NOISE => 56,
        _ => 60,
    }
}

impl AppState {
    /// Before a preview on `lane`: the VRC6 on if it needs it, else back to
    /// what the project hears.
    pub(crate) fn preview_chip(&mut self, lane: usize) {
        if needs_vrc6(lane, self.heard_target()) {
            // Sent every time: a side or target switch since may have turned
            // it off again.
            self.preview_vrc6 = true;
            self.send(Command::Vrc6(true));
        } else {
            self.preview_chip_off();
        }
    }

    /// The engine's VRC6 back to what the project hears, if a preview turned
    /// it on.
    pub(crate) fn preview_chip_off(&mut self) {
        if std::mem::take(&mut self.preview_vrc6) {
            let on = self.heard_target().vrc6();
            if let Some(e) = self.engine.as_mut() {
                e.send(Command::Vrc6(on));
            }
        }
    }
}
