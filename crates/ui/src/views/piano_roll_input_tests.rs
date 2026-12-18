//! MT10 (batch 5 spec §3.3, d-2026-12-10-22 5a): scale input on the real
//! interface. The whole app with no window, sent the window events a mouse
//! and keyboard send: a double-click or a Draw Mode click on a dimmed row
//! places the note on the nearer row in the scale (the lower on a tie); a
//! note dragged up or down steps through the scale's rows; ↑/↓ move one
//! scale step (a note outside goes to the next scale note that way);
//! Shift+↑/↓ an octave; Alt (Cmd on macOS) places and moves on any row.
//! Each gesture is one undo step; with no scale, and on drum rows, nothing
//! changes from before; changing the scale moves no note. In A Minor and in
//! C Major Pentatonic (two-note gaps). Each test runs in a process of its
//! own (the model reads its folders from the environment).

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;

use super::KEYS_W;
use crate::notes::{self, Note, RowKind};
use crate::scales::{Key as ScaleKey, ALL, MINOR};
use crate::shortcuts::{Action, MACOS};
use crate::state::PPQ;
use crate::{AppEvent, AppState};

/// C Major Pentatonic's place in `scales::ALL` (checked by name below).
const MAJOR_PENTATONIC: usize = 9;

const CHILD: &str = "CARTWAVE_TEST_PIANO_SCALE_INPUT_CHILD";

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

/// Alt, or Cmd on macOS: the grid bypass, and the scale's.
fn bypass() -> Modifiers {
    if MACOS {
        Modifiers::SUPER
    } else {
        Modifiers::ALT
    }
}

struct App {
    cx: BackendContext,
    ev: EventManager,
    scale: f32,
}

impl App {
    fn new(w: f32, h: f32, scale: f32) -> App {
        let mut app = App { cx: BackendContext::new(crate::headless::app()), ev: EventManager::new(), scale };
        app.cx.set_scale_factor(scale as f64);
        app.cx.set_window_size(Entity::root(), w * scale, h * scale);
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

    fn click(&mut self, at: (f32, f32)) {
        self.point(at);
        self.window(WindowEvent::MouseDown(MouseButton::Left));
        self.window(WindowEvent::MouseUp(MouseButton::Left));
        self.lay_out();
    }

    /// Two presses at one place: the toolkit makes the second a double-click.
    fn double_click(&mut self, at: (f32, f32)) {
        self.click(at);
        self.click(at);
    }

    /// Waits out the double-click time, so the next press is a press of its own: a press a few
    /// pixels from a click, within that time, is a double-click (as on every OS: OS4).
    fn wait_out_double_click(&mut self) {
        let interval = self.cx.context().environment().double_click_interval;
        std::thread::sleep(interval + std::time::Duration::from_millis(50));
    }

    /// Press at `from`, move in small steps through `via` to the last point, release.
    fn drag(&mut self, from: (f32, f32), via: &[(f32, f32)]) {
        self.point(from);
        self.window(WindowEvent::MouseDown(MouseButton::Left));
        let mut at = from;
        for &to in via {
            for i in 1..=8 {
                let t = i as f32 / 8.0;
                self.point((at.0 + (to.0 - at.0) * t, at.1 + (to.1 - at.1) * t));
            }
            at = to;
        }
        self.window(WindowEvent::MouseUp(MouseButton::Left));
        self.lay_out();
    }

    fn key(&mut self, code: Code, k: Key, m: Modifiers) {
        self.mods(m);
        self.window(WindowEvent::KeyDown(code, Some(k)));
        self.window(WindowEvent::KeyUp(code, None));
        self.mods(Modifiers::empty());
        self.lay_out();
    }

    fn undo(&mut self) {
        self.send(AppEvent::Run(Action::Undo));
        self.lay_out();
    }

    fn state<R>(&mut self, f: impl FnOnce(&AppState) -> R) -> R {
        f(self.cx.context().data::<AppState>())
    }

    fn arr<R>(&mut self, f: impl FnOnce(&crate::state::Arrangement) -> R) -> R {
        self.state(|s| s.s.arrangement.with_untracked(f))
    }

    fn clip_on(&mut self, chan: usize) -> u32 {
        self.arr(|a| a.clips.iter().filter(|c| a.lanes.get(c.lane).is_some_and(|l| l.layout_chan().0 == chan)).map(|c| c.id).min())
            .unwrap_or_else(|| panic!("a clip on channel {chan}"))
    }

    /// Gives clip `cid` these notes (one beat apart, a half beat long, ids
    /// from 1) as an undo step of its own, then opens it.
    fn open_with(&mut self, cid: u32, pitches: &[u8]) {
        self.state(|s| {
            s.s.arrangement.update(|a| {
                let c = a.clip_mut(cid).unwrap();
                c.notes = pitches.iter().enumerate().map(|(i, &p)| Note { id: i as u32 + 1, start: i as u32 * PPQ, len: PPQ / 2, pitch: p, volume: None, fx: Default::default() }).collect();
                c.next_note_id = pitches.len() as u32 + 1;
            })
        });
        self.send(AppEvent::Commit);
        self.send(AppEvent::OpenPiano(cid));
        self.lay_out();
    }

    fn set_scale(&mut self, k: Option<ScaleKey>) {
        self.state(|s| s.s.arrangement.update(|a| a.scale = k));
        self.send(AppEvent::Commit);
        self.lay_out();
    }

    fn set_draw(&mut self, on: bool) {
        self.state(|s| s.s.piano.update(|p| p.draw = on));
        self.lay_out();
    }

    /// The open clip's notes as (start, pitch), in time order.
    fn notes(&mut self) -> Vec<(u32, u8)> {
        let cid = self.state(|s| s.s.piano.with_untracked(|p| p.clip)).unwrap();
        let mut v: Vec<(u32, u8)> = self.arr(|a| a.clip(cid).unwrap().notes.iter().map(|n| (n.start, n.pitch)).collect());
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

    /// The window x of `tick` in the open clip, a few px in.
    fn x_of(&mut self, tick: u32) -> f32 {
        let (x0, ..) = self.roll();
        let (scroll, ppt) = self.state(|s| s.s.piano.with_untracked(|p| (p.scroll_ticks, p.px_per_tick)));
        x0 + KEYS_W + ((tick as f64 - scroll) * ppt) as f32 + 4.0
    }

    /// The window y of the middle of `pitch`'s row, found the way a person
    /// does: by the hover read-out naming the row under the pointer.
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
        if hits.is_empty() {
            let mut seen = Vec::new();
            let mut y = y0 + 1.0;
            while y < y0 + h {
                self.point((x0 + w * 0.9, y));
                seen.push(self.state(|s| s.s.piano.with_untracked(|p| p.hover.clone())));
                y += 8.0;
            }
            panic!("{} is in view: roll {:?}, read-outs {seen:?}", notes::note_name(pitch), (x0, y0, w, h));
        }
        (hits[0] + hits[hits.len() - 1]) * 0.5
    }
}

/// One key's cases: the notes (in the scale, outside it, in it), a dimmed
/// row and where a note drawn there lands, where ↑ and ↓ take the note
/// outside, and a drag of the first note three scale rows (pointing at a
/// dimmed row on the way) with the third note selected too.
struct Case {
    key: ScaleKey,
    notes: [u8; 3],
    dim: u8,
    dim_to: u8,
    up: u8,
    down: u8,
    /// The pointer's rows: a dimmed one, then the third scale row up.
    via: [u8; 2],
    /// Where the first note is at `via[0]`, and where both end.
    at_via0: u8,
    ends: [u8; 2],
}

fn cases() -> [Case; 2] {
    [
        // A Minor: A B C D E F G. G#4 is between G4 and A4 (a tie: the lower).
        Case {
            key: ScaleKey::new(9, &ALL[MINOR]),
            notes: [69, 68, 64],
            dim: 68,
            dim_to: 67,
            up: 69,
            down: 67,
            // C#5 (nearest C5, a tie with D5), then D5: A4 + 3 steps; E4 + 3 = A4.
            via: [73, 74],
            at_via0: 72,
            ends: [74, 69],
        },
        // C Major Pentatonic: C D E G A (two-note gaps E-G, A-C).
        Case {
            key: ScaleKey::new(0, &ALL[MAJOR_PENTATONIC]),
            notes: [69, 65, 62],
            // F#4: G4 is one away, E4 two.
            dim: 66,
            dim_to: 67,
            up: 67,
            down: 64,
            // Down, across the E-G gap: F4 (nearest E4), then D4: A4 - 3
            // steps (G4 E4 D4); D4 - 3 = G3 (C4 A3 G3).
            via: [65, 62],
            at_via0: 64,
            ends: [62, 55],
        },
    ]
}

/// The pitch of the one note `now` has that `base` hasn't (the others unchanged).
fn added(base: &[(u32, u8)], now: Vec<(u32, u8)>) -> u8 {
    let new: Vec<_> = now.iter().filter(|n| !base.contains(n)).collect();
    assert!(new.len() == 1 && now.len() == base.len() + 1, "one note added: {base:?} -> {now:?}");
    new[0].1
}

#[test]
fn scale_input_by_pointer_and_keys_one_undo_step_each() {
    in_child("views::piano_roll::input_tests::scale_input_in_its_own_process");
}

#[test]
fn scale_input_in_its_own_process() {
    if !is_child() {
        return;
    }
    assert_eq!(ALL[MAJOR_PENTATONIC].name, "Major Pentatonic");
    for scale in [1.0f32, 1.5] {
        for c in cases() {
            let mut app = App::new(1440.0, 920.0, scale);
            let lead = app.clip_on(0);
            app.open_with(lead, &c.notes);
            app.set_scale(Some(c.key));
            let tag = format!("{} at {scale}", c.key.name());
            let base = app.notes();
            let beat = |i: u32| i * PPQ;
            let bx = app.x_of(beat(5));
            let y_dim = app.y_of(c.dim);

            // A double-click on a dimmed row: the nearer row in the scale.
            app.double_click((bx, y_dim));
            assert_eq!(app.notes(), [base.clone(), vec![(beat(5), c.dim_to)]].concat(), "{tag}: double-click on a dimmed row");
            app.undo();
            assert_eq!(app.notes(), base, "{tag}: one undo step");

            // Alt + double-click: that very row.
            let bx = app.x_of(beat(6));
            app.mods(bypass());
            app.double_click((bx, y_dim));
            app.mods(Modifiers::empty());
            // (Alt is off the time grid too: only the pitch is checked.)
            assert_eq!(added(&base, app.notes()), c.dim, "{tag}: Alt places on any row");
            app.undo();
            assert_eq!(app.notes(), base, "{tag}: one undo step");

            // Draw Mode: a click on a dimmed row, then Alt + click.
            app.set_draw(true);
            let bx = app.x_of(beat(7));
            app.click((bx, y_dim));
            assert_eq!(app.notes(), [base.clone(), vec![(beat(7), c.dim_to)]].concat(), "{tag}: Draw Mode on a dimmed row");
            app.undo();
            assert_eq!(app.notes(), base, "{tag}: one undo step");
            let bx = app.x_of(beat(8)) + 2.0;
            app.mods(bypass());
            app.click((bx, y_dim));
            app.mods(Modifiers::empty());
            assert_eq!(added(&base, app.notes()), c.dim, "{tag}: Alt draws on any row");
            app.undo();
            assert_eq!(app.notes(), base, "{tag}: one undo step");
            app.set_draw(false);

            // ↑ and ↓ from the note outside the scale; Shift+↑ an octave.
            let out = (app.x_of(beat(1) + PPQ / 8), app.y_of(c.notes[1]));
            app.click(out);
            let with = |p: u8| vec![(beat(0), c.notes[0]), (beat(1), p), (beat(2), c.notes[2])];
            app.key(Code::ArrowUp, Key::ArrowUp, Modifiers::empty());
            assert_eq!(app.notes(), with(c.up), "{tag}: ↑ goes to the next scale note up");
            app.undo();
            assert_eq!(app.notes(), base, "{tag}: one undo step");
            app.key(Code::ArrowDown, Key::ArrowDown, Modifiers::empty());
            assert_eq!(app.notes(), with(c.down), "{tag}: ↓ goes to the next scale note down");
            app.undo();
            app.key(Code::ArrowUp, Key::ArrowUp, Modifiers::SHIFT);
            assert_eq!(app.notes(), with(c.notes[1] + 12), "{tag}: Shift+↑ is an octave");
            app.undo();
            assert_eq!(app.notes(), base, "{tag}: one undo step");
            // Twice ↑ from a note in the scale: two scale steps, two undo steps.
            app.key(Code::ArrowUp, Key::ArrowUp, Modifiers::empty());
            app.key(Code::ArrowUp, Key::ArrowUp, Modifiers::empty());
            let two = crate::scales::step(c.key, c.up, 1).unwrap();
            assert_eq!(app.notes(), with(two), "{tag}: ↑↑");
            app.undo();
            assert_eq!(app.notes(), with(c.up), "{tag}: undo takes back one ↑");
            app.undo();
            assert_eq!(app.notes(), base);

            // Drag the first note (with the third selected too) three scale
            // rows; on the way, over a dimmed row, it sits on the nearer
            // scale row.
            let first = (app.x_of(beat(0) + PPQ / 8), app.y_of(c.notes[0]));
            let third = (app.x_of(beat(2) + PPQ / 8), app.y_of(c.notes[2]));
            let ys = [app.y_of(c.via[0]), app.y_of(c.via[1])];
            app.click((first.0 + 1.0, first.1));
            app.mods(Modifiers::SHIFT);
            app.click(third);
            app.mods(Modifiers::empty());
            app.point((first.0 + 3.0, first.1));
            app.window(WindowEvent::MouseDown(MouseButton::Left));
            for i in 1..=8 {
                let t = i as f32 / 8.0;
                app.point((first.0 + 3.0, first.1 + (ys[0] - first.1) * t));
            }
            let mid = app.notes();
            assert_eq!(mid[0], (beat(0), c.at_via0), "{tag}: over a dimmed row the note is on the nearer scale row");
            for i in 1..=8 {
                let t = i as f32 / 8.0;
                app.point((first.0 + 3.0, ys[0] + (ys[1] - ys[0]) * t));
            }
            app.window(WindowEvent::MouseUp(MouseButton::Left));
            app.lay_out();
            assert_eq!(app.notes(), vec![(beat(0), c.ends[0]), (beat(1), c.notes[1]), (beat(2), c.ends[1])], "{tag}: a drag steps through the scale's rows");
            app.undo();
            assert_eq!(app.notes(), base, "{tag}: the drag is one undo step");

            // Alt-drag: three rows are three semitones.
            let y3 = app.y_of(c.notes[0] + 3);
            // A click of its own after the drag above pressed 2 px from here, then a drag of its own.
            app.wait_out_double_click();
            app.click((first.0 + 5.0, first.1));
            app.wait_out_double_click();
            app.mods(bypass());
            app.drag((first.0 + 7.0, first.1), &[(first.0 + 7.0, y3)]);
            app.mods(Modifiers::empty());
            assert_eq!(app.notes(), with(c.notes[1]).into_iter().enumerate().map(|(i, n)| if i == 0 { (n.0, c.notes[0] + 3) } else { n }).collect::<Vec<_>>(), "{tag}: Alt moves on any row");
            app.undo();
            assert_eq!(app.notes(), base, "{tag}: one undo step");

            // Changing the scale, or removing it, moves no note.
            app.set_scale(Some(ScaleKey::new(1, &ALL[MAJOR_PENTATONIC])));
            assert_eq!(app.notes(), base, "{tag}: a new scale moves no note");
            app.set_scale(None);
            assert_eq!(app.notes(), base, "{tag}: no scale moves no note");
        }
    }
}

#[test]
fn no_scale_and_drum_rows_are_as_before() {
    in_child("views::piano_roll::input_tests::as_before_in_its_own_process");
}

#[test]
fn as_before_in_its_own_process() {
    if !is_child() {
        return;
    }
    let mut app = App::new(1440.0, 920.0, 1.0);
    let lead = app.clip_on(0);
    // No scale: every row, semitone steps, a drag of three rows is three semitones.
    app.open_with(lead, &[69, 68, 64]);
    let base = app.notes();
    let bx = app.x_of(5 * PPQ);
    let y = app.y_of(68);
    app.double_click((bx, y));
    assert_eq!(app.notes(), [base.clone(), vec![(5 * PPQ, 68)]].concat(), "no scale: the row clicked");
    app.undo();
    let out = (app.x_of(PPQ + PPQ / 8), app.y_of(68));
    app.click(out);
    app.key(Code::ArrowUp, Key::ArrowUp, Modifiers::empty());
    assert_eq!(app.notes(), vec![(0, 69), (PPQ, 69), (2 * PPQ, 64)], "no scale: ↑ is a semitone");
    app.undo();
    let first = (app.x_of(PPQ / 8), app.y_of(69));
    let y3 = app.y_of(72);
    app.click((first.0 + 1.0, first.1));
    app.wait_out_double_click();
    app.drag((first.0 + 3.0, first.1), &[(first.0 + 3.0, y3)]);
    assert_eq!(app.notes(), vec![(0, 72), (PPQ, 68), (2 * PPQ, 64)], "no scale: three rows, three semitones");
    app.undo();
    assert_eq!(app.notes(), base);

    // Chromatic draws as no scale and inputs as no scale.
    app.set_scale(Some(ScaleKey::new(0, &ALL[crate::scales::CHROMATIC])));
    app.click(out);
    app.key(Code::ArrowUp, Key::ArrowUp, Modifiers::empty());
    assert_eq!(app.notes(), vec![(0, 69), (PPQ, 69), (2 * PPQ, 64)], "Chromatic: ↑ is a semitone");
    app.undo();

    // A drum part in a song with a scale: ↑ moves its rows as before (the
    // Edit menu's command, the key's path; drum rows have no pitch names
    // for the pointer to find).
    app.set_scale(Some(ScaleKey::new(9, &ALL[MINOR])));
    let drums = app.clip_on(3);
    let kind = RowKind::Noise;
    app.open_with(drums, &[kind.pitch_of(4), kind.pitch_of(5), kind.pitch_of(9)]);
    let before = app.notes();
    let mut want = app.arr(|a| a.clip(drums).unwrap().notes.clone());
    let mut next = 100;
    assert_eq!(notes::transpose(&mut want, &[2], 1, kind, &mut next), 1);
    let mut want: Vec<(u32, u8)> = want.iter().map(|n| (n.start, n.pitch)).collect();
    want.sort();
    app.state(|s| s.s.piano.update(|p| p.sel = vec![2]));
    app.cmd(Action::TransposeUp);
    assert_eq!(app.notes(), want, "drum rows: ↑ is one row, as before");
    app.undo();
    assert_eq!(app.notes(), before);
}

impl App {
    /// A piano-roll command, as the Edit menu or a key sends it.
    fn cmd(&mut self, a: Action) {
        self.cx.with_current(Entity::root(), |cx| {
            cx.emit_custom(Event::new(crate::PianoCmd(a)).target(Entity::root()).propagate(Propagation::Subtree))
        });
        self.ev.flush_events(self.cx.context(), |_| {});
        self.lay_out();
    }
}
