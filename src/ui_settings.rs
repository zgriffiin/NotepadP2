//! The settings window: a few choices, each applied at once.

use crate::app::{App, Front};
use crate::commands::{BASE, CTRL, Command, key};
use crate::settings::{PrintFooter, TabsAt, Theme};
use crate::theme::{self, Palette, icon};
use crate::widgets::{choices, icon_button, in_front, switch};
use eframe::egui::{self, Align, Align2, FontId, Key, Layout, Rect, RichText, Sense, Ui, vec2};

/// The width of the names.
const NAMES: f32 = 138.0;

pub const COMMANDS: &[Command] = &[Command {
    name: "Settings",
    keys: &[key(CTRL, Key::Comma)],
    words: "options preferences theme dark light font text size wrap tabs line numbers print footer page number file name check for updates new version",
    run: |app, _| app.toggle(Front::Settings(false)),
    ..BASE
}];

pub fn settings(app: &mut App, ctx: &egui::Context, p: &Palette) {
    let Some(Front::Settings(drawn)) = &mut app.front else {
        return;
    };
    let first = !std::mem::replace(drawn, true);
    let (closed, close) = in_front(ctx, "settings", 436.0, p, |ui| contents(app, ui, first, p));
    if closed || close {
        app.front = None;
    }
}

/// Draws the window. Returns true when its close button was clicked.
fn contents(app: &mut App, ui: &mut Ui, first: bool, p: &Palette) -> bool {
    ui.spacing_mut().item_spacing.y = if ui.ctx().content_rect().height() < 420.0 {
        1.0
    } else {
        4.0
    };
    let corner = Rect::from_min_size(ui.max_rect().right_top() - vec2(32.0, 0.0), vec2(32.0, 32.0));
    row(ui, |ui| {
        ui.add_space(8.0);
        ui.label(RichText::new("Settings").font(theme::bold(16.0)).color(p.text));
    });
    let now = app.settings.clone();
    option(ui, "Tabs", |ui| {
        let all = [("Right", TabsAt::Right), ("Top", TabsAt::Top)];
        let (at, chosen) = choices(ui, "Tabs", &all, now.tabs_at);
        if first {
            // The keyboard and a screen reader start here.
            ui.memory_mut(|m| m.request_focus(chosen));
        }
        if let Some(at) = at {
            app.change_settings(|s| s.tabs_at = at);
        }
    });
    option(ui, "Theme", |ui| {
        let all = [
            ("Light", Theme::Light),
            ("Dark", Theme::Dark),
            ("Same as Windows", Theme::System),
        ];
        if let Some(theme) = choices(ui, "Theme", &all, now.theme).0 {
            app.set_theme(ui.ctx(), theme);
        }
    });
    option(ui, "Text size", |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if icon_button(ui, icon::MINUS, "Smaller text").clicked() {
            app.step_text_size(-1.0);
        }
        ui.allocate_ui_with_layout(
            vec2(28.0, 32.0),
            Layout::centered_and_justified(egui::Direction::TopDown),
            |ui| {
                let size = format!("{:.0}", now.text_size());
                let label = ui.label(RichText::new(&size).color(p.text));
                label.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("Text size: {size}")));
            },
        );
        if icon_button(ui, icon::PLUS, "Larger text").clicked() {
            app.step_text_size(1.0);
        }
    });
    for (name, on, change) in [
        (
            "Wrap long lines",
            now.wrap,
            (|s| &mut s.wrap) as fn(&mut crate::settings::Settings) -> &mut bool,
        ),
        ("Show line numbers", now.line_numbers, |s| &mut s.line_numbers),
    ] {
        option(ui, name, |ui| {
            if switch(ui, name, on).clicked() {
                app.change_settings(|s| *change(s) = !on);
            }
        });
    }
    option(ui, "Print footer", |ui| {
        let all = [
            ("File name and page", PrintFooter::NameAndPage),
            ("Page only", PrintFooter::Page),
            ("None", PrintFooter::Nothing),
        ];
        if let Some(footer) = choices(ui, "Print footer", &all, now.print_footer).0 {
            app.change_settings(|s| s.print_footer = footer);
        }
    });
    option(ui, "Check for updates", |ui| {
        if switch(ui, "Check for updates when NotepadP2 starts", now.update_check).clicked() {
            app.change_settings(|s| s.update_check = !now.update_check);
            if now.update_check {
                app.updates.dismiss();
            }
        }
        ui.label(RichText::new("Each time NotepadP2 starts").color(p.text_weak));
    });
    ui.add_space(4.0);
    let builder = egui::UiBuilder::new().max_rect(corner);
    ui.scope_builder(builder, |ui| icon_button(ui, icon::CLOSE, "Close settings").clicked())
        .inner
}

fn row(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    // The smallest window shows all rows.
    let height = if ui.ctx().content_rect().height() < 420.0 {
        32.0
    } else {
        38.0
    };
    let size = vec2(ui.available_width(), height);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), contents);
}

/// A row with a name, and what changes it beside the names.
fn option(ui: &mut Ui, name: &str, control: impl FnOnce(&mut Ui)) {
    row(ui, |ui| {
        ui.add_space(8.0);
        // Only painted, because the control says this name to a screen reader.
        let (rect, _) = ui.allocate_exact_size(vec2(NAMES - 8.0, ui.available_height()), Sense::hover());
        let color = ui.visuals().text_color();
        ui.painter().text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(14.0),
            color,
        );
        control(ui);
    });
}
