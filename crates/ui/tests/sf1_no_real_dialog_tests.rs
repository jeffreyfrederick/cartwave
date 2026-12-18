//! SF1: no test opens a real dialog. On 2026-12-12 a test reached the app's
//! close path with a song that had changes, and the system's save question
//! (zenity) opened on the desktop the tests ran beside. Native dialogs are now
//! off in the library: only the app's `main` turns them on. A test that
//! reaches one panics; a test that needs an answer uses the seam
//! (`AppEvent::AnswerQuestions`).
//!
//! The proof uses stand-ins only: every test runs in a child process whose
//! environment can't reach a desktop even if the guard failed (no display
//! variables, no session bus, `XDG_RUNTIME_DIR` and `PATH` pointing at an
//! empty folder, so neither zenity nor the desktop portal can be found).

use std::path::PathBuf;

use ui::{AppEvent, AppState, QuestionAnswer, Signals};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;

const CHILD: &str = "CARTWAVE_TEST_SF1_CHILD";

fn scratch(test: &str) -> PathBuf {
    std::env::temp_dir().join(format!("cartwave-sf1-{test}-{}", std::process::id()))
}

/// Runs `test` again in a child process with no way to a desktop; returns
/// whether it passed and its output.
fn in_child(test: &str) -> (bool, String) {
    in_child_with(test, true).0
}

/// [`in_child`], with or without a temporary `CARTWAVE_DATA_DIR`; also
/// whether anything appeared in the child's home folder (where the real data
/// folder would be: `HOME` is the scratch folder).
fn in_child_with(test: &str, data_dir: bool) -> ((bool, String), bool) {
    let dir = scratch(test);
    let _ = std::fs::remove_dir_all(&dir);
    let empty = dir.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture", "--test-threads=1"])
        .env_clear()
        .env("PATH", &empty)
        .env("XDG_RUNTIME_DIR", &empty)
        .env("HOME", &dir)
        .envs(data_dir.then(|| ("CARTWAVE_DATA_DIR", dir.join("data"))))
        .env(CHILD, "1")
        .output()
        .unwrap();
    // The real data folder's places under the child's HOME (Linux, macOS,
    // and Windows' APPDATA is unset in the child).
    let home_touched = [".local", "Library"].iter().any(|d| dir.join(d).exists());
    let _ = std::fs::remove_dir_all(&dir);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    ((out.status.success() && text.contains("1 passed"), text), home_touched)
}

fn is_child() -> bool {
    std::env::var_os(CHILD).is_some()
}

struct App {
    cx: BackendContext,
    ev: EventManager,
    s: Signals,
}

impl App {
    fn new() -> App {
        let cx = ui::headless::app();
        let s = cx.data::<AppState>().s;
        let mut cx = BackendContext::new(cx);
        cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(1208, 720), 1.0);
        cx.set_window_size(Entity::root(), 1208.0, 720.0);
        let mut app = App { cx, ev: EventManager::new(), s };
        app.send(AppEvent::Tick);
        app
    }

    fn frame(&mut self) {
        for _ in 0..3 {
            self.ev.flush_events(self.cx.context(), |_| {});
            self.cx.process_style_updates();
            self.cx.process_visual_updates();
        }
    }

    fn send(&mut self, e: AppEvent) {
        self.cx.context().with_current(Entity::root(), |cx| cx.emit(e));
        self.frame();
    }

    /// A tempo change: the song now has changes to save.
    fn edit(&mut self) {
        let bpm = self.s.transport.get_untracked().bpm;
        self.send(AppEvent::SetBpm(bpm + 10.0));
        self.send(AppEvent::Commit);
        assert!(self.s.dirty.get_untracked(), "the edit left changes to save");
    }

    /// The window's close button: whether the session ended (the app quit).
    fn close(&mut self) -> bool {
        self.cx.emit_window_event(Entity::root(), WindowEvent::WindowClose);
        self.frame();
        let dir = PathBuf::from(std::env::var_os("CARTWAVE_DATA_DIR").unwrap());
        !dir.join("session.running").exists()
    }
}

/// The incident's path: closing a song with changes, no answer given. On
/// Windows and macOS the save question is the system's: it refuses to open
/// and the test panics, saying why. On Linux the save question is never a
/// native dialog (CR1, `no_ask::native_save_question`: zenity blocks the
/// window's thread), so nothing real can open there: Cartwave's own question
/// opens in the window, the window stays, and the child passes. The guard on
/// Linux's native path (zenity through `native_async`) is proved by
/// `the_open_chooser_panics_under_a_test`.
#[test]
fn closing_a_song_with_changes_without_the_seam_panics_instead_of_opening_a_dialog() {
    let name = "closing_a_song_with_changes_without_the_seam_panics_instead_of_opening_a_dialog";
    if !is_child() {
        let (passed, text) = in_child(name);
        if cfg!(target_os = "linux") {
            assert!(passed, "Linux asks in the window, no real dialog:\n{text}");
            assert!(!text.contains("a test tried to open a real dialog"), "{text}");
            return;
        }
        assert!(!passed, "the child should have panicked:\n{text}");
        assert!(text.contains("a test tried to open a real dialog: the save question"), "{text}");
        assert!(text.contains("AppEvent::AnswerQuestions"), "the message names the seam:\n{text}");
        return;
    }
    let mut app = App::new();
    app.edit();
    let quit = app.close();
    // Reached only on Linux (elsewhere `close` panics in the guard).
    assert!(!quit, "the window stays while the question waits");
    assert!(app.s.save_question.get_untracked().is_some(), "Cartwave's own save question is in the window");
    assert!(app.s.dirty.get_untracked(), "the changes stay");
}

/// The seam: Don't Save closes the window with no dialog at all, native or
/// Cartwave's own.
#[test]
fn the_seam_answers_dont_save_and_the_window_closes() {
    if !is_child() {
        let (passed, text) = in_child("the_seam_answers_dont_save_and_the_window_closes");
        assert!(passed, "{text}");
        return;
    }
    let mut app = App::new();
    app.send(AppEvent::AnswerQuestions(Some(QuestionAnswer::DontSave)));
    app.edit();
    assert!(app.close(), "Don't Save: the app quits");
    assert!(app.s.save_question.get_untracked().is_none(), "no question in the window either");
}

/// The seam: Cancel keeps the window and the changes.
#[test]
fn the_seam_answers_cancel_and_the_window_stays() {
    if !is_child() {
        let (passed, text) = in_child("the_seam_answers_cancel_and_the_window_stays");
        assert!(passed, "{text}");
        return;
    }
    let mut app = App::new();
    app.send(AppEvent::AnswerQuestions(Some(QuestionAnswer::Cancel)));
    app.edit();
    assert!(!app.close(), "Cancel: the app stays");
    assert!(app.s.dirty.get_untracked(), "the changes stay");
    assert!(app.s.save_question.get_untracked().is_none(), "no question in the window");
}

/// File > Open: the native chooser refuses to open under a test.
#[test]
fn the_open_chooser_panics_under_a_test() {
    let name = "the_open_chooser_panics_under_a_test";
    if !is_child() {
        let (passed, text) = in_child(name);
        assert!(!passed, "the child should have panicked:\n{text}");
        assert!(text.contains("a test tried to open a real dialog: the file chooser (Open)"), "{text}");
        return;
    }
    let mut app = App::new();
    app.send(AppEvent::Run(ui::shortcuts::Action::Open));
}

/// The real data folder is refused under a test, as real dialogs are: a test
/// that builds the app without `CARTWAVE_DATA_DIR` panics before it reads
/// the user's settings or writes a session marker, and nothing is written
/// where the real folder would be.
#[test]
fn the_real_data_folder_panics_under_a_test() {
    let name = "the_real_data_folder_panics_under_a_test";
    if !is_child() {
        let ((passed, text), home_touched) = in_child_with(name, false);
        assert!(!passed, "the child should have panicked:\n{text}");
        assert!(text.contains("a test reached the user's real Cartwave data folder"), "{text}");
        assert!(!home_touched, "nothing is written where the real data folder would be:\n{text}");
        return;
    }
    let _app = App::new();
}

/// With `CARTWAVE_DATA_DIR` set, the data folder is that one, guard or not.
#[test]
fn a_temporary_data_folder_is_used_under_a_test() {
    let name = "a_temporary_data_folder_is_used_under_a_test";
    if !is_child() {
        let ((passed, text), home_touched) = in_child_with(name, true);
        assert!(passed, "{text}");
        assert!(!home_touched, "{text}");
        return;
    }
    let dir = PathBuf::from(std::env::var_os("CARTWAVE_DATA_DIR").unwrap());
    assert_eq!(ui::file::data_dir(), Some(dir.clone()));
    let _app = App::new();
    assert!(dir.join("session.running").exists(), "the session marker is in the temporary folder");
}
