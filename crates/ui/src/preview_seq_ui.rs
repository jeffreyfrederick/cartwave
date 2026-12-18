//! Browser previews of more than one note (BP2): a clip from the Clips
//! folder, a band preset, a MIDI effect through a default instrument.
//!
//! Live previews "samples, clips, and instrument presets" (manual 4.9). Here
//! the Clips folder's phrases play on the voice their role loads on, with
//! the factory preset made for that phrase; a band preset plays one bar on
//! every channel it fills (a held C major chord over a kick and snare, each
//! channel on its preset); a MIDI effect plays a short input through the
//! default lead (Square Lead) as its default device would change it (the
//! Chord with +4 and +7 switched on, so it is heard). The notes are worked
//! out here and sent once (`Command::PreviewSeq`); the engine walks them
//! while stopped, never in the song or an export.

use crate::bank::{self, Item};
use crate::devices::{Device, Kind, MidiKind};
use crate::instruments::LaneInstrument;
use crate::state::{Arrangement, PPQ};
use chip::driver::{LANE_DMC, LANE_NOISE, LANE_P1, LANE_P2, LANE_SAW, LANE_TRI, LANE_V1, LANE_V2};
use chip::instrument::NONE;
use chip::voice::VoiceKind;
use engine::preview_seq::{PreviewSeq, SeqEvent};
use vizia::prelude::*;

/// A preview's notes in beats, before the song's bank and tempo.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Plan {
    /// (start, length) in beats, lane, pitch, index into `insts`.
    pub notes: Vec<(f64, f64, usize, u8, usize)>,
    pub insts: Vec<LaneInstrument>,
    pub beats: f64,
}

impl Plan {
    fn inst(&mut self, i: LaneInstrument) -> usize {
        self.insts.push(i);
        self.insts.len() - 1
    }
}

/// The preset a voice previews with: the factory preset made to play
/// `phrase` on it, else its first.
fn preset_for(voice: VoiceKind, phrase: &str) -> Option<&'static bank::Preset> {
    let all = bank::all();
    all.iter().find(|p| p.voice == voice && p.phrase == phrase).or_else(|| all.iter().find(|p| p.voice == voice))
}

/// The voice a clip's role loads on (`AppState::insert_phrase`).
fn voice_for_role(role: &str) -> VoiceKind {
    match role {
        "bass" => VoiceKind::Triangle,
        "kit" | "hit" => VoiceKind::Noise,
        "dpcm_map" => VoiceKind::Dpcm,
        _ => VoiceKind::Pulse,
    }
}

const LEAD: &str = "Square Lead";

/// What `item` previews as a sequence; `None` for an item that isn't one
/// (a preset or a sample previews as one note; an audio effect, a folder
/// and the import row make no sound of their own).
pub(crate) fn plan(item: Item, bpm: f32) -> Option<Plan> {
    let ppq = PPQ as f64;
    let mut p = Plan::default();
    match item {
        Item::Clip(i) => {
            let ph = bank::PHRASES.get(i)?;
            let voice = voice_for_role(ph.role);
            let k = p.inst(preset_for(voice, ph.name)?.inst.clone());
            let lane = voice.lane();
            for n in bank::phrase_notes(ph, 0) {
                p.notes.push((n.start as f64 / ppq, n.len as f64 / ppq, lane, n.pitch, k));
            }
            p.beats = ph.bars as f64 * 4.0;
        }
        Item::Band(i) => {
            let l = chip::presets::LAYOUTS.get(i)?;
            let chans: &[usize] = if l.vrc6 { &[LANE_P1, LANE_P2, LANE_TRI, LANE_NOISE, LANE_DMC, LANE_V1, LANE_V2, LANE_SAW] } else { &[LANE_P1, LANE_P2, LANE_TRI, LANE_NOISE, LANE_DMC] };
            for &c in chans {
                let Some(pr) = bank::find(l.lanes[c]) else { continue };
                let k = p.inst(pr.inst.clone());
                // A held C major chord, the bass on the root; the noise and
                // the samples on the beat (kick, snare: the kits' zones).
                let held: &[(f64, f64, u8)] = match c {
                    LANE_P1 => &[(0.0, 4.0, 76)],
                    LANE_P2 => &[(0.0, 4.0, 72)],
                    LANE_TRI => &[(0.0, 1.0, 48), (1.0, 1.0, 48), (2.0, 1.0, 55), (3.0, 1.0, 48)],
                    LANE_NOISE => &[(0.0, 0.25, 36), (1.0, 0.25, 60), (2.0, 0.25, 36), (3.0, 0.25, 60)],
                    LANE_DMC => &[(0.0, 0.5, 36), (2.0, 0.5, 37)],
                    LANE_V1 => &[(0.0, 4.0, 67)],
                    LANE_V2 => &[(0.0, 4.0, 64)],
                    _ => &[(0.0, 4.0, 48)],
                };
                for &(s, len, pitch) in held {
                    p.notes.push((s, len, c, pitch, k));
                }
            }
            p.beats = 4.0;
        }
        Item::Device(i) => {
            let kind = bank::device_kind(i)?;
            let Kind::Midi(m) = kind else { return None };
            let k = p.inst(bank::find(LEAD)?.inst.clone());
            // The input: a held chord for the arp, one held note for the
            // Chord, a chromatic run for the Scale (it bends it to its key).
            let input: Vec<(f64, f64, u8)> = match m {
                MidiKind::ChipArp => vec![(0.0, 4.0, 60), (0.0, 4.0, 64), (0.0, 4.0, 67)],
                MidiKind::Chord => vec![(0.0, 2.0, 60), (2.0, 2.0, 65)],
                MidiKind::Scale => (0..8).map(|s| (s as f64 * 0.5, 0.5, 60 + s as u8)).collect(),
            };
            let out = through(kind, bpm, &input);
            // A console channel plays one note at a time: notes that start
            // together (a chord) go to the next pulse, then the triangle.
            let lanes = [LANE_P1, LANE_P2, LANE_TRI];
            let mut at: Option<(f64, usize)> = None;
            for (s, len, pitch) in out {
                let n = match at {
                    Some((t, n)) if (t - s).abs() < 1e-9 => (n + 1).min(lanes.len() - 1),
                    _ => 0,
                };
                at = Some((s, n));
                p.notes.push((s, len, lanes[n], pitch, k));
            }
            p.beats = 4.0;
        }
        _ => return None,
    }
    Some(p)
}

/// `input` (beats) through a default device of `kind` on a new project's
/// first track at `bpm`, as the track would play it: (start, length, pitch)
/// in beats, in start order.
fn through(kind: Kind, bpm: f32, input: &[(f64, f64, u8)]) -> Vec<(f64, f64, u8)> {
    let ppq = PPQ as f64;
    let mut a = Arrangement::new_project();
    a.bpm = bpm;
    let mut d = Device::new(1, kind);
    if kind == Kind::Midi(MidiKind::Chord) {
        for (key, v) in [("shift_1_on", 1.0), ("shift_1", 4.0), ("shift_2_on", 1.0), ("shift_2", 7.0)] {
            if let Some(i) = kind.params().iter().position(|p| p.key == key) {
                d.values[i] = v;
            }
        }
    }
    a.lanes[0].devices.midi.push(d);
    let notes: Vec<crate::checker::Note> = input.iter().map(|&(s, len, pitch)| crate::checker::Note::new((s * ppq) as u64, (len * ppq) as u64, pitch)).collect();
    let mut out: Vec<(f64, f64, u8)> = crate::devices::midi::rewrite(&a, 0, &notes).into_iter().map(|c| (c.note.start as f64 / ppq, c.note.len as f64 / ppq, c.note.pitch)).collect();
    out.sort_by(|x, y| x.0.total_cmp(&y.0));
    out
}

/// The engine's sequence for `plan`: `inst_at[k]` the bank index of
/// `plan.insts[k]` (`NONE` if it didn't fit: the lane's), `bpm` the tempo.
/// Per lane one note at a time: a note's release is left out when the next
/// starts by then.
pub(crate) fn to_seq(plan: &Plan, inst_at: &[u8], bpm: f32) -> PreviewSeq {
    let us = |beats: f64| (beats * 60.0 / bpm.max(1.0) as f64 * 1e6).round().max(0.0) as u32;
    let mut events = Vec::new();
    for lane in 0..engine::LANES {
        let mut on: Vec<&(f64, f64, usize, u8, usize)> = plan.notes.iter().filter(|n| n.2 == lane).collect();
        on.sort_by(|x, y| x.0.total_cmp(&y.0));
        for (j, n) in on.iter().enumerate() {
            let inst = inst_at.get(n.4).copied().unwrap_or(NONE);
            events.push(SeqEvent { at_us: us(n.0), lane: lane as u8, note: Some((n.3, None)), inst });
            let end = n.0 + n.1;
            if on.get(j + 1).is_none_or(|m| m.0 > end + 1e-9) {
                events.push(SeqEvent { at_us: us(end), lane: lane as u8, note: None, inst: NONE });
            }
        }
    }
    let vrc6 = plan.notes.iter().any(|n| n.2 >= LANE_V1);
    // A little after the last note, for its release to play out.
    PreviewSeq::new(events, us(plan.beats) + 400_000, vrc6)
}

/// `snap` with `plan`'s instruments added to its bank; their indices.
pub(crate) fn add_instruments(snap: &mut engine::SongSnapshot, plan: &Plan) -> Vec<u8> {
    plan.insts.iter().map(|i| crate::instruments::push_if_fits(i, &mut snap.instruments)).collect()
}

impl crate::AppState {
    /// The browser selected `item` (`None`: nothing that previews as a
    /// sequence): its sequence plays, or the one playing stops.
    pub(crate) fn preview_item(&mut self, item: Option<Item>) {
        let bpm = self.s.transport.with_untracked(|t| t.bpm);
        let plan = item.and_then(|i| plan(i, bpm));
        let Some(plan) = plan else {
            if std::mem::take(&mut self.preview_seq_sent) {
                self.send(engine::Command::PreviewSeq(None));
            }
            return;
        };
        if !self.settings.preview_on_select {
            return;
        }
        if self.s.transport.with_untracked(|t| t.playing) {
            return self.set_status("Previews play on click while the song is stopped: the voices are busy playing it. Stop (Space) to hear this one.".into());
        }
        // A held preset preview ends (its lane may be one of these).
        self.audition(None);
        let heard = self.heard_target();
        let v = self.song_version;
        let mut snap = self.s.arrangement.with_untracked(|a| a.song_snapshot(heard, v));
        let at = add_instruments(&mut snap, &plan);
        let seq = to_seq(&plan, &at, bpm);
        if let Some(e) = self.engine.as_mut() {
            e.send_song(snap);
        }
        self.send(engine::Command::PreviewSeq(Some(Box::new(seq))));
        self.preview_seq_sent = true;
    }
}
