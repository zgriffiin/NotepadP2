//! The right-click menus, on the text and on a tab. They offer the commands that ask for it
//! (`Command::menu`) and can be used now.

use crate::app::App;
use crate::commands::{self, Command, Menu};
use crate::theme::Palette;
use crate::widgets::{Entry, entry, entry_width, line};
use eframe::egui::{self, Id, Key, LayerId, Modifiers, Popup, PopupAnchor, PopupKind, Pos2, Ui};

const ROW: f32 = 30.0;

/// The menu that is open.
pub struct OpenMenu {
    kind: Menu,
    at: Pos2,
    /// True until the first entry has the keyboard, for a menu opened from the keyboard.
    focus_first: bool,
}

/// True when the key for a right-click menu was pressed: the menu key, or Shift+F10.
pub fn key_pressed(ui: &Ui) -> bool {
    ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Menu) || i.consume_key(Modifiers::SHIFT, Key::F10))
}

impl App {
    pub(crate) fn open_menu(&mut self, ctx: &egui::Context, kind: Menu, at: Pos2, by_key: bool) {
        // Without this, the arrow keys go to the text and not to the menu.
        ctx.memory_mut(|m| {
            if let Some(focused) = m.focused() {
                m.surrender_focus(focused);
            }
        });
        self.menu = Some(OpenMenu {
            kind,
            at,
            focus_first: by_key,
        });
    }
}

pub fn menu(app: &mut App, ctx: &egui::Context, p: &Palette) {
    let Some(mut menu) = app.menu.take() else { return };
    let groups: Vec<Vec<&'static Command>> = commands::groups()
        .map(|group| group.iter().filter(|c| c.menu == menu.kind && (c.when)(app)).collect())
        .filter(|group: &Vec<_>| !group.is_empty())
        .collect();
    if groups.is_empty() {
        return;
    }
    // Each menu has a size of its own to remember, so it opens where it fits.
    let id = Id::unique(("menu", menu.kind == Menu::Tab));
    let mut open = true;
    let mut run = None;
    Popup::new(id, ctx.clone(), PopupAnchor::Position(menu.at), LayerId::background())
        .kind(PopupKind::Menu)
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .open_bool(&mut open)
        .show(|ui| run = entries(app, ui, &groups, &mut menu, p));
    match run {
        Some(command) => app.later(move |app, ctx| (command.run)(app, ctx)),
        None if open => app.menu = Some(menu),
        None => {}
    }
}

fn entries(
    app: &App,
    ui: &mut Ui,
    groups: &[Vec<&'static Command>],
    menu: &mut OpenMenu,
    p: &Palette,
) -> Option<&'static Command> {
    ui.spacing_mut().item_spacing.y = 0.0;
    let shown = |c: &Command| Entry::of(app, ui.ctx(), c);
    let rows: Vec<Vec<(Entry<'_>, &Command)>> = groups
        .iter()
        .map(|group| group.iter().map(|c| (shown(c), *c)).collect())
        .collect();
    let width = rows
        .iter()
        .flatten()
        .map(|(e, _)| entry_width(ui, e))
        .fold(180.0, f32::max);
    ui.set_width(width);
    let mut run = None;
    for (index, group) in rows.iter().enumerate() {
        if index > 0 {
            line(ui, p);
        }
        for (shown, command) in group {
            let response = entry(ui, shown, false, egui::vec2(width, ROW), p);
            if menu.focus_first && !ui.is_sizing_pass() {
                menu.focus_first = false;
                response.request_focus();
            }
            if response.clicked() {
                run = Some(*command);
            }
        }
    }
    run
}
