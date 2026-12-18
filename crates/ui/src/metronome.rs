//! RC8: the metronome and the recording count-in, the UI's side (the Live
//! 12 reference manual §19.4, §19.4.1, §19.6; the click itself is the
//! engine's, `engine::metronome`).
//!
//! - **The switch** is a key in the control bar beside TAP (the manual's
//!   Control Bar keeps it with the tempo and the time signature) and the
//!   **O** key (the manual's shortcut list). It is an app setting, kept in
//!   `settings.json` with the menu's choices, never in the project: a song
//!   file and every export are the same with it on or off.
//! - **Its menu** (§19.4.1: the key's small arrow, or its context menu):
//!   the count-in (None, 1, 2 or 4 bars), the Rhythm (Auto or a note value;
//!   one that does not fit in a bar of the signature at the playhead is
//!   greyed and says why) and the click's sound.
//! - **The count-in** (§19.6): when Record starts playback (F9 while
//!   stopped, or Play with Record waiting) and a count-in is set, the song
//!   waits that many bars while the metronome clicks, the display counts
//!   them in blue from minus the count-in up to the take's start, and the
//!   take starts there, on its first bar. Notes played during the count-in
//!   are heard (monitoring) and not recorded. Stop ends it.
//!
//! The engine counts the count-in on the audio thread; the UI follows its
//! count (`Shared::count_in_left`), or counts it itself on its frame clock
//! while no audio runs (tests, no device).

use serde::{Deserialize, Serialize};
use vizia::prelude::*;

use crate::state::{MeterMap, MenuAction, MenuItem, Sig};
use crate::AppState;
use engine::metronome::{Setup, Sound};

/// The Metronome key's hover.
pub const KEY_HELP: &str = "Metronome (O): clicks on every beat while the song plays, never in an export · the arrow or a right-click: count-in before recording, rhythm, sound";

/// The count-ins the menu offers (bars; 0: None), as the reference.
pub const COUNT_INS: [u8; 4] = [0, 1, 2, 4];
/// The Rhythm choices: Auto (0), then half, quarter, eighth and sixteenth
/// notes.
pub const RHYTHMS: [u8; 5] = [0, 2, 4, 8, 16];
/// The sounds, by their settings key.
pub const SOUNDS: [(Sound, &str, &str); 2] = [(Sound::Beep, "beep", "Beep"), (Sound::Wood, "wood", "Wood")];

/// The metronome's settings (app preferences, `Settings::metronome`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MetroSettings {
    pub on: bool,
    /// Bars (one of `COUNT_INS`).
    pub count_in: u8,
    /// One of `RHYTHMS`.
    pub rhythm: u8,
    /// A `SOUNDS` key.
    pub sound: String,
}

impl Default for MetroSettings {
    fn default() -> Self {
        Self { on: false, count_in: 0, rhythm: 0, sound: "beep".into() }
    }
}

impl MetroSettings {
    pub fn sound(&self) -> Sound {
        SOUNDS.iter().find(|s| s.1 == self.sound).map_or(Sound::Beep, |s| s.0)
    }

    /// The count-in in bars (a hand-edited file's odd value: none).
    pub fn count_in_bars(&self) -> u8 {
        if COUNT_INS.contains(&self.count_in) {
            self.count_in
        } else {
            0
        }
    }
}

/// A menu choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetroCmd {
    Toggle,
    CountIn(u8),
    Rhythm(u8),
    Sound(Sound),
}

pub fn count_in_label(bars: u8) -> String {
    match bars {
        0 => "None".into(),
        1 => "1 Bar".into(),
        n => format!("{n} Bars"),
    }
}

pub fn rhythm_label(r: u8) -> String {
    match r {
        0 => "Auto".into(),
        n => format!("1/{n}"),
    }
}

/// The engine's setup from the settings and the song's meter map.
pub fn setup(m: &MetroSettings, meter: &MeterMap) -> Setup {
    let sig = |s: Sig| engine::metronome::Sig { num: s.num(), den: s.den() };
    let mut v = vec![(0u32, sig(meter.song()))];
    v.extend(meter.changes().iter().map(|c| (c.tick, sig(c.sig))));
    Setup { on: m.on, rhythm: if RHYTHMS.contains(&m.rhythm) { m.rhythm } else { 0 }, sound: m.sound(), meter: v }
}

/// Whether a note value fits in a bar of `sig` (§19.4.1: one that does not
/// is greyed; the metronome then ticks Auto).
pub fn rhythm_fits(r: u8, sig: Sig) -> bool {
    r == 0 || crate::state::PPQ * 4 / r as u32 <= sig.bar_ticks()
}

/// The display during a count-in (§19.6): bars-beats-sixteenths counting up
/// from minus the count-in ("-2.1.1" for two bars) to the take's start.
pub fn count_in_text(left: f64, total: f64, sig: Sig) -> String {
    let (bar, beat) = (sig.bar_ticks() as f64, sig.beat_ticks() as f64);
    let gone = (total - left).clamp(0.0, total);
    let bars = (total / bar).round() as i64;
    let b = (gone / bar).floor() as i64;
    let in_bar = gone - b as f64 * bar;
    let k = (in_bar / beat).floor() as i64;
    let six = ((in_bar - k as f64 * beat) / 240.0).floor() as i64;
    format!("-{}.{}.{}", (bars - b).max(1), k + 1, six + 1)
}

/// A3: during a count-in the Record key blinks with the count: its dot
/// shows for the first half of each counted beat, its ring for the second
/// (driven by the count, never by a clock of its own).
pub fn count_in_dot(left: f64, total: f64, sig: Sig) -> bool {
    let beat = sig.beat_ticks() as f64;
    let gone = (total - left).clamp(0.0, total);
    gone.rem_euclid(beat) < beat * 0.5
}

/// Whether a count-in is over: the engine says so, or notes the audio
/// thread placed while the song plays have arrived (the song has started).
pub fn count_in_over(engine_over: bool, placed_playing: usize) -> bool {
    engine_over || placed_playing > 0
}

/// A count-in running in the UI: where the take starts, its ticks in all
/// and left, and the signature it counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CountIn {
    pub start: f64,
    pub total: f64,
    pub left: f64,
    pub sig: Sig,
}

impl AppState {
    /// The engine hears the settings and the meter map whenever they change
    /// (once per tick; nothing is built while they don't).
    pub(crate) fn sync_metronome(&mut self) {
        if self.engine.is_none() {
            return;
        }
        let m = &self.settings.metronome;
        let same = self.metro_sent.as_ref().is_some_and(|(s, map)| s == m && self.s.arrangement.with_untracked(|a| a.meter == *map));
        if same {
            return;
        }
        let map = self.s.arrangement.with_untracked(|a| a.meter.clone());
        let setup = setup(m, &map);
        self.metro_sent = Some((m.clone(), map));
        self.send(engine::Command::Metronome(Box::new(setup)));
    }

    pub(crate) fn metro_cmd(&mut self, c: MetroCmd) {
        let m = &mut self.settings.metronome;
        match c {
            MetroCmd::Toggle => m.on = !m.on,
            MetroCmd::CountIn(n) => m.count_in = n,
            MetroCmd::Rhythm(r) => m.rhythm = r,
            MetroCmd::Sound(s) => m.sound = SOUNDS.iter().find(|x| x.0 == s).map_or("beep", |x| x.1).into(),
        }
        if c == MetroCmd::Toggle {
            let on = self.settings.metronome.on;
            self.set_status(if on { "Metronome on: it clicks on every beat while the song plays".into() } else { "Metronome off".into() });
        }
        self.save_settings();
        self.sync_metronome();
    }

    /// Starts playback from `at` for a take: after the count-in set in the
    /// metronome's menu, else at once.
    pub(crate) fn play_for_take(&mut self, at: f64) {
        let bars = self.settings.metronome.count_in_bars();
        self.sync_metronome();
        self.send(engine::Command::Seek(at));
        if bars > 0 {
            let sig = self.s.arrangement.with_untracked(|a| a.meter.sig_at(at.max(0.0) as i64));
            let total = bars as f64 * sig.bar_ticks() as f64;
            self.count_in = Some(CountIn { start: at, total, left: total, sig });
            self.send(engine::Command::PlayCountIn(bars));
        } else {
            self.send(engine::Command::Play);
        }
        self.s.transport.update(|t| {
            t.playing = true;
            t.playhead_ticks = at;
        });
        self.show_count_in();
    }

    /// Once per tick while a count-in runs: the engine's count while audio
    /// runs, else `dt` seconds of it at the tempo; the playhead waits at the
    /// take's start. True while it still runs.
    pub(crate) fn count_in_tick(&mut self, dt: f64) -> bool {
        let Some(mut c) = self.count_in else { return false };
        use std::sync::atomic::Ordering::Relaxed;
        let engine = self.engine.as_ref().filter(|e| e.shared().stream_running.load(Relaxed)).map(|e| {
            let sh = e.shared();
            (f64::from_bits(sh.count_in_left.load(Relaxed)), sh.position().is_some_and(|p| p.playing))
        });
        match engine {
            Some((left, playing)) => {
                if left > 0.0 {
                    c.left = left;
                } else if playing {
                    c.left = 0.0;
                }
            }
            None => {
                // The tempo at the take's start (its tempo map's, if any).
                let bpm = self.s.transport.with_untracked(|t| t.bpm) as f64;
                let tps = match self.s.arrangement.with_untracked(crate::tempo::map) {
                    Some(m) if !m.cells().is_empty() => m.view().tpc_at(c.start) * engine::chip::tables::CPU_HZ_NTSC,
                    _ => bpm / 60.0 * crate::state::PPQ as f64,
                };
                c.left = (c.left - dt * tps).max(0.0);
            }
        }
        if c.left <= 0.0 {
            self.count_in = Some(c);
            self.count_in_done();
            return false;
        }
        self.count_in = Some(c);
        self.s.transport.update(|t| t.playhead_ticks = c.start);
        self.show_count_in();
        true
    }

    /// The count-in is over: the take waiting for it starts on its first
    /// bar, where the song started (the engine starts it on that exact
    /// frame; every note placed from there on goes into the take).
    fn count_in_done(&mut self) {
        let Some(c) = self.count_in.take() else { return };
        self.show_count_in();
        if self.rec.as_ref().is_some_and(|r| !r.recording()) {
            self.begin_take_at(c.start);
            self.show_recording();
        }
    }

    /// Review RC8 #2: checked whenever input arrives, before it is recorded
    /// (not only on a presented frame): the count-in is over once the
    /// engine says so or the audio thread has placed a note while the song
    /// plays (`placed`: such notes arrived now). Then the take starts at
    /// once and keeps them.
    pub(crate) fn count_in_check(&mut self, placed: usize) {
        if self.count_in.is_none() {
            return;
        }
        use std::sync::atomic::Ordering::Relaxed;
        let engine_over = self.engine.as_ref().filter(|e| e.shared().stream_running.load(Relaxed)).is_some_and(|e| {
            let sh = e.shared();
            f64::from_bits(sh.count_in_left.load(Relaxed)) <= 0.0 && sh.position().is_some_and(|p| p.playing)
        });
        if count_in_over(engine_over, placed) {
            self.count_in_done();
        }
    }

    /// A key played now: is its sound heard while the song plays (after the
    /// count-in, one monitoring delay later)? Then the count-in is over for
    /// it, and it is recorded.
    pub(crate) fn count_in_check_key(&mut self) {
        if self.count_in.is_none() {
            return;
        }
        use std::sync::atomic::Ordering::Relaxed;
        let heard = self.engine.as_ref().filter(|e| e.shared().stream_running.load(Relaxed)).is_some_and(|e| {
            let later = e.shared().monitor_ns.load(Relaxed);
            e.shared().heard_at(e.now_ns() + later).is_some_and(|h| h.playing && !h.early)
        });
        if heard {
            self.count_in_done();
        } else {
            self.count_in_check(0);
        }
    }

    /// Stop or Play pressed: no count-in any more.
    pub(crate) fn end_count_in(&mut self) {
        if self.count_in.take().is_some() {
            self.show_count_in();
        }
    }

    /// The display's count-in text (`None`: none runs).
    fn show_count_in(&mut self) {
        let text = self.count_in.map(|c| count_in_text(c.left, c.total, c.sig));
        self.s.count_in.set_if_changed(text);
        let dot = self.count_in.is_some_and(|c| count_in_dot(c.left, c.total, c.sig));
        self.s.count_in_dot.set_if_changed(dot);
    }

    /// The metronome's menu (§19.4.1).
    pub(crate) fn metronome_menu(&self) -> Vec<MenuItem> {
        let m = &self.settings.metronome;
        let at = self.s.transport.with_untracked(|t| t.playhead_ticks);
        let sig = self.s.arrangement.with_untracked(|a| a.meter.sig_at(at.max(0.0) as i64));
        let mut v = vec![MenuItem::cmd(crate::shortcuts::Action::Metronome).checked(m.on), MenuItem::sep(), MenuItem::new(MenuAction::Info, "Count-In")];
        v.extend(COUNT_INS.iter().map(|&n| MenuItem::new(MenuAction::Metronome(MetroCmd::CountIn(n)), count_in_label(n)).checked(m.count_in_bars() == n)));
        v.push(MenuItem::sep());
        v.push(MenuItem::new(MenuAction::Info, "Rhythm"));
        v.extend(RHYTHMS.iter().map(|&r| {
            let why = format!("A {} note is longer than a bar of {}", rhythm_label(r), sig.text());
            MenuItem::new(MenuAction::Metronome(MetroCmd::Rhythm(r)), rhythm_label(r)).checked(m.rhythm == r).off_if(!rhythm_fits(r, sig), &why)
        }));
        v.push(MenuItem::sep());
        v.push(MenuItem::new(MenuAction::Info, "Sound"));
        v.extend(SOUNDS.iter().map(|s| MenuItem::new(MenuAction::Metronome(MetroCmd::Sound(s.0)), s.2).checked(m.sound() == s.0)));
        v
    }
}
