//! SN4 job 2 (Studio | NES spec §2): what the lanes show on the NES side,
//! as data. The banner's count is the fix list's row count; the notes the
//! NES won't play (a chord's other notes, a part with no voice) are faint;
//! a chord row has an amber tag on the clip where it starts, in words; the
//! Studio side has none of it.

use chip::voice::VoiceKind;
use ui::checker::adapter::check_project;
use ui::fixes;
use ui::nes_marks::{self, Faint, NesMarks};
use ui::parts::Side;
use ui::state::{Arrangement, Target, TICKS_PER_BAR};
use ui::theme::tokens::Rgba;

fn note(id: u32, start: u32, pitch: u8) -> ui::notes::Note {
    ui::notes::Note { id, start, len: 480, pitch, volume: None, fx: Default::default() }
}

/// The legacy tracks on their voices (NES + extra chip), a clip on Pulse 1
/// at bar 2 with `notes`.
fn song(notes: Vec<ui::notes::Note>) -> (Arrangement, u32) {
    let mut a = Arrangement::empty();
    let id = a.add_clip(0, TICKS_PER_BAR, TICKS_PER_BAR);
    let c = a.clip_mut(id).unwrap();
    c.next_note_id = notes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
    c.notes = notes;
    (a, id)
}

fn marks(a: &Arrangement, side: Side) -> NesMarks {
    let c = check_project(a, Target::FamicomVrc6, 0.0, true);
    nes_marks::of(a, &c, Target::FamicomVrc6, side)
}

fn rows(a: &Arrangement) -> usize {
    fixes::rows(a, &check_project(a, Target::FamicomVrc6, 0.0, true)).len()
}

/// A chord of three written C, E, G at one start: the console path plays
/// the last one written (G); C and E are faint, G is not.
#[test]
fn a_chords_other_notes_are_faint_the_note_the_nes_plays_is_not() {
    let (a, clip) = song(vec![note(1, 0, 60), note(2, 0, 64), note(3, 0, 67), note(4, 960, 62)]);
    let m = marks(&a, Side::Nes);
    let f = m.faint(clip);
    assert_eq!(f, Faint::Some(&[1, 2]));
    assert!(f.has(1) && f.has(2) && !f.has(3) && !f.has(4), "{f:?}");
}

/// A note that starts while another sounds is heard (the earlier one is
/// cut): not faint.
#[test]
fn a_note_that_only_overlaps_is_heard_and_not_faint() {
    let (a, clip) = song(vec![note(1, 0, 60), note(2, 240, 64)]);
    assert_eq!(marks(&a, Side::Nes).faint(clip), Faint::None);
}

/// A part with no voice (a ninth pulse part: both pulses are taken): every
/// note of its clips is faint.
#[test]
fn a_part_with_no_voice_is_faint_throughout() {
    let (mut a, _) = song(vec![note(1, 0, 60)]);
    let lane = a.insert_track(8, VoiceKind::Pulse, Rgba::hex(0x4FB8C9));
    assert_eq!(a.lanes[lane].channel, None);
    let id = a.add_clip(lane, 0, TICKS_PER_BAR);
    let c = a.clip_mut(id).unwrap();
    c.notes = vec![note(1, 0, 60), note(2, 480, 62)];
    c.next_note_id = 3;
    let m = marks(&a, Side::Nes);
    assert_eq!(m.faint(id), Faint::All);
    assert!(m.faint(id).has(1) && m.faint(id).has(2));
    assert!(m.lane_row(lane).is_some(), "its badge is ringed");
}

/// The tag's words, one chord and eight (spec §2).
#[test]
fn the_tags_words() {
    assert_eq!(nes_marks::chord_tag(1), "Chord: the NES plays 1 note");
    assert_eq!(nes_marks::chord_tag(8), "8 chords: the NES plays 1 note each");
    let (a, clip) = song(vec![note(1, 0, 60), note(2, 0, 64), note(3, 0, 67)]);
    let m = marks(&a, Side::Nes);
    assert_eq!(m.tags.len(), 1);
    let t = &m.tags[0];
    assert_eq!((t.clip, t.lane, t.at, t.text.as_str()), (clip, 0, TICKS_PER_BAR, "Chord: the NES plays 1 note"));
    assert_eq!(t.key.1, fixes::Kind::Chord);
    // Eight chords, one per beat pair, in one clip: one tag, where the first starts.
    let mut n = Vec::new();
    for k in 0..8u32 {
        for (j, p) in [60, 64].into_iter().enumerate() {
            n.push(ui::notes::Note { len: 120, ..note(2 * k + 1 + j as u32, k * 240 + 120, p) });
        }
    }
    let (a, clip) = song(n);
    let m = marks(&a, Side::Nes);
    assert_eq!(m.tags.len(), 1);
    assert_eq!((m.tags[0].clip, m.tags[0].at, m.tags[0].text.as_str()), (clip, TICKS_PER_BAR + 120, "8 chords: the NES plays 1 note each"));
}

/// The banner's count is the fix list's row count, in words; nothing
/// differs: 0 (no banner).
#[test]
fn the_banners_count_is_the_fix_lists_rows() {
    let (mut a, _) = song(vec![note(1, 0, 60), note(2, 0, 64)]);
    a.lanes[1].vol_db = -6.0;
    a.lanes[1].pan = -20;
    let m = marks(&a, Side::Nes);
    assert_eq!(m.rows, rows(&a));
    assert_eq!(m.rows, 3, "a chord, a fader, a pan");
    assert_eq!(nes_marks::banner_count(3), "3 things sound different from Studio.");
    assert_eq!(nes_marks::banner_count(1), "1 thing sounds different from Studio.");
    assert_eq!(nes_marks::BANNER, "You're hearing your song the way a real NES plays it.");
    let (clean, _) = song(vec![note(1, 0, 60)]);
    assert_eq!(marks(&clean, Side::Nes).rows, 0, "nothing differs: no banner");
}

/// The Studio side shows no marks at all: no count, no faint note, no tag,
/// no ring; a project with no console neither.
#[test]
fn the_studio_side_has_no_marks() {
    let (mut a, clip) = song(vec![note(1, 0, 60), note(2, 0, 64)]);
    a.lanes[1].vol_db = -6.0;
    assert!(marks(&a, Side::Nes).rows > 0);
    let m = marks(&a, Side::Studio);
    assert_eq!(m, NesMarks::default());
    assert_eq!(m.faint(clip), Faint::None);
    let c = check_project(&a, Target::None, 0.0, true);
    assert_eq!(nes_marks::of(&a, &c, Target::None, Side::Nes), NesMarks::default());
}

/// WS3 (website shot switch-nes, WEB1 item 5): a chord tag stays inside its
/// own clip, 4 px short of its right edge, and never spills onto the next
/// clip. Where the whole words fit they are drawn; where they don't, the
/// short words ("3 chords: 1 note each"), cut with "…" only when even those
/// don't fit. The tag's text (the fix list's sentence) is unchanged.
#[test]
fn a_chord_tag_stays_inside_its_clip() {
    use ui::views::arrangement::{tag_fit, tag_rect};
    assert_eq!(nes_marks::chord_tag_short(1), "Chord: 1 note");
    assert_eq!(nes_marks::chord_tag_short(3), "3 chords: 1 note each");
    // Three chords in a two-bar clip at bar 2, with a clip right after it.
    let mut n = Vec::new();
    for k in 0..3u32 {
        for (j, p) in [60, 64].into_iter().enumerate() {
            n.push(ui::notes::Note { len: 240, ..note(2 * k + 1 + j as u32, k * 480, p) });
        }
    }
    let (mut a, clip) = song(n);
    a.clip_mut(clip).unwrap().len_ticks = 2 * TICKS_PER_BAR;
    let m = marks(&a, Side::Nes);
    let t = &m.tags[0];
    assert_eq!(t.text, "3 chords: the NES plays 1 note each");
    let inside = |a: &Arrangement, px_per_bar: f64| {
        let mut a = a.clone();
        a.view.px_per_tick = px_per_bar / TICKS_PER_BAR as f64;
        let right = a.view.tick_to_x((3 * TICKS_PER_BAR) as f64) as f32 - 4.0;
        let (r, text) = tag_fit(&a, t).expect("the tag is drawn");
        assert_eq!(tag_rect(&a, t), Some(r), "the click box is the drawn box");
        assert!(r.0 + r.2 <= right, "at {px_per_bar} px a bar the tag ends at {} past the clip's {right}", r.0 + r.2);
        text.to_string()
    };
    // The website's zoom (the Verse Lead clip, ~180 px right of the tag).
    assert_eq!(inside(&a, 92.0), "3 chords: 1 note each");
    // Zoomed in: the whole words fit.
    assert_eq!(inside(&a, 200.0), "3 chords: the NES plays 1 note each");
    // A chord near the clip's end: the short words move left, whole.
    let mut late = a.clone();
    late.clip_mut(clip).unwrap().start_ticks = TICKS_PER_BAR / 2;
    late.view.px_per_tick = 92.0 / TICKS_PER_BAR as f64;
    let mut lt = t.clone();
    lt.at = 2 * TICKS_PER_BAR + TICKS_PER_BAR / 4;
    let right = late.view.tick_to_x((TICKS_PER_BAR / 2 + 2 * TICKS_PER_BAR) as f64) as f32 - 4.0;
    let (r, text) = tag_fit(&late, &lt).expect("the tag is drawn");
    assert_eq!(text, "3 chords: 1 note each");
    assert!(r.0 + r.2 <= right && r.0 < late.view.tick_to_x(lt.at as f64) as f32, "moved left, inside: {r:?}, clip ends {right}");
    let f = ui::views::gfx::font(ui::views::gfx::Face::SemiBold, 11.0);
    assert!(r.2 >= ui::views::gfx::text_width(&f, text) + 20.0, "the short words are whole: {r:?}");
    // Zoomed out: still inside (cut, or no tag at all when there's no room).
    let mut z = a.clone();
    z.view.px_per_tick = 30.0 / TICKS_PER_BAR as f64;
    let right = z.view.tick_to_x((3 * TICKS_PER_BAR) as f64) as f32 - 4.0;
    if let Some(r) = tag_rect(&z, t) {
        assert!(r.0 + r.2 <= right);
    }
}
