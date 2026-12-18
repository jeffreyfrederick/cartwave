//! The time signature marker lane (batch 5 spec §2.1, §2.2; MT4; Live 12
//! manual 6.5): a 16 px band under the arrangement's ruler, shown only while
//! the song has a change (Live's rule) or while a new one is being typed.
//!
//! - Each marker is a 2 px line and a chip with its signature. The bar-1
//!   marker is the song's own: it can be edited, never moved or deleted.
//! - A press selects a marker; a drag moves it on the grid (the bypass key:
//!   off the grid), one undo step; dropped on another, it replaces it.
//! - A double-click (or Ctrl+R with it selected) types a new signature; ← / →
//!   move the selected marker by the grid; Delete removes it.
//! - A bar a change cuts short is hatched; hover says why in words and its
//!   menu offers the two fixes (Complete the Short Bar, Remove the Short
//!   Bar's Time), which act on every track like Insert Silence and Delete
//!   Time.
//!
//! Changing the map never moves a tick (spec §1): nothing here changes what
//! plays.

use std::cell::Cell;

use vizia::prelude::*;
use vizia::vg;

use super::gfx::{self, Face};
use crate::state::meter::{Bar, Change, MeterMap, Sig};
use crate::state::{MAX_SONG_TICKS, Viewport};
use crate::theme::tokens::Rgba;
use crate::{AppEvent, Signals};

/// The lane's height while shown (logical px).
pub const LANE_H: f32 = 16.0;

/// The mockup's colours (spec mockups 1, 2): the band, the marker line, the
/// chip and its text (selected: light), the hatch.
const LANE_BG: Rgba = Rgba::hex(0x0D0D0D);
const LANE_LINE: Rgba = Rgba::hex(0x1A1A1A);
const MARK_LINE: Rgba = Rgba::hex(0xCFCFCF);
const CHIP_BG: Rgba = Rgba::hex(0x2C2C2C);
const CHIP_TEXT: Rgba = Rgba::hex(0xF0F0F0);
const CHIP_SEL_BG: Rgba = Rgba::hex(0xE6E6E6);
const CHIP_SEL_TEXT: Rgba = Rgba::hex(0x141414);
const HATCH: Rgba = Rgba::hex(0x3A3A3A);

/// Marker geometry (logical px): the line's width, the chip's offset from
/// the line, its padding, height, top and corner radius; the text size.
const LINE_W: f32 = 2.0;
const CHIP_X: f32 = 4.0;
const CHIP_PAD: f32 = 4.0;
const CHIP_H: f32 = 12.0;
const CHIP_TOP: f32 = 2.0;
const CHIP_R: f32 = 2.0;
const CHIP_PX: f32 = 10.0;
/// A press this near left of a marker's line still takes it.
const GRAB_LEFT: f32 = 3.0;
/// The hatch: 2 px stripes every 6 px, at 45°.
const HATCH_W: f32 = 2.0;
const HATCH_STEP: f32 = 6.0;

thread_local! {
    /// The lane's bounds as last laid out (physical px), where a typed
    /// signature's field opens (even while the lane is still hidden: then
    /// it is 0 px high, just under the ruler).
    static BOUNDS: Cell<Option<BoundingBox>> = const { Cell::new(None) };
}

/// The lane's bounds as last laid out (physical px).
pub fn bounds() -> Option<BoundingBox> {
    BOUNDS.with(|b| b.get())
}

/// What the marker lane's menu (and its keys) can do (MT4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MeterCmd {
    /// Type a new change at the insert marker (Create ▸ Time Signature
    /// Change, the ruler's and the lane's menus).
    Add,
    /// Type a new signature for the marker at this tick (0: the song's).
    Edit(u32),
    /// Delete the change at this tick.
    Delete(u32),
    /// The short bar starting at this tick: insert the missing time at its
    /// start (Live 6.5), on every track.
    CompleteShort(u32),
    /// The short bar starting at this tick: delete its time on every track.
    RemoveShort(u32),
}

/// Whether the lane shows: the song has a change, or a new one is being typed.
pub fn shown(s: &Signals) -> bool {
    s.arrangement.with_untracked(|a| !a.meter.changes().is_empty()) || typing_new(s)
}

fn typing_new(s: &Signals) -> bool {
    s.rename.with_untracked(|r| r.as_ref().is_some_and(|r| matches!(r.target, crate::edit::RenameTarget::NewMeterChange(_))))
}

/// The lane's height now (logical px): what the window's other bands
/// leave the tracks (`chrome_bands`).
pub fn height(s: &Signals) -> f32 {
    if shown(s) {
        LANE_H
    } else {
        0.0
    }
}

/// [`height`], tracked: for a layout that follows it.
pub fn height_tracked(s: &Signals) -> f32 {
    let changes = s.arrangement.with(|a| !a.meter.changes().is_empty());
    let typing = s.rename.with(|r| r.as_ref().is_some_and(|r| matches!(r.target, crate::edit::RenameTarget::NewMeterChange(_))));
    if changes || typing {
        LANE_H
    } else {
        0.0
    }
}

/// The markers the lane draws: the song's own at tick 0 and every change.
pub fn markers(m: &MeterMap) -> Vec<Change> {
    std::iter::once(Change { tick: 0, sig: m.song() }).chain(m.changes().iter().copied()).collect()
}

/// A marker's chip width (logical px) for its text.
fn chip_w(sig: Sig) -> f32 {
    let f = gfx::font(Face::Bold, CHIP_PX);
    (gfx::text_width(&f, &sig.text()) + 2.0 * CHIP_PAD).ceil()
}

/// The marker under lane-local logical `x`, if any: the later one wins
/// where two overlap (it is drawn on top).
pub fn marker_at(view: &Viewport, m: &MeterMap, x: f32) -> Option<Change> {
    markers(m).into_iter().rev().find(|c| {
        let mx = view.tick_to_x(c.tick as f64) as f32;
        x >= mx - GRAB_LEFT && x < mx + CHIP_X + chip_w(c.sig)
    })
}

/// The short bar under lane-local logical `x`, if any.
pub fn short_bar_at(view: &Viewport, m: &MeterMap, x: f32) -> Option<Bar> {
    let t = view.x_to_tick(x as f64).floor() as i64;
    m.short_bars().into_iter().find(|b| t >= b.start && t < b.end())
}

/// A length in beats, in words: "2", "1.5".
pub fn beats(ticks: u32, beat: u32) -> String {
    if ticks.is_multiple_of(beat) {
        format!("{}", ticks / beat)
    } else {
        let s = format!("{:.2}", ticks as f64 / beat as f64);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn beat_word(ticks: u32, beat: u32) -> &'static str {
    if ticks == beat {
        "beat"
    } else {
        "beats"
    }
}

/// What a short bar is, in plain words (d-2026-12-10-61): "Short bar: 2 of
/// 3 beats. The next meter starts before this bar is full."
pub fn short_words(b: &Bar) -> String {
    let beat = b.sig.beat_ticks();
    format!("Short bar: {} of {} beats. The next meter starts before this bar is full.", beats(b.len, beat), b.sig.num())
}

/// The two fixes' menu labels (spec §4).
pub fn complete_label(b: &Bar) -> String {
    let (missing, beat) = (b.sig.bar_ticks() - b.len, b.sig.beat_ticks());
    format!("Complete the Short Bar (adds {} {} at its start)", beats(missing, beat), beat_word(missing, beat))
}

pub fn remove_label(b: &Bar) -> String {
    let beat = b.sig.beat_ticks();
    format!("Remove the Short Bar's Time ({} {})", beats(b.len, beat), beat_word(b.len, beat))
}

/// The marker's hover line.
pub fn marker_help(m: &MeterMap, c: Change) -> String {
    let key = crate::shortcuts::label(crate::shortcuts::Action::Rename);
    if c.tick == 0 {
        format!("The song's time signature, {}: double-click or {key} to change it. It can't be moved or deleted.", c.sig.text())
    } else {
        let bar = m.bar_at(c.tick as i64).number;
        let alt = if crate::shortcuts::MACOS { "Cmd" } else { "Alt" };
        format!("Time signature {} from bar {bar}: drag or ←/→ to move it ({alt}: off the grid) · double-click or {key} to change it · Delete removes it", c.sig.text())
    }
}

/// The empty lane's hover line.
pub const LANE_HELP: &str = "Time signature markers: Create > Time Signature Change adds one at the insert marker · right-click a hatched (short) bar to fix it";

/// A marker drag: the change's tick at the press, the press x (lane-local
/// logical px), the map at the press (each move starts from it, so passing
/// over another marker never deletes it), and whether it has moved.
struct Drag {
    from: u32,
    x0: f32,
    map: MeterMap,
    moved: bool,
}

pub struct MeterLane {
    s: Signals,
    drag: Option<Drag>,
}

impl MeterLane {
    pub fn new(cx: &mut Context, s: Signals) -> Handle<'_, Self> {
        let h = Memo::new(move |_| Pixels(height_tracked(&s)));
        Self { s, drag: None }
            .build(cx, |_| {})
            .id("meter-lane")
            .height(h)
            .bind(s.arrangement, |mut h| h.needs_redraw())
            .bind(s.rename, |mut h| h.needs_redraw())
    }

    fn local_x(cx: &EventContext) -> f32 {
        (cx.mouse().cursor_x - cx.bounds().x) / cx.scale_factor()
    }

    fn on_drag(&mut self, cx: &mut EventContext) {
        let Some(d) = self.drag.as_mut() else { return };
        let x = Self::local_x(cx);
        if !d.moved && (x - d.x0).abs() < 3.0 {
            return;
        }
        d.moved = true;
        let bypass = crate::input::bypass_snap(cx.modifiers());
        let (from, x0) = (d.from, d.x0);
        let map = d.map.clone();
        self.s.arrangement.update(|a| {
            let t = from as f64 + a.view.px_to_ticks((x - x0) as f64);
            let t = a.grid_held(bypass).round(t.round() as i64);
            // Never onto the bar-1 marker or past the song's end: it stays
            // at the last place it could go.
            if t <= 0 || t > MAX_SONG_TICKS as i64 {
                return;
            }
            let mut m = map;
            if m.move_change(from, t as u32) {
                a.meter = m;
                a.marker_sel = Some(t as u32);
            }
        });
    }
}

impl View for MeterLane {
    fn element(&self) -> Option<&'static str> {
        Some("meter-lane")
    }

    fn event(&mut self, cx: &mut EventContext, event: &mut Event) {
        event.map(|we, meta| match we {
            WindowEvent::GeometryChanged(_) => BOUNDS.with(|b| b.set(Some(cx.bounds()))),
            WindowEvent::MouseDown(MouseButton::Left) => {
                let x = Self::local_x(cx);
                let hit = self.s.arrangement.with_untracked(|a| marker_at(&a.view, &a.meter, x));
                self.s.arrangement.update(|a| {
                    a.marker_sel = hit.map(|c| c.tick);
                    if hit.is_some() {
                        a.selection.clear();
                        a.track_sel.clear();
                    }
                });
                if hit.is_some() {
                    self.s.time_sel.set(None);
                }
                if let Some(c) = hit.filter(|c| c.tick > 0) {
                    let map = self.s.arrangement.with_untracked(|a| a.meter.clone());
                    self.drag = Some(Drag { from: c.tick, x0: x, map, moved: false });
                    // One drag is one undo step.
                    cx.emit(AppEvent::GestureBegin);
                }
                cx.capture();
                cx.focus();
                meta.consume();
            }
            WindowEvent::MouseDoubleClick(MouseButton::Left) => {
                let x = Self::local_x(cx);
                if let Some(c) = self.s.arrangement.with_untracked(|a| marker_at(&a.view, &a.meter, x)) {
                    cx.emit(AppEvent::OpenRename(crate::edit::RenameTarget::MeterChange(c.tick)));
                }
                meta.consume();
            }
            WindowEvent::MouseMove(_, _) if self.drag.is_some() => self.on_drag(cx),
            WindowEvent::MouseUp(MouseButton::Left) => {
                if self.drag.take().is_some() {
                    cx.emit(AppEvent::GestureEnd);
                }
                cx.release();
                meta.consume();
            }
            WindowEvent::MouseDown(MouseButton::Right) => {
                let x = Self::local_x(cx);
                let (marker, short) = self.s.arrangement.with_untracked(|a| (marker_at(&a.view, &a.meter, x), short_bar_at(&a.view, &a.meter, x)));
                if let Some(c) = marker {
                    self.s.arrangement.update(|a| {
                        a.marker_sel = Some(c.tick);
                        a.selection.clear();
                        a.track_sel.clear();
                    });
                }
                let s = cx.scale_factor();
                let site = crate::edit::MenuSite::MeterLane(marker.map(|c| c.tick), if marker.is_none() { short.map(|b| b.start.max(0) as u32) } else { None });
                cx.emit(AppEvent::ContextMenu(site, cx.mouse().cursor_x / s, cx.mouse().cursor_y / s));
                meta.consume();
            }
            WindowEvent::MouseScroll(..) | WindowEvent::MouseScrollPixels(..) => {
                let x = Self::local_x(cx);
                if let Some(d) = crate::input::Scroll::of(we, cx.scale_factor()) {
                    super::arrangement::wheel(cx, &self.s, x as f64, d, false);
                }
                meta.consume();
            }
            WindowEvent::MouseMove(_, _) => {
                let x = Self::local_x(cx);
                let (help, movable) = self.s.arrangement.with_untracked(|a| match marker_at(&a.view, &a.meter, x) {
                    Some(c) => (marker_help(&a.meter, c), c.tick > 0),
                    None => match short_bar_at(&a.view, &a.meter, x) {
                        Some(b) => (format!("{} Right-click it to complete it or remove its time.", short_words(&b)), false),
                        None => (LANE_HELP.to_string(), false),
                    },
                });
                cx.emit(WindowEvent::SetCursor(if movable { CursorIcon::EwResize } else { CursorIcon::Default }));
                cx.emit(AppEvent::HoverHelp(help));
            }
            WindowEvent::MouseLeave if self.drag.is_none() => {
                cx.emit(WindowEvent::SetCursor(CursorIcon::Default));
                cx.emit(AppEvent::HoverHelp(String::new()));
            }
            _ => {}
        });
    }

    fn draw(&self, cx: &mut DrawContext, canvas: &Canvas) {
        let b = cx.bounds();
        if b.h < 1.0 {
            return;
        }
        let s = cx.scale_factor();
        let rect: vg::Rect = b.into();
        canvas.save();
        canvas.clip_rect(rect, None, None);
        self.s.arrangement.with_untracked(|a| draw_lane(canvas, rect, s, &a.view, &a.meter, a.marker_sel));
        canvas.restore();
    }
}

/// The band, the short bars' hatch, the markers and the bottom hairline
/// (`rect`: device px).
pub fn draw_lane(canvas: &Canvas, rect: vg::Rect, s: f32, view: &Viewport, m: &MeterMap, sel: Option<u32>) {
    canvas.draw_rect(rect, &gfx::fill(LANE_BG));
    let hl = gfx::hairline(s);
    let x_of = |t: i64| (rect.left + view.tick_to_x(t as f64) as f32 * s).round();

    // Short bars: hatched, 2 px stripes at 45° (mockup 2).
    let stripe = gfx::stroke(HATCH, HATCH_W * s);
    for bar in m.short_bars() {
        let (x0, x1) = (x_of(bar.start), x_of(bar.end()));
        if x1 <= rect.left || x0 >= rect.right {
            continue;
        }
        let r = vg::Rect::from_ltrb(x0.max(rect.left), rect.top, x1.min(rect.right), rect.bottom - hl);
        canvas.save();
        canvas.clip_rect(r, None, None);
        let h = r.height();
        let step = HATCH_STEP * std::f32::consts::SQRT_2 * s;
        let mut x = x0 - h;
        while x < x1 + h {
            canvas.draw_line((x, r.bottom), (x + h, r.top), &stripe);
            x += step;
        }
        canvas.restore();
    }

    // Markers: a 2 px line the lane's height and a chip with the signature.
    let f = gfx::font(Face::Bold, CHIP_PX * s);
    for c in markers(m) {
        let x = x_of(c.tick as i64);
        let w = chip_w(c.sig) * s;
        if x + (CHIP_X * s) + w < rect.left || x > rect.right {
            continue;
        }
        let selected = sel == Some(c.tick);
        canvas.draw_rect(vg::Rect::from_ltrb(x, rect.top, x + LINE_W * s, rect.bottom - hl), &gfx::fill(MARK_LINE));
        let chip = vg::Rect::from_xywh(x + CHIP_X * s, (rect.top + CHIP_TOP * s).round(), w, (CHIP_H * s).round());
        canvas.draw_rrect(gfx::rrect(chip, CHIP_R * s), &gfx::fill(if selected { CHIP_SEL_BG } else { CHIP_BG }));
        let base = gfx::baseline_for_center(&f, chip.center_y()).round();
        gfx::draw_text(canvas, &c.sig.text(), (chip.left + CHIP_PAD * s).round(), base, &f, if selected { CHIP_SEL_TEXT } else { CHIP_TEXT });
    }

    canvas.draw_rect(vg::Rect::from_ltrb(rect.left, rect.bottom - hl, rect.right, rect.bottom), &gfx::fill(LANE_LINE));
}

/// The header column's cell beside the lane, labelled METER as PARTS is
/// above it (d-2026-12-10-61), so the track rows stay level with their
/// lanes while it shows.
pub struct MeterLaneHead {
    s: Signals,
}

/// The cell's label.
pub const METER_CELL: &str = "METER";

impl MeterLaneHead {
    pub fn new(cx: &mut Context, s: Signals) -> Handle<'_, Self> {
        let h = Memo::new(move |_| Pixels(height_tracked(&s)));
        Self { s }.build(cx, |_| {}).id("meter-lane-head").height(h)
    }
}

/// Which marker is selected after the map changes from `before` to `after`
/// by Undo or Redo (d-2026-12-10-61): the same marker by its place in the
/// list while the count is the same (a move undone), else the same tick if
/// it is still there.
pub fn keep_selection(before: &MeterMap, after: &MeterMap, sel: Option<u32>) -> Option<u32> {
    let t = sel?;
    let (b, a) = (markers(before), markers(after));
    match b.iter().position(|c| c.tick == t) {
        Some(i) if a.len() == b.len() => Some(a[i].tick),
        _ => a.iter().any(|c| c.tick == t).then_some(t),
    }
}

impl View for MeterLaneHead {
    fn element(&self) -> Option<&'static str> {
        Some("meter-lane-head")
    }

    fn draw(&self, cx: &mut DrawContext, canvas: &Canvas) {
        let b = cx.bounds();
        if b.h < 1.0 {
            return;
        }
        let rect: vg::Rect = b.into();
        let s = cx.scale_factor();
        let hl = gfx::hairline(s);
        canvas.draw_rect(rect, &gfx::fill(LANE_BG));
        canvas.draw_rect(vg::Rect::from_ltrb(rect.left, rect.bottom - hl, rect.right, rect.bottom), &gfx::fill(LANE_LINE));
        // As PARTS: SemiBold 11, tracked 8 %, the cells' left inset.
        let f = gfx::font(Face::SemiBold, 11.0 * s);
        let off = self.s.header.get_untracked().row_off();
        let base = gfx::baseline_for_center(&f, rect.center_y()).round();
        let x = (rect.left + (super::arrangement::CELL_LABEL_X - off) * s).round();
        gfx::draw_text_tracked(canvas, METER_CELL, x, base, &f, 0.08 * 11.0 * s, crate::theme::tokens::TEXT_LO);
    }
}

#[cfg(test)]
#[path = "meter_lane_tests.rs"]
mod tests;
