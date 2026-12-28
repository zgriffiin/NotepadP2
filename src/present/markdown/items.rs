//! Items of lists: the next one, moving them in and out, and their numbers.

use super::Markdown;
use super::blocks::{Container, Kind};
use super::edit::{Here, make, prefix_of};
use super::format::moved_selection;
use super::signs::{self, Cursor};
use crate::doc::{self, Document, Edit};
use std::ops::Range;

impl Markdown {
    /// The line ends and signs before the text that follows a paragraph: a new item in a list,
    /// or else a new paragraph.
    pub fn next_start(&self, doc: &Document, here: &Here) -> String {
        let first = self.here(doc, self.lines.block(here.line).start);
        let prefix = here.prefix();
        let Some(item) = first.read.item.as_ref() else {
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

    /// What changes in the lines after an item when a new one, which starts with `start`, takes
    /// the lines inside of it and the next number.
    pub fn after_new_item(&self, doc: &Document, first: &Here, start: &str) -> Vec<Edit> {
        let depth = first.containers().len() - 1;
        let end = self.items_end(doc, first.line, depth, first.line);
        let inside = self.lines.block(first.line).end..end;
        let mut edits = self.moved_in(doc, inside, depth, wider(first, start));
        if let Some((number, _)) = number_of(doc, first) {
            edits.extend(self.count_on(doc, end, depth, number, 1));
        }
        edits
    }

    /// Adds `by` to the numbers of the items from the line `from` on, as long as they count up
    /// after `last`. They are inside of `depth` quotes and lists.
    fn count_on(&self, doc: &Document, from: usize, depth: usize, last: u32, by: i64) -> Vec<Edit> {
        let (mut line, mut last, mut edits) = (from, last, Vec::new());
        while line < self.lines.len() && self.lines.state(line).containers().len() > depth {
            let here = self.here(doc, line);
            if here.containers().len() != depth + 1 || here.read.item.is_none() {
                line += 1;
                continue;
            }
            let Some((number, digits)) = number_of(doc, &here).filter(|(n, _)| *n == last.saturating_add(1)) else {
                break;
            };
            let new = (i64::from(number) + by).max(0).to_string();
            let wider = new.len().saturating_sub(digits.len());
            let end = self.items_end(doc, line, depth, line);
            edits.push(Edit::new(digits, new));
            edits.extend(self.moved_in(doc, line + 1..end, depth, wider));
            (line, last) = (end, number);
        }
        edits
    }

    /// The numbers from the line `end` on without the item before it.
    pub fn numbers_without(&self, doc: &Document, here: &Here, end: usize) -> Vec<Edit> {
        let number = number_of(doc, here).map(|(number, _)| number);
        number.map_or(Vec::new(), |n| {
            self.count_on(doc, end, here.containers().len() - 1, n, -1)
        })
    }

    /// Moves the lines inside an item to the right when its sign gets wider and one of them would
    /// be outside of it.
    fn moved_in(&self, doc: &Document, lines: Range<usize>, depth: usize, by: usize) -> Vec<Edit> {
        if by == 0 {
            return Vec::new();
        }
        let inside = lines.map(|line| self.here(doc, line)).filter(|here| {
            let text = here.containers().len() > depth && !here.chars.iter().all(|c| c.is_whitespace());
            text && room(here, depth) >= here.containers()[depth].indent()
        });
        let inside: Vec<Here> = inside.collect();
        let is_short = |here: &Here| room(here, depth) < here.containers()[depth].indent() + by;
        if !inside.iter().any(is_short) {
            return Vec::new();
        }
        let by = isize::try_from(by).unwrap_or(0);
        inside.iter().map(|here| indented(here, by)).collect()
    }

    /// An empty item becomes an empty line after the list, or an item of the list around it.
    pub fn end_list(&mut self, doc: &mut Document, here: &Here) {
        let containers = here.containers();
        let outer = &containers[..containers.len() - 1];
        let before = here.outside();
        if before.contains(|c: char| c != '>' && !c.is_whitespace()) {
            // The item around it starts on the same line, and stays.
            return self.set_line(doc, here, &before);
        }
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
        edits.extend(self.numbers_without(doc, here, end));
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
        // The number of the item that comes before the first one after the move.
        let above;
        let by = if out {
            // As far as this item is from the one that it is inside of.
            let parent = self.parent_of(doc, &top);
            let far = parent.as_ref().and_then(|parent| far_from(&top, parent)).unwrap_or(0);
            above = parent.and_then(|parent| shared_number(doc, &parent, &top));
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
            // It goes on with the list that is there, or starts one.
            let inner = before.and_then(|s| s.containers().get(depth + 1).copied());
            above = Some(
                inner
                    .filter(|c| c.sign == top.containers()[depth].sign)
                    .map_or(0, |c| c.number),
            );
            sibling.filter(|c| !c.is_quote()).map(|c| c.indent())
        };
        let Some(by) = by else { return true };
        let end = self.items_end(doc, first, depth, last);
        if !out && top.is_empty() && end > last + 1 {
            // An item without text is none right after the text of another, and what is inside of
            // this one would become text too.
            return true;
        }
        let by = isize::try_from(by).unwrap_or(0);
        let edits = self.shifted(doc, &top, end, if out { -by } else { by }, above);
        let after = moved_selection(&edits, doc.selection());
        doc.apply(edits, after, doc::Kind::Whole);
        true
    }

    /// Moves the items from `top` to the line `end` by so many columns. They get the numbers after
    /// `above`, and the items after them those that follow.
    fn shifted(&self, doc: &Document, top: &Here, end: usize, by: isize, above: Option<u32>) -> Vec<Edit> {
        let depth = top.containers().len() - 1;
        let (mut edits, mut wider, mut count) = (Vec::new(), 0, 0);
        // The number that the next one of them has when they count up.
        let mut next = number_of(doc, top).map(|(number, _)| number);
        for line in top.line..end {
            let here = self.here(doc, line);
            if here.chars.iter().all(|c| c.is_whitespace()) {
                continue;
            }
            let is_moved = here.read.item.is_some() && here.containers().len() == depth + 1;
            let number = number_of(doc, &here).filter(|(n, _)| is_moved && next == Some(*n));
            if let (Some((number, digits)), Some(above)) = (number, above) {
                count += 1;
                let new = above.saturating_add(count).to_string();
                wider = isize::try_from(new.len().saturating_sub(digits.len())).unwrap_or(0);
                edits.push(indented(&here, by));
                edits.extend((doc.slice(digits.clone()) != new).then(|| Edit::new(digits, new)));
                next = number.checked_add(1);
            } else {
                edits.push(indented(&here, by + if is_moved { 0 } else { wider }));
            }
        }
        if let (Some(above), Some(next), true) = (above, next, count > 0) {
            let count = i64::from(count);
            edits.extend(if by < 0 {
                self.count_on(doc, end, depth - 1, above, count)
            } else {
                self.count_on(doc, end, depth, next - 1, -count)
            });
        }
        edits
    }

    /// The item that an item is inside of.
    fn parent_of(&self, doc: &Document, here: &Here) -> Option<Here> {
        let depth = here.containers().len().checked_sub(2)? + 1;
        let above = (0..here.line).rev().map(|line| self.here(doc, line));
        let mut above = above.take_while(|h| h.read.kind == Kind::Blank || h.containers().len() >= depth);
        above.find(|h| h.read.item.is_some() && h.containers().len() == depth)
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
            let is_item = |here: Here| here.read.item.is_some() && here.containers().len() == depth + 1;
            let is_next = !self.is_blank(end) && is_item(self.here(doc, end));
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

/// The number of an item, and where its digits are.
fn number_of(doc: &Document, here: &Here) -> Option<(u32, Range<usize>)> {
    let item = here.read.item.as_ref()?;
    let digits = here.start + item.marker.start..here.start + item.marker.end - 1;
    Some((doc.slice(digits.clone()).parse().ok()?, digits))
}

/// The number of an item whose list `other` can become a part of. In some files all items have the
/// same number, and that stays so.
fn shared_number(doc: &Document, here: &Here, other: &Here) -> Option<u32> {
    let (list, sign) = (here.containers().last()?, other.containers().last()?.sign);
    let (number, _) = number_of(doc, here)?;
    (list.sign == sign && list.number == number).then_some(number)
}

/// How many columns the sign of an item is from the one of the item that it is inside of.
fn far_from(here: &Here, parent: &Here) -> Option<usize> {
    let column = |here: &Here| Some(signs::column(&here.chars, here.read.item.as_ref()?.marker.start));
    column(here)?.checked_sub(column(parent)?)
}

/// How much further the text after `start` is indented than that of the item before it.
pub fn wider(first: &Here, start: &str) -> usize {
    let new = start.lines().last().map_or(0, |line| line.chars().count());
    new.saturating_sub(first.read.text.start)
}

/// How far a line is indented inside the first `depth` quotes and lists that it is in.
fn room(here: &Here, depth: usize) -> usize {
    let mut cursor = Cursor::new(&here.chars);
    cursor.enter(&here.containers()[..depth]);
    cursor.indent()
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
