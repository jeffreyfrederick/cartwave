//! BP1 on the real app model (no window, no audio device): a VRC6 sound's
//! preview turns the engine's VRC6 on for itself on a project that doesn't
//! hear it (the Studio side here); a preview that doesn't need it, and Play, turn it back. The
//! model reads its folders from the environment, so it runs in a process of
//! its own (as `audition_tests`).

use vizia::events::EventManager;
use vizia::prelude::*;

use crate::{AppEvent, AppState};

const MODEL: &str = "preview_model_tests::model_in_its_own_process";
const CHILD: &str = "CARTWAVE_TEST_PREVIEW_CHILD";

#[test]
fn a_vrc6_preview_turns_the_chip_on_and_back() {
    let dir = std::env::temp_dir().join(format!("cartwave-preview-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", MODEL, "--nocapture"])
        .env("CARTWAVE_DATA_DIR", &dir)
        .env(CHILD, "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success() && text.contains("1 passed"), "{text}");
}

#[test]
fn model_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let find = |n: &str| (0..crate::bank::len()).find(|&p| crate::bank::get(p).unwrap().name == n).expect(n);
    let (vrc6, pulse) = (find("Major Seventh Arp"), find("Fast Major Arp"));
    let mut cx = crate::headless::app();
    let mut em = EventManager::new();
    let mut send = |cx: &mut Context, e: AppEvent| {
        cx.emit(e);
        em.flush_events(cx, |_| {});
        let s = cx.data::<AppState>();
        (s.audition_lane, s.preview_vrc6)
    };
    // The Studio side hears no console (a new project has none either).
    send(&mut cx, AppEvent::SetSide(crate::parts::Side::Studio));
    assert!(!cx.data::<AppState>().heard_target().vrc6(), "no VRC6 heard");
    assert_eq!(send(&mut cx, AppEvent::Audition(Some(vrc6))), (Some(chip::driver::LANE_V1), true), "VRC6 sound: the chip on");
    // Released: kept on, so the sound's release isn't cut.
    assert_eq!(send(&mut cx, AppEvent::Audition(None)), (None, true), "released");
    assert!(!send(&mut cx, AppEvent::Audition(Some(pulse))).1, "a 2A03 sound: back");
    send(&mut cx, AppEvent::Audition(Some(vrc6)));
    send(&mut cx, AppEvent::Audition(None));
    send(&mut cx, AppEvent::TogglePlay);
    assert!(cx.data::<AppState>().s.transport.get_untracked().playing, "playing");
    assert!(!cx.data::<AppState>().preview_vrc6, "Play: back");
}
