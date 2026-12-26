//! The panel for find and replace. It is under the text, so it covers none of it, and the text
//! does not move when it opens. For all tabs it has the list of matches.

mod list;

use crate::app::App;
use crate::app::find::{Ask, count, number};
use crate::search::KEPT;
use crate::theme::{self, Palette, icon};
use crate::widgets::{Kind, button, icon_button};
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{
    self, Align, Align2, Checkbox, Color32, CornerRadius, Event, FontId, Frame, Id, Key, Layout, Margin, Modifiers,
    Panel, Rect, Response, RichText, Sense, Stroke, TextEdit, Ui, WidgetInfo, pos2, vec2,
};

const ROW: f32 = 34.0;
/// The room for the names of the fields.
const NAMES: f32 = 86.0;
/// The height of a name above its field.
const NAME: f32 = 14.0;
/// The room for three icon buttons, with the space between them.
const THREE_BUTTONS: f32 = 3.0 * 40.0;
const WIDEST_FIELD: f32 = 340.0;
/// With less room than this, the parts go under each other.
const NARROW: f32 = 600.0;
/// The longest text a field takes, in characters. Every frame lays out all of it.
const LONGEST: usize = 5_000;
/// What stays of the text above the panel in a low window.
const TEXT_ABOVE: f32 = 48.0;
/// The least height for the list: the name of a tab and a line, and a bit of the next one.
const SHORTEST_LIST: f32 = 60.0;
const MARGINS: f32 = 16.0;

pub fn panel(app: &mut App, ui: &mut Ui, p: &Palette) {
    if !app.find.open {
        return;
    }
    let frame = Frame::new()
        .fill(p.bg)
        .inner_margin(Margin::symmetric(12, 8))
        .stroke(Stroke::new(1.0, p.border));
    let panel = if app.find.all {
        let most = (ui.available_height() - TEXT_ABOVE).max(100.0);
        let least = (app.find.fields_height + SHORTEST_LIST + MARGINS).min(most);
        Panel::bottom("find-in-tabs")
            .resizable(true)
            .default_size(300.0)
            .size_range(least..=most)
    } else {
        Panel::bottom("find").resizable(false)
    };
    let app_is_all = app.find.all;
    let shown = panel.frame(frame).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        let mut parts = |ui: &mut Ui| {
            if ui.available_width() < NARROW {
                narrow(app, ui, p);
            } else {
                wide(app, ui, p);
            }
        };
        if app_is_all {
            let room = ui.available_height() - SHORTEST_LIST;
            let fields = egui::ScrollArea::vertical()
                .id_salt("find-fields")
                .auto_shrink([false, true])
                .max_height(room)
                .show(ui, parts);
            app.find.fields_height = fields.content_size.y;
            list::list(app, ui, p);
        } else {
            parts(ui);
        }
    });
    keep_keyboard(ui, shown.response.rect);
    app.find.height = shown.response.rect.height();
}

fn wide(app: &mut App, ui: &mut Ui, p: &Palette) {
    ui.horizontal_top(|ui| {
        let (names, _) = ui.allocate_exact_size(vec2(NAMES, ROW), Sense::hover());
        ui.vertical(|ui| {
            ui.set_width(WIDEST_FIELD.min(ui.available_width() - 300.0));
            fields(app, ui, p, false);
        });
        let name = |row: f32, text: &str| {
            let at = pos2(names.left(), names.center().y + row * (ROW + 6.0));
            let font = FontId::proportional(13.0);
            ui.painter().text(at, Align2::LEFT_CENTER, text, font, p.text_weak);
        };
        name(0.0, "Find");
        if app.find.replacing {
            name(1.0, "Replace with");
        }
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.set_min_height(ROW);
                step_buttons(app, ui);
                let room = vec2(ui.available_width() - 40.0, ROW);
                ui.allocate_ui_with_layout(room, Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_size(room);
                    status(app, ui, p);
                });
                close_button(app, ui);
            });
            if app.find.replacing {
                ui.horizontal(|ui| replace_buttons(app, ui));
            }
        });
    });
    ui.horizontal(|ui| {
        ui.add_space(NAMES + 8.0);
        options(app, ui);
    });
}

fn narrow(app: &mut App, ui: &mut Ui, p: &Palette) {
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(ui.available_width() - THREE_BUTTONS);
            fields(app, ui, p, true);
        });
        ui.vertical(|ui| {
            ui.add_space(NAME + ui.spacing().item_spacing.y);
            ui.horizontal(|ui| {
                step_buttons(app, ui);
                close_button(app, ui);
            });
        });
    });
    if app.find.replacing {
        ui.horizontal_wrapped(|ui| replace_buttons(app, ui));
    }
    status(app, ui, p);
    ui.horizontal_wrapped(|ui| options(app, ui));
}

/// The fields come one after the other, so Tab goes from what to find to its replacement. With
/// `names`, each has its name above it.
fn fields(app: &mut App, ui: &mut Ui, p: &Palette, names: bool) {
    let name_above = |ui: &mut Ui, name: &str| {
        if names {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), NAME), Sense::hover());
            let font = FontId::proportional(12.0);
            ui.painter()
                .text(rect.left_center(), Align2::LEFT_CENTER, name, font, p.text_weak);
        }
    };
    name_above(ui, "Find");
    let id = find_field();
    let focused = ui.memory(|m| m.has_focus(id));
    // Taken before the field sees them. Shift goes first, because Enter alone also fits it.
    let pressed = |ui: &mut Ui, modifiers, key| focused && ui.input_mut(|i| i.consume_key(modifiers, key));
    let up = app.find.all && pressed(ui, Modifiers::NONE, Key::ArrowUp);
    let down = app.find.all && pressed(ui, Modifiers::NONE, Key::ArrowDown);
    if pressed(ui, Modifiers::SHIFT, Key::Enter) || up {
        ask(app, ui, Ask::Previous);
    }
    if pressed(ui, Modifiers::NONE, Key::Enter) || down {
        ask(app, ui, Ask::Next);
    }
    let is_wrong = status_is_problem(app, ui);
    refuse_long_paste(app, ui);
    let field = field(ui, p, id, "Find", &mut app.find.query.text, is_wrong);
    if field.changed() {
        changed(app, ui);
    }
    if std::mem::take(&mut app.find.focus) {
        field.request_focus();
        select_all(ui, id, app.find.query.text.chars().count());
    }
    if app.find.replacing {
        name_above(ui, "Replace with");
        let id = replace_field();
        let focused = ui.memory(|m| m.has_focus(id));
        if focused && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            ask(app, ui, Ask::Replace);
        }
        app.find.typed |= self::field(ui, p, id, "Replace with", &mut app.find.with, false).changed();
    }
    let focused = ui.memory(|m| m.focused());
    let in_field = focused == Some(find_field()) || focused == Some(replace_field());
    app.find.has_undo = app.find.typed && in_field;
}

/// A long file on the clipboard, pasted by mistake, would stop the window for seconds.
fn refuse_long_paste(app: &mut App, ui: &Ui) {
    let focused = ui.memory(|m| m.focused());
    let text = match focused {
        Some(id) if id == find_field() => &app.find.query.text,
        Some(id) if id == replace_field() => &app.find.with,
        _ => return,
    };
    let room = LONGEST.saturating_sub(text.chars().count());
    let fits = |event: &Event| !matches!(event, Event::Paste(text) if text.chars().count() > room);
    let refused = ui.input_mut(|i| {
        let before = i.events.len();
        i.events.retain(fits);
        i.events.len() < before
    });
    if refused {
        let most = number(LONGEST);
        app.tell(
            format!("Couldn't paste. This field takes up to {most} characters."),
            false,
        );
    }
}

fn field(ui: &mut Ui, p: &Palette, id: Id, name: &str, text: &mut String, is_wrong: bool) -> Response {
    let color = match (is_wrong, ui.memory(|m| m.has_focus(id))) {
        (true, _) => p.danger,
        (false, true) => p.accent,
        (false, false) => p.border,
    };
    let frame = Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, color))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 0));
    let edit = TextEdit::singleline(text)
        .id(id)
        .hint_text(name)
        .frame(frame)
        .align(Align2::LEFT_CENTER)
        .min_size(vec2(0.0, ROW))
        .desired_width(f32::INFINITY);
    let response = ui.add(edit);
    response.widget_info(|| {
        let mut info = WidgetInfo::text_edit(true, &*text, &*text, "");
        info.label = Some(name.into());
        info
    });
    response
}

fn select_all(ui: &Ui, id: Id, len: usize) {
    if let Some(mut state) = TextEdit::load_state(ui.ctx(), id) {
        let range = CCursorRange::two(CCursor::new(0), CCursor::new(len));
        state.cursor.set_char_range(Some(range));
        TextEdit::store_state(ui.ctx(), id, state);
    }
}

fn ask(app: &mut App, ui: &Ui, ask: Ask) {
    app.find.ask(ask);
    ui.ctx().request_repaint();
}

fn changed(app: &mut App, ui: &Ui) {
    app.find.query_changed();
    ui.ctx().request_repaint();
}

/// After a click in the panel, the keyboard stays with the find field, so what the user types
/// next does not go into the text. A click on a line of the list takes it from there again.
fn keep_keyboard(ui: &Ui, panel: Rect) {
    let clicked = ui.input(|i| {
        let released = i.pointer.any_released() || i.pointer.any_down();
        released && i.pointer.interact_pos().is_some_and(|at| panel.contains(at))
    });
    if clicked && ui.memory(|m| m.focused().is_none()) {
        ui.memory_mut(|m| m.request_focus(find_field()));
    }
}

fn find_field() -> Id {
    Id::unique("find-field")
}

fn replace_field() -> Id {
    Id::unique("replace-field")
}

fn step_buttons(app: &mut App, ui: &mut Ui) {
    let steps = [
        (icon::UP, "Previous match (Shift+Enter)", Ask::Previous),
        (icon::DOWN, "Next match (Enter)", Ask::Next),
    ];
    for (icon, name, step) in steps {
        if icon_button(ui, icon, name, true).clicked() {
            ask(app, ui, step);
        }
    }
}

fn close_button(app: &mut App, ui: &mut Ui) {
    if icon_button(ui, icon::CLOSE, "Close find (Esc)", true).clicked() {
        app.later(App::close_find);
    }
}

fn replace_buttons(app: &mut App, ui: &mut Ui) {
    if status_is_problem(app, ui) {
        ui.disable();
    }
    for (name, all) in [("Replace", Ask::Replace), ("Replace all", Ask::ReplaceAll)] {
        if button(ui, name, Kind::Secondary).clicked() {
            ask(app, ui, all);
        }
    }
}

fn options(app: &mut App, ui: &mut Ui) {
    ui.spacing_mut().interact_size.y = 22.0;
    ui.spacing_mut().item_spacing.x = 16.0;
    let find = &mut app.find;
    let options = [
        (&mut find.all, "All tabs", "Find in all open tabs and notes"),
        (
            &mut find.query.case,
            "Match case",
            "Tell capital and small letters apart",
        ),
        (
            &mut find.query.words,
            "Whole words",
            "Leave out matches inside longer words",
        ),
        (
            &mut find.query.regex,
            "Regular expression",
            "Find a pattern. In the replacement, $1 is what the first group found and \\n is a new line.",
        ),
    ];
    let mut clicked = false;
    for (on, name, help) in options {
        let text = RichText::new(name).size(12.5);
        clicked |= ui.add(Checkbox::new(on, text)).on_hover_text(help).changed();
    }
    if clicked {
        changed(app, ui);
    }
}

fn status_is_problem(app: &App, ui: &Ui) -> bool {
    let status = app.find_status(ui.input(|i| i.time));
    status.is_some_and(|status| status.is_problem)
}

fn status(app: &App, ui: &mut Ui, p: &Palette) {
    let Some(status) = app.find_status(ui.input(|i| i.time)) else {
        return;
    };
    let color = if status.is_problem { p.danger } else { p.text };
    let text = egui::Label::new(RichText::new(&status.text).size(13.0).color(color)).wrap();
    if status.is_problem || !app.some_unmarked() {
        say(ui, text);
        return;
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        say(ui, text);
        let note = format!("Only the {} nearest to the caret are marked", number(KEPT));
        ui.label(RichText::new(note).size(12.0).color(p.text_weak));
    });
}

/// Shows the text, which screen readers say when it changes.
fn say(ui: &mut Ui, text: egui::Label) {
    let id = ui.add(text).id;
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_live(egui::accesskit::Live::Polite);
    });
}

/// Asks before a replace in all tabs, with how many matches it changes.
pub fn confirm(app: &mut App, ctx: &egui::Context, p: &Palette) {
    let Some((matches, tabs)) = app.find.confirm else {
        return;
    };
    let question = format!(
        "Replace {} in {}?",
        count(matches, "match", "matches"),
        count(tabs, "tab", "tabs")
    );
    let (mut replace, mut cancel) = (false, false);
    let modal = egui::Modal::new(Id::unique("replace-in-tabs"))
        .backdrop_color(Color32::from_black_alpha(40))
        .frame(
            Frame::new()
                .fill(p.surface)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(20)),
        )
        .show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(&question).font(theme::bold(16.0)));
            ui.label(app.replace_question());
            let after = "Files keep their old text until you save them. In each tab, one Undo takes back all changes.";
            ui.label(RichText::new(after).color(p.text_weak));
            ui.add_space(6.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let agree = button(ui, "Replace all", Kind::Primary);
                if ui.memory(|m| m.focused().is_none()) {
                    agree.request_focus();
                }
                replace = agree.clicked();
                cancel = button(ui, "Cancel", Kind::Secondary).clicked();
            });
        });
    ctx.accesskit_node_builder(modal.response.id, |node| {
        node.set_role(egui::accesskit::Role::Dialog);
        node.set_label(question);
    });
    if replace {
        app.find.ask(Ask::ReplaceInTabs(matches, tabs));
    }
    if replace || cancel || modal.should_close() {
        app.find.confirm = None;
        ctx.memory_mut(|m| m.request_focus(find_field()));
        ctx.request_repaint();
    }
}
