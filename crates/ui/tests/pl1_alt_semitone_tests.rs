//! PL1, d-2026-12-12-4: in a scale, Alt+↑/↓ (Cmd+↑/↓ on macOS, the grid and
//! scale bypass) moves the selected notes one semitone, off the scale; ↑/↓
//! alone still move one scale step (MT10) and Shift+↑/↓ an octave. Each
//! press is one undo step. The whole app runs without a window and is sent
//! the window events a mouse and keyboard send: a click on a note selects
//! it, then the keys go to the piano roll as the toolkit routes them.

use ui::notes::{self, Note};
use ui::scales::{Key as ScaleKey, ALL, MINOR};
use ui::shortcuts::{Action, MACOS};
use ui::state::PPQ;
use ui::views::piano_roll::KEYS_W;
use ui::{AppEvent, AppState};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;

struct App {
    cx: BackendContext,
    ev: EventManager,
    scale: f32,
}

impl App {
    fn new(scale: f32) -> App {
        let mut cx = BackendContext::new(ui::headless::app());
        cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(1440, 920), 1.0);
        cx.set_scale_factor(scale as f64);
        cx.set_window_size(Entity::root(), 1440.0 * scale, 920.0 * scale);
        let mut app = App { cx, ev: EventManager::new(), scale };
        app.send(AppEvent::Tick);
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
        self.cx.context().with_current(Entity::root(), |cx| cx.emit(e));
        self.lay_out();
    }

    fn window(&mut self, we: WindowEvent) {
        self.cx.emit_window_event(Entity::root(), we);
        self.ev.flush_events(self.cx.context(), |_| {});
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

    fn key(&mut self, code: Code, k: Key, m: Modifiers) {
        *self.cx.modifiers() = m;
        self.window(WindowEvent::KeyDown(code, Some(k)));
        self.window(WindowEvent::KeyUp(code, None));
        *self.cx.modifiers() = Modifiers::empty();
        self.lay_out();
    }

    fn state<R>(&mut self, f: impl FnOnce(&AppState) -> R) -> R {
        f(self.cx.context().data::<AppState>())
    }

    fn lead(&mut self) -> u32 {
        self.state(|s| s.s.arrangement.with_untracked(|a| a.clips.iter().filter(|c| a.lanes.get(c.lane).is_some_and(|l| l.layout_chan().0 == 0)).map(|c| c.id).min()))
            .expect("a clip on the first pulse")
    }

    /// Clip `cid` with these notes (one beat apart), as an undo step, opened.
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
    }

    fn pitches(&mut self) -> Vec<u8> {
        let cid = self.state(|s| s.s.piano.with_untracked(|p| p.clip)).unwrap();
        let mut v: Vec<(u32, u8)> = self.state(|s| s.s.arrangement.with_untracked(|a| a.clip(cid).unwrap().notes.iter().map(|n| (n.start, n.pitch)).collect()));
        v.sort();
        v.into_iter().map(|n| n.1).collect()
    }

    fn roll(&mut self) -> (f32, f32, f32, f32) {
        let s = self.scale;
        let cx = EventContext::new(self.cx.context());
        let e = cx.resolve_entity_identifier("piano-roll").expect("the piano roll is open");
        let b = cx.cache.get_bounds(e);
        (b.x / s, b.y / s, b.w / s, b.h / s)
    }

    fn x_of(&mut self, tick: u32) -> f32 {
        let (x0, ..) = self.roll();
        let (scroll, ppt) = self.state(|s| s.s.piano.with_untracked(|p| (p.scroll_ticks, p.px_per_tick)));
        x0 + KEYS_W + ((tick as f64 - scroll) * ppt) as f32 + 6.0
    }

    /// The middle of `pitch`'s row, found by the read-out naming the row.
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
        assert!(!hits.is_empty(), "{name} is in view");
        (hits[0] + hits[hits.len() - 1]) * 0.5
    }

    fn undo(&mut self) {
        self.send(AppEvent::Run(Action::Undo));
    }
}

#[test]
fn alt_arrows_move_a_semitone_off_the_scale_one_undo_step_each() {
    let dir = std::env::temp_dir().join(format!("cartwave-pl1-alt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::env::set_var("CARTWAVE_DATA_DIR", &dir);
    let bypass = if MACOS { Modifiers::SUPER } else { Modifiers::ALT };
    // A Minor: A B C D E F G. A4 (69), then G#4 (68, outside), then E4 (64).
    let a_minor = ScaleKey::new(9, &ALL[MINOR]);
    for scale in [1.0f32, 1.5] {
        let mut app = App::new(scale);
        let lead = app.lead();
        app.open_with(lead, &[69, 68, 64]);
        app.state(|s| s.s.arrangement.update(|a| a.scale = Some(a_minor)));
        app.send(AppEvent::Commit);
        let base = app.pitches();
        assert_eq!(base, [69, 68, 64]);
        // Select A4 (in the scale) by a click on it.
        let at = (app.x_of(PPQ / 8), app.y_of(69));
        app.click(at);
        assert_eq!(app.state(|s| s.s.piano.with_untracked(|p| p.sel.clone())), vec![1], "{scale}: the click selected A3");
        let tag = format!("{scale}x");

        // Alt+↑: A#4, off the scale; one undo step.
        app.key(Code::ArrowUp, Key::ArrowUp, bypass);
        assert_eq!(app.pitches(), [70, 68, 64], "{tag}: Alt+↑ is one semitone (A#3, outside A Minor)");
        app.undo();
        assert_eq!(app.pitches(), base, "{tag}: one undo step");
        // Alt+↓: G#4.
        app.key(Code::ArrowDown, Key::ArrowDown, bypass);
        assert_eq!(app.pitches(), [68, 68, 64], "{tag}: Alt+↓ is one semitone (G#3)");
        app.undo();
        assert_eq!(app.pitches(), base, "{tag}: one undo step");
        // Twice Alt+↑: two semitones, two undo steps.
        app.key(Code::ArrowUp, Key::ArrowUp, bypass);
        app.key(Code::ArrowUp, Key::ArrowUp, bypass);
        assert_eq!(app.pitches(), [71, 68, 64], "{tag}: Alt+↑ twice");
        app.undo();
        assert_eq!(app.pitches(), [70, 68, 64], "{tag}: undo takes back one");
        app.undo();
        assert_eq!(app.pitches(), base);

        // Without Alt, as MT10: ↑ is one scale step (A4 to B4), ↓ (A4 to G4).
        app.key(Code::ArrowUp, Key::ArrowUp, Modifiers::empty());
        assert_eq!(app.pitches(), [71, 68, 64], "{tag}: ↑ is a scale step");
        app.undo();
        app.key(Code::ArrowDown, Key::ArrowDown, Modifiers::empty());
        assert_eq!(app.pitches(), [67, 68, 64], "{tag}: ↓ is a scale step");
        app.undo();
        // Shift+↑ an octave.
        app.key(Code::ArrowUp, Key::ArrowUp, Modifiers::SHIFT);
        assert_eq!(app.pitches(), [81, 68, 64], "{tag}: Shift+↑ is an octave");
        app.undo();
        assert_eq!(app.pitches(), base);

        // Two selected notes, one outside the scale: Alt+↑ moves both a
        // semitone (G#4 to A4, E4 to F4).
        let g = (app.x_of(PPQ + PPQ / 8), app.y_of(68));
        let e = (app.x_of(2 * PPQ + PPQ / 8), app.y_of(64));
        app.click(g);
        *app.cx.modifiers() = Modifiers::SHIFT;
        app.click(e);
        *app.cx.modifiers() = Modifiers::empty();
        let mut sel = app.state(|s| s.s.piano.with_untracked(|p| p.sel.clone()));
        sel.sort();
        assert_eq!(sel, vec![2, 3], "{tag}: G#3 and E3 selected");
        app.key(Code::ArrowUp, Key::ArrowUp, bypass);
        assert_eq!(app.pitches(), [69, 69, 65], "{tag}: both a semitone up");
        app.undo();
        assert_eq!(app.pitches(), base, "{tag}: one undo step for both");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
