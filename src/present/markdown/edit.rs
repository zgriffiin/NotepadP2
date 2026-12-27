//! Typing, pasting and deleting in the formatted view, so that no sign stays behind without
//! its partner, and text goes where it seems to go.

use super::Markdown;
use super::blocks::{Container, Kind, Line};
use super::compose::{Change, after_spaces, before_spaces, window};
use super::escape::Place;
use super::inline::Span;
use super::lines::{LONGEST, is_long, whole_text_of};
use super::para::Para;
use super::rich::{Mark, NEW_CODE};
use super::typing::SIGNS;
use crate::doc::{self, Document, Edit, Selection};
use std::ops::Range;

/// A row with too many cells shows as it is written, and stays one line of the table.
fn put_in_wide_row(doc: &mut Document, here: &Here, range: Range<usize>, text: &str, kind: doc::Kind) {
    if text.trim().is_empty() && here.is_row_start(range.start) && range.end == here.end() {
        let caret = range.start + 2;
        make(doc, vec![Edit::new(range, here.empty_row())], caret, kind);
        return;
    }
    let text = text.trim_end_matches('\n').replace('\n', " ");
    let text = here.kept_as_row(doc, &range, text);
    crate::edits::replace(doc, range, &text, kind);
}

/// The looks of the text that is typed next, as long as the caret stays where it is.
pub struct Pending {
    pub at: usize,
    pub version: u64,
    pub marks: Vec<Mark>,
}

/// A line, as it is read.
pub struct Here {
    pub line: usize,
    /// The position of its first character.
    pub start: usize,
    pub chars: Vec<char>,
    pub read: Line,
}

impl Here {
    pub fn text_start(&self) -> usize {
        self.start + self.read.text.start
    }

    /// The position after the last character.
    pub fn end(&self) -> usize {
        self.start + self.chars.len()
    }

    /// True for a line with signs but no text of its own.
    pub fn is_empty(&self) -> bool {
        self.chars[self.read.text.clone()].iter().all(|c| c.is_whitespace())
    }

    pub fn containers(&self) -> &[Container] {
        self.read.after.containers()
    }

    /// What is before the text of an item when it is an item no more.
    pub fn outside(&self) -> String {
        let outer = &self.containers()[..self.containers().len().saturating_sub(1)];
        let before = self
            .read
            .item
            .as_ref()
            .map_or(&[][..], |i| &self.chars[..i.marker.start]);
        if before.iter().any(|c| *c != '>' && !c.is_whitespace()) {
            // Items can start on the same line.
            return before.iter().collect();
        }
        prefix_of(outer)
    }

    /// What a line that goes on in the same quotes and items starts with.
    pub fn prefix(&self) -> String {
        prefix_of(self.containers())
    }
}

pub fn prefix_of(containers: &[Container]) -> String {
    let signs = containers.iter().map(|c| {
        if c.is_quote() {
            "> ".to_owned()
        } else {
            " ".repeat(c.indent())
        }
    });
    signs.collect()
}

/// `text` in place of `range`, without the characters at both ends that stay the same.
pub fn smallest(doc: &Document, range: Range<usize>, text: &str) -> Option<Edit> {
    let old: Vec<char> = doc.text().slice(range.clone()).chars().collect();
    let new: Vec<char> = text.chars().collect();
    let first = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let most = old.len().min(new.len()) - first;
    let last = old.iter().rev().zip(new.iter().rev()).take(most);
    let last = last.take_while(|(a, b)| a == b).count();
    if old.len() == new.len() && first == old.len() {
        return None;
    }
    let text: String = new[first..new.len() - last].iter().collect();
    Some(Edit::new(range.start + first..range.end - last, text))
}

pub fn make(doc: &mut Document, mut edits: Vec<Edit>, caret: usize, kind: doc::Kind) {
    edits.retain(|edit| !edit.range.is_empty() || !edit.text.is_empty());
    // Two parts of one change can both want to delete the same characters.
    let mut end = 0;
    for edit in &mut edits {
        edit.range.start = edit.range.start.max(end);
        edit.range.end = edit.range.end.max(edit.range.start);
        end = edit.range.end;
    }
    doc.apply(edits, Selection::caret(caret), kind);
}

/// Where a place is after edits.
pub fn moved(edits: &[Edit], at: usize) -> usize {
    let before = edits.iter().filter(|e| e.range.start <= at);
    before.fold(at, |to, e| {
        (to + e.text.chars().count()).saturating_sub(e.range.end.min(at) - e.range.start)
    })
}

impl Markdown {
    pub fn here(&self, doc: &Document, line: usize) -> Here {
        let text = doc.text();
        let chars = whole_text_of(text, line);
        let mut read = self.lines.line(text, line);
        if is_long(text, line) && read.text.end + 2 > LONGEST {
            // Only the start of the line was read.
            read.text.end = chars.len();
        }
        Here {
            line,
            start: text.line_to_char(line),
            chars,
            read,
        }
    }

    pub fn here_at(&self, doc: &Document, pos: usize) -> Here {
        self.here(doc, doc.text().char_to_line(pos))
    }

    pub fn para_at(&self, doc: &Document, pos: usize) -> Option<Para> {
        Para::at(&self.lines, doc, pos)
    }

    /// True when a line of the range is so long that it is not read to its end. It is edited as
    /// plain text.
    pub fn is_beside_long(&self, doc: &Document, range: &Range<usize>) -> bool {
        let text = doc.text();
        [range.start, range.end]
            .iter()
            .any(|pos| is_long(text, text.char_to_line(*pos)))
    }

    pub fn is_blank(&self, line: usize) -> bool {
        self.lines.kind(line) == Kind::Blank
    }

    /// What `kind` of edit makes of the change.
    pub fn apply(&mut self, doc: &mut Document, change: Change, more: Vec<Edit>, kind: doc::Kind) {
        let edits = change.edit.into_iter().chain(more).collect();
        make(doc, edits, change.caret, kind);
        self.pending = change.pending.map(|marks| Pending {
            at: doc.selection().head,
            version: doc.version(),
            marks,
        });
    }

    pub fn take_pending(&mut self, doc: &Document, at: usize) -> Option<Vec<Mark>> {
        let marks = self.pending_at(doc, at);
        self.pending = None;
        marks
    }

    pub fn pending_at(&self, doc: &Document, at: usize) -> Option<Vec<Mark>> {
        let pending = self
            .pending
            .as_ref()
            .filter(|p| p.at == at && p.version == doc.version())?;
        // What was written around a link or code belongs to the text it was read from.
        let marks = pending.marks.iter().filter(|m| !matches!(m, Mark::Link(_)));
        let marks = marks.map(|m| {
            if matches!(m, Mark::Code(_)) {
                Mark::Code(NEW_CODE)
            } else {
                *m
            }
        });
        Some(marks.collect())
    }

    /// Puts `text` in place of `range`. False when nothing here stands in the way of that.
    pub fn put(&mut self, doc: &mut Document, range: Range<usize>, text: &str, kind: doc::Kind) -> bool {
        if self.is_beside_long(doc, &range) {
            return false;
        }
        let first = self.here_at(doc, range.start);
        if first.read.kind == Kind::WideRow && range.end <= first.end() {
            put_in_wide_row(doc, &first, range, text, kind);
            return true;
        }
        if range.is_empty() {
            return self.insert(doc, range.start, text, kind);
        }
        let mut range = self.with_whole_pictures(doc, range);
        if range.end <= first.end() && range.end > first.text_start() {
            // The signs before a heading or an item are not part of its text.
            range.start = range.start.max(first.text_start());
        }
        let (left, right) = (self.para_at(doc, range.start), self.para_at(doc, range.end));
        if let (Some(left), Some(right)) = (&left, &right)
            && left.start() == right.start()
        {
            // Of a cell, the one of the later place can have a space more.
            let para = right;
            let (a, mut b) = (para.index(range.start), para.index(range.end));
            let next = after_spaces(para, b);
            if text.trim().is_empty() && para.text[b..next].contains(&'\t') && self.is_start(doc, &first, range.start) {
                // At the start of a line, a tab would make code of it.
                b = next;
            }
            let around = window(para, a..b);
            if a == b {
                return self.insert(doc, para.at[a], text, kind);
            }
            if text.trim().is_empty() {
                let part = self.with_last_line(doc, para, a..b);
                if let Some(change) = self.emptied(doc, para, part.clone()) {
                    return self.then_insert(doc, change, Vec::new(), text, kind);
                }
                if part != (a..b) {
                    let change = self.compose(doc, (para, part.start), (para, part.end), "", None);
                    return self.then_insert(doc, change, Vec::new(), "", kind);
                }
            }
            let is_plain = around == (a..b) && !text.contains('\n');
            if is_plain && !para.text[a..b].contains(&'\n') {
                crate::edits::replace(doc, para.at[a]..para.at[b], &self.escaped(&first, text), kind);
                return true;
            }
            if text.contains(|c| c == '\n' || SIGNS.contains(c)) {
                let change = self.without(doc, para, a..b);
                return self.then_insert(doc, change, Vec::new(), text, kind);
            }
            let change = self.compose(doc, (para, a), (para, b), &self.escaped(&first, text), None);
            self.apply(doc, change, Vec::new(), kind);
            return true;
        }
        self.put_across(doc, range, text, kind)
    }

    /// What comes after the text of a heading and belongs to it: the closing signs of `# One #`,
    /// or the line under it. `None` for text that is no heading.
    pub fn heading_end(&self, doc: &Document, para: &Para) -> Option<Range<usize>> {
        let line = doc.text().char_to_line(para.start());
        if let Kind::Heading(_) = self.lines.kind(line) {
            return Some(para.end()..self.here(doc, line).end());
        }
        let last = self.lines.block(line).end - 1;
        let is_under = matches!(self.lines.kind(last), Kind::Underline(_));
        // Of a very long paragraph, only one line is there.
        let is_whole = doc.text().char_to_line(para.end()) + 1 == last;
        (is_under && is_whole).then(|| para.end()..self.here(doc, last).end())
    }

    /// The change that deletes all of the text of a block that is something else without it: the
    /// line under a heading would be a rule, a row without a `|` would end its table, and the first `|`
    /// would be the start of the row.
    fn emptied(&self, doc: &Document, para: &Para, part: Range<usize>) -> Option<Change> {
        if before_spaces(para, part.start) > 0 || after_spaces(para, part.end) < para.text.len() {
            return None;
        }
        let (start, mut end, mut row) = (para.start(), para.end(), "");
        if para.place == Place::Cell {
            let here = self.here_at(doc, start);
            let has_sign = here.chars.contains(&'|');
            row = here
                .is_row_start(start)
                .then_some(if has_sign { "| " } else { "|  |" })?;
        } else {
            end = self
                .heading_end(doc, para)
                .filter(|end| !doc.slice(end.clone()).trim().is_empty())?
                .end;
        }
        Some(Change {
            edit: Some(Edit::new(start..end, row)),
            caret: start + row.len().min(2),
            pending: None,
        })
    }

    /// The part to delete, with the line end before it when nothing would be left between that and
    /// the line under a heading, which would then be a rule.
    fn with_last_line(&self, doc: &Document, para: &Para, part: Range<usize>) -> Range<usize> {
        let start = before_spaces(para, part.start);
        let is_last = after_spaces(para, part.end) == para.text.len();
        let is_whole = para.text[start..part.start].contains(&'\n');
        if is_last && is_whole && self.heading_end(doc, para).is_some() {
            return start..part.end;
        }
        part
    }

    /// The change that deletes a part of a paragraph.
    pub fn without(&self, doc: &Document, para: &Para, part: Range<usize>) -> Change {
        self.emptied(doc, para, part.clone())
            .unwrap_or_else(|| self.compose(doc, (para, part.start), (para, part.end), "", None))
    }

    /// Puts `text` in place of `range`, as plain text where nothing stands in the way of that.
    pub fn put_any(&mut self, doc: &mut Document, range: Range<usize>, text: &str, kind: doc::Kind) {
        if !self.put(doc, range.clone(), text, kind) {
            crate::edits::replace(doc, range, text, kind);
        }
    }

    /// A picture without a text shows the name of its file, which goes as a whole.
    fn with_whole_pictures(&self, doc: &Document, range: Range<usize>) -> Range<usize> {
        let whole = |pos: usize| {
            let para = self.para_at(doc, pos)?;
            let holds = |s: &&Span| {
                let place = para.at[s.whole().start]..para.at[s.whole().end];
                s.is_whole() && place.start < pos && pos < place.end
            };
            let span = para.spans.iter().find(holds)?;
            Some(para.at[span.whole().start]..para.at[span.whole().end])
        };
        let start = whole(range.start).map_or(range.start, |r| r.start);
        start..whole(range.end).map_or(range.end, |r| r.end)
    }

    /// Makes the change and `more` after it, and puts text at the caret.
    pub fn then_insert(
        &mut self,
        doc: &mut Document,
        change: Change,
        more: Vec<Edit>,
        text: &str,
        kind: doc::Kind,
    ) -> bool {
        self.apply(doc, change, more, kind);
        self.sync(doc);
        let caret = doc.selection().head;
        if !text.is_empty() && !self.insert(doc, caret, text, kind) {
            crate::edits::replace(doc, caret..caret, text, kind);
        }
        true
    }

    /// Text for a table cell keeps the table as it is.
    pub fn escaped(&self, here: &Here, text: &str) -> String {
        if !matches!(here.read.kind, Kind::TableHead | Kind::TableRow) {
            return text.to_owned();
        }
        let text = text.trim_end_matches('\n').replace('\n', " ");
        text.replace("\\|", "|").replace('|', "\\|")
    }
}
