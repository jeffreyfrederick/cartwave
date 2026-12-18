//! Engine -> UI state, published by the audio thread with atomics only.
//! The UI reads it on its own frame tick; the audio thread never calls the UI.

use chip::driver::LANES;
use std::sync::atomic::{fence, AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};

/// Callback-time histogram: buckets of 0.1% of the buffer period, 0..20%,
/// plus one overflow bucket (the exact maximum is kept separately).
pub const HIST_BUCKETS: usize = 201;
pub const HIST_STEP_PERMILLE: u64 = 1;

/// Callbacks kept in the callback ring (RC2; spec §2.1: the last 512).
pub const CALLBACKS: usize = 512;

/// Position snapshot, written once per callback under a sequence lock.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PositionSnapshot {
    /// Song position (ticks) of the first frame of the last rendered buffer.
    pub ticks: f64,
    /// Song ticks per output frame.
    pub ticks_per_frame: f64,
    pub loop_start: f64,
    pub loop_end: f64,
    pub playing: bool,
    /// When the callback that rendered it started (ns since the engine epoch).
    pub callback_ns: u64,
    /// From the callback start until the first frame of that buffer is played
    /// (cpal's playback - callback timestamps, plus the band-limiting delay).
    pub latency_ns: u64,
    pub sample_rate: u32,
}

/// One callback as the callback ring keeps it (RC2): which frames it
/// rendered, when they are heard, and the song positions they hold.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CallbackRecord {
    /// The running frame counter at its first frame (frames rendered since
    /// the engine started, across stream rebuilds).
    pub frame0: u64,
    pub frames: u32,
    /// When the callback started (ns since the engine epoch).
    pub callback_ns: u64,
    /// From `callback_ns` until its first frame is heard (as in
    /// [`PositionSnapshot::latency_ns`]).
    pub latency_ns: u64,
    pub sample_rate: u32,
    /// The song position of its first frame, and after its last one.
    pub ticks: f64,
    pub ticks_end: f64,
    /// Song ticks per frame (the tempo) at its first frame, and after its
    /// last one.
    pub ticks_per_frame: f64,
    pub ticks_per_frame_end: f64,
    pub loop_start: f64,
    pub loop_end: f64,
    pub playing: bool,
    /// The tempo map it played (its id; 0: none, the steady tempo).
    pub tempo_id: u64,
}

impl CallbackRecord {
    /// When its first frame is heard (ns since the epoch).
    pub fn heard_ns(&self) -> u64 {
        self.callback_ns + self.latency_ns
    }

    /// Where the frame heard at `t_ns` is (`t_ns` at or after `heard_ns`).
    fn place(&self, t_ns: u64, early: bool) -> Heard {
        let dt = t_ns.saturating_sub(self.heard_ns());
        let sr = self.sample_rate.max(1) as u64;
        // Integer: the sample index has no rounding error.
        let into = (dt as u128 * sr as u128 / 1_000_000_000) as u64;
        let x = dt as f64 * sr as f64 / 1e9;
        let ticks = if !self.playing {
            self.ticks
        } else if self.ticks_end >= self.ticks && self.frames > 0 && x <= self.frames as f64 {
            // Between the player's positions and tempos at both ends (a cubic
            // Hermite curve): exact at a steady tempo, and it follows a ramp
            // that bends inside the callback.
            let n = self.frames as f64;
            let s = x / n;
            let (s2, s3) = (s * s, s * s * s);
            (2.0 * s3 - 3.0 * s2 + 1.0) * self.ticks
                + (s3 - 2.0 * s2 + s) * n * self.ticks_per_frame
                + (3.0 * s2 - 2.0 * s3) * self.ticks_end
                + (s3 - s2) * n * self.ticks_per_frame_end
        } else if self.ticks_end < self.ticks && self.frames > 0 && x <= self.frames as f64 && self.loop_end > 0.0 {
            // It wrapped the loop inside this callback, and a ramp's tempo
            // differs on the two sides: before the wrap, on from the first
            // frame at its tempo; after it, back from the end at the end's.
            let before = self.ticks + x * self.ticks_per_frame;
            if before < self.loop_end {
                before
            } else {
                self.ticks_end - (self.frames as f64 - x) * self.ticks_per_frame_end
            }
        } else {
            // Past its frames (or a position the loop doesn't explain): its
            // tempo from the first frame, wrapped as the player wraps.
            chip::player::wrap_loop(self.ticks + x * self.ticks_per_frame, self.loop_start, self.loop_end)
        };
        Heard { frame: self.frame0 + into, ticks, playing: self.playing, early }
    }

    /// The song position at `t_ns` under the tempo map it played, looked up
    /// in the map: its time in CPU cycles (the map's time of its first
    /// frame's position, plus the cycles since), wrapped at the loop's end in
    /// time as the player wraps it. `None` unless it played that very map.
    fn ticks_in_map(&self, t_ns: u64, map: chip::tempo::Tempo<'_>) -> Option<f64> {
        if !self.playing || map.id == 0 || map.id != self.tempo_id || map.cells.is_empty() {
            return None;
        }
        let dt = t_ns.saturating_sub(self.heard_ns()) as f64;
        let mut t = map.cycles_at(self.ticks) + dt * chip::tables::CPU_HZ_NTSC / 1e9;
        if self.loop_end > 0.0 {
            let start = if self.loop_start < self.loop_end { self.loop_start.max(0.0) } else { 0.0 };
            let (ts, te) = (map.cycles_at(start), map.cycles_at(self.loop_end));
            if t >= te && te > ts {
                t = ts + (t - te) % (te - ts);
            }
        }
        Some(map.tick_at(t))
    }
}

/// Where a moment (an engine time) was heard: the frame coming out of the
/// speakers then, and the song position of that frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Heard {
    /// The running frame number (see [`CallbackRecord::frame0`]).
    pub frame: u64,
    /// The song position (ticks; the loop applied). While stopped: where the
    /// song stood.
    pub ticks: f64,
    pub playing: bool,
    /// Earlier than every callback kept: placed on the oldest one's first
    /// frame instead.
    pub early: bool,
}

#[derive(Default)]
struct CbSlot {
    seq: AtomicU32,
    /// Which callback (its count) the slot holds now.
    index: AtomicU64,
    frame0: AtomicU64,
    frames: AtomicU32,
    callback_ns: AtomicU64,
    latency_ns: AtomicU64,
    sample_rate: AtomicU32,
    ticks: AtomicU64,
    ticks_end: AtomicU64,
    tpf: AtomicU64,
    tpf_end: AtomicU64,
    loop_start: AtomicU64,
    loop_end: AtomicU64,
    playing: AtomicBool,
    tempo_id: AtomicU64,
}

/// The last [`CALLBACKS`] callbacks, written by the audio thread (each slot
/// under its own sequence counter, like the position snapshot) and read by
/// any thread without a lock.
struct CallbackRing {
    slots: Box<[CbSlot]>,
    /// Callbacks written so far.
    count: AtomicU64,
}

impl Default for CallbackRing {
    fn default() -> Self {
        Self { slots: (0..CALLBACKS).map(|_| CbSlot::default()).collect(), count: AtomicU64::new(0) }
    }
}

impl CallbackRing {
    /// The audio thread only (one writer).
    fn write(&self, r: &CallbackRecord) {
        let i = self.count.load(Ordering::Relaxed);
        let s = &self.slots[(i % CALLBACKS as u64) as usize];
        let v = s.seq.load(Ordering::Relaxed);
        s.seq.store(v.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        s.index.store(i, Ordering::Relaxed);
        s.frame0.store(r.frame0, Ordering::Relaxed);
        s.frames.store(r.frames, Ordering::Relaxed);
        s.callback_ns.store(r.callback_ns, Ordering::Relaxed);
        s.latency_ns.store(r.latency_ns, Ordering::Relaxed);
        s.sample_rate.store(r.sample_rate, Ordering::Relaxed);
        s.ticks.store(r.ticks.to_bits(), Ordering::Relaxed);
        s.ticks_end.store(r.ticks_end.to_bits(), Ordering::Relaxed);
        s.tpf.store(r.ticks_per_frame.to_bits(), Ordering::Relaxed);
        s.tpf_end.store(r.ticks_per_frame_end.to_bits(), Ordering::Relaxed);
        s.loop_start.store(r.loop_start.to_bits(), Ordering::Relaxed);
        s.loop_end.store(r.loop_end.to_bits(), Ordering::Relaxed);
        s.playing.store(r.playing, Ordering::Relaxed);
        s.tempo_id.store(r.tempo_id, Ordering::Relaxed);
        s.seq.store(v.wrapping_add(2), Ordering::Release);
        self.count.store(i + 1, Ordering::Release);
    }

    /// Callback number `i`, if the ring still holds it.
    fn read(&self, i: u64) -> Option<CallbackRecord> {
        let s = &self.slots[(i % CALLBACKS as u64) as usize];
        loop {
            let a = s.seq.load(Ordering::Acquire);
            if a & 1 == 1 {
                std::hint::spin_loop();
                continue;
            }
            let index = s.index.load(Ordering::Relaxed);
            let r = CallbackRecord {
                frame0: s.frame0.load(Ordering::Relaxed),
                frames: s.frames.load(Ordering::Relaxed),
                callback_ns: s.callback_ns.load(Ordering::Relaxed),
                latency_ns: s.latency_ns.load(Ordering::Relaxed),
                sample_rate: s.sample_rate.load(Ordering::Relaxed),
                ticks: f64::from_bits(s.ticks.load(Ordering::Relaxed)),
                ticks_end: f64::from_bits(s.ticks_end.load(Ordering::Relaxed)),
                ticks_per_frame: f64::from_bits(s.tpf.load(Ordering::Relaxed)),
                ticks_per_frame_end: f64::from_bits(s.tpf_end.load(Ordering::Relaxed)),
                loop_start: f64::from_bits(s.loop_start.load(Ordering::Relaxed)),
                loop_end: f64::from_bits(s.loop_end.load(Ordering::Relaxed)),
                playing: s.playing.load(Ordering::Relaxed),
                tempo_id: s.tempo_id.load(Ordering::Relaxed),
            };
            fence(Ordering::Acquire);
            if s.seq.load(Ordering::Relaxed) == a {
                return (a != 0 && index == i).then_some(r);
            }
        }
    }
}

#[derive(Default)]
struct Seq {
    seq: AtomicU32,
    ticks: AtomicU64,
    tpf: AtomicU64,
    loop_start: AtomicU64,
    loop_end: AtomicU64,
    playing: AtomicBool,
    callback_ns: AtomicU64,
    latency_ns: AtomicU64,
    sample_rate: AtomicU32,
}

pub struct Hist(pub [AtomicU32; HIST_BUCKETS]);

impl Default for Hist {
    fn default() -> Self {
        Self(std::array::from_fn(|_| AtomicU32::new(0)))
    }
}

impl std::ops::Deref for Hist {
    type Target = [AtomicU32; HIST_BUCKETS];
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[derive(Default)]
pub struct Shared {
    pos: Seq,
    /// The callback ring (RC2): where each moment was heard.
    cbs: CallbackRing,
    /// Per-lane activity (f32 bits, max-merged; the UI takes and clears).
    levels: [AtomicU32; LANES],
    pub note_ons: [AtomicU32; LANES],
    pub sounding: AtomicU8,

    // ---- statistics (monotonic counters unless noted)
    pub callbacks: AtomicU64,
    pub frames: AtomicU64,
    pub cb_ns_sum: AtomicU64,
    /// Max callback duration, ns.
    pub cb_ns_max: AtomicU64,
    /// Max callback duration as permille of its buffer period.
    pub cb_permille_max: AtomicU64,
    pub cb_hist: Hist,
    /// Underrun detectors (see `core.rs`).
    pub xrun_starved: AtomicU64,
    pub xrun_late: AtomicU64,
    pub xrun_overrun: AtomicU64,
    /// Largest gap between callback starts, ns.
    pub max_gap_ns: AtomicU64,
    /// Frames per callback: last, min, max (= buffer capacity).
    pub cb_frames_last: AtomicU32,
    pub cb_frames_min: AtomicU32,
    pub cb_frames_max: AtomicU32,
    /// Playback lead (ns) of the last callback.
    pub ahead_ns: AtomicU64,
    /// Song snapshots applied, and the worst delay from dequeue to the frame
    /// tick that uses it (ns) and from send to dequeue (ns).
    pub edits_applied: AtomicU64,
    pub edit_to_tick_max_ns: AtomicU64,
    pub send_to_engine_max_ns: AtomicU64,
    /// Live playback joined the 6502 engine's timeline (T49b): a play, a
    /// seek or a new console.
    pub console_joins: AtomicU64,
    /// Frame ticks the console's engine played, and the driver played, since
    /// the console arrived.
    pub console_engine_frames: AtomicU64,
    pub console_driver_frames: AtomicU64,
    pub commands: AtomicU64,
    /// Frame ticks run by the driver.
    pub driver_ticks: AtomicU64,
    /// Stream (re)builds, and the current device error (0 = none).
    pub generation: AtomicU32,
    pub device_error: AtomicU32,
    pub stream_running: AtomicBool,
    /// The audio thread's OS id (for per-thread cycle counters).
    pub audio_tid: AtomicU64,
    /// Stream callbacks that found the engine core missing (during rebuilds).
    pub silent_callbacks: AtomicU64,
    /// The Main track's output: the sample peak (|x|, f32 bits, max-merged)
    /// since the UI last took it (Batch 4a §7: PEAK and the master meter).
    pub out_peak: AtomicU32,
    /// The output's sample peak per channel (left, right), for Main's
    /// stereo meters (Batch 4b §7).
    pub out_peak_lr: [AtomicU32; 2],
    /// Overload reports from the audio API (CoreAudio's
    /// `kAudioDeviceProcessorOverload`, which cpal reports as `Xrun`).
    pub overloads: AtomicU64,
    /// Test only (Batch 4c's audio gate): a copy of the first output channel
    /// as handed to the device, for the loopback reference match. Set once by
    /// a harness before it turns the marker on; the audio thread only reads it.
    pub tap: std::sync::OnceLock<std::sync::Arc<crate::testkit::OutputTap>>,
    /// MIDI input (RC2): events the audio thread popped and placed; placed
    /// before every callback kept (on the oldest one); dropped because the
    /// UI's ring was full; and popped before any callback was kept.
    pub midi_events: AtomicU64,
    pub midi_early: AtomicU64,
    pub midi_lost: AtomicU64,
    pub midi_unplaced: AtomicU64,
    /// Monitoring (RC4): notes and pedal moves mixed; mixed late (they
    /// waited longer than a callback: on its first frame); left out (no
    /// room in a callback). `monitor_ns`: how long after you play a note you
    /// hear it (one buffer plus the output latency, the last callback's).
    pub monitor_events: AtomicU64,
    pub monitor_late: AtomicU64,
    pub monitor_lost: AtomicU64,
    pub monitor_ns: AtomicU64,
    /// The running frame number (`CallbackRecord::frame0` counting) the last
    /// live event was mixed at.
    pub monitor_frame: AtomicU64,
    /// RC8: the count-in's song ticks left and in all (f64 bits; 0: none
    /// runs), and the metronome's clicks started (count-in included).
    pub count_in_left: AtomicU64,
    pub count_in_total: AtomicU64,
    pub metronome_clicks: AtomicU64,
}

pub mod device_error {
    pub const NONE: u32 = 0;
    /// The device went away and no replacement exists yet.
    pub const NO_DEVICE: u32 = 1;
    /// The default device changed or the stream was invalidated; rebuilding.
    pub const REBUILDING: u32 = 2;
    /// Building a stream failed.
    pub const BUILD_FAILED: u32 = 3;
}

impl Shared {
    pub fn publish_position(&self, p: &PositionSnapshot) {
        let s = &self.pos;
        let v = s.seq.load(Ordering::Relaxed);
        s.seq.store(v.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        s.ticks.store(p.ticks.to_bits(), Ordering::Relaxed);
        s.tpf.store(p.ticks_per_frame.to_bits(), Ordering::Relaxed);
        s.loop_start.store(p.loop_start.to_bits(), Ordering::Relaxed);
        s.loop_end.store(p.loop_end.to_bits(), Ordering::Relaxed);
        s.playing.store(p.playing, Ordering::Relaxed);
        s.callback_ns.store(p.callback_ns, Ordering::Relaxed);
        s.latency_ns.store(p.latency_ns, Ordering::Relaxed);
        s.sample_rate.store(p.sample_rate, Ordering::Relaxed);
        s.seq.store(v.wrapping_add(2), Ordering::Release);
    }

    /// Adds a callback to the callback ring (the audio thread only).
    pub fn record_window(&self, r: &CallbackRecord) {
        self.cbs.write(r);
    }

    /// Callbacks recorded so far.
    pub fn windows(&self) -> u64 {
        self.cbs.count.load(Ordering::Acquire)
    }

    /// Callback number `i` (0 = the first ever), if the ring still holds it.
    pub fn window(&self, i: u64) -> Option<CallbackRecord> {
        self.cbs.read(i)
    }

    /// Where the moment `t_ns` (ns since the engine epoch) was heard: in the
    /// newest callback whose first frame was heard at or before it, the
    /// frame `frame0 + (t − heard) × rate / 10⁹` (rounded down: the sample
    /// playing then) and that frame's song position (spec §2.1, steps 3 and
    /// 4). A moment before every callback kept is placed on the oldest one's
    /// first frame and marked `early`. `None` before the first callback.
    /// Lock-free and allocation-free: the audio thread uses it too.
    ///
    /// Without the tempo map, a position inside a callback under a tempo
    /// ramp is drawn from the player's positions and tempos at the callback's
    /// two ends (exact at a steady tempo); [`Shared::heard_at_in`] looks it
    /// up in the map instead.
    pub fn heard_at(&self, t_ns: u64) -> Option<Heard> {
        self.find(t_ns).map(|(r, t, early)| r.place(t, early))
    }

    /// `heard_at`, with the song's tempo map: a callback that played this
    /// map gets its position from the map itself (the audio thread passes
    /// the song's map).
    pub fn heard_at_in(&self, t_ns: u64, map: chip::tempo::Tempo<'_>) -> Option<Heard> {
        self.find(t_ns).map(|(r, t, early)| {
            let mut h = r.place(t, early);
            if let Some(ticks) = r.ticks_in_map(t, map) {
                h.ticks = ticks;
            }
            h
        })
    }

    /// The callback whose heard window holds `t_ns`, the moment to place
    /// (the oldest one's first frame if it is earlier than all), and whether
    /// it was earlier.
    fn find(&self, t_ns: u64) -> Option<(CallbackRecord, u64, bool)> {
        let n = self.windows();
        let oldest = n.saturating_sub(CALLBACKS as u64);
        let mut i = n;
        let mut first = None;
        while i > oldest {
            i -= 1;
            let Some(r) = self.cbs.read(i) else { break };
            if r.heard_ns() <= t_ns {
                return Some((r, t_ns, false));
            }
            first = Some(r);
        }
        first.map(|r| (r, r.heard_ns(), true))
    }

    /// `None` until the first callback.
    pub fn position(&self) -> Option<PositionSnapshot> {
        let s = &self.pos;
        loop {
            let a = s.seq.load(Ordering::Acquire);
            if a & 1 == 1 {
                std::hint::spin_loop();
                continue;
            }
            let p = PositionSnapshot {
                ticks: f64::from_bits(s.ticks.load(Ordering::Relaxed)),
                ticks_per_frame: f64::from_bits(s.tpf.load(Ordering::Relaxed)),
                loop_start: f64::from_bits(s.loop_start.load(Ordering::Relaxed)),
                loop_end: f64::from_bits(s.loop_end.load(Ordering::Relaxed)),
                playing: s.playing.load(Ordering::Relaxed),
                callback_ns: s.callback_ns.load(Ordering::Relaxed),
                latency_ns: s.latency_ns.load(Ordering::Relaxed),
                sample_rate: s.sample_rate.load(Ordering::Relaxed),
            };
            fence(Ordering::Acquire);
            if s.seq.load(Ordering::Relaxed) == a {
                return if a == 0 { None } else { Some(p) };
            }
        }
    }

    /// Max-merges per-lane levels (non-negative f32 bit patterns order like
    /// the floats).
    pub fn merge_levels(&self, l: &[f32; LANES]) {
        for (a, v) in self.levels.iter().zip(l) {
            a.fetch_max(v.max(0.0).to_bits(), Ordering::Relaxed);
        }
    }

    /// Takes (and clears) the levels accumulated since the last call.
    pub fn take_levels(&self) -> [f32; LANES] {
        let mut r = [0f32; LANES];
        for (o, a) in r.iter_mut().zip(&self.levels) {
            *o = f32::from_bits(a.swap(0, Ordering::Relaxed));
        }
        r
    }

    /// Max-merges the output's sample peak.
    pub fn merge_out_peak(&self, v: f32) {
        self.out_peak.fetch_max(v.abs().to_bits(), Ordering::Relaxed);
    }

    /// Takes (and clears) the output's sample peak.
    /// Max-merges the left and right channels' sample peaks.
    pub fn merge_out_peaks(&self, l: f32, r: f32) {
        self.out_peak_lr[0].fetch_max(l.abs().to_bits(), Ordering::Relaxed);
        self.out_peak_lr[1].fetch_max(r.abs().to_bits(), Ordering::Relaxed);
    }

    /// Takes (and clears) the left and right sample peaks.
    pub fn take_out_peaks(&self) -> (f32, f32) {
        (f32::from_bits(self.out_peak_lr[0].swap(0, Ordering::Relaxed)), f32::from_bits(self.out_peak_lr[1].swap(0, Ordering::Relaxed)))
    }

    pub fn take_out_peak(&self) -> f32 {
        f32::from_bits(self.out_peak.swap(0, Ordering::Relaxed))
    }

    pub fn record_callback(&self, dur_ns: u64, period_ns: u64) {
        self.callbacks.fetch_add(1, Ordering::Relaxed);
        self.cb_ns_sum.fetch_add(dur_ns, Ordering::Relaxed);
        self.cb_ns_max.fetch_max(dur_ns, Ordering::Relaxed);
        let permille = dur_ns * 1000 / period_ns.max(1);
        self.cb_permille_max.fetch_max(permille, Ordering::Relaxed);
        let b = ((permille / HIST_STEP_PERMILLE) as usize).min(HIST_BUCKETS - 1);
        self.cb_hist[b].fetch_add(1, Ordering::Relaxed);
    }

    /// Callback cost summary: (count, mean %, p99 %, max %) of the buffer period.
    pub fn callback_cost(&self) -> (u64, f64, f64, f64) {
        let hist: Vec<u64> = self.cb_hist.iter().map(|a| a.load(Ordering::Relaxed) as u64).collect();
        let n: u64 = hist.iter().sum();
        let mut mean = 0.0;
        let mut p99 = 0.0;
        if n > 0 {
            let mut acc = 0;
            let mut p99_set = false;
            for (i, &c) in hist.iter().enumerate() {
                let pct = (i as f64 + 0.5) * HIST_STEP_PERMILLE as f64 / 10.0;
                mean += pct * c as f64;
                acc += c;
                if !p99_set && acc * 100 >= n * 99 {
                    // Upper edge of the bucket: conservative.
                    p99 = (i as f64 + 1.0) * HIST_STEP_PERMILLE as f64 / 10.0;
                    p99_set = true;
                }
            }
            mean /= n as f64;
        }
        let max = self.cb_permille_max.load(Ordering::Relaxed) as f64 / 10.0;
        (n, mean, p99, max)
    }

    pub fn underruns(&self) -> u64 {
        self.xrun_starved
            .load(Ordering::Relaxed)
            .max(self.xrun_late.load(Ordering::Relaxed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seqlock_roundtrip() {
        let s = Shared::default();
        assert_eq!(s.position(), None);
        let p = PositionSnapshot {
            ticks: 123.5,
            ticks_per_frame: 0.05,
            loop_start: 0.0,
            loop_end: 1000.0,
            playing: true,
            callback_ns: 42,
            latency_ns: 7,
            sample_rate: 48_000,
        };
        s.publish_position(&p);
        assert_eq!(s.position(), Some(p));
    }

    #[test]
    fn levels_max_merge() {
        let s = Shared::default();
        let mut a = [0f32; LANES];
        a[2] = 0.5;
        s.merge_levels(&a);
        a[2] = 0.25;
        a[3] = 1.0;
        s.merge_levels(&a);
        let t = s.take_levels();
        assert_eq!((t[2], t[3]), (0.5, 1.0));
        assert_eq!(s.take_levels(), [0.0; LANES]);
    }

    #[test]
    fn histogram_percentiles() {
        let s = Shared::default();
        for _ in 0..990 {
            s.record_callback(100_000, 10_000_000); // 1%
        }
        for _ in 0..10 {
            s.record_callback(3_000_000, 10_000_000); // 30%
        }
        let (n, mean, p99, max) = s.callback_cost();
        assert_eq!(n, 1000);
        assert!((p99 - 1.0).abs() < 0.6, "{p99}");
        assert!((max - 30.0).abs() < 0.01);
        assert!(mean > 1.0 && mean < 2.0);
    }
}
