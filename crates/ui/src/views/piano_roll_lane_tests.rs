//! OS1 (the owner's song note 1): the volume lane draws each bar one way,
//! the way its note is drawn. A bar is as bright as its note whether the
//! note has its own volume or follows the track's (that is said on hover),
//! and a selected note's bar has the note's selected look: the same white
//! outline all round, never a cap. At 100 % and 150 %.

use super::*;

const W: f32 = 640.0;
const H: f32 = 360.0;
const COLOR: u32 = 0x4FB8C9;

/// Note 1 has its own volume 12, note 2 follows the track's (also 12), a
/// beat apart on the same pitch (from beat 2: the label is left of beat 1); `sel` selected. The pixels at scale `s`
/// and the map (logical px).
fn paint(s: f32, sel: &[u32]) -> (Vec<u8>, i32, Map) {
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
    draw_notes(c, s, &m, (clip, None), Rgba::hex(COLOR), &p, &[], &|_| true);
    let info = vg::ImageInfo::new((w, h), vg::ColorType::RGBA8888, vg::AlphaType::Premul, None);
    let mut px = vec![0u8; (w * h * 4) as usize];
    assert!(c.read_pixels(&info, &mut px, (w * 4) as usize, (0, 0)));
    (px, w, m)
}

/// The volume lane's pixels (device px) in columns `x0..x1`, row by row.
fn lane(px: &[u8], w: i32, s: f32, m: &Map, x0: i32, x1: i32) -> Vec<[u8; 4]> {
    let (v0, v1) = m.geo.vol.unwrap();
    let mut out = Vec::new();
    for y in (v0 * s) as i32..(v1 * s) as i32 {
        for x in x0..x1 {
            let i = ((y * w + x) * 4) as usize;
            out.push([px[i], px[i + 1], px[i + 2], px[i + 3]]);
        }
    }
    out
}

/// The columns (device px) around note `n`'s bar: from its start to 12 px
/// past it, so a glow or cap is inside.
fn cols(m: &Map, s: f32, start: u32) -> (i32, i32) {
    let x = (m.x_of(start as f64) * s).round() as i32;
    (x - (12.0 * s) as i32, x + (20.0 * s) as i32)
}

fn white(p: &[u8; 4]) -> bool {
    p[0] > 215 && p[1] > 215 && p[2] > 215
}

#[test]
fn a_bar_looks_the_same_whether_its_note_has_its_own_volume_or_the_tracks() {
    for s in [1.0, 1.5] {
        let (px, w, m) = paint(s, &[]);
        let (a0, a1) = cols(&m, s, PPQ);
        let (b0, b1) = cols(&m, s, 2 * PPQ);
        let own = lane(&px, w, s, &m, a0, a1);
        let follows = lane(&px, w, s, &m, b0, b1);
        let differ = own.iter().zip(&follows).filter(|(a, b)| a != b).count();
        assert_eq!(differ, 0, "at {s}: one look for both bars ({differ} px differ)");
        assert!(!own.iter().any(white), "at {s}: no white on an unselected bar");
    }
}

#[test]
fn a_selected_bar_has_the_notes_white_outline_all_round_and_nothing_else_changes() {
    for s in [1.0, 1.5] {
        let (plain, w, m) = paint(s, &[]);
        let (sel, _, _) = paint(s, &[2]);
        let (b0, b1) = cols(&m, s, 2 * PPQ);
        let bar = lane(&sel, w, s, &m, b0, b1);
        let bw = (b1 - b0) as usize;
        let rows: Vec<&[[u8; 4]]> = bar.chunks(bw).collect();
        let lit: Vec<(usize, usize)> = rows.iter().enumerate().flat_map(|(y, r)| r.iter().enumerate().filter(|(_, p)| white(p)).map(move |(x, _)| (x, y))).collect();
        assert!(!lit.is_empty(), "at {s}: the selected bar has a white outline");
        let (xl, xr) = (lit.iter().map(|p| p.0).min().unwrap(), lit.iter().map(|p| p.0).max().unwrap());
        let (yt, yb) = (lit.iter().map(|p| p.1).min().unwrap(), lit.iter().map(|p| p.1).max().unwrap());
        // All round: white on the left and right edges halfway down and on
        // the bottom edge, not only a cap on top.
        assert!(yb - yt >= (20.0 * s) as usize, "at {s}: the outline runs down the bar ({yt}..{yb}), not a cap");
        let mid = (yt + yb) / 2;
        assert!(white(&rows[mid][xl]) && white(&rows[mid][xr]), "at {s}: sides outlined");
        assert!(rows[yb][xl..=xr].iter().filter(|p| white(p)).count() >= 2, "at {s}: bottom outlined");
        // Nothing cut off: the outline's bottom is above the lane's bottom edge.
        assert!(yb + 1 < rows.len(), "at {s}: the outline's bottom is inside the lane");
        // The same white as the note's outline above it.
        let ny = ((m.y_of_row(m.kind.row_of(64)) + m.row_h * 0.5) * s) as i32;
        let nx = (m.x_of(2.0 * PPQ as f64) * s).round() as i32;
        let note_ring = (nx..nx + (4.0 * s) as i32).map(|x| {
            let i = ((ny * w + x) * 4) as usize;
            [sel[i], sel[i + 1], sel[i + 2], sel[i + 3]]
        }).find(white);
        assert_eq!(note_ring, Some(rows[mid][xl]), "at {s}: the bar's outline is the note's");
        // The other bar is untouched.
        let (a0, a1) = cols(&m, s, PPQ);
        assert!(lane(&plain, w, s, &m, a0, a0 + (a1 - a0) / 2) == lane(&sel, w, s, &m, a0, a0 + (a1 - a0) / 2), "at {s}: the unselected bar is unchanged");
    }
}

/// The look that was removed (a dim bar for a note that follows the track's
/// Volume, a full one for a note with its own) is said on hover instead,
/// with how to change it.
#[test]
fn hover_over_a_bar_says_its_volume_and_whose_it_is() {
    let mut a = crate::state::Arrangement::empty();
    let id = a.add_clip(0, 0, TICKS_PER_BAR);
    let clip = a.clip_mut(id).unwrap();
    let note = |id, start, volume| Note { id, start, len: PPQ / 2, pitch: 64, volume, fx: Default::default() };
    clip.notes = vec![note(1, 0, Some(9)), note(2, PPQ, None)];
    let c = a.clip(id).unwrap();
    let own = volume_words(c, 10.0, 12).unwrap();
    assert!(own.starts_with("Volume 9 of 15: this note's own.") && own.contains("Double-click"), "{own}");
    let follows = volume_words(c, PPQ as f64 + 10.0, 12).unwrap();
    assert!(follows.starts_with("Volume 12 of 15: follows the track's Volume.") && follows.contains("Drag"), "{follows}");
    assert_eq!(volume_words(c, PPQ as f64 * 0.75, 12), None, "between notes: nothing");
}
