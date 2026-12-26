//! The window: the bar with the tabs, and the text.

use crate::app::App;
use crate::theme::{self, Palette};
use crate::view::Options;
use crate::widgets::{Kind, button};
use crate::{commands, ui_commands, ui_problem, ui_tabs};
use eframe::egui::{self, Align2, CornerRadius, Frame, Id, Margin, RichText, Stroke, Ui, ViewportCommand, vec2};

/// How long a message that is not a problem stays, in seconds.
const MESSAGE_TIME: f64 = 5.0;
/// The same for one about the text in view, which goes away by itself when the text changes.
const LONG_TIME: f64 = 15.0;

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
        self.finish_file_work();
        commands::shortcuts(self, ctx);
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
                let options = Options {
                    size: self.settings.text_size(),
                    wrap: self.settings.wrap,
                    blocked: self.dialog_open(),
                    foot: if self.problem().is_some() {
                        ui_problem::ROOM
                    } else {
                        0.0
                    },
                };
                let room = ui.available_rect_before_wrap();
                let tab = self.tab_mut();
                tab.view.show(ui, &mut tab.doc, options);
                self.follow_structure(&ctx);
                ui_problem::problem(self, ui, room, &p);
            });
        ui_commands::commands_box(self, &ctx, &p);
        message(self, &ctx, &p);
        self.do_later(&ctx);
        let title = format!("{} – NotepadP2", self.tab().title());
        ctx.send_viewport_cmd(ViewportCommand::Title(title));
    }
}

/// The room for the buttons beside a message, and for the space around it.
const BESIDE: f32 = 260.0;

/// The message over the foot of the window.
fn message(app: &mut App, ctx: &egui::Context, p: &Palette) {
    let in_view = (app.tab().id, app.tab().doc.version());
    let Some(message) = &mut app.message else { return };
    let now = ctx.input(|i| i.time);
    let time = if message.about.is_some() {
        LONG_TIME
    } else {
        MESSAGE_TIME
    };
    let until = *message.until.get_or_insert(now + time);
    let is_over = message.about.is_some_and(|about| about != in_view);
    let mut close = is_over || (!message.is_problem && now >= until);
    let mut accepted = false;
    egui::Area::new(Id::unique("message"))
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -20.0))
        .show(ctx, |ui| {
            Frame::new()
                .fill(p.surface)
                .stroke(Stroke::new(1.0, if message.is_problem { p.danger } else { p.border }))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        // The buttons keep their room beside the text.
                        let width = (ctx.content_rect().width() - BESIDE).max(120.0);
                        ui.scope(|ui| {
                            ui.set_max_width(width);
                            ui.add(egui::Label::new(RichText::new(&message.text).color(p.text)).wrap());
                        });
                        if let Some((label, _)) = &message.action {
                            accepted = button(ui, label, Kind::Secondary).clicked();
                        }
                        let can_dismiss = message.is_problem || message.about.is_some();
                        close |= can_dismiss && button(ui, "Dismiss", Kind::Secondary).clicked();
                    });
                });
        });
    if accepted {
        let action = app.message.take().and_then(|message| message.action);
        app.later.extend(action.map(|(_, action)| action));
    } else if close {
        app.message = None;
    } else if !message.is_problem {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((until - now).max(0.01)));
    }
}
