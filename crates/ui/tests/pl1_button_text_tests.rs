//! PL1 (Run 21 polish; NP1's finding): the text inside the new-project
//! screen's buttons has one size per kind of button, and nothing in them is
//! cut off, at 100 % and 150 % in the smallest window (1208 × 720).
//! - The toolkit ignores a bare `font-size` number (NP1 met it in a card:
//!   `12` drew at 14 px, `12px` at 12), so the cards' sizes are in px.
//! - Console cards and style cards: the title 14 px, its line 12 px (the
//!   mockup's sizes; the console cards' line drew at 14).
//! - The screen's push buttons (Start from a MIDI file…, Open an example
//!   song, Cancel, Create) draw at the app's button text size: the piano
//!   roll header's buttons' (Draw, Close).
//! - Every label sits inside its button, and each one-line label's box
//!   holds its whole text.

use ui::new_project::{self as np, Choice, Style};
use ui::views::gfx::{self, Face};
use ui::views::new_project as view;
use ui::{AppEvent, AppState};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;

struct App {
    cx: BackendContext,
    ev: EventManager,
    scale: f32,
}

impl App {
    fn new(w: f32, h: f32, scale: f32) -> App {
        let mut cx = BackendContext::new(ui::headless::app());
        cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(w as u32, h as u32), 1.0);
        cx.set_scale_factor(scale as f64);
        cx.set_window_size(Entity::root(), w * scale, h * scale);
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

    /// Each label inside the button `id`: (its font size in logical px, its
    /// box, the button's box), device px for the boxes.
    fn labels(&mut self, id: &str) -> Vec<(f32, BoundingBox, BoundingBox)> {
        let s = self.scale;
        let c = self.cx.context();
        let tree = c.tree.clone();
        let b = EventContext::new(c).resolve_entity_identifier(id).unwrap_or_else(|| panic!("no view {id}"));
        let all: Vec<Entity> = (&tree).into_iter().collect();
        let mut out = Vec::new();
        for l in all {
            if l == b || !l.parent_iter(&tree).any(|p| p == b) {
                continue;
            }
            let e = EventContext::new_with_current(c, l);
            if e.get_view_with::<Label>(l).is_none() {
                continue;
            }
            out.push((e.font_size() / s, e.cache.get_bounds(l), e.cache.get_bounds(b)));
        }
        out
    }
}

fn inside(l: &BoundingBox, b: &BoundingBox) -> bool {
    l.x >= b.x - 0.5 && l.y >= b.y - 0.5 && l.x + l.w <= b.x + b.w + 0.5 && l.y + l.h <= b.y + b.h + 0.5
}

#[test]
fn one_text_size_per_button_kind_and_nothing_cut_off() {
    let dir = std::env::temp_dir().join(format!("cartwave-pl1-buttons-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::env::set_var("CARTWAVE_DATA_DIR", &dir);
    for scale in [1.0f32, 1.5] {
        // The app's button text size: the piano roll header's buttons.
        let mut main = App::new(1440.0, 920.0, scale);
        let lead = main.cx.context().data::<AppState>().s.arrangement.with_untracked(|a| a.clips.first().map(|c| c.id)).unwrap();
        main.send(AppEvent::OpenPiano(lead));
        let app_btn: Vec<f32> = ["piano-draw", "piano-close"].iter().flat_map(|id| main.labels(id)).map(|l| l.0).collect();
        assert!(app_btn.len() == 2 && (app_btn[0] - app_btn[1]).abs() < 0.01, "{scale}: the app's buttons: {app_btn:?}");
        let btn_px = app_btn[0];

        let mut app = App::new(1208.0, 720.0, scale);
        app.send(AppEvent::FirstStart);
        app.send(AppEvent::Tick);
        // Console cards and style cards: title 14, line 12.
        let cards: Vec<&str> = [Choice::JustMusic, Choice::Nes, Choice::NesExtra].into_iter().map(view::choice_id).chain(Style::ALL.into_iter().map(view::style_id)).collect();
        for id in cards {
            let ls = app.labels(id);
            assert_eq!(ls.len(), 2, "{id}: a title and a line");
            let sizes: Vec<f32> = ls.iter().map(|l| (l.0 * 2.0).round() / 2.0).collect();
            assert_eq!(sizes, [14.0, 12.0], "{scale}: {id}'s title and line sizes");
            for (_, l, b) in &ls {
                assert!(inside(l, b), "{scale}: {id}: a label inside its card: {l:?} in {b:?}");
            }
        }
        // The style cards' one-line words: whole in their boxes.
        for st in Style::ALL {
            let ls = app.labels(view::style_id(st));
            for (text, face, px, (_, l, _)) in [(st.title().to_string(), Face::SemiBold, 14.0, ls[0]), (np::style_card(st), Face::Regular, 12.0, ls[1])] {
                let need = gfx::text_width(&gfx::font(face, px * scale), &text);
                assert!(l.w + 0.5 >= need, "{scale}: {text:?} is whole: needs {need:.1}, has {:.1} device px", l.w);
            }
        }
        // The push buttons: the app's button size, and whole.
        let names = [("np-from-midi", np::FROM_MIDI), ("np-example", np::EXAMPLE), ("np-cancel", np::CANCEL), ("np-create", np::CREATE)];
        for (id, text) in names {
            let ls = app.labels(id);
            assert_eq!(ls.len(), 1, "{id}");
            let (px, l, b) = ls[0];
            assert!((px - btn_px).abs() < 0.01, "{scale}: {id} draws at {px} px, the app's buttons at {btn_px}");
            assert!(inside(&l, &b), "{scale}: {id}'s label inside it");
            let need = gfx::text_width(&gfx::font(Face::Bold, px * scale), text);
            assert!(l.w + 0.5 >= need, "{scale}: {text:?} is whole: needs {need:.1}, has {:.1}", l.w);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
