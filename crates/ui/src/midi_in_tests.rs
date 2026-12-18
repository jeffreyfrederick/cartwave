//! RC1: the MIDI input ports (batch 6 spec §1.1, §1.4), with the in-process
//! stand-in source only: no test here opens a real MIDI port or touches the
//! machine's MIDI (SF1). Ports plugged in while running show within the
//! hot-plug interval, switched on; unplugging removes them and stalls
//! nothing; a port switched off stays off by name; messages reach the next
//! stage (the tap, on the driver's thread) and the UI's ring, stamped.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::midi_in::{self, Config, Message, PortRow, Ports, StandIn, HOT_PLUG_INTERVAL, LIGHT};

const FAST: Duration = Duration::from_millis(5);

fn start(s: &StandIn, off: &[&str]) -> Ports {
    Ports::start(s.source(), Config { interval: FAST, switched_off: off.iter().map(|n| n.to_string()).collect(), tap: None })
}

/// Polls until `done` holds for the rows (at most `within`); returns the
/// time it took, or panics with the rows.
fn until(p: &mut Ports, within: Duration, mut done: impl FnMut(&[PortRow]) -> bool) -> Duration {
    let t0 = Instant::now();
    loop {
        p.poll(Instant::now(), |_| {});
        if done(p.rows()) {
            return t0.elapsed();
        }
        assert!(t0.elapsed() < within, "not within {within:?}: {:?}", p.rows());
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn row<'a>(rows: &'a [PortRow], name: &str) -> Option<&'a PortRow> {
    rows.iter().find(|r| r.name == name)
}

/// Spec §1.1: a port plugged in while running shows within a second. The
/// worker reads the list every `HOT_PLUG_INTERVAL` (1 s) and opens a new
/// port in the same pass, so the proof is that the very reading after the
/// plug lists and opens it: counted in readings, not wall time, so a busy
/// machine can't make it flaky.
#[test]
fn a_keyboard_plugged_in_while_running_opens_at_the_next_reading_of_the_list() {
    assert_eq!(HOT_PLUG_INTERVAL, Duration::from_secs(1));
    assert_eq!(Config::default().interval, HOT_PLUG_INTERVAL, "the app reads the list every second");
    let s = StandIn::new();
    let mut p = start(&s, &[]);
    until(&mut p, Duration::from_secs(10), |r| r.is_empty());
    let before = s.listings();
    s.plug("Stand-in Keyboard 49");
    until(&mut p, Duration::from_secs(10), |r| row(r, "Stand-in Keyboard 49").is_some_and(|r| r.open));
    // The reading in progress at the plug may have missed it; the one after
    // can't.
    let first = s.first_listed("Stand-in Keyboard 49").unwrap();
    assert!(first <= before + 2, "listed first at reading {first}, {before} before the plug");
    let r = row(p.rows(), "Stand-in Keyboard 49").unwrap().clone();
    assert!(r.on && r.open && r.error.is_none(), "{r:?}");
    assert_eq!(s.open_count("Stand-in Keyboard 49"), 1);
    assert_eq!(s.times_opened("Stand-in Keyboard 49"), 1, "opened in the pass that listed it");
}

#[test]
fn messages_arrive_in_order_with_their_port_stamp_and_bytes() {
    let s = StandIn::new();
    s.plug("A");
    s.plug("B");
    let mut p = start(&s, &[]);
    until(&mut p, Duration::from_secs(10), |r| r.iter().filter(|r| r.open).count() == 2);
    let before = Instant::now();
    assert_eq!(s.send("A", 1_000, &[0x90, 60, 100]), 1);
    assert_eq!(s.send("B", 1_500, &[0x91, 64, 90]), 1);
    assert_eq!(s.send("A", 2_000, &[0x80, 60, 0]), 1);
    let mut got: Vec<Message> = Vec::new();
    p.poll(Instant::now(), |m| got.push(*m));
    let id = |n: &str| row(p.rows(), n).unwrap().id;
    let a: Vec<(u64, &[u8])> = got.iter().filter(|m| m.port == id("A")).map(|m| (m.stamp_us, m.data())).collect();
    assert_eq!(a, vec![(1_000, &[0x90, 60, 100][..]), (2_000, &[0x80, 60, 0][..])]);
    let b: Vec<(u64, &[u8])> = got.iter().filter(|m| m.port == id("B")).map(|m| (m.stamp_us, m.data())).collect();
    assert_eq!(b, vec![(1_500, &[0x91, 64, 90][..])]);
    assert!(got.iter().all(|m| m.arrived >= before && m.is_note()));
    assert_ne!(id("A"), id("B"));
}

#[test]
fn a_message_longer_than_a_channel_message_or_empty_is_left_out() {
    let s = StandIn::new();
    s.plug("A");
    let mut p = start(&s, &[]);
    until(&mut p, Duration::from_secs(10), |r| row(r, "A").is_some_and(|r| r.open));
    s.send("A", 0, &[0xF0, 1, 2, 3, 0xF7]);
    s.send("A", 0, &[]);
    s.send("A", 0, &[0xC0, 5]);
    let mut got = Vec::new();
    p.poll(Instant::now(), |m| got.push(*m));
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].data(), &[0xC0, 5]);
    assert!(!got[0].is_note());
}

#[test]
fn unplugging_removes_the_row_closes_the_port_and_nothing_stalls() {
    let s = StandIn::new();
    s.plug("A");
    s.plug("B");
    let mut p = start(&s, &[]);
    until(&mut p, Duration::from_secs(10), |r| r.iter().filter(|r| r.open).count() == 2);
    s.send("A", 7, &[0x90, 60, 1]);
    s.unplug("A");
    // A message sent before the unplug still arrives; the poll never waits.
    let t0 = Instant::now();
    let mut got = Vec::new();
    p.poll(Instant::now(), |m| got.push(*m));
    assert!(t0.elapsed() < Duration::from_millis(500), "poll took {:?}", t0.elapsed());
    assert_eq!(got.len(), 1);
    until(&mut p, Duration::from_secs(10), |r| row(r, "A").is_none() && row(r, "B").is_some_and(|r| r.open));
    assert_eq!(s.open_count("A"), 0);
    // B still plays.
    assert_eq!(s.send("B", 9, &[0x90, 62, 1]), 1);
    let mut got = Vec::new();
    p.poll(Instant::now(), |m| got.push(*m));
    assert_eq!(got.len(), 1);
    // Plugged in again: the same port number, open again.
    let id_a = 0;
    s.plug("A");
    until(&mut p, Duration::from_secs(10), |r| row(r, "A").is_some_and(|r| r.open && r.id == id_a));
    assert_eq!(s.times_opened("A"), 2);
}

#[test]
fn a_port_switched_off_is_not_opened_and_stays_off_when_plugged_in_again() {
    let s = StandIn::new();
    s.plug("Through");
    s.plug("Keys");
    let mut p = start(&s, &["Through"]);
    until(&mut p, Duration::from_secs(10), |r| row(r, "Keys").is_some_and(|r| r.open) && row(r, "Through").is_some());
    let t = row(p.rows(), "Through").unwrap().clone();
    assert!(!t.on && !t.open, "{t:?}");
    assert_eq!(s.open_count("Through"), 0);
    assert_eq!(s.send("Through", 0, &[0x90, 60, 1]), 0, "nothing listens to a port switched off");
    s.unplug("Through");
    until(&mut p, Duration::from_secs(10), |r| row(r, "Through").is_none());
    s.plug("Through");
    until(&mut p, Duration::from_secs(10), |r| row(r, "Through").is_some());
    std::thread::sleep(FAST * 4);
    p.poll(Instant::now(), |_| {});
    assert!(!row(p.rows(), "Through").unwrap().on);
    assert_eq!(s.times_opened("Through"), 0);
}

#[test]
fn switching_a_port_on_and_off_opens_and_closes_it() {
    let s = StandIn::new();
    s.plug("Keys");
    let mut p = start(&s, &[]);
    until(&mut p, Duration::from_secs(10), |r| row(r, "Keys").is_some_and(|r| r.open));
    p.set_on("Keys", false);
    until(&mut p, Duration::from_secs(10), |r| row(r, "Keys").is_some_and(|r| !r.on && !r.open));
    assert_eq!(s.open_count("Keys"), 0);
    p.set_on("Keys", true);
    until(&mut p, Duration::from_secs(10), |r| row(r, "Keys").is_some_and(|r| r.on && r.open));
    assert_eq!(s.open_count("Keys"), 1);
    // A port not plugged in yet is remembered off.
    p.set_on("Later", false);
    s.plug("Later");
    until(&mut p, Duration::from_secs(10), |r| row(r, "Later").is_some_and(|r| !r.on));
    assert_eq!(s.times_opened("Later"), 0);
}

#[test]
fn a_port_that_refuses_to_open_says_why_and_the_others_still_open() {
    let s = StandIn::new();
    s.plug("Busy");
    s.plug("Keys");
    s.refuse("Busy", Some("another program has it"));
    let mut p = start(&s, &[]);
    until(&mut p, Duration::from_secs(10), |r| row(r, "Keys").is_some_and(|r| r.open) && row(r, "Busy").is_some_and(|r| r.error.is_some()));
    let b = row(p.rows(), "Busy").unwrap();
    assert_eq!(b.error.as_deref(), Some("another program has it"));
    assert!(b.on && !b.open);
    assert_eq!(crate::views::modal::port_use(b.on, b.error.as_deref()), "Couldn't open it: another program has it");
    // Switching it on again tries again.
    s.refuse("Busy", None);
    p.set_on("Busy", true);
    until(&mut p, Duration::from_secs(10), |r| row(r, "Busy").is_some_and(|r| r.open && r.error.is_none()));
}

#[test]
fn the_next_stage_gets_each_message_on_the_drivers_thread_before_the_ui() {
    let s = StandIn::new();
    s.plug("Keys");
    let seen: Arc<Mutex<Vec<(u16, u64, std::thread::ThreadId)>>> = Arc::default();
    let made: Arc<Mutex<Vec<(u16, String)>>> = Arc::default();
    let tap = {
        let seen = seen.clone();
        let made = made.clone();
        Box::new(move |id: u16, name: &str| {
            made.lock().unwrap().push((id, name.to_string()));
            let seen = seen.clone();
            Some(Box::new(move |m: &Message| seen.lock().unwrap().push((m.port, m.stamp_us, std::thread::current().id()))) as midi_in::Tap)
        }) as midi_in::TapMaker
    };
    let mut p = Ports::start(s.source(), Config { interval: FAST, switched_off: BTreeSet::new(), tap: Some(tap) });
    until(&mut p, Duration::from_secs(10), |r| row(r, "Keys").is_some_and(|r| r.open));
    // The stand-in calls back on the sender's thread, as a driver calls on its own.
    let sender = std::thread::spawn({
        let s = s.clone();
        move || {
            s.send("Keys", 42, &[0x90, 60, 100]);
            std::thread::current().id()
        }
    })
    .join()
    .unwrap();
    let id = row(p.rows(), "Keys").unwrap().id;
    assert_eq!(*made.lock().unwrap(), vec![(id, "Keys".to_string())]);
    assert_eq!(*seen.lock().unwrap(), vec![(id, 42, sender)], "the tap ran on the driver's thread");
    let mut ui = Vec::new();
    p.poll(Instant::now(), |m| ui.push(m.stamp_us));
    assert_eq!(ui, vec![42]);
}

#[test]
fn the_lights_flash_for_a_while_after_input() {
    let s = StandIn::new();
    s.plug("Keys");
    let mut p = start(&s, &[]);
    until(&mut p, Duration::from_secs(10), |r| row(r, "Keys").is_some_and(|r| r.open));
    let id = row(p.rows(), "Keys").unwrap().id;
    let t0 = Instant::now();
    assert!(!p.lit(id, t0) && !p.note_lit(t0));
    // A control change lights the port, not the display's note light.
    s.send("Keys", 0, &[0xB0, 64, 127]);
    p.poll(t0, |_| {});
    assert!(p.lit(id, t0) && !p.note_lit(t0));
    s.send("Keys", 0, &[0x90, 60, 100]);
    p.poll(t0, |_| {});
    assert!(p.note_lit(t0 + LIGHT / 2));
    assert!(!p.note_lit(t0 + LIGHT) && !p.lit(id, t0 + LIGHT));
    let shown = midi_in::Shown::of(&p, t0);
    assert!(shown.note && shown.lit_by_name("Keys") && shown.lit == vec![id]);
}

#[test]
fn a_full_ring_counts_what_it_drops_and_never_blocks_the_sender() {
    let s = StandIn::new();
    s.plug("Keys");
    let mut p = start(&s, &[]);
    until(&mut p, Duration::from_secs(10), |r| row(r, "Keys").is_some_and(|r| r.open));
    let t0 = Instant::now();
    for k in 0..1500u64 {
        s.send("Keys", k, &[0x90, 60, 1]);
    }
    assert!(t0.elapsed() < Duration::from_secs(2), "{:?}", t0.elapsed());
    let mut n = 0;
    p.poll(Instant::now(), |_| n += 1);
    assert_eq!(n, 1024);
    assert_eq!(p.dropped(), 1500 - 1024);
}

#[test]
fn dropping_the_ports_closes_every_connection() {
    let s = StandIn::new();
    s.plug("A");
    s.plug("B");
    let mut p = start(&s, &[]);
    until(&mut p, Duration::from_secs(10), |r| r.iter().filter(|r| r.open).count() == 2);
    drop(p);
    assert_eq!((s.open_count("A"), s.open_count("B")), (0, 0));
}

/// SF1 for MIDI: a test that reaches the real ports panics; without a
/// stand-in and without the app's permission there is no source at all.
#[test]
#[should_panic(expected = "a test tried to open real MIDI ports")]
fn the_real_ports_refuse_a_test() {
    let _ = midi_in::SystemPorts::new();
}

#[test]
fn a_test_without_a_stand_in_gets_no_source() {
    assert!(midi_in::system_source().is_none());
}
