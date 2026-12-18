//! BP2: every clip, band preset and MIDI effect in the browser previews, on
//! every kind of project. Each sequence goes to the real engine core (no
//! audio device) as the app sends it (the song with the preview's
//! instruments added, then `Command::PreviewSeq`), on a project as File >
//! New makes it, heard as no console, the NES and the Famicom with the VRC6.
//! Every channel the preview uses must start a note, and the whole preview
//! must not be silent. Audio effects make no sound of their own: no preview.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

use engine::core::Core;
use engine::rtrb::RingBuffer;
use engine::{Command, Shared};

use crate::bank::{self, Item};
use crate::preview_seq_ui::{add_instruments, plan, to_seq};
use crate::state::Arrangement;
use crate::target::Target;
use crate::tracks;

/// -60 dBFS (as BP1's preset check).
const FLOOR: f64 = 1e-3;
const BPM: f32 = 120.0;
const HEARD: [Target; 3] = [Target::None, Target::Nes2A03, Target::FamicomVrc6];

/// (RMS, note-ons per lane) of `item`'s preview on a new project heard as
/// `heard`.
fn render(item: Item, heard: Target) -> (f64, [u32; 8], u8) {
    let a = Arrangement::new_project();
    let p = plan(item, BPM).expect("a sequence");
    let mut snap = a.song_snapshot(heard, 1);
    let at = add_instruments(&mut snap, &p);
    let seq = to_seq(&p, &at, BPM);
    let (lanes, end_us) = (seq.lanes(), seq.end_us);
    let (mut tx, rx) = RingBuffer::new(64);
    let (gtx, _grx) = RingBuffer::new(16);
    let shared = Arc::new(Shared::default());
    let mut c = Core::new(48_000, rx, gtx, shared.clone(), Instant::now());
    let audible = vec![true; a.lanes.len()];
    let cmds = [
        Command::Vrc6(heard.vrc6()),
        Command::LaneGains(a.gains(heard)),
        Command::Mute(tracks::console_mute(&a, heard, &audible)),
        Command::Solo(0),
        Command::Song(Box::new(snap)),
        Command::PreviewSeq(Some(Box::new(seq))),
    ];
    for cmd in cmds {
        assert!(tx.push(cmd).is_ok());
    }
    let blocks = (end_us as usize * 48 / 1000) / 512 + 2;
    let mut out = vec![0f32; 512 * 2];
    let (mut sum, mut n) = (0f64, 0usize);
    for _ in 0..blocks {
        c.process(&mut out, 2, 30_000_000);
        sum += out.iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>();
        n += out.len();
    }
    let ons = std::array::from_fn(|l| shared.note_ons[l].load(Ordering::Relaxed));
    ((sum / n as f64).sqrt(), ons, lanes)
}

fn items() -> Vec<(Item, String)> {
    let mut v: Vec<(Item, String)> = (0..bank::PHRASES.len()).map(|i| (Item::Clip(i), format!("clip {}", bank::PHRASES[i].name))).collect();
    v.extend((0..chip::presets::LAYOUTS.len()).map(|i| (Item::Band(i), format!("band {}", chip::presets::LAYOUTS[i].name))));
    v.extend(crate::devices::Kind::ALL.iter().filter(|k| k.is_midi()).map(|&k| (bank::device_item(k), format!("MIDI effect {}", k.name()))));
    v
}

#[test]
fn every_clip_band_and_midi_effect_previews_on_every_project() {
    let mut bad = Vec::new();
    let mut checked = 0;
    for (item, name) in items() {
        for heard in HEARD {
            let (rms, ons, lanes) = render(item, heard);
            checked += 1;
            let mute: Vec<usize> = (0..8).filter(|&l| lanes & (1 << l) != 0 && ons[l] == 0).collect();
            eprintln!("BP2: {name}, heard {heard:?}: rms {rms:.2e}, lanes {lanes:08b}, silent lanes {mute:?}");
            if rms < FLOOR || !mute.is_empty() {
                bad.push(format!("{name} {heard:?}: rms {rms:.2e}, lanes that never started {mute:?}"));
            }
        }
    }
    eprintln!("BP2: {checked} sequence previews checked, {} silent", bad.len());
    assert!(bad.is_empty(), "silent previews:\n{}", bad.join("\n"));
}

#[test]
fn audio_effects_have_no_preview() {
    for &k in crate::devices::Kind::ALL.iter().filter(|k| !k.is_midi()) {
        assert!(plan(bank::device_item(k), BPM).is_none(), "{}", k.name());
    }
}

/// The MIDI effects are heard: the arp steps through the held chord (more
/// notes start than were held), the Chord adds its +4 and +7 (three
/// channels), the Scale bends the chromatic run (fewer distinct pitches).
#[test]
fn each_midi_effect_changes_its_input() {
    use crate::devices::{Kind, MidiKind};
    let notes = |m| plan(bank::device_item(Kind::Midi(m)), BPM).unwrap().notes;
    assert!(notes(MidiKind::ChipArp).len() > 3, "arp steps");
    let chord = notes(MidiKind::Chord);
    assert_eq!(chord.len(), 6, "two notes, each with two added");
    assert!(chord.iter().any(|n| n.2 == chip::driver::LANE_TRI), "spread over three channels");
    let mut pitches: Vec<u8> = notes(MidiKind::Scale).iter().map(|n| n.3).collect();
    pitches.dedup();
    assert!(pitches.len() < 8, "the run bent to the scale: {pitches:?}");
}
