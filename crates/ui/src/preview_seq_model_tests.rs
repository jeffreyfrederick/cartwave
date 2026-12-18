//! BP2 on the real app model (no window, no audio device): a clip, band
//! preset or MIDI effect sends its sequence; another item, or a folder,
//! stops it; nothing with the Preview key off. Its own process, as
//! `audition_tests` (the model reads its folders from the environment).

use vizia::events::EventManager;
use vizia::prelude::*;

use crate::bank::Item;
use crate::{AppEvent, AppState};

const MODEL: &str = "preview_seq_model_tests::model_in_its_own_process";
const CHILD: &str = "CARTWAVE_TEST_PREVIEW_SEQ_CHILD";

#[test]
fn the_browser_items_send_and_stop_their_sequence() {
    let dir = std::env::temp_dir().join(format!("cartwave-preview-seq-{}", std::process::id()));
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
    let mut cx = crate::headless::app();
    let mut em = EventManager::new();
    let mut send = |cx: &mut Context, e: AppEvent| {
        cx.emit(e);
        em.flush_events(cx, |_| {});
        cx.data::<AppState>().preview_seq_sent
    };
    let midi = crate::bank::device_item(crate::devices::Kind::Midi(crate::devices::MidiKind::ChipArp));
    for it in [Item::Clip(0), Item::Band(0), midi] {
        assert!(send(&mut cx, AppEvent::PreviewItem(Some(it))), "{it:?} sends");
    }
    assert!(!send(&mut cx, AppEvent::PreviewItem(Some(Item::Preset(0)))), "a preset stops it");
    assert!(send(&mut cx, AppEvent::PreviewItem(Some(Item::Clip(1)))));
    assert!(!send(&mut cx, AppEvent::PreviewItem(None)), "a folder stops it");
    send(&mut cx, AppEvent::TogglePreviewOnSelect);
    assert!(!send(&mut cx, AppEvent::PreviewItem(Some(Item::Clip(0)))), "Preview key off");
}
