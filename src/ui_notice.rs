//! The bar above the text that says when something is up with the file of the tab. It does not
//! take the keyboard, because files change while the user types.

use crate::app::App;
use crate::app::outside::Differs;
use crate::commands::Command;
use crate::encoding::Problem;
use crate::theme::Palette;
use crate::widgets::{Kind, button};
use crate::{app, commands};
use eframe::egui::{self, Frame, Label, Margin, RichText, Ui};

pub fn notice(app: &mut App, ui: &mut Ui, p: &Palette) {
    let Some((text, choices)) = message(app) else { return };
    let mut chosen = None;
    Frame::new()
        .fill(p.accent_soft)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let label = ui.add(Label::new(RichText::new(text).color(p.text)).wrap());
                // A screen reader says it without going there.
                ui.ctx()
                    .accesskit_node_builder(label.id, |node| node.set_live(egui::accesskit::Live::Polite));
                for (label, command) in choices {
                    if button(ui, label, Kind::Secondary).clicked() {
                        chosen = Some(command);
                    }
                }
            });
        });
    if let Some(command) = chosen {
        app.later(move |app, ctx| (command.run)(app, ctx));
    }
}

type Choices = Vec<(&'static str, &'static Command)>;

/// What to say about the file of the tab in view, and the buttons for it.
fn message(app: &App) -> Option<(String, Choices)> {
    let tab = app.tab();
    let (name, path) = (tab.title(), tab.path.as_ref()?.display());
    match &tab.outside.news {
        Some(Differs::Changed(new)) => {
            let choices = app::outside::COMMANDS.iter().filter(|c| (c.when)(app));
            let start = format!("Another program changed {name}, and you have unsaved changes.");
            let rest = if new.base.problem.is_some() {
                "The new version can't be read as text, so it can't be loaded here. If you keep yours, it replaces the \
                 new version when you save."
            } else {
                "The new version replaces yours when you load it, and Undo brings yours back. If you keep yours, it \
                 replaces the new version when you save."
            };
            Some((format!("{start} {rest}"), choices.map(|c| (c.name, c)).collect()))
        }
        Some(Differs::Gone { .. }) if tab.doc.read_only => {
            Some((format!("{path} was deleted, moved or renamed."), Vec::new()))
        }
        Some(Differs::Gone { .. }) => {
            let text =
                format!("{path} was deleted, moved or renamed. Its text is kept here, and Save creates it again.");
            let save = commands::all().find(|c| c.name == "Save");
            Some((text, save.map(|c| (c.name, c)).into_iter().collect()))
        }
        None => {
            let base = tab.outside.base.as_ref().filter(|_| tab.doc.read_only)?;
            let text = match base.problem? {
                Problem::NotText => format!("{name} is a binary file, so it is read-only in NotepadP2."),
                Problem::Unreadable => format!(
                    "Parts of {name} can't be read as text. It is read-only, because saving would lose those parts."
                ),
            };
            Some((text, Vec::new()))
        }
    }
}
