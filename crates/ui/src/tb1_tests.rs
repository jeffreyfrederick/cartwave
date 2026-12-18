//! TB1 (owner's notes 1, 7, 9, 10): the Computer MIDI Keyboard's key in the
//! display and its Options menu entry (manual §17.3.2), the MIDI In dot
//! (§17.3.4), "Not recording" once per play, and Arm apart from Record
//! (§19.2, §19.3.1). Stand-in input only: key events in a headless app, no
//! MIDI device, no audio device, no window.

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;

use crate::computer_keys::key_of;
use crate::menus::{self, Cmd, Entry};
use crate::not_recording::{self, Hint};
use crate::shortcuts::Action;
use crate::views::topbar::{self, DisplayWell, CELL_W};
use crate::AppState;

// ───────────────────────────── Note 9: the hint ─────────────────────────────

#[test]
fn not_recording_is_said_once_per_play_only_when_armed_playing_and_record_off() {
    let mut h = Hint::default();
    assert!(!h.note(false, true, false), "stopped: nothing to say");
    assert!(!h.note(true, false, false), "nothing armed: nothing to say");
    assert!(!h.note(true, true, true), "Record on (recording or waiting): nothing to say");
    assert!(h.note(true, true, false), "armed, playing, Record off: said");
    assert!(!h.note(true, true, false), "once per play");
    h.tick(true);
    assert!(!h.note(true, true, false), "still the same play");
    h.tick(false);
    assert!(h.note(true, true, false), "a new play says it again");
}

#[test]
fn not_recording_words_are_the_owners() {
    assert_eq!(crate::shortcuts::label(Action::Record), "F9");
    // CM1: it points at Capture (the brief: "now points at Capture").
    assert_eq!(not_recording::text(), "Not recording. Capture keeps what you just played; Record (F9) records from now.");
}

// ───────────────────────────── Note 10: the words ─────────────────────────────

#[test]
fn arm_and_record_say_what_each_does() {
    assert!(crate::help_words::arm().starts_with("Arm: this track receives what you play"), "{}", crate::help_words::arm());
    assert!(crate::help_words::record().starts_with("Record (F9): keep what you play"), "{}", crate::help_words::record());
}

// ───────────────────────────── Note 1: the Options menu ─────────────────────────────

fn has(entries: &[Entry], c: Cmd) -> bool {
    entries.iter().any(|e| match e {
        Entry::Item(x) | Entry::Check(x) => *x == c,
        Entry::Sub(_, rows) => has(rows, c),
        _ => false,
    })
}

#[test]
fn the_options_menu_after_view_holds_the_computer_midi_keyboard() {
    let keys = Cmd::Action(Action::ComputerKeyboard);
    for mac in [false, true] {
        let spec = menus::spec(mac);
        let titles: Vec<String> = spec.iter().map(|m| m.title.replace('&', "")).collect();
        let (v, o) = (titles.iter().position(|t| t == "View").unwrap(), titles.iter().position(|t| t == "Options").unwrap());
        assert!(o > v, "Options comes after View, as in the reference: {titles:?}");
        assert!(has(&spec[o].entries, keys), "Options > Computer MIDI Keyboard");
        let elsewhere: Vec<&String> = spec.iter().zip(&titles).filter(|(m, _)| has(&m.entries, keys)).map(|(_, t)| t).collect();
        assert_eq!(elsewhere, vec![&titles[o]], "only in Options");
    }
    let st = menus::MenuState { computer_keys: true, ..Default::default() };
    assert!(st.checked(keys), "checked while on");
    assert!(!menus::MenuState::default().checked(keys));
}

// ───────────────────────── Notes 1 and 7: the key in the display ─────────────────────────

#[test]
fn the_keyboard_key_and_the_midi_dot_fit_the_lights_cell() {
    let (x, y, w, h) = topbar::keys_key_rect();
    let cell = DisplayWell::cell_lefts()[0];
    // The piano and the dot (the click area less its 4 px pad) inside the cell.
    assert!(x + 4.0 >= cell && x + w - 4.0 <= cell + CELL_W[0], "inside the 72 px cell: {x} {w} (cell {cell})");
    assert!(w >= topbar::KEYS_ICON.0 + topbar::MIDI_DOT_D && h >= 20.0, "a click area of at least 20 px: {w} × {h}");
    let (cx, cy) = (x + w * 0.5, y + h * 0.5);
    assert!(topbar::over_keys_key(cx, cy));
    assert!(!topbar::over_keys_key(cell + 2.0, cy), "the play light isn't the key");
    assert!(!topbar::over_keys_key(cx, y + h + 6.0), "the rate line below isn't the key");
    let on = crate::help_words::computer_keys_key(true);
    let off = crate::help_words::computer_keys_key(false);
    assert!(off.starts_with("Computer MIDI Keyboard (M): off") && off.contains("click to turn it on"), "{off}");
    assert!(on.contains(": on") && on.contains("click to turn it off") && on.contains("MIDI In"), "{on}");
    // One line in the narrowest window's status bar (WN-10), as every hover line.
    let room = crate::views::statusbar::help_room(crate::MIN_WINDOW_SIZE.0 as f32);
    let f = crate::views::gfx::font(crate::views::gfx::Face::Medium, crate::views::statusbar::TEXT_PX);
    for t in [on, off, not_recording::text(), crate::help_words::arm().to_string(), crate::help_words::record()] {
        let w = crate::views::gfx::text_width(&f, &t);
        assert!(w <= room, "{w:.0} > {room:.0}: {t}");
    }
}

#[test]
fn the_key_map_is_the_manuals_figure() {
    // §17.3.2 and its figure (§42.24): A to K the white keys C to C, W E T Y U
    // the black ones, Z X C V the octave and velocity; L, O, P and the
    // punctuation keys are drawn blank: they play nothing.
    for c in [Code::KeyA, Code::KeyS, Code::KeyD, Code::KeyF, Code::KeyG, Code::KeyH, Code::KeyJ, Code::KeyK, Code::KeyW, Code::KeyE, Code::KeyT, Code::KeyY, Code::KeyU, Code::KeyZ, Code::KeyX, Code::KeyC, Code::KeyV] {
        assert!(key_of(c).is_some(), "{c:?}");
    }
    for c in [Code::KeyL, Code::KeyO, Code::KeyP, Code::KeyQ, Code::KeyR, Code::KeyI, Code::Semicolon, Code::Quote, Code::KeyB, Code::KeyN] {
        assert_eq!(key_of(c), None, "{c:?} is blank in the manual's figure");
    }
}

// ───────────────────────── In the app (key events) ─────────────────────────

const CHILD: &str = "CARTWAVE_TEST_TB1_CHILD";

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

struct App {
    cx: BackendContext,
    ev: EventManager,
}

impl App {
    fn open() -> App {
        let mut app = App { cx: BackendContext::new(crate::headless::app()), ev: EventManager::new() };
        app.cx.set_scale_factor(1.0);
        app.cx.set_window_size(Entity::root(), 1400.0, 1000.0);
        app.lay_out();
        app
    }

    fn lay_out(&mut self) {
        for _ in 0..2 {
            self.cx.process_style_updates();
            self.cx.process_visual_updates();
            self.ev.flush_events(self.cx.context(), |_| {});
        }
    }

    fn tap(&mut self, code: Code, c: char) {
        let k = Some(Key::Character(c.to_string()));
        self.cx.emit_window_event(Entity::root(), WindowEvent::KeyDown(code, k.clone()));
        self.lay_out();
        self.cx.emit_window_event(Entity::root(), WindowEvent::KeyUp(code, k));
        self.lay_out();
        // A1: a key-up ends the note after `LINGER` and two ticks.
        std::thread::sleep(crate::computer_keys::LINGER);
        for _ in 0..2 {
            self.cx.context().emit(crate::AppEvent::Tick);
            self.lay_out();
        }
    }

    fn send(&mut self, e: crate::AppEvent) {
        self.cx.context().emit(e);
        self.lay_out();
    }

    fn st(&mut self) -> &AppState {
        self.cx.context().data::<AppState>()
    }

    fn status(&mut self) -> String {
        self.st().s.status.get_untracked()
    }

    fn mark(&mut self) {
        self.st().s.status.set("-".into());
    }
}

#[test]
fn not_recording_in_the_app() {
    in_child("tb1_tests::not_recording_in_its_own_process");
}

#[test]
fn not_recording_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    crate::HOLD_PLAYHEAD.store(true, std::sync::atomic::Ordering::Relaxed);
    let said = not_recording::text();
    let mut app = App::open();
    app.tap(Code::KeyM, 'm');
    assert!(app.st().keys.on(), "M turned the Computer MIDI Keyboard on");

    // Nothing armed: playing notes says nothing.
    app.send(crate::AppEvent::TogglePlay);
    assert!(app.st().s.transport.with_untracked(|t| t.playing));
    app.mark();
    app.tap(Code::KeyA, 'a');
    assert_eq!(app.status(), "-", "nothing armed");
    app.send(crate::AppEvent::TogglePlay);
    app.send(crate::AppEvent::Tick);

    // Armed but stopped: nothing either.
    app.send(crate::AppEvent::ToggleArm(1));
    assert_eq!(app.st().armed_lanes(), vec![1]);
    app.mark();
    app.tap(Code::KeyA, 'a');
    assert_eq!(app.status(), "-", "stopped");

    // Armed, playing, Record off: said at the first note, once.
    app.send(crate::AppEvent::TogglePlay);
    app.send(crate::AppEvent::Tick);
    app.tap(Code::KeyA, 'a');
    assert_eq!(app.status(), said);
    app.mark();
    app.tap(Code::KeyS, 's');
    app.send(crate::AppEvent::Tick);
    app.tap(Code::KeyD, 'd');
    assert_eq!(app.status(), "-", "once per play");

    // Stop, play again: said again.
    app.send(crate::AppEvent::TogglePlay);
    app.send(crate::AppEvent::Tick);
    app.send(crate::AppEvent::TogglePlay);
    app.send(crate::AppEvent::Tick);
    app.mark();
    app.tap(Code::KeyF, 'f');
    assert_eq!(app.status(), said, "a new play says it again");
    app.send(crate::AppEvent::TogglePlay);
    app.send(crate::AppEvent::Tick);

    // Record on: the take keeps it, nothing to say.
    app.tap(Code::F9, '\u{0}');
    app.send(crate::AppEvent::Tick);
    assert!(app.st().rec.is_some(), "F9 turned Record on");
    app.mark();
    app.tap(Code::KeyG, 'g');
    assert_ne!(app.status(), said, "recording");
    let _ = app.status();
}

#[test]
fn the_display_key_turns_the_keyboard_on_and_off() {
    in_child("tb1_tests::display_key_in_its_own_process");
}

#[test]
fn display_key_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let mut app = App::open();
    let b = {
        let cx = EventContext::new(app.cx.context());
        let display = cx.resolve_entity_identifier("display").expect("the display");
        cx.cache.get_bounds(display)
    };
    let (x, y, w, h) = topbar::keys_key_rect();
    let (px, py) = (b.x + x + w * 0.5, b.y + y + h * 0.5);
    assert!(!app.st().keys.on());
    for want in [true, false] {
        app.cx.emit_window_event(Entity::root(), WindowEvent::MouseMove(px, py));
        app.lay_out();
        app.cx.emit_window_event(Entity::root(), WindowEvent::MouseDown(MouseButton::Left));
        app.lay_out();
        app.cx.emit_window_event(Entity::root(), WindowEvent::MouseUp(MouseButton::Left));
        app.lay_out();
        assert_eq!(app.st().keys.on(), want, "a click on the key turned it {}", if want { "on" } else { "off" });
        assert_eq!(app.st().menu_state().computer_keys, want, "Options > Computer MIDI Keyboard follows");
    }
}

#[test]
fn a_deleted_armed_track_is_not_armed() {
    in_child("tb1_tests::deleted_armed_in_its_own_process");
}

/// Review of TB1: an armed track that was deleted keeps its id in `s.arm`;
/// with no existing track armed, nothing is said.
#[test]
fn deleted_armed_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    crate::HOLD_PLAYHEAD.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut app = App::open();
    app.tap(Code::KeyM, 'm');
    app.send(crate::AppEvent::ToggleArm(1));
    assert_eq!(app.st().armed_lanes(), vec![1]);
    app.st().s.arrangement.update(|a| {
        a.lanes.remove(1);
    });
    assert!(app.st().armed_lanes().is_empty() && !app.st().s.arm.get_untracked().is_empty(), "the id stays in s.arm");
    app.send(crate::AppEvent::TogglePlay);
    app.send(crate::AppEvent::Tick);
    app.mark();
    app.tap(Code::KeyA, 'a');
    assert_eq!(app.status(), "-", "no existing track is armed");
}
