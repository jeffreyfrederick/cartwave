//! MT12: the Scale device follows the song's scale (batch 5 spec §3.7,
//! Live's Use Current Scale). Off, or with no scale in force, a song plays,
//! checks and exports exactly as before; on, each clip's notes move in the
//! scale in force for it (its own, else the song's), through song-scale
//! changes and their undo, and the snapshot hears a change at once.

use std::sync::Arc;
use ui::automation::AutoOwner;
use ui::checker::adapter;
use ui::devices::events::{apply, DeviceEvent};
use ui::devices::scale::{self, Mode};
use ui::devices::{midi, Kind, MidiKind};
use ui::file::{self, Project};
use ui::history::{Doc, History, SongState};
use ui::hw_export;
use ui::scales::{Key, ALL, MAJOR, MINOR};
use ui::state::{Arrangement, Clip, Target};

const SCALE: Kind = Kind::Midi(MidiKind::Scale);
const DORIAN: usize = 2;

fn songs() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/songs")
}

/// The format-13 demo songs, by the names docs/songs/v13/HASHES.txt lists.
fn v13() -> Vec<(String, Project)> {
    let text = std::fs::read_to_string(songs().join("v13/HASHES.txt")).unwrap();
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("(\"")?.split('"').next().map(str::to_string))
        .map(|name| {
            let p = file::from_str(&std::fs::read_to_string(songs().join("v13").join(format!("{name}.{}", file::EXTENSION))).unwrap()).unwrap();
            (name, p)
        })
        .collect()
}

fn key(root: u8, s: usize) -> Key {
    Key::new(root, &ALL[s])
}

/// Adds a Scale with its own key `own`, mode `m` and Follow `follow` to
/// every track of `a`, by the app's device edits.
fn add_scale(a: &mut Arrangement, own: Key, m: Mode, follow: bool) {
    let (root, s) = scale::values_of(own);
    for id in a.lanes.iter().map(|l| l.id).collect::<Vec<_>>() {
        let t = AutoOwner::Track(id);
        assert!(apply(a, &DeviceEvent::Add { owner: t, kind: SCALE, at: None }));
        let d = a.lanes.iter().find(|l| l.id == id).unwrap().devices.midi.last().unwrap().id;
        let mode = if m == Mode::Degrees { 1.0 } else { 0.0 };
        for (k, v) in [("root", root), ("scale", s), ("mode", mode), ("follow", follow as u8 as f32)] {
            apply(a, &DeviceEvent::SetParam { owner: t, id: d, param: SCALE.param_index(k).unwrap(), value: v });
        }
        let dev = a.lanes.iter().find(|l| l.id == id).unwrap().devices.midi.last().unwrap();
        assert_eq!(scale::follows(dev), follow, "setup");
    }
}

/// `p` with each clip's notes written already moved as a Scale in mode `m`
/// moves them, in the key `key_of` gives the clip (drum and sample tracks
/// untouched); no device.
fn baked(p: &Project, m: Mode, key_of: impl Fn(&Arrangement, &Clip) -> Key) -> Project {
    let mut q = p.clone();
    q.arrangement.scale = None;
    let drums: Vec<bool> = p.arrangement.lanes.iter().map(scale::drum_rows).collect();
    for c in q.arrangement.clips.iter_mut() {
        if drums[c.lane] {
            continue;
        }
        let k = key_of(&p.arrangement, c);
        let c = Arc::make_mut(c);
        c.scale = None;
        for n in c.notes.iter_mut() {
            n.pitch = scale::play(k, m, n.pitch);
        }
    }
    q
}

/// What differs between `q` (with devices) and `r` (written already moved):
/// the editor's snapshot, the checker's song and marks under every target,
/// and the NSF, NSFe and ROM bytes.
fn differences(name: &str, q: &Project, r: &Project) -> Vec<String> {
    let mut bad = Vec::new();
    if q.arrangement.song_snapshot(q.target, 7) != r.arrangement.song_snapshot(r.target, 7) {
        bad.push(format!("{name}: the editor's snapshot differs"));
    }
    for t in Target::ALL {
        let (sq, nq) = adapter::song_of(&q.arrangement, t, q.master_db, true);
        let (sr, nr) = adapter::song_of(&r.arrangement, t, r.master_db, true);
        if sq != sr || nq != nr {
            bad.push(format!("{name}: the checker's song differs under {t:?}"));
        }
        if ui::checker::check(&sq) != ui::checker::check(&sr) {
            bad.push(format!("{name}: the checker's marks differ under {t:?}"));
        }
    }
    for t in [hw_export::Target::Nsf, hw_export::Target::Nsfe, hw_export::Target::Rom] {
        let meta = hw_export::meta_for("Song");
        let (x, y) = (hw_export::export(q, t, false, &meta).map(|x| x.bytes), hw_export::export(r, t, false, &meta).map(|x| x.bytes));
        if x != y {
            bad.push(format!("{name}: the {t:?} export differs"));
        }
    }
    bad
}

/// The exit's "bit-identical to main": with Follow off, a song scale and
/// clip scales change nothing (the device plays its own key, as DC7's
/// does); with Follow on and no scale in force, the same.
#[test]
fn follow_off_or_no_scale_in_force_plays_its_own_key_as_before() {
    let own = key(9, MINOR);
    let mut bad = Vec::new();
    for (name, p) in v13() {
        let r = baked(&p, Mode::Snap, |_, _| own);
        // Follow off, with a song scale and a clip scale on every clip.
        let mut q = p.clone();
        add_scale(&mut q.arrangement, own, Mode::Snap, false);
        q.arrangement.scale = Some(key(2, DORIAN));
        for c in q.arrangement.clips.iter_mut() {
            Arc::make_mut(c).scale = Some(key(6, MAJOR));
        }
        bad.extend(differences(&format!("{name} (Follow off)"), &q, &r));
        // Follow on, but no scale anywhere.
        let mut q = p.clone();
        add_scale(&mut q.arrangement, own, Mode::Snap, true);
        bad.extend(differences(&format!("{name} (Follow on, no scale)"), &q, &r));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The spec's exit: a song in a key with the device on Follow plays, checks
/// and exports the same notes as the song written in that key, whatever the
/// device's own key (Snap and Degrees).
#[test]
fn on_follow_a_song_plays_checks_and_exports_in_the_songs_scale() {
    let mut bad = Vec::new();
    let mut moved = 0;
    for (song, m) in [(key(9, MINOR), Mode::Snap), (key(2, DORIAN), Mode::Degrees)] {
        for (name, p) in v13() {
            let mut q = p.clone();
            q.arrangement.scale = Some(song);
            add_scale(&mut q.arrangement, key(0, MAJOR), m, true);
            let r = baked(&p, m, |_, _| song);
            if r.arrangement.song_snapshot(p.target, 7) != baked(&p, m, |_, _| key(0, MAJOR)).arrangement.song_snapshot(p.target, 7) {
                moved += 1;
            }
            bad.extend(differences(&format!("{name} in {}", song.name()), &q, &r));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert!(moved >= 8, "the song's key and the device's own key differ audibly in most songs ({moved} of 16)");
}

/// A clip with its own scale plays in it; the others in the song's (spec
/// §3.1: a clip follows the song's unless it has its own).
#[test]
fn a_clip_with_its_own_scale_plays_in_it() {
    let (song, clip_key) = (key(9, MINOR), key(1, 12)); // A Minor; C# Whole Tone
    let mut bad = Vec::new();
    let mut own_clips = 0;
    for (name, p) in v13() {
        let mut q = p.clone();
        q.arrangement.scale = Some(song);
        // Every other clip gets its own scale.
        let mut ids = Vec::new();
        for (i, c) in q.arrangement.clips.iter_mut().enumerate() {
            if i % 2 == 0 {
                Arc::make_mut(c).scale = Some(clip_key);
                ids.push(c.id);
            }
        }
        own_clips += ids.len();
        add_scale(&mut q.arrangement, key(4, MAJOR), Mode::Snap, true);
        let r = baked(&p, Mode::Snap, |_, c| if ids.contains(&c.id) { clip_key } else { song });
        bad.extend(differences(&name, &q, &r));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert!(own_clips > 8, "setup: clips with their own scale ({own_clips})");
}

fn doc(a: &Arrangement) -> Doc {
    Doc::of(a, 150.0, a.console_params(Target::FamicomVrc6)).with_song(SongState::default())
}

/// The first pitched track's played pitches (the editor's snapshot path).
fn pitches(a: &Arrangement) -> Vec<u8> {
    let ix = (0..a.lanes.len()).find(|&ix| !scale::drum_rows(&a.lanes[ix]) && a.clips.iter().any(|c| c.lane == ix && !c.notes.is_empty())).unwrap();
    let clips = a.resolved_clips();
    let groups = midi::played(a, &clips, ix, adapter::MIDI_CHAIN).expect("a Scale is on");
    groups.iter().flat_map(|(_, n)| n.iter().map(|x| x.2)).collect()
}

/// Song-scale changes reach the device at once (the song's content key
/// changes, so the app sends the engine a new snapshot, heard at its next
/// frame tick: the next note), and undo and redo walk them back. A clip's
/// own scale is heard the same way.
#[test]
fn song_scale_changes_and_their_undo_are_followed() {
    let (_, p) = v13().into_iter().next().unwrap();
    let mut a = p.arrangement.clone();
    add_scale(&mut a, key(0, MAJOR), Mode::Snap, true);
    let t = Target::FamicomVrc6;
    let mut h = History::new(doc(&a));
    // A Minor, E Major and G Whole Tone: three pitch sets.
    let (am, em, gw) = (key(9, MINOR), key(4, MAJOR), key(7, 12));
    let base = a.clone();
    let want = |k: Key| pitches(&baked_arr(&base, k));
    let mut keys = vec![a.content_key(t)];
    let mut heard = vec![pitches(&a)];
    for k in [am, em, gw] {
        a.scale = Some(k);
        assert!(h.commit(doc(&a)));
        keys.push(a.content_key(t));
        heard.push(pitches(&a));
        assert_eq!(*heard.last().unwrap(), want(k), "on {}", k.name());
    }
    for w in keys.windows(2) {
        assert_ne!(w[0], w[1], "each change is a new content key (a new snapshot)");
    }
    assert_ne!(heard[1], heard[2], "setup: A Minor and E Major differ on this track");
    // Undo walks back: the snapshot and key are each step's again.
    for i in (0..3).rev() {
        h.undo(doc(&a)).unwrap().apply_to(&mut a);
        assert_eq!(a.content_key(t), keys[i], "undo to step {i}");
        assert_eq!(pitches(&a), heard[i], "undo to step {i}");
    }
    assert_eq!(a.scale, None);
    h.redo(doc(&a)).unwrap().apply_to(&mut a);
    assert_eq!((a.scale, pitches(&a)), (Some(am), heard[1].clone()));
    // A clip's own scale wins over the song's for that clip.
    let ix = a.clips.iter().find(|c| !scale::drum_rows(&a.lanes[c.lane]) && !c.notes.is_empty()).map(|c| c.id).unwrap();
    let before = a.content_key(t);
    a.clip_mut(ix).unwrap().scale = Some(gw);
    assert_ne!(a.content_key(t), before);
    assert!(h.commit(doc(&a)));
    let c = a.clip(ix).unwrap().clone();
    let moved = midi::rewrite(&a, c.lane, &midi::written(&a.resolved_clips(), c.lane).notes);
    let w = midi::written(&a.resolved_clips(), c.lane);
    let k = a.clips.iter().position(|x| x.id == ix).unwrap();
    for (o, (n, clip)) in moved.iter().zip(w.notes.iter().zip(&w.clip)) {
        let in_force = if *clip == k { gw } else { am };
        assert_eq!(o.note.pitch, ui::scales::nearest(in_force, n.pitch));
    }
}

/// `a` (with its devices) written already in `k`, devices still on but set
/// to follow `k` — for the expected pitches: the device moves nothing more.
fn baked_arr(a: &Arrangement, k: Key) -> Arrangement {
    let mut b = a.clone();
    b.scale = Some(k);
    let drums: Vec<bool> = b.lanes.iter().map(scale::drum_rows).collect();
    for c in b.clips.iter_mut() {
        if !drums[c.lane] {
            for n in Arc::make_mut(c).notes.iter_mut() {
                n.pitch = ui::scales::nearest(k, n.pitch);
            }
        }
    }
    b
}

/// Without a following Scale, a song-scale change is no audible change: the
/// content key stays (nothing is re-sent).
#[test]
fn without_a_following_scale_the_song_scale_is_not_heard() {
    let (_, p) = v13().into_iter().next().unwrap();
    let t = Target::FamicomVrc6;
    let mut a = p.arrangement.clone();
    let k0 = a.content_key(t);
    a.scale = Some(key(9, MINOR));
    assert_eq!(a.content_key(t), k0, "no device");
    add_scale(&mut a, key(0, MAJOR), Mode::Snap, false);
    let k1 = a.content_key(t);
    a.scale = Some(key(2, DORIAN));
    assert_eq!(a.content_key(t), k1, "a Scale with Follow off");
}

/// A new Scale starts on Follow when the song has a scale, off otherwise;
/// other devices are as made. A saved Scale without the key opens Off, and
/// Follow on saves and opens.
#[test]
fn follow_defaults_and_saving() {
    let (_, mut p) = v13().into_iter().next().unwrap();
    let a = &mut p.arrangement;
    a.scale = None;
    let t = AutoOwner::Track(a.lanes[0].id);
    let off = a.add_device(t, SCALE, None).unwrap();
    a.scale = Some(key(9, MINOR));
    let on = a.add_device(t, SCALE, None).unwrap();
    let chord = a.add_device(t, Kind::Midi(MidiKind::Chord), None).unwrap();
    let chain = a.chain(t).unwrap().clone();
    assert!(!scale::follows(chain.get(off).unwrap()), "no song scale: Follow off");
    assert!(scale::follows(chain.get(on).unwrap()), "a song scale: Follow on (spec §3.7)");
    let c = chain.get(chord).unwrap();
    assert_eq!(*c, ui::devices::Device { id: chord, ..ui::devices::Device::new(chord, c.kind) });
    // Save and open: Follow kept.
    let want = p.arrangement.chain(t).unwrap().get(on).copied();
    let text = file::to_string(&p);
    let back = file::from_str(&text).unwrap().arrangement;
    assert_eq!(back.chain(AutoOwner::Track(back.lanes[0].id)).unwrap().get(on).copied(), want);
    // A file written before MT12 (no "follow" key) opens with Follow off.
    // (The key sorts first among a Scale's parameters, so its line ends in
    // a comma and dropping it leaves valid text.)
    let old: String = text.lines().filter(|l| !l.trim_start().starts_with("\"follow\"")).map(|l| format!("{l}\n")).collect();
    assert!(!old.contains("\"follow\"") && text.contains("\"follow\": true"), "setup: the key is gone:\n{text}");
    let back = file::from_str(&old).unwrap().arrangement;
    for d in back.chain(AutoOwner::Track(back.lanes[0].id)).unwrap().iter().filter(|d| d.kind == SCALE) {
        assert!(!scale::follows(d), "an old Scale opens with Follow off");
    }
}

/// "Version only when used" (BATCHES-PLAN-568 Facts): a Scale with Follow
/// off saves no "follow" key and the song stays format 14 (byte for byte
/// as before MT12: the shots test writes the same text on main and here for
/// a diff); Follow on makes it format 15, so an older build refuses it with
/// its "newer format" message, and it opens as itself.
#[test]
fn follow_off_saves_as_before_and_follow_on_is_format_15() {
    let (_, mut p) = v13().into_iter().next().unwrap();
    p.arrangement.scale = None;
    let t = AutoOwner::Track(p.arrangement.lanes[0].id);
    let id = p.arrangement.add_device(t, SCALE, None).unwrap();
    assert_eq!(file::version_for(&p), file::VERSION_DEVICES);
    let off = file::to_string(&p);
    assert!(!off.contains("\"follow\""), "{off}");
    let back = file::from_str(&off).unwrap();
    assert_eq!(file::to_string(&back), off, "Follow off round-trips byte for byte");
    assert!(p.arrangement.set_device_param(t, id, SCALE.param_index("follow").unwrap(), 1.0));
    assert_eq!(file::version_for(&p), file::VERSION_METER, "Follow on: format 15");
    let on = file::to_string(&p);
    assert!(on.contains("\"follow\": true"), "{on}");
    let back = file::from_str(&on).unwrap();
    assert_eq!(file::version_for(&back), file::VERSION_METER);
    assert_eq!(back.arrangement.chain(t).unwrap().get(id), p.arrangement.chain(t).unwrap().get(id));
    assert_eq!(file::to_string(&back), on, "Follow on round-trips byte for byte");
    // Switched off again: format 14 and the Follow-off bytes.
    assert!(p.arrangement.set_device_param(t, id, SCALE.param_index("follow").unwrap(), 0.0));
    assert_eq!(file::to_string(&p), off);
}

/// A file older than format 15 holding a Scale's "follow" (on or off) is
/// refused as damaged, by the same path as MT1's version 15 fields.
#[test]
fn an_older_file_with_follow_is_refused_like_mt1s_fields() {
    let (_, mut p) = v13().into_iter().next().unwrap();
    p.arrangement.scale = None;
    let t = AutoOwner::Track(p.arrangement.lanes[0].id);
    let id = p.arrangement.add_device(t, SCALE, None).unwrap();
    assert!(p.arrangement.set_device_param(t, id, SCALE.param_index("follow").unwrap(), 1.0));
    let on = file::to_string(&p);
    assert!(on.contains("\"version\": 15"), "setup: format 15");
    // MT1's message for its own fields in an older file, for comparison.
    let mut q = p.clone();
    q.arrangement.lanes[0].devices = Default::default();
    q.arrangement.scale = Some(key(9, MINOR));
    let mt1 = file::from_str(&file::to_string(&q).replace("\"version\": 15", "\"version\": 14")).unwrap_err();
    for value in ["true", "false"] {
        let old = on.replace("\"version\": 15", "\"version\": 14").replace("\"follow\": true", &format!("\"follow\": {value}"));
        assert!(old.contains("\"version\": 14") && old.contains(&format!("\"follow\": {value}")), "setup");
        let e = file::from_str(&old).unwrap_err();
        assert!(e.contains("a Scale's `follow` is a version 15 field"), "{e}");
        // The same path: the same damaged-file wording around it.
        let (head, _) = mt1.split_once('`').unwrap();
        assert!(e.starts_with(head), "{e}\nvs MT1's\n{mt1}");
    }
}
