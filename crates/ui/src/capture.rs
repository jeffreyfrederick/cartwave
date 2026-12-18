//! CM1: Capture MIDI at the song's tempo (the reference manual §19.10).
//!
//! While a track is armed and Record is off, what is played (a port's notes
//! and the Computer MIDI Keyboard's) is remembered here. The Capture key
//! turns the last phrase into a clip on every armed track, at the song's
//! tempo and on its bars (no tempo detection: decision d-2026-12-14-4):
//! - the song playing: the notes go where they were heard on the timeline,
//!   and the clip covers the whole bars they fall in;
//! - the song stopped: the phrase's first note goes on the bar line at or
//!   before the playhead, and the rest follows at the song's tempo (its
//!   tempo automation too), the clip again covering whole bars.
//!
//! The manual gives no bound to what Live remembers. Ours: the last
//! `CAP` messages, and a phrase ends at a silence of `GAP_BARS` bars (no
//! note held), at a change between playing and stopped, or where the song
//! jumped back (a loop wrap). Capture takes the last phrase with a note in
//! it and forgets everything; Record forgets it too (the take keeps what
//! is played then).
//!
//! All of it runs on the UI thread, from what the audio thread already
//! hands over (`Engine::take_midi`, RC2): the audio thread is untouched.

use std::collections::VecDeque;

use vizia::prelude::*;

use crate::recorder::{Input, Recorder, Take};
use crate::state::{Arrangement, PPQ};

/// The most messages remembered (about 2000 notes, each an on and an off).
pub const CAP: usize = 4096;
/// A silence this many bars long (at the song's tempo) ends a phrase.
pub const GAP_BARS: f64 = 4.0;

/// One remembered message.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Played {
    /// When it was heard (seconds on the engine's clock).
    pub secs: f64,
    /// The song position it was heard at, while the song played.
    pub song: Option<f64>,
    pub input: Input,
}

/// What was played on the armed tracks while Record was off.
#[derive(Clone, Debug)]
pub struct Memory {
    buf: VecDeque<Played>,
}

impl Default for Memory {
    fn default() -> Self {
        Self { buf: VecDeque::with_capacity(CAP) }
    }
}

impl Memory {
    /// Remembers `p`; the oldest goes when full.
    pub fn push(&mut self, p: Played) {
        if self.buf.len() == CAP {
            self.buf.pop_front();
        }
        self.buf.push_back(p);
    }

    pub fn clear(&mut self) {
        self.buf.clear();
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// There is a note to capture.
    pub fn ready(&self) -> bool {
        self.buf.iter().any(|p| matches!(p.input, Input::On { .. }))
    }

    /// The last phrase with a note in it (see the module's notes), oldest
    /// first. `gap`: the silence (seconds) that ends a phrase.
    pub fn phrase(&self, gap: f64) -> Vec<Played> {
        let mut start = 0;
        let mut last_with_note = None;
        let mut held = [false; 128];
        let mut any_held = false;
        let mut has_note = false;
        for (i, p) in self.buf.iter().enumerate() {
            if i > 0 {
                let prev = &self.buf[i - 1];
                let mode_change = prev.song.is_some() != p.song.is_some();
                let jump = matches!((prev.song, p.song), (Some(a), Some(b)) if b + PPQ as f64 <= a);
                let silence = !any_held && p.secs - prev.secs > gap;
                if mode_change || jump || silence {
                    if has_note {
                        last_with_note = Some((start, i));
                    }
                    start = i;
                    held = [false; 128];
                    has_note = false;
                }
            }
            match p.input {
                Input::On { pitch, .. } => {
                    held[(pitch & 0x7F) as usize] = true;
                    has_note = true;
                }
                Input::Off { pitch } => held[(pitch & 0x7F) as usize] = false,
                Input::Pedal(_) => {}
            }
            any_held = held.iter().any(|h| *h);
        }
        if has_note {
            last_with_note = Some((start, self.buf.len()));
        }
        last_with_note.map_or_else(Vec::new, |(a, b)| self.buf.range(a..b).copied().collect())
    }
}

/// How the song stands when Capture is pressed.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    /// Seconds on the memory's clock (a note still held ends here).
    pub secs: f64,
    /// The song position now, while the song plays.
    pub song: Option<f64>,
    /// The playhead (where a stopped song's capture goes).
    pub playhead: f64,
    /// The song's tempo (used with no tempo automation).
    pub bpm: f32,
}

/// The bar line at or after `t`.
fn bar_ceil(a: &Arrangement, t: f64) -> i64 {
    let t = t.ceil() as i64;
    let b = a.meter.bar_at(t);
    if b.start == t {
        t
    } else {
        b.end()
    }
}

/// The silence that ends a phrase, in seconds at `bpm` and the meter at `at`.
pub fn gap_secs(a: &Arrangement, bpm: f32, at: f64) -> f64 {
    let bar = a.meter.sig_at(at.max(0.0) as i64).bar_ticks() as f64;
    GAP_BARS * bar / PPQ as f64 * 60.0 / bpm.max(1.0) as f64
}

/// The phrase as a take on the song's timeline, its ends on bar lines, or
/// `None` with no note in it.
pub fn take_of(a: &Arrangement, phrase: &[Played], now: Now) -> Option<Take> {
    let first_on = phrase.iter().position(|p| matches!(p.input, Input::On { .. }))?;
    let playing = phrase[first_on].song.is_some();
    // Song positions: where they were heard, or (stopped) the first note on
    // the playhead's bar line and the rest at the song's tempo.
    let origin = a.meter.floor_to_bar(now.playhead.max(0.0) as i64) as f64;
    let t0 = phrase[first_on].secs;
    let map = crate::tempo::map(a);
    let stopped_pos = |secs: f64| {
        let dt = (secs - t0).max(0.0);
        match &map {
            Some(m) => m.tick_after(origin, dt),
            None => origin + dt * now.bpm.max(1.0) as f64 / 60.0 * PPQ as f64,
        }
    };
    let pos = |p: &Played| if playing { p.song.unwrap_or(origin) } else { stopped_pos(p.secs) };
    let start_pos = pos(&phrase[first_on]).max(0.0);
    let start = a.meter.floor_to_bar(start_pos as i64) as f64;
    let mut rec = Recorder::new(start);
    let mut end = start_pos;
    // What still sounds at the end: keys held, or let go under the pedal.
    let (mut held, mut pedal, mut under_pedal) = ([false; 128], false, false);
    for p in &phrase[first_on..] {
        let at = pos(p);
        if rec.feed(at, p.input) {
            end = end.max(at);
        }
        match p.input {
            Input::On { pitch, .. } => held[(pitch & 0x7F) as usize] = true,
            Input::Off { pitch } => {
                under_pedal |= pedal && held[(pitch & 0x7F) as usize];
                held[(pitch & 0x7F) as usize] = false;
            }
            Input::Pedal(down) => {
                pedal = down;
                under_pedal &= down;
            }
        }
    }
    // A note still sounding ends now.
    if held.iter().any(|h| *h) || under_pedal {
        let at_now = if playing { now.song.unwrap_or(end) } else { stopped_pos(now.secs) };
        end = end.max(at_now);
    }
    let mut take = rec.finish(end);
    if take.notes.is_empty() {
        return None;
    }
    take.end = bar_ceil(a, end).max(a.meter.bar_at(start as i64).end()) as f64;
    Some(take)
}

/// The status line after a capture.
pub fn done_text(notes: usize, names: &[String]) -> String {
    let n = if notes == 1 { "1 note".to_string() } else { format!("{notes} notes") };
    format!("Captured {n} into {} \u{B7} Undo removes the clip", crate::help_words::names_list(names))
}

/// The status line when some captured notes fell past the end of the clip
/// they went into (a neighbour held it short: the notes are kept there,
/// not played; the owner's words for the note).
pub fn past_text(notes: usize, names: &[String], past: usize) -> String {
    let n = if notes == 1 { "1 note".to_string() } else { format!("{notes} notes") };
    let p = if past == 1 { "1 note fell".to_string() } else { format!("{past} notes fell") };
    format!("Captured {n} into {} \u{B7} {p} past the end of the clip.", crate::help_words::names_list(names))
}

/// The Capture key's hover help (A2, the owner's words).
pub const KEY_HELP: &str = "Capture: keep what you just played.";

/// Tests set the memory's clock (ns); `u64::MAX`: the real one.
pub(crate) static TEST_CLOCK_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);

// ─────────────────────────────── In the app ───────────────────────────────

impl crate::AppState {
    /// Now on the memory's clock (seconds): the engine's, else the app's.
    fn capture_clock(&self) -> f64 {
        use std::sync::atomic::Ordering::Relaxed;
        let t = TEST_CLOCK_NS.load(Relaxed);
        if t != u64::MAX {
            return t as f64 * 1e-9;
        }
        match self.engine.as_ref() {
            Some(e) => e.now_ns() as f64 * 1e-9,
            None => self.capture_epoch.elapsed().as_secs_f64(),
        }
    }

    /// The monitoring delay (s): armed tracks sound this much after the
    /// key (RC4), so a note is heard, and remembered, then.
    fn capture_monitor(&self) -> f64 {
        use std::sync::atomic::Ordering::Relaxed;
        self.engine
            .as_ref()
            .filter(|e| e.shared().stream_running.load(Relaxed))
            .map_or(0.0, |e| e.shared().monitor_ns.load(Relaxed) as f64 * 1e-9)
    }

    /// Whether what is played now is remembered: a track armed, Record off.
    /// Record on forgets what was remembered (the take keeps it now).
    fn capture_listening(&mut self) -> bool {
        if self.rec.is_some() {
            self.capture.clear();
            return false;
        }
        !self.armed_lanes().is_empty()
    }

    /// When a key played now is heard, on the memory's clock (seconds).
    pub(crate) fn capture_now(&self) -> f64 {
        self.capture_clock() + self.capture_monitor()
    }

    /// The Computer MIDI Keyboard played `input`, heard at `secs` on the
    /// memory's clock (`capture_now` when it was played) and, while the song
    /// plays, at song position `song`.
    pub(crate) fn capture_key_input(&mut self, input: Input, song: Option<f64>, secs: f64) {
        if !self.capture_listening() {
            return;
        }
        self.capture.push(Played { secs, song, input });
    }

    /// Messages the audio thread placed (RC2): (engine ns played, where
    /// heard while playing, input).
    pub(crate) fn capture_placed(&mut self, placed: &[(u64, Option<f64>, Input)]) {
        if placed.is_empty() || !self.capture_listening() {
            return;
        }
        let later = self.capture_monitor();
        for &(ns, song, input) in placed {
            self.capture.push(Played { secs: ns as f64 * 1e-9 + later, song, input });
        }
    }

    /// Once per tick: the Capture key greys while there is nothing to capture.
    /// Record on forgets what was remembered.
    pub(crate) fn capture_tick(&mut self) {
        if self.rec.is_some() && !self.capture.is_empty() {
            self.capture.clear();
        }
        let ready = self.rec.is_none() && self.capture.ready() && !self.armed_lanes().is_empty();
        self.s.capture.set_if_changed(ready);
    }

    /// Starts the song from `at` (the insert marker and the playhead there),
    /// as Play from a stopped transport does.
    fn play_from(&mut self, at: f64) {
        let at = at.max(0.0);
        self.s.arrangement.update(|a| a.insert.0 = at as u32);
        self.send(crate::Command::Seek(at));
        self.send(crate::Command::Play);
        self.s.transport.update(|t| {
            t.playhead_ticks = at;
            t.playing = true;
        });
    }

    /// The Capture key: the last phrase becomes a clip on every armed
    /// track (one undo step for all), and the memory is forgotten.
    pub(crate) fn capture_key(&mut self) {
        let lanes = self.armed_lanes();
        if self.rec.is_some() || lanes.is_empty() || !self.capture.ready() {
            return;
        }
        let t = self.s.transport.get_untracked();
        let bpm = crate::tempo::shown_bpm(&self.s);
        let now = Now { secs: self.capture_clock() + self.capture_monitor(), song: t.playing.then(|| self.record_pos()), playhead: t.playhead_ticks, bpm };
        let gap = self.s.arrangement.with_untracked(|a| gap_secs(a, bpm, t.playhead_ticks));
        let phrase = self.capture.phrase(gap);
        self.capture.clear();
        let Some(take) = self.s.arrangement.with_untracked(|a| take_of(a, &phrase, now)) else { return };
        // Phase B (the owner, 2026-12-15): stopped, an empty song plays the
        // capture from its start, as Live does (manual 19.10.1); a song with
        // clips only selects the new clips (Live's notes are silent there).
        let stopped = !t.playing;
        let was_empty = self.s.arrangement.with_untracked(|a| a.clips.is_empty());
        let mut ids = Vec::new();
        let mut past = 0;
        self.s.arrangement.update(|a| {
            // Over a clip the capture goes into it, playing or stopped
            // (never wiping it; Phase B steps 2 and 3).
            (ids, past) = crate::recorder::place_merging(a, &lanes, &take, now.song);
            if stopped && !ids.is_empty() {
                a.selection = ids.clone();
            }
        });
        if crate::dev::enabled() {
            eprintln!("dev: capture {:.1}..{:.1}: {} notes, clips {ids:?}", take.start, take.end, take.notes.len());
        }
        if !ids.is_empty() {
            self.commit();
            if stopped && was_empty {
                let at = self.s.arrangement.with_untracked(|a| ids.first().and_then(|id| a.clip(*id)).map_or(take.start, |c| c.start_ticks as f64));
                self.play_from(at);
            }
            self.rec_last = ids;
        }
        let names: Vec<String> = self.s.arrangement.with_untracked(|a| lanes.iter().filter_map(|&i| a.lanes.get(i).map(|l| l.name.clone())).collect());
        self.set_status(if past > 0 { past_text(take.notes.len(), &names, past) } else { done_text(take.notes.len(), &names) });
        self.capture_tick();
    }
}
