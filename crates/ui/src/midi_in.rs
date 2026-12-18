//! MIDI input (RC1; batch 6 spec §1): the input ports, hot-plug, and the
//! messages they send, for the stages after this one (the clock bridge to
//! the audio thread, the computer keyboard, recording, monitoring).
//!
//! The interface is small on purpose:
//! - [`Ports::start`] runs the ports on a worker thread of their own: it reads
//!   the port list again every [`Config::interval`] (one second in the app:
//!   no backend says when a device is plugged in) and opens every port that
//!   is switched on. Neither the UI nor the audio thread ever calls the
//!   driver: listing, opening and closing all happen on the worker.
//! - [`Ports::set_on`] switches a port on or off by name; [`Ports::rows`] is
//!   the list Settings ▸ MIDI shows.
//! - Each message arrives as a [`Message`]: the port, the driver's own stamp
//!   (µs), the moment it reached us (`Instant`) and its bytes. The driver's
//!   callback hands it to the next stage ([`Config::tap`], on the driver's
//!   thread: no allocation, no lock there) and pushes it into a fixed-size
//!   ring the UI thread drains in [`Ports::poll`] (the activity lights).
//! - A [`Source`] is where ports come from: [`system_source`] gives the real
//!   one (midir: the ALSA sequencer on Linux, CoreMIDI on macOS, WinMM on
//!   Windows) only to the app's `main`, and [`StandIn`] is the in-process
//!   source tests use.
//!
//! SF1 for MIDI: the library never opens a real MIDI port. Only the app's
//! `main` allows it ([`allow_midi_ports`]); a test that reaches the real
//! source panics, and `CARTWAVE_NO_MIDI_PORTS=1` refuses real ports even in
//! the app (automated shells set it). Tests register a [`StandIn`] with
//! [`use_stand_in`] instead.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// A port's number for this session (stable while the app runs: a port
/// unplugged and plugged in again keeps it).
pub type PortId = u16;

/// The longest message kept: a channel message (status and two data bytes).
/// System exclusive and real-time messages are ignored at the driver.
pub const MESSAGE_BYTES: usize = 3;

/// One message from a port. Fixed size and `Copy`, so it can travel through
/// lock-free rings without allocating.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Message {
    pub port: PortId,
    /// The driver's own stamp in µs (its clock and epoch: ALSA queue time,
    /// CoreMIDI host time, WinMM time since the port opened; spec §1.4).
    pub stamp_us: u64,
    /// When the message reached our callback.
    pub arrived: Instant,
    pub len: u8,
    pub bytes: [u8; MESSAGE_BYTES],
}

impl Message {
    /// The message's bytes.
    pub fn data(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }

    /// Whether it is a note on or a note off (any channel).
    pub fn is_note(&self) -> bool {
        self.len == 3 && matches!(self.bytes[0] & 0xF0, 0x80 | 0x90)
    }
}

/// What a source calls for every message a port sends: the driver's stamp
/// (µs) and the bytes. Called on the driver's thread.
pub type Deliver = Box<dyn FnMut(u64, &[u8]) + Send>;

/// The next stage's callback for one port, called on the driver's thread
/// for every message before the UI sees it (RC2's clock bridge). It must not
/// allocate, lock or block (WinMM calls it inside the driver).
pub type Tap = Box<dyn FnMut(&Message) + Send>;

/// Makes a port's [`Tap`] when it opens (on the worker thread).
pub type TapMaker = Box<dyn FnMut(PortId, &str) -> Option<Tap> + Send>;

/// The clock bridge's tap (RC2): each port that opens takes one of the
/// engine's rings and a bridge of its own ([`engine::midi::Inlet::feed`],
/// here on the worker); every message then goes, on the driver's thread,
/// through the bridge (driver stamp → engine time) into that ring, which the
/// audio thread pops. No allocation and no lock on that path. The ring goes
/// back when the port closes (the tap is dropped with its connection).
pub fn engine_tap(inlet: std::sync::Arc<engine::midi::Inlet>) -> TapMaker {
    Box::new(move |_id, _name| {
        let mut feed = inlet.feed()?;
        Some(Box::new(move |m: &Message| {
            feed.push(m.port, m.stamp_us, m.arrived, m.data());
        }) as Tap)
    })
}

/// An open port: dropping it closes the port.
pub trait Connection {}

/// Where ports come from: the system (midir) or a stand-in. Lives on the
/// worker thread only (made there by the function given to
/// [`Ports::start`]), so a backend that can't cross threads is fine.
pub trait Source {
    /// The input ports' names now.
    fn ports(&mut self) -> Vec<String>;
    /// Opens the port called `name`; `deliver` gets its messages until the
    /// connection is dropped.
    fn open(&mut self, name: &str, deliver: Deliver) -> Result<Box<dyn Connection>, String>;
}

/// Makes the worker's source, on the worker thread.
pub type MakeSource = Box<dyn FnOnce() -> Box<dyn Source> + Send>;

/// How the ports run.
pub struct Config {
    /// How often the port list is read again (hot-plug).
    pub interval: Duration,
    /// Ports switched off in Settings ▸ MIDI (by name); every other port,
    /// new ones too, is on (spec §1.1).
    pub switched_off: BTreeSet<String>,
    /// The next stage, per port (`None`: the UI's ring only).
    pub tap: Option<TapMaker>,
}

impl Default for Config {
    fn default() -> Self {
        Self { interval: HOT_PLUG_INTERVAL, switched_off: BTreeSet::new(), tap: None }
    }
}

/// The app reads the port list this often (spec §1.1: a new port shows within
/// a second).
pub const HOT_PLUG_INTERVAL: Duration = Duration::from_secs(1);

/// Messages a port's UI ring holds between two UI frames.
const RING: usize = 1024;

/// A port's activity light stays lit this long after a message.
pub const LIGHT: Duration = Duration::from_millis(100);

/// One port as Settings ▸ MIDI lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortRow {
    pub name: String,
    pub id: PortId,
    /// Switched on (its notes play the armed tracks).
    pub on: bool,
    /// Open now (on, and the driver opened it).
    pub open: bool,
    /// Why it couldn't be opened.
    pub error: Option<String>,
}

enum Command {
    SetOn(String, bool),
}

enum Update {
    Rows(Vec<PortRow>),
    Ring(PortId, rtrb::Consumer<Message>),
}

/// The MIDI input ports, run on their own worker thread (see the module
/// notes). Owned by the UI thread.
pub struct Ports {
    commands: mpsc::Sender<Command>,
    updates: mpsc::Receiver<Update>,
    worker: Option<thread::JoinHandle<()>>,
    stop: Arc<AtomicBool>,
    rows: Vec<PortRow>,
    rings: Vec<(PortId, rtrb::Consumer<Message>)>,
    /// When each port last sent a message, and a note.
    last_any: BTreeMap<PortId, Instant>,
    last_note: Option<Instant>,
    /// Messages lost because a ring was full (the UI fell behind).
    dropped: Arc<AtomicU32>,
}

impl Ports {
    /// Starts the worker: it lists the ports at once and then every
    /// `cfg.interval`, opening the ones switched on.
    pub fn start(make: MakeSource, cfg: Config) -> Ports {
        let (commands, command_rx) = mpsc::channel();
        let (update_tx, updates) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let dropped = Arc::new(AtomicU32::new(0));
        let worker = {
            let stop = stop.clone();
            let dropped = dropped.clone();
            thread::Builder::new()
                .name("cartwave-midi-ports".into())
                .spawn(move || Worker::new(make(), cfg, command_rx, update_tx, stop, dropped).run())
                .ok()
        };
        Ports { commands, updates, worker, stop, rows: Vec::new(), rings: Vec::new(), last_any: BTreeMap::new(), last_note: None, dropped }
    }

    /// Switches the port called `name` on or off (it opens or closes on the
    /// worker; a port not plugged in yet is remembered).
    pub fn set_on(&mut self, name: &str, on: bool) {
        let _ = self.commands.send(Command::SetOn(name.to_string(), on));
        if let Some(w) = &self.worker {
            w.thread().unpark();
        }
    }

    /// The ports as last listed.
    pub fn rows(&self) -> &[PortRow] {
        &self.rows
    }

    /// Takes the worker's news and every message that arrived since the last
    /// call (`each` sees them in order per port). Returns whether the port
    /// list changed. Never blocks.
    pub fn poll(&mut self, now: Instant, mut each: impl FnMut(&Message)) -> bool {
        let mut changed = false;
        while let Ok(u) = self.updates.try_recv() {
            match u {
                Update::Rows(r) => {
                    changed |= r != self.rows;
                    self.rows = r;
                }
                Update::Ring(id, c) => self.rings.push((id, c)),
            }
        }
        for (id, ring) in &mut self.rings {
            while let Ok(m) = ring.pop() {
                self.last_any.insert(*id, now);
                if m.is_note() {
                    self.last_note = Some(now);
                }
                each(&m);
            }
        }
        // A closed port's ring goes once it is empty.
        self.rings.retain(|(_, r)| !(r.is_abandoned() && r.is_empty()));
        changed
    }

    /// Whether the port's light is lit at `now` (a message within [`LIGHT`]).
    pub fn lit(&self, id: PortId, now: Instant) -> bool {
        self.last_any.get(&id).is_some_and(|t| now.saturating_duration_since(*t) < LIGHT)
    }

    /// Whether the display's MIDI light is lit at `now` (a note within
    /// [`LIGHT`], from any port).
    pub fn note_lit(&self, now: Instant) -> bool {
        self.last_note.is_some_and(|t| now.saturating_duration_since(t) < LIGHT)
    }

    /// Messages lost to a full ring so far.
    pub fn dropped(&self) -> u32 {
        self.dropped.load(Ordering::Relaxed)
    }
}

impl Drop for Ports {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(w) = self.worker.take() {
            w.thread().unpark();
            let _ = w.join();
        }
    }
}

/// The worker thread's state: the source, the open connections and the
/// names it has seen.
struct Worker {
    source: Box<dyn Source>,
    cfg: Config,
    commands: mpsc::Receiver<Command>,
    updates: mpsc::Sender<Update>,
    stop: Arc<AtomicBool>,
    dropped: Arc<AtomicU32>,
    /// Every name seen this session, by its id.
    ids: BTreeMap<String, PortId>,
    open: BTreeMap<String, Box<dyn Connection>>,
    errors: BTreeMap<String, String>,
    present: Vec<String>,
    last_sent: Option<Vec<PortRow>>,
}

impl Worker {
    fn new(source: Box<dyn Source>, cfg: Config, commands: mpsc::Receiver<Command>, updates: mpsc::Sender<Update>, stop: Arc<AtomicBool>, dropped: Arc<AtomicU32>) -> Self {
        Worker { source, cfg, commands, updates, stop, dropped, ids: BTreeMap::new(), open: BTreeMap::new(), errors: BTreeMap::new(), present: Vec::new(), last_sent: None }
    }

    fn run(mut self) {
        while !self.stop.load(Ordering::Acquire) {
            while let Ok(c) = self.commands.try_recv() {
                match c {
                    Command::SetOn(name, on) => {
                        if on {
                            self.cfg.switched_off.remove(&name);
                            self.errors.remove(&name);
                        } else {
                            self.cfg.switched_off.insert(name);
                        }
                    }
                }
            }
            self.present = self.source.ports();
            self.sync();
            thread::park_timeout(self.cfg.interval);
        }
        // Closing order doesn't matter; each connection closes as it drops.
        self.open.clear();
    }

    fn id(&mut self, name: &str) -> PortId {
        let n = self.ids.len() as PortId;
        *self.ids.entry(name.to_string()).or_insert(n)
    }

    /// Opens what is present and on, closes what is gone or off, and sends
    /// the list when it changed.
    fn sync(&mut self) {
        let gone: Vec<String> = self.open.keys().filter(|n| !self.present.contains(n) || self.cfg.switched_off.contains(*n)).cloned().collect();
        for n in gone {
            self.open.remove(&n);
        }
        self.errors.retain(|n, _| self.present.contains(n));
        for name in self.present.clone() {
            if self.cfg.switched_off.contains(&name) || self.open.contains_key(&name) || self.errors.contains_key(&name) {
                continue;
            }
            let id = self.id(&name);
            let (mut tx, rx) = rtrb::RingBuffer::<Message>::new(RING);
            let mut tap = self.cfg.tap.as_mut().and_then(|make| make(id, &name));
            let dropped = self.dropped.clone();
            let deliver: Deliver = Box::new(move |stamp_us, data| {
                if data.is_empty() || data.len() > MESSAGE_BYTES {
                    return;
                }
                let mut bytes = [0; MESSAGE_BYTES];
                bytes[..data.len()].copy_from_slice(data);
                let m = Message { port: id, stamp_us, arrived: Instant::now(), len: data.len() as u8, bytes };
                if let Some(t) = tap.as_mut() {
                    t(&m);
                }
                if tx.push(m).is_err() {
                    dropped.fetch_add(1, Ordering::Relaxed);
                }
            });
            match self.source.open(&name, deliver) {
                Ok(c) => {
                    self.open.insert(name.clone(), c);
                    let _ = self.updates.send(Update::Ring(id, rx));
                }
                Err(e) => {
                    self.errors.insert(name.clone(), e);
                }
            }
        }
        let mut rows = Vec::with_capacity(self.present.len());
        for n in self.present.clone() {
            let id = self.id(&n);
            rows.push(PortRow { id, on: !self.cfg.switched_off.contains(&n), open: self.open.contains_key(&n), error: self.errors.get(&n).cloned(), name: n });
        }
        if self.last_sent.as_ref() != Some(&rows) {
            let _ = self.updates.send(Update::Rows(rows.clone()));
            self.last_sent = Some(rows);
        }
    }
}

/// What the screen shows of the ports: Settings ▸ MIDI's rows and lights,
/// and the display's MIDI light.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub rows: Vec<PortRow>,
    /// The ports whose light is lit.
    pub lit: Vec<PortId>,
    /// The display's MIDI light: a note arrived just now.
    pub note: bool,
}

impl Shown {
    pub fn of(p: &Ports, now: Instant) -> Shown {
        let rows = p.rows().to_vec();
        let lit = rows.iter().filter(|r| p.lit(r.id, now)).map(|r| r.id).collect();
        Shown { rows, lit, note: p.note_lit(now) }
    }

    /// Whether the port called `name` is lit.
    pub fn lit_by_name(&self, name: &str) -> bool {
        self.rows.iter().any(|r| r.name == name && self.lit.contains(&r.id))
    }
}

// ─────────────────────────── The stand-in source ───────────────────────────

/// An in-process MIDI source for tests and for dev runs: ports are plugged
/// in, unplugged and played from code, and its messages take the same path
/// as a real port's (the worker opens them, the callback pushes into the
/// rings). No driver, no device, nothing outside the process. Clones share
/// the same ports.
#[derive(Clone, Default)]
pub struct StandIn {
    inner: Arc<Mutex<StandInState>>,
}

#[derive(Default)]
struct StandInState {
    ports: Vec<String>,
    /// The open connections: (connection number, port name, its callback).
    open: Vec<(u64, String, Deliver)>,
    next: u64,
    /// Ports that refuse to open, with the reason.
    refuse: BTreeMap<String, String>,
    /// How many times each port was opened.
    opened: BTreeMap<String, u32>,
    /// How many times the port list was read, and the reading that first
    /// listed each port since it was last plugged in.
    listings: u64,
    first_listed: BTreeMap<String, u64>,
}

impl StandIn {
    pub fn new() -> StandIn {
        StandIn::default()
    }

    fn state(&self) -> std::sync::MutexGuard<'_, StandInState> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A device is plugged in: `name` joins the port list.
    pub fn plug(&self, name: &str) {
        let mut s = self.state();
        if !s.ports.iter().any(|p| p == name) {
            s.ports.push(name.to_string());
        }
    }

    /// A device is unplugged: its port leaves the list and its connections
    /// get nothing more (as a real driver's would).
    pub fn unplug(&self, name: &str) {
        let mut s = self.state();
        s.ports.retain(|p| p != name);
        s.open.retain(|(_, n, _)| n != name);
        s.first_listed.remove(name);
    }

    /// The port called `name` refuses to open (`None`: it opens again).
    pub fn refuse(&self, name: &str, why: Option<&str>) {
        let mut s = self.state();
        match why {
            Some(w) => s.refuse.insert(name.to_string(), w.to_string()),
            None => s.refuse.remove(name),
        };
    }

    /// The port called `name` sends `bytes` stamped `stamp_us` (on the
    /// caller's thread, as a driver calls back on its own). Returns how many
    /// open connections got it.
    pub fn send(&self, name: &str, stamp_us: u64, bytes: &[u8]) -> usize {
        let mut s = self.state();
        let mut n = 0;
        for (_, p, deliver) in s.open.iter_mut() {
            if p == name {
                deliver(stamp_us, bytes);
                n += 1;
            }
        }
        n
    }

    /// How many connections to `name` are open now.
    pub fn open_count(&self, name: &str) -> usize {
        self.state().open.iter().filter(|(_, n, _)| n == name).count()
    }

    /// How many times the port list has been read so far.
    pub fn listings(&self) -> u64 {
        self.state().listings
    }

    /// The reading (1, 2, …) that first listed `name` since it was plugged
    /// in (`None`: not listed yet).
    pub fn first_listed(&self, name: &str) -> Option<u64> {
        self.state().first_listed.get(name).copied()
    }

    /// How many times `name` was opened.
    pub fn times_opened(&self, name: &str) -> u32 {
        self.state().opened.get(name).copied().unwrap_or(0)
    }

    /// The source the worker uses (a clone of this one).
    pub fn source(&self) -> MakeSource {
        let me = self.clone();
        Box::new(move || Box::new(me) as Box<dyn Source>)
    }
}

struct StandInConnection {
    inner: Arc<Mutex<StandInState>>,
    id: u64,
}

impl Connection for StandInConnection {}

impl Drop for StandInConnection {
    fn drop(&mut self) {
        let mut s = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        s.open.retain(|(id, _, _)| *id != self.id);
    }
}

impl Source for StandIn {
    fn ports(&mut self) -> Vec<String> {
        let mut s = self.state();
        s.listings += 1;
        let n = s.listings;
        for p in s.ports.clone() {
            s.first_listed.entry(p).or_insert(n);
        }
        s.ports.clone()
    }

    fn open(&mut self, name: &str, deliver: Deliver) -> Result<Box<dyn Connection>, String> {
        let mut s = self.state();
        if !s.ports.iter().any(|p| p == name) {
            return Err(format!("{name} is not plugged in"));
        }
        if let Some(why) = s.refuse.get(name) {
            return Err(why.clone());
        }
        let id = s.next;
        s.next += 1;
        s.open.push((id, name.to_string(), deliver));
        *s.opened.entry(name.to_string()).or_default() += 1;
        Ok(Box::new(StandInConnection { inner: self.inner.clone(), id }))
    }
}

// ─────────────────────────── The system source ───────────────────────────

/// SF1 for MIDI: whether this program may open real MIDI ports (only the
/// app's `main` says yes).
static REAL_ALLOWED: AtomicBool = AtomicBool::new(false);

/// Refuses real MIDI ports, even in the app (automated shells set it).
pub const NO_MIDI_PORTS_VAR: &str = "CARTWAVE_NO_MIDI_PORTS";

/// The app binary: real MIDI ports may open from now on, unless
/// `CARTWAVE_NO_MIDI_PORTS=1` refuses them.
pub fn allow_midi_ports() {
    REAL_ALLOWED.store(true, Ordering::Release);
}

fn refused_by_env() -> bool {
    engine::env::var(NO_MIDI_PORTS_VAR).is_some_and(|v| v == "1")
}

/// The stand-in a test registered ([`use_stand_in`]).
static STAND_IN: Mutex<Option<StandIn>> = Mutex::new(None);

/// A test (or a dev run) uses `s` as the MIDI source from now on, instead of
/// the system's: [`system_source`] returns it.
pub fn use_stand_in(s: Option<StandIn>) {
    *STAND_IN.lock().unwrap_or_else(|e| e.into_inner()) = s;
}

/// The dev hook `CARTWAVE_MIDI_STANDIN=<name>;<name>…` (dev mode only): a
/// stand-in source with those ports plugged in, for shots and scripted runs
/// that must not touch the machine's MIDI.
fn dev_stand_in() -> Option<StandIn> {
    let names = crate::dev::var("CARTWAVE_MIDI_STANDIN")?;
    let s = StandIn::new();
    for n in names.split(';').map(str::trim).filter(|n| !n.is_empty()) {
        s.plug(n);
    }
    Some(s)
}

/// Where the app's ports come from: a registered stand-in; else the dev
/// stand-in; else the system's ports when the program allowed them and the
/// environment doesn't refuse them; else none (a test, or a refusing shell).
pub fn system_source() -> Option<(MakeSource, Option<StandIn>)> {
    if let Some(s) = STAND_IN.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return Some((s.source(), Some(s)));
    }
    if let Some(s) = dev_stand_in() {
        return Some((s.source(), Some(s)));
    }
    if !REAL_ALLOWED.load(Ordering::Acquire) || refused_by_env() {
        return None;
    }
    Some((Box::new(|| Box::new(SystemPorts::new()) as Box<dyn Source>), None))
}

/// The system's MIDI input ports, through midir. Made on the worker thread
/// only; panics in a program that never allowed real ports (a test).
pub struct SystemPorts {
    /// The client that lists ports, kept between listings (not on macOS:
    /// see `ports`).
    lister: Option<midir::MidiInput>,
}

/// The client name the system shows for Cartwave's MIDI connections.
const CLIENT: &str = "Cartwave";

impl SystemPorts {
    pub fn new() -> SystemPorts {
        if !REAL_ALLOWED.load(Ordering::Acquire) {
            panic!("a test tried to open real MIDI ports; use midi_in::StandIn (midi_in::use_stand_in). Only the app's main opens real ports (ui::midi_in::allow_midi_ports)");
        }
        SystemPorts { lister: None }
    }

    fn client() -> Result<midir::MidiInput, String> {
        let mut m = midir::MidiInput::new(CLIENT).map_err(|e| e.to_string())?;
        m.ignore(midir::Ignore::All);
        Ok(m)
    }
}

impl Default for SystemPorts {
    fn default() -> Self {
        Self::new()
    }
}

impl Source for SystemPorts {
    fn ports(&mut self) -> Vec<String> {
        // CoreMIDI updates a client's view of the devices from its run loop,
        // which this thread doesn't run: a fresh client sees the devices now.
        if cfg!(target_os = "macos") || self.lister.is_none() {
            self.lister = Self::client().ok();
        }
        let Some(l) = self.lister.as_ref() else { return Vec::new() };
        let mut names: Vec<String> = l.ports().iter().filter_map(|p| l.port_name(p).ok()).collect();
        names.dedup();
        names
    }

    fn open(&mut self, name: &str, mut deliver: Deliver) -> Result<Box<dyn Connection>, String> {
        let m = Self::client()?;
        let port = m.ports().into_iter().find(|p| m.port_name(p).is_ok_and(|n| n == name)).ok_or_else(|| format!("{name} is not plugged in"))?;
        let conn = m.connect(&port, "Cartwave input", move |stamp, data, _| deliver(stamp, data), ()).map_err(|e| e.to_string())?;
        Ok(Box::new(SystemConnection(Some(conn))))
    }
}

struct SystemConnection(Option<midir::MidiInputConnection<()>>);

impl Connection for SystemConnection {}

impl Drop for SystemConnection {
    fn drop(&mut self) {
        if let Some(c) = self.0.take() {
            c.close();
        }
    }
}
