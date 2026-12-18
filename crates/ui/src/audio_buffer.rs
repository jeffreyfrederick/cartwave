//! BS1: Settings ▸ Audio's buffer size, safe and with its delay shown.
//!
//! - **Safe:** when the output refuses a size, the engine plays on with the
//!   one that worked (the old one, for a size picked in Settings; LX2's
//!   fallback for the remembered size at start). The setting follows it, so
//!   the chooser shows what plays, and the status line says why.
//! - **The delay shown:** how long after you play a note you hear it (the
//!   monitoring delay, RC4: one buffer plus the output's own latency, as the
//!   engine last measured it), and the buffer's share of it.

use crate::AppState;
use engine::BufferRefused;
use std::sync::atomic::Ordering::Relaxed;

/// How long the status line keeps a refusal (longer than a plain message:
/// the person may be looking at the Settings panel).
const REFUSED_SECS: u64 = 12;

/// "256 frames", "the device default (1024 frames)".
fn size(asked: Option<u32>, frames: Option<u32>) -> String {
    match (asked, frames) {
        (Some(n), _) => format!("{n} frames"),
        (None, Some(f)) => format!("the device default ({f} frames)"),
        (None, None) => "the device default".to_string(),
    }
}

/// What the status line says when the output refused a buffer size. It
/// says "kept" only for a pick whose old size is what plays, and names the
/// saved size as the person's own otherwise (BS2).
pub(crate) fn refused_note(r: &BufferRefused) -> String {
    let asked = size(r.asked, None);
    let why = if r.reason.is_empty() { String::new() } else { format!(" ({})", r.reason) };
    if r.stale {
        // A newer pick replaced it: what it fell back to says nothing now.
        return format!("Buffer size: the device refused {asked}{why}.");
    }
    if r.picked {
        return format!("Buffer size: the device refused {asked}{why}; kept {}.", size(r.used, r.frames));
    }
    let used = match (r.used, r.frames) {
        (None, Some(f)) => format!("the device default, {f} frames"),
        (u, f) => size(u, f),
    };
    let yours = match r.asked {
        Some(n) => n.to_string(),
        None => "device default".to_string(),
    };
    format!("Buffer size: using {used} (your {yours} was refused by this device){}.", if r.reason.is_empty() { String::new() } else { format!(": {}", r.reason) })
}

/// Whether a refusal changes the saved setting: only a pick that fell back
/// to the old size, still the latest request. A fallback nobody picked (at
/// start, after a device loss or reroute) keeps the saved size, as Live
/// keeps its preference (BS2).
pub(crate) fn saves(r: &BufferRefused) -> bool {
    r.picked && !r.stale
}

/// Settings ▸ Audio's delay line. `frames`: the buffer the device runs (the
/// last callback's); `overall_ns`: from a played note to its sound (the
/// engine's monitoring delay). `None` when no sound is running.
pub(crate) fn delay_line(measured: Option<(u32, u32, u64)>) -> String {
    let Some((frames, rate, overall_ns)) = measured.filter(|&(f, r, _)| f > 0 && r > 0) else {
        return "Delay when you play: shown while sound is running.".to_string();
    };
    let buffer_ms = frames as f64 * 1000.0 / rate as f64;
    let overall_ms = (overall_ns as f64 / 1e6).max(buffer_ms);
    let output_ms = overall_ms - buffer_ms;
    format!("Delay when you play: {overall_ms:.1} ms (buffer {frames} frames = {buffer_ms:.1} ms, output {output_ms:.1} ms)")
}

impl AppState {
    /// A refused buffer size (BS1, BS2): the status line says why; the
    /// setting follows what plays only when `saves`. Called every frame (it only takes a
    /// lock the host rarely holds).
    pub(crate) fn poll_buffer_refused(&mut self) {
        let Some(r) = self.engine.as_mut().and_then(|e| e.take_buffer_refused()) else { return };
        eprintln!("audio-buffer: refused {:?} picked={} stale={} used={:?} frames={:?} reason={}", r.asked, r.picked, r.stale, r.used, r.frames, r.reason);
        // A dev-mode `CARTWAVE_BUFFER` is not the person's setting.
        if saves(&r) && self.tests.buffer.is_none() {
            self.settings.buffer_frames = r.used;
            self.save_settings();
        }
        self.set_status_for(refused_note(&r), REFUSED_SECS);
        self.refresh_audio_info(None);
    }

    /// The delay line from the running engine's last callback.
    pub(crate) fn audio_delay(&self) -> String {
        let measured = self.engine.as_ref().and_then(|e| {
            let sh = e.shared();
            sh.stream_running.load(Relaxed).then(|| (sh.cb_frames_last.load(Relaxed), e.sample_rate(), sh.monitor_ns.load(Relaxed)))
        });
        delay_line(measured)
    }
}

#[cfg(test)]
#[path = "audio_buffer_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "audio_buffer_bs2_tests.rs"]
mod bs2_tests;
