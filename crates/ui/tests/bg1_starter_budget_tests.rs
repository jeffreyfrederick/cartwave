//! BG1 (the owner's d-2026-12-13-3; newcomer step N3.2): the 2A03 engine's
//! peak budget is the busiest frame measured on the corpus and on the five
//! starter styles with a melody (3,478: Adventure, at the loop jump) plus
//! headroom: 4,000 (phase A spec §6.3). A starter style with the newcomer's
//! melody shows no warning: no too-busy row, nothing on the NES banner. Each
//! of them is over the old 3,000, which stays as advice in Export ▸ For a
//! game's README, never a mark.

use ui::checker::adapter::check_project;
use ui::checker;
use ui::export::{game_files, game_music, GameInput};
use ui::export::game_songs::GAME_ADVICE_CYCLES;
use ui::file::Project;
use ui::fixes::{self, Kind};
use ui::nes_marks;
use ui::new_project::{project_in, Choice, Style};
use ui::parts::{Role, Side};
use ui::rom_cpu;
use ui::state::TICKS_PER_BAR;

/// The style's NES project with the newcomer's melody (NEWCOMER.md N2.3: 16
/// notes, one a beat over bars 1-4, in "Your melody").
fn with_melody(s: Style) -> Project {
    let mut p = project_in(Choice::Nes, s);
    let a = &mut p.arrangement;
    let mel = a.lanes.iter().position(|l| l.role == Some(Role::Melody)).unwrap();
    let id = a.clips.iter().find(|c| c.lane == mel).map(|c| c.id).expect("the melody clip");
    let c = a.clip_mut(id).unwrap();
    let beat = TICKS_PER_BAR / 4;
    c.notes = (0..16).map(|i| ui::notes::Note::new(i + 1, i * beat, beat, 72 + [0u8, 2, 4, 5, 7, 9, 11, 12][i as usize % 8])).collect();
    c.next_note_id = 17;
    p
}

/// N3.1: every clip again after the last (Ctrl+A, Ctrl+D), the loop over both.
fn doubled(mut p: Project) -> Project {
    let end = p.arrangement.clips.iter().map(|c| c.start_ticks + c.len_ticks).max().unwrap();
    let mut next = p.arrangement.clips.iter().map(|c| c.id).max().unwrap() + 1;
    let copies: Vec<ui::state::Clip> = p
        .arrangement
        .clips
        .iter()
        .map(|c| {
            let mut d = (**c).clone();
            d.id = next;
            next += 1;
            d.start_ticks += end;
            d
        })
        .collect();
    for d in copies {
        p.arrangement.push_clip(d);
    }
    p.loop_end_ticks = 2 * end;
    p
}

/// The cartridge's busiest frame (the measure the banner reads).
fn peak(p: &Project) -> u32 {
    let built = ui::rom::build(p).unwrap();
    *ui::rom::cpu_profile(&built).unwrap().0.iter().max().unwrap()
}

#[test]
fn the_2a03_peak_budget_is_4000_and_the_vrc6s_is_unchanged() {
    assert_eq!(checker::cpu_budget(false), (1500, 4000));
    assert_eq!(checker::cpu_budget(true), (3000, 6000));
    assert_eq!(GAME_ADVICE_CYCLES, 3000);
}

#[test]
fn every_starter_style_with_a_melody_shows_no_warning() {
    for s in Style::WRITTEN {
        for (what, p) in [("melody", with_melody(s)), ("melody, doubled", doubled(with_melody(s)))] {
            let pk = peak(&p);
            // Over the old budget (the red N3.2 of Run 21), within the new one.
            assert!(pk > GAME_ADVICE_CYCLES && pk <= checker::cpu_budget(false).1, "{s:?} {what}: {pk}");
            let mark = rom_cpu::measure(&p);
            assert_eq!(mark, None, "{s:?} {what}: {pk} cycles");
            let c = rom_cpu::with(&check_project(&p.arrangement, p.target, p.master_db, false), mark.as_ref());
            let rows = fixes::rows(&p.arrangement, &c);
            assert!(!rows.iter().any(|r| r.key.1 == Kind::TooBusy), "{s:?} {what}: {rows:#?}");
            assert_eq!(nes_marks::of(&p.arrangement, &c, p.target, Side::Nes).rows, 0, "{s:?} {what}: the NES banner: {rows:#?}");
        }
    }
}

fn readme(p: &Project) -> String {
    let m = game_music(&[GameInput { name: "song".into(), project: p.clone() }], false).unwrap();
    game_files(&m).into_iter().find(|f| f.0 == "README.txt").unwrap().1
}

#[test]
fn for_a_game_keeps_3000_as_advice_in_its_readme() {
    let busy = readme(&with_melody(Style::Adventure));
    assert!(busy.contains("Advice, not a limit:") && busy.contains("under about 3,000 cycles per frame"), "{busy}");
    let line = busy.lines().find(|l| l.contains("cycles per frame: ")).unwrap();
    assert!(line.ends_with("peak (over the advice above)."), "{line}");
    // A song under the advice: its line says nothing more.
    let calm = readme(&project_in(Choice::Nes, Style::Adventure));
    let line = calm.lines().find(|l| l.contains("cycles per frame: ")).unwrap();
    assert!(line.ends_with(" peak.") && !line.contains("advice"), "{line}");
}
