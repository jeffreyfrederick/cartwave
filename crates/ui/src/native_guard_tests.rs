//! SF1: native dialogs are off in the library. A test that reaches one
//! panics (it never opens); `CARTWAVE_NO_DIALOGS=1` refuses them even in the
//! app, which then goes on as when none can open. Stand-ins only: the one
//! test that turns dialogs on (to see the variable refuse them) runs in a
//! child process with no display, no session bus and an empty `PATH`, so no
//! dialog could open there even if the guard failed.

use crate::dialogs::{self, Chooser, Picked};
use crate::save_question::Answer;

const CHILD: &str = "CARTWAVE_TEST_SF1_DIALOG_CHILD";

#[test]
#[should_panic(expected = "a test tried to open a real dialog: the save question; use the save-question seam")]
fn a_dialog_without_permission_panics() {
    dialogs::native_allowed("the save question");
}

#[test]
#[should_panic(expected = "a test tried to open a real dialog: the file chooser (Import)")]
fn a_file_chooser_without_permission_panics_before_it_opens() {
    let _ = Chooser::wav().pick("Import");
}

#[test]
#[should_panic(expected = "a test tried to open a real dialog: a warning")]
fn a_warning_without_permission_panics() {
    let q = crate::warn::Ask { title: "T", text: "x", unlock: None, default: None };
    // No `CARTWAVE_WARN_ANSWER` under `cargo test` (the scripted answer is read in dev mode only).
    let _ = crate::warn::show(&q, None);
}

#[test]
fn the_seam_answers_as_the_buttons_would() {
    assert_eq!(dialogs::seam_answer(Answer::Save, "q", true), Some(true));
    assert_eq!(dialogs::seam_answer(Answer::DontSave, "q", true), Some(false));
    assert_eq!(dialogs::seam_answer(Answer::Cancel, "q", true), None);
    // A two-button question (Delete / Cancel) has no second answer: Cancel.
    assert_eq!(dialogs::seam_answer(Answer::Save, "q", false), Some(true));
    assert_eq!(dialogs::seam_answer(Answer::DontSave, "q", false), None);
}

/// With permission (as in the app), `CARTWAVE_NO_DIALOGS=1` refuses: the
/// chooser says why instead of opening, and questions can't be asked.
#[test]
fn the_environment_refuses_dialogs_even_in_the_app() {
    let name = "native_guard_tests::the_environment_refuses_dialogs_even_in_the_app";
    if std::env::var_os(CHILD).is_none() {
        let dir = std::env::temp_dir().join(format!("cartwave-sf1-dialogs-{}", std::process::id()));
        let empty = dir.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture"])
            .env_clear()
            .env("PATH", &empty)
            .env("XDG_RUNTIME_DIR", &empty)
            .env("HOME", &dir)
            .env(dialogs::NO_DIALOGS_VAR, "1")
            .env(CHILD, "1")
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success() && text.contains("1 passed"), "{text}");
        return;
    }
    dialogs::allow_native_dialogs();
    assert!(!dialogs::native_allowed("x"), "refused by the environment");
    let words = dialogs::refused_words("Import");
    assert_eq!(Chooser::wav().pick("Import"), Picked::NoChooser(words.clone()));
    assert_eq!(Chooser::project(true, "").save("Save"), Picked::NoChooser(dialogs::refused_words("Save")));
    assert!(words.contains("CARTWAVE_NO_DIALOGS=1"), "{words}");
    let q = dialogs::no_question_words();
    assert!(q.contains("CARTWAVE_NO_DIALOGS=1") && q.len() <= 105, "fits the status line: {q}");
    let w = crate::warn::Ask { title: "T", text: "x", unlock: None, default: None };
    assert_eq!(crate::warn::show(&w, None), None, "the warning isn't asked");
}
