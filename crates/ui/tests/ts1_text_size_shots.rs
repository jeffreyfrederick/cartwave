//! TS1 (Run 21): the stylesheet's text sizes. Stills of every screen that
//! shows stylesheet text, drawn by the app without a window, at 100 % and
//! 150 %, in the start window (1440 × 920) and the smallest (1248 × 720),
//! and beside each still the size every stylesheet text class draws at
//! (`<scene>-<scale>.tsv`: selector, font size in app px, how many views).
//! Written only when `TS1_SHOTS` names a folder; `TS1_TAG` is a word in the
//! file names ("before", "after"). The file builds on main too, so the same
//! code takes the before and the after.

mod common;

use ui::shortcuts::Action;
use ui::state::{Arrangement, Target, TICKS_PER_BAR};
use ui::views::export_dialog::{Choice, Pick};
use ui::views::modal::{Modal, SettingsTab};
use ui::{AppEvent, AppState, Signals};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

/// Every stylesheet rule with a `font-size`: (the selector, its last class
/// or the class its descendant rule starts from, the descendant kind).
const SELECTORS: [(&str, &str, &str); 54] = [
    ("notice-text", "notice-text", ""),
    ("section-title", "section-title", ""),
    ("field-label", "field-label", ""),
    ("export-label", "export-label", ""),
    ("export-status", "export-status", ""),
    ("export-title", "export-title", ""),
    ("export-card-name", "export-card-name", ""),
    ("export-card-line", "export-card-line", ""),
    ("export-status-row .export-status", "export-status-row", "export-status"),
    ("export-mark", "export-mark", ""),
    ("btn label", "btn", "label"),
    ("field textbox", "field", "any"),
    ("mono-info", "mono-info", ""),
    ("browser-title", "browser-title", ""),
    ("browser-hint", "browser-hint", ""),
    ("browser-info", "browser-info", ""),
    ("modal-label", "modal-label", ""),
    ("modal-note", "modal-note", ""),
    ("modal-title", "modal-title", ""),
    ("sheet-name", "sheet-name", ""),
    ("sheet-keys", "sheet-keys", ""),
    ("rename-field", "rename-field", ""),
    ("clip-name", "clip-name", ""),
    ("np-title", "np-title", ""),
    ("np-sub", "np-sub", ""),
    ("np-opt-title", "np-opt-title", ""),
    ("np-opt-says", "np-opt-says", ""),
    ("np-head", "np-head", ""),
    ("np-part", "np-part", ""),
    ("np-voice", "np-voice", ""),
    ("np-starts", "np-starts", ""),
    ("np-small", "np-small", ""),
    ("np-style-says", "np-style-says", ""),
    ("np-style-name", "np-style-name", ""),
    ("restore-text", "restore-text", ""),
    ("voice-title", "voice-title", ""),
    ("voice-sub", "voice-sub", ""),
    ("voice-row label", "voice-row", "label"),
    ("voice-row .section-title", "voice-row", "section-title"),
    ("voice-menu-face .voice-amber", "voice-menu-face", "voice-amber"),
    ("voice-menu-face .voice-caret", "voice-menu-face", "voice-caret"),
    ("report-rule", "report-rule", ""),
    ("report-where", "report-where", ""),
    ("report-msg", "report-msg", ""),
    ("nes-banner-text", "nes-banner-text", ""),
    ("nes-banner-count", "nes-banner-count", ""),
    ("fix-title", "fix-title", ""),
    ("fix-sub", "fix-sub", ""),
    ("fix-part", "fix-part", ""),
    ("fix-where", "fix-where", ""),
    ("fix-why", "fix-why", ""),
    ("fix-says", "fix-says", ""),
    ("fix-opt-text", "fix-opt-text", ""),
    (":root (the window)", "", "root"),
];

struct App {
    cx: BackendContext,
    ev: EventManager,
    s: Signals,
    scale: f32,
    w: f32,
    h: f32,
}

impl App {
    fn new(dir: &std::path::Path, w: f32, h: f32, scale: f32) -> App {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("settings.json"), "{ \"new_project\": \"nes\" }").unwrap();
        let cx = ui::headless::app();
        let s = cx.data::<AppState>().s;
        let mut cx = BackendContext::new(cx);
        cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(w as u32, h as u32), 1.0);
        cx.set_scale_factor(scale as f64);
        cx.set_window_size(Entity::root(), w * scale, h * scale);
        let mut app = App { cx, ev: EventManager::new(), s, scale, w, h };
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

    /// The size each selector's views draw at: "selector\tpx\tcount" lines.
    fn sizes(&mut self) -> String {
        let s = self.scale;
        let c = self.cx.context();
        let tree = c.tree.clone();
        let all: Vec<Entity> = (&tree).into_iter().collect();
        let mut found: Vec<(&str, Vec<Entity>)> = Vec::new();
        let e = EventContext::new(c);
        for (name, class, kind) in SELECTORS {
            let roots = if kind == "root" { vec![Entity::root()] } else { e.get_entities_by_class(class) };
            let views: Vec<Entity> = match kind {
                "" | "root" => roots.clone(),
                "label" | "any" => all
                    .iter()
                    .copied()
                    .filter(|v| !roots.contains(v) && v.parent_iter(&tree).any(|p| roots.contains(&p)))
                    .filter(|v| kind == "any" || e.get_view_with::<Label>(*v).is_some())
                    .collect(),
                sub => {
                    let subs = e.get_entities_by_class(sub);
                    subs.into_iter().filter(|v| v.parent_iter(&tree).any(|p| roots.contains(&p) && p != *v)).collect()
                }
            };
            found.push((name, views));
        }
        let mut out = String::new();
        for (name, views) in found {
            let mut px: Vec<(f32, usize)> = Vec::new();
            for v in views {
                let f = (EventContext::new_with_current(c, v).font_size() / s * 2.0).round() / 2.0;
                match px.iter_mut().find(|p| p.0 == f) {
                    Some(p) => p.1 += 1,
                    None => px.push((f, 1)),
                }
            }
            for (f, n) in px {
                out += &format!("{name}\t{f}\t{n}\n");
            }
        }
        out
    }

    fn shot(&mut self, out: &std::path::Path, name: &str) {
        self.cx.needs_refresh(Entity::root());
        self.frame();
        self.frame();
        let (pw, ph) = ((self.w * self.scale) as i32, (self.h * self.scale) as i32);
        let mut a = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
        let mut b = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
        self.cx.draw(Entity::root(), &mut a, &mut b);
        let png = a.image_snapshot().encode(None, vg::EncodedImageFormat::PNG, None).unwrap();
        std::fs::write(out.join(format!("{name}.png")), png.as_bytes()).unwrap();
        let sizes = self.sizes();
        std::fs::write(out.join(format!("{name}.tsv")), sizes).unwrap();
    }
}

/// A song the checker has something to say about: a chord on Pulse 1 and a
/// too-low triangle note, Famicom + VRC6 (alignment.rs's).
fn fixable(app: &mut App) {
    app.send(AppEvent::SetProfile(Target::FamicomVrc6));
    let note = |id: u32, pitch: u8| ui::notes::Note { id, start: 0, len: 480, pitch, volume: None, fx: Default::default() };
    app.s.arrangement.update(|a| {
        *a = Arrangement::empty();
        let id = a.add_clip(0, TICKS_PER_BAR, TICKS_PER_BAR);
        let c = a.clip_mut(id).unwrap();
        c.notes = vec![note(1, 60), note(2, 64), note(3, 67)];
        c.next_note_id = 4;
        let id = a.add_clip(2, 0, TICKS_PER_BAR);
        let c = a.clip_mut(id).unwrap();
        c.notes = vec![note(1, 20)];
        c.next_note_id = 2;
    });
    app.send(AppEvent::Commit);
    app.send(AppEvent::Tick);
}

/// A MIDI file with more parts than the NES has voices (the voice table asks).
fn seven_parts(path: &std::path::Path) {
    let part = |name: &str, ch: u8, pitches: &[u8]| {
        let notes: Vec<(u32, u32, u8)> = (0..16).map(|i| (0, 480, pitches[i % pitches.len()])).collect();
        let mut ev = vec![(0, common::name(name))];
        ev.extend(common::melody(ch, &notes));
        common::trk(&ev)
    };
    let tracks = [
        common::trk(&[(0, common::tempo(120.0))]),
        part("Lead", 0, &[76, 79]),
        part("Counter", 1, &[67, 69]),
        part("Bass", 2, &[36, 43]),
        part("Organ", 3, &[60, 64]),
        part("Flute", 4, &[62, 65]),
        part("Drums", 9, &[36, 38]),
        part("Snare", 9, &[38]),
    ];
    std::fs::write(path, common::smf(1, 480, &tracks)).unwrap();
}

fn first_clip(app: &App) -> u32 {
    app.s.arrangement.with_untracked(|a| a.clips.iter().filter(|c| !c.notes.is_empty()).map(|c| c.id).min()).expect("a clip")
}

type Setup = fn(&mut App, &std::path::Path);

fn scenes() -> Vec<(&'static str, Setup)> {
    vec![
        ("arrangement", |_, _| {}),
        ("browser-closed", |app, _| {
            if app.s.browser_open.get_untracked() {
                app.send(AppEvent::ToggleBrowser);
            }
        }),
        ("clip-selected", |app, _| {
            let id = first_clip(app);
            app.s.arrangement.update(|a| a.selection = vec![id]);
            app.send(AppEvent::ShowDevice);
            app.send(AppEvent::Tick);
        }),
        ("piano-roll", |app, _| {
            let id = first_clip(app);
            app.send(AppEvent::OpenPiano(id));
        }),
        ("devices-nes-banner", |app, _| {
            fixable(app);
            app.s.arrangement.update(|a| a.track_sel = vec![0]);
            app.send(AppEvent::ShowDevice);
            app.send(AppEvent::Tick);
        }),
        ("mixer", |app, _| {
            fixable(app);
            app.send(AppEvent::ShowMixer(true));
        }),
        ("rename", |app, _| {
            let id = first_clip(app);
            app.send(AppEvent::OpenRename(ui::edit::RenameTarget::Clip(id)));
        }),
        ("settings-audio", |app, _| app.send(AppEvent::OpenModal(Modal::Settings(SettingsTab::Audio)))),
        ("settings-display", |app, _| app.send(AppEvent::OpenModal(Modal::Settings(SettingsTab::Display)))),
        ("settings-look", |app, _| app.send(AppEvent::OpenModal(Modal::Settings(SettingsTab::LookAndFeel)))),
        ("settings-editing", |app, _| app.send(AppEvent::OpenModal(Modal::Settings(SettingsTab::Editing)))),
        ("settings-files", |app, _| app.send(AppEvent::OpenModal(Modal::Settings(SettingsTab::Files)))),
        ("project-settings", |app, _| app.send(AppEvent::OpenModal(Modal::ProjectSettings))),
        ("about", |app, _| app.send(AppEvent::OpenModal(Modal::About))),
        ("shortcuts", |app, _| app.send(AppEvent::OpenModal(Modal::Shortcuts))),
        ("new-project", |app, _| {
            app.send(AppEvent::FirstStart);
            app.send(AppEvent::Tick);
        }),
        ("export", |app, _| app.send(AppEvent::ExportWav)),
        ("export-game-more", |app, _| {
            app.send(AppEvent::ExportWav);
            app.send(AppEvent::ExportPick(Pick::Choice(Choice::Game)));
            app.send(AppEvent::ExportPick(Pick::More));
        }),
        ("fix-list", |app, _| {
            fixable(app);
            app.send(AppEvent::FixOpen);
        }),
        ("checker-report", |app, _| {
            fixable(app);
            app.s.report_open.set(true);
            app.send(AppEvent::Tick);
        }),
        ("restore", |app, _| {
            app.s.recovery_offer.set(true);
            app.send(AppEvent::Tick);
        }),
        ("voice-table", |app, dir| {
            let path = dir.with_extension("mid");
            seven_parts(&path);
            app.send(AppEvent::Run(Action::New));
            app.send(AppEvent::NewProjectFromMidi(path));
        }),
    ]
}

#[test]
fn text_size_stills() {
    let Some(out) = std::env::var_os("TS1_SHOTS") else { return };
    let out = std::path::PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    let tag = std::env::var("TS1_TAG").unwrap_or_else(|_| "shot".into());
    let only = std::env::var("TS1_ONLY").unwrap_or_default();
    // A fixed folder: its path shows in Settings ▸ Files and the voice table,
    // so the before and after stills match.
    let dir = std::env::temp_dir().join("cartwave-ts1-shots");
    std::env::set_var("CARTWAVE_DATA_DIR", &dir);
    std::env::set_var("CARTWAVE_AUDIO", "0");
    for (scene, setup) in scenes() {
        if !only.is_empty() && !only.split(',').any(|o| o == scene) {
            continue;
        }
        for (w, h) in [(1440.0f32, 920.0f32), (1248.0, 720.0)] {
            for scale in [1.0f32, 1.5] {
                let mut app = App::new(&dir, w, h, scale);
                setup(&mut app, &dir);
                app.send(AppEvent::Tick);
                app.shot(&out, &format!("{scene}-{}x{}-{}-{tag}", w as u32, h as u32, (scale * 100.0) as u32));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
