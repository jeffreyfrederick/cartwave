//! The product's names and identifiers, in one place (RENAME.md).

/// The app's name, as the window title, menus and About show it.
pub const APP_NAME: &str = "Cartwave";
/// The author and publisher: the name About, the installers and the
/// copyright lines show (the owner's decision, 2026-12-07).
pub const AUTHOR: &str = "Jeffrey Scott Frederick";
/// The copyright line: About shows it, and the macOS bundle's copyright
/// (`crates/app/Cargo.toml`) is the same text.
pub const COPYRIGHT: &str = "© 2026 Jeffrey Scott Frederick";
/// The Windows app id (AppUserModelID: taskbar grouping, pinning), the Linux
/// window's id (the Wayland `app_id` and X11 `WM_CLASS`, by which the desktop
/// finds `<APP_ID>.desktop` for the taskbar icon, grouping and window rules)
/// and, for a later macOS bundle, its `CFBundleIdentifier`. No folder or file is named
/// after it: the data folder is `file::data_dir` ("Cartwave"), so renaming it
/// (2026-12-07) moved no settings.
pub const APP_ID: &str = "com.jeffreyscottfrederick.cartwave";

/// Gives the process its Windows app id. Call before the first window opens.
/// Elsewhere (and in a build without the `menus` feature's Windows calls)
/// it does nothing.
pub fn set_app_id() {
    #[cfg(all(windows, feature = "menus"))]
    {
        let wide: Vec<u16> = APP_ID.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: a NUL-terminated UTF-16 string that outlives the call.
        unsafe {
            windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(wide.as_ptr());
        }
    }
}

/// The resource number of the app icon in `cartwave.exe` (`crates/app/winres.rs`, `ICON_ID`).
pub const EXE_ICON_ID: u16 = 1;

/// Windows: the window's title-bar icon (small) and its taskbar and Alt+Tab
/// icon (big), from the executable's own icon (resource [`EXE_ICON_ID`],
/// linked by the app's build.rs) at the sizes Windows asks for. winit leaves
/// both unset, so the window showed the generic one. Nothing changes when the
/// executable has no icon (tests, examples). Returns whether it was set.
#[cfg(all(windows, feature = "menus"))]
pub fn set_window_icon(hwnd: isize) -> bool {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, LoadImageW, SendMessageW, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_SHARED, SM_CXICON, SM_CXSMICON, SM_CYICON,
        SM_CYSMICON, WM_SETICON,
    };
    // SAFETY: the module handle of this process's executable (no reference
    // taken), a resource number in MAKEINTRESOURCE form, shared icons (owned
    // by the system, never destroyed by us) and the live main window.
    unsafe {
        let exe = GetModuleHandleW(std::ptr::null());
        let mut set = false;
        for (which, cx, cy) in [(ICON_BIG, SM_CXICON, SM_CYICON), (ICON_SMALL, SM_CXSMICON, SM_CYSMICON)] {
            let icon = LoadImageW(exe, EXE_ICON_ID as usize as *const u16, IMAGE_ICON, GetSystemMetrics(cx), GetSystemMetrics(cy), LR_SHARED);
            if !icon.is_null() {
                SendMessageW(hwnd as _, WM_SETICON, which as usize, icon as isize);
                set = true;
            }
        }
        set
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn identifiers() {
        assert_eq!(super::APP_ID, "com.jeffreyscottfrederick.cartwave");
        assert_eq!(super::APP_NAME, "Cartwave");
        assert_eq!(super::AUTHOR, "Jeffrey Scott Frederick");
        assert!(super::COPYRIGHT.ends_with(super::AUTHOR));
    }
}
