//! BS1 on a real stream: a private null sink (a stand-in
//! output, never a person's device). Runs only when the environment opts in
//! (`CARTWAVE_TEST_AUDIO_DEVICE=1` inside the null session); elsewhere it
//! returns at once, opening nothing.

use crate::{device, Engine, EngineConfig};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

/// Waits for a new stream (the generation past `after`) that is calling
/// back; the callback count once it has called back a few times.
fn running_after(e: &Engine, after: u32) -> u64 {
    let sh = e.shared();
    let t = Instant::now();
    loop {
        let calls = sh.callbacks.load(Relaxed);
        if sh.generation.load(Relaxed) > after && sh.stream_running.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(200));
            let later = sh.callbacks.load(Relaxed);
            if later > calls {
                return later;
            }
        }
        assert!(t.elapsed() < Duration::from_secs(10), "no running stream: {}", e.device_info());
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn with_buffer(n: Option<u32>) -> EngineConfig {
    EngineConfig { buffer_frames: n, ..EngineConfig::default() }
}

#[test]
fn a_buffer_picked_while_playing_rebuilds_and_a_refused_one_keeps_the_old() {
    if !device::allow_audio_device_in_test() {
        eprintln!("skipped: no null-sink session opted in (CARTWAVE_TEST_AUDIO_DEVICE=1 in a null-sink session)");
        return;
    }
    let mut e = Engine::start(with_buffer(Some(256)));
    running_after(&e, 0);
    assert_eq!(e.take_buffer_refused(), None, "256 frames: {}", e.device_info());
    eprintln!("256: {} · monitor {} ns", e.device_info(), e.shared().monitor_ns.load(Relaxed));
    let mon_256 = e.shared().monitor_ns.load(Relaxed);

    // A size it runs, picked while playing: rebuilt without a restart.
    let g = e.shared().generation.load(Relaxed);
    assert!(e.reconfigure(with_buffer(Some(1024))));
    running_after(&e, g);
    assert_eq!(e.take_buffer_refused(), None, "1024 frames: {}", e.device_info());
    let info = e.device_info();
    assert!(info.contains("requested 1024 frames") && !info.contains("using"), "{info}");
    std::thread::sleep(Duration::from_millis(300));
    let mon_1024 = e.shared().monitor_ns.load(Relaxed);
    eprintln!("1024: {info} · monitor {mon_1024} ns");
    // The delay when you play follows the buffer (RC4: one buffer more).
    assert!(mon_1024 > mon_256, "monitoring delay {mon_256} ns at 256, {mon_1024} ns at 1024");

    // A size it won't run (the PipeWire plug-in takes 16 frames and never
    // calls back): refused, and 1024 plays on.
    let g = e.shared().generation.load(Relaxed);
    assert!(e.reconfigure(with_buffer(Some(16))));
    running_after(&e, g);
    let t = Instant::now();
    let r = loop {
        if let Some(r) = e.take_buffer_refused() {
            break r;
        }
        assert!(t.elapsed() < Duration::from_secs(5), "16 frames not refused: {}", e.device_info());
        std::thread::sleep(Duration::from_millis(20));
    };
    eprintln!("16: refused {r:?} · {}", e.device_info());
    assert!(r.picked && r.asked == Some(16) && r.used == Some(1024), "{r:?}");
    assert_eq!(e.config().buffer_frames, Some(1024));
    // Asking for what plays rebuilds nothing.
    assert!(!e.reconfigure(with_buffer(Some(1024))));
}
