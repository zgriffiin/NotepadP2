//! Makes headings, list items or normal text of whole lines.

use super::Markdown;
use super::blocks::Kind;
use super::edit::{Here, prefix_of, smallest};
use super::items::base_of;
use super::para::Para;
use super::signs;
use crate::doc::{self, Document, Selection};
use crate::edits::selected_lines;
use std::ops::Range;

/// What a line can be made into.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Text,
    Heading(u8),
    Bullets,
    Numbers,
    Checks,
}

impl Markdown {
    /// Makes the selected lines into headings, items or plain text, or back when they are.
    pub fn restyle(&mut self, doc: &mut Document, style: Style) {
        let mut lines = selected_lines(doc);
        // The caret can be in the text of a heading that is made by the line under it.
        let is_under = |line: usize| matches!(self.lines.kind(line), Kind::Underline(_));
        if lines.end < self.lines.len() && is_under(lines.end) {
            lines.end += 1;
        }
        // Lines that share bold text belong together.
        let block = self.lines.block(lines.start).start..self.lines.block(lines.end - 1).end;
        if self.shares_span(doc, &block) {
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

    /// True when a span goes on from one line of a paragraph in these blocks to the next one.
    fn shares_span(&self, doc: &Document, lines: &Range<usize>) -> bool {
        let mut line = lines.start;
        while line < lines.end {
            let is_text = self.lines.kind(line) == Kind::Paragraph;
            let para = self.para_at(doc, self.here(doc, line).end()).filter(|_| is_text);
            if para.is_some_and(|p| p.spans.iter().any(|s| p.text[s.whole()].contains(&'\n'))) {
                return true;
            }
            line = self.lines.block(line).end;
        }
        false
    }
}

pub fn style_of(here: &Here) -> Style {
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
pub struct Restyled {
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
    /// The paragraph that lines were taken from last, and which lines it has.
    para: (Range<usize>, Option<Para>),
}

fn is_blank(line: &str) -> bool {
    line.trim_matches(['>', ' ']).is_empty()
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
            para: (0..0, None),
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
        self.shifts.retain(|(end, _)| old < *end);
        let by: isize = self.shifts.iter().map(|(_, by)| by).sum();
        let chars: Vec<char> = line.chars().collect();
        let base = base_of(&chars);
        let is_blank = chars[base..].iter().all(|c| c.is_whitespace());
        if by == 0 || (is_blank && by > 0) {
            return self.lines.push(line);
        }
        let (spaces, new) = signs::indented(&chars, base, by);
        let start: String = chars[..spaces.start].iter().collect();
        let rest: String = chars[spaces.end..].iter().collect();
        self.lines.push(start + &new + &rest);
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

    /// Leaves out the empty lines after an item, because the items of a list are not apart.
    fn drop_gap(&mut self) {
        if self.is_list() && self.listed > 0 && self.lines[self.listed..].iter().all(|l| is_blank(l)) {
            self.lines.truncate(self.listed);
            let gone = self.moved.iter_mut().rev().take_while(|line| **line > self.listed);
            gone.for_each(|line| *line = self.listed);
        }
    }

    /// Paragraphs, headings and lists stand apart from the text before them.
    fn needs_gap(&self, here: &Here) -> bool {
        let is_item = here.read.item.is_some();
        let was_heading = matches!(here.read.kind, Kind::Heading(_)) && self.style == Style::Text;
        let is_apart = if self.is_list() {
            !is_item && self.lines.is_empty()
        } else {
            is_item || was_heading
        };
        let after_text = self.lines.last().map_or(!self.blank_before, |last| !is_blank(last));
        is_apart && after_text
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
        self.drop_gap();
        if self.needs_gap(here) {
            self.lines.push(prefix.trim_end().to_owned());
        }
        self.moved.push(self.lines.len());
        self.listed = self.lines.len() + 1;
        if !self.para.0.contains(&here.line) {
            let para = markdown.para_at(doc, here.end()).filter(|p| p.text.contains(&'\n'));
            // A very long paragraph is read line by line.
            let lines = if para.is_some() {
                markdown.lines.block(here.line)
            } else {
                here.line..here.line + 1
            };
            self.para = (lines, para);
        }
        let text = markdown.line_alone(doc, here, self.para.1.as_ref());
        self.push_moved(here.line, prefix + &sign + &text);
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
