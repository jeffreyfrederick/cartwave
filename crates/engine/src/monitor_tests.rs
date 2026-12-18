//! RC4: monitoring. Every event comes from code: made-up stamps through
//! RC2's real bridge and rings, or computer-keyboard commands; callbacks run
//! on a made-up device clock. Nothing opens a MIDI device or an audio
//! device. The engine's tests run under the allocation checker; the tests
//! that drive the audio path on their own thread also check that thread's
//! own violation count, so they hold in release builds too.

use super::*;
use crate::alloc_check::thread_violations;
use crate::command::Command;
use crate::core::{Core, Garbage};
use crate::midi::{channels, Clock, Inlet, Placed, PortFeed};
use crate::shared::Shared;
use crate::song::{ClipInput, SongSnapshot, StudioLane};
use crate::studio::{Rack, StudioTrack, TrackCtl};
use chip::voice::VoiceKind;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

struct Rig {
    core: Box<Core>,
    tx: rtrb::Producer<Command>,
    _garbage: rtrb::Consumer<Garbage>,
    shared: Arc<Shared>,
    inlet: Arc<Inlet>,
    placed: rtrb::Consumer<Placed>,
    epoch: Instant,
    sr: u32,
    frames: u32,
    /// Callbacks run so far (the next one's number).
    k: u64,
    ahead: u64,
}

fn rig(sr: u32, frames: u32) -> Rig {
    let (tx, rx) = rtrb::RingBuffer::new(256);
    let (gtx, grx) = rtrb::RingBuffer::new(8);
    let shared = Arc::new(Shared::default());
    let epoch = Instant::now();
    let mut core = Core::new(sr, rx, gtx, shared.clone(), epoch);
    let (inlet, outlet, placed) = channels(epoch, Clock::Measured);
    core.attach_midi(outlet);
    let ahead = 2 * frames as u64 * 1_000_000_000 / sr as u64;
    Rig { core, tx, _garbage: grx, shared, inlet, placed, epoch, sr, frames, k: 0, ahead }
}

impl Rig {
    fn send(&mut self, cmd: Command) {
        self.tx.push(cmd).ok().unwrap();
    }

    /// When callback `k` starts: exactly `k` buffers in (an integer clock).
    fn t0(&self, k: u64) -> u64 {
        (k as u128 * self.frames as u128 * 1_000_000_000 / self.sr as u128) as u64
    }

    fn callback(&mut self, out: &mut [f32]) {
        let t0 = self.t0(self.k);
        let started = self.epoch.elapsed().as_nanos() as u64;
        self.core.process_at(out, 2, self.ahead, t0, started);
        self.k += 1;
    }

    fn run(&mut self, n: usize) -> Vec<f32> {
        let mut out = vec![0f32; self.frames as usize * 2];
        let mut all = Vec::new();
        for _ in 0..n {
            self.callback(&mut out);
            all.extend(out.iter().step_by(2));
        }
        all
    }

    fn take(&mut self) -> Vec<Placed> {
        let mut v = Vec::new();
        while let Ok(p) = self.placed.pop() {
            v.push(p);
        }
        v
    }

    /// A port message played at engine time `at_ns` (a whole µs): the real
    /// bridge, with no delivery delay, maps it there.
    fn push(&self, f: &mut PortFeed, at_ns: u64, bytes: &[u8]) {
        assert_eq!(at_ns % 1000, 0);
        assert!(f.push(0, at_ns / 1000, self.epoch + Duration::from_nanos(at_ns), bytes));
    }

    /// A computer-keyboard message stamped at `at_ns`.
    fn key(&mut self, at_ns: u64, bytes: [u8; 3]) {
        self.send(Command::Live(crate::midi::MidiEvent { port: KEYS_PORT, at_ns, len: 3, bytes }));
    }

    fn counters(&self) -> (u64, u64, u64) {
        let s = &self.shared;
        (s.monitor_events.load(Ordering::Relaxed), s.monitor_late.load(Ordering::Relaxed), s.monitor_lost.load(Ordering::Relaxed))
    }

    fn dropouts(&self) -> (u64, u64) {
        (self.shared.xrun_starved.load(Ordering::Relaxed), self.shared.xrun_late.load(Ordering::Relaxed))
    }
}

fn lane0() -> Targets {
    let mut t = Targets::NONE;
    t.add_lane(0);
    t
}

fn song_on_lane0(pitch: u8) -> SongSnapshot {
    let notes = [(0u32, 960 * 64, pitch, None)];
    SongSnapshot::build([ClipInput { lane: 0, start: 0, len: 960 * 64, inst: chip::instrument::NONE, notes: &notes }], 1)
}

#[test]
fn messages_held_notes_and_the_pedal() {
    assert_eq!(Input::of(&[0x93, 60, 100]), Some(Input::On { pitch: 60, volume: 12 }));
    assert_eq!(Input::of(&[0x90, 60, 0]), Some(Input::Off { pitch: 60 }));
    assert_eq!(Input::of(&[0x8F, 61, 40]), Some(Input::Off { pitch: 61 }));
    assert_eq!(Input::of(&[0xB2, 64, 64]), Some(Input::Pedal(true)));
    assert_eq!(Input::of(&[0xB0, 64, 63]), Some(Input::Pedal(false)));
    assert_eq!(Input::of(&[0xB0, 1, 127]), None, "the mod wheel");
    assert_eq!(Input::of(&[0xE0, 0, 64]), None, "pitch bend");
    assert_eq!(Input::of(&[0x90]), None);
    // MIDI import's rule, as the recorder and the computer keyboard use it.
    for (v, want) in [(1u8, 1u8), (20, 2), (60, 7), (100, 12), (127, 15)] {
        assert_eq!(volume_of(v), want, "velocity {v}");
    }

    let mut m = Monitor::new();
    let on = |p| Input::On { pitch: p, volume: 9 };
    m.input(on(60));
    m.input(on(64));
    assert_eq!(m.newest().map(|n| n.pitch), Some(64), "the newest wins a console channel");
    let first = m.held().next().unwrap();
    m.input(on(60));
    let again = m.newest().unwrap();
    assert_eq!(again.pitch, 60, "striking a held key again makes it the newest");
    assert_ne!(again.start, first.start, "and starts it again");
    assert!(again.start >= LIVE_START && again.end == u32::MAX && again.volume == Some(9));
    m.input(Input::Off { pitch: 60 });
    assert_eq!(m.newest().map(|n| n.pitch), Some(64), "letting go gives the channel back to the note still held");
    m.input(Input::Off { pitch: 64 });
    assert_eq!(m.newest(), None);

    // The pedal holds released notes until it comes up; a held key stays.
    m.input(Input::Pedal(true));
    m.input(on(48));
    m.input(on(50));
    m.input(Input::Off { pitch: 48 });
    assert_eq!(m.held().map(|n| n.pitch).collect::<Vec<_>>(), [48, 50]);
    m.input(Input::Pedal(false));
    assert_eq!(m.held().map(|n| n.pitch).collect::<Vec<_>>(), [50]);
    m.input(Input::Off { pitch: 50 });

    // A 17th note pushes out the oldest.
    for p in 0..17u8 {
        m.input(on(40 + p));
    }
    let held: Vec<u8> = m.held().map(|n| n.pitch).collect();
    assert_eq!(held.len(), HELD);
    assert_eq!((held[0], held[HELD - 1]), (41, 56));

    let mut t = Targets::NONE;
    assert!(t.is_empty());
    for id in 0..STUDIO_TARGETS as u32 {
        assert!(t.add_studio(100 + id));
    }
    assert!(t.add_studio(100), "already there");
    assert!(!t.add_studio(999), "a ninth studio track doesn't listen");
    t.add_lane(9);
    assert_eq!(t.lanes, 0, "no such lane");
}

#[test]
fn the_frame_one_buffer_later() {
    for (sr, frames) in [(48_000u32, 256u32), (44_100, 441), (96_000, 2048), (44_100, 64)] {
        let period = (frames as u64 * 1_000_000_000).div_ceil(sr as u64);
        let t0 = 10_000_000_000u64;
        // Played just as the callback starts: the end of the buffer.
        assert_eq!(Monitor::frame_for(t0, t0, frames, sr), (frames - 1, false));
        // Played k frames before it: k frames before the end.
        for k in [1u64, 7, frames as u64 / 2, frames as u64 - 1] {
            let at = t0 - (k * 1_000_000_000).div_ceil(sr as u64);
            assert_eq!(Monitor::frame_for(at, t0, frames, sr), (frames - k as u32, false), "{sr} Hz {frames}: {k} frames back");
        }
        // A whole buffer before: the first frame. Longer: late, on the first frame.
        assert_eq!(Monitor::frame_for(t0 - period, t0, frames, sr).0, 0);
        assert_eq!(Monitor::frame_for(t0 - 3 * period, t0, frames, sr), (0, true));
        // Stamped after the callback began (the UI's clock ran on): the last frame.
        assert_eq!(Monitor::frame_for(t0 + 5_000, t0, frames, sr), (frames - 1, false));
    }
}

/// Spec §2.2 and the manual §40.3 (latency, never jitter): every note,
/// from a port or the computer keyboard, is mixed one buffer after it was
/// played, so you hear it one buffer plus the output latency after you
/// played it, the same every time (within the frame's own rounding: a
/// sample). Seven buffer sizes × three rates, playing and stopped. With
/// monitoring on, the note is placed for recording on the frame it was
/// mixed at (Live's "Keep Monitoring Latency in Recording", §18.8).
#[test]
fn every_played_note_is_heard_one_buffer_later_at_every_buffer_size_and_rate() {
    let mut checked = 0;
    for sr in [44_100u32, 48_000, 96_000] {
        for frames in [64u32, 128, 256, 441, 512, 1024, 2048] {
            for playing in [false, true] {
                let mut r = rig(sr, frames);
                r.send(Command::Song(Box::new(song_on_lane0(48))));
                r.send(Command::Monitor(lane0()));
                if playing {
                    r.send(Command::Play);
                }
                let mut feed = r.inlet.feed().unwrap();
                let mut out = vec![0f32; frames as usize * 2];
                for _ in 0..4 {
                    r.callback(&mut out);
                }
                let mut rng = Lcg(sr as u64 * 7 + frames as u64);
                let sample_ns = 1_000_000_000f64 / sr as f64;
                let period_ns = frames as f64 * sample_ns;
                let lat = r.ahead + chip::blep::DELAY as u64 * 1_000_000_000 / sr as u64;
                for i in 0..40u64 {
                    let k = r.k;
                    let (t_prev, t0) = (r.t0(k - 1), r.t0(k));
                    // Played somewhere in the last buffer, on a whole µs.
                    let at = (t_prev + rng.below(t0 - t_prev)).div_ceil(1000) * 1000;
                    if at >= t0 {
                        continue;
                    }
                    let pitch = 50 + (i / 2 % 30) as u8;
                    let msg = if i % 2 == 0 { [0x90, pitch, 100] } else { [0x80, pitch, 0] };
                    let by_key = i % 3 == 0;
                    if by_key {
                        r.key(at, msg);
                    } else {
                        r.push(&mut feed, at, &msg);
                    }
                    r.callback(&mut out);
                    // Counted on its own: frame0 of this callback, then back
                    // from the end by how long ago it was played.
                    let frame0 = k * frames as u64;
                    let back = ((t0 - at) as u128 * sr as u128 / 1_000_000_000) as u64;
                    // (Played in the last sample before the callback: its
                    // last frame, a sample early, not the next callback's.)
                    let want = frame0 + (frames as u64 - back).min(frames as u64 - 1);
                    let got = r.shared.monitor_frame.load(Ordering::Relaxed);
                    assert_eq!(got, want, "{sr} Hz, {frames} frames, playing {playing}, event {i}");
                    // Heard: this callback's first frame is heard at t0 + latency.
                    let heard = t0 as f64 + lat as f64 + (got - frame0) as f64 * sample_ns;
                    let delay = heard - at as f64;
                    let expect = period_ns + lat as f64;
                    assert!((delay - expect).abs() <= sample_ns, "{sr} Hz {frames}: heard {delay} ns after, want {expect}");
                    if !by_key {
                        let p = r.take();
                        assert_eq!(p.len(), 1);
                        assert_eq!(p[0].heard.frame, got, "placed on the frame it was mixed at (Keep Monitoring Latency)");
                    }
                    if i % 2 == 0 {
                        assert_eq!(r.core.player().driver.live[0].map(|n| n.pitch), Some(pitch), "the lane plays it");
                    } else {
                        assert_eq!(r.core.player().driver.live[0], None);
                    }
                    checked += 1;
                }
                // One that waited longer than a buffer: the first frame, counted.
                let at = (r.t0(r.k) - 3 * frames as u64 * 1_000_000_000 / sr as u64) / 1000 * 1000;
                let late_before = r.counters().1;
                r.key(at.max(1000), [0x90, 70, 90]);
                r.callback(&mut out);
                assert_eq!(r.shared.monitor_frame.load(Ordering::Relaxed), (r.k - 1) * frames as u64);
                assert_eq!(r.counters().1, late_before + 1);
                assert_eq!(r.counters().2, 0, "nothing left out");
                assert_eq!(r.dropouts(), (0, 0));
            }
        }
    }
    assert!(checked > 1500, "{checked}");
}

/// Off, nothing is moved: with no track listening RC2's placing is
/// unchanged (the frame heard when it was played).
#[test]
fn with_no_track_listening_a_note_is_placed_where_it_was_played() {
    let (sr, frames) = (48_000u32, 512u32);
    let mut r = rig(sr, frames);
    r.send(Command::Play);
    let mut feed = r.inlet.feed().unwrap();
    let mut out = vec![0f32; frames as usize * 2];
    for _ in 0..8 {
        r.callback(&mut out);
    }
    let lat = r.ahead + chip::blep::DELAY as u64 * 1_000_000_000 / sr as u64;
    let at = (r.t0(r.k) - 3_000_000) / 1000 * 1000;
    r.push(&mut feed, at, &[0x90, 60, 100]);
    r.callback(&mut out);
    let p = r.take();
    // The frame heard at `at`: callbacks are heard `lat` after they start.
    let heard_k = (0..r.k).rev().find(|&k| r.t0(k) + lat <= at).unwrap();
    let into = ((at - r.t0(heard_k) - lat) as u128 * sr as u128 / 1_000_000_000) as u64;
    assert_eq!(p[0].heard.frame, heard_k * frames as u64 + into);
    assert_eq!(r.core.player().driver.live[0], None, "no lane plays it");
}

/// The sound itself: compared with the same core given no note, the output
/// first differs at the first frame tick at or after the frame the note is
/// mixed at (every Cartwave note starts on a frame tick), never before it.
#[test]
fn the_sound_starts_on_the_first_frame_tick_after_its_frame() {
    let (sr, frames) = (48_000u32, 256u32);
    // A frame tick is 1/60.0988 s; the band-limited output lags by its delay.
    let tick = (sr as f64 / chip::tables::FRAME_HZ_NTSC).ceil() as u64;
    let slack = chip::blep::DELAY as u64 + 2;
    for (case, (at_k, back_frames)) in [(10u64, 3u64), (13, 200), (17, 90), (25, 255)].into_iter().enumerate() {
        let render = |with: bool| {
            let mut r = rig(sr, frames);
            r.send(Command::Monitor(lane0()));
            let mut out = vec![0f32; frames as usize * 2];
            let mut all: Vec<f32> = Vec::new();
            let mut mixed = None;
            for _ in 0..40 {
                if with && r.k == at_k {
                    let at = (r.t0(at_k) - back_frames * 1_000_000_000 / sr as u64) / 1000 * 1000;
                    r.key(at, [0x90, 69, 120]);
                }
                r.callback(&mut out);
                all.extend(out.iter().step_by(2));
                if with && r.k == at_k + 1 {
                    mixed = Some(r.shared.monitor_frame.load(Ordering::Relaxed));
                }
            }
            (all, mixed)
        };
        let (quiet, _) = render(false);
        let (loud, mixed) = render(true);
        let f = mixed.unwrap();
        let first = quiet.iter().zip(&loud).position(|(a, b)| a != b).expect("the note sounds") as u64;
        assert!(first >= f, "case {case}: sounded at {first}, before its frame {f}");
        assert!(first <= f + tick + slack, "case {case}: sounded at {first}, more than a frame tick after {f}");
    }
}

/// On a console channel the newest held note wins while held, over the
/// song's note (playing) and over an audition (stopped), and gives the
/// channel back; a muted channel stays silent (manual §18.1); the pedal
/// holds; a track that stops listening goes quiet.
#[test]
fn the_live_note_wins_the_channel_and_gives_it_back() {
    let (sr, frames) = (48_000u32, 512u32);
    let mut r = rig(sr, frames);
    r.send(Command::Song(Box::new(song_on_lane0(48))));
    r.send(Command::Monitor(lane0()));
    r.send(Command::Play);
    r.run(8);
    let pitch = |r: &Rig| r.core.player().driver.lane_note(0).map(|n| n.1);
    assert_eq!(pitch(&r), Some(48), "the song plays");
    let t = r.t0(r.k) - 1_000_000;
    r.key(t, [0x90, 72, 100]);
    r.run(4);
    assert_eq!(pitch(&r), Some(72), "the live note wins the channel");
    let t = r.t0(r.k) - 1_000_000;
    r.key(t, [0x80, 72, 0]);
    r.run(4);
    assert_eq!(pitch(&r), Some(48), "and gives it back to the song");

    // The pedal.
    let t = r.t0(r.k) - 1_000_000;
    r.key(t, [0xB0, 64, 127]);
    r.key(t + 1000, [0x90, 74, 100]);
    r.key(t + 2000, [0x80, 74, 0]);
    r.run(4);
    assert_eq!(pitch(&r), Some(74), "the pedal holds it");
    let t = r.t0(r.k) - 1_000_000;
    r.key(t, [0xB0, 64, 0]);
    r.run(4);
    assert_eq!(pitch(&r), Some(48));

    // Muted: silent, the live note too.
    r.send(Command::Mute(1));
    let t = r.t0(r.k) - 1_000_000;
    r.key(t, [0x90, 76, 100]);
    r.run(30);
    assert_eq!(pitch(&r), None, "a muted track's output is off, monitored notes too");
    r.send(Command::Mute(0));
    r.run(4);
    assert_eq!(pitch(&r), Some(76), "unmuted, the held note sounds");

    // The track stops listening: its live note goes.
    r.send(Command::Monitor(Targets::NONE));
    r.run(4);
    assert_eq!(r.core.player().driver.live[0], None);
    assert_eq!(pitch(&r), Some(48));

    // Stopped: it plays, over an audition on the same lane.
    r.send(Command::Monitor(lane0()));
    r.send(Command::Stop);
    r.send(Command::Preview { lane: 0, note: Some((40, None)) });
    r.run(4);
    assert_eq!(pitch(&r), Some(76), "stopped, the held note still sounds, over the audition");
    let t = r.t0(r.k) - 1_000_000;
    r.key(t, [0x80, 76, 0]);
    r.run(4);
    assert_eq!(pitch(&r), Some(40), "the audition again");
    assert_eq!(r.counters().2, 0);
    assert_eq!(r.dropouts(), (0, 0));
}

fn studio_rig(pool: usize) -> (Rig, Vec<Arc<TrackCtl>>) {
    let mut r = rig(48_000, 256);
    let samples = chip::samples::build(&mut [0u8; chip::dmc::ROM_SIZE]);
    let params = chip::driver::Params::default();
    let ctl: Vec<_> = (0..2).map(|_| Arc::new(TrackCtl::new(1.0, true, 0, params.values[0]))).collect();
    let rack = Rack::new(vec![StudioTrack::new(7, VoiceKind::Pulse, ctl[0].clone(), pool, samples), StudioTrack::new(8, VoiceKind::Pulse, ctl[1].clone(), pool, samples)]);
    let chord = [(0u32, 960 * 64, 36u8, None), (0, 960 * 64, 40, None)];
    let lane = |id| StudioLane::build(id, chip::instrument::NONE, [ClipInput { lane: 0, start: 0, len: 960 * 64, inst: chip::instrument::NONE, notes: &chord }]);
    r.send(Command::Rack(Box::new(rack)));
    r.send(Command::Song(Box::new(SongSnapshot::default().with_studio(vec![lane(7), lane(8)]))));
    (r, ctl)
}

/// On a studio track every held note takes a voice of the track's pool, in
/// its instrument, stopped or playing; the song's notes don't take a played
/// note's voice; a track that doesn't listen, or is muted, plays none.
#[test]
fn a_studio_track_plays_what_you_play_in_its_own_voices() {
    let (mut r, ctl) = studio_rig(8);
    let mut t = Targets::NONE;
    assert!(t.add_studio(7));
    r.send(Command::Monitor(t));
    r.run(4);
    let sounding = |c: &Arc<TrackCtl>| c.sounding.load(Ordering::Relaxed);
    assert_eq!((sounding(&ctl[0]), sounding(&ctl[1])), (0, 0), "stopped: the song is quiet");
    let t0 = r.t0(r.k) - 2_000_000;
    for (i, p) in [60u8, 64, 67].into_iter().enumerate() {
        r.key(t0 + i as u64 * 1000, [0x90, p, 100]);
    }
    r.run(8);
    assert_eq!(sounding(&ctl[0]), 3, "a chord, stopped");
    assert_eq!(sounding(&ctl[1]), 0, "the other track doesn't listen");
    assert_eq!(r.core.rack().live.of(7).len(), 3);
    r.send(Command::Play);
    r.run(8);
    assert_eq!(sounding(&ctl[0]), 5, "playing: the song's two notes and the three played");
    let held: Vec<u8> = r.core.rack().tracks[0].slots_held().filter(|n| n.0 >= LIVE_START).map(|n| n.1).collect();
    assert_eq!(held.len(), 3, "{held:?}");

    // A pool of 2: the newest played notes take the voices, and a note that
    // lost its voice doesn't steal it back at the next tick.
    let (mut r, ctl) = studio_rig(2);
    let mut t = Targets::NONE;
    assert!(t.add_studio(7));
    r.send(Command::Monitor(t));
    r.send(Command::Play);
    r.run(4);
    let t0 = r.t0(r.k) - 2_000_000;
    for (i, p) in [60u8, 64, 67].into_iter().enumerate() {
        r.key(t0 + i as u64 * 1000, [0x90, p, 100]);
    }
    r.run(8);
    let steals = ctl[0].steals.load(Ordering::Relaxed);
    let after: Vec<(u32, u8)> = r.core.rack().tracks[0].slots_held().collect();
    r.run(20);
    assert_eq!(ctl[0].steals.load(Ordering::Relaxed), steals, "no steal back and forth");
    assert_eq!(r.core.rack().tracks[0].slots_held().collect::<Vec<_>>(), after);
    assert!(after.iter().all(|n| n.0 >= LIVE_START), "played notes keep the voices: {after:?}");

    // Muted: nothing.
    ctl[0].set_audible(false);
    r.run(40);
    assert_eq!(sounding(&ctl[0]), 0);
    assert_eq!(r.dropouts(), (0, 0));
}

/// With no track listening, MIDI and keyboard traffic change no sample; and
/// with a track listening but nothing played, nothing changes either.
#[test]
fn monitoring_changes_no_sample_until_something_is_played() {
    let notes: Vec<(u32, u32, u8, Option<u8>)> = (0..32).map(|i| (i * 240, 200, 48 + (i % 24) as u8, None)).collect();
    let snap = SongSnapshot::build([ClipInput { lane: 0, start: 0, len: 32 * 240, inst: chip::instrument::NONE, notes: &notes }], 1);
    let run = |traffic: bool, listen: bool| {
        let mut r = rig(48_000, 256);
        r.send(Command::Song(Box::new(snap.clone())));
        if listen {
            let mut t = Targets::NONE;
            t.add_lane(0);
            t.add_lane(4);
            r.send(Command::Monitor(t));
        }
        r.send(Command::Play);
        let mut feeds: Vec<PortFeed> = (0..4).map(|_| r.inlet.feed().unwrap()).collect();
        let mut rng = Lcg(11);
        let mut out = vec![0f32; 256 * 2];
        let mut all = Vec::new();
        for _ in 0..400 {
            if traffic {
                let (a, b) = (r.t0(r.k.saturating_sub(1)), r.t0(r.k));
                for f in feeds.iter_mut() {
                    for _ in 0..rng.below(40) {
                        let at = (a + rng.below(b - a)).div_ceil(1000) * 1000;
                        let _ = f.push(0, at / 1000, r.epoch + Duration::from_nanos(at), &[0x90, 36 + rng.below(48) as u8, 1 + rng.below(126) as u8]);
                    }
                }
                let at = b.saturating_sub(1_000_000);
                r.key(at, [0x80, 60, 0]);
            }
            r.callback(&mut out);
            all.extend_from_slice(&out);
            r.take();
        }
        (all, r.dropouts(), r.counters())
    };
    let (quiet, d0, c0) = run(false, false);
    let (busy, d1, c1) = run(true, false);
    let (listening, d2, _) = run(false, true);
    assert!(quiet.iter().any(|v| v.abs() > 0.01), "the song plays");
    assert!(quiet == busy, "input with no track listening changed the output");
    assert!(quiet == listening, "listening with nothing played changed the output");
    assert_eq!((d0, d1, d2), ((0, 0), (0, 0), (0, 0)));
    assert_eq!(c0, (0, 0, 0));
    assert!(c1.0 > 10_000 && c1.2 == 0, "{c1:?}");
}

/// The audio-thread rule: the callback, with monitoring busy (port notes
/// from another thread, keyboard messages, chords, the pedal, console and
/// studio tracks listening, a target change), neither allocates nor frees
/// (this thread's own count: it holds in release too) and never takes the
/// inlet's lock, which this test holds the whole time.
///
/// The two threads go in step (TF1): callback `k` waits until the pusher has
/// pushed through callback `k`'s time, and the pusher stays at most
/// [`IN_STEP_AHEAD`] callbacks ahead (the port's ring never fills). They
/// still run at once. Before, the audio thread ran its 400 callbacks without
/// waiting, and a late-starting pusher (Windows debug, train r23-12) left it
/// nothing to read: `(58, 0, 0)`, only its own keyboard notes.
#[test]
fn no_allocation_and_no_lock_while_monitoring() {
    let (mut r, ctl) = studio_rig(8);
    let mut t = Targets::NONE;
    t.add_lane(0);
    t.add_lane(3);
    assert!(t.add_studio(7));
    r.send(Command::Song(Box::new(song_on_lane0(48).with_studio(vec![StudioLane::build(7, chip::instrument::NONE, std::iter::empty::<ClipInput>())]))));
    r.send(Command::Monitor(t));
    r.send(Command::Play);
    let feed = r.inlet.feed().unwrap();
    let inlet = r.inlet.clone();
    let guard = inlet.hold_lock();
    let epoch = r.epoch;
    let (sr, frames) = (r.sr, r.frames);
    let period = frames as u64 * 1_000_000_000 / sr as u64;
    // Callbacks whose messages are all pushed, and callbacks run.
    let pushed_to = Arc::new(AtomicU64::new(0));
    let played_to = Arc::new(AtomicU64::new(0));
    let (pusher_pushed, pusher_played) = (pushed_to.clone(), played_to.clone());
    let pusher = std::thread::spawn(move || {
        let mut feed = feed;
        let before = thread_violations();
        {
            let _g = crate::alloc_check::NoAllocGuard::new();
            let mut rng = Lcg(5);
            for k in 1..400u64 {
                wait_until(|| pusher_played.load(Ordering::Acquire) + IN_STEP_AHEAD >= k);
                for j in 0..8u64 {
                    let at = (k * period + j * 1000).div_ceil(1000) * 1000;
                    let p = 48 + rng.below(24) as u8;
                    let msg: [u8; 3] = match rng.below(5) {
                        0 => [0xB0, 64, if rng.below(2) == 0 { 0 } else { 127 }],
                        1 | 2 => [0x80, p, 0],
                        _ => [0x90, p, 1 + rng.below(126) as u8],
                    };
                    feed.push(0, at / 1000, epoch + Duration::from_nanos(at), &msg);
                }
                pusher_pushed.store(k, Ordering::Release);
            }
        }
        // The feed goes back with the result: dropping it gives its ring
        // back under the inlet's lock, which the test holds until the end.
        (thread_violations() - before, feed)
    });
    let audio = std::thread::spawn(move || {
        let mut out = vec![0f32; frames as usize * 2];
        let before = thread_violations();
        for k in 0..400u64 {
            wait_until(|| pushed_to.load(Ordering::Acquire) >= k);
            if k % 7 == 0 {
                r.key(r.t0(r.k).saturating_sub(1_000_000), [0x90, 60 + (k % 12) as u8, 100]);
            }
            if k == 200 {
                let mut t2 = Targets::NONE;
                t2.add_lane(1);
                assert!(t2.add_studio(7));
                r.send(Command::Monitor(t2));
            }
            r.callback(&mut out);
            r.take();
            played_to.store(k + 1, Ordering::Release);
        }
        let v = thread_violations() - before;
        (v, r.counters(), r.dropouts(), out.iter().any(|v| *v != 0.0))
    });
    // The lock is let go before anything can fail (a failure unwinding
    // with the lock held would wait on itself, dropping the feed).
    let pushed = pusher.join();
    let audio = audio.join();
    drop(guard);
    let (pushed, _feed) = pushed.unwrap();
    let (violations, counters, dropouts, sound) = audio.unwrap();
    assert_eq!(pushed, 0, "the message path allocated");
    assert_eq!(violations, 0, "the audio thread allocated or freed");
    assert!(counters.0 > 1000, "{counters:?}");
    assert_eq!(counters.2, 0, "{counters:?}");
    assert_eq!(dropouts, (0, 0));
    assert!(sound);
    assert!(ctl[0].note_ons.load(Ordering::Relaxed) > 0, "the studio track played");
}

/// How many callbacks the pusher may run ahead of the audio thread in
/// [`no_allocation_and_no_lock_while_monitoring`]: a few, so both threads
/// work at once, and far from filling the port's ring.
const IN_STEP_AHEAD: u64 = 4;

/// Waits (yielding: no lock, no allocation) until `ready`; panics after 30 s,
/// so a failure on the other thread fails the test instead of hanging it.
fn wait_until(ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(30), "the other thread stopped");
        std::thread::yield_now();
    }
}

/// While our 6502 engine plays the song live (T49b), a live note on one of
/// its channels hands the console to the Rust driver (spec risk R4), which
/// writes the same registers per frame (phase A's proof), so the song plays
/// on with the note on top; no allocation.
#[test]
fn a_live_note_over_the_6502_engine_hands_the_console_to_the_driver() {
    let (sr, frames) = (48_000u32, 512u32);
    let mut r = rig(sr, frames);
    let notes: Vec<(u32, u32, u8, Option<u8>)> = (0..64).map(|i| (i * 240, 200, 48 + (i % 24) as u8, None)).collect();
    let clips: Vec<ClipInput> = [0, 1, 2].iter().map(|&lane| ClipInput { lane, start: 0, len: 64 * 240, inst: chip::instrument::NONE, notes: &notes }).collect();
    let snap = SongSnapshot::build(clips, 1);
    r.send(Command::Song(Box::new(snap.clone())));
    r.send(Command::Play);
    r.core.drain();
    let con = crate::console::build(r.core.player(), &snap.view(), &crate::console::Plan { frames: 400, looping: false, stop_at: None, reserve: 0 }).expect("compiles");
    r.core.player_mut().console = Some(con);
    r.send(Command::Monitor(lane0()));
    r.run(40);
    let stats = |r: &Rig| r.core.player().console.as_ref().unwrap().stats;
    assert!(stats(&r).engine_frames > 20 && stats(&r).driver_frames == 0, "{:?}", stats(&r));
    let before = thread_violations();
    let t = r.t0(r.k) - 1_000_000;
    r.key(t, [0x90, 84, 110]);
    r.run(20);
    assert_eq!(thread_violations(), before);
    assert_eq!(r.core.player().driver.lane_note(0).map(|n| n.1), Some(84));
    let s = stats(&r);
    assert!(s.differed >= 1 && s.driver_frames > 0, "{s:?}");
    assert!(r.shared.note_ons[1].load(Ordering::Relaxed) > 0, "the song plays on, from the driver");
}
