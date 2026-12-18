//! MS10 on the real interface (the whole app built with no window, as
//! `arr_view_tests`; each test in a process of its own):
//! - the song's step 4.1: with the bottom panel open at the default window
//!   (the same room under the menu bar on every platform: `default_window_h`),
//!   the first four track rows (Melody, Harmony, Bass, Drums) fit above it;
//! - a click in a lane lights that track's header, and Delete still doesn't
//!   delete the track (MS9's rule);
//! - a Studio only part inserted by role has the role's colour.

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;

use crate::shortcuts::Action;
use crate::state::FOUR_ROWS_H;
use crate::{AppEvent, AppState};

const CHILD: &str = "CARTWAVE_TEST_MS10_CHILD";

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

struct App {
    cx: BackendContext,
    ev: EventManager,
}

impl App {
    /// The app (the demo song) in a `w` x `h` logical px window.
    fn open(w: f32, h: f32) -> App {
        let mut app = App { cx: BackendContext::new(crate::headless::app()), ev: EventManager::new() };
        app.cx.set_scale_factor(1.0);
        app.cx.set_window_size(Entity::root(), w, h);
        app.lay_out();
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

    fn tick(&mut self) {
        self.send(AppEvent::Tick);
        self.send(AppEvent::Tick);
    }

    fn state<R>(&mut self, f: impl FnOnce(&AppState) -> R) -> R {
        f(self.cx.context().data::<AppState>())
    }
}

#[test]
fn four_rows_fit_above_the_open_panel_at_the_default_window() {
    in_child("ms10_app_tests::fit_in_its_own_process");
}

#[test]
fn fit_in_its_own_process() {
    if !is_child() {
        return;
    }
    // The default window as the app opens it here (1440x920 under the
    // in-window menu bar: 948 on Linux, 920 on Windows and macOS, whose
    // system draws the bar), the Studio side (no banner), the Overview on
    // (the default).
    let mut app = App::open(1440.0, crate::default_window_h());
    app.send(AppEvent::SetSide(crate::parts::Side::Studio));
    let id = app.state(|s| s.s.arrangement.with_untracked(|a| a.clips.iter().find(|c| c.lane == 0).map(|c| c.id)));
    let id = id.expect("the demo song has a clip on its first track");
    app.state(|s| s.s.arrangement.update(|a| a.selection = vec![id]));
    app.tick();
    assert!(app.state(|s| s.s.inspector.get_untracked()), "setup: a selected clip opens the bottom panel");
    let (view, panel) = app.state(|s| (s.lane_viewport_h(), s.s.inspector_h.get_untracked()));
    // Item 8 (option B): the tracks scroll, so the time bar's band is under
    // them; four rows' contents show whole above it (the fourth's hairline
    // in the band's top inset) over a panel with 4 px above its box.
    assert!(view >= FOUR_ROWS_H - crate::state::ROW_HAIRLINE, "the lanes {view} px above a {panel} px panel: four rows need {FOUR_ROWS_H}");
    assert_eq!(panel, crate::theme::tokens::DEVICE_H + 4.0, "the panel gives the band: 4 px above the box");
    assert!(panel >= crate::theme::tokens::DEVICE_H + 4.0, "the device box stays whole, 4 px above it: {panel}");
    // A tall window keeps the whole panel (its 12 px above the box), and
    // takes the room the last whole row leaves under the box (option A, the
    // owner's plan, item 9 follow-up): the tracks end on a row edge right
    // above the band.
    app.cx.set_window_size(Entity::root(), 1440.0, 1200.0);
    app.lay_out();
    app.tick();
    let (panel, pad, band) = app.state(|s| (s.s.inspector_h.get_untracked(), s.s.inspector_pad_top.get_untracked(), s.s.lane_band_h.get_untracked()));
    assert!(panel >= crate::theme::tokens::DEVICE_PANE_H, "the whole panel: {panel}");
    assert_eq!(pad, 12.0, "12 px above the box: the leftover goes under it");
    assert_eq!(band, crate::views::arrangement::LANE_BAR_GUTTER, "no gap under the tracks: only the time bar's band");
}

#[test]
fn a_lane_click_lights_the_header_and_delete_keeps_the_track() {
    in_child("ms10_app_tests::lit_in_its_own_process");
}

#[test]
fn lit_in_its_own_process() {
    if !is_child() {
        return;
    }
    let mut app = App::open(1440.0, crate::default_window_h());
    app.send(AppEvent::Run(Action::Escape));
    app.tick();
    assert_eq!(app.state(|s| s.s.lit_track.get_untracked()), None, "nothing clicked: no header lit");
    let n = app.state(|s| s.s.arrangement.with_untracked(|a| a.lanes.len()));
    // A click in track 3's empty lane (the release of a click with no drag).
    app.send(AppEvent::SetInsert(0, 2));
    app.tick();
    assert_eq!(app.state(|s| s.s.lit_track.get_untracked()), Some(2), "the clicked track's header is lit");
    assert!(app.state(|s| s.s.arrangement.with_untracked(|a| a.track_sel.is_empty())), "lit, not selected (MS9)");
    // Delete after the lane click: no track goes.
    app.send(AppEvent::Run(Action::Delete));
    app.tick();
    assert_eq!(app.state(|s| s.s.arrangement.with_untracked(|a| a.lanes.len())), n, "Delete after a lane click deleted a track");
    // Up / Down move the insert marker, and the light with it; Esc puts it out.
    app.send(AppEvent::SetInsert(0, 1));
    app.tick();
    assert_eq!(app.state(|s| s.s.lit_track.get_untracked()), Some(1));
    app.send(AppEvent::Run(Action::Escape));
    app.tick();
    assert_eq!(app.state(|s| s.s.lit_track.get_untracked()), None, "Esc puts the light out");
}

#[test]
fn a_studio_only_part_inserted_by_role_has_the_role_colour() {
    in_child("ms10_app_tests::colour_in_its_own_process");
}

#[test]
fn colour_in_its_own_process() {
    if !is_child() {
        return;
    }
    let mut app = App::open(1440.0, crate::default_window_h());
    let pulse = app.state(|s| s.s.arrangement.with_untracked(|a| a.lanes.iter().position(|l| l.voice == chip::voice::VoiceKind::Pulse)));
    let pulse = pulse.expect("the demo song has a pulse part");
    app.state(|s| {
        s.s.arrangement.update(|a| {
            a.selection.clear();
            a.track_sel = vec![pulse];
            a.insert.1 = pulse;
        })
    });
    app.tick();
    // Pulse parts until one finds no free pulse voice: a Studio only part.
    let mut studio = None;
    for _ in 0..4 {
        app.send(AppEvent::Run(Action::InsertTrack));
        let (i, chan) = app.state(|s| s.s.arrangement.with_untracked(|a| (a.track_sel[0], a.lanes[a.track_sel[0]].channel)));
        if chan.is_none() {
            studio = Some(i);
            break;
        }
    }
    let i = studio.expect("setup: four pulse inserts found no Studio only part");
    let (name, colour) = app.state(|s| s.s.arrangement.with_untracked(|a| (a.lanes[i].name.clone(), a.lanes[i].color)));
    let role = crate::voices::role_of_kind(chip::voice::VoiceKind::Pulse);
    assert!(name.starts_with(role.name()), "named by its role: {name}");
    assert_eq!(Some(colour), role.colour(), "{name}: the role's colour");
}

#[test]
fn with_tall_rows_the_panel_takes_the_leftover_under_its_box() {
    in_child("ms10_app_tests::tall_rows_in_its_own_process");
}

/// Option A (the owner's plan, item 9 follow-up): rows taller than four
/// fit (84 px here) leave room under the last whole row above the open
/// panel; the panel grows by it, under the device box (4 px stay above the
/// box), so the tracks end on a row edge right above the band and Main.
#[test]
fn tall_rows_in_its_own_process() {
    if !is_child() {
        return;
    }
    let mut app = App::open(1440.0, crate::default_window_h());
    app.send(AppEvent::SetSide(crate::parts::Side::Studio));
    let n = app.state(|s| s.s.arrangement.with_untracked(|a| a.lanes.len()));
    for l in 0..n {
        app.send(AppEvent::SetLaneHeight(l, 84.0));
    }
    let id = app.state(|s| s.s.arrangement.with_untracked(|a| a.clips.iter().find(|c| c.lane == 0).map(|c| c.id)));
    app.state(|s| s.s.arrangement.update(|a| a.selection = vec![id.expect("a clip on track 1")]));
    app.tick();
    app.tick();
    let (panel, pad, band, view) = app.state(|s| {
        (s.s.inspector_h.get_untracked(), s.s.inspector_pad_top.get_untracked(), s.s.lane_band_h.get_untracked(), s.lane_viewport_h())
    });
    assert_eq!(band, crate::views::arrangement::LANE_BAR_GUTTER, "no gap under the tracks");
    assert_eq!(view, 3.0 * 85.0, "three whole 84 px rows show");
    assert_eq!(pad, 4.0, "4 px above the device box, as with 72 px rows");
    // The rows had 291 px above the band; three 85 px rows take 255.
    assert_eq!(panel, crate::theme::tokens::DEVICE_H + 4.0 + 36.0, "the panel takes the 36 px under its box");
}
