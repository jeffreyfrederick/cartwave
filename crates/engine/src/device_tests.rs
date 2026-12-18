//! SF1: no test opens a real audio device. On 2026-12-10 an automated run
//! played test audio on the owner's speakers. The library now opens a device
//! only when the program's main allowed it (`device::allow_audio_device`),
//! and never with `CARTWAVE_NO_AUDIO_DEVICE=1`.
//!
//! The proof uses stand-ins only: nothing here is allowed to open a device,
//! and the one test that grants permission (to see the environment refuse
//! it) runs in a child process that can't reach a sound server even if the
//! guard failed (empty environment; `PATH` and `XDG_RUNTIME_DIR` point at an
//! empty folder, so no PipeWire or PulseAudio socket can be found).

use crate::device;
use crate::{Engine, EngineConfig};

const CHILD: &str = "CARTWAVE_TEST_SF1_DEVICE_CHILD";

#[test]
#[should_panic(expected = "a test tried to open a real audio device: the audio engine's output (Engine::start)")]
fn starting_the_engine_without_permission_panics() {
    assert!(!device::allowed(), "no test in this process allows a device");
    let _e = Engine::start(EngineConfig::default());
}

#[test]
#[should_panic(expected = "a test tried to open a real audio device: the loopback capture")]
fn the_loopback_capture_without_permission_panics() {
    let _ = crate::testkit::Loopback::start(None);
}

#[test]
fn without_permission_no_device_is_listed() {
    assert!(Engine::output_devices().is_empty());
}

#[test]
fn a_test_opts_in_only_with_the_variable_and_on_linux_only_in_the_null_session() {
    use device::test_opt_in as ok;
    // (test variable, no-device variable, null session, linux)
    assert!(!ok(false, false, true, true), "no opt-in, no device");
    assert!(!ok(false, false, false, false));
    assert!(ok(true, false, false, false), "Windows / macOS gate machines: the variable is enough");
    assert!(!ok(true, false, false, true), "Linux outside the null-sink session: never the speakers");
    assert!(ok(true, false, true, true), "Linux inside the null-sink session");
    assert!(!ok(true, true, true, true), "CARTWAVE_NO_AUDIO_DEVICE=1 always wins");
    assert!(!ok(true, true, false, false));
}

/// With permission, `CARTWAVE_NO_AUDIO_DEVICE=1` still refuses: the engine
/// starts, opens nothing and says why; the capture and the list refuse too.
#[test]
fn the_environment_refuses_a_device_even_with_permission() {
    let name = "device_tests::the_environment_refuses_a_device_even_with_permission";
    if std::env::var_os(CHILD).is_none() {
        let dir = std::env::temp_dir().join(format!("cartwave-sf1-device-{}", std::process::id()));
        let empty = dir.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture"])
            .env_clear()
            .env("PATH", &empty)
            .env("XDG_RUNTIME_DIR", &empty)
            .env("HOME", &dir)
            .env(device::NO_DEVICE_VAR, "1")
            .env(CHILD, "1")
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success() && text.contains("1 passed"), "{text}");
        return;
    }
    let refused = device::allow_audio_device().expect_err("refused by the environment");
    assert!(refused.contains("CARTWAVE_NO_AUDIO_DEVICE=1"), "{refused}");
    assert!(device::allowed());
    assert!(device::check("x").is_err());
    let lb = crate::testkit::Loopback::start(None);
    assert!(lb.as_ref().err().is_some_and(|e| e.contains("CARTWAVE_NO_AUDIO_DEVICE=1")), "the capture is refused");
    assert!(Engine::output_devices().is_empty(), "nothing listed");
    let e = Engine::start(EngineConfig::default());
    let t0 = std::time::Instant::now();
    while !e.device_info().starts_with("no output") && t0.elapsed() < std::time::Duration::from_secs(5) {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let info = e.device_info();
    assert!(info.contains("no output: audio device refused: CARTWAVE_NO_AUDIO_DEVICE=1"), "{info}");
    assert!(!e.shared().stream_running.load(std::sync::atomic::Ordering::Acquire), "no stream");
}
