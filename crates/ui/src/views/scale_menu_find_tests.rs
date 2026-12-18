//! MT13 (batch 5 spec §3.7, d-2026-12-10-64): Find the scale of these notes,
//! in the SCALE chooser. The model (what it looks at, whom it sets, what it
//! says, the other key that fits the same notes), the key hint that drops
//! whole items, and the app: a real pointer opens the field and clicks the
//! row; one undo step takes it back.

use super::*;
use crate::notes::Note;
use crate::state::{Arrangement, TICKS_PER_BAR};

const A: u8 = 9;

/// A song with a lead clip holding `pitches` (one sixteenth each) and a
/// bass clip and a drum clip with none.
fn song(pitches: &[u8]) -> (Arrangement, u32, u32, u32) {
    let mut a = Arrangement::empty();
    let lead = a.add_clip(0, 0, TICKS_PER_BAR);
    let bass = a.add_clip(1, 0, TICKS_PER_BAR);
    let drums = a.add_clip(3, 0, TICKS_PER_BAR);
    let c = a.clip_mut(lead).unwrap();
    let step = TICKS_PER_BAR / 16;
    c.notes = pitches.iter().enumerate().map(|(i, &p)| Note::new(i as u32 + 1, i as u32 * step, step, p)).collect();
    c.next_note_id = pitches.len() as u32 + 1;
    (a, lead, bass, drums)
}

/// A minor's notes with A most often: A A A B C D E F G (A4 = 69).
const A_MINOR_TUNE: [u8; 9] = [69, 69, 69, 71, 72, 74, 76, 77, 79];

fn always(_: &str) -> bool {
    true
}

#[test]
fn it_sets_the_song_to_what_it_finds_and_names_the_key_with_the_same_notes() {
    let (mut a, lead, _, _) = song(&A_MINOR_TUNE);
    let o = apply_find(&mut a, lead, &[], Target::Song, always).unwrap();
    assert!(o.changed);
    assert_eq!(a.scale, Some(Key::new(A, &ALL[scales::MINOR])));
    assert_eq!(a.clip(lead).unwrap().scale, None, "the clip follows the song");
    assert_eq!(o.status, "Found A Minor (C Major fits the same notes): 9 of 9 notes in it. Set for the whole song; Undo takes it back.");
    assert_eq!(o.hover, None);
    assert_eq!(label(&a, lead), "A Minor (song)");
    // Again: nothing changes, so no undo step; it still says what it found.
    let o = apply_find(&mut a, lead, &[], Target::Song, always).unwrap();
    assert!(!o.changed);
    assert_eq!(o.status, "Found A Minor (C Major fits the same notes): 9 of 9 notes in it. Already the scale for the whole song.");
}

#[test]
fn the_real_status_line_fits_whole_at_1208_px() {
    // The longest names: "A# Major Pentatonic (G Minor Pentatonic fits the
    // same notes)", of 999 selected notes, for this clip only.
    let worst = "Found A# Major Pentatonic (G Minor Pentatonic fits the same notes): 999 of 999 selected notes in it. Set for this clip only; Undo takes it back.";
    assert!(fits_status(worst), "{worst}");
    assert!(!fits_status(&worst.repeat(3)));
}

#[test]
fn when_the_line_would_be_cut_the_other_key_moves_to_the_hover() {
    let (mut a, lead, _, _) = song(&A_MINOR_TUNE);
    let o = apply_find(&mut a, lead, &[], Target::Song, |t| !t.contains("fits")).unwrap();
    assert_eq!(o.status, "Found A Minor: 9 of 9 notes in it. Set for the whole song; Undo takes it back.");
    assert_eq!(o.hover.as_deref(), Some("A Minor (C Major fits the same notes)"));
    // With no other key, nothing moves.
    let (mut a, lead, _, _) = song(&[69, 71, 72, 74, 76, 77, 80]);
    let o = apply_find(&mut a, lead, &[], Target::Song, |_| false).unwrap();
    assert!(o.status.starts_with("Found A Harmonic Minor: 7 of 7 notes"), "{}", o.status);
    assert_eq!(o.hover, None);
}

#[test]
fn for_this_clip_only_it_sets_only_the_clip_and_says_so() {
    let (mut a, lead, bass, _) = song(&A_MINOR_TUNE);
    let c_major = Key::new(0, &ALL[scales::MAJOR]);
    a.scale = Some(c_major);
    let o = apply_find(&mut a, lead, &[], Target::Clip, always).unwrap();
    assert!(o.changed);
    assert_eq!(a.scale, Some(c_major), "the song keeps its scale");
    assert_eq!(a.clip(lead).unwrap().scale, Some(Key::new(A, &ALL[scales::MINOR])));
    assert_eq!(a.clip(bass).unwrap().scale, None, "other clips keep following the song");
    assert!(o.status.contains("Set for this clip"), "{}", o.status);
    assert!(o.status.ends_with("Set for this clip only; Undo takes it back."), "{}", o.status);
    assert_eq!(label(&a, lead), "A Minor (clip)");
}

#[test]
fn several_selected_clips_all_get_it_drum_parts_left_out() {
    let (mut a, lead, bass, drums) = song(&A_MINOR_TUNE);
    a.selection = vec![lead, bass, drums];
    assert!(apply_find(&mut a, lead, &[], Target::Clip, always).unwrap().changed);
    let am = Some(Key::new(A, &ALL[scales::MINOR]));
    assert_eq!((a.clip(lead).unwrap().scale, a.clip(bass).unwrap().scale, a.clip(drums).unwrap().scale), (am, am, None));
}

#[test]
fn selected_notes_win_over_the_clip() {
    // The clip is A Minor's notes, then an F# and a C# (ids 10, 11).
    let mut tune = A_MINOR_TUNE.to_vec();
    tune.extend([66, 73]);
    let (mut a, lead, _, _) = song(&tune);
    // Select A D E F# (ids 1, 6, 7, 10), in time order, ending on F#: the
    // last note weighs extra, so F# Minor; D, G and A Major hold the same
    // notes, D is the lowest.
    let sel = [6, 7, 10, 1];
    let step = TICKS_PER_BAR / 16;
    assert_eq!(find_notes(&a, lead, &sel), (vec![(69, step), (74, step), (76, step), (66, step)], true));
    let o = apply_find(&mut a, lead, &sel, Target::Song, always).unwrap();
    assert!(o.status.starts_with("Found F# Minor (D Major fits the same notes): 4 of 4 selected notes in it."), "{}", o.status);
    // None selected (or the selection is of another clip's ids): the clip.
    assert_eq!(find_notes(&a, lead, &[]).0.len(), 11);
    assert_eq!(find_notes(&a, lead, &[99]).0.len(), 11);
}

#[test]
fn notes_past_the_clip_end_are_not_looked_at_and_lengths_stop_there() {
    let (mut a, lead, _, _) = song(&A_MINOR_TUNE);
    let c = a.clip_mut(lead).unwrap();
    c.notes.push(Note::new(50, TICKS_PER_BAR, 10, 61));
    c.notes[8].len = 10 * TICKS_PER_BAR;
    let (notes, _) = find_notes(&a, lead, &[]);
    assert_eq!(notes.len(), 9);
    assert_eq!(notes[8].1, TICKS_PER_BAR - 8 * (TICKS_PER_BAR / 16), "cut at the clip's end");
    assert_eq!(find_notes(&a, lead, &[50]).0.len(), 9, "a selected note past the end isn't either");
}

#[test]
fn with_no_notes_or_on_a_drum_part_it_is_greyed_and_does_nothing() {
    let (mut a, lead, bass, drums) = song(&A_MINOR_TUNE);
    assert!(find_on(&a, lead, &[]));
    assert!(!find_on(&a, bass, &[]));
    assert_eq!(find_help(&a, bass, &[], Target::Song), "This clip has no notes.");
    let before = a.clone();
    assert_eq!(apply_find(&mut a, bass, &[], Target::Song, always), None);
    // A drum clip with notes: still nothing (a scale doesn't apply).
    a.clip_mut(drums).unwrap().notes.push(Note::new(1, 0, 10, 40));
    assert!(!find_on(&a, drums, &[]));
    assert_eq!(apply_find(&mut a, drums, &[], Target::Song, always), None);
    a.clip_mut(drums).unwrap().notes.clear();
    assert_eq!(a, before);
}

#[test]
fn it_never_moves_or_deletes_a_note() {
    let (mut a, lead, _, _) = song(&[60, 61, 62, 63, 70, 71]);
    let notes = a.clip(lead).unwrap().notes.clone();
    apply_find(&mut a, lead, &[], Target::Song, always).unwrap();
    apply_find(&mut a, lead, &[], Target::Clip, always).unwrap();
    assert_eq!(a.clip(lead).unwrap().notes, notes);
}

#[test]
fn the_hover_says_what_it_looks_at_and_what_it_would_find() {
    let (a, lead, _, _) = song(&A_MINOR_TUNE);
    assert_eq!(
        find_help(&a, lead, &[], Target::Song),
        "Find the scale of this clip's 9 notes: A Minor (C Major fits the same notes), for the whole song. Undo takes it back"
    );
    assert!(find_help(&a, lead, &[1, 2], Target::Clip).starts_with("Find the scale of the 2 selected notes: A "));
    assert!(find_help(&a, lead, &[1, 2], Target::Clip).contains(", for this clip."));
}

#[test]
fn the_row_comes_last_on_the_grid_and_the_words_fit() {
    let (_, (x, y, w, h)) = layout().into_iter().find(|(i, _)| *i == Item::Find).unwrap();
    let (_, (_, oy, _, oh)) = layout().into_iter().find(|(i, _)| *i == Item::Off).unwrap();
    assert_eq!(y, oy + oh, "right under the off row");
    assert_eq!((x % 4.0, y % 4.0, w % 4.0, h % 4.0), (0.0, 0.0, 0.0, 0.0));
    assert_eq!(y + h + PAD, H, "the chooser ends 8 px under it");
    assert_eq!(hit(x + 30.0, y + 4.0), Some(Item::Find));
    // Never cut (d-2026-12-10-59): the words, at 12 px Medium, fit the row
    // after its 20 px indent with room to spare.
    let tw = gfx::text_width(&gfx::font(Face::Medium, 12.0), FIND_WORDS);
    assert!(20.0 + tw + 8.0 <= w, "{tw} px in a {w} px row");
    // A pick of Find through `apply` changes nothing (it needs the notes).
    let (mut a, lead, _, _) = song(&A_MINOR_TUNE);
    assert!(!apply(&mut a, lead, Target::Song, Item::Find));
}

#[test]
fn the_key_hint_drops_whole_items_and_never_ends_mid_word() {
    let full = "Double-click add / delete · B draw · Ctrl-drag copy · Alt no snap · Esc close";
    // One px per character, for the arithmetic.
    let w = |t: &str| t.chars().count() as f32;
    assert_eq!(fit_hint(full, 1000.0, w), full);
    assert_eq!(fit_hint(full, w(full) - 1.0, w), "Double-click add / delete · B draw · Ctrl-drag copy · Alt no snap");
    assert_eq!(fit_hint(full, 40.0, w), "Double-click add / delete · B draw");
    assert_eq!(fit_hint(full, 26.0, w), "Double-click add / delete");
    assert_eq!(fit_hint(full, 10.0, w), "");
    // Every room from 0 to the whole: a run of whole items from the first.
    for room in 0..=w(full) as usize {
        let t = fit_hint(full, room as f32, w);
        assert!(w(&t) <= room as f32);
        assert!(t.is_empty() || full.starts_with(&t) && (t.len() == full.len() || full[t.len()..].starts_with(" · ")), "{room}: {t:?}");
        assert!(!t.contains('…'));
    }
}

// ───────────────────────────── The app ─────────────────────────────

mod app {
    use vizia::backend::BackendContext;
    use vizia::events::EventManager;
    use vizia::prelude::*;

    use super::super::{layout, Item, Target};
    use crate::scales::{self, Key, ALL};
    use crate::shortcuts::Action;
    use crate::{AppEvent, AppState};

    const CHILD: &str = "CARTWAVE_TEST_SCALE_FIND_CHILD";

    fn in_child(test: &str) {
        let dir = std::env::temp_dir().join(format!("cartwave-{}-{}", test.replace("::", "-"), std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test, "--nocapture"])
            .env("CARTWAVE_DATA_DIR", &dir)
            .env(CHILD, "1")
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success() && text.contains("1 passed"), "{text}");
    }

    struct App {
        cx: BackendContext,
        ev: EventManager,
        scale: f32,
    }

    impl App {
        fn new(scale: f32) -> App {
            let mut app = App { cx: BackendContext::new(crate::headless::app()), ev: EventManager::new(), scale };
            app.cx.set_scale_factor(scale as f64);
            app.cx.set_window_size(Entity::root(), 1440.0 * scale, 920.0 * scale);
            app.lay_out();
            app.send(AppEvent::Tick);
            app.lay_out();
            app
        }

        fn lay_out(&mut self) {
            for _ in 0..3 {
                self.cx.process_style_updates();
                self.cx.process_visual_updates();
                self.ev.flush_events(self.cx.context(), |_| {});
            }
        }

        fn send(&mut self, e: AppEvent) {
            self.cx.with_current(Entity::root(), |cx| cx.emit(e));
            self.ev.flush_events(self.cx.context(), |_| {});
            self.lay_out();
        }

        fn click(&mut self, (x, y): (f32, f32)) {
            let s = self.scale;
            for we in [WindowEvent::MouseMove(x * s, y * s), WindowEvent::MouseDown(MouseButton::Left), WindowEvent::MouseUp(MouseButton::Left)] {
                self.cx.emit_window_event(Entity::root(), we);
                self.ev.flush_events(self.cx.context(), |_| {});
            }
            self.lay_out();
        }

        fn bounds(&mut self, id: &str) -> Option<(f32, f32, f32, f32)> {
            let s = self.scale;
            let cx = EventContext::new(self.cx.context());
            let e = cx.resolve_entity_identifier(id)?;
            let b = cx.cache.get_bounds(e);
            Some((b.x / s, b.y / s, b.w / s, b.h / s))
        }

        fn item(&mut self, it: Item) -> (f32, f32) {
            let (mx, my, _, _) = self.bounds("piano-scale-menu").expect("the chooser is open");
            let (_, (x, y, w, h)) = layout().into_iter().find(|(i, _)| *i == it).unwrap();
            (mx + x + w * 0.5, my + y + h * 0.5)
        }

        fn state(&mut self) -> crate::Signals {
            self.cx.context().data::<AppState>().s
        }
    }

    #[test]
    fn a_pointer_finds_the_scale_one_undo_step() {
        in_child("views::scale_menu::find_tests::app::find_in_its_own_process");
    }

    #[test]
    fn find_in_its_own_process() {
        if std::env::var_os(CHILD).is_none() {
            return;
        }
        for scale in [1.0f32, 1.5] {
            let mut app = App::new(scale);
            let s = app.state();
            let lead = s
                .arrangement
                .with_untracked(|a| a.clips.iter().filter(|c| !c.notes.is_empty() && a.lanes.get(c.lane).is_some_and(|l| l.layout_chan().0 == 0)).map(|c| c.id).min())
                .expect("a pulse clip with notes");
            app.send(AppEvent::OpenPiano(lead));
            let expect = s.arrangement.with_untracked(|a| {
                let (p, _) = super::super::find_notes(a, lead, &[]);
                scales::find(&p).unwrap().key
            });

            // Open the field, pick C# Whole Tone (two undo steps), then Find.
            let (fx, fy, fw, fh) = app.bounds("piano-scale").expect("the SCALE field");
            app.click((fx + fw * 0.5, fy + fh * 0.5));
            let at = app.item(Item::Root(1));
            app.click(at);
            let at = app.item(Item::Scale(12));
            app.click(at);
            let picked = Some(Key::new(1, &ALL[12]));
            assert_eq!(s.arrangement.with_untracked(|a| a.scale), picked);
            assert_ne!(Some(expect), picked);
            let find = app.item(Item::Find);
            app.click(find);
            assert_eq!(s.arrangement.with_untracked(|a| (a.scale, a.clip(lead).unwrap().scale)), (Some(expect), None), "Find sets the song's scale at {scale}");
            let status = s.status.get_untracked();
            assert!(status.starts_with(&format!("Found {}", expect.name())), "{status}");
            assert!(app.bounds("piano-scale-menu").is_some_and(|b| b.2 > 0.0), "the chooser stays open, showing what it found");

            // One undo step: back to C# Whole Tone; one more, C# Major (the
            // root pick).
            app.send(AppEvent::Run(Action::Undo));
            assert_eq!(s.arrangement.with_untracked(|a| a.scale), picked, "one Undo takes Find back");
            app.send(AppEvent::Run(Action::Undo));
            assert_eq!(s.arrangement.with_untracked(|a| a.scale), Some(Key::new(1, &ALL[scales::MAJOR])));

            // This clip only, with two notes selected: the clip gets the
            // scale of those two.
            app.send(AppEvent::Run(Action::Redo));
            app.send(AppEvent::Run(Action::Redo));
            let open = app.bounds("piano-scale-menu").is_some_and(|b| b.2 > 0.0);
            if !open {
                app.click((fx + fw * 0.5, fy + fh * 0.5));
            }
            let sel: Vec<u32> = s.arrangement.with_untracked(|a| a.clip(lead).unwrap().notes.iter().take(2).map(|n| n.id).collect());
            s.piano.update(|p| p.sel = sel.clone());
            app.lay_out();
            let for_clip = app.item(Item::For(Target::Clip));
            app.click(for_clip);
            let find = app.item(Item::Find);
            app.click(find);
            let want = s.arrangement.with_untracked(|a| {
                let (p, picked) = super::super::find_notes(a, lead, &sel);
                assert!(picked);
                scales::find(&p).unwrap().key
            });
            assert_eq!(s.arrangement.with_untracked(|a| a.clip(lead).unwrap().scale), Some(want));
            assert_eq!(s.arrangement.with_untracked(|a| a.scale), Some(expect), "This clip only leaves the song's scale");
            assert!(s.status.get_untracked().contains("Set for this clip"), "{}", s.status.get_untracked());
            assert!(s.status.get_untracked().contains("of 2 selected notes in it"), "{}", s.status.get_untracked());
            app.send(AppEvent::Run(Action::Undo));
            assert_eq!(s.arrangement.with_untracked(|a| a.clip(lead).unwrap().scale), None, "one Undo takes it back");
        }
    }
}
