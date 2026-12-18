//! CR1 (the owner's song note 3): what used to be a native question on the
//! window's own thread is said in the status line instead. On Linux rfd asks
//! through zenity and waits for it: the window stopped answering ("not
//! responding"), and under Wayland the compositor closed the app once the
//! events it held for the window filled its buffer (`libwayland: Data too
//! big for buffer`, then `Broken pipe` and exit 1). The part is loaded as
//! Studio only, as the question's own answer did; Undo puts it back.

/// A Studio sound on a part with a voice that can't play it: the part is
/// Studio only now. On the NES side (`nes`) the part goes silent, and the
/// words say so (review of CR1, F2). The part comes first, so a cut line
/// still says what changed.
pub fn made_studio_only(preset: &str, part: &str, voice: &str, nes: bool) -> String {
    if nes {
        format!("\"{part}\" is Studio only now, so the NES leaves it out: {voice} can't play \"{preset}\" (Undo puts it back)")
    } else {
        format!("\"{part}\" is Studio only now: {voice} can't play \"{preset}\" (Undo puts it back)")
    }
}

/// A sound from NES sounds with every voice of its kind taken: loaded as
/// Studio only; `owners` are the parts on those voices (quoted names). One
/// owner: the kind has one voice ("has the Triangle voice").
pub fn no_free_voice(preset: &str, part: &str, voice: &str, owners: &[String]) -> String {
    match owners {
        [] => format!("\"{preset}\" on \"{part}\", Studio only: no {voice} voice is free"),
        [one] => format!("\"{preset}\" on \"{part}\", Studio only: {one} has the {voice} voice"),
        [rest @ .., last] => format!("\"{preset}\" on \"{part}\", Studio only: {} and {last} have the {voice} voices", rest.join(", ")),
    }
}

/// Whether the save question may be the system's (a native dialog). Linux
/// asks in the window (`save_question.rs`): zenity blocks the window's
/// thread. Windows and macOS run their own dialog loop, which keeps the
/// window answering.
pub fn native_save_question(linux: bool, can_ask: bool) -> bool {
    !linux && can_ask
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_name_the_part_the_sound_and_the_way_back() {
        let s = made_studio_only("Soft Triangle Lead", "Melody", "Pulse 1", false);
        assert_eq!(s, "\"Melody\" is Studio only now: Pulse 1 can't play \"Soft Triangle Lead\" (Undo puts it back)");
        let s = made_studio_only("Soft Triangle Lead", "Melody", "Pulse 1", true);
        assert!(s.contains("the NES leaves it out"), "{s}");
        let owners = vec!["\"Lead 2\"".to_string(), "\"Pad\"".to_string()];
        let s = no_free_voice("Seventh Chord", "Brass", "Extra pulse", &owners);
        assert_eq!(s, "\"Seventh Chord\" on \"Brass\", Studio only: \"Lead 2\" and \"Pad\" have the Extra pulse voices");
        let s = no_free_voice("Round Triangle Bass", "Lead", "Triangle", &["\"Bass\"".to_string()]);
        assert_eq!(s, "\"Round Triangle Bass\" on \"Lead\", Studio only: \"Bass\" has the Triangle voice");
    }

    /// Review of CR1, F3: every bank sound on every demo part name, on both
    /// sides, fits the status line whole at the smallest window (measured in
    /// px with the status line's font, as the scale menu's lines are).
    #[test]
    fn every_line_fits_the_status_line() {
        let parts = ["Melody", "Harmony", "Bass", "Drums", "Samples", "Lead 2", "Pad", "Brass"];
        let voices = ["Pulse 1", "Pulse 2", "Triangle", "Noise", "Samples", "Extra pulse 1", "Extra pulse 2", "Saw"];
        let mut long = Vec::new();
        for p in crate::bank::all() {
            for part in parts {
                for v in voices {
                    for nes in [false, true] {
                        let s = made_studio_only(&p.name, part, v, nes);
                        if !crate::views::scale_menu::fits_status(&s) {
                            long.push(s);
                        }
                    }
                }
                let s = no_free_voice(&p.name, part, "Extra pulse", &["\"Lead 2\"".to_string(), "\"Pad\"".to_string()]);
                if !crate::views::scale_menu::fits_status(&s) {
                    long.push(s);
                }
            }
        }
        assert!(long.is_empty(), "{} too long, e.g. {:?}", long.len(), long.first());
    }

    #[test]
    fn linux_never_asks_the_save_question_natively() {
        assert!(!native_save_question(true, true), "zenity blocks the window: Cartwave's own question");
        assert!(!native_save_question(true, false));
        assert!(native_save_question(false, true), "Windows and macOS keep their own dialog");
    }
}
