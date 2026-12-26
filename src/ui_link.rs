//! The box that asks for the text and the address of a link.

use crate::app::App;
use crate::present::{Format, Link};
use crate::theme::{self, Palette};
use crate::widgets::{Kind, button};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Frame, Id, Key, Margin, Modifiers, RichText, Stroke, TextEdit, Ui,
    WidgetInfo, vec2,
};

const WIDTH: f32 = 420.0;

pub struct LinkBox {
    link: Link,
    /// True for a link that is there already.
    is_change: bool,
    is_new: bool,
}

impl LinkBox {
    pub fn new(link: Link) -> Self {
        Self {
            is_change: !link.address.is_empty(),
            link,
            is_new: true,
        }
    }
}

enum Choice {
    Save,
    Remove,
    Cancel,
}

pub fn link_box(app: &mut App, ctx: &egui::Context, p: &Palette) {
    let Some(mut state) = app.link_box.take() else { return };
    let mut choice = None;
    let modal = egui::Modal::new(Id::unique("link-box"))
        .area(egui::Modal::default_area(Id::unique("link-box")).anchor(Align2::CENTER_TOP, vec2(0.0, 100.0)))
        .backdrop_color(Color32::from_black_alpha(40))
        .frame(
            Frame::new()
                .fill(p.surface)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(18)),
        )
        .show(ctx, |ui| choice = contents(ui, &mut state, p));
    let mut link = state.link.clone();
    match choice {
        Some(Choice::Save) => app.format(Format::Link(link)),
        Some(Choice::Remove) => {
            link.address.clear();
            app.format(Format::Link(link));
        }
        Some(Choice::Cancel) => {}
        None if modal.should_close() => {}
        None => app.link_box = Some(state),
    }
}

fn contents(ui: &mut Ui, state: &mut LinkBox, p: &Palette) -> Option<Choice> {
    ui.set_width(WIDTH);
    let title = if state.is_change { "Change link" } else { "Insert link" };
    ui.label(RichText::new(title).font(theme::bold(16.0)).color(p.text));
    let mut choice = None;
    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) && !state.link.address.trim().is_empty() {
        choice = Some(Choice::Save);
    }
    let text = field(ui, "Text", &mut state.link.text, p);
    let address = field(ui, "Address", &mut state.link.address, p);
    if std::mem::take(&mut state.is_new) {
        // The address is what is missing, unless there is no text for the link yet.
        let first = if state.link.text.is_empty() { text } else { address };
        first.request_focus();
    }
    ui.label(RichText::new("A web page, an e-mail address, or a file.").color(p.text_weak));
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let save = if state.is_change { "Save link" } else { "Insert" };
        let has_address = !state.link.address.trim().is_empty();
        ui.add_enabled_ui(has_address, |ui| {
            if button(ui, save, Kind::Primary).clicked() {
                choice = Some(Choice::Save);
            }
        });
        if button(ui, "Cancel", Kind::Secondary).clicked() {
            choice = Some(Choice::Cancel);
        }
        if state.is_change && button(ui, "Remove link", Kind::Secondary).clicked() {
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
