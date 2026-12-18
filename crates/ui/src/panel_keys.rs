//! The text-editing keys in the Mac's own Save and Open panels.
//!
//! On macOS a text field gets Cmd+A, Cmd+C, Cmd+V, Cmd+X, Cmd+Z and Cmd+Shift+Z from the menu bar: the
//! standard Edit items send `selectAll:`, `copy:` ... to the first responder. Cartwave's Edit items are
//! its own commands (select all notes, copy clips), each aimed at its own menu item, and AppKit turns
//! those off while a panel runs modally. So in the Save panel Cmd+A selected nothing: the panel keeps
//! only the name's stem selected, and a name typed with its extension got a second one
//! (`my-first-song.nsf.nsf`, OS5). While a panel runs, [`while_panel`] points the menu bar's items with
//! those keys at the standard actions, then puts them back.
//!
//! The Objective-C runtime is called directly (as the vizia fork's `pin_srgb_color_space` does), so no
//! new dependency.

/// The standard Edit action for a menu key: its key equivalent (as AppKit stores it) and whether the
/// item also wants Shift. Only items whose sole other modifier is Command count.
pub fn standard_action(key: &str, shift: bool) -> Option<&'static str> {
    Some(match (key.to_ascii_lowercase().as_str(), shift || key.chars().any(|c| c.is_ascii_uppercase())) {
        ("a", false) => "selectAll:",
        ("c", false) => "copy:",
        ("v", false) => "paste:",
        ("x", false) => "cut:",
        ("z", false) => "undo:",
        ("z", true) => "redo:",
        _ => return None,
    })
}

/// Runs `f` (a system panel, modal) with the Edit keys aimed at the panel's fields; other systems just
/// run it.
pub fn while_panel<R>(f: impl FnOnce() -> R) -> R {
    let swapped = imp::swap_in();
    let r = f();
    imp::swap_out(swapped);
    r
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::{c_char, c_void, CStr, CString};

    type Id = *mut c_void;

    #[link(name = "objc", kind = "dylib")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn sel_registerName(name: *const c_char) -> Id;
        fn objc_msgSend();
    }
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}

    const COMMAND: usize = 1 << 20;
    const SHIFT: usize = 1 << 17;

    /// An item as it was: (item, target, action, enabled).
    pub struct Saved(Vec<(Id, Id, Id, bool)>);

    fn sel(name: &CStr) -> Id {
        // SAFETY: registering a selector name is always allowed.
        unsafe { sel_registerName(name.as_ptr()) }
    }

    // objc_msgSend cast to each method's exact signature (SAFETY at each use: main thread, live objects).
    unsafe fn send0(o: Id, s: Id) -> Id {
        let f: unsafe extern "C" fn(Id, Id) -> Id = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { f(o, s) }
    }
    unsafe fn send_usize(o: Id, s: Id) -> usize {
        let f: unsafe extern "C" fn(Id, Id) -> usize = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { f(o, s) }
    }
    unsafe fn send_at(o: Id, s: Id, i: usize) -> Id {
        let f: unsafe extern "C" fn(Id, Id, usize) -> Id = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { f(o, s, i) }
    }
    unsafe fn send_bool(o: Id, s: Id) -> bool {
        let f: unsafe extern "C" fn(Id, Id) -> bool = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { f(o, s) }
    }
    unsafe fn set_id(o: Id, s: Id, v: Id) {
        let f: unsafe extern "C" fn(Id, Id, Id) = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { f(o, s, v) }
    }
    unsafe fn set_bool(o: Id, s: Id, v: bool) {
        let f: unsafe extern "C" fn(Id, Id, bool) = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { f(o, s, v) }
    }

    /// Every item of the menu bar's menus (one level of submenus below them too).
    unsafe fn items(menu: Id, depth: u8, out: &mut Vec<Id>) {
        if menu.is_null() {
            return;
        }
        let n = unsafe { send_usize(menu, sel(c"numberOfItems")) };
        for i in 0..n {
            let item = unsafe { send_at(menu, sel(c"itemAtIndex:"), i) };
            if item.is_null() {
                continue;
            }
            out.push(item);
            if depth < 2 {
                let sub = unsafe { send0(item, sel(c"submenu")) };
                unsafe { items(sub, depth + 1, out) };
            }
        }
    }

    pub fn swap_in() -> Saved {
        let mut saved = Vec::new();
        // SAFETY: the menu bar is used on the main thread (the app's choosers run there), and its items
        // stay alive (the menu holds them) until `swap_out`, run right after the modal panel returns.
        unsafe {
            let class = objc_getClass(c"NSApplication".as_ptr());
            if class.is_null() {
                return Saved(saved);
            }
            let app = send0(class, sel(c"sharedApplication"));
            let bar = if app.is_null() { std::ptr::null_mut() } else { send0(app, sel(c"mainMenu")) };
            let mut all = Vec::new();
            items(bar, 0, &mut all);
            for item in all {
                let mods = send_usize(item, sel(c"keyEquivalentModifierMask"));
                if mods & COMMAND == 0 || mods & !(COMMAND | SHIFT) != 0 {
                    continue;
                }
                let key = send0(item, sel(c"keyEquivalent"));
                let text = if key.is_null() { std::ptr::null() } else { send0(key, sel(c"UTF8String")) as *const c_char };
                if text.is_null() {
                    continue;
                }
                let Some(action) = super::standard_action(&CStr::from_ptr(text).to_string_lossy(), mods & SHIFT != 0) else {
                    continue;
                };
                let Ok(action) = CString::new(action) else { continue };
                saved.push((item, send0(item, sel(c"target")), send0(item, sel(c"action")), send_bool(item, sel(c"isEnabled"))));
                set_id(item, sel(c"setTarget:"), std::ptr::null_mut());
                set_id(item, sel(c"setAction:"), sel_registerName(action.as_ptr()));
                set_bool(item, sel(c"setEnabled:"), true);
            }
        }
        Saved(saved)
    }

    pub fn swap_out(s: Saved) {
        // SAFETY: as in `swap_in`; the same items, still held by the menu.
        unsafe {
            for (item, target, action, enabled) in s.0 {
                set_id(item, sel(c"setTarget:"), target);
                set_id(item, sel(c"setAction:"), action);
                set_bool(item, sel(c"setEnabled:"), enabled);
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    pub struct Saved;
    pub fn swap_in() -> Saved {
        Saved
    }
    pub fn swap_out(_: Saved) {}
}
