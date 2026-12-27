//! Typing, pasting and deleting in the formatted view, so that no sign stays behind without
//! its partner, and text goes where it seems to go.

use super::Markdown;
use super::blocks::{Container, Kind, Line};
use super::compose::{Change, after_spaces, window};
use super::inline::Span;
use super::lines::{LONGEST, is_long, whole_text_of};
use super::para::Para;
use super::rich::{Mark, NEW_CODE};
use super::typing::SIGNS;
use crate::doc::{self, Document, Edit, Selection};
use std::ops::Range;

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
    // Two parts of one change can both want to delete the same characters.
    let mut end = 0;
    for edit in &mut edits {
        edit.range.start = edit.range.start.max(end);
        edit.range.end = edit.range.end.max(edit.range.start);
        end = edit.range.end;
    }
    doc.apply(edits, Selection::caret(caret), kind);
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
        if range.is_empty() {
            return self.insert(doc, range.start, text, kind);
        }
        let first = self.here_at(doc, range.start);
        let mut range = self.with_whole_pictures(doc, range);
        if range.end <= first.end() && range.end > first.text_start() {
            // The signs before a heading or an item are not part of its text.
            range.start = range.start.max(first.text_start());
        }
        let (left, right) = (self.para_at(doc, range.start), self.para_at(doc, range.end));
        if let (Some(left), Some(right)) = (&left, &right)
            && left.start() == right.start()
        {
            let (a, mut b) = (left.index(range.start), left.index(range.end));
            let next = after_spaces(left, b);
            if text.trim().is_empty() && left.text[b..next].contains(&'\t') && self.is_start(doc, &first, range.start) {
                // At the start of a line, a tab would make code of it.
                b = next;
            }
            let around = window(left, a..b);
            if a == b {
                return self.insert(doc, left.at[a], text, kind);
            }
            let is_plain = around == (a..b) && !text.contains('\n');
            if is_plain && !left.text[a..b].contains(&'\n') {
                crate::edits::replace(doc, left.at[a]..left.at[b], &self.escaped(&first, text), kind);
                return true;
            }
            if text.contains(|c| c == '\n' || SIGNS.contains(c)) {
                let change = self.compose(doc, (left, a), (right, b), "", None);
                return self.then_insert(doc, change, Vec::new(), text, kind);
            }
            let change = self.compose(doc, (left, a), (right, b), &self.escaped(&first, text), None);
            self.apply(doc, change, Vec::new(), kind);
            return true;
        }
        self.put_across(doc, range, text, kind)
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
