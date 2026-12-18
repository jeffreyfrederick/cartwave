//! NM1 (the owner's decision d-2026-12-13-9): a note the NES drops or can't
//! play as written keeps its color and gets an amber line 3 px thick at
//! 100 % (scaled with the interface) with a thin dark edge, clearly seen on
//! every clip color; a small ⚠ at its left end only while it fits whole
//! inside the note, so it disappears before it would be clipped.
//!   cargo test -p ui --lib nm1_tests -- --nocapture

use super::*;
use crate::theme::palette;

const W: f32 = 640.0;
const H: f32 = 360.0;
const WARN: Rgba = super::super::chrome::WARN_INK;

/// Note 1 (E4, a beat from beat 1, `len` ticks) drawn marked in `color` at
/// scale `s` and zoom `ppt` (px a tick), row height `row_h`. The pixels,
/// their width and the note's rect (device px).
fn paint(s: f32, color: Rgba, ppt: f64, row_h: f32, len: u32) -> (Vec<u8>, i32, vg::Rect) {
    let mut a = crate::state::Arrangement::empty();
    let id = a.add_clip(0, 0, 4 * TICKS_PER_BAR);
    let clip = a.clip_mut(id).unwrap();
    clip.notes = vec![Note { id: 1, start: PPQ, len, pitch: 64, volume: None, fx: Default::default() }];
    clip.next_note_id = 2;
    let clip = a.clip(id).unwrap();
    let kind = RowKind::for_lane(0);
    let p = PianoState { top: (kind.row_of(64) as f32 - 8.0).max(0.0), px_per_tick: ppt, row_h, lane_volume: 15, ..Default::default() };
    let m = Map::new(&p, Geo::new(W, H, Chan(0)), kind, note_rows(clip, kind), clip.len_ticks);
    let r = note_rect(s, &m, clip, &clip.notes[0]).expect("the note is shown");
    let (w, h) = ((W * s) as i32, (H * s) as i32);
    let mut surface = vg::surfaces::raster_n32_premul((w, h)).unwrap();
    let c = surface.canvas();
    c.clear(vg::Color::from_rgb(14, 14, 14));
    draw_notes(c, s, &m, (clip, None), color, &p, &[1], &|_| true);
    // NM1_PNG_DIR=<dir>: keep the drawing (the report's close-ups).
    if let Ok(dir) = std::env::var("NM1_PNG_DIR") {
        let png = surface.image_snapshot().encode(None, vg::EncodedImageFormat::PNG, None).unwrap();
        let name = format!("mark-{:06X}-s{s}-ppt{:.4}-row{row_h}.png", crate::state::rgb_hex(color), ppt);
        std::fs::write(std::path::Path::new(&dir).join(name), png.as_bytes()).unwrap();
    }
    let c = surface.canvas();
    let info = vg::ImageInfo::new((w, h), vg::ColorType::RGBA8888, vg::AlphaType::Premul, None);
    let mut px = vec![0u8; (w * h * 4) as usize];
    assert!(c.read_pixels(&info, &mut px, (w * 4) as usize, (0, 0)));
    drop(surface);
    (px, w, r)
}

fn at(px: &[u8], w: i32, x: i32, y: i32) -> Rgba {
    let i = ((y * w + x) * 4) as usize;
    Rgba::new(px[i] as f32 / 255.0, px[i + 1] as f32 / 255.0, px[i + 2] as f32 / 255.0, 1.0)
}

fn near(a: Rgba, b: Rgba) -> bool {
    (a.r - b.r).abs() < 0.04 && (a.g - b.g).abs() < 0.04 && (a.b - b.b).abs() < 0.04
}

/// The rows (device px) of column `x` inside the note that are `c`.
fn rows_of(px: &[u8], w: i32, r: vg::Rect, x: i32, c: Rgba) -> Vec<i32> {
    (r.top as i32..r.bottom as i32).filter(|&y| near(at(px, w, x, y), c)).collect()
}

/// The line: 3 px of amber along the note's bottom at 100 %, scaled with
/// the interface (150 %: 5 px, 200 %: 6 px), with a dark edge over it.
#[test]
fn the_line_is_3_px_at_100_percent_with_a_dark_edge_and_scales() {
    let ppt = PianoState::DEFAULT_PX_PER_BAR / TICKS_PER_BAR as f64;
    for (s, want) in [(1.0, 3), (1.5, 5), (2.0, 6)] {
        let (px, w, r) = paint(s, Rgba::hex(0x4FA8E0), ppt, 12.0, PPQ);
        // A column right of the ⚠.
        let x = (r.right - 4.0 * s) as i32;
        let amber = rows_of(&px, w, r, x, WARN);
        println!("scale {s}: amber rows {amber:?}, note {r:?}");
        assert_eq!(amber.len(), want, "scale {s}: the line's thickness");
        assert_eq!(*amber.last().unwrap(), r.bottom as i32 - 1, "along the note's bottom edge");
        let edge = amber[0] - 1;
        assert!(near(at(&px, w, x, edge), MARK_EDGE), "scale {s}: the dark edge sits on the line");
    }
}

/// The note keeps its color: above the line and its edge, the marked note's
/// body is the unmarked note's (one color per clip, as in Live).
#[test]
fn a_marked_note_keeps_its_color() {
    let ppt = PianoState::DEFAULT_PX_PER_BAR / TICKS_PER_BAR as f64;
    let (px, w, r) = paint(1.0, Rgba::hex(0xC9D24A), ppt, 24.0, PPQ);
    let x = (r.right - 4.0) as i32;
    let mid = ((r.top + r.bottom) * 0.5 - 4.0) as i32;
    let body = at(&px, w, x, mid);
    let want = volume_shade(Rgba::hex(0xC9D24A), 15);
    assert!(delta(body, want) < 0.12, "the body is the clip's color: {body:?} vs {want:?}");
}

fn delta(a: Rgba, b: Rgba) -> f32 {
    (a.r - b.r).abs().max((a.g - b.g).abs()).max((a.b - b.b).abs())
}

/// Every clip color (the 70 of the palette and the 12 older ones), at
/// every volume (the note's saturation): the amber line or its dark edge
/// stands out from the note by 3:1 at least (WCAG's figure for a part of an
/// interface), and the amber stands out from its edge. Prints the figures.
#[test]
fn the_line_is_clearly_seen_on_every_clip_color() {
    let mut worst = (f32::MAX, 0u32, 0u8);
    let named = [(0xC9D24A, "yellow-green (Melody's)"), (0x4FA8E0, "blue (Drums')")];
    let colors: Vec<u32> = palette::BASE.iter().flatten().copied().chain(palette::LEGACY).collect();
    println!("color  amber:note  edge:note  best (full volume; worst volume)");
    for hex in colors {
        let c = Rgba::hex(hex);
        let mut lowest = f32::MAX;
        let mut full = (0.0, 0.0);
        for v in 0..=crate::notes::MAX_VOLUME {
            let body = volume_shade(c, v);
            // The line sits at the note's foot: the gradient's darker end,
            // and its lighter end for the worst case.
            for b in [body.lighten(0.08), body.darken(0.12)] {
                let (a, e) = (palette::contrast(WARN, b), palette::contrast(MARK_EDGE, b));
                lowest = lowest.min(a.max(e));
                if v == crate::notes::MAX_VOLUME && full == (0.0, 0.0) {
                    full = (a, e);
                }
            }
        }
        let name = named.iter().find(|n| n.0 == hex).map_or("", |n| n.1);
        println!("#{hex:06X}  {:.2}:1  {:.2}:1  {:.2}:1 (worst {lowest:.2}:1) {name}", full.0, full.1, full.0.max(full.1));
        if lowest < worst.0 {
            worst = (lowest, hex, 0);
        }
        assert!(lowest >= 3.0, "#{hex:06X}: the line or its edge at {lowest:.2}:1");
    }
    let edge = palette::contrast(WARN, MARK_EDGE);
    println!("worst over every color and volume: {:.2}:1 (#{:06X}); amber on its edge {edge:.2}:1", worst.0, worst.1);
    assert!(edge >= 3.0);
}

/// The ⚠ at the note's left end, only while it fits whole inside the note:
/// narrowing the zoom, it shows while the note is wide enough and is never
/// drawn past the note's edges; then it disappears, the line stays.
#[test]
fn the_warning_shows_only_while_it_fits_whole_inside_the_note() {
    for s in [1.0f32, 1.5] {
        let mut shown = Vec::new();
        // From wide to narrow: a beat's note at 48 to 4 px a beat.
        for px_beat in (4..=48).rev().step_by(2) {
            let ppt = px_beat as f64 / PPQ as f64;
            let (px, w, r) = paint(s, Rgba::hex(0x4FA8E0), ppt, 12.0, PPQ);
            let view = vg::Rect::from_ltrb(0.0, 0.0, W * s, H * s);
            let warn = mark_warn_at(s, r, view);
            // The glyph's pixels above the line and its edge: its amber, its
            // dark outline and "!" inside the note (the body there is plain
            // blue); any amber outside the note.
            let line_top = r.bottom - (MARK_PX * s).round();
            let mut inside = 0;
            let mut outside = 0;
            for y in 0..(H * s) as i32 {
                for x in 0..w {
                    let (fx, fy) = (x as f32, y as f32);
                    let c = at(&px, w, x, y);
                    let inn = fx >= r.left && fx < r.right && fy >= r.top && fy < r.bottom;
                    if inn && fx > r.left + s && fx < r.right - 2.0 * s && fy > r.top + s && fy < line_top - s.round().max(1.0) && (near(c, WARN) || near(c, MARK_EDGE)) {
                        inside += 1;
                    } else if !inn && near(c, WARN) {
                        outside += 1;
                    }
                }
            }
            assert_eq!(outside, 0, "scale {s}, {px_beat} px a beat: nothing of the ⚠ outside the note");
            match warn {
                Some(_) => assert!(inside >= 5, "scale {s}, {px_beat} px a beat: the ⚠ is drawn ({inside} px)"),
                None => assert_eq!(inside, 0, "scale {s}, {px_beat} px a beat: no ⚠ when it doesn't fit"),
            }
            shown.push((px_beat, r.width() / s, warn.is_some()));
        }
        let last = shown.iter().filter(|x| x.2).map(|x| x.0).min();
        let gone = shown.iter().filter(|x| !x.2).map(|x| x.0).max();
        println!("scale {s}: the ⚠ shows down to {last:?} px a beat, gone from {gone:?} ({shown:?})");
        assert!(last.is_some() && gone.is_some(), "it shows when wide and disappears when narrow");
        // Shown exactly while the note is at least the glyph and its margins wide.
        for (_, nw, on) in &shown {
            assert_eq!(*on, *nw >= super::super::chrome::WARN_W + 2.0 * MARK_WARN_PAD, "note {nw} px wide");
        }
    }
}

/// Short rows (8 px: the note 6 px tall) have no room for the ⚠; the
/// default 12 px row (10 px tall) has. A note scrolled past the grid's
/// left edge loses its ⚠ before it would be cut.
#[test]
fn the_warning_needs_the_notes_height_and_the_view() {
    let r = |l: f32, t: f32, w: f32, h: f32| vg::Rect::from_xywh(l, t, w, h);
    let view = r(0.0, 0.0, 600.0, 400.0);
    assert!(mark_warn_at(1.0, r(100.0, 100.0, 40.0, 10.0), view).is_some(), "12 px row");
    assert!(mark_warn_at(1.0, r(100.0, 100.0, 40.0, 6.0), view).is_none(), "8 px row");
    assert!(mark_warn_at(1.0, r(100.0, 100.0, 12.0, 10.0), view).is_none(), "12 px wide: too narrow");
    assert!(mark_warn_at(1.0, r(100.0, 100.0, 13.0, 10.0), view).is_some(), "13 px wide: fits");
    assert!(mark_warn_at(1.0, r(-3.0, 100.0, 40.0, 10.0), view).is_none(), "its left end past the view");
    assert!(mark_warn_at(1.0, r(100.0, 395.0, 40.0, 10.0), view).is_none(), "below the view");
}

/// The notes take the clip's own color when it has one, else its track's
/// (the arrangement draws the clip the same way; Live 10.8.1).
#[test]
fn the_notes_take_the_clips_color() {
    let mut a = crate::state::Arrangement::empty();
    let id = a.add_clip(0, 0, TICKS_PER_BAR);
    let track = a.lanes[0].color;
    assert_eq!(note_color(&a, a.clip(id).unwrap()), track);
    a.clip_mut(id).unwrap().color = Some(Rgba::hex(0xD9579A));
    assert_eq!(note_color(&a, a.clip(id).unwrap()), Rgba::hex(0xD9579A));
}

/// The line and its edge never cover more than half the note: the default
/// 12 px rows keep the full 3 px (5 px at 150 %); the shortest rows (8 px:
/// notes 6 px tall, 9 px at 150 %) get a thinner line so the note keeps its
/// color.
#[test]
fn the_line_and_its_edge_cover_at_most_half_the_note() {
    for (s, row, want) in [(1.0f32, 12.0f32, 3.0), (1.5, 12.0, 5.0), (2.0, 12.0, 6.0), (1.0, 8.0, 2.0), (1.5, 8.0, 2.0), (1.0, 32.0, 3.0)] {
        let note_h = ((row - 2.0) * s).round();
        let h = mark_px(s, note_h);
        let edge = s.round().max(1.0);
        println!("scale {s}, row {row} px: note {note_h} px, line {h} px + edge {edge} px");
        assert_eq!(h, want, "scale {s}, row {row}");
        assert!(h + edge <= note_h * 0.5 + 0.01, "scale {s}, row {row}: {h} + {edge} over half of {note_h}");
    }
}
