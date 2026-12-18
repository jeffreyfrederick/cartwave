//! RC3: the Computer MIDI Keyboard on the whole headless app: Settings ▸
//! MIDI's row and M switch it, a key lights the display's MIDI light, the
//! shortcut sheet lists its keys, and the top bar keeps its minimum width.
//! No MIDI port and no audio device (no stand-in: the app has no MIDI
//! source). With `RC3_SHOTS=<folder>` it also writes stills at 100 % and 150 %.

use std::sync::{Mutex, Once};

use ui::shortcuts::Action;
use ui::views::modal::{Modal, SettingsTab};
use ui::{AppEvent, AppState, Signals};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

const W: f32 = 1440.0;
const H: f32 = 920.0;

/// One app at a time: they share the data folder.
static ONE: Mutex<()> = Mutex::new(());

fn data_dir() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("cartwave-rc3-{}", std::process::id()))
}

struct App {
    cx: BackendContext,
    ev: EventManager,
    s: Signals,
    scale: f32,
}

impl App {
    fn new(scale: f32) -> App {
        static ENV: Once = Once::new();
        ENV.call_once(|| std::env::set_var("CARTWAVE_DATA_DIR", data_dir()));
        let dir = data_dir();
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cx = ui::headless::app();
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

    fn key(&mut self, we: WindowEvent) {
        self.cx.emit_window_event(Entity::root(), we);
        self.frame();
    }

    fn on(&self) -> bool {
        self.s.computer_keys.get_untracked()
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

fn letter(c: char) -> Key {
    Key::Character(c.to_string())
}

/// Settings ▸ MIDI's On / Off and M (the View menu's command) switch the
/// same keyboard, and it starts off.
#[test]
fn settings_and_m_switch_the_same_keyboard() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::new(1.0);
    assert!(!app.on(), "off at first");
    app.send(AppEvent::OpenModal(Modal::Settings(SettingsTab::Midi)));
    app.send(AppEvent::ComputerKeys(true));
    assert!(app.on());
    app.send(AppEvent::ComputerKeys(true));
    assert!(app.on(), "On again keeps it on");
    app.send(AppEvent::Run(Action::ComputerKeyboard));
    assert!(!app.on(), "M (the View menu's command) turns it off");
    app.send(AppEvent::Run(Action::ComputerKeyboard));
    assert!(app.on());
    app.send(AppEvent::ComputerKeys(false));
    assert!(!app.on());
}

/// A key lights the display's MIDI light with no MIDI port at all.
#[test]
fn a_key_lights_the_midi_light_without_a_port() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::new(1.0);
    app.send(AppEvent::ComputerKeys(true));
    assert!(!app.s.midi.with_untracked(|m| m.note));
    app.key(WindowEvent::KeyDown(Code::KeyA, Some(letter('a'))));
    app.send(AppEvent::Tick);
    assert!(app.s.midi.with_untracked(|m| m.note), "lit");
    assert!(app.s.midi.with_untracked(|m| m.rows.is_empty()), "no port");
    app.key(WindowEvent::KeyUp(Code::KeyA, Some(letter('a'))));
}

/// Help ▸ Keyboard Shortcuts lists M and the keyboard's keys in a group of
/// their own.
#[test]
fn the_sheet_lists_the_keyboard() {
    let sheet = ui::shortcuts::sheet(false);
    let (_, rows) = sheet.iter().find(|(g, _)| *g == "Computer MIDI Keyboard").expect("the group");
    let keys: Vec<&str> = rows.iter().map(|(_, k)| k.as_str()).collect();
    assert_eq!(keys, ["M", "A, S, D, F, G, H, J, K", "W, E, T, Y, U", "Z", "X", "C", "V"]);
}

/// The top bar didn't grow: the keyboard has no key in it (its light is the
/// display's MIDI light).
#[test]
fn the_top_bar_keeps_its_minimum_width() {
    assert_eq!(ui::MIN_WINDOW_SIZE.0, 1248);
    assert!(ui::MIN_WINDOW_SIZE.0 <= 1280);
    assert_eq!(ui::views::topbar::CELL_W[0], 72.0);
    assert_eq!(ui::theme::tokens::DISPLAY_W, 624.0);
}

/// Stills for the report (only with `RC3_SHOTS`).
#[test]
fn stills() {
    let Some(out) = std::env::var_os("RC3_SHOTS") else { return };
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let out = std::path::PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    for scale in [1.0f32, 1.5] {
        let pct = (scale * 100.0) as u32;
        let mut app = App::new(scale);
        app.send(AppEvent::OpenModal(Modal::Settings(SettingsTab::Midi)));
        std::fs::write(out.join(format!("settings-midi-off-{pct}.png")), app.png(H)).unwrap();
        app.send(AppEvent::ComputerKeys(true));
        std::fs::write(out.join(format!("settings-midi-on-{pct}.png")), app.png(H)).unwrap();
        app.send(AppEvent::CloseModal);
        app.key(WindowEvent::KeyDown(Code::KeyA, Some(letter('a'))));
        app.send(AppEvent::Tick);
        std::fs::write(out.join(format!("top-bar-keys-lit-{pct}.png")), app.png(H)).unwrap();
        app.key(WindowEvent::KeyUp(Code::KeyA, Some(letter('a'))));
        app.send(AppEvent::OpenModal(Modal::Shortcuts));
        std::fs::write(out.join(format!("shortcuts-{pct}.png")), app.png(H)).unwrap();
        // Scrolled down to the keyboard's group.
        app.key(WindowEvent::MouseMove(720.0 * scale, 400.0 * scale));
        for _ in 0..80 {
            app.key(WindowEvent::MouseScroll(0.0, -1.0));
        }
        std::fs::write(out.join(format!("shortcuts-keys-{pct}.png")), app.png(H)).unwrap();
        // The View menu (Linux's in-window menu bar: F10, then → to View).
        app.send(AppEvent::CloseModal);
        if ui::menubar::SHOWN {
            app.key(WindowEvent::KeyDown(Code::F10, Some(Key::F10)));
            for _ in 0..3 {
                app.key(WindowEvent::KeyDown(Code::ArrowRight, Some(Key::ArrowRight)));
            }
            std::fs::write(out.join(format!("menu-view-{pct}.png")), app.png(H)).unwrap();
        }
    }
}
