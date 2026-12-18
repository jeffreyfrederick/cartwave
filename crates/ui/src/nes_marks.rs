//! What the lanes show on the NES side (Studio | NES spec §2, SN4 job 2):
//! the banner's count, the notes the NES won't play as written (NM1: the
//! piano roll marks each with an amber line and says why on hover, in the
//! fix list's words), the amber tags on the clips where a chord row starts,
//! and the parts whose ⚠ after the name opens the list (no ring on the
//! badge, d-2026-12-08-20). **The Studio side shows none of it** (you're
//! writing freely): `of` gives an empty set there.
//!
//! **Which note is marked (NM1, d-2026-12-13-9):** the note the NES drops or
//! cuts short, never the one it plays, exactly the notes the checker's
//! findings (and so the fix list, Details and Go to) point at: one source,
//! so the two never disagree. The checker's N-01 follows the console path
//! (`engine::song::SongSnapshot::build`: of notes starting together the
//! last written plays; a note is cut where the next one starts);
//! `tests/nm1_heard_notes_tests.rs` proves from the rendered audio that the
//! note marked is the one left out. Every note of a part the NES leaves out
//! is marked too.
//!
//! Everything comes from the fix list's rows (`fixes::rows`, so the banner's
//! count is the list's row count) and from the song itself: which notes the
//! NES leaves out is worked out the way the console path builds its lanes
//! (`engine::song::SongSnapshot::build`: on one voice, of the notes that start
//! together the last one written plays; the others are never heard). Worked
//! out once per check on the UI thread; a frame only looks ids up.

use crate::checker::adapter::Checked;
use crate::fixes::{self, Key, Kind, Row};
use crate::parts::Side;
use crate::state::{Arrangement, Target};

/// An amber tag on a clip (spec §2): where a chord row starts.
#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    /// The fix list's row it opens.
    pub key: Key,
    pub clip: u32,
    pub lane: usize,
    /// Where it starts on the song's timeline (ticks).
    pub at: u32,
    pub text: String,
    /// The short words drawn when `text` doesn't fit inside its clip
    /// (WS3): "3 chords: 1 note each". The fix list keeps the whole
    /// sentence.
    pub short: String,
}

/// The NES side's marks for one check.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NesMarks {
    /// The fix list's row count: the banner's "N things" (0: no banner).
    pub rows: usize,
    /// Per clip (sorted by id), the ids of its notes the NES never plays
    /// (sorted); `None` for the ids: every note of the clip. Data only: no
    /// note is drawn faint since NM1 (one color per clip, as in Live).
    faint: Vec<(u32, Option<Vec<u32>>)>,
    pub tags: Vec<Tag>,
    /// Per lane with a row, its first row (its ⚠ after the name opens it).
    pub lanes: Vec<(usize, Key)>,
    /// Per clip (sorted by id), its marked notes (NM1): the ids, sorted, and
    /// for each the index in `words` of why.
    notes: Vec<(u32, Vec<u32>, Vec<u16>)>,
    /// The fix list's sentence for each row (`fixes::Row::says`), by row.
    words: Vec<String>,
}

/// The tag's words: "Chord: the NES plays 1 note"; "8 chords: the NES plays
/// 1 note each".
pub fn chord_tag(n: usize) -> String {
    if n <= 1 {
        "Chord: the NES plays 1 note".into()
    } else {
        format!("{n} chords: the NES plays 1 note each")
    }
}

/// The tag's short words, drawn when the whole words would spill past the
/// clip (WS3): "Chord: 1 note"; "8 chords: 1 note each".
pub fn chord_tag_short(n: usize) -> String {
    if n <= 1 {
        "Chord: 1 note".into()
    } else {
        format!("{n} chords: 1 note each")
    }
}

/// A beat's tag's short words (WS3).
pub const HITS_TAG_SHORT: &str = "Hits together: plays one";

/// A beat's tag (drum hits together on the noise voice, MS5): one for the
/// part, in drum words.
pub const HITS_TAG: &str = "Hits at the same time: the NES plays one";

/// The banner's first sentence.
pub const BANNER: &str = "You're hearing your song the way a real NES plays it.";
/// The hover help of the ⚠ after a part's name, when the part has a row in
/// the fix list (the click opens the list at that row; the badge beside it
/// picks the voice on both sides).
pub const WARN_HELP: &str = "click to see what the NES plays differently and how to fix it";
/// The banner's button.
pub const SHOW_ME: &str = "Show me";

/// The banner's second sentence: "3 things sound different from Studio."
pub fn banner_count(n: usize) -> String {
    if n == 1 {
        "1 thing sounds different from Studio.".into()
    } else {
        format!("{n} things sound different from Studio.")
    }
}

impl NesMarks {
    /// Which notes of clip `clip` the NES never plays (a chord's other
    /// notes, a part with no voice; the state file's count).
    pub fn faint(&self, clip: u32) -> Faint<'_> {
        match self.faint.binary_search_by_key(&clip, |f| f.0) {
            Ok(i) => match &self.faint[i].1 {
                None => Faint::All,
                Some(ids) => Faint::Some(ids),
            },
            Err(_) => Faint::None,
        }
    }

    /// The marked notes of clip `clip` (ids, sorted): the notes the NES
    /// drops or can't play as written (NM1).
    pub fn marked(&self, clip: u32) -> &[u32] {
        match self.notes.binary_search_by_key(&clip, |n| n.0) {
            Ok(i) => &self.notes[i].1,
            Err(_) => &[],
        }
    }

    /// Why note `id` of clip `clip` is marked, in the fix list's words (its
    /// row's sentence); `None` when it isn't marked.
    pub fn why(&self, clip: u32, id: u32) -> Option<&str> {
        let i = self.notes.binary_search_by_key(&clip, |n| n.0).ok()?;
        let (_, ids, why) = &self.notes[i];
        let k = ids.binary_search(&id).ok()?;
        self.words.get(why[k] as usize).map(String::as_str)
    }

    /// The first row of lane `lane`, if it has one (a click on its ⚠ opens it).
    pub fn lane_row(&self, lane: usize) -> Option<Key> {
        self.lanes.iter().find(|l| l.0 == lane).map(|l| l.1)
    }
}

/// A clip's faint notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Faint<'a> {
    None,
    All,
    /// These ids (sorted).
    Some(&'a [u32]),
}

impl Faint<'_> {
    pub fn has(&self, id: u32) -> bool {
        match self {
            Faint::None => false,
            Faint::All => true,
            Faint::Some(ids) => ids.binary_search(&id).is_ok(),
        }
    }
}

/// The marks for `a` as checked (`c`) under `target`, heard on `side`.
pub fn of(a: &Arrangement, c: &Checked, target: Target, side: Side) -> NesMarks {
    if side == Side::Studio || target == Target::None {
        return NesMarks::default();
    }
    let rows = fixes::rows(a, c);
    let mut m = NesMarks { rows: rows.len(), ..Default::default() };
    for r in &rows {
        if let Some(l) = r.lane {
            if m.lane_row(l).is_none() {
                m.lanes.push((l, r.key));
            }
        }
    }
    // A part the NES leaves out: every note.
    let out: Vec<usize> = rows.iter().filter(|r| matches!(r.key.1, Kind::NoVoice | Kind::StudioOnly)).filter_map(|r| r.lane).collect();
    for cl in &a.clips {
        if out.contains(&cl.lane) {
            m.faint.push((cl.id, None));
        }
    }
    // Chords on a voice: the notes the console path drops.
    let mut dropped = dropped_notes(a, target);
    dropped.retain(|d| !out.contains(&a.clip(d.0).map_or(usize::MAX, |c| c.lane)));
    dropped.sort_unstable();
    for (clip, id) in dropped {
        match m.faint.last_mut() {
            Some((c, Some(ids))) if *c == clip => ids.push(id),
            _ => m.faint.push((clip, Some(vec![id]))),
        }
    }
    m.faint.sort_by_key(|f| f.0);
    m.tags = rows.iter().filter_map(|r| tag(a, r)).collect();
    m.notes = marked_notes(a, &rows);
    m.words = rows.into_iter().map(|r| r.says).collect();
    m
}

/// The notes to mark (NM1), each with its row (index in `rows`): (clip, ids
/// sorted, rows), clips sorted: the notes each row lists (the checker's
/// findings), and every note of a part the NES leaves out. A note with two
/// reasons keeps its first row.
fn marked_notes(a: &Arrangement, rows: &[Row]) -> Vec<(u32, Vec<u32>, Vec<u16>)> {
    let mut pairs: Vec<(u32, u32, u16)> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let i = i as u16;
        match r.key.1 {
            Kind::NoVoice | Kind::StudioOnly => {
                for cl in a.clips.iter().filter(|c| Some(c.lane) == r.lane) {
                    pairs.extend(cl.played_notes().iter().map(|n| (cl.id, n.id, i)));
                }
            }
            _ => pairs.extend(r.notes.iter().map(|&(c, n)| (c, n, i))),
        }
    }
    // First reason wins: a stable sort keeps the rows' order within a note.
    pairs.sort_by_key(|p| (p.0, p.1));
    pairs.dedup_by_key(|p| (p.0, p.1));
    let mut v: Vec<(u32, Vec<u32>, Vec<u16>)> = Vec::new();
    for (clip, id, i) in pairs {
        match v.last_mut() {
            Some((c, ids, why)) if *c == clip => {
                ids.push(id);
                why.push(i);
            }
            _ => v.push((clip, vec![id], vec![i])),
        }
    }
    v
}

/// The notes the console path never plays: per console voice, of the notes
/// that start together the last one written wins (`SongSnapshot::build`).
fn dropped_notes(a: &Arrangement, target: Target) -> Vec<(u32, u32)> {
    // Per console voice: (start, clip, note) in the order written.
    type Starts = Vec<(u32, u32, u32)>;
    let mut per_voice: Vec<(usize, Starts)> = Vec::new();
    for cl in &a.clips {
        let Some(ch) = a.lanes.get(cl.lane).and_then(|l| a.console(l, target)) else { continue };
        let at = match per_voice.iter().position(|v| v.0 == ch) {
            Some(i) => i,
            None => {
                per_voice.push((ch, Vec::new()));
                per_voice.len() - 1
            }
        };
        let end = cl.start_ticks.saturating_add(cl.len_ticks);
        for n in &cl.played_notes() {
            let start = cl.start_ticks.saturating_add(n.start);
            if start < start.saturating_add(n.len).min(end) {
                per_voice[at].1.push((start, cl.id, n.id));
            }
        }
    }
    let mut out = Vec::new();
    for (_, mut v) in per_voice {
        // Stable: the order written stays within one start.
        v.sort_by_key(|n| n.0);
        for w in v.windows(2) {
            if w[0].0 == w[1].0 {
                out.push((w[0].1, w[0].2));
            }
        }
    }
    out
}

/// A chord or beat row's tag: on the clip where its first chord starts.
fn tag(a: &Arrangement, r: &Row) -> Option<Tag> {
    let (text, short) = match r.key.1 {
        Kind::Chord => (chord_tag(r.count), chord_tag_short(r.count)),
        Kind::Hits => (HITS_TAG.to_string(), HITS_TAG_SHORT.to_string()),
        _ => return None,
    };
    let (at, clip) = r
        .notes
        .iter()
        .filter_map(|&(clip, id)| {
            let c = a.clip(clip)?;
            let n = c.notes.iter().find(|n| n.id == id)?;
            Some((first_of_chord(c, n.start) + c.start_ticks, clip))
        })
        .min()?;
    let lane = a.clip(clip)?.lane;
    Some(Tag { key: r.key, clip, lane, at, text, short })
}

/// Where the chord that holds a note starting at `t` (clip ticks) starts:
/// the earliest note still sounding at `t`.
fn first_of_chord(c: &crate::state::Clip, t: u32) -> u32 {
    c.played_notes().iter().filter(|n| n.start <= t && n.start + n.len > t).map(|n| n.start).min().unwrap_or(t)
}
