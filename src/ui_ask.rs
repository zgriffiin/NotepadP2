//! Questions in front of the window, such as "Save changes?". They are asked one after another.

use crate::app::{App, Later};
use crate::theme::{self, Palette};
use crate::widgets::{Kind, button};
use eframe::egui::{self, CornerRadius, Frame, Id, Margin, RichText, Stroke};

const WIDTH: f32 = 420.0;

pub struct Question {
    pub title: String,
    /// What the user needs to know to choose.
    pub text: String,
    /// The first is what most people want: Enter chooses it. Esc chooses the last.
    pub choices: Vec<Choice>,
}

pub struct Choice {
    label: &'static str,
    run: Later,
}

impl Choice {
    pub fn new(label: &'static str, run: impl FnOnce(&mut App, &egui::Context) + 'static) -> Self {
        Self {
            label,
            run: Box::new(run),
        }
    }
}

impl App {
    /// Asks a question, after those that are open already. What else is in front of the text
    /// closes, because only one of them can have the keyboard.
    pub fn ask(&mut self, question: Question) {
        self.front = None;
        self.menu = None;
        self.questions.push_back(question);
    }
}

/// Shows the first question.
pub fn question(app: &mut App, ctx: &egui::Context, p: &Palette) {
    let Some(question) = app.questions.front() else { return };
    let mut chosen = None;
    let modal = egui::Modal::new(Id::unique("question"))
        .backdrop_color(egui::Color32::from_black_alpha(40))
        .frame(
            Frame::new()
                .fill(p.surface)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(20)),
        )
        .show(ctx, |ui| {
            ui.set_width(WIDTH);
            ui.label(RichText::new(&question.title).font(theme::bold(16.0)).color(p.text));
            ui.label(RichText::new(&question.text).color(p.text));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let kind = |index| if index == 0 { Kind::Primary } else { Kind::Secondary };
                let labels = question.choices.iter().map(|c| c.label).enumerate();
                let buttons: Vec<_> = labels.map(|(i, label)| button(ui, label, kind(i))).collect();
                chosen = buttons.iter().position(egui::Response::clicked);
                // The keyboard goes from the text to the first button.
                if !buttons.iter().any(egui::Response::has_focus) {
                    buttons[0].request_focus();
                }
            });
        });
    if modal.is_top_modal && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        chosen = question.choices.len().checked_sub(1);
    }
    if let Some(index) = chosen
        && let Some(mut question) = app.questions.pop_front()
    {
        // The next question starts at its own first button.
        ctx.memory_mut(|m| m.focused().inspect(|id| m.surrender_focus(*id)));
        let run = question.choices.swap_remove(index).run;
        app.later(run);
    }
}
