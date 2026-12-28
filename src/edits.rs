//! What the keyboard and the clipboard do to the text.

use crate::doc::{Document, Edit, Kind, Selection};
use eframe::egui;
use std::ops::Range;

/// Puts `text` in place of `range`, with the caret after it.
pub fn replace(doc: &mut Document, range: Range<usize>, text: &str, kind: Kind) {
    if range.is_empty() && text.is_empty() {
        return;
    }
    let caret = Selection::caret(range.start + text.chars().count());
    doc.apply(vec![Edit::new(range, text)], caret, kind);
}

/// Puts `text` in place of the selection.
fn insert(doc: &mut Document, text: &str, kind: Kind) {
    let range = doc.selection().range();
    let kind = if range.is_empty() { kind } else { Kind::Whole };
    replace(doc, range, text, kind);
}

/// Text from outside, with "\n" for every line end.
pub fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Starts a new line with the indentation of this one, and with a line end of the same kind.
pub fn new_line(doc: &mut Document) {
    let range = doc.selection().range();
    let text = doc.text();
    let line_start = text.line_to_char(text.char_to_line(range.start));
    let indent: String = text
        .chars_at(line_start)
        .take(range.start - line_start)
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    // Only a text with several kinds of line ends has "\r" in it.
    let line = text.char_to_line(range.start);
    // The last line has no end of its own, so the line before it counts.
    let next = text.line_to_char((line + 1).min(text.len_lines() - 1));
    let end = if next >= 2 && text.slice(next - 2..next) == "\r\n" {
        "\r\n"
    } else {
        "\n"
    };
    insert(doc, &format!("{end}{indent}"), Kind::Typing);
}

/// Checks the box whose mark is at `at`, or takes the check away. The caret stays.
pub fn toggle_check(doc: &mut Document, at: usize) {
    let mark = if doc.text().get_char(at) == Some(' ') { "x" } else { " " };
    doc.apply(vec![Edit::new(at..at + 1, mark)], doc.selection(), Kind::Whole);
}

/// The lines the selection touches. A line whose start only just ends the selection is left out.
pub fn selected_lines(doc: &Document) -> Range<usize> {
    let range = doc.selection().range();
    let text = doc.text();
    let first = text.char_to_line(range.start);
    let last = text.char_to_line(range.end);
    let only_touched = last > first && text.line_to_char(last) == range.end;
    first..last + usize::from(!only_touched)
}

/// True when Tab indents the lines of the selection: it goes over a line end, or holds the whole
/// text of a line.
pub fn selects_lines(doc: &Document) -> bool {
    let range = doc.selection().range();
    let text = doc.text();
    let line = text.char_to_line(range.start);
    let ends_line = |at| text.get_char(at).is_none_or(|c| c == '\n' || c == '\r');
    let is_whole = !range.is_empty() && text.line_to_char(line) == range.start && ends_line(range.end);
    is_whole || text.char_to_line(range.end) > line
}

/// Indents the selected lines, or puts a tab at the caret.
pub fn indent(doc: &mut Document) {
    if !selects_lines(doc) {
        return insert(doc, "\t", Kind::Typing);
    }
    let text = doc.text();
    let starts = selected_lines(doc).map(|line| text.line_to_char(line));
    let edits = starts
        .filter(|&start| text.get_char(start).is_some_and(|c| c != '\n' && c != '\r'))
        .map(|start| Edit::new(start..start, "\t"))
        .collect();
    change_lines(doc, edits);
}

/// Takes one tab, or up to four spaces, from the start of the selected lines.
pub fn unindent(doc: &mut Document) {
    let text = doc.text();
    let edits = selected_lines(doc)
        .filter_map(|line| {
            let start = text.line_to_char(line);
            let spaces = text.chars_at(start).take(4).take_while(|c| *c == ' ').count();
            let tab = usize::from(text.get_char(start) == Some('\t'));
            let count = spaces.max(tab);
            (count > 0).then(|| Edit::new(start..start + count, ""))
        })
        .collect();
    change_lines(doc, edits);
}

/// Makes edits at the starts of lines or of what is in them. The same text stays selected.
pub fn change_lines(doc: &mut Document, edits: Vec<Edit>) {
    let moved = |at: usize| {
        let mut to = at;
        for edit in edits.iter().filter(|e| e.range.start < at) {
            let taken = edit.range.end.min(at) - edit.range.start;
            to = to + edit.text.chars().count() - taken;
        }
        to
    };
    let Selection { anchor, head } = doc.selection();
    let after = Selection::new(moved(anchor), moved(head));
    doc.apply(edits, after, Kind::Whole);
}

/// The line around `at`, with its line end.
pub fn line_around(doc: &Document, at: usize) -> Selection {
    let text = doc.text();
    let line = text.char_to_line(at);
    let end = text.try_line_to_char(line + 1).unwrap_or(text.len_chars());
    Selection::new(text.line_to_char(line), end)
}

/// The selection, or the whole line when nothing is selected.
pub fn selected_or_line(doc: &Document) -> Range<usize> {
    let selection = doc.selection();
    if selection.is_empty() {
        line_around(doc, selection.head).range()
    } else {
        selection.range()
    }
}

/// Puts text on the clipboard.
pub fn copy(ctx: &egui::Context, text: &str) {
    if !text.is_empty() {
        // Windows programs expect "\r\n" at line ends.
        ctx.copy_text(normalize(text).replace('\n', "\r\n"));
    }
}
