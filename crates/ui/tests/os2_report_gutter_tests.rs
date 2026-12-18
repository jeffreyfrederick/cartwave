//! OS2 (the owner's song note 2, d-2026-12-12-9): Show me ▸ Details… (the
//! checker's report) scrolls when it has more rows than its 360 px, and its
//! scrollbar never draws over a row's Go to. As on the new-project screen
//! (NP1): while the body scrolls, its right edge keeps a 12 px gutter (the
//! toolkit's 8 px bar and 4 px); when it doesn't, there is no gutter. The
//! whole app, laid out without a window, at 100 % and 150 % in the smallest
//! window, and the Go to under a real click.

use std::sync::{Mutex, Once};

use ui::state::{Arrangement, Target, TICKS_PER_BAR};
use ui::views::report;
use ui::{AppEvent, AppState, Signals};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;

/// The smallest window (UX.md).
const W: f32 = 1208.0;
const H: f32 = 720.0;
/// The toolkit's vertical scrollbar (logical px), at the scrolling part's right edge.
const BAR: f32 = 8.0;

static ONE: Mutex<()> = Mutex::new(());

struct App {
    cx: BackendContext,
    ev: EventManager,
    s: Signals,
}

fn note(id: u32, start: u32, pitch: u8) -> ui::notes::Note {
    ui::notes::Note { id, start, len: 480, pitch, volume: None, fx: Default::default() }
}

impl App {
    /// NES, a chord in each of `chords` one-bar clips on Pulse 1 (each a
    /// mark with a Go to), the report open, at display scale `k`.
    fn new(chords: u32, k: f32) -> App {
        // A fresh data folder for each app (callers hold `ONE`): an earlier
        // app's autosave would put the restore offer over the report.
        static ENV: Once = Once::new();
        let dir = std::env::temp_dir().join(format!("cartwave-os2-{}", std::process::id()));
        ENV.call_once(|| std::env::set_var("CARTWAVE_DATA_DIR", &dir));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cx = ui::headless::app();
        let s = cx.data::<AppState>().s;
        let mut cx = BackendContext::new(cx);
        cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(W as u32, H as u32), 1.0);
        cx.set_scale_factor(k as f64);
        cx.set_window_size(Entity::root(), W * k, H * k);
        let mut app = App { cx, ev: EventManager::new(), s };
        app.send(AppEvent::SetProfile(Target::Nes2A03));
        app.s.arrangement.update(|a| {
            *a = Arrangement::empty();
            for b in 0..chords {
                let id = a.add_clip(0, b * TICKS_PER_BAR, TICKS_PER_BAR);
                let c = a.clip_mut(id).unwrap();
                c.notes = vec![note(1, 0, 60), note(2, 0, 64), note(3, 0, 67)];
                c.next_note_id = 4;
            }
        });
        app.send(AppEvent::Commit);
        app.send(AppEvent::Tick);
        app.settle();
        app.send(AppEvent::ReportOpen);
        app.send(AppEvent::Tick);
        app
    }

    /// Ticks until the check stops changing: the ROM's CPU measure lands
    /// from a worker (RB1) and rebuilds the report, which would swallow a
    /// press that straddles it.
    fn settle(&mut self) {
        let (mut last, mut same) = (0usize, 0);
        for _ in 0..500 {
            self.send(AppEvent::Tick);
            let now = std::sync::Arc::as_ptr(&self.s.checked.get_untracked()) as usize;
            same = if now == last { same + 1 } else { 0 };
            last = now;
            if same >= 15 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the check never settled");
    }

    fn frame(&mut self) {
        for _ in 0..4 {
            self.ev.flush_events(self.cx.context(), |_| {});
            self.cx.process_style_updates();
            self.cx.process_visual_updates();
        }
    }

    fn send(&mut self, e: AppEvent) {
        self.cx.context().with_current(Entity::root(), |cx| cx.emit(e));
        self.frame();
    }

    fn bounds(&mut self, id: &str) -> Option<BoundingBox> {
        let cx = self.cx.context();
        let e = EventContext::new(cx).resolve_entity_identifier(id)?;
        let b = self.cx.cache().get_bounds(e);
        (b.w > 0.0 && b.h > 0.0).then_some(b)
    }

    /// The Go to buttons' ids, in row order.
    fn go_tos(&mut self) -> Vec<String> {
        let s = self.s;
        let list = s.arrangement.with_untracked(|a| s.checked.with_untracked(|c| ui::checker::panel::rows(a, c)));
        list.iter().filter(|r| r.can_jump).map(|r| report::go_to_id(r.index)).collect()
    }

    fn click(&mut self, (x, y): (f32, f32)) {
        // The pointer arrives first (a person's hand moves before it presses).
        self.cx.emit_window_event(Entity::root(), WindowEvent::MouseMove(x, y));
        self.frame();
        for e in [WindowEvent::MouseDown(MouseButton::Left), WindowEvent::MouseUp(MouseButton::Left)] {
            self.cx.emit_window_event(Entity::root(), WindowEvent::MouseMove(x, y));
            self.cx.emit_window_event(Entity::root(), e);
            self.frame();
        }
    }
}

/// Every Go to ends left of the scrollbar, with the gutter's 4 px between
/// them, when the body scrolls; with no gutter otherwise. Returns whether
/// it scrolls.
fn clear_of_the_bar(chords: u32, k: f32) -> bool {
    let mut app = App::new(chords, k);
    let go = app.go_tos();
    assert!(go.len() >= chords as usize, "{chords} chords, {} Go to", go.len());
    let sv = app.bounds(report::SCROLL).expect("the report's scrolling part");
    let body = app.bounds(report::BODY).expect("the report's body");
    let scrolls = body.h > sv.h + 1.0;
    let bar_left = sv.x + sv.w - BAR * k;
    for id in &go {
        let b = app.bounds(id).unwrap_or_else(|| panic!("{id} laid out"));
        if scrolls {
            assert!(
                b.x + b.w <= bar_left - 4.0 * k + 1.0,
                "{chords} chords at {k}: {id} ends at {} under the scrollbar from {bar_left}",
                b.x + b.w
            );
        } else {
            assert!((sv.x + sv.w - (b.x + b.w)).abs() <= 1.5, "{chords} chords at {k}: no scrolling, {id} ends on the panel's content edge");
        }
    }
    scrolls
}

#[test]
fn a_report_that_scrolls_keeps_every_go_to_clear_of_the_scrollbar() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for k in [1.0, 1.5] {
        assert!(clear_of_the_bar(16, k), "16 rows scroll at {k}");
    }
}

/// Nearly every song's report scrolls (one note gives four rows and the
/// hardware facts: 565 px in 360), so the no-scrolling case is the rule's:
/// a body that fits its scrolling part keeps no gutter.
#[test]
fn a_body_that_fits_keeps_no_gutter() {
    assert_eq!(report::gutter(300.0, 360.0), 0.0);
    assert_eq!(report::gutter(360.4, 360.0), 0.0, "half a pixel of rounding is no scrolling");
    assert_eq!(report::gutter(361.0, 360.0), ui::views::new_project::GUTTER);
    assert_eq!(ui::views::new_project::GUTTER, 12.0, "the toolkit's 8 px bar and 4 px");
}

/// A click at a Go to's right edge (where the bar was) still goes to it:
/// the report closes and the clip opens in the piano roll.
#[test]
fn a_click_on_a_go_tos_right_edge_while_scrolling_goes_to_it() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::new(16, 1.0);
    // A row whose Go to opens a note (a chord's), in the visible part.
    let s = app.s;
    let list = s.arrangement.with_untracked(|a| s.checked.with_untracked(|c| ui::checker::panel::rows(a, c)));
    let sv = app.bounds(report::SCROLL).unwrap();
    let b = list
        .iter()
        .filter(|r| r.can_jump && s.checked.with_untracked(|c| ui::checker::panel::jump_of(c, r.index)).is_some_and(|j| j.note.is_some()))
        .filter_map(|r| app.bounds(&report::go_to_id(r.index)))
        .find(|b| b.y >= sv.y && b.y + b.h <= sv.y + sv.h)
        .expect("a visible row that goes to a note");
    app.click((b.x + b.w - 2.0, b.y + b.h * 0.5));
    assert!(!app.s.report_open.get_untracked(), "Go to closes the report");
    assert!(app.s.piano_open.get_untracked(), "Go to opens the note's clip in the piano roll");
}

/// The state file's names for the report's parts are the view's ids.
#[test]
fn the_state_files_report_regions_are_the_views_ids() {
    let r = ui::state_out::REPORT_REGIONS;
    assert_eq!(r[0], report::SCROLL);
    for (i, id) in r[1..].iter().enumerate() {
        assert_eq!(*id, report::go_to_id(i));
    }
}
