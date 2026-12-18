//! Screen 1 of the Studio | NES spec (§1, SN2): "New project: what's it
//! for?". Three choices, one selected (the last one, remembered); beside
//! them the parts the project starts with, updated with the choice; under
//! them "Start with a style" (batch 8 spec §1, NP1): six cards, Empty and
//! the five styles of `templates.rs`, one selected, with a line about the
//! selected one; the parts column then says what each part starts with.
//! Under them the way to move a song to another console. Buttons: Start
//! from a MIDI file…, Open an example song, Cancel and **Create**, the one
//! white default button (Enter). Esc cancels.
//!
//! Keys (spec §1, d-2026-12-07-6): Tab moves between the console cards, the
//! style cards and the buttons; the arrow keys move the selection (and the
//! focus) within the console group or the style group.
//!
//! The panel is built inside the modal frame (`modal.rs`): a choice opens the
//! modal again with that choice, and a style sets the app's style signal;
//! either way the panel is rebuilt, and the dialog module keeps the focused
//! card across the rebuild.

use vizia::prelude::*;

use super::dialog;
use super::modal::Modal;
use crate::new_project::{self as np, Choice, Style};
use crate::{AppEvent, HelpExt};

/// The panel's width (logical px, the mockup's; on the 4 px grid).
pub const PANEL_W: f32 = 1000.0;
/// The choices' column.
const CHOICES_W: f32 = 520.0;

/// The gap between the style cards (the mockup's).
pub const STYLE_GAP: f32 = 8.0;

/// The style cards' widths: they fill `total` with `gap` between them
/// (d-2026-12-10-62 (1): the row's right edge on the dividers' and
/// Create's), in whole px, the odd px spread one each from the left.
pub fn card_widths(total: f32, n: usize, gap: f32) -> Vec<f32> {
    let room = (total - gap * (n as f32 - 1.0)).round() as i32;
    let (w, extra) = (room / n as i32, room % n as i32);
    (0..n as i32).map(|i| (w + i32::from(i < extra)) as f32).collect()
}

/// The dialog places (build order, `dialog::place`) of the first console
/// card and the first style card: the arrow keys focus a card by its place.
const CHOICE_PLACE: u32 = 0;
const STYLE_PLACE: u32 = CHOICE_PLACE + Choice::ALL.len() as u32;

/// The panel's content for `choice`, with the style `style` holds selected.
pub fn build(cx: &mut Context, choice: Choice, style: Signal<Style>) {
    Binding::new(cx, style, move |cx| {
        // A style rebuilds the whole panel, as a choice does (the cards'
        // places stay the same, so the focused card keeps the focus).
        dialog::begin();
        panel(cx, choice, style);
    });
}

fn panel(cx: &mut Context, choice: Choice, style: Signal<Style>) {
    let st = style.get();
    // The dialog spacing rule: the parts 16 apart (`.modal`'s gap), the
    // subtitle 8 under the title.
    VStack::new(cx, |cx| {
        Label::new(cx, np::TITLE).class("np-title");
        Label::new(cx, np::SUBTITLE).class("np-sub");
    })
    .class("np-titles");
    Element::new(cx).class("modal-rule");
    // The choices, the parts and the styles scroll when the window is too
    // short (1208 x 720 at 150 % with the extra chip); the title, the footer
    // line and the buttons never do (d-2026-12-10-62 (3), as d-46).
    ScrollView::new(cx, move |cx| {
        VStack::new(cx, move |cx| body(cx, choice, style, st)).id("np-body").class("np-scroll-body").width(Stretch(1.0));
    })
    .id(SCROLL)
    .class("np-scroll")
    .show_vertical_scrollbar(true)
    .show_horizontal_scrollbar(false)
    .width(Stretch(1.0))
    .height(Auto)
    .on_geo_changed(|cx, _| fit(cx));
    // The way to move a song is the last content, over the footer: 16 over
    // the footer's line, the line 16 over the buttons.
    Label::new(cx, np::MOVE_LINE).class("np-small");
    Element::new(cx).class("modal-rule");
    buttons(cx);
}

/// The scrolling part's id.
pub const SCROLL: &str = "np-scroll";
/// The space kept under the dialog, to the window's bottom edge (px; the
/// export dialog's).
pub const BOTTOM_MARGIN: f32 = 8.0;
/// Under the buttons row: the panel's padding and border (px).
const UNDER_BUTTONS: f32 = 17.0;
/// While the body scrolls, its right edge keeps clear of the scrollbar:
/// the toolkit's 8 px bar and 4 px between them (px).
pub const GUTTER: f32 = 12.0;

/// A style card's holder's id (its width is set while fitting).
fn cell_id(i: usize) -> String {
    format!("np-style-cell-{i}")
}

/// Gives the scrolling part at most the height that keeps the panel's
/// bottom 8 px above the window's. Called when the scrolling part or the
/// buttons row is laid out (the screen opens or rebuilds); it waits for
/// both.
fn fit(cx: &mut EventContext) {
    let (Some(sv), Some(row)) = (cx.resolve_entity_identifier(SCROLL), cx.resolve_entity_identifier("np-buttons")) else { return };
    let (k, sb, rb, win) = (cx.scale_factor(), cx.cache.get_bounds(sv), cx.cache.get_bounds(row), cx.cache.get_bounds(Entity::root()));
    if rb.h <= 0.0 || sb.h <= 0.0 {
        return;
    }
    let under = rb.y + rb.h + UNDER_BUTTONS * k - (sb.y + sb.h);
    let max = super::export_dialog::fit_height(win.y + win.h, sb.y, under, BOTTOM_MARGIN * k) / k;
    cx.with_current(sv, |cx| cx.set_max_height(Units::Pixels(max)));
    // Scrolling: the body gives the scrollbar its gutter and the cards share
    // what is left, so the bar never draws over them; otherwise the row ends
    // on Create's right edge (d-2026-12-10-62).
    let Some(body) = cx.resolve_entity_identifier("np-body") else { return };
    let bh = cx.cache.get_bounds(body).h / k;
    let gutter = if bh > max + 0.5 { GUTTER } else { 0.0 };
    cx.with_current(body, |cx| cx.set_padding_right(Units::Pixels(gutter)));
    for (i, w) in card_widths(PANEL_W - 32.0 - gutter, Style::ALL.len(), STYLE_GAP).into_iter().enumerate() {
        if let Some(c) = cx.resolve_entity_identifier(&cell_id(i)) {
            cx.with_current(c, |cx| cx.set_width(Units::Pixels(w)));
        }
    }
}

/// The scrolling part: the console cards and the parts, the style row and
/// its line.
fn body(cx: &mut Context, choice: Choice, style: Signal<Style>, st: Style) {
    HStack::new(cx, |cx| {
        VStack::new(cx, |cx| {
            for (i, c) in Choice::ALL.into_iter().enumerate() {
                Arrows { at: i, group: Group::Choices }.build(cx, move |cx| option(cx, c, c == choice)).class("np-arrows");
            }
        })
        .class("np-choices")
        .width(Pixels(CHOICES_W));
        VStack::new(cx, |cx| {
            Label::new(cx, np::PARTS_HEAD).class("np-head");
            for p in np::parts(choice) {
                HStack::new(cx, |cx| {
                    let h = crate::state::rgb_hex(p.colour());
                    Element::new(cx).class("np-swatch").background_color(Color::rgb((h >> 16) as u8, (h >> 8) as u8, h as u8));
                    Label::new(cx, p.role.name()).class("np-part");
                    // "Just music": no voices, so nothing beside the name.
                    if let Some(ch) = p.channel {
                        Label::new(cx, np::voice_name(ch)).class("np-voice");
                    }
                    // A style: what the part starts with (spec §1).
                    if let Some(w) = np::starts_with(p.role, st) {
                        Label::new(cx, w).class("np-starts").toggle_class("hi", p.role == crate::parts::Role::Melody);
                    }
                })
                .class("np-part-row");
            }
            Label::new(cx, choice.parts_line()).class("np-small").class("np-parts-line");
        })
        .class("np-parts");
    })
    .class("np-body");
    // "Start with a style" is a section heading: 24 under the cards and the
    // parts (no line between: the heading parts them), 8 over its cards.
    Label::new(cx, np::STYLES_HEAD).class("np-head");
    let widths = card_widths(PANEL_W - 32.0, Style::ALL.len(), STYLE_GAP);
    HStack::new(cx, |cx| {
        for (i, s) in Style::ALL.into_iter().enumerate() {
            Arrows { at: i, group: Group::Styles(style) }
                .build(cx, move |cx| style_card(cx, s, s == st, style))
                .class("np-arrows")
                .class("np-style-cell")
                .id(cell_id(i))
                .width(Pixels(widths[i]));
        }
    })
    .class("np-styles");
    let (name, line) = np::style_line(st);
    HStack::new(cx, |cx| {
        Label::new(cx, format!("{name}:")).class("np-style-name");
        Label::new(cx, line).class("np-small");
    })
    .class("np-style-line")
    .id("np-style-line");
}

/// The buttons: Start from a MIDI file…, Open an example song, Cancel, Create.
fn buttons(cx: &mut Context) {
    HStack::new(cx, |cx| {
        let midi = Button::new(cx, |cx| Label::new(cx, np::FROM_MIDI))
            .class("btn")
            .class("np-btn")
            .id("np-from-midi")
            .on_press(|cx| cx.emit(AppEvent::NewProjectMidi))
            .help("Start from a MIDI file: its parts become this project's parts, on its voices.");
        dialog::place(midi);
        let ex = Button::new(cx, |cx| Label::new(cx, np::EXAMPLE))
            .class("btn")
            .class("np-btn")
            .id("np-example")
            .on_press(|cx| cx.emit(AppEvent::NewProjectExample))
            .help("Open the example song to look around and listen.");
        dialog::place(ex);
        Element::new(cx).width(Stretch(1.0)).height(Pixels(1.0));
        let cancel = Button::new(cx, |cx| Label::new(cx, np::CANCEL))
            .class("btn")
            .class("np-btn")
            .id("np-cancel")
            .on_press(|cx| cx.emit(AppEvent::NewProjectCancel))
            .help("Cancel (Esc).");
        dialog::place(cancel);
        dialog::default_button(cx, np::CREATE, Some(|cx| cx.emit(AppEvent::NewProjectCreate)))
            .class("np-btn")
            .id("np-create")
            .help("Create the project (Enter).");
    })
    .class("np-buttons")
    .id("np-buttons")
    .on_geo_changed(|cx, _| fit(cx));
}

/// One choice: a radio, its title and what it means. Pressing it selects it.
fn option(cx: &mut Context, c: Choice, on: bool) {
    let b = Button::new(cx, move |cx| {
        HStack::new(cx, move |cx| {
            Element::new(cx).class("np-radio").toggle_class("on", on);
            VStack::new(cx, move |cx| {
                Label::new(cx, c.title()).class("np-opt-title");
                Label::new(cx, c.says()).class("np-opt-says");
            })
            .class("np-opt-text");
        })
        .class("np-opt-row")
    })
    .class("np-opt")
    .toggle_class("sel", on)
    .id(choice_id(c))
    .checked(on)
    // Tab stops at the selected card of each group; the arrows move within it.
    .navigable(on)
    .on_press(move |cx| cx.emit(AppEvent::OpenModal(Modal::NewProject(c))));
    dialog::place(b);
}

/// One style card (screen 1): a radio, the style's name and its mood with
/// its tempo. Pressing it selects it.
fn style_card(cx: &mut Context, s: Style, on: bool, style: Signal<Style>) {
    let b = Button::new(cx, move |cx| {
        HStack::new(cx, move |cx| {
            Element::new(cx).class("np-radio").toggle_class("on", on);
            VStack::new(cx, move |cx| {
                Label::new(cx, s.title()).class("np-opt-title");
                Label::new(cx, np::style_card(s)).class("np-style-says");
            })
            .class("np-opt-text");
        })
        .class("np-opt-row")
    })
    .class("np-opt")
    .class("np-style")
    .toggle_class("sel", on)
    .id(style_id(s))
    .checked(on)
    .navigable(on)
    .on_press(move |_| style.set(s))
    .help(np::style_help(s));
    dialog::place(b);
}

/// The two groups the arrow keys move in.
#[derive(Clone, Copy)]
enum Group {
    Choices,
    Styles(Signal<Style>),
}

/// A card's holder in its group: the arrow keys (the focused card's key
/// events pass through it on their way up) select the next or previous card
/// of the group, wrapping, and move the focus with the selection, as a radio
/// group does. Plain arrows only; nothing else is taken.
struct Arrows {
    at: usize,
    group: Group,
}

impl View for Arrows {
    fn element(&self) -> Option<&'static str> {
        Some("np-arrows")
    }

    fn event(&mut self, cx: &mut EventContext, event: &mut Event) {
        event.map(|we, meta| {
            let WindowEvent::KeyDown(code, _) = we else { return };
            let Some(step) = arrow_step(*code, cx.modifiers()) else { return };
            let n = match self.group {
                Group::Choices => Choice::ALL.len(),
                Group::Styles(_) => Style::ALL.len(),
            };
            let to = next_card(self.at, n, step);
            meta.consume();
            if to == self.at {
                return;
            }
            dialog::ring(true);
            match self.group {
                Group::Choices => {
                    dialog::want(CHOICE_PLACE + to as u32);
                    cx.emit(AppEvent::OpenModal(Modal::NewProject(Choice::ALL[to])));
                }
                Group::Styles(style) => {
                    dialog::want(STYLE_PLACE + to as u32);
                    style.set(Style::ALL[to]);
                }
            }
        });
    }
}

/// An arrow key's step in a group: back (Left, Up) or on (Right, Down);
/// `None` for any other key or with a modifier held.
pub fn arrow_step(code: Code, mods: &Modifiers) -> Option<isize> {
    if !mods.is_empty() {
        return None;
    }
    match code {
        Code::ArrowLeft | Code::ArrowUp => Some(-1),
        Code::ArrowRight | Code::ArrowDown => Some(1),
        _ => None,
    }
}

/// The card `step` away from `at` in a group of `n`, wrapping.
pub fn next_card(at: usize, n: usize, step: isize) -> usize {
    (at as isize + step).rem_euclid(n as isize) as usize
}

/// A style card's id (the state file lists its rectangle while the screen
/// shows; NEWCOMER.md's `np-style-<key>`).
pub fn style_id(s: Style) -> &'static str {
    match s {
        Style::Empty => "np-style-empty",
        Style::Adventure => "np-style-adventure",
        Style::Battle => "np-style-battle",
        Style::Town => "np-style-town",
        Style::Spooky => "np-style-spooky",
        Style::Dance => "np-style-dance",
    }
}

/// A choice's id (the state file lists its rectangle while the screen shows).
pub fn choice_id(c: Choice) -> &'static str {
    match c {
        Choice::JustMusic => "np-just-music",
        Choice::Nes => "np-nes",
        Choice::NesExtra => "np-nes-extra",
    }
}
