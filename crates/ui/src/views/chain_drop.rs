//! The device chain's drop marker (DV1, the owner's note 5): where a device
//! dragged from the browser, or a card moved by its title bar, lands.
//!
//! What Live does (Live 12 manual 23.2): a device dragged into the Device
//! View goes where it is dropped; MIDI effects go before the instrument,
//! audio effects after it. The manual says nothing about how the place is
//! shown. Ours: a light bar, as tall as the devices, with a cap at each end
//! and a dark edge on both sides, so it reads against a dark gap, a light
//! card edge and the panel alike; drawn over everything in the chain (the
//! instrument too, which is a child view drawn after the chain's cards).
//! Before the first device it sits in the panel's gap left of the chain.
//! Where a drop can't land (a MIDI effect over Main's chain), a refusal:
//! a no-entry sign at the pointer, and Main's empty-chain box stays unlit
//! (the drag's own label says why: "Main takes audio effects only").

use std::cell::Cell;

use vizia::prelude::*;
use vizia::vg;

use super::{Row, GAP};
use crate::views::gfx;
use crate::theme::tokens::*;

/// The bar's width (logical px): one grid step.
pub const BAR_W: f32 = SP_1;
/// The dark edge on each side of the bar.
pub const EDGE_W: f32 = 2.0;
/// The caps at the bar's ends: as wide as the gap, one grid step tall.
pub const CAP_W: f32 = GAP;
pub const CAP_H: f32 = SP_1;
/// Half the marker's footprint with its edges: a marker centered this far
/// inside a view's edge is drawn whole.
pub const HALF: f32 = BAR_W * 0.5 + EDGE_W;
/// The dark edge's color, and the bar's.
pub const EDGE: Rgba = Rgba::hex(0x050505);
pub const BAR: Rgba = NEUTRAL_HI;
/// How far the overlay's box reaches left of the chain view: the panel's
/// gap, where the marker before the first device goes. The overlay is
/// repainted only within its box (and the chain view's, which takes in its
/// children's), so the marker must lie inside it.
pub const LEAD: f32 = GAP;
/// The refusal's sign color (the record red: a stop, as a no-entry sign).
pub const REFUSE: Rgba = RECORD;
/// The refusal's sign: its radius and stroke (logical px).
pub const SIGN_R: f32 = 12.0;
const SIGN_STROKE: f32 = 3.0;

/// What the marker shows, placed in the chain view (logical px from the
/// view's left edge).
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    /// The bar, centered at this x.
    Line(f32),
    /// A drop that can't land: the sign at this x.
    Refuse(f32),
}

/// The row x of the gap a device lands in, at place `at` of its list
/// (`skip`: a card being moved, not counted). As `Row::gap_x`, except that
/// before the row's first card the place is the gap left of the row (row
/// x = -GAP / 2), not the card's own edge.
pub fn mark_x(row: &Row, midi: bool, at: usize, skip: Option<u32>) -> f32 {
    let list: Vec<_> = (if midi { &row.midi } else { &row.audio }).iter().filter(|s| Some(s.id) != skip).collect();
    if let Some(s) = list.get(at) {
        return s.x - GAP * 0.5;
    }
    match (list.last(), midi, row.inst) {
        (Some(s), _, _) => s.x + s.w + GAP * 0.5,
        (None, false, Some((x, w))) => x + w + GAP * 0.5,
        _ => -GAP * 0.5,
    }
}

/// The marker's x in the view: the row x less the scroll, kept where the
/// view shows it whole. `clip`: the view clips its content (the row is
/// wider than the view, or scrolled), so nothing left of its edge shows;
/// else the gap left of the view (the panel's 12 px gap) shows too.
pub fn view_x(row_x: f32, scroll: f32, view_w: f32, clip: bool) -> f32 {
    let lo = if clip { HALF } else { -GAP * 0.5 };
    let hi = (view_w - HALF).max(lo);
    (row_x - scroll).clamp(lo, hi)
}

thread_local! {
    /// The marker the chain view drew last (its serial, the mark), for
    /// the overlay drawn over its children.
    static MARK: Cell<Option<(u64, Mark)>> = const { Cell::new(None) };
}

pub fn set(view: u64, mark: Option<Mark>) {
    MARK.with(|m| m.set(mark.map(|k| (view, k))));
}

/// Clears the marker if `view` drew it (the view goes).
pub fn clear(view: u64) {
    MARK.with(|m| {
        let v = m.take();
        if v.as_ref().is_some_and(|(id, _)| *id != view) {
            m.set(v);
        }
    });
}

fn get(view: u64) -> Option<Mark> {
    MARK.with(|m| {
        let v = m.take();
        m.set(v.clone());
        v.filter(|(id, _)| *id == view).map(|(_, k)| k)
    })
}

/// The overlay: the chain view's last child, so it draws over the cards,
/// the instrument and the scroll bar. It takes no events.
pub struct DropMark {
    view: u64,
}

impl DropMark {
    pub fn new(cx: &mut Context, view: u64) -> Handle<'_, Self> {
        Self { view }.build(cx, |_| {}).hoverable(false)
    }
}

impl View for DropMark {
    fn element(&self) -> Option<&'static str> {
        Some("device-chain-drop")
    }

    fn draw(&self, cx: &mut DrawContext, canvas: &Canvas) {
        let Some(mark) = get(self.view) else { return };
        let mut b = cx.bounds();
        let s = cx.scale_factor();
        // Marks are in the chain view's x: its left edge is LEAD in.
        b.x += LEAD * s;
        b.w -= LEAD * s;
        match mark {
            Mark::Line(x) => draw_line(canvas, b.x + x * s, b.y, super::CHAIN_H * s, s),
            Mark::Refuse(x) => draw_refusal(canvas, b.x + x * s, b.y + super::CHAIN_H * s * 0.5, s),
        }
    }
}

/// The bar centered at `xc` (physical px), from `top`, `h` tall.
pub fn draw_line(c: &Canvas, xc: f32, top: f32, h: f32, s: f32) {
    let px = |v: f32| (v * s).round();
    let left = (xc - px(BAR_W * 0.5)).round();
    let edge = px(EDGE_W);
    let bw = px(BAR_W);
    c.draw_rect(vg::Rect::from_xywh(left - edge, top, bw + 2.0 * edge, h), &gfx::fill(EDGE));
    c.draw_rect(vg::Rect::from_xywh(left, top, bw, h), &gfx::fill(BAR));
    let cw = px(CAP_W);
    let cl = (left + bw * 0.5 - cw * 0.5).round();
    let ch = px(CAP_H);
    c.draw_rect(vg::Rect::from_xywh(cl, top, cw, ch), &gfx::fill(BAR));
    c.draw_rect(vg::Rect::from_xywh(cl, top + h - ch, cw, ch), &gfx::fill(BAR));
}

/// The refusal at (`xc`, `yc`) (physical px): a no-entry sign on a dark
/// disc.
fn draw_refusal(c: &Canvas, xc: f32, yc: f32, s: f32) {
    let r = SIGN_R * s;
    c.draw_circle((xc, yc), r + EDGE_W * s, &gfx::fill(EDGE));
    let ring = gfx::stroke(REFUSE, SIGN_STROKE * s);
    c.draw_circle((xc, yc), r - SIGN_STROKE * 0.5 * s, &ring);
    let d = (r - SIGN_STROKE * 0.5 * s) * std::f32::consts::FRAC_1_SQRT_2;
    c.draw_line((xc - d, yc - d), (xc + d, yc + d), &ring);
}
