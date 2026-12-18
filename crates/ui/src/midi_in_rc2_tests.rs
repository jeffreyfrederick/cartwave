//! RC2: the clock bridge's tap. A stand-in port's notes go, on the sender's
//! thread, through `midi_in::engine_tap` into the engine's rings, and the
//! audio thread places them. Stand-in input only (SF1): no MIDI device and no
//! audio device; the engine's core is driven by the test in the device's
//! place.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::midi_in::{self, Config, Ports, StandIn};
use engine::midi::{channels, Clock, PORT_SLOTS};

fn wait_for(mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

#[test]
fn a_stand_in_note_reaches_the_audio_thread_through_the_bridge() {
    let (_tx, rx) = engine::rtrb::RingBuffer::new(16);
    let (gtx, _grx) = engine::rtrb::RingBuffer::new(4);
    let shared = Arc::new(engine::Shared::default());
    let epoch = Instant::now();
    let mut core = engine::core::Core::new(48_000, rx, gtx, shared.clone(), epoch);
    let (inlet, outlet, mut placed) = channels(epoch, Clock::Measured);
    core.attach_midi(outlet);

    let s = StandIn::new();
    s.plug("Stand-in Keys");
    s.plug("Stand-in Pads");
    let cfg = Config { interval: Duration::from_millis(5), tap: Some(midi_in::engine_tap(inlet.clone())), ..Default::default() };
    let mut ports = Ports::start(s.source(), cfg);
    assert!(wait_for(|| s.open_count("Stand-in Keys") == 1 && s.open_count("Stand-in Pads") == 1));
    // Each open port took one of the engine's rings.
    assert_eq!(inlet.free_slots(), PORT_SLOTS - 2);

    let mut out = vec![0f32; 256 * 2];
    core.process(&mut out, 2, 5_000_000);
    let before = Instant::now();
    assert_eq!(s.send("Stand-in Keys", 1_000, &[0x90, 60, 100]), 1);
    assert_eq!(s.send("Stand-in Pads", 2_000, &[0x80, 38, 0]), 1);
    let after = Instant::now();
    core.process(&mut out, 2, 5_000_000);
    let mut got = Vec::new();
    while let Ok(p) = placed.pop() {
        got.push(p);
    }
    let mut bytes: Vec<Vec<u8>> = got.iter().map(|p| p.event.data().to_vec()).collect();
    bytes.sort();
    assert_eq!(bytes, vec![vec![0x80, 38, 0], vec![0x90, 60, 100]]);
    for p in &got {
        // One message per port: the bridge places it when it arrived.
        let at = epoch + Duration::from_nanos(p.event.at_ns);
        assert!(at >= before && at <= after, "{:?} not between {before:?} and {after:?}", at);
        assert!(!p.heard.playing);
    }
    assert_eq!(shared.midi_events.load(std::sync::atomic::Ordering::Relaxed), 2);

    // The UI's ring still gets every message (the lights), with its port.
    // The worker hands a newly opened port's ring to the UI just after the
    // stand-in counts the open, so the ring can reach `poll` a moment after
    // `open_count` says 1 (seen on Windows, train r22-6): poll until both
    // messages are in, as the app's next tick would.
    let mut ui = Vec::new();
    wait_for(|| {
        ports.poll(Instant::now(), |m| ui.push(m.data().to_vec()));
        ui.len() >= 2
    });
    ui.sort();
    assert_eq!(ui, vec![vec![0x80, 38, 0], vec![0x90, 60, 100]]);

    // A port that goes gives its ring back; dropping the ports gives the rest.
    s.unplug("Stand-in Pads");
    assert!(wait_for(|| inlet.free_slots() == PORT_SLOTS - 1));
    drop(ports);
    assert!(wait_for(|| inlet.free_slots() == PORT_SLOTS));
}
