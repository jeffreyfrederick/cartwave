//! A1: a key held on the Computer MIDI Keyboard records one note, in Record
//! and in Capture, and plays one note, even when the system's repeat comes
//! as a release and a press at once (fcitx5 on Wayland sends it so). The
//! headless app, key events only (SF1): no window, no device.

use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;

use crate::state::PPQ;
use crate::AppState;

const Q: f64 = PPQ as f64;
const CHILD: &str = "CARTWAVE_TEST_A1_CHILD";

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
        self.wait_with(|| crate::AppEvent::Tick);
    }

    /// The same with the key-ups' own scheduled checks.
    fn wait_with(&mut self, e: fn() -> crate::AppEvent) {
        std::thread::sleep(crate::computer_keys::LINGER + Duration::from_millis(5));
        self.send(e());
        self.send(e());
    }

    /// The input method's repeat: a release and a press at once, then the
    /// time to the next repeat.
    fn repeat(&mut self, code: Code, c: char) {
        self.up(code, c);
        self.down(code, c);
        self.wait();
    }

    /// The same repeat with its release and press a frame apart: in the
    /// pass that reads the press, the toolkit's timers and the key-up's
    /// scheduled checks come first, all before the press.
    fn repeat_split(&mut self, code: Code, c: char) {
        self.up(code, c);
        std::thread::sleep(crate::computer_keys::LINGER + Duration::from_millis(5));
        self.cx.context().emit(crate::AppEvent::Tick);
        self.cx.context().emit(crate::AppEvent::KeyUpsDue);
        self.cx.context().emit(crate::AppEvent::KeyUpsDue);
        self.cx.emit_window_event(Entity::root(), WindowEvent::KeyDown(code, Some(Key::Character(c.to_string()))));
        self.lay_out();
        self.wait();
    }

    fn send(&mut self, e: crate::AppEvent) {
        self.cx.context().emit(e);
        self.lay_out();
    }

    fn st(&mut self) -> &AppState {
        self.cx.context().data::<AppState>()
    }

    fn at(&mut self, ticks: f64) {
        self.st().s.transport.update(|t| t.playhead_ticks = ticks);
    }

    fn take_notes(&mut self) -> usize {
        self.st().s.recording.with_untracked(|r| r.take.as_ref().map_or(0, |t| t.notes.len()))
    }
}

fn clock(secs: f64) {
    crate::capture::TEST_CLOCK_NS.store((secs * 1e9) as u64, Relaxed);
}

#[test]
fn a_held_key_is_one_note_in_record_capture_and_play() {
    in_child("a1_held_key_tests::held_key_in_its_own_process");
}

#[test]
fn held_key_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    crate::HOLD_PLAYHEAD.store(true, Relaxed);
    clock(1.0);
    let mut app = App::open();
    app.st().s.transport.update(|t| t.bpm = 120.0);
    app.down(Code::KeyM, 'm');
    app.up(Code::KeyM, 'm');
    app.wait();
    assert!(app.st().keys.on(), "the keyboard is on");
    app.send(crate::AppEvent::ToggleArm(1));
    assert_eq!(app.st().armed_lanes(), vec![1]);

    // Record: A held from beat 1 to beat 3 through 20 repeats.
    app.at(0.0);
    app.send(crate::AppEvent::Record(false));
    assert!(app.st().rec.as_ref().is_some_and(|r| r.recording()), "recording");
    app.at(Q);
    app.down(Code::KeyA, 'a');
    let note = app.st().keys_note;
    assert!(note.is_some_and(|n| n.1 == 60), "A plays C3: {note:?}");
    for i in 0..20 {
        app.at(Q + (i as f64 + 1.0) * Q / 10.0);
        if i % 4 == 3 {
            app.repeat_split(Code::KeyA, 'a');
        } else {
            app.repeat(Code::KeyA, 'a');
        }
        // Playing: the note never stops or starts again (no new message).
        assert_eq!(app.st().keys_note, note, "repeat {i}: the same note sounds on");
        assert_eq!(app.take_notes(), 1, "repeat {i}: one note in the take");
    }
    app.at(3.0 * Q);
    app.up(Code::KeyA, 'a');
    // The playhead moves on before the key-up's wait is over: the note
    // still ends where the key came up.
    app.at(3.5 * Q);
    app.wait();
    assert_eq!(app.st().keys_note, None, "the release ends the sound");
    app.at(4.0 * Q);
    app.send(crate::AppEvent::Stop);
    let st = app.st().record_state();
    let q = PPQ;
    assert_eq!(st.last_notes, vec![[q, 2 * q, 60, 12]], "one note, from beat 1 to where the key came up");

    // The take's clip out of the way: a capture over it would go into it
    // (Phase B), and this checks one held key, not a merge.
    let taken: Vec<u32> = st.last_clips.iter().map(|c| c[0]).collect();
    app.st().s.arrangement.update(|a| a.clips.retain(|c| !taken.contains(&c.id)));
    // Capture (stopped, Record off): A held one second through 20 repeats.
    app.at(0.0);
    clock(10.0);
    app.down(Code::KeyA, 'a');
    for i in 0..20 {
        clock(10.0 + (i as f64 + 1.0) * 0.04);
        app.repeat(Code::KeyA, 'a');
    }
    clock(11.0);
    app.up(Code::KeyA, 'a');
    clock(11.5);
    app.wait();
    clock(12.0);
    app.send(crate::AppEvent::Capture);
    app.send(crate::AppEvent::Tick);
    let st = app.st().record_state();
    assert_eq!(st.last_notes, vec![[0, 2 * q, 60, 12]], "one note, one second at 120 BPM");

    // A real release and a later press are two notes.
    app.at(0.0);
    app.send(crate::AppEvent::Record(false));
    app.at(Q);
    app.down(Code::KeyS, 's');
    app.at(1.5 * Q);
    app.up(Code::KeyS, 's');
    app.wait();
    app.at(2.0 * Q);
    app.down(Code::KeyS, 's');
    app.at(2.5 * Q);
    app.up(Code::KeyS, 's');
    app.wait();
    app.at(3.0 * Q);
    app.send(crate::AppEvent::Stop);
    let st = app.st().record_state();
    assert_eq!(st.last_notes, vec![[q, q / 2, 62, 12], [2 * q, q / 2, 62, 12]], "two presses, two notes");

    // K (C4) let go and, within the wait, X moves the range up and A plays
    // C4 too: K's release ends first, so A's note lasts until A comes up.
    app.at(0.0);
    app.send(crate::AppEvent::Record(false));
    app.at(Q);
    app.down(Code::KeyK, 'k');
    app.at(2.0 * Q);
    app.down(Code::KeyX, 'x');
    app.up(Code::KeyK, 'k');
    app.down(Code::KeyA, 'a');
    app.up(Code::KeyX, 'x');
    app.wait();
    app.at(3.0 * Q);
    app.up(Code::KeyA, 'a');
    app.wait();
    app.at(4.0 * Q);
    app.send(crate::AppEvent::Stop);
    let st = app.st().record_state();
    assert_eq!(st.last_notes, vec![[q, q, 72, 12], [2 * q, q, 72, 12]], "C4 twice, the second one whole");
    // Back down an octave for anything after.
    app.down(Code::KeyZ, 'z');
    app.up(Code::KeyZ, 'z');
    app.wait();
    assert_eq!(app.st().keys.octave(), 0);

    // A key-up waiting when the window loses the keyboard, when the
    // keyboard turns off, or when Stop ends the take: the note ends where
    // the key came up, and nothing sounds on.
    app.at(0.0);
    app.send(crate::AppEvent::Record(false));
    app.at(Q);
    app.down(Code::KeyA, 'a');
    app.at(1.5 * Q);
    app.up(Code::KeyA, 'a');
    app.at(1.75 * Q);
    app.window(WindowEvent::WindowFocused(false));
    assert_eq!(app.st().keys_note, None, "focus lost: silent");
    app.at(2.0 * Q);
    app.down(Code::KeyS, 's');
    app.at(2.5 * Q);
    app.up(Code::KeyS, 's');
    app.at(2.75 * Q);
    app.down(Code::KeyM, 'm');
    app.up(Code::KeyM, 'm');
    assert!(!app.st().keys.on(), "M turned the keyboard off");
    assert_eq!(app.st().keys_note, None, "keyboard off: silent");
    app.down(Code::KeyM, 'm');
    app.up(Code::KeyM, 'm');
    app.wait_with(|| crate::AppEvent::KeyUpsDue);
    assert!(app.st().keys.on());
    app.at(3.0 * Q);
    app.down(Code::KeyD, 'd');
    app.at(3.5 * Q);
    app.up(Code::KeyD, 'd');
    app.at(3.75 * Q);
    app.send(crate::AppEvent::Stop);
    app.wait_with(|| crate::AppEvent::KeyUpsDue);
    assert_eq!(app.st().keys_note, None, "the waiting release ended the sound");
    let st = app.st().record_state();
    assert_eq!(st.last_notes, vec![[q, q / 2, 60, 12], [2 * q, q / 2, 62, 12], [3 * q, q / 2, 64, 12]], "each ends where its key came up");
}
