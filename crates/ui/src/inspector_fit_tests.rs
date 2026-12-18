//! MS10 (the song's step 4.1): with the bottom panel open at the default
//! window, Melody, Bass and Drums (the first four track rows) fit above it
//! together. The panel gives up to its bottom padding for that; the device
//! box never shrinks.

use crate::inspector_h;
use crate::state::FOUR_ROWS_H;
use crate::state::ROW_HAIRLINE;
use crate::theme::tokens::{DEVICE_H, DEVICE_PANE_GIVE, DEVICE_PANE_H};
use crate::views::arrangement::LANE_BAR_GUTTER;

/// What the lanes and the panel share at the default window (1440x920 plus
/// the in-window menu bar, the Overview on): measured in the song's 4.1 still,
/// lanes 212..495 (283 px) above a 356 px panel.
const DEFAULT_ROOM: f32 = 283.0 + 356.0;

#[test]
fn four_rows_fit_above_the_panel_at_the_default_window() {
    let h = inspector_h(DEFAULT_ROOM, false);
    assert!(DEFAULT_ROOM - h >= FOUR_ROWS_H, "lanes {} px, four rows need {FOUR_ROWS_H}", DEFAULT_ROOM - h);
    assert_eq!(h, 347.0, "9 px of the bottom padding, no more");
}

#[test]
fn a_tall_window_keeps_the_full_panel() {
    assert_eq!(inspector_h(1200.0, false), DEVICE_PANE_H);
    assert_eq!(inspector_h(DEVICE_PANE_H + FOUR_ROWS_H, false), DEVICE_PANE_H);
}

#[test]
fn a_short_window_never_cuts_the_device_box() {
    for room in [400.0, 600.0, 620.0, 640.0] {
        let h = inspector_h(room, false);
        assert_eq!(h, DEVICE_PANE_H - DEVICE_PANE_GIVE.min((FOUR_ROWS_H - (room - DEVICE_PANE_H)).ceil().max(0.0)));
        assert!(h >= DEVICE_H + 12.0, "room {room}: the panel {h} keeps the box and its top padding");
    }
}

/// The owner's plan, item 8 (option B): while the tracks scroll, the panel
/// also gives the time bar's band, so four whole rows show over it at the
/// default window: bottom padding all, top padding down to 4 px, and the
/// fourth row's hairline in the band's empty top inset (the last pixel).
#[test]
fn with_the_band_four_whole_rows_and_the_band_fit_above_the_panel() {
    let h = inspector_h(DEFAULT_ROOM, true);
    assert_eq!(h, DEVICE_H + 4.0, "the panel: the device box and 4 px of top padding");
    let lanes = DEFAULT_ROOM - h;
    assert_eq!(lanes - LANE_BAR_GUTTER, FOUR_ROWS_H - ROW_HAIRLINE, "four rows' contents whole above the band");
    // A tall window keeps the whole panel; between, it gives only what's lacking.
    assert_eq!(inspector_h(1200.0, true), DEVICE_PANE_H);
    assert_eq!(inspector_h(DEFAULT_ROOM + 10.0, true), DEVICE_H + 14.0);
    // Never under 4 px above the box, however short.
    for room in [400.0, 439.0, 500.0, 620.0] {
        assert_eq!(inspector_h(room, true), DEVICE_H + 4.0, "room {room}");
    }
}
