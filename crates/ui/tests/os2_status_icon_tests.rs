//! OS2 (the owner's song note 5, d-2026-12-12-9): the status bar shows one
//! icon before its line, the one that matches the state: the amber warning
//! while a persistent problem stands (a click lists them), a dot for a
//! message or unsaved changes, the check only for a saved song. It showed a
//! warning and a check side by side beside "Unsaved changes". The rule, and
//! the bar drawn without a window.

use std::sync::Once;

use ui::views::statusbar::{left_icon, Icon};
use ui::{AppEvent, AppState, Signals};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

#[test]
fn one_icon_matches_the_state() {
    // (problems, message, dirty, restore offer) -> icon
    for msg in [false, true] {
        for dirty in [false, true] {
            assert_eq!(left_icon(true, msg, dirty, false), Icon::Warn, "a problem: the warning alone");
        }
    }
    assert_eq!(left_icon(false, false, false, false), Icon::Check, "saved: the check");
    assert_eq!(left_icon(false, false, true, false), Icon::Dot, "unsaved changes: a dot, never the check");
    assert_eq!(left_icon(false, true, false, false), Icon::Dot, "a message: the dot");
    assert_eq!(left_icon(false, false, false, true), Icon::Dot, "the restore offer is a question, not saved");
}

const W: f32 = 1208.0;
const H: f32 = 720.0;

struct App {
    cx: BackendContext,
    ev: EventManager,
    s: Signals,
    surfaces: [vg::Surface; 2],
}

impl App {
    fn new() -> App {
        static ENV: Once = Once::new();
        ENV.call_once(|| {
            let dir = std::env::temp_dir().join(format!("cartwave-os2-status-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::env::set_var("CARTWAVE_DATA_DIR", &dir);
        });
        let cx = ui::headless::app();
        let s = cx.data::<AppState>().s;
        let mut cx = BackendContext::new(cx);
        cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(W as u32, H as u32), 1.0);
        cx.set_window_size(Entity::root(), W, H);
        let surface = || vg::surfaces::raster_n32_premul((W as i32, H as i32)).unwrap();
        let mut app = App { cx, ev: EventManager::new(), s, surfaces: [surface(), surface()] };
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

    fn draw(&mut self) -> Vec<u8> {
        self.cx.needs_refresh(Entity::root());
        self.frame();
        let [a, b] = &mut self.surfaces;
        self.cx.draw(Entity::root(), a, b);
        let info = vg::ImageInfo::new((W as i32, H as i32), vg::ColorType::RGBA8888, vg::AlphaType::Premul, None);
        let mut px = vec![0u8; (W * H * 4.0) as usize];
        assert!(a.canvas().read_pixels(&info, &mut px, (W * 4.0) as usize, (0, 0)));
        px
    }
}

/// Per column (x) in the status bar's left 60 px: how many pixels hold the
/// message ink (`#9A9A9A`: the check's, the dot's and the text's), and
/// whether any holds the warning's amber.
fn inks(px: &[u8]) -> (Vec<usize>, Vec<bool>) {
    let (mut grey, mut amber) = (vec![0; 60], vec![false; 60]);
    for x in 0..60usize {
        for y in (H as usize - 24)..H as usize {
            let i = (y * W as usize + x) * 4;
            let (r, g, b) = (px[i] as i32, px[i + 1] as i32, px[i + 2] as i32);
            if (r - 0x9A).abs() < 24 && (g - 0x9A).abs() < 24 && (b - 0x9A).abs() < 24 {
                grey[x] += 1;
            }
            if r > 200 && (g - 0xA2).abs() < 30 && b < 100 {
                amber[x] = true;
            }
        }
    }
    (grey, amber)
}

#[test]
fn a_problem_beside_unsaved_changes_draws_the_warning_alone() {
    let mut app = App::new();
    app.s.status.set(String::new());
    app.s.dirty.set(true);
    app.s.problems.set(vec!["No audio device".into()]);
    let (grey, amber) = inks(&app.draw());
    let warn_end = amber.iter().rposition(|&a| a).expect("the warning is drawn");
    // Right after the warning (8 px on) comes the text, whose "U" starts
    // with a full-height stem; a check there starts with a 2 px stroke.
    let first = (warn_end + 1..60).find(|&x| grey[x] > 0).expect("the line after the warning");
    let stem = grey[first..first + 2].iter().max().copied().unwrap_or(0);
    assert!(stem >= 6, "a second icon after the warning: the first ink after it (x {first}) is {stem} px tall, not the U's stem; columns {grey:?}");
    app.s.problems.set(Vec::new());
    let (_, amber) = inks(&app.draw());
    assert!(!amber.contains(&true), "no problem, no warning");
}
