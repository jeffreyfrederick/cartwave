//! NM1 (owner's decision d-2026-12-13-9 on AUD2): the NES mark goes on the
//! note the NES actually drops or can't play as written, proved from the
//! rendered audio, not from the code.
//!   cargo test -p ui --test nm1_heard_notes_tests -- --nocapture
//!
//! Two witnesses:
//! - **The stand-in song** (the AUD2 song: the demo band with the notes AUD2
//!   added, built here the same way), rendered offline on NES + CHIP. A note
//!   the NES drops is one whose removal leaves the audio bit-identical; a
//!   note cut short is one whose trimming to the next note's start leaves it
//!   bit-identical; the note that is heard changes the audio when removed.
//! - **One pulse voice alone**, where the pitch heard is measured from the
//!   audio (autocorrelation): which of two notes sounds, in each case.
//!
//! Each case then checks the marks: the note that isn't heard as written is
//! marked, the one heard is not.

use std::sync::Arc;

use ui::checker::adapter::check_project;
use ui::file::{self, Project};
use ui::nes_marks;
use ui::parts::Side;
use ui::state::{Clip, Target, PPQ, TICKS_PER_BAR};

const RATE: f64 = ui::export::SAMPLE_RATE as f64;

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn note(id: u32, start: u32, len: u32, pitch: u8) -> ui::notes::Note {
    ui::notes::Note { id, start, len, pitch, volume: None, fx: Default::default() }
}

/// The melody clip ("Intro Lead", Pulse 1) and the drum clip ("Hat Roll",
/// Noise) of the stand-in song.
const MELODY: u32 = 1;
const DRUMS: u32 = 19;

/// The AUD2 stand-in song: melody note 22 (F#4) starts while note 4 (D4) holds; note 23
/// (G4) starts with note 1 (E4); note 24 is G1, below the pulse's range.
/// Drums: note 24 (a kick, 40) starts with note 3 (a snare, 60); note 25
/// holds while note 5 (a kick) starts. Saved and opened again, as the app
/// opens the file AUD2 wrote: opening sorts a clip's notes by start, then
/// pitch (`notes::sort_poly`), so of two notes on one start the higher is
/// the later one in the list, the one the console plays.
fn stand_in() -> Project {
    let mut p = file::load(&root().join("docs/songs/v13/demo_band.cartwave")).expect("demo band");
    let m = p.arrangement.clip_mut(MELODY).unwrap();
    m.notes.extend([note(22, 1920, 480, 66), note(23, 0, 240, 67), note(24, 2400, 480, 31)]);
    m.next_note_id = 25;
    let d = p.arrangement.clip_mut(DRUMS).unwrap();
    d.notes.extend([note(24, 960, 240, 40), note(25, 1680, 480, 52)]);
    d.next_note_id = 26;
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("nm1-stand-in-{}.cartwave", std::process::id()));
    file::save(&p, &path).unwrap();
    let p = file::load(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    p
}

/// The song from its start for `secs`, mono, as the WAV export renders it.
fn render(p: &Project, secs: f64) -> Vec<f32> {
    ui::export::render_limited(p, secs)
}

fn edited(p: &Project, clip: u32, f: impl FnOnce(&mut Clip)) -> Project {
    let mut q = p.clone();
    f(q.arrangement.clip_mut(clip).unwrap());
    q
}

fn without(p: &Project, clip: u32, id: u32) -> Project {
    edited(p, clip, |c| c.notes.retain(|n| n.id != id))
}

fn trimmed(p: &Project, clip: u32, id: u32, len: u32) -> Project {
    edited(p, clip, |c| c.notes.iter_mut().filter(|n| n.id == id).for_each(|n| n.len = len))
}

/// Samples that differ, and the largest difference.
fn diff(a: &[f32], b: &[f32]) -> (usize, f32) {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).fold((0, 0f32), |(n, m), (x, y)| if x != y { (n + 1, m.max((x - y).abs())) } else { (n, m) })
}

/// What the marks say about note `id` of `clip` on the NES side, and on
/// the Studio side (always nothing).
fn mark(p: &Project, clip: u32, id: u32) -> (Option<String>, Option<String>) {
    let c = check_project(&p.arrangement, p.target, 0.0, true);
    let nes = nes_marks::of(&p.arrangement, &c, p.target, Side::Nes);
    let studio = nes_marks::of(&p.arrangement, &c, p.target, Side::Studio);
    (nes.why(clip, id).map(str::to_string), studio.why(clip, id).map(str::to_string))
}

/// The notes the checker's N-01 findings point at, as Details' Go to opens
/// them (`checker::panel::jump_of`): (clip, note).
fn n01_targets(p: &Project) -> Vec<(u32, u32)> {
    let c = check_project(&p.arrangement, p.target, 0.0, true);
    (0..c.report.findings.len())
        .filter(|&i| c.report.findings[i].rule == ui::checker::Rule::N01)
        .filter_map(|i| ui::checker::panel::jump_of(&c, i).and_then(|j| j.note))
        .collect()
}

/// Writes `x` as a WAV to `NM1_WAV_DIR` when set (the listening copy).
fn keep(name: &str, x: &[f32]) {
    if let Ok(dir) = std::env::var("NM1_WAV_DIR") {
        let path = std::path::Path::new(&dir).join(format!("{name}.wav"));
        ui::export::write_wav_ch(x, 1, &path).unwrap();
    }
}

/// The stand-in song, case by case: the audio says which note is heard, and
/// the mark sits on the other one.
#[test]
fn the_mark_sits_on_the_note_the_rendered_audio_leaves_out() {
    let p = stand_in();
    assert_ne!(p.target, Target::None, "the song is on a console");
    // Long enough for the drum clip's bar (bar 3, ends by 4.2 s at 150 BPM).
    let secs = 4.5;
    let full = render(&p, secs);
    keep("stand-in", &full);
    assert!(full.iter().any(|v| v.abs() > 0.01), "the song is heard");

    // (case, clip, the note not heard as written, how it's left out, the note heard)
    enum Out {
        Dropped,
        CutTo(u32),
    }
    let cases = [
        ("melody, two notes start together (E4 with G4)", MELODY, 1, Out::Dropped, Some(23)),
        ("melody, overlap (D4 held while F#4 starts)", MELODY, 4, Out::CutTo(1920 - 1440), Some(22)),
        ("melody, out of range (G1 on the pulse)", MELODY, 24, Out::Dropped, None),
        ("drums, two hits start together (kick with snare)", DRUMS, 24, Out::Dropped, Some(3)),
        ("drums, overlap (hit 25 held while kick 5 starts)", DRUMS, 25, Out::CutTo(1920 - 1680), Some(5)),
    ];
    for (case, clip, lost, how, heard) in cases {
        // The note not heard as written: removing (or trimming) it changes nothing.
        let alt = match how {
            Out::Dropped => without(&p, clip, lost),
            Out::CutTo(len) => trimmed(&p, clip, lost, len),
        };
        let (n, m) = diff(&full, &render(&alt, secs));
        let what = match how {
            Out::Dropped => "removed".to_string(),
            Out::CutTo(len) => format!("trimmed to {len} ticks"),
        };
        println!("{case}: note {lost} {what}: {n} samples differ (max {m})");
        assert_eq!(n, 0, "{case}: note {lost} is not heard as written, so {what} the audio is the same");
        // The note heard: removing it changes the audio.
        if let Some(h) = heard {
            let gone = render(&without(&p, clip, h), secs);
            let (n, m) = diff(&full, &gone);
            println!("{case}: note {h} removed: {n} samples differ (max {m})");
            assert!(n > 1000 && m > 0.01, "{case}: note {h} is heard");
            if let Out::CutTo(_) = how {
                // The cut note is heard too, only shorter than written.
                let (n, _) = diff(&full, &render(&without(&p, clip, lost), secs));
                println!("{case}: note {lost} removed: {n} samples differ (it sounds until it's cut)");
                assert!(n > 1000, "{case}: note {lost} sounds until it's cut");
            }
        }
        // The marks agree: on the note left out, not on the note heard; none
        // on the Studio side.
        let (nes, studio) = mark(&p, clip, lost);
        println!("{case}: mark on note {lost}: {nes:?}");
        assert!(nes.is_some(), "{case}: note {lost} is marked");
        assert_eq!(studio, None, "{case}: the Studio side shows no marks");
        if let Some(h) = heard {
            assert_eq!(mark(&p, clip, h).0, None, "{case}: note {h}, the one heard, is not marked");
        }
        // The checker's finding (Details, Go to) points at the same note as
        // the mark, never at the note heard (NM1 follow-up). Out of range is
        // N-02's, not N-01's.
        let go = n01_targets(&p);
        if heard.is_some() {
            println!("{case}: N-01 Go to targets {go:?}");
            assert!(go.contains(&(clip, lost)), "{case}: N-01's Go to opens note {lost}: {go:?}");
        }
        if let Some(h) = heard {
            assert!(!go.contains(&(clip, h)), "{case}: N-01 points at note {h}, the one heard: {go:?}");
        }
    }
    // Every N-01 finding on a note is a note the piano roll marks, and every
    // note marked for a chord or hits row has its N-01 finding: one source.
    let c = check_project(&p.arrangement, p.target, 0.0, true);
    let nes = nes_marks::of(&p.arrangement, &c, p.target, Side::Nes);
    let go = n01_targets(&p);
    for &(clip, id) in &go {
        assert!(nes.why(clip, id).is_some(), "N-01 on note {id} of clip {clip} has no mark");
    }
    let chordy = |w: &str| w.starts_with("Chords") || w.starts_with("A chord") || w.starts_with("Hits");
    for clip in [MELODY, DRUMS] {
        for &id in nes.marked(clip) {
            if nes.why(clip, id).is_some_and(chordy) {
                assert!(go.contains(&(clip, id)), "note {id} of clip {clip} is marked for a chord but has no N-01");
            }
        }
    }
}

/// Pulse 1 alone on the NES, 120 BPM, no loop, with `notes`.
fn pulse_song(notes: Vec<ui::notes::Note>) -> Project {
    let mut p = Project::new_empty();
    p.bpm = 120.0;
    p.target = Target::Nes2A03;
    p.loop_on = false;
    p.loop_end_ticks = 4 * TICKS_PER_BAR;
    p.arrangement.clips.clear();
    p.arrangement.lanes[0].channel = Some(0);
    let next = notes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
    let mut c = Clip::new(900, 0, 0, 4 * TICKS_PER_BAR, "proof".into(), notes);
    c.next_note_id = next;
    p.arrangement.clips.push(Arc::new(c));
    p
}

/// The pitch heard in `x` (MIDI note number, rounded), by autocorrelation;
/// `None` when silent.
fn pitch(x: &[f32]) -> Option<f64> {
    let mean = x.iter().sum::<f32>() / x.len() as f32;
    let y: Vec<f32> = x.iter().map(|v| v - mean).collect();
    let energy: f32 = y.iter().map(|v| v * v).sum();
    if energy / (y.len() as f32) < 1e-6 {
        return None;
    }
    let (lo, hi) = ((RATE / 2000.0) as usize, (RATE / 30.0) as usize);
    let n = y.len() - hi;
    let r: Vec<f32> = (lo..hi).map(|lag| (0..n).map(|i| y[i] * y[i + lag]).sum::<f32>()).collect();
    let best = r.iter().cloned().fold(f32::MIN, f32::max);
    // The shortest lag within 5 % of the best: the period, not a multiple.
    let lag = lo + r.iter().position(|&v| v >= 0.95 * best)?;
    let f = RATE / lag as f64;
    Some(69.0 + 12.0 * (f / 440.0).log2())
}

/// The pitch heard from `beat` + 0.1 to + 0.4 beat (120 BPM: 0.5 s a beat).
fn heard_at(x: &[f32], beat: f64) -> Option<f64> {
    let a = ((beat + 0.1) * 0.5 * RATE) as usize;
    let b = ((beat + 0.4) * 0.5 * RATE) as usize;
    pitch(&x[a..b])
}

/// One pulse voice: the pitch measured from the audio is the unmarked note's
/// in every case; the marked one is never heard where it was written.
#[test]
fn on_one_pulse_voice_the_pitch_heard_is_the_unmarked_notes() {
    let b = PPQ;
    let p = pulse_song(vec![
        // Beat 0: E4 written first, then G4, both at one start.
        note(1, 0, b, 64),
        note(2, 0, b, 67),
        // Beat 2: G4 written first, then E4: the order in the clip's list, not
        // the pitch, decides (opening a file and editing keep the list sorted
        // by pitch within a start, so in a song the higher note plays).
        note(3, 2 * b, b, 67),
        note(4, 2 * b, b, 64),
        // Beat 4: C4 for two beats; F4 starts at beat 5.
        note(5, 4 * b, 2 * b, 60),
        note(6, 5 * b, b, 65),
        // Beat 8: G1, below the pulse's range (A1).
        note(7, 8 * b, b, 31),
    ]);
    let x = render(&p, 5.0);
    keep("pulse-alone", &x);
    let at = |beat| heard_at(&x, beat).map(|m: f64| m.round() as i32);
    let cid = 900;
    let marked = |id| mark(&p, cid, id).0.is_some();
    let rows = [
        ("two notes start together, E4 then G4 written", 0.0, Some(67), 2, 1),
        ("two notes start together, G4 then E4 written", 2.0, Some(64), 4, 3),
        ("overlap: C4 before F4 starts", 4.0, Some(60), 5, 0),
        ("overlap: after F4 starts (C4 written to here too)", 5.0, Some(65), 6, 5),
    ];
    for (case, beat, want, heard, lost) in rows {
        let got = heard_at(&x, beat);
        println!("{case}: beat {beat}: heard {:?} (want {want:?}); note {heard} marked: {}; note {lost} marked: {}", got.map(|m| (m * 100.0).round() / 100.0), marked(heard), lost > 0 && marked(lost));
        assert_eq!(at(beat), want, "{case}");
        if lost > 0 {
            assert!(marked(lost), "{case}: note {lost} is marked");
            assert!(!marked(heard), "{case}: note {heard}, the one heard, is not marked");
        }
    }
    // C4 is cut short at F4: it doesn't come back after F4 ends (what rings
    // on there is F4's release).
    println!("overlap: beat 6 (C4 was written to here): heard {:?}", heard_at(&x, 6.0));
    assert_ne!(at(6.0), Some(60), "C4 is cut at F4's start and doesn't resume");
    assert!(marked(5), "C4, cut short, is marked");
    // G1: nothing is heard.
    println!("out of range: beat 8: heard {:?}; note 7 marked: {}", heard_at(&x, 8.0), marked(7));
    assert_eq!(at(8.0), None, "G1 is not heard");
    assert!(marked(7), "G1 is marked");
}
