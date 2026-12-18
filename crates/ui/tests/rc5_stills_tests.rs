//! RC5: before / after stills of the scenes Arm changes (the track headers,
//! the mixer strips, the top bar, the shortcut sheet), drawn by the app
//! headless. Only with `RC5_SHOTS=<folder>`; uses nothing RC5 added, so the
//! same file draws the base's "before".

use ui::views::modal::Modal;
use ui::{AppEvent, AppState};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

const W: f32 = 1440.0;
const H: f32 = 920.0;

struct App {
    cx: BackendContext,
    ev: EventManager,
    scale: f32,
}

impl App {
    fn new(scale: f32) -> App {
        let cx = ui::headless::app();
        let _ = cx.data::<AppState>().s;
        let mut cx = BackendContext::new(cx);
        cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(W as u32, H as u32), 1.0);
        cx.set_scale_factor(scale as f64);
        cx.set_window_size(Entity::root(), W * scale, H * scale);
        let mut app = App { cx, ev: EventManager::new(), scale };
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

    fn png(&mut self) -> Vec<u8> {
        self.cx.needs_refresh(Entity::root());
        self.frame();
        let (pw, ph) = ((W * self.scale) as i32, (H * self.scale) as i32);
        let mut a = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
        let mut b = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
        self.cx.draw(Entity::root(), &mut a, &mut b);
        let img = a.image_snapshot();
        img.encode(None, vg::EncodedImageFormat::PNG, None).unwrap().as_bytes().to_vec()
    }
}

#[test]
fn stills() {
    let Some(out) = std::env::var_os("RC5_SHOTS") else { return };
    let dir = std::env::temp_dir().join(format!("cartwave-rc5-stills-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("CARTWAVE_DATA_DIR", &dir);
    let out = std::path::PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    for scale in [1.0f32, 1.5] {
        let pct = (scale * 100.0) as u32;
        let mut app = App::new(scale);
        std::fs::write(out.join(format!("stopped-{pct}.png")), app.png()).unwrap();
        app.send(AppEvent::ShowMixer(true));
        std::fs::write(out.join(format!("mixer-{pct}.png")), app.png()).unwrap();
        app.send(AppEvent::ShowMixer(false));
        app.send(AppEvent::OpenModal(Modal::Shortcuts));
        std::fs::write(out.join(format!("shortcuts-{pct}.png")), app.png()).unwrap();
        app.send(AppEvent::CloseModal);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
