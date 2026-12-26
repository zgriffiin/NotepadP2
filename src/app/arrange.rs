//! Commands for one tab in the bar: pin, close, move, and find its file.

use super::App;
use crate::commands::{ALWAYS, BASE, CTRL, CTRL_SHIFT, Command, Menu, key};
use crate::ui_tabs::tab_id;
use eframe::egui::{self, Key, Modifiers};
use std::path::Path;

pub const COMMANDS: &[Command] = &[
    Command {
        name: "Pin tab",
        words: "keep first stick",
        when: |app| !app.tab().pinned,
        menu: Menu::Tab,
        run: |app, _| app.pin(true),
        ..BASE
    },
    Command {
        name: "Unpin tab",
        when: |app| app.tab().pinned,
        menu: Menu::Tab,
        run: |app, _| app.pin(false),
        ..BASE
    },
    Command {
        name: "Close tab",
        keys: &[key(CTRL, Key::W)],
        when: |app| !app.tab().pinned,
        menu: Menu::Tab,
        run: |app, _| app.close_tab(app.tab().id),
        ..BASE
    },
    // Ctrl+W does not close a pinned tab by accident, so this command shows no shortcut.
    Command {
        name: "Close pinned tab",
        when: |app| app.tab().pinned,
        menu: Menu::Tab,
        run: |app, _| app.close_tab(app.tab().id),
        ..BASE
    },
    Command {
        name: "Close other tabs",
        words: "all",
        when: |app| !app.others().is_empty(),
        menu: Menu::Tab,
        run: |app, _| {
            // An empty note does not come back, and a file with unsaved changes asks first, so
            // these do not count.
            let count = |app: &App| app.tabs.iter().filter(|t| !t.is_blank()).count();
            let before = count(app);
            // From the last, so they come back in their order.
            for id in app.others().into_iter().rev() {
                app.close_tab(id);
            }
            match before - count(app) {
                0 => {}
                1 => app.tell("1 tab closed. To reopen it, press Ctrl+Shift+T.", false),
                n => app.tell(
                    format!("{n} tabs closed. To reopen them one at a time, press Ctrl+Shift+T."),
                    false,
                ),
            }
        },
        ..BASE
    },
    Command {
        name: "Copy path",
        words: "file name location folder",
        when: |app| app.tab().path.is_some(),
        menu: Menu::Tab,
        run: |app, ctx| {
            if let Some(path) = &app.tab().path {
                ctx.copy_text(path.display().to_string());
            }
        },
        ..BASE
    },
    Command {
        name: "Show in File Explorer",
        words: "file folder open location",
        when: |app| app.tab().path.is_some(),
        menu: Menu::Tab,
        run: |app, _| {
            if let Some(path) = &app.tab().path {
                (app.explorer)(path);
            }
        },
        ..BASE
    },
    Command {
        name: "Move tab toward the start",
        keys: &[key(CTRL_SHIFT, Key::PageUp)],
        words: "up left order",
        when: |app| app.place_beside(false).is_some(),
        run: |app, _| app.move_beside(false),
        ..BASE
    },
    Command {
        name: "Move tab toward the end",
        keys: &[key(CTRL_SHIFT, Key::PageDown)],
        words: "down right order",
        when: |app| app.place_beside(true).is_some(),
        run: |app, _| app.move_beside(true),
        ..BASE
    },
    Command {
        name: "Go to the tab bar",
        keys: &[key(Modifiers::NONE, Key::F6)],
        words: "focus keyboard buttons",
        when: ALWAYS,
        // One frame later, because what was open in front keeps the keyboard until then.
        run: |app, _| app.later(App::go_to_tab_bar),
        ..BASE
    },
];

impl App {
    /// How many tabs are pinned. They are the first ones.
    pub fn pinned(&self) -> usize {
        self.tabs.iter().take_while(|t| t.pinned).count()
    }

    /// The tabs that "Close other tabs" closes.
    fn others(&self) -> Vec<u64> {
        let others = self.tabs.iter().filter(|t| t.id != self.tab().id && !t.pinned);
        others.map(|t| t.id).collect()
    }

    /// Pins or unpins the tab in view, and puts it at the end or the start of its new group.
    fn pin(&mut self, pinned: bool) {
        let mut tab = self.tabs.remove(self.active);
        tab.pinned = pinned;
        self.active = self.pinned();
        self.tabs.insert(self.active, tab);
    }

    /// Closes a tab, unless it is pinned.
    pub(crate) fn close_unless_pinned(&mut self, id: u64) {
        if let Some(tab) = self.tabs.iter().find(|t| t.id == id && t.pinned) {
            let how = "To close it, right-click it and select Close pinned tab.";
            self.tell(format!("“{}” is pinned. {how}", tab.title()), false);
        } else {
            self.close_tab(id);
        }
    }

    /// Goes to the tab in view, or from there back to the text, which takes the keyboard when
    /// nothing else has it.
    fn go_to_tab_bar(&mut self, ctx: &egui::Context) {
        let tab = tab_id(self.tab().id);
        ctx.memory_mut(|m| match m.focused() {
            Some(id) if id == tab => m.surrender_focus(id),
            _ => m.request_focus(tab),
        });
    }

    /// Puts a tab before the tab that is at `to` now. Pinned tabs stay before the others.
    pub(crate) fn move_tab(&mut self, id: u64, to: usize) {
        let Some(from) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let shown = self.tab().id;
        let tab = self.tabs.remove(from);
        let to = if to > from { to - 1 } else { to };
        let pinned = self.pinned();
        let to = if tab.pinned {
            to.min(pinned)
        } else {
            to.clamp(pinned, self.tabs.len())
        };
        self.tabs.insert(to, tab);
        self.activate(shown);
    }

    /// The place next to the tab in view, in its group.
    fn place_beside(&self, after: bool) -> Option<usize> {
        let to = if after {
            self.active + 1
        } else {
            self.active.checked_sub(1)?
        };
        (self.tabs.get(to)?.pinned == self.tab().pinned).then_some(to)
    }

    fn move_beside(&mut self, after: bool) {
        if let Some(to) = self.place_beside(after) {
            self.tabs.swap(self.active, to);
            self.active = to;
        }
    }
}

/// Opens the folder of the file in Windows Explorer, with the file selected.
pub fn show_in_explorer(path: &Path) {
    use std::os::windows::process::CommandExt;
    // A path cannot contain a quotation mark. Explorer reads its command line in its own way.
    let select = format!("/select,\"{}\"", path.display());
    // By its whole path, so no other explorer.exe can run in its place.
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let explorer = Path::new(&windows).join("explorer.exe");
    let _ = std::process::Command::new(explorer).raw_arg(select).spawn();
}
