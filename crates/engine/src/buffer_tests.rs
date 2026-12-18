//! BS1: a buffer size picked while playing either plays or the old one
//! comes back; start and other rebuilds keep LX2's fallback.

use super::{kept, sizes};
use crate::host::EngineConfig;
use crate::rate::open_buffered;

fn cfg(buffer: Option<u32>) -> EngineConfig {
    EngineConfig { buffer_frames: buffer, ..EngineConfig::default() }
}

#[test]
fn only_a_buffer_change_keeps_the_old_size() {
    let old = cfg(Some(256));
    assert_eq!(kept(&old, &cfg(Some(64)), Some(Some(256))), Some(Some(256)));
    // The old one played at the device default (it fell back, or was asked).
    assert_eq!(kept(&old, &cfg(Some(64)), Some(None)), Some(None));
    // Nothing played yet (start): no size to keep.
    assert_eq!(kept(&old, &cfg(Some(64)), None), None);
    // A new device or rate is not a buffer change.
    let dev = EngineConfig { device_name: Some("other".into()), ..cfg(Some(64)) };
    assert_eq!(kept(&old, &dev, Some(Some(256))), None);
    let rate = EngineConfig { sample_rate: 44_100, ..cfg(Some(64)) };
    assert_eq!(kept(&old, &rate, Some(Some(256))), None);
    // The same config again (a rebuild after a device loss).
    assert_eq!(kept(&old, &old, Some(Some(256))), None);
}

#[test]
fn a_picked_size_falls_back_to_the_old_one_not_the_nearest() {
    // The output takes 128..4096: 64 is refused; 256 played before.
    assert_eq!(sizes(Some(64), Some((128, 4096)), Some(Some(256))), [Some(64), Some(256), None]);
    // The old one was the default.
    assert_eq!(sizes(Some(64), Some((128, 4096)), Some(None)), [Some(64), None]);
    // Back to the default from a size.
    assert_eq!(sizes(None, Some((128, 4096)), Some(Some(256))), [None, Some(256)]);
    // Without a size to keep: LX2 (nearest edge, then the default).
    assert_eq!(sizes(Some(64), Some((128, 4096)), None), [Some(64), Some(128), None]);
}

#[test]
fn a_refused_pick_plays_the_old_size() {
    // A stand-in output that refuses anything under 128 frames.
    let open = |b: Option<u32>| match b {
        Some(n) if n < 128 => Err(format!("Buffer size {n} is not in the supported range")),
        _ => Ok(b),
    };
    let r = open_buffered(&sizes(Some(64), Some((128, 4096)), Some(Some(512))), open);
    assert_eq!(r, Ok((Some(512), Some(512))));
    // A size it runs opens as asked.
    let r = open_buffered(&sizes(Some(1024), Some((128, 4096)), Some(Some(512))), open);
    assert_eq!(r, Ok((Some(1024), Some(1024))));
}
