//! Everything the app can do, by name. The commands box lists them all, and the keyboard
//! shortcuts come from here, so a feature is one entry in a list and needs no button.

use crate::app::{App, Later};
use eframe::egui::{Context, Key, KeyboardShortcut, Modifiers};

pub struct Command {
    /// What it does, as the commands box shows it.
    pub name: &'static str,
    /// Its shortcuts. The commands box shows the first.
    pub keys: &'static [KeyboardShortcut],
    /// True when it can be used now. Other commands are not listed.
    pub when: fn(&App) -> bool,
    pub run: fn(&mut App, &Context),
}

/// Something to do whose name is only known while the app runs, such as opening a recent file.
/// The commands box lists these after the commands.
pub struct Entry {
    pub name: String,
    /// Tells entries with the same name apart, such as the folder of a file.
    pub detail: String,
    pub run: Later,
}

/// All entries that can be used now.
pub fn entries(app: &App) -> Vec<Entry> {
    crate::app::recent::entries(app)
}

pub const CTRL: Modifiers = Modifiers::COMMAND;
pub const CTRL_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

pub const fn key(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

/// For `when`: at any time.
pub const ALWAYS: fn(&App) -> bool = |_| true;

/// All commands, in the order the commands box lists them. A feature adds its own list.
pub fn all() -> impl Iterator<Item = &'static Command> {
    [
        crate::app::files::COMMANDS,
        crate::app::outside::COMMANDS,
        crate::app::tabs::COMMANDS,
        crate::app::import::COMMANDS,
        crate::app::text::COMMANDS,
        crate::app::look::COMMANDS,
        crate::ui_commands::COMMANDS,
    ]
    .into_iter()
    .flatten()
}

/// Runs the commands whose shortcuts were pressed.
pub fn shortcuts(app: &mut App, ctx: &Context) {
    let keys = |c: &'static Command| c.keys.iter().map(move |k| (k, c));
    let mut shortcuts: Vec<(&KeyboardShortcut, &Command)> = all().flat_map(keys).collect();
    // Ctrl+Shift+S also matches Ctrl+S, so the shortcuts with more keys go first.
    shortcuts.sort_by_key(|(k, _)| !(k.modifiers.shift || k.modifiers.alt));
    for (keys, command) in shortcuts {
        if (command.when)(app) && ctx.input_mut(|i| i.consume_shortcut(keys)) {
            (command.run)(app, ctx);
        }
    }
}
