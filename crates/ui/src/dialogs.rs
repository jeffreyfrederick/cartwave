//! The system's file chooser and its questions (rfd): every native dialog
//! the app opens from lib.rs, in one place (LX4).
//!
//! On Linux rfd asks the desktop portal for a file chooser
//! (`org.freedesktop.portal.FileChooser`, over the session bus) and, when
//! there is none, runs zenity; its questions always run zenity. When neither
//! can open, rfd returns nothing at once, the same as a Cancel. So after a
//! chooser returns nothing the app checks whether one could have opened, and
//! if none could it says so in plain words instead of doing nothing.
//!
//! The check runs only then (never before a chooser opens, so it costs
//! nothing when one works) and only on Linux (Windows and macOS always have
//! their own). It answers "none could open" only when it is sure: no session
//! bus, or a bus whose portal has no file chooser, and no zenity on the PATH.
//! When it can't tell (no tool to ask the bus with) the app stays quiet as
//! before, rather than say something wrong after a real Cancel.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use vizia::prelude::*;

use crate::{file, AppState};

/// SF1: whether this program may open native dialogs. Off in the library,
/// so a test that reaches one panics instead of opening it on whatever
/// desktop it runs on; the app's `main` turns it on ([`allow_native_dialogs`]).
static NATIVE_ALLOWED: AtomicBool = AtomicBool::new(false);

/// Refuses every native dialog, even in the app (automated shells set it).
pub const NO_DIALOGS_VAR: &str = "CARTWAVE_NO_DIALOGS";

/// The app binary: native dialogs (file choosers, questions, warnings) may
/// open from now on, unless `CARTWAVE_NO_DIALOGS=1` refuses them.
pub fn allow_native_dialogs() {
    NATIVE_ALLOWED.store(true, Ordering::Release);
}

/// Whether `CARTWAVE_NO_DIALOGS=1` is set.
pub(crate) fn refused_by_env() -> bool {
    std::env::var_os(NO_DIALOGS_VAR).is_some_and(|v| v == "1")
}

/// Before any native dialog opens (`which` names it): `true` when it may.
/// Panics when the program never allowed native dialogs (a test): tests
/// answer questions through the seam (`AppEvent::AnswerQuestions`) and pick
/// files through `CARTWAVE_EXPORT_TO`, never a real dialog. `false` when
/// `CARTWAVE_NO_DIALOGS=1` refuses it: the caller goes on as when none can
/// open (the save question then asks in the window).
pub(crate) fn native_allowed(which: &str) -> bool {
    if !NATIVE_ALLOWED.load(Ordering::Acquire) {
        panic!(
            "a test tried to open a real dialog: {which}; use the save-question seam (AppEvent::AnswerQuestions) \
             or CARTWAVE_EXPORT_TO / CARTWAVE_WARN_ANSWER. Only the app's main opens native dialogs \
             (ui::allow_native_dialogs)"
        );
    }
    if refused_by_env() {
        if crate::dev::enabled() {
            eprintln!("dev: {which} refused ({NO_DIALOGS_VAR}=1)");
        }
        return false;
    }
    true
}

/// The words when a dialog was refused by `CARTWAVE_NO_DIALOGS=1`.
pub(crate) fn refused_words(what: &str) -> String {
    format!("{what} needs a system dialog, and they are turned off here ({NO_DIALOGS_VAR}=1).")
}

/// What the status line says when a question couldn't be asked: refused by
/// the environment, else no zenity (`NO_QUESTION`).
pub(crate) fn no_question_words() -> String {
    if refused_by_env() {
        format!("Cartwave couldn't ask: system dialogs are turned off here ({NO_DIALOGS_VAR}=1).")
    } else {
        NO_QUESTION.to_string()
    }
}

/// What came back from a file chooser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Picked {
    /// The person chose this file.
    File(PathBuf),
    /// The person canceled (or closed the chooser).
    Canceled,
    /// No file chooser could open: the words to show.
    NoChooser(String),
}

/// Whether the session bus's desktop portal offers a file chooser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Portal {
    Yes,
    No,
    /// Couldn't be checked: no tool to ask the bus with, or no answer in time.
    Unknown,
}

/// What the check reads from the environment (the process's own, or a
/// test's).
#[derive(Clone, Debug)]
pub(crate) struct Env {
    /// `DBUS_SESSION_BUS_ADDRESS`.
    pub dbus: Option<OsString>,
    /// `XDG_RUNTIME_DIR` (the session bus's socket is `bus` in it when the
    /// address isn't set, as libdbus finds it).
    pub runtime: Option<OsString>,
    /// `PATH`.
    pub path: OsString,
}

impl Env {
    pub fn current() -> Env {
        Env {
            dbus: std::env::var_os("DBUS_SESSION_BUS_ADDRESS"),
            runtime: std::env::var_os("XDG_RUNTIME_DIR"),
            path: std::env::var_os("PATH").unwrap_or_default(),
        }
    }
}

/// How long the check waits for the bus's answer.
const PROBE_DEADLINE: Duration = Duration::from_secs(3);

/// The tools that can ask the session bus whether the portal has a file
/// chooser (its `version` property), in order: dbus-send (libdbus, the same
/// library rfd uses), then GLib's and systemd's. Each exits 0 when it has one.
pub(crate) const PROBES: &[(&str, &[&str])] = &[
    (
        "dbus-send",
        &[
            "--session",
            "--print-reply",
            "--reply-timeout=2000",
            "--dest=org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.DBus.Properties.Get",
            "string:org.freedesktop.portal.FileChooser",
            "string:version",
        ],
    ),
    (
        "gdbus",
        &[
            "call",
            "--session",
            "--timeout",
            "2",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/desktop",
            "--method",
            "org.freedesktop.DBus.Properties.Get",
            "org.freedesktop.portal.FileChooser",
            "version",
        ],
    ),
    (
        "busctl",
        &["--user", "--timeout=2", "get-property", "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.FileChooser", "version"],
    ),
];

/// After a file chooser returned nothing: whether none could have opened
/// (`true`) or the person canceled (`false`). Only a sure answer counts.
pub(crate) fn none_could_open(portal: Portal, zenity: bool) -> bool {
    portal == Portal::No && !zenity
}

/// What the app says when no file chooser could open for `what` (Open,
/// Save, Import, Export). Short enough for the status bar's message slot
/// at 1440 px (FI-24's clip).
pub(crate) fn no_chooser_words(what: &str) -> String {
    format!("{what} needs your system's file chooser, and none is running: install xdg-desktop-portal-gtk or zenity.")
}

/// What the app says when it can't ask a question (Linux without zenity).
pub(crate) const NO_QUESTION: &str = "Cartwave couldn't ask: its questions need zenity, which isn't installed. Install zenity.";

/// Whether there is a session bus to ask: its address, or the runtime
/// folder's `bus` socket.
pub(crate) fn session_bus(env: &Env) -> bool {
    if env.dbus.as_ref().is_some_and(|a| !a.is_empty()) {
        return true;
    }
    env.runtime.as_ref().is_some_and(|r| Path::new(r).join("bus").exists())
}

/// Whether the desktop portal offers a file chooser: no session bus means
/// no portal (nothing is run); else the first of [`PROBES`] there asks.
pub(crate) fn portal(env: &Env, deadline: Duration) -> Portal {
    if !session_bus(env) {
        return Portal::No;
    }
    probe(PROBES, env, deadline)
}

/// Asks with the first of `tools` found on `env`'s PATH: its exit status is
/// the answer. None found, or no answer within `deadline`: not known.
pub(crate) fn probe(tools: &[(&str, &[&str])], env: &Env, deadline: Duration) -> Portal {
    for (name, args) in tools {
        let Some(exe) = on_path(name, &env.path) else { continue };
        let Ok(mut child) = Command::new(exe).args(*args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else {
            continue;
        };
        let t0 = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return if status.success() { Portal::Yes } else { Portal::No },
                Ok(None) if t0.elapsed() < deadline => std::thread::sleep(Duration::from_millis(10)),
                _ => {
                    // Our own child, past its deadline.
                    let _ = child.kill();
                    let _ = child.wait();
                    return Portal::Unknown;
                }
            }
        }
    }
    Portal::Unknown
}

/// Whether zenity (rfd's chooser without a portal, and its questions) is on
/// `env`'s PATH.
pub(crate) fn zenity(env: &Env) -> bool {
    on_path("zenity", &env.path).is_some()
}

/// The program `name` in a PATH-like list, as `Command` would find it.
fn on_path(name: &str, path: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(path).filter(|d| !d.as_os_str().is_empty()).map(|d| d.join(name)).find(|p| runnable(p))
}

fn runnable(p: &Path) -> bool {
    let Ok(m) = std::fs::metadata(p) else { return false };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        m.is_file() && m.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        m.is_file()
    }
}

/// After a chooser returned nothing: a Cancel, or (Linux) the words when
/// none could open.
fn after_nothing(what: &str) -> Picked {
    if cfg!(target_os = "linux") {
        let env = Env::current();
        if none_could_open(portal(&env, PROBE_DEADLINE), zenity(&env)) {
            return Picked::NoChooser(no_chooser_words(what));
        }
    }
    Picked::Canceled
}

/// Whether native questions can be asked: Windows and macOS always have
/// their own; on Linux rfd asks with zenity only (never the portal).
pub(crate) fn native_questions(linux: bool, zenity: bool) -> bool {
    !linux || zenity
}

/// Whether the app can ask a native question here, now. When it can't,
/// the save question is Cartwave's own (`save_question.rs`, LX10).
pub(crate) fn can_ask() -> bool {
    native_questions(cfg!(target_os = "linux"), cfg!(target_os = "linux") && zenity(&Env::current()))
}

/// What Import MIDI File… and New from MIDI File… are called in the words
/// shown when no chooser can open.
pub(crate) const IMPORT_MIDI: &str = "Import";

/// A file chooser: its filters (name, extensions), the folder it starts in
/// and the file name it offers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Chooser {
    pub filters: Vec<(String, Vec<String>)>,
    pub folder: Option<PathBuf>,
    pub name: Option<String>,
}

impl Chooser {
    fn filter(mut self, name: &str, extensions: &[&str]) -> Chooser {
        self.filters.push((name.to_string(), extensions.iter().map(|e| e.to_string()).collect()));
        self
    }

    /// Starts in `cur`'s folder when it is one.
    fn in_folder_of(mut self, cur: &Path) -> Chooser {
        self.folder = cur.parent().filter(|d| d.is_dir()).map(Path::to_path_buf);
        self
    }

    /// The project's Open (`save` false) or Save / Save As chooser, in the
    /// current project's folder (`current`: its path, empty when untitled).
    /// Open lists both extensions; Save offers `.cartwave` (a `.chipdaw`
    /// project's name comes back as `.cartwave`) and still lists the old one.
    pub fn project(save: bool, current: &str) -> Chooser {
        let c = if save {
            Chooser::default().filter("Cartwave project", &[file::EXTENSION]).filter("Cartwave project, old extension", &[file::LEGACY_EXTENSION])
        } else {
            Chooser::default().filter("Cartwave project", &file::EXTENSIONS)
        };
        let mut cur = file::with_extension(current);
        if save {
            cur.set_extension(file::EXTENSION);
        }
        let mut c = c.in_folder_of(&cur);
        c.name = cur.file_name().and_then(|n| n.to_str()).filter(|n| !n.is_empty()).map(str::to_string);
        c
    }

    /// An export's save chooser: `stem.ext`, in the project's folder (`cur`).
    pub fn export(filter: &str, ext: &str, stem: &str, cur: &Path) -> Chooser {
        let mut c = Chooser::default().filter(filter, &[ext]).in_folder_of(cur);
        c.name = Some(format!("{stem}.{ext}"));
        c
    }

    /// File ▸ Import ▸ Audio as a Sample…: a WAV file.
    pub fn wav() -> Chooser {
        Chooser::default().filter("WAV audio", &["wav"])
    }

    /// File ▸ Import ▸ MIDI File… and File ▸ New from MIDI File…: a MIDI
    /// file (LX10; was `midi_drop::pick_midi`'s own dialog, unchanged).
    pub fn midi() -> Chooser {
        Chooser::default().filter("MIDI file", &["mid", "midi"])
    }

    fn rfd(&self) -> rfd::FileDialog {
        let mut d = rfd::FileDialog::new();
        for (name, exts) in &self.filters {
            d = d.add_filter(name, exts);
        }
        if let Some(dir) = &self.folder {
            d = d.set_directory(dir);
        }
        if let Some(name) = &self.name {
            d = d.set_file_name(name);
        }
        d
    }

    /// The native open chooser (modal: it blocks the UI thread while open;
    /// the audio thread keeps running). `what` names the action in the
    /// words shown when none can open.
    pub fn pick(&self, what: &str) -> Picked {
        if !native_allowed(&format!("the file chooser ({what})")) {
            return Picked::NoChooser(refused_words(what));
        }
        match crate::panel_keys::while_panel(|| self.rfd().pick_file()) {
            Some(p) => Picked::File(p),
            None => after_nothing(what),
        }
    }

    /// `p` with one extension when its name ends in one of the filters' extensions twice
    /// (`song.nsf.nsf`: the Mac's Save panel adds the type's extension to a name typed with it). Kept
    /// as it is when the one-extension file already exists: the panel asked about replacing the name
    /// it saw, not that file.
    pub fn one_extension(&self, p: PathBuf, exists: impl Fn(&Path) -> bool) -> PathBuf {
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else { return p };
        let lower = name.to_ascii_lowercase();
        for ext in self.filters.iter().flat_map(|(_, e)| e) {
            let twice = format!(".{0}.{0}", ext.to_ascii_lowercase());
            if lower.ends_with(&twice) && lower.len() > twice.len() {
                let once = p.with_file_name(&name[..name.len() - ext.len() - 1]);
                return if exists(&once) { p } else { once };
            }
        }
        p
    }

    /// The native save chooser with a title (Export for a game's folder;
    /// Windows and macOS, CR2).
    pub fn save_titled(&self, what: &str, title: Option<&str>) -> Picked {
        if !native_allowed(&format!("the save chooser ({what})")) {
            return Picked::NoChooser(refused_words(what));
        }
        let mut d = self.rfd();
        if let Some(t) = title {
            d = d.set_title(t);
        }
        match crate::panel_keys::while_panel(|| d.save_file()) {
            Some(p) => Picked::File(p),
            None => after_nothing(what),
        }
    }

    /// The native save chooser (modal, as [`Chooser::pick`]).
    pub fn save(&self, what: &str) -> Picked {
        if !native_allowed(&format!("the save chooser ({what})")) {
            return Picked::NoChooser(refused_words(what));
        }
        match crate::panel_keys::while_panel(|| self.rfd().save_file()) {
            // OS5: the Mac's panel adds the type's extension to a name typed with it (`x.nsf.nsf`).
            Some(p) if cfg!(target_os = "macos") => Picked::File(self.one_extension(p, |q| q.exists())),
            Some(p) => Picked::File(p),
            None => after_nothing(what),
        }
    }
}

impl AppState {
    /// The project's Open (`save` false) or Save / Save As chooser (CR2: on
    /// Linux in its own process; `then` gets the answer from the tick).
    pub(crate) fn project_file(&mut self, cx: &mut EventContext, save: bool, then: crate::native_async::Then) -> Option<crate::native_async::Answer> {
        let chooser = Chooser::project(save, &self.s.file_path.get_untracked());
        let what = if save { "Save" } else { "Open" }.to_string();
        self.native(cx, crate::native_async::Ask::File { save, chooser, what, title: None }, then)
    }

    /// Where an export goes: `CARTWAVE_EXPORT_TO=path` (scripted UI tests:
    /// no native dialog), else the save chooser for `stem.ext` in the
    /// project's folder (`cur`). `then` gets the path (from the tick on
    /// Linux, CR2); with none chosen nothing runs, and when none can open the
    /// export dialog's result line says so.
    pub(crate) fn export_path(&mut self, cx: &mut EventContext, filter: &str, ext: &str, stem: &str, cur: &Path, then: crate::native_async::ThenPath) {
        if let Some(p) = crate::dev::var_os("CARTWAVE_EXPORT_TO") {
            return then(self, cx, PathBuf::from(p));
        }
        let ask = crate::native_async::Ask::File { save: true, chooser: Chooser::export(filter, ext, stem, cur), what: "Export".into(), title: None };
        self.native_path(cx, ask, then);
    }

    /// `ask` (a chooser), then `then` with the path chosen; nothing when
    /// canceled; when none can open, the export dialog's result line (or the
    /// status line) says so.
    pub(crate) fn native_path(&mut self, cx: &mut EventContext, ask: crate::native_async::Ask, then: crate::native_async::ThenPath) {
        fn go(s: &mut AppState, cx: &mut EventContext, a: crate::native_async::Answer, then: crate::native_async::ThenPath) {
            match a {
                crate::native_async::Answer::File(p) => then(s, cx, p),
                crate::native_async::Answer::NoChooser(words) => {
                    if s.s.export_dlg.with_untracked(|d| d.is_some()) {
                        s.s.export_dlg.update(|d| {
                            if let Some(d) = d {
                                d.result = words.clone();
                            }
                        });
                    } else {
                        s.set_status(words);
                    }
                }
                _ => {}
            }
        }
        let slot = std::rc::Rc::new(std::cell::RefCell::new(Some(then)));
        let later = slot.clone();
        let now = self.native(cx, ask, Box::new(move |s, cx, a| {
            if let Some(then) = later.borrow_mut().take() {
                go(s, cx, a, then);
            }
        }));
        if let Some(a) = now {
            if let Some(then) = slot.borrow_mut().take() {
                go(self, cx, a, then);
            }
        }
    }

    /// A native question with two or three buttons (rfd; Windows task
    /// dialog). `Some(true)`: the first button; `Some(false)`: the second
    /// (only when `second` is given); `None`: Cancel or closed, or (Linux
    /// without zenity) it couldn't be asked, which the status line says.
    pub(crate) fn ask(&mut self, cx: &mut EventContext, text: &str, first: &str, second: Option<&str>) -> Option<bool> {
        use rfd::{MessageButtons, MessageDialogResult as R};
        // The tests' seam: a standing answer, no dialog.
        if let Some(a) = self.answers {
            return seam_answer(a, text, second.is_some());
        }
        if !native_allowed(&format!("a question ({})", text.lines().next().unwrap_or(""))) || !can_ask() {
            self.set_status(no_question_words());
            return None;
        }
        let buttons = match second {
            Some(s) => MessageButtons::YesNoCancelCustom(first.into(), s.into(), "Cancel".into()),
            None => MessageButtons::OkCancelCustom(first.into(), "Cancel".into()),
        };
        let mut d = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title("Cartwave")
            .set_description(text)
            .set_buttons(buttons);
        if let Some(w) = cx.window() {
            d = d.set_parent(&*w);
        }
        // The dialog's own loop runs on this thread; the audio keeps going.
        let mut names = vec![first, "Cancel"];
        if let Some(sec) = second {
            names.insert(1, sec);
        }
        self.state_blocking("question", &names, first);
        let r = d.show();
        self.state_blocking("", &[], "");
        self.last_activity = Instant::now();
        match r {
            R::Yes | R::Ok => Some(true),
            R::No => second.map(|_| false),
            R::Custom(c) if c == first => Some(true),
            R::Custom(c) if second == Some(c.as_str()) => Some(false),
            _ => None,
        }
    }
}

/// The seam's answer to a question (`AppState::answers`, set by
/// `AppEvent::AnswerQuestions`): Save is the first button, Don't Save the
/// second (a two-button question has none: Cancel), Cancel is Cancel.
pub(crate) fn seam_answer(a: crate::save_question::Answer, text: &str, has_second: bool) -> Option<bool> {
    if crate::dev::enabled() {
        eprintln!("dev: question answered by the test seam ({a:?}) | {}", text.replace('\n', " / "));
    }
    match a.choice() {
        Some(false) if !has_second => None,
        c => c,
    }
}
