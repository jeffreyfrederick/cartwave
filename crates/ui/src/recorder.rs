//! RC5: recording a take into the arrangement (batch 6 spec §3.1, §3.7; the
//! reference manual §19.2, §19.3.1, §21.3).
//!
//! A take is what you play between Record and Stop, on every armed track.
//! The notes come from two places, both on the song's timeline:
//! - MIDI ports (RC1): the audio thread places each event with that frame's
//!   song position (RC2, `Engine::take_midi`): the frame mixed with its
//!   sound, since armed tracks are monitored (RC4, Live's "Keep Monitoring
//!   Latency in Recording", the manual §18.8);
//! - the Computer MIDI Keyboard (RC3): the song position heard together with
//!   the note's sound (`Shared::heard_at`, one monitoring delay after the key
//!   press), or the playhead without sound.
//!
//! The take stays here, on the UI thread, until it ends: the arrangement and
//! the engine get it in one change at Stop, so it is one undo step and the
//! engine never gets a song per keystroke (spec §3.1). Nothing here runs on
//! the audio thread.

use vizia::prelude::*;

use crate::notes::{self, Note};
use crate::state::{Arrangement, PPQ};

/// What a MIDI message means to a take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    On { pitch: u8, velocity: u8 },
    Off { pitch: u8 },
    /// The sustain pedal (controller 64): down from 64 up, else up.
    Pedal(bool),
}

/// The meaning of a channel message, on any channel (RC1: every port that is
/// on plays the armed tracks, on any channel). A note-on with velocity 0 is
/// a note-off, as MIDI says.
pub fn input_of(bytes: &[u8]) -> Option<Input> {
    let (&status, data) = bytes.split_first()?;
    let d = |i: usize| data.get(i).map(|b| b & 0x7F);
    match status & 0xF0 {
        0x90 => match (d(0)?, d(1)?) {
            (pitch, 0) => Some(Input::Off { pitch }),
            (pitch, velocity) => Some(Input::On { pitch, velocity }),
        },
        0x80 => Some(Input::Off { pitch: d(0)? }),
        0xB0 if d(0)? == 64 => Some(Input::Pedal(d(1)? >= 64)),
        _ => None,
    }
}

/// One recorded note on the song's timeline (ticks, before rounding).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rec {
    pub start: f64,
    pub end: f64,
    pub pitch: u8,
    pub velocity: u8,
}

#[derive(Clone, Copy, Debug)]
struct Held {
    start: f64,
    velocity: u8,
    /// Let go while the pedal was down: it sounds until the pedal comes up.
    released: bool,
}

/// A take while it is being played.
#[derive(Clone, Debug)]
pub struct Recorder {
    start: f64,
    /// The furthest song position reached (the playhead, or an event).
    end: f64,
    held: Vec<Option<Held>>,
    pedal: bool,
    done: Vec<Rec>,
    /// The song jumped back (a loop wrap, or a jump): the take keeps the
    /// first pass (loop passes are RC6).
    wrapped: bool,
}

/// How far back the playhead may step before the take counts it as a jump
/// (a loop wrap): a beat. Smaller steps are the clocks' jitter.
const JUMP_BACK: f64 = PPQ as f64;

impl Recorder {
    pub fn new(start: f64) -> Self {
        Self { start, end: start, held: vec![None; 128], pedal: false, done: Vec::new(), wrapped: false }
    }

    pub fn start(&self) -> f64 {
        self.start
    }

    pub fn end(&self) -> f64 {
        self.end
    }

    pub fn wrapped(&self) -> bool {
        self.wrapped
    }

    /// Notes finished so far, plus those still held.
    pub fn count(&self) -> usize {
        self.done.len() + self.held.iter().filter(|h| h.is_some()).count()
    }

    /// The playhead moved to `at`.
    pub fn seen(&mut self, at: f64) {
        if self.wrapped {
            return;
        }
        if at + JUMP_BACK < self.end || at + JUMP_BACK < self.start {
            self.wrapped = true;
            return;
        }
        self.end = self.end.max(at);
    }

    /// An input played at song position `at`. Returns whether it counted.
    pub fn feed(&mut self, at: f64, input: Input) -> bool {
        if self.wrapped || !at.is_finite() {
            return false;
        }
        // A press a moment before the take began (or a placed event's
        // rounding) goes on its start.
        let at = at.max(self.start);
        self.end = self.end.max(at);
        match input {
            Input::On { pitch, velocity } => {
                let p = (pitch & 0x7F) as usize;
                // The same key again before its release: the first one ends here.
                self.close(p, at);
                self.held[p] = Some(Held { start: at, velocity, released: false });
            }
            Input::Off { pitch } => {
                let p = (pitch & 0x7F) as usize;
                match self.held[p].as_mut() {
                    Some(h) if self.pedal => h.released = true,
                    Some(_) => self.close(p, at),
                    None => return false,
                }
            }
            Input::Pedal(down) => {
                self.pedal = down;
                if !down {
                    for p in 0..128 {
                        if self.held[p].is_some_and(|h| h.released) {
                            self.close(p, at);
                        }
                    }
                }
            }
        }
        true
    }

    fn close(&mut self, p: usize, at: f64) {
        if let Some(h) = self.held[p].take() {
            self.done.push(Rec { start: h.start, end: at.max(h.start), pitch: p as u8, velocity: h.velocity });
        }
    }

    /// The notes as they stand at `now` (held ones drawn up to it): what
    /// the arrangement shows while the take grows.
    pub fn notes_now(&self, now: f64) -> Vec<Rec> {
        let now = now.max(self.start).min(if self.wrapped { self.end } else { f64::INFINITY });
        let mut v = self.done.clone();
        v.extend(self.held.iter().enumerate().filter_map(|(p, h)| h.map(|h| Rec { start: h.start, end: now.max(h.start), pitch: p as u8, velocity: h.velocity })));
        v.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
        v
    }

    /// The take ends at `at` (the song position at Stop; after a jump back,
    /// where the first pass ended). Notes still held end there.
    pub fn finish(mut self, at: f64) -> Take {
        let end = if self.wrapped || !at.is_finite() { self.end } else { self.end.max(at) };
        for p in 0..128 {
            self.close(p, end);
        }
        self.done.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
        Take { start: self.start, end, notes: self.done, wrapped: self.wrapped }
    }
}

/// A finished take.
#[derive(Clone, Debug, PartialEq)]
pub struct Take {
    pub start: f64,
    pub end: f64,
    pub notes: Vec<Rec>,
    pub wrapped: bool,
}

/// A song position as a stored tick: the nearest one (spec §6).
fn tick(t: f64) -> u32 {
    t.round().clamp(0.0, u32::MAX as f64) as u32
}

/// The clip's notes, relative to `start`: the nearest tick for each edge,
/// at least one tick long; the volume from the velocity by MIDI import's
/// rule (`computer_keys::volume_of`). Every track edits polyphonically (a
/// chord on a locked track is a profile conflict the checker marks, Batch
/// 4a §5.5): a pitch never overlaps itself.
pub fn clip_notes(take: &Take, start: u32) -> Vec<Note> {
    let mut v: Vec<Note> = take
        .notes
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let s = tick(r.start).max(start);
            let e = tick(r.end).max(s + 1);
            Note { volume: Some(crate::computer_keys::volume_of(r.velocity)), ..Note::new(i as u32 + 1, s - start, e - s, r.pitch) }
        })
        .collect();
    notes::sort_poly(&mut v);
    v
}

/// Puts a finished take into the arrangement: a new clip on each of `lanes`
/// from where recording started to where it stopped, named after its track,
/// replacing what it covers there (no overdub: as Live records over a clip,
/// §19.3.1). A take with no notes adds nothing (spec §3.7: no undo step).
/// Returns the new clips' ids. The caller commits once: one undo step for
/// every armed track (spec §3.7).
pub fn place(a: &mut Arrangement, lanes: &[usize], take: &Take) -> Vec<u32> {
    if take.notes.is_empty() {
        return Vec::new();
    }
    let start = tick(take.start);
    let end = tick(take.end).max(start + 1);
    let notes = clip_notes(take, start);
    let mut ids = Vec::new();
    for &lane in lanes {
        if lane >= a.lanes.len() {
            continue;
        }
        let id = a.add_clip(lane, start, end - start);
        if let Some(c) = a.clip_mut(id) {
            c.next_note_id = notes.len() as u32 + 1;
            c.notes = notes.clone();
        }
        ids.push(id);
    }
    ids
}

/// Capture into what is there (Phase B, the owner, 2026-12-15): on each of
/// `lanes`, a take over a clip goes into that clip, never wiping it, as
/// Live's Capture overdubs a playing clip (manual 19.10.2): the clip the
/// playhead is inside while the song runs (`playhead`), else the clip the
/// take's first note falls in, else the first clip the take overlaps. The
/// clip grows to hold the take (earlier start, later end), never into its
/// neighbours. A lane with no clip there gets a new clip (`place`). Returns
/// the clips' ids and how many of the take's notes fell past the end of
/// their clip (held there by a neighbour: kept, not played); the caller
/// commits once (one undo step).
pub fn place_merging(a: &mut Arrangement, lanes: &[usize], take: &Take, playhead: Option<f64>) -> (Vec<u32>, usize) {
    if take.notes.is_empty() {
        return (Vec::new(), 0);
    }
    let mut past = 0;
    let start = tick(take.start);
    let end = tick(take.end).max(start + 1);
    let first = take.notes.iter().map(|n| tick(n.start)).min().unwrap_or(start);
    let mut ids = Vec::new();
    for &lane in lanes {
        if lane >= a.lanes.len() {
            continue;
        }
        let over = |c: &crate::state::Clip| c.lane == lane && c.start_ticks < end && c.end_ticks() > start;
        let inside = |c: &crate::state::Clip, t: u32| c.lane == lane && c.start_ticks <= t && t < c.end_ticks();
        let target = playhead
            .and_then(|p| a.clips.iter().find(|c| inside(c, tick(p)) && over(c)))
            .or_else(|| a.clips.iter().find(|c| inside(c, first)))
            .or_else(|| a.clips.iter().filter(|c| over(c)).min_by_key(|c| c.start_ticks))
            .map(|c| c.id);
        let Some(id) = target else {
            ids.extend(place(a, &[lane], take));
            continue;
        };
        // How far the clip may grow: to its neighbours on the lane.
        let (cs, ce) = a.clip(id).map(|c| (c.start_ticks, c.end_ticks())).unwrap_or((start, end));
        let left = a.clips.iter().filter(|c| c.lane == lane && c.id != id && c.end_ticks() <= cs).map(|c| c.end_ticks()).max().unwrap_or(0);
        let right = a.clips.iter().filter(|c| c.lane == lane && c.id != id && c.start_ticks >= ce).map(|c| c.start_ticks).min().unwrap_or(u32::MAX);
        let ns = cs.min(start.max(left));
        let ne = ce.max(end.min(right));
        if let Some(c) = a.clip_mut(id) {
            // An earlier start: the clip's notes keep their song positions.
            let shift = c.start_ticks - ns;
            for n in &mut c.notes {
                n.start += shift;
            }
            // Its loop too (Phase C): it keeps playing where it did.
            if let Some(l) = c.looped.as_mut() {
                l.start += shift;
                l.end += shift;
            }
            c.start_ticks = ns;
            c.len_ticks = ne - ns;
            let mut next = c.next_note_id.max(c.notes.iter().map(|n| n.id + 1).max().unwrap_or(1));
            let mut won = Vec::new();
            for mut n in clip_notes(take, ns) {
                n.id = next;
                won.push(next);
                next += 1;
                c.notes.push(n);
            }
            // Every track edits polyphonically, as `clip_notes`; the new
            // notes win where a pitch would overlap itself.
            notes::resolve_poly(&mut c.notes, &won, &mut next);
            c.next_note_id = next;
            past = past.max(c.notes.iter().filter(|n| won.contains(&n.id) && n.start >= c.len_ticks).count());
        }
        ids.push(id);
    }
    (ids, past)
}

/// What the views show of recording: the Record key, and the take growing
/// under the playhead on the armed tracks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// The Record key is on (recording, or waiting for Play).
    pub on: bool,
    /// The take: its tracks (indices), start, how far it has grown, and its
    /// notes so far. `None` while waiting for Play.
    pub take: Option<TakeShown>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TakeShown {
    pub lanes: Vec<usize>,
    pub start: f64,
    pub end: f64,
    pub notes: std::sync::Arc<Vec<Note>>,
}

impl TakeShown {
    pub fn of(lanes: Vec<usize>, r: &Recorder) -> Self {
        let start = tick(r.start());
        let take = Take { start: r.start(), end: r.end(), notes: r.notes_now(r.end()), wrapped: r.wrapped() };
        Self { lanes, start: r.start(), end: r.end(), notes: std::sync::Arc::new(clip_notes(&take, start)) }
    }
}

// ─────────────────────────────── In the app ───────────────────────────────

/// Where and when a keyboard input was heard (`AppState::key_stamp`): the
/// take's song position, the song position for Capture while the song
/// plays, and Capture's clock (seconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyStamp {
    pub at: f64,
    pub song: Option<f64>,
    pub secs: f64,
}

/// Record is on: the take, once Play runs, into the tracks armed then (by
/// id, so a track that moves keeps its take).
#[derive(Debug, Default)]
pub struct Session {
    tracks: Vec<u32>,
    take: Option<Recorder>,
}

impl Session {
    pub fn recording(&self) -> bool {
        self.take.is_some()
    }

    /// The take so far (tests and the state file).
    pub fn take(&self) -> Option<&Recorder> {
        self.take.as_ref()
    }
}

impl crate::AppState {
    /// The armed tracks' indices, top down.
    pub(crate) fn armed_lanes(&self) -> Vec<usize> {
        let arm = self.s.arm.get_untracked();
        if arm.is_empty() {
            return Vec::new();
        }
        self.s.arrangement.with_untracked(|a| a.lanes.iter().enumerate().filter(|(_, l)| arm.contains(l.id)).map(|(i, _)| i).collect())
    }

    fn lane_names(&self, ids: &[u32]) -> Vec<String> {
        self.s.arrangement.with_untracked(|a| ids.iter().filter_map(|id| a.lanes.iter().find(|l| l.id == *id).map(|l| l.name.clone())).collect())
    }

    /// The song position heard now: the audio thread's record of what came
    /// out of the speakers (RC2, `Shared::heard_at`) while the song plays
    /// with sound; else the playhead.
    pub(crate) fn record_pos(&self) -> f64 {
        self.heard_pos(false)
    }

    /// Where a computer-keyboard note played now is recorded: the song
    /// position heard together with it. Armed tracks are monitored (RC4:
    /// you hear the note one buffer plus the output latency later,
    /// `Shared::monitor_ns`), so it goes where its sound was heard, Live's
    /// "Keep Monitoring Latency in Recording" (the manual §18.8, on by
    /// default with Auto), as the audio thread places a port's notes.
    pub(crate) fn played_pos(&self) -> f64 {
        self.heard_pos(true)
    }

    fn heard_pos(&self, monitored: bool) -> f64 {
        use std::sync::atomic::Ordering::Relaxed;
        let t = self.s.transport.get_untracked();
        if t.playing {
            if let Some(e) = self.engine.as_ref().filter(|e| e.shared().stream_running.load(Relaxed)) {
                let later = if monitored { e.shared().monitor_ns.load(Relaxed) } else { 0 };
                if let Some(h) = e.shared().heard_at(e.now_ns() + later).filter(|h| h.playing && !h.early) {
                    return h.ticks;
                }
            }
        }
        t.playhead_ticks
    }

    /// The Record key, F9 (`flip`: Shift-click, Shift+F9). On while
    /// recording or waiting: Record goes off, the take ends and the song
    /// plays on (the reference manual §19.3.1). Off: Record goes on and
    /// recording starts: at once while the song plays; while stopped,
    /// pressing Record starts playback unless `flip` (then Play starts the
    /// take). Nothing armed: the selected track is armed first (ours).
    pub(crate) fn record_key(&mut self, flip: bool) {
        if self.rec.is_some() {
            let at = self.record_pos();
            self.end_take(at);
            self.rec = None;
            self.show_recording();
            return;
        }
        if self.armed_lanes().is_empty() {
            let n = self.s.arrangement.with_untracked(|a| a.lanes.len());
            if n == 0 {
                return self.set_status("There is no track to record into.".into());
            }
            let lane = self.current_track();
            self.toggle_arm(lane, false);
            let name = self.s.arrangement.with_untracked(|a| a.lanes[lane].name.clone());
            self.set_status(crate::help_words::armed_for_record(&name));
        }
        self.rec = Some(Session::default());
        let playing = self.s.transport.with_untracked(|t| t.playing);
        if playing {
            // RC8: Record turned on again during a count-in waits for it.
            if self.count_in.is_none() {
                self.begin_take();
            }
        } else if !flip {
            // "Pressing Record starts playback" (on, as in the reference),
            // after the count-in if one is set (RC8, §19.6: the take then
            // starts when it ends, `count_in_tick`).
            let at = self.s.transport.with_untracked(|t| t.playhead_ticks);
            self.play_for_take(at);
            if self.count_in.is_none() {
                self.begin_take();
            }
        } else {
            let ids = self.armed_ids();
            self.set_status(crate::help_words::recording(&self.lane_names(&ids), true));
        }
        self.show_recording();
    }

    fn armed_ids(&self) -> Vec<u32> {
        self.s.arrangement.with_untracked(|a| self.armed_lanes().iter().map(|&i| a.lanes[i].id).collect())
    }

    fn begin_take(&mut self) {
        let at = self.record_pos();
        self.begin_take_at(at);
    }

    /// The take starts at `at` (RC8: a count-in's end, the take's bar 1).
    pub(crate) fn begin_take_at(&mut self, at: f64) {
        let tracks = self.armed_ids();
        self.set_status(crate::help_words::recording(&self.lane_names(&tracks), false));
        if dev_enabled() {
            eprintln!("dev: record take from {at:.1} into {tracks:?}");
        }
        self.rec = Some(Session { tracks, take: Some(Recorder::new(at)) });
    }

    /// Where and when a keyboard input played now is heard (A1: a key-up is
    /// handled a moment after it happens, and recorded where it happened).
    pub(crate) fn key_stamp(&self) -> KeyStamp {
        let at = self.played_pos();
        let playing = self.s.transport.with_untracked(|t| t.playing);
        KeyStamp { at, song: playing.then_some(at), secs: self.capture_now() }
    }

    /// Something a keyboard played: into the take, at the position heard now.
    pub(crate) fn record_input(&mut self, input: Input) {
        let stamp = self.key_stamp();
        self.record_input_at(input, stamp);
    }

    /// Something a keyboard played at `stamp` (`key_stamp` then).
    pub(crate) fn record_input_at(&mut self, input: Input, stamp: KeyStamp) {
        // RC8: a key heard after the count-in starts the waiting take.
        self.count_in_check_key();
        // CM1: Record off, an armed track remembers it for Capture.
        self.capture_key_input(input, stamp.song, stamp.secs);
        if !self.rec.as_ref().is_some_and(Session::recording) {
            return;
        }
        if let Some(take) = self.rec.as_mut().and_then(|r| r.take.as_mut()) {
            take.feed(stamp.at, input);
        }
    }

    /// Once per tick: the events the audio thread placed (song position,
    /// input), Play starting a waiting take, the take following the
    /// playhead, and the song stopping by itself.
    pub(crate) fn record_tick(&mut self, placed: &[(f64, Input)]) {
        let Some(rec) = self.rec.as_mut() else { return };
        let t = self.s.transport.get_untracked();
        if rec.take.is_none() {
            // RC8: during a count-in the take waits (`count_in_tick` starts it).
            if t.playing && self.count_in.is_none() {
                self.begin_take();
                self.show_recording();
            }
            return;
        }
        if let Some(take) = rec.take.as_mut() {
            for (at, i) in placed {
                take.feed(*at, *i);
            }
            if t.playing {
                take.seen(t.playhead_ticks);
            }
        }
        if !t.playing {
            // Stopped another way (the song's end, a jump): the take ends
            // where it got to.
            let at = self.rec.as_ref().and_then(|r| r.take.as_ref()).map_or(t.playhead_ticks, Recorder::end);
            self.end_take(at);
            self.rec = None;
        }
        self.show_recording();
    }

    /// Stop (Space or the Stop key): the take ends where the song stood,
    /// and Record goes off (the reference: Stop ends recording).
    pub(crate) fn stop_recording(&mut self) {
        if self.rec.is_none() {
            return;
        }
        let at = self.record_pos();
        self.end_take(at);
        self.rec = None;
        self.show_recording();
    }

    /// The take in progress ends at `at` and goes into the arrangement:
    /// one clip on each track it records into, one undo step for all.
    fn end_take(&mut self, at: f64) {
        let Some(Session { tracks, take: Some(mut take) }) = self.rec.take() else { return };
        // A1: a computer-keyboard key-up still waiting ends its note where the
        // key came up, not at the take's end (the key stays held: if it was
        // the system's repeat, the take is over anyway).
        for (code, stamp) in self.key_ups.waiting() {
            if let Some(pitch) = self.keys.held_pitch(code) {
                take.feed(stamp.at, Input::Off { pitch });
            }
        }
        let take = take.finish(at);
        let lanes: Vec<usize> = self.s.arrangement.with_untracked(|a| tracks.iter().filter_map(|id| a.lanes.iter().position(|l| l.id == *id)).collect());
        let mut ids = Vec::new();
        self.s.arrangement.update(|a| ids = place(a, &lanes, &take));
        if dev_enabled() {
            eprintln!("dev: record take {:.1}..{:.1}: {} notes, clips {ids:?}", take.start, take.end, take.notes.len());
        }
        if !ids.is_empty() {
            self.commit();
            self.rec_last = ids;
        }
        self.set_status(crate::help_words::take_done(take.notes.len(), &self.lane_names(&tracks), take.wrapped));
        self.rec = Some(Session { tracks, take: None });
    }

    /// Arm and Record for the state file (`CARTWAVE_STATE_OUT`).
    pub(crate) fn record_state(&self) -> crate::state_out::Record {
        let take = self.rec.as_ref().and_then(|r| r.take.as_ref());
        self.s.arrangement.with_untracked(|a| {
            let clips: Vec<&crate::state::Clip> = self.rec_last.iter().filter_map(|id| a.clip(*id)).collect();
            crate::state_out::Record {
                armed: self.armed_lanes(),
                on: self.rec.is_some(),
                recording: take.is_some(),
                take_notes: take.map_or(0, Recorder::count),
                last_clips: clips.iter().map(|c| [c.id, c.lane as u32, c.start_ticks, c.len_ticks]).collect(),
                last_notes: clips.first().map_or_else(Vec::new, |c| c.notes.iter().map(|n| [n.start, n.len, n.pitch as u32, n.volume.map_or(255, u32::from)]).collect()),
                arm_keys: Vec::new(),
            }
        })
    }

    /// The Record key and the growing take, for the views.
    pub(crate) fn show_recording(&mut self) {
        let shown = match self.rec.as_ref() {
            None => Shown::default(),
            Some(r) => Shown {
                on: true,
                take: r.take.as_ref().map(|take| {
                    let lanes = self.s.arrangement.with_untracked(|a| r.tracks.iter().filter_map(|id| a.lanes.iter().position(|l| l.id == *id)).collect());
                    TakeShown::of(lanes, take)
                }),
            },
        };
        self.s.recording.set_if_changed(shown);
    }
}

fn dev_enabled() -> bool {
    crate::dev::enabled()
}
