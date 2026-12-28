//! Enter, Backspace and Tab in the formatted view.

use super::Markdown;
use super::blocks::{self, Kind};
use super::compose::after_spaces;
use super::edit::{Here, make, prefix_of};
use super::items::wider;
use super::lines::text_of;
use super::para::Para;
use super::rich::Rich;
use super::signs;
use crate::doc::{self, Document, Edit, Selection};
use crate::edits::{selected_lines, selects_lines};
use eframe::egui::{Key, Modifiers};

/// How many lines are looked at for the start or the end of other code.
const MOST_CODE: usize = 10_000;

impl Markdown {
    pub fn press(&mut self, doc: &mut Document, key: Key, modifiers: Modifiers) -> bool {
        if key == Key::Enter && (modifiers.command || modifiers.alt) {
            // Without a box to check or a link to open, they do nothing. A bare line end would
            // break a table.
            return true;
        }
        if modifiers.command || modifiers.alt || self.is_beside_long(doc, &doc.selection().range()) {
            return false;
        }
        match key {
            Key::Enter => {
                if !doc.selection().is_empty() {
                    let range = doc.selection().range();
                    self.put_any(doc, range, "", doc::Kind::Whole);
                    self.sync(doc);
                    if !self.enter(doc, modifiers.shift) {
                        crate::edits::new_line(doc);
                    }
                    return true;
                }
                self.enter(doc, modifiers.shift)
            }
            Key::Backspace if doc.selection().is_empty() => self.backspace(doc),
            Key::Delete if doc.selection().is_empty() => self.delete_rule(doc) || self.is_past_cell(doc),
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
            Kind::TableHead | Kind::TableRow | Kind::WideRow => self.enter_in_table(doc, &here, at),
            Kind::FenceOpen if self.lacks_end(doc, &here) => close_fence(doc, &here),
            // The caret goes there as soon as the signs of new code do not show any more.
            Kind::Code if here.is_empty() && self.is_new_code(doc, here.line) => {
                close_fence(doc, &self.here(doc, here.line - 1));
            }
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
            Kind::FenceAlone => close_fence(doc, &here),
            _ => return false,
        }
        true
    }

    fn is_new_code(&self, doc: &Document, line: usize) -> bool {
        let start = line.checked_sub(1).map(|line| self.here(doc, line));
        start.is_some_and(|start| start.read.kind == Kind::FenceOpen && self.lacks_end(doc, &start))
    }

    /// True for the start of new code that has the end of other code further down as its own. An
    /// empty line after it tells it from code that was there before.
    fn lacks_end(&self, doc: &Document, here: &Here) -> bool {
        let block = self.lines.block(here.line);
        let sign = |line: usize| {
            let text = text_of(doc.text(), line);
            let start = text.iter().position(|c| !c.is_whitespace() && *c != '>')?;
            signs::fence(&text[start..]).map(|(sign, _, alone)| (sign, alone))
        };
        let own = sign(here.line).map(|(sign, _)| sign);
        let is_empty = |line: usize| text_of(doc.text(), line).iter().all(|c| c.is_whitespace() || *c == '>');
        let holds_start = || {
            let inside = (block.start + 1..block.end).take(MOST_CODE);
            inside.filter_map(sign).any(|(sign, alone)| !alone && own == Some(sign))
        };
        let leaves_end = || {
            let after = (block.end..self.lines.len()).take(MOST_CODE);
            let mut alone = after.filter(|&line| self.lines.kind(line) == Kind::FenceAlone);
            alone.any(|line| sign(line).map(|(sign, _)| sign) == own)
        };
        // The end of a quote or an item ends its code too.
        let is_open = self.lines.kind(block.end - 1) != Kind::FenceClose;
        is_open || (block.len() > 2 && is_empty(here.line + 1) && (holds_start() || leaves_end()))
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
        let is_line = matches!(here.read.kind, Kind::Heading(_));
        // With Shift, a heading with a line under it can get one more line.
        let is_end = after_spaces(&para, para.index(at)) == para.text.len();
        let is_heading = is_line || (self.heading_end(doc, &para).is_some() && (!shift || is_end));
        if here.read.item.is_some() && here.is_empty() {
            self.end_list(doc, here);
            return true;
        }
        if is_heading && at == para.start() && !here.is_empty() {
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
        if is_heading {
            self.part_heading(doc, here, &para, at);
        } else {
            self.part_text(doc, here, &para, at, shift);
        }
        true
    }

    /// Starts a new paragraph or item at `at`, or with Shift a new line.
    fn part_text(&mut self, doc: &mut Document, here: &Here, para: &Para, at: usize, shift: bool) {
        let start = if shift {
            format!("  \n{}", here.prefix())
        } else {
            self.next_start(doc, here)
        };
        let is_item = !start.trim().is_empty() && !shift;
        let first = self.here(doc, self.lines.block(here.line).start);
        let index = para.index(at);
        // At the end of a line, the lines below it stay lines of their own.
        let below = if !ends_line(para, index) {
            String::new()
        } else if is_item {
            format!("\n{}{}", here.prefix(), " ".repeat(wider(&first, &start)))
        } else if shift {
            format!("\n{}", here.prefix())
        } else {
            start.clone()
        };
        let (edit, caret) = self.cut_at(doc, para, index, &start, &below);
        let mut edits = vec![edit];
        if is_item {
            edits.extend(self.after_new_item(doc, &first, &start));
        }
        make(doc, edits, caret, doc::Kind::Whole);
    }

    /// Ends a heading at `at`: what comes after that is a paragraph.
    fn part_heading(&mut self, doc: &mut Document, here: &Here, para: &Para, at: usize) {
        let last = self.here(doc, self.lines.block(here.line).end - 1);
        let end = self.heading_end(doc, para).unwrap_or(at..at);
        let signs = doc.slice(end.clone());
        let index = para.index(at);
        let is_end = after_spaces(para, index) == para.text.len();
        if is_end && !signs.trim().is_empty() {
            return self.insert_below(doc, &last, "");
        }
        let prefix = here.prefix();
        let gap = format!("\n{}\n{prefix}", prefix.trim_end());
        let below = if ends_line(para, index) {
            gap.clone()
        } else {
            String::new()
        };
        // The line under the heading stays with its first part.
        let start = if last.line > here.line { signs + &gap } else { gap };
        let (edit, caret) = self.cut_at(doc, para, index, &start, &below);
        let mut edits = vec![edit, Edit::new(end, "")];
        if last.line > here.line {
            edits.extend(self.gap_before(doc, last.line + 1, here.containers().len()));
        }
        make(doc, edits, caret, doc::Kind::Whole);
    }

    /// At the start of a heading, an item or a quote, Backspace first takes that away.
    fn backspace(&mut self, doc: &mut Document) -> bool {
        let at = doc.selection().head;
        let mut here = self.here_at(doc, at);
        if matches!(here.read.kind, Kind::TableRow) {
            return self.leave_table(doc, &here);
        }
        if at > here.text_start() {
            return self.delete_rule(doc);
        }
        let block = self.lines.block(here.line);
        match here.read.kind {
            Kind::Heading(_) => {
                if let Some(end) = here.chars.get(here.read.text.end..).filter(|end| !end.is_empty()) {
                    // The signs at its end would show.
                    let end = here.end() - end.len()..here.end();
                    make(doc, vec![Edit::new(end, "")], at, doc::Kind::Whole);
                    self.sync(doc);
                    here = self.here_at(doc, at);
                }
                let item = here.read.item.as_ref().map(|item| &here.chars[..item.marker.end]);
                let item = item.map(|start| start.iter().collect::<String>().trim_end().to_owned() + " ");
                match item {
                    Some(start) => self.set_line(doc, &here, &start),
                    None => self.set_apart(doc, &here, &here.prefix(), false),
                }
                return true;
            }
            Kind::Paragraph if block.start != here.line => return false,
            // A block of code without any code goes.
            Kind::Code if block.len() == 3 && here.is_empty() && self.unfence(doc, here.line) => return true,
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
            Kind::WideRow => doc.select(Selection::caret(self.here(doc, above).end())),
            _ => return false,
        }
        true
    }

    /// Puts other signs before the text of a line.
    pub fn set_line(&mut self, doc: &mut Document, here: &Here, prefix: &str) {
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
        let items_end = || self.items_end(doc, here.line, depth, here.line);
        let last = if leaves_item { items_end() } else { end };
        if below {
            let at = self.here(doc, end).start;
            edits.push(Edit::new(at..at, gap));
        }
        edits.extend(self.moved_out(doc, here.line + 1..last, by));
        if here.is_empty() {
            edits.extend(self.numbers_without(doc, here, last));
        }
        edits.sort_by_key(|e| e.range.start);
        make(doc, edits, caret, doc::Kind::Whole);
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

    /// Moves the selected lines of code in or out, after the signs of what the code is in.
    fn tab_in_code(&self, doc: &mut Document, shift: bool) -> bool {
        let lines = selected_lines(doc);
        let range = doc.selection().range();
        let first = self.here_at(doc, range.start);
        // Home stops after the signs of what the code is in.
        let is_whole = !range.is_empty() && range.start <= first.text_start() && range.end >= first.end();
        if !shift && !is_whole && !selects_lines(doc) {
            return false;
        }
        let mut edits = Vec::new();
        for line in lines.filter(|&line| self.lines.kind(line) == Kind::Code) {
            let here = self.here(doc, line);
            let start = here.text_start();
            let text = &here.chars[here.read.text.clone()];
            let spaces = text.iter().take(4).take_while(|c| **c == ' ').count();
            if shift {
                let len = spaces.max(usize::from(text.first() == Some(&'\t')));
                edits.push(Edit::new(start..start + len, ""));
            } else if !here.is_empty() {
                edits.push(Edit::new(start..start, "\t"));
            }
        }
        edits.retain(|e| !e.range.is_empty() || !e.text.is_empty());
        crate::edits::change_lines(doc, edits);
        true
    }

    fn tab(&mut self, doc: &mut Document, shift: bool) -> bool {
        let selection = doc.selection();
        let here = self.here_at(doc, selection.head);
        let lines = selected_lines(doc);
        if self.lines.kind(lines.start) == Kind::Code {
            return self.tab_in_code(doc, shift);
        }
        match here.read.kind {
            Kind::TableHead | Kind::TableRow | Kind::WideRow => {
                self.next_cell(doc, &here, selection.head, shift);
                true
            }
            Kind::Code => self.tab_in_code(doc, shift),
            Kind::Front | Kind::Html | Kind::FenceAlone => false,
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

/// True when only signs and spaces are between a place and the end of its line, and the paragraph
/// goes on below that.
fn ends_line(para: &Para, index: usize) -> bool {
    para.text[index..after_spaces(para, index)].contains(&'\n')
}

/// Goes on after the start of code, and adds its end.
fn close_fence(doc: &mut Document, here: &Here) {
    let prefix = here.prefix();
    let is_sign = |c: &&char| matches!(c, '`' | '~');
    let sign: String = here
        .chars
        .iter()
        .skip_while(|c| !is_sign(c))
        .take_while(is_sign)
        .collect();
    let caret = here.end() + 1 + prefix.chars().count();
    let text = format!("\n{prefix}\n{prefix}{sign}");
    make(
        doc,
        vec![Edit::new(here.end()..here.end(), text)],
        caret,
        doc::Kind::Whole,
    );
}

/// The lines that make a table of a line such as `| a | b |`, when Enter is pressed at its end.
fn new_table(here: &Here, at: usize) -> Option<String> {
    let text: String = here.chars[here.read.text.clone()].iter().collect();
    let text = text.trim();
    let columns = signs::cells(&here.chars, here.read.text.clone()).len();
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
