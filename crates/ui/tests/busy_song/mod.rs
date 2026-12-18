//! A 2A03 song over the engine's peak budget (phase A spec §6.3: 4,000 cycles
//! since the owner's d-2026-12-13-3; BG1). No corpus song is over it (the
//! busiest, `at04`, needs 3,124), so the tests build one: `at04` with the
//! busiest fitting sound on each of its first four parts. Measured (BG1): the
//! cartridge needs 4,107 cycles on frame 3,871, its NSF 3,910 (the file
//! fits); the parts, clips and notes are `at04`'s, so its three VRC6 parts
//! still have no voice.

use std::path::Path;

use ui::file::{self, Project};
use ui::instruments::LaneInstrument;

/// The sounds, per part (Pulse 1, Pulse 2, Triangle, Noise).
pub const SOUNDS: [&str; 4] = ["Pan Pipe", "Pan Pipe", "Jump", "Kick"];

pub fn at04() -> Project {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/batch4a/suites/old/shell/at04.chipdaw");
    file::load(&path).unwrap()
}

/// `at04` with [`SOUNDS`]: over the 2A03's budget as a cartridge, within it as an NSF.
pub fn busy_at04() -> Project {
    let mut p = at04();
    for (lane, name) in SOUNDS.into_iter().enumerate() {
        assert!(p.arrangement.instruments.set_lane(lane, LaneInstrument::named(name)), "{name} on part {lane}");
    }
    p
}
