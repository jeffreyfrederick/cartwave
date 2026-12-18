//! Phase C step 5 (UX D10): the open clip's loop brace in the piano roll's
//! ruler. Shown only while the clip's Loop is on; its ends and the bar
//! between them are dragged (Live 8.9: the loop brace's start and end
//! markers and the bar between them), snapped to the piano roll's grid
//! (Alt / Cmd bypasses, as for notes), clamped to the clip (0..its length,
//! or ..the loop's end at the press if that is later), start and end always
//! a grid step apart; one undo step per drag. The grid outside the loop is
//! shaded. The whole app built with no window, sent the window events a
//! mouse sends (as `loop_grab_tests`), in a process of its own.

use std::cell::RefCell;

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

use crate::state::{ClipLoop, PPQ};
use crate::views::piano_roll::{PianoRoll, CLIP_BRACE_GRAB_H, CLIP_BRACE_HELP, KEYS_W, RULER_H};
use crate::{AppEvent, AppState};

const CHILD: &str = "CARTWAVE_TEST_CLIP_BRACE_CHILD";
const W: f32 = 1440.0;
const H: f32 = 920.0;
const B: u32 = PPQ; // a beat: the grid step these tests set (1/4)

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
fn the_clip_loop_brace_drags_its_ends_and_bar_snapped_and_clamped() {
    in_child("clip_brace_tests::brace_in_its_own_process");
}

#[test]
fn the_clip_loop_brace_shows_only_while_loop_is_on_and_shades_outside() {
    in_child("clip_brace_tests::shown_in_its_own_process");
}

thread_local! {
    static SHOWN: RefCell<Option<CursorIcon>> = const { RefCell::new(None) };
}

fn shown() -> Option<CursorIcon> {
    SHOWN.with(|s| *s.borrow())
}

struct App {
    cx: BackendContext,
    ev: EventManager,
    scale: f32,
    clip: u32,
}

impl App {
    /// The app at `scale` with the first clip of track 1 open in the piano
    /// roll, its grid at 1/4 and the whole clip in view.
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
        let mut app = App { cx: BackendContext::new(cx), ev: EventManager::new(), scale, clip: 0 };
        app.cx.set_scale_factor(scale as f64);
        app.cx.set_window_size(Entity::root(), W * scale, H * scale);
        app.lay_out();
        app.send(AppEvent::Tick);
        let id = app.state(|s| s.s.arrangement.with_untracked(|a| a.clips.iter().filter(|c| c.lane == 0).min_by_key(|c| c.start_ticks).map(|c| c.id)));
        app.clip = id.expect("a clip on track 1");
        app.send(AppEvent::OpenPiano(app.clip));
        app.send(AppEvent::Tick);
        app.state(|s| s.s.piano.update(|p| p.grid = crate::notes::Grid::Quarter));
        app.lay_out();
        app
    }

    fn flush(&mut self) {
        self.ev.flush_events(self.cx.context(), |_| {});
    }

    fn lay_out(&mut self) {
        for _ in 0..3 {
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

    fn state<R>(&mut self, f: impl FnOnce(&AppState) -> R) -> R {
        f(self.cx.context().data::<AppState>())
    }

    /// The piano roll's box (logical px).
    fn roll(&mut self) -> BoundingBox {
        let s = self.scale;
        let c = self.cx.context();
        let all: Vec<Entity> = (&c.tree).into_iter().collect();
        let ecx = EventContext::new(c);
        let e = all.into_iter().find(|e| ecx.get_view_with::<PianoRoll>(*e).is_some()).expect("the piano roll is built");
        let b = self.cx.cache().get_bounds(e);
        BoundingBox { x: b.x / s, y: b.y / s, w: b.w / s, h: b.h / s }
    }

    /// Window x (logical px) of the clip's own tick `t`.
    fn x_of(&mut self, t: u32) -> f32 {
        let r = self.roll();
        let (scroll, ppt) = self.state(|s| s.s.piano.with_untracked(|p| (p.scroll_ticks, p.px_per_tick)));
        r.x + KEYS_W + ((t as f64 - scroll) * ppt) as f32
    }

    /// Px of one grid step (a beat).
    fn step_px(&mut self) -> f32 {
        self.state(|s| s.s.piano.with_untracked(|p| (B as f64 * p.px_per_tick) as f32))
    }

    fn len(&mut self) -> u32 {
        let id = self.clip;
        self.state(|s| s.s.arrangement.with_untracked(|a| a.clip(id).unwrap().len_ticks))
    }

    fn looped(&mut self) -> Option<(u32, u32)> {
        let id = self.clip;
        self.state(|s| s.s.arrangement.with_untracked(|a| a.clip(id).and_then(|c| c.looped).map(|l| (l.start, l.end))))
    }

    fn set_loop(&mut self, start: u32, end: u32) {
        let id = self.clip;
        self.state(|s| s.s.arrangement.update(|a| a.clip_mut(id).unwrap().looped = Some(ClipLoop { start, end })));
        self.send(AppEvent::Commit);
        self.lay_out();
    }

    fn steps(&mut self) -> usize {
        self.state(|s| s.history.steps().0)
    }

    fn help(&mut self) -> String {
        self.state(|s| s.s.hover_help.get_untracked())
    }

    /// The brace's y (window, logical px): `dy` down from the ruler's top.
    fn brace_y(&mut self, dy: f32) -> f32 {
        self.roll().y + dy
    }

    /// Press at (x, y), move by `dx` (in two moves), release.
    fn drag(&mut self, x: f32, y: f32, dx: f32) {
        self.point(x, y);
        self.window(WindowEvent::MouseDown(MouseButton::Left));
        self.point(x + dx * 0.5, y);
        self.point(x + dx, y);
        self.window(WindowEvent::MouseUp(MouseButton::Left));
        // Away, so the next press is not a double-click's second.
        self.point(x + dx, y + 200.0);
        self.lay_out();
    }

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

/// The pixel's brightness (r + g + b) at window (x, y) logical px.
fn lum(px: &[u8], scale: f32, x: f32, y: f32) -> u32 {
    let pw = (W * scale) as usize;
    let (x, y) = ((x * scale) as usize, (y * scale) as usize);
    let i = (y * pw + x) * 4;
    px[i] as u32 + px[i + 1] as u32 + px[i + 2] as u32
}

#[test]
fn brace_in_its_own_process() {
    if !is_child() {
        return;
    }
    for scale in [1.0f32, 1.5] {
        let mut app = App::open(scale);
        let len = app.len();
        assert!(len >= 4 * B && len.is_multiple_of(B), "{scale}: setup: the clip is {len} ticks");
        app.send(AppEvent::ToggleClipLoop);
        assert_eq!(app.looped(), Some((0, len)), "{scale}: Loop on: the whole clip");
        app.set_loop(B, 2 * B);
        let step = app.step_px();
        assert!(step >= 16.0, "{scale}: setup: a beat is {step} px");
        let y = app.brace_y(CLIP_BRACE_GRAB_H * 0.5);

        // Cursors and the hover line: resize at the ends, the hand on the bar.
        let (x0, x1) = (app.x_of(B), app.x_of(2 * B));
        app.point((x0 + x1) * 0.5, y);
        assert_eq!(shown(), Some(CursorIcon::Grab), "{scale}: over the bar");
        assert_eq!(app.help(), CLIP_BRACE_HELP, "{scale}: the bar's hover line");
        app.point(x0 + 1.0, y);
        assert_eq!(shown(), Some(CursorIcon::EwResize), "{scale}: at the start");
        app.point(x1 - 1.0, y);
        assert_eq!(shown(), Some(CursorIcon::EwResize), "{scale}: at the end");
        assert_eq!(app.help(), CLIP_BRACE_HELP, "{scale}: the end's hover line");
        // Below the brace's strip, the ruler's scrub area as before.
        let below = app.brace_y(RULER_H - 2.0);
        app.point((x0 + x1) * 0.5, below);
        assert_ne!(shown(), Some(CursorIcon::Grab), "{scale}: the scrub area is not the brace");

        // The end, 1.3 steps right: one step, snapped; one undo step.
        let u = app.steps();
        app.drag(x1, y, step * 1.3);
        assert_eq!(app.looped(), Some((B, 3 * B)), "{scale}: the end moved one grid step");
        assert_eq!(app.steps(), u + 1, "{scale}: one undo step per drag");

        // The start, 0.8 steps left: snapped to 0.
        let x0 = app.x_of(B);
        app.drag(x0, y, -step * 0.8);
        assert_eq!(app.looped(), Some((0, 3 * B)), "{scale}: the start moved to the clip's start");
        assert_eq!(app.steps(), u + 2);

        // The bar, 1.2 steps right: the region moves, its length kept.
        let mid = (app.x_of(0) + app.x_of(3 * B)) * 0.5;
        app.drag(mid, y, step * 1.2);
        assert_eq!(app.looped(), Some((B, 4 * B)), "{scale}: the bar moved the loop one step");

        // Far right and far left: clamped at the clip's end and start.
        let mid = (app.x_of(B) + app.x_of(4 * B)) * 0.5;
        app.drag(mid, y, step * 200.0);
        assert_eq!(app.looped(), Some((len - 3 * B, len)), "{scale}: clamped at the clip's end");
        let mid = (app.x_of(len - 3 * B) + app.x_of(len)) * 0.5;
        app.drag(mid, y, -step * 200.0);
        assert_eq!(app.looped(), Some((0, 3 * B)), "{scale}: clamped at the clip's start");

        // The start pushed past the end stops a grid step before it.
        let x0 = app.x_of(0);
        app.drag(x0 + 1.0, y, step * 100.0);
        assert_eq!(app.looped(), Some((2 * B, 3 * B)), "{scale}: start never meets end");
        // The end pushed before the start stops a grid step after it.
        let x1 = app.x_of(3 * B);
        app.drag(x1 - 1.0, y, -step * 100.0);
        assert_eq!(app.looped(), Some((2 * B, 3 * B)), "{scale}: end never meets start");
        // The end pushed far right: the clip's end.
        let x1 = app.x_of(3 * B);
        app.drag(x1 - 1.0, y, step * 100.0);
        assert_eq!(app.looped(), Some((2 * B, len)), "{scale}: the end stops at the clip's end");

        // Undo puts back the drag before.
        let u = app.steps();
        app.send(AppEvent::Run(crate::shortcuts::Action::Undo));
        assert_eq!(app.looped(), Some((2 * B, 3 * B)), "{scale}: Undo takes back one drag");
        assert_eq!(app.steps(), u - 1);

        // A press and release without moving: no undo step, no change.
        let u = app.steps();
        let x1 = app.x_of(3 * B);
        app.drag(x1, y, 0.0);
        assert_eq!((app.looped(), app.steps()), (Some((2 * B, 3 * B)), u), "{scale}: a click on the brace changes nothing");

        // Alt (the grid bypass; Cmd on macOS) drags the end freely.
        let bypass = if cfg!(target_os = "macos") { Modifiers::SUPER } else { Modifiers::ALT };
        *app.cx.modifiers() = bypass;
        let x1 = app.x_of(3 * B);
        app.drag(x1, y, step * 0.5);
        *app.cx.modifiers() = Modifiers::empty();
        let (s, e) = app.looped().unwrap();
        assert_eq!(s, 2 * B);
        assert!(e.abs_diff(3 * B + B / 2) <= 2, "{scale}: Alt: the end off the grid, not {e}");
    }
}

#[test]
fn shown_in_its_own_process() {
    if !is_child() {
        return;
    }
    for scale in [1.0f32, 1.5] {
        let mut app = App::open(scale);
        let len = app.len();
        // Loop off: no brace. The ruler's top before and after.
        let r = app.roll();
        let (bx, by) = ((app.x_of(B) + app.x_of(2 * B)) * 0.5, r.y + 2.0);
        let gy = r.y + RULER_H + 40.0;
        let px = app.pixels();
        let (brace_off, grid_off) = (lum(&px, scale, bx, by), lum(&px, scale, app.x_of(B / 2), gy));
        let inside_off = lum(&px, scale, app.x_of(B + B / 2), gy);

        // A press where the brace would be does nothing to the loop.
        let (y, step) = (app.brace_y(CLIP_BRACE_GRAB_H * 0.5), app.step_px());
        app.drag(bx, y, step);
        assert_eq!(app.looped(), None, "{scale}: Loop off: no brace to drag");
        app.point(bx, y);
        assert_ne!(app.help(), CLIP_BRACE_HELP, "{scale}: Loop off: no brace's hover line");

        // Loop on over beats 1..2: the brace shows; the grid before it is shaded.
        app.send(AppEvent::ToggleClipLoop);
        app.set_loop(B, 2 * B);
        let px = app.pixels();
        let (brace_on, grid_on) = (lum(&px, scale, bx, by), lum(&px, scale, app.x_of(B / 2), gy));
        assert!(brace_on.abs_diff(brace_off) > 60, "{scale}: the brace shows ({brace_off} -> {brace_on})");
        assert!(grid_on + 6 < grid_off, "{scale}: outside the loop is shaded ({grid_off} -> {grid_on})");
        // Inside the loop, the grid as before.
        let inside = lum(&px, scale, app.x_of(B + B / 2), gy);
        assert!(inside.abs_diff(inside_off) <= 3, "{scale}: inside the loop is not shaded ({inside_off} -> {inside})");
        assert!(len > 2 * B);
    }
}

/// The rule itself: a loop a shortened clip left past its end keeps that end
/// as its limit (nothing jumps at the press); the least loop is a grid step,
/// or the whole room when that is shorter.
#[test]
fn a_dragged_loop_keeps_a_later_end_and_a_grid_step() {
    use crate::notes::Grid;
    use crate::views::piano_roll::dragged_loop;
    use crate::views::ruler::BracePart;
    let l = |start, end| ClipLoop { start, end };
    let (b, g) = (B as f64, Grid::Quarter);
    // Clip 4 beats long, its loop beats 1..6 (hi: 6 beats).
    assert_eq!(dragged_loop(BracePart::Body, l(B, 6 * B), 2.0 * b, 6 * B, g, false), l(B, 6 * B));
    assert_eq!(dragged_loop(BracePart::Body, l(B, 6 * B), -b, 6 * B, g, false), l(0, 5 * B));
    assert_eq!(dragged_loop(BracePart::End, l(B, 6 * B), 3.0 * b, 6 * B, g, false), l(B, 6 * B));
    // Snapped to the nearest grid line; the bypass keeps the tick.
    assert_eq!(dragged_loop(BracePart::Start, l(0, 4 * B), 1.4 * b, 4 * B, g, false), l(B, 4 * B));
    assert_eq!(dragged_loop(BracePart::Start, l(0, 4 * B), 1.4 * b, 4 * B, g, true), l((1.4 * b).round() as u32, 4 * B));
    // A clip shorter than a grid step: the loop is the whole of it.
    assert_eq!(dragged_loop(BracePart::End, l(0, B / 2), -b, B / 2, g, false), l(0, B / 2));
    assert_eq!(dragged_loop(BracePart::Start, l(0, B / 2), b, B / 2, g, false), l(0, B / 2));
}
