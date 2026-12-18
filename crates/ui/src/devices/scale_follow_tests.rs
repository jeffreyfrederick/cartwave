//! MT12: which scale is in force for a note on Follow.

use super::*;
use crate::scales::{ALL, MAJOR, MINOR};

fn spans() -> InForce {
    let (a, b) = (Key::new(9, &ALL[MINOR]), Key::new(0, &ALL[MAJOR]));
    // Clips at 0..100 (A Minor), 100..200 (none in force), a gap, 300..400 (C
    // Major); the song C Major.
    InForce::Clips(vec![(0, 100, Some(a)), (100, 200, None), (300, 400, Some(b))], Some(b))
}

#[test]
fn a_note_takes_the_scale_of_the_clip_it_starts_in() {
    let (a, b) = (Key::new(9, &ALL[MINOR]), Key::new(0, &ALL[MAJOR]));
    let f = spans();
    assert_eq!(f.at(0), Some(a));
    assert_eq!(f.at(99), Some(a));
    assert_eq!(f.at(100), None, "the next clip from its first tick");
    assert_eq!(f.at(250), Some(b), "in no clip: the song's");
    assert_eq!(f.at(399), Some(b));
    assert_eq!(InForce::Song(None).at(5), None);
}

#[test]
fn follow_reads_its_switch_only_on_a_scale() {
    let mut d = Device::new(1, crate::devices::Kind::Midi(crate::devices::MidiKind::Scale));
    assert!(!follows(&d));
    d.values[FOLLOW] = 1.0;
    assert!(follows(&d));
    let mut c = Device::new(1, crate::devices::Kind::Midi(crate::devices::MidiKind::Chord));
    c.values[FOLLOW] = 1.0;
    assert!(!follows(&c), "another device's fourth value is not Follow");
}

/// What the card shows (d-2026-12-10-63): the playing clip's own scale,
/// else the selected clip's, else the song's; `None` without a scale.
#[test]
fn in_use_is_the_playing_or_selected_clips_own_else_the_songs() {
    use crate::state::Clip;
    let (am, em, gm) = (Key::new(9, &ALL[MINOR]), Key::new(4, &ALL[MINOR]), Key::new(7, &ALL[MAJOR]));
    let mut a = Arrangement::new_project();
    a.clips.clear();
    let mut c1 = Clip::new(101, 0, 0, 100, "a".into(), Vec::new());
    c1.scale = Some(em);
    let c2 = Clip::new(102, 0, 100, 100, "b".into(), Vec::new());
    let mut c3 = Clip::new(103, 1, 0, 100, "c".into(), Vec::new());
    c3.scale = Some(gm);
    for c in [c1, c2, c3] {
        a.push_clip(c);
    }
    assert_eq!(in_use(&a, 0, None), None, "no song scale, nothing selected");
    a.scale = Some(am);
    assert_eq!(in_use(&a, 0, None), Some((am, Source::Song)));
    assert_eq!(in_use(&a, 0, Some(50)), Some((em, Source::Clip)), "playing in a clip with its own");
    assert_eq!(in_use(&a, 0, Some(150)), Some((am, Source::Song)), "playing in a clip without");
    a.selection = vec![101];
    assert_eq!(in_use(&a, 0, None), Some((em, Source::Clip)), "selected");
    assert_eq!(in_use(&a, 0, Some(150)), Some((am, Source::Song)), "the playing clip wins");
    assert_eq!(in_use(&a, 1, None), Some((am, Source::Song)), "another track's selection doesn't count");
    a.selection = vec![103];
    assert_eq!(in_use(&a, 1, None), Some((gm, Source::Clip)));
}
