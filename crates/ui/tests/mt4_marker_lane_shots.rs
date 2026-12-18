//! MT4: the arrangement with the time signature marker lane, at 100 % and
//! 150 % (1440 px wide), drawn by the app without a window: the demo song
//! with no change (no lane), with several changes including a short bar,
//! and with a marker being dragged (pressed and moved, not yet released).
//!
//! `the_lane_draws_at_100_and_150` always runs (d-2026-12-10-61: a visual
//! test with the lane showing): the band, a marker's chip, the short bar's
//! hatch and the METER label beside the lane are where they belong. The
//! stills are written only when `MT4_SHOTS` names a folder; the file builds
//! on main too, so `MT4_SCENES=plain` takes the no-change still before and
//! after with the same code.

use ui::state::meter::Change;
use ui::state::{Sig, TICKS_PER_BAR};
use ui::{AppEvent, AppState};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

const W: f32 = 1440.0;
const H: f32 = 920.0;
/// The top bar, the ruler, the lane and the first tracks.
const CROP_H: f32 = 520.0;
const BAR: u32 = TICKS_PER_BAR;
const BEAT: u32 = BAR / 4;

fn sig(n: u8, d: u8) -> Sig {
    Sig::new(n, d).unwrap()
}

/// A drawn still: its pixels (premultiplied, RGBA order as read), size, and
/// the lane's and its header cell's bounds (physical px; none on main).
struct Still {
    img: vg::Image,
    /// The still, cropped to `CROP_H`, as PNG.
    png: Vec<u8>,
    lane: Option<BoundingBox>,
    head: Option<BoundingBox>,
    /// The change at beat 3 of bar 6 (the one that cuts bar 6 short), and the
    /// short bar's span, in physical x.
    marker_x: f32,
    short_x: (f32, f32),
}

fn render(scene: &str, scale: f32) -> Still {
    let dir = std::env::temp_dir().join(format!("cartwave-mt4-shots-{}-{scene}-{}", std::process::id(), (scale * 100.0) as u32));
    let _ = std::fs::remove_dir_all(&dir);
    std::env::set_var("CARTWAVE_DATA_DIR", &dir);
    let cx = ui::headless::app();
    let s = cx.data::<AppState>().s;
    let mut cx = BackendContext::new(cx);
    cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(W as u32, H as u32), 1.0);
    cx.set_scale_factor(scale as f64);
    cx.set_window_size(Entity::root(), W * scale, H * scale);
    let mut ev = EventManager::new();
    let mut frame = |cx: &mut BackendContext| {
        for _ in 0..3 {
            ev.flush_events(cx.context(), |_| {});
            cx.process_style_updates();
            cx.process_visual_updates();
        }
    };
    let short = 2 * BAR + 3 * 3 * BEAT + 2 * BEAT;
    s.arrangement.update(|a| {
        let view = a.view;
        *a = ui::mock::demo_arrangement();
        a.view = view;
        a.selection.clear();
        if scene != "plain" {
            // 3/4 from bar 3, 7/8 from beat 3 of bar 6 (bar 6 is short: 2 of
            // its 3 beats), 4/4 again three bars on.
            a.meter.insert(Change { tick: 2 * BAR, sig: sig(3, 4) });
            a.meter.insert(Change { tick: short, sig: sig(7, 8) });
            a.meter.insert(Change { tick: short + 3 * 7 * (BEAT / 2), sig: sig(4, 4) });
        }
    });
    cx.context().with_current(Entity::root(), |c| c.emit(AppEvent::Commit));
    cx.context().with_current(Entity::root(), |c| c.emit(AppEvent::Tick));
    frame(&mut cx);
    let find = |cx: &mut BackendContext, id: &str| {
        let e = EventContext::new(cx.context()).resolve_entity_identifier(id);
        e.map(|e| cx.cache().get_bounds(e))
    };
    let lane = find(&mut cx, "meter-lane");
    let x_of = |t: u32| s.arrangement.with_untracked(|a| a.view.tick_to_x(t as f64)) as f32;
    let left = lane.map_or(0.0, |b| b.x);
    let marker_x = left + x_of(short) * scale;
    let short_x = (left + x_of(2 * BAR + 3 * 3 * BEAT) * scale, marker_x);
    if scene == "drag" {
        // Press the 7/8 marker's chip and move right by a bar and a half;
        // the still is taken before the release.
        let b = lane.expect("the lane");
        let ppt = s.arrangement.with_untracked(|a| a.view.px_per_tick) as f32;
        let (x, y) = (marker_x + 10.0 * scale, b.y + b.h * 0.5);
        let dx = 1.5 * BAR as f32 * ppt * scale;
        cx.emit_window_event(Entity::root(), WindowEvent::MouseMove(x, y));
        frame(&mut cx);
        cx.emit_window_event(Entity::root(), WindowEvent::MouseDown(MouseButton::Left));
        frame(&mut cx);
        for k in 1..=4 {
            cx.emit_window_event(Entity::root(), WindowEvent::MouseMove(x + dx * k as f32 / 4.0, y));
            frame(&mut cx);
        }
    }
    cx.needs_refresh(Entity::root());
    frame(&mut cx);
    let (pw, ph) = ((W * scale) as i32, (H * scale) as i32);
    let mut a = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
    let mut b = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
    cx.draw(Entity::root(), &mut a, &mut b);
    let img = a.image_snapshot();
    let crop = a.image_snapshot_with_bounds(vg::IRect::from_wh(pw, (CROP_H * scale) as i32)).unwrap();
    let png = crop.encode(None, vg::EncodedImageFormat::PNG, None).unwrap().as_bytes().to_vec();
    let head = find(&mut cx, "meter-lane-head");
    let lane = find(&mut cx, "meter-lane");
    Still { img, png, lane, head, marker_x, short_x }
}

/// The pixel at physical (x, y), as RGB.
fn px(img: &vg::Image, x: f32, y: f32) -> (u8, u8, u8) {
    let info = vg::ImageInfo::new((1, 1), vg::ColorType::RGBA8888, vg::AlphaType::Premul, None);
    let mut buf = [0u8; 4];
    assert!(img.read_pixels(&info, &mut buf, 4, (x as i32, y as i32), vg::image::CachingHint::Allow));
    (buf[0], buf[1], buf[2])
}

#[test]
fn the_lane_draws_at_100_and_150() {
    const BAND: (u8, u8, u8) = (0x0D, 0x0D, 0x0D);
    for scale in [1.0f32, 1.5] {
        let st = render("changes", scale);
        let lane = st.lane.expect("the lane");
        let head = st.head.expect("its header cell");
        assert_eq!(lane.h, 16.0 * scale, "{scale}: the lane shows, 16 px");
        assert_eq!((head.y, head.h), (lane.y, lane.h), "{scale}: the METER cell lines up with the lane");
        // The band, away from any marker (the middle of a whole 3/4 bar).
        let mid = lane.y + lane.h * 0.5;
        let calm = st.short_x.0 - 30.0 * scale;
        assert_eq!(px(&st.img, calm, lane.y + 1.0 * scale), BAND, "{scale}: the band at its top");
        // The marker's 2 px line and its chip (light text on #2C2C2C).
        let line = px(&st.img, st.marker_x + 0.5 * scale, lane.y + 1.0 * scale);
        assert!(line.0 > 0xB0, "{scale}: the marker line {line:?}");
        let chip = px(&st.img, st.marker_x + 5.0 * scale, mid);
        assert_eq!(chip, (0x2C, 0x2C, 0x2C), "{scale}: the chip's padding");
        // The hatch: stripes and gaps both across the short bar.
        let row: Vec<_> = (st.short_x.0 as i32 + 2..st.short_x.1 as i32 - 2).map(|x| px(&st.img, x as f32, mid)).collect();
        assert!(row.contains(&BAND) && row.iter().any(|p| p.0 > 0x28), "{scale}: the hatch {row:?}");
        // METER in the header cell: ink on the band, from the label's inset on.
        let label: Vec<_> = (0..(40.0 * scale) as i32).map(|dx| px(&st.img, head.x + 16.0 * scale + dx as f32, mid)).collect();
        assert!(label.iter().any(|p| p.0 > 0x40), "{scale}: the METER label {label:?}");
        assert_eq!(px(&st.img, head.x + head.w - 4.0 * scale, mid), BAND, "{scale}: the cell's band");
    }
}

#[test]
fn marker_lane_stills() {
    let Some(out) = std::env::var_os("MT4_SHOTS") else { return };
    let out = std::path::PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    let tag = std::env::var("MT4_TAG").unwrap_or_else(|_| "after".into());
    let scenes = std::env::var("MT4_SCENES").unwrap_or_else(|_| "plain,changes,drag".into());
    for scene in scenes.split(',') {
        for scale in [1.0f32, 1.5] {
            let st = render(scene, scale);
            std::fs::write(out.join(format!("arrangement-{scene}-{tag}-{}.png", (scale * 100.0) as u32)), &st.png).unwrap();
        }
    }
}
