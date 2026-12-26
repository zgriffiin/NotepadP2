//! The commands that change how text looks: bold and italic, headings, lists, quotes and links.

use super::Markdown;
use super::blocks::Kind;
use super::edit::{Here, Pending, make, prefix_of, smallest};
use super::inline::{self, Span};
use super::keys::base_of;
use super::rich::{Mark, NEW_CODE, has};
use crate::doc::{self, Document, Edit, Selection};
use crate::present::{Format, Link};
use std::ops::Range;

/// What a line can be made into.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    Text,
    Heading(u8),
    Bullets,
    Numbers,
    Checks,
}

impl Markdown {
    pub fn change(&mut self, doc: &mut Document, format: Format) {
        match format {
            Format::Bold => self.toggle(doc, Mark::Strong('*')),
            Format::Italic => self.toggle(doc, Mark::Emphasis('*')),
            Format::Strike => self.toggle(doc, Mark::Strike),
            Format::Code => self.code(doc),
            Format::Heading(0) => self.restyle(doc, Style::Text),
            Format::Heading(level) => self.restyle(doc, Style::Heading(level)),
            Format::Bullets => self.restyle(doc, Style::Bullets),
            Format::Numbers => self.restyle(doc, Style::Numbers),
            Format::Checks => self.restyle(doc, Style::Checks),
            Format::Quote => self.quote(doc),
            Format::Check => self.check(doc),
            Format::Link(link) => self.set_link(doc, &link),
        }
    }

    /// The lines that the selection touches.
    fn selected_lines(&self, doc: &Document) -> Range<usize> {
        let range = doc.selection().range();
        let text = doc.text();
        let (first, last) = (text.char_to_line(range.start), text.char_to_line(range.end));
        let only_touched = last > first && text.line_to_char(last) == range.end;
        first..last + usize::from(!only_touched)
    }

    /// The parts of paragraphs, headings and cells in the selection.
    fn selected_parts(&self, doc: &Document) -> Vec<Range<usize>> {
        let range = doc.selection().range();
        let mut parts: Vec<Range<usize>> = Vec::new();
        let mut at = range.start;
        while at < range.end {
            let here = self.here_at(doc, at);
            let to = match self.para_at(doc, at) {
                Some(para) => {
                    let part = at.max(para.start())..para.end().min(range.end);
                    let next = para.end();
                    if part.start < part.end {
                        parts.push(part);
                    }
                    // The next cell of a row starts after the sign between them.
                    if next < here.end() && next >= at {
                        next + 1
                    } else {
                        next.max(here.end()) + 1
                    }
                }
                None => here.end() + 1,
            };
            at = to.max(at + 1);
        }
        parts
    }

    /// Gives the selected text a look, or takes it away when all of it has it. Without a
    /// selection, it counts for the text typed next.
    fn toggle(&mut self, doc: &mut Document, mark: Mark) {
        let selection = doc.selection();
        if selection.is_empty() {
            let mut marks = self.looks_at(doc, selection.head);
            if has(&marks, mark) {
                marks.retain(|m| !m.is(mark));
            } else {
                marks.push(mark);
            }
            self.pending = Some(Pending {
                at: selection.head,
                version: doc.version(),
                marks,
            });
            return;
        }
        let parts = self.selected_parts(doc);
        let on = !parts.iter().all(|part| self.looks_like(doc, part, mark));
        let (mut edits, mut from, mut to) = (Vec::new(), None, selection.range().end);
        let (mut added, mut removed) = (0, 0);
        for part in parts {
            let Some(para) = self.para_at(doc, part.start) else {
                continue;
            };
            let range = para.index(part.start)..para.index(part.end);
            let changed = self.with_mark(doc, &para, range, mark, on);
            let moved = |at: usize| at + added - removed;
            from.get_or_insert(moved(changed.selected.start));
            to = moved(changed.selected.end);
            if let Some(edit) = changed.edit {
                added += edit.text.chars().count();
                removed += edit.range.len();
                edits.push(edit);
            }
        }
        let after = Selection::new(from.unwrap_or(selection.range().start), to);
        let after = if selection.head < selection.anchor {
            Selection::new(after.head, after.anchor)
        } else {
            after
        };
        doc.apply(joined(doc, edits), after, doc::Kind::Whole);
    }

    fn code(&mut self, doc: &mut Document) {
        let lines = self.selected_lines(doc);
        let is_code = |line: usize| matches!(self.lines.kind(line), Kind::Code | Kind::FenceOpen | Kind::FenceClose);
        if is_code(lines.start) {
            self.unfence(doc, lines.start);
        } else if lines.len() > 1 {
            let range = self.here(doc, lines.start).start..self.here(doc, lines.end - 1).end();
            let text = doc.slice(range.clone());
            let fence = if text.contains("```") { "````" } else { "```" };
            let selected = Selection::new(range.start + fence.len() + 1, range.end + fence.len() + 1);
            let edit = Edit::new(range, format!("{fence}\n{text}\n{fence}"));
            doc.apply(vec![edit], selected, doc::Kind::Whole);
        } else {
            self.toggle(doc, Mark::Code(NEW_CODE));
        }
    }

    /// Makes text of a block of code.
    fn unfence(&mut self, doc: &mut Document, line: usize) {
        let block = self.lines.block(line);
        let (first, last) = (self.here(doc, block.start), self.here(doc, block.end - 1));
        if first.read.kind != Kind::FenceOpen || last.read.kind != Kind::FenceClose {
            return;
        }
        let edits = vec![
            Edit::new(first.start..first.end() + 1, ""),
            Edit::new(last.start - 1..last.end(), ""),
        ];
        let len = first.end() + 1 - first.start;
        let head = doc.selection().head.clamp(first.end() + 1, last.start - 1) - len;
        make(doc, edits, head, doc::Kind::Whole);
    }

    /// Makes the selected lines into headings, items or plain text, or back when they are.
    fn restyle(&mut self, doc: &mut Document, style: Style) {
        let mut lines = self.selected_lines(doc);
        // The caret can be in the text of a heading that is made by the line under it.
        let is_under = |line: usize| matches!(self.lines.kind(line), Kind::Underline(_));
        if lines.end < self.lines.len() && is_under(lines.end) {
            lines.end += 1;
        }
        // Lines that share bold text belong together.
        let block = self.lines.block(lines.start).start..self.lines.block(lines.end - 1).end;
        if (block.start..block.end).any(|line| self.shares_span(doc, line)) {
            lines = block;
        }
        let all: Vec<Here> = lines.clone().map(|l| self.here(doc, l)).collect();
        let fits = |h: &&Here| matches!(h.read.kind, Kind::Paragraph | Kind::Heading(_));
        let has_style = all.iter().filter(fits).all(|h| style_of(h) == style);
        let is_any = all.iter().any(|h| fits(&h)) && style != Style::Text;
        let style = if has_style && is_any { Style::Text } else { style };
        // What is inside a selected item moves with it.
        let ends = all.iter().filter(|h| h.read.item.is_some());
        let ends = ends.map(|h| self.items_end(doc, h.line, h.containers().len() - 1, h.line));
        let end = ends.max().unwrap_or(lines.end).max(lines.end);
        let mut new = Restyled::new(self, doc, lines.clone(), end, style);
        for here in &all {
            new.add(self, doc, here, all.len() == 1);
        }
        new.set_apart(self, doc, all.last(), lines.end);
        let rest = self.lines.block(lines.end - 1).end;
        for line in lines.end..end.max(rest.min(lines.end + 1)) {
            let line = self.here(doc, line);
            let is_rest = line.line < rest && line.read.kind == Kind::Paragraph;
            // The rest of a paragraph starts one of its own.
            let start = if is_rest { line.prefix() } else { String::new() };
            let from = if is_rest { line.text_start() } else { line.start };
            new.range.end = line.end();
            new.push(line.line, start + &doc.slice(from..line.end()));
        }
        new.finish(doc);
    }

    /// True when a span goes on from this line of a paragraph to the next one.
    fn shares_span(&self, doc: &Document, line: usize) -> bool {
        let here = self.here(doc, line);
        let para = self
            .para_at(doc, here.end())
            .filter(|_| here.read.kind == Kind::Paragraph);
        para.is_some_and(|para| {
            let end = para.index(here.end());
            para.spans.iter().any(|s| s.whole().start < end && end < s.whole().end)
        })
    }

    /// Puts the selected paragraphs in a quote, or takes them out of one.
    fn quote(&mut self, doc: &mut Document) {
        let lines = self.selected_lines(doc);
        let lines = self.lines.block(lines.start).start..self.lines.block(lines.end - 1).end;
        let all: Vec<Here> = lines.clone().map(|l| self.here(doc, l)).collect();
        let is_quoted = all.iter().all(|h| h.containers().first().is_some_and(|c| c.is_quote()));
        let mut edits = Vec::new();
        for here in &all {
            let at = here.start;
            if is_quoted {
                let sign = here.chars.iter().take_while(|c| **c == ' ').count();
                if here.chars.get(sign) == Some(&'>') {
                    let len = sign + 1 + usize::from(here.chars.get(sign + 1) == Some(&' '));
                    edits.push(Edit::new(at..at + len, ""));
                }
            } else {
                edits.push(Edit::new(at..at, if here.chars.is_empty() { ">" } else { "> " }));
            }
        }
        if !is_quoted {
            // Text right before or after would become part of the quote, or the other way round.
            if lines.end < self.lines.len() && !self.is_blank(lines.end) {
                let at = self.here(doc, lines.end).start;
                edits.push(Edit::new(at..at, "\n"));
            }
            if lines.start > 0 && !self.is_blank(lines.start - 1) {
                edits[0].text.insert(0, '\n');
            }
        }
        let after = moved(&edits, doc.selection());
        doc.apply(joined(doc, edits), after, doc::Kind::Whole);
    }

    /// Checks the boxes of the selected items, or takes the checks away when all have one.
    fn check(&mut self, doc: &mut Document) {
        let marks: Vec<usize> = self
            .selected_lines(doc)
            .map(|line| self.here(doc, self.lines.block(line).start))
            .filter_map(|here| Some(here.start + here.read.item?.task?))
            .collect();
        let is_checked = |at: &usize| doc.text().char(*at) != ' ';
        let mark = if marks.iter().all(is_checked) { " " } else { "x" };
        let mut edits: Vec<Edit> = marks.iter().map(|at| Edit::new(*at..at + 1, mark)).collect();
        edits.dedup();
        doc.apply(joined(doc, edits), doc.selection(), doc::Kind::Whole);
    }

    /// The link around the selection, and its place.
    fn link_around(&self, doc: &Document) -> Option<(Span, super::para::Para)> {
        let range = doc.selection().range();
        let para = self.para_at(doc, range.start)?;
        let (a, b) = (para.index(range.start), para.index(range.end));
        let holds = |s: &&Span| matches!(s.kind, inline::Kind::Link(_)) && s.inside().start <= a && b <= s.inside().end;
        let span = para.spans.iter().find(holds)?.clone();
        (range.end <= para.end()).then_some((span, para))
    }

    pub fn link_here(&self, doc: &Document) -> Link {
        if let Some((span, para)) = self.link_around(doc) {
            let inline::Kind::Link(address) = span.kind.clone() else {
                return Link::default();
            };
            let text = self.shown(doc, para.at[span.open.end]..para.at[span.close.start]);
            return Link { text, address };
        }
        let range = doc.selection().range();
        Link {
            text: self.shown(doc, range),
            address: String::new(),
        }
    }

    /// The text of a range as it shows, on one line.
    fn shown(&self, doc: &Document, range: Range<usize>) -> String {
        let Some(para) = self.para_at(doc, range.start) else {
            return String::new();
        };
        let inside = para.index(range.start)..para.index(range.end);
        let rich = super::rich::Rich::new(&para, inside, |r| doc.slice(r));
        let shown = rich.cells.iter().map(|c| if c.shown == '\n' { ' ' } else { c.shown });
        shown.collect()
    }

    /// Makes a link of the selected text, or changes the one at the caret. Without an address,
    /// only the text stays.
    fn set_link(&mut self, doc: &mut Document, link: &Link) {
        let old = self.link_here(doc);
        let (whole, inside) = match self.link_around(doc) {
            Some((span, para)) => (
                para.at[span.open.start]..para.at[span.close.end],
                para.at[span.open.end]..para.at[span.close.start],
            ),
            None => (doc.selection().range(), doc.selection().range()),
        };
        if self.lines.kind(doc.text().char_to_line(whole.start)) == Kind::Code {
            return;
        }
        // The text keeps its looks when it stays the same.
        let text = if link.text == old.text && !inside.is_empty() {
            doc.slice(inside)
        } else {
            let text = if link.text.trim().is_empty() {
                link.address.trim()
            } else {
                &link.text
            };
            text.replace('\\', "\\\\").replace('[', "\\[").replace(']', "\\]")
        };
        let address = written_address(link.address.trim());
        let new = if address.is_empty() {
            text
        } else {
            format!("[{text}]({address})")
        };
        let caret = whole.start + new.chars().count();
        let is_blank = self.is_blank(doc.text().char_to_line(whole.start));
        if whole.is_empty() && is_blank && self.put(doc, whole.clone(), &new, doc::Kind::Whole) {
            return;
        }
        make(
            doc,
            smallest(doc, whole, &new).into_iter().collect(),
            caret,
            doc::Kind::Whole,
        );
    }
}

/// The address as it is written in a link.
fn written_address(address: &str) -> String {
    let address = if address.starts_with("www.") {
        format!("https://{address}")
    } else if address.contains('@') && !address.contains([':', '/', '\\', ' ']) {
        format!("mailto:{address}")
    } else {
        address.replace(['<', '>', '\n'], "")
    };
    if address.contains([' ', '(', ')']) {
        format!("<{address}>")
    } else {
        address
    }
}

/// One edit in place of several, which is quicker to follow, unless they are far apart.
fn joined(doc: &Document, edits: Vec<Edit>) -> Vec<Edit> {
    let (Some(first), Some(last)) = (edits.first(), edits.last()) else {
        return edits;
    };
    let whole = first.range.start..last.range.end;
    if edits.len() == 1 || whole.len() > 100_000 {
        return edits;
    }
    let (mut text, mut at) = (String::new(), whole.start);
    for edit in edits {
        text += &doc.slice(at..edit.range.start);
        text += &edit.text;
        at = edit.range.end;
    }
    vec![Edit::new(whole, text)]
}

/// Where the selection is after edits at the starts of lines.
fn moved(edits: &[Edit], selection: Selection) -> Selection {
    let to = |at: usize| {
        let before = edits.iter().filter(|e| e.range.start <= at);
        before.fold(at, |to, e| {
            (to + e.text.chars().count()).saturating_sub(e.range.end.min(at) - e.range.start)
        })
    };
    Selection::new(to(selection.anchor), to(selection.head))
}

fn style_of(here: &Here) -> Style {
    let last = here.containers().last();
    match (&here.read.item, here.read.kind) {
        (_, Kind::Heading(level)) => Style::Heading(level),
        (Some(item), _) if item.task.is_some() => Style::Checks,
        (Some(_), _) if last.is_some_and(|c| c.is_numbered()) => Style::Numbers,
        (Some(_), _) => Style::Bullets,
        _ => Style::Text,
    }
}

/// The lines that get another style, as they are written.
struct Restyled {
    style: Style,
    range: Range<usize>,
    lines: Vec<String>,
    /// For the anchor and the caret: how far each is from the end of its line, and that line.
    places: [(usize, usize); 2],
    /// The new index of each old line.
    moved: Vec<usize>,
    /// Up to which line what is inside an item moves, and how far.
    shifts: Vec<(usize, isize)>,
    number: u32,
    /// How many lines there are up to the last one with the new style.
    listed: usize,
    blank_before: bool,
}

impl Restyled {
    fn new(markdown: &Markdown, doc: &Document, lines: Range<usize>, end: usize, style: Style) -> Self {
        let text = doc.text();
        let place = |pos: usize| {
            let line = text.char_to_line(pos).clamp(lines.start, end - 1);
            let end = markdown.here(doc, line).end();
            (line - lines.start, end.saturating_sub(pos))
        };
        let selection = doc.selection();
        let range = markdown.here(doc, lines.start).start..markdown.here(doc, end - 1).end();
        Self {
            style,
            range,
            lines: Vec::new(),
            places: [place(selection.anchor), place(selection.head)],
            moved: Vec::new(),
            shifts: Vec::new(),
            number: 1,
            listed: 0,
            blank_before: lines.start == 0 || markdown.is_blank(lines.start - 1),
        }
    }

    fn is_list(&self) -> bool {
        matches!(self.style, Style::Bullets | Style::Numbers | Style::Checks)
    }

    /// Adds a line, moved as far as the item it is in.
    fn push(&mut self, old: usize, line: String) {
        self.moved.push(self.lines.len());
        self.push_moved(old, line);
    }

    fn push_moved(&mut self, old: usize, line: String) {
        let by: isize = self.shifts.iter().filter(|(end, _)| old < *end).map(|(_, by)| by).sum();
        let chars: Vec<char> = line.chars().collect();
        let base = base_of(&chars);
        let is_blank = chars[base..].iter().all(|c| c.is_whitespace());
        if by == 0 || (is_blank && by > 0) {
            return self.lines.push(line);
        }
        let start: String = chars[..base].iter().collect();
        let spaces = chars[base..].iter().take_while(|c| **c == ' ').count();
        let gone = usize::try_from(-by).unwrap_or(0).min(spaces);
        let added = " ".repeat(usize::try_from(by).unwrap_or(0));
        let rest: String = chars[base + gone..].iter().collect();
        self.lines.push(start + &added + &rest);
    }

    fn sign(&mut self) -> String {
        match self.style {
            Style::Text => String::new(),
            Style::Heading(level) => "#".repeat(usize::from(level)) + " ",
            Style::Bullets => "- ".into(),
            Style::Checks => "- [ ] ".into(),
            Style::Numbers => {
                self.number += 1;
                format!("{}. ", self.number - 1)
            }
        }
    }

    fn add(&mut self, markdown: &Markdown, doc: &Document, here: &Here, is_only: bool) {
        match here.read.kind {
            Kind::Paragraph | Kind::Heading(_) => {}
            Kind::Blank if is_only => {}
            Kind::Underline(_) => return self.moved.push(self.lines.len().saturating_sub(1)),
            _ => return self.push(here.line, here.chars.iter().collect()),
        }
        let containers = here.containers();
        let item = here.read.item.as_ref();
        let prefix = match item {
            // An item keeps its place in the lists around it.
            Some(item) if self.is_list() => here.chars[..item.marker.start].iter().collect(),
            Some(_) => here.outside(),
            None => here.prefix(),
        };
        let sign = self.sign();
        // The items of a list are not apart.
        let is_blank = |l: &String| l.trim_matches(['>', ' ']).is_empty();
        if self.is_list() && self.listed > 0 && self.lines[self.listed..].iter().all(is_blank) {
            self.lines.truncate(self.listed);
            self.moved.iter_mut().for_each(|line| *line = (*line).min(self.listed));
        }
        // Paragraphs and headings stand apart from the text before them.
        let was_item = item.is_some() && !self.is_list();
        let is_first_item = self.is_list() && item.is_none() && self.lines.is_empty();
        let was_heading = matches!(here.read.kind, Kind::Heading(_)) && self.style == Style::Text;
        let after_text = match self.lines.last() {
            Some(last) => !last.trim_matches(['>', ' ']).is_empty(),
            None => !self.blank_before,
        };
        if after_text && (was_item || is_first_item || was_heading) {
            self.lines.push(prefix.trim_end().to_owned());
        }
        self.moved.push(self.lines.len());
        self.listed = self.lines.len() + 1;
        self.push_moved(here.line, prefix + &sign + &markdown.line_alone(doc, here));
        if let (Some(_), Some(container)) = (item, containers.last()) {
            let end = markdown.items_end(doc, here.line, containers.len() - 1, here.line);
            // The marker is as wide as the text inside the item is indented.
            let marker = if self.style == Style::Checks { 2 } else { sign.len() };
            let marker = if self.is_list() { marker } else { 0 };
            let by = isize::try_from(marker).unwrap_or(0) - isize::try_from(container.indent()).unwrap_or(0);
            self.shifts.push((end, by));
        }
    }

    /// Keeps the text after the lines from becoming a part of them.
    fn set_apart(&mut self, markdown: &Markdown, doc: &Document, last: Option<&Here>, next: usize) {
        let is_text = matches!(markdown.lines.kind(next), Kind::Paragraph | Kind::TableHead);
        let (Some(last), true, false) = (last, is_text, matches!(self.style, Style::Heading(_))) else {
            return;
        };
        let next = markdown.here(doc, next);
        let was_heading = matches!(last.read.kind, Kind::Heading(_) | Kind::Underline(_));
        let was_item = last.read.item.is_some();
        let joins = match (self.is_list(), next.read.item.is_some()) {
            (true, false) => !was_item,
            (false, false) => was_heading,
            (is_list, is_item) => is_list != is_item,
        };
        if joins {
            self.lines.push(prefix_of(next.containers()).trim_end().to_owned());
        }
    }

    fn finish(self, doc: &mut Document) {
        let starts: Vec<usize> = self
            .lines
            .iter()
            .scan(self.range.start, |at, line| {
                let end = *at + line.chars().count();
                *at = end + 1;
                Some(end)
            })
            .collect();
        let place = |(line, from_end): (usize, usize)| {
            let line = self
                .moved
                .get(line)
                .copied()
                .unwrap_or(0)
                .min(self.lines.len().saturating_sub(1));
            let len = self.lines.get(line).map_or(0, |l| l.chars().count());
            starts.get(line).map_or(self.range.start, |end| end - from_end.min(len))
        };
        let after = Selection::new(place(self.places[0]), place(self.places[1]));
        let edit = smallest(doc, self.range.clone(), &self.lines.join("\n"));
        doc.apply(edit.into_iter().collect(), after, doc::Kind::Whole);
    }
}
