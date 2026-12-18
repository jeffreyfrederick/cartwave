//! The piano roll's SCALE chooser (batch 5 spec §3.1, §3.6; mockup 5;
//! d-2026-12-10-22, 4a and 6a): one scale for the song, and any clip may have
//! its own, both set here.
//!
//! The field in the piano roll's header reads what the open clip is in: "A
//! Minor (song)", "E Minor (clip)", "Mixed" (several selected clips
//! that differ) or "No scale". A click opens the chooser: ROOT (12 keys in
//! two rows), SCALE (the 14 of `scales::ALL`, two columns, never scrolls),
//! FOR (The whole song / This clip only), the row that turns a scale off and
//! **Find the scale of these notes** (spec §3.7, MT13).
//!
//! - **The whole song** sets the song's scale; clips with their own keep it.
//! - **This clip only** gives the open clip its own (all the selected clips,
//!   when several are selected with it; Live 10.8).
//! - Each root or scale pick is one undo step and stays open, so a root and a
//!   scale are two clicks in one visit. FOR only says whom the next pick is
//!   for: it changes nothing on its own.
//! - **The off row** (review M4: a clip can't be "no scale" in a song that
//!   has one; `Clip::scale` is `None` = follow the song). For the song it is
//!   "No scale". For a clip with its own scale it is "Follow the song's
//!   scale (A Minor)" when the song has one, which is what the model does,
//!   said in words; with no song scale it is "No scale". A clip that already
//!   follows the song has nothing to turn off: the row is greyed and its
//!   hover says why. A clip turns the song's scale off with Chromatic for
//!   this clip only (d-2026-12-10-58): it reads "No scale (clip)" and
//!   draws as no scale.
//! - **Drum and sample parts** (noise kits, DPCM): VISION's "Scale has no
//!   effect on drum and sample rows". The field is greyed, reads "No scale"
//!   (the song's isn't shown on them) and doesn't open; its hover says
//!   "Drums don't use a scale." (d-2026-12-10-58).
//!
//! - **Find the scale of these notes** looks at the selected notes, or the
//!   whole clip with none selected, picks the key that holds the most of
//!   them (`scales::find`: Major or Minor first, by the time on the root;
//!   a mode only with twice that time, d-2026-12-10-65) and sets it for whom
//!   FOR says, as one undo
//!   step, saying what it found: "Found A Minor (C Major fits the same
//!   notes): 31 of 32 notes in it" (d-2026-12-10-64). Only when asked, never
//!   on import (VISION principle 5). Greyed when the clip has no notes.
//!
//! The chooser never moves or deletes a note (VISION: existing notes are
//! never deleted when the scale changes).

use vizia::prelude::*;
use vizia::vg;

use super::gfx::{self, Face};
use crate::notes::RowKind;
use crate::scales::{self, Key, ALL, ROOTS};
use crate::state::Arrangement;
use crate::theme::tokens::*;
use crate::{AppEvent, HelpExt, Signals};

/// Whom a pick is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Song,
    Clip,
}

/// One thing in the chooser that takes a click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// A root, semitones above C.
    Root(u8),
    /// A scale, an index into `scales::ALL`.
    Scale(usize),
    For(Target),
    /// "No scale" / "Follow the song's scale".
    Off,
    /// "Find the scale of these notes" (MT13).
    Find,
}

/// Find's row (spec §4's words).
pub const FIND_WORDS: &str = "Find the scale of these notes";

/// The hover line on a drum or sample part (spec §3.6).
pub const DRUM_HELP: &str = "Drums don't use a scale.";

// ───────────────────────────── The model ─────────────────────────────

/// Whether clip `cid` is a drum or sample part (noise or DPCM rows), where a
/// scale doesn't apply. A missing clip counts as one (nothing to set).
pub fn is_drum(a: &Arrangement, cid: u32) -> bool {
    let Some(c) = a.clip(cid) else { return true };
    let Some(lane) = a.lanes.get(c.lane) else { return true };
    !matches!(RowKind::for_lane(lane.layout_chan().0), RowKind::Piano { .. })
}

/// Whether a key lights rows and flags notes: every scale but Chromatic,
/// which holds every note and so draws as no scale (d-2026-12-10-58).
pub fn lights(k: Key) -> bool {
    k.scale.key != ALL[scales::CHROMATIC].key
}

/// The scale clip `cid` is drawn in: its own, else the song's; `None` with
/// no scale, with Chromatic and on a drum part (spec §3.2, §3.6).
pub fn shown_key(a: &Arrangement, cid: u32) -> Option<Key> {
    if is_drum(a, cid) {
        return None;
    }
    a.clip(cid).and_then(|c| a.scale_of(c)).filter(|&k| lights(k))
}

/// The clips a "This clip only" pick sets: the selected clips when the open
/// clip is one of several selected (drum parts left out), else the open one.
pub fn clip_targets(a: &Arrangement, cid: u32) -> Vec<u32> {
    if a.selection.len() > 1 && a.selection.contains(&cid) {
        a.selection.iter().copied().filter(|&id| !is_drum(a, id)).collect()
    } else if is_drum(a, cid) {
        Vec::new()
    } else {
        vec![cid]
    }
}

/// The field's text for the open clip (mockup 3).
pub fn label(a: &Arrangement, cid: u32) -> String {
    if is_drum(a, cid) {
        return "No scale".into();
    }
    let ids = clip_targets(a, cid);
    let keys: Vec<Option<Key>> = ids.iter().filter_map(|&id| a.clip(id)).map(|c| a.scale_of(c)).collect();
    if keys.windows(2).any(|w| w[0] != w[1]) {
        return "Mixed".into();
    }
    let Some(c) = a.clip(cid) else { return "No scale".into() };
    match (c.scale, a.scale) {
        // Chromatic holds every note: it reads as no scale (d-2026-12-10-58,
        // review M4: how a clip turns the song's scale off).
        (Some(k), _) if !lights(k) => "No scale (clip)".into(),
        (Some(k), _) => format!("{} (clip)", k.name()),
        (None, Some(k)) if !lights(k) => "No scale (song)".into(),
        (None, Some(k)) => format!("{} (song)", k.name()),
        (None, None) => "No scale".into(),
    }
}

/// Whom the chooser is for when it opens: the clip when it has its own
/// scale, else the song.
pub fn default_target(a: &Arrangement, cid: u32) -> Target {
    if a.clip(cid).is_some_and(|c| c.scale.is_some()) {
        Target::Clip
    } else {
        Target::Song
    }
}

/// The scale the chooser shows lit for `target`: the song's, or what the
/// open clip is in (its own, else the song's).
pub fn current(a: &Arrangement, cid: u32, target: Target) -> Option<Key> {
    match target {
        Target::Song => a.scale,
        Target::Clip => a.clip(cid).and_then(|c| a.scale_of(c)),
    }
}

/// The off row's words and whether it can be clicked (review M4).
pub fn off_row(a: &Arrangement, cid: u32, target: Target) -> (String, bool) {
    match target {
        Target::Song => ("No scale".into(), a.scale.is_some()),
        Target::Clip => {
            let own = clip_targets(a, cid).iter().any(|&id| a.clip(id).is_some_and(|c| c.scale.is_some()));
            match a.scale {
                Some(k) => (format!("Follow the song's scale ({})", k.name()), own),
                None => ("No scale".into(), own),
            }
        }
    }
}

/// The status line for an item under the pointer.
pub fn item_help(a: &Arrangement, cid: u32, target: Target, item: Item) -> String {
    let whom = match target {
        Target::Song => "the whole song".to_string(),
        Target::Clip => "this clip".to_string(),
    };
    match item {
        Item::Root(r) => format!("Root {}: sets the root for {whom}", ROOTS[r as usize].name),
        Item::Scale(i) => format!("{}: sets the scale for {whom}", ALL[i].name),
        Item::For(Target::Song) => "The whole song: picks set the song's scale; clips with their own keep theirs".into(),
        Item::For(Target::Clip) => "This clip only: picks give this clip its own scale; the song's stays as it is".into(),
        Item::Find => format!("Find the scale of these notes: sets the root and scale that hold the most of them for {whom}. Undo takes it back"),
        Item::Off => {
            let (words, on) = off_row(a, cid, target);
            match (target, on) {
                (Target::Song, true) => "No scale: the song has no scale; clips with their own keep theirs. Notes never move".into(),
                (Target::Song, false) => "The song has no scale".into(),
                (Target::Clip, true) if a.scale.is_some() => format!("{words}: this clip drops its own scale. Notes never move"),
                (Target::Clip, true) => "No scale: this clip drops its own scale. Notes never move".into(),
                (Target::Clip, false) if a.scale.is_some() => {
                    "This clip follows the song's scale. To turn the scale off, pick The whole song, then No scale".into()
                }
                (Target::Clip, false) => "This clip has no scale".into(),
            }
        }
    }
}

/// Applies a pick to the arrangement. Returns whether anything changed (an
/// unchanged pick makes no undo step). `For` changes nothing here.
pub fn apply(a: &mut Arrangement, cid: u32, target: Target, item: Item) -> bool {
    let cur = current(a, cid, target);
    let new = match item {
        Item::For(_) | Item::Find => return false,
        Item::Root(r) => Some(Key::new(r, cur.map_or(&ALL[scales::MAJOR], |k| k.scale))),
        Item::Scale(i) => Some(Key::new(cur.map_or(0, |k| k.root), &ALL[i])),
        Item::Off => None,
    };
    match target {
        Target::Song => {
            if a.scale == new {
                return false;
            }
            a.scale = new;
            true
        }
        Target::Clip => {
            let mut changed = false;
            for id in clip_targets(a, cid) {
                if a.clip(id).is_some_and(|c| c.scale != new) {
                    if let Some(c) = a.clip_mut(id) {
                        c.scale = new;
                        changed = true;
                    }
                }
            }
            changed
        }
    }
}

/// The notes Find looks at, as (pitch, length) in time order: the selected
/// notes of the open clip (`sel`, note ids), else all its notes; only notes
/// inside the clip's length (the ones it plays and draws), their length cut
/// at its end. The bool: they are a selection.
pub fn find_notes(a: &Arrangement, cid: u32, sel: &[u32]) -> (Vec<(u8, u32)>, bool) {
    let Some(c) = a.clip(cid) else { return (Vec::new(), false) };
    let mut inside: Vec<&crate::notes::Note> = c.notes.iter().filter(|n| n.start < c.len_ticks).collect();
    inside.sort_by_key(|n| n.start);
    let tone = |n: &&crate::notes::Note| (n.pitch, n.len.min(c.len_ticks - n.start));
    let picked: Vec<(u8, u32)> = inside.iter().filter(|n| sel.contains(&n.id)).map(tone).collect();
    if !picked.is_empty() {
        return (picked, true);
    }
    (inside.iter().map(tone).collect(), false)
}

/// Whether Find has notes to look at (else its row is greyed).
pub fn find_on(a: &Arrangement, cid: u32, sel: &[u32]) -> bool {
    !is_drum(a, cid) && !find_notes(a, cid, sel).0.is_empty()
}

/// The greyed row's hover line (d-2026-12-10-64).
pub const FIND_NO_NOTES: &str = "This clip has no notes.";

/// Find's hover line: what it looks at and what it would find (naming
/// another key that fits the same notes), or why it's greyed.
pub fn find_help(a: &Arrangement, cid: u32, sel: &[u32], target: Target) -> String {
    let whom = if target == Target::Song { "the whole song" } else { "this clip" };
    let (notes, selected) = find_notes(a, cid, sel);
    let Some(f) = scales::find(&notes) else { return FIND_NO_NOTES.into() };
    let what = if selected { format!("the {} selected notes", notes.len()) } else { format!("this clip's {} notes", notes.len()) };
    format!("Find the scale of {what}: {}, for {whom}. Undo takes it back", found_name(&f))
}

/// "A Minor (C Major fits the same notes)", or just "A Minor".
pub fn found_name(f: &scales::Found) -> String {
    match f.also {
        Some(k) => format!("{} ({} fits the same notes)", f.key.name(), k.name()),
        None => f.key.name(),
    }
}

/// What a click on Find did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindOutcome {
    /// Something changed: one undo step.
    pub changed: bool,
    /// The status line.
    pub status: String,
    /// When the status line would be cut with the other key's name in it,
    /// the name goes here, for the hover line (d-2026-12-10-64).
    pub hover: Option<String>,
}

/// The status line's room at the 1208 px minimum window, logical px: the
/// bar less its padding, the icon and its gap (`statusbar`'s draw), with no
/// hover line beside it (Find clears it).
pub const STATUS_ROOM_1208: f32 = 1208.0 - 2.0 * 16.0 - 24.0 - 10.0 - 8.0;

/// Whether `text` fits the status line at the 1208 px minimum.
pub fn fits_status(text: &str) -> bool {
    gfx::text_width(&gfx::font(Face::Medium, super::statusbar::TEXT_PX), text) <= STATUS_ROOM_1208
}

/// Find the scale of these notes (spec §3.7): sets the found key for whom
/// `target` says, as `apply` would set a pick. `changed` false: nothing
/// changed and no undo step. `fits` says whether a status line fits whole;
/// if the one naming the other key doesn't, that name moves to `hover`.
/// `None` with no notes to look at.
pub fn apply_find(a: &mut Arrangement, cid: u32, sel: &[u32], target: Target, fits: impl Fn(&str) -> bool) -> Option<FindOutcome> {
    if is_drum(a, cid) {
        return None;
    }
    let (notes, selected) = find_notes(a, cid, sel);
    let f = scales::find(&notes)?;
    let new = Some(f.key);
    let changed = match target {
        Target::Song => {
            let changed = a.scale != new;
            a.scale = new;
            changed
        }
        Target::Clip => {
            let mut changed = false;
            for id in clip_targets(a, cid) {
                if let Some(c) = a.clip_mut(id).filter(|c| c.scale != new) {
                    c.scale = new;
                    changed = true;
                }
            }
            changed
        }
    };
    let what = if selected { "selected notes" } else { "notes" };
    let whom = if target == Target::Song { "the whole song" } else { "this clip only" };
    let tail = if changed { format!("Set for {whom}; Undo takes it back.") } else { format!("Already the scale for {whom}.") };
    let line = |name: &str| format!("Found {name}: {} of {} {what} in it. {tail}", f.held, f.of);
    let full = line(&found_name(&f));
    Some(if f.also.is_none() || fits(&full) {
        FindOutcome { changed, status: full, hover: None }
    } else {
        FindOutcome { changed, status: line(&f.key.name()), hover: Some(found_name(&f)) }
    })
}

/// The status line after a pick.
pub fn status_after(a: &Arrangement, cid: u32, target: Target) -> String {
    match (target, current(a, cid, target), a.clip(cid).and_then(|c| c.scale)) {
        (Target::Song, Some(k), _) => format!("Scale: {} for the whole song. Pick \"This clip only\" to give this clip its own.", k.name()),
        (Target::Song, None, _) => "No scale for the song. Clips with their own scale keep it; no note moved.".into(),
        (Target::Clip, Some(k), Some(_)) => format!("Scale: {} for this clip only. The song's scale stays as it is.", k.name()),
        (Target::Clip, Some(k), None) => format!("This clip follows the song's scale ({}). No note moved.", k.name()),
        (Target::Clip, None, _) => "This clip has no scale. No note moved.".into(),
    }
}

// ───────────────────────────── The layout ─────────────────────────────
// Logical px from the chooser's top-left, all on the 4 px grid.

const PAD: f32 = 8.0;
/// The chooser's size.
pub const W: f32 = 296.0;
pub const H: f32 = 396.0;
const HEAD_H: f32 = 16.0;
const ROW_H: f32 = 24.0;
const ROOT_W: f32 = 40.0;
const ROOT_GAP: f32 = 8.0;
const COL_W: f32 = 136.0;
const COL_GAP: f32 = 8.0;
/// Where the sections start.
const ROOT_HEAD_Y: f32 = 8.0;
const ROOT_Y: f32 = 28.0;
const SCALE_SEP_Y: f32 = 88.0;
const SCALE_Y: f32 = 112.0;
const FOR_SEP_Y: f32 = 284.0;
const FOR_Y: f32 = 308.0;
const OFF_SEP_Y: f32 = 336.0;
const OFF_Y: f32 = 340.0;
const FIND_Y: f32 = 364.0;

/// A box: x, y, w, h.
pub type Box4 = (f32, f32, f32, f32);

/// Every clickable item and its box.
pub fn layout() -> Vec<(Item, Box4)> {
    let mut v = Vec::with_capacity(12 + scales::COUNT + 4);
    for r in 0..12u8 {
        let (col, row) = ((r % 6) as f32, (r / 6) as f32);
        v.push((Item::Root(r), (PAD + col * (ROOT_W + ROOT_GAP), ROOT_Y + row * (ROW_H + 4.0), ROOT_W, ROW_H)));
    }
    let per_col = scales::COUNT.div_ceil(2);
    for i in 0..scales::COUNT {
        let (col, row) = ((i / per_col) as f32, (i % per_col) as f32);
        v.push((Item::Scale(i), (PAD + col * (COL_W + COL_GAP), SCALE_Y + row * ROW_H, COL_W, ROW_H)));
    }
    v.push((Item::For(Target::Song), (PAD, FOR_Y, COL_W, ROW_H)));
    v.push((Item::For(Target::Clip), (PAD + COL_W + COL_GAP, FOR_Y, COL_W, ROW_H)));
    v.push((Item::Off, (PAD, OFF_Y, W - 2.0 * PAD, ROW_H)));
    v.push((Item::Find, (PAD, FIND_Y, W - 2.0 * PAD, ROW_H)));
    v
}

/// The item at (x, y), logical px from the chooser's top-left.
pub fn hit(x: f32, y: f32) -> Option<Item> {
    layout().into_iter().find(|(_, (bx, by, bw, bh))| x >= *bx && x < bx + bw && y >= *by && y < by + bh).map(|(i, _)| i)
}

/// Where the chooser opens, from the field's box and the window's size
/// (logical px): under the field, or above it when the window has no room
/// below; inside the window by 8 px. Returns the chooser's offset from the
/// field's top-left.
pub fn place(field: Box4, win: (f32, f32)) -> (f32, f32) {
    let (fx, fy, _, fh) = field;
    let below = fy + fh + 4.0;
    let top = if below + H <= win.1 - 8.0 { below } else { (fy - 4.0 - H).max(8.0) };
    let left = fx.min(win.0 - W - 8.0).max(8.0);
    (left - fx, top - fy)
}

// ───────────────────────────── The views ─────────────────────────────

#[derive(Debug)]
enum ChooserEvent {
    Toggle,
}

/// Where the open chooser is: its offset from the field (where it is
/// drawn, as the field's child) and its top-left in the window (for the
/// pointer), logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Open {
    offset: (f32, f32),
    at: (f32, f32),
}

/// The SCALE field and, while open, its chooser. While open the field holds
/// the pointer (vizia's capture), so every press lands here: one on an item
/// picks it, one anywhere else closes the chooser, wherever another view
/// may have held the pointer before.
pub struct Chooser {
    s: Signals,
    open: Signal<Option<Open>>,
    target: Signal<Target>,
    hover: Signal<Option<Item>>,
}

/// The SCALE field for the piano roll's header (spec §3.1: after Loop clip).
pub fn header(cx: &mut Context, s: Signals) -> Handle<'_, Chooser> {
    let open = Signal::new(None);
    let target = Signal::new(Target::Song);
    let hover = Signal::new(None);
    let text = Memo::new(move |_| {
        let cid = s.piano.with(|p| p.clip);
        s.arrangement.with(|a| cid.map(|c| label(a, c)).unwrap_or_default())
    });
    let drum = Memo::new(move |_| {
        let cid = s.piano.with(|p| p.clip);
        s.arrangement.with(|a| cid.is_none_or(|c| is_drum(a, c)))
    });
    Chooser { s, open, target, hover }
        .build(cx, move |cx| {
            Button::new(cx, move |cx| {
                HStack::new(cx, move |cx| {
                    Label::new(cx, "SCALE").class("field-label");
                    // Never cut (d-2026-12-10-59): the box is sized for the
                    // longest label, `LONGEST`.
                    Label::new(cx, text).id("piano-scale-value").text_wrap(false);
                })
                .id("piano-scale-content")
                .width(Auto)
                .height(Stretch(1.0))
                .gap(Pixels(8.0))
                .alignment(Alignment::Center)
            })
            .id("piano-scale")
            .class("btn")
            .width(Auto)
            .min_width(Pixels(FIELD_W))
            .alignment(Alignment::Left)
            .opacity(drum.map(|d| if *d { 0.4 } else { 1.0 }))
            // On the press: while open, the field holds the pointer and a
            // press on it closes the chooser (`Chooser::event`).
            .on_press_down(|cx| cx.emit(ChooserEvent::Toggle))
            .help_fn(move || {
                let cid = s.piano.with_untracked(|p| p.clip);
                s.arrangement.with_untracked(|a| match cid {
                    Some(c) if !is_drum(a, c) => format!(
                        "SCALE: {}. Click to pick a root and a scale for the whole song or this clip only. Rows in the scale light up; notes never move",
                        label(a, c)
                    ),
                    _ => DRUM_HELP.into(),
                })
            });
            Binding::new(cx, open, move |cx| {
                let Some(o) = open.get() else { return };
                Menu { s, target, hover }
                    .build(cx, |_| {})
                    .id("piano-scale-menu")
                    .position_type(PositionType::Absolute)
                    .left(Pixels(o.offset.0))
                    .top(Pixels(o.offset.1))
                    .width(Pixels(W))
                    .height(Pixels(H))
                    .z_index(91)
                    .bind(s.arrangement, |mut h| h.needs_redraw())
                    .bind(target, |mut h| h.needs_redraw())
                    .bind(hover, |mut h| h.needs_redraw());
            });
        })
        // A slot of its own, as wide as the longest label needs, so a new
        // value moves nothing and no label is ever cut; when the header runs
        // out of room the key hint gives way, never this box
        // (d-2026-12-10-59).
        .width(Auto)
        .height(Pixels(24.0))
}

/// The row read-out's width beside the field: its text's width (the
/// read-out's face, JetBrains Mono 11) plus 2 px, at most 280 px, so it is as
/// wide as its text and, being a stretch, gives way when the header is
/// narrow, after the key hint and never the SCALE box (d-2026-12-10-59).
/// Empty: 0 px.
pub fn readout_w(text: &str) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    (gfx::text_width(&gfx::font(Face::Mono, 11.0), text).ceil() + 2.0).min(READOUT_MAX)
}

/// The key hint's whole items that fit `room` (px, as `width` measures),
/// from the first, joined by " · ": when space is short it drops whole
/// items from the end and never ends mid-word (d-2026-12-10-64); empty when
/// not even the first fits. Its full text is on hover.
pub fn fit_hint(full: &str, room: f32, width: impl Fn(&str) -> f32) -> String {
    let items: Vec<&str> = full.split(" · ").collect();
    (1..=items.len()).rev().map(|n| items[..n].join(" · ")).find(|t| width(t) <= room).unwrap_or_default()
}

/// The piano roll's key hint beside the SCALE box: as many whole items of
/// `full` as its slot holds (`fit_hint`, measured in its own face and size
/// each time the slot's width changes), with `full` on hover. It gives way
/// first when the header is narrow (d-2026-12-10-59).
pub fn key_hint(cx: &mut Context, full: String) {
    let text = Signal::new(full.clone());
    let all = full.clone();
    Label::new(cx, text)
        .class("field-label")
        .class("piano-hint")
        .id("piano-hint")
        .help(full)
        .on_geo_changed(move |cx, geo| {
            if !geo.contains(GeoChanged::WIDTH_CHANGED) {
                return;
            }
            // Physical px on both sides; 2 px spare for rounding.
            let f = gfx::font(Face::SemiBold, cx.font_size());
            let room = cx.bounds().w - 2.0 * cx.scale_factor();
            let t = fit_hint(&all, room, |t| gfx::text_width(&f, t));
            if text.with_untracked(|cur| *cur != t) {
                text.set(t);
            }
        });
}

/// The read-out's widest slot (style.css `.piano-readout`).
pub const READOUT_MAX: f32 = 280.0;

/// The longest label the field can show (d-2026-12-10-59).
pub const LONGEST: &str = "A# Major Pentatonic (clip)";

/// The SCALE field's width: "SCALE" and [`LONGEST`] whole, with the
/// button's padding, on the 4 px grid (`scale_menu_tests` checks it fits).
pub const FIELD_W: f32 = 260.0;

impl Chooser {
    fn close(&self, cx: &mut EventContext) {
        self.open.set(None);
        self.hover.set(None);
        cx.release();
        cx.emit(AppEvent::HoverHelp(String::new()));
        cx.emit(AppEvent::EditorFocus(crate::shortcuts::Ctx::PianoRoll));
    }

    /// The item under the pointer, if the chooser is open.
    fn item_at(&self, cx: &EventContext) -> Option<Item> {
        let o = self.open.get_untracked()?;
        let s = cx.scale_factor();
        hit(cx.mouse().cursor_x / s - o.at.0, cx.mouse().cursor_y / s - o.at.1)
    }

    fn pick(&self, cx: &mut EventContext, item: Item) {
        let Some(cid) = self.s.piano.with_untracked(|p| p.clip) else { return };
        if let Item::For(t) = item {
            self.target.set(t);
            return;
        }
        let target = self.target.get_untracked();
        if item == Item::Off && !self.s.arrangement.with_untracked(|a| off_row(a, cid, target).1) {
            return;
        }
        if item == Item::Find {
            let sel = self.s.piano.with_untracked(|p| p.sel.clone());
            let mut found = None;
            self.s.arrangement.update(|a| found = apply_find(a, cid, &sel, target, fits_status));
            if let Some(o) = found {
                if o.changed {
                    cx.emit(AppEvent::Commit);
                }
                cx.emit(AppEvent::Status(o.status));
                // The bar's room goes to the message; the other key's name,
                // when it didn't fit there, to the hover line.
                cx.emit(AppEvent::HoverHelp(o.hover.unwrap_or_default()));
            }
            return;
        }
        let mut changed = false;
        self.s.arrangement.update(|a| changed = apply(a, cid, target, item));
        if changed {
            cx.emit(AppEvent::Commit);
            let words = self.s.arrangement.with_untracked(|a| status_after(a, cid, target));
            cx.emit(AppEvent::Status(words));
        }
        if item == Item::Off {
            self.close(cx);
        }
    }
}

impl View for Chooser {
    fn element(&self) -> Option<&'static str> {
        Some("scale-chooser")
    }

    fn event(&mut self, cx: &mut EventContext, event: &mut Event) {
        event.map(|e, meta| {
            let ChooserEvent::Toggle = e;
            meta.consume();
            if self.open.get_untracked().is_some() {
                // A press on the field while open (if the pointer was let go
                // by another view in between): it closes, as a toggle.
                self.close(cx);
                return;
            }
            let Some(cid) = self.s.piano.with_untracked(|p| p.clip) else { return };
            if self.s.arrangement.with_untracked(|a| is_drum(a, cid)) {
                return;
            }
            let s = cx.scale_factor();
            let b = cx.bounds();
            let win = cx.cache.get_bounds(Entity::root());
            let field = (b.x / s, b.y / s, b.w / s, b.h / s);
            let offset = place(field, (win.w / s, win.h / s));
            self.target.set(self.s.arrangement.with_untracked(|a| default_target(a, cid)));
            self.open.set(Some(Open { offset, at: (field.0 + offset.0, field.1 + offset.1) }));
            cx.capture();
        });
        if self.open.get_untracked().is_none() {
            return;
        }
        event.map(|we, meta| match we {
            WindowEvent::MouseMove(..) => {
                let h = self.item_at(cx);
                if h != self.hover.get_untracked() {
                    self.hover.set(h);
                    let cid = self.s.piano.with_untracked(|p| p.clip);
                    let target = self.target.get_untracked();
                    let words = match (h, cid) {
                        (Some(Item::Find), Some(c)) => {
                            let sel = self.s.piano.with_untracked(|p| p.sel.clone());
                            self.s.arrangement.with_untracked(|a| find_help(a, c, &sel, target))
                        }
                        (Some(i), Some(c)) => self.s.arrangement.with_untracked(|a| item_help(a, c, target, i)),
                        _ => String::new(),
                    };
                    cx.emit(AppEvent::HoverHelp(words));
                }
                meta.consume();
            }
            // A quick second press arrives as a double-click (vizia consumes
            // its MouseDown): the same as a press, so fast picks all land.
            WindowEvent::MouseDown(button) | WindowEvent::MouseDoubleClick(button) | WindowEvent::MouseTripleClick(button) => {
                let s = cx.scale_factor();
                let o = self.open.get_untracked().expect("open");
                let (x, y) = (cx.mouse().cursor_x / s - o.at.0, cx.mouse().cursor_y / s - o.at.1);
                let inside = (0.0..W).contains(&x) && (0.0..H).contains(&y);
                match (inside, hit(x, y)) {
                    (true, Some(i)) if *button == MouseButton::Left => self.pick(cx, i),
                    (true, _) => {}
                    (false, _) => self.close(cx),
                }
                meta.consume();
            }
            WindowEvent::MouseUp(_) | WindowEvent::MouseScroll(..) | WindowEvent::MouseScrollPixels(..) => meta.consume(),
            WindowEvent::KeyDown(Code::Escape, _) => {
                self.close(cx);
                meta.consume();
            }
            _ => {}
        });
    }
}

/// The open chooser (mockup 5), drawn in one view; the field handles its
/// pointer.
struct Menu {
    s: Signals,
    target: Signal<Target>,
    hover: Signal<Option<Item>>,
}

impl View for Menu {
    fn element(&self) -> Option<&'static str> {
        Some("scale-menu")
    }

    fn draw(&self, cx: &mut DrawContext, canvas: &Canvas) {
        let b = cx.bounds();
        let s = cx.scale_factor();
        let Some(cid) = self.s.piano.with_untracked(|p| p.clip) else { return };
        let target = self.target.get_untracked();
        let hover = self.hover.get_untracked();
        let sel = self.s.piano.with_untracked(|p| p.sel.clone());
        self.s.arrangement.with_untracked(|a| draw_menu(canvas, (b.x, b.y), s, a, cid, &sel, target, hover));
    }
}


/// Draws the chooser with its top-left at `origin` (physical px); `sel` is
/// the piano roll's note selection (for Find's row).
#[allow(clippy::too_many_arguments)]
pub fn draw_menu(canvas: &vg::Canvas, origin: (f32, f32), s: f32, a: &Arrangement, cid: u32, sel: &[u32], target: Target, hover: Option<Item>) {
    let at = |(x, y, w, h): Box4| gfx::snap(vg::Rect::from_xywh(origin.0 + x * s, origin.1 + y * s, w * s, h * s));
    let r = at((0.0, 0.0, W, H));
    let rr = gfx::rrect(r, 6.0 * s);
    gfx::drop_shadow(canvas, &rr, 0.0, 6.0 * s, 16.0 * s, 0.0, Rgba::black(0.6));
    canvas.draw_rrect(rr, &gfx::fill(BG_1));
    gfx::ring(canvas, &rr, gfx::hairline(s), &gfx::fill(STROKE));
    let head = gfx::font(Face::SemiBold, 10.0 * s);
    let item_f = gfx::font(Face::Medium, 12.0 * s);
    let key_f = gfx::font(Face::SemiBold, 11.0 * s);
    let heading = |t: &str, y: f32| {
        let rr = at((PAD, y, W - 2.0 * PAD, HEAD_H));
        gfx::draw_text(canvas, t, rr.left.round(), gfx::baseline_for_center(&head, rr.center_y()).round(), &head, TEXT_LO);
    };
    let sep = |y: f32| {
        let rr = at((0.0, y, W, 1.0));
        canvas.draw_rect(vg::Rect::from_xywh(rr.left, rr.top, rr.width(), gfx::hairline(s)), &gfx::fill(STROKE));
    };
    heading("ROOT", ROOT_HEAD_Y);
    sep(SCALE_SEP_Y);
    heading("SCALE", SCALE_SEP_Y + 4.0);
    sep(FOR_SEP_Y);
    heading("FOR", FOR_SEP_Y + 4.0);
    sep(OFF_SEP_Y);

    let cur = current(a, cid, target);
    let (off_words, off_on) = off_row(a, cid, target);
    let find_ok = find_on(a, cid, sel);
    for (item, bx) in layout() {
        let rw = at(bx);
        let hot = hover == Some(item);
        match item {
            Item::Root(n) => {
                let lit = cur.is_some_and(|k| k.root == n);
                let rr = gfx::rrect(rw, 4.0 * s);
                let (bg, ink) = if lit { (TEXT_HI, BG_1) } else if hot { (Rgba::hex(0x232323), TEXT_HI) } else { (BG_2, TEXT_MID) };
                canvas.draw_rrect(rr, &gfx::fill(bg));
                if !lit {
                    gfx::ring(canvas, &rr, gfx::hairline(s), &gfx::fill(STROKE));
                }
                let t = ROOTS[n as usize].name;
                let tw = gfx::text_width(&key_f, t);
                gfx::draw_text(canvas, t, (rw.center_x() - tw * 0.5).round(), gfx::baseline_for_center(&key_f, rw.center_y()).round(), &key_f, ink);
            }
            Item::Scale(i) => {
                let on = cur.is_some_and(|k| k.scale.key == ALL[i].key);
                if hot || on {
                    canvas.draw_rrect(gfx::rrect(rw, 4.0 * s), &gfx::fill(Rgba::white(if hot { 0.06 } else { 0.04 })));
                }
                if on {
                    check(canvas, rw.left + 6.0 * s, rw.center_y(), s, TEXT_HI);
                }
                gfx::draw_text(canvas, ALL[i].name, (rw.left + 20.0 * s).round(), gfx::baseline_for_center(&item_f, rw.center_y()).round(), &item_f, if on { TEXT_HI } else { TEXT_MID });
            }
            Item::For(t) => {
                let on = t == target;
                if hot {
                    canvas.draw_rrect(gfx::rrect(rw, 4.0 * s), &gfx::fill(Rgba::white(0.06)));
                }
                let (cx_, cy) = (rw.left + 10.0 * s, rw.center_y());
                canvas.draw_circle((cx_, cy), 4.5 * s, &gfx::stroke(if on { TEXT_HI } else { TEXT_LO }, gfx::hairline(s)));
                if on {
                    canvas.draw_circle((cx_, cy), 2.5 * s, &gfx::fill(TEXT_HI));
                }
                let words = if t == Target::Song { "The whole song" } else { "This clip only" };
                gfx::draw_text(canvas, words, (rw.left + 20.0 * s).round(), gfx::baseline_for_center(&item_f, rw.center_y()).round(), &item_f, if on { TEXT_HI } else { TEXT_MID });
            }
            Item::Off => {
                if hot && off_on {
                    canvas.draw_rrect(gfx::rrect(rw, 4.0 * s), &gfx::fill(Rgba::white(0.06)));
                }
                let ink = if off_on { TEXT_MID } else { TEXT_GHOST.lighten(0.25) };
                gfx::draw_text_clipped(canvas, &off_words, (rw.left + 20.0 * s).round(), gfx::baseline_for_center(&item_f, rw.center_y()).round(), rw.width() - 24.0 * s, &item_f, ink);
            }
            Item::Find => {
                if hot && find_ok {
                    canvas.draw_rrect(gfx::rrect(rw, 4.0 * s), &gfx::fill(Rgba::white(0.06)));
                }
                let ink = if find_ok { TEXT_MID } else { TEXT_GHOST.lighten(0.25) };
                gfx::draw_text_clipped(canvas, FIND_WORDS, (rw.left + 20.0 * s).round(), gfx::baseline_for_center(&item_f, rw.center_y()).round(), rw.width() - 24.0 * s, &item_f, ink);
            }
        }
    }
}

/// A small check mark with its left edge at `x`, centred on `y`.
fn check(canvas: &vg::Canvas, x: f32, y: f32, s: f32, ink: Rgba) {
    let mut st = gfx::stroke(ink, 1.4 * s);
    st.set_stroke_cap(vg::PaintCap::Round);
    canvas.draw_path(&gfx::svg_path("M0 4L3 7L8 1", (x.round(), (y - 4.0 * s).round()), s), &st);
}

#[cfg(test)]
#[path = "scale_menu_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "scale_menu_find_tests.rs"]
mod find_tests;
