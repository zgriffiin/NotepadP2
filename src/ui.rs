//! The window: the bar with the tabs, and the text.

use crate::app::App;
use crate::commands::Menu;
use crate::theme::{self, Palette};
use crate::view::Options;
use crate::widgets::{Kind, button, says_itself};
use crate::{
    commands, ui_ask, ui_commands, ui_find, ui_go_to_line, ui_link, ui_menu, ui_notice, ui_problem, ui_settings,
    ui_tabs, ui_update,
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Frame, Id, Key, Margin, Response, RichText, Stroke, Ui, ViewportCommand, vec2,
};
use std::sync::Arc;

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
        self.open_received(ctx);
        self.finish_file_work();
        self.start_ready_update();
        self.watch_files(ctx);
        self.keep_window_place(ctx);
        // A question waits for its answer.
        if self.questions.is_empty() {
            commands::shortcuts(self, ctx);
        }
        self.find_work(ctx);
        self.keep_session(ctx);
        // Escape dismisses what the app says once nothing else is open that it closes.
        if !self.dialog_open() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.problems.is_empty() {
                match &self.message {
                    None if ui_update::offers(self) => self.updates.dismiss(),
                    None => {}
                    Some(_) => drop(self.message.take_if(|message| message.can_dismiss())),
                }
            } else {
                self.dismiss_problems();
            }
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
        ui_find::panel(self, ui, &p);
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
                    foot: if ui_update::shows(self) {
                        ui_update::ROOM
                    } else if self.problem().is_some() {
                        ui_problem::ROOM
                    } else {
                        0.0
                    },
                };
                if self.tab().loading.is_some() {
                    return ui_ask::loading(self, ui, &p);
                }
                let room = ui.available_rect_before_wrap();
                let tab = self.tab_mut();
                let text = tab.view.show(ui, &mut tab.doc, options);
                if let Some(address) = tab.view.take_asked() {
                    self.later(move |app, _| app.open_link(&address));
                }
                text_menu(self, ui, &text);
                self.follow_structure(&ctx);
                ui_problem::problem(self, ui, room, &p);
            });
        ui_menu::menu(self, &ctx, &p);
        ui_commands::commands_box(self, &ctx, &p);
        ui_go_to_line::go_to_line(self, &ctx, &p);
        ui_link::link_box(self, &ctx, &p);
        ui_settings::settings(self, &ctx, &p);
        ui_find::question(self, &ctx, &p);
        ui_ask::question(self, &ctx, &p);
        messages(self, &ctx, &p);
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

/// How many problems show at once, when they fit. The others show when these are dismissed.
const PROBLEMS_SHOWN: usize = 3;

/// What the app says over the foot of the window: what went wrong, and a message above it.
fn messages(app: &mut App, ctx: &egui::Context, p: &Palette) {
    let above = 20.0 + app.find.height;
    let height = problems(app, ctx, p, above);
    message(app, ctx, p, above + height);
    ui_update::update(app, ctx, p, above);
}

/// Shows `contents` in a frame that ends so far above the foot. Returns its height too.
pub fn over_foot<R>(
    ctx: &egui::Context,
    name: &str,
    above: f32,
    border: Color32,
    p: &Palette,
    contents: impl FnOnce(&mut Ui) -> R,
) -> (R, f32) {
    let shown = egui::Area::new(Id::unique(name))
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -above))
        .show(ctx, |ui| {
            Frame::new()
                .fill(p.surface)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| ui.horizontal(contents).inner)
                .inner
        });
    (shown.inner, shown.response.rect.height())
}

/// A text that wraps, with room for so many buttons beside it.
fn wrapped(ui: &Ui, text: &str, buttons: u8, p: &Palette) -> Arc<egui::Galley> {
    let widest = (ui.ctx().content_rect().width() - 60.0).min(640.0) - f32::from(buttons) * 105.0;
    let text = egui::WidgetText::from(RichText::new(text).color(p.text));
    text.into_galley(ui, Some(egui::TextWrapMode::Wrap), widest, egui::TextStyle::Body)
}

/// Shows what went wrong. Returns how much room that takes.
fn problems(app: &mut App, ctx: &egui::Context, p: &Palette, above: f32) -> f32 {
    if app.problems.is_empty() {
        return 0.0;
    }
    // Room for the frame, for the line about the others, and for a message.
    let taken = if app.message.is_some() { 120.0 } else { 60.0 };
    let mut room = ctx.content_rect().height() - above - taken;
    let mut shown = 0;
    let (dismissed, height) = over_foot(ctx, "problems", above, p.danger, p, |ui| {
        ui.vertical(|ui| {
            for problem in app.problems.iter().take(PROBLEMS_SHOWN) {
                let text = wrapped(ui, &problem.text, 1, p);
                room -= text.size().y + ui.spacing().item_spacing.y;
                // One shows always, or it could not be dismissed.
                if shown > 0 && room <= 0.0 {
                    break;
                }
                says_itself(&ui.label(text));
                shown += 1;
            }
            let more = match app.problems.len() - shown {
                0 => return,
                1 => "Dismiss to see 1 more problem.".into(),
                more => format!("Dismiss to see {more} more problems."),
            };
            says_itself(&ui.label(wrapped(ui, &more, 1, p)));
        });
        button(ui, "Dismiss", Kind::Secondary).clicked()
    });
    if dismissed {
        // Those of the last frame: the user has not seen one that is new in this frame.
        app.dismiss_problems();
        ctx.request_repaint();
    } else {
        for (i, problem) in app.problems.iter_mut().enumerate() {
            problem.is_shown = i < shown;
        }
    }
    height + 8.0
}

fn message(app: &mut App, ctx: &egui::Context, p: &Palette, above: f32) {
    let in_view = (app.tab().id, app.tab().doc.version());
    let Some(message) = &mut app.message else { return };
    // An offer can wait. It would hide problems in a small window.
    if message.is_offer() && !app.problems.is_empty() {
        return;
    }
    let now = ctx.input(|i| i.time);
    let time = if message.about.is_some() {
        LONG_TIME
    } else {
        MESSAGE_TIME
    };
    let until = *message.until.get_or_insert(now + time);
    let is_over = message.about.is_some_and(|about| about != in_view);
    let stays = message.is_offer();
    let mut close = is_over || (!stays && now >= until);
    let mut accepted = false;
    over_foot(ctx, "message", above, p.border, p, |ui| {
        // A long message wraps, and its buttons stay beside it.
        let can_dismiss = message.can_dismiss();
        let buttons = u8::from(can_dismiss) + u8::from(message.action.is_some());
        says_itself(&ui.label(wrapped(ui, &message.text, buttons, p)));
        let (accept, dismiss) = if message.is_offer() {
            (Kind::Primary, "Not now")
        } else {
            (Kind::Secondary, "Dismiss")
        };
        if let Some((label, _)) = &message.action {
            accepted = button(ui, label, accept).clicked();
        }
        close |= can_dismiss && button(ui, dismiss, Kind::Secondary).clicked();
    });
    if accepted {
        let action = app.message.take().and_then(|message| message.action);
        app.later.extend(action.map(|(_, action)| action));
    } else if close {
        app.message = None;
        // This frame still shows it.
        ctx.request_repaint();
    } else if !stays {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((until - now).max(0.01)));
    }
}
