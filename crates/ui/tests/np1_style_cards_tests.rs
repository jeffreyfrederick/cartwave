//! NP1 (batch 8 spec §1, signed d-2026-12-10-24): "Start with a style" on
//! the new-project screen. The six cards and the style each creates, the
//! remembered style (Adventure on the first start, Empty when the settings
//! file has none), a keyboard-only path (Tab, the arrow keys, Enter), the two
//! settings fields (d-2026-12-10-27) and older settings files. The whole app
//! runs without a window, as in `new_project.rs`.

use std::sync::{Mutex, Once};

use ui::file::{GuideProgress, Settings};
use ui::new_project::{self as np, Choice, Style};
use ui::parts::Role;
use ui::shortcuts::Action;
use ui::views::modal::Modal;
use ui::views::new_project as view;
use ui::{AppEvent, AppState, Signals};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;

/// The smallest window (UX.md): the screen must fit it.
const W: f32 = 1208.0;
const H: f32 = 720.0;

/// One app at a time: they share the data folder (and its settings file).
static ONE: Mutex<()> = Mutex::new(());

fn data_dir() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("cartwave-np1-{}", std::process::id()))
}

struct App {
    cx: BackendContext,
    ev: EventManager,
    s: Signals,
}

impl App {
    /// The app as it starts with `settings` as its settings file (`None`: no
    /// file at all, a first start).
    fn new(settings: Option<&str>) -> App {
        App::with(settings, 1.0)
    }

    /// As `new`, at the display scale `scale` (the window stays 1208 x 720 logical px).
    fn with(settings: Option<&str>, scale: f32) -> App {
        App::sized(settings, scale, H)
    }

    /// As `with`, in a window `h` logical px tall.
    fn sized(settings: Option<&str>, scale: f32, h: f32) -> App {
        static ENV: Once = Once::new();
        ENV.call_once(|| std::env::set_var("CARTWAVE_DATA_DIR", data_dir()));
        let dir = data_dir();
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(t) = settings {
            std::fs::write(dir.join("settings.json"), t).unwrap();
        }
        let cx = ui::headless::app();
        let s = cx.data::<AppState>().s;
        let mut cx = BackendContext::new(cx);
        cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(W as u32, h as u32), 1.0);
        cx.set_scale_factor(scale as f64);
        cx.set_window_size(Entity::root(), W * scale, h * scale);
        let mut app = App { cx, ev: EventManager::new(), s };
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

    /// A key pressed and released, as the window sends it (to the focus).
    fn key(&mut self, code: Code) {
        for e in [WindowEvent::KeyDown(code, None), WindowEvent::KeyUp(code, None)] {
            self.cx.emit_window_event(Entity::root(), e);
            self.frame();
        }
    }

    fn click(&mut self, id: &str) {
        let b = self.bounds(id).unwrap_or_else(|| panic!("no view {id}"));
        let (x, y) = (b.x + b.w * 0.5, b.y + b.h * 0.5);
        for e in [WindowEvent::MouseDown(MouseButton::Left), WindowEvent::MouseUp(MouseButton::Left)] {
            self.cx.emit_window_event(Entity::root(), WindowEvent::MouseMove(x, y));
            self.cx.emit_window_event(Entity::root(), e);
            self.frame();
        }
    }

    fn entity(&mut self, id: &str) -> Option<Entity> {
        let cx = self.cx.context();
        EventContext::new(cx).resolve_entity_identifier(id)
    }

    fn bounds(&mut self, id: &str) -> Option<BoundingBox> {
        let e = self.entity(id)?;
        Some(self.cx.cache().get_bounds(e))
    }

    /// The id of the view with the keyboard focus ("" when it has none).
    fn focus(&mut self) -> String {
        let f = self.cx.focused();
        let all: Vec<String> = [view::choice_id(Choice::JustMusic), view::choice_id(Choice::Nes), view::choice_id(Choice::NesExtra)]
            .into_iter()
            .chain(Style::ALL.map(view::style_id))
            .chain(["np-from-midi", "np-example", "np-cancel", "np-create"])
            .map(String::from)
            .collect();
        all.into_iter().find(|id| self.entity(id) == Some(f)).unwrap_or_default()
    }

    fn style(&self) -> Style {
        self.s.np_style.get_untracked()
    }

    fn clips(&self) -> usize {
        self.s.arrangement.with_untracked(|a| a.clips.len())
    }

    fn saved(&self) -> Settings {
        ui::file::settings_from_str(&std::fs::read_to_string(data_dir().join("settings.json")).unwrap()).unwrap()
    }
}

#[test]
fn the_first_start_selects_adventure_and_enter_creates_it() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::new(None);
    app.send(AppEvent::FirstStart);
    assert_eq!(app.s.modal.get_untracked(), Some(Modal::NewProject(Choice::Nes)));
    assert_eq!(app.style(), Style::Adventure, "spec Q3: Adventure on the first start, so Enter alone gives the guided path");
    app.key(Code::Enter);
    assert_eq!(app.s.modal.get_untracked(), None, "Enter created the project");
    assert_eq!(app.clips(), 4, "Harmony, Bass, Drums written; Melody's empty clip");
    assert_eq!(app.s.transport.get_untracked().bpm, 150.0);
    let s = app.saved();
    assert_eq!((s.new_project.as_str(), s.new_project_style.as_str()), ("nes", "adventure"), "both remembered");
}

#[test]
fn a_settings_file_without_a_style_starts_empty_as_the_gates_do() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    // The gates' settings file: only the console.
    let mut app = App::new(Some("{ \"new_project\": \"nes\" }"));
    app.send(AppEvent::Run(Action::New));
    assert_eq!(app.style(), Style::Empty);
    app.send(AppEvent::NewProjectCreate);
    assert_eq!(app.clips(), 0, "an empty start, as before NP1");
}

#[test]
fn the_last_style_is_remembered_and_cancel_forgets_a_pick() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::new(Some("{ \"new_project\": \"nes_extra\", \"new_project_style\": \"town\" }"));
    app.send(AppEvent::Run(Action::New));
    assert_eq!(app.s.modal.get_untracked(), Some(Modal::NewProject(Choice::NesExtra)));
    assert_eq!(app.style(), Style::Town, "the remembered style");
    // A pick, then Cancel: not remembered, and the next screen opens on Town again.
    app.click(view::style_id(Style::Spooky));
    assert_eq!(app.style(), Style::Spooky, "a click selects the card");
    app.send(AppEvent::NewProjectCancel);
    app.send(AppEvent::Run(Action::New));
    assert_eq!(app.style(), Style::Town);
    // A console choice keeps the style.
    app.click(view::choice_id(Choice::Nes));
    assert_eq!((app.s.modal.get_untracked(), app.style()), (Some(Modal::NewProject(Choice::Nes)), Style::Town));
    app.click(view::style_id(Style::Dance));
    app.send(AppEvent::NewProjectCreate);
    assert_eq!(app.s.transport.get_untracked().bpm, 128.0);
    assert_eq!(app.saved().new_project_style, "dance");
}

#[test]
fn keyboard_only_tab_moves_between_groups_and_the_arrows_within_one() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::new(None);
    app.send(AppEvent::FirstStart);
    assert_eq!(app.focus(), "np-create", "the screen opens on its default button");
    // Tab stops once per group, at its selected card (d-2026-12-10-62 (4)), then the buttons.
    let mut seen = Vec::new();
    for _ in 0..6 {
        app.key(Code::Tab);
        seen.push(app.focus());
    }
    assert_eq!(seen, ["np-nes", "np-style-adventure", "np-from-midi", "np-example", "np-cancel", "np-create"], "Tab's order");
    // To the style group, then the arrows: Right twice is Town, Left once is Battle.
    app.key(Code::Tab);
    app.key(Code::Tab);
    assert_eq!(app.focus(), "np-style-adventure");
    app.key(Code::ArrowRight);
    app.key(Code::ArrowRight);
    assert_eq!((app.style(), app.focus().as_str()), (Style::Town, "np-style-town"), "the selection and the focus move together");
    app.key(Code::ArrowLeft);
    assert_eq!((app.style(), app.focus().as_str()), (Style::Battle, "np-style-battle"));
    // Wraps within the group: Left from Empty is Dance, never a console card.
    app.key(Code::ArrowLeft);
    app.key(Code::ArrowLeft);
    assert_eq!(app.style(), Style::Empty);
    app.key(Code::ArrowLeft);
    assert_eq!((app.style(), app.focus().as_str()), (Style::Dance, "np-style-dance"));
    app.key(Code::ArrowUp);
    assert_eq!((app.style(), app.focus().as_str()), (Style::Spooky, "np-style-spooky"), "Up stays in the style row");
    app.key(Code::ArrowDown);
    assert_eq!(app.s.modal.get_untracked(), Some(Modal::NewProject(Choice::Nes)), "the arrows never change the console");
    // Tab from the style group goes on to the buttons; Shift+Tab back to the console group.
    app.key(Code::Tab);
    assert_eq!(app.focus(), "np-from-midi");
    for _ in 0..4 {
        app.key(Code::Tab);
    }
    assert_eq!(app.focus(), "np-nes", "the selected console card");
    app.key(Code::ArrowDown);
    assert_eq!((app.s.modal.get_untracked(), app.focus().as_str(), app.style()), (Some(Modal::NewProject(Choice::NesExtra)), "np-nes-extra", Style::Dance));
    app.key(Code::ArrowDown);
    assert_eq!(app.s.modal.get_untracked(), Some(Modal::NewProject(Choice::JustMusic)), "wraps within the console group");
    app.key(Code::ArrowUp);
    app.key(Code::ArrowUp);
    assert_eq!(app.s.modal.get_untracked(), Some(Modal::NewProject(Choice::Nes)));
    app.key(Code::Tab);
    assert_eq!(app.focus(), "np-style-dance", "Tab from the console group: the selected style");
    // Enter creates what is selected.
    app.key(Code::Enter);
    assert_eq!(app.s.modal.get_untracked(), None);
    assert_eq!((app.clips(), app.s.transport.get_untracked().bpm), (4, 128.0), "Dance on the NES");
}

#[test]
fn the_style_row_fills_the_content_width_in_the_smallest_window() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::new(None);
    app.send(AppEvent::FirstStart);
    app.send(AppEvent::Tick);
    let create = app.bounds("np-create").unwrap();
    assert!(create.y + create.h <= H - 8.0, "Create ends at {} in a {H} px window", create.y + create.h);
    let cards: Vec<BoundingBox> = Style::ALL.iter().map(|s| app.bounds(view::style_id(*s)).unwrap()).collect();
    for (i, c) in cards.iter().enumerate() {
        assert!((c.w - cards[0].w).abs() <= 1.0 && c.h == 64.0, "card {i}: {} x {}", c.w, c.h);
        if i > 0 {
            assert!((c.x - (cards[i - 1].x + cards[i - 1].w) - 8.0).abs() < 1.0, "8 px apart");
        }
        assert_eq!(c.y, cards[0].y, "one row");
    }
    let nes = app.bounds("np-nes").unwrap();
    assert!(cards[0].y > nes.y + nes.h, "under the console cards");
    assert_eq!(cards[0].x, app.bounds("np-just-music").unwrap().x, "the left edge: the console cards'");
    let right = cards[5].x + cards[5].w;
    assert!((right - (create.x + create.w)).abs() < 1.0, "the right edge {right}: Create's {} (d-2026-12-10-62 (1))", create.x + create.w);
}

/// The fitting rule (d-2026-12-10-62 (3), d-46, and the scrollbar's gutter) for the new-project screen with the extra
/// chip at scale `k` in a 1208 px window `h` px tall: Cancel and Create inside the window and the panel's bottom 8 px
/// above it, always; if the body is taller than its scrolling part, it scrolls and keeps the bar's gutter clear (the
/// cards share what is left); if not, there is no gutter and the row ends on Create's right edge. Whether it scrolls.
fn fits_by_the_rule(k: f32, h: f32) -> bool {
    let mut app = App::sized(Some("{ \"new_project\": \"nes_extra\", \"new_project_style\": \"adventure\" }"), k, h);
    app.send(AppEvent::Run(Action::New));
    app.send(AppEvent::Tick);
    let (create, cancel, scroll, body) = (app.bounds("np-create").unwrap(), app.bounds("np-cancel").unwrap(), app.bounds(view::SCROLL).unwrap(), app.bounds("np-body").unwrap());
    for (n, b) in [("Create", create), ("Cancel", cancel)] {
        assert!(b.y + b.h <= (h - 8.0) * k + 0.5, "{k}/{h}: {n} ends at {} of {}", b.y + b.h, h * k);
    }
    assert!(create.y + create.h + 17.0 * k <= (h - 8.0) * k + 1.0, "{k}/{h}: the panel's bottom 8 px above the window's");
    let dance = app.bounds(view::style_id(Style::Dance)).unwrap();
    let right = dance.x + dance.w;
    let cards: Vec<f32> = Style::ALL.iter().map(|s| app.bounds(view::style_id(*s)).unwrap().w).collect();
    assert!(cards.iter().all(|w| (w - cards[0]).abs() <= k + 0.5), "{k}/{h}: the cards share the row (1 px apart at most): {cards:?}");
    let scrolls = body.h > scroll.h + 1.0;
    if scrolls {
        // The scrollbar (8 px at the scrolling part's right edge) never draws over the body: the cards end the gutter
        // (12 px) short of the edge. (Whole logical px at 150 % snap to physical px: up to 2 physical px off.)
        let bar_left = scroll.x + scroll.w - 8.0 * k;
        assert!(right <= bar_left - 2.0, "{k}/{h}: Dance ends at {right} and the bar starts at {bar_left}");
        assert!((scroll.x + scroll.w - right - view::GUTTER * k).abs() <= 2.5, "{k}/{h}: the gutter is {} px", view::GUTTER);
    } else {
        assert!((scroll.h - body.h).abs() <= 1.0, "{k}/{h}: no scrolling, the scrolling part is the body's height");
        assert!((right - (create.x + create.w)).abs() <= 2.0, "{k}/{h}: no gutter: the row ends on Create's right edge ({right}, {})", create.x + create.w);
    }
    scrolls
}

#[test]
fn at_150_percent_in_1208_by_720_the_screen_fits_by_the_rule() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    // Whether it scrolls here depends on the platform's text (it does on Linux, by 3.5 px; it fits on Windows and the
    // Mac): either way the rule holds.
    fits_by_the_rule(1.5, H);
}

#[test]
fn a_window_too_short_for_the_body_scrolls_it_and_a_tall_one_does_not() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    // 600 px tall: the body is about 120 px too tall on every platform, so it must scroll.
    assert!(fits_by_the_rule(1.5, 600.0), "1208 x 600 at 150 %: the body scrolls");
    assert!(fits_by_the_rule(1.0, 600.0), "1208 x 600 at 100 %: the body scrolls");
    // 920 px tall: room to spare, so it must not.
    assert!(!fits_by_the_rule(1.5, 920.0), "1208 x 920 at 150 %: no scrolling");
}

// ── The window's close button on the new-project screen (FX13's gate) ──

/// The window's close button with nothing to save: the app quits (its session ends: the marker goes) and asks
/// nothing. Never called on a song with changes: that would open the system's real save question (zenity on Linux,
/// the native one elsewhere) on whatever display the test runs under. The question's path is FX13's gate's, in its
/// private display.
fn close(app: &mut App) -> (bool, bool) {
    app.send(AppEvent::Commit);
    assert!(!app.s.dirty.get_untracked(), "a test must not close a song with changes: the real save question would open");
    app.cx.emit_window_event(Entity::root(), WindowEvent::WindowClose);
    app.frame();
    let ended = !data_dir().join("session.running").exists();
    (ended, app.s.save_question.get_untracked().is_some())
}

#[test]
fn the_close_button_quits_from_the_new_project_screen_on_the_first_start() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::new(None);
    app.send(AppEvent::FirstStart);
    assert!(matches!(app.s.modal.get_untracked(), Some(Modal::NewProject(_))));
    assert!(data_dir().join("session.running").exists(), "a session runs");
    assert_eq!(close(&mut app), (true, false), "nothing to save: it quits");
}

#[test]
fn the_close_button_quits_from_the_screen_with_remembered_settings_and_a_style_picked() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::new(Some("{ \"new_project\": \"nes_extra\", \"new_project_style\": \"town\" }"));
    app.send(AppEvent::Run(Action::New));
    app.click(view::style_id(Style::Dance));
    assert_eq!(app.style(), Style::Dance);
    assert_eq!(close(&mut app), (true, false), "a pick is no edit: it quits");
}


#[test]
fn the_state_file_reports_the_screen_and_the_songs_style() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::new(None);
    app.send(AppEvent::FirstStart);
    let ids: Vec<&str> = ui::state_out::NEW_PROJECT_REGIONS.to_vec();
    for s in Style::ALL {
        assert!(ids.contains(&view::style_id(s)), "{} is listed", view::style_id(s));
    }
    assert_eq!(view::style_id(Style::Battle), format!("np-style-{}", Style::Battle.key()), "NEWCOMER.md's np-style-<key>");
}

// ── The words and the model ──

#[test]
fn the_cards_say_their_mood_and_tempo_and_the_parts_what_they_start_with() {
    assert_eq!(np::style_card(Style::Adventure), "Bright · 150 BPM");
    assert_eq!(np::style_card(Style::Spooky), "Dark · 90 BPM");
    assert_eq!(np::style_card(Style::Empty), "Just the parts");
    assert_eq!(np::style_line(Style::Adventure).1, "bright and on the move, for exploring. Eight bars of drums, bass and chords are written for you; you write the melody.");
    assert_eq!(np::style_help(Style::Adventure), "Start with a style: Adventure · bright and on the move, for exploring, 150 BPM · arrow keys to choose");
    let col: Vec<Option<&str>> = [Role::Melody, Role::Harmony, Role::Bass, Role::Drums, Role::Samples, Role::Pad].map(|r| np::starts_with(r, Style::Battle)).to_vec();
    assert_eq!(col, [Some("yours to write"), Some("written for you"), Some("written for you"), Some("written for you"), Some("empty"), Some("empty")]);
    assert_eq!(np::starts_with(Role::Melody, Style::Empty), None, "Empty: SN2's column, unchanged");
}

#[test]
fn the_first_style_rule() {
    assert_eq!(np::first_style(true, ""), Style::Adventure);
    assert_eq!(np::first_style(false, ""), Style::Empty, "a settings file with no style: Empty");
    assert_eq!(np::first_style(false, "spooky"), Style::Spooky);
    assert_eq!(np::first_style(true, "town"), Style::Town);
    assert_eq!(np::first_style(false, "a newer style"), Style::Empty);
}

#[test]
fn every_style_line_is_one_line_at_100_and_150_percent() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for scale in [1.0f32, 1.5] {
        let mut app = App::with(None, scale);
        app.send(AppEvent::FirstStart);
        let mut h = Vec::new();
        for st in Style::ALL {
            app.s.np_style.set(st);
            app.send(AppEvent::Tick);
            h.push(app.bounds("np-style-line").unwrap().h);
        }
        // Empty's line is short: every style's is as tall as it, one line.
        assert!(h.iter().all(|x| (x - h[0]).abs() < 0.5), "{scale}: the lines' heights {h:?}");
    }
}

#[test]
fn the_card_widths_fill_the_row_in_whole_px() {
    let w = view::card_widths(968.0, 6, 8.0);
    assert_eq!(w, [155.0, 155.0, 155.0, 155.0, 154.0, 154.0]);
    assert_eq!(w.iter().sum::<f32>() + 5.0 * 8.0, 968.0);
    assert_eq!(view::card_widths(952.0, 6, 8.0), [152.0; 6]);
}

#[test]
fn arrows_wrap_within_a_group_and_ignore_modifiers() {
    assert_eq!(view::next_card(0, 6, -1), 5);
    assert_eq!(view::next_card(5, 6, 1), 0);
    assert_eq!(view::next_card(1, 3, 1), 2);
    assert_eq!(view::arrow_step(Code::ArrowRight, &Modifiers::empty()), Some(1));
    assert_eq!(view::arrow_step(Code::ArrowUp, &Modifiers::empty()), Some(-1));
    assert_eq!(view::arrow_step(Code::ArrowRight, &Modifiers::CTRL), None);
    assert_eq!(view::arrow_step(Code::KeyA, &Modifiers::empty()), None);
}

// ── Settings: the two fields (d-2026-12-10-27) and older files ──

#[test]
fn older_settings_files_load_with_the_new_fields_at_their_defaults() {
    // A settings file as main wrote it before NP1 (no style, no guide progress).
    let mut before = serde_json::to_value(Settings::default()).unwrap();
    let o = before.as_object_mut().unwrap();
    o.remove("new_project_style");
    o.remove("guide_progress");
    o.insert("new_project".into(), "nes".into());
    let s = ui::file::settings_from_str(&before.to_string()).expect("an older file loads");
    assert_eq!(s.new_project_style, "");
    assert!(s.guide_progress.is_empty());
    assert_eq!(s.new_project, "nes", "the rest as it was");
    // The smallest files the gates write still load.
    let g = ui::file::settings_from_str("{ \"new_project\": \"nes\" }").unwrap();
    assert_eq!((g.new_project_style.as_str(), g.guide_progress.len()), ("", 0));
}

#[test]
fn the_two_fields_round_trip_and_bad_values_fall_back() {
    let mut s = Settings { new_project_style: "battle".into(), grid_moved: true, ..Settings::default() };
    s.guide_progress.insert("<projects>/my-first-song.cartwave".into(), GuideProgress { style: "battle".into(), done: vec![1, 2, 3], closed: true });
    let t = serde_json::to_string(&s).unwrap();
    assert_eq!(ui::file::settings_from_str(&t).unwrap(), s);
    // A guide entry with missing fields loads with defaults.
    let p = ui::file::settings_from_str("{ \"guide_progress\": { \"a\": { \"done\": [1] } } }").unwrap();
    assert_eq!(p.guide_progress["a"], GuideProgress { style: String::new(), done: vec![1], closed: false });
    // A style a newer build wrote is Empty here.
    assert_eq!(Style::of_key("newer"), Style::Empty);
}
