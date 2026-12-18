//! MT13: stills of the SCALE chooser with "Find the scale of these notes",
//! drawn by the app without a window, at 100 % and 150 %. Written only when
//! `MT13_SHOTS` names a folder (`MT13_TAG` names the take). Scenes: the
//! chooser open on the demo song's first pulse clip with no scale; after a
//! click on Find (the found key lit, the status line saying it); the same at
//! the 1208 px minimum; and the row greyed on a clip with no notes.

use ui::views::scale_menu::{layout, Item};
use ui::{AppEvent, AppState};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

const H: f32 = 920.0;

struct App {
    cx: BackendContext,
    ev: EventManager,
    scale: f32,
    w: f32,
}

impl App {
    fn new(w: f32, scale: f32) -> App {
        let cx = ui::headless::app();
        let mut cx = BackendContext::new(cx);
        cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(w as u32, H as u32), 1.0);
        cx.set_scale_factor(scale as f64);
        cx.set_window_size(Entity::root(), w * scale, H * scale);
        let mut app = App { cx, ev: EventManager::new(), scale, w };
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

    fn signals(&mut self) -> ui::Signals {
        self.cx.context().data::<AppState>().s
    }

    fn bounds(&mut self, id: &str) -> Option<(f32, f32, f32, f32)> {
        let cx = EventContext::new(self.cx.context());
        let e = cx.resolve_entity_identifier(id)?;
        let b = cx.cache.get_bounds(e);
        Some((b.x, b.y, b.w, b.h))
    }

    /// A left click at (x, y), physical px, then the pointer away so no
    /// hover shows in the still (a press outside would close the chooser;
    /// a move doesn't).
    fn click(&mut self, (x, y): (f32, f32)) {
        for we in [WindowEvent::MouseMove(x, y), WindowEvent::MouseDown(MouseButton::Left), WindowEvent::MouseUp(MouseButton::Left)] {
            self.cx.emit_window_event(Entity::root(), we);
            self.frame();
        }
        self.cx.emit_window_event(Entity::root(), WindowEvent::MouseMove(2.0, 2.0));
        self.frame();
    }

    fn open_field(&mut self) {
        let (x, y, w, h) = self.bounds("piano-scale").expect("the SCALE field");
        self.click((x + w * 0.5, y + h * 0.5));
    }

    fn click_item(&mut self, it: Item) {
        let (mx, my, _, _) = self.bounds("piano-scale-menu").expect("the chooser is open");
        let (_, (x, y, w, h)) = layout().into_iter().find(|(i, _)| *i == it).unwrap();
        let s = self.scale;
        self.click((mx + (x + w * 0.5) * s, my + (y + h * 0.5) * s));
    }

    fn shot(&mut self, out: &std::path::Path, name: &str) {
        self.cx.needs_refresh(Entity::root());
        self.frame();
        let (pw, ph) = ((self.w * self.scale) as i32, (H * self.scale) as i32);
        let mut a = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
        let mut b = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
        self.cx.draw(Entity::root(), &mut a, &mut b);
        let png = a.image_snapshot().encode(None, vg::EncodedImageFormat::PNG, None).unwrap();
        std::fs::write(out.join(format!("{name}-{}.png", (self.scale * 100.0) as u32)), png.as_bytes()).unwrap();
    }
}

fn first_pulse_clip(app: &mut App) -> u32 {
    app.signals()
        .arrangement
        .with_untracked(|a| a.clips.iter().filter(|c| !c.notes.is_empty() && a.lanes.get(c.lane).is_some_and(|l| l.layout_chan().0 == 0)).map(|c| c.id).min())
        .expect("a pulse clip with notes")
}

#[test]
fn find_scale_stills() {
    let Some(out) = std::env::var_os("MT13_SHOTS") else { return };
    let out = std::path::PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    let dir = std::env::temp_dir().join(format!("cartwave-mt13-shots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::env::set_var("CARTWAVE_DATA_DIR", &dir);
    let tag = std::env::var("MT13_TAG").unwrap_or_else(|_| "shot".into());
    for scale in [1.0f32, 1.5] {
        for w in [1440.0f32, 1208.0] {
            let wtag = if w == 1440.0 { String::new() } else { format!("-{}", w as u32) };
            let mut app = App::new(w, scale);
            let lead = first_pulse_clip(&mut app);
            app.send(AppEvent::OpenPiano(lead));
            app.open_field();
            app.shot(&out, &format!("{tag}-1-chooser-with-find{wtag}"));
            app.click_item(Item::Find);
            let st = app.signals().status.get_untracked();
            assert!(st.starts_with("Found "), "{st}");
            app.shot(&out, &format!("{tag}-2-found{wtag}"));
        }
        // A clip with no notes: the row greyed.
        let mut app = App::new(1440.0, scale);
        let lead = first_pulse_clip(&mut app);
        app.signals().arrangement.update(|a| a.clip_mut(lead).unwrap().notes.clear());
        app.frame();
        app.send(AppEvent::OpenPiano(lead));
        app.open_field();
        app.shot(&out, &format!("{tag}-3-no-notes-greyed"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
