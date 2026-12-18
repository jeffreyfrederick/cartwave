//! A trackpad's swipe moves every scrolling view's content as far as the
//! fingers (BA24, d-2026-12-07-4): our vizia fork sends a precise device's
//! delta as `WindowEvent::MouseScrollPixels` in physical px (winit's space),
//! and each view moves its content by that many physical px, which is
//! physical / scale logical px. A wheel's notch keeps each view's step. With
//! Alt, a notch's worth of small deltas is one height step (AR-28), and a
//! diagonal swipe over overflowing tracks moves time too (AR-07). The whole
//! app, built with no window, at 100% and 150%; each test in a process of
//! its own, as `arr_view_tests` (the model reads its folders from the
//! environment).

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;

use crate::input::WheelSteps;
use crate::shortcuts::Action;
use crate::state::{self, TICKS_PER_BAR};
use crate::views::{
    arrangement::Arrangement, browser::LibraryView, chrome::TrackRow, main_track::MainLane, mixer::StripsArea,
    overview::Overview, piano_roll::PianoRoll, ruler::Ruler,
};
use crate::{AppEvent, AppState};

const CHILD: &str = "CARTWAVE_TEST_SWIPE_CHILD";

fn in_child(test: &str) {
    let dir = std::env::temp_dir().join(format!("cartwave-{}-{}", test.replace("::", "-"), std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env("CARTWAVE_DATA_DIR", &dir)
        .env("CARTWAVE_AUDIO", "0")
        .env_remove("CARTWAVE_NO_AUTO_KEYS")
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

/// Logical px the content may differ from the fingers (f32 rounding only).
const EPS: f64 = 1e-3;

struct App {
    cx: BackendContext,
    ev: EventManager,
    scale: f32,
}

impl App {
    /// The app (the demo song) in a `w` x `h` logical px window at `scale`.
    fn open(w: f32, h: f32, scale: f32) -> App {
        let mut app = App { cx: BackendContext::new(crate::headless::app()), ev: EventManager::new(), scale };
        app.cx.set_scale_factor(scale as f64);
        app.cx.set_window_size(Entity::root(), w * scale, h * scale);
        app.lay_out();
        // The model reads the window's size on its tick.
        app.send(AppEvent::Tick);
        app.lay_out();
        app
    }

    fn flush(&mut self) {
        self.ev.flush_events(self.cx.context(), |_| {});
    }

    fn lay_out(&mut self) {
        for _ in 0..2 {
            self.cx.process_style_updates();
            self.cx.process_visual_updates();
            self.flush();
        }
    }

    fn send(&mut self, e: AppEvent) {
        self.cx.with_current(Entity::root(), |cx| cx.emit(e));
        self.flush();
        self.lay_out();
    }

    fn window(&mut self, we: WindowEvent) {
        self.cx.emit_window_event(Entity::root(), we);
        self.flush();
    }

    fn state<R>(&mut self, f: impl FnOnce(&AppState) -> R) -> R {
        f(self.cx.context().data::<AppState>())
    }

    fn find<V: View>(&mut self) -> Entity {
        let c = self.cx.context();
        let all: Vec<Entity> = (&c.tree).into_iter().collect();
        let ecx = EventContext::new(c);
        all.into_iter().find(|e| ecx.get_view_with::<V>(*e).is_some()).expect("the view is built")
    }

    /// The centre of the first view of type `V` (physical px, what the
    /// pointer moves by).
    fn centre<V: View>(&mut self) -> (f32, f32) {
        let e = self.find::<V>();
        let b = self.cx.cache().get_bounds(e);
        assert!(b.w > 0.0 && b.h > 0.0, "laid out: {b:?}");
        (b.x + b.w * 0.5, b.y + b.h * 0.5)
    }

    fn notch(&mut self, at: (f32, f32), (x, y): (f32, f32)) {
        self.window(WindowEvent::MouseMove(at.0, at.1));
        self.window(WindowEvent::MouseScroll(x, y));
    }

    /// A swipe of `(x, y)` logical px over `at` (winit's sign: negative
    /// shows what is right of and below the view). The event carries the
    /// physical px, as winit gives them.
    fn swipe(&mut self, at: (f32, f32), (x, y): (f32, f32)) {
        self.window(WindowEvent::MouseMove(at.0, at.1));
        self.window(WindowEvent::MouseScrollPixels(x * self.scale, y * self.scale));
    }

    /// The arrangement's time scroll in logical px at its zoom.
    fn time_px(&mut self) -> f64 {
        self.state(|s| s.s.arrangement.with_untracked(|a| a.view.scroll_ticks * a.view.px_per_tick))
    }

    fn lanes_px(&mut self) -> f64 {
        self.state(|s| s.s.lane_scroll.get_untracked()) as f64
    }

    fn zoom_in(&mut self) {
        self.state(|s| {
            s.s.arrangement.update(|a| a.view = state::Viewport { px_per_tick: 160.0 / TICKS_PER_BAR as f64, scroll_ticks: 0.0 })
        });
    }

    /// The browser list's (scroll, content height, sidebar width), logical px.
    fn list(&mut self) -> (f32, f32, f32) {
        let e = self.find::<LibraryView>();
        EventContext::new(self.cx.context()).get_view_with::<LibraryView>(e).map(|v| v.list_px()).unwrap()
    }

    fn heights(&mut self) -> Vec<f32> {
        self.state(|s| s.s.arrangement.with_untracked(|a| a.lanes.iter().map(|l| l.height).collect()))
    }
}

/// AR-28: a notch's worth of small deltas is one step, however it is split
/// (Windows precision touchpads: deltas below 120).
#[test]
fn small_deltas_add_up_to_whole_notches() {
    for parts in [2, 3, 5, 6, 10, 12, 24] {
        for sign in [1.0f32, -1.0] {
            let mut w = WheelSteps::default();
            let d = sign / parts as f32;
            let steps: Vec<i32> = (0..parts * 2).map(|_| w.steps(d)).collect();
            let total: i32 = steps.iter().sum();
            assert_eq!(total, 2 * sign as i32, "{parts} parts of {d}: {steps:?}");
            assert_eq!(steps.iter().filter(|&&n| n != 0).count(), 2, "one step per notch's worth: {steps:?}");
        }
    }
    let mut w = WheelSteps::default();
    assert_eq!(w.steps(1.0), 1, "a mouse notch is one step");
    assert_eq!(w.steps(-1.0), -1, "and back");
}

#[test]
fn a_notch_worth_of_alt_swipe_is_one_height_step() {
    in_child("swipe_tests::alt_swipe_in_its_own_process");
}

/// AR-28: a precision touchpad sends a notch as several small deltas
/// (Windows: six of 20/120). With Alt over a lane or a header they add up
/// to one height step, as one notch of a wheel does, not one step each.
#[test]
fn alt_swipe_in_its_own_process() {
    if !is_child() {
        return;
    }
    let step = crate::views::chrome::ROW_WHEEL_STEP;
    for scale in [1.0, 1.5] {
        let mut app = App::open(1440.0, 920.0, scale);
        for (name, at) in [("lane", app.centre::<Arrangement>()), ("header", app.centre::<TrackRow>())] {
            let h0 = app.heights();
            app.window(WindowEvent::MouseMove(at.0, at.1));
            *app.cx.modifiers() = Modifiers::ALT;
            for _ in 0..6 {
                app.window(WindowEvent::MouseScroll(0.0, 20.0 / 120.0));
            }
            *app.cx.modifiers() = Modifiers::empty();
            app.flush();
            let h1 = app.heights();
            let changed: Vec<(usize, f32)> =
                h0.iter().zip(&h1).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (a, b))| (i, b - a)).collect();
            assert_eq!(changed.len(), 1, "{name} at {scale}: one track changed height: {changed:?}");
            assert!(
                (changed[0].1 - step).abs() < 0.01,
                "{name} at {scale}: a notch's worth is one step of {step} px, not {}",
                changed[0].1
            );
            // A mouse notch is still one step.
            let h2 = app.heights();
            *app.cx.modifiers() = Modifiers::ALT;
            app.notch(at, (0.0, -1.0));
            *app.cx.modifiers() = Modifiers::empty();
            let h3 = app.heights();
            let back: f32 = h2.iter().zip(&h3).map(|(a, b)| b - a).sum();
            assert!((back + step).abs() < 0.01, "{name} at {scale}: a notch back is one step, not {back}");
        }
    }
}

#[test]
fn a_diagonal_swipe_over_the_lanes_moves_time_and_tracks() {
    in_child("swipe_tests::diagonal_in_its_own_process");
}

/// AR-07: with more tracks than fit, a diagonal swipe over the lanes
/// scrolls the tracks and time together (it moved the tracks only).
#[test]
fn diagonal_in_its_own_process() {
    if !is_child() {
        return;
    }
    let mut app = App::open(1440.0, 360.0, 1.0);
    app.state(|s| {
        s.s.arrangement.update(|a| a.view = state::Viewport { px_per_tick: 160.0 / TICKS_PER_BAR as f64, scroll_ticks: 0.0 })
    });
    assert!(app.state(|s| s.s.lane_scroll_max.get_untracked()) > 0.0, "setup: the tracks overflow");
    let at = app.centre::<Arrangement>();
    let view = |app: &mut App| app.state(|s| (s.s.arrangement.with_untracked(|a| a.view.scroll_ticks), s.s.lane_scroll.get_untracked()));
    let (t0, r0) = view(&mut app);
    // winit's sign: negative x and y show what is right of and below the view.
    app.notch(at, (-0.5, -0.5));
    let (t1, r1) = view(&mut app);
    assert!(t1 > t0, "time moved later: {t0} -> {t1}");
    // The tracks step whole rows (the owner's plan, item 8): half a line
    // waits, the second half moves a row.
    assert_eq!(r1, r0, "half a line moves no row");
    app.notch(at, (-0.5, -0.5));
    let (_, r2) = view(&mut app);
    let row = app.state(|s| s.s.arrangement.with_untracked(|a| a.lanes[0].pitch()));
    assert_eq!(r2, r0 + row, "the tracks moved down a row: {r0} -> {r2}");
}

fn moved(name: &str, scale: f32, before: f64, after: f64, want: f64) {
    let got = after - before;
    assert!((got - want).abs() < EPS, "{name} at {}%: content moved {got} logical px, the fingers {want}", scale * 100.0);
}

#[test]
fn a_swipe_moves_the_arrangement_1_to_1() {
    in_child("swipe_tests::arrangement_in_its_own_process");
}

/// The most rows the arrangement test scrolls the tracks down: every move
/// down, none of the moves up taken away.
const DOWN_MOST_ROWS: usize = 6;

/// Where a swipe of `fingers` px (down positive) takes the tracks from where
/// they are, fresh (no px owed): whole rows (`lane_rows::swipe`).
fn rows_after(app: &mut App, fingers: f32) -> f64 {
    app.state(|s| {
        let tops = s.s.arrangement.with_untracked(crate::lane_rows::tops);
        let avail = s.lane_viewport_h();
        let first = crate::lane_rows::first_near(&tops, s.s.lane_scroll.get_untracked(), avail);
        let mut acc = 0.0;
        tops[crate::lane_rows::swipe(&tops, first, &mut acc, fingers, avail)] as f64
    })
}

/// Starts the next gesture fresh: the tracks where they are, no px owed.
fn fresh(app: &mut App) {
    let v = app.lanes_px() as f32;
    app.send(AppEvent::ScrollLanesTo(v));
}

#[test]
fn arrangement_in_its_own_process() {
    if !is_child() {
        return;
    }
    for scale in [1.0f32, 1.5] {
        // Short, with more tracks than the demo's: the tracks overflow by
        // more than this test scrolls down, so no swipe or notch stops at
        // the end. In a short window the rows fit four above the open bottom
        // panel (MS11, MS13), so the demo's eight alone overflow by less.
        let mut app = App::open(1440.0, 420.0, scale);
        // At 150%, the tracks the 100% pass added are unsaved work this
        // process offers to restore: decline it, so the offer doesn't take
        // the pointer.
        if app.state(|s| s.s.recovery_offer.get_untracked()) {
            app.send(AppEvent::RecoverDiscard);
        }
        for _ in 0..8 {
            app.send(AppEvent::Run(Action::InsertTrack));
        }
        app.state(|s| s.s.lane_scroll.set(0.0));
        app.send(AppEvent::Tick);
        app.zoom_in();
        let max = app.state(|s| s.s.lane_scroll_max.get_untracked()) as f64;
        let most = app.state(|s| s.s.arrangement.with_untracked(|a| a.lane_top(DOWN_MOST_ROWS + 1))) as f64;
        assert!(max > most, "{scale}: the tracks overflow by {max} px, this test scrolls {DOWN_MOST_ROWS} rows down");
        assert_eq!(app.lanes_px(), 0.0, "{scale}: the tracks start at the top");
        let lanes = app.centre::<Arrangement>();

        // Sideways over the lanes: time, as far as the fingers.
        let t0 = app.time_px();
        app.swipe(lanes, (-37.0, 0.0));
        moved("lanes, sideways", scale, t0, app.time_px(), 37.0);
        // A wheel notch sideways keeps its 60 px.
        let t0 = app.time_px();
        app.notch(lanes, (-1.0, 0.0));
        moved("lanes, a sideways notch", scale, t0, app.time_px(), 60.0);

        // Down over the lanes: the tracks, whole rows (the owner's plan,
        // item 8): a swipe a row each time it passes half of one, a notch a
        // row.
        let pitch = app.state(|s| s.s.arrangement.with_untracked(|a| a.lanes[0].pitch())) as f64;
        let want = rows_after(&mut app, 1.6 * pitch as f32);
        app.swipe(lanes, (0.0, -(1.6 * pitch) as f32));
        assert_eq!(app.lanes_px(), want, "{scale}: lanes, a swipe down: whole rows");
        assert_eq!(want, 2.0 * pitch, "{scale}: 1.6 rows of fingers: two rows");
        fresh(&mut app);
        let r0 = app.lanes_px();
        app.notch(lanes, (0.0, -1.0));
        assert_eq!(app.lanes_px(), r0 + pitch, "{scale}: lanes, a notch down: a row");
        // Diagonal: time 1:1 (AR-07); the tracks under half a row: no row.
        fresh(&mut app);
        let (t0, r0) = (app.time_px(), app.lanes_px());
        app.swipe(lanes, (-11.0, -(0.4 * pitch) as f32));
        moved("lanes, diagonal time", scale, t0, app.time_px(), 11.0);
        assert_eq!(app.lanes_px(), r0, "{scale}: lanes, diagonal: under half a row, none");

        // The track headers scroll with the lanes (the header column's
        // middle: track 1's row has scrolled away).
        let row = app.centre::<crate::views::row_edge::RowsViewport>();
        fresh(&mut app);
        let r0 = app.lanes_px();
        let want = rows_after(&mut app, 0.6 * pitch as f32);
        app.swipe(row, (0.0, -(0.6 * pitch) as f32));
        assert_eq!(app.lanes_px(), want, "{scale}: track headers: past half a row, a row");
        assert!(want > r0, "{scale}: track headers: it moved");
        fresh(&mut app);
        app.swipe(row, (0.0, (0.6 * pitch) as f32));
        assert_eq!(app.lanes_px(), r0, "{scale}: track headers, up: a row back");
        fresh(&mut app);
        app.notch(row, (0.0, -1.0));
        assert_eq!(app.lanes_px(), want, "{scale}: track headers, a notch: a row");

        // The ruler, the Overview and the Main row: time, as over the lanes.
        for (name, at) in [("ruler", app.centre::<Ruler>()), ("overview", app.centre::<Overview>()), ("main", app.centre::<MainLane>())] {
            let t0 = app.time_px();
            app.swipe(at, (-29.0, 0.0));
            moved(name, scale, t0, app.time_px(), 29.0);
            let t0 = app.time_px();
            app.notch(at, (-1.0, 0.0));
            moved(name, scale, t0, app.time_px(), 60.0);
        }
    }
}

#[test]
fn a_swipe_moves_the_piano_roll_1_to_1() {
    in_child("swipe_tests::piano_in_its_own_process");
}

#[test]
fn piano_in_its_own_process() {
    if !is_child() {
        return;
    }
    for scale in [1.0f32, 1.5] {
        let mut app = App::open(1440.0, 920.0, scale);
        let id = app.state(|s| {
            s.s.arrangement.with_untracked(|a| a.clips.iter().filter(|c| c.lane == 0).min_by_key(|c| c.start_ticks).map(|c| c.id))
        });
        app.send(AppEvent::OpenPiano(id.expect("a clip on the first track")));
        // Time scrolls only while the clip is wider than the view: zoom in.
        for _ in 0..3 {
            app.send(AppEvent::Run(crate::shortcuts::Action::ZoomIn));
        }
        let at = app.centre::<PianoRoll>();
        let view = |app: &mut App| {
            app.state(|s| s.s.piano.with_untracked(|p| (p.top as f64 * p.row_h as f64, p.scroll_ticks * p.px_per_tick)))
        };
        let row_h = app.state(|s| s.s.piano.with_untracked(|p| p.row_h)) as f64;
        assert!(row_h > 4.0, "{scale}: rows laid out ({row_h})");

        let (y0, x0) = view(&mut app);
        app.swipe(at, (0.0, -10.0));
        let (y1, x1) = view(&mut app);
        moved("piano rows, down", scale, y0, y1, 10.0);
        moved("piano time, unmoved", scale, x0, x1, 0.0);
        app.swipe(at, (-31.0, 0.0));
        let (y2, x2) = view(&mut app);
        moved("piano time, later", scale, x1, x2, 31.0);
        moved("piano rows, unmoved", scale, y1, y2, 0.0);
        app.swipe(at, (5.0, 4.0));
        let (y3, x3) = view(&mut app);
        moved("piano diagonal, time", scale, x2, x3, -5.0);
        moved("piano diagonal, rows", scale, y2, y3, -4.0);
        // A wheel notch keeps its 3 rows.
        app.notch(at, (0.0, -1.0));
        let (y4, _) = view(&mut app);
        moved("piano, a notch down", scale, y3, y4, 3.0 * row_h);
    }
}

#[test]
fn a_swipe_moves_the_mixer_and_the_browser_1_to_1() {
    in_child("swipe_tests::mixer_browser_in_its_own_process");
}

#[test]
fn mixer_browser_in_its_own_process() {
    if !is_child() {
        return;
    }
    for scale in [1.0f32, 1.5] {
        // Narrow: the strips overflow; short: the browser's list does.
        let mut app = App::open(700.0, 300.0, scale);
        if !app.state(|s| s.s.browser_open.get_untracked()) {
            app.send(AppEvent::ToggleBrowser);
        }
        // Over the list pane, right of the sidebar (BR-03: the pane under
        // the pointer scrolls).
        let e = app.find::<LibraryView>();
        let b = app.cx.cache().get_bounds(e);
        let (_, content, side_w) = app.list();
        let at = (b.x + (side_w * scale + b.w) * 0.5, b.y + b.h * 0.5);
        let view_h = b.h / scale;
        assert!(content > view_h + 70.0, "{scale}: the list overflows: {content} in {view_h} logical px");
        let b0 = app.list().0 as f64;
        app.swipe(at, (0.0, -19.0));
        let b1 = app.list().0 as f64;
        assert!(b1 > b0, "{scale}: the browser's list overflows and scrolled");
        // The list stops on row tops (no cut row): 19 px pass half of a
        // 24 px row, so it moves one whole row.
        moved("browser", scale, b0, b1, 24.0);
        app.notch(at, (0.0, -1.0));
        moved("browser, a notch", scale, b1, app.list().0 as f64, 48.0);

        app.send(AppEvent::ShowMixer(true));
        let strips = app.centre::<StripsArea>();
        let mix = |app: &mut App| app.state(|s| s.s.mixer_scroll.get_untracked()) as f64;
        let m0 = mix(&mut app);
        app.swipe(strips, (-31.0, 0.0));
        moved("mixer", scale, m0, mix(&mut app), 31.0);
        // A7: a notch moves the row one whole strip on from the strip
        // showing first (the swipe's 31 px still shows the first strip).
        app.notch(strips, (-1.0, 0.0));
        let pitch = app.state(|s| crate::views::mixer::fit(s.s.mixer_view_w.get_untracked(), s.s.arrangement.with_untracked(|a| a.lanes.len())).pitch()) as f64;
        moved("mixer, a notch (one strip)", scale, 0.0, mix(&mut app), pitch);
    }
}

/// The owner's rule: "No list ever shows a cut line; end on a whole row."
/// In a short window with the piano roll open, the browser's sidebar and
/// list each show whole rows only (every row in view lies wholly inside
/// the pane's visible area), and a swipe or a notch lands on a row's top.
#[test]
fn the_browser_lists_show_whole_rows_only() {
    in_child("swipe_tests::browser_rows_in_its_own_process");
}

#[test]
fn browser_rows_in_its_own_process() {
    if !is_child() {
        return;
    }
    for scale in [1.0f32, 1.5] {
        let mut app = App::open(1600.0, 620.0, scale);
        if !app.state(|s| s.s.browser_open.get_untracked()) {
            app.send(AppEvent::ToggleBrowser);
        }
        let clip = app.state(|s| s.s.arrangement.with_untracked(|a| a.clips.first().map(|c| c.id)));
        app.send(AppEvent::OpenPiano(clip.expect("the demo song has a clip")));
        // A search: the list overflows too.
        app.state(|s| s.s.browser_query.set("a".into()));
        app.send(AppEvent::Tick);
        let e = app.find::<LibraryView>();
        let b = app.cx.cache().get_bounds(e);
        let view_h = b.h / scale;
        let (_, _, side_w) = app.list();
        let over = [(b.x + side_w * scale * 0.5, b.y + b.h * 0.5), (b.x + (side_w * scale + b.w) * 0.5, b.y + b.h * 0.5)];
        let shown = |app: &mut App| {
            let e = app.find::<LibraryView>();
            EventContext::new(app.cx.context()).get_view_with::<LibraryView>(e).map(|v| v.shown_px(view_h)).unwrap()
        };
        let check = |what: &str, (h, rows): &(f32, Vec<(f32, f32)>)| {
            let content = rows.last().map_or(0.0, |r| r.1) - rows.first().map_or(0.0, |r| r.0);
            assert!(content > *h, "{scale} {what}: setup, the pane overflows ({content} in {h}, view {view_h})");
            let seen: Vec<&(f32, f32)> = rows.iter().filter(|r| r.1 > 1e-3 && r.0 < h - 1e-3).collect();
            assert!(!seen.is_empty(), "{scale} {what}: rows show");
            for r in &seen {
                assert!(r.0 >= -1e-3 && r.1 <= h + 1e-3, "{scale} {what}: row {r:?} is cut by the visible area 0..{h}");
            }
            assert!(seen[0].0.abs() < 1e-3, "{scale} {what}: the scroll lands on a row's top, not {:?}", seen[0]);
        };
        let [side, list] = shown(&mut app);
        check("sidebar", &side);
        check("list", &list);
        for (k, at) in over.into_iter().enumerate() {
            for d in [-13.0, -7.0, -40.0, 9.0] {
                app.swipe(at, (0.0, d));
                check(&format!("pane {k} after a {d} px swipe"), &shown(&mut app)[k]);
            }
            app.notch(at, (0.0, -1.0));
            check(&format!("pane {k} after a notch"), &shown(&mut app)[k]);
        }

        // The preset picker's list: whole rows, on a row's top after a swipe.
        app.state(|s| s.s.picker.set(Some((40.0, 40.0, crate::views::picker::WIDTH))));
        app.lay_out();
        let at = app.centre::<crate::views::picker::PickerView>();
        let picker = |app: &mut App| {
            let e = app.find::<crate::views::picker::PickerView>();
            EventContext::new(app.cx.context()).get_view_with::<crate::views::picker::PickerView>(e).map(|v| v.list_view()).unwrap()
        };
        for d in [0.0, -13.0, -7.0, -40.0] {
            if d != 0.0 {
                app.swipe(at, (0.0, d));
            }
            let (top, h) = picker(&mut app);
            assert!(top % 24.0 == 0.0 && h % 24.0 == 0.0 && h > 0.0, "{scale} picker after {d}: scroll {top}, shown {h} end on whole rows");
        }
    }
}

/// The mixer's strips scroll up and down when they are taller than the pane
/// (`mixer::scroll`): a notch 48 px, a swipe as far as the fingers.
#[test]
fn the_mixer_scroll_follows_a_swipe() {
    use crate::input::Scroll;
    use crate::views::mixer::{scroll, Wheel, VSCROLL_STEP};
    let short = 100.0;
    let swipe = |x: f32, y: f32| Scroll { lines: (x / 20.0, y / 20.0), px: Some((x, y)) };
    assert_eq!(scroll(short, 0.0, swipe(0.0, -9.0), false), Wheel::Up(9.0), "a swipe down");
    assert_eq!(scroll(short, 30.0, swipe(0.0, 7.0), false), Wheel::Up(23.0), "a swipe up");
    let notch = Scroll { lines: (0.0, -1.0), px: None };
    assert_eq!(scroll(short, 0.0, notch, false), Wheel::Up(VSCROLL_STEP), "a notch keeps its step");
    assert_eq!(scroll(short, 0.0, swipe(-31.0, 0.0), false), Wheel::Sideways(31.0), "a sideways swipe");
}

/// A swipe's pixels move content 1:1 in logical px (physical / scale); a
/// wheel's lines keep the view's step; steppers see a swipe in lines, 20
/// physical px a line, as before the fork kept pixels.
#[test]
fn swipes_are_pixels_and_wheels_are_lines() {
    use crate::input::{lines, Scroll};
    let swipe = Scroll::of(&WindowEvent::MouseScrollPixels(-30.0, 45.0), 1.5).unwrap();
    assert_eq!(swipe.content((60.0, 60.0)), (-20.0, 30.0), "physical 45 at 150% is 30 logical px");
    assert_eq!(swipe.lines, (-1.5, 2.25));
    assert_eq!(swipe.across().content((60.0, 60.0)), (-20.0, 0.0), "only the horizontal part");
    let wheel = Scroll::of(&WindowEvent::MouseScroll(0.5, -1.0), 1.5).unwrap();
    assert_eq!(wheel.px, None);
    assert_eq!(wheel.content((60.0, 48.0)), (30.0, -48.0));
    assert_eq!(lines(&WindowEvent::MouseScrollPixels(0.0, 20.0)), (0.0, 1.0));
    assert_eq!(lines(&WindowEvent::MouseMove(3.0, 4.0)), (0.0, 0.0));
    assert!(Scroll::of(&WindowEvent::MouseMove(3.0, 4.0), 1.0).is_none());
}

/// vizia's `ScrollView` (the report, the fix list and the dialogs' lists): a
/// swipe moves the content as far as the fingers, physical px for physical
/// px (so logical for logical at any scale); a wheel notch keeps vizia's
/// 20 px (the fork's `MouseScrollPixels`).
#[test]
fn a_scroll_view_follows_a_swipe_1_to_1() {
    use std::sync::{Arc, Mutex};
    use vizia::backend::WindowDescription;
    const W: f32 = 400.0;
    const H: f32 = 300.0;
    let mut cx = crate::headless::context();
    // The scroll as the view reports it: a fraction of the room to scroll.
    let at = Arc::new(Mutex::new(0.0f32));
    let seen = at.clone();
    ScrollView::new(&mut cx, |cx| {
        Element::new(cx).width(Pixels(W)).height(Pixels(4.0 * H));
    })
    .on_scroll(move |_, _, y| *seen.lock().unwrap() = y)
    .width(Stretch(1.0))
    .height(Stretch(1.0));
    let mut cx = BackendContext::new(cx);
    cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(W as u32, H as u32), 1.0);
    cx.set_window_size(Entity::root(), W, H);
    let mut ev = EventManager::new();
    let mut step = |cx: &mut BackendContext, we: WindowEvent| {
        cx.emit_window_event(Entity::root(), we);
        for _ in 0..3 {
            ev.flush_events(cx.context(), |_| {});
            cx.process_style_updates();
            cx.process_visual_updates();
        }
        // The content's offset: the fraction of the 3 H it can move.
        *at.lock().unwrap() * 3.0 * H
    };
    // Laid out first, then the pointer over it.
    step(&mut cx, WindowEvent::MouseMove(1.0, 1.0));
    let y0 = step(&mut cx, WindowEvent::MouseMove(W * 0.5, H * 0.5));
    let y1 = step(&mut cx, WindowEvent::MouseScrollPixels(0.0, -37.0));
    assert!((y1 - y0 - 37.0).abs() < 0.01, "a 37 px swipe moved the content {} px", y1 - y0);
    let y2 = step(&mut cx, WindowEvent::MouseScroll(0.0, -1.0));
    assert!((y2 - y1 - 20.0).abs() < 0.01, "a notch moved the content {} px", y2 - y1);
}

#[test]
fn the_wheel_over_the_mixer_strips_scrolls_and_never_edits() {
    in_child("swipe_tests::mixer_wheel_in_its_own_process");
}

/// The owner's rule: the mixer scrolls with the wheel over the strips and a
/// sideways swipe, always landing on whole strips; the wheel never changes a
/// fader or a knob there (over a track's fader cap, its knob or Main's cap
/// it scrolls the row). Ten tracks in a 1600 x 920 window: six whole strips
/// show, four scroll in.
#[test]
fn mixer_wheel_in_its_own_process() {
    if !is_child() {
        return;
    }
    use crate::views::mixer::{control_centre, first_shown, fit, pane_h, Fit, Strip, CONTENT_H, MAIN};
    for scale in [1.0f32, 1.5] {
        let mut app = App::open(1600.0, 920.0, scale);
        app.state(|s| {
            s.s.arrangement.update(|a| {
                while a.lanes.len() < 10 {
                    let c = a.lanes.first().map_or(crate::theme::tokens::Rgba::hex(0x50A0F0), |l| l.color);
                    a.insert_track(a.lanes.len(), chip::voice::VoiceKind::Pulse, c);
                }
            })
        });
        app.send(AppEvent::ShowMixer(true));
        app.lay_out();
        let n = app.state(|s| s.s.arrangement.with_untracked(|a| a.lanes.len()));
        assert_eq!(n, 10, "setup: ten tracks");
        let fitv = |app: &mut App| -> Fit { app.state(|s| fit(s.s.mixer_view_w.get_untracked(), n)) };
        let f = fitv(&mut app);
        assert!(f.shown < n, "{scale}: setup: the strips overflow ({f:?})");
        let p = f.pitch();
        let max = (n - f.shown) as f32 * p;
        let scroll = |app: &mut App| app.state(|s| s.s.mixer_scroll.get_untracked());
        let values = |app: &mut App| {
            app.state(|s| {
                let lanes: Vec<(f32, i8)> = s.s.arrangement.with_untracked(|a| a.lanes.iter().map(|l| (l.vol_db, l.pan)).collect());
                (lanes, s.s.master_db.get_untracked())
            })
        };
        // A strip's control in physical px (the pointer's space).
        let at = |app: &mut App, lane: usize, knob: bool| -> (f32, f32) {
            let c = app.cx.context();
            let all: Vec<Entity> = (&c.tree).into_iter().collect();
            let ecx = EventContext::new(c);
            let e = all.into_iter().find(|e| ecx.get_view_with::<Strip>(*e).is_some_and(|v| v.lane() == lane)).expect("the strip is built");
            let b = app.cx.cache().get_bounds(e);
            let db = app.state(|s| {
                if lane == MAIN { s.s.master_db.get_untracked() } else { s.s.arrangement.with_untracked(|a| a.lanes[lane].vol_db) }
            });
            let (x, y) = control_centre(b.w / scale, db, knob, lane == MAIN);
            (b.x + x * scale, b.y + y * scale)
        };
        let first = |app: &mut App| first_shown(app.state(|s| s.s.mixer_scroll.get_untracked()), f, n);
        let v0 = values(&mut app);
        assert_eq!(scroll(&mut app), 0.0);

        // A sideways notch over the first strip's fader cap: one whole strip on.
        let cap = at(&mut app, 0, false);
        app.notch(cap, (-1.0, 0.0));
        app.lay_out();
        assert_eq!(scroll(&mut app), p, "{scale}: a notch over the fader cap moves one strip");
        assert_eq!(values(&mut app), v0, "{scale}: the wheel over the fader cap changed no value");

        // Over the first strip's knob (now track 2).
        let k = first(&mut app);
        let knob = at(&mut app, k, true);
        app.notch(knob, (-1.0, 0.0));
        app.lay_out();
        assert_eq!(scroll(&mut app), 2.0 * p, "{scale}: a notch over the knob moves one strip");
        assert_eq!(values(&mut app), v0, "{scale}: the wheel over the knob changed no pan");

        // A tall pane: the plain vertical wheel scrolls sideways, one strip.
        assert!(pane_h() >= CONTENT_H, "{scale}: setup: the pane ({}) shows the whole strips ({CONTENT_H})", pane_h());
        let k = first(&mut app);
        let cap = at(&mut app, k, false);
        app.notch(cap, (0.0, -1.0));
        app.lay_out();
        assert_eq!(scroll(&mut app), 3.0 * p, "{scale}: a vertical notch in a tall pane moves one strip");
        assert_eq!(app.state(|s| s.s.mixer_vscroll.get_untracked()), 0.0, "{scale}: and not up or down");
        assert_eq!(values(&mut app), v0, "{scale}: the vertical wheel over the fader changed no value");

        // Shift+wheel up: one strip back.
        let k = first(&mut app);
        let knob = at(&mut app, k, true);
        *app.cx.modifiers() = Modifiers::SHIFT;
        app.notch(knob, (0.0, 1.0));
        *app.cx.modifiers() = Modifiers::empty();
        app.lay_out();
        assert_eq!(scroll(&mut app), 2.0 * p, "{scale}: Shift+wheel moves one strip back");
        assert_eq!(values(&mut app), v0, "{scale}: Shift+wheel over the knob changed no pan");

        // Main's fader: the wheel scrolls the row there too.
        let main = at(&mut app, MAIN, false);
        app.notch(main, (-1.0, 0.0));
        app.lay_out();
        assert_eq!(scroll(&mut app), 3.0 * p, "{scale}: a notch over Main's fader scrolls the row");
        assert_eq!(values(&mut app), v0, "{scale}: the wheel over Main changed no value");

        // A precision touchpad's lines (Windows: fractions, no pixels): a
        // whole line's worth is one strip, not one strip per event; a zero
        // event moves nothing.
        let k = first(&mut app);
        let cap = at(&mut app, k, false);
        app.notch(cap, (0.0, 0.0));
        app.notch(cap, (-0.0, 0.0));
        app.lay_out();
        assert_eq!(scroll(&mut app), 3.0 * p, "{scale}: a zero event moves nothing");
        for i in 0..10 {
            app.window(WindowEvent::MouseScroll(-0.1, 0.0));
            app.lay_out();
            let want = if i < 9 { 3.0 * p } else { 4.0 * p };
            assert_eq!(scroll(&mut app), want, "{scale}: {} tenths of a line", i + 1);
        }
        assert_eq!(values(&mut app), v0, "{scale}: the small deltas over the fader changed no value");

        // A sideways swipe of 0.6 strip from the start: the row shows whole
        // strips, strip 1 first.
        app.state(|s| s.s.mixer_scroll.set(0.0));
        app.lay_out();
        let cap = at(&mut app, 0, false);
        app.swipe(cap, (-0.6 * p, 0.0));
        app.lay_out();
        assert!((scroll(&mut app) - 0.6 * p).abs() < 1e-3, "{scale}: the swipe moved 1:1: {}", scroll(&mut app));
        assert_eq!(first(&mut app), 1, "{scale}: 0.6 strip shows strip 1 first");
        let area = app.find::<StripsArea>();
        let ax = app.cx.cache().get_bounds(area).x;
        let s1 = at(&mut app, 1, false);
        let s1x = s1.0 - control_centre(f.w, v0.0[1].0, false, false).0 * scale;
        assert!((s1x - ax).abs() < 1.0, "{scale}: strip 1 starts the row: {s1x} vs {ax}");
        assert_eq!(values(&mut app), v0, "{scale}: the swipe over the fader changed no value");

        // Past the end: the last whole strip, never beyond.
        let k = first(&mut app);
        let cap = at(&mut app, k, false);
        app.swipe(cap, (-20.0 * p, 0.0));
        app.lay_out();
        assert_eq!(scroll(&mut app), max, "{scale}: a long swipe stops at the last whole strip");
        assert_eq!(first(&mut app), n - f.shown);
        let k = first(&mut app);
        let cap = at(&mut app, k, false);
        app.notch(cap, (-1.0, 0.0));
        app.lay_out();
        assert_eq!(scroll(&mut app), max, "{scale}: a notch past the end stays at the last whole strip");
        let k = first(&mut app);
        let cap = at(&mut app, k, false);
        app.swipe(cap, (40.0 * p, 0.0));
        app.lay_out();
        assert_eq!(scroll(&mut app), 0.0, "{scale}: and back, never before the first");
        assert_eq!(values(&mut app), v0, "{scale}: no value changed");
        assert_eq!(fitv(&mut app), f);
    }
}

#[test]
fn the_wheel_over_the_track_headers_scrolls_and_never_edits() {
    in_child("swipe_tests::header_wheel_in_its_own_process");
}

/// The centre (physical px) of the first laid-out view `V` whose centre is
/// inside `outer`.
fn centre_inside<V: View>(app: &mut App, outer: BoundingBox) -> (f32, f32) {
    let c = app.cx.context();
    let all: Vec<Entity> = (&c.tree).into_iter().collect();
    let ecx = EventContext::new(c);
    let views: Vec<Entity> = all.into_iter().filter(|e| ecx.get_view_with::<V>(*e).is_some()).collect();
    let cache = app.cx.cache();
    let b = views
        .into_iter()
        .map(|e| cache.get_bounds(e))
        .find(|b| {
            let (x, y) = (b.x + b.w * 0.5, b.y + b.h * 0.5);
            b.w > 0.0 && b.h > 0.0 && x >= outer.x && x < outer.x + outer.w && y >= outer.y && y < outer.y + outer.h
        })
        .expect("the control is built and shown");
    (b.x + b.w * 0.5, b.y + b.h * 0.5)
}

/// The owner's decision (2026-12-15), as in the mixer: the wheel and a swipe
/// over any control in a track's header (the full row's fader and pan, the
/// compact row's value boxes) or Main's fader never change a value (Live
/// has no wheel adjustment on a fader or knob); over a track's control they
/// scroll the tracks as over the rest of its header, on row edges (the
/// owner's plan, item 8): a notch a row, a swipe a row each time it passes
/// half of one, never past either end; Alt+wheel there still changes the
/// track's height (R35). Over Main's header the wheel scrolls the tracks too.
#[test]
fn header_wheel_in_its_own_process() {
    use crate::views::chrome::{BoxKind, PanSlider, ValueBox, VolumeFader};
    use crate::views::main_track::MainHeader;
    if !is_child() {
        return;
    }
    let pitch = |app: &mut App, i: usize| app.state(|s| s.s.arrangement.with_untracked(|a| a.lanes[i].pitch())) as f64;
    let row0 = |app: &mut App| -> BoundingBox {
        let c = app.cx.context();
        let all: Vec<Entity> = (&c.tree).into_iter().collect();
        let ecx = EventContext::new(c);
        let e = all.into_iter().find(|e| ecx.get_view_with::<TrackRow>(*e).is_some_and(|r| r.lane() == 0)).expect("a row");
        app.cx.cache().get_bounds(e)
    };
    let value_box = |app: &mut App, kind: BoxKind| -> (f32, f32) {
        let c = app.cx.context();
        let all: Vec<Entity> = (&c.tree).into_iter().collect();
        let ecx = EventContext::new(c);
        let e = all.into_iter().find(|e| ecx.get_view_with::<ValueBox>(*e).is_some_and(|v| v.what() == (kind, 0))).expect("built");
        let b = app.cx.cache().get_bounds(e);
        assert!(b.w > 0.0 && b.h > 0.0, "the box shows: {b:?}");
        (b.x + b.w * 0.5, b.y + b.h * 0.5)
    };
    let values = |app: &mut App| {
        app.state(|s| {
            let lanes: Vec<(f32, i8)> = s.s.arrangement.with_untracked(|a| a.lanes.iter().map(|l| (l.vol_db, l.pan)).collect());
            (lanes, s.s.master_db.get_untracked())
        })
    };
    for scale in [1.0f32, 1.5] {
        let mut app = App::open(1440.0, 920.0, scale);
        // At 150%, decline the 100% pass's tracks as unsaved work.
        if app.state(|s| s.s.recovery_offer.get_untracked()) {
            app.send(AppEvent::RecoverDiscard);
        }
        while app.state(|s| s.s.arrangement.with_untracked(|a| a.lanes.len())) < 32 {
            app.send(AppEvent::Run(Action::InsertTrack));
        }
        app.state(|s| s.s.lane_scroll.set(0.0));
        app.send(AppEvent::Tick);
        app.lay_out();
        let v0 = values(&mut app);
        // Each control of track 1's header, in a full row, then a compact one.
        for compact in [false, true] {
            if compact {
                let n = app.state(|s| s.s.arrangement.with_untracked(|a| a.lanes.len()));
                for l in 0..n {
                    app.send(AppEvent::SetLaneHeight(l, 32.0));
                }
                app.send(AppEvent::Tick);
                app.lay_out();
            }
            let max = app.state(|s| s.s.lane_scroll_max.get_untracked()) as f64;
            let per = pitch(&mut app, 0);
            assert!(max > 2.0 * per, "{scale}: setup: the tracks overflow by {max} px");
            let names: &[&str] = if compact { &["pan box", "volume box"] } else { &["fader", "pan"] };
            for &name in names {
                let at = |app: &mut App| -> (f32, f32) {
                    match name {
                        "fader" => {
                            let r = row0(app);
                            centre_inside::<VolumeFader>(app, r)
                        }
                        "pan" => {
                            let r = row0(app);
                            centre_inside::<PanSlider>(app, r)
                        }
                        "pan box" => value_box(app, BoxKind::Pan),
                        _ => value_box(app, BoxKind::Volume),
                    }
                };
                let what = format!("{name} at {}%", scale * 100.0);
                app.state(|s| s.s.lane_scroll.set(0.0));
                app.lay_out();
                let p = at(&mut app);
                // Up at the top: nothing to show, nothing changes.
                app.notch(p, (0.0, 1.0));
                app.lay_out();
                assert_eq!(values(&mut app), v0, "{what}: the wheel up changed no value");
                assert_eq!(app.lanes_px(), 0.0, "{what}: a notch up at the top stays there");
                // A notch down: the tracks, one row.
                app.notch(p, (0.0, -1.0));
                app.lay_out();
                assert_eq!(values(&mut app), v0, "{what}: the wheel down changed no value");
                assert_eq!(app.lanes_px(), per, "{what}: a notch moves one row");
                // A swipe of 1.6 rows: two rows (each passes half a row).
                app.state(|s| s.s.lane_scroll.set(0.0));
                app.lay_out();
                let p = at(&mut app);
                app.swipe(p, (0.0, -(1.6 * per) as f32));
                app.lay_out();
                assert_eq!(values(&mut app), v0, "{what}: the swipe changed no value");
                assert_eq!(app.lanes_px(), per + pitch(&mut app, 1), "{what}: a swipe moves whole rows");
                // Past the end: never beyond.
                app.state(|s| s.s.lane_scroll.set(0.0));
                app.lay_out();
                let p = at(&mut app);
                app.swipe(p, (0.0, -100_000.0));
                app.lay_out();
                assert_eq!(values(&mut app), v0, "{what}: the long swipe changed no value");
                let max = app.state(|s| s.s.lane_scroll_max.get_untracked()) as f64;
                assert!(max > 2.0 * per, "{what}: the tracks overflow by {max} px");
                assert_eq!(app.lanes_px(), max, "{what}: a long swipe stops at the end");
                // Alt+wheel: track 1's height, one step (R35).
                app.state(|s| s.s.lane_scroll.set(0.0));
                app.lay_out();
                let p = at(&mut app);
                let h0 = app.heights();
                *app.cx.modifiers() = Modifiers::ALT;
                app.notch(p, (0.0, 1.0));
                *app.cx.modifiers() = Modifiers::empty();
                app.lay_out();
                let h1 = app.heights();
                assert_eq!(values(&mut app), v0, "{what}: Alt+wheel changed no value");
                assert_eq!(h1[0], h0[0] + crate::views::chrome::ROW_WHEEL_STEP, "{what}: Alt+wheel makes track 1 taller");
                assert_eq!(&h1[1..], &h0[1..], "{what}: only track 1");
                app.send(AppEvent::SetLaneHeight(0, h0[0]));
                app.lay_out();
            }
        }
        // Main's fader in the arrangement: no value either.
        let e = app.find::<MainHeader>();
        let main = app.cx.cache().get_bounds(e);
        let p = centre_inside::<VolumeFader>(&mut app, main);
        app.notch(p, (0.0, 1.0));
        app.notch(p, (0.0, -1.0));
        app.swipe(p, (0.0, -9.0));
        app.lay_out();
        assert_eq!(values(&mut app), v0, "{scale}: the wheel over Main's fader changed no value");
        app.state(|s| s.s.lane_scroll.set(0.0));
        app.lay_out();
        app.notch(p, (0.0, -1.0));
        app.lay_out();
        assert_eq!(app.lanes_px(), pitch(&mut app, 0), "{scale}: a notch over Main's header scrolls the tracks a row");
    }
}

#[test]
fn the_device_panels_knobs_keep_the_wheel() {
    in_child("swipe_tests::device_wheel_in_its_own_process");
}

/// The decided difference beside D7 (the owner, 2026-12-15): unlike the
/// faders and knobs of the headers and the mixer, the device panel's knobs
/// take the wheel on purpose, a notch one step. Don't "fix" this to match
/// Live. A device knob (VIB DEPTH), at 100% and 150%.
#[test]
fn device_wheel_in_its_own_process() {
    use crate::views::device::{knob_at, DeviceView};
    if !is_child() {
        return;
    }
    for scale in [1.0f32, 1.5] {
        let mut app = App::open(1400.0, 1000.0, scale);
        if app.state(|s| s.s.recovery_offer.get_untracked()) {
            app.send(AppEvent::RecoverDiscard);
        }
        app.send(AppEvent::SelectTrack(0, crate::edit::TrackPick::Only));
        app.state(|s| s.s.inspector.set(true));
        app.lay_out();
        let e = app.find::<DeviceView>();
        let b = app.cx.cache().get_bounds(e);
        assert!(b.w > 0.0 && b.h > 0.0, "{scale}: setup: the device panel shows: {b:?}");
        let knob = |app: &mut App| app.state(|s| knob_at(&s.s, "VIB DEPTH")).expect("VIB DEPTH");
        let ((kx, ky), v0, _) = knob(&mut app);
        let at = (b.x + kx * scale, b.y + ky * scale);
        app.notch(at, (0.0, 1.0));
        app.lay_out();
        assert_eq!(knob(&mut app).1, v0 + 1, "{scale}: a notch up is one step");
        app.notch(at, (0.0, -1.0));
        app.lay_out();
        assert_eq!(knob(&mut app).1, v0, "{scale}: a notch down takes it back");
    }
}
