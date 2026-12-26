//! The commands box: type a few letters of what you want to do, and choose it. It lists every
//! command that can be used now, with its shortcut.

use crate::app::App;
use crate::commands::{self, ALWAYS, CTRL_SHIFT, Command, key};
use crate::theme::{self, Palette};
use eframe::egui::{
    self, Align2, CornerRadius, FontId, Frame, Id, Key, Margin, Modifiers, RichText, Sense, TextEdit, Ui, WidgetInfo,
    pos2, vec2,
};

const WIDTH: f32 = 480.0;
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
    when: ALWAYS,
    run: |app, _| {
        app.commands_box = match app.commands_box {
            None => Some(CommandsBox::default()),
            Some(_) => None,
        };
    },
}];

/// The commands that fit what was typed: each word is somewhere in the name.
fn found(app: &App, typed: &str) -> Vec<&'static Command> {
    let typed = typed.to_lowercase();
    commands::all()
        .filter(|c| (c.when)(app) && c.name != COMMANDS[0].name)
        .filter(|c| {
            let name = c.name.to_lowercase();
            typed.split_whitespace().all(|word| name.contains(word))
        })
        .collect()
}

pub fn commands_box(app: &mut App, ctx: &egui::Context, p: &Palette) {
    let Some(mut state) = app.commands_box.take() else {
        return;
    };
    let mut run = None;
    let modal = egui::Modal::new(Id::unique("commands-box"))
        .area(egui::Modal::default_area(Id::unique("commands-box")).anchor(Align2::CENTER_TOP, vec2(0.0, 60.0)))
        .backdrop_color(egui::Color32::from_black_alpha(40))
        .frame(
            Frame::new()
                .fill(p.surface)
                .stroke(egui::Stroke::new(1.0, p.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(10)),
        )
        .show(ctx, |ui| run = contents(app, ui, &mut state, p));
    match run {
        Some(command) => app.later(move |app, ctx| (command.run)(app, ctx)),
        None if modal.should_close() => {}
        None => app.commands_box = Some(state),
    }
}

/// Draws the box. Returns the command that was chosen.
fn contents(app: &App, ui: &mut Ui, state: &mut CommandsBox, p: &Palette) -> Option<&'static Command> {
    ui.set_width(WIDTH);
    // Taken before the text field sees them.
    let (down, up, enter) = ui.input_mut(|i| {
        let mut pressed = |key| i.consume_key(Modifiers::NONE, key);
        (pressed(Key::ArrowDown), pressed(Key::ArrowUp), pressed(Key::Enter))
    });
    let field = TextEdit::singleline(&mut state.typed)
        .hint_text("What do you want to do?")
        .font(FontId::proportional(16.0))
        .frame(Frame::new().inner_margin(Margin::symmetric(8, 6)))
        .desired_width(f32::INFINITY);
    let field = ui.add(field);
    field.widget_info(|| {
        let mut info = WidgetInfo::text_edit(true, &state.typed, &state.typed, "");
        info.label = Some("Find a command".into());
        info
    });
    field.request_focus();
    if field.changed() {
        state.chosen = 0;
    }
    let commands = found(app, &state.typed);
    if commands.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new("No command has those words. Try others.").color(p.text_weak));
        return None;
    }
    let last = commands.len() - 1;
    state.chosen = match (down, up) {
        (true, _) => (state.chosen + 1).min(last),
        (_, true) => state.chosen.saturating_sub(1),
        _ => state.chosen.min(last),
    };
    let mut run = enter.then(|| commands[state.chosen]);
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical()
        .max_height(ROW * ROWS)
        .min_scrolled_height(ROW * ROWS)
        .show(ui, |ui| {
            for (index, command) in commands.iter().enumerate() {
                let chosen = index == state.chosen;
                let response = row(ui, command, chosen, p);
                if chosen && (down || up) {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    run = Some(command);
                }
            }
        });
    run
}

fn row(ui: &mut Ui, command: &Command, chosen: bool, p: &Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    response.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, chosen, command.name));
    let fill = match (chosen, response.hovered()) {
        (true, _) => p.accent_soft,
        (false, true) => p.surface_hover,
        (false, false) => egui::Color32::TRANSPARENT,
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(6), fill);
    let font = FontId::proportional(14.0);
    painter.text(
        pos2(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        command.name,
        font,
        p.text,
    );
    if let Some(keys) = command.keys.first() {
        painter.text(
            pos2(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            // "[" and not "OpenBracket".
            ui.ctx()
                .format_shortcut(keys)
                .replace(keys.logical_key.name(), keys.logical_key.symbol_or_name()),
            FontId::proportional(12.0),
            p.text_weak,
        );
    }
    response
}

/// The button that opens the box.
pub fn button(app: &mut App, ui: &mut Ui) {
    if crate::widgets::icon_button(ui, theme::icon::MORE, "All commands (Ctrl+Shift+P)", true).clicked() {
        app.commands_box = Some(CommandsBox::default());
    }
}
