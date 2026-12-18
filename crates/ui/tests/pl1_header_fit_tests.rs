//! PL1 (Run 21 polish): the piano roll header's row read-out and key hint
//! are drawn whole, never cut mid-word, in the smallest window (1208 px) and
//! wider, at 100 % and 150 %. The whole app runs without a window; the
//! pointer is moved over the roll's rows with window events, and the header
//! is drawn to pixels: the ink of each text is as wide as its whole text.
//! - The read-out draws at the 11 px its slot is measured for (it drew at
//!   14 px and lost its end: "noise period index 1…", "+0.…").
//! - Every drum row's read-out ("Kick   noise period index 15") is whole at
//!   1208 px; with the Period control set, the status bar says it rules.
//! - The key hint names Alt (Cmd) as off the grid and the scale (MT10), and
//!   when it gives way it drops whole items: its ink is exactly the whole
//!   items that fit, at every width from 1208 to 1720 px.

use ui::views::gfx::{self, Face};
use ui::views::scale_menu::fit_hint;
use ui::{AppEvent, AppState};
use vizia::backend::{BackendContext, WindowDescription};
use vizia::events::EventManager;
use vizia::prelude::*;
use vizia::vg;

const H: f32 = 920.0;

struct App {
    cx: BackendContext,
    ev: EventManager,
    scale: f32,
    w: f32,
}

impl App {
    fn sized(w: f32, scale: f32) -> App {
        let cx = ui::headless::app();
        let mut cx = BackendContext::new(cx);
        cx.add_main_window(Entity::root(), &WindowDescription::new().with_inner_size(w as u32, H as u32), 1.0);
        cx.set_scale_factor(scale as f64);
        cx.set_window_size(Entity::root(), w * scale, H * scale);
        let mut app = App { cx, ev: EventManager::new(), scale, w };
        app.send(AppEvent::Tick);
        app.frame();
        app
    }

    fn resize(&mut self, w: f32) {
        self.w = w;
        self.cx.set_window_size(Entity::root(), w * self.scale, H * self.scale);
        self.frame();
    }

    fn frame(&mut self) {
        for _ in 0..3 {
            self.ev.flush_events(self.cx.context(), |_| {});
            self.cx.process_style_updates();
            self.cx.process_visual_updates();
        }
    }

    fn send(&mut self, e: AppEvent) {
        self.cx.context().with_current(Entity::root(), |c| c.emit(e));
        self.frame();
    }

    fn state<R>(&mut self, f: impl FnOnce(&AppState) -> R) -> R {
        f(self.cx.context().data::<AppState>())
    }

    fn clip_on(&mut self, chan: usize) -> u32 {
        self.state(|s| {
            s.s.arrangement.with_untracked(|a| a.clips.iter().filter(|c| !c.notes.is_empty() && a.lanes.get(c.lane).is_some_and(|l| l.layout_chan().0 == chan)).map(|c| c.id).min())
        })
        .unwrap_or_else(|| panic!("a clip with notes on channel {chan}"))
    }

    /// Device px.
    fn bounds(&mut self, id: &str) -> BoundingBox {
        let cx = EventContext::new(self.cx.context());
        let e = cx.resolve_entity_identifier(id).unwrap_or_else(|| panic!("no view {id}"));
        cx.cache.get_bounds(e)
    }

    /// The font size a view draws its text at, device px.
    fn font_px(&mut self, id: &str) -> f32 {
        let c = self.cx.context();
        let e = EventContext::new(c).resolve_entity_identifier(id).unwrap();
        EventContext::new_with_current(c, e).font_size()
    }

    fn point(&mut self, x: f32, y: f32) {
        self.cx.emit_window_event(Entity::root(), WindowEvent::MouseMove(x * self.scale, y * self.scale));
        self.frame();
    }

    fn hover(&mut self) -> String {
        self.state(|s| s.s.piano.with_untracked(|p| p.hover.clone()))
    }

    fn hover_help(&mut self) -> String {
        self.state(|s| s.s.hover_help.get_untracked())
    }

    /// Every distinct read-out the roll's rows give, top to bottom, with
    /// the pointer's y for each (logical px).
    fn row_readouts(&mut self) -> Vec<(f32, String)> {
        let r = self.bounds("piano-roll");
        let s = self.scale;
        let x = r.x / s + 64.0 + 40.0;
        let mut out: Vec<(f32, String)> = Vec::new();
        let mut y = r.y / s + 24.0;
        while y < (r.y + r.h) / s - 4.0 {
            self.point(x, y);
            let h = self.hover();
            if !h.is_empty() && out.last().map(|l| &l.1) != Some(&h) {
                out.push((y, h));
            }
            y += 2.0;
        }
        out
    }

    /// The header drawn; the ink's (left, right) inside `id`'s box, device
    /// px (a pixel brighter than the panel in any channel), if any.
    fn ink(&mut self, id: &str) -> Option<(f32, f32)> {
        self.cx.needs_refresh(Entity::root());
        self.frame();
        let (pw, ph) = ((self.w * self.scale) as i32, (H * self.scale) as i32);
        let mut a = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
        let mut b = vg::surfaces::raster_n32_premul((pw, ph)).unwrap();
        self.cx.draw(Entity::root(), &mut a, &mut b);
        let info = vg::ImageInfo::new((pw, ph), vg::ColorType::RGBA8888, vg::AlphaType::Premul, None);
        let mut px = vec![0u8; (pw * ph * 4) as usize];
        assert!(a.read_pixels(&info, &mut px, (pw * 4) as usize, (0, 0)));
        let bb = self.bounds(id);
        let (x0, x1) = (bb.x.floor().max(0.0) as i32, ((bb.x + bb.w).ceil() as i32).min(pw));
        let (y0, y1) = (bb.y.floor().max(0.0) as i32, ((bb.y + bb.h).ceil() as i32).min(ph));
        let mut span: Option<(f32, f32)> = None;
        for y in y0..y1 {
            for x in x0..x1 {
                let i = ((y * pw + x) * 4) as usize;
                if px[i..i + 3].iter().any(|&c| c > 0x48) {
                    let x = x as f32;
                    span = Some(span.map_or((x, x + 1.0), |(l, r)| (l.min(x), r.max(x + 1.0))));
                }
            }
        }
        span
    }
}

/// `text`'s ink width when drawn whole in `face` at `px` device px: its
/// advance less the side bearings, within the tolerance the checks allow.
fn width(face: Face, px: f32, text: &str) -> f32 {
    gfx::text_width(&gfx::font(face, px), text)
}

#[test]
fn the_header_texts_are_whole_in_the_smallest_window_and_wider() {
    let dir = std::env::temp_dir().join(format!("cartwave-pl1-fit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::env::set_var("CARTWAVE_DATA_DIR", &dir);
    let full = ui::piano_hint();
    let alt = if ui::shortcuts::MACOS { "Cmd" } else { "Alt" };
    assert!(full.contains(&format!(" · {alt} off the grid and the scale · ")), "MT10's hint line: {full}");
    for scale in [1.0f32, 1.5] {
        // The drum part at 1208 px: every row's read-out whole.
        let mut app = App::sized(1208.0, scale);
        let drums = app.clip_on(3);
        app.send(AppEvent::OpenPiano(drums));
        // (`font_size` rounds to whole device px; the text draws at 11 x scale.)
        let got = app.font_px("piano-readout");
        assert!((got - 11.0 * scale).abs() <= 0.5, "the read-out draws at 11 px, as its slot is measured: {got} device px at {scale}");
        let mono = 11.0 * scale;
        let rows = app.row_readouts();
        assert!(rows.len() >= 8, "the drum rows read out: {rows:?}");
        let (mut checked, mut help) = (0, None);
        for (y, text) in rows {
            assert!(text.contains("   noise period index "), "{scale}: {text:?}");
            assert!(!text.contains('('), "{scale}: the Period note is in the status bar, not the read-out: {text:?}");
            let rx = app.bounds("piano-roll").x / scale + 104.0;
            app.point(rx, y);
            let (l, r) = app.ink("piano-readout").unwrap_or_else(|| panic!("{scale}: {text:?} drawn"));
            let want = width(Face::Mono, mono, &text);
            let slot = app.bounds("piano-readout");
            assert!(slot.w + 0.5 >= want, "1208 px at {scale}: {text:?} needs {want:.1} device px, the slot has {:.1}", slot.w);
            assert!((r - l - want).abs() <= 4.0 * scale, "1208 px at {scale}: {text:?} drawn whole: ink {:.1} of {want:.1} device px", r - l);
            checked += 1;
            help.get_or_insert_with(|| app.hover_help());
        }
        assert!(checked >= 8);
        // The demo's noise voice has its Period control set: the bar says so.
        let period_set = app.state(|s| s.s.dials.with_untracked(|d| d[1])) >= 0.0;
        if period_set {
            assert!(help.unwrap_or_default().starts_with("The Period control overrides the row"), "{scale}: the status bar's line");
        }

        // The lead: its rows' read-outs whole at 1208 px, the hint given way.
        let lead = app.clip_on(0);
        app.send(AppEvent::OpenPiano(lead));
        let rows = app.row_readouts();
        assert!(rows.len() >= 8, "{rows:?}");
        for (y, text) in rows.iter().step_by(3) {
            let rx = app.bounds("piano-roll").x / scale + 104.0;
            app.point(rx, *y);
            let (l, r) = app.ink("piano-readout").unwrap();
            let want = width(Face::Mono, mono, text);
            assert!((r - l - want).abs() <= 4.0 * scale, "1208 px at {scale}: {text:?} drawn whole: ink {:.1} of {want:.1}", r - l);
        }

        // The key hint, the pointer away, from 1208 to 1720 px: its ink is
        // the whole items that fit its slot (or nothing), never a cut item.
        app.point(2.0, 2.0);
        assert_eq!(app.hover(), "");
        let mut seen = Vec::new();
        let mut w = 1208.0;
        while w <= 1720.0 {
            app.resize(w);
            let slot = app.bounds("piano-hint");
            let px = app.font_px("piano-hint");
            let shown = fit_hint(&full, slot.w - 2.0 * scale, |t| width(Face::SemiBold, px, t));
            let ink = app.ink("piano-hint");
            match ink {
                None => assert!(shown.is_empty(), "{w} px at {scale}: nothing drawn, yet {shown:?} fits"),
                Some((l, r)) => {
                    assert!(!shown.is_empty(), "{w} px at {scale}: ink {l}..{r} where nothing fits");
                    let want = width(Face::SemiBold, px, &shown);
                    assert!((r - l - want).abs() <= 4.0 * scale, "{w} px at {scale}: the hint draws {shown:?} whole: ink {:.1} of {want:.1}", r - l);
                    assert!(r <= slot.x + slot.w + 0.5, "{w} px at {scale}: inside its slot");
                }
            }
            let n = shown.split(" · ").filter(|s| !s.is_empty()).count();
            if seen.last() != Some(&n) {
                seen.push(n);
            }
            w += 16.0;
        }
        println!("{scale}: whole items shown as the window widens: {seen:?}");
        assert!(seen.len() >= 3 && *seen.last().unwrap() == 5, "{scale}: the hint gives way item by item and is whole when wide: {seen:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Phase C (the owner): in a narrow window the key hint gives way first;
/// the clip's title ("PIANO ROLL · clip · TRACK") shortens only once the
/// hint has none left. At 100% and 150%.
#[test]
fn the_key_hint_gives_way_before_the_title() {
    let dir = std::env::temp_dir().join(format!("cartwave-pl1-title-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::env::set_var("CARTWAVE_DATA_DIR", &dir);
    for scale in [1.0f32, 1.5] {
        let mut app = App::sized(1600.0, scale);
        let clip = app.clip_on(0);
        app.send(AppEvent::OpenPiano(clip));
        let title = app.state(|s| {
            s.s.arrangement.with_untracked(|a| a.clip(clip).map(|c| format!("PIANO ROLL  ·  {}  ·  {}", c.name, a.lanes[c.lane].name.to_uppercase()))).unwrap()
        });
        let want = width(Face::SemiBold, 11.0 * scale, &title);
        let mut seen_hint_short = false;
        for w in [1600.0f32, 1400.0, 1300.0, 1208.0] {
            app.resize(w);
            let (t, h) = (app.bounds("piano-title"), app.bounds("piano-hint"));
            let full_hint = width(Face::SemiBold, app.font_px("piano-hint"), &ui::piano_hint());
            if t.w + 1.0 < want {
                assert!(h.w <= 2.0 * scale, "{w} px at {scale}: the title shortened ({:.0} of {want:.0}) while the hint still had {:.0} px", t.w, h.w);
            }
            seen_hint_short |= h.w + 1.0 < full_hint;
        }
        assert!(seen_hint_short, "{scale}: the hint gave way somewhere in 1600..1208 px");
        // Still whole at 1208 (the smallest width the header test checks).
        let t = app.bounds("piano-title");
        assert!(t.w + 1.0 >= want, "1208 px at {scale}: the title is whole ({:.0} of {want:.0})", t.w);
        // With a long row read-out showing, the hint goes to nothing before
        // the title gives any of its width.
        let (y, _) = app.row_readouts().into_iter().next().expect("a row");
        let rx = app.bounds("piano-roll").x / scale + 104.0;
        app.point(rx, y);
        let (t, h) = (app.bounds("piano-title"), app.bounds("piano-hint"));
        if t.w + 1.0 < want {
            assert!(h.w <= 2.0 * scale, "1208 px at {scale} with the read-out: the title shortened while the hint had {:.0} px", h.w);
        }
    }
}
