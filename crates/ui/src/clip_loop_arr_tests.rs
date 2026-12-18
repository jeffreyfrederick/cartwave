//! Phase C step 6: a looped clip in the arrangement shows its repeats, and
//! its right edge dragged longer makes more of them (Live 6.13: dragging a
//! MIDI clip's edge out makes more repetitions; Live 8.9). The whole app
//! with no window, sent the window events a mouse sends, in a process of its
//! own (as `arr_hbar_tests`, `clip_edge_snap_tests`).

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

use crate::notes::Note;
use crate::state::{Arrangement, ClipLoop, TICKS_PER_BAR};
use crate::theme::tokens::{CLIP_HEADER_HEIGHT, CLIP_V_INSET};
use crate::{AppEvent, AppState};

const CHILD: &str = "CARTWAVE_TEST_CLIP_LOOP_ARR_CHILD";
const BAR: u32 = TICKS_PER_BAR;
const W: f32 = 1440.0;
const H: f32 = 920.0;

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

struct App {
    cx: BackendContext,
    ev: EventManager,
}

impl App {
    fn open() -> App {
        let mut app = App { cx: BackendContext::new(crate::headless::app()), ev: EventManager::new() };
        app.cx.set_scale_factor(1.0);
        app.cx.set_window_size(Entity::root(), W, H);
        app.lay_out();
        app.send(AppEvent::Tick);
        app.lay_out();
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

    fn window(&mut self, we: WindowEvent) {
        self.cx.emit_window_event(Entity::root(), we);
        self.lay_out();
    }

    fn arr<R>(&mut self, f: impl FnOnce(&mut Arrangement) -> R) -> R {
        let mut out = None;
        self.cx.context().data::<AppState>().s.arrangement.update(|a| out = Some(f(a)));
        self.lay_out();
        out.unwrap()
    }

    fn steps(&mut self) -> usize {
        self.cx.context().data::<AppState>().history.steps().0
    }

    fn lanes(&mut self) -> BoundingBox {
        let cx = EventContext::new(self.cx.context());
        let e = cx.resolve_entity_identifier("arrangement").expect("the arrangement is built");
        cx.cache.get_bounds(e)
    }

    /// The window point at `tick` on `lane`, `dy` px below its top.
    fn at(&mut self, tick: f64, lane: usize, dy: f32) -> (f32, f32) {
        let b = self.lanes();
        let (x, top) = self.arr(|a| (a.view.tick_to_x(tick) as f32, a.lane_top(lane)));
        (b.x + x, b.y + top + dy)
    }

    fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.window(WindowEvent::MouseMove(from.0, from.1));
        self.window(WindowEvent::MouseDown(MouseButton::Left));
        for i in 1..=4 {
            let t = i as f32 / 4.0;
            self.window(WindowEvent::MouseMove(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t));
        }
        self.window(WindowEvent::MouseUp(MouseButton::Left));
        // Off the clip, so no hover easing is drawn.
        self.window(WindowEvent::MouseMove(4.0, H - 4.0));
    }

    /// The window's pixels (RGBA).
    fn pixels(&mut self) -> Vec<u8> {
        let (w, h) = (W as i32, H as i32);
        let mut a = vg::surfaces::raster_n32_premul((w, h)).unwrap();
        let mut b = vg::surfaces::raster_n32_premul((w, h)).unwrap();
        // The hover and selection easings step as frames are drawn (on
        // time): draw until they settle.
        for _ in 0..30 {
            self.send(AppEvent::Tick);
            self.cx.needs_refresh(Entity::root());
            self.lay_out();
            self.cx.draw(Entity::root(), &mut a, &mut b);
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        let info = vg::ImageInfo::new((w, h), vg::ColorType::RGBA8888, vg::AlphaType::Premul, None);
        let mut px = vec![0u8; (w * h * 4) as usize];
        assert!(a.read_pixels(&info, &mut px, (w * 4) as usize, (0, 0)));
        px
    }
}

const TITLE_DY: f32 = CLIP_V_INSET + CLIP_HEADER_HEIGHT * 0.5;

#[test]
fn stretching_a_looped_clip_by_its_right_edge_makes_more_repeats() {
    in_child("clip_loop_arr_tests::stretch_in_its_own_process");
}

/// A one-bar looped clip dragged out to three bars by its right edge: the
/// loop stays where it was, the clip plays three passes (one undo step),
/// and the two new bars draw the repeats (where an unlooped clip of the
/// same length shows nothing); the first bar draws as the unlooped clip.
/// Dragged shorter than its loop, it keeps the loop and plays once.
#[test]
fn stretch_in_its_own_process() {
    if !is_child() {
        return;
    }
    let mut app = App::open();
    let notes = [(0, BAR / 4, 60), (BAR / 2, BAR / 4, 67), (3 * BAR / 4, BAR / 8, 64)];
    let lp = ClipLoop { start: 0, end: BAR };
    let id = app.arr(|a| {
        a.clips.clear();
        a.selection.clear();
        a.view.scroll_ticks = 0.0;
        a.view.px_per_tick = 0.04;
        a.grid_opts.snap = true;
        let id = a.add_clip(0, 0, BAR);
        let c = a.clip_mut(id).unwrap();
        c.notes = notes.iter().enumerate().map(|(i, &(s, l, p))| Note::new(i as u32 + 1, s, l, p)).collect();
        c.next_note_id = 4;
        c.looped = Some(lp);
        id
    });
    let ppt = app.arr(|a| a.view.px_per_tick);
    let u0 = app.steps();
    let edge = BAR as f64 - 1.0 / ppt;
    let (p, q) = (app.at(edge, 0, TITLE_DY), app.at(edge + 2.0 * BAR as f64, 0, TITLE_DY));
    app.drag(p, q);
    let (len, looped, played) = app.arr(|a| a.clip(id).map(|c| (c.len_ticks, c.looped, c.played_notes())).unwrap());
    assert_eq!(len, 3 * BAR, "the clip is three bars long");
    assert_eq!(looped, Some(lp), "the drag never moves the loop");
    assert_eq!(played.len(), 3 * notes.len(), "three passes: {played:?}");
    for k in 0..3u32 {
        let pass: Vec<(u32, u8)> = played[k as usize * 3..k as usize * 3 + 3].iter().map(|n| (n.start - k * BAR, n.pitch)).collect();
        assert_eq!(pass, notes.iter().map(|n| (n.0, n.2)).collect::<Vec<_>>(), "pass {k}");
    }
    assert_eq!(app.steps(), u0 + 1, "one undo step");

    // The repeats show: bars 2 and 3 differ from the same clip unlooped;
    // bar 1 is the same pixels.
    app.arr(|a| a.selection.clear());
    let looped_px = app.pixels();
    app.arr(|a| a.clip_mut(id).unwrap().looped = None);
    let plain_px = app.pixels();
    app.arr(|a| a.clip_mut(id).unwrap().looped = Some(lp));
    let (x0, y0) = app.at(0.0, 0, CLIP_V_INSET + CLIP_HEADER_HEIGHT + 2.0);
    let row_h = app.arr(|a| a.lanes[0].pitch());
    let (x1, y1) = app.at(BAR as f64, 0, row_h - CLIP_V_INSET - 2.0);
    let (x3, _) = app.at(3.0 * BAR as f64, 0, 0.0);
    let differs = |xa: f32, xb: f32| {
        let mut n = 0;
        for y in y0.ceil() as usize..y1 as usize {
            for x in xa.ceil() as usize..xb as usize {
                let i = (y * W as usize + x) * 4;
                n += (looped_px[i..i + 3] != plain_px[i..i + 3]) as usize;
            }
        }
        n
    };
    assert_eq!(differs(x0 + 2.0, x1 - 3.0), 0, "the first pass draws as the unlooped clip");
    assert!(differs(x1 + 3.0, x3 - 3.0) > 40, "the repeats are drawn: {} pixels", differs(x1 + 3.0, x3 - 3.0));

    // Shorter than its loop: the loop stays, it plays once to its end.
    let u1 = app.steps();
    let edge = 3.0 * BAR as f64 - 1.0 / ppt;
    let (p, q) = (app.at(edge, 0, TITLE_DY), app.at(edge - 2.5 * BAR as f64, 0, TITLE_DY));
    app.drag(p, q);
    let (len, looped, played) = app.arr(|a| a.clip(id).map(|c| (c.len_ticks, c.looped, c.played_notes())).unwrap());
    assert_eq!(len, BAR / 2, "half a bar");
    assert_eq!(looped, Some(lp), "shorter keeps the loop");
    assert_eq!(played.iter().map(|n| n.start).collect::<Vec<_>>(), vec![0], "once, to its end");
    assert_eq!(app.steps(), u1 + 1, "one undo step");
}

#[test]
fn a_looped_clips_right_edge_says_it_makes_repeats() {
    in_child("clip_loop_arr_tests::edge_words_in_its_own_process");
}

/// The status line over a looped clip's right edge says what the drag does
/// there; an unlooped clip's edge keeps its words.
#[test]
fn edge_words_in_its_own_process() {
    if !is_child() {
        return;
    }
    let mut app = App::open();
    let id = app.arr(|a| {
        a.clips.clear();
        a.selection.clear();
        a.view.scroll_ticks = 0.0;
        a.view.px_per_tick = 0.04;
        let id = a.add_clip(0, 0, BAR);
        a.clip_mut(id).unwrap().name = "Hook".into();
        id
    });
    let ppt = app.arr(|a| a.view.px_per_tick);
    let words = |app: &mut App| app.cx.context().data::<AppState>().s.hover_help.get_untracked();
    let edge = app.at(BAR as f64 - 1.0 / ppt, 0, TITLE_DY);
    let off = app.at(4.0 * BAR as f64, 0, TITLE_DY);
    app.window(WindowEvent::MouseMove(edge.0, edge.1));
    assert_eq!(words(&mut app), crate::help_words::clip("Hook", true));
    app.window(WindowEvent::MouseMove(off.0, off.1));
    app.arr(|a| a.clip_mut(id).unwrap().looped = Some(ClipLoop { start: 0, end: BAR }));
    app.window(WindowEvent::MouseMove(edge.0, edge.1));
    assert_eq!(words(&mut app), crate::help_words::clip_loop_edge("Hook"));
}

#[test]
fn a_left_edge_drag_keeps_the_loop_where_it_plays() {
    in_child("clip_loop_arr_tests::left_edge_in_its_own_process");
}

/// A looped clip's left edge dragged right (a bar in): its notes and its
/// loop keep their song positions; dragged past the loop, the loop goes
/// (the clip plays once).
#[test]
fn left_edge_in_its_own_process() {
    if !is_child() {
        return;
    }
    let mut app = App::open();
    let id = app.arr(|a| {
        a.clips.clear();
        a.selection.clear();
        a.view.scroll_ticks = 0.0;
        a.view.px_per_tick = 0.04;
        a.grid_opts.snap = true;
        let id = a.add_clip(0, 0, 4 * BAR);
        a.clip_mut(id).unwrap().looped = Some(ClipLoop { start: 2 * BAR, end: 3 * BAR });
        id
    });
    let ppt = app.arr(|a| a.view.px_per_tick);
    let edge = 1.0 / ppt;
    let (p, q) = (app.at(edge, 0, TITLE_DY), app.at(edge + BAR as f64, 0, TITLE_DY));
    app.drag(p, q);
    let (start, looped) = app.arr(|a| a.clip(id).map(|c| (c.start_ticks, c.looped)).unwrap());
    assert_eq!(start, BAR, "the left edge moved a bar in");
    assert_eq!(looped, Some(ClipLoop { start: BAR, end: 2 * BAR }), "the loop stays where it plays in the song");
}

#[test]
fn a_left_edge_drag_past_the_loop_start_keeps_the_sound() {
    in_child("clip_loop_arr_tests::left_edge_past_loop_in_its_own_process");
}

/// A 4-bar clip looped over bar 1, its left edge dragged a bar in: the kept
/// part plays what it played (the repeats written out, no loop: 1.0 has no
/// clip start offset).
#[test]
fn left_edge_past_loop_in_its_own_process() {
    if !is_child() {
        return;
    }
    let mut app = App::open();
    let id = app.arr(|a| {
        a.clips.clear();
        a.selection.clear();
        a.view.scroll_ticks = 0.0;
        a.view.px_per_tick = 0.04;
        a.grid_opts.snap = true;
        let id = a.add_clip(0, 0, 4 * BAR);
        let c = a.clip_mut(id).unwrap();
        c.notes = vec![Note::new(1, 0, BAR / 4, 60), Note::new(2, BAR / 2, BAR / 4, 62)];
        c.next_note_id = 3;
        c.looped = Some(ClipLoop { start: 0, end: BAR });
        id
    });
    let heard = |app: &mut App| {
        app.arr(|a| {
            let c = a.clip(id).unwrap();
            c.played_notes().iter().map(|n| (c.start_ticks + n.start, n.pitch, n.len)).collect::<Vec<_>>()
        })
    };
    let want: Vec<_> = heard(&mut app).into_iter().filter(|n| n.0 >= BAR).collect();
    assert_eq!(want.len(), 6);
    let ppt = app.arr(|a| a.view.px_per_tick);
    let edge = 1.0 / ppt;
    let (p, q) = (app.at(edge, 0, TITLE_DY), app.at(edge + BAR as f64, 0, TITLE_DY));
    app.drag(p, q);
    let (start, looped) = app.arr(|a| a.clip(id).map(|c| (c.start_ticks, c.looped)).unwrap());
    assert_eq!(start, BAR, "the left edge moved a bar in");
    assert_eq!(looped, None, "the repeats are written out");
    assert_eq!(heard(&mut app), want, "the kept part plays as before");
}
