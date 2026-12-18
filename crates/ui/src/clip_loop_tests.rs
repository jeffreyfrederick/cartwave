//! Phase C step 1: a clip's loop as notes (`Clip::played_notes`). Unlooped
//! clips play exactly their `audible_notes` (the corpus stays bit for bit);
//! a looped clip plays from its start into the loop and repeats the loop
//! until the clip ends (Live 8.9, 6.13).

use crate::notes::Note;
use crate::state::{Clip, ClipLoop, PPQ};

const B: u32 = PPQ; // a beat

fn clip(len: u32, notes: &[(u32, u32, u8)], looped: Option<(u32, u32)>) -> Clip {
    let ns = notes.iter().enumerate().map(|(i, &(s, l, p))| Note::new(i as u32 + 1, s, l, p)).collect();
    Clip { looped: looped.map(|(start, end)| ClipLoop { start, end }), ..Clip::new(1, 0, 0, len, "c".into(), ns) }
}

fn shape(c: &Clip) -> Vec<(u32, u32, u8)> {
    c.played_notes().iter().map(|n| (n.start, n.len, n.pitch)).collect()
}

#[test]
fn an_unlooped_clip_plays_its_audible_notes_unchanged() {
    // A note past the end is kept but not played, as before.
    let c = clip(4 * B, &[(0, B, 60), (2 * B, 3 * B, 62), (5 * B, B, 64)], None);
    let audible: Vec<Note> = c.audible_notes().copied().collect();
    assert_eq!(c.played_notes(), audible);
}

#[test]
fn a_looped_clip_repeats_its_loop_until_it_ends() {
    // A one-bar loop over the whole clip, the clip stretched to 2.5 bars.
    let c = clip(10 * B, &[(0, B, 60), (2 * B, B, 62)], Some((0, 4 * B)));
    assert_eq!(shape(&c), vec![(0, B, 60), (2 * B, B, 62), (4 * B, B, 60), (6 * B, B, 62), (8 * B, B, 60)], "a half pass at the end: only what starts before the clip ends");
}

#[test]
fn playback_runs_from_the_clip_start_into_a_later_loop() {
    // Loop beats 2..4: beat 0's note plays once (the lead-in), the loop repeats.
    let c = clip(8 * B, &[(0, B, 48), (2 * B, B, 60), (3 * B, B, 62)], Some((2 * B, 4 * B)));
    assert_eq!(shape(&c), vec![(0, B, 48), (2 * B, B, 60), (3 * B, B, 62), (4 * B, B, 60), (5 * B, B, 62), (6 * B, B, 60), (7 * B, B, 62)]);
}

#[test]
fn a_note_crossing_the_loop_end_is_cut_there() {
    let c = clip(8 * B, &[(3 * B, 3 * B, 60)], Some((0, 4 * B)));
    assert_eq!(shape(&c), vec![(3 * B, B, 60), (7 * B, B, 60)]);
}

#[test]
fn a_note_after_the_loop_end_never_plays() {
    let c = clip(8 * B, &[(0, B, 60), (5 * B, B, 72)], Some((0, 4 * B)));
    assert!(shape(&c).iter().all(|n| n.2 == 60), "{:?}", shape(&c));
}

#[test]
fn a_clip_shorter_than_its_loop_plays_once_up_to_its_end() {
    let c = clip(2 * B, &[(0, B, 60), (3 * B, B, 62)], Some((0, 4 * B)));
    assert_eq!(shape(&c), vec![(0, B, 60)]);
}

#[test]
fn repeats_keep_their_source_notes_id() {
    let c = clip(8 * B, &[(B, B, 60)], Some((0, 4 * B)));
    let ids: Vec<u32> = c.played_notes().iter().map(|n| n.id).collect();
    assert_eq!(ids, vec![1, 1], "a mark on a repeat points at the note as written");
}

#[test]
fn a_trimmed_looped_clip_keeps_the_loop_where_it_was() {
    let c = Clip { start_ticks: 4 * B, ..clip(8 * B, &[(0, B, 60)], Some((2 * B, 6 * B))) };
    // Keep song ticks 5B..9B: the clip's own 1B..5B.
    let t = c.trimmed(5 * B, 9 * B);
    assert_eq!(t.looped, Some(ClipLoop { start: B, end: 4 * B }));
    let gone = c.trimmed(11 * B, 12 * B);
    assert_eq!(gone.looped, None, "no loop left in the part: it plays once");
}

/// D9 (d-2026-12-15-2): a new clip has no loop (a decided difference from
/// Live, which loops new MIDI clips).
#[test]
fn a_new_clip_is_unlooped() {
    let mut a = crate::state::Arrangement::empty();
    let id = a.add_clip(0, 0, 4 * B);
    assert_eq!(a.clip(id).unwrap().looped, None);
}

/// Phase C step 6: the arrangement draws a looped clip's notes as they play
/// (`played_notes`), each note after the first pass flagged a repeat (drawn
/// dimmer), with a mark at every loop boundary inside the clip. An unlooped
/// clip draws its notes as written, none a repeat, no marks.
#[test]
fn the_arrangement_draws_a_looped_clips_played_notes_with_repeats_flagged() {
    use crate::views::clip::DrawnNotes;
    let c = clip(10 * B, &[(0, B, 60), (2 * B, B, 62)], Some((0, 4 * B)));
    let d = DrawnNotes::of(&c);
    let drawn: Vec<(Note, bool)> = d.iter().map(|(n, r)| (*n, r)).collect();
    let want: Vec<(Note, bool)> = c.played_notes().into_iter().map(|n| (n, n.start >= 4 * B)).collect();
    assert_eq!(drawn, want);
    assert_eq!(drawn.iter().filter(|(_, r)| !r).count(), 2, "the first pass is two notes");
    assert_eq!(d.boundaries(c.len_ticks).collect::<Vec<_>>(), vec![4 * B, 8 * B]);

    // A later loop: the lead-in and the first pass are not repeats.
    let c = clip(8 * B, &[(0, B, 48), (2 * B, B, 60)], Some((2 * B, 4 * B)));
    let d = DrawnNotes::of(&c);
    let flags: Vec<(u32, bool)> = d.iter().map(|(n, r)| (n.start, r)).collect();
    assert_eq!(flags, vec![(0, false), (2 * B, false), (4 * B, true), (6 * B, true)]);
    assert_eq!(d.boundaries(c.len_ticks).collect::<Vec<_>>(), vec![4 * B, 6 * B]);

    // Unlooped: the notes as written (a note past the end included, as
    // before: the drawing culls it), nothing a repeat, no marks.
    let c = clip(4 * B, &[(0, B, 60), (5 * B, B, 64)], None);
    let d = DrawnNotes::of(&c);
    assert_eq!(d.iter().map(|(n, r)| (*n, r)).collect::<Vec<_>>(), c.notes.iter().map(|n| (*n, false)).collect::<Vec<_>>());
    assert_eq!(d.boundaries(c.len_ticks).count(), 0);
    // A clip shorter than its loop: no repeat, no mark.
    let c = clip(2 * B, &[(0, B, 60)], Some((0, 4 * B)));
    assert_eq!(DrawnNotes::of(&c).boundaries(c.len_ticks).count(), 0);
}

/// The arrangement draws a looped clip's played notes from a cache kept per
/// clip revision (not expanded on every draw): the same notes as
/// `played_notes`, expanded again when the clip changes.
#[test]
fn the_played_notes_cache_matches_and_refreshes_when_the_clip_changes() {
    use crate::views::clip::{DrawnNotes, PlayedCache};
    let mut a = crate::state::Arrangement::empty();
    a.clips.clear();
    let id = a.add_clip(0, 0, 10 * B);
    {
        let c = a.clip_mut(id).unwrap();
        c.notes = vec![Note::new(1, 0, B, 60), Note::new(2, 2 * B, B, 62)];
        c.looped = Some(ClipLoop { start: 0, end: 4 * B });
    }
    let cache = PlayedCache::default();
    let c = a.clip(id).unwrap();
    let first = cache.get(c);
    assert_eq!(&first[..], &c.played_notes()[..]);
    assert!(std::rc::Rc::ptr_eq(&first, &cache.get(c)), "unchanged: not expanded again");
    let drawn = |c: &Clip, cache: &PlayedCache| DrawnNotes::cached(c, cache).iter().map(|(n, r)| (*n, r)).collect::<Vec<_>>();
    let of = |c: &Clip| DrawnNotes::of(c).iter().map(|(n, r)| (*n, r)).collect::<Vec<_>>();
    assert_eq!(drawn(c, &cache), of(c));

    a.clip_mut(id).unwrap().looped = Some(ClipLoop { start: 0, end: 2 * B });
    let c = a.clip(id).unwrap();
    assert_eq!(&cache.get(c)[..], &c.played_notes()[..], "a changed clip is expanded again");
    assert_eq!(drawn(c, &cache), of(c));
    assert_eq!(cache.len(), 1, "one entry per clip");

    // An unlooped clip draws its notes as written and is never cached.
    let u = a.add_clip(1, 0, 4 * B);
    let u = a.clip(u).unwrap();
    assert_eq!(drawn(u, &cache), of(u));
    assert_eq!(cache.len(), 1);
    cache.retain(|k| k != id);
    assert!(cache.is_empty());
}

// ── Cutting a looped clip keeps its sound (1.0 has no clip start offset) ──

/// What the clips on track 0 play, in song ticks: (start, pitch, len).
fn heard(a: &crate::state::Arrangement) -> Vec<(u32, u8, u32)> {
    let mut v: Vec<(u32, u8, u32)> = a
        .clips
        .iter()
        .filter(|c| c.lane == 0)
        .flat_map(|c| c.played_notes().into_iter().map(move |n| (c.start_ticks + n.start, n.pitch, n.len)))
        .collect();
    v.sort();
    v
}

/// A 4-bar clip at song tick 0 on track 0 looped over `lp` (ticks), with
/// notes at beats 0, 2 and 5 (and one at beat 9).
fn looped_song(lp: (u32, u32)) -> (crate::state::Arrangement, u32) {
    let mut a = crate::state::Arrangement::empty();
    a.clips.clear();
    let id = a.add_clip(0, 0, 16 * B);
    let c = a.clip_mut(id).unwrap();
    c.notes = vec![Note::new(1, 0, B, 60), Note::new(2, 2 * B, B, 62), Note::new(3, 5 * B, B, 64), Note::new(4, 9 * B, B, 72)];
    c.next_note_id = 5;
    c.looped = Some(ClipLoop { start: lp.0, end: lp.1 });
    (a, id)
}

/// Split a 4-bar clip looped over bar 1 at bar 3: the right part plays what
/// bars 3-4 played (its repeats written out, no loop); the left is as it was.
#[test]
fn splitting_a_looped_clip_after_its_first_pass_keeps_the_repeats() {
    let (mut a, id) = looped_song((0, 4 * B));
    let before = heard(&a);
    let left_before: Vec<Note> = a.clip(id).unwrap().played_notes().into_iter().filter(|n| n.start < 8 * B).collect();
    let rid = a.split_clip(id, 8 * B).unwrap();
    assert_eq!(heard(&a), before, "bars 3-4 play exactly what they played");
    let r = a.clip(rid).unwrap();
    assert!(!r.played_notes().is_empty(), "the right part is not silent");
    assert_eq!(r.looped, None, "the right part has its repeats written out");
    let l = a.clip(id).unwrap();
    assert_eq!(l.looped, Some(ClipLoop { start: 0, end: 4 * B }), "the left part keeps its loop");
    assert_eq!(l.played_notes(), left_before);
    // Written-out notes have distinct ids, all below the clip's next id.
    let mut ids: Vec<u32> = r.notes.iter().map(|n| n.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), r.notes.len());
    assert!(r.notes.iter().all(|n| n.id < r.next_note_id));
}

/// Split half a bar into a one-bar loop: the same sound across both parts.
#[test]
fn splitting_inside_the_loop_keeps_the_rhythm() {
    let (mut a, id) = looped_song((0, 4 * B));
    let before = heard(&a);
    a.split_clip(id, 2 * B).unwrap();
    assert_eq!(heard(&a), before);
}

/// Delete Time in the middle of a looped clip: what remains plays as
/// before on each side of the cut.
#[test]
fn deleting_time_inside_a_looped_clip_keeps_what_remains() {
    let (mut a, _) = looped_song((0, 4 * B));
    let before = heard(&a);
    a.delete_time(5 * B, 7 * B);
    let want: Vec<(u32, u8, u32)> = before
        .iter()
        .filter(|n| n.0 < 5 * B || n.0 >= 7 * B)
        .map(|&(s, p, l)| if s >= 7 * B { (s - 2 * B, p, l) } else { (s, p, l) })
        .collect();
    assert_eq!(heard(&a), want);
}

/// A part that starts at or before the loop's start keeps the loop (at its
/// song position): the music is the same and the loop stays editable.
#[test]
fn a_part_starting_before_the_loop_keeps_the_loop() {
    let (a, id) = looped_song((4 * B, 8 * B));
    let c = a.clip(id).unwrap();
    let t = c.trimmed(2 * B, 16 * B);
    assert_eq!(t.looped, Some(ClipLoop { start: 2 * B, end: 6 * B }));
    let abs = |c: &Clip| c.played_notes().iter().map(|n| (c.start_ticks + n.start, n.pitch, n.len)).collect::<Vec<_>>();
    let want: Vec<_> = abs(c).into_iter().filter(|n| n.0 >= 2 * B).collect();
    assert_eq!(abs(&t), want);
}

/// Copy Time over a repeat copies what plays there.
#[test]
fn copy_time_over_a_repeat_copies_what_plays() {
    let (a, _) = looped_song((0, 4 * B));
    let before = heard(&a);
    let board = a.copy_range(8 * B, 12 * B, 0..=0, false);
    let part = &board.clips[0].clip;
    let got: Vec<(u32, u8, u32)> = part.played_notes().iter().map(|n| (8 * B + n.start, n.pitch, n.len)).collect();
    let want: Vec<_> = before.into_iter().filter(|n| n.0 >= 8 * B && n.0 < 12 * B).collect();
    assert_eq!(got, want);
}
