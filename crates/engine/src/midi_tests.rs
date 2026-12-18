//! RC2: the clock bridge, the callback ring and MIDI into the audio thread.
//! Every event here comes from code (made-up stamps through the real bridge
//! and the real rings); nothing opens a MIDI device or an audio device. The
//! engine's tests run under the allocation checker: an allocation or a free
//! inside `Core::process` aborts the test binary.

use super::*;
use crate::alloc_check::NoAllocGuard;
use crate::command::Command;
use crate::core::{Core, Garbage};
use crate::mixdown::Mixdown;
use crate::song::SongSnapshot;
use crate::tempo::TempoMap;
use chip::auto::AutoPoint;
use std::time::Duration;

/// A small deterministic random source (no dependency; the same run every time).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    /// In `0..n`.
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

fn blep_ns(sr: u32) -> u64 {
    chip::blep::DELAY as u64 * 1_000_000_000 / sr as u64
}

/// A core at `sr` with MIDI attached, its command queue, garbage and shared
/// state, the ports' inlet and the placed events, on a made-up epoch.
struct Rig {
    core: Box<Core>,
    tx: rtrb::Producer<Command>,
    _garbage: rtrb::Consumer<Garbage>,
    shared: Arc<Shared>,
    inlet: Arc<Inlet>,
    placed: rtrb::Consumer<Placed>,
    epoch: Instant,
}

fn rig(sr: u32, clock: Clock) -> Rig {
    let (tx, rx) = rtrb::RingBuffer::new(64);
    let (gtx, grx) = rtrb::RingBuffer::new(8);
    let shared = Arc::new(Shared::default());
    let epoch = Instant::now();
    let mut core = Core::new(sr, rx, gtx, shared.clone(), epoch);
    let (inlet, outlet, placed) = channels(epoch, clock);
    core.attach_midi(outlet);
    Rig { core, tx, _garbage: grx, shared, inlet, placed, epoch }
}

impl Rig {
    fn at(&self, ns: u64) -> Instant {
        self.epoch + Duration::from_nanos(ns)
    }

    fn send(&mut self, cmd: Command) {
        self.tx.push(cmd).ok().unwrap();
    }

    /// One callback that starts at `t0` (made-up clock), heard `ahead` later
    /// (plus the band-limiting delay, as the core adds it).
    fn callback(&mut self, out: &mut [f32], t0: u64, ahead: u64) {
        let started = self.core_now();
        self.core.process_at(out, 2, ahead, t0, started);
    }

    fn core_now(&self) -> u64 {
        self.epoch.elapsed().as_nanos() as u64
    }

    fn take(&mut self) -> Vec<Placed> {
        let mut v = Vec::new();
        while let Ok(p) = self.placed.pop() {
            v.push(p);
        }
        v
    }
}

fn note_on(k: u64) -> [u8; 3] {
    [0x90, 36 + (k % 48) as u8, 1 + (k % 126) as u8]
}

/// What the test knows of one callback, kept on its own (not read back from
/// the engine): its first frame and when that frame is heard.
#[derive(Clone, Copy)]
struct Cb {
    frame0: u64,
    heard_ns: u64,
}

/// The frame heard at `t`: the newest callback heard at or before it, then
/// counted frame by frame (frame j of it is heard at heard_ns + j/sr s).
fn frame_heard(cbs: &[Cb], sr: u64, t: u64) -> (u64, u64, u64) {
    let (i, cb) = cbs.iter().enumerate().rev().find(|(_, c)| c.heard_ns <= t).map(|(i, c)| (i, *c)).unwrap();
    let dt = (t - cb.heard_ns) as u128;
    let mut j = 0u64;
    while ((j + 1) as u128) * 1_000_000_000 <= dt * sr as u128 {
        j += 1;
    }
    (i as u64, cb.frame0 + j, j)
}

fn pt(tick: u32, value: f32, curve: f32) -> AutoPoint {
    AutoPoint { tick, value, curve }
}

/// What a configuration plays.
#[derive(Clone, Copy, PartialEq)]
enum Play {
    Stopped,
    /// 300 BPM, looping 960..2880 ticks (a wrap every 0.4 s).
    Loop,
    /// A tempo ramp 90 -> 260 BPM with a curve, looping 480..5760.
    RampLoop,
}

fn ramp_map() -> TempoMap {
    TempoMap::build(&[pt(0, 90.0, 0.0), pt(3840, 260.0, 0.5), pt(5760, 120.0, 0.0)]).unwrap()
}

fn song(play: Play) -> SongSnapshot {
    let s = SongSnapshot::build(std::iter::empty::<crate::song::ClipInput>(), 1);
    match play {
        Play::RampLoop => s.with_tempo(Some(Arc::new(ramp_map()))),
        _ => s,
    }
}

/// The commands that set the song up, in the order sent (the reference
/// player gets the same).
fn setup(play: Play) -> Vec<Command> {
    let mut v = vec![Command::Song(Box::new(song(play)))];
    match play {
        Play::Stopped => v.push(Command::Seek(1234.0)),
        Play::Loop => v.extend([Command::Bpm(300.0), Command::LoopEnd(2880.0), Command::LoopStart(960.0), Command::Play]),
        Play::RampLoop => v.extend([Command::LoopEnd(RAMP_LOOP.1), Command::LoopStart(RAMP_LOOP.0), Command::Play]),
    }
    v
}

/// The song position at output frame `f` and `f + 1`, from an offline render
/// of the same song by its own player (rendered up to the frame asked for).
struct Reference {
    m: Box<Mixdown>,
    snap: SongSnapshot,
    rendered: u64,
    buf: Vec<f32>,
    last: Option<(u64, f64, f64)>,
}

impl Reference {
    fn new(sr: u32, play: Play) -> Reference {
        let mut m = Box::new(Mixdown::new(sr as f64));
        match play {
            Play::Stopped => m.player.seek(1234.0),
            Play::Loop => {
                m.player.set_bpm(300.0);
                m.player.set_loop_end(2880.0);
                m.player.set_loop_start(960.0);
                m.player.play();
            }
            Play::RampLoop => {
                m.player.set_loop_end(5760.0);
                m.player.set_loop_start(480.0);
                m.player.play();
            }
        }
        Reference { m, snap: song(play), rendered: 0, buf: vec![0.0; 8192], last: None }
    }

    fn advance_to(&mut self, f: u64) {
        while self.rendered < f {
            let n = ((f - self.rendered) as usize).min(self.buf.len());
            self.m.render(&self.snap, &mut self.buf[..n]);
            self.rendered += n as u64;
        }
    }

    /// (position at frame f, at frame f + 1).
    fn around(&mut self, f: u64) -> (f64, f64) {
        if let Some((g, a, b)) = self.last.filter(|l| l.0 == f) {
            let _ = g;
            return (a, b);
        }
        assert!(f >= self.rendered, "events come in frame order");
        self.advance_to(f);
        let a = self.m.player.position();
        self.advance_to(f + 1);
        let b = self.m.player.position();
        self.last = Some((f, a, b));
        (a, b)
    }
}

/// How far a position may sit from the offline render's (whose positions are
/// on whole CPU cycles): 0.01 tick, 2 µs at 300 BPM.
const TICK_ROOM: f64 = 0.01;

/// The ramp's loop (ticks).
const RAMP_LOOP: (f64, f64) = (480.0, 5760.0);
/// Under the ramp the audio thread looks the position up in the map: how far
/// it may sit from the test's own lookup (the player's time is on whole CPU
/// cycles; at 260 BPM one is 0.0023 tick). The worst seen is printed.
const RAMP_ROOM: f64 = TICK_ROOM;
const RAMP_ROOM_WRAPPED: f64 = TICK_ROOM;

/// The tempo map's position at output frame `frame` (fractional) of a song
/// that started playing at frame 0: its time in CPU cycles, wrapped in time at
/// the loop's end as the player wraps it, looked up in the map.
fn ramp_exact(sr: u32, frame: f64) -> f64 {
    let map = ramp_map();
    let v = map.view();
    let t = frame * chip::tables::CPU_HZ_NTSC / sr as f64;
    let (ts, te) = (v.cycles_at(RAMP_LOOP.0), v.cycles_at(RAMP_LOOP.1));
    let t = if t >= te { ts + (t - te) % (te - ts) } else { t };
    v.tick_at(t)
}

/// The stored tick (the nearest one) is the same as the exact position's,
/// unless the exact position is within `room` of halfway.
fn nearest(tick: f64, exact: f64, room: f64, sr: u32, block: usize) {
    if (exact - exact.floor() - 0.5).abs() > room {
        assert_eq!(tick.round(), exact.round(), "the stored tick is the nearest one (sr {sr}, block {block}: {tick} vs {exact})");
    }
}

struct Outcome {
    events: usize,
    worst_tick: f64,
    /// Under a ramp, in a callback that wrapped the loop.
    worst_wrap: f64,
    wraps: usize,
}

/// One configuration of the spec's "sample-accurate (mapping)" check: events
/// with chosen stamps go through the real bridge and the real callback ring
/// while callbacks of `block` frames run at `sr` on a made-up clock; each
/// must land on the frame the test works out on its own (0 samples off) and
/// between that frame's song positions in an offline render.
fn mapping_run(sr: u32, block: usize, play: Play, seconds: f64) -> Outcome {
    let mut r = rig(sr, Clock::Measured);
    for c in setup(play) {
        r.send(c);
    }
    let mut reference = Reference::new(sr, play);
    let mut feed = r.inlet.feed().unwrap();
    let mut rng = Lcg(sr as u64 * 7919 + block as u64);
    let mut out = vec![0f32; block * 2];
    let period = block as u64 * 1_000_000_000 / sr as u64;
    // The driver's clock: its own origin (µs), unknown to the bridge.
    let driver0_us: u64 = 987_654_321;
    // The device plays frame f at `start + f / sr`; each callback starts a
    // little before its first frame is due, by a varying amount (scheduling).
    let start = 1_000_000_000u64;
    let total = (seconds * sr as f64) as u64 / block as u64;
    let mut cbs: Vec<Cb> = Vec::new();
    let mut sent = 0u64;
    let mut last_t0 = 0u64;
    let mut last_arrival = 0u64;
    let (mut worst_tick, mut worst_wrap, mut wraps, mut events) = (0f64, 0f64, 0usize, 0usize);
    let mut last_ticks: Option<f64> = None;
    for k in 0..total {
        let frame0 = k * block as u64;
        let heard = start + (frame0 as u128 * 1_000_000_000 / sr as u128) as u64;
        let lead = 2 * period + rng.below(period / 16 + 1);
        let t0 = heard - lead;
        let ahead = lead - blep_ns(sr);
        // Notes played since the last callback started (on whole µs: the
        // stamps' unit), in order, delivered in order (one port is one cable)
        // before this one starts. The first of each callback arrives at once,
        // so the bridge's minimum is the clocks' true offset.
        let mut expected: Vec<(u64, u64)> = Vec::new(); // (note number, true t)
        if k >= 4 {
            let mut ts: Vec<u64> = (0..3 + block as u64 / 128).map(|_| (last_t0 + 1_000 + rng.below(t0 - last_t0 - 2_000)) / 1_000 * 1_000).collect();
            ts.sort();
            for (j, t) in ts.into_iter().enumerate() {
                let delay = if j == 0 { 0 } else { rng.below(150_000) };
                let arrival = (t + delay).max(last_arrival).min(t0);
                last_arrival = arrival;
                let stamp_us = driver0_us + t / 1_000;
                assert!(feed.push(1, stamp_us, r.at(arrival), &note_on(sent)));
                expected.push((sent, t));
                sent += 1;
            }
        }
        last_t0 = t0;
        r.callback(&mut out, t0, ahead);
        cbs.push(Cb { frame0, heard_ns: heard });
        let got = r.take();
        assert_eq!(got.len(), expected.len(), "sr {sr}, block {block}, callback {k}");
        for (p, &(n, t)) in got.iter().zip(&expected) {
            assert_eq!(p.event.bytes, note_on(n), "in the order played");
            assert_eq!(p.event.at_ns, t, "the bridge gives the moment it was played (note {n})");
            let (_, want, _) = frame_heard(&cbs, sr as u64, t);
            assert_eq!(p.heard.frame, want, "sr {sr}, block {block}: 0 samples off (note {n}, t {t})");
            assert!(!p.heard.early);
            let tick = p.heard.ticks;
            // Where in its frame the moment falls (the fraction of a sample).
            let frac = {
                let cb = cbs.iter().rev().find(|c| c.heard_ns <= t).unwrap();
                let exact = (t - cb.heard_ns) as f64 * sr as f64 / 1e9;
                exact - exact.floor()
            };
            // Did the loop wrap inside the callback that rendered it?
            let w = r.shared.window(want / block as u64).unwrap();
            let wrapped = w.ticks_end < w.ticks;
            match play {
                Play::Stopped => {
                    assert!(!p.heard.playing);
                    assert_eq!(tick, 1234.0);
                }
                Play::Loop => {
                    // Between its frame's song position and the next one's in
                    // an offline render (positions on whole CPU cycles: one is
                    // 0.0027 tick at 300 BPM and 44.1 kHz, hence the room).
                    let (a, b) = reference.around(want);
                    if b < a {
                        // The loop wrapped between these two frames.
                        assert!(tick >= a - TICK_ROOM || tick <= b + TICK_ROOM, "{tick} not in [{a}, end) or [start, {b}]");
                    } else {
                        assert!(tick >= a - TICK_ROOM && tick <= b + TICK_ROOM, "sr {sr}, block {block}: tick {tick} outside [{a}, {b}] at frame {want}");
                        let exact = a + (b - a) * frac;
                        worst_tick = worst_tick.max((tick - exact).abs());
                        nearest(tick, exact, TICK_ROOM, sr, block);
                    }
                }
                Play::RampLoop => {
                    // The map's own position at the song time of that moment.
                    let exact = ramp_exact(sr, want as f64 + frac);
                    let mut d = tick - exact;
                    if d.abs() > 2_000.0 {
                        // Either side of the loop's wrap.
                        d -= d.signum() * (RAMP_LOOP.1 - RAMP_LOOP.0);
                    }
                    if wrapped {
                        worst_wrap = worst_wrap.max(d.abs());
                    } else {
                        worst_tick = worst_tick.max(d.abs());
                    }
                    let room = if wrapped { RAMP_ROOM_WRAPPED } else { RAMP_ROOM };
                    assert!(d.abs() < room, "sr {sr}, block {block}: tick {tick} vs the map's {exact} (wrapped: {wrapped})");
                    if !wrapped {
                        nearest(tick, exact, room, sr, block);
                    }
                }
            }
            if let Some(l) = last_ticks {
                if play != Play::Stopped && tick < l {
                    // Only a loop wrap moves the position back.
                    assert!(tick < l - 100.0, "{l} -> {tick}");
                    wraps += 1;
                }
            }
            last_ticks = Some(tick);
            events += 1;
        }
    }
    assert!(events > 100, "{events}");
    let sh = &r.shared;
    assert_eq!(sh.midi_events.load(Ordering::Relaxed), sent);
    assert_eq!((sh.midi_early.load(Ordering::Relaxed), sh.midi_lost.load(Ordering::Relaxed), sh.midi_unplaced.load(Ordering::Relaxed)), (0, 0, 0));
    assert_eq!(r.inlet.lost.load(Ordering::Relaxed), 0);
    // No dropout: the detectors stay at zero on this steady made-up clock.
    assert_eq!((sh.xrun_starved.load(Ordering::Relaxed), sh.xrun_late.load(Ordering::Relaxed)), (0, 0));
    Outcome { events, worst_tick, worst_wrap, wraps }
}

/// The spec's "sample-accurate (mapping)" exit (batch 6 §6): 64 to 2048
/// frames, 44.1, 48 and 96 kHz, playing across loop wraps and stopped.
#[test]
fn a_played_note_lands_on_the_frame_heard_then_at_every_buffer_size_and_rate() {
    for sr in [44_100u32, 48_000, 96_000] {
        for block in [64usize, 128, 256, 441, 512, 1024, 2048] {
            let o = mapping_run(sr, block, Play::Loop, 1.3);
            assert!(o.wraps >= 2, "sr {sr} block {block}: {} loop wraps", o.wraps);
            println!("{sr} Hz, {block} frames: {} notes, 0 samples off, worst tick difference {:.4}, {} loop wraps", o.events, o.worst_tick.max(o.worst_wrap), o.wraps);
        }
        mapping_run(sr, 256, Play::Stopped, 0.3);
    }
}

/// The same under a tempo ramp with a curve and a loop: the position comes
/// from the positions the player was at before and after each callback.
#[test]
fn a_played_note_lands_on_the_frame_heard_then_under_a_tempo_ramp() {
    for (sr, block) in [(48_000u32, 64usize), (44_100, 2048), (96_000, 512)] {
        let o = mapping_run(sr, block, Play::RampLoop, 2.5);
        assert!(o.wraps >= 1, "{}", o.wraps);
        println!("ramp, {sr} Hz, {block} frames: {} notes, 0 samples off, worst tick difference {:.4} ({:.4} in a callback that wrapped the loop), {} loop wraps", o.events, o.worst_tick, o.worst_wrap, o.wraps);
    }
}

/// One simulated hour of the measured bridge: the driver's clock runs fast or
/// slow by up to 100 ppm against the engine's, delivery takes 0.1 to 3 ms.
/// Returns (worst error, mean error) in ns.
fn hour(ppm: f64, ms_stamps: bool, seed: u64) -> (u64, f64) {
    let mut b = Bridge::new(Clock::Measured);
    let mut rng = Lcg(seed);
    let origin_us = 4_000_000_000u64; // the driver's clock at engine time 0, µs
    let (mut t, mut last, mut worst, mut sum, mut n) = (1_000_000_000u64, 0u64, 0u64, 0f64, 0u64);
    let end = 3_600_000_000_000u64 + t;
    while t < end {
        // Notes 20 to 80 ms apart, with pauses of up to 10 s now and then.
        t += 20_000_000 + rng.below(60_000_000);
        if rng.below(1000) == 0 {
            t += rng.below(10_000_000_000);
        }
        let driver_us = origin_us as f64 + t as f64 * (1.0 + ppm * 1e-6) / 1e3;
        let mut stamp_us = driver_us as u64;
        if ms_stamps {
            stamp_us = stamp_us / 1000 * 1000;
        }
        let delay = 100_000 + if rng.below(4) == 0 { 0 } else { rng.below(2_900_000) };
        let arrived = t + delay;
        let got = b.map(stamp_us, arrived);
        assert!(got >= last, "steps back: {last} -> {got}");
        assert!(got <= arrived, "placed after it arrived");
        // The engine time of the stamp's own moment (the driver's clock read back).
        let err = got.abs_diff(t);
        worst = worst.max(err);
        sum += err as f64;
        n += 1;
        last = got;
    }
    assert!(n > 50_000, "{n}");
    (worst, sum / n as f64)
}

/// Spec risk R3: the clocks drift. Over an hour of notes the bridge follows
/// the drift, never steps back and never places a note after it arrived;
/// the error stays within the quickest delivery plus two seconds of drift.
#[test]
fn the_bridge_follows_a_drifting_driver_clock_for_an_hour() {
    for ppm in [-100.0, 0.0, 37.0, 100.0] {
        let (worst, mean) = hour(ppm, false, 11 + ppm as u64);
        println!("{ppm:+} ppm, µs stamps: worst {:.3} ms, mean {:.3} ms", worst as f64 / 1e6, mean / 1e6);
        // A note after a long pause has only itself in the window: its whole
        // delivery (at most 3 ms) is the error; otherwise 0.1 ms + 0.2 ms.
        assert!(worst <= 3_000_000 + 1_000, "{worst}");
        assert!(mean < 600_000.0, "{mean}");
    }
    // Windows stamps are whole milliseconds (spec R2): up to 1 ms more.
    let (worst, mean) = hour(50.0, true, 5);
    println!("+50 ppm, ms stamps: worst {:.3} ms, mean {:.3} ms", worst as f64 / 1e6, mean / 1e6);
    assert!(worst <= 4_000_000 + 1_000, "{worst}");
    assert!(mean < 1_200_000.0, "{mean}");
}

/// The window really is the last 2 seconds: after the quickest delivery
/// leaves it, the offset is the next quickest.
#[test]
fn the_window_forgets_after_two_seconds() {
    let mut b = Bridge::new(Clock::Measured);
    // Engine time = stamp + 1 s; the first note arrives at once.
    assert_eq!(b.map(0, 1_000_000_000), 1_000_000_000);
    // 0.5 ms late each: placed on their stamps (the first is still in the window).
    assert_eq!(b.map(1_000_000, 2_000_500_000), 2_000_000_000);
    assert_eq!(b.map(1_900_000, 2_900_500_000), 2_900_000_000);
    // 2.1 s after the first: it left the window; the next quickest is 0.5 ms.
    assert_eq!(b.map(2_100_000, 3_100_500_000), 3_100_500_000);
}

/// macOS: host time is the engine's own clock, so a stamp maps by one
/// subtraction, whatever the delivery took. A stamp that can't be right
/// (after its arrival, or more than a second before) falls back to the
/// measured bridge and is counted.
#[test]
fn an_exact_clock_maps_by_one_subtraction() {
    let origin = 7_000_000_000i64; // host ns at the engine's epoch
    let mut b = Bridge::new(Clock::Exact { origin_ns: origin });
    for (t, delay) in [(1_000_000_000u64, 3_000_000u64), (1_500_000_000, 0), (1_700_000_000, 900_000)] {
        let stamp_us = (t as i64 + origin) as u64 / 1000;
        assert_eq!(b.map(stamp_us, t + delay), t);
    }
    assert_eq!(b.exact_refused, 0);
    // A stamp 5 ms after its own arrival: refused.
    let t = 2_000_000_000u64;
    let got = b.map((t as i64 + origin) as u64 / 1000 + 5_000, t);
    assert_eq!(b.exact_refused, 1);
    assert!(got <= t && got >= 1_700_000_000, "{got}");
    // This machine's clock: exact on macOS only.
    let c = Clock::for_this_system(Instant::now());
    assert_eq!(matches!(c, Clock::Exact { .. }), cfg!(target_os = "macos"));
}

/// Sixteen ports feed the audio thread at once; a seventeenth is counted and
/// gets none; a port that closes gives its ring back, and what it sent
/// before closing is still placed.
#[test]
fn ports_take_rings_and_give_them_back() {
    let mut r = rig(48_000, Clock::Measured);
    let mut feeds: Vec<PortFeed> = (0..PORT_SLOTS).map(|_| r.inlet.feed().unwrap()).collect();
    let mut slots: Vec<u8> = feeds.iter().map(|f| f.slot()).collect();
    slots.sort();
    assert_eq!(slots, (0..PORT_SLOTS as u8).collect::<Vec<_>>());
    assert!(r.inlet.feed().is_none());
    assert_eq!(r.inlet.unslotted.load(Ordering::Relaxed), 1);
    let mut out = vec![0f32; 256 * 2];
    r.callback(&mut out, 1_000_000, 10_000_000);
    let now = r.at(2_000_000);
    for (i, f) in feeds.iter_mut().enumerate() {
        assert!(f.push(i as u16, 5, now, &[0x90, 60, 100]));
    }
    // Port 3 closes before the audio thread pops.
    drop(feeds.remove(3));
    assert_eq!(r.inlet.free_slots(), 1);
    r.callback(&mut out, 6_333_333, 10_000_000);
    let mut ports: Vec<u16> = r.take().iter().map(|p| p.event.port).collect();
    ports.sort();
    assert_eq!(ports, (0..PORT_SLOTS as u16).collect::<Vec<_>>());
    let again = r.inlet.feed().unwrap();
    assert_eq!(again.slot(), slots[3]);
    // Not channel messages: left out.
    let mut f = again;
    assert!(!f.push(0, 1, now, &[]));
    assert!(!f.push(0, 1, now, &[0xF0, 1, 2, 3, 0xF7]));
}

/// A note before every callback the ring keeps is placed on the oldest one
/// and counted; one before any callback at all can't be placed and is
/// counted too.
#[test]
fn notes_outside_the_ring_are_counted() {
    let mut r = rig(48_000, Clock::Measured);
    let mut f = r.inlet.feed().unwrap();
    let mut out = vec![0f32; 64 * 2];
    // Before any callback: nothing to place it on yet.
    assert_eq!(r.shared.heard_at(0), None);
    assert!(f.push(0, 1, r.at(1_000), &[0x90, 60, 1]));
    let period = 64 * 1_000_000_000 / 48_000u64;
    let lat = 5_000_000;
    // The note is popped by the first callback, placed on its first frame: its
    // window is recorded before the rings are popped. Heard 5 ms after it was
    // played: the first callback is heard after the note, so it is early.
    r.callback(&mut out, 2_000, lat);
    let first = r.take();
    assert_eq!(first.len(), 1);
    assert!(first[0].heard.early);
    assert_eq!(first[0].heard.frame, 0);
    for k in 1..(crate::shared::CALLBACKS as u64 + 10) {
        r.callback(&mut out, 2_000 + k * period, lat);
    }
    assert!(r.shared.window(r.shared.windows() - crate::shared::CALLBACKS as u64 - 1).is_none(), "overwritten");
    assert!(f.push(0, 2, r.at(3_000), &[0x90, 61, 1]));
    r.callback(&mut out, 2_000 + 600 * period, lat);
    let oldest = r.shared.window(r.shared.windows() - crate::shared::CALLBACKS as u64).unwrap();
    let p = r.take();
    assert_eq!(p.len(), 1);
    assert!(p[0].heard.early);
    assert_eq!(p[0].heard.frame, oldest.frame0);
    assert_eq!(r.shared.midi_early.load(Ordering::Relaxed), 2);
}

/// Nobody takes the placed events: the ring fills, the rest are counted, and
/// the audio thread never waits. A port's own ring full: counted at the port.
#[test]
fn full_rings_count_and_never_block() {
    let mut r = rig(48_000, Clock::Measured);
    let mut f = r.inlet.feed().unwrap();
    let mut out = vec![0f32; 64 * 2];
    let period = 64 * 1_000_000_000 / 48_000u64;
    let mut sent = 0u64;
    for k in 0..40u64 {
        for _ in 0..PER_CALLBACK {
            assert!(f.push(0, sent, r.at(k * period), &[0x80, 60, 0]));
            sent += 1;
        }
        r.callback(&mut out, k * period + 1, 1_000_000);
    }
    let sh = &r.shared;
    assert_eq!(sh.midi_events.load(Ordering::Relaxed), sent);
    assert_eq!(sh.midi_lost.load(Ordering::Relaxed), sent - PLACED_RING as u64);
    assert_eq!(r.take().len(), PLACED_RING);
    // The port's ring: 1024 fit; the rest are counted where they were pushed.
    for i in 0..(PORT_RING as u64 + 10) {
        let ok = f.push(0, i, r.at(40 * period), &[0x80, 60, 0]);
        assert_eq!(ok, i < PORT_RING as u64);
    }
    assert_eq!(r.inlet.lost.load(Ordering::Relaxed), 10);
}

/// The audio thread places at most PER_CALLBACK events per callback; the rest
/// wait in their rings and are placed by their stamps one callback later,
/// with every port served in turn.
#[test]
fn a_burst_waits_for_the_next_callback_and_keeps_its_places() {
    let mut r = rig(48_000, Clock::Measured);
    let mut feeds: Vec<PortFeed> = (0..4).map(|_| r.inlet.feed().unwrap()).collect();
    let mut out = vec![0f32; 128 * 2];
    let period = 128 * 1_000_000_000 / 48_000u64;
    for k in 0..8 {
        r.callback(&mut out, k * period, 3 * period);
    }
    let t = 6 * period;
    for (p, f) in feeds.iter_mut().enumerate() {
        for i in 0..100u64 {
            // All stamped at the same moment (each port's first arrives at once).
            assert!(f.push(p as u16, 1_000, r.at(t + i), &[0x90, i as u8, 1]));
        }
    }
    r.callback(&mut out, 8 * period, 3 * period);
    let a = r.take();
    assert_eq!(a.len(), PER_CALLBACK);
    assert_eq!(r.core.midi().unwrap().waiting(), 400 - PER_CALLBACK);
    r.callback(&mut out, 9 * period, 3 * period);
    let b = r.take();
    assert_eq!(a.len() + b.len(), 400);
    let frame = a[0].heard.frame;
    assert!(a.iter().chain(&b).all(|p| p.heard.frame == frame && p.event.at_ns == t), "one moment, one frame, whichever callback placed it");
}

/// The frame counter runs across stream rebuilds and a new sample rate; each
/// callback keeps its own rate.
#[test]
fn the_frame_counter_runs_across_a_rate_change() {
    let mut r = rig(48_000, Clock::Measured);
    let mut out = vec![0f32; 480 * 2];
    for k in 0..10 {
        r.callback(&mut out, k * 10_000_000, 20_000_000);
    }
    r.core.set_sample_rate(96_000);
    r.core.stream_started();
    for k in 10..20 {
        r.callback(&mut out, 100_000_000 + k * 5_000_000, 20_000_000);
    }
    let w = r.shared.window(19).unwrap();
    assert_eq!((w.frame0, w.sample_rate), (19 * 480, 96_000));
    assert_eq!(r.shared.window(9).unwrap().sample_rate, 48_000);
    // 1 ms into callback 19's heard window at 96 kHz: 96 frames on.
    let h = r.shared.heard_at(w.heard_ns() + 1_000_000).unwrap();
    assert_eq!(h.frame, 19 * 480 + 96);
}

/// The rule for the audio thread and the driver's thread: no allocation and
/// no lock. The message path (bridge and push) runs under the allocation
/// checker on a thread of its own, together with callbacks that pop and
/// place, while this thread holds the inlet's only lock: neither waits for
/// it (they finish), and neither allocates (the checker would abort).
#[test]
fn no_allocation_and_no_lock_on_the_message_path_or_the_audio_thread() {
    let r = rig(48_000, Clock::Measured);
    let mut feed = r.inlet.feed().unwrap();
    let inlet = r.inlet.clone();
    let Rig { mut core, epoch, shared, mut placed, .. } = r;
    let held = inlet.hold_lock();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let mut out = vec![0f32; 256 * 2];
        let period = 256 * 1_000_000_000 / 48_000u64;
        let mut n = 0u64;
        for k in 0..200u64 {
            {
                let _g = NoAllocGuard::new();
                for i in 0..20u64 {
                    let at = epoch + Duration::from_nanos(k * period + i * 1000);
                    if feed.push(0, k * 5_000 + i, at, &[0x90, (i % 128) as u8, 64]) {
                        n += 1;
                    }
                }
            }
            let started = epoch.elapsed().as_nanos() as u64;
            core.process_at(&mut out, 2, 4 * period, k * period + 500, started);
            {
                let _g = NoAllocGuard::new();
                while placed.pop().is_ok() {}
            }
        }
        let _ = done_tx.send(n);
        (core, feed)
    });
    let n = done_rx.recv_timeout(Duration::from_secs(60)).expect("the message path or the callback waited on a lock");
    drop(held);
    let (_core, _feed) = worker.join().unwrap();
    assert_eq!(n, 4000);
    assert_eq!(shared.midi_events.load(Ordering::Relaxed), 4000);
    // An allocation under the guards aborts the test binary (the checker's
    // own test counts violations on purpose, so the shared count isn't read).
}

/// MIDI changes nothing that is heard (the corpus stays the same): two cores
/// play the same song with the same commands on the same clock, one with a
/// stream of notes from four ports; their output is the same, sample for
/// sample, and neither counts a dropout.
#[test]
fn midi_traffic_changes_no_sample_and_adds_no_dropout() {
    let notes: Vec<(u32, u32, u8, Option<u8>)> = (0..32).map(|i| (i * 240, 200, 48 + (i % 24) as u8, None)).collect();
    let snap = SongSnapshot::build([crate::song::ClipInput { lane: 0, start: 0, len: 32 * 240, inst: chip::instrument::NONE, notes: &notes }], 1);
    let run = |midi: bool| {
        let mut r = rig(48_000, Clock::Measured);
        r.send(Command::Song(Box::new(snap.clone())));
        r.send(Command::Play);
        let mut feeds: Vec<PortFeed> = (0..4).map(|_| r.inlet.feed().unwrap()).collect();
        let mut rng = Lcg(3);
        let mut out = vec![0f32; 256 * 2];
        let mut all = Vec::new();
        let period = 256 * 1_000_000_000 / 48_000u64;
        for k in 0..400u64 {
            if midi {
                for f in feeds.iter_mut() {
                    for _ in 0..rng.below(80) {
                        f.push(0, k * 5_000, r.at(k * period), &note_on(rng.next()));
                    }
                }
            }
            r.callback(&mut out, k * period + 1_000, 3 * period);
            all.extend_from_slice(&out);
            r.take();
        }
        let sh = &r.shared;
        let drops = (sh.xrun_starved.load(Ordering::Relaxed), sh.xrun_late.load(Ordering::Relaxed), sh.midi_lost.load(Ordering::Relaxed), r.inlet.lost.load(Ordering::Relaxed));
        (all, drops, sh.midi_events.load(Ordering::Relaxed))
    };
    let (quiet, d0, n0) = run(false);
    let (busy, d1, n1) = run(true);
    assert!(quiet.iter().any(|v| v.abs() > 0.01), "the song plays");
    assert!(quiet == busy, "MIDI input changed the output");
    assert_eq!((d0, d1), ((0, 0, 0, 0), (0, 0, 0, 0)));
    assert_eq!(n0, 0);
    assert!(n1 > 10_000, "{n1}");
}

/// What MIDI adds to a 256-frame callback: an idle outlet (16 empty rings),
/// and a full one (PER_CALLBACK events placed). Measured, not a threshold
/// (the gates' perf scenes are the threshold).
#[test]
fn the_cost_per_callback() {
    let measure = |events: usize| {
        let mut r = rig(48_000, Clock::Measured);
        let mut f = r.inlet.feed().unwrap();
        let mut out = vec![0f32; 256 * 2];
        let period = 256 * 1_000_000_000 / 48_000u64;
        for k in 0..16 {
            r.callback(&mut out, k * period, 3 * period);
        }
        let mut place_ns = Vec::new();
        for k in 16..400u64 {
            for i in 0..events as u64 {
                f.push(0, k * 5_000 + i, r.at(k * period), &[0x90, 60, 1]);
            }
            let t = Instant::now();
            r.callback(&mut out, k * period, 3 * period);
            place_ns.push(t.elapsed().as_nanos() as f64);
            r.take();
        }
        place_ns.sort_by(f64::total_cmp);
        place_ns[place_ns.len() / 2]
    };
    let (none, full) = (measure(0), measure(PER_CALLBACK));
    println!("256-frame callback: {:.1} us with no MIDI, {:.1} us placing {} events ({:.0} ns each)", none / 1e3, full / 1e3, PER_CALLBACK, (full - none) / PER_CALLBACK as f64);
}

