//! PR1 (d-2026-12-13b-5, owner note 6): the piano roll's taste calls.
//! - Note names are Live's: middle C (MIDI 60) is C3 (labels only).
//! - A quiet note keeps its clip's hue and never turns gray (gray is a
//!   deactivated note in Live), on all 82 clip colors.
//! - Draw Mode draws one note per grid cell a drag crosses (Live 10.4.1),
//!   at straight and triplet grids, a fast drag skipping no cell.
//! - Over the playhead's marker the pointer is the horizontal resize cursor,
//!   and a drag there moves the playhead.
//!
//! The whole app with no window, sent the window events a mouse sends. The
//! interface tests run each in a process of their own (the model reads its
//! folders from the environment).

use std::cell::RefCell;

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;

use super::{volume_shade, KEYS_W, RULER_H};
use crate::notes::{self, Grid, Note, MAX_VOLUME};
use crate::state::PPQ;
use crate::theme::palette::{self, oklab};
use crate::theme::tokens::Rgba;
use crate::{AppEvent, AppState};

#[test]
fn middle_c_is_c3_as_live_names_it() {
    assert_eq!(notes::note_name(60), "C3", "middle C");
    assert_eq!(notes::note_name(69), "A3", "A 440");
    assert_eq!(notes::note_name(61), "C#3");
    assert_eq!(notes::note_name(0), "C-2", "the note ruler's lowest (manual 10.1)");
    assert_eq!(notes::note_name(120), "C8", "the note ruler's C8");
    assert_eq!(notes::note_name(127), "G8", "MIDI's last note");
    assert_eq!(notes::note_name(59), "B2");
}

/// OKLCh (L, C, h in degrees) of a color.
fn lch(c: Rgba) -> (f32, f32, f32) {
    let [l, a, b] = oklab(c);
    (l, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0))
}

fn hue_gap(a: f32, b: f32) -> f32 {
    let d = (a - b).abs();
    d.min(360.0 - d)
}

/// Every clip color (the 70 of the palette and the 12 older ones) at every
/// volume: the hue stays the clip's (exactly, and within 2 degrees on screen
/// where 8 bits hold a hue: chroma 0.03 and up), the chroma keeps at least half the clip's, so a quiet note
/// is a paler, darker shade of its clip, never gray; quieter is less chroma
/// and less light, step by step. Prints the quietest shade's figures.
#[test]
fn quiet_notes_keep_their_clips_hue_and_never_turn_gray() {
    let colors: Vec<u32> = palette::BASE.iter().flatten().copied().chain(palette::LEGACY).collect();
    assert_eq!(colors.len(), 82);
    let (mut worst_hue, mut worst_chroma) = (0.0f32, f32::MAX);
    println!("color    L C h (full)      L C h (volume 0)   chroma kept");
    for hex in colors {
        let c = Rgba::hex(hex);
        let full = lch(c);
        let q8 = |v: u8| {
            let s = volume_shade(c, v);
            // As the screen gets it: 8 bits a channel.
            let r = |x: f32| (x * 255.0).round() / 255.0;
            Rgba::new(r(s.r), r(s.g), r(s.b), 1.0)
        };
        let mut prev = lch(q8(0));
        for v in 0..=MAX_VOLUME {
            let s = lch(q8(v));
            if full.1 > 0.005 {
                // The shade's own hue is the clip's (the math holds it fixed).
                let exact = lch(volume_shade(c, v));
                assert!(hue_gap(exact.2, full.2) <= 0.5, "#{hex:06X} at volume {v}: hue {:.2} vs the clip's {:.2}", exact.2, full.2);
            }
            if s.1 >= 0.03 {
                // On screen too, where the chroma is enough for 8 bits to hold a hue.
                let gap = hue_gap(s.2, full.2);
                worst_hue = worst_hue.max(gap);
                assert!(gap <= 2.0, "#{hex:06X} at volume {v}: hue {:.1} on screen vs the clip's {:.1}", s.2, full.2);
            }
            let kept = s.1 / full.1.max(1e-6);
            worst_chroma = worst_chroma.min(kept);
            let exact = lch(volume_shade(c, v)).1 / full.1.max(1e-6);
            assert!(exact >= 0.495, "#{hex:06X} at volume {v}: {:.1} % of the clip's chroma", exact * 100.0);
            assert!(kept >= 0.45, "#{hex:06X} at volume {v}: {:.0} % of the clip's chroma on screen", kept * 100.0);
            if v > 0 {
                assert!(s.0 > prev.0 && s.1 >= prev.1 - 0.002, "#{hex:06X}: volume {v} isn't lighter and fuller than {}", v - 1);
            }
            prev = s;
        }
        assert_eq!(volume_shade(c, MAX_VOLUME), c, "#{hex:06X}: full volume is the clip color");
        let q = lch(q8(0));
        println!("#{hex:06X}  {:.2} {:.3} {:5.1}   {:.2} {:.3} {:5.1}   {:.0} %", full.0, full.1, full.2, q.0, q.1, q.2, 100.0 * q.1 / full.1.max(1e-6));
    }
    println!("worst hue shift {worst_hue:.2} degrees, least chroma kept {:.0} %", worst_chroma * 100.0);
}

// ───────────────────────────── On the real interface ─────────────────────────────

const CHILD: &str = "CARTWAVE_TEST_PIANO_PR1_CHILD";

fn in_child(test: &str) {
    let dir = std::env::temp_dir().join(format!("cartwave-{}-{}", test.replace("::", "-"), std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env("CARTWAVE_DATA_DIR", &dir)
        .env("CARTWAVE_AUDIO", "0")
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

thread_local! {
    static CURSOR: RefCell<Option<CursorIcon>> = const { RefCell::new(None) };
}

fn cursor() -> Option<CursorIcon> {
    CURSOR.with(|c| *c.borrow())
}

struct App {
    cx: BackendContext,
    ev: EventManager,
    scale: f32,
}

impl App {
    fn new(scale: f32) -> App {
        let mut cx = crate::headless::app();
        cx.add_global_listener(|_, event| {
            event.map(|we: &WindowEvent, _| match we {
                WindowEvent::SetCursor(c) => CURSOR.with(|v| *v.borrow_mut() = Some(*c)),
                WindowEvent::SetCursorImage(_) => CURSOR.with(|v| *v.borrow_mut() = None),
                _ => {}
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

    fn lay_out(&mut self) {
        for _ in 0..3 {
            self.cx.process_style_updates();
            self.cx.process_visual_updates();
            self.ev.flush_events(self.cx.context(), |_| {});
        }
    }

    fn send(&mut self, e: AppEvent) {
        self.cx.with_current(Entity::root(), |cx| cx.emit(e));
        self.ev.flush_events(self.cx.context(), |_| {});
    }

    fn window(&mut self, we: WindowEvent) {
        self.cx.emit_window_event(Entity::root(), we);
        self.ev.flush_events(self.cx.context(), |_| {});
    }

    fn point(&mut self, (x, y): (f32, f32)) {
        let s = self.scale;
        self.window(WindowEvent::MouseMove(x * s, y * s));
    }

    /// Press at `from`, move to `to` in `steps` even steps, release.
    fn drag(&mut self, from: (f32, f32), to: (f32, f32), steps: u32) {
        self.point(from);
        self.window(WindowEvent::MouseDown(MouseButton::Left));
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            self.point((from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t));
        }
        self.window(WindowEvent::MouseUp(MouseButton::Left));
        self.lay_out();
    }

    fn press(&mut self, at: (f32, f32)) {
        self.point(at);
        self.window(WindowEvent::MouseDown(MouseButton::Left));
    }

    /// Moves from `from` to `to` in `steps` even steps (the button as it is).
    fn glide(&mut self, from: (f32, f32), to: (f32, f32), steps: u32) {
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            self.point((from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t));
        }
    }

    fn release(&mut self) {
        self.window(WindowEvent::MouseUp(MouseButton::Left));
        self.lay_out();
    }

    /// Ctrl (Cmd on macOS) + a digit key, as the keyboard sends it.
    fn cmd_digit(&mut self, code: Code, ch: &str) {
        let m = if crate::shortcuts::MACOS { Modifiers::SUPER } else { Modifiers::CTRL };
        *self.cx.modifiers() = m;
        self.window(WindowEvent::KeyDown(code, Some(Key::Character(ch.into()))));
        self.window(WindowEvent::KeyUp(code, None));
        *self.cx.modifiers() = Modifiers::empty();
    }

    fn undo(&mut self) {
        self.send(AppEvent::Run(crate::shortcuts::Action::Undo));
        self.lay_out();
    }

    fn grid(&mut self) -> Grid {
        self.state(|s| s.s.piano.with_untracked(|p| p.grid))
    }

    fn state<R>(&mut self, f: impl FnOnce(&AppState) -> R) -> R {
        f(self.cx.context().data::<AppState>())
    }

    /// Opens the first clip with one note (C3 at beat 0), so the view
    /// centers on it, and Draw Mode as `draw` says.
    fn open(&mut self, draw: bool, grid: Grid) {
        let cid = self.state(|s| s.s.arrangement.with_untracked(|a| a.clips.iter().map(|c| c.id).min())).expect("a clip");
        self.state(|s| {
            s.s.arrangement.update(|a| {
                let c = a.clip_mut(cid).unwrap();
                c.notes = vec![Note { id: 1, start: 0, len: PPQ / 2, pitch: 60, volume: None, fx: Default::default() }];
                c.next_note_id = 2;
            })
        });
        self.send(AppEvent::Commit);
        self.send(AppEvent::OpenPiano(cid));
        self.lay_out();
        self.state(|s| s.s.piano.update(|p| {
            p.draw = draw;
            p.grid = grid;
        }));
        self.lay_out();
    }

    /// The open clip's notes as (start, len, pitch), in time order.
    fn notes(&mut self) -> Vec<(u32, u32, u8)> {
        let cid = self.state(|s| s.s.piano.with_untracked(|p| p.clip)).unwrap();
        let mut v: Vec<_> = self.state(|s| s.s.arrangement.with_untracked(|a| a.clip(cid).unwrap().notes.iter().map(|n| (n.start, n.len, n.pitch)).collect()));
        v.sort();
        v
    }

    fn roll(&mut self) -> (f32, f32, f32, f32) {
        let s = self.scale;
        let cx = EventContext::new(self.cx.context());
        let e = cx.resolve_entity_identifier("piano-roll").expect("the piano roll is open");
        let b = cx.cache.get_bounds(e);
        (b.x / s, b.y / s, b.w / s, b.h / s)
    }

    /// The window x of `tick` in the open clip, plus `dx`.
    fn x_of(&mut self, tick: f64, dx: f32) -> f32 {
        let (x0, ..) = self.roll();
        let (scroll, ppt) = self.state(|s| s.s.piano.with_untracked(|p| (p.scroll_ticks, p.px_per_tick)));
        x0 + KEYS_W + ((tick - scroll) * ppt) as f32 + dx
    }

    /// The window y of the middle of `pitch`'s row, by the hover read-out.
    fn y_of(&mut self, pitch: u8) -> f32 {
        let (x0, y0, w, h) = self.roll();
        let name = format!("{} ", notes::note_name(pitch));
        let mut hits = Vec::new();
        let mut y = y0 + 1.0;
        while y < y0 + h {
            self.point((x0 + w * 0.9, y));
            if self.state(|s| s.s.piano.with_untracked(|p| p.hover.starts_with(&name))) {
                hits.push(y);
            }
            y += 1.0;
        }
        assert!(!hits.is_empty(), "{} is in view", notes::note_name(pitch));
        (hits[0] + hits[hits.len() - 1]) * 0.5
    }
}

#[test]
fn draw_mode_draws_one_note_per_grid_cell() {
    in_child("views::piano_roll::pr1_tests::draw_in_its_own_process");
}

#[test]
fn draw_in_its_own_process() {
    if !is_child() {
        return;
    }
    for scale in [1.0f32, 1.5] {
        for grid in [Grid::Sixteenth, Grid::Eighth, Grid::EighthT, Grid::SixteenthT] {
            let mut app = App::new(scale);
            app.open(true, grid);
            let g = grid.ticks();
            let tag = format!("{} at {scale}", grid.label());
            let y = app.y_of(62);
            // From inside cell 8 to inside cell 12, in many small moves.
            let from = app.x_of((8 * g) as f64 + g as f64 * 0.3, 0.0);
            let to = app.x_of((12 * g) as f64 + g as f64 * 0.6, 0.0);
            app.drag((from, y), (to, y), 40);
            let drawn: Vec<_> = app.notes().into_iter().filter(|n| n.2 == 62).collect();
            let want: Vec<_> = (8..=12).map(|i| (i * g, g, 62u8)).collect();
            assert_eq!(drawn, want, "{tag}: one note a grid step long in each cell crossed");

            // A fast drag (one move across six cells) skips none, and the
            // pitch follows the pointer (Live's melodic drawing).
            let (y0, y1) = (app.y_of(64), app.y_of(65));
            let from = app.x_of((20 * g) as f64 + g as f64 * 0.5, 0.0);
            let to = app.x_of((26 * g) as f64 + g as f64 * 0.5, 0.0);
            app.drag((from, y0), (to, y1), 1);
            let drawn: Vec<_> = app.notes().into_iter().filter(|n| n.0 >= 20 * g && n.0 <= 26 * g).collect();
            assert_eq!(drawn.len(), 7, "{tag}: a fast drag skips no cell: {drawn:?}");
            assert_eq!(drawn[0], (20 * g, g, 64), "{tag}: the first note is on the pressed row");
            assert!(drawn[1..].iter().all(|n| n.1 == g && n.2 == 65), "{tag}: the rest on the row the pointer moved to: {drawn:?}");

            // One stroke forward and back (cells 8 to 14, then back to 10):
            // exactly one note per cell, none doubled (REVIEW PR1-2).
            let y2 = app.y_of(67);
            let at = |app: &mut App, i: u32| app.x_of((i * g) as f64 + g as f64 * 0.5, 0.0);
            let (a, b, c) = (at(&mut app, 8), at(&mut app, 14), at(&mut app, 10));
            app.press((a, y2));
            app.glide((a, y2), (b, y2), 24);
            app.glide((b, y2), (c, y2), 16);
            app.release();
            let drawn: Vec<_> = app.notes().into_iter().filter(|n| n.2 == 67).collect();
            let want: Vec<_> = (8..=14).map(|i| (i * g, g, 67u8)).collect();
            assert_eq!(drawn, want, "{tag}: forward and back in one stroke: one note per cell");

            // A stroke from an empty cell across an existing note of the same
            // pitch (cells 15 to 19 over a note at 17): no two notes of the
            // pitch overlap.
            app.state(|s| {
                let cid = s.s.piano.with_untracked(|p| p.clip).unwrap();
                s.s.arrangement.update(|a| {
                    let c = a.clip_mut(cid).unwrap();
                    let id = c.next_note_id;
                    c.notes.push(Note { id, start: 17 * g, len: g, pitch: 69, volume: None, fx: Default::default() });
                    c.next_note_id = id + 1;
                })
            });
            app.send(AppEvent::Commit);
            app.lay_out();
            let y3 = app.y_of(69);
            let (a, b) = (at(&mut app, 15), at(&mut app, 19));
            app.drag((a, y3), (b, y3), 20);
            let same: Vec<_> = app.notes().into_iter().filter(|n| n.2 == 69).collect();
            assert!(same.windows(2).all(|w| w[0].0 + w[0].1 <= w[1].0), "{tag}: no overlap at one pitch: {same:?}");
            assert_eq!(same.iter().map(|n| n.0).collect::<Vec<_>>(), (15..=19).map(|i| i * g).collect::<Vec<_>>(), "{tag}: one note per cell over the old one: {same:?}");
        }
    }
}

#[test]
fn the_playhead_marker_shows_the_resize_cursor() {
    in_child("views::piano_roll::pr1_tests::playhead_in_its_own_process");
}

#[test]
fn playhead_in_its_own_process() {
    if !is_child() {
        return;
    }
    for scale in [1.0f32, 1.5, 2.0] {
        let mut app = App::new(scale);
        app.open(false, Grid::Sixteenth);
        let clip_start = app.state(|s| {
            let cid = s.s.piano.with_untracked(|p| p.clip).unwrap();
            s.s.arrangement.with_untracked(|a| a.clip(cid).unwrap().start_ticks)
        });
        app.send(AppEvent::SetPlayhead(clip_start as f64 + PPQ as f64 * 2.0));
        app.lay_out();
        let (_, y0, ..) = app.roll();
        let x = app.x_of(PPQ as f64 * 2.0, 0.0);
        let marker_y = y0 + RULER_H - 6.0;
        // Beside the marker, in the ruler's upper part: the zoom cursor.
        app.point((x + 40.0, y0 + 4.0));
        assert_eq!(cursor(), Some(CursorIcon::ZoomIn), "at {scale}: the ruler away from the marker");
        app.point((x, marker_y));
        assert_eq!(cursor(), Some(CursorIcon::EwResize), "at {scale}: over the playhead's marker");
        let help = app.state(|s| s.s.hover_help.get_untracked());
        assert_eq!(help, super::PLAYHEAD_HELP, "at {scale}: its hover help");
        // A drag from the marker moves the playhead along.
        let to = app.x_of(PPQ as f64 * 4.0, 0.0);
        app.drag((x, marker_y), (to, marker_y), 8);
        let ph = app.state(|s| s.s.transport.with_untracked(|t| t.playhead_ticks)) - clip_start as f64;
        assert!((ph - PPQ as f64 * 4.0).abs() <= PPQ as f64 / 4.0, "at {scale}: the playhead followed the drag to beat 4: {ph}");
        // In the notes, away from the ruler: not the resize cursor.
        let y = app.y_of(60);
        app.point((x, y));
        assert_ne!(cursor(), Some(CursorIcon::EwResize), "at {scale}: the grid under the playhead keeps its own cursor");
    }
}

#[test]
fn a_draw_stroke_is_one_undo_step() {
    in_child("views::piano_roll::pr1_tests::undo_in_its_own_process");
}

#[test]
fn undo_in_its_own_process() {
    if !is_child() {
        return;
    }
    for scale in [1.0f32, 1.5] {
        let mut app = App::new(scale);
        app.open(true, Grid::Sixteenth);
        let g = Grid::Sixteenth.ticks();
        let before = app.notes();
        let y = app.y_of(62);
        let (a, b) = (app.x_of((8 * g) as f64 + 10.0, 0.0), app.x_of((13 * g) as f64 + 10.0, 0.0));
        app.drag((a, y), (b, y), 30);
        assert_eq!(app.notes().len(), before.len() + 6, "at {scale}: the stroke drew six notes");
        app.undo();
        assert_eq!(app.notes(), before, "at {scale}: one Undo takes the whole stroke away");
    }
}

#[test]
fn changing_the_grid_mid_stroke_keeps_drawing_on_the_new_grid() {
    in_child("views::piano_roll::pr1_tests::grid_change_in_its_own_process");
}

/// REVIEW PR1-1: Ctrl+2 (Widen) or Ctrl+3 (Triplet) while a Draw Mode stroke
/// is held used to spin the UI thread forever. Now the stroke goes on, each
/// new note on the new grid, a step of it long.
#[test]
fn grid_change_in_its_own_process() {
    if !is_child() {
        return;
    }
    for scale in [1.0f32, 1.5] {
        for (code, ch) in [(Code::Digit2, "2"), (Code::Digit3, "3"), (Code::Digit1, "1")] {
            let mut app = App::new(scale);
            app.open(true, Grid::Sixteenth);
            let old = Grid::Sixteenth.ticks();
            let tag = format!("Ctrl+{ch} at {scale}");
            let y = app.y_of(62);
            let a = app.x_of((old + old / 2) as f64, 0.0);
            app.press((a, y));
            app.cmd_digit(code, ch);
            let new = app.grid();
            assert_ne!(new, Grid::Sixteenth, "{tag}: the key changed the grid mid-stroke");
            let g = new.ticks();
            let b = app.x_of((8 * old) as f64 + 5.0, 0.0);
            app.glide((a, y), (b, y), 30);
            app.release();
            let drawn: Vec<_> = app.notes().into_iter().filter(|n| n.2 == 62).collect();
            assert_eq!((drawn[0].0, drawn[0].2), (old, 62), "{tag}: the pressed note (a later one may trim it): {drawn:?}");
            let later = &drawn[1..];
            assert!(!later.is_empty(), "{tag}: the stroke drew on after the change: {drawn:?}");
            assert!(later.iter().all(|n| n.0 % g == 0 && n.1 == g), "{tag}: each later note on the new grid ({g} ticks): {drawn:?}");
            let end = (8 * old + 5) / g * g;
            assert_eq!(later.last().unwrap().0, end, "{tag}: up to the pointer's cell: {drawn:?}");
        }
    }
}
