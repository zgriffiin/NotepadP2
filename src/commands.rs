//! Everything the app can do, by name. The commands box lists them all, and the keyboard
//! shortcuts and right-click menus come from here, so a feature is one entry in a list and
//! needs no button.

use crate::app::{App, Front, Later};
use eframe::egui::{Context, Event, Key, KeyboardShortcut, Modifiers};

pub struct Command {
    /// What it does, as the commands box shows it.
    pub name: &'static str,
    /// Its shortcuts. The commands box shows the first.
    pub keys: &'static [KeyboardShortcut],
    /// More words that find it in the commands box, such as "font" for the text size. They are
    /// not shown.
    pub words: &'static str,
    /// True when it can be used now. Other commands are not listed.
    pub when: fn(&App) -> bool,
    /// For a choice that is on or off: true while it is on, which shows a check mark.
    pub on: Option<fn(&App) -> bool>,
    /// The right-click menu that offers it as well. A menu stays at about eight entries.
    pub menu: Menu,
    pub run: fn(&mut App, &Context),
}

/// Something to do whose name is only known while the app runs, such as opening a recent file.
/// The commands box lists these after the commands.
pub struct Extra {
    pub name: String,
    /// Tells those with the same name apart, such as the folder of a file.
    pub detail: String,
    pub run: Later,
}

/// All extras that can be used now.
pub fn extras(app: &App) -> Vec<Extra> {
    crate::app::recent::extras(app)
}
/// The right-click menus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    No,
    /// On the text.
    Text,
    /// On a tab. It is the tab in view, because a right-click shows the tab.
    Tab,
}

/// What a command has when it does not say otherwise: `Command { name: …, run: …, ..BASE }`.
pub const BASE: Command = Command {
    name: "",
    keys: &[],
    words: "",
    when: ALWAYS,
    on: None,
    menu: Menu::No,
    run: |_, _| {},
};

pub const CTRL: Modifiers = Modifiers::COMMAND;
pub const CTRL_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

pub const fn key(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

/// For `when`: at any time.
pub const ALWAYS: fn(&App) -> bool = |_| true;

/// The commands of each feature, in the order the commands box and the menus list them. A
/// feature adds its own list. A menu has a line between two lists.
pub fn groups() -> impl Iterator<Item = &'static [Command]> {
    [
        crate::app::files::COMMANDS,
        crate::app::outside::COMMANDS,
        crate::app::tabs::COMMANDS,
        crate::ui_go_to_line::COMMANDS,
        crate::app::arrange::COMMANDS,
        crate::app::import::COMMANDS,
        crate::app::text::COMMANDS,
        crate::app::markdown::COMMANDS,
        crate::app::find::COMMANDS,
        crate::app::structure::COMMANDS,
        crate::app::print::COMMANDS,
        crate::app::look::COMMANDS,
        crate::app::updates::COMMANDS,
        crate::ui_settings::COMMANDS,
        crate::ui_commands::COMMANDS,
    ]
    .into_iter()
}

pub fn all() -> impl Iterator<Item = &'static Command> {
    groups().flatten()
}

/// Runs the commands whose shortcuts were pressed.
pub fn shortcuts(app: &mut App, ctx: &Context) {
    if matches!(app.front, Some(Front::Link(_))) {
        // What was typed there would be lost, and the text behind it would change.
        return;
    }
    let keys = |c: &'static Command| c.keys.iter().map(move |k| (k, c));
    let mut shortcuts: Vec<(&KeyboardShortcut, &Command)> = all().flat_map(keys).collect();
    // Ctrl+Shift+S also matches Ctrl+S, so the shortcuts with more keys go first.
    shortcuts.sort_by_key(|(k, _)| !(k.modifiers.shift || k.modifiers.alt));
    let in_field = ctx.text_edit_focused() && !app.find.undo_is_for_text;
    for (keys, command) in shortcuts {
        // `when` can take a while, so it is only asked for the keys that are pressed.
        if let Some(held) = held_with(ctx, keys.logical_key)
            && !(held.shift && has_own_with_shift(keys))
            && !belongs_to_field(keys, in_field)
            && (command.when)(app)
            && ctx.input_mut(|i| i.consume_shortcut(keys))
        {
            app.run_shortcut(command, ctx);
        }
    }
}

/// The modifier keys that are held while this key is pressed; `None` when it is not pressed.
fn held_with(ctx: &Context, wanted: Key) -> Option<Modifiers> {
    let held = |event: &Event| match event {
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } if *key == wanted => Some(*modifiers),
        _ => None,
    };
    ctx.input(|i| i.events.iter().find_map(held))
}

/// True for a shortcut without Shift that means something else with Shift, also when that
/// cannot be used now. For others Shift makes no difference: many keyboards need it for "+".
fn has_own_with_shift(keys: &KeyboardShortcut) -> bool {
    let with_shift = key(keys.modifiers.plus(Modifiers::SHIFT), keys.logical_key);
    !keys.modifiers.shift && all().any(|command| command.keys.contains(&with_shift))
}

/// Selecting all and the clipboard belong to what has the keyboard: the text area does them
/// itself. In a text field, such as that of the commands box, undo does too.
fn belongs_to_field(keys: &KeyboardShortcut, in_field: bool) -> bool {
    let only_ctrl = keys.modifiers == CTRL;
    match keys.logical_key {
        Key::A | Key::C | Key::V | Key::X => only_ctrl,
        Key::Y | Key::Z => in_field && keys.modifiers.command,
        _ => false,
    }
}

/// A shortcut as Windows programs write it.
pub fn keys_text(ctx: &Context, keys: &KeyboardShortcut) -> String {
    ctx.format_shortcut(keys)
        .replace("Comma", ",")
        .replace("PageUp", "Page Up")
        .replace("PageDown", "Page Down")
        .replace("OpenBracket", "[")
        .replace("CloseBracket", "]")
}
