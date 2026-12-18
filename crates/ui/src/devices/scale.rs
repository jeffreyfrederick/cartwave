//! Scale (MIDI effect, DC7): moves each note into a key, one note in, one
//! note out.
//!
//! **Live (manual 30.7).** Scale remaps each incoming note through a 13 × 13
//! note matrix set by a Base (root) and a Scale Name, with Transpose, a User
//! scale, Fold, and Lowest / Range to limit the remapping to a span. The
//! manual doesn't say where a named scale sends an out-of-scale note.
//!
//! **Ours** (the device-chain spec §3, with the batch 5 spec §3.7 signed on
//! d-2026-12-10-22): Root (C to B), Scale (the 14 of the shared list,
//! [`crate::scales`], the same list as the piano roll's) and Mode:
//! - **Snap** sends a note outside the key to [`scales::nearest`]: the nearer
//!   pitch of the key, the lower one on a tie, which is Live's Fit to Scale
//!   rule (10.5.9.2), so this device and our Fit to Scale always agree. A
//!   note in the key is left alone. (DC1's stub said "the nearest pitch
//!   below"; the signed batch 5 spec replaced it.)
//! - **Degrees** is a re-key: the white keys are read as degrees counted
//!   from C (C major), and degree n plays degree n of the chosen key,
//!   counted from its root in the same octave. Write in C major, hear it in
//!   A Minor or D Dorian. A black key first goes to its nearer white key, the
//!   lower on a tie (C# reads as C). For the seven-note scales this is degree
//!   for degree; a scale with another count (the pentatonics, Blues, Whole
//!   Tone, Chromatic) takes the major degree's interval above the root and
//!   snaps it as Snap does. A result above G8 (127) drops by octaves, so it
//!   stays in the key.
//!
//! **Follow** (MT12; batch 5 spec §3.7, Live's Use Current Scale): on, the
//! device plays each note in the scale in force for the clip it comes from
//! (the clip's own, else the song's, [`Arrangement::scale_of`]), in its own
//! Mode; its own Root and Scale wait unused (the card greys them and shows
//! the song's). With Follow on but no scale in force (no song scale, no
//! clip scale) it plays its own key, as with Follow off. A new Scale starts
//! on Follow when the song has a scale ([`fresh`]); a saved Scale without
//! the key reads Off, so every saved song plays as before.
//!
//! Live's Transpose, note matrix, User scale, Fold and Lowest / Range are not
//! in the spec. Drum and sample rows (noise and DPCM parts) pass through
//! untouched, as the piano roll's scale ignores them (batch 5 spec §3.6).
//! A device never changes the count, the order, the times or the volumes:
//! only pitches, and a moved note is still its written note (`made_by` stays
//! as it was). Choices are saved by key, so the list can grow without
//! changing saved songs. Defaults are ours: C, Major, Snap.

use super::{Choice, Device, Param};
use crate::checker::adapter::ChainNote;
use crate::notes::RowKind;
use crate::scales::{self, Key};
use crate::state::{Arrangement, Lane};

/// The roots, as the shared list names them (file keys "c" … "b").
pub const ROOTS: &[Choice] = &ROOT_CHOICES;
const ROOT_CHOICES: [Choice; 12] = {
    let mut out = [Choice { key: "", name: "" }; 12];
    let mut i = 0;
    while i < 12 {
        out[i] = Choice { key: scales::ROOTS[i].key, name: scales::ROOTS[i].name };
        i += 1;
    }
    out
};

/// The scales: the shared list, in its order (file keys "major" …).
pub const SCALES: &[Choice] = &SCALE_CHOICES;
const SCALE_CHOICES: [Choice; scales::COUNT] = {
    let mut out = [Choice { key: "", name: "" }; scales::COUNT];
    let mut i = 0;
    while i < scales::COUNT {
        out[i] = Choice { key: scales::ALL[i].key, name: scales::ALL[i].name };
        i += 1;
    }
    out
};

pub const MODES: &[Choice] = &[Choice { key: "snap", name: "Snap" }, Choice { key: "degrees", name: "Degrees" }];

pub const PARAMS: &[Param] = &[
    Param::choice("root", "Root", ROOTS, 0),
    Param::choice("scale", "Scale", SCALES, 0),
    Param::choice("mode", "Mode", MODES, 0),
    Param::switch("follow", "Follow song", false),
];

/// The parameters' places in [`PARAMS`].
const ROOT: usize = 0;
const SCALE: usize = 1;
const MODE: usize = 2;
const FOLLOW: usize = 3;

/// How the device moves a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Snap,
    Degrees,
}

/// A choice parameter's option index (clamped to its list).
fn option(d: &Device, i: usize, n: usize) -> usize {
    (d.values[i].round().max(0.0) as usize).min(n - 1)
}

/// The device's key (its Root and Scale).
pub fn key(d: &Device) -> Key {
    Key::new(option(d, ROOT, 12) as u8, &scales::ALL[option(d, SCALE, scales::COUNT)])
}

pub fn mode(d: &Device) -> Mode {
    if option(d, MODE, MODES.len()) == 1 {
        Mode::Degrees
    } else {
        Mode::Snap
    }
}

/// Whether the device follows the scale in force (its Follow switch).
pub fn follows(d: &Device) -> bool {
    d.kind == super::Kind::Midi(super::MidiKind::Scale) && d.values[FOLLOW] >= 0.5
}

/// Whether any track of `a` has a Scale on Follow (on or off): such a song
/// saves as format 15 (`file::version_for`), so an older build refuses it
/// with its "newer format" message.
pub fn any_follows(a: &Arrangement) -> bool {
    a.lanes.iter().any(|l| l.devices.midi.iter().any(follows))
}

/// Whether parameter `p` of a `kind` at `v` is left out of the file: a
/// Scale's Follow while off (its default), so a song that doesn't use it
/// saves byte for byte as before MT12.
pub fn unsaved(kind: super::Kind, p: &Param, v: f32) -> bool {
    kind == super::Kind::Midi(super::MidiKind::Scale) && p.key == PARAMS[FOLLOW].key && v < 0.5
}

/// A new device as `a` adds it: a Scale starts on Follow when the song has
/// a scale (spec §3.7); anything else is as made.
pub fn fresh(a: &Arrangement, mut d: Device) -> Device {
    if d.kind == super::Kind::Midi(super::MidiKind::Scale) && a.scale.is_some() {
        d.values[FOLLOW] = 1.0;
    }
    d
}

/// The values the device's Root and Scale hold for `k`.
pub fn values_of(k: Key) -> (f32, f32) {
    let s = scales::ALL.iter().position(|s| s == k.scale).unwrap_or(0);
    (k.root as f32, s as f32)
}

/// Where the scale a Scale on Follow uses comes from (its card's caption).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// The song's scale.
    Song,
    /// The clip's own scale.
    Clip,
}

/// The scale a Scale on Follow on track `ix` is using, and where it comes
/// from, as its card shows it (d-2026-12-10-63): the clip under the
/// playhead while playing (`playing_at`), else the first selected clip on
/// the track; its own scale if it has one, else the song's. `None`: no
/// scale in force (the device plays its own key).
pub fn in_use(a: &Arrangement, ix: usize, playing_at: Option<u32>) -> Option<(Key, Source)> {
    let on = || a.clips.iter().filter(move |c| c.lane == ix);
    let clip = playing_at
        .and_then(|t| on().find(|c| c.start_ticks <= t && t < c.start_ticks + c.len_ticks))
        .or_else(|| on().filter(|c| a.selection.contains(&c.id)).min_by_key(|c| (c.start_ticks, c.id)));
    match clip.and_then(|c| c.scale) {
        Some(k) => Some((k, Source::Clip)),
        None => a.scale.map(|k| (k, Source::Song)),
    }
}

/// The places of the Root and Scale in [`PARAMS`] (what Follow greys).
pub const OWN_KEY: [usize; 2] = [ROOT, SCALE];

/// What the song snapshot must notice so a following device hears a song
/// scale change on its next note (`Arrangement::content_key`): the song's
/// scale when any track has a Scale on Follow that is on, else nothing (a
/// clip's own scale stamps the clip's revision already).
pub fn hash_followed(a: &Arrangement, h: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    if a.lanes.iter().any(|l| l.devices.midi.iter().any(|d| d.on && follows(d))) {
        a.scale.map(|k| (k.root, k.scale.key)).hash(h);
    }
}

/// The scale in force at each note of track `ix` (for Follow): the song's
/// for every note when no clip on the track has its own; else the scale of
/// the clip a note starts in.
enum InForce {
    Song(Option<Key>),
    /// Per clip of the track, in (start, id) order: start, end, scale.
    Clips(Vec<(u64, u64, Option<Key>)>, Option<Key>),
}

impl InForce {
    fn new(a: &Arrangement, ix: usize) -> Self {
        if !a.clips.iter().any(|c| c.lane == ix && c.scale.is_some()) {
            return Self::Song(a.scale);
        }
        // The clips as they play (an edit in progress wins where it
        // overlaps), the clips `midi::written` lists the notes from.
        let clips = a.resolved_clips();
        let mut on: Vec<_> = clips.iter().filter(|c| c.lane == ix).collect();
        on.sort_by_key(|c| (c.start_ticks, c.id));
        let spans = on.iter().map(|c| (c.start_ticks as u64, c.start_ticks as u64 + c.len_ticks as u64, a.scale_of(c))).collect();
        Self::Clips(spans, a.scale)
    }

    /// The scale in force for a note starting at `tick`; a note in no clip
    /// (never from `midi::written`) takes the song's.
    fn at(&self, tick: u64) -> Option<Key> {
        match self {
            Self::Song(k) => *k,
            Self::Clips(spans, song) => {
                let i = spans.partition_point(|s| s.0 <= tick);
                spans[..i].iter().rev().find(|s| tick < s.1).map_or(*song, |s| s.2)
            }
        }
    }
}

/// The pitch `pitch` plays as, in `k` and mode `m`.
pub fn play(k: Key, m: Mode, pitch: u8) -> u8 {
    match m {
        Mode::Snap => scales::nearest(k, pitch),
        Mode::Degrees => degrees(k, pitch),
    }
}

/// Degrees (see the module notes): white keys are degrees from C, played as
/// the same degrees of `k`.
pub fn degrees(k: Key, pitch: u8) -> u8 {
    let major = &scales::ALL[scales::MAJOR];
    let white = scales::nearest(Key::new(0, major), pitch);
    let (octave, pc) = (white / 12, white % 12);
    let degree = major.intervals().position(|i| i == pc).unwrap_or(0);
    let seven = k.scale.len() == 7;
    let above = if seven { k.scale.intervals().nth(degree) } else { major.intervals().nth(degree) }.unwrap_or(0);
    let mut p = octave as u32 * 12 + k.root as u32 + above as u32;
    while p > scales::TOP as u32 {
        p -= 12;
    }
    if seven {
        p as u8
    } else {
        scales::nearest(k, p as u8)
    }
}

/// Whether `l`'s notes are drum or sample rows (noise, DPCM), which a scale
/// leaves alone.
pub fn drum_rows(l: &Lane) -> bool {
    matches!(RowKind::for_lane(l.layout_chan().0), RowKind::Noise | RowKind::Dpcm)
}

/// The device in its own key on the notes before it: each note's pitch
/// moved into the key, nothing else changed; drum and sample rows (`lane`)
/// untouched. (Follow is [`run_in`]'s.)
pub fn run(d: &Device, lane: Option<&Lane>, mut notes: Vec<ChainNote>) -> Vec<ChainNote> {
    if lane.is_some_and(drum_rows) {
        return notes;
    }
    let (k, m) = (key(d), mode(d));
    for cn in &mut notes {
        cn.note.pitch = play(k, m, cn.note.pitch);
    }
    notes
}

/// The device on the notes before it on track `ix` of `a` (the MIDI
/// chain's arm, `devices::midi`): off Follow, [`run`]; on Follow, each
/// note moved into the scale in force for its clip (its own key when none
/// is), nothing else changed; drum and sample rows untouched.
pub fn run_in(d: &Device, a: &Arrangement, ix: usize, mut notes: Vec<ChainNote>) -> Vec<ChainNote> {
    let lane = a.lanes.get(ix);
    if !follows(d) || lane.is_some_and(drum_rows) {
        return run(d, lane, notes);
    }
    let (own, m) = (key(d), mode(d));
    let keys = InForce::new(a, ix);
    for cn in &mut notes {
        let k = keys.at(cn.note.start).unwrap_or(own);
        cn.note.pitch = play(k, m, cn.note.pitch);
    }
    notes
}

#[cfg(test)]
#[path = "scale_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "scale_follow_tests.rs"]
mod follow_tests;
