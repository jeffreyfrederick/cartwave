//! MT12: stills of track 1's device chain with a Scale, at 100 % and 150 %
//! (1440 × 920), drawn by the app without a window, all in an A Minor song
//! with the Scale's own key E Dorian: (1) Follow on (Root and Scale greyed,
//! the song's); (2) Follow off (its own E Dorian); (3) Follow on with track
//! 1's first clip in its own E Minor and selected (the card shows "E Minor
//! (this clip's)", d-2026-12-10-63). Each scene's saved project
//! text is written beside its stills. Written only when `MT12_SHOTS`
//! names a folder. The file builds on main too (it sets Follow only when
//! the Scale has it), so the same code takes the before and after.

use ui::automation::AutoOwner;
use ui::devices::events::DeviceEvent;
use ui::devices::{Kind, MidiKind};
use ui::views::chain::ChainView;
use ui::{AppEvent, AppState};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

const W: f32 = 1440.0;
const H: f32 = 920.0;
const SCALE: Kind = Kind::Midi(MidiKind::Scale);

#[test]
fn scale_card_stills() {
    let Some(out) = std::env::var_os("MT12_SHOTS") else { return };
    let out = std::path::PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    let tag = std::env::var("MT12_TAG").unwrap_or_else(|_| "shot".into());
    for (scene, scale) in [("1-follow-on", 1.0f32), ("1-follow-on", 1.5), ("2-follow-off", 1.0), ("2-follow-off", 1.5), ("3-clip-own-scale", 1.0), ("3-clip-own-scale", 1.5)] {
        let dir = std::env::temp_dir().join(format!("cartwave-mt12-shots-{}-{scene}-{}", std::process::id(), (scale * 100.0) as u32));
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
        let emit = |cx: &mut BackendContext, e: AppEvent| cx.context().with_current(Entity::root(), |c| c.emit(e));
        emit(&mut cx, AppEvent::Tick);
        frame(&mut cx);
        emit(&mut cx, AppEvent::SelectTrack(0, ui::edit::TrackPick::Only));
        s.arrangement.update(|a| a.scale = Some(ui::scales::Key::new(9, &ui::scales::ALL[ui::scales::MINOR])));
        let owner = AutoOwner::Track(s.arrangement.with_untracked(|a| a.lanes[0].id));
        emit(&mut cx, AppEvent::Device(DeviceEvent::Add { owner, kind: SCALE, at: None }));
        emit(&mut cx, AppEvent::Tick);
        frame(&mut cx);
        let id = s.arrangement.with_untracked(|a| a.lanes[0].devices.midi[0].id);
        // Its own key: E Dorian (so the greyed values visibly differ).
        for (k, v) in [("root", 4.0), ("scale", 2.0)] {
            emit(&mut cx, AppEvent::Device(DeviceEvent::SetParam { owner, id, param: SCALE.param_index(k).unwrap(), value: v }));
        }
        // Follow (absent on main): scene 2 switches it off; the others keep
        // the default a new Scale takes in a song with a scale (on).
        if let (Some(f), "2-follow-off") = (SCALE.param_index("follow"), scene) {
            emit(&mut cx, AppEvent::Device(DeviceEvent::SetParam { owner, id, param: f, value: 0.0 }));
        }
        if scene == "3-clip-own-scale" {
            s.arrangement.update(|a| {
                let id = a.clips.iter().filter(|c| c.lane == 0).min_by_key(|c| (c.start_ticks, c.id)).expect("track 1 has a clip").id;
                a.clip_mut(id).unwrap().scale = Some(ui::scales::Key::new(4, &ui::scales::ALL[ui::scales::MINOR]));
                a.selection = vec![id];
            });
        }
        emit(&mut cx, AppEvent::Tick);
        frame(&mut cx);
        cx.needs_refresh(Entity::root());
        frame(&mut cx);
        // The chain's bounds (physical px).
        let b = {
            let c = cx.context();
            let all: Vec<Entity> = (&c.tree).into_iter().collect();
            let ecx = EventContext::new(c);
            let e = all.into_iter().find(|e| ecx.get_view_with::<ChainView>(*e).is_some()).expect("the device chain is built");
            cx.cache().get_bounds(e)
        };
        let (pw, ph) = ((W * scale) as i32, (H * scale) as i32);
        let mut a = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
        let mut bb = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
        cx.draw(Entity::root(), &mut a, &mut bb);
        // The chain's left part: the Scale card and the instrument after it.
        let crop = vg::IRect::from_xywh(b.x as i32, b.y as i32, ((560.0 * scale) as i32).min(pw - b.x as i32), (b.h as i32).min(ph - b.y as i32));
        let img = a.image_snapshot_with_bounds(crop).unwrap();
        let png = img.encode(None, vg::EncodedImageFormat::PNG, None).unwrap();
        std::fs::write(out.join(format!("{tag}-{scene}-{}.png", (scale * 100.0) as u32)), png.as_bytes()).unwrap();
        // The scene's saved text (Follow on: "follow" and format 15; Follow
        // off: as on main).
        if scale == 1.0 {
            let text = s.arrangement.with_untracked(|a| {
                let p = ui::file::Project { arrangement: a.clone(), ..base_project() };
                ui::file::to_string(&p)
            });
            std::fs::write(out.join(format!("{tag}-{scene}.cartwave.txt")), text).unwrap();
        }
        let dev = s.arrangement.with_untracked(|a| a.lanes[0].devices.midi[0]);
        println!("{scene} at {scale}: device params {:?} (count {})", &dev.values[..SCALE.params().len()], SCALE.params().len());
        println!("{scene} at {}: chain at ({:.0}, {:.0}) {:.0} x {:.0} px (logical: divide by the scale)", scale, b.x, b.y, b.w, b.h);
    }
}

/// A project shell for saving the app's arrangement (only its arrangement
/// is compared).
fn base_project() -> ui::file::Project {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/songs/v13");
    let text = std::fs::read_to_string(dir.join("HASHES.txt")).unwrap();
    let name = text.lines().find_map(|l| l.trim().strip_prefix("(\"")?.split('"').next().map(str::to_string)).unwrap();
    ui::file::from_str(&std::fs::read_to_string(dir.join(format!("{name}.{}", ui::file::EXTENSION))).unwrap()).unwrap()
}
