//! Phase C step 3: a looped clip plays and exports as its notes written out
//! (`Clip::played_notes`) on every path: the engine (WAV, the editor, "For
//! a game"), the checker (NSF, NSFe, ROM) and MIDI export. The looped corpus
//! songs (docs/songs/v16) have a lead-in note, a note crossing the loop end
//! and 3.5 passes.

use std::sync::Arc;

use ui::file::{self, Project};
use ui::state::PPQ;

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load(rel: &str) -> Project {
    file::load(&root().join(rel)).unwrap()
}

fn unlooped(p: &Project) -> Project {
    let mut q = p.clone();
    for c in q.arrangement.clips.iter_mut() {
        if c.looped.is_some() {
            Arc::make_mut(c).looped = None;
        }
    }
    q
}

#[test]
fn the_checker_gets_every_repeat_of_a_looped_clip() {
    for rel in ["docs/songs/v16/loop_2a03.cartwave", "docs/songs/v16/loop_vrc6.cartwave"] {
        let p = load(rel);
        let s = ui::checker::adapter::project_song(&p);
        let looped: Vec<usize> = p.arrangement.clips.iter().filter(|c| c.looped.is_some()).map(|c| c.lane).collect();
        assert_eq!(looped.len(), 2, "{rel}: two looped clips");
        for lane in looped {
            let want: usize = p.arrangement.clips.iter().filter(|c| c.lane == lane).map(|c| c.played_notes().len()).sum();
            let once: usize = p.arrangement.clips.iter().filter(|c| c.lane == lane).map(|c| c.audible_notes().count()).sum();
            assert!(want > once, "{rel}: the loop repeats");
            // A MIDI effect (the VRC6 song's Chord) adds notes; the plain lane takes exactly the written-out notes.
            let has_fx = p.arrangement.lanes[lane].devices.iter().any(|d| d.kind.is_midi());
            if has_fx {
                assert!(s.tracks[lane].notes.len() >= want, "{rel}: lane {lane}");
            } else {
                assert_eq!(s.tracks[lane].notes.len(), want, "{rel}: lane {lane}");
            }
        }
    }
}

#[test]
fn the_engine_plays_the_repeats() {
    let p = load("docs/songs/v16/loop_2a03.cartwave");
    let secs = p.loop_end_ticks as f64 / PPQ as f64 * 60.0 / p.bpm as f64 + 1.0;
    let a = ui::render::hash(&ui::render::render(&p, secs.min(60.0)));
    let b = ui::render::hash(&ui::render::render(&unlooped(&p), secs.min(60.0)));
    assert_ne!(a, b, "the loop changes what plays");
}

#[test]
fn midi_export_writes_the_repeats() {
    let p = load("docs/songs/v16/loop_2a03.cartwave");
    let looped = ui::midi_export::write(&p, ui::midi_export::Notes::Written);
    let once = ui::midi_export::write(&unlooped(&p), ui::midi_export::Notes::Written);
    assert!(looped.len() > once.len(), "the repeats are in the file");
}
