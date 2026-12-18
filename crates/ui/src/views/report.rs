//! The checker's report panel (T58, phase A spec §3): every mark with its
//! rule, where it is and a jump to it; the hardware facts (Info) below,
//! plain. Nothing is dimmed; the amber is the badge's. It is the fix list's
//! **Details…**: Fit is retired (Studio | NES spec §7; the owner,
//! d-2026-12-08-20): the fix list's Apply and Apply all fix things now.

use vizia::prelude::*;

use crate::checker::panel::{rows, Row};
use crate::{AppEvent, HelpExt, Signals};

/// The scrolling part's id.
pub const SCROLL: &str = "report-scroll";
/// The scrolling body's id (the rows and the NES file's details).
pub const BODY: &str = "report-body";
/// The panel's id.
pub const PANEL: &str = "report-dialog";
/// The scrolling part's height when the window has room (logical px).
const HEIGHT: f32 = 360.0;

/// Finding `index`'s Go to button's id.
pub fn go_to_id(index: usize) -> String {
    format!("report-go-{index}")
}

/// The body's right padding: the new-project screen's gutter (NP1, the
/// toolkit's 8 px bar and 4 px) while a body `body_h` tall scrolls in a part
/// `view_h` tall, none when it fits (logical px).
pub fn gutter(body_h: f32, view_h: f32) -> f32 {
    if body_h > view_h + 0.5 {
        super::new_project::GUTTER
    } else {
        0.0
    }
}

/// While the body scrolls, its rows end left of the scrollbar, so the bar
/// never draws over a Go to (the owner's song note 2, d-2026-12-12-9).
/// Called when the scrolling part or the body is laid out.
fn fit(cx: &mut EventContext) {
    let (Some(sv), Some(body)) = (cx.resolve_entity_identifier(SCROLL), cx.resolve_entity_identifier(BODY)) else { return };
    let k = cx.scale_factor();
    let (vh, bh) = (cx.cache.get_bounds(sv).h / k, cx.cache.get_bounds(body).h / k);
    if vh <= 0.0 {
        return;
    }
    let g = gutter(bh, vh);
    cx.with_current(body, |cx| cx.set_padding_right(Units::Pixels(g)));
}

/// How many things sound different on the NES, as the banner and the fix
/// list count them (TS2, d-2026-12-13-5): one per fix-list row, a part's
/// chord being one thing however many of its notes the checker marks. The
/// rows below still list each marked note or place.
pub fn things(a: &crate::state::Arrangement, c: &crate::checker::adapter::Checked) -> usize {
    crate::fixes::rows(a, c).len()
}

/// The report's head line for `things` (see [`things`]).
pub fn head(things: usize) -> String {
    match things {
        0 => "DETAILS · nothing sounds different: the NES plays what you hear".to_string(),
        1 => "DETAILS · 1 thing sounds different on the NES".to_string(),
        n => format!("DETAILS · {n} things sound different on the NES"),
    }
}

pub fn build(cx: &mut Context, s: Signals) {
    Binding::new(cx, s.report_open, move |cx| {
        if !s.report_open.get() {
            super::dialog::closed();
            return;
        }
        super::modal::Backdrop::new(cx, AppEvent::ReportClose)
            .class("modal-backdrop")
            .position_type(PositionType::Absolute)
            .width(Stretch(1.0))
            .height(Stretch(1.0));
        Binding::new(cx, s.checked, move |cx| {
            let list: Vec<Row> = s.arrangement.with_untracked(|a| s.checked.with_untracked(|c| rows(a, c)));
            let things = s.arrangement.with_untracked(|a| s.checked.with_untracked(|c| things(a, c)));
            let details = s.export_details.get_untracked();
            super::dialog::begin();
            let panel = VStack::new(cx, |cx| {
                super::dialog::Keys.build(cx);
                // The dialog spacing rule: Close in the title row, no footer;
                // the middle scrolls, fitted to the window (at most 360 px).
                HStack::new(cx, |cx| {
                    Label::new(cx, head(things)).class("section-title");
                    Element::new(cx).width(Stretch(1.0)).height(Pixels(1.0));
                    // Close is the panel's one white default button (Enter).
                    super::dialog::default_button(cx, "Close", Some(|cx| cx.emit(AppEvent::ReportClose))).id("report-close").help("Close (Esc or Enter).");
                })
                .class("modal-head");
                ScrollView::new(cx, move |cx| {
                    VStack::new(cx, move |cx| {
                        for r in list {
                            row(cx, r);
                        }
                        // SN7: the counts the export dialog no longer shows
                        // (size, CPU per frame, start-up, loop), from its last
                        // check of an NES file: here, where a person asks for detail.
                        // A section heading: 24 under the rows, 8 over its lines.
                        if !details.is_empty() {
                            VStack::new(cx, |cx| {
                                Label::new(cx, "THE NES FILE IN DETAIL").class("section-title").id("report-details");
                                VStack::new(cx, |cx| {
                                    for l in details.clone() {
                                        Label::new(cx, l).class("report-msg");
                                    }
                                })
                                .class("report-lines");
                            })
                            .class("report-section");
                        }
                    })
                    .id(BODY)
                    .height(Auto)
                    .gap(Pixels(4.0))
                    .on_geo_changed(|cx, _| fit(cx));
                })
                .id(SCROLL)
                .class("modal-scroll")
                .height(Pixels(HEIGHT))
                .on_geo_changed(|cx, _| fit(cx));
            })
            .class("export-dialog")
            .class("report-dialog")
            .id(PANEL)
            .position_type(PositionType::Absolute)
            .left(Stretch(1.0))
            .right(Stretch(1.0))
            .top(Pixels(crate::menubar::height() + crate::theme::tokens::TOPBAR_HEIGHT + 24.0));
            super::dialog::frame(panel);
            super::dialog::Fit { scroll: SCROLL, panel: PANEL, cap: HEIGHT, body: None }.place(cx);
        });
    });
}

fn row(cx: &mut Context, r: Row) {
    let index = r.index;
    HStack::new(cx, |cx| {
        Label::new(cx, r.rule).class("report-rule").toggle_class("report-mark", r.mark);
        VStack::new(cx, |cx| {
            Label::new(cx, r.place.clone()).class("report-where");
            Label::new(cx, r.message.clone()).class("report-msg");
        })
        .width(Stretch(1.0))
        .height(Auto);
        if r.can_jump {
            let b = Button::new(cx, |cx| Label::new(cx, "Go to"))
                .id(go_to_id(index))
                .class("btn")
                .on_press(move |cx| cx.emit(AppEvent::ReportJump(index)))
                .help("Select it: a note opens in the piano roll, a device or strip selects its track.");
            super::dialog::place(b);
        }
    })
    .class("report-row")
    .toggle_class("report-info", !r.mark);
}
