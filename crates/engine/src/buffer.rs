//! BS1: the buffer size picked in Settings ▸ Audio, applied while playing,
//! and safe. When the person picks a size the output won't run, the stream
//! goes back to the size that played before (never a size they didn't pick)
//! and the UI is told, so it can say so and keep the old one. At start, a
//! remembered size the output won't run falls back as LX2 does (the nearest
//! size it takes, then its default) and the UI is told the same way.
//!
//! Only the host thread uses this (never the audio thread).

use crate::host::EngineConfig;

/// A buffer size the output refused: what was asked, what plays instead and
/// why. `used` is the size asked of the device (`None`: its default);
/// `frames` is what the stream says it runs, when it says.
#[derive(Clone, Debug, PartialEq)]
pub struct BufferRefused {
    pub asked: Option<u32>,
    pub used: Option<u32>,
    pub frames: Option<u32>,
    pub reason: String,
    /// The person picked it in Settings and the size that played before came
    /// back (else: the saved size at start, after a device loss or reroute,
    /// or on another device or rate, fell back as LX2 does; or a pick fell
    /// past the old size too). Only then does the configuration follow
    /// `used`; otherwise the saved size stays asked for (BS2).
    pub picked: bool,
    /// The configuration it was asked with, so the UI can tell a refusal
    /// of the request still standing from a late one (BS2).
    pub device_name: Option<String>,
    pub sample_rate: u32,
    /// Set by `Engine::take_buffer_refused`: a newer request came since,
    /// so it changes nothing (only its note shows).
    pub stale: bool,
}

/// The refusal to post after a stream opened with `used` (BS2), if the size
/// asked for in `cfg` didn't open. `picked` only when this was a pick in
/// Settings and the old size is what opened.
pub(crate) fn refusal(cfg: &EngineConfig, kept: Option<Option<u32>>, used: Option<u32>, frames: Option<u32>, why: Option<String>) -> Option<BufferRefused> {
    (used != cfg.buffer_frames).then(|| BufferRefused {
        asked: cfg.buffer_frames,
        used,
        frames,
        reason: why.unwrap_or_default(),
        picked: kept == Some(used),
        device_name: cfg.device_name.clone(),
        sample_rate: cfg.sample_rate,
        stale: false,
    })
}

/// Whether `r` answers the request still standing (`now`).
pub(crate) fn is_current(r: &BufferRefused, now: &EngineConfig) -> bool {
    r.asked == now.buffer_frames && r.device_name == now.device_name && r.sample_rate == now.sample_rate
}

/// The size that played before, when going from `old` to `new` is only a
/// change of buffer size (the person picked one in Settings); `None` for
/// anything else (start, a new device or rate, a rebuild after a device
/// loss), which keeps LX2's fallback.
pub(crate) fn kept(old: &EngineConfig, new: &EngineConfig, last_used: Option<Option<u32>>) -> Option<Option<u32>> {
    let only_buffer = new.buffer_frames != old.buffer_frames && new.device_name == old.device_name && new.sample_rate == old.sample_rate;
    if only_buffer {
        last_used
    } else {
        None
    }
}

/// The sizes to open with, in order. With a size that played before
/// (`kept`): the wanted one, then that one, then the default. Otherwise
/// LX2's order (`rate::buffers`).
pub(crate) fn sizes(wanted: Option<u32>, takes: Option<(u32, u32)>, kept: Option<Option<u32>>) -> Vec<Option<u32>> {
    let Some(k) = kept else {
        return crate::rate::buffers(wanted, takes);
    };
    let mut v = vec![wanted];
    for b in [k, None] {
        if !v.contains(&b) {
            v.push(b);
        }
    }
    v
}

#[cfg(test)]
#[path = "buffer_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "buffer_bs2_tests.rs"]
mod bs2_tests;

#[cfg(test)]
#[path = "buffer_device_tests.rs"]
mod device_tests;
