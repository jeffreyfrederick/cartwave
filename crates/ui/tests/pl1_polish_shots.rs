//! PL1 (Run 21 polish): stills of the piano roll header and the new-project
//! screen, drawn by the app without a window, at 100 % and 150 %. Written
//! only when `PL1_SHOTS` names a folder; the file builds on main too, so the
//! same code takes the before and the after (`PL1_TAG`). Scenes:
//! 1. the drum part at the smallest window (1208 px), the pointer on its
//!    bottom row (the read-out names the drum and its noise period);
//! 2. the same with the Period control off (the demo's is set);
//! 3. the lead at 1208 px, the pointer on a row;
//! 4. the lead at 1440 px, the pointer away (the key hint);
//! 5. the new-project screen at 1208 × 720.

use ui::{AppEvent, AppState};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

struct App {
    cx: BackendContext,
    ev: EventManager,
    scale: f32,
    w: f32,
    h: f32,
}

impl App {
    fn sized(w: f32, h: f32, scale: f32) -> App {
        let cx = ui::headless::app();
        let mut cx = BackendContext::new(cx);
        cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(w as u32, h as u32), 1.0);
        cx.set_scale_factor(scale as f64);
        cx.set_window_size(Entity::root(), w * scale, h * scale);
        let mut app = App { cx, ev: EventManager::new(), scale, w, h };
        app.send(AppEvent::Tick);
        app.frame();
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
        self.cx.context().with_current(Entity::root(), |c| c.emit(e));
        self.frame();
    }

    fn clip_on(&mut self, chan: usize) -> u32 {
        self.cx
            .context()
            .data::<AppState>()
            .s
            .arrangement
            .with_untracked(|a| a.clips.iter().filter(|c| !c.notes.is_empty() && a.lanes.get(c.lane).is_some_and(|l| l.layout_chan().0 == chan)).map(|c| c.id).min())
            .unwrap_or_else(|| panic!("a clip with notes on channel {chan}"))
    }

    fn bounds(&mut self, id: &str) -> BoundingBox {
        let cx = EventContext::new(self.cx.context());
        let e = cx.resolve_entity_identifier(id).unwrap_or_else(|| panic!("no view {id}"));
        cx.cache.get_bounds(e)
    }

    /// The pointer to (x, y) in logical px, as the window sends it.
    fn point(&mut self, x: f32, y: f32) {
        self.cx.emit_window_event(Entity::root(), WindowEvent::MouseMove(x * self.scale, y * self.scale));
        self.frame();
    }

    fn hover(&mut self) -> String {
        self.cx.context().data::<AppState>().s.piano.with_untracked(|p| p.hover.clone())
    }

    /// The pointer on the lowest row of the roll that has a read-out.
    fn point_low_row(&mut self) {
        let r = self.bounds("piano-roll");
        let (x, y) = (r.x / self.scale + 64.0 + 40.0, (r.y + r.h) / self.scale - 30.0);
        for dy in (0..400).step_by(4) {
            self.point(x, y - dy as f32);
            if !self.hover().is_empty() {
                return;
            }
        }
        panic!("no row read-out under the pointer");
    }

    fn shot(&mut self, out: &std::path::Path, name: &str) {
        self.cx.needs_refresh(Entity::root());
        self.frame();
        let (pw, ph) = ((self.w * self.scale) as i32, (self.h * self.scale) as i32);
        let mut a = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
        let mut b = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
        self.cx.draw(Entity::root(), &mut a, &mut b);
        let img = a.image_snapshot();
        let png = img.encode(None, vg::EncodedImageFormat::PNG, None).unwrap();
        std::fs::write(out.join(format!("{name}-{}.png", (self.scale * 100.0) as u32)), png.as_bytes()).unwrap();
        println!("{name}-{}: hover {:?}", (self.scale * 100.0) as u32, self.hover());
    }
}

#[test]
fn polish_stills() {
    let Some(out) = std::env::var_os("PL1_SHOTS") else { return };
    let out = std::path::PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    let dir = std::env::temp_dir().join(format!("cartwave-pl1-shots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::env::set_var("CARTWAVE_DATA_DIR", &dir);
    let tag = std::env::var("PL1_TAG").unwrap_or_else(|_| "shot".into());
    for scale in [1.0f32, 1.5] {
        let mut app = App::sized(1208.0, 920.0, scale);
        let drums = app.clip_on(3);
        app.send(AppEvent::OpenPiano(drums));
        app.point_low_row();
        app.shot(&out, &format!("{tag}-1-drums-1208"));
        app.cx.context().data::<AppState>().s.dials.update(|d| d[1] = -1.0);
        app.point(2.0, 2.0);
        app.point_low_row();
        app.shot(&out, &format!("{tag}-2-drums-period-off-1208"));
        let lead = app.clip_on(0);
        app.send(AppEvent::OpenPiano(lead));
        app.point(2.0, 2.0);
        app.point_low_row();
        app.shot(&out, &format!("{tag}-3-lead-1208"));

        let mut wide = App::sized(1440.0, 920.0, scale);
        let lead = wide.clip_on(0);
        wide.send(AppEvent::OpenPiano(lead));
        wide.point(2.0, 2.0);
        wide.shot(&out, &format!("{tag}-4-lead-hint-1440"));

        let mut np = App::sized(1208.0, 720.0, scale);
        np.send(AppEvent::FirstStart);
        np.send(AppEvent::Tick);
        np.shot(&out, &format!("{tag}-5-new-project-1208x720"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
