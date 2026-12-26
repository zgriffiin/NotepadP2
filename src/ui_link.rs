//! The box that asks for the text and the address of a link.

use crate::app::{App, Front};
use crate::present::{Format, Link};
use crate::theme::{self, Palette};
use crate::widgets::{Kind, button, in_front, says_itself};
use eframe::egui::{self, FontId, Key, Margin, Modifiers, RichText, TextEdit, Ui, WidgetInfo};

pub struct LinkBox {
    link: Link,
    /// True for a link that is there already.
    is_change: bool,
    /// False also for an address that is text itself, which stays a link.
    can_remove: bool,
    is_new: bool,
    /// Enter was pressed without an address.
    is_missing: bool,
}

impl LinkBox {
    pub fn new(link: Link) -> Self {
        Self {
            is_change: !link.address.is_empty(),
            can_remove: link.address.trim_start_matches("mailto:") != link.text,
            link,
            is_new: true,
            is_missing: false,
        }
    }
}

enum Choice {
    Save,
    Remove,
    Cancel,
}

pub fn link_box(app: &mut App, ctx: &egui::Context, p: &Palette) {
    let Some(Front::Link(state)) = &mut app.front else {
        return;
    };
    let (choice, close) = in_front(ctx, "link", 420.0, p, |ui| contents(ui, state, p));
    let mut link = state.link.clone();
    if choice.is_some() || close {
        app.front = None;
    }
    match choice {
        Some(Choice::Save) => app.format(Format::Link(link)),
        Some(Choice::Remove) => {
            link.address.clear();
            app.format(Format::Link(link));
        }
        Some(Choice::Cancel) | None => {}
    }
}

fn contents(ui: &mut Ui, state: &mut LinkBox, p: &Palette) -> Option<Choice> {
    ui.spacing_mut().item_spacing.y = 6.0;
    let title = if state.is_change { "Change link" } else { "Insert link" };
    ui.label(RichText::new(title).font(theme::bold(14.0)).color(p.text));
    let mut choice = None;
    let in_field = ui.ctx().text_edit_focused();
    let enter = in_field && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
    let has_address = !state.link.address.trim().is_empty();
    if enter && has_address {
        choice = Some(Choice::Save);
    }
    state.is_missing = !has_address && (state.is_missing || enter);
    let text = field(ui, "Text to display", &mut state.link.text, p);
    let address = field(ui, "Address", &mut state.link.address, p);
    if std::mem::take(&mut state.is_new) {
        // The address is what is missing, unless there is no text for the link yet.
        let first = if state.link.text.is_empty() { text } else { address };
        first.request_focus();
    } else if enter && !has_address {
        address.request_focus();
    }
    let (note, color) = if state.is_missing {
        ("Enter an address.", p.danger)
    } else {
        ("A web page, an e-mail address, or the path of a file.", p.text_weak)
    };
    let note = ui.label(RichText::new(note).size(12.0).color(color));
    if state.is_missing {
        says_itself(&note);
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let save = if state.is_change { "Save link" } else { "Insert" };
        ui.add_enabled_ui(has_address, |ui| {
            if button(ui, save, Kind::Primary).clicked() {
                choice = Some(Choice::Save);
            }
        });
        if button(ui, "Cancel", Kind::Secondary).clicked() {
            choice = Some(Choice::Cancel);
        }
        if state.is_change && state.can_remove && button(ui, "Remove link", Kind::Secondary).clicked() {
            choice = Some(Choice::Remove);
        }
    });
    choice
}

fn field(ui: &mut Ui, name: &str, text: &mut String, p: &Palette) -> egui::Response {
    ui.label(RichText::new(name).color(p.text_weak));
    let field = TextEdit::singleline(text)
        .font(FontId::proportional(14.0))
        .margin(Margin::symmetric(8, 6))
        .desired_width(f32::INFINITY);
    let response = ui.add(field);
    response.widget_info(|| WidgetInfo {
        label: Some(name.into()),
        ..WidgetInfo::text_edit(true, &*text, &*text, "")
    });
    response
}
