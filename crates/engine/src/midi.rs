//! MIDI input into the audio thread (RC2; batch 6 spec §2.1; the Live 12
//! manual's MIDI fact sheet, §40.3): the clock bridge, the port inlets, and
//! the placing of every event on the frame that was being heard when it was
//! played.
//!
//! The path of one message:
//! 1. The driver stamps it on its own clock (ALSA queue time, CoreMIDI host
//!    time, WinMM time since the port opened) and calls the port's callback
//!    on its own thread. That callback holds a [`PortFeed`]: its [`Bridge`]
//!    maps the stamp to the engine's clock (ns since the engine's epoch) and
//!    pushes a fixed-size [`MidiEvent`] into the port's ring. No allocation,
//!    no lock, nothing that blocks (WinMM calls it inside the driver).
//! 2. The audio thread pops the rings at the start of every callback (at
//!    most [`PER_CALLBACK`] events; the rest wait for the next one, still
//!    placed by their stamps). RC4's monitoring mixes them into that
//!    callback. After its render it places each event with
//!    [`Shared::heard_at_in`]:
//!    the frame you were hearing at that moment, from the ring of the last
//!    [`crate::shared::CALLBACKS`] callbacks, and the song position of that
//!    frame (under a tempo map, looked up in the map).
//! 3. Each [`Placed`] event goes back to the UI thread
//!    ([`crate::Engine::take_midi`]) for recording (RC5).
//!
//! The rings are made once, with the engine: [`PORT_SLOTS`] of them, each
//! owned by one open port at a time. A port takes a free one when it opens
//! ([`Inlet::feed`], on the thread that opens ports) and gives it back when
//! it closes. The audio thread holds the consumer ends for the engine's life,
//! so a port coming or going never allocates or frees anything there.

use crate::shared::{Heard, Shared};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Ports that can feed the audio thread at once. A port beyond these still
/// lights and reaches the UI; it is counted in [`Inlet::unslotted`].
pub const PORT_SLOTS: usize = 16;
/// Events one port's ring holds until the audio thread pops them.
pub const PORT_RING: usize = 1024;
/// Placed events held for the UI thread.
pub const PLACED_RING: usize = 4096;
/// Events the audio thread places in one callback (the rest wait one more).
pub const PER_CALLBACK: usize = 256;
/// The measured bridge's window (spec §2.1: the last 2 seconds).
pub const WINDOW_NS: u64 = 2_000_000_000;
/// Offsets the measured bridge keeps inside its window (it keeps only the
/// ones that can still become the minimum).
const WINDOW_ENTRIES: usize = 512;
/// An exact stamp is believed only if it lands at or before its arrival and
/// no more than this long before it; otherwise the measured value is used.
pub const EXACT_SLACK_NS: u64 = 1_000_000_000;

/// One message on the engine's clock. Fixed size and `Copy`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MidiEvent {
    /// The port's number for this session (the UI's `PortId`).
    pub port: u16,
    /// When it was played: ns since the engine's epoch (the bridge's output).
    pub at_ns: u64,
    pub len: u8,
    pub bytes: [u8; 3],
}

impl MidiEvent {
    pub fn data(&self) -> &[u8] {
        &self.bytes[..(self.len as usize).min(3)]
    }
}

/// An event and where it was heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub event: MidiEvent,
    pub heard: Heard,
}

/// How a port's stamps relate to the engine's clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clock {
    /// The stamps' origin is unknown (Linux: the ALSA queue's start; Windows:
    /// `midiInStart`): the bridge measures it (see [`Bridge`]).
    Measured,
    /// The stamps are on a clock the engine can read (macOS: Core Audio host
    /// time, which is `Instant`'s clock): engine ns = stamp ns − `origin_ns`.
    Exact { origin_ns: i64 },
}

impl Clock {
    /// This system's: exact on macOS, measured elsewhere (spec §2.1).
    pub fn for_this_system(epoch: Instant) -> Clock {
        #[cfg(target_os = "macos")]
        {
            // Host time now, less the engine's time now: host time at the epoch.
            let host = host_ns_now() as i64;
            let engine = epoch.elapsed().as_nanos() as i64;
            Clock::Exact { origin_ns: host - engine }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = epoch;
            Clock::Measured
        }
    }
}

/// Core Audio host time in ns: `CLOCK_UPTIME_RAW`, the clock of
/// `mach_absolute_time` and of Rust's `Instant` on macOS.
#[cfg(target_os = "macos")]
fn host_ns_now() -> u64 {
    // <time.h>: _CLOCK_UPTIME_RAW = 8. In libSystem since macOS 10.12.
    const CLOCK_UPTIME_RAW: u32 = 8;
    unsafe extern "C" {
        fn clock_gettime_nsec_np(clock_id: u32) -> u64;
    }
    // SAFETY: a plain clock read with a valid clock id; no pointers.
    unsafe { clock_gettime_nsec_np(CLOCK_UPTIME_RAW) }
}

/// The clock bridge for one port: driver stamp (µs) → engine time (ns since
/// the epoch).
///
/// Measured: delivery only ever adds delay, so `arrival − stamp` is the
/// clocks' offset plus that message's delivery time, and its minimum over the
/// last [`WINDOW_NS`] is the offset plus the quickest delivery seen. A
/// message is placed at `stamp + that minimum`. The window follows a slow
/// drift between the two clocks. The current message is in the window, so a
/// message is never placed after it arrived; and a port's times never step
/// back (a quicker delivery can lower the minimum: the time is held at the
/// last one instead).
pub struct Bridge {
    clock: Clock,
    /// (arrival ns, arrival − stamp ns), oldest first, offsets rising: the
    /// front is the window's minimum (a sliding-window minimum).
    win: Box<[(u64, i64); WINDOW_ENTRIES]>,
    head: usize,
    len: usize,
    last: u64,
    /// Exact stamps refused (off by more than [`EXACT_SLACK_NS`] or after
    /// their arrival): the measured value was used.
    pub exact_refused: u64,
}

impl Bridge {
    /// Made when the port opens (the window is allocated here, once).
    pub fn new(clock: Clock) -> Bridge {
        Bridge { clock, win: Box::new([(0, 0); WINDOW_ENTRIES]), head: 0, len: 0, last: 0, exact_refused: 0 }
    }

    pub fn clock(&self) -> Clock {
        self.clock
    }

    fn at(&self, i: usize) -> (u64, i64) {
        self.win[(self.head + i) % WINDOW_ENTRIES]
    }

    fn keep(&mut self, arrived: u64, off: i64) {
        // Older entries can never be the minimum again once a smaller or
        // equal offset arrives after them.
        while self.len > 0 && self.at(self.len - 1).1 >= off {
            self.len -= 1;
        }
        // Out of the window (or out of room: the oldest goes).
        while self.len > 0 && (self.at(0).0 + WINDOW_NS < arrived || self.len == WINDOW_ENTRIES) {
            self.head = (self.head + 1) % WINDOW_ENTRIES;
            self.len -= 1;
        }
        self.win[(self.head + self.len) % WINDOW_ENTRIES] = (arrived, off);
        self.len += 1;
    }

    /// The engine time (ns since the epoch) of a message the driver stamped
    /// `stamp_us` and that reached us at `arrived_ns`. Allocation-free.
    pub fn map(&mut self, stamp_us: u64, arrived_ns: u64) -> u64 {
        let stamp_ns = stamp_us.min(i64::MAX as u64 / 1000) as i64 * 1000;
        let arrived = arrived_ns.min(i64::MAX as u64) as i64;
        self.keep(arrived_ns, arrived - stamp_ns);
        let measured = stamp_ns.saturating_add(self.at(0).1);
        let t = match self.clock {
            Clock::Measured => measured,
            Clock::Exact { origin_ns } => {
                let e = stamp_ns.saturating_sub(origin_ns);
                if e <= arrived && arrived - e <= EXACT_SLACK_NS as i64 {
                    e
                } else {
                    self.exact_refused += 1;
                    measured
                }
            }
        };
        let t = (t.max(0) as u64).max(self.last);
        self.last = t;
        t
    }
}

/// The rings' producer ends, for the ports. Shared by the thread that opens
/// ports; its lock is taken only when a port opens or closes, never on the
/// driver's message path nor on the audio thread.
pub struct Inlet {
    epoch: Instant,
    clock: Clock,
    free: Mutex<Vec<(u8, Producer<MidiEvent>)>>,
    /// Events lost because a port's ring was full (the audio thread fell
    /// behind by more than [`PORT_RING`] events).
    pub lost: AtomicU64,
    /// Ports that opened while every slot was taken (their messages reach
    /// the UI only).
    pub unslotted: AtomicU64,
}

impl Inlet {
    /// The engine's epoch (engine times are ns since it).
    pub fn epoch(&self) -> Instant {
        self.epoch
    }

    /// The clock new ports' bridges use.
    pub fn clock(&self) -> Clock {
        self.clock
    }

    /// A free ring for a port that opens, with a new bridge; `None` (and
    /// counted) when all [`PORT_SLOTS`] are in use. Call it where ports
    /// open, not on the driver's message path.
    pub fn feed(self: &Arc<Self>) -> Option<PortFeed> {
        let got = self.free.lock().unwrap_or_else(|e| e.into_inner()).pop();
        match got {
            Some((slot, tx)) => Some(PortFeed { inlet: self.clone(), slot, tx: Some(tx), bridge: Bridge::new(self.clock) }),
            None => {
                self.unslotted.fetch_add(1, Ordering::Relaxed);
                None
            }
        }
    }

    /// Slots free now.
    pub fn free_slots(&self) -> usize {
        self.free.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// Tests: holds the inlet's lock (to prove the message path and the
    /// audio thread never take it).
    #[doc(hidden)]
    pub fn hold_lock(&self) -> std::sync::MutexGuard<'_, Vec<(u8, Producer<MidiEvent>)>> {
        self.free.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// One open port's way into the audio thread: its ring and its bridge.
/// Dropping it (the port closed) gives the ring back.
pub struct PortFeed {
    inlet: Arc<Inlet>,
    slot: u8,
    tx: Option<Producer<MidiEvent>>,
    bridge: Bridge,
}

impl PortFeed {
    /// On the driver's thread, for every message: bridges its stamp and
    /// pushes it. No allocation, no lock. Messages longer than 3 bytes, or
    /// empty, are not channel messages and are left out. Returns whether it
    /// went in.
    pub fn push(&mut self, port: u16, stamp_us: u64, arrived: Instant, data: &[u8]) -> bool {
        if data.is_empty() || data.len() > 3 {
            return false;
        }
        let arrived_ns = arrived.saturating_duration_since(self.inlet.epoch).as_nanos() as u64;
        let at_ns = self.bridge.map(stamp_us, arrived_ns);
        let mut bytes = [0; 3];
        bytes[..data.len()].copy_from_slice(data);
        let e = MidiEvent { port, at_ns, len: data.len() as u8, bytes };
        let ok = self.tx.as_mut().is_some_and(|tx| tx.push(e).is_ok());
        if !ok {
            self.inlet.lost.fetch_add(1, Ordering::Relaxed);
        }
        ok
    }

    /// The ring's number.
    pub fn slot(&self) -> u8 {
        self.slot
    }

    pub fn bridge(&self) -> &Bridge {
        &self.bridge
    }
}

impl Drop for PortFeed {
    fn drop(&mut self) {
        if let Some(tx) = self.tx.take() {
            self.inlet.free.lock().unwrap_or_else(|e| e.into_inner()).push((self.slot, tx));
        }
    }
}

/// The audio thread's end: every ring's consumer, and the placed events'
/// producer. Owned by `Core`.
pub struct Outlet {
    rx: Box<[Consumer<MidiEvent>]>,
    placed: Producer<Placed>,
    /// Where the next callback starts popping (round robin, so a busy port
    /// can't hold the others back when [`PER_CALLBACK`] is reached).
    next: usize,
    /// RC4: the events popped at the start of this callback (monitoring
    /// mixes them during the render), placed after it; and the engine time
    /// each one is placed at (its own, or with monitoring on, when its sound
    /// was heard: Live's "Keep Monitoring Latency", §18.8).
    batch: Box<[MidiEvent; PER_CALLBACK]>,
    when: Box<[u64; PER_CALLBACK]>,
    popped: usize,
}

impl Outlet {
    /// RC4: pops up to [`PER_CALLBACK`] events (round robin over the ports)
    /// for this callback, each to be placed at its own time unless
    /// [`Outlet::place_at`] moves it. Returns how many. Audio thread: no
    /// allocation, no lock.
    pub(crate) fn pop(&mut self) -> usize {
        let slots = self.rx.len();
        let mut n = self.popped;
        for k in 0..slots {
            let rx = &mut self.rx[(self.next + k) % slots];
            while n < PER_CALLBACK {
                let Ok(e) = rx.pop() else { break };
                self.batch[n] = e;
                self.when[n] = e.at_ns;
                n += 1;
            }
        }
        self.next = (self.next + 1) % slots;
        self.popped = n;
        n
    }

    /// The events popped and not placed yet.
    pub(crate) fn popped(&self) -> &[MidiEvent] {
        &self.batch[..self.popped]
    }

    /// Popped event `i` is placed at engine time `t_ns` instead of its own.
    pub(crate) fn place_at(&mut self, i: usize, t_ns: u64) {
        if i < self.popped {
            self.when[i] = t_ns;
        }
    }

    /// Places the popped events (after the callback's record is written).
    pub(crate) fn place_popped(&mut self, shared: &Shared, map: chip::tempo::Tempo<'_>) {
        let n = self.popped;
        self.popped = 0;
        for i in 0..n {
            let e = self.batch[i];
            {
                match shared.heard_at_in(self.when[i], map) {
                    Some(h) => {
                        if h.early {
                            shared.midi_early.fetch_add(1, Ordering::Relaxed);
                        }
                        if self.placed.push(Placed { event: e, heard: h }).is_err() {
                            shared.midi_lost.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    None => {
                        shared.midi_unplaced.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        }
        if n > 0 {
            shared.midi_events.fetch_add(n as u64, Ordering::Relaxed);
        }
    }

    /// Events waiting in the rings (tests).
    pub fn waiting(&self) -> usize {
        self.rx.iter().map(|r| r.slots()).sum()
    }
}

/// Makes the rings: the ports' inlet, the audio thread's outlet and the UI's
/// end of the placed events. Done once, with the engine.
pub fn channels(epoch: Instant, clock: Clock) -> (Arc<Inlet>, Box<Outlet>, Consumer<Placed>) {
    let mut free = Vec::with_capacity(PORT_SLOTS);
    let mut rx = Vec::with_capacity(PORT_SLOTS);
    for slot in 0..PORT_SLOTS {
        let (p, c) = RingBuffer::new(PORT_RING);
        free.push((slot as u8, p));
        rx.push(c);
    }
    // Taken from the end: slot 0 first.
    free.reverse();
    let (ptx, prx) = RingBuffer::new(PLACED_RING);
    let inlet = Arc::new(Inlet { epoch, clock, free: Mutex::new(free), lost: AtomicU64::new(0), unslotted: AtomicU64::new(0) });
    let outlet = Outlet {
        rx: rx.into_boxed_slice(),
        placed: ptx,
        next: 0,
        batch: Box::new([MidiEvent::default(); PER_CALLBACK]),
        when: Box::new([0; PER_CALLBACK]),
        popped: 0,
    };
    (inlet, Box::new(outlet), prx)
}

#[cfg(test)]
#[path = "midi_tests.rs"]
mod tests;
