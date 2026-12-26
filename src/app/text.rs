//! Commands for the text in view.

use crate::commands::{CTRL, CTRL_SHIFT, Command, key};
use eframe::egui::Key;

pub const COMMANDS: &[Command] = &[
    Command {
        name: "Undo",
        keys: &[key(CTRL, Key::Z)],
        when: |app| app.tab().doc.can_undo() && !app.find.has_undo,
        run: |app, _| {
            app.tab_mut().doc.undo();
            app.tab_mut().view.reveal_caret();
        },
    },
    Command {
        name: "Redo",
        keys: &[key(CTRL, Key::Y), key(CTRL_SHIFT, Key::Z)],
        when: |app| app.tab().doc.can_redo() && !app.find.has_undo,
        run: |app, _| {
            app.tab_mut().doc.redo();
            app.tab_mut().view.reveal_caret();
        },
    },
];
