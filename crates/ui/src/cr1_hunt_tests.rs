//! CR1: the owner's three crashes and the crash hunt, on the real interface
//! (the whole app built with no window, as `ms11_app_tests`; each test in a
//! process of its own). Every preset on every part on both sides of the
//! switch, every browser item on every kind of part; a panic anywhere is a
//! red with the case that made it.

use std::panic::{catch_unwind, AssertUnwindSafe};

use vizia::backend::BackendContext;
use vizia::events::EventManager;
use vizia::prelude::*;

use crate::automation::AutoOwner;
use crate::devices::events::DeviceEvent;
use crate::parts::Side;
use crate::shortcuts::Action;
use crate::{bank, AppEvent, AppState};

const CHILD: &str = "CARTWAVE_TEST_CR1_CHILD";

fn in_child(test: &str) {
    let dir = std::env::temp_dir().join(format!("cartwave-{}-{}", test.replace("::", "-"), std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env("CARTWAVE_DATA_DIR", &dir)
        .env("CARTWAVE_AUDIO", "0")
        .env(CHILD, "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success() && text.contains("1 passed"), "{text}");
    println!("{text}");
}

fn is_child() -> bool {
    std::env::var_os(CHILD).is_some()
}

struct App {
    cx: BackendContext,
    ev: EventManager,
}

impl App {
    fn open() -> App {
        let mut app = App { cx: BackendContext::new(crate::headless::app()), ev: EventManager::new() };
        app.cx.set_scale_factor(1.0);
        app.cx.set_window_size(Entity::root(), 1440.0, 900.0);
        app.lay_out();
        app.send(AppEvent::Tick);
        app.lay_out();
        // Each case is a new app in this process, on the same data folder: the
        // last one's session marker is offered as a crash. No dialog stays open.
        if app.state(|s| s.s.recovery_offer.get_untracked()) {
            app.send(AppEvent::RecoverDiscard);
        }
        app
    }

    fn flush(&mut self) {
        self.ev.flush_events(self.cx.context(), |_| {});
    }

    fn lay_out(&mut self) {
        for _ in 0..2 {
            self.cx.process_style_updates();
            self.cx.process_visual_updates();
            self.flush();
        }
    }

    fn send(&mut self, e: AppEvent) {
        self.cx.with_current(Entity::root(), |cx| cx.emit(e));
        self.flush();
        self.lay_out();
    }

    fn state<R>(&mut self, f: impl FnOnce(&AppState) -> R) -> R {
        f(self.cx.context().data::<AppState>())
    }

    fn status(&mut self) -> String {
        self.state(|s| s.s.status.get_untracked())
    }

    fn channel(&mut self, lane: usize) -> Option<usize> {
        self.state(|s| s.s.arrangement.with_untracked(|a| a.lanes[lane].channel))
    }

    fn name(&mut self, lane: usize) -> String {
        self.state(|s| s.s.arrangement.with_untracked(|a| a.lanes[lane].name.clone()))
    }

    fn instrument(&mut self, lane: usize) -> Option<String> {
        self.state(|s| s.s.arrangement.with_untracked(|a| a.instruments.lane(lane).map(|i| i.name.clone())))
    }

    fn lane_named(&mut self, name: &str) -> usize {
        (0..self.lanes()).find(|&l| self.name(l) == name).unwrap_or_else(|| panic!("the demo song has a part \"{name}\""))
    }

    /// Setup, not the thing under test: part `lane` loses its voice.
    fn make_studio(&mut self, lane: usize) {
        self.state(|s| s.s.arrangement.update(|a| a.make_studio(lane)));
        self.send(AppEvent::Tick);
    }

    fn lanes(&mut self) -> usize {
        self.state(|s| s.s.arrangement.with_untracked(|a| a.lanes.len()))
    }
}

/// Runs `f` on a fresh app; a panic comes back as its message.
fn case(setup: impl Fn(&mut App), f: impl FnOnce(&mut App)) -> Result<(), String> {
    let mut app = App::open();
    setup(&mut app);
    catch_unwind(AssertUnwindSafe(|| {
        f(&mut app);
        app.send(AppEvent::Tick);
        app.send(AppEvent::Tick);
    }))
    .map_err(|e| e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())
}

fn side(s: Side) -> impl Fn(&mut App) {
    move |app: &mut App| app.send(AppEvent::SetSide(s))
}


/// Note 3b: Soft Triangle Lead chosen while the switch is on Studio (the
/// browser's double-click onto the selected part, and a drop on each part's
/// row), heard first. On main 544ba987 a part whose voice isn't a triangle
/// opened a native question that blocked the window (here: the test guard's
/// "a test tried to open a real dialog"). Now it loads, the part is Studio
/// only, and the status line says so.
#[test]
fn soft_triangle_lead_on_the_studio_side_loads_with_no_question() {
    if !is_child() {
        return in_child("cr1_hunt_tests::soft_triangle_lead_on_the_studio_side_loads_with_no_question");
    }
    let p = bank::index_of("Soft Triangle Lead").expect("the bank has Soft Triangle Lead");
    let n = App::open().lanes();
    let mut bad = Vec::new();
    for lane in 0..n {
        let r = case(side(Side::Studio), |app| {
            app.send(AppEvent::SelectTrack(lane, crate::edit::TrackPick::Only));
            app.send(AppEvent::BrowserSelect(Some(p)));
            app.send(AppEvent::Audition(Some(p)));
            app.send(AppEvent::Audition(None));
            let triangle = app.channel(lane) == Some(chip::driver::LANE_TRI);
            let name = app.name(lane);
            app.send(AppEvent::AssignPreset { lane: None, preset: p });
            assert_eq!(app.instrument(lane).as_deref(), Some("Soft Triangle Lead"), "part {lane}: loaded");
            let st = app.status();
            if triangle {
                assert_eq!(app.channel(lane), Some(chip::driver::LANE_TRI), "the Bass keeps its voice");
            } else if app.lanes() > lane {
                assert_eq!(app.channel(lane), None, "part {lane}: Studio only");
                assert!(st.contains(&format!("\"{name}\" is Studio only now")) && st.contains("Undo puts it back"), "{st}");
            }
            app.send(AppEvent::Undo);
            app.send(AppEvent::AssignPreset { lane: Some(lane), preset: p });
            assert_eq!(app.instrument(lane).as_deref(), Some("Soft Triangle Lead"), "part {lane}: dropped on the row");
        });
        if let Err(e) = r {
            bad.push(format!("part {lane}: {e}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Note 3c: "Seventh Chord" (NES sounds, a VRC6 pulse sound) dropped onto
/// the Brass part made Studio only, both VRC6 pulse voices taken (Lead 2,
/// Pad). On main it opened "No free voice", a native question that blocked
/// the window ("not responding"). Now it loads as Studio only and the status
/// line names the parts on those voices; one Undo takes it back.
#[test]
fn seventh_chord_on_a_studio_only_brass_part_loads_with_no_question() {
    if !is_child() {
        return in_child("cr1_hunt_tests::seventh_chord_on_a_studio_only_brass_part_loads_with_no_question");
    }
    let p = bank::index_of("Seventh Chord").expect("the bank has Seventh Chord");
    for s in [Side::Studio, Side::Nes] {
        let r = case(side(s), |app| {
            let brass = app.lane_named("Brass");
            app.make_studio(brass);
            let before = app.instrument(brass);
            app.send(AppEvent::AssignPreset { lane: Some(brass), preset: p });
            assert_eq!(app.instrument(brass).as_deref(), Some("Seventh Chord"));
            assert_eq!(app.channel(brass), None, "Studio only");
            let st = app.status();
            assert_eq!(st, "\"Seventh Chord\" on \"Brass\", Studio only: \"Lead 2\" and \"Pad\" have the Extra pulse voices");
            app.send(AppEvent::Undo);
            assert_eq!(app.instrument(brass), before, "one Undo");
        });
        assert!(r.is_ok(), "{s:?}: {}", r.unwrap_err());
    }
}

/// Note 3a: quitting with unsaved work on Linux asks Cartwave's own save
/// question in the window (never zenity, which blocked the window until
/// Wayland closed the app); Don't Save then closes, Cancel keeps the window.
#[test]
fn quitting_with_unsaved_work_asks_in_the_window() {
    if !is_child() {
        return in_child("cr1_hunt_tests::quitting_with_unsaved_work_asks_in_the_window");
    }
    if !cfg!(target_os = "linux") {
        return;
    }
    for (answer, closes) in [(crate::save_question::Answer::Cancel, false), (crate::save_question::Answer::DontSave, true)] {
        let r = case(|_| {}, |app| {
            let p = bank::index_of("Soft Triangle Lead").unwrap();
            app.send(AppEvent::AssignPreset { lane: Some(2), preset: p });
            app.send(AppEvent::Run(Action::Quit));
            let seen = app.state(|s| (s.save_question_open(), s.s.save_question.get_untracked(), s.s.dirty.get_untracked(), s.quitting, s.s.status.get_untracked(), format!("{:?} exp {} rep {} fix {} rec {} vt {}", s.s.modal.get_untracked(), s.s.export_dlg.with_untracked(|d| d.is_some()), s.s.report_open.get_untracked(), s.s.fix_open.get_untracked(), s.s.recovery_offer.get_untracked(), s.s.voice_table.with_untracked(|v| v.is_some()))));
            assert!(seen.0 && seen.1.is_some(), "Cartwave's own question shows: {seen:?}");
            app.send(AppEvent::SaveQuestion(answer));
            assert_eq!(app.state(|s| s.quitting), closes, "{answer:?}");
            assert!(app.state(|s| s.s.save_question.get_untracked().is_none()));
        });
        assert!(r.is_ok(), "{answer:?}: {}", r.unwrap_err());
    }
}

/// The crash hunt (note 3, "Wanted"): every preset on every part (each
/// voice, a Studio-only part, the selected part, a clip, empty space for a
/// new part), on both sides of the switch, heard in the browser first. Each
/// load is undone before the next. A panic or a native dialog is a red.
#[test]
fn hunt_every_preset_on_every_part_on_both_sides() {
    if !is_child() {
        return in_child("cr1_hunt_tests::hunt_every_preset_on_every_part_on_both_sides");
    }
    let mut bad = Vec::new();
    let mut cases = 0;
    for s in [Side::Studio, Side::Nes] {
        for p in 0..bank::len() {
            let r = case(side(s), |app| {
                let n = app.lanes();
                let studio = app.lane_named("Brass");
                app.make_studio(studio);
                app.send(AppEvent::BrowserSelect(Some(p)));
                app.send(AppEvent::Audition(Some(p)));
                app.send(AppEvent::Audition(None));
                for lane in 0..n {
                    app.send(AppEvent::AssignPreset { lane: Some(lane), preset: p });
                    app.send(AppEvent::Undo);
                }
                app.send(AppEvent::AssignPreset { lane: None, preset: p });
                app.send(AppEvent::Undo);
                let clip = app.state(|s| s.s.arrangement.with_untracked(|a| a.clips.first().map(|c| c.id)));
                if let Some(clip) = clip {
                    app.send(AppEvent::AssignPresetToClip { clip, preset: p });
                    app.send(AppEvent::Undo);
                }
                app.send(AppEvent::PresetNewTrack(p));
                app.send(AppEvent::Undo);
            });
            cases += 1;
            if let Err(e) = r {
                bad.push(format!("{s:?} preset {p} \"{}\": {e}", bank::get(p).map_or("?", |x| x.name.as_str())));
            }
        }
    }
    println!("cr1 hunt: {cases} preset cases, {} red", bad.len());
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The crash hunt: every other browser item (each clip, built-in sample,
/// band, MIDI and audio effect) dropped on every part, a Studio-only part,
/// empty space and (effects) Main, on both sides of the switch.
#[test]
fn hunt_every_browser_item_on_every_kind_of_row() {
    if !is_child() {
        return in_child("cr1_hunt_tests::hunt_every_browser_item_on_every_kind_of_row");
    }
    let mut bad = Vec::new();
    let mut cases = 0;
    let mut run = |what: String, s: Side, f: &dyn Fn(&mut App, Option<usize>)| {
        let r = case(side(s), |app| {
            let n = app.lanes();
            let studio = app.lane_named("Brass");
            app.make_studio(studio);
            for lane in (0..n).map(Some).chain([None]) {
                f(app, lane);
                app.send(AppEvent::Undo);
            }
        });
        cases += 1;
        if let Err(e) = r {
            bad.push(format!("{s:?} {what}: {e}"));
        }
    };
    for s in [Side::Studio, Side::Nes] {
        for (i, ph) in bank::PHRASES.iter().enumerate() {
            run(format!("clip {}", ph.name), s, &|app, lane| app.send(AppEvent::InsertPhrase { phrase: i, lane, tick: None }));
        }
        for slot in 0..4 {
            run(format!("sample {slot}"), s, &|app, lane| app.send(AppEvent::AssignSample { slot, lane }));
        }
        for (i, l) in chip::presets::LAYOUTS.iter().enumerate() {
            run(format!("band {}", l.name), s, &|app, _| app.send(AppEvent::ApplyLayout(i)));
        }
        for k in crate::devices::Kind::ALL {
            run(format!("effect {}", k.name()), s, &|app, lane| {
                let owner = match lane {
                    Some(l) => AutoOwner::Track(app.state(|s| s.s.arrangement.with_untracked(|a| a.lanes[l].id))),
                    None => AutoOwner::Main,
                };
                if owner == AutoOwner::Main && k.is_midi() {
                    return; // the browser says why in the status line (chain::add), no event
                }
                app.send(AppEvent::Device(DeviceEvent::Add { owner, kind: k, at: None }));
                app.send(AppEvent::Device(DeviceEvent::Add { owner, kind: k, at: Some(0) }));
            });
        }
    }
    println!("cr1 hunt: {cases} item cases, {} red", bad.len());
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
