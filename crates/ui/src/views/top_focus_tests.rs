//! NP12: the top bar's keyboard focus (Alt+0, Tab, Shift+Tab, Space, Enter,
//! Esc) on the real interface, and NP13: the export key in the smallest
//! window. The whole app is built with no window, sent real key and pointer
//! events and read back. Each app test runs in a process of its own, as
//! `arr_view_tests` (the model reads its folders from the environment).

use vizia::backend::BackendContext;
use vizia::events::EventManager;

use super::*;
use crate::parts::Side;
use crate::AppState;

const CHILD: &str = "CARTWAVE_TEST_TOP_FOCUS_CHILD";

fn in_child(test: &str) {
    let dir = std::env::temp_dir().join(format!("cartwave-{}-{}", test.replace("::", "-"), std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env("CARTWAVE_DATA_DIR", &dir)
        .env_remove("CARTWAVE_NO_AUTO_KEYS")
        .env(CHILD, "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success() && text.contains("1 passed"), "{text}");
}

fn is_child() -> bool {
    std::env::var_os(CHILD).is_some()
}

struct App {
    cx: BackendContext,
    ev: EventManager,
}

impl App {
    /// The app (the demo song, an NES project) in a `w` x `h` logical px
    /// window at display scale `scale`.
    fn open(w: f32, h: f32, scale: f32) -> App {
        let mut app = App { cx: BackendContext::new(crate::headless::app()), ev: EventManager::new() };
        app.cx.set_scale_factor(scale as f64);
        app.cx.set_window_size(Entity::root(), w * scale, h * scale);
        app.lay_out();
        // The model reads the window's size on its tick.
        app.send(crate::AppEvent::Tick);
        app.lay_out();
        app
    }

    fn flush(&mut self) {
        self.ev.flush_events(self.cx.context(), |_| {});
    }

    fn lay_out(&mut self) {
        for _ in 0..2 {
            self.cx.process_style_updates();
            self.cx.process_visual_updates();
            self.flush();
        }
    }

    fn send(&mut self, e: crate::AppEvent) {
        self.cx.with_current(Entity::root(), |cx| cx.emit(e));
        self.flush();
        self.lay_out();
    }

    fn window(&mut self, we: WindowEvent) {
        self.cx.emit_window_event(Entity::root(), we);
        self.flush();
    }

    fn press(&mut self, code: Code, k: Key, mods: Modifiers) {
        *self.cx.modifiers() = mods;
        self.window(WindowEvent::KeyDown(code, Some(k.clone())));
        self.window(WindowEvent::KeyUp(code, Some(k)));
        *self.cx.modifiers() = Modifiers::empty();
        self.flush();
        self.lay_out();
    }

    fn tab(&mut self, back: bool) {
        self.press(Code::Tab, Key::Tab, if back { Modifiers::SHIFT } else { Modifiers::empty() });
    }

    fn state<R>(&mut self, f: impl FnOnce(&AppState) -> R) -> R {
        f(self.cx.context().data::<AppState>())
    }

    fn entity(&mut self, id: &str) -> Entity {
        let c = self.cx.context();
        EventContext::new(c).resolve_entity_identifier(id).unwrap_or_else(|| panic!("{id} is built"))
    }

    /// The id of the view with the keyboard focus ("window" for the root).
    fn focus(&mut self) -> String {
        let f = self.cx.focused();
        if f == Entity::root() {
            return "window".into();
        }
        let ids = ["key-arrangement", "key-mixer", "key-play", "key-stop", "key-record", "key-loop", "key-auto-arm", "key-re-enable", "key-lock-envelopes", "key-tap", "key-export", "side-switch"];
        ids.iter().find(|id| self.entity(id) == f).map_or("other".into(), |id| id.to_string())
    }

    /// The ids of the views that draw the focus ring now.
    fn rings(&mut self) -> Vec<&'static str> {
        use super::super::{side_switch::SideSwitch, topbar::TopKeyView};
        let c = self.cx.context();
        let all: Vec<Entity> = (&c.tree).into_iter().collect();
        let ecx = EventContext::new(c);
        let mut out = Vec::new();
        for e in all {
            if let Some(k) = ecx.get_view_with::<TopKeyView>(e) {
                if k.ring {
                    out.push("key");
                }
            }
            if ecx.get_view_with::<SideSwitch>(e).is_some_and(|v| v.ring) {
                out.push("side-switch");
            }
        }
        out
    }

    fn bounds(&mut self, id: &str) -> BoundingBox {
        let e = self.entity(id);
        self.cx.cache().get_bounds(e)
    }

    /// The bounds of the first view of type `V`.
    fn bounds_of<V: View>(&mut self) -> BoundingBox {
        let c = self.cx.context();
        let all: Vec<Entity> = (&c.tree).into_iter().collect();
        let ecx = EventContext::new(c);
        let e = all.into_iter().find(|e| ecx.get_view_with::<V>(*e).is_some()).expect("the view is built");
        self.cx.cache().get_bounds(e)
    }

    fn click(&mut self, (x, y): (f32, f32)) {
        self.window(WindowEvent::MouseMove(x, y));
        self.window(WindowEvent::MouseDown(MouseButton::Left));
        self.window(WindowEvent::MouseUp(MouseButton::Left));
        self.lay_out();
    }

    fn mixer(&mut self) -> bool {
        self.state(|s| s.s.view_mixer.get_untracked())
    }

    fn side(&mut self) -> Side {
        self.state(|s| s.s.side.get_untracked())
    }
}

fn alt0(app: &mut App) {
    app.press(Code::Digit0, Key::Character("0".into()), Modifiers::ALT);
}

#[test]
fn the_order_is_reading_order_and_skips_what_cant_be_used() {
    use TopKey::*;
    let keys = |o: &[BarStop]| o.iter().map(|s| s.id()).collect::<Vec<_>>();
    let full = order(true, true, true);
    assert_eq!(
        keys(&full),
        ["key-arrangement", "key-mixer", "key-play", "key-stop", "key-record", "key-loop", "key-auto-arm", "key-re-enable", "key-lock-envelopes", "key-tap", "key-export", "side-switch"],
        "Record is a stop since RC5 (it was greyed and skipped before recording)"
    );
    assert!(!order(false, false, false).iter().any(|s| matches!(s, BarStop::Key(AutoArm | Export) | BarStop::Switch)), "only what the bar shows");
    // Tab wraps round inside the bar; Shift+Tab from the first is the last.
    assert_eq!(step(&full, Some(BarStop::Switch), false), BarStop::Key(Arrangement));
    assert_eq!(step(&full, Some(BarStop::Key(Arrangement)), true), BarStop::Switch);
    assert_eq!(step(&full, Some(BarStop::Key(Loop)), false), BarStop::Key(AutoArm));
    assert_eq!(step(&full, None, false), BarStop::Key(Arrangement));
    assert_eq!(step(&full, None, true), BarStop::Switch);
    // A stop that went (the export key in a narrower bar) starts again at the first.
    assert_eq!(step(&order(true, false, true), Some(BarStop::Key(Export)), false), BarStop::Key(Arrangement));
}

#[test]
fn alt_0_and_tab_reach_the_switch_and_space_and_enter_flip_it() {
    in_child("views::top_focus::tests::keys_in_their_own_process");
}

#[test]
fn a_click_or_esc_gives_tab_its_view_meaning_back() {
    in_child("views::top_focus::tests::leaving_in_its_own_process");
}

#[test]
fn the_smallest_window_keeps_the_export_key_at_100_and_200_percent() {
    in_child("views::top_focus::tests::export_key_in_its_own_process");
}

#[test]
fn keys_in_their_own_process() {
    if !is_child() {
        return;
    }
    let mut app = App::open(1440.0, 920.0, 1.0);
    let first = app.side();
    let other = if first == Side::Studio { Side::Nes } else { Side::Studio };
    assert_eq!(app.focus(), "window", "setup");
    alt0(&mut app);
    assert_eq!(app.focus(), "key-arrangement", "Alt+0: the top bar's first control");
    assert_eq!(app.rings(), ["key"], "and only it draws the ring");
    let want = ["key-mixer", "key-play", "key-stop", "key-record", "key-loop", "key-auto-arm", "key-re-enable", "key-lock-envelopes", "key-tap", "key-export", "side-switch"];
    for id in want {
        app.tab(false);
        assert_eq!(app.focus(), id, "Tab walks the bar in reading order");
        assert_eq!(app.rings().len(), 1, "one ring at a time ({id})");
    }
    assert_eq!(app.rings(), ["side-switch"]);
    assert!(!app.mixer(), "Tab in the bar moves the focus: it never switched the view");
    // Space flips the focused switch, Enter flips it back; the focus stays.
    app.press(Code::Space, Key::Character(" ".into()), Modifiers::empty());
    assert_eq!(app.side(), other, "Space on the switch flips it");
    assert!(!app.state(|s| s.s.transport.with_untracked(|t| t.playing)), "Space pressed the switch: it didn't play");
    app.press(Code::Enter, Key::Enter, Modifiers::empty());
    assert_eq!(app.side(), first, "Enter on the switch flips it back");
    assert_eq!(app.focus(), "side-switch");
    // A key pressed from the keyboard keeps the focus (Loop twice: as it was).
    app.tab(true);
    app.tab(true);
    app.tab(true);
    app.tab(true);
    app.tab(true);
    app.tab(true);
    assert_eq!(app.focus(), "key-loop");
    let looping = app.state(|s| s.s.loop_on.get_untracked());
    app.press(Code::Enter, Key::Enter, Modifiers::empty());
    assert_ne!(app.state(|s| s.s.loop_on.get_untracked()), looping, "Enter on Loop: toggled");
    app.press(Code::Space, Key::Character(" ".into()), Modifiers::empty());
    assert_eq!(app.state(|s| s.s.loop_on.get_untracked()), looping, "Space on Loop: back");
    assert_eq!(app.focus(), "key-loop", "Loop keeps the focus");
    for _ in 0..6 {
        app.tab(false);
    }
    assert_eq!(app.focus(), "side-switch");
    // Wraps round both ways.
    app.tab(false);
    assert_eq!(app.focus(), "key-arrangement", "Tab after the last: the first");
    app.tab(true);
    assert_eq!(app.focus(), "side-switch", "Shift+Tab from the first: the last");
    app.tab(true);
    assert_eq!(app.focus(), "key-export");
    // Enter on a key does what its click does: the Mixer key shows the mixer.
    app.tab(false);
    app.tab(false);
    app.tab(false);
    assert_eq!(app.focus(), "key-mixer");
    app.press(Code::Enter, Key::Enter, Modifiers::empty());
    assert!(app.mixer(), "Enter on the Mixer key: the mixer");
    assert_eq!(app.focus(), "key-mixer", "the pressed key keeps the focus");
    app.tab(true);
    app.press(Code::Space, Key::Character(" ".into()), Modifiers::empty());
    assert!(!app.mixer(), "Space on the Arrangement key: the arrangement");
    // Esc leaves; Alt+0 comes back to the control the bar last had (Live).
    app.tab(false);
    app.press(Code::Escape, Key::Escape, Modifiers::empty());
    assert_eq!(app.focus(), "window");
    assert!(app.rings().is_empty(), "no ring once the keyboard left the bar");
    alt0(&mut app);
    assert_eq!(app.focus(), "key-mixer", "Alt+0 again: the last control it had");
}

#[test]
fn leaving_in_its_own_process() {
    if !is_child() {
        return;
    }
    let mut app = App::open(1440.0, 920.0, 1.0);
    // Before Alt+0, Tab is the view key it was (Live with Tab-moves-focus off).
    app.tab(false);
    assert!(app.mixer(), "Tab: the mixer");
    app.tab(false);
    assert!(!app.mixer(), "Tab again: the arrangement");
    alt0(&mut app);
    app.tab(false);
    assert_eq!(app.focus(), "key-mixer");
    // Esc: the keyboard is the window's again, and Tab switches the view.
    app.press(Code::Escape, Key::Escape, Modifiers::empty());
    app.tab(false);
    assert!(app.mixer(), "after Esc, Tab switches the view again");
    app.tab(false);
    assert!(!app.mixer());
    // A click in the lanes takes the focus and the ring away from the bar.
    alt0(&mut app);
    assert_eq!(app.focus(), "key-mixer");
    let b = app.bounds_of::<super::super::arrangement::Arrangement>();
    app.click((b.x + b.w * 0.5, b.y + b.h - 8.0));
    assert!(app.rings().is_empty(), "a click elsewhere: no ring");
    app.tab(false);
    assert!(app.mixer(), "after a click, Tab switches the view again");
    app.tab(false);
    // A click on a key itself (the pointer's way) never shows the ring.
    alt0(&mut app);
    let k = app.bounds("key-loop");
    app.click((k.x + k.w * 0.5, k.y + k.h * 0.5));
    assert!(app.rings().is_empty(), "a click on a key: no ring");
    // Shift+Tab with nothing focused is still Clip / Device (the piano roll's key).
    let id = app.state(|s| s.s.arrangement.with_untracked(|a| a.clips[0].id));
    app.state(|s| s.s.arrangement.update(|a| a.selection = vec![id]));
    assert!(!app.state(|s| s.s.piano_open.get_untracked()), "setup: no piano roll");
    app.tab(true);
    assert!(app.state(|s| s.s.piano_open.get_untracked()), "Shift+Tab: the selected clip in the piano roll, as before");
}

#[test]
fn export_key_in_its_own_process() {
    if !is_child() {
        return;
    }
    let (w, h) = (crate::MIN_WINDOW_SIZE.0 as f32, crate::MIN_WINDOW_SIZE.1 as f32);
    for scale in [1.0f32, 2.0] {
        let mut app = App::open(w, h, scale);
        let key = app.bounds("key-export");
        let tap = app.bounds("key-tap");
        let sw = app.bounds("side-switch");
        let (kx, kw, tx, tw) = (key.x / scale, key.w / scale, tap.x / scale, tap.w / scale);
        assert!((kw - 40.0).abs() < 0.6, "{scale}: the export key shows, whole: {key:?}");
        assert!(kx + kw <= w - 16.0 + 0.6, "{scale}: inside the bar's right padding: {kx} + {kw} in {w}");
        assert!(kx - (tx + tw) >= 12.0 - 0.6, "{scale}: 12 px or more after TAP: {} px", kx - (tx + tw));
        // AL1: the key's right edge lines up with the switch's under it.
        assert!(((kx + kw) - (sw.x + sw.w) / scale).abs() < 0.6, "{scale}: the key's right edge {} and the switch's {}", kx + kw, (sw.x + sw.w) / scale);
        assert!(app.state(|s| s.s.export_key.get_untracked()), "{scale}: the model shows the export key (window {:?})", app.state(|s| s.window_logical));
        // And it works: Alt+0, Shift+Tab twice (the switch, then the key), Enter opens the export dialog.
        // (Alt+0 starts at the control the bar last had: in this process,
        // the first window's.)
        alt0(&mut app);
        for _ in 0..12 {
            if app.focus() == "key-export" {
                break;
            }
            app.tab(true);
        }
        assert_eq!(app.focus(), "key-export", "{scale}: Shift+Tab reaches the export key");
        app.press(Code::Enter, Key::Enter, Modifiers::empty());
        assert!(app.state(|s| s.s.dialog_open()), "{scale}: Enter on the export key opens the export");
        assert_ne!(app.focus(), "key-export", "{scale}: the dialog has the keyboard, not the key behind it");
    }
}
