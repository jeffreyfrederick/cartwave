//! RC5: the top bar keeps its width with Record enabled, F9 is in the
//! sheet's Transport group, and (with `RC5_SHOTS=<folder>`) stills of an
//! armed track, the Record key lit and a take growing under the playhead.
//! Stand-in input only: synthetic key events in-process; no MIDI port, no
//! audio device, no window.

use ui::views::topbar::TopKey;
use ui::{AppEvent, AppState, Signals};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

const W: f32 = 1440.0;
const H: f32 = 920.0;

#[test]
fn the_top_bar_keeps_its_minimum_width_and_record_is_enabled() {
    assert_eq!(ui::MIN_WINDOW_SIZE.0, 1248);
    assert!(ui::MIN_WINDOW_SIZE.0 <= 1280);
    assert_eq!(ui::theme::tokens::DISPLAY_W, 624.0);
    assert!(!TopKey::Record.disabled(), "Record is usable (it was greyed before RC5)");
}

#[test]
fn the_sheet_lists_record_on_f9() {
    let sheet = ui::shortcuts::sheet(false);
    let (_, rows) = sheet.iter().find(|(g, _)| *g == "Transport").expect("the Transport group");
    assert!(rows.iter().any(|(n, k)| *n == "Record" && k.as_str() == "F9"), "{rows:?}");
    assert!(rows.iter().any(|(n, k)| *n == "Record when Play is pressed" && k.as_str() == "Shift+F9"), "{rows:?}");
}

struct App {
    cx: BackendContext,
    ev: EventManager,
    s: Signals,
    scale: f32,
}

impl App {
    fn new(scale: f32) -> App {
        let cx = ui::headless::app();
        let s = cx.data::<AppState>().s;
        let mut cx = BackendContext::new(cx);
        cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(W as u32, H as u32), 1.0);
        cx.set_scale_factor(scale as f64);
        cx.set_window_size(Entity::root(), W * scale, H * scale);
        let mut app = App { cx, ev: EventManager::new(), s, scale };
        app.send(AppEvent::Tick);
        app
    }

    fn frame(&mut self) {
        for _ in 0..3 {
            self.ev.flush_events(self.cx.context(), |_| {});
            self.cx.process_style_updates();
            self.cx.process_visual_updates();
        }
    }

    fn send(&mut self, e: AppEvent) {
        self.cx.context().with_current(Entity::root(), |cx| cx.emit(e));
        self.frame();
    }

    fn key(&mut self, we: WindowEvent) {
        self.cx.emit_window_event(Entity::root(), we);
        self.frame();
    }

    fn png(&mut self) -> Vec<u8> {
        self.cx.needs_refresh(Entity::root());
        self.frame();
        let (pw, ph) = ((W * self.scale) as i32, (H * self.scale) as i32);
        let mut a = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
        let mut b = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
        self.cx.draw(Entity::root(), &mut a, &mut b);
        a.image_snapshot().encode(None, vg::EncodedImageFormat::PNG, None).unwrap().as_bytes().to_vec()
    }
}

fn letter(c: char) -> Key {
    Key::Character(c.to_string())
}

#[test]
fn stills() {
    let Some(out) = std::env::var_os("RC5_SHOTS") else { return };
    let dir = std::env::temp_dir().join(format!("cartwave-rc5-rec-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("CARTWAVE_DATA_DIR", &dir);
    let out = std::path::PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    for scale in [1.0f32, 1.5] {
        let pct = (scale * 100.0) as u32;
        let mut app = App::new(scale);
        app.send(AppEvent::ToggleArm(1));
        std::fs::write(out.join(format!("armed-{pct}.png")), app.png()).unwrap();
        app.send(AppEvent::ShowMixer(true));
        std::fs::write(out.join(format!("mixer-armed-{pct}.png")), app.png()).unwrap();
        app.send(AppEvent::ShowMixer(false));
        // Recording: the take grows under the playhead with its notes.
        app.send(AppEvent::Run(ui::shortcuts::Action::ComputerKeyboard));
        app.s.transport.update(|t| t.playhead_ticks = 0.0);
        app.send(AppEvent::Record(false));
        let q = ui::state::PPQ as f64;
        for (k, c) in ['a', 'd', 'g', 'j'].into_iter().enumerate() {
            let code = match c { 'a' => Code::KeyA, 'd' => Code::KeyD, 'g' => Code::KeyG, _ => Code::KeyJ };
            app.s.transport.update(|t| t.playhead_ticks = k as f64 * 2.0 * q);
            app.key(WindowEvent::KeyDown(code, Some(letter(c))));
            app.s.transport.update(|t| t.playhead_ticks = (k as f64 * 2.0 + 1.0) * q);
            app.key(WindowEvent::KeyUp(code, Some(letter(c))));
        }
        app.s.transport.update(|t| t.playhead_ticks = 9.0 * q);
        app.send(AppEvent::Tick);
        std::fs::write(out.join(format!("recording-{pct}.png")), app.png()).unwrap();
        app.send(AppEvent::Stop);
        std::fs::write(out.join(format!("take-{pct}.png")), app.png()).unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}
