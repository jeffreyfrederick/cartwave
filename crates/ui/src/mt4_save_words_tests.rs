//! MT1 review M1 (fixed with MT4, the first ticket that makes a meter
//! reachable): File > Save's question names what the save adds. A format 13
//! song that gains a time signature change isn't asked about a device chain
//! it doesn't have.

use crate::file;
use crate::state::meter::Change;
use crate::state::{Sig, TICKS_PER_BAR};

fn v13_song() -> (file::Project, u32) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    file::load_with_version(&root.join("docs/songs/v13/demo_band.cartwave")).unwrap()
}

#[test]
fn a_format_13_song_with_a_meter_change_says_so() {
    let (mut p, v) = v13_song();
    assert_eq!(v, 13);
    assert!(!p.arrangement.has_devices(), "setup: no devices");
    p.arrangement.meter.insert(Change { tick: 4 * TICKS_PER_BAR, sig: Sig::new(3, 4).unwrap() });
    let (question, not_saved) = super::save_question(false, Some(v), &p, "Demo").expect("format 15 now: ask");
    assert!(question.starts_with("Saving \"Demo\" adds its time signature changes, which older versions of Cartwave can't open."), "{question}");
    assert!(!question.contains("device chain"), "{question}");
    assert!(not_saved.contains("would add its time signature changes") && !not_saved.contains("device chain"), "{not_saved}");
}

#[test]
fn the_song_signature_alone_and_a_scale_have_their_own_words() {
    let (mut p, v) = v13_song();
    p.arrangement.meter.set_song(Sig::new(3, 4).unwrap());
    let (q, _) = super::save_question(false, Some(v), &p, "Demo").unwrap();
    assert!(q.contains("adds its time signature, which"), "{q}");
    p.arrangement.scale = Some(crate::scales::Key::new(9, &crate::scales::ALL[1]));
    let (q, _) = super::save_question(false, Some(v), &p, "Demo").unwrap();
    assert!(q.contains("adds its time signature and its scale, which"), "{q}");
}

#[test]
fn a_format_14_song_with_devices_and_a_change_names_only_the_change() {
    let (mut p, _) = v13_song();
    p.arrangement.add_device(crate::automation::AutoOwner::Main, crate::devices::Kind::Audio(crate::devices::AudioEffect::Limiter), None).unwrap();
    p.arrangement.meter.insert(Change { tick: 4 * TICKS_PER_BAR, sig: Sig::new(7, 8).unwrap() });
    let (q, _) = super::save_question(false, Some(14), &p, "Demo").unwrap();
    assert!(q.contains("adds its time signature changes, which"), "{q}");
    // From format 13 it adds both.
    let (q, _) = super::save_question(false, Some(13), &p, "Demo").unwrap();
    assert!(q.contains("adds its device chain and its time signature changes, which"), "{q}");
}
