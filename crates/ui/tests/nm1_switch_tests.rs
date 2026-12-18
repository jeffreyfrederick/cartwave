//! NM1, gap N1 (the owner's decision d-2026-12-13-9): the marks follow the
//! STUDIO | NES switch at once, both ways, with nothing else redrawing the
//! views (no wheel notch). The whole app laid out without a window; each
//! frame after the first is drawn the way the window draws it, only what
//! asked to be redrawn (no forced refresh), so a view that missed the switch
//! keeps its old pixels.
//!   cargo test -p ui --test nm1_switch_tests

use std::sync::Once;

use ui::parts::Side;
use ui::state::{Arrangement, Target, TICKS_PER_BAR};
use ui::{AppEvent, AppState, Signals};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

const W: f32 = 1600.0;
const H: f32 = 900.0;

struct App {
    cx: BackendContext,
    ev: EventManager,
    s: Signals,
    surfaces: [vg::Surface; 2],
}

fn note(id: u32, start: u32, pitch: u8) -> ui::notes::Note {
    ui::notes::Note { id, start, len: 480, pitch, volume: None, fx: Default::default() }
}

impl App {
    /// NES + extra chip, a chord on Pulse 1 at bar 1 (C, E written before G:
    /// the NES plays G), its clip open in the piano roll, on `side`.
    fn chord(side: Side) -> (App, u32) {
        static ENV: Once = Once::new();
        ENV.call_once(|| {
            let dir = std::env::temp_dir().join(format!("cartwave-nm1-switch-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::env::set_var("CARTWAVE_DATA_DIR", &dir);
        });
        let cx = ui::headless::app();
        let s = cx.data::<AppState>().s;
        let mut cx = BackendContext::new(cx);
        cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(W as u32, H as u32), 1.0);
        cx.set_window_size(Entity::root(), W, H);
        let surface = || vg::surfaces::raster_n32_premul((W as i32, H as i32)).unwrap();
        let mut app = App { cx, ev: EventManager::new(), s, surfaces: [surface(), surface()] };
        app.send(AppEvent::SetProfile(Target::FamicomVrc6));
        let mut clip = 0;
        app.s.arrangement.update(|a| {
            *a = Arrangement::empty();
            clip = a.add_clip(0, 0, TICKS_PER_BAR);
            let c = a.clip_mut(clip).unwrap();
            c.notes = vec![note(1, 0, 60), note(2, 0, 64), note(3, 0, 67)];
            c.next_note_id = 4;
        });
        app.send(AppEvent::Commit);
        app.send(AppEvent::SetSide(side));
        app.send(AppEvent::OpenPiano(clip));
        app.send(AppEvent::Tick);
        app.refresh();
        (app, clip)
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

    /// Draws everything (the first frame).
    fn refresh(&mut self) -> Vec<u8> {
        self.cx.needs_refresh(Entity::root());
        self.paint()
    }

    /// Draws what asked to be redrawn, as the window does; the pixels (RGBA).
    fn paint(&mut self) -> Vec<u8> {
        self.frame();
        let [a, b] = &mut self.surfaces;
        self.cx.draw(Entity::root(), a, b);
        let info = vg::ImageInfo::new((W as i32, H as i32), vg::ColorType::RGBA8888, vg::AlphaType::Premul, None);
        let mut px = vec![0u8; (W * H * 4.0) as usize];
        assert!(a.canvas().read_pixels(&info, &mut px, (W * 4.0) as usize, (0, 0)));
        px
    }

    /// Flips the side the way the switch does, then one frame (the app's
    /// tick), and draws.
    fn switch(&mut self, side: Side) -> Vec<u8> {
        self.send(AppEvent::SetSide(side));
        self.send(AppEvent::Tick);
        self.paint()
    }

    fn bounds(&mut self, id: &str) -> (f32, f32, f32, f32) {
        let cx = self.cx.context();
        let e = EventContext::new(cx).resolve_entity_identifier(id).unwrap_or_else(|| panic!("{id} is shown"));
        let b = self.cx.cache().get_bounds(e);
        (b.x, b.y, b.x + b.w, b.y + b.h)
    }
}

/// Amber (`#F0A23A`, small tolerance) pixels in the rect (x0, y0, x1, y1).
fn amber_in(px: &[u8], (x0, y0, x1, y1): (f32, f32, f32, f32)) -> usize {
    let mut n = 0;
    for y in y0.max(0.0) as usize..(y1.min(H)) as usize {
        for x in x0.max(0.0) as usize..(x1.min(W)) as usize {
            let p = &px[(y * W as usize + x) * 4..][..3];
            if p[0].abs_diff(0xF0) <= 8 && p[1].abs_diff(0xA2) <= 8 && p[2].abs_diff(0x3A) <= 8 {
                n += 1;
            }
        }
    }
    n
}

/// Opened on STUDIO (no marks), then NES: the piano roll's marks, the clip's
/// "!" and the part's ⚠ are drawn on the first frame after the switch; back
/// on STUDIO, all of them are gone on the first frame.
#[test]
fn the_marks_follow_the_switch_at_once_both_ways() {
    let (mut app, clip) = App::chord(Side::Studio);
    let roll = app.bounds("piano-roll");
    let lanes = app.bounds("arrangement");
    let part = app.bounds("track-row-0");
    let px = app.refresh();
    assert_eq!(amber_in(&px, roll), 0, "STUDIO: no marks in the piano roll");
    assert_eq!(amber_in(&px, lanes), 0, "STUDIO: no clip mark");
    assert_eq!(amber_in(&px, part), 0, "STUDIO: no ⚠ after the part's name");

    let px = app.switch(Side::Nes);
    assert_eq!(app.s.nes.with_untracked(|m| m.marked(clip).to_vec()), vec![1, 2], "the C and E are marked (the NES plays the G)");
    let (r, l, p) = (amber_in(&px, roll), amber_in(&px, lanes), amber_in(&px, part));
    println!("NES after the switch: piano roll {r}, lanes {l}, part {p} amber px");
    assert!(r > 40, "NES: the piano roll's marks are drawn at once ({r} amber px)");
    assert!(l > 10, "NES: the clip's mark is drawn at once ({l} amber px)");
    assert!(p > 10, "NES: the part's ⚠ is drawn at once ({p} amber px)");

    let px = app.switch(Side::Studio);
    let (r, l, p) = (amber_in(&px, roll), amber_in(&px, lanes), amber_in(&px, part));
    println!("STUDIO after the switch back: piano roll {r}, lanes {l}, part {p} amber px");
    assert_eq!((r, l, p), (0, 0, 0), "STUDIO again: every mark is gone at once");
}
