//! The bar above the text that says when something is up with the file of the tab. It does not
//! take the keyboard, because files change while the user types.

use crate::app::App;
use crate::app::outside::Differs;
use crate::commands::Command;
use crate::encoding::Problem;
use crate::theme::Palette;
use crate::widgets::{Kind, button};
use crate::{app, commands};
use eframe::egui::{Frame, Label, Margin, RichText, Ui};

pub fn notice(app: &mut App, ui: &mut Ui, p: &Palette) {
    let Some((text, choices)) = message(app) else { return };
    let mut chosen = None;
    Frame::new()
        .fill(p.accent_soft)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.add(Label::new(RichText::new(text).color(p.text)).wrap());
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
fn message(app: &App) -> Option<(&'static str, Choices)> {
    let tab = app.tab();
    let command = |name: &str| commands::all().find(|c| c.name == name);
    let text = match &tab.outside.news {
        Some(Differs::Changed(_)) => {
            let choices = app::outside::COMMANDS.iter().map(|c| (c.name, c)).collect();
            let text = "Another program changed this file, and you have unsaved changes. \
                        If you load the new version, Undo brings yours back.";
            return Some((text, choices));
        }
        Some(Differs::Gone { .. }) => {
            let save = command("Save").filter(|_| !tab.doc.read_only);
            let text = "This file was deleted, moved or renamed. Its text is still here.";
            return Some((text, save.map(|c| ("Save it again", c)).into_iter().collect()));
        }
        None => match tab.outside.base.as_ref().filter(|_| tab.doc.read_only)?.problem? {
            Problem::NotText => "This file isn't text, so it is read-only here.",
            Problem::Unreadable => {
                "Parts of this file can't be read as text. It is read-only here, because saving would lose those parts."
            }
        },
    };
    Some((text, Vec::new()))
}
