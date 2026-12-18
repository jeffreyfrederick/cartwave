//! Keyboard focus in the top bar (NP12). Live 12 manual, 41.4.1.1 and 42.2:
//! Alt+0 (Mac: Option+0) moves the focus to the Control Bar, Tab and
//! Shift+Tab move between its controls, and the bar remembers the control
//! that last had the focus. Here the top bar is the Control Bar: Alt+0 puts
//! the focus on its first key (or the last one it had), Tab / Shift+Tab walk
//! its controls in reading order, row 1 then row 2's Studio | NES switch, and
//! wrap round inside the bar (KEYBOARD_FOCUS §1.4). Space or Enter presses
//! the focused control; Esc gives the keyboard back to the window.
//!
//! Outside the bar Tab keeps its view meaning (Live with "Use Tab Key to
//! Move Focus" off: Tab switches the view), so the piano roll's Shift+Tab,
//! text fields' Tab and the dialogs' Tab are unchanged. A click anywhere
//! takes the focus (and its ring) away from the bar.

use std::cell::Cell;

use vizia::prelude::*;

use super::topbar::TopKey;
use crate::{AppEvent, Signals};

/// A place Tab stops at in the top bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarStop {
    Key(TopKey),
    /// Row 2's Studio | NES switch.
    Switch,
}

impl BarStop {
    /// The view's id (`.id(..)`), which is also its name in the state file.
    pub fn id(self) -> &'static str {
        match self {
            BarStop::Key(k) => k.id(),
            BarStop::Switch => "side-switch",
        }
    }
}

thread_local! {
    /// The stop the keyboard put the focus on (its ring shows); `None` once
    /// a click, Esc or a dialog took the focus away.
    static AT: Cell<Option<Entity>> = const { Cell::new(None) };
    /// The last stop the keyboard reached: Alt+0 comes back to it.
    static LAST: Cell<Option<BarStop>> = const { Cell::new(None) };
}

/// The stops in reading order: the view keys, the transport (Record too,
/// since RC5: it was greyed and skipped until there was recording), the automation
/// keys when the bar has them, TAP, the export key while it shows, then the
/// switch in a project with a console. The read-outs (the display's lights,
/// CPU / MEMORY, the spectrum) show values and are skipped; the display's
/// BPM has its own key (F8) and a click.
pub fn order(auto_keys: bool, export_key: bool, switch: bool) -> Vec<BarStop> {
    let mut keys = vec![TopKey::Arrangement, TopKey::Mixer, TopKey::Play, TopKey::Stop, TopKey::Record, TopKey::Loop];
    if auto_keys {
        keys.extend([TopKey::AutoArm, TopKey::ReEnable, TopKey::LockEnvelopes]);
    }
    keys.push(TopKey::Tap);
    if export_key {
        keys.push(TopKey::Export);
    }
    debug_assert!(keys.iter().all(|k| !k.disabled()));
    let mut v: Vec<BarStop> = keys.into_iter().map(BarStop::Key).collect();
    if switch {
        v.push(BarStop::Switch);
    }
    v
}

/// The stop after (`back`: before) `from`, wrapping round; from nowhere,
/// the first (`back`: the last).
pub fn step(order: &[BarStop], from: Option<BarStop>, back: bool) -> BarStop {
    let n = order.len();
    match from.and_then(|f| order.iter().position(|s| *s == f)) {
        Some(i) if back => order[(i + n - 1) % n],
        Some(i) => order[(i + 1) % n],
        None if back => order[n - 1],
        None => order[0],
    }
}

/// The stops the bar shows now.
fn shown(s: &Signals) -> Vec<BarStop> {
    order(super::barfit::auto_keys(), s.export_key.get_untracked(), crate::side::shown(s.target.get_untracked()))
}

/// Gives `stop` the keyboard focus, with its ring.
fn focus(cx: &mut EventContext, stop: BarStop) {
    if let Some(e) = cx.resolve_entity_identifier(stop.id()) {
        AT.set(Some(e));
        LAST.set(Some(stop));
        cx.with_current(e, |cx| cx.focus_with_visibility(true));
    }
}

/// Alt+0 (Live's Move Focus to the Control Bar): the focus goes to the
/// control the bar last had, if it still shows, else to its first.
pub fn enter(cx: &mut EventContext, s: &Signals) {
    let order = shown(s);
    let at = LAST.get().filter(|l| order.contains(l)).unwrap_or_else(|| step(&order, None, false));
    focus(cx, at);
}

/// The stop that has the keyboard focus, if the keyboard put it there.
fn current(cx: &EventContext, order: &[BarStop]) -> Option<BarStop> {
    let f = cx.focused();
    if AT.get() != Some(f) {
        return None;
    }
    order.iter().copied().find(|st| cx.resolve_entity_identifier(st.id()) == Some(f))
}

/// Whether `e` is the stop the keyboard focused (it draws the ring).
pub fn ringed(e: Entity) -> bool {
    AT.get() == Some(e)
}

/// Whether the keyboard is in the top bar now: a key pressed from there
/// keeps the focus (showing the other view doesn't hand it to the window).
pub fn holds(cx: &EventContext) -> bool {
    AT.get() == Some(cx.focused())
}

/// A stop's view lost the focus, or its ring (a click elsewhere keeps the
/// focus where it is but hides the ring): Tab has its view meaning again.
pub fn lost(e: Entity) {
    if AT.get() == Some(e) {
        AT.set(None);
    }
}

/// What a stop's view does with the focus events: the ring follows the
/// keyboard focus. Returns whether it changed.
pub fn ring_event(cx: &mut EventContext, we: &WindowEvent, ring: &mut bool) -> bool {
    let now = match we {
        WindowEvent::FocusOut => {
            lost(cx.current());
            false
        }
        WindowEvent::FocusVisibility(false) => {
            if cx.is_focused() {
                lost(cx.current());
            }
            false
        }
        WindowEvent::FocusVisibility(true) | WindowEvent::FocusIn => cx.is_focused() && ringed(cx.current()),
        _ => return false,
    };
    let changed = now != *ring;
    *ring = now;
    changed
}

/// Space or Enter on a stop: what a click does.
fn press(cx: &mut EventContext, s: &Signals, at: BarStop) {
    match at {
        BarStop::Key(k) => super::topbar::press_key(cx, s, k),
        BarStop::Switch => {
            let other = match s.side.get_untracked() {
                crate::parts::Side::Studio => crate::parts::Side::Nes,
                crate::parts::Side::Nes => crate::parts::Side::Studio,
            };
            cx.emit(AppEvent::SetSide(other));
        }
    }
}

/// The bar's keys while one of its controls has the keyboard focus: Tab,
/// Shift+Tab, Space, Enter and Esc. Taken before the toolkit's own Tab
/// handling (which walks every navigable view in the window) and before the
/// app's shortcuts (where Tab switches the view and Space plays). Every
/// other key (Ctrl+S, the letters) goes on to the app as usual.
pub fn listen(cx: &mut Context, s: Signals) {
    cx.add_global_listener(move |cx, event| {
        let mut take = None;
        event.map(|we: &WindowEvent, _| {
            let (down, code) = match we {
                WindowEvent::KeyDown(c, _) => (true, *c),
                WindowEvent::KeyUp(c, _) => (false, *c),
                _ => return,
            };
            let m = *cx.modifiers();
            if crate::input::command(&m) || m.alt() || !matches!(code, Code::Tab | Code::Space | Code::Enter | Code::NumpadEnter | Code::Escape) {
                return;
            }
            let order = shown(&s);
            if let Some(at) = current(cx, &order) {
                take = Some(down.then(|| (code, m.shift(), at, order)));
            }
        });
        let Some(key) = take else { return };
        // Taken, not consumed: a global listener's consume doesn't stop the
        // toolkit's own handling (as `chrome::menu_tab`).
        event.take(|_: WindowEvent, _| {});
        let Some((code, shift, at, order)) = key else { return };
        match code {
            Code::Tab => focus(cx, step(&order, Some(at), shift)),
            Code::Escape => {
                AT.set(None);
                cx.emit(AppEvent::FocusWindow);
            }
            _ => press(cx, &s, at),
        }
    });
}

#[cfg(test)]
#[path = "top_focus_tests.rs"]
mod tests;
