//! BP1: every browser item that makes sound previews, on every kind of
//! project. Each preview is sent to the real engine core (no audio device)
//! as the app sends it, on a project as File > New makes it, heard as no
//! console (a new project, or the Studio side), the NES and the Famicom with
//! the VRC6; the rendered preview must not be silent.

use std::sync::Arc;
use std::time::Instant;

use engine::core::{Core, Garbage};
use engine::rtrb::{Consumer, Producer, RingBuffer};
use engine::{Command, Shared};

use crate::preview::{audition_pitch, needs_vrc6};
use crate::state::Arrangement;
use crate::target::Target;
use crate::tracks;

/// -60 dBFS: well below any preset's level (`docs/audio/presets/levels.md`),
/// well above the silence a voice that doesn't sound leaves.
const FLOOR: f64 = 1e-3;

/// Callbacks of 512 frames a preview renders (about a quarter second).
const BLOCKS: usize = 24;

fn core() -> (Box<Core>, Producer<Command>, Consumer<Garbage>) {
    let (tx, rx) = RingBuffer::new(64);
    let (gtx, grx) = RingBuffer::new(16);
    (Core::new(48_000, rx, gtx, Arc::new(Shared::default()), Instant::now()), tx, grx)
}

/// The RMS of `cmds` rendered from a new core, after the setup the app
/// sends for a project heard as `heard`.
fn rms(a: &Arrangement, heard: Target, cmds: Vec<Command>) -> f64 {
    let (mut c, mut tx, _grx) = core();
    let audible = vec![true; a.lanes.len()];
    let setup = [Command::Vrc6(heard.vrc6()), Command::LaneGains(a.gains(heard)), Command::Mute(tracks::console_mute(a, heard, &audible)), Command::Solo(0)];
    for cmd in setup.into_iter().chain(cmds) {
        assert!(tx.push(cmd).is_ok());
    }
    let mut out = vec![0f32; 512 * 2];
    let (mut sum, mut n) = (0f64, 0usize);
    for _ in 0..BLOCKS {
        c.process(&mut out, 2, 30_000_000);
        sum += out.iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>();
        n += out.len();
    }
    (sum / n as f64).sqrt()
}

/// A preset's preview on `lane`, as `AppState::audition` sends it: the song
/// carrying it, the VRC6 if the lane needs it (`fixed: false` leaves that
/// out, as before BP1), then the note.
fn preset_rms(a: &mut Arrangement, heard: Target, p: usize, lane: usize, fixed: bool) -> f64 {
    let pr = crate::user_presets::view(p, &[]).expect("a factory preset");
    a.audition = Some(pr.inst);
    let mut cmds = vec![Command::Song(Box::new(a.song_snapshot(heard, 1)))];
    if fixed && needs_vrc6(lane, heard) {
        cmds.push(Command::Vrc6(true));
    }
    cmds.push(Command::Audition { lane: lane as u8, pitch: audition_pitch(lane) });
    rms(a, heard, cmds)
}

/// The lanes a preset can preview on: its own voice's, and every channel it
/// suits (the selected track's, when it fits).
fn lanes(p: usize) -> Vec<usize> {
    let pr = crate::user_presets::view(p, &[]).unwrap();
    let mut l: Vec<usize> = (0..engine::LANES).filter(|&c| pr.fits(c)).collect();
    if !l.contains(&pr.voice.lane()) {
        l.push(pr.voice.lane());
    }
    l
}

const HEARD: [Target; 3] = [Target::None, Target::Nes2A03, Target::FamicomVrc6];

#[test]
fn every_factory_preset_previews_on_every_project() {
    let mut a = Arrangement::new_project();
    let mut silent = Vec::new();
    let mut checked = 0;
    for heard in HEARD {
        for p in 0..crate::bank::len() {
            for lane in lanes(p) {
                let r = preset_rms(&mut a, heard, p, lane, true);
                checked += 1;
                if r < FLOOR {
                    silent.push(format!("{} on lane {lane}, heard {heard:?}: rms {r:.2e}", crate::bank::get(p).unwrap().name));
                }
            }
        }
    }
    eprintln!("BP1: {checked} preset previews checked, {} silent", silent.len());
    assert!(silent.is_empty(), "silent previews:\n{}", silent.join("\n"));
}

/// The cause, kept as a check: without the VRC6 turned on for it, a VRC6
/// sound previews nothing on a project that doesn't hear the VRC6 (the
/// owner's list: Suspended Shimmer Arp, Major Seventh Arp, Dominant Arp,
/// Slow Minor Arp, Detuned Chord Arp).
#[test]
fn the_owners_silent_arps_were_vrc6_sounds_on_a_project_without_it() {
    let mut a = Arrangement::new_project();
    for name in ["Suspended Shimmer Arp", "Major Seventh Arp", "Dominant Arp", "Slow Minor Arp", "Detuned Chord Arp"] {
        let p = (0..crate::bank::len()).find(|&p| crate::bank::get(p).unwrap().name == name).expect(name);
        let pr = crate::user_presets::view(p, &[]).unwrap();
        let lane = pr.voice.lane();
        assert!(lane >= chip::driver::LANE_V1, "{name}: a VRC6 voice");
        for heard in [Target::None, Target::Nes2A03] {
            let before = preset_rms(&mut a, heard, p, lane, false);
            let after = preset_rms(&mut a, heard, p, lane, true);
            eprintln!("BP1: {name}, heard {heard:?}: rms before {before:.2e}, after {after:.2e}");
            assert!(before < FLOOR / 100.0, "{name} {heard:?}: silent before ({before:.2e})");
            assert!(after > FLOOR, "{name} {heard:?}: sounds now ({after:.2e})");
        }
    }
}

#[test]
fn every_built_in_sample_previews_on_every_project() {
    let a = Arrangement::new_project();
    for heard in HEARD {
        for i in 0..chip::samples::BUILTIN_COUNT {
            // The browser's sample row: `views/browser.rs`, `select`.
            let cmds = vec![Command::Song(Box::new(a.song_snapshot(heard, 1))), Command::Preview { lane: chip::driver::LANE_DMC as u8, note: Some(((36 + i) as u8, None)) }];
            let r = rms(&a, heard, cmds);
            assert!(r > FLOOR, "sample {i}, heard {heard:?}: rms {r:.2e}");
        }
    }
}
