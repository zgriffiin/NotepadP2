//! Deleting text that starts in one block and ends in another. Tables and code keep their
//! shape unless they are deleted as a whole.

use super::Markdown;
use super::blocks::Kind;
use super::compose::after_spaces;
use super::edit::{Here, make, moved, prefix_of, smallest};
use super::escape::Place;
use super::para::Para;
use super::signs;
use super::typing::SIGNS;
use crate::doc::{self, Document, Edit};
use std::ops::Range;

/// One end of the deleted range, and the block it is in.
struct End {
    here: Here,
    pos: usize,
    block: Range<usize>,
    /// True for a table or for code, of which only a part is deleted.
    is_part: bool,
}

impl Markdown {
    /// True for a line of a block that needs its first and last lines.
    fn is_solid(&self, line: usize) -> bool {
        match self.lines.kind(line) {
            Kind::TableHead | Kind::TableRule | Kind::TableRow | Kind::WideRow => true,
            Kind::FenceOpen | Kind::FenceClose | Kind::FrontEdge | Kind::Front => true,
            Kind::Code => self.lines.block(line).len() > 1,
            _ => false,
        }
    }

    /// True for a line that a table or code can do without.
    fn is_spare(&self, line: usize) -> bool {
        matches!(
            self.lines.kind(line),
            Kind::TableRow | Kind::WideRow | Kind::Code | Kind::Front
        )
    }

    /// The positions of a block, from its first to its last character.
    fn range_of(&self, doc: &Document, block: &Range<usize>) -> Range<usize> {
        self.here(doc, block.start).start..self.here(doc, block.end - 1).end()
    }

    fn end_of(&self, doc: &Document, range: &Range<usize>, pos: usize) -> End {
        let here = self.here_at(doc, pos);
        let block = self.lines.block(here.line);
        let whole = self.range_of(doc, &block);
        let first = self.here(doc, block.start).text_start();
        let is_whole = range.start <= first && range.end >= whole.end;
        End {
            pos,
            is_part: self.is_solid(here.line) && !is_whole,
            here,
            block,
        }
    }

    /// True when the range is made of whole lines that can go without harm.
    fn is_whole_lines(&self, doc: &Document, range: &Range<usize>) -> bool {
        let text = doc.text();
        let (first, last) = (text.char_to_line(range.start), text.char_to_line(range.end));
        let at_start = |pos: usize, line: usize| pos == text.line_to_char(line);
        if !at_start(range.start, first) || !(at_start(range.end, last) || range.end == doc.len()) {
            return false;
        }
        let gone = first..if at_start(range.end, last) { last } else { last + 1 };
        let is_fine = |line: usize| {
            let block = self.lines.block(line);
            let is_inside = block.start >= gone.start && block.end <= gone.end;
            is_inside || block.into_iter().filter(|l| gone.contains(l)).all(|l| self.is_spare(l))
        };
        // Without the empty line between them, two blocks would become one.
        let is_text = |line: usize| line < self.lines.len() && !self.is_blank(line);
        let joins = first > 0
            && is_text(first - 1)
            && is_text(gone.end)
            && gone
                .clone()
                .any(|line| self.is_blank(line) && (line == first || line + 1 == gone.end));
        gone.is_empty() || (!joins && is_fine(gone.start) && is_fine(gone.end - 1))
    }

    /// Puts `text` in place of a range over several blocks.
    pub fn put_across(&mut self, doc: &mut Document, range: Range<usize>, text: &str, kind: doc::Kind) -> bool {
        if self.is_whole_lines(doc, &range) {
            let mut edits = vec![Edit::new(range.clone(), "")];
            if text.is_empty() {
                edits.extend(self.left_behind(doc, &range, true));
            }
            make(doc, edits, range.start, kind);
            return self.insert_after(doc, text, kind);
        }
        let first = self.end_of(doc, &range, range.start);
        let last = self.end_of(doc, &range, range.end);
        let is_language = first.here.read.kind == Kind::FenceOpen && first.pos >= first.here.text_start();
        if is_language && first.here.line == last.here.line {
            // The name of the language is text as any other.
            crate::edits::replace(doc, range, text, kind);
            return true;
        }
        if first.block == last.block && first.is_part {
            return self.put_in_solid(doc, first, last, text, kind);
        }
        if !first.is_part && !last.is_part {
            return self.put_between(doc, range, text, kind);
        }
        let (edits, caret) = self.cut_ends(doc, &first, &last);
        make(doc, edits, caret, kind);
        self.insert_after(doc, text, kind)
    }

    /// Deletes between two blocks, of which one is a table or code that keeps its shape.
    fn cut_ends(&self, doc: &Document, first: &End, last: &End) -> (Vec<Edit>, usize) {
        let (mut edits, mut caret) = (Vec::new(), first.pos);
        // From the end of the first block, or of what is left of it, to the start of the last.
        let from = self.range_of(doc, &first.block).end;
        let to = self.range_of(doc, &last.block).start;
        if first.is_part {
            (edits, caret) = self.cut(doc, &first.block, first.pos..from);
        } else if let Some(para) = self.para_at(doc, first.pos) {
            let change = self.without(doc, &para, para.index(first.pos)..para.text.len());
            // Signs before the deleted text can go with it.
            caret = change.caret;
            edits.extend(change.edit);
        } else if first.pos < from {
            edits.push(Edit::new(first.pos..from, ""));
        }
        let keeps_gap = !self.is_blank(first.here.line);
        if from < to && !doc.slice(from..to).trim().is_empty() {
            edits.push(Edit::new(from..to, if keeps_gap { "\n\n" } else { "\n" }));
        }
        if last.is_part {
            edits.extend(self.cut(doc, &last.block, to..last.pos).0);
        } else if let Some(para) = self.para_at(doc, last.pos) {
            let change = self.without(doc, &para, 0..para.index(last.pos));
            edits.extend(change.edit);
        }
        edits.retain(|e| doc.slice(e.range.clone()) != e.text);
        (edits, caret)
    }

    /// Puts text where other text was deleted.
    fn insert_after(&mut self, doc: &mut Document, text: &str, kind: doc::Kind) -> bool {
        self.sync(doc);
        let at = doc.selection().head;
        if !text.is_empty() {
            self.put_any(doc, at..at, text, kind);
        }
        true
    }

    /// Joins the text before the range with the text after it.
    fn put_between(&mut self, doc: &mut Document, range: Range<usize>, text: &str, kind: doc::Kind) -> bool {
        // A table or code at the end of the range goes as a whole.
        let para = |pos: usize| {
            self.para_at(doc, pos)
                .filter(|_| !self.is_solid(doc.text().char_to_line(pos)))
        };
        let (left, right) = (para(range.start), para(range.end));
        match (&left, &right) {
            (_, Some(right)) if self.keeps_sign(doc, &range, left.as_ref(), right) => {
                self.delete_above(doc, &range, kind);
            }
            (Some(left), Some(right)) => return self.join(doc, &range, left, right, text, kind),
            (None, Some(right)) if range.end >= right.start() => self.delete_from_gap(doc, &range, right, kind),
            _ => self.delete_to_gap(doc, range, left.as_ref(), kind),
        }
        self.insert_after(doc, text, kind)
    }

    /// True when the range has all of the text before a heading, an item or a quote, which then stays
    /// one.
    fn keeps_sign(&self, doc: &Document, range: &Range<usize>, left: Option<&Para>, right: &Para) -> bool {
        let (first, last) = (self.here_at(doc, range.start), self.here_at(doc, range.end));
        let is_item = last.read.item.is_some() && first.read.item.is_none();
        let is_inside = last.containers().len() > first.containers().len();
        let has_sign = is_item || is_inside || matches!(last.read.kind, Kind::Heading(_));
        let is_whole = range.start <= left.map_or(first.text_start(), Para::start);
        has_sign && is_whole && range.end == right.start()
    }

    /// Deletes the lines before the one at the end of the range.
    fn delete_above(&self, doc: &mut Document, range: &Range<usize>, kind: doc::Kind) {
        let (first, last) = (self.here_at(doc, range.start), self.here_at(doc, range.end));
        let is_apart = first.line == 0 || self.is_blank(first.line - 1);
        let gap = if is_apart || !(first.line..last.line).any(|line| self.is_blank(line)) {
            String::new()
        } else {
            let outer = last.containers().len() - usize::from(last.read.item.is_some());
            prefix_of(&last.containers()[..outer]).trim_end().to_owned() + "\n"
        };
        let gone = first.start..last.start;
        let mut edits = vec![Edit::new(gone.clone(), gap)];
        edits.extend(self.left_behind(doc, &gone, true));
        let caret = moved(&edits, range.end);
        make(doc, edits, caret, kind);
    }

    /// Puts the rest of one paragraph after the start of another.
    fn join(
        &mut self,
        doc: &mut Document,
        range: &Range<usize>,
        left: &Para,
        right: &Para,
        text: &str,
        kind: doc::Kind,
    ) -> bool {
        let (a, b) = (left.index(range.start), right.index(range.end));
        // Text without signs takes the place in the same step, with the looks of what was there.
        let is_plain = !text.trim().is_empty() && !text.contains(|c| c == '\n' || SIGNS.contains(c));
        let (text, rest) = if is_plain { (text, "") } else { ("", text) };
        let change = self.compose(doc, (left, a), (right, b), text, None);
        let mut more = self.left_behind(doc, range, false);
        let (here, kept) = (self.here_at(doc, range.end), self.here_at(doc, range.start));
        let heading_end = self.heading_end(doc, right);
        if heading_end.is_some() || here.containers() != kept.containers() {
            let next = self.lines.block(here.line).end;
            more.splice(0..0, self.gap_before(doc, next, kept.containers().len()));
        }
        // What made a heading of the text goes.
        more.splice(0..0, heading_end.map(|end| Edit::new(end, "")));
        self.then_insert(doc, change, more, rest, kind)
    }

    /// Deletes from an empty line into a paragraph.
    fn delete_from_gap(&self, doc: &mut Document, range: &Range<usize>, right: &Para, kind: doc::Kind) {
        // The text stays apart from the block above it, or it would become part of a table.
        let line = doc.text().char_to_line(range.start);
        let is_apart = line == 0 || self.is_blank(line - 1) || !self.is_blank(line);
        let mut gap = if is_apart { "" } else { "\n" }.to_owned();
        let mut start = range.start;
        let (first, inside) = (self.here(doc, line), self.here_at(doc, right.start()));
        let mut prefix = inside.prefix();
        if first.is_empty() && first.read.item.is_none() {
            // It goes on in the item that the empty line is in.
            let depth = first.containers().len().min(inside.containers().len());
            prefix = prefix_of(&inside.containers()[..depth]);
            start = first.start;
            gap += &prefix;
        } else if first.is_empty() {
            // More spaces before the text could make code of it.
            start = start.min(first.text_start());
        }
        let caret = start + gap.chars().count();
        // Spans that the range cuts in two keep their signs.
        let index = right.index(range.end);
        let rest = gap + &self.rest_of(doc, right, index, &format!("\n{prefix}"));
        let mut end = right.end().max(range.end);
        if after_spaces(right, index) == right.text.len() || matches!(inside.read.kind, Kind::Heading(_)) {
            // The closing signs would show, and the line under a heading would be a rule.
            end = self.heading_end(doc, right).map_or(end, |signs| signs.end);
        }
        let edit = smallest(doc, start..end, &rest);
        let more = self.left_behind(doc, range, false);
        make(doc, edit.into_iter().chain(more).collect(), caret, kind);
    }

    /// Deletes up to a line without text. An empty line goes, but the space between its
    /// neighbors stays.
    fn delete_to_gap(&self, doc: &mut Document, mut range: Range<usize>, left: Option<&Para>, kind: doc::Kind) {
        let line = doc.text().char_to_line(range.end);
        let more = self.left_behind(doc, &range, false);
        if left.is_some() && self.lines.kind(line) == Kind::Rule {
            range.end = self.here(doc, line).end();
        }
        let is_text = left.is_some() && self.is_blank(line) && line + 1 < self.lines.len();
        let gap = if is_text && !self.is_blank(line + 1) { "\n" } else { "" };
        let (mut start, mut from) = (range.start, range.start);
        let mut edits = Vec::new();
        if let Some(left) = left {
            // The part of the paragraph that stays keeps its signs in pairs.
            let end = left.text.len();
            let change = self.compose(doc, (left, left.index(start)), (left, end), "", None);
            start = change.caret;
            from = left.end();
            edits.extend(change.edit);
        } else if range.end == doc.len() {
            start = self.start_of(doc, range.start);
            from = start;
        }
        edits.push(Edit::new(from..range.end, gap));
        edits.extend(more);
        make(doc, edits, start, kind);
    }

    /// The lines after a deleted range that were inside an item which is gone, moved out to
    /// where the text before the range is.
    fn left_behind(&self, doc: &Document, range: &Range<usize>, is_lines: bool) -> Vec<Edit> {
        let text = doc.text();
        let (first, last) = (text.char_to_line(range.start), text.char_to_line(range.end));
        if is_lines && text.line_to_char(last) != range.end {
            return Vec::new();
        }
        let before = |line: usize| line.checked_sub(1).map(|l| *self.lines.state(l)).unwrap_or_default();
        let (kept, inside) = if is_lines {
            (before(first), before(last))
        } else {
            (*self.lines.state(first), *self.lines.state(last))
        };
        let depth = kept.containers().len();
        let gone = inside.containers().get(depth..).unwrap_or_default();
        if gone.is_empty() || gone.iter().any(|c| c.is_quote()) {
            return Vec::new();
        }
        let by = gone.iter().map(|c| c.indent()).sum();
        let from = if is_lines { last } else { self.lines.block(last).end };
        let end = self.items_end(doc, from.saturating_sub(1), depth, 0);
        self.moved_out(doc, from..end, by)
    }

    /// The start of the line, when only signs are between it and `pos`.
    fn start_of(&self, doc: &Document, pos: usize) -> usize {
        let here = self.here_at(doc, pos);
        if pos <= here.text_start() { here.start } else { pos }
    }

    /// Both ends are in one table, or in one piece of code.
    fn put_in_solid(&mut self, doc: &mut Document, first: End, last: End, text: &str, kind: doc::Kind) -> bool {
        let (edits, caret) = self.cut(doc, &first.block, first.pos..last.pos);
        make(doc, edits, caret, kind);
        self.insert_after(doc, text, kind)
    }

    /// Where the text between the first and the last line of a piece of code is. The last one can
    /// be missing.
    pub fn inside_fences(&self, doc: &Document, block: &Range<usize>) -> Range<usize> {
        let last = self.here(doc, block.end - 1);
        let is_edge = matches!(last.read.kind, Kind::FenceClose | Kind::FrontEdge) && block.len() > 1;
        let start = doc.text().line_to_char(block.start + 1);
        let end = if is_edge {
            self.here(doc, block.end - 2).end()
        } else {
            last.end()
        };
        start..end.max(start)
    }

    /// Deletes a part of a table or of code, and keeps the signs that hold it together.
    /// Returns where the caret then goes, too.
    fn cut(&self, doc: &Document, block: &Range<usize>, range: Range<usize>) -> (Vec<Edit>, usize) {
        let is_table = self.lines.kind(block.start) == Kind::TableHead;
        if !is_table {
            // The lines with the fences stay, with their line ends.
            let inside = self.inside_fences(doc, block);
            let (from, to) = (range.start.max(inside.start), range.end.min(inside.end));
            let edits = (from < to).then(|| Edit::new(from..to, ""));
            return (edits.into_iter().collect(), range.start);
        }
        let (mut edits, mut caret) = (Vec::new(), None);
        let text = doc.text();
        let lines = text.char_to_line(range.start)..text.char_to_line(range.end) + 1;
        let lines = lines.start.max(block.start)..lines.end.min(block.end);
        for line in lines.filter(|&l| self.lines.kind(l) != Kind::TableRule) {
            let here = self.here(doc, line);
            if here.end() < range.start || here.start >= range.end {
                continue;
            }
            for cell in signs::cells(&here.chars, here.read.text.clone()) {
                let cell = signs::reach(&here.chars, cell, range.start.saturating_sub(here.start));
                let para = Para::new(&self.lines, &here.chars, cell, here.start, Place::Cell);
                let (a, b) = (para.index(range.start), para.index(range.end));
                if para.end() == range.start {
                    caret = Some(range.start);
                }
                if a < b && para.start() < range.end && para.end() > range.start {
                    let change = self.without(doc, &para, a..b);
                    caret = caret.or(Some(change.caret));
                    edits.extend(change.edit);
                }
            }
        }
        (edits, caret.unwrap_or(range.start))
    }
}
