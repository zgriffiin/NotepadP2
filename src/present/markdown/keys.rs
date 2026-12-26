//! Enter, Backspace and Tab in the formatted view.

use super::Markdown;
use super::blocks::{self, Container, Kind};
use super::edit::{Here, make, prefix_of};
use super::rich::Rich;
use crate::doc::{self, Document, Edit, Selection};
use eframe::egui::{Key, Modifiers};
use std::ops::Range;

impl Markdown {
    pub fn press(&mut self, doc: &mut Document, key: Key, modifiers: Modifiers) -> bool {
        if modifiers.command || modifiers.alt {
            return false;
        }
        match key {
            Key::Enter => {
                if !doc.selection().is_empty() {
                    let range = doc.selection().range();
                    if !self.put(doc, range.clone(), "", doc::Kind::Whole) {
                        crate::edits::replace(doc, range, "", doc::Kind::Whole);
                    }
                    self.sync(doc);
                }
                self.enter(doc, modifiers.shift)
            }
            Key::Backspace if doc.selection().is_empty() => self.backspace(doc),
            Key::Delete if doc.selection().is_empty() => self.delete_rule(doc),
            Key::Tab => self.tab(doc, modifiers.shift),
            _ => false,
        }
    }

    fn enter(&mut self, doc: &mut Document, shift: bool) -> bool {
        let at = doc.selection().head;
        let here = self.here_at(doc, at);
        match here.read.kind {
            Kind::Blank => self.enter_on_blank(doc, &here),
            Kind::Paragraph | Kind::Heading(_) => return self.enter_in_text(doc, &here, at, shift),
            Kind::TableHead | Kind::TableRow => self.enter_in_table(doc, &here, at),
            Kind::Code | Kind::FenceOpen => {
                let content = &here.chars[here.read.text.clone()];
                let spaces = content.iter().take_while(|c| c.is_whitespace());
                let indent: String = if here.read.kind == Kind::Code {
                    spaces.collect()
                } else {
                    String::new()
                };
                let is_fenced = here.read.after.leaf != blocks::Leaf::None;
                let four = if is_fenced { "" } else { "    " };
                let at = if here.read.kind == Kind::Code {
                    at.max(here.text_start())
                } else {
                    here.end()
                };
                let text = format!("\n{}{four}{indent}", here.prefix());
                crate::edits::replace(doc, at..at, &text, doc::Kind::Typing);
            }
            Kind::Rule | Kind::FenceClose | Kind::Underline(_) | Kind::TableRule => {
                self.insert_below(doc, &here, "");
            }
            Kind::FenceAlone => {
                // The end of the code comes with its start.
                let prefix = here.prefix();
                let sign: String = here.chars[here.read.text.clone()].iter().collect();
                let sign: String = sign.trim_start().chars().take_while(|c| "`~".contains(*c)).collect();
                let caret = here.end() + 1 + prefix.chars().count();
                let text = format!("\n{prefix}\n{prefix}{sign}");
                make(
                    doc,
                    vec![Edit::new(here.end()..here.end(), text)],
                    caret,
                    doc::Kind::Whole,
                );
            }
            _ => return false,
        }
        true
    }

    /// On an empty line of a quote, Enter ends the quote.
    fn enter_on_blank(&mut self, doc: &mut Document, here: &Here) {
        let containers = here.containers();
        let quote = containers.iter().rposition(|c| c.is_quote());
        let next = self
            .lines
            .known(here.line + 1)
            .map_or(&[][..], |state| state.containers());
        let goes_on = quote.is_some_and(|quote| quote + 1 < containers.len() && next.len() > quote);
        if let Some(quote) = quote.filter(|_| !goes_on) {
            let outer = prefix_of(&containers[..quote]);
            let edit = Edit::new(here.start..here.end(), outer.trim_end());
            let caret = here.start + outer.trim_end().chars().count();
            make(doc, vec![edit], caret, doc::Kind::Whole);
        } else {
            let at = doc.selection().head;
            let quotes = prefix_of(&containers[..quote.map_or(0, |quote| quote + 1)]);
            let at = if goes_on { here.end() } else { at };
            crate::edits::replace(doc, at..at, &format!("\n{}", quotes.trim_end()), doc::Kind::Typing);
        }
    }

    fn enter_in_text(&mut self, doc: &mut Document, here: &Here, at: usize, shift: bool) -> bool {
        let Some(para) = self.para_at(doc, at) else {
            return false;
        };
        let at = at.max(here.text_start());
        let is_heading = matches!(here.read.kind, Kind::Heading(_));
        if here.read.item.is_some() && here.is_empty() {
            self.end_list(doc, here);
            return true;
        }
        if is_heading && at == here.text_start() && !here.is_empty() {
            let prefix = here.prefix();
            let above = format!("{}\n{prefix}", prefix.trim_end());
            let start = here.start + prefix.chars().count().min(here.read.text.start);
            let moved = at + above.chars().count() + 1;
            make(
                doc,
                vec![Edit::new(start..start, format!("\n{above}"))],
                moved,
                doc::Kind::Whole,
            );
            return true;
        }
        if let Some(rows) = new_table(here, at) {
            let last = rows
                .lines()
                .last()
                .map_or(0, |row| row.trim_start_matches(['>', ' ']).chars().count());
            let caret = here.end() + rows.chars().count() - last + 2;
            make(
                doc,
                vec![Edit::new(here.end()..here.end(), rows)],
                caret,
                doc::Kind::Whole,
            );
            return true;
        }
        let start = if shift && !is_heading {
            format!("  \n{}", here.prefix())
        } else {
            self.next_start(doc, here)
        };
        let is_item = !start.trim().is_empty() && !shift;
        let (edit, caret) = self.cut_at(doc, &para, para.index(at), &start);
        let mut edits = vec![edit];
        if is_item {
            edits.extend(self.count_on(doc, self.lines.block(here.line)));
        }
        make(doc, edits, caret, doc::Kind::Whole);
        true
    }

    /// Gives the items after the one in `block` the next number, as far as they count up.
    fn count_on(&self, doc: &Document, block: Range<usize>) -> Vec<Edit> {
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

    /// The line ends and signs before the text that follows a paragraph: a new item in a list,
    /// or else a new paragraph.
    fn next_start(&self, doc: &Document, here: &Here) -> String {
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

    /// An empty item becomes an empty line after the list, or an item of the list around it.
    fn end_list(&mut self, doc: &mut Document, here: &Here) {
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

    /// At the start of a heading, an item or a quote, Backspace first takes that away.
    fn backspace(&mut self, doc: &mut Document) -> bool {
        let at = doc.selection().head;
        let here = self.here_at(doc, at);
        if matches!(here.read.kind, Kind::TableRow) {
            return self.leave_table(doc, &here);
        }
        if at > here.text_start() {
            return self.delete_rule(doc);
        }
        let block = self.lines.block(here.line);
        match here.read.kind {
            Kind::Heading(_) => {
                let item = here.read.item.as_ref().map(|item| &here.chars[..item.marker.end]);
                let item = item.map(|start| start.iter().collect::<String>().trim_end().to_owned() + " ");
                match item {
                    Some(start) => self.set_line(doc, &here, &start),
                    None => self.set_apart(doc, &here, &here.prefix(), false),
                }
                return true;
            }
            Kind::Paragraph if block.start != here.line => return false,
            Kind::Paragraph => {}
            _ => return self.leave_quote(doc, &here) || self.delete_rule(doc),
        }
        if let Kind::Underline(_) = self.lines.kind(block.end - 1) {
            let before = self.here(doc, block.end - 2);
            let line = self.here(doc, block.end - 1);
            make(doc, vec![Edit::new(before.end()..line.end(), "")], at, doc::Kind::Whole);
            return true;
        }
        if here.read.item.is_some() || here.containers().last().is_some_and(|c| !c.is_quote()) {
            self.set_apart(doc, &here, &here.outside(), true);
            return true;
        }
        self.leave_quote(doc, &here) || self.go_into_block_above(doc, &here)
    }

    /// Backspace after a rule deletes the rule. After code or a table, the caret goes into it.
    fn go_into_block_above(&mut self, doc: &mut Document, here: &Here) -> bool {
        let Some(above) = here.line.checked_sub(2).filter(|_| self.is_blank(here.line - 1)) else {
            return false;
        };
        match self.lines.kind(above) {
            Kind::Rule => {
                let start = self.here(doc, above).start;
                let caret = start + doc.selection().head - here.start;
                make(doc, vec![Edit::new(start..here.start, "")], caret, doc::Kind::Whole);
            }
            Kind::FenceClose => doc.select(Selection::caret(self.here(doc, above - 1).end())),
            Kind::TableRow => {
                let cell = self.para_at(doc, self.here(doc, above).end());
                let end = cell.map_or(here.start, |cell| cell.end());
                doc.select(Selection::caret(end));
            }
            _ => return false,
        }
        true
    }

    /// Puts other signs before the text of a line.
    fn set_line(&mut self, doc: &mut Document, here: &Here, prefix: &str) {
        let caret = here.start + prefix.chars().count();
        make(
            doc,
            vec![Edit::new(here.start..here.text_start(), prefix)],
            caret,
            doc::Kind::Whole,
        );
    }

    /// Does the same, and keeps the line apart from the lines beside it.
    fn set_apart(&mut self, doc: &mut Document, here: &Here, prefix: &str, leaves_item: bool) {
        let gap = format!("{}\n", prefix.trim_end());
        let end = self.lines.block(here.line).end;
        let above = here.line > 0 && !self.is_blank(here.line - 1);
        let below = end < self.lines.len() && !self.is_blank(end);
        let start = if above { gap.clone() } else { String::new() } + prefix;
        let caret = here.start + start.chars().count();
        let mut edits = vec![Edit::new(here.start..here.text_start(), start)];
        // What was inside the item moves out with it.
        let depth = here.containers().len().saturating_sub(1);
        let by = here.containers().last().map_or(0, |c| c.indent());
        let last = if leaves_item {
            self.items_end(doc, here.line, depth, here.line)
        } else {
            end
        };
        if below {
            let at = self.here(doc, end).start;
            edits.push(Edit::new(at..at, gap));
        }
        edits.extend(self.moved_out(doc, here.line + 1..last, by));
        edits.sort_by_key(|e| e.range.start);
        make(doc, edits, caret, doc::Kind::Whole);
    }

    /// Takes up to `by` spaces from the start of each line.
    pub fn moved_out(&self, doc: &Document, lines: Range<usize>, by: usize) -> Vec<Edit> {
        let edits = lines.filter(|_| by > 0).filter_map(|line| {
            let here = self.here(doc, line);
            let base = base_of(&here.chars);
            let spaces = here.chars[base..].iter().take(by).take_while(|c| **c == ' ').count();
            let at = here.start + base;
            (spaces > 0).then(|| Edit::new(at..at + spaces, ""))
        });
        edits.collect()
    }

    /// Takes a paragraph out of the quote it is in.
    fn leave_quote(&mut self, doc: &mut Document, here: &Here) -> bool {
        let containers = here.containers();
        if !containers.last().is_some_and(|c| c.is_quote()) {
            return false;
        }
        let outer = prefix_of(&containers[..containers.len() - 1]);
        let block = self.lines.block(here.line);
        let mut edits = Vec::new();
        for line in block.clone() {
            let line = self.here(doc, line);
            edits.push(Edit::new(line.start..line.text_start(), outer.clone()));
        }
        let gap = format!("{}\n", outer.trim_end());
        let mut caret = here.start + outer.chars().count();
        if block.start > 0 && !self.lines.state(block.start - 1).containers().is_empty() {
            edits[0].text.insert_str(0, &gap);
            caret += gap.chars().count();
        }
        if block.end < self.lines.len() && !self.lines.state(block.end).containers().is_empty() {
            let at = self.here(doc, block.end).start;
            edits.push(Edit::new(at..at, gap));
        }
        make(doc, edits, caret, doc::Kind::Whole);
        true
    }

    /// Backspace on a rule, or right after one, deletes the rule; Delete on or before one too.
    fn delete_rule(&mut self, doc: &mut Document) -> bool {
        let at = doc.selection().head;
        let here = self.here_at(doc, at);
        if here.read.kind != Kind::Rule || at == here.end() {
            return false;
        }
        make(
            doc,
            vec![Edit::new(here.start..here.end(), here.prefix().trim_end())],
            here.start,
            doc::Kind::Whole,
        );
        true
    }

    fn tab(&mut self, doc: &mut Document, shift: bool) -> bool {
        let selection = doc.selection();
        let here = self.here_at(doc, selection.head);
        match here.read.kind {
            Kind::TableHead | Kind::TableRow => {
                self.next_cell(doc, &here, selection.head, shift);
                true
            }
            Kind::Code | Kind::Front | Kind::Html | Kind::FenceAlone => false,
            _ => {
                if self.shift_items(doc, shift) || shift || !selection.is_empty() {
                    return true;
                }
                // At the start of a line, a tab would make code of it.
                let at = selection.head;
                self.is_start(doc, &here, at) || self.put(doc, at..at, "\t", doc::Kind::Typing)
            }
        }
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
            outer.last().filter(|c| !c.is_quote()).map(|c| c.indent())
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
            let base = base_of(&here.chars);
            let at = here.start + base;
            if out {
                let spaces = here.chars[base..].iter().take(by).take_while(|c| **c == ' ').count();
                edits.push(Edit::new(at..at + spaces, ""));
            } else {
                edits.push(Edit::new(at..at, " ".repeat(by)));
            }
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
}

impl Markdown {
    /// True when nothing that shows is between the start of the line and `pos`.
    pub fn is_start(&self, doc: &Document, here: &Here, pos: usize) -> bool {
        let para = self.para_at(doc, pos).filter(|_| pos > here.text_start());
        para.is_none_or(|para| {
            let range = para.index(here.text_start())..para.index(pos);
            Rich::new(&para, range, |r| doc.slice(r)).is_empty()
        })
    }
}

/// How long the signs of the quotes before a line are.
pub fn base_of(line: &[char]) -> usize {
    let signs = line.iter().take_while(|c| **c == '>' || c.is_whitespace());
    let last = signs.enumerate().filter(|(_, c)| **c == '>').last();
    last.map_or(0, |(at, _)| at + 1 + usize::from(line.get(at + 1) == Some(&' ')))
}

/// The lines that make a table of a line such as `| a | b |`, when Enter is pressed at its end.
fn new_table(here: &Here, at: usize) -> Option<String> {
    let text: String = here.chars[here.read.text.clone()].iter().collect();
    let text = text.trim();
    let columns = blocks::cells(&here.chars, here.read.text.clone()).len();
    let fits = here.read.kind == Kind::Paragraph && text.starts_with('|') && text.ends_with('|') && columns > 1;
    if !fits || at < here.end() {
        return None;
    }
    let prefix = here.prefix();
    Some(format!(
        "\n{prefix}|{}\n{prefix}|{}",
        " --- |".repeat(columns),
        "  |".repeat(columns)
    ))
}
