//! KB1: keys our vizia fork can't deliver aren't bound. The fork maps winit's
//! right Alt to no physical code (MK1's finding: it arrives as `NonConvert`),
//! so a binding to `Code::AltRight` could never fire; the in-window menu
//! bar's Alt toggle is the left Alt (and F10) only. That bar is drawn only
//! where `menubar::SHOWN` (Linux); on Windows and macOS the system's menu bar
//! has these keys, and the test checks none of them opens ours.

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;

use crate::AppState;

const CHILD: &str = "CARTWAVE_TEST_KEYS_CHILD";

fn in_child(test: &str) {
    let dir = std::env::temp_dir().join(format!("cartwave-{}-{}", test.replace("::", "-"), std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env("CARTWAVE_DATA_DIR", &dir)
        .env_remove("CARTWAVE_NO_AUTO_KEYS")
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

    fn press(&mut self, code: Code, k: Key, mods: Modifiers) {
        *self.cx.modifiers() = mods;
        self.cx.emit_window_event(Entity::root(), WindowEvent::KeyDown(code, Some(k.clone())));
        self.cx.emit_window_event(Entity::root(), WindowEvent::KeyUp(code, Some(k)));
        *self.cx.modifiers() = Modifiers::empty();
        self.lay_out();
        // A1: a key-up ends the note after `LINGER` and two ticks.
        std::thread::sleep(crate::computer_keys::LINGER);
        for _ in 0..2 {
            self.cx.context().emit(crate::AppEvent::Tick);
            self.lay_out();
        }
    }

    fn bar_open(&mut self) -> bool {
        self.cx.context().data::<AppState>().s.menubar.get_untracked().is_open()
    }
}

#[test]
fn the_menu_bar_s_alt_toggle_is_the_left_alt_only() {
    in_child("keys_tests::alt_in_its_own_process");
}

#[test]
fn alt_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let mut app = App::open();
    if !crate::menubar::SHOWN {
        // Windows and macOS: no in-window bar (`menubar::SHOWN`); the
        // system's own menu bar takes F10 and Alt, so none of them opens ours.
        for (code, k, m) in [(Code::F10, Key::F10, Modifiers::empty()), (Code::AltRight, Key::Alt, Modifiers::ALT), (Code::AltLeft, Key::Alt, Modifiers::ALT)] {
            app.press(code, k, m);
            assert!(!app.bar_open(), "{code:?}: no in-window menu bar here");
        }
        return;
    }
    app.press(Code::F10, Key::F10, Modifiers::empty());
    assert!(app.bar_open(), "F10 opens the menu bar");
    app.press(Code::AltRight, Key::Alt, Modifiers::ALT);
    assert!(app.bar_open(), "right Alt isn't bound: the bar stays open");
    app.press(Code::AltLeft, Key::Alt, Modifiers::ALT);
    assert!(!app.bar_open(), "left Alt leaves the bar");
}

// ───────────── RC3: the Computer MIDI Keyboard on the whole app ─────────────

impl App {
    /// A key down with `mods` held while the app handles it (`press` puts
    /// the modifiers back before the events are delivered).
    fn down(&mut self, code: Code, k: Key, mods: Modifiers) {
        *self.cx.modifiers() = mods;
        self.cx.emit_window_event(Entity::root(), WindowEvent::KeyDown(code, Some(k)));
        self.lay_out();
        *self.cx.modifiers() = Modifiers::empty();
    }

    /// A key pressed and released with `mods` held throughout.
    fn tap(&mut self, code: Code, k: Key, mods: Modifiers) {
        self.down(code, k.clone(), mods);
        *self.cx.modifiers() = mods;
        self.up(code, k);
        *self.cx.modifiers() = Modifiers::empty();
    }

    fn up(&mut self, code: Code, k: Key) {
        self.cx.emit_window_event(Entity::root(), WindowEvent::KeyUp(code, Some(k)));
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

    fn state(&mut self) -> &AppState {
        self.cx.context().data::<AppState>()
    }

    /// The note the keyboard sent last: (pitch, volume), on the selected track's channel.
    fn note(&mut self) -> Option<(u8, u8)> {
        let st = self.state();
        let t = st.preset_target(None).expect("a track");
        let crate::ids::Chan(chan) = st.s.arrangement.with_untracked(|a| a.channel_of(crate::ids::TrackIx(t))).unwrap_or(crate::ids::Chan(t));
        st.keys_note.map(|(c, p, v)| {
            assert_eq!(c as usize, chan, "the selected track's channel");
            (p, v)
        })
    }

    fn auto_mode(&mut self) -> bool {
        self.state().s.arrangement.with_untracked(|a| a.auto_mode)
    }
}

fn letter(c: char) -> Key {
    Key::Character(c.to_string())
}

#[test]
fn the_computer_keyboard_plays_c3_on_a_and_shift_keeps_the_shortcuts() {
    in_child("keys_tests::computer_keyboard_in_its_own_process");
}

#[test]
fn computer_keyboard_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let mut app = App::open();
    assert!(!app.state().keys.on(), "off at first (batch 6 spec §1.3)");
    // Off: A is Automation Mode, as before, and plays nothing.
    app.press(Code::KeyA, letter('a'), Modifiers::empty());
    assert!(app.auto_mode() && app.note().is_none(), "off: A is Automation Mode");
    app.press(Code::KeyA, letter('a'), Modifiers::empty());
    assert!(!app.auto_mode());

    // M turns it on: the menu's check, Settings ▸ MIDI's row and the status line follow.
    app.press(Code::KeyM, letter('m'), Modifiers::empty());
    assert!(app.state().keys.on() && crate::shortcuts::computer_keys());
    assert!(app.state().s.computer_keys.get_untracked());
    assert!(app.state().menu_state().computer_keys, "Options > Computer MIDI Keyboard is checked");
    let status = app.state().s.status.get_untracked();
    assert!(status.starts_with("Computer MIDI Keyboard on") && status.contains("C3 to C4"), "{status}");

    // A plays MIDI 60 (C3, as the manual names it) at velocity 100 (volume 12), until it comes up.
    app.down(Code::KeyA, letter('a'), Modifiers::empty());
    assert_eq!(app.note(), Some((60, 12)));
    assert!(!app.auto_mode(), "A no longer toggles Automation Mode");
    app.send(crate::AppEvent::Tick);
    assert!(app.state().s.midi.with_untracked(|m| m.note), "the display's MIDI light");
    // A repeat changes nothing; a second key takes the voice, and its release gives it back.
    app.down(Code::KeyA, letter('a'), Modifiers::empty());
    app.down(Code::KeyD, letter('d'), Modifiers::empty());
    assert_eq!(app.note(), Some((64, 12)));
    app.up(Code::KeyD, letter('d'));
    assert_eq!(app.note(), Some((60, 12)));
    app.up(Code::KeyA, letter('a'));
    assert_eq!(app.note(), None, "released");

    // Shift+A: Automation Mode while the keyboard is on (the manual's Shift rule); no note.
    app.tap(Code::KeyA, letter('A'), Modifiers::SHIFT);
    assert!(app.auto_mode() && app.note().is_none(), "Shift+A");
    app.tap(Code::KeyA, letter('A'), Modifiers::SHIFT);
    assert!(!app.auto_mode());

    // Z: an octave down (A plays 48); V: velocity 120 (volume 14).
    app.press(Code::KeyZ, letter('z'), Modifiers::empty());
    assert!(app.state().s.status.get_untracked().contains("C2 to C3"));
    app.press(Code::KeyV, letter('v'), Modifiers::empty());
    app.down(Code::KeyA, letter('a'), Modifiers::empty());
    assert_eq!(app.note(), Some((48, 14)));
    // The window losing the keyboard ends the note.
    app.cx.emit_window_event(Entity::root(), WindowEvent::WindowFocused(false));
    app.lay_out();
    assert_eq!(app.note(), None, "focus lost");

    // Settings ▸ MIDI's Off (and M again) turn it off; A is Automation Mode again.
    app.down(Code::KeyS, letter('s'), Modifiers::empty());
    assert!(app.note().is_some());
    app.send(crate::AppEvent::ComputerKeys(false));
    assert!(!app.state().keys.on() && !crate::shortcuts::computer_keys());
    assert_eq!(app.note(), None, "off ends the held note");
    app.up(Code::KeyS, letter('s'));
    app.press(Code::KeyM, letter('m'), Modifiers::empty());
    assert!(app.state().keys.on());
    app.press(Code::KeyM, letter('m'), Modifiers::empty());
    assert!(!app.state().keys.on());
    app.press(Code::KeyA, letter('a'), Modifiers::empty());
    assert!(app.auto_mode() && app.note().is_none(), "off again: A is Automation Mode");
}
