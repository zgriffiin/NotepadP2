//! The window: the bar with the tabs, and the text.

use crate::app::App;
use crate::commands::Menu;
use crate::theme::{self, Palette};
use crate::view::Options;
use crate::widgets::{Kind, button, says_itself};
use crate::{commands, ui_ask, ui_commands, ui_go_to_line, ui_menu, ui_notice, ui_settings, ui_tabs};
use eframe::egui::{
    self, Align2, CornerRadius, Frame, Id, Key, Margin, Response, RichText, Stroke, Ui, ViewportCommand, vec2,
};

/// How long a message that is not a problem stays, in seconds.
const MESSAGE_TIME: f64 = 5.0;

impl eframe::App for App {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // eframe shows the window only after the first frame, so the limit is in place before then.
        if ctx.cumulative_frame_nr() == 0 {
            crate::window_limit::limit(frame, ctx.input(|i| i.max_texture_side));
        }
        let dropped: Vec<_> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        self.open(dropped);
        self.open_received(ctx);
        self.finish_file_work();
        self.watch_files(ctx);
        self.keep_window_place(ctx);
        // A question waits for its answer.
        if self.questions.is_empty() {
            commands::shortcuts(self, ctx);
        }
        self.keep_session(ctx);
        // Escape closes a message once nothing else is open that it closes.
        if !self.dialog_open() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.message = None;
        }
        let zoom = ctx.input(|i| i.zoom_delta());
        if zoom != 1.0 {
            self.zoom_by(zoom);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let p = theme::palette(ui);
        let ctx = ui.ctx().clone();
        ui_tabs::tabs(self, ui, &p);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.surface))
            .show(ui, |ui| {
                ui_notice::notice(self, ui, &p);
                // A click beside an open menu closes it and goes to the text as well.
                let clicks = ui.input(|i| i.pointer.any_down() || i.pointer.any_released());
                let options = Options {
                    size: self.settings.text_size(),
                    wrap: self.settings.wrap,
                    line_numbers: self.settings.line_numbers,
                    blocked: self.dialog_open() && !(self.menu.is_some() && clicks),
                };
                if self.tab().loading.is_some() {
                    return ui_ask::loading(self, ui, &p);
                }
                let tab = self.tab_mut();
                let text = tab.view.show(ui, &mut tab.doc, options);
                text_menu(self, ui, &text);
            });
        ui_menu::menu(self, &ctx, &p);
        ui_commands::commands_box(self, &ctx, &p);
        ui_go_to_line::go_to_line(self, &ctx, &p);
        ui_settings::settings(self, &ctx, &p);
        ui_ask::question(self, &ctx, &p);
        message(self, &ctx, &p);
        self.do_later(&ctx);
        let title = format!("{} – NotepadP2", self.tab().title());
        // Each command to the window asks for another frame, so it is sent only when needed.
        if self.window_title != title {
            self.window_title.clone_from(&title);
            ctx.send_viewport_cmd(ViewportCommand::Title(title));
        }
    }
}

/// Opens the right-click menu of the text, at the pointer or, from the keyboard, at the caret.
fn text_menu(app: &mut App, ui: &Ui, text: &Response) {
    let clicked = text.interact_pointer_pos().filter(|_| text.secondary_clicked());
    if let Some(at) = clicked {
        app.later(move |app, ctx| app.open_menu(ctx, Menu::Text, at, false));
    } else if text.has_focus() && ui_menu::key_pressed(ui) {
        let caret = ui.output(|o| o.ime.as_ref().map(|ime| ime.cursor_rect.left_bottom()));
        let at = caret.unwrap_or(text.rect.left_top());
        app.later(move |app, ctx| app.open_menu(ctx, Menu::Text, at, true));
    }
}

/// The message over the foot of the window.
fn message(app: &mut App, ctx: &egui::Context, p: &Palette) {
    let Some(message) = &mut app.message else { return };
    let now = ctx.input(|i| i.time);
    let until = *message.until.get_or_insert(now + MESSAGE_TIME);
    let stays = message.is_problem || message.action.is_some();
    let mut close = !stays && now >= until;
    let mut run = None;
    egui::Area::new(Id::unique("message"))
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -20.0))
        .show(ctx, |ui| {
            Frame::new()
                .fill(p.surface)
                .stroke(Stroke::new(1.0, if message.is_problem { p.danger } else { p.border }))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    // A long message wraps, and its button stays beside it.
                    let button_width = match (message.action, message.is_problem) {
                        (Some(_), _) => 210.0,
                        (None, true) => 100.0,
                        (None, false) => 0.0,
                    };
                    let widest = (ctx.content_rect().width() - 60.0).min(640.0) - button_width;
                    let text = egui::WidgetText::from(RichText::new(&message.text).color(p.text));
                    let text = text.into_galley(ui, Some(egui::TextWrapMode::Wrap), widest, egui::TextStyle::Body);
                    ui.horizontal(|ui| {
                        let label = ui.label(text);
                        says_itself(&label);
                        if let Some((label, action)) = message.action {
                            run = button(ui, label, Kind::Primary).clicked().then_some(action);
                            close |= run.is_some() | button(ui, "Not now", Kind::Secondary).clicked();
                        }
                        close |= message.is_problem && button(ui, "Dismiss", Kind::Secondary).clicked();
                    });
                });
        });
    if close {
        app.message = None;
        // This frame still shows it.
        ctx.request_repaint();
    } else if !stays {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((until - now).max(0.01)));
    }
    if let Some(action) = run {
        app.later(move |app, _| action(app));
    }
}
