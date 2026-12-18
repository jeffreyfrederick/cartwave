//! The dialog spacing rule (the owner's, every dialog), measured from the
//! app's own layout with no window: 16 padding all round; a footer (Export,
//! New project) with 16 over its line, 16 under it and 16 under the
//! buttons; a section heading 24 under the row above and 8 over its rows;
//! and a scrolling middle fitted to the window, so the title and Close (or
//! the buttons) of Settings, Shortcuts, the report and the voice table stay
//! inside a 720 px window at 100 % and 150 %.

mod common;

use std::sync::{Mutex, Once};

use common::var;

use ui::views::modal::{Modal, SettingsTab};
use ui::{AppEvent, AppState, Signals};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;

static ONE: Mutex<()> = Mutex::new(());

/// Half a physical pixel at 150 %, rounding.
const TOL: f32 = 0.5;

struct App {
    cx: BackendContext,
    ev: EventManager,
    s: Signals,
    k: f32,
    h: f32,
}

impl App {
    fn new(w: f32, h: f32, k: f32) -> App {
        static ENV: Once = Once::new();
        let dir = std::env::temp_dir().join(format!("cartwave-dialog-spacing-{}", std::process::id()));
        ENV.call_once(|| std::env::set_var("CARTWAVE_DATA_DIR", &dir));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cx = ui::headless::app();
        let s = cx.data::<AppState>().s;
        let mut cx = BackendContext::new(cx);
        cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(w as u32, h as u32), 1.0);
        cx.set_scale_factor(k as f64);
        cx.set_window_size(Entity::root(), w * k, h * k);
        let mut app = App { cx, ev: EventManager::new(), s, k, h };
        app.send(AppEvent::Tick);
        app
    }

    fn frame(&mut self) {
        for _ in 0..4 {
            self.ev.flush_events(self.cx.context(), |_| {});
            self.cx.process_style_updates();
            self.cx.process_visual_updates();
        }
    }

    fn send(&mut self, e: AppEvent) {
        self.cx.context().with_current(Entity::root(), |cx| cx.emit(e));
        self.frame();
    }

    /// An id's box in logical px: (top, bottom, height).
    fn span(&mut self, id: &str) -> (f32, f32, f32) {
        let k = self.k;
        let cx = self.cx.context();
        let e = EventContext::new(cx).resolve_entity_identifier(id).unwrap_or_else(|| panic!("{id} is built"));
        let b = self.cx.cache().get_bounds(e);
        assert!(b.h > 0.0, "{id} is laid out");
        (b.y / k, (b.y + b.h) / k, b.h / k)
    }

    /// The window shows all of `id`, and it is no more than 8 px from the
    /// window's bottom edge (the fitted middle's margin).
    fn inside(&mut self, id: &str, what: &str) {
        let (t, b, _) = self.span(id);
        assert!(t >= -TOL && b <= self.h - 8.0 + TOL, "{what}: {id} spans {t:.1}..{b:.1} in a {} px window", self.h);
    }
}

fn near(a: f32, b: f32, what: &str) {
    assert!((a - b).abs() <= TOL, "{what}: {a:.2}, wanted {b}");
}

#[test]
fn exports_footer_is_16_16_16_and_more_options_sits_24_under_the_status_line() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for k in [1.0, 1.5] {
        // Tall enough that nothing scrolls: the rule, not the fit.
        let mut app = App::new(1600.0, 1100.0, k);
        app.send(AppEvent::ExportWav);
        app.send(AppEvent::ExportPick(ui::views::export_dialog::Pick::More));
        app.send(AppEvent::Tick);
        let (_, body_bottom, _) = app.span("export-body");
        let (rule_top, rule_bottom, _) = app.span("export-footer-rule");
        let (go_top, go_bottom, _) = app.span("export-go");
        let (_, panel_bottom, _) = app.span("export-dialog");
        near(rule_top - body_bottom, 16.0, &format!("{k}: last content to the footer line"));
        near(go_top - rule_bottom, 16.0, &format!("{k}: the footer line to the buttons"));
        near(panel_bottom - go_bottom, 16.0, &format!("{k}: under the buttons"));
        let (_, status_bottom, _) = app.span("export-status-row");
        let (head_top, head_bottom, _) = app.span("export-more-head");
        let (rows_top, _, _) = app.span("export-more-rows");
        near(head_top - status_bottom, 24.0, &format!("{k}: MORE OPTIONS under the status line"));
        near(rows_top - head_bottom, 8.0, &format!("{k}: the first row under MORE OPTIONS"));
    }
}

#[test]
fn settings_shortcuts_and_the_report_keep_title_and_close_in_a_720_px_window() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for k in [1.0, 1.5] {
        for m in [Modal::Settings(SettingsTab::Editing), Modal::Settings(SettingsTab::Audio), Modal::Shortcuts, Modal::ProjectSettings, Modal::About] {
            let mut app = App::new(1366.0, 720.0, k);
            app.send(AppEvent::OpenModal(m));
            app.send(AppEvent::Tick);
            let what = format!("{m:?} at {k}");
            app.inside("modal-panel", &what);
            app.inside("modal-close", &what);
            let (_, scroll_bottom, _) = app.span(ui::views::modal::SCROLL);
            let (_, panel_bottom, _) = app.span("modal-panel");
            near(panel_bottom - scroll_bottom, 16.0, &format!("{what}: no footer, 16 under the middle"));
            if m == Modal::Shortcuts {
                let (_, _, view) = app.span(ui::views::modal::SCROLL);
                let (_, _, body) = app.span(ui::views::modal::BODY);
                assert!(body > view + 1.0, "{what}: the sheet scrolls ({body} in {view})");
            }
        }
        let mut app = App::new(1366.0, 720.0, k);
        app.send(AppEvent::SetSide(ui::parts::Side::Nes));
        for _ in 0..10 {
            app.send(AppEvent::Tick);
        }
        app.send(AppEvent::ReportOpen);
        app.send(AppEvent::Tick);
        app.inside(ui::views::report::PANEL, &format!("the report at {k}"));
        app.inside("report-close", &format!("the report at {k}"));
    }
}

// ───────────── A MIDI file of many parts (as voices_owner_tests builds one) ─────────────

/// A Standard MIDI File of `n` one-line melodic tracks at 96 PPQ.
fn smf(n: usize) -> Vec<u8> {
    let mut f = b"MThd".to_vec();
    f.extend(6u32.to_be_bytes());
    f.extend(1u16.to_be_bytes());
    f.extend((n as u16).to_be_bytes());
    f.extend(96u16.to_be_bytes());
    for t in 0..n {
        let name = format!("Part {}", t + 1);
        let mut ev = vec![0x00, 0xFF, 0x03, name.len() as u8];
        ev.extend(name.as_bytes());
        let ch = (t % 9) as u8;
        for i in 0..16u32 {
            let p = 60 + ((i + t as u32) % 12) as u8;
            ev.extend(var(0));
            ev.extend([0x90 | ch, p, 100]);
            ev.extend(var(96));
            ev.extend([0x80 | ch, p, 0]);
        }
        ev.extend([0x00, 0xFF, 0x2F, 0x00]);
        f.extend(b"MTrk");
        f.extend((ev.len() as u32).to_be_bytes());
        f.extend(ev);
    }
    f
}

#[test]
fn a_voice_table_of_30_parts_scrolls_and_keeps_import_in_a_720_px_window() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let plan = ui::midi_tracks::plan(&ui::midi::parse(&smf(30)).expect("the test file parses"));
    assert_eq!(plan.len(), 30, "30 parts");
    let assign = ui::voices::Assignment::new(&plan, ui::state::Target::Nes2A03, &[]);
    for k in [1.0, 1.5] {
        let mut app = App::new(1366.0, 720.0, k);
        app.s.voice_table.set(Some(ui::views::voice_table::VoiceTable { name: "thirty.mid".into(), assign: assign.clone() }));
        app.send(AppEvent::Tick);
        let what = format!("30 parts at {k}");
        app.inside(ui::views::voice_table::PANEL, &what);
        app.inside("voice-import-key", &what);
        app.inside("voice-cancel-key", &what);
        let (_, _, view) = app.span(ui::views::voice_table::SCROLL);
        let (_, _, body) = app.span(ui::views::voice_table::BODY);
        assert!(body > view + 1.0, "{what}: the rows scroll ({body} in {view})");
        let (_, go_bottom, _) = app.span("voice-import-key");
        let (_, panel_bottom, _) = app.span(ui::views::voice_table::PANEL);
        near(panel_bottom - go_bottom, 16.0, &format!("{what}: under the buttons"));
    }
}
