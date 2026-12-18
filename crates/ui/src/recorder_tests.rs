//! RC5: Arm, Record, F9, takes, one undo step per take, the sustain pedal.
//! Stand-in input only (SF1): MIDI bytes in the test, the Computer MIDI
//! Keyboard by key events in a headless app, and a stand-in port through
//! RC2's bridge into an engine core the test drives. No MIDI device, no
//! audio device, no window.

use std::sync::Arc;
use std::time::{Duration, Instant};

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;

use crate::recorder::{self, input_of, Input, Recorder};
use crate::state::{Arrangement, PPQ};
use crate::AppState;

const Q: f64 = PPQ as f64;

// ───────────────────────────── The take itself ─────────────────────────────

#[test]
fn midi_bytes_become_notes_and_the_pedal_on_any_channel() {
    assert_eq!(input_of(&[0x90, 60, 100]), Some(Input::On { pitch: 60, velocity: 100 }));
    assert_eq!(input_of(&[0x9F, 61, 1]), Some(Input::On { pitch: 61, velocity: 1 }), "any channel");
    assert_eq!(input_of(&[0x90, 60, 0]), Some(Input::Off { pitch: 60 }), "velocity 0 is a note-off");
    assert_eq!(input_of(&[0x83, 60, 64]), Some(Input::Off { pitch: 60 }));
    assert_eq!(input_of(&[0xB0, 64, 127]), Some(Input::Pedal(true)));
    assert_eq!(input_of(&[0xB5, 64, 64]), Some(Input::Pedal(true)), "64 and up is down");
    assert_eq!(input_of(&[0xB0, 64, 63]), Some(Input::Pedal(false)));
    assert_eq!(input_of(&[0xB0, 1, 127]), None, "the mod wheel isn't recorded (spec question 4)");
    assert_eq!(input_of(&[0xE0, 0, 64]), None, "nor pitch bend");
    assert_eq!(input_of(&[0x90, 60]), None, "a cut-off message");
    assert_eq!(input_of(&[]), None);
}

#[test]
fn a_take_keeps_what_was_played_where_it_was_heard() {
    let mut r = Recorder::new(4.0 * Q);
    assert!(r.feed(5.0 * Q, Input::On { pitch: 60, velocity: 100 }));
    assert!(r.feed(5.5 * Q + 0.4, Input::Off { pitch: 60 }));
    // A chord: both notes are kept (every track edits polyphonically).
    r.feed(6.0 * Q, Input::On { pitch: 64, velocity: 127 });
    r.feed(6.0 * Q + 0.6, Input::On { pitch: 67, velocity: 20 });
    r.feed(7.0 * Q, Input::Off { pitch: 64 });
    // A key a moment before the take began goes on its start.
    r.feed(3.9 * Q, Input::On { pitch: 48, velocity: 60 });
    r.feed(4.25 * Q, Input::Off { pitch: 48 });
    // An off with nothing held changes nothing.
    assert!(!r.feed(7.1 * Q, Input::Off { pitch: 72 }));
    r.seen(8.0 * Q);
    // 67 is still held at Stop: it ends there.
    let t = r.finish(8.5 * Q);
    assert_eq!((t.start, t.end, t.wrapped), (4.0 * Q, 8.5 * Q, false));
    let start = 4 * PPQ;
    let notes = recorder::clip_notes(&t, start);
    let got: Vec<(u32, u32, u8, Option<u8>)> = notes.iter().map(|n| (n.start, n.len, n.pitch, n.volume)).collect();
    // The nearest tick for each edge; velocity to volume by MIDI import's rule.
    assert_eq!(
        got,
        vec![
            (0, PPQ / 4, 48, Some(7)),
            (PPQ, PPQ / 2, 60, Some(12)),
            (2 * PPQ, PPQ, 64, Some(15)),
            (2 * PPQ + 1, 5 * PPQ / 2 - 1, 67, Some(2)),
        ]
    );
}

#[test]
fn the_same_key_again_ends_the_first_and_a_note_is_never_shorter_than_a_tick() {
    let mut r = Recorder::new(0.0);
    r.feed(10.0, Input::On { pitch: 60, velocity: 100 });
    r.feed(20.0, Input::On { pitch: 60, velocity: 50 });
    r.feed(20.2, Input::Off { pitch: 60 });
    let n = recorder::clip_notes(&r.finish(100.0), 0);
    assert_eq!(n.iter().map(|n| (n.start, n.len, n.volume)).collect::<Vec<_>>(), vec![(10, 10, Some(12)), (20, 1, Some(6))]);
}

#[test]
fn the_sustain_pedal_holds_notes_until_it_comes_up() {
    let mut r = Recorder::new(0.0);
    r.feed(0.0, Input::On { pitch: 60, velocity: 100 });
    r.feed(Q, Input::Pedal(true));
    r.feed(2.0 * Q, Input::Off { pitch: 60 });
    r.feed(3.0 * Q, Input::On { pitch: 62, velocity: 100 });
    r.feed(4.0 * Q, Input::Off { pitch: 62 });
    // Struck again while sustained: the sustained one ends at the new one.
    r.feed(5.0 * Q, Input::On { pitch: 60, velocity: 100 });
    r.feed(6.0 * Q, Input::Off { pitch: 60 });
    // A note still held when the pedal comes up keeps sounding.
    r.feed(6.5 * Q, Input::On { pitch: 64, velocity: 100 });
    r.feed(7.0 * Q, Input::Pedal(false));
    r.feed(8.0 * Q, Input::Off { pitch: 64 });
    let n = recorder::clip_notes(&r.finish(9.0 * Q), 0);
    let q = PPQ;
    assert_eq!(
        n.iter().map(|n| (n.start, n.len, n.pitch)).collect::<Vec<_>>(),
        vec![(0, 5 * q, 60), (3 * q, 4 * q, 62), (5 * q, 2 * q, 60), (13 * q / 2, 3 * q / 2, 64)]
    );
}

#[test]
fn a_loop_wrap_keeps_the_first_pass() {
    // Loop passes are RC6: a jump back ends what the take records.
    let mut r = Recorder::new(0.0);
    r.feed(Q, Input::On { pitch: 60, velocity: 100 });
    r.seen(4.0 * Q);
    r.seen(4.0 * Q - 10.0);
    assert!(!r.wrapped(), "a small step back is the clocks' jitter");
    r.seen(0.1 * Q);
    assert!(r.wrapped());
    assert!(!r.feed(0.5 * Q, Input::On { pitch: 62, velocity: 100 }));
    let t = r.finish(2.0 * Q);
    assert!(t.wrapped);
    assert_eq!(t.end, 4.0 * Q);
    assert_eq!(recorder::clip_notes(&t, 0).iter().map(|n| (n.start, n.len, n.pitch)).collect::<Vec<_>>(), vec![(PPQ, 3 * PPQ, 60)]);
}

fn two_tracks() -> Arrangement {
    let a = Arrangement::empty();
    assert!(a.lanes.len() >= 2);
    a
}

#[test]
fn a_take_replaces_what_it_covers_on_each_armed_track() {
    let mut a = two_tracks();
    let old = a.add_clip(0, 0, 8 * PPQ);
    a.clip_mut(old).unwrap().notes = vec![crate::notes::Note::new(1, 0, 8 * PPQ, 50)];
    let other = a.add_clip(1, 0, 16 * PPQ);
    let mut r = Recorder::new(2.0 * Q);
    r.feed(3.0 * Q, Input::On { pitch: 60, velocity: 100 });
    let t = r.finish(4.0 * Q);
    let ids = recorder::place(&mut a, &[0, 1], &t);
    assert_eq!(ids.len(), 2);
    for (k, id) in ids.iter().enumerate() {
        let c = a.clip(*id).unwrap();
        assert_eq!((c.lane, c.start_ticks, c.len_ticks), (k, 2 * PPQ, 2 * PPQ));
        assert_eq!(c.notes.iter().map(|n| (n.start, n.len, n.pitch, n.volume)).collect::<Vec<_>>(), vec![(PPQ, PPQ, 60, Some(12))]);
        assert_eq!(c.name, a.new_clip_name(k), "named after its track");
    }
    // Track 0: the old clip's covered part went (left and right parts stay).
    let mut on0: Vec<(u32, u32)> = a.clips.iter().filter(|c| c.lane == 0 && !ids.contains(&c.id)).map(|c| (c.start_ticks, c.end_ticks())).collect();
    on0.sort();
    assert_eq!(on0, vec![(0, 2 * PPQ), (4 * PPQ, 8 * PPQ)]);
    assert!(a.clip(other).is_some_and(|c| c.end_ticks() == 2 * PPQ) || a.clips.iter().any(|c| c.lane == 1 && c.start_ticks == 4 * PPQ));
}

#[test]
fn a_take_with_nothing_played_adds_nothing() {
    let mut a = two_tracks();
    let before = a.clips.len();
    let t = Recorder::new(0.0).finish(4.0 * Q);
    assert!(recorder::place(&mut a, &[0], &t).is_empty());
    assert_eq!(a.clips.len(), before);
}

/// A take of `pitches` one beat each from beat `from` (song beats).
fn take_at(from: f64, pitches: &[u8]) -> recorder::Take {
    let mut r = Recorder::new((from / 4.0).floor() * 4.0 * Q);
    for (k, &p) in pitches.iter().enumerate() {
        let t = (from + k as f64) * Q;
        r.feed(t, Input::On { pitch: p, velocity: 100 });
        r.feed(t + Q * 0.5, Input::Off { pitch: p });
    }
    r.finish((from + pitches.len() as f64) * Q)
}

fn notes_of(a: &Arrangement, id: u32) -> Vec<(u32, u8)> {
    let c = a.clip(id).unwrap();
    c.notes.iter().map(|n| (c.start_ticks + n.start, n.pitch)).collect()
}

/// Phase B step 2 (the owner, 2026-12-15): capture over the clip the
/// playhead is in, while the song runs, adds its notes to that clip and
/// keeps the old ones (Live's Capture overdubs, manual 19.10.2).
#[test]
fn capture_over_a_playing_clip_adds_its_notes_and_keeps_the_old_ones() {
    let mut a = two_tracks();
    let c = a.add_clip(0, 0, 8 * PPQ);
    a.clip_mut(c).unwrap().notes = vec![crate::notes::Note::new(1, 0, PPQ, 50)];
    let before = a.clips.len();
    let t = take_at(2.0, &[60, 62]);
    let (ids, past) = recorder::place_merging(&mut a, &[0], &t, Some(3.0 * Q));
    assert_eq!(past, 0);
    assert_eq!(ids, vec![c], "the clip the playhead is in");
    assert_eq!(a.clips.len(), before, "no new clip");
    assert_eq!(notes_of(&a, c), vec![(0, 50), (2 * PPQ, 60), (3 * PPQ, 62)], "old notes kept, new ones where heard");
    let k = a.clip(c).unwrap();
    assert_eq!((k.start_ticks, k.len_ticks), (0, 8 * PPQ), "the clip held them: same size");
}

#[test]
fn capture_past_the_clips_end_lengthens_it() {
    let mut a = two_tracks();
    let c = a.add_clip(0, 0, 4 * PPQ);
    let t = take_at(2.0, &[60, 62, 64, 65]);
    recorder::place_merging(&mut a, &[0], &t, Some(3.0 * Q));
    let k = a.clip(c).unwrap();
    assert_eq!((k.start_ticks, k.end_ticks()), (0, 6 * PPQ), "lengthened to the take's end (Capture's takes end on a bar line)");
    assert_eq!(notes_of(&a, c).len(), 4);
}

#[test]
fn capture_grows_a_clip_never_into_its_neighbour() {
    let mut a = two_tracks();
    let c = a.add_clip(0, 0, 4 * PPQ);
    let next = a.add_clip(0, 6 * PPQ, 4 * PPQ);
    // The take runs to beat 8, past the next clip's start.
    let t = take_at(2.0, &[60, 62, 64, 65, 67, 69]);
    let (_, past) = recorder::place_merging(&mut a, &[0], &t, Some(3.0 * Q));
    assert_eq!(past, 2, "the notes on beats 6 and 7 fell past the clip's end (kept, not played)");
    assert_eq!(a.clip(c).unwrap().end_ticks(), 6 * PPQ, "up to the next clip");
    let n = a.clip(next).unwrap();
    assert_eq!((n.start_ticks, n.len_ticks), (6 * PPQ, 4 * PPQ), "the next clip is untouched");
}

/// Phase C: a looped clip that grows to the left for a take keeps its loop
/// where it plays in the song, as its notes do.
#[test]
fn capture_growing_a_looped_clip_to_the_left_keeps_its_loop_in_place() {
    use crate::state::ClipLoop;
    let mut a = two_tracks();
    let c = a.add_clip(0, 4 * PPQ, 8 * PPQ);
    {
        let k = a.clip_mut(c).unwrap();
        k.notes = vec![crate::notes::Note::new(1, 0, PPQ, 50)];
        k.looped = Some(ClipLoop { start: 0, end: 4 * PPQ });
    }
    let t = take_at(2.0, &[60, 62, 64]);
    recorder::place_merging(&mut a, &[0], &t, None);
    let k = a.clip(c).unwrap();
    assert_eq!(k.start_ticks, 0, "grown to the take's start");
    assert_eq!(k.looped, Some(ClipLoop { start: 4 * PPQ, end: 8 * PPQ }), "the loop stays at song beats 4..8");
    let heard: Vec<(u32, u8)> = k.played_notes().iter().map(|n| (k.start_ticks + n.start, n.pitch)).collect();
    assert_eq!(heard, vec![(2 * PPQ, 60), (3 * PPQ, 62), (4 * PPQ, 50), (4 * PPQ, 64), (8 * PPQ, 50), (8 * PPQ, 64)], "the old note and the take's last (at the loop's start) repeat from beat 8");
}

#[test]
fn capture_on_empty_space_still_makes_a_new_clip() {
    let mut a = two_tracks();
    let c = a.add_clip(0, 16 * PPQ, 4 * PPQ);
    let t = take_at(2.0, &[60]);
    let (ids, _) = recorder::place_merging(&mut a, &[0, 1], &t, Some(2.0 * Q));
    assert_eq!(ids.len(), 2);
    assert!(!ids.contains(&c), "the clip elsewhere is left alone");
    assert_eq!(a.clip(c).unwrap().notes.len(), 0);
}

// ─────────────── A stand-in port through RC2's bridge (no device) ───────────────

#[test]
fn a_stand_in_port_records_at_the_song_position_the_audio_thread_placed() {
    use crate::midi_in::{self, Config, Ports, StandIn};
    use engine::midi::{channels, Clock};
    let (mut tx, rx) = engine::rtrb::RingBuffer::new(16);
    let (gtx, _grx) = engine::rtrb::RingBuffer::new(4);
    let shared = Arc::new(engine::Shared::default());
    let epoch = Instant::now();
    let mut core = engine::core::Core::new(48_000, rx, gtx, shared.clone(), epoch);
    let (inlet, outlet, mut placed) = channels(epoch, Clock::Measured);
    core.attach_midi(outlet);
    let s = StandIn::new();
    s.plug("Stand-in Keys");
    let cfg = Config { interval: Duration::from_millis(5), tap: Some(midi_in::engine_tap(inlet.clone())), ..Default::default() };
    let _ports = Ports::start(s.source(), cfg);
    let end = Instant::now() + Duration::from_secs(10);
    while s.open_count("Stand-in Keys") != 1 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(s.open_count("Stand-in Keys"), 1);
    assert!(tx.push(engine::Command::Play).is_ok());
    let mut out = vec![0f32; 512 * 2];
    let mut pump = |core: &mut engine::core::Core| {
        for _ in 0..4 {
            core.process(&mut out, 2, 5_000_000);
        }
    };
    pump(&mut core);
    let take_start = shared.heard_at(epoch.elapsed().as_nanos() as u64).map_or(0.0, |h| h.ticks);
    let mut rec = Recorder::new(take_start);
    let mut heard = Vec::new();
    for (stamp, bytes) in [(1_000u64, [0x90, 60, 100]), (2_000, [0xB0, 64, 127]), (3_000, [0x80, 60, 0]), (4_000, [0xB0, 64, 0])] {
        assert_eq!(s.send("Stand-in Keys", stamp, &bytes), 1);
        std::thread::sleep(Duration::from_millis(3));
        pump(&mut core);
        while let Ok(p) = placed.pop() {
            assert!(p.heard.playing, "placed while the song plays");
            let i = input_of(p.event.data()).expect("a note or the pedal");
            heard.push(p.heard.ticks);
            rec.feed(p.heard.ticks, i);
        }
    }
    assert_eq!(heard.len(), 4, "every message was placed");
    assert!(heard.windows(2).all(|w| w[0] <= w[1]), "in the order played: {heard:?}");
    let t = rec.finish(heard[3] + Q);
    // The note starts where the audio thread placed its note-on and lasts
    // to the pedal's release (its note-off came while the pedal was down).
    assert_eq!(t.notes.len(), 1);
    assert_eq!((t.notes[0].start, t.notes[0].end, t.notes[0].pitch, t.notes[0].velocity), (heard[0].max(take_start), heard[3], 60, 100));
}

// ───────────────────────── In the app (key events) ─────────────────────────

const CHILD: &str = "CARTWAVE_TEST_RECORD_CHILD";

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
}

impl App {
    fn open() -> App {
        let mut app = App { cx: BackendContext::new(crate::headless::app()), ev: EventManager::new() };
        app.cx.set_scale_factor(1.0);
        app.cx.set_window_size(Entity::root(), 1400.0, 1000.0);
        app.lay_out();
        app
    }

    fn lay_out(&mut self) {
        for _ in 0..2 {
            self.cx.process_style_updates();
            self.cx.process_visual_updates();
            self.ev.flush_events(self.cx.context(), |_| {});
        }
    }

    fn key(&mut self, down: bool, code: Code, c: char, mods: Modifiers) {
        *self.cx.modifiers() = mods;
        let k = Some(Key::Character(c.to_string()));
        self.cx.emit_window_event(Entity::root(), if down { WindowEvent::KeyDown(code, k) } else { WindowEvent::KeyUp(code, k) });
        self.lay_out();
        *self.cx.modifiers() = Modifiers::empty();
        if !down {
            // A1: a key-up ends the note after `LINGER` and two ticks.
            std::thread::sleep(crate::computer_keys::LINGER);
            for _ in 0..2 {
                self.cx.context().emit(crate::AppEvent::Tick);
                self.lay_out();
            }
        }
    }

    fn send(&mut self, e: crate::AppEvent) {
        self.send_with(e, Modifiers::empty());
    }

    fn send_with(&mut self, e: crate::AppEvent, mods: Modifiers) {
        *self.cx.modifiers() = mods;
        self.cx.context().emit(e);
        self.lay_out();
        *self.cx.modifiers() = Modifiers::empty();
    }

    fn st(&mut self) -> &AppState {
        self.cx.context().data::<AppState>()
    }

    fn at(&mut self, ticks: f64) {
        self.st().s.transport.update(|t| t.playhead_ticks = ticks);
    }

    fn armed(&mut self) -> Vec<usize> {
        self.st().armed_lanes()
    }

    fn playing(&mut self) -> bool {
        self.st().s.transport.with_untracked(|t| t.playing)
    }

    fn recording(&mut self) -> bool {
        self.st().rec.as_ref().is_some_and(|r| r.recording())
    }

    /// The document as Undo and Redo see it, and the song's content hash.
    fn doc(&mut self) -> (crate::history::Doc, u64) {
        let st = self.st();
        let t = st.s.target.get_untracked();
        (st.doc(), st.s.arrangement.with_untracked(|a| a.content_key(t)))
    }

    fn steps(&mut self) -> (usize, usize) {
        self.st().history.steps()
    }
}

fn command() -> Modifiers {
    if crate::shortcuts::MACOS {
        Modifiers::SUPER
    } else {
        Modifiers::CTRL
    }
}

#[test]
fn arm_record_play_stop_and_one_undo_per_take() {
    in_child("recorder_tests::record_in_its_own_process");
}

#[test]
fn record_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    // The playhead moves only where the test puts it: no frame's clock
    // (a slow machine's frame moved it 0.1 s between the last key and Stop).
    crate::HOLD_PLAYHEAD.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut app = App::open();
    let n = app.st().s.arrangement.with_untracked(|a| a.lanes.len());
    assert!(n >= 3, "the starting song has tracks: {n}");
    assert!(app.armed().is_empty() && app.st().rec.is_none(), "nothing armed, Record off at first");

    // Arm (the reference manual §19.2): a click arms that track alone and
    // selects it; Ctrl / Cmd-click arms another too; a plain click on a third
    // disarms the rest; a click on an armed one disarms it.
    app.send(crate::AppEvent::ToggleArm(1));
    assert_eq!(app.armed(), vec![1]);
    assert_eq!(app.st().s.arrangement.with_untracked(|a| a.track_sel.clone()), vec![1], "arming selects the track");
    app.send_with(crate::AppEvent::ToggleArm(2), command());
    assert_eq!(app.armed(), vec![1, 2]);
    app.send(crate::AppEvent::ToggleArm(0));
    assert_eq!(app.armed(), vec![0]);
    app.send(crate::AppEvent::ToggleArm(0));
    assert!(app.armed().is_empty());
    // With several tracks selected, a click on one of their Arm keys arms them all.
    app.st().s.arrangement.update(|a| a.track_sel = vec![0, 2]);
    app.send(crate::AppEvent::ToggleArm(2));
    assert_eq!(app.armed(), vec![0, 2]);
    // Arming isn't an undo step (spec §3.7).
    app.send(crate::AppEvent::Tick);
    let (u0, _) = app.steps();
    app.send(crate::AppEvent::ToggleArm(1));
    app.send(crate::AppEvent::Tick);
    assert_eq!(app.armed(), vec![1]);
    assert_eq!(app.steps().0, u0, "arming adds no undo step");

    // The Computer MIDI Keyboard plays the armed track (RC3 played the selected one).
    app.key(true, Code::KeyM, 'm', Modifiers::empty());
    app.key(false, Code::KeyM, 'm', Modifiers::empty());
    app.st().s.arrangement.update(|a| a.track_sel = vec![0]);
    app.st().s.lane_sel.set(0);
    app.key(true, Code::KeyA, 'a', Modifiers::empty());
    let chan1 = app.st().s.arrangement.with_untracked(|a| a.channel_of(crate::ids::TrackIx(1))).map(|c| c.0 as u8);
    assert_eq!(app.st().keys_note.map(|n| n.0), chan1, "the armed track's channel");
    app.key(false, Code::KeyA, 'a', Modifiers::empty());

    // Record (stopped, "Pressing Record starts playback" on): it plays and records.
    app.at(0.0);
    let (before, before_key) = app.doc();
    let clips_before = app.st().s.arrangement.with_untracked(|a| a.clips.len());
    let (u_before, _) = app.steps();
    app.send(crate::AppEvent::Record(false));
    assert!(app.playing() && app.recording(), "Record started playback and the take");
    assert!(app.st().s.recording.with_untracked(|r| r.on && r.take.is_some()), "the Record key is lit and the take shows");
    // A S D F as the song plays (positions set by the test, as the clock would).
    for (k, (code, c)) in [(Code::KeyA, 'a'), (Code::KeyS, 's'), (Code::KeyD, 'd'), (Code::KeyF, 'f')].into_iter().enumerate() {
        app.at((k as f64 + 1.0) * Q);
        app.key(true, code, c, Modifiers::empty());
        app.at((k as f64 + 1.5) * Q);
        app.key(false, code, c, Modifiers::empty());
    }
    app.at(5.0 * Q);
    // F held across Stop ends there.
    app.key(true, Code::KeyG, 'g', Modifiers::empty());
    app.at(6.0 * Q);
    app.send(crate::AppEvent::Tick);
    assert_eq!(app.st().s.transport.with_untracked(|t| t.playhead_ticks), 6.0 * Q, "the playhead stays where the test put it");
    let shown = app.st().s.recording.get_untracked();
    assert_eq!(shown.take.as_ref().map(|t| t.notes.len()), Some(5), "the take shows its notes as they are played");
    app.send(crate::AppEvent::Stop);
    app.key(false, Code::KeyG, 'g', Modifiers::empty());
    assert!(!app.playing() && app.st().rec.is_none(), "Stop ends the take and turns Record off");
    let st = app.st().record_state();
    assert_eq!(st.last_clips.len(), 1);
    let [_, lane, start, len] = st.last_clips[0];
    assert_eq!((lane, start, len), (1, 0, 6 * PPQ), "one clip on the armed track, from Record to Stop");
    let q = PPQ;
    assert_eq!(
        st.last_notes,
        vec![[q, q / 2, 60, 12], [2 * q, q / 2, 62, 12], [3 * q, q / 2, 64, 12], [4 * q, q / 2, 65, 12], [5 * q, q, 67, 12]],
        "A S D F G at velocity 100 (volume 12)"
    );
    assert_eq!(app.st().s.arrangement.with_untracked(|a| a.clips.len()), clips_before + 1);
    app.send(crate::AppEvent::Tick);
    assert_eq!(app.steps().0, u_before + 1, "one undo step for the take");
    let (after, after_key) = app.doc();
    assert!(!after.same_as(&before) && after_key != before_key);

    // Undo removes the take; Redo brings it back exactly.
    app.send(crate::AppEvent::Run(crate::shortcuts::Action::Undo));
    let (d, k) = app.doc();
    assert!(d.same_as(&before) && k == before_key, "Undo: the document before the take");
    assert!(app.st().record_state().last_clips.is_empty());
    app.send(crate::AppEvent::Run(crate::shortcuts::Action::Redo));
    let (d, k) = app.doc();
    assert!(d.same_as(&after) && k == after_key, "Redo: the document with the take");

    // Two armed tracks: one take, one clip on each, still one undo step.
    app.send_with(crate::AppEvent::ToggleArm(2), command());
    assert_eq!(app.armed(), vec![1, 2]);
    app.send(crate::AppEvent::Tick);
    let (u, _) = app.steps();
    app.at(8.0 * Q);
    // F9 is Record (the reference's key).
    app.key(true, Code::F9, '\u{0}', Modifiers::empty());
    app.key(false, Code::F9, '\u{0}', Modifiers::empty());
    assert!(app.recording(), "F9 records");
    app.at(9.0 * Q);
    app.key(true, Code::KeyJ, 'j', Modifiers::empty());
    app.at(10.0 * Q);
    app.key(false, Code::KeyJ, 'j', Modifiers::empty());
    // Record again while recording: the take ends, the song plays on (§19.3.1).
    app.send(crate::AppEvent::Record(false));
    assert!(app.playing() && app.st().rec.is_none(), "Record off; the song plays on");
    app.send(crate::AppEvent::Tick);
    let st = app.st().record_state();
    assert_eq!(st.last_clips.iter().map(|c| (c[1], c[2], c[3])).collect::<Vec<_>>(), vec![(1, 8 * q, 2 * q), (2, 8 * q, 2 * q)]);
    assert_eq!(st.last_notes, vec![[q, q, 71, 12]]);
    assert_eq!(app.steps().0, u + 1, "one undo step for both tracks");
    app.send(crate::AppEvent::Stop);

    // Shift+F9 while stopped: Record waits; Play starts the take.
    app.at(12.0 * Q);
    app.key(true, Code::F9, '\u{0}', Modifiers::SHIFT);
    app.key(false, Code::F9, '\u{0}', Modifiers::SHIFT);
    assert!(app.st().rec.is_some() && !app.recording() && !app.playing(), "waiting for Play");
    app.send(crate::AppEvent::TogglePlay);
    app.send(crate::AppEvent::Tick);
    assert!(app.recording(), "Play started the take");
    // Nothing played: no take, no undo step.
    app.send(crate::AppEvent::Tick);
    let (u, _) = app.steps();
    app.send(crate::AppEvent::TogglePlay);
    app.send(crate::AppEvent::Tick);
    assert!(app.st().rec.is_none());
    assert_eq!(app.steps().0, u, "an empty take adds no undo step");
    assert!(app.st().s.status.get_untracked().starts_with("Nothing was played"));

    // Record with nothing armed arms the selected track first (ours).
    app.send(crate::AppEvent::ToggleArm(1));
    assert_eq!(app.armed(), vec![2], "a click on an armed track disarms it alone");
    app.send(crate::AppEvent::ToggleArm(2));
    assert!(app.armed().is_empty());
    app.st().s.arrangement.update(|a| a.track_sel = vec![2]);
    app.send(crate::AppEvent::Record(false));
    assert_eq!(app.armed(), vec![2]);
    assert!(app.recording());
    app.send(crate::AppEvent::Stop);
}
