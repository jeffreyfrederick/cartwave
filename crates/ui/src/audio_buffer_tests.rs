//! BS1: what Settings ▸ Audio and the status line say about the buffer.

use super::{delay_line, refused_note};
use engine::BufferRefused;

fn refused(asked: Option<u32>, used: Option<u32>, frames: Option<u32>, picked: bool) -> BufferRefused {
    BufferRefused { asked, used, frames, reason: "Buffer size 64 is not in the supported range".into(), picked, device_name: None, sample_rate: 48_000, stale: false }
}

#[test]
fn a_refused_pick_says_so_and_names_the_kept_size() {
    assert_eq!(
        refused_note(&refused(Some(64), Some(256), Some(256), true)),
        "Buffer size: the device refused 64 frames (Buffer size 64 is not in the supported range); kept 256 frames."
    );
    assert_eq!(
        refused_note(&refused(Some(64), None, Some(1024), true)),
        "Buffer size: the device refused 64 frames (Buffer size 64 is not in the supported range); kept the device default (1024 frames)."
    );
}

#[test]
fn a_refused_remembered_size_says_what_plays() {
    let mut r = refused(Some(64), None, None, false);
    r.reason.clear();
    // BS2: the saved size is the person's own, never "remembered" (it may
    // be a device loss or reroute, not a start).
    assert_eq!(refused_note(&r), "Buffer size: using the device default (your 64 was refused by this device).");
}

#[test]
fn the_delay_is_one_buffer_plus_the_output() {
    // 256 frames at 48 kHz = 5.3 ms, measured overall 12.0 ms.
    assert_eq!(delay_line(Some((256, 48_000, 12_000_000))), "Delay when you play: 12.0 ms (buffer 256 frames = 5.3 ms, output 6.7 ms)");
    // 64 frames: a smaller buffer, a shorter delay.
    assert_eq!(delay_line(Some((64, 48_000, 4_000_000))), "Delay when you play: 4.0 ms (buffer 64 frames = 1.3 ms, output 2.7 ms)");
    // Never less than the buffer (a first callback before the measure).
    assert_eq!(delay_line(Some((2048, 48_000, 0))), "Delay when you play: 42.7 ms (buffer 2048 frames = 42.7 ms, output 0.0 ms)");
}

#[test]
fn no_sound_no_number() {
    assert_eq!(delay_line(None), "Delay when you play: shown while sound is running.");
    assert_eq!(delay_line(Some((0, 48_000, 1))), "Delay when you play: shown while sound is running.");
}
