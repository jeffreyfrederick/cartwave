//! NP1: stills of the new-project screen at 100 % and 150 %, drawn by the
//! app without a window: the first start (Adventure selected), the keyboard
//! focus on a style card, a remembered console and style, and a settings
//! file with no style (Empty), and the extra chip in the 1208 x 720 window
//! (the body scrolls, d-2026-12-10-62). Written only when `NP1_SHOTS` names a folder.
//! It uses only keys and events that main has, so the same code takes the
//! before shots on main (`NP1_TAG=before`).

use ui::shortcuts::Action;
use ui::AppEvent;
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

/// A scene: name, settings file (`None`: a first start), window size, Tabs then Right presses.
type Scene = (&'static str, Option<&'static str>, (f32, f32), usize, usize);

const SCENES: [Scene; 8] = [
    ("1-first-start", None, (1440.0, 920.0), 0, 0),
    ("2-keyboard-focus", None, (1440.0, 920.0), 5, 1),
    ("3-remembered", Some("{ \"new_project\": \"nes_extra\", \"new_project_style\": \"town\" }"), (1440.0, 920.0), 0, 0),
    ("4-no-style-saved", Some("{ \"new_project\": \"nes\" }"), (1440.0, 920.0), 0, 0),
    ("5-first-start-1208x720", None, (1208.0, 720.0), 0, 0),
    // d-2026-12-10-62 (3): the tallest screen in the smallest window; the body scrolls, the buttons stay.
    ("6-extra-chip-1208x720", Some("{ \"new_project\": \"nes_extra\", \"new_project_style\": \"adventure\" }"), (1208.0, 720.0), 0, 0),
    // The two longest style lines (d-2026-12-10-62: on one line at 100 % and 150 %).
    ("7-spooky", Some("{ \"new_project\": \"nes\", \"new_project_style\": \"spooky\" }"), (1440.0, 920.0), 0, 0),
    ("8-dance", Some("{ \"new_project\": \"nes\", \"new_project_style\": \"dance\" }"), (1440.0, 920.0), 0, 0),
];

#[test]
fn new_project_stills() {
    let Some(out) = std::env::var_os("NP1_SHOTS") else { return };
    let out = std::path::PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    let tag = std::env::var("NP1_TAG").unwrap_or_else(|_| "after".into());
    for (name, settings, (w, h), tabs, rights) in SCENES {
        for scale in [1.0f32, 1.5] {
            let dir = std::env::temp_dir().join(format!("cartwave-np1-shots-{}-{name}-{}", std::process::id(), (scale * 100.0) as u32));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            if let Some(t) = settings {
                std::fs::write(dir.join("settings.json"), t).unwrap();
            }
            std::env::set_var("CARTWAVE_DATA_DIR", &dir);
            let cx = ui::headless::app();
            let mut cx = BackendContext::new(cx);
            cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(w as u32, h as u32), 1.0);
            cx.set_scale_factor(scale as f64);
            cx.set_window_size(Entity::root(), w * scale, h * scale);
            let mut ev = EventManager::new();
            let mut frame = |cx: &mut BackendContext| {
                for _ in 0..3 {
                    ev.flush_events(cx.context(), |_| {});
                    cx.process_style_updates();
                    cx.process_visual_updates();
                }
            };
            cx.context().with_current(Entity::root(), |c| c.emit(AppEvent::Tick));
            frame(&mut cx);
            let open = if settings.is_none() { AppEvent::FirstStart } else { AppEvent::Run(Action::New) };
            cx.context().with_current(Entity::root(), |c| c.emit(open));
            frame(&mut cx);
            for code in std::iter::repeat_n(Code::Tab, tabs).chain(std::iter::repeat_n(Code::ArrowRight, rights)) {
                for e in [WindowEvent::KeyDown(code, None), WindowEvent::KeyUp(code, None)] {
                    cx.emit_window_event(Entity::root(), e);
                    frame(&mut cx);
                }
            }
            cx.context().with_current(Entity::root(), |c| c.emit(AppEvent::Tick));
            cx.needs_refresh(Entity::root());
            frame(&mut cx);
            let (pw, ph) = ((w * scale) as i32, (h * scale) as i32);
            let mut a = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
            let mut b = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
            cx.draw(Entity::root(), &mut a, &mut b);
            let png = a.image_snapshot().encode(None, vg::EncodedImageFormat::PNG, None).unwrap();
            std::fs::write(out.join(format!("np1-{tag}-{name}-{}.png", (scale * 100.0) as u32)), png.as_bytes()).unwrap();
        }
    }
}
