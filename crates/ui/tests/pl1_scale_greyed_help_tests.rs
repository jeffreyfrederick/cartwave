//! PL1 item 7 (MT14's QA; design rule d-2026-12-12-2): on the Scale card
//! with Follow song on, the greyed Root and Scale say why on hover, not the
//! card's general line: "Scale · Root: follows the song's scale: turn Follow
//! song off to set it here". With Follow off, the same places give the
//! controls' own hover lines. The whole app runs without a window; the
//! pointer sweeps track 1's device chain with window events, as a mouse
//! does, and the status bar's hover line is read at each place.

use ui::automation::AutoOwner;
use ui::devices::events::DeviceEvent;
use ui::devices::{Kind, MidiKind};
use ui::views::chain::ChainView;
use ui::{AppEvent, AppState};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;

const SCALE: Kind = Kind::Midi(MidiKind::Scale);

/// Every distinct hover line the pointer meets over the chain's left 560 px.
fn sweep(cx: &mut BackendContext, ev: &mut EventManager, scale: f32) -> Vec<String> {
    let b = {
        let c = cx.context();
        let all: Vec<Entity> = (&c.tree).into_iter().collect();
        let ecx = EventContext::new(c);
        let e = all.into_iter().find(|e| ecx.get_view_with::<ChainView>(*e).is_some()).expect("the device chain is built");
        cx.cache().get_bounds(e)
    };
    let mut seen: Vec<String> = Vec::new();
    let step = 6.0 * scale;
    let mut y = b.y + 2.0;
    while y < b.y + b.h - 2.0 {
        let mut x = b.x + 2.0;
        while x < b.x + (560.0 * scale).min(b.w) {
            cx.emit_window_event(Entity::root(), WindowEvent::MouseMove(x, y));
            ev.flush_events(cx.context(), |_| {});
            let h = cx.context().data::<AppState>().s.hover_help.get_untracked();
            if !h.is_empty() && !seen.contains(&h) {
                seen.push(h);
            }
            x += step;
        }
        y += step;
    }
    seen
}

#[test]
fn greyed_root_and_scale_say_why_on_hover() {
    for scale in [1.0f32, 1.5] {
        let dir = std::env::temp_dir().join(format!("cartwave-pl1-greyed-{}-{}", std::process::id(), (scale * 100.0) as u32));
        let _ = std::fs::remove_dir_all(&dir);
        std::env::set_var("CARTWAVE_DATA_DIR", &dir);
        let cx = ui::headless::app();
        let s = cx.data::<AppState>().s;
        let mut cx = BackendContext::new(cx);
        cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(1440, 920), 1.0);
        cx.set_scale_factor(scale as f64);
        cx.set_window_size(Entity::root(), 1440.0 * scale, 920.0 * scale);
        let mut ev = EventManager::new();
        let frame = |cx: &mut BackendContext, ev: &mut EventManager| {
            for _ in 0..3 {
                ev.flush_events(cx.context(), |_| {});
                cx.process_style_updates();
                cx.process_visual_updates();
            }
        };
        let emit = |cx: &mut BackendContext, e: AppEvent| cx.context().with_current(Entity::root(), |c| c.emit(e));
        emit(&mut cx, AppEvent::Tick);
        frame(&mut cx, &mut ev);
        emit(&mut cx, AppEvent::SelectTrack(0, ui::edit::TrackPick::Only));
        s.arrangement.update(|a| a.scale = Some(ui::scales::Key::new(9, &ui::scales::ALL[ui::scales::MINOR])));
        let owner = AutoOwner::Track(s.arrangement.with_untracked(|a| a.lanes[0].id));
        emit(&mut cx, AppEvent::Device(DeviceEvent::Add { owner, kind: SCALE, at: None }));
        emit(&mut cx, AppEvent::Tick);
        frame(&mut cx, &mut ev);
        let id = s.arrangement.with_untracked(|a| a.lanes[0].devices.midi[0].id);
        let follow = SCALE.param_index("follow").unwrap();
        assert_eq!(s.arrangement.with_untracked(|a| a.lanes[0].devices.midi[0].values[follow]), 1.0, "a new Scale in a song with a scale follows it");

        let on = sweep(&mut cx, &mut ev, scale);
        for name in ["Root", "Scale"] {
            let why = format!("Scale · {name}: follows the song's scale: turn Follow song off to set it here");
            assert!(on.contains(&why), "{scale}: Follow on, the greyed {name} says why: {on:#?}");
            assert!(!on.iter().any(|h| h.starts_with(&format!("Scale · {name}: ")) && *h != why), "{scale}: no other {name} line while greyed: {on:#?}");
        }

        emit(&mut cx, AppEvent::Device(DeviceEvent::SetParam { owner, id, param: follow, value: 0.0 }));
        emit(&mut cx, AppEvent::Tick);
        frame(&mut cx, &mut ev);
        let off = sweep(&mut cx, &mut ev, scale);
        for name in ["Root", "Scale"] {
            assert!(off.iter().any(|h| h.starts_with(&format!("Scale · {name}: ")) && h.contains("click for the next one")), "{scale}: Follow off, {name}'s own line: {off:#?}");
            assert!(!off.iter().any(|h| h.contains("turn Follow song off")), "{scale}: no greyed line with Follow off");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
