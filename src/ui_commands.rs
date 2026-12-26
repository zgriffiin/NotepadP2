//! The commands box: type a few letters of what you want to do, and choose it. It lists every
//! command that can be used now, with its shortcut, and finds open tabs and recent files by
//! their name.

use crate::app::{App, Front};
use crate::commands::{self, BASE, CTRL_SHIFT, Command, Extra, key};
use crate::theme::{self, Palette};
use crate::widgets::{Entry, entry, hint_end, in_front, line};
use eframe::egui::{self, FontId, Frame, Key, Margin, Modifiers, RichText, TextEdit, Ui, WidgetInfo, vec2};

const WIDTH: f32 = 500.0;
const ROW: f32 = 32.0;
const ROWS: f32 = 10.0;

#[derive(Default)]
pub struct CommandsBox {
    typed: String,
    chosen: usize,
}

pub const COMMANDS: &[Command] = &[Command {
    name: "All commands",
    keys: &[key(CTRL_SHIFT, Key::P), key(Modifiers::NONE, Key::F1)],
    run: |app, _| app.toggle(Front::Commands(CommandsBox::default())),
    ..BASE
}];

enum Found {
    Command(&'static Command),
    /// An open tab, by its place.
    Tab(usize),
    Extra(Extra),
}

/// How well a name fits what was typed: 0 is best, `None` is not at all. `more` holds other
/// words for it, which count when they start with what was typed.
fn rank(typed: &str, name: &str, more: &str) -> Option<u8> {
    let name = name.to_lowercase();
    let starts = |text: &str, word: &str| text.split_whitespace().any(|w| w.starts_with(word));
    let all = |fits: &dyn Fn(&str) -> bool| typed.split_whitespace().all(fits);
    if name.starts_with(typed) {
        Some(0)
    } else if all(&|word| starts(&name, word)) {
        Some(1)
    } else if all(&|word| starts(&name, word) || starts(more, word)) {
        Some(2)
    } else if all(&|word| name.contains(word)) {
        Some(3)
    } else {
        None
    }
}

/// What fits what was typed, the best first. When two fit as well, the one used last is first.
/// Before anything is typed, that is every command.
fn found(app: &App, typed: &str) -> Vec<Found> {
    let typed = typed.trim().to_lowercase();
    let recent = &app.settings.recent_commands;
    let mut found: Vec<(u8, usize, Found)> = commands::all()
        .filter(|c| (c.when)(app) && c.name != COMMANDS[0].name)
        .filter_map(|c| {
            let used = recent.iter().position(|n| n == c.name).unwrap_or(recent.len());
            Some((rank(&typed, c.name, c.words)?, used, Found::Command(c)))
        })
        .collect();
    if !typed.is_empty() {
        let tabs = app.tabs.iter().enumerate().filter(|(index, _)| *index != app.active);
        found.extend(
            tabs.filter_map(|(index, tab)| Some((rank(&typed, &tab.title(), "")?, recent.len(), Found::Tab(index)))),
        );
    }
    found.extend(commands::extras(app).into_iter().filter_map(|extra| {
        // Each folder of a path is a word.
        let rank = rank(&typed, &extra.name, &extra.detail.to_lowercase().replace('\\', " "))?;
        Some((rank, recent.len(), Found::Extra(extra)))
    }));
    // The sort keeps the order of what is equal.
    found.sort_by_key(|(rank, used, _)| (*rank, *used));
    found.into_iter().map(|(_, _, found)| found).collect()
}

pub fn commands_box(app: &mut App, ctx: &egui::Context, p: &Palette) {
    let Some(Front::Commands(mut state)) = app.front.take_if(|f| matches!(f, Front::Commands(_))) else {
        return;
    };
    let (run, close) = in_front(ctx, "commands-box", WIDTH, p, |ui| contents(app, ui, &mut state, p));
    match run {
        Some(Found::Command(command)) => app.later(move |app, ctx| {
            app.change_settings(|s| s.used_command(command.name));
            (command.run)(app, ctx);
        }),
        Some(Found::Tab(index)) => app.active = index,
        Some(Found::Extra(extra)) => app.later(extra.run),
        None if close => {}
        None => app.front = Some(Front::Commands(state)),
    }
}

/// Draws the box. Returns what was chosen.
fn contents(app: &App, ui: &mut Ui, state: &mut CommandsBox, p: &Palette) -> Option<Found> {
    // Taken before the text field sees them.
    let (down, up, enter) = ui.input_mut(|i| {
        let mut pressed = |key| i.consume_key(Modifiers::NONE, key);
        (pressed(Key::ArrowDown), pressed(Key::ArrowUp), pressed(Key::Enter))
    });
    let field = TextEdit::singleline(&mut state.typed)
        .hint_text(RichText::new("Find a command or an open tab").color(p.text_weak))
        .font(FontId::proportional(16.0))
        .frame(Frame::new().inner_margin(Margin::symmetric(8, 6)))
        .desired_width(f32::INFINITY);
    let field = ui.add(field);
    field.widget_info(|| {
        let mut info = WidgetInfo::text_edit(true, &state.typed, &state.typed, "");
        info.label = Some("Find a command or an open tab".into());
        info
    });
    field.request_focus();
    if field.changed() {
        state.chosen = 0;
    }
    let mut all = found(app, &state.typed);
    if all.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new("No command, tab or recent file has those words. Try others.").color(p.text_weak));
        return None;
    }
    let last = all.len() - 1;
    state.chosen = match (down, up) {
        (true, _) => (state.chosen + 1).min(last),
        (_, true) => state.chosen.saturating_sub(1),
        _ => state.chosen.min(last),
    };
    // Before anything is typed, a line sets the commands used last apart from the others.
    let used = if state.typed.trim().is_empty() {
        recently_used(app, &all)
    } else {
        0
    };
    let mut run = enter.then_some(state.chosen);
    ui.spacing_mut().item_spacing.y = 0.0;
    let height = (ROW * ROWS).min(ui.ctx().content_rect().height() - 140.0);
    egui::ScrollArea::vertical()
        .max_height(height)
        .min_scrolled_height(height)
        .show(ui, |ui| {
            for (index, one) in all.iter().enumerate() {
                if index > 0 && index == used {
                    line(ui, p);
                }
                let chosen = index == state.chosen;
                let response = row(app, ui, one, chosen, p);
                if chosen {
                    // A screen reader says the chosen command while the field has the keyboard.
                    let id = response.id.accesskit_id();
                    let field = field.id;
                    ui.ctx()
                        .accesskit_node_builder(field, |node| node.set_active_descendant(id));
                }
                if chosen && (down || up) {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    run = Some(index);
                }
            }
        });
    run.map(|index| all.swap_remove(index))
}

fn recently_used(app: &App, all: &[Found]) -> usize {
    let is_recent = |found: &&Found| {
        let names = &app.settings.recent_commands;
        matches!(found, Found::Command(c) if names.iter().any(|n| n == c.name))
    };
    all.iter().take_while(is_recent).count()
}

fn row(app: &App, ui: &mut Ui, found: &Found, chosen: bool, p: &Palette) -> egui::Response {
    let size = vec2(ui.available_width(), ROW);
    match found {
        Found::Command(command) => entry(ui, &Entry::of(app, ui.ctx(), command), chosen, size, p),
        Found::Tab(index) => {
            let name = app.tabs[*index].title();
            let label = format!("Go to {name}");
            let shown = Entry {
                name: &name,
                label: &label,
                hint: "Open tab".into(),
                on: None,
            };
            entry(ui, &shown, chosen, size, p)
        }
        Found::Extra(extra) => {
            let shown = Entry {
                name: &extra.name,
                label: &format!("{} ({})", extra.name, extra.detail),
                hint: hint_end(ui, &extra.detail, size.x * 0.4),
                on: None,
            };
            entry(ui, &shown, chosen, size, p)
        }
    }
}

/// The button that opens the box.
pub fn button(app: &mut App, ui: &mut Ui) {
    if crate::widgets::icon_button(ui, theme::icon::MORE, "All commands (Ctrl+Shift+P)", true).clicked() {
        app.toggle(Front::Commands(CommandsBox::default()));
    }
}
