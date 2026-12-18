//! CR2: no native dialog blocks the window's thread on Linux. rfd asks
//! through zenity and waits for it on the main thread: the window stopped
//! answering, and under Wayland the compositor closed the app once the events
//! it held for the window filled its buffer (CR1, `no_ask.rs`). Here zenity
//! is a child process the tick polls; its answer comes back to a
//! continuation (`Then`) while the window keeps answering throughout.
//! Windows and macOS keep their own dialogs (their loop keeps the window
//! answering): the answer comes back at once, as before.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use vizia::prelude::*;

use crate::dialogs::{self, Chooser, Picked};
use crate::AppState;

/// What to ask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    /// A file chooser: open (`save` false) or save; `what` names the action
    /// in the words shown when none can open; `title` the chooser's title.
    File { save: bool, chooser: Chooser, what: String, title: Option<String> },
    /// A question: the first button, an optional second, and Cancel.
    Question { text: String, first: String, second: Option<String> },
}

/// What came back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    File(PathBuf),
    /// The first (`true`) or the second (`false`) button of a question.
    Button(bool),
    /// Cancel, the chooser closed, or a question that couldn't be asked.
    Canceled,
    /// No chooser could open: the words to show.
    NoChooser(String),
}

impl Answer {
    /// A question's answer as `ask` gave it: `Some(true)` the first button.
    pub fn choice(&self) -> Option<bool> {
        match self {
            Answer::Button(b) => Some(*b),
            _ => None,
        }
    }

    pub fn of_picked(p: Picked) -> Answer {
        match p {
            Picked::File(p) => Answer::File(p),
            Picked::Canceled => Answer::Canceled,
            Picked::NoChooser(w) => Answer::NoChooser(w),
        }
    }
}

/// What runs with the answer (with the window's context, from the tick).
pub(crate) type Then = Box<dyn FnOnce(&mut AppState, &mut EventContext, Answer)>;

/// What runs with a chosen file (nothing runs on Cancel).
pub(crate) type ThenPath = Box<dyn FnOnce(&mut AppState, &mut EventContext, PathBuf)>;

/// A dialog open in its own process.
pub(crate) struct Waiting {
    child: Child,
    ask: Ask,
    then: Option<Then>,
}

impl Waiting {
    /// The state file's name and buttons for it.
    pub fn state(&self) -> (&'static str, Vec<String>) {
        state_name(&self.ask)
    }

    /// The dialog's process id (tests).
    #[cfg(test)]
    pub fn pid(&self) -> u32 {
        self.child.id()
    }
}

impl Drop for Waiting {
    /// A dialog still open when the app ends goes with it.
    fn drop(&mut self) {
        if self.then.is_some() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// zenity's arguments for `ask` (as rfd's Linux backend writes them; one
/// argument each, no shell). Questions are plain text (`--no-markup`).
pub(crate) fn zenity_args(ask: &Ask) -> Vec<String> {
    match ask {
        Ask::File { save, chooser, title, .. } => {
            let mut v = vec!["--file-selection".to_string()];
            if *save {
                v.push("--save".into());
                v.push("--confirm-overwrite".into());
            }
            if let Some(t) = title {
                v.push(format!("--title={t}"));
            }
            let dir = chooser.folder.clone().unwrap_or_default();
            match (&chooser.name, dir.as_os_str().is_empty()) {
                (Some(n), true) => v.push(format!("--filename={n}")),
                (Some(n), false) => v.push(format!("--filename={}", dir.join(n).display())),
                (None, false) => v.push(format!("--filename={}/", dir.display())),
                (None, true) => {}
            }
            for (name, exts) in &chooser.filters {
                let pats: Vec<String> = exts.iter().map(|e| format!("*.{e}")).collect();
                v.push(format!("--file-filter={name} | {}", pats.join(" ")));
            }
            v
        }
        Ask::Question { text, first, second } => {
            let mut v = vec![
                "--question".to_string(),
                "--no-markup".into(),
                "--title=Cartwave".into(),
                format!("--text={text}"),
                format!("--ok-label={first}"),
                "--cancel-label=Cancel".into(),
            ];
            if let Some(s) = second {
                v.push(format!("--extra-button={s}"));
            }
            v
        }
    }
}

/// zenity's answer: its exit code (`None`: killed) and what it printed.
/// A chooser prints the path and exits 0; a question exits 0 for the first
/// button, prints the extra button's label and exits 1 for it, and exits 1
/// with nothing for Cancel.
pub(crate) fn parse(ask: &Ask, code: Option<i32>, out: &str) -> Answer {
    let line = out.lines().next().unwrap_or("").trim_end_matches('\r');
    match ask {
        Ask::File { .. } if code == Some(0) && !line.is_empty() => Answer::File(PathBuf::from(line)),
        Ask::File { .. } => Answer::Canceled,
        Ask::Question { .. } if code == Some(0) => Answer::Button(true),
        Ask::Question { second: Some(s), .. } if line == s => Answer::Button(false),
        Ask::Question { .. } => Answer::Canceled,
    }
}

/// Whether dialogs run in their own process here (Linux).
pub(crate) fn in_child_process() -> bool {
    cfg!(target_os = "linux")
}

fn state_name(ask: &Ask) -> (&'static str, Vec<String>) {
    match ask {
        Ask::File { save: true, .. } => ("save-file", vec!["Save".into(), "Cancel".into()]),
        Ask::File { save: false, .. } => ("open-file", vec!["Open".into(), "Cancel".into()]),
        Ask::Question { first, second, .. } => ("question", [Some(first.clone()), second.clone(), Some("Cancel".into())].into_iter().flatten().collect()),
    }
}

impl AppState {
    /// Asks `ask`. Answered at once (Windows, macOS, a test's seam, or when
    /// nothing can ask): `Some(answer)`, and `then` is dropped: the caller
    /// goes on with the answer. On Linux the dialog opens in its own process
    /// and this returns `None`: `then` runs with the answer from the tick.
    pub(crate) fn native(&mut self, cx: &mut EventContext, ask: Ask, then: Then) -> Option<Answer> {
        if let Ask::Question { text, .. } = &ask {
            if let Some(a) = self.answers {
                return Some(match dialogs::seam_answer(a, text, matches!(&ask, Ask::Question { second: Some(_), .. })) {
                    Some(b) => Answer::Button(b),
                    None => Answer::Canceled,
                });
            }
        }
        if !in_child_process() {
            return Some(self.native_now(cx, &ask));
        }
        if self.native_wait.is_some() {
            self.set_status(FINISH_FIRST.to_string());
            return Some(Answer::Canceled);
        }
        let what = match &ask {
            Ask::File { what, save, .. } => format!("the {} chooser ({what})", if *save { "save" } else { "file" }),
            Ask::Question { text, .. } => format!("a question ({})", text.lines().next().unwrap_or("")),
        };
        if !dialogs::native_allowed(&what) {
            return Some(self.cannot_ask(&ask, true));
        }
        let child = Command::new("zenity").args(zenity_args(&ask)).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
        let Ok(child) = child else {
            return Some(self.cannot_ask(&ask, false));
        };
        if crate::dev::enabled() {
            eprintln!("dev: native dialog in its own process (zenity pid {}) | {}", child.id(), state_name(&ask).0);
        }
        let (name, buttons) = state_name(&ask);
        let b: Vec<&str> = buttons.iter().map(String::as_str).collect();
        self.state_blocking(name, &b, b[0]);
        self.native_wait = Some(Waiting { child, ask, then: Some(then) });
        None
    }

    /// Nothing could ask: the chooser's words, or (a question) the status line.
    fn cannot_ask(&mut self, ask: &Ask, refused: bool) -> Answer {
        match ask {
            Ask::File { what, .. } if refused => Answer::NoChooser(dialogs::refused_words(what)),
            Ask::File { what, .. } => Answer::NoChooser(dialogs::no_chooser_words(what)),
            Ask::Question { .. } => {
                self.set_status(dialogs::no_question_words());
                Answer::Canceled
            }
        }
    }

    /// Windows and macOS: the native dialog, now (its own loop runs).
    fn native_now(&mut self, cx: &mut EventContext, ask: &Ask) -> Answer {
        match ask {
            Ask::File { save, chooser, what, title } => {
                // The state file names the chooser while it blocks (as CR1 did; review B3).
                let (name, buttons) = state_name(ask);
                let b: Vec<&str> = buttons.iter().map(String::as_str).collect();
                self.state_blocking(name, &b, b[0]);
                let r = if title.is_some() {
                    chooser.save_titled(what, title.as_deref())
                } else if *save {
                    chooser.save(what)
                } else {
                    chooser.pick(what)
                };
                self.state_blocking("", &[], "");
                Answer::of_picked(r)
            }
            Ask::Question { text, first, second } => match self.ask(cx, text, first, second.as_deref()) {
                Some(b) => Answer::Button(b),
                None => Answer::Canceled,
            },
        }
    }

    /// The window closes, or the save question needs the screen: a dialog
    /// open in its own process goes (killed), with what waited for it.
    pub(crate) fn end_native_dialog(&mut self) {
        if self.native_wait.take().is_some() {
            self.after_save = None;
            self.state_blocking("", &[], "");
        }
    }

    /// The answer from Open's chooser (review B1: the window answered while
    /// it was open, so the song may have changed: asked again then).
    pub(crate) fn open_chosen(&mut self, cx: &mut EventContext, path: PathBuf) {
        cx.emit(crate::AppEvent::OpenProjectPath(path));
    }

    /// The answer from New from MIDI File's chooser (asked again as above).
    pub(crate) fn new_from_chosen_midi(&mut self, cx: &mut EventContext, path: PathBuf) {
        cx.emit(crate::AppEvent::NewFromMidiPath(path));
    }

    /// Whether a dialog is open in its own process.
    pub(crate) fn native_open(&self) -> bool {
        self.native_wait.is_some()
    }

    /// The tick: a dialog that has closed gives its answer to its
    /// continuation.
    pub(crate) fn poll_native(&mut self, cx: &mut EventContext) {
        let Some(w) = self.native_wait.as_mut() else { return };
        let code = match w.child.try_wait() {
            Ok(None) => return,
            Ok(Some(st)) => st.code(),
            // Review F4: can't tell: it goes (killed), read as Cancel.
            Err(_) => {
                let _ = w.child.kill();
                let _ = w.child.wait();
                None
            }
        };
        let mut w = self.native_wait.take().expect("checked above");
        let mut out = String::new();
        if let Some(mut so) = w.child.stdout.take() {
            let _ = so.read_to_string(&mut out);
        }
        let answer = parse(&w.ask, code, &out);
        let then = w.then.take();
        self.state_blocking("", &[], "");
        self.last_activity = std::time::Instant::now();
        if crate::dev::enabled() {
            eprintln!("dev: native dialog answered {answer:?}");
        }
        if let Some(then) = then {
            then(self, cx, answer);
        }
    }

    /// A chooser's answer as a path (the status line says why there is none
    /// when no chooser could open), as `picked`.
    pub(crate) fn chosen(&mut self, a: Answer) -> Option<PathBuf> {
        match a {
            Answer::File(p) => Some(p),
            Answer::NoChooser(w) => {
                self.set_status(w);
                None
            }
            _ => None,
        }
    }

    /// After a save that waited for its chooser: the action that asked to
    /// save goes on (the song is saved, so it doesn't ask again).
    pub(crate) fn run_after_save(&mut self, cx: &mut EventContext) {
        if let Some(again) = self.after_save.take() {
            again(self, cx);
        }
    }
}

/// The status line when a second dialog is asked for while one is open.
pub(crate) const FINISH_FIRST: &str = "Finish the open dialog first (Cancel closes it).";
