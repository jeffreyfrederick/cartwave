//! CM1: Capture MIDI at the song's tempo (the reference manual §19.10).
//! Stand-in input only (SF1): inputs in the test, and the Computer MIDI
//! Keyboard by key events in a headless app. No MIDI device, no audio
//! device, no window.

use std::sync::atomic::Ordering::Relaxed;

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;

use crate::capture::{self, gap_secs, take_of, Memory, Now, Played, CAP};
use crate::recorder::Input;
use crate::state::{Arrangement, PPQ};
use crate::AppState;

const Q: f64 = PPQ as f64;

fn on(secs: f64, song: Option<f64>, pitch: u8) -> Played {
    Played { secs, song, input: Input::On { pitch, velocity: 100 } }
}

fn off(secs: f64, song: Option<f64>, pitch: u8) -> Played {
    Played { secs, song, input: Input::Off { pitch } }
}

fn mem(v: &[Played]) -> Memory {
    let mut m = Memory::default();
    for p in v {
        m.push(*p);
    }
    m
}

// ───────────────────────────── The memory ─────────────────────────────

#[test]
fn the_memory_is_bounded_and_keeps_the_newest() {
    let mut m = Memory::default();
    for i in 0..CAP + 10 {
        m.push(on(i as f64, None, (i % 128) as u8));
    }
    assert_eq!(m.len(), CAP, "never more than CAP messages");
    let p = m.phrase(f64::INFINITY);
    assert_eq!(p.first().map(|p| p.secs), Some(10.0), "the oldest went first");
    assert_eq!(p.last().map(|p| p.secs), Some((CAP + 9) as f64));
}

#[test]
fn nothing_to_capture_without_a_note() {
    assert!(!Memory::default().ready());
    let m = mem(&[off(1.0, None, 60), Played { secs: 1.0, song: None, input: Input::Pedal(true) }]);
    assert!(!m.ready(), "note-offs and the pedal alone are nothing to capture");
    assert!(m.phrase(10.0).is_empty());
}

#[test]
fn a_silence_a_jump_back_or_play_starting_ends_a_phrase() {
    // Two phrases 10 s apart (a gap of 4 s): the last is taken.
    let m = mem(&[on(0.0, None, 60), off(0.5, None, 60), on(10.0, None, 62), off(10.5, None, 62)]);
    let p = m.phrase(4.0);
    assert_eq!(p, vec![on(10.0, None, 62), off(10.5, None, 62)]);
    // A note held through the silence keeps the phrase whole.
    let m = mem(&[on(0.0, None, 60), off(9.0, None, 60), on(10.0, None, 62), off(10.5, None, 62)]);
    assert_eq!(m.phrase(4.0).len(), 4, "held through the gap: one phrase");
    // The song started between them: stopped and playing are two phrases.
    let m = mem(&[on(0.0, None, 60), off(0.5, None, 60), on(1.0, Some(4.0 * Q), 62), off(1.5, Some(5.0 * Q), 62)]);
    assert_eq!(m.phrase(4.0).len(), 2);
    // A loop wrap (the song jumped back a beat or more): the last pass.
    let m = mem(&[on(0.0, Some(14.0 * Q), 60), off(0.5, Some(15.0 * Q), 60), on(1.0, Some(0.0), 62), off(1.5, Some(Q), 62)]);
    assert_eq!(m.phrase(4.0), vec![on(1.0, Some(0.0), 62), off(1.5, Some(Q), 62)]);
    // A last phrase of note-offs only: the one before it, which has notes.
    let m = mem(&[on(0.0, None, 60), off(0.5, None, 60), off(20.0, None, 61)]);
    assert_eq!(m.phrase(4.0).len(), 2);
}

#[test]
fn the_gap_is_four_bars_at_the_songs_tempo() {
    let a = Arrangement::empty();
    // 4/4 at 120 BPM: a bar is 2 s.
    assert!((gap_secs(&a, 120.0, 0.0) - 8.0).abs() < 1e-9);
    assert!((gap_secs(&a, 60.0, 0.0) - 16.0).abs() < 1e-9);
}

// ───────────────────────────── The clip ─────────────────────────────

fn now(secs: f64, song: Option<f64>, playhead: f64) -> Now {
    Now { secs, song, playhead, bpm: 120.0 }
}

#[test]
fn stopped_the_first_note_goes_on_the_playheads_bar_and_the_rest_at_the_tempo() {
    let a = Arrangement::empty();
    let bar = a.meter.bar_at(0).len as f64;
    // The playhead inside bar 3: the clip starts on bar 3's line.
    let playhead = 2.0 * bar + 1.5 * Q;
    // At 120 BPM a beat is 0.5 s: notes on beats 1, 2 and 3½, played 30 s in.
    let p = [on(30.0, None, 60), off(30.25, None, 60), on(30.5, None, 62), off(30.75, None, 62), on(31.25, None, 64), off(31.5, None, 64)];
    let t = take_of(&a, &p, now(40.0, None, playhead)).unwrap();
    assert_eq!(t.start, 2.0 * bar);
    assert_eq!(t.end, 3.0 * bar, "whole bars: one");
    let got: Vec<_> = t.notes.iter().map(|n| (n.start - t.start, n.end - t.start, n.pitch)).collect();
    let near = |x: f64, y: f64| (x - y).abs() < 1e-6;
    let want = [(0.0, 0.5 * Q, 60), (Q, 1.5 * Q, 62), (2.5 * Q, 3.0 * Q, 64)];
    assert!(got.len() == 3 && got.iter().zip(want).all(|(g, w)| near(g.0, w.0) && near(g.1, w.1) && g.2 == w.2), "{got:?}");
    // Past a bar line: two bars.
    let p = [on(0.0, None, 60), off(2.5, None, 60)];
    let t = take_of(&a, &p, now(5.0, None, 0.0)).unwrap();
    assert_eq!((t.start, t.end), (0.0, 2.0 * bar));
}

#[test]
fn stopped_a_note_still_held_ends_now() {
    let a = Arrangement::empty();
    let p = [on(1.0, None, 60)];
    let t = take_of(&a, &p, now(2.0, None, 0.0)).unwrap();
    assert_eq!(t.notes.len(), 1);
    assert!((t.notes[0].end - 2.0 * Q).abs() < 1e-6, "held 1 s at 120 BPM: two beats ({:?})", t.notes[0]);
}

#[test]
fn playing_the_notes_stay_where_they_were_heard_in_whole_bars() {
    let a = Arrangement::empty();
    let bar = a.meter.bar_at(0).len as f64;
    let (s, e) = (bar + 1.25 * Q, bar + 2.0 * Q);
    let (s2, e2) = (2.0 * bar + 0.5 * Q, 2.0 * bar + Q);
    let p = [on(0.0, Some(s), 60), off(0.4, Some(e), 60), on(1.0, Some(s2), 67), off(1.2, Some(e2), 67)];
    let t = take_of(&a, &p, now(3.0, Some(3.0 * bar), 3.0 * bar)).unwrap();
    assert_eq!((t.start, t.end), (bar, 3.0 * bar), "bars 2 and 3");
    let got: Vec<_> = t.notes.iter().map(|n| (n.start, n.end, n.pitch)).collect();
    assert_eq!(got, vec![(s, e, 60), (s2, e2, 67)]);
}

#[test]
fn no_note_no_take() {
    let a = Arrangement::empty();
    assert!(take_of(&a, &[], now(0.0, None, 0.0)).is_none());
    assert!(take_of(&a, &[off(0.0, None, 60)], now(0.0, None, 0.0)).is_none());
}

#[test]
fn the_capture_key_is_after_re_enable_and_as_wide_as_the_automation_keys() {
    use crate::views::topbar::TopKey;
    assert_eq!(TopKey::Capture.id(), "key-capture");
    assert_eq!(TopKey::Capture.size(), TopKey::AutoArm.size());
    assert_eq!(TopKey::Capture.height() + 8.0 + TopKey::LockEnvelopes.height(), crate::theme::tokens::KEY_TAP, "the column is TAP's stack's height");
    assert_eq!(capture::KEY_HELP, "Capture: keep what you just played.");
    // One line in the narrowest window's status bar, as every hover line.
    let room = crate::views::statusbar::help_room(crate::MIN_WINDOW_SIZE.0 as f32);
    let f = crate::views::gfx::font(crate::views::gfx::Face::Medium, crate::views::statusbar::TEXT_PX);
    for t in [capture::KEY_HELP.to_string(), capture::done_text(12, &["Pulse 1".into(), "Pulse 2".into()]), crate::not_recording::text()] {
        let w = crate::views::gfx::text_width(&f, &t);
        assert!(w <= room, "{w:.0} > {room:.0}: {t}");
    }
    assert!(crate::not_recording::text().contains("Capture"), "the message points at Capture");
}

// ───────────────────────── In the app (key events) ─────────────────────────

const CHILD: &str = "CARTWAVE_TEST_CAPTURE_CHILD";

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

    fn key(&mut self, down: bool, code: Code, c: char) {
        let k = Some(Key::Character(c.to_string()));
        self.cx.emit_window_event(Entity::root(), if down { WindowEvent::KeyDown(code, k) } else { WindowEvent::KeyUp(code, k) });
        self.lay_out();
        if !down {
            // A1: a key-up ends the note after `LINGER` and two ticks.
            std::thread::sleep(crate::computer_keys::LINGER);
            for _ in 0..2 {
                self.cx.context().emit(crate::AppEvent::Tick);
                self.lay_out();
            }
        }
    }

    /// A key held from `t0` to `t1` (seconds on the memory's clock).
    fn play(&mut self, code: Code, c: char, t0: f64, t1: f64) {
        clock(t0);
        self.key(true, code, c);
        clock(t1);
        self.key(false, code, c);
    }

    fn send(&mut self, e: crate::AppEvent) {
        self.cx.context().emit(e);
        self.lay_out();
    }

    fn st(&mut self) -> &AppState {
        self.cx.context().data::<AppState>()
    }

    fn ready(&mut self) -> bool {
        self.send(crate::AppEvent::Tick);
        self.st().s.capture.get_untracked()
    }

    fn clips(&mut self) -> usize {
        self.st().s.arrangement.with_untracked(|a| a.clips.len())
    }
}

fn clock(secs: f64) {
    capture::TEST_CLOCK_NS.store((secs * 1e9) as u64, Relaxed);
}

#[test]
fn capture_stopped_and_playing_one_undo_each() {
    in_child("capture_tests::capture_in_its_own_process");
}

#[test]
fn capture_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    crate::HOLD_PLAYHEAD.store(true, Relaxed);
    clock(1.0);
    let mut app = App::open();
    app.st().s.transport.update(|t| t.bpm = 120.0);
    let bar = app.st().s.arrangement.with_untracked(|a| a.meter.bar_at(0).len);
    // The Computer MIDI Keyboard on (M).
    app.key(true, Code::KeyM, 'm');
    app.key(false, Code::KeyM, 'm');
    assert!(app.st().keys.on());

    // Nothing armed: nothing is remembered, the key is grey.
    app.play(Code::KeyA, 'a', 2.0, 2.2);
    assert!(!app.ready() && app.st().capture.is_empty(), "nothing armed: nothing remembered");

    // Armed, stopped, Record off: A S D on beats 1, 2, 3 at 120 BPM.
    app.send(crate::AppEvent::ToggleArm(1));
    assert_eq!(app.st().armed_lanes(), vec![1]);
    app.st().s.transport.update(|t| t.playhead_ticks = bar as f64 + 2.0 * Q);
    for (k, (code, c)) in [(Code::KeyA, 'a'), (Code::KeyS, 's'), (Code::KeyD, 'd')].into_iter().enumerate() {
        let t = 10.0 + k as f64 * 0.5;
        app.play(code, c, t, t + 0.25);
    }
    assert!(app.ready(), "something to capture: the key is lit");
    let (clips, (u0, _)) = (app.clips(), app.st().history.steps());
    clock(12.0);
    app.send(crate::AppEvent::Capture);
    app.send(crate::AppEvent::Tick);
    assert_eq!(app.clips(), clips + 1, "one clip");
    assert_eq!(app.st().history.steps().0, u0 + 1, "one undo step");
    let st = app.st().record_state();
    assert_eq!(st.last_clips.len(), 1);
    let [_, lane, start, len] = st.last_clips[0];
    assert_eq!((lane, start, len), (1, bar, bar), "on the armed track, from the playhead's bar line, one bar");
    let q = PPQ;
    assert_eq!(st.last_notes, vec![[0, q / 2, 60, 12], [q, q / 2, 62, 12], [2 * q, q / 2, 64, 12]], "A S D on the beats");
    assert!(!app.ready(), "captured: nothing left to capture");
    let status = app.st().s.status.get_untracked();
    assert!(status.starts_with("Captured 3 notes into"), "{status}");

    // Undo removes the clip.
    app.send(crate::AppEvent::Run(crate::shortcuts::Action::Undo));
    assert_eq!(app.clips(), clips, "Undo removes the captured clip");
    assert!(app.st().record_state().last_clips.is_empty());

    // Playing: the notes stay where they were heard.
    app.st().s.transport.update(|t| {
        t.playing = true;
        t.playhead_ticks = 2.0 * bar as f64 + Q;
    });
    app.play(Code::KeyF, 'f', 20.0, 20.1);
    app.st().s.transport.update(|t| t.playhead_ticks = 2.0 * bar as f64 + 2.0 * Q);
    clock(20.5);
    app.send(crate::AppEvent::Capture);
    let st = app.st().record_state();
    let [_, lane, start, len] = st.last_clips[0];
    assert_eq!((lane, start, len), (1, 2 * bar, bar), "bar 3, where it was played");
    assert_eq!(st.last_notes, vec![[q, 1, 65, 12]], "F where it was heard (the playhead held still: one tick long)");

    // Record on forgets: a take keeps what is played from then.
    app.play(Code::KeyG, 'g', 21.0, 21.1);
    assert!(app.ready());
    app.send(crate::AppEvent::Record(false));
    assert!(!app.ready() && app.st().capture.is_empty(), "Record on: nothing to capture");
    app.send(crate::AppEvent::Stop);
    // The not-recording message points at Capture.
    assert!(crate::not_recording::text().contains("Capture"));
}

/// A2: ready is lit lime (a switched-on key, with its glow); nothing to
/// capture is clearly off, darker than a dim icon.
#[test]
fn the_capture_key_is_lime_when_ready_and_dark_grey_when_off() {
    use crate::theme::tokens::{ACCENT, CAPTURE_OFF, ICON_DIM};
    use crate::views::capture_key::lit;
    assert_eq!(lit(true), Some(ACCENT));
    assert_eq!(lit(false), None);
    assert_eq!(CAPTURE_OFF, crate::theme::tokens::Rgba::hex(0x575757));
    let lum = |c: crate::theme::tokens::Rgba| c.r + c.g + c.b;
    assert!(lum(CAPTURE_OFF) < lum(ICON_DIM), "off is darker than a dim icon");
}

#[test]
fn after_a_stopped_capture_an_empty_song_plays_and_a_full_one_selects() {
    in_child("capture_tests::after_capture_in_its_own_process");
}

/// Phase B step 1 (the owner, 2026-12-15): stopped, in an empty song the
/// capture plays from its clip's start (Live 19.10.1); in a song with clips
/// the new clip is selected and nothing plays; while playing, playback goes
/// on and the playhead keeps moving.
#[test]
fn after_capture_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    crate::HOLD_PLAYHEAD.store(true, Relaxed);
    clock(1.0);
    let mut app = App::open();
    app.st().s.transport.update(|t| t.bpm = 120.0);
    let bar = app.st().s.arrangement.with_untracked(|a| a.meter.bar_at(0).len) as f64;
    app.key(true, Code::KeyM, 'm');
    app.key(false, Code::KeyM, 'm');
    app.send(crate::AppEvent::ToggleArm(1));
    let playing = |app: &mut App| app.st().s.transport.with_untracked(|t| (t.playing, t.playhead_ticks));

    // A song with clips, stopped: the new clip is selected, nothing plays.
    assert!(app.clips() > 0, "setup: the demo song has clips");
    app.st().s.transport.update(|t| t.playhead_ticks = 5.0 * bar);
    app.play(Code::KeyA, 'a', 10.0, 10.25);
    clock(11.0);
    app.send(crate::AppEvent::Capture);
    let id = app.st().record_state().last_clips[0][0];
    assert_eq!(playing(&mut app), (false, 5.0 * bar), "a song with clips doesn't start playing");
    assert_eq!(app.st().s.arrangement.with_untracked(|a| a.selection.clone()), vec![id], "the new clip is selected");

    // An empty song, stopped: it plays from the clip's start.
    app.st().s.arrangement.update(|a| a.clips.clear());
    app.st().s.transport.update(|t| t.playhead_ticks = 3.0 * bar + 120.0);
    app.play(Code::KeyS, 's', 20.0, 20.25);
    clock(21.0);
    app.send(crate::AppEvent::Capture);
    let [id, _, start, _] = app.st().record_state().last_clips[0];
    assert_eq!(start as f64, 3.0 * bar, "setup: the clip on the playhead's bar line");
    assert_eq!(playing(&mut app), (true, 3.0 * bar), "an empty song plays from the clip's start");
    assert_eq!(app.st().s.arrangement.with_untracked(|a| a.selection.clone()), vec![id]);

    // Playing: playback goes on.
    app.st().s.arrangement.update(|a| a.selection.clear());
    app.st().s.transport.update(|t| t.playhead_ticks = 8.0 * bar);
    app.play(Code::KeyD, 'd', 30.0, 30.1);
    clock(30.5);
    app.send(crate::AppEvent::Capture);
    assert!(playing(&mut app).0, "playing: playback goes on");
    assert!(app.st().s.arrangement.with_untracked(|a| a.selection.is_empty()), "playing: the selection is left alone");
}

#[test]
fn capture_over_a_playing_clip_is_one_undo_step() {
    in_child("capture_tests::overdub_in_its_own_process");
}

/// Phase B step 2 in the app: playing over a clip on the armed track, the
/// capture goes into that clip (no new clip), the old notes stay, and one
/// Undo takes the new notes out again.
#[test]
fn overdub_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    crate::HOLD_PLAYHEAD.store(true, Relaxed);
    clock(1.0);
    let mut app = App::open();
    app.st().s.transport.update(|t| t.bpm = 120.0);
    let bar = app.st().s.arrangement.with_untracked(|a| a.meter.bar_at(0).len);
    app.key(true, Code::KeyM, 'm');
    app.key(false, Code::KeyM, 'm');
    app.send(crate::AppEvent::ToggleArm(1));
    // A clip on track 2, bars 10-12, with one note.
    let mut id = 0;
    app.st().s.arrangement.update(|a| {
        id = a.add_clip(1, 9 * bar, 2 * bar);
        a.clip_mut(id).unwrap().notes = vec![crate::notes::Note::new(1, 0, PPQ, 50)];
    });
    app.send(crate::AppEvent::Commit);
    let (clips, (u0, _)) = (app.clips(), app.st().history.steps());
    app.st().s.transport.update(|t| {
        t.playing = true;
        t.playhead_ticks = 9.0 * bar as f64 + Q;
    });
    app.play(Code::KeyA, 'a', 40.0, 40.1);
    app.st().s.transport.update(|t| t.playhead_ticks = 9.0 * bar as f64 + 2.0 * Q);
    clock(40.5);
    app.send(crate::AppEvent::Capture);
    assert_eq!(app.clips(), clips, "no new clip: into the playing clip");
    let pitches = |app: &mut App| app.st().s.arrangement.with_untracked(|a| a.clip(id).unwrap().notes.iter().map(|n| n.pitch).collect::<Vec<_>>());
    assert_eq!(pitches(&mut app), vec![50, 60], "the old note and the new one");
    assert_eq!(app.st().history.steps().0, u0 + 1, "one undo step");
    app.send(crate::AppEvent::Run(crate::shortcuts::Action::Undo));
    assert_eq!(pitches(&mut app), vec![50], "Undo takes the new note out");
}

#[test]
fn stopped_capture_over_a_clip_merges() {
    in_child("capture_tests::stopped_merge_in_its_own_process");
}

/// Phase B step 3 (the owner, 2026-12-15): stopped over a clip, the capture
/// goes into it as when playing: no new clip, the old notes stay, a phrase
/// past the clip's end lengthens it, one undo step; never a wiped clip.
#[test]
fn stopped_merge_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    crate::HOLD_PLAYHEAD.store(true, Relaxed);
    clock(1.0);
    let mut app = App::open();
    app.st().s.transport.update(|t| t.bpm = 120.0);
    let bar = app.st().s.arrangement.with_untracked(|a| a.meter.bar_at(0).len);
    app.key(true, Code::KeyM, 'm');
    app.key(false, Code::KeyM, 'm');
    app.send(crate::AppEvent::ToggleArm(1));
    // A one-bar clip on track 2 at bar 12, with one note.
    let mut id = 0;
    app.st().s.arrangement.update(|a| {
        id = a.add_clip(1, 11 * bar, bar);
        a.clip_mut(id).unwrap().notes = vec![crate::notes::Note::new(1, 0, PPQ, 50)];
    });
    app.send(crate::AppEvent::Commit);
    let (clips, (u0, _)) = (app.clips(), app.st().history.steps());
    // Stopped on bar 12: five notes half a second apart (beats at 120 BPM)
    // run past the clip's one bar.
    app.st().s.transport.update(|t| t.playhead_ticks = 11.0 * bar as f64);
    for (k, (code, c)) in [(Code::KeyA, 'a'), (Code::KeyS, 's'), (Code::KeyD, 'd'), (Code::KeyF, 'f'), (Code::KeyG, 'g')].into_iter().enumerate() {
        let t = 50.0 + k as f64 * 0.5;
        app.play(code, c, t, t + 0.25);
    }
    clock(53.0);
    app.send(crate::AppEvent::Capture);
    assert_eq!(app.clips(), clips, "no new clip: into the clip there");
    let (pitches, len) = app.st().s.arrangement.with_untracked(|a| {
        let c = a.clip(id).unwrap();
        (c.notes.iter().map(|n| n.pitch).collect::<Vec<_>>(), c.len_ticks)
    });
    assert_eq!(pitches.first(), Some(&50), "the old note stays");
    assert_eq!(pitches.len(), 6, "and the five new ones: {pitches:?}");
    assert_eq!(len, 2 * bar, "the phrase ran past its end: lengthened to the next bar line");
    assert_eq!(app.st().history.steps().0, u0 + 1, "one undo step");
    assert!(!app.st().s.transport.with_untracked(|t| t.playing), "a song with clips doesn't start playing");
    app.send(crate::AppEvent::Run(crate::shortcuts::Action::Undo));
    let back = app.st().s.arrangement.with_untracked(|a| a.clip(id).map(|c| (c.notes.len(), c.len_ticks)));
    assert_eq!(back, Some((1, bar)), "Undo puts the clip back as it was");
}

/// The note for captured notes that fell past the end of their clip (the
/// owner's words), one line in the narrowest window as every status line.
#[test]
fn the_status_line_says_when_captured_notes_fell_past_the_end_of_the_clip() {
    let names = ["Pulse 1".to_string(), "Pulse 2".to_string()];
    let t = capture::past_text(12, &names, 3);
    assert!(t.ends_with("3 notes fell past the end of the clip."), "{t}");
    assert!(capture::past_text(2, &names[..1], 1).ends_with("1 note fell past the end of the clip."));
    let room = crate::views::statusbar::help_room(crate::MIN_WINDOW_SIZE.0 as f32);
    let f = crate::views::gfx::font(crate::views::gfx::Face::Medium, crate::views::statusbar::TEXT_PX);
    let w = crate::views::gfx::text_width(&f, &t);
    assert!(w <= room, "{w:.0} > {room:.0}: {t}");
}

#[test]
fn a_capture_held_short_by_the_next_clip_says_so() {
    in_child("capture_tests::past_end_in_its_own_process");
}

/// In the app: stopped over a one-bar clip with the next clip right after
/// it, six beats of notes: four fill the clip, two fall past its end (kept,
/// not played), and the status line says so.
#[test]
fn past_end_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    crate::HOLD_PLAYHEAD.store(true, Relaxed);
    clock(1.0);
    let mut app = App::open();
    app.st().s.transport.update(|t| t.bpm = 120.0);
    let bar = app.st().s.arrangement.with_untracked(|a| a.meter.bar_at(0).len);
    app.key(true, Code::KeyM, 'm');
    app.key(false, Code::KeyM, 'm');
    app.send(crate::AppEvent::ToggleArm(1));
    app.st().s.arrangement.update(|a| {
        a.clips.retain(|c| c.lane != 1);
        a.add_clip(1, 11 * bar, bar);
        a.add_clip(1, 12 * bar, bar);
    });
    app.send(crate::AppEvent::Commit);
    app.st().s.transport.update(|t| t.playhead_ticks = 11.0 * bar as f64);
    for (k, (code, c)) in [(Code::KeyA, 'a'), (Code::KeyS, 's'), (Code::KeyD, 'd'), (Code::KeyF, 'f'), (Code::KeyG, 'g'), (Code::KeyH, 'h')].into_iter().enumerate() {
        let t = 60.0 + k as f64 * 0.5;
        app.play(code, c, t, t + 0.25);
    }
    clock(64.0);
    app.send(crate::AppEvent::Capture);
    let status = app.st().s.status.get_untracked();
    assert!(status.ends_with("2 notes fell past the end of the clip."), "{status}");
}
