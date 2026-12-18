//! RC4: monitoring, the UI's side. Which tracks hear what is played (the
//! armed ones, else the selected one), and the Computer MIDI Keyboard's
//! messages to the engine. Stand-in input only: key events in a headless app
//! (no engine: `CARTWAVE_AUDIO` is off in tests), MIDI bytes in the test. No
//! MIDI device, no audio device, no window. The engine side (the delay, the
//! console channel, the studio voices, the audio-thread rule) is tested in
//! `engine::monitor`.

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;

use crate::computer_keys::messages;
use crate::AppState;

#[test]
fn the_keyboard_sends_a_note_off_and_a_note_on_only_when_the_note_changes() {
    // Nothing to nothing; the same note held (a track change only).
    assert_eq!(messages(None, None), (None, None));
    assert_eq!(messages(Some((60, 12)), Some((60, 100))), (None, None), "velocity 100 is volume 12");
    // A key goes down, another replaces it, it goes up.
    assert_eq!(messages(None, Some((60, 100))), (None, Some([0x90, 60, 100])));
    assert_eq!(messages(Some((60, 12)), Some((62, 100))), (Some([0x80, 60, 0]), Some([0x90, 62, 100])));
    assert_eq!(messages(Some((62, 12)), None), (Some([0x80, 62, 0]), None));
    // The same key at another velocity (C / V while held): struck again.
    assert_eq!(messages(Some((60, 12)), Some((60, 127))), (None, Some([0x90, 60, 127])));
    // Velocity 0 would be a note-off: never sent as a note-on.
    assert_eq!(messages(None, Some((60, 0))).1, Some([0x90, 60, 1]));
}

const CHILD: &str = "CARTWAVE_TEST_MONITOR_CHILD";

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

    fn send(&mut self, e: crate::AppEvent, mods: Modifiers) {
        *self.cx.modifiers() = mods;
        self.cx.context().emit(e);
        self.lay_out();
        *self.cx.modifiers() = Modifiers::empty();
    }

    fn st(&mut self) -> &AppState {
        self.cx.context().data::<AppState>()
    }

    /// (console lanes, studio ids) that listen now.
    fn listening(&mut self) -> (u8, Vec<u32>) {
        let t = self.st().monitor_targets();
        (t.lanes, t.studio().to_vec())
    }

    fn select(&mut self, lane: usize) {
        let st = self.st();
        st.s.arrangement.update(|a| a.track_sel = vec![lane]);
        st.s.lane_sel.set(lane);
    }
}

fn command() -> Modifiers {
    if crate::shortcuts::MACOS {
        Modifiers::SUPER
    } else {
        Modifiers::CTRL
    }
}

#[test]
fn the_armed_tracks_listen_else_the_selected_one() {
    in_child("monitor_rc4_tests::listening_in_its_own_process");
}

#[test]
fn listening_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let mut app = App::open();
    let chip = app.st().heard_target();
    // Track 3 becomes a studio track (no channel); the others stay locked.
    let (chans, id3) = app.st().s.arrangement.with_untracked(|a| {
        let chans: Vec<Option<usize>> = a.lanes.iter().map(|l| a.console(l, chip)).collect();
        (chans, a.lanes[3].id)
    });
    assert!(chans.len() >= 4 && chans[..3].iter().all(Option::is_some), "the starting song's first tracks are locked: {chans:?}");
    app.st().s.arrangement.update(|a| a.lanes[3].channel = None);
    assert_eq!(app.st().s.arrangement.with_untracked(|a| a.console(&a.lanes[3], chip)), None);
    let bit = |i: usize| 1u8 << chans[i].unwrap();

    // Nothing armed: the selected track plays (spec question 8), and follows
    // the selection.
    assert!(app.st().armed_lanes().is_empty());
    app.select(1);
    assert_eq!(app.listening(), (bit(1), vec![]));
    app.select(3);
    assert_eq!(app.listening(), (0, vec![id3]), "a studio track listens by its id");

    // Armed tracks listen (Live's Auto, the manual §17.1, §19.2), all of
    // them, whatever is selected.
    app.send(crate::AppEvent::ToggleArm(0), Modifiers::empty());
    app.select(2);
    assert_eq!(app.listening(), (bit(0), vec![]), "the armed track, not the selected one");
    app.send(crate::AppEvent::ToggleArm(3), command());
    app.send(crate::AppEvent::ToggleArm(2), command());
    assert_eq!(app.listening(), (bit(0) | bit(2), vec![id3]));
    // Disarming them all gives it back to the selection.
    for t in [0, 2, 3] {
        app.send(crate::AppEvent::ToggleArm(t), command());
    }
    assert!(app.st().armed_lanes().is_empty());
    app.select(1);
    assert_eq!(app.listening(), (bit(1), vec![]));

    // The keyboard's note still reports the first armed track's channel (RC5).
    app.send(crate::AppEvent::ToggleArm(2), Modifiers::empty());
    app.select(0);
    *app.cx.modifiers() = Modifiers::empty();
    for down in [true, false] {
        let k = Some(Key::Character("m".into()));
        app.cx.emit_window_event(Entity::root(), if down { WindowEvent::KeyDown(Code::KeyM, k) } else { WindowEvent::KeyUp(Code::KeyM, k) });
        app.lay_out();
    }
    app.cx.emit_window_event(Entity::root(), WindowEvent::KeyDown(Code::KeyA, Some(Key::Character("a".into()))));
    app.lay_out();
    let chan2 = app.st().s.arrangement.with_untracked(|a| a.channel_of(crate::ids::TrackIx(2))).map(|c| c.0 as u8);
    assert_eq!(app.st().keys_note.map(|n| (n.0, n.1)), chan2.map(|c| (c, 60)), "A plays MIDI 60 on the armed track");
    app.cx.emit_window_event(Entity::root(), WindowEvent::KeyUp(Code::KeyA, Some(Key::Character("a".into()))));
    app.lay_out();
    // A1: a key-up ends the note after `LINGER` and two ticks.
    std::thread::sleep(crate::computer_keys::LINGER);
    for _ in 0..2 {
        app.cx.context().emit(crate::AppEvent::Tick);
        app.lay_out();
    }
    assert_eq!(app.st().keys_note, None);
}
