//! Phase C step 2: format 16, clip loops. Only a project with a looped clip
//! saves as 16 (a `loop` on that clip: ticks from its start); every other
//! project saves as before, byte for byte; a `loop` in an older file is
//! refused as damaged; a build that reads 15 refuses a 16 file with "Update
//! Cartwave"; saving a looped clip over an older file asks for Save As.

use std::sync::Arc;

use ui::file;
use ui::state::{ClipLoop, PPQ};

fn songs() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/songs")
}

fn demo() -> file::Project {
    let text = std::fs::read_to_string(songs().join("v13/demo_band.cartwave")).unwrap();
    file::from_str(&text).unwrap()
}

fn looped_demo() -> file::Project {
    let mut p = demo();
    let id = p.arrangement.clips[0].id;
    let c = Arc::make_mut(p.arrangement.clips.iter_mut().find(|c| c.id == id).unwrap());
    c.looped = Some(ClipLoop { start: PPQ, end: 4 * PPQ });
    p
}

#[test]
fn a_looped_clip_saves_as_16_and_opens_as_itself() {
    let p = looped_demo();
    assert_eq!(file::version_for(&p), file::VERSION_LOOP);
    let text = file::to_string(&p);
    assert!(text.contains("\"version\": 16,"), "{}", &text[..120]);
    let before = file::to_string(&demo()).matches("\"loop\"").count();
    assert_eq!(text.matches("\"loop\"").count(), before + 1, "only the looped clip writes a loop");
    assert!(text.contains(&format!("\"start\": {}", PPQ)) && text.contains(&format!("\"end\": {}", 4 * PPQ)));
    let q = file::from_str(&text).unwrap();
    assert!(q.load_report.is_empty(), "{:?}", q.load_report);
    assert_eq!(q.arrangement.clips[0].looped, Some(ClipLoop { start: PPQ, end: 4 * PPQ }));
    assert!(q.arrangement.clips[1..].iter().all(|c| c.looped.is_none()));
    assert_eq!(file::to_string(&q), text, "saves again byte for byte");
}

#[test]
fn without_a_looped_clip_a_song_saves_as_before_byte_for_byte() {
    let text = std::fs::read_to_string(songs().join("v13/demo_band.cartwave")).unwrap();
    let p = file::from_str(&text).unwrap();
    assert!(file::version_for(&p) < file::VERSION_LOOP);
    assert_eq!(file::to_string(&p), text);
    // A loop turned off forgets its region: back to the older format.
    let mut q = looped_demo();
    let id = q.arrangement.clips[0].id;
    Arc::make_mut(q.arrangement.clips.iter_mut().find(|c| c.id == id).unwrap()).looped = None;
    assert_eq!(file::to_string(&q), text);
}

#[test]
fn a_loop_in_an_older_file_or_a_bad_loop_is_refused() {
    let text = file::to_string(&looped_demo());
    let older = text.replace("\"version\": 16,", "\"version\": 15,");
    let e = file::from_str(&older).expect_err("refused");
    assert!(e.contains("damaged") && e.contains("version 16 field (`loop`)"), "{e}");
    let backwards = text.replace(&format!("\"end\": {}", 4 * PPQ), "\"end\": 0");
    let e = file::from_str(&backwards).expect_err("refused");
    assert!(e.contains("loop ends before it starts"), "{e}");
}

#[test]
fn a_build_that_reads_15_refuses_a_16_file_and_older_files_ask_for_save_as() {
    // This build reads 16; the next one up is refused with Update Cartwave
    // (migration.rs checks that message for NEWEST + 1, so a 15 build said
    // the same of a 16 file).
    assert_eq!(file::NEWEST, file::VERSION_LOOP);
    // A loop added to a format 13 song: saving over it asks for Save As.
    let p = looped_demo();
    assert!(file::save_upgrades(file::VERSION_ORIGINALS, &p));
    assert!(file::save_upgrades(file::VERSION_METER, &p));
    assert!(!file::save_upgrades(file::VERSION_LOOP, &p));
}
