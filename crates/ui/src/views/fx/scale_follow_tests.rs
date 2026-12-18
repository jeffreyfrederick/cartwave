//! MT12 (d-2026-12-10-63): Scale's card: Follow song on its own full-width
//! row, Root / Scale / Mode in the same places on or off, the scale in use
//! shown greyed with one caption naming it and its source.

use super::*;
use crate::scales::{ALL, MAJOR, MINOR};

const SCALE: Kind = Kind::Midi(MidiKind::Scale);

fn device(follow: bool) -> Device {
    let mut d = Device::new(1, SCALE);
    d.set(SCALE.param_index("root").unwrap(), 4.0); // E
    d.set(SCALE.param_index("follow").unwrap(), follow as u8 as f32);
    d
}

fn rect_of(key: &str) -> (f32, f32, f32, f32) {
    let lay = layout();
    let i = SCALE.param_index(key).unwrap();
    lay.cell_rect(lay.cells.iter().find(|c| c.param == i).unwrap())
}

#[test]
fn follow_song_has_a_full_width_row_at_the_top() {
    let i = SCALE.param_index("follow").unwrap();
    assert_eq!(i, 3, "after Root, Scale and Mode: their saved indices and automation ids stay");
    assert_eq!(SCALE.params()[i].name, "Follow song");
    assert_eq!(SCALE.params()[i].default, 0.0, "a saved Scale without the key reads Off");
    let lay = layout();
    assert_eq!(lay.width(), 176.0);
    let (fx_, fy, fw, fh) = rect_of("follow");
    let (rx, ry, rw, _) = rect_of("root");
    let (sx, sy, sw, _) = rect_of("scale");
    let (mx, my, _, mh) = rect_of("mode");
    assert_eq!((fx_, fw), (rx, sx + sw - rx), "Follow spans both columns");
    assert_eq!((fy, fh), (super::super::SEC_Y + super::super::SEC_PAD, FOLLOW_H), "at the top");
    assert_eq!((ry, sy, rw), (fy + fh, fy + fh, sw), "Root and Scale share the next row");
    assert_eq!((mx, my), (rx, ry + super::super::CELL_H), "Mode under Root");
    assert!(my + mh <= super::super::SEC_Y + super::super::SEC_H, "inside the section");
    // The switch sits inside its row, and the row is found where it's drawn.
    let fc = lay.cells.iter().find(|c| c.param == i).copied().unwrap();
    let (kx, ky, kw, kh) = lay.control_rect(&fc, &SCALE.params()[i]);
    assert!(kx >= fx_ && kx + kw <= fx_ + fw && ky >= fy && ky + kh <= fy + fh);
    assert_eq!(lay.cell_at(fx_ + 2.0, fy + 2.0), Some(fc));
    assert_eq!(lay.cell_at(fx_ + fw - 2.0, fy + 2.0), Some(fc), "the whole row");
}

#[test]
fn the_scale_in_use_shows_greyed_with_its_source() {
    let am = Key::new(9, &ALL[MINOR]);
    let em = Key::new(4, &ALL[MINOR]);
    let (r, s) = (SCALE.param_index("root").unwrap(), SCALE.param_index("scale").unwrap());
    let d = device(true);
    for (k, from, words) in [(am, Source::Song, "A Minor (the song's)"), (em, Source::Clip, "E Minor (this clip's)")] {
        let seen = shown(&d, Some((k, from)));
        assert_eq!((seen.values[r], seen.values[s]), (k.root as f32, MINOR as f32));
        assert_eq!(greyed(&d, Some((k, from))), &[r, s]);
        assert_eq!(caption_of(&d, Some((k, from))), words);
    }
    // Its own values stay (for Follow off).
    assert_eq!((d.values[r], d.values[s]), (4.0, MAJOR as f32));
    // No scale in force, or Follow off: its own, nothing greyed, no caption.
    for (d, in_use) in [(device(true), None), (device(false), Some((am, Source::Song))), (device(false), None)] {
        assert_eq!(shown(&d, in_use), d);
        assert!(greyed(&d, in_use).is_empty());
        assert_eq!(caption_of(&d, in_use), "");
    }
    let arp = Device::new(1, Kind::Midi(MidiKind::ChipArp));
    assert_eq!((shown(&arp, Some((am, Source::Song))), greyed(&arp, Some((am, Source::Song))).len()), (arp, 0));
}

#[test]
fn follows_hover_says_what_it_does() {
    let p = &SCALE.params()[3];
    assert_eq!(
        super::super::help(SCALE, p, 1.0),
        "Scale · Follow song: On · Plays each clip's scale, else the song's (Root and Scale wait) · click to switch it"
    );
    assert_eq!(super::super::help(SCALE, p, 0.0), "Scale · Follow song: Off · Plays its own Root and Scale · click to switch it");
}
