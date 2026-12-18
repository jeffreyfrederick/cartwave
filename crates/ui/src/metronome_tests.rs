//! RC8: the metronome and the count-in, the UI's side: the menu's choices,
//! the settings, the count-in's display, Record's count-in (the take starts
//! on its first bar; what is played meanwhile is not recorded; Stop ends
//! it) and the exports, the same with the metronome on or off. Key events in
//! a headless app (no engine: `CARTWAVE_AUDIO` is off in tests), so the
//! count-in runs on the UI's own clock. The click itself (its frames, the
//! count-in on the audio thread) is tested in `engine::metronome`.

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;

use crate::metronome::{count_in_text, rhythm_fits, setup, MetroCmd, MetroSettings};
use crate::state::meter::Change;
use crate::state::{MenuAction, MeterMap, Sig};
use crate::AppState;

fn sig(n: u8, d: u8) -> Sig {
    Sig::new(n, d).unwrap()
}

#[test]
fn the_count_in_counts_up_from_minus_its_bars() {
    let s = sig(4, 4);
    let total = 2.0 * 3840.0;
    assert_eq!(count_in_text(total, total, s), "-2.1.1", "the manual's example: 2 bars start at -2.1.1");
    assert_eq!(count_in_text(total - 960.0, total, s), "-2.2.1");
    assert_eq!(count_in_text(total - 960.0 - 250.0, total, s), "-2.2.2");
    assert_eq!(count_in_text(3840.0, total, s), "-1.1.1");
    assert_eq!(count_in_text(1.0, total, s), "-1.4.4");
    // 6/8: six eighth-note beats in a bar.
    assert_eq!(count_in_text(2880.0 - 480.0, 2880.0, sig(6, 8)), "-1.2.1");
}

#[test]
fn the_engine_gets_the_meter_map_and_the_choices() {
    let map = MeterMap::new(sig(3, 4), vec![Change { tick: 2880 * 4, sig: sig(7, 8) }]);
    let m = MetroSettings { on: true, count_in: 2, rhythm: 8, sound: "wood".into() };
    let s = setup(&m, &map);
    let e = |n, d| engine::metronome::Sig { num: n, den: d };
    assert_eq!(s.meter, vec![(0, e(3, 4)), (2880 * 4, e(7, 8))]);
    assert_eq!((s.on, s.rhythm, s.sound), (true, 8, engine::metronome::Sound::Wood));
    // A hand-edited file's odd values: Auto, the first sound, no count-in.
    let odd = MetroSettings { on: false, count_in: 3, rhythm: 5, sound: "cowbell".into() };
    assert_eq!((setup(&odd, &map).rhythm, odd.sound(), odd.count_in_bars()), (0, engine::metronome::Sound::Beep, 0));
    // §19.4.1: a note value longer than the bar is greyed.
    assert!(rhythm_fits(2, sig(4, 4)) && rhythm_fits(0, sig(1, 16)));
    assert!(!rhythm_fits(2, sig(3, 8)) && rhythm_fits(4, sig(3, 8)));
}

/// Review RC8 #2: the count-in is over as soon as the engine says so or a
/// note placed while the song plays arrives; the take then starts on bar 1
/// and a note placed on the downbeat (the engine test
/// `a_note_on_the_downbeat_after_a_count_in_is_placed_in_bar_one` places
/// one there from stand-in MIDI) is its first note, at the clip's start.
#[test]
fn a_note_placed_on_the_downbeat_is_the_takes_first_note() {
    use crate::metronome::count_in_over;
    use crate::recorder::{clip_notes, Input, Recorder};
    assert!(!count_in_over(false, 0));
    assert!(count_in_over(true, 0) && count_in_over(false, 1));
    let start = 3840.0;
    let mut rec = Recorder::new(start);
    rec.feed(start, Input::On { pitch: 60, velocity: 100 });
    rec.feed(start + 480.0, Input::Off { pitch: 60 });
    let take = rec.finish(start + 960.0);
    assert_eq!(take.notes.len(), 1);
    let n = clip_notes(&take, start as u32);
    assert_eq!((n[0].start, n[0].pitch), (0, 60), "bar 1, beat 1 of the take");
}

#[test]
fn the_settings_keep_the_metronome_and_an_older_file_reads_off() {
    let old: crate::file::Settings = serde_json::from_str("{}").unwrap();
    assert_eq!(old.metronome, MetroSettings::default());
    assert!(!old.metronome.on && old.metronome.count_in == 0);
    let s = crate::file::Settings { metronome: MetroSettings { on: true, count_in: 4, rhythm: 16, sound: "wood".into() }, ..Default::default() };
    let back: crate::file::Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(back.metronome, s.metronome);
}

// ───────────────────────── In the app (key events) ─────────────────────────

const CHILD: &str = "CARTWAVE_TEST_METRONOME_CHILD";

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
    /// A3: the Record key's looks a count-in showed, in order (`count_in_out`).
    looks: Vec<crate::views::topbar::RecordLook>,
}

impl App {
    fn open() -> App {
        let mut app = App { cx: BackendContext::new(crate::headless::app()), ev: EventManager::new(), looks: Vec::new() };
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

    fn key(&mut self, code: Code, c: char) {
        for down in [true, false] {
            let k = Some(Key::Character(c.to_string()));
            self.cx.emit_window_event(Entity::root(), if down { WindowEvent::KeyDown(code, k) } else { WindowEvent::KeyUp(code, k) });
            self.lay_out();
        }
    }

    fn send(&mut self, e: crate::AppEvent) {
        self.cx.context().emit(e);
        self.lay_out();
    }

    fn st(&mut self) -> &AppState {
        self.cx.context().data::<AppState>()
    }

    fn counting(&mut self) -> Option<String> {
        self.st().s.count_in.get_untracked()
    }

    fn recording(&mut self) -> bool {
        self.st().rec.as_ref().is_some_and(|r| r.recording())
    }

    /// A3: the Record key's look now.
    fn record_look(&mut self) -> crate::views::topbar::RecordLook {
        let s = self.st().s;
        crate::views::topbar::record_look(s.recording.with_untracked(|r| r.on), s.count_in.with_untracked(Option::is_some), s.count_in_dot.get_untracked())
    }

    fn playhead(&mut self) -> f64 {
        self.st().s.transport.with_untracked(|t| t.playhead_ticks)
    }

    /// Ticks on the UI's clock until the count-in ends (at most 5 s); the
    /// texts it showed.
    fn count_in_out(&mut self) -> Vec<String> {
        let mut shown = Vec::new();
        self.looks.clear();
        let t0 = std::time::Instant::now();
        while let Some(t) = self.counting() {
            let look = self.record_look();
            if self.looks.last() != Some(&look) {
                self.looks.push(look);
            }
            if shown.last() != Some(&t) {
                shown.push(t);
            }
            assert!(t0.elapsed().as_secs() < 5, "the count-in never ended: {shown:?}");
            std::thread::sleep(std::time::Duration::from_millis(60));
            self.send(crate::AppEvent::Tick);
        }
        shown
    }
}

#[test]
fn metronome_and_count_in_in_the_app() {
    in_child("metronome_tests::metronome_in_its_own_process");
}

#[test]
fn metronome_in_its_own_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let mut app = App::open();
    assert!(!app.st().settings.metronome.on, "off at first");

    // O, the reference's key, switches it; the setting is saved.
    app.key(Code::KeyO, 'o');
    assert!(app.st().settings.metronome.on, "O turned the metronome on");
    let saved = std::fs::read_to_string(crate::file::data_dir().unwrap().join("settings.json")).unwrap();
    assert!(saved.contains("\"metronome\"") && saved.contains("\"on\": true"), "{saved}");
    app.key(Code::KeyO, 'o');
    assert!(!app.st().settings.metronome.on, "O again: off");

    // Its menu (§19.4.1): the switch, the count-ins, the rhythms, the sounds.
    app.send(crate::AppEvent::ContextMenu(crate::edit::MenuSite::Metronome, 100.0, 100.0));
    let labels: Vec<String> = app.st().s.menu.with_untracked(|m| m.as_ref().unwrap().items.iter().map(|i| i.label.clone()).collect());
    for want in ["Metronome", "None", "1 Bar", "2 Bars", "4 Bars", "Auto", "1/2", "1/16", "Beep", "Wood"] {
        assert!(labels.iter().any(|l| l == want), "{want} is missing from {labels:?}");
    }
    app.send(crate::AppEvent::Menu(MenuAction::Metronome(MetroCmd::CountIn(1))));
    assert_eq!(app.st().settings.metronome.count_in, 1);
    app.send(crate::AppEvent::Menu(MenuAction::Metronome(MetroCmd::Toggle)));
    assert!(app.st().settings.metronome.on);

    // Record with a 1-bar count-in (§19.6): the song plays, the take waits;
    // the display counts up from -1.1.1; the playhead waits at the start.
    app.send(crate::AppEvent::ToggleArm(1));
    let start = 3840.0;
    app.st().s.transport.update(|t| t.playhead_ticks = start);
    app.send(crate::AppEvent::Record(false));
    assert!(app.st().s.transport.with_untracked(|t| t.playing), "Record started playback");
    assert!(!app.recording(), "the take waits for the count-in");
    assert_eq!(app.counting().as_deref(), Some("-1.1.1"));
    // A key played during the count-in is not recorded.
    app.key(Code::KeyM, 'm');
    app.key(Code::KeyA, 'a');
    let shown = app.count_in_out();
    assert!(shown.len() >= 3 && shown[0] == "-1.1.1" && shown.iter().all(|t| t.starts_with("-1.")), "the count-in's texts: {shown:?}");
    assert!(app.recording(), "the take started when the count-in ended");
    // A3: the Record key blinked with the count (dot, lit ring, dot …),
    // then holds its dot while recording, and is a ring again after Stop.
    use crate::views::topbar::RecordLook;
    assert_eq!(app.looks.first(), Some(&RecordLook::Dot), "the count starts on a beat: dot");
    assert!(app.looks.contains(&RecordLook::LitRing) && app.looks.len() >= 3, "it blinked: {:?}", app.looks);
    assert_eq!(app.record_look(), RecordLook::Dot, "recording: the dot");
    let take_start = app.st().rec.as_ref().and_then(|r| r.take()).map(|t| t.start());
    assert_eq!(take_start, Some(start), "on the take's first bar, where Record was pressed");
    app.send(crate::AppEvent::Stop);
    assert!(app.st().record_state().last_clips.is_empty(), "nothing played after the count-in: no clip");

    // Stop during a count-in ends it: nothing plays, Record is off.
    app.st().s.transport.update(|t| t.playhead_ticks = 0.0);
    app.send(crate::AppEvent::Record(false));
    assert!(app.counting().is_some());
    app.send(crate::AppEvent::Stop);
    assert!(app.counting().is_none() && app.st().count_in.is_none() && app.st().rec.is_none());
    assert_eq!(app.record_look(), RecordLook::Off, "A3: Stop: the ring");
    assert!(!app.st().s.transport.with_untracked(|t| t.playing));

    // Record waiting (Shift+F9), then Play: the count-in too.
    app.send(crate::AppEvent::Record(true));
    app.send(crate::AppEvent::TogglePlay);
    assert!(app.counting().is_some() && !app.recording());
    app.count_in_out();
    assert!(app.recording());
    app.send(crate::AppEvent::Stop);

    // Review RC8 #4: Record off and on again during a count-in: the take
    // still waits for it and starts where it ends.
    app.st().s.transport.update(|t| t.playhead_ticks = 7680.0);
    app.send(crate::AppEvent::Record(false));
    app.send(crate::AppEvent::Record(false));
    assert!(app.st().rec.is_none() && app.counting().is_some(), "Record off: the count-in runs on, nothing records");
    app.send(crate::AppEvent::Record(false));
    assert!(!app.recording() && app.counting().is_some(), "Record on again during the count-in waits for it");
    // Review RC8 #3: Home during the count-in: the take starts at the start.
    app.send(crate::AppEvent::Run(crate::shortcuts::Action::Rewind));
    app.count_in_out();
    assert!(app.recording());
    assert_eq!(app.st().rec.as_ref().and_then(|r| r.take()).map(|t| t.start()), Some(0.0), "the take moved with Home");
    app.send(crate::AppEvent::Stop);

    // No count-in: Record records at once; Play alone never counts in.
    app.send(crate::AppEvent::Menu(MenuAction::Metronome(MetroCmd::CountIn(0))));
    app.send(crate::AppEvent::Record(false));
    assert!(app.recording() && app.counting().is_none());
    app.send(crate::AppEvent::Stop);
    app.send(crate::AppEvent::Menu(MenuAction::Metronome(MetroCmd::CountIn(2))));
    app.send(crate::AppEvent::TogglePlay);
    assert!(app.counting().is_none(), "Play without Record: no count-in");
    let _ = app.playhead();
    app.send(crate::AppEvent::Stop);

    // The song file and every export are the same with the metronome on or off.
    let on = app.st().project();
    app.send(crate::AppEvent::Menu(MenuAction::Metronome(MetroCmd::Toggle)));
    assert!(!app.st().settings.metronome.on);
    let off = app.st().project();
    assert_eq!(crate::file::to_string(&on), crate::file::to_string(&off), "the song file");
    let (wav_on, wav_off) = (crate::export::render_limited(&on, 4.0), crate::export::render_limited(&off, 4.0));
    assert!(!wav_on.is_empty() && wav_on.iter().zip(&wav_off).all(|(a, b)| a.to_bits() == b.to_bits()) && wav_on.len() == wav_off.len(), "the WAV render");
    let all = crate::midi_export::Notes::Written;
    assert_eq!(crate::midi_export::write(&on, all), crate::midi_export::write(&off, all), "the MIDI file");
}

/// A3: the Record key's dot shows on the first half of each counted beat.
#[test]
fn the_record_dot_blinks_on_each_beats_first_half() {
    use crate::metronome::count_in_dot;
    let s = sig(4, 4);
    let total = 4.0 * 960.0;
    assert!(count_in_dot(total, total, s), "the count's first beat");
    assert!(count_in_dot(total - 479.0, total, s));
    assert!(!count_in_dot(total - 480.0, total, s), "the beat's second half: the ring");
    assert!(count_in_dot(total - 960.0, total, s), "the next beat");
    // 6/8 counts eighths.
    assert!(!count_in_dot(total - 240.0, total, sig(6, 8)));
    assert!(count_in_dot(total - 480.0, total, sig(6, 8)));
}

/// A3: off is the ring, recording the dot, a count-in the blink.
#[test]
fn the_record_key_looks() {
    use crate::views::topbar::{record_look, RecordLook};
    assert_eq!(record_look(false, false, false), RecordLook::Off);
    assert_eq!(record_look(false, true, true), RecordLook::Off);
    assert_eq!(record_look(true, false, false), RecordLook::Dot, "recording or waiting for Play");
    assert_eq!(record_look(true, true, true), RecordLook::Dot);
    assert_eq!(record_look(true, true, false), RecordLook::LitRing);
}
