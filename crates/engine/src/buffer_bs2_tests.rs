//! BS2 (review of BS1): a late refusal never overwrites a newer pick; a
//! fallback the person didn't pick never replaces the saved size; "picked"
//! only when the old size is what opened. No device: a detached engine and
//! the host's own decision function.

use super::{is_current, refusal, BufferRefused};
use crate::{Engine, EngineConfig};

fn cfg(buffer: Option<u32>) -> EngineConfig {
    EngineConfig { buffer_frames: buffer, ..EngineConfig::default() }
}

fn posted(asked: Option<u32>, used: Option<u32>, picked: bool) -> BufferRefused {
    BufferRefused { picked, ..refusal(&cfg(asked), None, used, used, Some("refused".into())).unwrap() }
}

#[test]
fn a_late_refusal_leaves_a_newer_pick_alone() {
    let (mut e, _core) = Engine::detached();
    assert!(e.reconfigure(cfg(Some(128))));
    // The host was still on the 64 pick, fell back to 256, and posts it now.
    e.post_buffer_refused(posted(Some(64), Some(256), true));
    let r = e.take_buffer_refused().expect("the refusal");
    assert!(r.stale, "{r:?}");
    assert_eq!(e.config().buffer_frames, Some(128));
}

#[test]
fn a_current_refused_pick_follows_the_old_size() {
    let (mut e, _core) = Engine::detached();
    assert!(e.reconfigure(cfg(Some(64))));
    e.post_buffer_refused(posted(Some(64), Some(256), true));
    let r = e.take_buffer_refused().expect("the refusal");
    assert!(!r.stale);
    assert_eq!(e.config().buffer_frames, Some(256));
}

#[test]
fn a_fallback_nobody_picked_keeps_the_saved_size_asked_for() {
    let (mut e, _core) = Engine::detached();
    assert!(e.reconfigure(cfg(Some(64))));
    // At start, after a device loss or a reroute: LX2's fallback ran.
    e.post_buffer_refused(posted(Some(64), None, false));
    let r = e.take_buffer_refused().expect("the refusal");
    assert!(!r.stale && !r.picked);
    assert_eq!(e.config().buffer_frames, Some(64));
}

#[test]
fn picked_only_when_the_old_size_opened() {
    let c = cfg(Some(64));
    // The pick fell back to the size that played before.
    assert!(refusal(&c, Some(Some(256)), Some(256), Some(256), None).unwrap().picked);
    // It fell past it to the default, which never played: not "kept".
    assert!(!refusal(&c, Some(Some(256)), None, Some(1024), None).unwrap().picked);
    // No pick (start, device loss): never picked.
    assert!(!refusal(&c, None, Some(128), Some(128), None).unwrap().picked);
    // It opened as asked: nothing to say.
    assert_eq!(refusal(&c, Some(Some(256)), Some(64), Some(64), None), None);
}

#[test]
fn current_means_the_same_size_device_and_rate() {
    let r = posted(Some(64), Some(256), true);
    assert!(is_current(&r, &cfg(Some(64))));
    assert!(!is_current(&r, &cfg(Some(128))));
    assert!(!is_current(&r, &EngineConfig { sample_rate: 44_100, ..cfg(Some(64)) }));
    assert!(!is_current(&r, &EngineConfig { device_name: Some("other".into()), ..cfg(Some(64)) }));
}
