//! The panel for find and replace. It is under the text, so it covers none of it, and the text
//! does not move when it opens. For all tabs it has the list of matches.

use crate::app::App;
use crate::app::find::{Ask, Focus, InTab, count, number};
use crate::search::{Hit, KEPT, LISTED};
use crate::theme::{self, Palette, icon};
use crate::widgets::{Kind, button, icon_button, one_line};
use eframe::egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{
    self, Align, Align2, Checkbox, Color32, CornerRadius, FontId, Frame, Id, Key, Layout, Margin, Modifiers, Panel,
    Rect, Response, RichText, Sense, Stroke, TextEdit, Ui, WidgetInfo, pos2, vec2,
};

const ROW: f32 = 34.0;
/// The room for the names of the fields.
const NAMES: f32 = 86.0;
/// The room for three icon buttons, with the space between them.
const THREE_BUTTONS: f32 = 3.0 * 40.0;
const WIDEST_FIELD: f32 = 340.0;
/// With less room than this, the parts go under each other.
const NARROW: f32 = 600.0;
const HIT: f32 = 24.0;

pub fn panel(app: &mut App, ui: &mut Ui, p: &Palette) {
    if !app.find.open {
        return;
    }
    let frame = Frame::new()
        .fill(p.bg)
        .inner_margin(Margin::symmetric(12, 8))
        .stroke(Stroke::new(1.0, p.border));
    let panel = if app.find.all {
        let most = (ui.available_height() * 0.7).max(200.0);
        Panel::bottom("find-in-tabs")
            .resizable(true)
            .default_size(300.0)
            .size_range(200.0..=most)
    } else {
        Panel::bottom("find").resizable(false)
    };
    let shown = panel.frame(frame).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        if ui.available_width() < NARROW {
            narrow(app, ui, p);
        } else {
            wide(app, ui, p);
        }
        if app.find.all {
            list(app, ui, p);
        }
    });
    app.find.height = shown.response.rect.height();
}

fn wide(app: &mut App, ui: &mut Ui, p: &Palette) {
    ui.horizontal_top(|ui| {
        let (names, _) = ui.allocate_exact_size(vec2(NAMES, ROW), Sense::hover());
        ui.vertical(|ui| {
            ui.set_width(WIDEST_FIELD.min(ui.available_width() - 300.0));
            fields(app, ui, p);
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
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), ROW),
                Layout::right_to_left(Align::Center),
                |ui| {
                    close_button(app, ui);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        step_buttons(app, ui);
                        status(app, ui, p);
                    });
                },
            );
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
            fields(app, ui, p);
        });
        step_buttons(app, ui);
        close_button(app, ui);
    });
    if app.find.replacing {
        ui.horizontal_wrapped(|ui| replace_buttons(app, ui));
    }
    status(app, ui, p);
    ui.horizontal_wrapped(|ui| options(app, ui));
}

/// The fields come one after the other, so Tab goes from what to find to its replacement.
fn fields(app: &mut App, ui: &mut Ui, p: &Palette) {
    let id = Id::unique("find-field");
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
    let field = field(ui, p, id, "Find", &mut app.find.query.text, is_wrong);
    if field.changed() {
        changed(app, ui);
    }
    if let Some(focus) = app.find.focus.take() {
        field.request_focus();
        if focus == Focus::Fresh {
            select_all(ui, id, app.find.query.text.chars().count());
        }
    }
    if app.find.replacing {
        let id = Id::unique("replace-field");
        let focused = ui.memory(|m| m.has_focus(id));
        if focused && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            ask(app, ui, Ask::Replace);
        }
        self::field(ui, p, id, "Replace with", &mut app.find.with, false);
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

/// After a click with the mouse, the keyboard goes back to the find field, so what the user
/// types next does not go into the text.
fn back_to_field(app: &mut App, clicked: &Response) {
    if !clicked.has_focus() {
        app.find.focus = Some(Focus::Back);
    }
}

fn step_buttons(app: &mut App, ui: &mut Ui) {
    let steps = [
        (icon::UP, "Previous match (Shift+Enter)", Ask::Previous),
        (icon::DOWN, "Next match (Enter)", Ask::Next),
    ];
    for (icon, name, step) in steps {
        let button = icon_button(ui, icon, name, true);
        if button.clicked() {
            ask(app, ui, step);
            back_to_field(app, &button);
        }
    }
}

fn close_button(app: &mut App, ui: &mut Ui) {
    if icon_button(ui, icon::CLOSE, "Close find (Esc)", true).clicked() {
        app.later(App::close_find);
    }
}

fn replace_buttons(app: &mut App, ui: &mut Ui) {
    for (name, all) in [("Replace", Ask::Replace), ("Replace all", Ask::ReplaceAll)] {
        let button = button(ui, name, Kind::Secondary);
        if button.clicked() {
            ask(app, ui, all);
            back_to_field(app, &button);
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
    let mut clicked = None;
    for (on, name, help) in options {
        let text = RichText::new(name).size(12.5);
        let response = ui.add(Checkbox::new(on, text)).on_hover_text(help);
        if response.changed() {
            clicked = Some(response);
        }
    }
    if let Some(response) = clicked {
        changed(app, ui);
        back_to_field(app, &response);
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
        ui.add(text);
        return;
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add(text);
        let note = format!("Only the nearest {} are marked", number(KEPT));
        ui.label(RichText::new(note).size(12.0).color(p.text_weak));
    });
}

/// The matches in all tabs: the name of each tab, and under it the lines.
fn list(app: &mut App, ui: &mut Ui, p: &Palette) {
    if app.find.query.text.is_empty() {
        ui.label(RichText::new("Type what to find in all open tabs and notes.").color(p.text_weak));
        return;
    }
    let tabs: Vec<_> = app.find.listed().cloned().collect();
    let chosen = chosen(app, &tabs);
    let key = Id::unique("find-chosen");
    let before = ui.data_mut(|d| {
        let before = d.get_temp::<Option<usize>>(key).flatten();
        d.insert_temp(key, chosen);
        before
    });
    let reveal = chosen.filter(|_| chosen != before);
    let rows: usize = tabs.iter().map(|tab| tab.hits.len() + 1).sum();
    let mut go = None;
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show_rows(ui, HIT, rows, |ui, shown| {
            let top = ui.max_rect().top() - shown.start as f32 * HIT;
            if let Some(row) = reveal {
                // The name of the tab above the first match comes into view with it.
                let y = top + row.saturating_sub(1) as f32 * HIT;
                let rect = Rect::from_min_size(pos2(ui.max_rect().left(), y), vec2(10.0, 2.0 * HIT));
                ui.scroll_to_rect(rect, None);
            }
            let mut first = 0;
            for tab in &tabs {
                let own = first..first + tab.hits.len() + 1;
                for row in shown.start.max(own.start)..shown.end.min(own.end) {
                    let title = title(app, tab);
                    match row.checked_sub(first + 1) {
                        None => tab_row(ui, tab, &title, p),
                        Some(at) => {
                            let hit = &tab.hits[at];
                            if hit_row(ui, hit, &title, chosen == Some(row), p).clicked() {
                                go = Some((tab.tab(), hit.range.clone()));
                            }
                        }
                    }
                }
                first = own.end;
            }
        });
    if let Some((tab, range)) = go {
        app.later(move |app, _| app.go_to(tab, range));
    }
}

/// The row of the match that is selected in the text.
fn chosen(app: &App, tabs: &[std::sync::Arc<InTab>]) -> Option<usize> {
    let active = app.tab();
    let selected = active.doc.selection().range();
    let mut first = 0;
    for tab in tabs {
        if tab.tab() == active.id {
            let at = tab.hits.binary_search_by_key(&selected.start, |h| h.range.start).ok()?;
            return (tab.hits[at].range == selected).then_some(first + 1 + at);
        }
        first += tab.hits.len() + 1;
    }
    None
}

fn title(app: &App, tab: &InTab) -> String {
    let open = app.tabs.iter().find(|t| t.id == tab.tab());
    open.map(|t| t.title()).unwrap_or_default()
}

fn tab_row(ui: &mut Ui, tab: &InTab, title: &str, p: &Palette) {
    let mut matches = count(tab.total, "match", "matches");
    if tab.total > tab.hits.len() {
        matches = format!("the first {} of {matches}", number(LISTED));
    }
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HIT), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, format!("{title}: {matches}")));
    let name = one_line(ui, title, theme::bold(13.0), p.text, rect.width() * 0.6);
    let width = name.size().x;
    let painter = ui.painter();
    painter.galley(pos2(rect.left(), rect.center().y - name.size().y / 2.0), name, p.text);
    painter.text(
        pos2(rect.left() + width + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        matches,
        FontId::proportional(12.0),
        p.text_weak,
    );
}

fn hit_row(ui: &mut Ui, hit: &Hit, title: &str, chosen: bool, p: &Palette) -> Response {
    const NUMBER: f32 = 56.0;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HIT), Sense::click());
    let name = format!("{title}, line {}: {}", hit.line, hit.shown);
    response.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, chosen, &name));
    let fill = match (chosen, response.hovered() || response.has_focus()) {
        (true, _) => p.accent_soft,
        (false, true) => p.surface_hover,
        (false, false) => Color32::TRANSPARENT,
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(5), fill);
    painter.text(
        pos2(rect.left() + NUMBER, rect.center().y),
        Align2::RIGHT_CENTER,
        number(hit.line),
        FontId::monospace(12.0),
        p.text_weak,
    );
    let mut line = LayoutJob::default();
    let plain = TextFormat::simple(FontId::monospace(13.0), p.text);
    let marked = TextFormat {
        background: if chosen { p.mark_current } else { p.mark },
        ..plain.clone()
    };
    line.append(&hit.shown[..hit.mark.start], 0.0, plain.clone());
    line.append(&hit.shown[hit.mark.clone()], 0.0, marked);
    line.append(&hit.shown[hit.mark.end..], 0.0, plain);
    line.wrap = TextWrapping {
        max_width: rect.width() - NUMBER - 20.0,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let line = painter.layout_job(line);
    let at = pos2(rect.left() + NUMBER + 12.0, rect.center().y - line.size().y / 2.0);
    painter.galley(at, line, p.text);
    response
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
    let with = if app.find.with.is_empty() {
        format!("“{}” is deleted.", app.find.query.text)
    } else {
        format!("“{}” becomes “{}”.", app.find.query.text, app.find.with)
    };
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
            ui.label(RichText::new(question).font(theme::bold(16.0)));
            ui.label(with);
            ui.label(RichText::new("You can undo this in each tab.").color(p.text_weak));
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
    if replace {
        app.find.ask(Ask::ReplaceInTabs);
    }
    if replace || cancel || modal.should_close() {
        app.find.confirm = None;
        app.find.focus = Some(Focus::Back);
        ctx.request_repaint();
    }
}
