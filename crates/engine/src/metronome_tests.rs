//! RC8: the metronome and the count-in, on a made-up device clock (no audio
//! device). The click's frames are checked against the song's own clock:
//! a beat at tick `t` starts on the first frame at or after `t`, at every
//! tempo and buffer size. The engine's tests run under the allocation
//! checker; each test also checks its own thread's violation count, so it
//! holds in release builds too.

use crate::alloc_check::thread_violations;
use crate::command::Command;
use crate::core::{Core, Garbage};
use crate::metronome::{Setup, Sig, Sound, LEVEL};
use crate::shared::Shared;
use crate::song::{ClipInput, SongSnapshot};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

const PPQ: f64 = 960.0;

struct Rig {
    core: Box<Core>,
    tx: rtrb::Producer<Command>,
    garbage: rtrb::Consumer<Garbage>,
    shared: Arc<Shared>,
    sr: u32,
    frames: u32,
    k: u64,
}

fn rig(sr: u32, frames: u32) -> Rig {
    let (tx, rx) = rtrb::RingBuffer::new(64);
    let (gtx, grx) = rtrb::RingBuffer::new(8);
    let shared = Arc::new(Shared::default());
    let core = Core::new(sr, rx, gtx, shared.clone(), Instant::now());
    Rig { core, tx, garbage: grx, shared, sr, frames, k: 0 }
}

impl Rig {
    fn send(&mut self, c: Command) {
        self.tx.push(c).ok().unwrap();
    }

    fn metronome(&mut self, on: bool, rhythm: u8, meter: &[(u32, Sig)]) {
        self.send(Command::Metronome(Box::new(Setup { on, rhythm, sound: Sound::Beep, meter: meter.to_vec() })));
    }

    /// `total` frames of the left channel, in callbacks of `self.frames`
    /// (the last one shorter), with no allocation on the audio path.
    fn run(&mut self, total: usize) -> Vec<f32> {
        let mut all = Vec::with_capacity(total);
        let mut out = vec![0f32; self.frames as usize * 2];
        let before = thread_violations();
        while all.len() < total {
            let n = (total - all.len()).min(self.frames as usize);
            let t0 = (self.k as u128 * self.frames as u128 * 1_000_000_000 / self.sr as u128) as u64;
            self.core.process_at(&mut out[..n * 2], 2, 0, t0, t0);
            self.k += 1;
            all.extend(out[..n * 2].iter().step_by(2));
            while self.garbage.pop().is_ok() {}
        }
        assert_eq!(thread_violations() - before, 0, "the audio path allocated");
        all
    }
}

/// Where each click starts (a frame after at least 10 ms of silence) and
/// its peak over its first millisecond.
fn onsets(d: &[f32], sr: u32) -> Vec<(usize, f32)> {
    let quiet = sr as usize / 100;
    let mut v = Vec::new();
    let mut last: Option<usize> = None;
    for (i, &x) in d.iter().enumerate() {
        if x.abs() > 1e-6 {
            if last.is_none_or(|l| i - l > quiet) {
                let peak = d[i..(i + sr as usize / 1000).min(d.len())].iter().fold(0f32, |m, v| m.max(v.abs()));
                v.push((i, peak));
            }
            last = Some(i);
        }
    }
    v
}

/// The click alone: the run with the metronome minus the same run without.
fn clicks(sr: u32, frames: u32, total: usize, setup: impl Fn(&mut Rig)) -> Vec<(usize, f32)> {
    let render = |on: bool| {
        let mut r = rig(sr, frames);
        setup(&mut r);
        if !on {
            r.metronome(false, 0, &[]);
        }
        r.run(total)
    };
    let (a, b) = (render(true), render(false));
    let d: Vec<f32> = a.iter().zip(&b).map(|(x, y)| x - y).collect();
    onsets(&d, sr)
}

/// The first frame at or after tick `t` from position 0 (the song's clock).
fn frame_at(t: f64, bpm: f64, sr: u32) -> usize {
    let tpf = bpm / 60.0 * PPQ / sr as f64;
    (t / tpf - 0.05).ceil() as usize
}

fn four_four() -> Vec<(u32, Sig)> {
    vec![(0, Sig { num: 4, den: 4 })]
}

#[test]
fn the_grid_follows_the_meter_map_and_the_rhythm() {
    let ticks = |s: &Setup, a: f64, b: f64| {
        let mut v = Vec::new();
        s.ticks_in(a, b, |t, acc| v.push((t, acc)));
        v
    };
    let mut s = Setup { on: true, rhythm: 0, sound: Sound::Beep, meter: four_four() };
    assert_eq!(ticks(&s, 0.0, 3840.0), vec![(0, true), (960, false), (1920, false), (2880, false)]);
    assert_eq!(ticks(&s, 960.5, 3841.0), vec![(1920, false), (2880, false), (3840, true)], "half-open, from mid-beat");
    // 6/8: six eighth-note beats; a change mid-bar starts a new bar (the
    // short bar keeps its beats up to the change).
    s.meter = vec![(0, Sig { num: 3, den: 4 }), (2880 + 960, Sig { num: 6, den: 8 })];
    let v = ticks(&s, 0.0, 2880.0 + 960.0 + 2880.0);
    assert_eq!(
        v,
        vec![(0, true), (960, false), (1920, false), (2880, true), (3840, true), (4320, false), (4800, false), (5280, false), (5760, false), (6240, false)]
    );
    // Rhythm: eighths in 4/4; a half note does not fit in a 3/8 bar (Auto).
    s.meter = four_four();
    s.rhythm = 8;
    assert_eq!(ticks(&s, 0.0, 1920.0).len(), 4);
    s.meter = vec![(0, Sig { num: 3, den: 8 })];
    s.rhythm = 2;
    assert_eq!(ticks(&s, 0.0, 1440.0), vec![(0, true), (480, false), (960, false)]);
    // An empty map is 4/4.
    s.meter.clear();
    s.rhythm = 0;
    assert_eq!(ticks(&s, 0.0, 3840.0).len(), 4);
}

/// A beat at tick `t` clicks on the first frame at or after `t`, at four
/// tempos, two rates and five buffer sizes; the bar's first beat is the
/// accent.
#[test]
fn clicks_land_on_the_beat_at_every_tempo_and_buffer_size() {
    for sr in [48_000u32, 44_100] {
        for bpm in [120.0, 150.0, 97.0, 233.0] {
            let mut want: Option<Vec<(usize, f32)>> = None;
            for frames in [64u32, 441, 512, 1024, 4096] {
                let total = sr as usize * 3;
                let got = clicks(sr, frames, total, |r| {
                    r.metronome(true, 0, &four_four());
                    r.send(Command::Bpm(bpm));
                    r.send(Command::Seek(0.0));
                    r.send(Command::Play);
                });
                let beats = (0..).map(|j| (j, frame_at(j as f64 * PPQ, bpm, sr))).take_while(|&(_, f)| f < total);
                let expect: Vec<usize> = beats.clone().map(|(_, f)| f).collect();
                let at: Vec<usize> = got.iter().map(|o| o.0).collect();
                assert_eq!(at, expect, "{sr} Hz, {bpm} BPM, {frames}-frame buffers");
                for ((j, _), (_, peak)) in beats.zip(&got) {
                    let accent = j % 4 == 0;
                    assert!(if accent { *peak > LEVEL * 1.1 } else { *peak < LEVEL * 1.05 }, "beat {j}: peak {peak} ({bpm} BPM)");
                }
                // The same frames and samples at every buffer size.
                match &want {
                    None => want = Some(got),
                    Some(w) => assert_eq!(w, &got, "{frames}-frame buffers vs 64 ({sr} Hz, {bpm} BPM)"),
                }
            }
        }
    }
}

#[test]
fn the_click_follows_a_tempo_change() {
    let sr = 48_000;
    let mut r = rig(sr, 256);
    r.metronome(true, 0, &four_four());
    r.send(Command::Bpm(120.0));
    r.send(Command::Play);
    let mut a = r.run(sr as usize);
    r.send(Command::Bpm(180.0));
    a.extend(r.run(2 * sr as usize));
    let o = onsets(&a, sr);
    let gaps: Vec<usize> = o.windows(2).map(|w| w[1].0 - w[0].0).collect();
    assert_eq!(&gaps[..1], &[24_000], "120 BPM: half a second");
    // After the change every beat is a third of a second (±1 frame).
    for g in &gaps[2..] {
        assert!(g.abs_diff(16_000) <= 1, "180 BPM gap {g}: {gaps:?}");
    }
}

#[test]
fn the_click_follows_the_meter_and_the_loop() {
    let sr = 48_000;
    // 3/4: an accent every third beat.
    let o = clicks(sr, 512, sr as usize * 3, |r| {
        r.metronome(true, 0, &[(0, Sig { num: 3, den: 4 })]);
        r.send(Command::Bpm(120.0));
        r.send(Command::Play);
    });
    let accents: Vec<bool> = o.iter().map(|x| x.1 > LEVEL * 1.1).collect();
    assert_eq!(accents, [true, false, false, true, false, false]);
    // A loop of a bar and a half from bar 1: after the wrap the loop start's
    // beat clicks on the wrap's frame, accented.
    let o = clicks(sr, 512, sr as usize * 4, |r| {
        r.metronome(true, 0, &four_four());
        r.send(Command::Bpm(120.0));
        r.send(Command::LoopStart(0.0));
        r.send(Command::LoopEnd(3840.0 + 1920.0));
        r.send(Command::Play);
    });
    let at: Vec<usize> = o.iter().map(|x| x.0).collect();
    let wrap = frame_at(5760.0, 120.0, sr);
    assert_eq!(&at[..7], &[0, 24_000, 48_000, 72_000, 96_000, 120_000, wrap], "beats, then the loop start");
    assert!(o[6].1 > LEVEL * 1.1, "the loop start is a bar's first beat");
}

#[test]
fn the_switch_off_and_stopped_add_nothing() {
    let sr = 48_000;
    let song = || {
        let notes = [(0u32, 960 * 16, 60u8, None)];
        Box::new(SongSnapshot::build([ClipInput { lane: 0, start: 0, len: 960 * 16, inst: chip::instrument::NONE, notes: &notes }], 1))
    };
    let render = |setup: bool| {
        let mut r = rig(sr, 512);
        r.send(Command::Song(song()));
        if setup {
            r.metronome(false, 4, &four_four());
            r.send(Command::PlayCountIn(0));
        } else {
            r.send(Command::Play);
        }
        r.run(sr as usize * 2)
    };
    let (a, b) = (render(true), render(false));
    assert!(a.iter().any(|v| v.abs() > 0.01), "the song plays");
    assert!(a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()), "switch off, no count-in: bit-identical to no metronome");
    // On but stopped: silent.
    let mut r = rig(sr, 512);
    r.metronome(true, 0, &four_four());
    assert!(r.run(sr as usize).iter().all(|v| *v == 0.0));
    assert_eq!(r.shared.metronome_clicks.load(Ordering::Relaxed), 0);
}

/// §19.6: Record with a count-in clicks that many bars, then the song
/// starts on the frame the count-in ends (the take's bar 1), at any buffer
/// size. The count-in clicks with the switch off too; with it on, the
/// song's first beat follows the count-in's last at one beat.
#[test]
fn the_count_in_clicks_its_bars_then_the_song_starts_on_its_frame() {
    let sr = 48_000u32;
    for bars in [1u8, 2, 4] {
        for (frames, on) in [(256u32, false), (441, true), (1024, true)] {
            let mut r = rig(sr, frames);
            r.metronome(on, 0, &four_four());
            r.send(Command::Bpm(120.0));
            r.send(Command::Seek(3840.0));
            r.send(Command::PlayCountIn(bars));
            let start = bars as usize * 4 * 24_000;
            let a = r.run(start + sr as usize * 2);
            let at: Vec<usize> = onsets(&a, sr).iter().map(|o| o.0).collect();
            let count: Vec<usize> = (0..bars as usize * 4).map(|j| j * 24_000).collect();
            assert_eq!(&at[..count.len()], &count[..], "{bars} bars ({frames}-frame buffers)");
            if on {
                assert_eq!(&at[count.len()..], &[start, start + 24_000, start + 48_000, start + 72_000], "song beats after the count-in");
            } else {
                assert_eq!(at.len(), count.len(), "switch off: only the count-in");
            }
            // The song played from the take's start on the count-in's last
            // frame: the window that starts there is playing at tick 3840.
            let s = &r.shared;
            let w = (0..s.windows()).filter_map(|i| s.window(i)).find(|w| w.playing).unwrap();
            assert_eq!((w.frame0, w.ticks), (start as u64, 3840.0), "{bars} bars, {frames}");
            assert_eq!(s.count_in_left.load(Ordering::Relaxed), 0f64.to_bits(), "over");
            assert!(!r.core.metronome().counting());
        }
    }
}

#[test]
fn stop_ends_a_count_in_and_it_shows_what_is_left() {
    let sr = 48_000u32;
    let mut r = rig(sr, 480);
    r.metronome(false, 0, &[(0, Sig { num: 3, den: 4 })]);
    r.send(Command::Bpm(120.0));
    r.send(Command::PlayCountIn(2));
    r.run(24_000);
    let (left, total) = (f64::from_bits(r.shared.count_in_left.load(Ordering::Relaxed)), f64::from_bits(r.shared.count_in_total.load(Ordering::Relaxed)));
    assert_eq!((left, total), (2.0 * 2880.0 - 960.0, 2.0 * 2880.0), "two 3/4 bars, one beat gone");
    r.send(Command::Stop);
    r.run(sr as usize * 3);
    assert!(!r.core.metronome().counting());
    assert_eq!(r.shared.metronome_clicks.load(Ordering::Relaxed), 1, "one click, then stopped");
    assert!(!r.shared.position().unwrap().playing, "never started");
}

/// Review RC8 #1: a beat whose frame rounds up onto a piece's first frame
/// was skipped. Every count-in plays exactly its beats, at every tempo from
/// 40 to 300 BPM, 44.1 and 48 kHz, and buffer sizes that put beats on piece
/// edges (5, 23, 89, 115, 173, 441, 512, 613, 865 frames), one to four bars.
#[test]
fn every_count_in_plays_all_its_beats_at_every_tempo_rate_and_buffer() {
    use crate::metronome::Metronome;
    let mut bad = Vec::new();
    for sr in [44_100u32, 48_000] {
        for bpm in 40..=300u32 {
            let tpf = bpm as f64 / 60.0 * PPQ / sr as f64;
            for frames in [5usize, 23, 89, 115, 173, 441, 512, 613, 865] {
                for bars in [1u8, 2, 4] {
                    let mut m = Metronome::new();
                    m.start_count_in(bars, 0.0, tpf);
                    let (mut l, mut r) = (vec![0f32; frames], vec![0f32; frames]);
                    let mut pieces = 0;
                    while let Some(room) = m.count_in_room() {
                        let n = frames.min(room as usize);
                        m.count_in_piece(&mut l[..n], &mut r[..n], sr as f32);
                        pieces += 1;
                        assert!(pieces < 10_000_000);
                    }
                    if m.clicks != bars as u64 * 4 {
                        bad.push((sr, bpm, frames, bars, m.clicks));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} count-ins with the wrong number of clicks, e.g. {:?}", bad.len(), &bad[..bad.len().min(8)]);
}

/// The review's case through the engine: 44.1 kHz, 512-frame buffers, a
/// 1-bar count-in at 102 BPM plays 4 clicks, the 4th on frame 77 824.
#[test]
fn the_count_in_at_102_bpm_in_512_frame_buffers_plays_four_clicks() {
    let sr = 44_100u32;
    let mut r = rig(sr, 512);
    r.metronome(false, 0, &four_four());
    r.send(Command::Bpm(102.0));
    r.send(Command::PlayCountIn(1));
    let a = r.run(sr as usize * 3);
    let at: Vec<usize> = onsets(&a, sr).iter().map(|o| o.0).collect();
    assert_eq!(at, vec![0, 25_941, 51_882, 77_824]);
}

/// Review RC8 #2: a note played on the sample the count-in ends (bar 1's
/// downbeat), and one played in the count-in's last buffer by a monitored
/// track, are placed while the song plays, in bar 1's first beat: a take
/// that starts where the count-in ends keeps them. Stand-in MIDI through
/// RC2's real bridge, on a made-up device clock.
#[test]
fn a_note_on_the_downbeat_after_a_count_in_is_placed_in_bar_one() {
    use crate::midi::{channels, Clock};
    use std::time::Duration;
    for monitored in [false, true] {
        let (sr, frames) = (44_100u32, 512u32);
        let (mut tx, rx) = rtrb::RingBuffer::new(64);
        let (gtx, mut grx) = rtrb::RingBuffer::new(8);
        let shared = Arc::new(Shared::default());
        let epoch = Instant::now();
        let mut core = Core::new(sr, rx, gtx, shared.clone(), epoch);
        let (inlet, outlet, mut placed) = channels(epoch, Clock::Measured);
        core.attach_midi(outlet);
        let mut feed = inlet.feed().unwrap();
        if monitored {
            let mut t = crate::monitor::Targets::NONE;
            t.add_lane(0);
            tx.push(Command::Monitor(t)).ok().unwrap();
        }
        tx.push(Command::Metronome(Box::new(Setup { on: true, rhythm: 0, sound: Sound::Beep, meter: four_four() }))).ok().unwrap();
        tx.push(Command::Bpm(102.0)).ok().unwrap();
        let start = 3840.0;
        tx.push(Command::Seek(start)).ok().unwrap();
        tx.push(Command::PlayCountIn(1)).ok().unwrap();
        let ahead = 2 * frames as u64 * 1_000_000_000 / sr as u64;
        let t0 = |k: u64| (k as u128 * frames as u128 * 1_000_000_000 / sr as u128) as u64;
        let mut out = vec![0f32; frames as usize * 2];
        let mut k = 0u64;
        let mut cb = |core: &mut Core, k: &mut u64| {
            core.process_at(&mut out, 2, ahead, t0(*k), t0(*k));
            *k += 1;
            while grx.pop().is_ok() {}
        };
        while !shared.position().is_some_and(|p| p.playing) {
            cb(&mut core, &mut k);
        }
        // The window the song starts in: when its first frame was heard.
        let w = (0..shared.windows()).filter_map(|i| shared.window(i)).find(|w| w.playing).unwrap();
        assert_eq!(w.ticks, start);
        let downbeat = w.heard_ns();
        let played = if monitored {
            // Played in the count-in's last buffer (a third of a buffer
            // before the downbeat), heard one buffer later.
            downbeat - frames as u64 * 1_000_000_000 / sr as u64 / 3
        } else {
            downbeat
        };
        let at = played.div_ceil(1000) * 1000;
        assert!(feed.push(0, at / 1000, epoch + Duration::from_nanos(at), &[0x90, 60, 100]));
        cb(&mut core, &mut k);
        cb(&mut core, &mut k);
        let p = placed.pop().expect("the note was placed");
        let beat = 960.0;
        assert!(p.heard.playing, "placed while the song plays (monitored: {monitored})");
        assert!(p.heard.ticks >= start && p.heard.ticks < start + beat, "in bar 1's first beat: {} (monitored: {monitored})", p.heard.ticks);
    }
}
