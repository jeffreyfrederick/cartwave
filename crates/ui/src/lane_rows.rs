//! The track list stops on row edges (the owner's plan, item 8, 2026-12-15):
//! while the tracks scroll, the first row shown is always a whole row from
//! its top, and the rows shown above the time bar's band are whole rows; what
//! is left under them joins the band. No row is ever sliced, at any window.
//!
//! `tops` are the rows' tops from the first track's (`n + 1` of them, the
//! last the content's height); `avail` is what the rows may show in (the
//! lane viewport less the band). A row's 1 px hairline under it may sit in
//! the band's empty top inset, so a row fits when its content does.
//! `flush` gives the same stops to lists with no hairline (the browser's
//! sidebar and list, the preset picker; the owner: "No list ever shows a
//! cut line; end on a whole row").

use crate::state::ROW_HAIRLINE;

/// The rows' tops for `a` (`n + 1`: the last is the content's height).
pub fn tops(a: &crate::state::Arrangement) -> Vec<f32> {
    (0..=a.lanes.len()).map(|i| a.lane_top(i)).collect()
}

/// The last row a scroll may start on: the first from which the rest fit
/// (0 when they all fit).
pub fn max_first(tops: &[f32], avail: f32) -> usize {
    max_first_h(ROW_HAIRLINE, tops, avail)
}

/// The row whose top is nearest `v`, never past `max_first`.
pub fn first_near(tops: &[f32], v: f32, avail: f32) -> usize {
    first_near_h(ROW_HAIRLINE, tops, v, avail)
}

/// The height the rows from `first` show in: their whole rows that fit in
/// `avail` (a row taller than `avail` alone shows cut, its top in view).
pub fn shown_h(tops: &[f32], first: usize, avail: f32) -> f32 {
    shown_h_h(ROW_HAIRLINE, tops, first, avail)
}

/// The first row once `lane` is brought whole into view from `first`.
pub fn reveal(tops: &[f32], first: usize, lane: usize, avail: f32) -> usize {
    reveal_h(ROW_HAIRLINE, tops, first, lane, avail)
}

/// A swipe's pixels, added up: the first row after `dy` more px.
pub fn swipe(tops: &[f32], first: usize, acc: &mut f32, dy: f32, avail: f32) -> usize {
    swipe_h(ROW_HAIRLINE, tops, first, acc, dy, avail)
}

/// The same stops for rows with no hairline left out (the browser's
/// sidebar and list, the preset picker): a row fits when all of it does.
/// Rows may differ in height (the sidebar's section titles).
pub mod flush {
    pub fn max_first(tops: &[f32], avail: f32) -> usize {
        super::max_first_h(0.0, tops, avail)
    }
    pub fn first_near(tops: &[f32], v: f32, avail: f32) -> usize {
        super::first_near_h(0.0, tops, v, avail)
    }
    pub fn shown_h(tops: &[f32], first: usize, avail: f32) -> f32 {
        super::shown_h_h(0.0, tops, first, avail)
    }
    pub fn reveal(tops: &[f32], first: usize, row: usize, avail: f32) -> usize {
        super::reveal_h(0.0, tops, first, row, avail)
    }
    pub fn swipe(tops: &[f32], first: usize, acc: &mut f32, dy: f32, avail: f32) -> usize {
        super::swipe_h(0.0, tops, first, acc, dy, avail)
    }
}

/// Whether rows `first..end` show whole in `avail` px.
fn fits(tops: &[f32], first: usize, end: usize, avail: f32, hair: f32) -> bool {
    end <= first || tops[end] - tops[first] - hair <= avail + 1e-3
}

/// The last row a scroll may start on: the first from which the rest fit
/// (0 when they all fit).
fn max_first_h(hair: f32, tops: &[f32], avail: f32) -> usize {
    let n = tops.len().saturating_sub(1);
    (0..=n).find(|&i| fits(tops, i, n, avail, hair)).unwrap_or(n)
}

/// The row whose top is nearest `v`, never past `max_first`.
fn first_near_h(hair: f32, tops: &[f32], v: f32, avail: f32) -> usize {
    let last = max_first_h(hair, tops, avail);
    (0..=last)
        .min_by(|&a, &b| (tops[a] - v).abs().total_cmp(&(tops[b] - v).abs()))
        .unwrap_or(0)
}

/// The height the rows from `first` show in: their whole rows that fit in
/// `avail` (a row taller than `avail` alone shows cut, its top in view).
fn shown_h_h(hair: f32, tops: &[f32], first: usize, avail: f32) -> f32 {
    let n = tops.len().saturating_sub(1);
    let mut end = first;
    while end < n && fits(tops, first, end + 1, avail, hair) {
        end += 1;
    }
    if end == first {
        return avail.max(0.0);
    }
    (tops[end] - tops[first]).min(avail)
}

/// The first row once `lane` is brought whole into view from `first`: it
/// stays if `lane` already shows whole; else the scroll moves as little as
/// it can (a row taller than the view shows from its top).
fn reveal_h(hair: f32, tops: &[f32], first: usize, lane: usize, avail: f32) -> usize {
    let n = tops.len().saturating_sub(1);
    if lane >= n {
        return first;
    }
    let last = max_first_h(hair, tops, avail);
    let to = if lane < first {
        lane
    } else if fits(tops, first, lane + 1, avail, hair) {
        first
    } else {
        (first..=lane).find(|&i| fits(tops, i, lane + 1, avail, hair)).unwrap_or(lane)
    };
    to.min(last)
}

/// A swipe's pixels, added up: the first row after `dy` more px (`acc`
/// keeps what hasn't moved a row yet). A row moves once the swipe passes
/// half of it, so a slow swipe steps row by row and a fast one runs.
fn swipe_h(hair: f32, tops: &[f32], first: usize, acc: &mut f32, dy: f32, avail: f32) -> usize {
    if *acc != 0.0 && acc.signum() != dy.signum() {
        *acc = 0.0;
    }
    *acc += dy;
    let last = max_first_h(hair, tops, avail);
    let mut i = first.min(last);
    loop {
        if *acc > 0.0 && i < last && *acc >= (tops[i + 1] - tops[i]) * 0.5 {
            *acc -= tops[i + 1] - tops[i];
            i += 1;
        } else if *acc < 0.0 && i > 0 && -*acc >= (tops[i] - tops[i - 1]) * 0.5 {
            *acc += tops[i] - tops[i - 1];
            i -= 1;
        } else {
            break;
        }
    }
    if (i == last && *acc > 0.0) || (i == 0 && *acc < 0.0) {
        *acc = 0.0;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eight 73 px rows (72 and the hairline).
    fn rows(n: usize, pitch: f32) -> Vec<f32> {
        (0..=n).map(|i| i as f32 * pitch).collect()
    }

    #[test]
    fn four_rows_fit_with_the_last_hairline_in_the_band() {
        let t = rows(8, 73.0);
        assert_eq!(shown_h(&t, 0, 291.0), 291.0, "four rows' contents, the fourth's hairline in the band");
        assert_eq!(shown_h(&t, 0, 290.0), 219.0, "a pixel short: three whole rows, never a slice");
        assert_eq!(max_first(&t, 291.0), 4);
        assert_eq!(max_first(&t, 1e6), 0, "all fit: no scroll");
    }

    #[test]
    fn the_smallest_window_shows_three_whole_rows() {
        // 24 px rows (25 with the hairline) in 91 px: three whole rows.
        let t = rows(8, 25.0);
        assert_eq!(shown_h(&t, 0, 91.0), 75.0);
        assert_eq!(shown_h(&t, 2, 91.0), 75.0);
        assert_eq!(max_first(&t, 91.0), 5, "the last three rows end on the bottom edge");
    }

    #[test]
    fn a_scroll_always_starts_on_a_row_top() {
        let t = rows(8, 25.0);
        assert_eq!(first_near(&t, 0.0, 91.0), 0);
        assert_eq!(first_near(&t, 12.0, 91.0), 0);
        assert_eq!(first_near(&t, 13.0, 91.0), 1);
        assert_eq!(first_near(&t, 1e6, 91.0), 5, "never past the last whole rows");
    }

    #[test]
    fn the_panels_track_comes_whole_into_view() {
        let t = rows(8, 25.0);
        assert_eq!(reveal(&t, 0, 2, 91.0), 0, "the third row shows whole: nothing moves");
        assert_eq!(reveal(&t, 0, 3, 91.0), 1, "the fourth: one row up, the least that shows it whole");
        assert_eq!(reveal(&t, 4, 1, 91.0), 1, "a row above: it comes to the top");
        assert_eq!(reveal(&t, 0, 7, 91.0), 5);
    }

    #[test]
    fn a_swipe_adds_up_and_steps_whole_rows() {
        let t = rows(8, 73.0);
        let mut acc = 0.0;
        let mut i = 0;
        for _ in 0..18 {
            i = swipe(&t, i, &mut acc, 2.0, 291.0);
        }
        assert_eq!(i, 0, "36 px: under half a row");
        i = swipe(&t, i, &mut acc, 2.0, 291.0);
        assert_eq!(i, 1, "38 px: past half, one row");
        i = swipe(&t, i, &mut acc, 1000.0, 291.0);
        assert_eq!((i, acc), (4, 0.0), "a fast swipe stops at the last whole rows, nothing owed");
        i = swipe(&t, i, &mut acc, -40.0, 291.0);
        assert_eq!(i, 3, "back: a new gesture");
    }

    #[test]
    fn flush_rows_of_mixed_heights_end_on_a_whole_row() {
        // A 28 px title, three 24 px rows, a title, two rows: 180 px.
        let t = [0.0, 28.0, 52.0, 76.0, 100.0, 128.0, 152.0, 176.0];
        assert_eq!(flush::shown_h(&t, 0, 90.0), 76.0, "the title and two rows; the third would be cut");
        assert_eq!(flush::shown_h(&t, 0, 76.0), 76.0, "exactly whole: no hairline taken off");
        assert_eq!(flush::max_first(&t, 90.0), 4, "the last 76 px: rows 4..7");
        assert_eq!(flush::first_near(&t, 40.0, 90.0), 1);
        assert_eq!(flush::first_near(&t, 1e6, 90.0), 4);
        let mut acc = 0.0;
        assert_eq!(flush::swipe(&t, 0, &mut acc, 13.0, 90.0), 0, "under half the title");
        assert_eq!(flush::swipe(&t, 0, &mut acc, 2.0, 90.0), 1, "past half: the next row's top");
    }
}
