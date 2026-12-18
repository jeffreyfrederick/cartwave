//! A4: the Computer MIDI Keyboard's held keys light in the piano roll of
//! the track it plays, while held (through the system's repeat), and go out
//! when they come up. The headless app, key events only (SF1).

use std::time::Duration;

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;

use crate::AppState;

const CHILD: &str = "CARTWAVE_TEST_A4_CHILD";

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

    fn window(&mut self, we: WindowEvent) {
        self.cx.emit_window_event(Entity::root(), we);
        self.lay_out();
    }

    fn down(&mut self, code: Code, c: char) {
        self.window(WindowEvent::KeyDown(code, Some(Key::Character(c.to_string()))));
    }

    fn up(&mut self, code: Code, c: char) {
        self.window(WindowEvent::KeyUp(code, Some(Key::Character(c.to_string()))));
    }

    /// Time passes (longer than a key-up waits) and the app checks twice
    /// (the first check's marker comes back in between).
    fn wait(&mut self) {
        std::thread::sleep(crate::computer_keys::LINGER + Duration::from_millis(5));
        self.send(crate::AppEvent::Tick);
        self.send(crate::AppEvent::Tick);
    }

    /// The input method's repeat: a release and a press at once, then the
    /// time to the next repeat.
    fn repeat(&mut self, code: Code, c: char) {
        self.up(code, c);
        self.down(code, c);
        self.wait();
    }

    fn send(&mut self, e: crate::AppEvent) {
        self.cx.context().emit(e);
        self.lay_out();
    }

    fn st(&mut self) -> &AppState {
        self.cx.context().data::<AppState>()
    }

    fn held(&mut self) -> crate::computer_keys::HeldKeys {
        self.st().s.held_keys.get_untracked()
    }
}

#[test]
fn held_keys_light_in_the_piano_roll() {
    in_child("a4_held_keys_tests::held_keys_in_its_own_process");
}

#[test]
fn held_keys_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let mut app = App::open();
    app.down(Code::KeyM, 'm');
    app.up(Code::KeyM, 'm');
    app.wait();
    assert!(app.st().keys.on(), "the keyboard is on");
    assert_eq!(app.held().pitches, Vec::<u8>::new(), "nothing held: nothing lit");
    app.send(crate::AppEvent::ToggleArm(1));

    // A and D held: C3 and E3 light on the armed track's roll, not another's.
    app.down(Code::KeyA, 'a');
    app.down(Code::KeyD, 'd');
    let h = app.held();
    assert_eq!(h.pitches, vec![60, 64]);
    assert_eq!(h.on_lane(1), &[60, 64]);
    assert!(h.on_lane(0).is_empty(), "the keyboard plays track 2 only");
    // The system's repeat (a release and a press at once) keeps them lit.
    app.repeat(Code::KeyA, 'a');
    assert_eq!(app.held().pitches, vec![60, 64], "a repeat changes nothing");
    // A comes up: only E3 stays lit; D too: nothing.
    app.up(Code::KeyA, 'a');
    app.wait();
    assert_eq!(app.held().on_lane(1), &[64]);
    app.up(Code::KeyD, 'd');
    app.wait();
    assert_eq!(app.held(), Default::default(), "all keys up: nothing lit");

    // The window losing the keyboard ends a held key and its light.
    app.down(Code::KeyA, 'a');
    assert_eq!(app.held().pitches, vec![60]);
    app.window(WindowEvent::WindowFocused(false));
    assert_eq!(app.held(), Default::default());
}

/// A4: a held pitch lights its own row; one the piano rows don't reach
/// lights nothing (not the edge row a note would clamp to).
#[test]
fn a_held_pitch_lights_its_own_row() {
    use crate::notes::RowKind;
    use crate::views::piano_roll::held_row;
    let kind = RowKind::for_lane(0);
    let RowKind::Piano { lo, hi, .. } = kind else { panic!("a pulse track has piano rows") };
    assert_eq!(held_row(kind, 60), Some((60 - lo) as u32));
    if lo > 0 {
        assert_eq!(held_row(kind, lo - 1), None);
    }
    if hi < 127 {
        assert_eq!(held_row(kind, hi + 1), None);
    }
    // The noise rows light the drum the pitch plays.
    assert_eq!(held_row(RowKind::Noise, 60), Some(RowKind::Noise.row_of(60)));
}

/// A4: a lit key names its note (every one, not only the Cs); a drum row
/// its drum.
#[test]
fn a_lit_key_names_its_note() {
    use crate::notes::RowKind;
    use crate::views::piano_roll::{held_label, held_row};
    let kind = RowKind::for_lane(0);
    let e3 = held_row(kind, 64).unwrap();
    assert_eq!(held_label(kind, e3, &[]).as_deref(), Some("E3"));
    let names = vec!["Kick".to_string(), "Snare".to_string()];
    assert_eq!(held_label(RowKind::Noise, 1, &names).as_deref(), Some("Snare"));
}
