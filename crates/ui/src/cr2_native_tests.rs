//! CR2: no native dialog blocks the window's thread on Linux (the whole app
//! built with no window, each test in a process of its own). zenity is a
//! stand-in script first on PATH: it never draws anything, waits as a person
//! reading it does, then answers. The app asks, keeps answering ticks while
//! the dialog is open, and goes on with the answer. Also: Ctrl+Q quits (Live
//! 42.3), and the review of CR1's B1 and F6.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;

#[cfg(target_os = "linux")]
use crate::native_async::{parse, zenity_args, Answer, Ask};
use crate::save_question::Answer as Sq;
use crate::shortcuts::{self, Action, Ctx};
use crate::{bank, AppEvent, AppState};

const CHILD: &str = "CARTWAVE_TEST_CR2_CHILD";

const STANDIN: &str = "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$CR2_ZEN_LOG\"\nsleep \"$CR2_ZEN_DELAY\"\ncase \"$*\" in\n  *--file-selection*) if [ -n \"$CR2_ZEN_FILE\" ]; then printf '%s\\n' \"$CR2_ZEN_FILE\"; exit 0; fi; exit 1 ;;\n  *--question*) [ \"$CR2_ZEN_ANSWER\" = ok ] && exit 0; exit 1 ;;\nesac\nexit 1\n";

/// Runs `test` in a child process; `zen`: the stand-in zenity answers with
/// this file (`Some("")`: Cancel) after `delay` s, and native dialogs are
/// allowed there (only the stand-in can open).
fn in_child(test: &str, zen: Option<(&str, &str)>) {
    let dir = std::env::temp_dir().join(format!("cartwave-{}-{}", test.replace("::", "-"), std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", test, "--nocapture"]).env("CARTWAVE_DATA_DIR", dir.join("data")).env("CARTWAVE_AUDIO", "0").env(CHILD, "1").env("CR2_DIR", &dir).env("CARTWAVE_STATE_OUT", dir.join("state.json"));
    // The state file is a dev-mode hook: on in a debug build, and in a release
    // build (the gates' test-release) only through CARTWAVE_DEV (TF2).
    cmd.env("CARTWAVE_DEV", "1");
    if let Some((file, delay)) = zen {
        let z = dir.join("bin").join("zenity");
        std::fs::write(&z, STANDIN).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&z, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = format!("{}:/usr/bin:/bin", dir.join("bin").display());
        cmd.env("PATH", path).env("CR2_ZEN_FILE", file).env("CR2_ZEN_DELAY", delay).env("CR2_ZEN_LOG", dir.join("zenity.log")).env("CR2_ZEN_ANSWER", "ok").env_remove("CARTWAVE_NO_DIALOGS").env("CR2_ALLOW", "1");
    }
    let out = cmd.output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success() && text.contains("1 passed"), "{text}");
}

fn is_child() -> bool {
    std::env::var_os(CHILD).is_some()
}

fn dir() -> PathBuf {
    PathBuf::from(std::env::var_os("CR2_DIR").expect("in the child"))
}

struct App {
    cx: BackendContext,
    ev: EventManager,
}

impl App {
    fn open() -> App {
        if std::env::var_os("CR2_ALLOW").is_some() {
            crate::dialogs::allow_native_dialogs();
        }
        let mut app = App { cx: BackendContext::new(crate::headless::app()), ev: EventManager::new() };
        app.cx.set_scale_factor(1.0);
        app.cx.set_window_size(Entity::root(), 1440.0, 900.0);
        app.lay_out();
        app.send(AppEvent::Tick);
        if app.state(|s| s.s.recovery_offer.get_untracked()) {
            app.send(AppEvent::RecoverDiscard);
        }
        if app.state(|s| s.s.modal.with_untracked(|m| m.is_some())) {
            app.state(|s| s.s.modal.set(None));
        }
        app
    }

    fn lay_out(&mut self) {
        for _ in 0..2 {
            self.cx.process_style_updates();
            self.cx.process_visual_updates();
            self.ev.flush_events(self.cx.context(), |_| {});
        }
    }

    fn send(&mut self, e: AppEvent) {
        self.cx.with_current(Entity::root(), |cx| cx.emit(e));
        self.lay_out();
    }

    fn state<R>(&mut self, f: impl FnOnce(&AppState) -> R) -> R {
        f(self.cx.context().data::<AppState>())
    }

    /// Ticks as the window does (every 16 ms) until the native dialog has
    /// answered; how many ticks ran while it was open.
    fn tick_until_answered(&mut self, most: Duration) -> usize {
        let t0 = Instant::now();
        let mut n = 0;
        while self.state(|s| s.native_open()) && t0.elapsed() < most {
            self.send(AppEvent::Tick);
            n += 1;
            std::thread::sleep(Duration::from_millis(16));
        }
        n
    }

    fn edit(&mut self) {
        let p = bank::index_of("Soft Triangle Lead").unwrap();
        self.send(AppEvent::AssignPreset { lane: Some(2), preset: p });
    }

    fn quitting(&mut self) -> bool {
        self.state(|s| s.quitting)
    }
}

fn zen_log() -> String {
    std::fs::read_to_string(dir().join("zenity.log")).unwrap_or_default()
}

/// File > Open on Linux: the chooser is its own process; the event returns
/// at once, the window keeps ticking for the second the chooser is open, then
/// the chosen song opens.
#[test]
fn open_asks_in_its_own_process_and_the_window_keeps_answering() {
    if !is_child() {
        let d = std::env::temp_dir().join(format!("cartwave-cr2-open-{}.cartwave", std::process::id()));
        in_child("cr2_native_tests::open_asks_in_its_own_process_and_the_window_keeps_answering", Some((d.to_str().unwrap(), "1")));
        let _ = std::fs::remove_file(d);
        return;
    }
    if !cfg!(target_os = "linux") {
        return;
    }
    let want = std::env::var("CR2_ZEN_FILE").unwrap();
    let mut app = App::open();
    let song = app.state(|s| s.project());
    crate::file::save(&song, Path::new(&want)).expect("setup: a song to open");
    let t0 = Instant::now();
    app.send(AppEvent::OpenProject);
    assert!(t0.elapsed() < Duration::from_millis(500), "OpenProject waited {:?} for the chooser", t0.elapsed());
    assert!(app.state(|s| s.native_open()), "the chooser is open in its own process");
    let ticks = app.tick_until_answered(Duration::from_secs(10));
    assert!(ticks >= 20, "the window ticked {ticks} times while the chooser was open (1 s)");
    assert!(zen_log().contains("--file-selection"), "{}", zen_log());
    assert_eq!(app.state(|s| s.s.file_path.get_untracked()), want, "the chosen song opened");
}

/// Quit, untitled song, Save in the save question: the Save As chooser is
/// its own process (CR1's measured exit 1 on Wayland); once a file is
/// chosen the song is saved there and the window closes.
#[test]
fn quitting_an_untitled_song_with_save_waits_for_the_chooser_then_closes() {
    if !is_child() {
        let f = std::env::temp_dir().join(format!("cartwave-cr2-save-{}.cartwave", std::process::id()));
        let _ = std::fs::remove_file(&f);
        in_child("cr2_native_tests::quitting_an_untitled_song_with_save_waits_for_the_chooser_then_closes", Some((f.to_str().unwrap(), "1")));
        // The child does nothing off Linux (the stand-in zenity is Linux only).
        assert!(!cfg!(target_os = "linux") || f.exists(), "saved to the chosen file");
        let _ = std::fs::remove_file(f);
        return;
    }
    if !cfg!(target_os = "linux") {
        return;
    }
    let mut app = App::open();
    app.state(|s| s.s.file_path.set(String::new()));
    app.edit();
    app.send(AppEvent::Run(Action::Quit));
    assert!(app.state(|s| s.s.save_question.get_untracked().is_some()), "Cartwave's own question");
    let t0 = Instant::now();
    app.send(AppEvent::SaveQuestion(Sq::Save));
    assert!(t0.elapsed() < Duration::from_millis(500), "Save waited {:?}", t0.elapsed());
    assert!(app.state(|s| s.native_open()), "the Save As chooser is open in its own process");
    assert!(!app.quitting(), "not closed before a file is chosen");
    let ticks = app.tick_until_answered(Duration::from_secs(10));
    assert!(ticks >= 20, "{ticks} ticks while the chooser was open");
    assert!(zen_log().contains("--save"), "{}", zen_log());
    assert!(app.quitting(), "saved, then the window closes");
}

/// The same, the chooser canceled: nothing saved, the window stays, and a
/// later save doesn't close it.
#[test]
fn a_canceled_chooser_keeps_the_window() {
    if !is_child() {
        return in_child("cr2_native_tests::a_canceled_chooser_keeps_the_window", Some(("", "0.3")));
    }
    if !cfg!(target_os = "linux") {
        return;
    }
    let mut app = App::open();
    app.state(|s| s.s.file_path.set(String::new()));
    app.edit();
    app.send(AppEvent::Run(Action::Quit));
    app.send(AppEvent::SaveQuestion(Sq::Save));
    app.tick_until_answered(Duration::from_secs(10));
    assert!(!app.quitting(), "the window stays");
    assert!(app.state(|s| s.after_save.is_none()), "nothing runs later");
    assert!(app.state(|s| s.s.file_path.get_untracked().is_empty()), "nothing saved");
}

// Review B5: zenity and its paths are Linux's.
#[cfg(target_os = "linux")]
#[test]
fn zenity_is_asked_as_rfd_asked_it_and_its_answers_read_right() {
    let c = crate::dialogs::Chooser { filters: vec![("Cartwave project".into(), vec!["cartwave".into()])], folder: Some(PathBuf::from("/songs")), name: Some("a.cartwave".into()) };
    let save = Ask::File { save: true, chooser: c.clone(), what: "Save".into(), title: None };
    assert_eq!(zenity_args(&save), ["--file-selection", "--save", "--confirm-overwrite", "--filename=/songs/a.cartwave", "--file-filter=Cartwave project | *.cartwave"]);
    assert_eq!(parse(&save, Some(0), "/songs/b.cartwave\n"), Answer::File(PathBuf::from("/songs/b.cartwave")));
    assert_eq!(parse(&save, Some(1), ""), Answer::Canceled);
    assert_eq!(parse(&save, None, ""), Answer::Canceled, "killed");
    let q = Ask::Question { text: "Save?".into(), first: "Save".into(), second: Some("Don't Save".into()) };
    assert!(zenity_args(&q).contains(&"--extra-button=Don't Save".to_string()));
    assert_eq!(parse(&q, Some(0), ""), Answer::Button(true));
    assert_eq!(parse(&q, Some(1), "Don't Save\n"), Answer::Button(false));
    assert_eq!(parse(&q, Some(1), ""), Answer::Canceled);
}

/// Live 42.3: Quit is Ctrl+Q on Windows (and here on Linux); Alt+F4 stays.
#[test]
fn ctrl_q_quits_as_in_live() {
    if cfg!(target_os = "macos") {
        return;
    }
    assert_eq!(shortcuts::lookup_with(Code::KeyQ, &Modifiers::CTRL, Ctx::Arrangement, false), Some(Action::Quit));
    assert_eq!(shortcuts::lookup_with(Code::KeyQ, &Modifiers::CTRL, Ctx::PianoRoll, false), Some(Action::Quit));
    // Alt+F4 stays the system's (it closes the window, which asks to save).
    assert_eq!(shortcuts::lookup_with(Code::F4, &Modifiers::ALT, Ctx::Arrangement, false), None);
}

/// Review of CR1, B1 (the owner's OS4 path): unsaved work, the Export
/// dialog open, then the window's close: the Export dialog closes and the
/// save question opens; Don't Save closes the window.
#[test]
fn closing_with_the_export_dialog_open_asks_to_save() {
    if !is_child() {
        return in_child("cr2_native_tests::closing_with_the_export_dialog_open_asks_to_save", None);
    }
    if !cfg!(target_os = "linux") {
        return;
    }
    let mut app = App::open();
    app.edit();
    app.send(AppEvent::Run(Action::ExportAudio));
    assert!(app.state(|s| s.s.export_dlg.with_untracked(|d| d.is_some())), "setup: the Export dialog is open");
    app.send(AppEvent::Run(Action::Quit));
    assert!(app.state(|s| s.s.export_dlg.with_untracked(|d| d.is_none())), "the Export dialog closed");
    assert!(app.state(|s| s.s.save_question.get_untracked().is_some()), "the save question opened: {}", app.state(|s| s.s.status.get_untracked()));
    app.send(AppEvent::SaveQuestion(Sq::DontSave));
    assert!(app.quitting());
}

/// Review of CR1, F6: one Undo after a Studio sound made a part Studio only
/// gives the part back its voice and channel.
#[test]
fn undo_gives_the_part_its_voice_back() {
    if !is_child() {
        return in_child("cr2_native_tests::undo_gives_the_part_its_voice_back", None);
    }
    let mut app = App::open();
    let part = |app: &mut App| app.state(|s| s.s.arrangement.with_untracked(|a| (a.lanes[0].channel, a.lanes[0].voice, a.instruments.lane(0).map(|i| i.name.clone()))));
    let before = part(&mut app);
    assert!(before.0.is_some(), "setup: Melody has a voice");
    let p = bank::index_of("Soft Triangle Lead").unwrap();
    app.send(AppEvent::AssignPreset { lane: Some(0), preset: p });
    assert_eq!(part(&mut app).0, None, "Studio only");
    app.send(AppEvent::Undo);
    assert_eq!(part(&mut app), before, "channel, voice and instrument back");
}


// ───────────────────── the review of CR2 (B1–B3, F1, F3, F7) ─────────────────────

fn status(app: &mut App) -> String {
    app.state(|s| s.s.status.get_untracked())
}

/// B1: the song changed while Open's chooser was open: the answer asks to
/// save first, and the song isn't replaced before that.
#[test]
fn an_edit_while_open_waits_is_asked_about_before_the_song_is_replaced() {
    if !is_child() {
        let d = std::env::temp_dir().join(format!("cartwave-cr2-b1-{}.cartwave", std::process::id()));
        in_child("cr2_native_tests::an_edit_while_open_waits_is_asked_about_before_the_song_is_replaced", Some((d.to_str().unwrap(), "1")));
        let _ = std::fs::remove_file(d);
        return;
    }
    if !cfg!(target_os = "linux") {
        return;
    }
    let want = std::env::var("CR2_ZEN_FILE").unwrap();
    let mut app = App::open();
    let song = app.state(|s| s.project());
    crate::file::save(&song, Path::new(&want)).unwrap();
    app.send(AppEvent::OpenProject);
    assert!(app.state(|s| s.native_open()));
    app.edit();
    app.tick_until_answered(Duration::from_secs(10));
    app.send(AppEvent::Tick);
    assert!(app.state(|s| s.s.save_question.get_untracked().is_some()), "asked to save the edit first: {}", status(&mut app));
    assert_ne!(app.state(|s| s.s.file_path.get_untracked()), want, "not replaced yet");
    app.send(AppEvent::SaveQuestion(Sq::DontSave));
    assert_eq!(app.state(|s| s.s.file_path.get_untracked()), want, "Don't Save: then it opens");
}

/// B2: nothing replaces the song while Save As's chooser is open; the file
/// chosen gets the song it was asked for. A second dialog is refused too,
/// and the first still answers.
#[test]
fn nothing_replaces_the_song_while_save_as_waits() {
    if !is_child() {
        let f = std::env::temp_dir().join(format!("cartwave-cr2-b2-{}.cartwave", std::process::id()));
        let _ = std::fs::remove_file(&f);
        in_child("cr2_native_tests::nothing_replaces_the_song_while_save_as_waits", Some((f.to_str().unwrap(), "1")));
        let _ = std::fs::remove_file(f);
        return;
    }
    if !cfg!(target_os = "linux") {
        return;
    }
    let want = std::env::var("CR2_ZEN_FILE").unwrap();
    let mut app = App::open();
    let tracks = app.state(|s| s.s.arrangement.with_untracked(|a| a.lanes.len()));
    app.send(AppEvent::SaveProjectAs);
    assert!(app.state(|s| s.native_open()));
    app.send(AppEvent::Run(Action::New));
    assert_eq!(status(&mut app), crate::native_async::FINISH_FIRST, "Ctrl+N refused while the chooser is open");
    assert!(app.state(|s| s.s.modal.with_untracked(|m| m.is_none())), "no new-project screen");
    app.send(AppEvent::ImportAudio);
    assert_eq!(status(&mut app), crate::native_async::FINISH_FIRST, "a second chooser is refused");
    app.tick_until_answered(Duration::from_secs(10));
    let saved = crate::file::load(Path::new(&want)).expect("saved to the chosen file");
    assert_eq!(saved.arrangement.lanes.len(), tracks, "the song it was asked for");
}

/// B3: the state file names the chooser for as long as it is open. The
/// stand-in waits 30 s, far past the 30 ticks however slow a loaded machine
/// runs them (with 1 s it could answer mid-loop), and the window's close
/// ends it (F3).
#[test]
fn the_state_file_names_the_chooser_while_it_is_open() {
    if !is_child() {
        return in_child("cr2_native_tests::the_state_file_names_the_chooser_while_it_is_open", Some(("", "30")));
    }
    if !cfg!(target_os = "linux") {
        return;
    }
    let mut app = App::open();
    app.send(AppEvent::OpenProject);
    let mut seen = Vec::new();
    for _ in 0..30 {
        app.send(AppEvent::Tick);
        std::thread::sleep(Duration::from_millis(16));
        seen.push(app.state(|s| s.native_wait.as_ref().map(|w| w.state().0)));
    }
    assert!(seen.iter().all(|n| *n == Some("open-file")), "{seen:?}");
    let path = dir().join("state.json");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(text.contains("\"open-file\""), "the state file after 0.5 s: {text:.300}");
    app.send(AppEvent::Run(Action::Quit));
    assert!(!app.state(|s| s.native_open()), "the close ends the chooser");
}

/// F3: the window's close takes a waiting chooser with it (no process left).
#[test]
fn the_close_ends_a_waiting_chooser() {
    if !is_child() {
        return in_child("cr2_native_tests::the_close_ends_a_waiting_chooser", Some(("", "30")));
    }
    if !cfg!(target_os = "linux") {
        return;
    }
    let mut app = App::open();
    app.send(AppEvent::OpenProject);
    let pid = app.state(|s| s.native_wait.as_ref().map(|w| w.pid())).expect("the chooser is open");
    app.send(AppEvent::Run(Action::Quit));
    assert!(app.state(|s| s.quitting), "a clean song closes");
    assert!(!app.state(|s| s.native_open()));
    assert!(!Path::new(&format!("/proc/{pid}")).exists(), "the chooser's process is gone");
}

/// F1: Export closed while its chooser is open: the answer writes nothing.
#[test]
fn an_export_closed_while_its_chooser_waits_writes_nothing() {
    if !is_child() {
        let f = std::env::temp_dir().join(format!("cartwave-cr2-f1-{}.mid", std::process::id()));
        let _ = std::fs::remove_file(&f);
        in_child("cr2_native_tests::an_export_closed_while_its_chooser_waits_writes_nothing", Some((f.to_str().unwrap(), "1")));
        assert!(!f.exists(), "nothing written");
        return;
    }
    if !cfg!(target_os = "linux") {
        return;
    }
    let mut app = App::open();
    app.send(AppEvent::Run(Action::ExportAudio));
    app.send(AppEvent::ExportPick(crate::views::export_dialog::Pick::Choice(crate::views::export_dialog::Choice::Midi)));
    app.send(AppEvent::ExportGo);
    assert!(app.state(|s| s.native_open()), "the export's chooser is open");
    app.send(AppEvent::ExportClose);
    app.tick_until_answered(Duration::from_secs(10));
}
