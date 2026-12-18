//! RC1 (batch 6 spec §1.1, §1.2; d-2026-12-13-8): the whole app, without a
//! window, with the in-process stand-in MIDI source (`midi_in::StandIn`):
//! Settings ▸ MIDI lists the ports after Audio, a port switched off is saved
//! by name and stays off at the next start, a note lights the display's
//! MIDI light for a moment, an older settings file reads with every port on,
//! and the top bar's minimum width stays at or under 1280 px. No test opens
//! a real MIDI port (SF1). With `RC1_SHOTS=<folder>` it also writes stills
//! of Settings ▸ MIDI and the top bar (lit and not), at 100 % and 150 %.

use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

use ui::file::Settings;
use ui::midi_in::{self, StandIn};
use ui::views::modal::{Modal, Set, SettingsTab};
use ui::{AppEvent, AppState, Signals};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

const W: f32 = 1440.0;
const H: f32 = 920.0;

/// One app at a time: they share the data folder and the stand-in.
static ONE: Mutex<()> = Mutex::new(());

fn data_dir() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("cartwave-rc1-{}", std::process::id()))
}

struct App {
    cx: BackendContext,
    ev: EventManager,
    s: Signals,
    scale: f32,
}

impl App {
    /// The app as it starts with `settings` as its settings file and `midi`
    /// as its MIDI source.
    fn new(settings: Option<&str>, midi: &StandIn, scale: f32) -> App {
        static ENV: Once = Once::new();
        ENV.call_once(|| std::env::set_var("CARTWAVE_DATA_DIR", data_dir()));
        let dir = data_dir();
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(t) = settings {
            std::fs::write(dir.join("settings.json"), t).unwrap();
        }
        midi_in::use_stand_in(Some(midi.clone()));
        let cx = ui::headless::app();
        midi_in::use_stand_in(None);
        let s = cx.data::<AppState>().s;
        let mut cx = BackendContext::new(cx);
        cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(W as u32, H as u32), 1.0);
        cx.set_scale_factor(scale as f64);
        cx.set_window_size(Entity::root(), W * scale, H * scale);
        let mut app = App { cx, ev: EventManager::new(), s, scale };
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

    /// Ticks until `done` holds for what the app shows of the ports.
    fn until(&mut self, what: &str, done: impl Fn(&midi_in::Shown) -> bool) {
        let t0 = Instant::now();
        loop {
            self.send(AppEvent::Tick);
            if self.s.midi.with_untracked(&done) {
                return;
            }
            assert!(t0.elapsed() < Duration::from_secs(10), "{what}: {:?}", self.s.midi.get_untracked());
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn saved(&self) -> Settings {
        ui::file::settings_from_str(&std::fs::read_to_string(data_dir().join("settings.json")).unwrap()).unwrap()
    }

    /// The window drawn, cropped to `h` logical px from the top.
    fn png(&mut self, h: f32) -> Vec<u8> {
        self.cx.needs_refresh(Entity::root());
        self.frame();
        let (pw, ph) = ((W * self.scale) as i32, (H * self.scale) as i32);
        let mut a = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
        let mut b = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
        self.cx.draw(Entity::root(), &mut a, &mut b);
        let img = a.image_snapshot_with_bounds(vg::IRect::from_wh(pw, (h * self.scale) as i32)).unwrap();
        img.encode(None, vg::EncodedImageFormat::PNG, None).unwrap().as_bytes().to_vec()
    }
}

fn row<'a>(m: &'a midi_in::Shown, name: &str) -> Option<&'a midi_in::PortRow> {
    m.rows.iter().find(|r| r.name == name)
}

#[test]
fn the_midi_tab_comes_after_audio() {
    assert_eq!(&SettingsTab::ALL[..3], &[SettingsTab::Audio, SettingsTab::Midi, SettingsTab::Display]);
}

#[test]
fn a_port_switched_off_is_saved_by_name_and_stays_off_at_the_next_start() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let midi = StandIn::new();
    midi.plug("Stand-in Keyboard 49");
    midi.plug("Stand-in Through");
    let mut app = App::new(None, &midi, 1.0);
    app.send(AppEvent::OpenModal(Modal::Settings(SettingsTab::Midi)));
    // New ports are switched on and open (spec §1.1).
    app.until("both open", |m| m.rows.len() == 2 && m.rows.iter().all(|r| r.on && r.open));
    assert_eq!(midi.open_count("Stand-in Through"), 1);
    app.send(AppEvent::SetSetting(Set::MidiPort("Stand-in Through".into(), false)));
    app.until("Through off", |m| row(m, "Stand-in Through").is_some_and(|r| !r.on && !r.open));
    assert_eq!(midi.open_count("Stand-in Through"), 0);
    assert_eq!(app.saved().midi_ports_off, vec!["Stand-in Through".to_string()]);
    assert_eq!(midi.open_count("Stand-in Keyboard 49"), 1, "the other port plays on");
    let text = std::fs::read_to_string(data_dir().join("settings.json")).unwrap();
    drop(app);
    assert_eq!(midi.open_count("Stand-in Keyboard 49"), 0, "quitting closes the ports");

    // The next start keeps it off; switched on again, it opens and the name
    // leaves the file.
    let mut app = App::new(Some(&text), &midi, 1.0);
    app.until("listed", |m| m.rows.len() == 2 && row(m, "Stand-in Keyboard 49").is_some_and(|r| r.open));
    assert!(app.s.midi.with_untracked(|m| row(m, "Stand-in Through").is_some_and(|r| !r.on && !r.open)));
    assert_eq!(midi.times_opened("Stand-in Through"), 1, "not opened at this start");
    app.send(AppEvent::SetSetting(Set::MidiPort("Stand-in Through".into(), true)));
    app.until("Through on", |m| row(m, "Stand-in Through").is_some_and(|r| r.on && r.open));
    assert!(app.saved().midi_ports_off.is_empty());
}

/// The list follows plugging and unplugging in a running app. The timing
/// (the next reading of the list, every second) is proved in readings, not
/// wall time, in `midi_in_tests`; here only that it happens.
#[test]
fn a_keyboard_plugged_in_while_the_app_runs_shows_in_the_list() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let midi = StandIn::new();
    let mut app = App::new(None, &midi, 1.0);
    app.send(AppEvent::OpenModal(Modal::Settings(SettingsTab::Midi)));
    app.send(AppEvent::Tick);
    assert!(app.s.midi.with_untracked(|m| m.rows.is_empty()));
    midi.plug("Stand-in Keyboard 49");
    app.until("plugged", |m| row(m, "Stand-in Keyboard 49").is_some_and(|r| r.open));
    midi.unplug("Stand-in Keyboard 49");
    app.until("unplugged", |m| m.rows.is_empty());
    assert_eq!(midi.open_count("Stand-in Keyboard 49"), 0);
}

#[test]
fn a_note_lights_the_displays_midi_light_for_a_moment() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let midi = StandIn::new();
    midi.plug("Stand-in Keyboard 49");
    let mut app = App::new(None, &midi, 1.0);
    app.until("open", |m| row(m, "Stand-in Keyboard 49").is_some_and(|r| r.open));
    assert!(!ui::views::topbar::DisplayText::of(&app.s).midi);
    assert_eq!(midi.send("Stand-in Keyboard 49", 0, &[0x90, 60, 100]), 1);
    app.send(AppEvent::Tick);
    assert!(app.s.midi.with_untracked(|m| m.note && m.lit_by_name("Stand-in Keyboard 49")));
    assert!(ui::views::topbar::DisplayText::of(&app.s).midi);
    std::thread::sleep(midi_in::LIGHT + Duration::from_millis(20));
    app.send(AppEvent::Tick);
    assert!(!ui::views::topbar::DisplayText::of(&app.s).midi, "out again");
}

#[test]
fn an_older_settings_file_reads_with_every_port_on() {
    let s = ui::file::settings_from_str("{ \"sample_rate\": 44100 }").unwrap();
    assert!(s.midi_ports_off.is_empty());
    assert_eq!(Settings::default().midi_ports_off, Vec::<String>::new());
    // And the field round-trips.
    let s = Settings { midi_ports_off: vec!["A".into(), "B".into()], ..Settings::default() };
    let back = ui::file::settings_from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(back.midi_ports_off, s.midi_ports_off);
}

#[test]
fn the_top_bar_keeps_its_minimum_width() {
    // MT5's ceiling: the MIDI light lives inside the display's indicator
    // cell, so nothing in the bar grows.
    // The window's minimum width is the bar's (barfit_tests).
    assert_eq!(ui::MIN_WINDOW_SIZE.0, 1248);
    assert_eq!(ui::views::topbar::CELL_W[0], 72.0);
    assert_eq!(ui::theme::tokens::DISPLAY_W, 624.0);
}

#[test]
fn stills() {
    let Some(out) = std::env::var_os("RC1_SHOTS") else { return };
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let out = std::path::PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    for scale in [1.0f32, 1.5] {
        let pct = (scale * 100.0) as u32;
        let midi = StandIn::new();
        midi.plug("Stand-in Keyboard 49");
        midi.plug("Stand-in MIDI Interface (port 1)");
        midi.plug("Midi Through Port-0");
        let mut app = App::new(Some("{ \"midi_ports_off\": [\"Midi Through Port-0\"] }"), &midi, scale);
        app.until("listed", |m| m.rows.len() == 3 && m.rows.iter().filter(|r| r.open).count() == 2);
        std::fs::write(out.join(format!("top-bar-midi-off-{pct}.png")), app.png(140.0)).unwrap();
        midi.send("Stand-in Keyboard 49", 0, &[0x90, 60, 100]);
        app.send(AppEvent::Tick);
        std::fs::write(out.join(format!("top-bar-midi-lit-{pct}.png")), app.png(140.0)).unwrap();
        app.send(AppEvent::OpenModal(Modal::Settings(SettingsTab::Midi)));
        midi.send("Stand-in Keyboard 49", 0, &[0x90, 62, 100]);
        app.send(AppEvent::Tick);
        std::fs::write(out.join(format!("settings-midi-{pct}.png")), app.png(H)).unwrap();
        drop(app);
        // No ports at all.
        let none = StandIn::new();
        let mut app = App::new(None, &none, scale);
        app.send(AppEvent::OpenModal(Modal::Settings(SettingsTab::Midi)));
        app.send(AppEvent::Tick);
        std::fs::write(out.join(format!("settings-midi-none-{pct}.png")), app.png(H)).unwrap();
        app.send(AppEvent::OpenModal(Modal::Settings(SettingsTab::Audio)));
        std::fs::write(out.join(format!("settings-audio-{pct}.png")), app.png(H)).unwrap();
    }
}
