//! What is put right after an edit: a sign at the end of a heading or a cell that has come to mean
//! something else than before.

use super::Markdown;
use super::blocks::Kind;
use super::edit::Here;
use super::inline;
use crate::doc::{Change, Document, Edit, Kind as Whole, Selection};
use std::ops::Range;

/// The `#` signs at the ends of the lines that are edited. After a space at the end of a heading,
/// they close it and do not show, unless they have a backslash.
pub struct Ends {
    version: u64,
    /// True for text without any signs that close a heading.
    is_open: bool,
    /// The place of such a backslash.
    escaped: Option<usize>,
}

/// The signs that close a heading, by their place in the line.
fn closing(here: &Here) -> Option<usize> {
    let is_heading = matches!(here.read.kind, Kind::Heading(_));
    let mut end = here.chars.iter().enumerate().skip(here.read.text.end);
    end.find(|(_, c)| **c == '#').map(|(i, _)| i).filter(|_| is_heading)
}

impl Markdown {
    /// How the lines of a range end before an edit. `None` for a very long line.
    pub fn ends(&self, doc: &Document, range: &Range<usize>) -> Option<Ends> {
        if self.is_beside_long(doc, range) {
            return None;
        }
        let (first, last) = (self.here_at(doc, range.start), self.here_at(doc, range.end));
        let is_text = matches!(first.read.kind, Kind::Paragraph | Kind::Heading(_));
        let mut lines = first.line..=last.line;
        let is_closed =
            |line| matches!(self.lines.kind(line), Kind::Heading(_)) && closing(&self.here(doc, line)).is_some();
        Some(Ends {
            version: doc.version(),
            is_open: is_text && !lines.any(is_closed),
            escaped: self.escaped_end(doc, &last).or_else(|| self.escaped_end(doc, &first)),
        })
    }

    /// The place of the backslash before the `#` signs at the end of a heading.
    fn escaped_end(&self, doc: &Document, here: &Here) -> Option<usize> {
        if !matches!(here.read.kind, Kind::Heading(_)) {
            return None;
        }
        let text: String = here.chars.iter().collect();
        let start = text.trim_end().trim_end_matches('#').strip_suffix('\\')?;
        let at = here.start + start.chars().count();
        (here.chars.get(at + 1 - here.start) == Some(&'#') && self.is_escape(doc, at)).then_some(at)
    }

    /// True for a backslash that does not show.
    fn is_escape(&self, doc: &Document, at: usize) -> bool {
        let is_it = |s: &inline::Span, places: &[usize]| s.kind == inline::Kind::Escaped && places[s.open.start] == at;
        self.para_at(doc, at)
            .is_some_and(|para| para.spans.iter().any(|s| is_it(s, &para.at)))
    }

    /// Keeps a `#` that was text as text after an edit, and takes its backslash away when that would
    /// show. Keeps a backslash at the end of a cell away from the sign after it.
    pub fn settle(&mut self, doc: &mut Document, ends: Option<Ends>) {
        let Some(ends) = ends else { return };
        let changes = doc.changes_since(ends.version);
        let Some(change) = changes.and_then(|changes| changes.copied().reduce(Change::and)) else {
            return;
        };
        self.sync(doc);
        let caret = doc.selection().head;
        if self.is_beside_long(doc, &(change.start..caret.max(change.start))) {
            return;
        }
        let mut edits: Vec<Edit> = self.cell_end(doc, caret).into_iter().collect();
        let (first, last) = (self.here_at(doc, change.start), self.here_at(doc, caret));
        let is_other = first.line != last.line;
        for here in [Some(first), Some(last).filter(|_| is_other)].into_iter().flatten() {
            if let Some(sign) = closing(&here).filter(|_| ends.is_open) {
                let at = here.start + sign;
                edits.push(Edit::new(at..at, "\\"));
            }
        }
        if let Some(sign) = ends.escaped.and_then(|at| self.moved_sign(doc, &change, at)) {
            let line = doc.text().char_to_line(sign);
            let is_followed = |edit: &Edit| doc.text().char_to_line(edit.range.start) == line;
            if edits.iter().any(is_followed) || !self.is_escape(doc, sign) {
                edits.push(Edit::new(sign..sign + 1, ""));
            }
        }
        if edits.is_empty() {
            return;
        }
        edits.sort_by_key(|edit| edit.range.start);
        let moved = |at: usize| {
            let before = edits.iter().filter(|edit| edit.range.start < at);
            before.fold(at, |to, edit| to + edit.text.len() - edit.range.len())
        };
        let selection = doc.selection();
        let selection = Selection::new(moved(selection.anchor), moved(selection.head));
        doc.apply(edits, selection, Whole::Whole);
        self.sync(doc);
        if let Some(pending) = &mut self.pending {
            (pending.at, pending.version) = (selection.head, doc.version());
        }
    }

    /// Where the backslash of a `#` is after a change: the last one in the line of the caret when
    /// the change wrote it again.
    fn moved_sign(&self, doc: &Document, change: &Change, at: usize) -> Option<usize> {
        let text = doc.text();
        let is_sign = |at: usize| text.get_char(at) == Some('\\') && text.get_char(at + 1) == Some('#');
        if !(change.start..change.start + change.removed).contains(&at) {
            return Some(change.moved(at)).filter(|at| is_sign(*at));
        }
        let here = self.here_at(doc, doc.selection().head);
        (here.start..here.end()).rev().find(|at| is_sign(*at))
    }

    /// The space after a backslash that would take the `|` after it into the cell.
    fn cell_end(&self, doc: &Document, caret: usize) -> Option<Edit> {
        let text = doc.text();
        let kind = self.lines.kind(text.char_to_line(caret));
        if !matches!(kind, Kind::TableHead | Kind::TableRow | Kind::WideRow) || text.get_char(caret) != Some('|') {
            return None;
        }
        let mut before = text.chars_at(caret);
        before.reverse();
        let is_odd = before.take_while(|c| *c == '\\').count() % 2 == 1;
        is_odd.then(|| Edit::new(caret..caret, " "))
    }
}
