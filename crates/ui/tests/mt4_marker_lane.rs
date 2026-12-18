//! MT4 (batch 5 spec §2.1, §2.2, §2.5; Live 12 manual 6.5, 6.7, 6.11): the
//! time signature marker lane, driven through the whole app laid out
//! without a window, with real pointer events where a person would use the
//! pointer (press, move, release; double-click). Each edit is one undo step.

use std::sync::Once;

use ui::edit::RenameTarget;
use ui::menus::Cmd;
use ui::shortcuts::Action;
use ui::state::meter::Change;
use ui::state::{Arrangement, Clip, MenuAction, Sig, TimeSel, TICKS_PER_BAR};
use ui::views::meter_lane::{MeterCmd, LANE_H};
use ui::{AppEvent, AppState, Signals};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;

const W: f32 = 1440.0;
const H: f32 = 920.0;
const BAR: u32 = TICKS_PER_BAR;
const BEAT: u32 = BAR / 4;

struct App {
    cx: BackendContext,
    ev: EventManager,
    s: Signals,
}

fn sig(n: u8, d: u8) -> Sig {
    Sig::new(n, d).unwrap()
}

impl App {
    fn new(song: impl FnOnce(&mut Arrangement)) -> App {
        static ENV: Once = Once::new();
        ENV.call_once(|| {
            let dir = std::env::temp_dir().join(format!("cartwave-mt4-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::env::set_var("CARTWAVE_DATA_DIR", &dir);
        });
        let cx = ui::headless::app();
        let s = cx.data::<AppState>().s;
        let mut cx = BackendContext::new(cx);
        cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(W as u32, H as u32), 1.0);
        cx.set_window_size(Entity::root(), W, H);
        let mut app = App { cx, ev: EventManager::new(), s };
        // The tests share one process and one data folder: from the second
        // app on, the first one's session marker (it never quits) reads as a
        // crash, and the recovery offer would cover the lane and take its
        // clicks. These tests are about the lane, so it starts closed.
        app.s.recovery_offer.set(false);
        app.s.arrangement.update(|a| {
            let view = a.view;
            *a = Arrangement::empty();
            a.view = view;
            song(a);
        });
        app.send(AppEvent::Commit);
        app.send(AppEvent::Tick);
        app
    }

    fn frame(&mut self) {
        for _ in 0..3 {
            self.ev.flush_events(self.cx.context(), |_| {});
            self.cx.process_style_updates();
            self.cx.process_visual_updates();
        }
    }

    fn send(&mut self, e: AppEvent) {
        self.cx.context().with_current(Entity::root(), |cx| cx.emit(e));
        self.frame();
    }

    fn window(&mut self, e: WindowEvent) {
        self.cx.emit_window_event(Entity::root(), e);
        self.frame();
    }

    fn bounds_of(&mut self, id: &str) -> BoundingBox {
        let cx = self.cx.context();
        let e = EventContext::new(cx).resolve_entity_identifier(id).unwrap_or_else(|| panic!("{id}"));
        self.cx.cache().get_bounds(e)
    }

    /// Window px of `tick` in the marker lane, `dx` px right of its line.
    fn lane_point(&mut self, tick: u32, dx: f32) -> (f32, f32) {
        let b = self.bounds_of("meter-lane");
        let x = self.s.arrangement.with_untracked(|a| a.view.tick_to_x(tick as f64)) as f32;
        (b.x + x + dx, b.y + b.h * 0.5)
    }

    fn press(&mut self, (x, y): (f32, f32)) {
        self.window(WindowEvent::MouseMove(x, y));
        self.window(WindowEvent::MouseDown(MouseButton::Left));
    }

    fn release(&mut self) {
        self.window(WindowEvent::MouseUp(MouseButton::Left));
        self.send(AppEvent::Tick);
    }

    fn click(&mut self, p: (f32, f32)) {
        self.press(p);
        self.release();
    }

    fn drag(&mut self, (x, y): (f32, f32), dx: f32) {
        self.press((x, y));
        for k in 1..=4 {
            self.window(WindowEvent::MouseMove(x + dx * k as f32 / 4.0, y));
        }
        self.release();
    }

    fn changes(&self) -> Vec<(u32, Sig)> {
        self.s.arrangement.with_untracked(|a| a.meter.changes().iter().map(|c| (c.tick, c.sig)).collect())
    }

    fn type_in(&mut self, text: &str) {
        self.send(AppEvent::RenameText(text.into()));
        self.send(AppEvent::RenameCommit(false));
        self.send(AppEvent::Tick);
    }

    fn px_per_tick(&self) -> f32 {
        self.s.arrangement.with_untracked(|a| a.view.px_per_tick) as f32
    }
}

fn with_change(at: u32, s: Sig) -> impl FnOnce(&mut Arrangement) {
    move |a| a.meter.insert(Change { tick: at, sig: s })
}

#[test]
fn the_lane_shows_only_while_the_song_has_a_change() {
    let mut app = App::new(|_| {});
    assert_eq!(app.bounds_of("meter-lane").h, 0.0, "a song with no change has no lane (Live's rule)");
    let top = app.bounds_of("arrangement").y;
    app.s.arrangement.update(|a| a.meter.insert(Change { tick: 4 * BAR, sig: sig(3, 4) }));
    app.send(AppEvent::Commit);
    app.send(AppEvent::Tick);
    assert_eq!(app.bounds_of("meter-lane").h, LANE_H);
    assert_eq!(app.bounds_of("arrangement").y, top + LANE_H, "the lanes move down by the lane");
    app.send(AppEvent::Undo);
    assert_eq!(app.bounds_of("meter-lane").h, 0.0);
    assert_eq!(app.bounds_of("arrangement").y, top);
}

#[test]
fn create_menu_types_a_change_at_the_insert_marker() {
    let mut app = App::new(|a| a.insert = (4 * BAR, 0));
    app.send(AppEvent::MenuCmd(Cmd::TimeSignatureChange));
    let spec = app.s.rename.get_untracked().expect("the field opens");
    assert_eq!(spec.target, RenameTarget::NewMeterChange(4 * BAR));
    assert_eq!(spec.text, "4/4");
    assert_eq!(app.bounds_of("meter-lane").h, LANE_H, "the lane shows while a new change is typed");
    let status = app.s.status.get_untracked();
    assert!(status.starts_with("Type the new time signature, like 3/4, 6/8 or 7/8") && status.contains("bar 5"), "{status}");
    app.type_in("3/4");
    assert_eq!(app.changes(), vec![(4 * BAR, sig(3, 4))]);
    assert_eq!(app.bounds_of("meter-lane").h, LANE_H);
    app.send(AppEvent::Undo);
    assert!(app.changes().is_empty(), "one undo step");
    assert_eq!(app.bounds_of("meter-lane").h, 0.0);
    // Esc: nothing added, the lane goes again.
    app.send(AppEvent::MenuCmd(Cmd::TimeSignatureChange));
    app.send(AppEvent::RenameCancel);
    assert!(app.changes().is_empty());
    assert_eq!(app.bounds_of("meter-lane").h, 0.0);
}

#[test]
fn the_rulers_menu_has_the_item() {
    let mut app = App::new(|a| a.insert = (2 * BAR, 0));
    app.send(AppEvent::ContextMenu(ui::edit::MenuSite::Ruler, 600.0, 100.0));
    let labels: Vec<String> = app.s.menu.with_untracked(|m| m.as_ref().unwrap().items.iter().map(|i| i.label.clone()).collect());
    assert!(labels.iter().any(|l| l == "Insert Time Signature Change"), "{labels:?}");
    app.send(AppEvent::Menu(MenuAction::Meter(MeterCmd::Add)));
    assert_eq!(app.s.rename.get_untracked().map(|r| r.target), Some(RenameTarget::NewMeterChange(2 * BAR)));
    app.type_in("6 8");
    assert_eq!(app.changes(), vec![(2 * BAR, sig(6, 8))]);
}

#[test]
fn a_drag_moves_a_marker_on_the_grid_in_one_undo_step() {
    let mut app = App::new(with_change(4 * BAR, sig(3, 4)));
    let p = app.lane_point(4 * BAR, 10.0);
    let two_bars = 2.0 * BAR as f32 * app.px_per_tick();
    app.drag(p, two_bars);
    let to = app.changes()[0].0;
    // Bar 5 + two 3/4 bars' worth of 4/4 px lands on a grid line near there.
    assert!(to > 4 * BAR, "{to}");
    let grid = app.s.arrangement.with_untracked(|a| a.grid_in().round(to as i64));
    assert_eq!(grid, to as i64, "on the grid");
    assert_eq!(app.s.arrangement.with_untracked(|a| a.marker_sel), Some(to), "the dragged marker is selected");
    app.send(AppEvent::Undo);
    assert_eq!(app.changes(), vec![(4 * BAR, sig(3, 4))], "one undo step for the whole drag");
}

#[test]
fn a_drag_over_another_marker_keeps_it_and_a_drop_on_it_replaces_it() {
    let mut app = App::new(|a| {
        a.meter.insert(Change { tick: 4 * BAR, sig: sig(3, 4) });
        a.meter.insert(Change { tick: 6 * BAR, sig: sig(7, 8) });
    });
    let ppt = app.px_per_tick();
    let (x, y) = app.lane_point(4 * BAR, 10.0);
    app.press((x, y));
    // Past the 7/8 marker and back: it is still there.
    app.window(WindowEvent::MouseMove(x + 3.0 * BAR as f32 * ppt, y));
    app.window(WindowEvent::MouseMove(x + 0.5 * BAR as f32 * ppt, y));
    app.release();
    assert_eq!(app.changes().len(), 2, "{:?}", app.changes());
    assert!(app.changes().iter().any(|c| c.1 == sig(7, 8)));
    app.send(AppEvent::Undo);
    // Two presses close together are a double-click: let the toolkit's
    // double-click time pass.
    std::thread::sleep(std::time::Duration::from_millis(700));
    // Onto it: it is replaced.
    app.s.arrangement.update(|a| a.snap = ui::state::Snap::Bar);
    app.s.arrangement.update(|a| a.grid_opts.adaptive = false);
    let (x, y) = app.lane_point(4 * BAR, 10.0);
    let to6 = app.s.arrangement.with_untracked(|a| a.view.tick_to_x((6 * BAR) as f64) - a.view.tick_to_x((4 * BAR) as f64)) as f32;
    app.drag((x, y), to6);
    assert_eq!(app.changes(), vec![(6 * BAR, sig(3, 4))]);
    app.send(AppEvent::Undo);
    assert_eq!(app.changes(), vec![(4 * BAR, sig(3, 4)), (6 * BAR, sig(7, 8))]);
}

#[test]
fn keys_move_edit_and_delete_the_selected_marker() {
    let mut app = App::new(|a| {
        a.meter.insert(Change { tick: 4 * BAR, sig: sig(3, 4) });
        a.snap = ui::state::Snap::Quarter;
        a.grid_opts.adaptive = false;
    });
    let p = app.lane_point(4 * BAR, 10.0);
    app.click(p);
    assert_eq!(app.s.arrangement.with_untracked(|a| a.marker_sel), Some(4 * BAR));
    assert_eq!(app.changes(), vec![(4 * BAR, sig(3, 4))], "a click moves nothing");
    // → by the grid (a quarter), one undo step a press.
    app.send(AppEvent::Run(Action::MarkerRight));
    assert_eq!(app.changes(), vec![(4 * BAR + BEAT, sig(3, 4))]);
    app.send(AppEvent::Run(Action::MarkerLeft));
    app.send(AppEvent::Run(Action::MarkerLeft));
    assert_eq!(app.changes(), vec![(4 * BAR - BEAT, sig(3, 4))]);
    app.send(AppEvent::Undo);
    assert_eq!(app.changes(), vec![(4 * BAR, sig(3, 4))]);
    // Undo put it back, and it is still the selected marker (d-2026-12-10-61).
    assert_eq!(app.s.arrangement.with_untracked(|a| a.marker_sel), Some(4 * BAR));
    // Ctrl+R: its field.
    app.send(AppEvent::Run(Action::Rename));
    assert_eq!(app.s.rename.get_untracked().map(|r| (r.target, r.text)), Some((RenameTarget::MeterChange(4 * BAR), "3/4".into())));
    app.type_in("5/4");
    assert_eq!(app.changes(), vec![(4 * BAR, sig(5, 4))]);
    app.send(AppEvent::Undo);
    assert_eq!(app.changes(), vec![(4 * BAR, sig(3, 4))]);
    // Delete.
    app.send(AppEvent::Run(Action::Delete));
    assert!(app.changes().is_empty());
    app.send(AppEvent::Undo);
    assert_eq!(app.changes(), vec![(4 * BAR, sig(3, 4))]);
}

#[test]
fn the_songs_own_marker_is_edited_never_moved_or_deleted() {
    let mut app = App::new(with_change(4 * BAR, sig(3, 4)));
    let p = app.lane_point(0, 8.0);
    app.drag(p, 200.0);
    assert_eq!(app.changes(), vec![(4 * BAR, sig(3, 4))], "a drag doesn't move it");
    assert_eq!(app.s.arrangement.with_untracked(|a| a.marker_sel), Some(0));
    app.send(AppEvent::Run(Action::Delete));
    assert_eq!(app.changes(), vec![(4 * BAR, sig(3, 4))]);
    assert_eq!(app.s.arrangement.with_untracked(|a| a.meter.song()), sig(4, 4));
    let status = app.s.status.get_untracked();
    assert!(status.contains("can't be moved or deleted"), "{status}");
    // A double-click (two quick clicks): its field; the song's signature changes.
    std::thread::sleep(std::time::Duration::from_millis(700));
    let p = app.lane_point(0, 8.0);
    app.click(p);
    app.click(p);
    assert_eq!(app.s.rename.get_untracked().map(|r| r.target), Some(RenameTarget::MeterChange(0)));
    app.type_in("2/4");
    assert_eq!(app.s.arrangement.with_untracked(|a| a.meter.song()), sig(2, 4));
    assert_eq!(app.changes(), vec![(4 * BAR, sig(3, 4))]);
}

#[test]
fn a_clip_click_leaves_the_marker_so_delete_deletes_the_clip() {
    let mut app = App::new(|a| {
        a.meter.insert(Change { tick: 4 * BAR, sig: sig(3, 4) });
        a.clips.push(std::sync::Arc::new(Clip::new(1, 0, 0, BAR, "A".into(), Vec::new())));
        a.next_id = 2;
    });
    let p = app.lane_point(4 * BAR, 10.0);
    app.click(p);
    // A clip selected after the marker: Delete acts on the clip.
    app.s.arrangement.update(|a| a.selection = vec![1]);
    app.send(AppEvent::Run(Action::Delete));
    assert_eq!(app.changes(), vec![(4 * BAR, sig(3, 4))]);
    assert!(app.s.arrangement.with_untracked(|a| a.clips.is_empty()));
}

fn clip_at(a: &Arrangement) -> u32 {
    a.clips[0].start_ticks
}

#[test]
fn the_short_bar_fixes_move_clips_and_markers_on_every_track() {
    let at = 3 * BAR + 2 * BEAT;
    let song = |a: &mut Arrangement| {
        a.meter.insert(Change { tick: at, sig: sig(3, 4) });
        a.meter.insert(Change { tick: 8 * BAR, sig: sig(7, 8) });
        a.clips.push(std::sync::Arc::new(Clip::new(1, 2, 5 * BAR, BAR, "Later".into(), Vec::new())));
        a.next_id = 2;
    };
    let mut app = App::new(song);
    // The lane's menu on the hatch offers both fixes, in beats.
    let p = app.lane_point(3 * BAR + BEAT, 0.0);
    app.window(WindowEvent::MouseMove(p.0, p.1));
    // Hover says it in plain words (d-2026-12-10-61).
    let help = app.s.hover_help.get_untracked();
    assert!(help.starts_with("Short bar: 2 of 4 beats. The next meter starts before this bar is full."), "{help}");
    app.window(WindowEvent::MouseDown(MouseButton::Right));
    let labels: Vec<String> = app.s.menu.with_untracked(|m| m.as_ref().unwrap().items.iter().map(|i| i.label.clone()).collect());
    assert!(labels.contains(&"Complete the Short Bar (adds 2 beats at its start)".to_string()), "{labels:?}");
    assert!(labels.contains(&"Remove the Short Bar's Time (2 beats)".to_string()), "{labels:?}");
    app.send(AppEvent::CloseMenu);

    app.send(AppEvent::Menu(MenuAction::Meter(MeterCmd::CompleteShort(3 * BAR))));
    assert_eq!(app.changes(), vec![(4 * BAR, sig(3, 4)), (8 * BAR + 2 * BEAT, sig(7, 8))]);
    assert_eq!(app.s.arrangement.with_untracked(clip_at), 5 * BAR + 2 * BEAT, "the clip moved 2 beats later");
    assert!(app.s.arrangement.with_untracked(|a| a.meter.short_bars().is_empty()));
    app.send(AppEvent::Undo);
    assert_eq!(app.changes(), vec![(at, sig(3, 4)), (8 * BAR, sig(7, 8))], "one undo step");
    assert_eq!(app.s.arrangement.with_untracked(clip_at), 5 * BAR);

    app.send(AppEvent::Menu(MenuAction::Meter(MeterCmd::RemoveShort(3 * BAR))));
    assert_eq!(app.changes(), vec![(3 * BAR, sig(3, 4)), (8 * BAR - 2 * BEAT, sig(7, 8))]);
    assert_eq!(app.s.arrangement.with_untracked(clip_at), 5 * BAR - 2 * BEAT, "the clip moved 2 beats earlier");
    app.send(AppEvent::Undo);
    assert_eq!(app.changes(), vec![(at, sig(3, 4)), (8 * BAR, sig(7, 8))]);
}

#[test]
fn time_commands_move_markers() {
    let mut app = App::new(|a| {
        a.meter.insert(Change { tick: 4 * BAR, sig: sig(3, 4) });
        a.meter.insert(Change { tick: 8 * BAR, sig: sig(7, 8) });
    });
    let lanes = app.s.arrangement.with_untracked(|a| a.lanes.len());
    app.s.time_sel.set(Some(TimeSel { start: 2 * BAR, end: 3 * BAR, lane0: 0, lane1: lanes - 1 }));
    app.send(AppEvent::Run(Action::InsertSilence));
    assert_eq!(app.changes(), vec![(5 * BAR, sig(3, 4)), (9 * BAR, sig(7, 8))]);
    app.send(AppEvent::Undo);
    assert_eq!(app.changes(), vec![(4 * BAR, sig(3, 4)), (8 * BAR, sig(7, 8))], "with the clips, in one undo step");
    // Delete Time over the 3/4 change: it goes; the later one moves.
    app.s.time_sel.set(Some(TimeSel { start: 3 * BAR, end: 5 * BAR, lane0: 0, lane1: lanes - 1 }));
    app.send(AppEvent::Run(Action::DeleteTime));
    assert_eq!(app.changes(), vec![(6 * BAR, sig(7, 8))]);
    app.send(AppEvent::Undo);
    assert_eq!(app.changes(), vec![(4 * BAR, sig(3, 4)), (8 * BAR, sig(7, 8))]);
}

#[test]
fn a_dragged_clip_snaps_to_a_marker() {
    // A change off the grid (a sixteenth past bar 5) and a fixed Bar grid:
    // a clip dragged near it snaps to it (manual 6.7), not to the bar line.
    let mark = 4 * BAR + BAR / 16;
    let mut app = App::new(|a| {
        a.meter.insert(Change { tick: mark, sig: sig(3, 4) });
        a.clips.push(std::sync::Arc::new(Clip::new(1, 0, 0, BAR, "A".into(), Vec::new())));
        a.next_id = 2;
        a.snap = ui::state::Snap::Bar;
        a.grid_opts.adaptive = false;
    });
    let arr = app.bounds_of("arrangement");
    // Track 1's row is the arrangement's first (no scroll, no overview).
    let h = app.s.arrangement.with_untracked(|a| a.lanes[0].height);
    let ppt = app.px_per_tick();
    let x0 = arr.x + 20.0;
    let _ = h;
    // In its title strip (a press in the body edits notes or time).
    let y = arr.y + 10.0;
    // Its start to 2 px short of the marker.
    let dx = mark as f32 * ppt - 2.0;
    app.press((x0, y));
    for k in 1..=4 {
        app.window(WindowEvent::MouseMove(x0 + dx * k as f32 / 4.0, y));
    }
    app.release();
    assert_eq!(app.s.arrangement.with_untracked(clip_at), mark);
}
