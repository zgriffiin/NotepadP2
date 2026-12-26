//! The one bar of the window: the tabs with a few buttons, on the right or at the top.

use crate::app::{App, Tab};
use crate::settings::TabsAt;
use crate::theme::{self, Palette, icon};
use crate::ui_commands;
use crate::widgets::{icon_button, one_line};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Id, Layout, Margin, Rect, Sense, Stroke, Ui, Vec2,
    WidgetInfo, pos2, vec2,
};
use egui::scroll_area::ScrollBarVisibility;

const HEIGHT: f32 = 32.0;
const WIDEST_TAB: f32 = 200.0;
const NARROWEST_TAB: f32 = 110.0;
/// The room for the four buttons.
const BUTTONS: f32 = 4.0 * 34.0;

pub fn tabs(app: &mut App, ui: &mut Ui, p: &Palette) {
    let frame = Frame::new()
        .fill(p.bg)
        .inner_margin(Margin::same(6))
        .stroke(Stroke::new(1.0, p.border));
    match app.settings.tabs_at {
        TabsAt::Right => {
            egui::Panel::right("tabs-right")
                .resizable(true)
                .default_size(220.0)
                .size_range(150.0..=420.0)
                .frame(frame)
                .show(ui, |ui| {
                    ui.horizontal(|ui| buttons(app, ui));
                    ui.add_space(2.0);
                    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                        let size = vec2(ui.available_width(), HEIGHT);
                        tab_list(app, ui, p, size);
                    });
                });
        }
        TabsAt::Top => {
            egui::Panel::top("tabs-top").frame(frame).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let room = ui.available_width() - BUTTONS;
                    let width = (room / app.tabs.len() as f32 - 2.0).clamp(NARROWEST_TAB, WIDEST_TAB);
                    egui::ScrollArea::horizontal()
                        .max_width(room)
                        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| tab_list(app, ui, p, vec2(width, HEIGHT)));
                        });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.allocate_ui_with_layout(vec2(BUTTONS, HEIGHT), Layout::left_to_right(Align::Center), |ui| {
                            buttons(app, ui)
                        });
                    });
                });
            });
        }
    }
}

fn buttons(app: &mut App, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.x = 2.0;
    if icon_button(ui, icon::NEW, "New note (Ctrl+N)", true).clicked() {
        app.later(|app, _| app.new_note());
    }
    if icon_button(ui, icon::OPEN, "Open file (Ctrl+O)", true).clicked() {
        app.later(|app, _| app.ask_open());
    }
    if icon_button(ui, icon::SAVE, "Save (Ctrl+S)", true).clicked() {
        app.later(|app, _| app.save(false));
    }
    ui_commands::button(app, ui);
}

fn tab_list(app: &mut App, ui: &mut Ui, p: &Palette, size: Vec2) {
    ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
    let shown = app.tab().id;
    let reveal = ui.data_mut(|d| {
        let key = Id::unique("tab-in-view");
        let before = d.get_temp::<u64>(key);
        d.insert_temp(key, shown);
        before != Some(shown)
    });
    let (mut open, mut close) = (None, None);
    for tab in &app.tabs {
        let active = tab.id == shown;
        let (response, closed) = tab_button(ui, p, tab, active, size);
        if active && reveal {
            response.scroll_to_me(None);
        }
        if closed || response.middle_clicked() {
            close = Some(tab.id);
        } else if response.clicked() {
            open = Some(tab.id);
        }
    }
    if let Some(id) = open {
        app.later(move |app, _| app.activate(id));
    }
    if let Some(id) = close {
        app.later(move |app, _| app.close_tab(id));
    }
}

/// Draws a tab. Returns true with its response when its close button was clicked.
fn tab_button(ui: &mut Ui, p: &Palette, tab: &Tab, active: bool, size: Vec2) -> (egui::Response, bool) {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let title = tab.title();
    let unsaved = tab.path.is_some() && tab.doc.is_modified();
    let label = if unsaved {
        format!("{title} (unsaved changes)")
    } else {
        title.clone()
    };
    response.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, active, &label));
    let hot = response.contains_pointer();
    let fill = match (active, hot) {
        (true, _) => p.accent_soft,
        (false, true) => p.surface_hover,
        (false, false) => Color32::TRANSPARENT,
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(6), fill);
    let close_rect = Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), vec2(22.0, 22.0));
    let color = if active { p.text } else { p.text_weak };
    let width = close_rect.left() - rect.left() - 14.0;
    let name = one_line(ui, &title, FontId::proportional(13.0), color, width);
    painter.galley(
        pos2(rect.left() + 10.0, rect.center().y - name.size().y / 2.0),
        name,
        color,
    );

    let close = ui.interact(close_rect, ui.scope_id().with(("close", tab.id)), Sense::click());
    close.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, format!("Close {title}")));
    if hot || active || close.has_focus() {
        if close.hovered() || close.has_focus() {
            ui.painter().rect_filled(close_rect, CornerRadius::same(5), p.border);
        }
        let font = theme::icons(10.0);
        ui.painter().text(
            close_rect.center(),
            Align2::CENTER_CENTER,
            icon::CLOSE,
            font,
            p.text_weak,
        );
    } else if unsaved {
        ui.painter().circle_filled(close_rect.center(), 3.5, p.accent);
    }
    let closed = close.on_hover_text("Close (Ctrl+W)").clicked();
    let full = tab.path.as_ref().map_or(title, |path| path.display().to_string());
    (response.on_hover_text(full), closed)
}
