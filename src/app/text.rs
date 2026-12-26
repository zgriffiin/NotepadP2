//! Commands for the text in view.

use super::App;
use crate::commands::{BASE, CTRL, CTRL_SHIFT, Command, Menu, key};
use crate::doc::Selection;
use eframe::egui::{Key, ViewportCommand};

const HAS_SELECTION: fn(&App) -> bool = |app| !app.tab().doc.selection().is_empty();

pub const COMMANDS: &[Command] = &[
    Command {
        name: "Undo",
        keys: &[key(CTRL, Key::Z)],
        when: |app| app.tab().doc.can_undo(),
        run: |app, _| {
            app.tab_mut().doc.undo();
            app.tab_mut().view.reveal_caret();
        },
        ..BASE
    },
    Command {
        name: "Redo",
        keys: &[key(CTRL, Key::Y), key(CTRL_SHIFT, Key::Z)],
        when: |app| app.tab().doc.can_redo(),
        run: |app, _| {
            app.tab_mut().doc.redo();
            app.tab_mut().view.reveal_caret();
        },
        ..BASE
    },
    // The text area does the next four itself when their shortcuts are pressed.
    Command {
        name: "Cut",
        keys: &[key(CTRL, Key::X)],
        words: "clipboard",
        when: HAS_SELECTION,
        menu: Menu::Text,
        run: |app, ctx| {
            let tab = app.tab_mut();
            tab.view.cut(ctx, &mut tab.doc);
        },
        ..BASE
    },
    Command {
        name: "Copy",
        keys: &[key(CTRL, Key::C)],
        words: "clipboard",
        when: HAS_SELECTION,
        menu: Menu::Text,
        run: |app, ctx| {
            let tab = app.tab_mut();
            tab.view.copy(ctx, &tab.doc);
        },
        ..BASE
    },
    Command {
        name: "Paste",
        keys: &[key(CTRL, Key::V)],
        words: "clipboard insert",
        menu: Menu::Text,
        // The window reads the clipboard and gives the text to what has the keyboard, which is
        // the text area once the menu or the commands box is closed.
        run: |_, ctx| ctx.send_viewport_cmd(ViewportCommand::RequestPaste),
        ..BASE
    },
    Command {
        name: "Select all",
        keys: &[key(CTRL, Key::A)],
        when: |app| !app.tab().doc.is_empty(),
        menu: Menu::Text,
        run: |app, _| {
            let doc = &mut app.tab_mut().doc;
            doc.select(Selection::new(0, doc.len()));
        },
        ..BASE
    },
];
