//! Scale's card in the device chain (DC7): the generic card, Root, Scale and
//! Mode in one column, in table order. Its three controls are choices, as
//! the generic card draws them. A wider Scale field, so names like "Minor
//! Pentatonic" don't need "…", needs a field width in `Layout` (DC4's file);
//! until then the full name shows on hover.
//!
//! MT12 (signed with changes, d-2026-12-10-63): its own layout. **Follow
//! song** (Live's Use Current Scale) has a full-width row at the top; Root
//! and Scale share the next row and Mode the one after, at the same places
//! whether Follow is on or off. On Follow, with a scale in force, Root and
//! Scale show the scale in use, greyed and inert, with one caption under
//! them naming it and its source: "A Minor (the song's)", or "E Minor (this
//! clip's)" when the playing or selected clip has its own
//! ([`scale::in_use`]).

use super::{Cell, Layout};
use crate::devices::scale::Source;
use crate::devices::{scale, Device, MidiKind, Kind, Param};
use crate::scales::Key;

/// The Follow row's height: its name line and its switch.
pub const FOLLOW_H: f32 = 52.0;

pub fn layout() -> Layout {
    let i = |k| Kind::Midi(MidiKind::Scale).param_index(k).unwrap();
    let cells = vec![
        Cell { param: i("follow"), col: 0, row: 0 },
        Cell { param: i("root"), col: 0, row: 1 },
        Cell { param: i("scale"), col: 1, row: 1 },
        Cell { param: i("mode"), col: 0, row: 2 },
    ];
    Layout { cols: 2, cells, wide_top: Some(FOLLOW_H) }
}

/// What Degrees mode does, in its hover line (d-2026-12-10-30 d).
pub const DEGREES: &str = "White keys play the degrees of the chosen key";

/// What Follow does, on and off (its hover line).
pub const FOLLOW_ON: &str = "Plays each clip's scale, else the song's (Root and Scale wait)";
pub const FOLLOW_OFF: &str = "Plays its own Root and Scale";

/// The caption under a greyed Root and Scale: the scale in use and its
/// source.
pub fn caption(k: Key, from: Source) -> String {
    format!("{} ({})", k.name(), if from == Source::Song { "the song's" } else { "this clip's" })
}

/// The words a control's hover line adds after its value, if any: Mode on
/// Degrees and Follow say what they do.
pub fn note(p: &Param, v: f32) -> Option<&'static str> {
    match p.key {
        "mode" => (v.round() == 1.0).then_some(DEGREES),
        "follow" => Some(if v >= 0.5 { FOLLOW_ON } else { FOLLOW_OFF }),
        _ => None,
    }
}

/// The hover line of a greyed Root or Scale (on Follow, with a scale in
/// force): why it is greyed and how to set it here (PL1, d-2026-12-12-2).
pub fn greyed_help(p: &Param, in_use: Option<(Key, Source)>) -> String {
    let whose = match in_use {
        Some((_, Source::Song)) => "the song's scale",
        Some(_) => "this clip's scale",
        None => "the scale in use",
    };
    format!("Scale · {}: follows {whose}: turn Follow song off to set it here", p.name)
}

/// Whether `d` shows the scale in use: a Scale on Follow while a scale is
/// in force (`in_use`, [`scale::in_use`]).
fn shows_in_use(d: &Device, in_use: Option<(Key, Source)>) -> bool {
    in_use.is_some() && scale::follows(d)
}

/// `d` as its card shows it: on Follow with a scale in force, its Root and
/// Scale read that scale (its own values stay saved, for Follow off).
pub fn shown(d: &Device, in_use: Option<(Key, Source)>) -> Device {
    let mut out = *d;
    if let (true, Some((k, _))) = (shows_in_use(d, in_use), in_use) {
        let (r, s) = scale::values_of(k);
        let [ri, si] = scale::OWN_KEY;
        out.values[ri] = r;
        out.values[si] = s;
    }
    out
}

/// The controls of `d`'s card that are greyed and take no input: Root and
/// Scale while it shows the scale in use; none otherwise.
pub fn greyed(d: &Device, in_use: Option<(Key, Source)>) -> &'static [usize] {
    if shows_in_use(d, in_use) { &scale::OWN_KEY } else { &[] }
}

/// The caption under the greyed controls ("" when none are).
pub fn caption_of(d: &Device, in_use: Option<(Key, Source)>) -> String {
    match in_use {
        Some((k, from)) if shows_in_use(d, in_use) => caption(k, from),
        _ => String::new(),
    }
}

#[cfg(test)]
#[path = "scale_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "scale_follow_tests.rs"]
mod follow_tests;
