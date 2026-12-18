//! MT12 (d-2026-12-10-63): a Scale on Follow shows the scale of the PLAYING
//! clip. Playback advancing from a clip without its own scale into one with
//! its own (E Minor) changes the card from "A Minor (the song's)" to
//! "E Minor (this clip's)": the card drawn while playing there is pixel for
//! pixel the card drawn with that clip selected and stopped (the caption
//! the shots show), and differs from the one before.

use ui::automation::AutoOwner;
use ui::devices::events::DeviceEvent;
use ui::devices::scale::{in_use, Source};
use ui::devices::{Kind, MidiKind};
use ui::scales::{Key, ALL, MINOR};
use ui::views::chain::ChainView;
use ui::{AppEvent, AppState};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

const W: f32 = 1440.0;
const H: f32 = 920.0;
const SCALE: Kind = Kind::Midi(MidiKind::Scale);

/// How the card is looked at: stopped with nothing selected, stopped with
/// the own-scale clip selected, or playing at a tick.
#[derive(Clone, Copy, Debug)]
enum View {
    Stopped,
    Selected,
    PlayingAt(u32),
}

/// Track 1's Scale card (its pixels) in an A Minor song whose track 1 has
/// a clip in its own E Minor, and what `in_use` says; plus that clip's span
/// and a tick on track 1 outside it (in a clip without its own scale).
/// What [`card`] gives: per step the card's PNG bytes and the scale in use;
/// the own-scale clip's start and a tick before it.
type Looked = (Vec<Vec<u8>>, Vec<Option<(Key, Source)>>, (u32, u32));

fn card(steps: &[View]) -> Looked {
    let dir = std::env::temp_dir().join(format!("cartwave-mt12-play-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::env::set_var("CARTWAVE_DATA_DIR", &dir);
    let cx = ui::headless::app();
    let s = cx.data::<AppState>().s;
    let mut cx = BackendContext::new(cx);
    cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(W as u32, H as u32), 1.0);
    cx.set_scale_factor(1.0);
    cx.set_window_size(Entity::root(), W, H);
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
    let am = Key::new(9, &ALL[MINOR]);
    s.arrangement.update(|a| a.scale = Some(am));
    let owner = AutoOwner::Track(s.arrangement.with_untracked(|a| a.lanes[0].id));
    emit(&mut cx, AppEvent::Device(DeviceEvent::Add { owner, kind: SCALE, at: None }));
    emit(&mut cx, AppEvent::Tick);
    frame(&mut cx);
    // The own-scale clip: track 1's second clip (its first plays before it).
    let (own, span, before) = s.arrangement.with_untracked(|a| {
        let mut on: Vec<_> = a.clips.iter().filter(|c| c.lane == 0).collect();
        on.sort_by_key(|c| (c.start_ticks, c.id));
        assert!(on.len() >= 2, "setup: track 1 has two clips");
        let c = on[1];
        (c.id, (c.start_ticks, c.start_ticks + c.len_ticks), on[0].start_ticks)
    });
    s.arrangement.update(|a| {
        a.clip_mut(own).unwrap().scale = Some(Key::new(4, &ALL[MINOR]));
        a.selection.clear();
    });
    emit(&mut cx, AppEvent::Tick);
    frame(&mut cx);
    let mut shots = Vec::new();
    let mut said = Vec::new();
    for v in steps {
        match *v {
            View::Stopped => {
                s.transport.update(|t| t.playing = false);
                s.arrangement.update(|a| a.selection.clear());
            }
            View::Selected => {
                s.transport.update(|t| t.playing = false);
                s.arrangement.update(|a| a.selection = vec![own]);
            }
            // Only the transport moves (as the app's tick moves it while
            // playing): nothing in the song changes.
            View::PlayingAt(t) => s.transport.update(|tr| {
                tr.playing = true;
                tr.playhead_ticks = t as f64;
            }),
        }
        frame(&mut cx);
        let at = s.transport.with_untracked(|t| t.playing.then_some(t.playhead_ticks as u32));
        said.push(s.arrangement.with_untracked(|a| in_use(a, 0, at)));
        let b = {
            let c = cx.context();
            let all: Vec<Entity> = (&c.tree).into_iter().collect();
            let ecx = EventContext::new(c);
            let e = all.into_iter().find(|e| ecx.get_view_with::<ChainView>(*e).is_some()).expect("the chain is built");
            cx.cache().get_bounds(e)
        };
        let mut a = vg::surfaces::raster_n32_premul((W as i32, H as i32)).unwrap();
        let mut bb = vg::surfaces::raster_n32_premul((W as i32, H as i32)).unwrap();
        cx.draw(Entity::root(), &mut a, &mut bb);
        // The Scale card: the chain's first 176 px.
        let img = a.image_snapshot_with_bounds(vg::IRect::from_xywh(b.x as i32, b.y as i32, 176, b.h as i32)).unwrap();
        shots.push(img.encode(None, vg::EncodedImageFormat::PNG, None).unwrap().as_bytes().to_vec());
    }
    let _ = std::fs::remove_dir_all(&dir);
    (shots, said, (span.0, before))
}

#[test]
fn playback_into_a_clip_with_its_own_scale_changes_the_card() {
    // First learn where the clips are, then look.
    let (_, _, (start, before)) = card(&[]);
    let (shots, said, _) = card(&[View::PlayingAt(before), View::PlayingAt(start + 1), View::Selected, View::Stopped]);
    let (am, em) = (Key::new(9, &ALL[MINOR]), Key::new(4, &ALL[MINOR]));
    assert_eq!(said, [Some((am, Source::Song)), Some((em, Source::Clip)), Some((em, Source::Clip)), Some((am, Source::Song))]);
    assert_ne!(shots[0], shots[1], "advancing into the clip changes the card");
    assert_eq!(shots[1], shots[2], "playing in it shows what selecting it shows: \"E Minor (this clip's)\"");
    assert_eq!(shots[0], shots[3], "before it, the song's: \"A Minor (the song's)\"");
}
