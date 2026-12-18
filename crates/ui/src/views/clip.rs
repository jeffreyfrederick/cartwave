//! Procedural clip rendering. The arrangement view owns interaction; this file
//! only knows how to paint one clip given its animated visual state.

use vizia::prelude::*;
use vizia::vg;

use super::gfx::{self, Face};
use crate::notes::Note;
use crate::theme::tokens::*;

/// Eased 0..1 animation values for one clip.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClipAnim {
    pub hover: f32,
    pub selected: f32,
    pub drag: f32,
}

impl ClipAnim {
    pub fn step(&mut self, target: ClipAnim, dt: f32) -> bool {
        self.hover = gfx::approach(self.hover, target.hover, dt, EASE_TAU);
        self.selected = gfx::approach(self.selected, target.selected, dt, EASE_TAU);
        self.drag = gfx::approach(self.drag, target.drag, dt, EASE_TAU);
        let settled = (self.hover - target.hover).abs() < 0.002
            && (self.selected - target.selected).abs() < 0.002
            && (self.drag - target.drag).abs() < 0.002;
        if settled {
            *self = target;
        }
        !settled
    }
}

pub struct ClipPaint<'a> {
    /// Physical-pixel rectangle of the clip body.
    pub rect: vg::Rect,
    pub color: Rgba,
    pub name: &'a str,
    /// The clip's own instrument, when it differs from its lane's default.
    pub inst: Option<&'a str>,
    pub notes: DrawnNotes<'a>,
    pub len_ticks: u32,
    pub anim: ClipAnim,
    /// Physical px per tick, for placing notes.
    pub px_per_tick: f32,
    /// Visible horizontal span (physical) used to cull note bars.
    pub visible: (f32, f32),
    pub scale: f32,
    /// One of its notes is marked on the NES side (T58, NM1): the amber
    /// mark in the header. Never on the Studio side.
    pub marked: bool,
    /// Its part keeps its original (SN5): the neutral tag in the header.
    pub fixed: bool,
}

/// The notes a clip draws in the arrangement (Phase C step 6). An unlooped
/// clip: its notes as written, borrowed (as before: a note past its end is
/// culled by the drawing). A looped clip: its notes as they play
/// ([`Clip::played_notes`]), each one after the first pass (from the loop's
/// end on) a repeat, drawn dimmer, with a mark at every loop boundary inside
/// the clip (Live 6.13: a lengthened MIDI clip shows more repetitions).
///
/// [`Clip::played_notes`]: crate::state::Clip::played_notes
pub struct DrawnNotes<'a> {
    notes: Notes<'a>,
    looped: Option<crate::state::ClipLoop>,
}

/// Where a clip's drawn notes live: borrowed from the clip (unlooped),
/// computed now, or shared from the view's [`PlayedCache`].
enum Notes<'a> {
    Borrowed(&'a [Note]),
    Owned(Vec<Note>),
    Shared(std::rc::Rc<[Note]>),
}

impl Notes<'_> {
    fn slice(&self) -> &[Note] {
        match self {
            Notes::Borrowed(n) => n,
            Notes::Owned(n) => n,
            Notes::Shared(n) => n,
        }
    }
}

impl<'a> DrawnNotes<'a> {
    pub fn of(c: &'a crate::state::Clip) -> Self {
        match c.looped.filter(|l| l.start < l.end) {
            None => Self::plain(&c.notes),
            Some(l) => Self { notes: Notes::Owned(c.played_notes()), looped: Some(l) },
        }
    }

    /// As [`DrawnNotes::of`], a looped clip's notes from `cache` (expanded
    /// once per clip revision, not on every draw).
    pub fn cached(c: &'a crate::state::Clip, cache: &PlayedCache) -> Self {
        match c.looped.filter(|l| l.start < l.end) {
            None => Self::plain(&c.notes),
            Some(l) => Self { notes: Notes::Shared(cache.get(c)), looped: Some(l) },
        }
    }

    /// Notes drawn as they are (no loop): a take being recorded, a sample.
    pub fn plain(notes: &'a [Note]) -> Self {
        Self { notes: Notes::Borrowed(notes), looped: None }
    }

    pub fn is_empty(&self) -> bool {
        self.notes.slice().is_empty()
    }

    /// Each note and whether it is a repeat (after the first pass).
    pub fn iter(&self) -> impl Iterator<Item = (&Note, bool)> + '_ {
        let end = self.looped.map(|l| l.end);
        self.notes.slice().iter().map(move |n| (n, end.is_some_and(|e| n.start >= e)))
    }

    /// The loop boundaries inside a clip `len` ticks long (ticks from its
    /// start): the loop's end, then every loop length after it.
    pub fn boundaries(&self, len: u32) -> impl Iterator<Item = u32> + '_ {
        let lp = self.looped;
        std::iter::successors(lp.map(|l| l.end), move |t| lp.and_then(|l| t.checked_add(l.end - l.start))).take_while(move |t| *t < len)
    }
}

type Expanded = (u64, std::rc::Rc<[Note]>);

/// A looped clip's played notes by clip id, kept while the clip's revision
/// (`state::Rev`, stamped fresh by every edit) is unchanged: the arrangement
/// builds every visible clip's paint on each draw, and expanding a loop
/// allocates and sorts. Unlooped clips never come here (they draw their
/// notes borrowed, as before).
#[derive(Default)]
pub struct PlayedCache {
    /// Clip id → (the revision expanded, its played notes).
    map: std::cell::RefCell<std::collections::HashMap<u32, Expanded>>,
}

impl PlayedCache {
    /// `c.played_notes()`, expanded again only when `c` has changed.
    pub fn get(&self, c: &crate::state::Clip) -> std::rc::Rc<[Note]> {
        let mut map = self.map.borrow_mut();
        match map.get(&c.id) {
            Some((rev, notes)) if *rev == c.rev.0 => notes.clone(),
            _ => {
                let notes: std::rc::Rc<[Note]> = c.played_notes().into();
                map.insert(c.id, (c.rev.0, notes.clone()));
                notes
            }
        }
    }

    /// Keeps only the clips `keep` says still exist.
    pub fn retain(&self, mut keep: impl FnMut(u32) -> bool) {
        self.map.borrow_mut().retain(|id, _| keep(*id));
    }

    /// How many clips it holds.
    pub fn len(&self) -> usize {
        self.map.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.borrow().is_empty()
    }
}

/// Option D clips (VISUAL-SPEC.md §2.4): the shades come from
/// `theme::palette::clip` (body 22% → 10%, a 16 px header, a 1 px border at
/// 50%, header text #111111 or #F2F2F2 by contrast); radius 4.
const NAME_PX: f32 = 11.0;
const NAME_PAD: f32 = 8.0;
/// The "Fixed · original kept" tag (SN5): 10 px text, 4 px in.
const TAG_PX: f32 = 10.0;
const TAG_PAD: f32 = 4.0;

/// Shadow pass, drawn for all clips before any bodies: the mockup's clips
/// sit flat on the lanes; only selection (a glow in the lane colour) and a
/// drag (a lifted shadow) cast one.
pub fn draw_clip_shadow(canvas: &Canvas, p: &ClipPaint) {
    let s = p.scale;
    let rr = gfx::rrect(p.rect, RADIUS_CLIP * s);
    let a = p.anim;
    if a.drag > 0.01 {
        gfx::drop_shadow(canvas, &rr, 0.0, 8.0 * a.drag * s, 18.0 * a.drag * s, 0.0, Rgba::black(0.6 * a.drag));
    }
    if a.selected > 0.01 {
        // Neutral selection (G12): a faint white glow, not the lane colour.
        use crate::theme::palette::{SELECT_GLOW_A, SELECT_GLOW_R};
        gfx::drop_shadow(canvas, &rr, 0.0, 0.0, SELECT_GLOW_R * s, 0.0, Rgba::white(SELECT_GLOW_A * a.selected));
    }
}

pub fn draw_clip_body(canvas: &Canvas, p: &ClipPaint) {
    let s = p.scale;
    let r = p.rect;
    let rr = gfx::rrect(r, RADIUS_CLIP * s);
    let a = p.anim;
    let hl = gfx::hairline(s);

    let dragging_alpha = 1.0 - 0.1 * a.drag;
    let layered = dragging_alpha < 0.999;
    if layered {
        canvas.save_layer_alpha_f(r.with_outset((2.0 * s, 2.0 * s)), dragging_alpha);
    }

    // Every shade comes from the palette recipe (theme::palette::clip).
    let k = crate::theme::palette::clip(p.color, a.hover, a.selected);
    canvas.draw_rrect(rr, &gfx::vgrad(r, k.body_top, k.body_bottom));

    // Header: 16 px inside the border, the full lane colour.
    let inner = r.with_inset((hl, hl));
    let header_h = (CLIP_HEADER_HEIGHT * s).min(inner.height());
    canvas.save();
    canvas.clip_rrect(gfx::rrect(inner, (RADIUS_CLIP * s - hl).max(0.0)), vg::ClipOp::Intersect, true);
    let header = vg::Rect::from_xywh(inner.left, inner.top, inner.width(), header_h);
    canvas.draw_rect(header, &gfx::fill(k.header));

    // Mini note preview in the lane colour (kept from before: not in the mockup).
    if !p.notes.is_empty() && r.height() > header_h + 8.0 * s {
        let (lo, hi) = p.notes.iter().fold((u8::MAX, 0u8), |(lo, hi), (n, _)| (lo.min(n.pitch), hi.max(n.pitch)));
        let span = (hi.saturating_sub(lo)).max(6) as f32;
        let area_top = inner.top + header_h + 4.0 * s;
        let area_bot = r.bottom - 4.0 * s;
        let bar_h = (2.0 * s).max(((area_bot - area_top) / (span + 1.0)).min(3.0 * s));
        // One color per clip, as Live draws notes (NM1, d-2026-12-13-9):
        // a note the NES drops is never drawn fainter here. A loop's
        // repeats are (Phase C step 6), so they read as repeats.
        let paint = gfx::fill(k.note);
        let repeat = gfx::fill(k.repeat);
        let bar = |n: &Note| {
            let x0 = r.left + n.start as f32 * p.px_per_tick;
            let x1 = r.left + (n.start + n.len).min(p.len_ticks) as f32 * p.px_per_tick;
            if x1 < p.visible.0 || x0 > p.visible.1 || x0 >= r.right {
                return None;
            }
            let t = (n.pitch - lo) as f32 / span;
            let y = area_bot - bar_h - t * (area_bot - area_top - bar_h);
            let w = (x1 - x0 - 1.0 * s).max(1.0 * s);
            Some(gfx::rrect(vg::Rect::from_xywh(x0 + 0.5 * s, y, w, bar_h), 1.0 * s))
        };
        for (n, again) in p.notes.iter() {
            if let Some(rr) = bar(n) {
                canvas.draw_rrect(rr, if again { &repeat } else { &paint });
            }
        }
    }
    // Phase C step 6: each loop boundary, a hairline tick through the header
    // (the clip's top edge) and a fainter line down the body.
    for t in p.notes.boundaries(p.len_ticks) {
        let x = (r.left + t as f32 * p.px_per_tick).round();
        if x <= inner.left || x >= inner.right || x < p.visible.0 || x > p.visible.1 {
            continue;
        }
        canvas.draw_rect(vg::Rect::from_xywh(x, inner.top, hl, header_h), &gfx::fill(k.loop_tick));
        canvas.draw_rect(vg::Rect::from_ltrb(x, inner.top + header_h, x + hl, inner.bottom), &gfx::fill(k.loop_line));
    }

    // Name: Inter 600 11, #111111, 8 px in, centred in the header.
    if r.width() > 16.0 * s {
        let f = gfx::font(Face::SemiBold, NAME_PX * s);
        let base_y = gfx::css_baseline(&f, inner.top, header_h).round();
        let x = (inner.left.max(p.visible.0) + NAME_PAD * s).round();
        let text = match p.inst {
            Some(i) => format!("{}  ·  {i}", p.name),
            None => p.name.to_string(),
        };
        gfx::draw_text_clipped(canvas, &text, x, base_y, r.right - x - 4.0 * s, &f, k.ink);
    }
    // T58: the checker's amber mark, at the header's right end (the badge's
    // mark; the clip is never dimmed for it).
    if p.marked && r.width() > 40.0 * s {
        let o = (r.right - (super::chrome::WARN_W + 5.0) * s, inner.top + ((header_h - super::chrome::WARN_H * s) * 0.5).round());
        super::chrome::draw_warn_mark(canvas, o, s);
    }
    // SN5: "Fixed · original kept", neutral, at the header's right end (left
    // of the amber mark when both show); only where it fits whole.
    if p.fixed {
        let f = gfx::font(Face::Medium, TAG_PX * s);
        let w = gfx::text_width(&f, crate::parts::TAG) + 2.0 * TAG_PAD * s;
        let right = if p.marked { r.right - (super::chrome::WARN_W + 9.0) * s } else { r.right - 4.0 * s };
        let left = (right - w).round();
        if left > inner.left + 60.0 * s {
            let h = (header_h - 4.0 * s).max(8.0 * s);
            let tag = vg::Rect::from_xywh(left, (inner.top + (header_h - h) * 0.5).round(), w.round(), h);
            canvas.draw_rrect(gfx::rrect(tag, 2.0 * s), &gfx::fill(TAG_NEUTRAL_BG));
            let base_y = gfx::css_baseline(&f, tag.top, h).round();
            gfx::draw_text_clipped(canvas, crate::parts::TAG, left + TAG_PAD * s, base_y, w, &f, TAG_NEUTRAL_INK);
        }
    }
    canvas.restore();

    // The 1 px border in the lane colour.
    gfx::ring(canvas, &rr, hl, &gfx::fill(k.edge));
    // Selected (G12): a 1 px #E6E6E6 outline just outside it (the board's
    // `0 0 0 1px` ring).
    if a.selected > 0.01 {
        let out = gfx::rrect(r.with_outset((hl, hl)), RADIUS_CLIP * s + hl);
        gfx::ring(canvas, &out, hl, &gfx::fill(crate::theme::palette::SELECT_OUTLINE.with_alpha(a.selected)));
    }

    if layered {
        canvas.restore();
    }
}

/// Dashed outline left at a clip's original position while it is dragged.
pub fn draw_ghost(canvas: &Canvas, rect: vg::Rect, color: Rgba, s: f32) {
    let rr = gfx::rrect(rect.with_inset((0.5 * s, 0.5 * s)), RADIUS_CLIP * s);
    canvas.draw_rrect(rr, &gfx::fill(color.with_alpha(0.07)));
    let mut p = gfx::stroke(color.lighten(0.3).with_alpha(0.55), s);
    p.set_path_effect(vg::PathEffect::dash(&[4.0 * s, 3.0 * s], 0.0));
    canvas.draw_rrect(rr, &p);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paint(marked: bool) -> Vec<u8> {
        let (w, h) = (200, 60);
        let mut surface = vg::surfaces::raster_n32_premul((w, h)).unwrap();
        let c = surface.canvas();
        c.clear(vg::Color::from_rgb(14, 14, 14));
        let notes = [Note { id: 1, start: 0, len: 240, pitch: 60, volume: None, fx: Default::default() }];
        let p = ClipPaint {
            rect: vg::Rect::from_xywh(10.0, 10.0, 180.0, 40.0),
            color: Rgba::hex(0x4FB8C9),
            name: "Clip",
            inst: None,
            notes: DrawnNotes::plain(&notes),
            len_ticks: 960,
            anim: ClipAnim::default(),
            px_per_tick: 0.1,
            visible: (0.0, 200.0),
            scale: 1.0,
            marked,
            fixed: false,
        };
        draw_clip_body(c, &p);
        let info = vg::ImageInfo::new((w, h), vg::ColorType::RGBA8888, vg::AlphaType::Premul, None);
        let mut px = vec![0u8; (w * h * 4) as usize];
        assert!(c.read_pixels(&info, &mut px, (w * 4) as usize, (0, 0)));
        px
    }

    fn amber(px: &[u8]) -> usize {
        px.chunks(4).filter(|p| p[0] > 200 && (130..190).contains(&p[1]) && p[2] < 100).count()
    }

    /// T58: a clip with a marked note carries the amber mark in its header;
    /// outside the mark's corner it is the same clip, pixel for pixel
    /// (marked is never dimmed).
    #[test]
    fn a_marked_clip_gets_the_amber_mark_and_nothing_else_changes() {
        let (plain, marked) = (paint(false), paint(true));
        assert_eq!(amber(&plain), 0);
        assert!(amber(&marked) >= 8, "the mark is drawn: {} amber pixels", amber(&marked));
        let w = 200usize;
        let outside_header_right = |i: usize| {
            let (x, y) = ((i / 4) % w, (i / 4) / w);
            !(x >= 160 && y < 30)
        };
        let same = (0..plain.len()).filter(|&i| outside_header_right(i)).all(|i| plain[i] == marked[i]);
        assert!(same, "only the header's right end differs");
    }
}
