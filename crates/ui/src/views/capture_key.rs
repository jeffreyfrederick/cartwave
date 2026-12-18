//! CM1: the Capture key (the reference manual §3.1: the control bar's
//! "Automation and Capture MIDI" section, after Re-Enable Automation;
//! §19.10). It is a `TopKeyView`, the top half of the automation group's
//! last column, over Lock Envelopes: the bar never gets wider (the ceiling
//! of 1280 px, `barfit::MIN_W_CEILING`). Lit lime while there is something to
//! capture; off (`CAPTURE_OFF`, no hover) while there is nothing, and a click
//! then does nothing.

use vizia::vg;

use super::gfx;
use crate::theme::tokens::*;

/// A clip holding two notes: what was just played, kept as a clip (A2,
/// the owner's pick "B, two bars"; ours), in a 14 × 14 box.
pub fn draw(c: &vg::Canvas, o: (f32, f32), s: f32, ink: Rgba, glow: Option<vg::Paint>) {
    let round = |mut p: vg::Paint, w: f32| {
        p.set_style(vg::PaintStyle::Stroke);
        p.set_stroke_width(w * s);
        p.set_stroke_cap(vg::PaintCap::Round);
        p.set_stroke_join(vg::PaintJoin::Round);
        p
    };
    for (d, w) in STROKES {
        let path = gfx::svg_path(d, o, s);
        if let Some(g) = &glow {
            c.draw_path(&path, &round(g.clone(), w));
        }
        c.draw_path(&path, &round(gfx::fill(ink), w));
    }
}

/// The clip's outline, then its two notes (low left, high right).
const STROKES: [(&str, f32); 3] = [
    ("M2.5 2H11.5A1.5 1.5 0 0 1 13 3.5V10.5A1.5 1.5 0 0 1 11.5 12H2.5A1.5 1.5 0 0 1 1 10.5V3.5A1.5 1.5 0 0 1 2.5 2Z", 1.4),
    ("M4 8.6H6.6", 1.8),
    ("M7.4 5.4H10", 1.8),
];

/// The key's look (A2): ready lights it lime with a glow, as a switched-on
/// key; with nothing to capture it is clearly off in `CAPTURE_OFF` and does
/// not answer hover. `Some(color)`: lit in that color; `None`: drawn in
/// `CAPTURE_OFF`.
pub fn lit(ready: bool) -> Option<Rgba> {
    ready.then_some(ACCENT)
}
