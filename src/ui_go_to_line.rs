//! "Go to line": one small field, which also tells where the caret is.

use crate::app::{App, Front};
use crate::commands::{BASE, CTRL, Command, key};
use crate::doc::{Document, Selection};
use crate::theme::{self, Palette};
use crate::widgets::{in_front, says_itself};
use eframe::egui::{self, FontId, Key, Modifiers, RichText, TextEdit, Ui, WidgetInfo};

const LABEL: &str = "Go to line";

pub const COMMANDS: &[Command] = &[Command {
    name: LABEL,
    keys: &[key(CTRL, Key::G)],
    words: "number jump position column",
    run: |app, _| app.toggle(Front::GoToLine(GoToLine::default())),
    ..BASE
}];

#[derive(Default)]
pub struct GoToLine {
    typed: String,
    /// True when Enter was pressed on something that is not a line.
    wrong: bool,
}

pub fn go_to_line(app: &mut App, ctx: &egui::Context, p: &Palette) {
    let Some(Front::GoToLine(state)) = &mut app.front else {
        return;
    };
    let doc = &app.tabs[app.active].doc;
    let (line, close) = in_front(ctx, "go-to-line", 280.0, p, |ui| contents(ui, state, doc, p));
    if let Some(line) = line {
        let tab = app.tab_mut();
        let start = tab.doc.text().line_to_char(line);
        tab.doc.select(Selection::caret(start));
        tab.view.reveal_caret();
    }
    if line.is_some() || close {
        app.front = None;
    }
}

/// Draws the field. Returns the line to go to, from 0, once it is chosen.
fn contents(ui: &mut Ui, state: &mut GoToLine, doc: &Document, p: &Palette) -> Option<usize> {
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.label(RichText::new(LABEL).font(theme::bold(14.0)).color(p.text));
    let enter = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
    let field = ui.add(
        TextEdit::singleline(&mut state.typed)
            .font(FontId::proportional(16.0))
            .margin(egui::Margin::symmetric(8, 6))
            .desired_width(f32::INFINITY),
    );
    field.widget_info(|| {
        let mut info = WidgetInfo::text_edit(true, &state.typed, &state.typed, "");
        info.label = Some("Line number".into());
        info
    });
    field.request_focus();
    let lines = doc.text().len_lines();
    let line = state
        .typed
        .replace(',', "")
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|n| *n > 0);
    if field.changed() {
        state.wrong = false;
    }
    state.wrong |= enter && line.is_none();
    let (note, color) = if state.wrong {
        (format!("Enter a number from 1 to {}.", grouped(lines)), p.danger)
    } else {
        (place(doc), p.text_weak)
    };
    let note = ui.label(RichText::new(note).size(12.0).color(color));
    if state.wrong {
        says_itself(&note);
    }
    line.filter(|_| enter).map(|n| n.min(lines) - 1)
}

/// Where the caret is, and how much is selected.
pub fn place(doc: &Document) -> String {
    let (text, selection) = (doc.text(), doc.selection());
    let line = text.char_to_line(selection.head);
    let column = selection.head - text.line_to_char(line) + 1;
    let place = format!(
        "Line {} of {}, column {}",
        grouped(line + 1),
        grouped(text.len_lines()),
        grouped(column)
    );
    match selection.range().len() {
        0 => place,
        1 => format!("{place}, 1 character selected"),
        n => format!("{place}, {} characters selected", grouped(n)),
    }
}

/// A number with a comma between thousands.
fn grouped(number: usize) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}
