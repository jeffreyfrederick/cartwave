//! AR1 (Run 23, the owner's notes 2 and 6): the arrangement ruler's loop brace
//! is grabbed anywhere in a strip 12 px tall from the ruler's top, with the
//! horizontal resize cursor over its two ends and the grab hand over its body
//! (Live 6.6: drag an edge to move that end, the bar to move the loop); the
//! playhead marker shows the horizontal resize cursor (the manual gives it
//! none; ours, as the brace's ends). The whole app built with no window, sent
//! the window events a mouse sends (as `scrub_cursor_tests`).

use std::cell::RefCell;

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;

use crate::theme::tokens::RULER_HEIGHT;
use crate::views::ruler::{Ruler, BRACE_GRAB_H, HANDLE_H, MARKER_HELP};
use crate::{AppEvent, AppState};

const CHILD: &str = "CARTWAVE_TEST_LOOP_GRAB_CHILD";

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

#[test]
fn the_loop_brace_grabs_in_a_12_px_strip_with_its_cursors() {
    in_child("loop_grab_tests::brace_in_its_own_process");
}

#[test]
fn the_playhead_marker_shows_the_resize_cursor() {
    in_child("loop_grab_tests::marker_in_its_own_process");
}

thread_local! {
    static SHOWN: RefCell<Option<CursorIcon>> = const { RefCell::new(None) };
}

/// The icon the window was last told to show (None: an image, or nothing yet).
fn shown() -> Option<CursorIcon> {
    SHOWN.with(|s| *s.borrow())
}

struct App {
    cx: BackendContext,
    ev: EventManager,
    scale: f32,
}

impl App {
    fn open(scale: f32) -> App {
        let mut cx = crate::headless::app();
        cx.add_global_listener(|_, event| {
            event.map(|we: &WindowEvent, _| {
                let s = match we {
                    WindowEvent::SetCursor(c) => Some(*c),
                    WindowEvent::SetCursorImage(_) => None,
                    _ => return,
                };
                SHOWN.with(|v| *v.borrow_mut() = s);
            })
        });
        let mut app = App { cx: BackendContext::new(cx), ev: EventManager::new(), scale };
        app.cx.set_scale_factor(scale as f64);
        app.cx.set_window_size(Entity::root(), 1440.0 * scale, 920.0 * scale);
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
    }

    fn window(&mut self, we: WindowEvent) {
        self.cx.emit_window_event(Entity::root(), we);
        self.flush();
    }

    fn point(&mut self, x: f32, y: f32) {
        let s = self.scale;
        self.window(WindowEvent::MouseMove(x * s, y * s));
    }

    fn ruler(&mut self) -> BoundingBox {
        let s = self.scale;
        let c = self.cx.context();
        let all: Vec<Entity> = (&c.tree).into_iter().collect();
        let ecx = EventContext::new(c);
        let e = all.into_iter().find(|e| ecx.get_view_with::<Ruler>(*e).is_some()).expect("the ruler is built");
        let b = self.cx.cache().get_bounds(e);
        BoundingBox { x: b.x / s, y: b.y / s, w: b.w / s, h: b.h / s }
    }

    fn state<R>(&mut self, f: impl FnOnce(&AppState) -> R) -> R {
        f(self.cx.context().data::<AppState>())
    }

    /// Ruler-relative x (logical px) of `tick`.
    fn x_of(&mut self, tick: f64) -> f32 {
        self.state(|s| s.s.arrangement.with_untracked(|a| a.view.tick_to_x(tick))) as f32
    }

    fn the_loop(&mut self) -> (f64, f64) {
        self.state(|s| s.s.transport.with_untracked(|t| (t.loop_start_ticks, t.loop_end_ticks)))
    }

    fn help(&mut self) -> String {
        self.state(|s| s.s.hover_help.get_untracked())
    }
}

const BAR: f64 = crate::state::TICKS_PER_BAR as f64;

#[test]
fn brace_in_its_own_process() {
    if !is_child() {
        return;
    }
    for scale in [1.0f32, 1.5] {
        let mut app = App::open(scale);
        // A loop from bar 3 to bar 7, the playhead well away from it.
        app.send(AppEvent::SetLoop(2.0 * BAR, 6.0 * BAR));
        app.send(AppEvent::SetPlayhead(10.0 * BAR));
        app.lay_out();
        let r = app.ruler();
        let (x0, x1) = (app.x_of(2.0 * BAR), app.x_of(6.0 * BAR));
        assert!(x1 - x0 > 40.0, "{scale}: setup: the brace is {x0}..{x1}");
        let mid = r.x + (x0 + x1) * 0.5;

        // The whole 12 px strip: the hand over the body, the resize arrow at
        // either end, from the top down to 12 px.
        for dy in [0.5, 4.0, 8.0, 11.5, BRACE_GRAB_H] {
            let y = r.y + dy;
            app.point(mid, y);
            assert_eq!(shown(), Some(CursorIcon::Grab), "{scale}: {dy} px down over the brace's body");
            app.point(r.x + x0 + 1.0, y);
            assert_eq!(shown(), Some(CursorIcon::EwResize), "{scale}: {dy} px down at the brace's start");
            app.point(r.x + x1 - 1.0, y);
            assert_eq!(shown(), Some(CursorIcon::EwResize), "{scale}: {dy} px down at the brace's end");
        }
        // Below the strip, the ruler's own zoom cursor.
        app.point(mid, r.y + BRACE_GRAB_H + 1.5);
        assert_eq!(shown(), Some(CursorIcon::ZoomIn), "{scale}: below the grab strip");

        // A press 11 px down on the body drags the loop by two bars, its length kept.
        app.point(mid, r.y + 11.0);
        app.window(WindowEvent::MouseDown(MouseButton::Left));
        let two_bars = app.x_of(4.0 * BAR) - app.x_of(2.0 * BAR);
        app.point(mid + two_bars, r.y + 11.0);
        app.window(WindowEvent::MouseUp(MouseButton::Left));
        let (s, e) = app.the_loop();
        assert_eq!((s, e), (4.0 * BAR, 8.0 * BAR), "{scale}: dragging the body 11 px down moved the loop");

        // A press 11 px down on the start lengthens it a bar to the left
        // (after a double-click's time: two quick presses on the brace switch
        // the loop).
        std::thread::sleep(std::time::Duration::from_millis(700));
        let x0 = app.x_of(4.0 * BAR);
        app.point(r.x + x0 + 1.0, r.y + 11.0);
        app.window(WindowEvent::MouseDown(MouseButton::Left));
        app.point(r.x + x0 + 1.0 - two_bars * 0.5, r.y + 11.0);
        app.window(WindowEvent::MouseUp(MouseButton::Left));
        assert_eq!(app.the_loop(), (3.0 * BAR, 8.0 * BAR), "{scale}: dragging the start 11 px down resized the loop");

        // Review A2: Shift+press in the strip's added part (below main's 8 px)
        // still scrubs, as it did before; at 4 px down it grabs the brace.
        std::thread::sleep(std::time::Duration::from_millis(700));
        *app.cx.modifiers() = Modifiers::SHIFT;
        let mid = r.x + (app.x_of(3.0 * BAR) + app.x_of(8.0 * BAR)) * 0.5;
        app.point(mid, r.y + 10.0);
        app.window(WindowEvent::MouseDown(MouseButton::Left));
        app.window(WindowEvent::MouseUp(MouseButton::Left));
        let ph = app.state(|s| s.s.transport.with_untracked(|t| t.playhead_ticks));
        assert_eq!(app.the_loop(), (3.0 * BAR, 8.0 * BAR), "{scale}: Shift+press 10 px down left the loop alone");
        assert!((5.0 * BAR..=6.0 * BAR).contains(&ph), "{scale}: Shift+press 10 px down scrubbed: playhead {ph}");
        std::thread::sleep(std::time::Duration::from_millis(700));
        app.point(mid, r.y + 4.0);
        app.window(WindowEvent::MouseDown(MouseButton::Left));
        app.point(mid + two_bars * 0.5, r.y + 4.0);
        app.window(WindowEvent::MouseUp(MouseButton::Left));
        assert_eq!(app.the_loop(), (4.0 * BAR, 9.0 * BAR), "{scale}: Shift+drag 4 px down moved the brace");
        *app.cx.modifiers() = Modifiers::empty();
    }
}

#[test]
fn marker_in_its_own_process() {
    if !is_child() {
        return;
    }
    for scale in [1.0f32, 1.5] {
        let mut app = App::open(scale);
        // The playhead inside the loop: where the marker meets the grab
        // strip, the marker wins.
        app.send(AppEvent::SetLoop(2.0 * BAR, 6.0 * BAR));
        app.send(AppEvent::SetPlayhead(4.0 * BAR));
        app.lay_out();
        let r = app.ruler();
        let px = r.x + app.x_of(4.0 * BAR);
        let marker_top = r.y + RULER_HEIGHT - HANDLE_H;
        for (dx, y) in [(0.0, marker_top + 0.5), (-4.0, marker_top + 6.0), (4.0, r.y + RULER_HEIGHT - 2.0)] {
            app.point(px + dx, y);
            assert_eq!(shown(), Some(CursorIcon::EwResize), "{scale}: over the playhead marker at ({dx}, {})", y - r.y);
            assert_eq!(app.help(), MARKER_HELP, "{scale}: the marker's hover help");
        }
        // Above the marker, still the brace.
        app.point(px, r.y + 4.0);
        assert_eq!(shown(), Some(CursorIcon::Grab), "{scale}: above the marker, the brace's body");
        // Off the marker in the scrub band: the speaker (an image), as before.
        app.point(px + 40.0, r.y + RULER_HEIGHT - 4.0);
        assert_eq!(shown(), None, "{scale}: the scrub band beside the marker keeps the speaker");

        // Dragging the marker moves the playhead.
        app.point(px, marker_top + 6.0);
        app.window(WindowEvent::MouseDown(MouseButton::Left));
        let bar = app.x_of(5.0 * BAR) - app.x_of(4.0 * BAR);
        app.point(px + bar, marker_top + 6.0);
        app.window(WindowEvent::MouseUp(MouseButton::Left));
        let ph = app.state(|s| s.s.transport.with_untracked(|t| t.playhead_ticks));
        assert!((ph - 5.0 * BAR).abs() < BAR / 4.0, "{scale}: the marker dragged one bar: playhead {ph}");
    }
}
