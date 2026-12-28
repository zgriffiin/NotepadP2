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
    /// True when all of the lines get another look.
    is_look: bool,
    /// The other lines of the paragraphs before and after the selection, which can change with it.
    around: (usize, usize),
    /// The place of such a backslash, and whether it is in the last line.
    escaped: Option<(usize, bool)>,
}

/// The signs that close a heading, by their place in the line.
fn closing(here: &Here) -> Option<usize> {
    let is_heading = matches!(here.read.kind, Kind::Heading(_));
    let mut end = here.chars.iter().enumerate().skip(here.read.text.end);
    end.find(|(_, c)| **c == '#').map(|(i, _)| i).filter(|_| is_heading)
}

impl Markdown {
    /// How the lines of a range end before `text` takes its place, or before all of them get another
    /// look. A heading in a text of several lines stays as it is. `None` for a very long line.
    pub fn ends(&self, doc: &Document, range: &Range<usize>, text: Option<&str>) -> Option<Ends> {
        if self.is_beside_long(doc, range) {
            return None;
        }
        let (first, last) = (self.here_at(doc, range.start), self.here_at(doc, range.end));
        let is_text = matches!(first.read.kind, Kind::Paragraph | Kind::Heading(_));
        let is_heading = |line: &usize| matches!(self.lines.kind(*line), Kind::Heading(_));
        // After an edit, the caret is in the first line of the range or in the last with text.
        let headings = (first.line..=last.line).rev().filter(is_heading);
        let mut headings = headings.take(if text.is_some() { 1 } else { usize::MAX });
        let is_closed = closing(&first).is_some() || headings.any(|line| closing(&self.here(doc, line)).is_some());
        let escaped = self.escaped_end(doc, &last).map(|at| (at, true));
        let escaped = escaped.or_else(|| Some((self.escaped_end(doc, &first)?, false)));
        // It goes with the text that is replaced.
        let is_replaced = |at: usize| text.is_some() && range.contains(&at) && range.contains(&(at + 1));
        Some(Ends {
            version: doc.version(),
            is_open: is_text && !is_closed && !text.is_some_and(|text| text.contains('\n')),
            is_look: text.is_none(),
            around: if text.is_none() {
                self.around(first.line, last.line)
            } else {
                (0, 0)
            },
            escaped: escaped.filter(|(at, _)| !is_replaced(*at)),
        })
    }

    /// How many lines of the same paragraphs are before the first line and after the last one.
    fn around(&self, first: usize, last: usize) -> (usize, usize) {
        let end = self.lines.block(last).end;
        let is_under = matches!(self.lines.kind(end - 1), Kind::Underline(_));
        let end = end - usize::from(is_under);
        (first - self.lines.block(first).start, end.saturating_sub(last + 1))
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
        let line = |at| doc.text().char_to_line(at);
        let selected = doc.selection().range();
        let mut lines = vec![line(change.start), line(caret)];
        if ends.is_look {
            // The change can hold other lines too, and those were not looked at before it.
            let first = line(selected.start).saturating_sub(ends.around.0);
            let last = line(selected.end) + ends.around.1;
            let changed = lines[0]..=line(change.start + change.inserted);
            lines = (first..=last).filter(|line| changed.contains(line)).collect();
        }
        lines.dedup();
        for line in lines.into_iter().filter(|_| ends.is_open) {
            let here = self.here(doc, line);
            edits.extend(closing(&here).map(|sign| Edit::new(here.start + sign..here.start + sign, "\\")));
        }
        let sign = ends.escaped.and_then(|(at, is_last)| {
            let line = line(if is_last { selected.end } else { selected.start });
            Self::moved_sign(doc, &change, at, line)
        });
        if let Some(sign) = sign {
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
        let steps = doc.steps();
        doc.apply(edits, selection, Whole::Whole);
        // One undo takes this back with the edit.
        doc.join_steps(steps.saturating_sub(1));
        self.sync(doc);
        if let Some(pending) = &mut self.pending {
            (pending.at, pending.version) = (selection.head, doc.version());
        }
    }

    /// Where the backslash of a `#` is after a change: at the end of its line, when the change wrote
    /// it again. Any other one belongs to the text, such as a path.
    fn moved_sign(doc: &Document, change: &Change, at: usize, line: usize) -> Option<usize> {
        let text = doc.text();
        let is_sign = |at: usize| text.get_char(at) == Some('\\') && text.get_char(at + 1) == Some('#');
        if !(change.start..change.start + change.removed).contains(&at) {
            return Some(change.moved(at)).filter(|at| is_sign(*at));
        }
        let start = text.line_to_char(line);
        let line: Vec<char> = text.line(line).chars().collect();
        let end = line.iter().rposition(|c| !c.is_whitespace() && !"*_~`".contains(*c))?;
        let sign = line[..=end].iter().rposition(|c| *c != '#')?;
        let is_after_space = sign == 0 || line[sign - 1].is_whitespace();
        // New text can end right before it.
        let is_there = is_after_space || start + sign == doc.selection().head;
        let written = change.start..change.start + change.inserted;
        Some(start + sign).filter(|at| is_there && is_sign(*at) && written.contains(at))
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
