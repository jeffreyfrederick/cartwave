//! The arrangement's time bar never draws over a track (the owner's plan,
//! item 8; Run 25 fault 5): while the tracks scroll they keep a 12 px band
//! clear above the Main row (the bar's 4 px, 4 px above and below it), as
//! NP1's rule keeps a gutter for a scrollbar. Under the piano roll's split
//! the demo song's tracks scroll; at the top and at the end no track, clip or
//! grid line shows in the band, and the track headers end on the same line.
//! The whole app with no window, in a process of its own (as
//! `arr_view_tests`).

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

use crate::views::arrangement::{Arrangement, BAR_INSET, BAR_THICK, LANE_BAR_GUTTER};
use crate::views::row_edge::RowsViewport;
use crate::{AppEvent, AppState};

const CHILD: &str = "CARTWAVE_TEST_ARR_HBAR_CHILD";
const W: f32 = 1440.0;
const H: f32 = 920.0;

fn in_child(test: &str) {
    let dir = std::env::temp_dir().join(format!("cartwave-{}-{}", test.replace("::", "-"), std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env("CARTWAVE_DATA_DIR", &dir)
        .env(CHILD, "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success() && text.contains("1 passed"), "{text}");
    println!("{text}");
}

fn is_child() -> bool {
    std::env::var_os(CHILD).is_some()
}

struct App {
    cx: BackendContext,
    ev: EventManager,
    scale: f32,
}

impl App {
    fn open(scale: f32) -> App {
        let mut app = App { cx: BackendContext::new(crate::headless::app()), ev: EventManager::new(), scale };
        app.cx.set_scale_factor(scale as f64);
        app.cx.set_window_size(Entity::root(), W * scale, H * scale);
        app.lay_out();
        app.send(AppEvent::Tick);
        app
    }

    fn lay_out(&mut self) {
        for _ in 0..3 {
            self.ev.flush_events(self.cx.context(), |_| {});
            self.cx.process_style_updates();
            self.cx.process_visual_updates();
        }
    }

    fn send(&mut self, e: AppEvent) {
        self.cx.with_current(Entity::root(), |cx| cx.emit(e));
        self.lay_out();
    }

    fn state<R>(&mut self, f: impl FnOnce(&AppState) -> R) -> R {
        f(self.cx.context().data::<AppState>())
    }

    /// The bounds of the first view of type `V` (logical px).
    fn bounds_of<V: View>(&mut self) -> BoundingBox {
        let c = self.cx.context();
        let all: Vec<Entity> = (&c.tree).into_iter().collect();
        let ecx = EventContext::new(c);
        let e = all.into_iter().find(|e| ecx.get_view_with::<V>(*e).is_some()).expect("the view is built");
        let b = self.cx.cache().get_bounds(e);
        let s = self.scale;
        BoundingBox { x: b.x / s, y: b.y / s, w: b.w / s, h: b.h / s }
    }

    /// The window's pixels (RGBA, device px).
    fn pixels(&mut self) -> Vec<u8> {
        self.cx.needs_refresh(Entity::root());
        self.lay_out();
        let (w, h) = ((W * self.scale) as i32, (H * self.scale) as i32);
        let mut a = vg::surfaces::raster_n32_premul((w, h)).unwrap();
        let mut b = vg::surfaces::raster_n32_premul((w, h)).unwrap();
        self.cx.draw(Entity::root(), &mut a, &mut b);
        let info = vg::ImageInfo::new((w, h), vg::ColorType::RGBA8888, vg::AlphaType::Premul, None);
        let mut px = vec![0u8; (w * h * 4) as usize];
        assert!(a.read_pixels(&info, &mut px, (w * 4) as usize, (0, 0)));
        px
    }
}

#[test]
fn the_time_bar_never_draws_over_a_track_under_the_piano_rolls_split() {
    in_child("arr_hbar_tests::hbar_in_its_own_process");
}

#[test]
fn hbar_in_its_own_process() {
    if !is_child() {
        return;
    }
    for scale in [1.0f32, 2.0] {
        let mut app = App::open(scale);
        let clip = app.state(|s| s.s.arrangement.with_untracked(|a| a.clips.iter().find(|c| c.lane == 0).map(|c| c.id)));
        app.send(AppEvent::OpenPiano(clip.expect("the demo song has a clip on track 1")));
        app.send(AppEvent::Tick);
        let max = app.state(|s| s.s.lane_scroll_max.get_untracked());
        assert!(max > 0.0, "setup: the tracks scroll under the split");

        let view = app.bounds_of::<Arrangement>();
        let rows = app.bounds_of::<RowsViewport>();
        // The time bar's top edge, window y (as `Arrangement::bars` places it).
        let bar_top = view.y + view.h - BAR_INSET - BAR_THICK;
        let shown = app.state(|s| s.lane_viewport_h());
        assert_eq!(shown, view.h - LANE_BAR_GUTTER, "at {scale}: the tracks show in the view less the bar's band");
        // The split's default shows four whole rows (three tracks and Main)
        // with the band under the tracks (the owner's plan, item 8: the
        // third track, Bass, showed 61 of its 73 px).
        let main = app.state(|s| s.s.arrangement.with_untracked(crate::views::main_track::total_h));
        assert_eq!(main, crate::state::LANE_H_NORMAL, "setup: Main is one row");
        assert!(shown + main >= crate::state::FOUR_ROWS_H, "at {scale}: the split's default shows three whole tracks, not {shown} px");
        assert!(view.y + shown <= bar_top - BAR_INSET, "at {scale}: the tracks end {BAR_INSET} px above the bar");
        assert_eq!(rows.y + rows.h, view.y + shown, "at {scale}: the headers end where the tracks do");

        for scroll in [0.0, max] {
            let now = app.state(|s| s.s.lane_scroll.get_untracked());
            app.send(AppEvent::ScrollLanes(scroll - now));
            let (bottom, at) = app.state(|s| (s.s.arrangement.with_untracked(|a| a.lanes_height()), s.s.lane_scroll.get_untracked()));
            if scroll > 0.0 {
                assert!(view.y + bottom - at <= bar_top - BAR_INSET, "at {scale}: at the end the last track sits above the bar");
            }
            // The band: every pixel row outside the bar's own 4 px is one
            // colour across the lanes (the canvas behind them): no clip,
            // note or grid line shows there (the gradient dithers by a level
            // or two; a track's row, grid line or clip is far off).
            let px = app.pixels();
            let pw = (W * scale) as usize;
            let (x0, x1) = (((view.x + 2.0 * BAR_INSET) * scale) as usize, ((view.x + view.w - 2.0 * BAR_INSET - 12.0) * scale) as usize);
            let band = ((view.y + shown) * scale).ceil() as usize..((view.y + view.h) * scale) as usize;
            let bar = ((bar_top * scale) as usize).saturating_sub(1)..((bar_top + BAR_THICK) * scale).ceil() as usize + 1;
            for y in band.clone().filter(|y| !bar.contains(y)) {
                let at = |x: usize| &px[(y * pw + x) * 4..(y * pw + x) * 4 + 3];
                let first = at(x0).to_vec();
                let odd = (x0..x1).find(|&x| at(x).iter().zip(&first).any(|(a, b)| a.abs_diff(*b) > 3));
                assert!(odd.is_none(), "at {scale}, scroll {scroll}: band row y {y} (device) differs at x {odd:?}: {:?} vs {first:?} (band {band:?}, bar {bar:?})", odd.map(at));
            }
        }
    }
}

#[test]
fn under_the_split_the_tracks_end_on_a_row_edge_and_the_roll_takes_the_rest() {
    in_child("arr_hbar_tests::row_edge_in_its_own_process");
}

/// The owner's plan, item 9 follow-up: rows taller than the split's default
/// fit (96 px here) leave no gap under the tracks: the split lays out at the
/// tracks' last whole row (the band and Main under it) and the piano roll
/// grows by the rest; a dragged split settles on the nearest row edge.
#[test]
fn row_edge_in_its_own_process() {
    if !is_child() {
        return;
    }
    let mut app = App::open(1.0);
    let n = app.state(|s| s.s.arrangement.with_untracked(|a| a.lanes.len()));
    for l in 0..n {
        app.send(AppEvent::SetLaneHeight(l, 96.0));
    }
    let clip = app.state(|s| s.s.arrangement.with_untracked(|a| a.clips.iter().find(|c| c.lane == 0).map(|c| c.id)));
    app.send(AppEvent::OpenPiano(clip.expect("a clip on track 1")));
    app.send(AppEvent::SetPianoPaneHeight(332.0));
    app.send(AppEvent::Tick);
    let main = app.state(|s| s.s.arrangement.with_untracked(crate::views::main_track::total_h));
    let (shown, band) = app.state(|s| (s.s.piano_pane_shown.get_untracked(), s.s.lane_band_h.get_untracked()));
    // 332 - Main 73 - band 12 = 247 px: two 97 px rows whole (194); the
    // split lays out at 73 + 194 + 12 = 279 and the roll takes 53 px more.
    assert_eq!(band, LANE_BAR_GUTTER, "no gap under the tracks: only the time bar's band");
    assert_eq!(shown, main + 2.0 * 97.0 + LANE_BAR_GUTTER, "the tracks end on a row edge");
    let view = app.bounds_of::<Arrangement>();
    let rows = app.bounds_of::<RowsViewport>();
    assert_eq!(rows.y + rows.h, view.y + view.h - LANE_BAR_GUTTER, "the headers end on the same row edge");
    assert_eq!(rows.h, 2.0 * 97.0, "two whole rows of headers");
    // Let go at 332: the nearer edge is the next row down (376, 44 px off;
    // 279 is 53 px off).
    app.send(AppEvent::SettlePianoPane(1000.0));
    assert_eq!(app.state(|s| s.s.piano_pane_h.get_untracked()), main + 3.0 * 97.0 + LANE_BAR_GUTTER, "settles on the nearest row edge");
    // Let go at 300: the edge above (279) is nearer.
    app.send(AppEvent::SetPianoPaneHeight(300.0));
    app.send(AppEvent::SettlePianoPane(1000.0));
    assert_eq!(app.state(|s| s.s.piano_pane_h.get_untracked()), main + 2.0 * 97.0 + LANE_BAR_GUTTER);
    // Never past the most the handle allows.
    app.send(AppEvent::SetPianoPaneHeight(350.0));
    app.send(AppEvent::SettlePianoPane(360.0));
    assert_eq!(app.state(|s| s.s.piano_pane_h.get_untracked()), main + 2.0 * 97.0 + LANE_BAR_GUTTER);
}

#[test]
fn the_piano_rolls_header_has_loop_then_repeat_playback_and_loop_is_one_undo_step() {
    in_child("arr_hbar_tests::clip_loop_switch_in_its_own_process");
}

/// Phase C step 4 (the owner's names, 2026-12-15): the header reads Follow,
/// Loop, Repeat playback, SCALE; Loop is the clip's own loop (on: the whole
/// clip; one undo step; Edit ▸ Loop checked), Repeat playback only repeats
/// playback over the open clip and never changes the clip.
#[test]
fn clip_loop_switch_in_its_own_process() {
    if !is_child() {
        return;
    }
    let mut app = App::open(1.0);
    let clip = app.state(|s| s.s.arrangement.with_untracked(|a| a.clips.iter().find(|c| c.lane == 0).map(|c| (c.id, c.len_ticks)))).expect("a clip");
    app.send(AppEvent::OpenPiano(clip.0));
    app.send(AppEvent::Tick);
    let x_of = |app: &mut App, id: &str| {
        let c = app.cx.context();
        let e = EventContext::new(c).resolve_entity_identifier(id).unwrap_or_else(|| panic!("{id} built"));
        app.cx.cache().get_bounds(e).x
    };
    let xs: Vec<f32> = ["piano-follow", "piano-clip-loop", "piano-loop", "piano-scale-content"].iter().map(|id| x_of(&mut app, id)).collect();
    assert!(xs.windows(2).all(|w| w[0] < w[1]), "Follow, Loop, Repeat playback, SCALE: {xs:?}");
    assert_eq!(crate::shortcuts::get(crate::shortcuts::Action::ClipLoop).name, "Loop");
    assert_eq!(crate::shortcuts::get(crate::shortcuts::Action::RepeatPlayback).name, "Repeat playback");

    let looped = |app: &mut App| app.state(|s| s.s.arrangement.with_untracked(|a| a.clip(clip.0).and_then(|c| c.looped)));
    let steps = |app: &mut App| app.state(|s| s.history.steps().0);
    // Repeat playback never touches the clip.
    app.send(AppEvent::ToggleLoopClip);
    assert!(app.state(|s| s.s.piano.with_untracked(|p| p.loop_clip)));
    assert_eq!(looped(&mut app), None);
    app.send(AppEvent::ToggleLoopClip);
    // Loop: the whole clip, one undo step, Edit ▸ Loop checked.
    let u0 = steps(&mut app);
    app.send(AppEvent::ToggleClipLoop);
    assert_eq!(looped(&mut app), Some(crate::state::ClipLoop { start: 0, end: clip.1 }));
    assert_eq!(steps(&mut app), u0 + 1, "one undo step");
    let m = app.state(|s| s.menu_state());
    assert!(m.clip_loop_target && m.clip_looped && !m.repeat_playback);
    app.send(AppEvent::Run(crate::shortcuts::Action::Undo));
    assert_eq!(looped(&mut app), None, "Undo turns it off again");
    // Off forgets the region (1.0).
    app.send(AppEvent::ToggleClipLoop);
    app.send(AppEvent::ToggleClipLoop);
    assert_eq!(looped(&mut app), None);
}
