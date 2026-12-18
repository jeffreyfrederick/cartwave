//! OS1b (the owner's correction to song note 1: the volume lane as Live
//! shows it). Live highlights the velocity marker of the note under the
//! pointer; we wash the note and its bar white and show its value under the
//! lane's label. A selected note's bar is obvious at a glance: lit whitish
//! inside the white outline. At 100 % and 150 %.

use super::*;

const W: f32 = 640.0;
const H: f32 = 360.0;

/// Notes 1 and 2 (volume 12, own and the track's), a beat apart from beat 2;
/// `sel` selected, `hot` under the pointer. Pixels at scale `s`, the width,
/// the map and the clip's arrangement.
fn paint(s: f32, sel: &[u32], hot: Option<u32>) -> (Vec<u8>, i32, Map, crate::state::Arrangement, u32) {
    let mut a = crate::state::Arrangement::empty();
    let id = a.add_clip(0, 0, TICKS_PER_BAR);
    let clip = a.clip_mut(id).unwrap();
    let note = |id, start, volume| Note { id, start, len: PPQ / 2, pitch: 64, volume, fx: Default::default() };
    clip.notes = vec![note(1, PPQ, Some(12)), note(2, 2 * PPQ, None)];
    clip.next_note_id = 3;
    let clip = a.clip(id).unwrap();
    let kind = RowKind::for_lane(0);
    let p = PianoState { top: (kind.row_of(64) as f32 - 8.0).max(0.0), sel: sel.to_vec(), lane_volume: 12, ..Default::default() };
    let m = Map::new(&p, Geo::new(W, H, Chan(0)), kind, note_rows(clip, kind), clip.len_ticks);
    let (w, h) = ((W * s) as i32, (H * s) as i32);
    let mut surface = vg::surfaces::raster_n32_premul((w, h)).unwrap();
    let c = surface.canvas();
    c.clear(vg::Color::from_rgb(14, 14, 14));
    draw_notes(c, s, &m, (clip, None), Rgba::hex(0x4FB8C9), &p, &[], &|_| true);
    if let Some(id) = hot {
        draw_hot(c, s, &m, clip, id, 12);
    }
    let info = vg::ImageInfo::new((w, h), vg::ColorType::RGBA8888, vg::AlphaType::Premul, None);
    let mut px = vec![0u8; (w * h * 4) as usize];
    assert!(c.read_pixels(&info, &mut px, (w * 4) as usize, (0, 0)));
    drop(surface);
    (px, w, m, a, id)
}

/// Mean brightness (0..255) in rect `r`, shrunk by `inset` device px.
fn mean(px: &[u8], w: i32, r: vg::Rect, inset: f32) -> f32 {
    let (mut sum, mut n) = (0.0f32, 0.0f32);
    for y in (r.top + inset) as i32..(r.bottom - inset) as i32 {
        for x in (r.left + inset) as i32..(r.right - inset) as i32 {
            let i = ((y * w + x) * 4) as usize;
            sum += (px[i] as f32 + px[i + 1] as f32 + px[i + 2] as f32) / 3.0;
            n += 1.0;
        }
    }
    sum / n.max(1.0)
}

fn rects(s: f32, m: &Map, a: &crate::state::Arrangement, cid: u32, id: u32) -> (vg::Rect, vg::Rect) {
    let c = a.clip(cid).unwrap();
    let n = c.notes.iter().find(|n| n.id == id).unwrap();
    (note_rect(s, m, c, n).unwrap(), bar_rect(s, m, c, n, 12).unwrap())
}

/// Whether device pixel (x, y) lies in `r`.
fn inside(r: &vg::Rect, x: i32, y: i32) -> bool {
    let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
    cx >= r.left && cx < r.right && cy >= r.top && cy < r.bottom
}

/// Pixels that differ, as (x, y) device px.
fn diff(a: &[u8], b: &[u8], w: i32) -> Vec<(i32, i32)> {
    a.chunks(4).zip(b.chunks(4)).enumerate().filter(|(_, (p, q))| p != q).map(|(i, _)| (i as i32 % w, i as i32 / w)).collect()
}

#[test]
fn a_selected_bar_is_much_brighter_than_an_unselected_one() {
    for s in [1.0, 1.5] {
        let (px, w, m, a, cid) = paint(s, &[2], None);
        let (_, b1) = rects(s, &m, &a, cid, 1);
        let (_, b2) = rects(s, &m, &a, cid, 2);
        let (plain, sel) = (mean(&px, w, b1, 2.0 * s), mean(&px, w, b2, 2.0 * s));
        assert!(sel - plain >= 50.0, "at {s}: selected {sel} vs {plain}: not obvious");
    }
}

#[test]
fn the_note_under_the_pointer_and_its_bar_light_up_and_nothing_else_changes() {
    for s in [1.0, 1.5] {
        let (base, w, m, a, cid) = paint(s, &[], None);
        let (hot, _, _, _, _) = paint(s, &[], Some(2));
        let (nr, br) = rects(s, &m, &a, cid, 2);
        assert!(mean(&hot, w, nr, 2.0 * s) - mean(&base, w, nr, 2.0 * s) >= 20.0, "at {s}: the note lights up");
        assert!(mean(&hot, w, br, 2.0 * s) - mean(&base, w, br, 2.0 * s) >= 20.0, "at {s}: its bar lights up");
        // Outside the note, the bar and the value under the label, nothing moves.
        let (v0, v1) = m.geo.vol.unwrap();
        let label = vg::Rect::from_ltrb(0.0, v0 * s, m.geo.grid_x0 * s, v1 * s);
        let stray: Vec<_> = diff(&base, &hot, w)
            .into_iter()
            // (1 px around each: the wash's anti-aliased edge.)
            .filter(|&(x, y)| ![nr, br, label].iter().any(|r| inside(&r.with_outset((1.0, 1.0)), x, y)))
            .collect();
        assert!(stray.is_empty(), "at {s}: {} px changed elsewhere, first {:?}", stray.len(), stray.first());
        // The value is drawn under the label, whole, inside the lane.
        let ink: Vec<_> = diff(&base, &hot, w).into_iter().filter(|&(x, y)| inside(&label, x, y)).collect();
        assert!(!ink.is_empty(), "at {s}: the value shows");
        let (top, bottom) = (ink.iter().map(|p| p.1).min().unwrap(), ink.iter().map(|p| p.1).max().unwrap());
        let mid = ((v0 + v1) * 0.5 * s) as i32;
        assert!(top >= mid - (2.0 * s) as i32 && bottom < (v1 * s) as i32 - 1, "at {s}: value rows {top}..{bottom}, lane mid {mid}");
        // The other note doesn't change.
        let (n1, b1) = rects(s, &m, &a, cid, 1);
        assert_eq!(mean(&hot, w, n1, 0.0), mean(&base, w, n1, 0.0));
        assert_eq!(mean(&hot, w, b1, 0.0), mean(&base, w, b1, 0.0));
    }
}

#[test]
fn selected_and_hovered_each_show_and_together_differ_from_both() {
    for s in [1.0, 1.5] {
        let (sel, w, m, a, cid) = paint(s, &[2], None);
        let (hot, _, _, _, _) = paint(s, &[], Some(2));
        let (both, _, _, _, _) = paint(s, &[2], Some(2));
        let (_, br) = rects(s, &m, &a, cid, 2);
        let (ms, mh, mb) = (mean(&sel, w, br, 2.0 * s), mean(&hot, w, br, 2.0 * s), mean(&both, w, br, 2.0 * s));
        assert!(mb > ms + 5.0 && mb > mh + 5.0, "at {s}: selected {ms}, hovered {mh}, both {mb}");
    }
}
