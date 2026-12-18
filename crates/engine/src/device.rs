//! Who may open a real audio device (SF1).
//!
//! The library never opens one on its own: a test that reached the audio
//! output played on whatever the machine's speakers were. Opening is off
//! until a program says otherwise, once, at the top of its `main`:
//!
//! - the app binary and the dev examples call [`allow_audio_device`];
//! - a test that really needs a device calls [`allow_audio_device_in_test`],
//!   which only says yes when `CARTWAVE_TEST_AUDIO_DEVICE=1` is set (on Linux
//!   also only inside a private null-sink session, `NULL_SINK_SESSION=1`).
//!
//! Without that, starting the engine, the loopback capture or any other
//! stream panics with a clear message: a stray test fails loudly instead of
//! playing. Listing the devices (Settings > Audio) opens nothing; without
//! permission it lists none.
//!
//! Even with permission, `CARTWAVE_NO_AUDIO_DEVICE=1` refuses: the app gets an
//! error (the engine shows "no output: …" and plays nothing), an example
//! stops at once. Automated shells set it so that nothing they run reaches
//! the speakers; a private null-sink session removes it.

use std::sync::atomic::{AtomicBool, Ordering};

/// Set by [`allow_audio_device`] (or [`allow_audio_device_in_test`]).
static ALLOWED: AtomicBool = AtomicBool::new(false);

/// Refuses every real device, even in the app.
pub const NO_DEVICE_VAR: &str = "CARTWAVE_NO_AUDIO_DEVICE";
/// A test's explicit opt-in to a real device.
pub const TEST_DEVICE_VAR: &str = "CARTWAVE_TEST_AUDIO_DEVICE";
/// Set inside the private null-sink session.
pub const NULL_SESSION_VAR: &str = "NULL_SINK_SESSION";

fn is_one(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| v == "1")
}

/// The refusal, when `CARTWAVE_NO_AUDIO_DEVICE=1` is set.
pub fn refused_by_env() -> Option<String> {
    is_one(NO_DEVICE_VAR).then(|| format!("audio device refused: {NO_DEVICE_VAR}=1 is set (no real output may open here)"))
}

/// The app binary and the dev examples: real devices may open from now on.
/// `Err` (the words to show) when `CARTWAVE_NO_AUDIO_DEVICE=1` refuses them
/// anyway; the app goes on without sound, an example should stop.
pub fn allow_audio_device() -> Result<(), String> {
    ALLOWED.store(true, Ordering::Release);
    match refused_by_env() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Whether a test's opt-in counts: `CARTWAVE_TEST_AUDIO_DEVICE=1`, no
/// `CARTWAVE_NO_AUDIO_DEVICE=1`, and on Linux the null-sink session.
pub fn test_opt_in(test_var: bool, no_device: bool, null_session: bool, linux: bool) -> bool {
    test_var && !no_device && (!linux || null_session)
}

/// A test that needs a real device: allowed only when the environment opts
/// in ([`test_opt_in`]). Returns whether it did; a test that gets `false`
/// should return early (it has nothing to measure), never open a device.
pub fn allow_audio_device_in_test() -> bool {
    let ok = test_opt_in(is_one(TEST_DEVICE_VAR), is_one(NO_DEVICE_VAR), is_one(NULL_SESSION_VAR), cfg!(target_os = "linux"));
    if ok {
        ALLOWED.store(true, Ordering::Release);
    }
    ok
}

/// Whether this program allowed real devices.
pub fn allowed() -> bool {
    ALLOWED.load(Ordering::Acquire)
}

/// Before anything opens a real device (`what` names it). Panics when the
/// program never allowed it (a test); `Err` when the environment refuses.
pub fn check(what: &str) -> Result<(), String> {
    if !allowed() {
        panic!(
            "a test tried to open a real audio device: {what}; the library opens none unless the program's main calls \
             engine::device::allow_audio_device() (a test: allow_audio_device_in_test() with {TEST_DEVICE_VAR}=1). \
             Use a detached core or an offline render instead"
        );
    }
    match refused_by_env() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// As [`check`], without the panic: for the host thread, where a panic would
/// only end the thread (the caller already checked in `Engine::start`).
pub(crate) fn may_open() -> Result<(), String> {
    if !allowed() {
        return Err("audio device not allowed: this program never called engine::device::allow_audio_device()".into());
    }
    match refused_by_env() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}
