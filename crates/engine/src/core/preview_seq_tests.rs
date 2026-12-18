//! BP2: the browser's longer previews on the audio thread: walked while
//! stopped without allocating (the checker aborts a debug test that does),
//! each note at its time on its lane and instrument, released at the end;
//! Play, a preset's audition and a newer preview stop it; the replaced box
//! goes back as garbage; the VRC6 is on only while one that needs it plays.

use super::*;
use crate::preview_seq::{PreviewSeq, SeqEvent};
use chip::instrument::NONE;

const BLOCK: usize = 480; // 10 ms at 48 kHz

fn core() -> (Box<Core>, Producer<Command>, Consumer<Garbage>, Arc<Shared>) {
    let (tx, rx) = rtrb::RingBuffer::new(64);
    let (gtx, grx) = rtrb::RingBuffer::new(4);
    let shared = Arc::new(Shared::default());
    (Core::new(48_000, rx, gtx, shared.clone(), Instant::now()), tx, grx, shared)
}

/// `n` callbacks of 10 ms; the left channel.
fn pull(c: &mut Core, n: usize) -> Vec<f32> {
    let mut out = vec![0f32; BLOCK * 2];
    let mut all = Vec::new();
    for _ in 0..n {
        c.process(&mut out, 2, 30_000_000);
        all.extend(out.iter().step_by(2));
    }
    all
}

fn ev(at_ms: u32, lane: u8, note: Option<u8>, inst: u8) -> SeqEvent {
    SeqEvent { at_us: at_ms * 1000, lane, note: note.map(|p| (p, None)), inst }
}

fn seq(events: Vec<SeqEvent>, end_ms: u32, vrc6: bool) -> Command {
    Command::PreviewSeq(Some(Box::new(PreviewSeq::new(events, end_ms * 1000, vrc6))))
}

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|&v| v as f64 * v as f64).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

#[test]
fn a_sequence_plays_each_note_at_its_time_then_ends() {
    let (mut c, mut tx, _g, shared) = core();
    tx.push(seq(vec![ev(0, 0, Some(60), NONE), ev(200, 0, None, NONE), ev(300, 2, Some(48), NONE)], 500, false)).ok().unwrap();
    let a = pull(&mut c, 15);
    assert_eq!(shared.note_ons[0].load(Ordering::Relaxed), 1, "pulse at 0 ms");
    assert_eq!(shared.note_ons[2].load(Ordering::Relaxed), 0, "triangle not before 300 ms");
    assert!(rms(&a) > 1e-3);
    pull(&mut c, 20);
    assert_eq!(shared.note_ons[2].load(Ordering::Relaxed), 1, "triangle at 300 ms");
    pull(&mut c, 30);
    assert!(c.mix.player.driver.preview.iter().all(|p| p.is_none()), "released at the end");
    assert!(c.preview_seq.as_ref().is_some_and(|s| s.done()), "kept, not freed");
}

#[test]
fn play_an_audition_or_a_newer_preview_stops_it_and_the_old_box_is_garbage() {
    let (mut c, mut tx, mut g, _) = core();
    let long = || seq(vec![ev(0, 0, Some(60), NONE), ev(0, 1, Some(64), NONE)], 10_000, false);
    tx.push(long()).ok().unwrap();
    pull(&mut c, 5);
    tx.push(Command::Play).ok().unwrap();
    pull(&mut c, 1);
    assert!(c.preview_seq.as_ref().unwrap().done(), "Play");
    tx.push(Command::Stop).ok().unwrap();
    tx.push(long()).ok().unwrap();
    pull(&mut c, 5);
    assert!(matches!(g.pop(), Ok(Garbage::PreviewSeq(_))), "the replaced one back to the UI");
    assert!(c.mix.player.driver.preview[1].is_some());
    tx.push(Command::Audition { lane: 0, pitch: 62 }).ok().unwrap();
    pull(&mut c, 1);
    assert!(c.preview_seq.as_ref().unwrap().done(), "an audition");
    assert!(c.mix.player.driver.preview[1].is_none(), "its lanes released");
    assert!(c.mix.player.driver.preview[0].is_some(), "the audition plays");
    tx.push(Command::PreviewSeq(None)).ok().unwrap();
    pull(&mut c, 1);
    assert!(c.preview_seq.is_none());
}

#[test]
fn a_vrc6_preview_turns_the_chip_on_only_while_it_plays() {
    let (mut c, mut tx, _g, _) = core();
    tx.push(Command::Vrc6(false)).ok().unwrap();
    tx.push(seq(vec![ev(0, chip::driver::LANE_SAW as u8, Some(48), NONE)], 300, true)).ok().unwrap();
    let a = pull(&mut c, 20);
    assert!(rms(&a) > 1e-3, "the saw sounds on a project without the VRC6");
    assert!(c.mix.player.driver.vrc6);
    pull(&mut c, 20);
    assert!(!c.mix.player.driver.vrc6, "back off at the end");
    // Play while one plays: off before the transport starts.
    tx.push(seq(vec![ev(0, chip::driver::LANE_SAW as u8, Some(48), NONE)], 5_000, true)).ok().unwrap();
    pull(&mut c, 2);
    assert!(c.mix.player.driver.vrc6);
    tx.push(Command::Play).ok().unwrap();
    pull(&mut c, 1);
    assert!(!c.mix.player.driver.vrc6, "Play");
}

/// A note that names its instrument plays it: bit for bit the audition of
/// that instrument. A note with `NONE` plays the lane's, as before.
#[test]
fn a_note_plays_the_instrument_it_names() {
    let find = |n: &str| chip::presets::find(n).unwrap().inst;
    let song = |preview: u8| {
        let s = SongSnapshot::build(std::iter::empty::<crate::song::ClipInput>(), 1);
        Command::Song(Box::new(s.with_instruments(vec![find("Snare"), find("Flute")], [0; LANES], preview)))
    };
    let run = |cmds: Vec<Command>| {
        let (mut c, mut tx, _g, _) = core();
        for cmd in cmds {
            tx.push(cmd).ok().unwrap();
        }
        pull(&mut c, 30)
    };
    let named = run(vec![song(NONE), seq(vec![ev(0, 0, Some(60), 1)], 5_000, false)]);
    let audition = run(vec![song(1), Command::Audition { lane: 0, pitch: 60 }]);
    let lanes = run(vec![song(NONE), seq(vec![ev(0, 0, Some(60), NONE)], 5_000, false)]);
    assert!(rms(&named) > 1e-3);
    assert!(named == audition, "the named instrument");
    assert!(named != lanes, "not the lane's");
}

#[test]
fn a_count_in_stops_the_preview_and_one_started_during_it_ends_with_the_count_in() {
    // RC8 with BP2: a count-in leads into Play, so it ends the preview as
    // Play does; a preview started while it counts ends on the frame the
    // song starts.
    let (mut c, mut tx, _g, _) = core();
    let long = || seq(vec![ev(0, 0, Some(60), NONE), ev(0, 1, Some(64), NONE)], 10_000, false);
    tx.push(Command::Bpm(120.0)).ok().unwrap();
    tx.push(long()).ok().unwrap();
    pull(&mut c, 5);
    assert!(c.mix.player.driver.preview[1].is_some());
    tx.push(Command::PlayCountIn(1)).ok().unwrap();
    pull(&mut c, 1);
    assert!(c.metronome().counting());
    assert!(c.preview_seq.as_ref().unwrap().done(), "the count-in ended it");
    assert!(c.mix.player.driver.preview.iter().all(|p| p.is_none()), "its lanes released");
    tx.push(long()).ok().unwrap();
    pull(&mut c, 5);
    assert!(c.mix.player.driver.preview[1].is_some(), "a preview walks during the count-in (stopped)");
    // One 4/4 bar at 120 BPM: 2 s = 200 callbacks; it started 6 callbacks ago.
    pull(&mut c, 200);
    assert!(!c.metronome().counting() && c.mix.player.playing(), "the song plays");
    assert!(c.preview_seq.as_ref().unwrap().done(), "ended when the song started");
    assert!(c.mix.player.driver.preview.iter().all(|p| p.is_none()));
}
