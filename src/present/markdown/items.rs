//! Items of lists: the next one, moving them in and out, and their numbers.

use super::Markdown;
use super::blocks::{Container, Kind};
use super::edit::{Here, make, prefix_of};
use super::signs;
use crate::doc::{self, Document, Edit, Selection};
use std::ops::Range;

impl Markdown {
    /// The line ends and signs before the text that follows a paragraph: a new item in a list,
    /// or else a new paragraph.
    pub fn next_start(&self, doc: &Document, here: &Here) -> String {
        let first = self.here(doc, self.lines.block(here.line).start);
        let prefix = here.prefix();
        let Some(item) = first
            .read
            .item
            .as_ref()
            .filter(|_| !matches!(here.read.kind, Kind::Heading(_)))
        else {
            return format!("\n{}\n{prefix}", prefix.trim_end());
        };
        let depth = first.containers().len() - 1;
        let outer = prefix_of(&first.containers()[..depth]);
        let marker: String = first.chars[item.marker.clone()].iter().collect();
        // Some files give every item the same number; that stays so.
        let shown = first.containers()[depth].number;
        let marker = match marker[..marker.len() - 1].parse::<u32>() {
            Ok(number) if number == shown => format!("{}{}", number.saturating_add(1), &marker[marker.len() - 1..]),
            _ => marker,
        };
        let spaces = first.chars[item.marker.end..]
            .iter()
            .take_while(|c| c.is_whitespace())
            .count();
        let spaces = " ".repeat(spaces.clamp(1, 4));
        let check = if item.task.is_some() { "[ ] " } else { "" };
        // A list with empty lines between its items gets one more.
        let is_loose = first.line > 1
            && self.is_blank(first.line - 1)
            && self
                .lines
                .state(first.line - 1)
                .containers()
                .get(depth)
                .is_some_and(|c| !c.is_quote());
        let gap = if is_loose {
            format!("\n{}", outer.trim_end())
        } else {
            String::new()
        };
        format!("{gap}\n{outer}{marker}{spaces}{check}")
    }

    /// Gives the items after the one in `block` the next number, as far as they count up.
    pub fn count_on(&self, doc: &Document, block: Range<usize>) -> Vec<Edit> {
        let first = self.here(doc, block.start);
        let depth = first.containers().len().saturating_sub(1);
        let number = |here: &Here| {
            let item = here.read.item.as_ref()?;
            let digits = here.start + item.marker.start..here.start + item.marker.end - 1;
            Some((doc.slice(digits.clone()).parse::<u32>().ok()?, digits))
        };
        let Some((mut last, _)) = number(&first) else {
            return Vec::new();
        };
        let mut edits = Vec::new();
        let mut line = block.end;
        while line < self.lines.len() && self.lines.state(line).containers().len() > depth {
            let here = self.here(doc, line);
            line += 1;
            if here.containers().len() != depth + 1 || here.read.item.is_none() {
                continue;
            }
            match number(&here) {
                Some((next, digits)) if next == last + 1 => {
                    edits.push(Edit::new(digits, (next + 1).to_string()));
                    last = next;
                }
                _ => break,
            }
        }
        edits
    }

    /// An empty item becomes an empty line after the list, or an item of the list around it.
    pub fn end_list(&mut self, doc: &mut Document, here: &Here) {
        let containers = here.containers();
        let outer = &containers[..containers.len() - 1];
        if outer.last().is_some_and(|c| !c.is_quote()) {
            self.shift_items(doc, true);
            return;
        }
        let prefix = prefix_of(outer);
        let above = here.line > 0 && !self.is_blank(here.line - 1);
        let text = if above {
            format!("{}\n{prefix}", prefix.trim_end())
        } else {
            prefix.clone()
        };
        let caret = here.start + text.chars().count();
        let mut edits = vec![Edit::new(here.start..here.end(), text)];
        let end = self.items_end(doc, here.line, outer.len(), here.line);
        edits.extend(self.moved_out(doc, here.line + 1..end, containers[outer.len()].indent()));
        make(doc, edits, caret, doc::Kind::Whole);
    }

    /// Moves the selected items one list further in, or out. False when there are none.
    pub fn shift_items(&mut self, doc: &mut Document, out: bool) -> bool {
        let range = doc.selection().range();
        let text = doc.text();
        let (first, last) = (text.char_to_line(range.start), text.char_to_line(range.end));
        let first = self.lines.block(first).start;
        let top = self.here(doc, first);
        if top.read.item.is_none() {
            return false;
        }
        let depth = top.containers().len() - 1;
        let outer = &top.containers()[..depth];
        let by = if out {
            // As far as this item is from the one that it is inside of.
            let far = self.marker_above(doc, &top).unwrap_or(0);
            let parent = outer.last().filter(|c| !c.is_quote());
            parent.map(|c| if far > 0 { far } else { c.indent() })
        } else {
            let before = first.checked_sub(1).map(|l| *self.lines.state(l));
            let before = before.filter(|s| {
                s.containers()
                    .iter()
                    .zip(outer)
                    .all(|(a, b)| a.is_quote() == b.is_quote())
            });
            let sibling = before.and_then(|s| s.containers().get(depth).copied());
            sibling.filter(|c| !c.is_quote()).map(|c| c.indent())
        };
        let Some(by) = by else { return true };
        let end = self.items_end(doc, first, depth, last);
        let mut edits = Vec::new();
        for line in first..end {
            let here = self.here(doc, line);
            if here.chars.iter().all(|c| c.is_whitespace()) {
                continue;
            }
            let by = isize::try_from(by).unwrap_or(0);
            edits.push(indented(&here, if out { -by } else { by }));
            if let Some(item) = here.read.item.filter(|_| !out && line == first)
                && item.marker.len() > 1
            {
                // The list inside starts with its own first number.
                let digits = here.start + item.marker.start..here.start + item.marker.end - 1;
                if doc.slice(digits.clone()) != "1" {
                    edits.push(Edit::new(digits, "1"));
                }
            }
        }
        let moved = |at: usize| {
            let before = edits.iter().filter(|e| e.range.start <= at);
            before.fold(at, |to, e| {
                (to + e.text.chars().count()).saturating_sub(e.range.end.min(at) - e.range.start)
            })
        };
        let Selection { anchor, head } = doc.selection();
        let after = Selection::new(moved(anchor), moved(head));
        doc.apply(edits, after, doc::Kind::Whole);
        true
    }

    /// How many columns the sign of an item is from the one of the item that it is inside of.
    fn marker_above(&self, doc: &Document, here: &Here) -> Option<usize> {
        let depth = here.containers().len() - 1;
        let column = |here: &Here| Some(signs::column(&here.chars, here.read.item.as_ref()?.marker.start));
        let above = (0..here.line).rev().map(|line| self.here(doc, line));
        let mut above = above.take_while(|h| h.read.kind == Kind::Blank || h.containers().len() >= depth);
        let parent = above.find(|h| h.read.item.is_some() && h.containers().len() == depth)?;
        column(here)?.checked_sub(column(&parent)?)
    }

    /// The line after the items from `first` to the one with the line `last`, with the lists
    /// inside them.
    pub fn items_end(&self, doc: &Document, first: usize, depth: usize, last: usize) -> usize {
        let sample = self.lines.state(first).containers().get(..=depth).unwrap_or_default();
        let mut end = first + 1;
        while end < self.lines.len() {
            let inside = self.lines.state(end).containers();
            let is_like = |(a, b): (&Container, &Container)| a.is_quote() == b.is_quote();
            let is_inside = inside.len() > depth && inside.iter().zip(sample).all(is_like);
            let here = self.here(doc, end);
            let is_next = here.read.item.is_some() && here.containers().len() == depth + 1;
            if !is_inside || (is_next && end > last) {
                break;
            }
            end += 1;
        }
        end
    }

    /// Moves lines up to `by` columns to the left.
    pub fn moved_out(&self, doc: &Document, lines: Range<usize>, by: usize) -> Vec<Edit> {
        let by = isize::try_from(by).unwrap_or(0);
        let edits = lines.map(|line| indented(&self.here(doc, line), -by));
        edits.filter(|e| !e.range.is_empty()).collect()
    }
}

/// The edit that moves a line this many columns.
fn indented(here: &Here, by: isize) -> Edit {
    let (spaces, new) = signs::indented(&here.chars, base_of(&here.chars), by);
    Edit::new(here.start + spaces.start..here.start + spaces.end, new)
}

/// How long the signs of the quotes before a line are.
pub fn base_of(line: &[char]) -> usize {
    let signs = line.iter().take_while(|c| **c == '>' || c.is_whitespace());
    let last = signs.enumerate().filter(|(_, c)| **c == '>').last();
    last.map_or(0, |(at, _)| at + 1 + usize::from(line.get(at + 1) == Some(&' ')))
}
