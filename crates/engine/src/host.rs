//! The host thread: owns the cpal stream, rebuilds it when the device goes
//! away or the default output changes, and hands the engine core from one
//! stream to the next so the song, transport and chip state survive.
//!
//! The core lives in a `CoreCell`. The audio callback takes it with an atomic
//! swap (leaving null), uses it, and puts it back: wait-free, no lock. The
//! host only takes it out after dropping the stream, which joins the audio
//! thread (cpal's WASAPI `Stream::drop`), so they never overlap.

use crate::core::Core;
use crate::shared::{device_error, Shared};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::cell::Cell;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::{self, Thread};
use std::time::Duration;

pub(crate) struct CoreCell(AtomicPtr<Core>);

impl CoreCell {
    pub fn new(core: Box<Core>) -> Self {
        Self(AtomicPtr::new(Box::into_raw(core)))
    }

    /// Host only, with no stream running.
    fn with<R>(&self, f: impl FnOnce(&mut Core) -> R) -> Option<R> {
        let p = self.0.swap(ptr::null_mut(), Ordering::Acquire);
        if p.is_null() {
            return None;
        }
        // SAFETY: `p` came from `Box::into_raw`, and the swap above made this
        // the only holder until it is stored back.
        let r = f(unsafe { &mut *p });
        self.0.store(p, Ordering::Release);
        Some(r)
    }
}

impl Drop for CoreCell {
    fn drop(&mut self) {
        let p = self.0.swap(ptr::null_mut(), Ordering::Acquire);
        if !p.is_null() {
            // SAFETY: as above; no stream exists any more (the host dropped it).
            drop(unsafe { Box::from_raw(p) });
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EngineConfig {
    pub sample_rate: u32,
    /// Requested buffer size in frames (`None` = device default). WASAPI
    /// shared mode treats it as a hint; see ENGINE.md.
    pub buffer_frames: Option<u32>,
    /// Use this output device name instead of following the default.
    pub device_name: Option<String>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            sample_rate: 48_000,
            buffer_frames: None,
            device_name: None,
        }
    }
}

/// Error from the stream's error callback (1 = device gone, 2 = invalidated,
/// 3 = CoreAudio rerouted the stream to a new default device).
const ERR_NONE: u32 = 0;
const ERR_DEVICE_GONE: u32 = 1;
const ERR_INVALIDATED: u32 = 2;
const ERR_REROUTED: u32 = 3;
/// Not an error: the UI asked for another device, buffer size or sample rate
/// (Settings > Audio). Rebuilt at once through the same path.
pub(crate) const ERR_RECONFIG: u32 = 4;

/// What the UI thread hands the host: a new configuration to switch to, and
/// the wake-up reason it sets with it.
pub(crate) struct Reconfig {
    pub cfg: std::sync::Mutex<Option<EngineConfig>>,
    pub err: Arc<AtomicU32>,
    /// The rate the stream runs at (the configuration's, unless the output
    /// doesn't have it: `rate`).
    pub rate: AtomicU32,
    /// A buffer size the output refused, for the UI to take (BS1).
    pub refused: std::sync::Mutex<Option<crate::buffer::BufferRefused>>,
}

pub(crate) fn run(
    cell: Arc<CoreCell>,
    shared: Arc<Shared>,
    mut cfg: EngineConfig,
    stop: Arc<AtomicBool>,
    info: Arc<std::sync::Mutex<String>>,
    reconfig: Arc<Reconfig>,
) {
    let me = thread::current();
    let err = reconfig.err.clone();
    // The buffer size the last stream opened with (`Some(None)`: the
    // default); `None` until one has opened.
    let mut last_used: Option<Option<u32>> = None;
    // The size that played before a pick in Settings: kept across failed
    // builds until a stream opens (BS2), so a retry still falls back to it.
    let mut kept = None;
    while !stop.load(Ordering::Acquire) {
        // A new configuration from the UI. The core follows the sample rate
        // in `build`, with no stream running (it was dropped below, or never
        // built).
        if let Some(new) = reconfig.cfg.lock().ok().and_then(|mut c| c.take()) {
            kept = crate::buffer::kept(&cfg, &new, last_used);
            cfg = new;
        }
        match build(&cell, &shared, &cfg, kept, &err, &me) {
            Ok((stream, desc, rate, opened)) => {
                reconfig.rate.store(rate, Ordering::Relaxed);
                // BS1/BS2: the size asked for didn't open. Tell the UI. A
                // pick that fell back to the old size plays on with it; any
                // other fallback keeps asking for the saved size (a later
                // rebuild, the device back, tries it again).
                if let Some(r) = crate::buffer::refusal(&cfg, kept, opened.used, opened.frames, opened.why) {
                    if r.picked {
                        cfg.buffer_frames = opened.used;
                    }
                    if let Ok(mut slot) = reconfig.refused.lock() {
                        *slot = Some(r);
                    }
                }
                kept = None;
                last_used = Some(opened.used);
                if let Ok(mut i) = info.lock() {
                    *i = desc;
                }
                shared.device_error.store(device_error::NONE, Ordering::Relaxed);
                shared.stream_running.store(true, Ordering::Release);
                shared.generation.fetch_add(1, Ordering::Relaxed);
                let kind = wait_for_wake(&stop, &err);
                // Joins the audio thread: the core is ours again afterwards.
                drop(stream);
                shared.stream_running.store(false, Ordering::Release);
                if kind != ERR_NONE {
                    shared.device_error.store(
                        if kind == ERR_DEVICE_GONE {
                            device_error::NO_DEVICE
                        } else {
                            device_error::REBUILDING
                        },
                        Ordering::Relaxed,
                    );
                    // Let Windows settle the new default before rebuilding. A
                    // CoreAudio reroute has already settled, and a requested
                    // change needs no settling: rebuild now.
                    if kind != ERR_REROUTED && kind != ERR_RECONFIG {
                        thread::park_timeout(Duration::from_millis(250));
                    }
                }
            }
            Err(e) => {
                if let Ok(mut i) = info.lock() {
                    *i = format!("no output: {e}");
                }
                shared.device_error.store(
                    if e.contains("no output device") {
                        device_error::NO_DEVICE
                    } else {
                        device_error::BUILD_FAILED
                    },
                    Ordering::Relaxed,
                );
                // A requested change retries at once (it may fix the error).
                if err.swap(ERR_NONE, Ordering::AcqRel) != ERR_RECONFIG {
                    thread::park_timeout(Duration::from_secs(1));
                }
            }
        }
    }
}

/// Waits, on the host thread, until `stop` is set (returns `ERR_NONE`) or the
/// stream or the UI reports a reason to rebuild (returns it).
///
/// It looks before it parks: a stop or a rebuild request can arrive while
/// `build` runs, and its one unpark is then lost to whatever parks in there
/// (cpal's CoreAudio stream waits on std channels, which park), so parking
/// first slept through it for good and `Engine::drop` never returned (EN1).
/// The park is also bounded, so a wake-up lost any other way costs at most
/// `WAKE_CHECK`, never a hang.
fn wait_for_wake(stop: &AtomicBool, err: &AtomicU32) -> u32 {
    loop {
        if stop.load(Ordering::Acquire) {
            return ERR_NONE;
        }
        let e = err.swap(ERR_NONE, Ordering::AcqRel);
        if e != ERR_NONE {
            return e;
        }
        thread::park_timeout(WAKE_CHECK);
    }
}

/// How long the host thread sleeps between looks at `stop` and the error
/// flag when no wake-up comes (two atomic loads; the audio thread is not
/// involved).
const WAKE_CHECK: Duration = Duration::from_millis(100);

#[cfg(test)]
#[path = "host_wake_tests.rs"]
mod wake_tests;

/// The names of the output devices on the default host (Settings > Audio).
pub(crate) fn output_devices() -> Vec<String> {
    choices(&cpal::default_host()).into_iter().map(|(name, _)| name).collect()
}

/// The outputs a person can pick, with the name shown and saved for each.
/// On Linux (ALSA) the list is filtered (`alsa_outputs`); elsewhere it is
/// every output device, as the host lists them.
fn choices(host: &cpal::Host) -> Vec<(String, cpal::Device)> {
    let all: Vec<(String, String, cpal::Device)> = host
        .output_devices()
        .map(|it| {
            it.filter_map(|d| {
                let x = d.description().ok()?;
                Some((x.name().to_string(), x.driver().unwrap_or("").to_string(), d))
            })
            .collect()
        })
        .unwrap_or_default();
    #[cfg(target_os = "linux")]
    if host.id() == cpal::HostId::Alsa {
        let ids: Vec<(&str, &str)> = all.iter().map(|(name, id, _)| (id.as_str(), name.as_str())).collect();
        let keep = alsa_outputs(&ids);
        return keep.into_iter().map(|(i, name)| (name, all[i].2.clone())).collect();
    }
    all.into_iter().map(|(name, _, d)| (name, d)).collect()
}

/// Which ALSA PCMs (`(id, name)`, as cpal lists them) Settings > Audio
/// offers, in order, with the name to show: an index into `pcms` each.
///
/// ALSA lists every PCM it knows: about fifty on an ordinary desktop, most of
/// them plug-ins that are no place to send music (`null`, the rate
/// converters, up/down-mixers, `dmix`), surround layouts of the same jack,
/// and each card twice more as `hw:`/`plughw:`, under the same name as its
/// `sysdefault:` entry, so picking it by name chose whichever came first.
/// Kept: the sound server (PipeWire, else PulseAudio), each card's own
/// output (`sysdefault:`, else `front:`), each HDMI/DisplayPort and S/PDIF
/// output, and any PCM this list doesn't know (one the person set up);
/// `plughw:` only for a card with none of those. `default` is the "System
/// default" entry above the list. Same names on different cards get the
/// card's id in brackets.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn alsa_outputs(pcms: &[(&str, &str)]) -> Vec<(usize, String)> {
    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum Kind {
        Server,
        Card,
        Port,
        Plug,
        Other,
    }
    const HIDDEN: &[&str] = &[
        "default", "null", "hw", "lavrate", "samplerate", "speexrate", "speex", "jack", "oss", "upmix", "vdownmix", "a52", "dmix", "dsnoop",
        "usbstream", "surround21", "surround40", "surround41", "surround50", "surround51", "surround71", "rear", "center_lfe", "side",
    ];
    let base = |id: &str| id.split(':').next().unwrap_or("").to_string();
    let card = |id: &str| {
        let args = id.split_once(':').map_or("", |(_, a)| a);
        args.split(',').map(|a| a.strip_prefix("CARD=").unwrap_or(a)).next().unwrap_or("").to_string()
    };
    let has_pipewire = pcms.iter().any(|(id, _)| base(id) == "pipewire");
    let kind = |id: &str| match base(id).as_str() {
        "pipewire" => Some(Kind::Server),
        "pulse" if !has_pipewire => Some(Kind::Server),
        "pulse" => None,
        "sysdefault" | "front" => Some(Kind::Card),
        "hdmi" | "iec958" | "dp" => Some(Kind::Port),
        "plughw" => Some(Kind::Plug),
        b if HIDDEN.contains(&b) => None,
        _ => Some(Kind::Other),
    };
    // Cards that have their own entries don't need a plughw: one.
    let named: Vec<String> = pcms.iter().filter(|(id, _)| matches!(kind(id), Some(Kind::Card | Kind::Port))).map(|(id, _)| card(id)).collect();
    let mut out: Vec<(Kind, usize, String, String)> = Vec::new();
    for (i, &(id, name)) in pcms.iter().enumerate() {
        let Some(k) = kind(id) else { continue };
        let c = card(id);
        // plughw: names its card by number, the hints by id: any named card
        // at all means the system's ALSA set-up lists cards itself.
        if k == Kind::Plug && !named.is_empty() {
            continue;
        }
        // One entry per name on a card: sysdefault: before front:, both
        // before the same name again.
        if let Some(prev) = out.iter_mut().find(|(_, _, n, pc)| n == name && *pc == c) {
            if k == Kind::Card && base(id) == "sysdefault" && base(pcms[prev.1].0) == "front" {
                prev.1 = i;
            }
            continue;
        }
        out.push((k, i, name.to_string(), c));
    }
    out.sort_by_key(|e| (e.0, e.1));
    let mut shown: Vec<(usize, String)> = Vec::with_capacity(out.len());
    for (_, i, name, c) in &out {
        let taken = shown.iter().any(|(_, n)| n == name);
        let label = if taken && !c.is_empty() { format!("{name} ({c})") } else { name.clone() };
        shown.push((*i, label));
    }
    shown
}

#[cfg(test)]
#[path = "host_devices_tests.rs"]
mod devices_tests;

/// The buffer size a stream opened with (BS1): the one asked of the device
/// (`None`: its default), what the stream says it runs, and why the size
/// asked for in the configuration didn't open, when it didn't.
struct Opened {
    used: Option<u32>,
    frames: Option<u32>,
    why: Option<String>,
}

fn build(
    cell: &Arc<CoreCell>,
    shared: &Arc<Shared>,
    cfg: &EngineConfig,
    kept: Option<Option<u32>>,
    err: &Arc<AtomicU32>,
    host_thread: &Thread,
) -> Result<(cpal::Stream, String, u32, Opened), String> {
    // SF1: before cpal touches anything (`Engine::start` already panicked
    // when the program never allowed it; this is the environment's refusal).
    crate::device::may_open()?;
    let host = cpal::default_host();
    let dev = match cfg.device_name.as_deref() {
        // The list Settings shows first (on Linux it is filtered, so a name
        // finds the entry that was shown), then any device by that name (one
        // saved before the list was filtered).
        Some(name) => match choices(&host).into_iter().find(|(n, _)| n == name) {
            Some((_, d)) => d,
            None => host
                .output_devices()
                .map_err(|e| e.to_string())?
                .find(|d| d.description().map(|x| x.name() == name).unwrap_or(false))
                .ok_or_else(|| format!("no output device named {name}"))?,
        },
        None => host
            .default_output_device()
            .ok_or_else(|| "no output device".to_string())?,
    };
    let name = match cfg.device_name.as_deref() {
        Some(n) => n.to_string(),
        None => dev.description().map(|d| d.name().to_string()).unwrap_or_else(|_| "?".into()),
    };
    let def = dev.default_output_config().map_err(|e| e.to_string())?;
    let channels = def.channels();
    let out = DeviceOutput { dev: &dev, channels, current: def.sample_rate(), cell, shared, cfg, err, host_thread, used: Cell::new(None), kept, why: std::cell::RefCell::new(None) };
    let (stream, rate) = crate::rate::open(&out, cfg.sample_rate, |r| {
        cell.with(|c| c.set_sample_rate(r));
    })?;
    let mut desc = format!(
        "{name} · {rate} Hz · {} ch · requested {}",
        channels,
        match cfg.buffer_frames {
            Some(n) => format!("{n} frames"),
            None => "default".into(),
        }
    );
    let frames = stream.buffer_size().ok();
    // The buffer size fell back (`rate::buffers`): say what it plays with.
    if out.used.get() != cfg.buffer_frames {
        match frames {
            Some(n) => desc.push_str(&format!(" · using {n} frames")),
            None => desc.push_str(" · using the device's default"),
        }
    }
    let opened = Opened { used: out.used.get(), frames, why: out.why.take() };
    Ok((stream, desc, rate, opened))
}

/// A cpal device, for `rate::open`.
struct DeviceOutput<'a> {
    dev: &'a cpal::Device,
    channels: u16,
    /// The rate it runs at.
    current: u32,
    cell: &'a Arc<CoreCell>,
    shared: &'a Arc<Shared>,
    cfg: &'a EngineConfig,
    err: &'a Arc<AtomicU32>,
    host_thread: &'a Thread,
    /// The buffer size the last stream that opened has (`None`: the default).
    used: Cell<Option<u32>>,
    /// The size that played before, when this is a buffer change from
    /// Settings (`buffer::kept`).
    kept: Option<Option<u32>>,
    /// Why the size asked for didn't open (the last try's reason).
    why: std::cell::RefCell<Option<String>>,
}

impl crate::rate::Output for DeviceOutput<'_> {
    type Stream = cpal::Stream;

    fn ranges(&self) -> Vec<(u32, u32)> {
        self.dev
            .supported_output_configs()
            .map(|it| it.map(|r| (r.min_sample_rate(), r.max_sample_rate())).collect())
            .unwrap_or_default()
    }

    fn current(&self) -> u32 {
        self.current
    }

    /// Opens and starts a stream at `rate`, with the buffer size asked for or,
    /// if the output won't run that, the nearest it takes or its default.
    fn open(&self, rate: u32) -> Result<cpal::Stream, String> {
        let takes = self.cfg.buffer_frames.and_then(|_| self.periods(rate));
        let sizes = crate::buffer::sizes(self.cfg.buffer_frames, takes, self.kept);
        let wanted = self.cfg.buffer_frames;
        let (stream, used) = crate::rate::open_buffered(&sizes, |b| {
            let r = start_stream(self, rate, b);
            if let (Err(e), true) = (&r, b == wanted) {
                *self.why.borrow_mut() = Some(e.clone());
            }
            r
        })?;
        self.used.set(used);
        Ok(stream)
    }
}

impl DeviceOutput<'_> {
    /// The buffer sizes (frames) it takes at `rate`, if it says.
    fn periods(&self, rate: u32) -> Option<(u32, u32)> {
        let configs = self.dev.supported_output_configs().ok()?;
        configs
            .filter(|c| c.channels() == self.channels && (c.min_sample_rate()..=c.max_sample_rate()).contains(&rate))
            .find_map(|c| match *c.buffer_size() {
                cpal::SupportedBufferSize::Range { min, max } => Some((min, max)),
                cpal::SupportedBufferSize::Unknown => None,
            })
    }
}

/// Builds and plays a stream. On Linux it must then call back: the PipeWire
/// ALSA plug-in accepts sizes its graph never runs (16 frames), and the
/// stream then sits silent for good with no error.
fn start_stream(out: &DeviceOutput, rate: u32, buffer: Option<u32>) -> Result<cpal::Stream, String> {
    #[cfg(target_os = "linux")]
    let calls = || out.shared.callbacks.load(Ordering::Relaxed) + out.shared.silent_callbacks.load(Ordering::Relaxed);
    #[cfg(target_os = "linux")]
    let before = calls();
    let stream = open_stream(out, rate, buffer)?;
    stream.play().map_err(|e| e.to_string())?;
    #[cfg(target_os = "linux")]
    {
        let period = Duration::from_secs_f64(buffer.unwrap_or(2048) as f64 / rate.max(1) as f64);
        let t = std::time::Instant::now();
        while calls() == before {
            if t.elapsed() > FIRST_CALLBACK_WAIT + 2 * period {
                return Err(match buffer {
                    Some(n) => format!("it opened at {n} frames but never asked for sound"),
                    None => "it opened but never asked for sound".into(),
                });
            }
            thread::sleep(Duration::from_millis(2));
        }
    }
    Ok(stream)
}

/// How long a new stream may take to call back for the first time (on top of
/// two periods). PipeWire starts one in 30-60 ms (T74).
#[cfg(target_os = "linux")]
const FIRST_CALLBACK_WAIT: Duration = Duration::from_millis(750);

fn open_stream(out: &DeviceOutput, rate: u32, buffer: Option<u32>) -> Result<cpal::Stream, String> {
    let DeviceOutput { dev, channels, cell, shared, err, host_thread, .. } = *out;
    let config = cpal::StreamConfig {
        channels,
        sample_rate: rate,
        buffer_size: match buffer {
            Some(n) => cpal::BufferSize::Fixed(n),
            None => cpal::BufferSize::Default,
        },
    };
    let sr = cell.with(|c| {
        c.stream_started();
        c.sample_rate()
    });
    if sr != Some(rate) {
        return Err("engine core missing or sample rate mismatch".into());
    }
    let cb_cell = cell.clone();
    let cb_shared = shared.clone();
    let ch = channels as usize;
    let err_flag = err.clone();
    let wake = host_thread.clone();
    let err_shared = shared.clone();
    dev.build_output_stream(
            config,
            move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                let ts = info.timestamp();
                let ahead = ts.playback.duration_since(ts.callback).as_nanos() as u64;
                let p = cb_cell.0.swap(ptr::null_mut(), Ordering::Acquire);
                if p.is_null() {
                    data.fill(0.0);
                    cb_shared.silent_callbacks.fetch_add(1, Ordering::Relaxed);
                    return;
                }
                // SAFETY: the swap gave this callback exclusive use until the store.
                unsafe { (*p).process(data, ch, ahead) };
                cb_cell.0.store(p, Ordering::Release);
            },
            move |e: cpal::Error| {
                let k = match e.kind() {
                    cpal::ErrorKind::DeviceNotAvailable => ERR_DEVICE_GONE,
                    // CoreAudio reroutes a default-device stream by itself and
                    // reports this. The rerouted stream keeps playing, but with
                    // the new device's own buffer size (the requested one is
                    // lost: 256 -> 512 frames when the M2 was unplugged), a
                    // stale device name and stale detector baselines. Rebuild
                    // on the new default (ENGINE-macos.md, test H). WASAPI
                    // reports StreamInvalidated instead.
                    cpal::ErrorKind::DeviceChanged => ERR_REROUTED,
                    // An overload (CoreAudio's kAudioDeviceProcessorOverload):
                    // one late cycle, already over. The stream is fine; count it.
                    // Rebuilding here turned every overload into a ~100 ms+
                    // gap (ENGINE-macos.md, bug 1).
                    // On Linux it is ALSA's xrun: the device ran dry (the
                    // PipeWire plug-in reports one when a callback came too
                    // late). A real dropout, so it counts as one (`starved`,
                    // which the status bar and the dropout gate read); the
                    // stream recovers by itself (cpal prepares it again).
                    cpal::ErrorKind::Xrun => {
                        err_shared.overloads.fetch_add(1, Ordering::Relaxed);
                        #[cfg(target_os = "linux")]
                        err_shared.xrun_starved.fetch_add(1, Ordering::Relaxed);
                        return;
                    }
                    _ => ERR_INVALIDATED,
                };
                err_flag.store(k, Ordering::Release);
                wake.unpark();
            },
            None,
        )
        .map_err(|e| e.to_string())
}
