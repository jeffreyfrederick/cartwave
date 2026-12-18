//! RC8: the metronome and the recording count-in (the Live 12 reference
//! manual §19.4, §19.4.1, §19.6).
//!
//! - **The click** ticks on every beat while the song plays (§19.4: it starts
//!   with Play), louder and higher on each bar's first beat. It follows the
//!   song: its positions are read from the player each piece of a callback,
//!   so tempo changes, tempo maps and loop wraps move it with the song, and
//!   the meter map ([`Setup::meter`], sent by the UI) says where bars and
//!   beats fall. **Rhythm** (§19.4.1): `Auto` ticks on the time signature's
//!   denominator; a chosen note value ticks at that value when it fits in a
//!   bar, else `Auto` (and again the chosen one where it fits).
//! - **The count-in** (§19.6): Play after a count-in
//!   ([`crate::Command::PlayCountIn`]) clicks that many bars first, the song
//!   stopped, and starts playback on the exact frame the count-in ends, so
//!   the take starts on its first bar. The count-in clicks whether or not
//!   the metronome is on (the manual is silent; ours).
//! - **Never in an export**: only the audio callback (`Core::process`)
//!   mixes it; the offline renders (WAV, NSF, ROM, MIDI) never build a
//!   `Core`. It is mixed after the meters and before the output gain, as a
//!   cue would be: the Main meter shows the song only.
//!
//! Where a click starts: the first frame at or after its tick (within a
//! twentieth of a frame: the player's positions are counted in CPU cycles),
//! so the same song gives the same click frames at any buffer size.
//!
//! No allocation and no lock: the setup is built on the UI thread and comes
//! in a box (the old one goes back to be freed); the rest is fixed fields.

use chip::player::PPQ;

/// A whole note in ticks.
const WHOLE: u32 = 4 * PPQ as u32;
/// A beat that starts within this much of a frame after the frame's
/// position starts on that frame (the positions are counted in CPU cycles,
/// about 1/37 of a frame at 48 kHz).
const EPS: f64 = 0.05;
/// The UI's meter map always starts at tick 0; with none, 4/4.
const FOUR_FOUR: Sig = Sig { num: 4, den: 4 };

/// A time signature (the UI's meter map sends them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sig {
    pub num: u8,
    pub den: u8,
}

impl Sig {
    /// A bar's length in ticks.
    pub fn bar(self) -> u32 {
        self.num.max(1) as u32 * self.beat()
    }

    /// A beat (the denominator's note) in ticks.
    pub fn beat(self) -> u32 {
        WHOLE / self.den.max(1) as u32
    }
}

/// The click's sound (§19.4.1: the menu changes the tick's sound).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sound {
    /// A short sine beep.
    #[default]
    Beep,
    /// A shorter, lower knock.
    Wood,
}

/// What the metronome does (built on the UI thread).
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    /// The Metronome switch.
    pub on: bool,
    /// The Rhythm (§19.4.1): 0 is Auto (the denominator's note); else the
    /// note value it ticks at (2: half notes, 4: quarters, 8, 16).
    pub rhythm: u8,
    pub sound: Sound,
    /// The meter map: where each signature starts (ticks, ascending, the
    /// first at 0). Bars restart at every change, as the UI counts them.
    pub meter: Vec<(u32, Sig)>,
}

impl Default for Setup {
    fn default() -> Self {
        Self { on: false, rhythm: 0, sound: Sound::Beep, meter: Vec::new() }
    }
}

impl Setup {
    /// The signature in force at `tick`.
    pub fn sig_at(&self, tick: f64) -> Sig {
        let i = self.meter.partition_point(|&(t, _)| (t as f64) <= tick);
        if i == 0 {
            self.meter.first().map_or(FOUR_FOUR, |m| m.1)
        } else {
            self.meter[i - 1].1
        }
    }

    /// The tick interval under `sig`: the chosen note value when it fits in
    /// a bar, else the denominator's note (Auto).
    pub fn step(&self, sig: Sig) -> u32 {
        match self.rhythm {
            0 => sig.beat(),
            r => {
                let d = WHOLE / r as u32;
                if d <= sig.bar() {
                    d
                } else {
                    sig.beat()
                }
            }
        }
    }

    /// Calls `f(tick, accent)` for every metronome tick in `[from, to)`
    /// (song ticks), in order; `accent`: a bar's first beat.
    pub fn ticks_in(&self, from: f64, to: f64, mut f: impl FnMut(u32, bool)) {
        let from = from.max(0.0);
        if to <= from {
            return;
        }
        let meter: &[(u32, Sig)] = if self.meter.is_empty() { &[(0, FOUR_FOUR)] } else { &self.meter };
        let mut i = meter.partition_point(|&(t, _)| (t as f64) <= from).max(1) - 1;
        while i < meter.len() {
            let (start, sig) = meter[i];
            let end = meter.get(i + 1).map_or(u64::MAX, |m| m.0 as u64);
            if start as f64 >= to {
                return;
            }
            let (bar, step) = (sig.bar() as u64, self.step(sig) as u64);
            let rel = (from - start as f64).max(0.0) as u64;
            let mut bs = start as u64 + rel / bar * bar;
            while bs < end && (bs as f64) < to {
                let mut t = bs;
                while t < bs + bar && t < end && (t as f64) < to {
                    if t as f64 >= from {
                        f(t as u32, t == bs);
                    }
                    t += step;
                }
                bs += bar;
            }
            i += 1;
        }
    }
}

/// The frame (from a piece's start) a tick `x` frames after its first
/// frame's position starts on.
fn frame_of(x: f64) -> i64 {
    (x - EPS).ceil() as i64
}

/// One click sounding.
#[derive(Clone, Copy, Debug, Default)]
struct Voice {
    left: u32,
    phase: f32,
    inc: f32,
    amp: f32,
    env: f32,
    decay: f32,
}

impl Voice {
    fn start(sound: Sound, accent: bool, sr: f32) -> Voice {
        // (Hz, length in s, decay time constant in s)
        let (hz, len, tau) = match (sound, accent) {
            (Sound::Beep, true) => (1568.0, 0.060, 0.018),
            (Sound::Beep, false) => (1046.5, 0.060, 0.018),
            (Sound::Wood, true) => (1200.0, 0.030, 0.006),
            (Sound::Wood, false) => (800.0, 0.030, 0.006),
        };
        Voice {
            left: (len * sr) as u32,
            phase: 0.0,
            inc: hz / sr,
            amp: if accent { ACCENT_LEVEL } else { LEVEL },
            env: 1.0,
            decay: (-1.0 / (tau * sr)).exp(),
        }
    }

    #[inline]
    fn next(&mut self) -> f32 {
        // The phase moves first: the click's first frame is never 0 (its
        // start is that frame, also for a meter reading it).
        self.phase = (self.phase + self.inc).fract();
        let v = self.amp * self.env * (self.phase * std::f32::consts::TAU).sin();
        self.env *= self.decay;
        self.left -= 1;
        v
    }
}

/// The click's peak on a bar's first beat, and on the others (linear).
pub const ACCENT_LEVEL: f32 = 0.45;
pub const LEVEL: f32 = 0.3;

/// A count-in running: frames since it began, of `total`.
#[derive(Clone, Copy, Debug)]
struct CountIn {
    elapsed: u64,
    total: u64,
    /// Frames per beat, and beats per bar.
    beat: f64,
    per_bar: u32,
    beats: u32,
    /// Song ticks per frame at its start (for the display).
    tpf: f64,
}

/// The audio thread's metronome (`Core` owns it).
pub struct Metronome {
    setup: Box<Setup>,
    voice: Voice,
    count_in: Option<CountIn>,
    /// The last song tick clicked and the running frame it clicked at (a
    /// tick on a piece's edge is never clicked twice).
    last: Option<(u32, u64)>,
    /// Where the next piece is expected to start: (running frame, song
    /// position, ticks per frame). The player counts positions in CPU
    /// cycles, a fraction of a frame off the frame grid in a way that
    /// depends on where a piece starts; following the song on the frame
    /// grid instead keeps every click on the same frame at any buffer size.
    /// A position that differs by half a frame or more (a seek, a jump)
    /// starts again from the player's.
    anchor: Option<(f64, f64, f64)>,
    /// Clicks started (tests read it).
    pub clicks: u64,
}

impl Default for Metronome {
    fn default() -> Self {
        Self::new()
    }
}

impl Metronome {
    pub fn new() -> Self {
        Self { setup: Box::default(), voice: Voice::default(), count_in: None, last: None, anchor: None, clicks: 0 }
    }

    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    /// Takes a new setup; gives back the old one (to be freed off the audio
    /// thread).
    pub fn set(&mut self, s: Box<Setup>) -> Box<Setup> {
        std::mem::replace(&mut self.setup, s)
    }

    /// Begins a count-in of `bars` bars of the signature at `at` (the song
    /// position the take starts at), `tpf` song ticks per frame.
    pub fn start_count_in(&mut self, bars: u8, at: f64, tpf: f64) {
        let sig = self.setup.sig_at(at);
        let tpf = tpf.max(1e-9);
        let beats = bars as u32 * sig.num.max(1) as u32;
        let total = (beats as f64 * sig.beat() as f64 / tpf).round() as u64;
        self.count_in = (total > 0).then_some(CountIn { elapsed: 0, total, beat: sig.beat() as f64 / tpf, per_bar: sig.num.max(1) as u32, beats, tpf });
    }

    /// Ends a count-in (Stop, or Play pressed while it runs).
    pub fn cancel_count_in(&mut self) {
        self.count_in = None;
    }

    pub fn counting(&self) -> bool {
        self.count_in.is_some()
    }

    /// Frames until the count-in ends (`None`: none runs).
    pub fn count_in_room(&self) -> Option<u64> {
        self.count_in.map(|c| c.total - c.elapsed)
    }

    /// The count-in's song ticks left and in all (0, 0: none), for the
    /// display (§19.6: it counts up from minus the count-in to bar 1).
    pub fn count_in_ticks(&self) -> (f64, f64) {
        self.count_in.map_or((0.0, 0.0), |c| ((c.total - c.elapsed) as f64 * c.tpf, c.total as f64 * c.tpf))
    }

    /// The count-in's clicks in the next `n` frames (`n` no more than
    /// `count_in_room`), mixed into `l` and `r`. True when it has ended at
    /// the last of them: the song starts on the next frame.
    pub fn count_in_piece(&mut self, l: &mut [f32], r: &mut [f32], sr: f32) -> bool {
        let Some(mut c) = self.count_in else { return false };
        let n = l.len();
        let sound = self.setup.sound;
        // The first beat whose frame (`round(j × beat)`, the frame it is
        // played on) is at or after `elapsed`: a beat rounded up onto this
        // piece's first frame belongs to this piece.
        let frame = |j: u32| (j as f64 * c.beat).round() as u64;
        let mut j = (c.elapsed as f64 / c.beat).floor().max(0.0) as u32;
        while j > 0 && frame(j - 1) >= c.elapsed {
            j -= 1;
        }
        while j < c.beats && frame(j) < c.elapsed {
            j += 1;
        }
        let (voice, clicks) = (&mut self.voice, &mut self.clicks);
        let mut mix = |from: usize, to: usize, v: &mut Voice| {
            for i in from..to {
                if v.left == 0 {
                    break;
                }
                let s = v.next();
                l[i] += s;
                r[i] += s;
            }
        };
        let mut at = 0usize;
        while j < c.beats {
            let f = frame(j);
            if f >= c.elapsed + n as u64 {
                break;
            }
            let off = f.saturating_sub(c.elapsed) as usize;
            mix(at, off, voice);
            *voice = Voice::start(sound, j.is_multiple_of(c.per_bar), sr);
            *clicks += 1;
            at = off;
            j += 1;
        }
        mix(at, n, voice);
        c.elapsed += n as u64;
        if c.elapsed >= c.total {
            self.count_in = None;
            true
        } else {
            self.count_in = Some(c);
            false
        }
    }

    /// The song's clicks in a piece of `l.len()` frames that starts at song
    /// position `a` (ticks) with `tpf` ticks per frame, wrapping from
    /// `loop_end` to `loop_start` as the player does; `frame0`: the piece's
    /// running frame number. Only while the song plays and the switch is on;
    /// a click already sounding finishes either way. Touches nothing while
    /// silent.
    #[allow(clippy::too_many_arguments)]
    pub fn song_piece(&mut self, l: &mut [f32], r: &mut [f32], sr: f32, playing: bool, a: f64, tpf: f64, loops: (f64, f64), frame0: u64) {
        let n = l.len();
        if !(playing && self.setup.on) || tpf <= 0.0 {
            self.anchor = None;
            self.tail(l, r, 0);
            return;
        }
        // On the frame grid when the player is where the last piece said.
        let a = match self.anchor {
            Some((f, p, t)) if (p + (frame0 as f64 - f) * t - a).abs() < 0.5 * tpf => p + (frame0 as f64 - f) * t,
            _ => a,
        };
        let (ls, le) = loops;
        let span = n as f64 * tpf;
        // Where the piece wraps (frames from its start), if it does.
        let wrap = (le > 0.0 && a < le && a + span >= le).then(|| (le - a) / tpf);
        let mut at = 0usize;
        let setup = &*self.setup;
        let sound = setup.sound;
        let (voice, clicks, last) = (&mut self.voice, &mut self.clicks, &mut self.last);
        let mut onset = |x: f64, t: u32, accent: bool, at: &mut usize| {
            let k = frame_of(x);
            if k < 0 || k >= n as i64 {
                return;
            }
            let k = k as usize;
            let abs = frame0 + k as u64;
            if last.is_some_and(|(lt, lf)| lt == t && abs.abs_diff(lf) <= 2) {
                return;
            }
            *last = Some((t, abs));
            for i in *at..k {
                if voice.left == 0 {
                    break;
                }
                let s = voice.next();
                l[i] += s;
                r[i] += s;
            }
            *voice = Voice::start(sound, accent, sr);
            *clicks += 1;
            *at = k;
        };
        let first_end = wrap.map_or(a + span, |_| le);
        setup.ticks_in(a - tpf, first_end, |t, accent| onset((t as f64 - a) / tpf, t, accent, &mut at));
        let next = (frame0 + n as u64) as f64;
        self.anchor = Some((next, a + span, tpf));
        if let Some(w) = wrap {
            let s = if ls < le { ls.max(0.0) } else { 0.0 };
            setup.ticks_in(s, s + (n as f64 - w) * tpf, |t, accent| onset(w + (t as f64 - s) / tpf, t, accent, &mut at));
            self.anchor = Some((next, s + (n as f64 - w) * tpf, tpf));
        }
        self.tail(l, r, at);
    }

    /// The sounding click, from frame `from` on.
    fn tail(&mut self, l: &mut [f32], r: &mut [f32], from: usize) {
        for i in from..l.len() {
            if self.voice.left == 0 {
                break;
            }
            let s = self.voice.next();
            l[i] += s;
            r[i] += s;
        }
    }
}
