//! The window: the bar with the tabs, and the text.

use crate::app::App;
use crate::theme::{self, Palette};
use crate::view::Options;
use crate::widgets::{Kind, button};
use crate::{commands, ui_ask, ui_commands, ui_notice, ui_tabs};
use eframe::egui::accesskit::Live;
use eframe::egui::{self, Align2, CornerRadius, Frame, Id, Key, Margin, RichText, Stroke, Ui, ViewportCommand, vec2};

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
        // A question waits for its answer.
        if self.questions.is_empty() {
            commands::shortcuts(self, ctx);
        }
        self.keep_session(ctx);
        let zoom = ctx.input(|i| i.zoom_delta());
        if zoom != 1.0 {
            self.zoom_by(zoom);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let p = theme::palette(ui);
        let ctx = ui.ctx().clone();
        // Esc closes a message when nothing in front of the window takes it.
        let esc = !self.dialog_open() && ctx.input(|i| i.key_pressed(Key::Escape));
        ui_tabs::tabs(self, ui, &p);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.surface))
            .show(ui, |ui| {
                ui_notice::notice(self, ui, &p);
                let options = Options {
                    size: self.settings.text_size(),
                    wrap: self.settings.wrap,
                    blocked: self.dialog_open(),
                };
                if self.tab().loading.is_some() {
                    return ui_ask::loading(self, ui, &p);
                }
                let tab = self.tab_mut();
                tab.view.show(ui, &mut tab.doc, options);
            });
        ui_commands::commands_box(self, &ctx, &p);
        ui_ask::question(self, &ctx, &p);
        message(self, &ctx, &p, esc);
        self.do_later(&ctx);
        let title = format!("{} – NotepadP2", self.tab().title());
        // Setting it asks for another frame, so it is set only when it is another one.
        if self.window_title != title {
            self.window_title.clone_from(&title);
            ctx.send_viewport_cmd(ViewportCommand::Title(title));
        }
    }
}

/// The message over the foot of the window.
fn message(app: &mut App, ctx: &egui::Context, p: &Palette, esc: bool) {
    let Some(message) = &mut app.message else { return };
    let now = ctx.input(|i| i.time);
    let width = ctx.content_rect().width();
    let until = *message.until.get_or_insert(now + MESSAGE_TIME);
    let stays = message.is_problem || message.action.is_some();
    let mut close = esc || !stays && now >= until;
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
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            // The rest of the row is for the buttons.
                            ui.set_max_width((width - 300.0).max(200.0));
                            let label = ui.label(RichText::new(&message.text).color(p.text));
                            // A screen reader reads it when it appears.
                            ctx.accesskit_node_builder(label.id, |node| node.set_live(Live::Polite));
                        });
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
    } else if !stays {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((until - now).max(0.01)));
    }
    if let Some(action) = run {
        app.later(move |app, _| action(app));
    }
}
