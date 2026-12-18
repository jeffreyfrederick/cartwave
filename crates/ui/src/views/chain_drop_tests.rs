//! DV1 (the owner's note 5): the device chain's drop marker shows at every
//! place in the chain, the place before the first device too, over the
//! instrument, with contrast; a MIDI effect over Main's chain shows a
//! refusal. Geometry as numbers; the pixels on the real interface (the
//! whole app with no window, in a process of its own, as `chain_fix_tests`),
//! dragged from the browser with the pointer.

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

use super::drop_mark::{self, BAR, EDGE, HALF, REFUSE};
use crate::automation::AutoOwner;
use crate::devices::{AudioEffect, Kind, MidiKind};
use crate::state::Arrangement;
use crate::theme::palette::contrast;
use crate::theme::tokens::*;
use crate::views::chain::{self, ChainView, Row, GAP};
use crate::{AppEvent, Signals};

// ───────────────────────────── geometry ─────────────────────────────

fn row(midi: &[Kind], audio: &[Kind]) -> Row {
    let mut a = Arrangement::new_project();
    let t = AutoOwner::Track(a.lanes[0].id);
    for k in midi.iter().chain(audio) {
        a.add_device(t, *k, None).unwrap();
    }
    Row::of(&a, t).unwrap()
}

const ARP: Kind = Kind::Midi(MidiKind::ChipArp);
const DELAY: Kind = Kind::Audio(AudioEffect::Delay);

#[test]
fn every_place_has_its_own_gap() {
    // No MIDI effect: a MIDI effect lands before the instrument, in the gap
    // left of the row (the panel's gap), not on the instrument's edge.
    let r = row(&[], &[]);
    assert_eq!(drop_mark::mark_x(&r, true, 0, None), -GAP * 0.5);
    // After the instrument: the first audio effect.
    let (ix, iw) = r.inst.unwrap();
    assert_eq!(drop_mark::mark_x(&r, false, 0, None), ix + iw + GAP * 0.5);
    // With a MIDI effect: before it, between it and the instrument.
    let r = row(&[ARP], &[DELAY]);
    let arp = r.midi[0];
    assert_eq!(drop_mark::mark_x(&r, true, 0, None), -GAP * 0.5);
    assert_eq!(drop_mark::mark_x(&r, true, 1, None), arp.x + arp.w + GAP * 0.5);
    assert_eq!(r.inst.unwrap().0 - drop_mark::mark_x(&r, true, 1, None), GAP * 0.5, "centered in the gap before the instrument");
    // Audio: after the instrument, after the last.
    let d = r.audio[0];
    assert_eq!(drop_mark::mark_x(&r, false, 0, None), d.x - GAP * 0.5);
    assert_eq!(drop_mark::mark_x(&r, false, 1, None), d.x + d.w + GAP * 0.5);
}

#[test]
fn the_marker_is_whole_in_the_view() {
    // Not clipping: the gap left of the view shows.
    assert_eq!(drop_mark::view_x(-GAP * 0.5, 0.0, 800.0, false), -GAP * 0.5);
    // Clipping (or scrolled past the start): kept just inside the edge.
    assert_eq!(drop_mark::view_x(-GAP * 0.5, 0.0, 800.0, true), HALF);
    assert_eq!(drop_mark::view_x(-GAP * 0.5, 300.0, 800.0, true), HALF);
    // Past the right edge: kept inside.
    assert_eq!(drop_mark::view_x(2000.0, 0.0, 800.0, true), 800.0 - HALF);
}

// The footprint fits the gap: the bar and both edges, 4 px either side of
// the gap's center, leave the cards 2 px; the bar is on the 4 px grid.
const _: () = assert!(2.0 * HALF < GAP && drop_mark::BAR_W % 4.0 == 0.0);

#[test]
fn the_marker_contrasts_with_what_is_around_it() {
    // The bar against its own edges, the panel's gradient, the cards' faces
    // and title bars (device.rs's panel), the gap between cards.
    for bg in [EDGE, Rgba::hex(0x0A0A0A), Rgba::hex(0x121212), Rgba::hex(0x141414), Rgba::hex(0x1E1E1E), Rgba::hex(0x262626), Rgba::hex(0x2A2A2A)] {
        assert!(contrast(BAR, bg) >= 3.0, "bar vs {bg:?}: {}", contrast(BAR, bg));
    }
    // The dark edges against a light neighbor (a selected card's ring, a
    // knob's brushed face): the bar never touches a light pixel.
    for fg in [Rgba::hex(0xC9C9C9), Rgba::hex(0x9A9A9A)] {
        assert!(contrast(EDGE, fg) >= 3.0, "edge vs {fg:?}");
    }
    // The refusal: its sign on its dark ground, and on the panel.
    for bg in [EDGE, Rgba::hex(0x0A0A0A), Rgba::hex(0x121212)] {
        assert!(contrast(REFUSE, bg) >= 3.0, "sign vs {bg:?}: {}", contrast(REFUSE, bg));
    }
}

// ───────────────────────────── the real interface ─────────────────────────────

const CHILD: &str = "CARTWAVE_TEST_DV1_CHILD";
const W: f32 = 2400.0;
const H: f32 = 1000.0;

fn in_child(test: &str) {
    let dir = std::env::temp_dir().join(format!("cartwave-{}-{}", test.replace("::", "-"), std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env("CARTWAVE_DATA_DIR", &dir)
        .env("CARTWAVE_AUDIO", "0")
        .env_remove("CARTWAVE_NO_AUTO_KEYS")
        .env_remove("CARTWAVE_BROWSER_W")
        .env(CHILD, "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success() && text.contains("1 passed"), "{text}");
    println!("{text}");
}

struct App {
    cx: BackendContext,
    ev: EventManager,
    shot: Option<vg::Surface>,
}

impl App {
    fn open() -> App {
        let mut app = App { cx: BackendContext::new(crate::headless::app()), ev: EventManager::new(), shot: None };
        app.cx.set_scale_factor(1.0);
        app.cx.set_window_size(Entity::root(), W, H);
        app.lay_out();
        app.send(AppEvent::Tick);
        app
    }

    fn lay_out(&mut self) {
        for _ in 0..3 {
            self.cx.process_style_updates();
            self.cx.process_visual_updates();
            self.ev.flush_events(self.cx.context(), |_| {});
        }
        let mut a = vg::surfaces::raster_n32_premul((W as i32, H as i32)).unwrap();
        let mut b = vg::surfaces::raster_n32_premul((W as i32, H as i32)).unwrap();
        self.cx.context().needs_redraw(Entity::root());
        self.cx.draw(Entity::root(), &mut a, &mut b);
        self.shot = Some(a);
    }

    fn send(&mut self, e: AppEvent) {
        self.cx.with_current(Entity::root(), |cx| cx.emit(e));
        self.ev.flush_events(self.cx.context(), |_| {});
        self.lay_out();
        self.cx.with_current(Entity::root(), |cx| cx.emit(AppEvent::Tick));
        self.ev.flush_events(self.cx.context(), |_| {});
        self.lay_out();
    }

    fn window(&mut self, we: WindowEvent) {
        self.cx.emit_window_event(Entity::root(), we);
        self.ev.flush_events(self.cx.context(), |_| {});
        self.lay_out();
    }

    fn click(&mut self, x: f32, y: f32) {
        self.window(WindowEvent::MouseMove(x, y));
        self.window(WindowEvent::MouseDown(MouseButton::Left));
        self.window(WindowEvent::MouseUp(MouseButton::Left));
    }

    /// Presses at `from` and moves to `to`, held.
    fn hold_drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.window(WindowEvent::MouseMove(from.0, from.1));
        self.window(WindowEvent::MouseDown(MouseButton::Left));
        for k in 1..=8 {
            let t = k as f32 / 8.0;
            self.window(WindowEvent::MouseMove(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t));
        }
    }

    fn release(&mut self) {
        self.window(WindowEvent::MouseUp(MouseButton::Left));
    }

    /// The pixel at window (`x`, `y`) as last drawn.
    fn px(&mut self, x: f32, y: f32) -> Rgba {
        let pm = self.shot.as_mut().unwrap().peek_pixels().unwrap();
        let c = pm.get_color((x as i32, y as i32));
        Rgba::new(c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0, 1.0)
    }

    fn signals(&mut self) -> Signals {
        self.cx.context().data::<crate::AppState>().s
    }

    fn bounds<V: View>(&mut self) -> BoundingBox {
        let c = self.cx.context();
        let all: Vec<Entity> = (&c.tree).into_iter().collect();
        let e = {
            let ecx = EventContext::new(c);
            all.into_iter().find(|e| ecx.get_view_with::<V>(*e).is_some())
        }
        .expect("the view is built");
        self.cx.cache().get_bounds(e)
    }

    fn browser_section(&mut self, label: &str) {
        let b = self.bounds::<crate::views::browser::LibraryView>();
        let entries = ["Sounds", "Drums", "Instruments", "Audio Effects", "MIDI Effects"];
        let k = entries.iter().position(|e| *e == label).unwrap() as f32;
        self.click(b.x + 40.0, b.y + 28.0 + 24.0 + 28.0 + 24.0 * k + 12.0);
    }

    fn browser_row(&mut self, i: usize) -> (f32, f32) {
        let b = self.bounds::<crate::views::browser::LibraryView>();
        (b.x + 150.0 + 60.0, b.y + 28.0 + 24.0 * i as f32 + 12.0)
    }

    fn devices(&mut self) -> (usize, usize) {
        let s = self.signals();
        s.arrangement.with_untracked(|a| (a.lanes[0].devices.midi.len(), a.main_devices.len()))
    }
}

fn near(a: Rgba, b: Rgba) -> bool {
    let d = |x: f32, y: f32| (x - y).abs() <= 3.0 / 255.0;
    d(a.r, b.r) && d(a.g, b.g) && d(a.b, b.b)
}

#[test]
fn the_marker_shows_at_every_place() {
    in_child("views::chain::drop_tests::marker_in_its_own_process");
}

#[test]
fn marker_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let mut app = App::open();
    app.send(AppEvent::SelectTrack(0, crate::edit::TrackPick::Only));
    let ch = app.bounds::<ChainView>();
    let inst = app.bounds::<crate::views::device::DeviceView>();
    assert_eq!(inst.x, ch.x, "setup: no effects, the instrument first");
    let mid = ch.y + DEVICE_H * 0.5;

    // 1. A MIDI effect over the instrument (the owner's note 5): the bar in
    // the gap before the instrument, with its dark edges, over the panel.
    app.browser_section("MIDI Effects");
    let arp = app.browser_row(0);
    app.hold_drag(arp, (inst.x + 40.0, mid));
    let xc = ch.x - GAP * 0.5;
    assert!(near(app.px(xc - 1.0, mid), BAR) && near(app.px(xc, mid), BAR), "the bar before the instrument: {:?}", app.px(xc, mid));
    assert!(near(app.px(xc - 3.0, mid), EDGE) && near(app.px(xc + 2.5, mid), EDGE), "its dark edges");
    // Its caps, top and bottom, as wide as the gap.
    assert!(near(app.px(xc - 5.0, ch.y + 1.0), BAR) && near(app.px(xc + 4.0, ch.y + DEVICE_H - 2.0), BAR), "its caps");
    app.release();
    assert_eq!(app.devices().0, 1, "the drop landed: the MIDI effect before the instrument");

    // 2. A second MIDI effect: before the first, and between it and the
    // instrument.
    let ch = app.bounds::<ChainView>();
    let inst = app.bounds::<crate::views::device::DeviceView>();
    app.browser_section("MIDI Effects");
    let arp = app.browser_row(0);
    app.hold_drag(arp, (ch.x + 8.0, mid));
    let xc = ch.x - GAP * 0.5;
    assert!(near(app.px(xc, mid), BAR), "before the first MIDI effect: {:?}", app.px(xc, mid));
    app.window(WindowEvent::MouseMove(inst.x + 8.0, mid));
    let xc = inst.x - GAP * 0.5;
    assert!(near(app.px(xc, mid), BAR), "between the MIDI effect and the instrument: {:?}", app.px(xc, mid));
    app.release();

    // 2b. The overlay's box takes in the gap left of the chain, so a repaint
    // of the chain covers the marker before the first device (review D1).
    let ov = app.bounds::<drop_mark::DropMark>();
    let ch = app.bounds::<ChainView>();
    assert!(ov.x <= ch.x - GAP && ov.x + ov.w >= ch.x + ch.w, "overlay {ov:?} vs chain {ch:?}");
    // A card dragged by its title bar (two MIDI effects now): the second to
    // the front, and back between the two.
    let s = app.signals();
    let row = s.arrangement.with_untracked(|a| Row::of(a, AutoOwner::Track(a.lanes[0].id)).unwrap());
    assert_eq!(row.midi.len(), 2, "setup: two MIDI effects");
    let (c0, c1) = (row.midi[0], row.midi[1]);
    let title = (ch.x + c1.x + 100.0, ch.y + 20.0);
    app.window(WindowEvent::MouseMove(title.0, title.1));
    app.window(WindowEvent::MouseDown(MouseButton::Left));
    for k in 1..=8 {
        let t = k as f32 / 8.0;
        app.window(WindowEvent::MouseMove(title.0 + (ch.x + 8.0 - title.0) * t, title.1));
    }
    let xc = ch.x - GAP * 0.5;
    assert!(near(app.px(xc, mid), BAR), "a title-bar move to the front: {:?}", app.px(xc, mid));
    app.release();
    let moved = s.arrangement.with_untracked(|a| a.lanes[0].devices.midi.iter().map(|d| d.id).collect::<Vec<_>>());
    assert_eq!(moved, vec![c1.id, c0.id], "the move landed at the front");

    // 3. An audio effect: after the instrument, and after the last.
    app.browser_section("Audio Effects");
    let delay = app.browser_row(2);
    let inst = app.bounds::<crate::views::device::DeviceView>();
    app.hold_drag(delay, (inst.x + inst.w - 8.0, mid));
    let xc = inst.x + inst.w + GAP * 0.5;
    assert!(near(app.px(xc, mid), BAR), "after the instrument: {:?}", app.px(xc, mid));
    app.release();

    // 4. Main's chain: a MIDI effect is refused where it hovers (no bar,
    // the sign in the record red), and the drop adds nothing.
    let s = app.signals();
    chain::show_main(&s);
    app.send(AppEvent::Tick);
    let ch = app.bounds::<ChainView>();
    app.browser_section("MIDI Effects");
    let arp = app.browser_row(0);
    let at = (ch.x + 120.0, ch.y + DEVICE_H * 0.5);
    app.hold_drag(arp, at);
    let r = drop_mark::SIGN_R - 1.5;
    assert!(near(app.px(at.0, at.1 - r), REFUSE), "the refusal's sign at the pointer: {:?}", app.px(at.0, at.1 - r));
    app.release();
    assert_eq!(app.devices().1, 0, "nothing on Main");
}
