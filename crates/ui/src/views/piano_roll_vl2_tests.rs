//! VL2 (Run 22 §2): the volume lane as the Live 12 manual has it
//! (10.5.12 "Editing Velocities", 10.5.12.1 "Drawing Velocities").
//! - Notes (and their bars) are shaded by volume, as Live shows velocity by
//!   the saturation of the note's colour: one shade per NES volume step.
//! - The hovered bar lights clearly (d-2026-12-13-5), measured as contrast.
//! - The bars of several selected notes move together, each clamped at 0
//!   and 15, so bars dragged to an end meet there.
//! - Draw Mode draws across the bars: the notes in each grid division
//!   crossed (only the selected ones when any is), every note under the
//!   pointer with the grid bypassed; the line key draws a straight ramp,
//!   Shift makes it flat.
//! - Each gesture is one undo step.
//!
//! Pixels at 100 % and 150 %; gestures as window events on the whole app
//! (no window), each in a process of its own.

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::{Entity, EventContext, Modifiers, MouseButton, WindowEvent};

use super::*;
use crate::AppState;

// ── Pure rules ─────────────────────────────────────────────────────────

fn n(id: u32, start: u32, pitch: u8, volume: Option<u8>) -> Note {
    Note { id, start, len: PPQ / 4, pitch, volume, fx: Default::default() }
}

fn vols(notes: &[Note]) -> Vec<Option<u8>> {
    notes.iter().map(|n| n.volume).collect()
}

#[test]
fn several_bars_move_together_and_meet_at_an_end() {
    let mut v = vec![n(1, 0, 60, Some(4)), n(2, PPQ, 62, Some(9)), n(3, 2 * PPQ, 64, None), n(4, 3 * PPQ, 65, Some(1))];
    // Up 2: each keeps its distance; the one following the track's 12 gets its own.
    nudge_volumes(&mut v, &[1, 2, 3], 2, 12);
    assert_eq!(vols(&v), [Some(6), Some(11), Some(14), Some(1)]);
    // Up far: all at 15; then down 3: they move as one (Live: "drag them up
    // or down to either maximum or minimum velocity, and then adjust").
    nudge_volumes(&mut v, &[1, 2, 3], 20, 12);
    assert_eq!(vols(&v), [Some(15), Some(15), Some(15), Some(1)]);
    nudge_volumes(&mut v, &[1, 2, 3], -3, 12);
    assert_eq!(vols(&v), [Some(12), Some(12), Some(12), Some(1)]);
    nudge_volumes(&mut v, &[1, 2, 3], -40, 12);
    assert_eq!(vols(&v), [Some(0), Some(0), Some(0), Some(1)]);
}

#[test]
fn draw_mode_sets_every_note_in_the_grid_division_or_only_the_selected() {
    // A chord of three on beat 1, one note on beat 2 (sixteenths; grid a beat).
    let chord = || vec![n(1, 0, 60, None), n(2, 0, 64, Some(3)), n(3, PPQ / 4, 67, Some(5)), n(4, PPQ, 60, Some(7))];
    let mut v = chord();
    draw_volumes(&mut v, TICKS_PER_BAR, (10.0, 9), (10.0, 9), Some(PPQ), 0.0, &[]);
    assert_eq!(vols(&v), [Some(9), Some(9), Some(9), Some(7)], "the whole division, nothing else");
    let mut v = chord();
    draw_volumes(&mut v, TICKS_PER_BAR, (10.0, 9), (10.0, 9), Some(PPQ), 0.0, &[2, 4]);
    assert_eq!(vols(&v), [None, Some(9), Some(5), Some(7)], "only the selected ones");
    // Grid bypassed: the notes under the pointer (by their span) only.
    let mut v = chord();
    draw_volumes(&mut v, TICKS_PER_BAR, (10.0, 2), (10.0, 2), None, 0.0, &[]);
    assert_eq!(vols(&v), [Some(2), Some(2), Some(5), Some(7)]);
    // The targets a hover lights are the ones a press sets.
    assert_eq!(lane_targets(&chord(), TICKS_PER_BAR, 10.0, Some(PPQ), 0.0, &[]), [1, 2, 3]);
}

#[test]
fn a_fast_stroke_across_the_bars_skips_none() {
    // Eight eighth notes; one stroke step from the first to the last, 0 to 14.
    let mut v: Vec<Note> = (0..8).map(|i| n(i + 1, i * PPQ / 2, 60, None)).collect();
    let last = (7 * PPQ / 2) as f64 + 1.0;
    draw_volumes(&mut v, TICKS_PER_BAR, (1.0, 0), (last, 14), Some(PPQ / 2), 0.0, &[]);
    assert_eq!(vols(&v), [0, 2, 4, 6, 8, 10, 12, 14].map(Some));
    // A note outside the clip is never touched.
    let mut v = vec![n(1, 0, 60, None), n(2, TICKS_PER_BAR, 60, None)];
    draw_volumes(&mut v, TICKS_PER_BAR, (0.0, 3), (TICKS_PER_BAR as f64 + 10.0, 3), Some(PPQ), 0.0, &[]);
    assert_eq!(vols(&v), [Some(3), None]);
}

#[test]
fn the_line_key_draws_a_straight_ramp_that_can_shrink_and_shift_makes_it_flat() {
    let notes = || -> Vec<Note> { (0..5).map(|i| n(i + 1, i * PPQ, 60, Some(8))).collect() };
    let origins: Vec<(u32, Option<u8>)> = notes().iter().map(|n| (n.id, n.volume)).collect();
    let mut v = notes();
    // From the first note's start at 3 to the last's at 15: 3, 6, 9, 12, 15.
    line_volumes(&mut v, TICKS_PER_BAR * 2, (0.0, 3), ((4 * PPQ) as f64, 15), 0.0, &[], &origins);
    assert_eq!(vols(&v), [3, 6, 9, 12, 15].map(Some));
    // Back to the third: the last two have their volumes again.
    line_volumes(&mut v, TICKS_PER_BAR * 2, (0.0, 3), ((2 * PPQ) as f64, 15), 0.0, &[], &origins);
    assert_eq!(vols(&v), [Some(3), Some(9), Some(15), Some(8), Some(8)]);
    // Flat (Shift): the press's volume all along.
    line_volumes(&mut v, TICKS_PER_BAR * 2, (0.0, 3), ((4 * PPQ) as f64, 3), 0.0, &[], &origins);
    assert_eq!(vols(&v), [Some(3); 5]);
    // A press a little after a note's start (on its bar) still takes that note.
    let mut v = notes();
    line_volumes(&mut v, TICKS_PER_BAR * 2, (20.0, 0), ((4 * PPQ) as f64, 12), 30.0, &[], &origins);
    assert_eq!(v[0].volume, Some(0));
}

// ── Pixels ─────────────────────────────────────────────────────────────

const W: f32 = 640.0;
const H: f32 = 360.0;
const COLOR: u32 = 0x4FB8C9;

/// Notes 1..=n_vols, a beat apart from beat 2 on one pitch, with volumes
/// `vols`; `hot` under the pointer. Pixels at scale `s`, width, map, clip.
fn paint(s: f32, color: u32, vols: &[u8], sel: &[u32], hot: Option<u32>) -> (Vec<u8>, i32, Map, Clip) {
    let mut a = crate::state::Arrangement::empty();
    let id = a.add_clip(0, 0, TICKS_PER_BAR * 2);
    let clip = a.clip_mut(id).unwrap();
    clip.notes = vols.iter().enumerate().map(|(i, &v)| Note { id: i as u32 + 1, start: (i as u32 + 1) * PPQ, len: PPQ / 2, pitch: 64, volume: Some(v), fx: Default::default() }).collect();
    clip.next_note_id = vols.len() as u32 + 1;
    let clip = a.clip(id).unwrap().clone();
    let kind = RowKind::for_lane(0);
    let p = PianoState { top: (kind.row_of(64) as f32 - 8.0).max(0.0), sel: sel.to_vec(), lane_volume: 12, ..Default::default() };
    let m = Map::new(&p, Geo::new(W, H, Chan(0)), kind, note_rows(&clip, kind), clip.len_ticks);
    let (w, h) = ((W * s) as i32, (H * s) as i32);
    let mut surface = vg::surfaces::raster_n32_premul((w, h)).unwrap();
    let c = surface.canvas();
    c.clear(vg::Color::from_rgb(14, 14, 14));
    draw_notes(c, s, &m, (&clip, None), Rgba::hex(color), &p, &[], &|_| true);
    if let Some(id) = hot {
        draw_hot(c, s, &m, &clip, id, 12);
    }
    let info = vg::ImageInfo::new((w, h), vg::ColorType::RGBA8888, vg::AlphaType::Premul, None);
    let mut px = vec![0u8; (w * h * 4) as usize];
    assert!(c.read_pixels(&info, &mut px, (w * 4) as usize, (0, 0)));
    drop(surface);
    (px, w, m, clip)
}

/// Mean colour (0..255 each) in rect `r`, shrunk by `inset` device px.
fn mean_rgb(px: &[u8], w: i32, r: vg::Rect, inset: f32) -> [f32; 3] {
    let (mut sum, mut k) = ([0.0f32; 3], 0.0f32);
    for y in (r.top + inset) as i32..(r.bottom - inset) as i32 {
        for x in (r.left + inset) as i32..(r.right - inset) as i32 {
            let i = ((y * w + x) * 4) as usize;
            for c in 0..3 {
                sum[c] += px[i + c] as f32;
            }
            k += 1.0;
        }
    }
    sum.map(|v| v / k.max(1.0))
}

/// WCAG relative luminance of an sRGB colour (0..255).
fn luminance(c: [f32; 3]) -> f32 {
    let lin = |v: f32| {
        let v = v / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

/// WCAG contrast ratio of two colours (1..21).
fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Saturation as chroma (max - min channel, 0..255).
fn chroma(c: [f32; 3]) -> f32 {
    c.iter().cloned().fold(f32::MIN, f32::max) - c.iter().cloned().fold(f32::MAX, f32::min)
}

fn rgb(c: Rgba) -> [f32; 3] {
    [c.r * 255.0, c.g * 255.0, c.b * 255.0]
}

#[test]
fn every_volume_step_is_its_own_shade_and_quiet_is_plainly_less_saturated() {
    for (name, hex) in crate::state::PALETTE {
        let shades: Vec<[f32; 3]> = (0..=notes::MAX_VOLUME).map(|v| rgb(volume_shade(Rgba::hex(hex), v))).collect();
        for v in 1..shades.len() {
            assert!(chroma(shades[v]) >= chroma(shades[v - 1]), "{name}: chroma falls from {} to {v}", v - 1);
            assert!(luminance(shades[v]) > luminance(shades[v - 1]), "{name}: {} and {v} look alike", v - 1);
        }
        assert_eq!(rgb(volume_shade(Rgba::hex(hex), 15)), rgb(Rgba::hex(hex)), "{name}: full volume is the track colour");
        // Silent vs full: less saturated (the rising check above) but never
        // grey: it keeps a good part of the clip's color, as Live (grey means
        // deactivated; owner, d-2026-12-13b-5, replacing VL2's quarter cap),
        // and a plain step in light (WCAG ratio), off the grid's dark rows.
        let (lo, hi) = (shades[0], shades[15]);
        assert!(chroma(lo) >= 0.35 * chroma(hi) - 1.0, "{name}: silent chroma {} vs {}", chroma(lo), chroma(hi));
        assert!(contrast(lo, hi) >= 2.0, "{name}: silent vs full {:.2}:1", contrast(lo, hi));
        assert!(contrast(lo, [29.0; 3]) >= 2.0, "{name}: a silent note on a row {:.2}:1", contrast(lo, [29.0; 3]));
    }
}

#[test]
fn notes_and_bars_show_their_shade_at_100_and_150() {
    for s in [1.0, 1.5] {
        let (px, w, m, c) = paint(s, COLOR, &[15, 8, 2], &[], None);
        let at = |id: u32| {
            let n = c.notes.iter().find(|n| n.id == id).unwrap();
            (mean_rgb(&px, w, note_rect(s, &m, &c, n).unwrap(), 2.0 * s), mean_rgb(&px, w, bar_rect(s, &m, &c, n, 12).unwrap(), 2.0 * s))
        };
        let (loud, mid, quiet) = (at(1), at(2), at(3));
        for (what, f) in [("note", 0usize), ("bar", 1)] {
            let pick = |t: ([f32; 3], [f32; 3])| if f == 0 { t.0 } else { t.1 };
            let (l, md, q) = (pick(loud), pick(mid), pick(quiet));
            assert!(chroma(q) < 0.5 * chroma(l), "at {s}: quiet {what} chroma {} vs loud {}", chroma(q), chroma(l));
            assert!(chroma(md) < chroma(l) && chroma(q) < chroma(md), "at {s}: {what} chroma not in volume order");
            assert!(contrast(l, q) >= 1.8, "at {s}: loud vs quiet {what} {:.2}:1", contrast(l, q));
        }
    }
}

/// d-2026-12-13-5: the hovered bar against the same bar unhovered, and
/// against its unhovered neighbour at the same volume.
#[test]
fn the_hovered_bar_lights_clearly() {
    for s in [1.0, 1.5] {
        for hex in [COLOR, 0x7F86E0, 0xB5AC98, 0xE39A42] {
            let (base, w, m, c) = paint(s, hex, &[12, 12], &[], None);
            let (hot, _, _, _) = paint(s, hex, &[12, 12], &[], Some(2));
            let r = |id: u32| bar_rect(s, &m, &c, c.notes.iter().find(|n| n.id == id).unwrap(), 12).unwrap();
            let (plain, lit, neighbour) = (mean_rgb(&base, w, r(2), s), mean_rgb(&hot, w, r(2), s), mean_rgb(&hot, w, r(1), s));
            let k = contrast(lit, neighbour);
            assert!(k >= 1.8, "at {s}, {hex:06X}: hovered bar {lit:?} vs its neighbour {neighbour:?}: {k:.2}:1");
            assert!(contrast(lit, plain) >= 1.8, "at {s}, {hex:06X}: vs itself unhovered {:.2}:1", contrast(lit, plain));
            println!("hover contrast at {s}, {hex:06X}: {k:.2}:1 ({plain:?} -> {lit:?})");
        }
    }
}

/// In Draw Mode over the lane, every note a press would set lights (Live:
/// "highlighted ... when hovering over the Velocity Editor"), as the one
/// under the pointer does; the others stay as they are.
#[test]
fn draw_mode_hover_lights_every_note_it_would_set() {
    let s = 1.0;
    let (base, w, m, c) = paint(s, COLOR, &[12, 12, 12], &[], None);
    let (px, w2, h2) = {
        let (w, h) = ((W * s) as i32, (H * s) as i32);
        let mut surface = vg::surfaces::raster_n32_premul((w, h)).unwrap();
        let cv = surface.canvas();
        cv.clear(vg::Color::from_rgb(14, 14, 14));
        let p = PianoState { top: m.top, sel: vec![], lane_volume: 12, ..Default::default() };
        draw_notes(cv, s, &m, (&c, None), Rgba::hex(COLOR), &p, &[], &|_| true);
        wash_hot(cv, s, &m, &c, 3, 12);
        draw_hot(cv, s, &m, &c, 1, 12);
        let info = vg::ImageInfo::new((w, h), vg::ColorType::RGBA8888, vg::AlphaType::Premul, None);
        let mut px = vec![0u8; (w * h * 4) as usize];
        assert!(cv.read_pixels(&info, &mut px, (w * 4) as usize, (0, 0)));
        (px, w, h)
    };
    assert_eq!((w, (H * s) as i32), (w2, h2));
    let r = |id: u32| bar_rect(s, &m, &c, c.notes.iter().find(|n| n.id == id).unwrap(), 12).unwrap();
    let up = |id| luminance(mean_rgb(&px, w, r(id), s)) / luminance(mean_rgb(&base, w, r(id), s));
    assert!(up(1) > 1.5 && up(3) > 1.5, "both lit: {} {}", up(1), up(3));
    assert!((up(2) - 1.0).abs() < 1e-3, "the other unchanged: {}", up(2));
}

// ── Gestures by window events ──────────────────────────────────────────

const CHILD: &str = "CARTWAVE_TEST_PIANO_VL2_CHILD";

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
    fn new(scale: f32) -> App {
        let mut app = App { cx: BackendContext::new(crate::headless::app()), ev: EventManager::new(), scale };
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

    fn mods(&mut self, m: Modifiers) {
        *self.cx.modifiers() = m;
    }

    fn point(&mut self, (x, y): (f32, f32)) {
        let s = self.scale;
        self.window(WindowEvent::MouseMove(x * s, y * s));
    }

    /// Press at `from`, move in `steps` even steps to `to`, release.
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

    /// Undo, then wait out the double-click time, so the next press is a
    /// press of its own (a second press there would be a double-click,
    /// which gives the bar back to the track's Volume: OS4).
    fn undo(&mut self) {
        self.send(AppEvent::Run(crate::shortcuts::Action::Undo));
        self.lay_out();
        let interval = self.cx.context().environment().double_click_interval;
        std::thread::sleep(interval + std::time::Duration::from_millis(50));
    }

    fn state<R>(&mut self, f: impl FnOnce(&AppState) -> R) -> R {
        f(self.cx.context().data::<AppState>())
    }

    fn lead(&mut self) -> u32 {
        self.state(|s| s.s.arrangement.with_untracked(|a| a.clips.iter().filter(|c| a.lanes.get(c.lane).is_some_and(|l| l.layout_chan().0 == 0)).map(|c| c.id).min()))
            .expect("a clip on the first pulse channel")
    }

    /// Gives the first pulse clip notes on C4..: one per eighth from beat 1,
    /// with `vols`, and opens it.
    fn open_with(&mut self, vols: &[Option<u8>]) -> u32 {
        let cid = self.lead();
        self.state(|s| {
            s.s.arrangement.update(|a| {
                let c = a.clip_mut(cid).unwrap();
                c.notes = vols.iter().enumerate().map(|(i, &v)| Note { id: i as u32 + 1, start: i as u32 * PPQ / 2, len: PPQ / 4, pitch: 60 + (i as u8 % 5), volume: v, fx: Default::default() }).collect();
                c.next_note_id = vols.len() as u32 + 1;
            })
        });
        self.send(AppEvent::Commit);
        self.send(AppEvent::OpenPiano(cid));
        self.lay_out();
        cid
    }

    fn vols(&mut self, cid: u32) -> Vec<Option<u8>> {
        let mut v: Vec<(u32, Option<u8>)> = self.state(|s| s.s.arrangement.with_untracked(|a| a.clip(cid).unwrap().notes.iter().map(|n| (n.id, n.volume)).collect()));
        v.sort();
        v.into_iter().map(|p| p.1).collect()
    }

    fn piano<R>(&mut self, f: impl FnOnce(&mut PianoState) -> R) -> R {
        self.state(|s| {
            let mut out = None;
            s.s.piano.update(|p| out = Some(f(p)));
            out.unwrap()
        })
    }

    fn roll(&mut self) -> (f32, f32, f32, f32) {
        let s = self.scale;
        let cx = EventContext::new(self.cx.context());
        let e = cx.resolve_entity_identifier("piano-roll").expect("the piano roll is open");
        let b = cx.cache.get_bounds(e);
        (b.x / s, b.y / s, b.w / s, b.h / s)
    }

    /// The window x of a bar: `tick` plus 2 px (inside the bar).
    fn x_of(&mut self, tick: u32) -> f32 {
        let (x0, ..) = self.roll();
        let (scroll, ppt) = self.piano(|p| (p.scroll_ticks, p.px_per_tick));
        x0 + KEYS_W + ((tick as f64 - scroll) * ppt) as f32 + 2.0
    }

    /// The window y in the lane where a press means volume `v`.
    fn y_of(&mut self, v: u8) -> f32 {
        let (_, y0, _, h) = self.roll();
        let v0 = y0 + h - VOL_H;
        v0 + 4.0 + (1.0 - v as f32 / notes::MAX_VOLUME as f32) * (VOL_H - 8.0)
    }
}

#[test]
fn lane_gestures_one_undo_step_each() {
    in_child("views::piano_roll::vl2_tests::lane_gestures_in_its_own_process");
}

#[test]
fn lane_gestures_in_its_own_process() {
    if !is_child() {
        return;
    }
    for scale in [1.0f32, 1.5] {
        let mut app = App::new(scale);
        let tag = format!("at {scale}");
        let eighth = |i: u32| i * PPQ / 2;
        let start = [Some(4), Some(9), None, Some(1), Some(6), Some(11)];
        let cid = app.open_with(&start);
        assert!(app.roll().3 > VOL_H * 3.0, "{tag}: the lane shows");

        // 1. Several selected bars dragged together: up 2 steps from bar 2.
        app.piano(|p| p.sel = vec![1, 2, 3]);
        let (x, y) = (app.x_of(eighth(1)), app.y_of(9));
        let step = (VOL_H - 8.0) / notes::MAX_VOLUME as f32;
        app.drag((x, y), (x, y - 2.0 * step), 6);
        assert_eq!(app.vols(cid), [Some(6), Some(11), Some(14), Some(1), Some(6), Some(11)], "{tag}: each moved 2");
        app.undo();
        assert_eq!(app.vols(cid), start, "{tag}: one undo step");
        // Pushed past the top, then down 3 in the same drag: they meet, then move as one.
        app.point((x, y));
        app.window(WindowEvent::MouseDown(MouseButton::Left));
        for i in 1..=10 {
            app.point((x, y - 8.0 * step * i as f32));
        }
        // Back down 3 steps from the top: 80 steps up, then 77.
        for i in 1..=3 {
            app.point((x, y - (80.0 - i as f32) * step));
        }
        app.window(WindowEvent::MouseUp(MouseButton::Left));
        app.lay_out();
        let v = app.vols(cid);
        assert_eq!(&v[..3], [Some(12); 3], "{tag}: met at the top, then moved down 3 as one");
        assert_eq!(&v[3..], &start[3..], "{tag}: the others unchanged");
        app.undo();
        assert_eq!(app.vols(cid), start, "{tag}: one undo step");

        // 2. Draw Mode: a stroke across all six bars, 2 to 12, nothing selected.
        app.piano(|p| {
            p.sel.clear();
            p.draw = true;
            p.grid = notes::Grid::Eighth;
        });
        app.lay_out();
        let (xa, xb) = (app.x_of(eighth(0)), app.x_of(eighth(5)));
        let (ya, yb) = (app.y_of(2), app.y_of(12));
        app.drag((xa, ya), (xb, yb), 3);
        let v: Vec<u8> = app.vols(cid).into_iter().map(|v| v.expect("all drawn")).collect();
        assert_eq!((v[0], v[5]), (2, 12), "{tag}: the ends: {v:?}");
        assert!(v.windows(2).all(|w| w[0] <= w[1]), "{tag}: rising along the stroke: {v:?}");
        app.undo();
        assert_eq!(app.vols(cid), start, "{tag}: one undo step");

        // 3. The line key: a straight ramp 3..13 across the bars, then Shift flat.
        let alt = Modifiers::ALT;
        app.mods(alt);
        let (y3, y13) = (app.y_of(3), app.y_of(13));
        app.drag((xa, y3), (xb, y13), 4);
        app.mods(Modifiers::empty());
        assert_eq!(app.vols(cid), [3, 5, 7, 9, 11, 13].map(Some), "{tag}: a straight ramp");
        app.undo();
        assert_eq!(app.vols(cid), start, "{tag}: one undo step");
        app.mods(alt | Modifiers::SHIFT);
        let y7 = app.y_of(7);
        // (Not back to the ramp's end point: the toolkit drops a move there
        // so soon after as a late one, MS8.)
        let y11 = app.y_of(11);
        app.drag((xa, y7), (xb, y11), 4);
        app.mods(Modifiers::empty());
        assert_eq!(app.vols(cid), [Some(7); 6], "{tag}: Shift: flat");
        app.undo();

        // 4. Draw Mode with notes selected: only those.
        app.piano(|p| p.sel = vec![2, 5]);
        app.drag((xa, ya), (xb, ya), 3);
        let v = app.vols(cid);
        assert_eq!(v, [Some(4), Some(2), None, Some(1), Some(2), Some(11)], "{tag}: only the selected");
        app.undo();
    }
}
