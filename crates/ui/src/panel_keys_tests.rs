//! OS5: the Mac's Save panel wrote `my-first-song.nsf.nsf`. Cmd+A in the panel's name field was taken by
//! Cartwave's own Select All, so a name typed with its extension kept the panel's one too. These pin down
//! the parts of the fix that run on every system: which menu keys stand for the panel's text actions,
//! and the name with one extension.

use std::path::{Path, PathBuf};

use crate::dialogs::Chooser;
use crate::panel_keys;

#[test]
fn the_edit_keys_stand_for_the_standard_text_actions() {
    let want = [
        ("a", false, "selectAll:"),
        ("c", false, "copy:"),
        ("v", false, "paste:"),
        ("x", false, "cut:"),
        ("z", false, "undo:"),
        ("z", true, "redo:"),
        ("Z", false, "redo:"), // AppKit may keep Shift in the key itself
    ];
    for (key, shift, action) in want {
        assert_eq!(panel_keys::standard_action(key, shift), Some(action), "{key} {shift}");
    }
    for (key, shift) in [("q", false), ("s", false), ("d", false), ("a", true), ("c", true), ("v", true), ("", false)] {
        assert_eq!(panel_keys::standard_action(key, shift), None, "{key} {shift}");
    }
}

#[test]
fn off_the_mac_a_panel_just_runs() {
    assert_eq!(panel_keys::while_panel(|| 7), 7);
}

fn export(ext: &str) -> Chooser {
    Chooser::export("NES music file", ext, "song", Path::new("/songs/song.cartwave"))
}

#[test]
fn a_doubled_extension_comes_back_once() {
    let none = |_: &Path| false;
    for ext in ["nsf", "nes", "wav", "mid"] {
        let got = export(ext).one_extension(PathBuf::from(format!("/out/my-first-song.{ext}.{ext}")), none);
        assert_eq!(got, PathBuf::from(format!("/out/my-first-song.{ext}")), "{ext}");
    }
    let p = Chooser::project(true, "");
    assert_eq!(p.one_extension(PathBuf::from("/out/a.cartwave.cartwave"), none), PathBuf::from("/out/a.cartwave"));
    // Case as the person typed it; only the last extension goes.
    assert_eq!(export("nsf").one_extension(PathBuf::from("/out/A.NSF.nsf"), none), PathBuf::from("/out/A.NSF"));
}

#[test]
fn other_names_stay_as_they_are() {
    let none = |_: &Path| false;
    for name in ["/out/song.nsf", "/out/song", "/out/song.wav.nsf", "/out/.nsf.nsf", "/out/song.nsfe"] {
        assert_eq!(export("nsf").one_extension(PathBuf::from(name), none), PathBuf::from(name), "{name}");
    }
}

#[test]
fn an_existing_file_is_never_replaced_unasked() {
    // The panel asked about replacing `song.nsf.nsf`, not `song.nsf`: keep the name it saw.
    let got = export("nsf").one_extension(PathBuf::from("/out/song.nsf.nsf"), |q| q == Path::new("/out/song.nsf"));
    assert_eq!(got, PathBuf::from("/out/song.nsf.nsf"));
}
