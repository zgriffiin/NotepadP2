//! Typing, pasting and deleting in the formatted view, so that no sign stays behind without
//! its partner, and text goes where it seems to go.

use super::Markdown;
use super::blocks::{self, Container, Kind, Line};
use super::inline::{self, Span};
use super::lines::text_of;
use super::para::Para;
use super::rich::{Beside, Mark, NEW_CODE, Rich, has};
use crate::doc::{self, Document, Edit, Selection};
use std::ops::Range;

/// Signs that can start or end something. Typed ones are taken as they are.
const SIGNS: &str = "*_`~[]\\<";

/// The looks of the text that is typed next, as long as the caret stays where it is.
pub struct Pending {
    pub at: usize,
    pub version: u64,
    pub marks: Vec<Mark>,
}

/// A change of a paragraph that is ready to be made.
pub struct Change {
    pub edit: Option<Edit>,
    pub caret: usize,
    /// The looks at the caret, when they are not those of the text there.
    pending: Option<Vec<Mark>>,
}

/// Text with another look, and where it is after the change.
pub struct Marked {
    pub edit: Option<Edit>,
    pub selected: Range<usize>,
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

/// The part of the paragraph around `range` that has all of the spans that touch it.
fn window(para: &Para, range: Range<usize>) -> Range<usize> {
    let mut window = range;
    loop {
        let touching = para.spans.iter().map(Span::whole).find(|whole| {
            let touches = whole.end >= window.start && whole.start <= window.end;
            touches && (whole.start < window.start || whole.end > window.end)
        });
        let Some(whole) = touching else { return window };
        window = whole.start.min(window.start)..whole.end.max(window.end);
    }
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

pub fn make(doc: &mut Document, edits: Vec<Edit>, caret: usize, kind: doc::Kind) {
    doc.apply(edits, Selection::caret(caret), kind);
}

impl Markdown {
    pub fn here(&self, doc: &Document, line: usize) -> Here {
        let text = doc.text();
        Here {
            line,
            start: text.line_to_char(line),
            chars: text_of(text, line),
            read: self.lines.line(text, line),
        }
    }

    pub fn here_at(&self, doc: &Document, pos: usize) -> Here {
        self.here(doc, doc.text().char_to_line(pos))
    }

    pub fn para_at(&self, doc: &Document, pos: usize) -> Option<Para> {
        Para::at(&self.lines, doc, pos)
    }

    fn beside(&self, before: Option<char>, after: Option<char>) -> Beside<'_> {
        Beside {
            before,
            after,
            addresses: self.lines.addresses(),
        }
    }

    pub fn is_blank(&self, line: usize) -> bool {
        self.lines.kind(line) == Kind::Blank
    }

    /// What `kind` of edit makes of the change.
    pub fn apply(&mut self, doc: &mut Document, change: Change, more: Vec<Edit>, kind: doc::Kind) {
        let edits = change.edit.into_iter().chain(more).collect();
        make(doc, edits, change.caret, kind);
        self.pending = change.pending.map(|marks| Pending {
            at: change.caret,
            version: doc.version(),
            marks,
        });
    }

    fn take_pending(&mut self, doc: &Document, at: usize) -> Option<Vec<Mark>> {
        let pending = self.pending.take()?;
        let is_now = pending.at == at && pending.version == doc.version();
        // What was written around a link or code belongs to the text it was read from.
        let marks = pending.marks.into_iter().filter(|m| !matches!(m, Mark::Link(_)));
        let marks = marks.map(|m| {
            if matches!(m, Mark::Code(_)) {
                Mark::Code(NEW_CODE)
            } else {
                m
            }
        });
        is_now.then(|| marks.collect())
    }

    /// The looks that text typed at the caret has.
    pub fn looks_at(&mut self, doc: &Document, at: usize) -> Vec<Mark> {
        if let Some(marks) = self.take_pending(doc, at) {
            return marks;
        }
        let Some(para) = self.para_at(doc, at) else {
            return Vec::new();
        };
        let index = para.index(at);
        let around = window(&para, index..index);
        let before = Rich::new(&para, around.start..index, |r| doc.slice(r));
        let after = Rich::new(&para, index..around.end, |r| doc.slice(r));
        looks(&para, index, &before, &after)
    }

    /// What it takes to put `text` between the character `a` of one paragraph and the character
    /// `b` of another, or the same, one, in place of what is between them.
    pub fn compose(
        &self,
        doc: &Document,
        (left, a): (&Para, usize),
        (right, b): (&Para, usize),
        text: &str,
        marks: Option<Vec<Mark>>,
    ) -> Change {
        let is_same = left.start() == right.start();
        let is_start = !is_same && left.text[..a].iter().all(|c| c.is_whitespace());
        let b = if is_start { after_spaces(right, b) } else { b };
        let mut from = a;
        if marks.is_some() {
            // Bold text goes on after the spaces that follow it.
            while from > 0 && left.text[from - 1].is_whitespace() {
                from -= 1;
            }
        }
        let (first, last) = if is_same {
            let around = window(left, from..b);
            (around.start, around.end)
        } else {
            let end = if right.text[b..].contains(&'\n') {
                right.text.len()
            } else {
                b
            };
            (window(left, from..a).start, window(right, b..end).end)
        };
        let mut rich = Rich::new(left, first..a, |r| doc.slice(r));
        let mut first = first;
        if is_start {
            // Spaces before the text could make code of it.
            (rich, first) = (Rich::default(), 0);
        }
        let mut after = Rich::new(right, b..last, |r| doc.slice(r));
        if !is_same {
            // The lines that move to another block start as that one does.
            let here = self.here_at(doc, left.at[a]);
            let is_paragraph = here.read.kind == Kind::Paragraph;
            after.set_line_ends(&if is_paragraph {
                format!("\n{}", here.prefix())
            } else {
                " ".into()
            });
        }
        let marks = match marks {
            Some(marks) => {
                go_on(&mut rich, &marks);
                marks
            }
            None if a == b && is_same => looks(left, a, &rich, &after),
            // Text in place of other text looks like the first of it.
            None => {
                let gone = Rich::new(left, a..if is_same { b } else { left.text.len() }, |r| doc.slice(r));
                let gone = gone.cells.first().map(|c| c.marks.clone()).unwrap_or_default();
                gone.into_iter()
                    .filter(|m| {
                        rich.cells.last().is_some_and(|c| has(&c.marks, *m))
                            || !matches!(m, Mark::Link(_) | Mark::Code(_))
                    })
                    .collect()
            }
        };
        rich.push(text, &marks);
        let caret = rich.cells.len();
        rich.append(after);
        let wanted = caret.checked_sub(1).map(|last| rich.cells[last].marks.clone());
        let before = first.checked_sub(1).map(|i| left.text[i]);
        let written = rich.write(self.beside(before, right.text.get(last).copied()));
        let start = left.at[first];
        let place = match caret.checked_sub(1) {
            Some(last) => written.ends[last],
            None if first > 0 => 0,
            None => written.starts.first().copied().unwrap_or(0),
        };
        let pending = wanted.filter(|wanted| {
            let marks = &rich.cells[caret - 1].marks;
            wanted.iter().any(|m| !has(marks, *m))
        });
        Change {
            edit: smallest(doc, start..right.at[last], &written.text),
            caret: start + place,
            pending,
        }
    }

    /// Cuts a paragraph in two at `index`, with `start` between the two parts, and returns where
    /// the second one starts. The spaces at the cut go, and spans go on in the second part.
    pub fn cut_at(&self, doc: &Document, para: &Para, index: usize, start: &str) -> (Edit, usize) {
        let (from, to) = (before_spaces(para, index), after_spaces(para, index));
        let around = window(para, from..to);
        let raw = |r| doc.slice(r);
        let mut left = Rich::new(para, around.start..from, raw);
        let mut right = Rich::new(para, to..around.end, raw);
        let before = around.start.checked_sub(1).map(|i| para.text[i]);
        let left = left.write(self.beside(before, start.chars().next()));
        let right = right.write(self.beside(start.chars().last(), para.text.get(around.end).copied()));
        let text = left.text + start;
        let caret = para.at[around.start] + text.chars().count() + right.starts.first().copied().unwrap_or(0);
        let edit = Edit::new(para.at[around.start]..para.at[around.end], text + &right.text);
        (edit, caret)
    }

    /// Gives the characters `range` of a paragraph a look, or takes it away.
    pub fn with_mark(&self, doc: &Document, para: &Para, range: Range<usize>, mark: Mark, on: bool) -> Marked {
        let around = window(para, range.clone());
        let raw = |r| doc.slice(r);
        let before = Rich::new(para, around.start..range.start, raw).cells.len();
        let len = Rich::new(para, range, raw).cells.len();
        let mut rich = Rich::new(para, around.clone(), raw);
        rich.set(before..before + len, mark, on);
        let outside = around.start.checked_sub(1).map(|i| para.text[i]);
        let written = rich.write(self.beside(outside, para.text.get(around.end).copied()));
        let start = para.at[around.start];
        let selected = if len == 0 {
            start..start
        } else {
            start + written.starts[before]..start + written.ends[before + len - 1]
        };
        Marked {
            edit: smallest(doc, start..para.at[around.end], &written.text),
            selected,
        }
    }

    /// The text of a line, with the signs it needs when it is no longer in one paragraph with
    /// the lines beside it.
    pub fn line_alone(&self, doc: &Document, here: &Here) -> String {
        let Some(para) = self.para_at(doc, here.end()).filter(|p| p.text.contains(&'\n')) else {
            return here.chars[here.read.text.clone()].iter().collect();
        };
        let line = para.index(here.text_start())..para.index(here.end());
        Rich::new(&para, line, |r| doc.slice(r))
            .write(self.beside(None, None))
            .text
    }

    /// The text of a paragraph from `index` on, with the signs it needs without the rest.
    pub fn rest_of(&self, doc: &Document, para: &Para, index: usize, line_end: &str) -> String {
        let index = after_spaces(para, index);
        let mut rest = Rich::new(para, index..para.text.len(), |r| doc.slice(r));
        rest.set_line_ends(line_end);
        rest.write(self.beside(None, None)).text
    }

    /// True when all of a part of a paragraph has a look.
    pub fn looks_like(&self, doc: &Document, part: &Range<usize>, mark: Mark) -> bool {
        self.para_at(doc, part.start).is_some_and(|para| {
            let range = para.index(part.start)..para.index(part.end);
            let rich = Rich::new(&para, range, |r| doc.slice(r));
            rich.is_all(0..rich.cells.len(), mark)
        })
    }

    /// Puts `text` in place of `range`. False when nothing here stands in the way of that.
    pub fn put(&mut self, doc: &mut Document, range: Range<usize>, text: &str, kind: doc::Kind) -> bool {
        if range.is_empty() {
            return self.insert(doc, range.start, text, kind);
        }
        let first = self.here_at(doc, range.start);
        let mut range = range;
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

    /// Makes the change and `more` after it, and puts text at the caret.
    pub fn then_insert(
        &mut self,
        doc: &mut Document,
        change: Change,
        more: Vec<Edit>,
        text: &str,
        kind: doc::Kind,
    ) -> bool {
        let caret = change.caret;
        self.apply(doc, change, more, kind);
        self.sync(doc);
        if !text.is_empty() && !self.insert(doc, caret, text, kind) {
            crate::edits::replace(doc, caret..caret, text, kind);
        }
        true
    }

    /// Text for a table cell keeps the table as it is.
    fn escaped(&self, here: &Here, text: &str) -> String {
        if !matches!(here.read.kind, Kind::TableHead | Kind::TableRow) {
            return text.to_owned();
        }
        let text = text.trim_end_matches('\n').replace('\n', " ");
        text.replace("\\|", "|").replace('|', "\\|")
    }

    fn insert(&mut self, doc: &mut Document, at: usize, text: &str, kind: doc::Kind) -> bool {
        let here = self.here_at(doc, at);
        self.keep_next_apart(doc, &here, at);
        if text.trim_start().is_empty() && !text.contains('\n') && self.makes_code(doc, &here, at, text) {
            return true;
        }
        let spaces = here.text_start()..here.end();
        if here.read.item.is_some() && here.is_empty() && !spaces.is_empty() && !text.trim().is_empty() {
            // Spaces before the text could make code of it.
            make(doc, vec![Edit::new(spaces.clone(), "")], spaces.start, kind);
            self.sync(doc);
            return self.put(doc, spaces.start..spaces.start, text, kind);
        }
        match here.read.kind {
            Kind::Blank => self.insert_on_blank(doc, &here, at, text, kind),
            Kind::Paragraph | Kind::Heading(_) if text.contains('\n') => self.paste_lines(doc, &here, at, text),
            Kind::Paragraph | Kind::Heading(_) | Kind::TableHead | Kind::TableRow => {
                let text = self.escaped(&here, text);
                self.insert_in_text(doc, at, &text, kind)
            }
            Kind::Rule if at == here.end() && text.chars().all(|c| "-*_ ".contains(c)) => false,
            Kind::Rule if at == here.end() && !text.contains(' ') && here.chars.last() == Some(&'*') => false,
            Kind::Rule | Kind::FenceClose | Kind::Underline(_) | Kind::TableRule => {
                self.insert_below(doc, &here, text);
                true
            }
            Kind::Code if text.contains('\n') && !here.containers().is_empty() => {
                let text = text.replace('\n', &format!("\n{}", here.prefix()));
                crate::edits::replace(doc, at..at, &text, kind);
                true
            }
            _ => false,
        }
    }

    /// True when these spaces at the start of a paragraph would make code of it.
    fn makes_code(&self, doc: &Document, here: &Here, at: usize, spaces: &str) -> bool {
        let is_text = matches!(here.read.kind, Kind::Paragraph | Kind::Heading(_));
        let before = here.chars[..here.read.text.start]
            .iter()
            .rev()
            .take_while(|c| c.is_whitespace());
        is_text && !here.is_empty() && self.is_start(doc, here, at) && before.count() + spaces.len() > 3
    }

    /// The first text of an empty item would take the line after it into its paragraph.
    fn keep_next_apart(&mut self, doc: &mut Document, here: &Here, at: usize) {
        if here.read.item.is_none() || !here.is_empty() {
            return;
        }
        if let Some(gap) = self.gap_before(doc, here.line + 1, here.containers().len()) {
            make(doc, vec![gap], at, doc::Kind::Whole);
            self.sync(doc);
        }
    }

    /// An empty line before a line that would go on in the paragraph above it.
    /// `depth` is how many quotes and items that paragraph is in.
    pub fn gap_before(&self, doc: &Document, next: usize, depth: usize) -> Option<Edit> {
        let is_text = matches!(self.lines.kind(next), Kind::Paragraph | Kind::TableHead);
        let next = self.here(doc, Some(next).filter(|_| is_text)?);
        // Some items cannot start right after text.
        let is_text = next.read.item.as_ref().is_none_or(|item| {
            let is_other = next.is_empty() || (item.marker.len() > 1 && next.chars[item.marker.start] != '1');
            is_other && next.containers().len() > depth
        });
        (is_text && self.lines.block(next.line).start == next.line)
            .then(|| Edit::new(next.start..next.start, next.prefix().trim_end().to_owned() + "\n"))
    }

    /// Starts a paragraph after a block that text cannot be part of.
    pub fn insert_below(&mut self, doc: &mut Document, here: &Here, text: &str) {
        let prefix = here.prefix();
        let text = text.replace('\n', &format!("\n{prefix}"));
        let text = format!("\n{}\n{prefix}{text}", prefix.trim_end());
        let caret = here.end() + text.chars().count();
        let next = here.line + 1;
        let more = next < self.lines.len() && !self.is_blank(next);
        let edit = Edit::new(here.end()..here.end(), if more { text + "\n" } else { text });
        make(doc, vec![edit], caret, doc::Kind::Whole);
    }

    /// Text on an empty line is a paragraph of its own, so it keeps away from its neighbors.
    fn insert_on_blank(&mut self, doc: &mut Document, here: &Here, at: usize, text: &str, kind: doc::Kind) -> bool {
        if text.trim().is_empty() {
            return false;
        }
        let line = here.line;
        let (text, inside) = self.with_pending(doc, at, text);
        let text = &text;
        // After a line that ends with a break, the paragraph goes on.
        let breaks = |line: usize| {
            let chars = text_of(doc.text(), line);
            chars.ends_with(&[' ', ' ']) || chars.ends_with(&['\\'])
        };
        let above = line > 0 && !self.is_blank(line - 1) && !breaks(line - 1);
        let below = line + 1 < self.lines.len() && !self.is_blank(line + 1);
        let prefix = self.prefix_on_blank(doc, here);
        let is_kept = here.chars.iter().copied().eq(prefix.chars());
        let range = if is_kept { at..at } else { here.start..here.end() };
        let start = if is_kept { "" } else { &prefix };
        let is_quote = here.containers().last().is_some_and(|c| c.is_quote());
        let space = if is_quote && !prefix.ends_with(' ') { " " } else { "" };
        let mut new = if above {
            format!("{}\n{prefix}{space}", start.trim_end())
        } else {
            format!("{start}{space}")
        };
        new += &text.replace('\n', &format!("\n{prefix}{space}"));
        let caret = range.start + new.chars().count() - inside;
        if below && !text.ends_with('\n') {
            new += "\n";
        }
        if new == *text && inside == 0 {
            return false;
        }
        make(doc, vec![Edit::new(range, new)], caret, kind);
        true
    }

    /// What is before text that is typed on an empty line.
    fn prefix_on_blank(&self, doc: &Document, here: &Here) -> String {
        let prefix: String = here.chars.iter().collect();
        if !prefix.contains('>') && prefix.chars().count() >= here.prefix().len() + 4 {
            // Spaces before the text would make code of it.
            return here.prefix();
        }
        // Between two parts of an item, text is a part of it too.
        let Some(next) = (here.line..self.lines.len()).find(|line| !self.is_blank(*line)) else {
            return prefix;
        };
        let next = self.here(doc, next);
        let around = &next.containers()[..next.containers().len() - usize::from(next.read.item.is_some())];
        let shared = here
            .containers()
            .iter()
            .zip(around)
            .take_while(|(a, b)| a.is_quote() == b.is_quote());
        let inside = prefix_of(&here.containers()[..shared.count()]);
        if prefix.chars().count() < inside.trim_end_matches("> ").len() {
            inside
        } else {
            prefix
        }
    }

    /// Text for a place without any, with the looks that were chosen there, and how many signs
    /// come after it.
    fn with_pending(&mut self, doc: &Document, at: usize, text: &str) -> (String, usize) {
        let Some(marks) = self.take_pending(doc, at).filter(|_| !text.contains('\n')) else {
            return (text.to_owned(), 0);
        };
        let mut rich = Rich::default();
        rich.push(text, &marks);
        let written = rich.write(self.beside(None, None));
        let end = written.ends.last().copied().unwrap_or(0);
        let signs = written.text.chars().count() - end;
        (written.text, signs)
    }

    /// Text typed or pasted in a line of text.
    fn insert_in_text(&mut self, doc: &mut Document, at: usize, text: &str, kind: doc::Kind) -> bool {
        let pending = self.take_pending(doc, at);
        let Some(para) = self.para_at(doc, at) else {
            return false;
        };
        let mut index = outside_signs(&para, para.index(at));
        let touches =
            |s: &Span| !s.open.is_empty() && [s.open.start, s.open.end, s.close.start, s.close.end].contains(&index);
        let is_plain = pending.is_none() && !para.spans.iter().any(touches);
        if is_plain || text.contains(|c| SIGNS.contains(c)) || text.contains('\n') {
            // Text after a link is not part of it.
            while let Some(link) = para.around(index).find(|s| is_link(s) && s.close.start == index) {
                index = link.close.end;
            }
            crate::edits::replace(doc, para.at[index]..para.at[index], text, kind);
            return true;
        }
        let change = self.compose(doc, (&para, index), (&para, index), text, pending);
        self.apply(doc, change, Vec::new(), kind);
        true
    }

    /// Pastes text of several lines, which can hold blocks of their own.
    fn paste_lines(&mut self, doc: &mut Document, here: &Here, at: usize, text: &str) -> bool {
        let is_block = |line: &str| {
            let line: Vec<char> = line.trim_start().chars().collect();
            let read = blocks::read(&blocks::State::default(), &line, &Closed);
            read.kind != Kind::Paragraph
                || read.item.is_some()
                || !read.after.containers().is_empty()
                || line.first() == Some(&'|')
        };
        let at = at.max(here.text_start());
        let (first, last) = (text.lines().next().unwrap_or(""), text.lines().last().unwrap_or(""));
        let text = text.trim_end_matches('\n');
        let (before, after) = (
            self.is_start(doc, here, at),
            doc.slice(at..here.end()).trim().is_empty(),
        );
        let (mut from, mut prefix) = (at, here.prefix());
        if before && here.read.item.is_some() && after && is_block(first) {
            // A list pasted into an empty item takes its place.
            let outer = &here.containers()[..here.containers().len() - 1];
            prefix = prefix_of(outer);
            from = here.start + here.read.item.as_ref().map_or(0, |i| i.marker.start);
        }
        let lines = text.replace('\n', &format!("\n{prefix}"));
        let gap = format!("\n{}\n{prefix}", prefix.trim_end());
        let has_blocks = is_block(first) || is_block(last) || text.contains("\n\n");
        let is_heading = matches!(here.read.kind, Kind::Heading(_));
        if let Some(sign) = here
            .chars
            .iter()
            .position(|c| *c == '#')
            .filter(|_| is_heading && before && has_blocks)
        {
            // Blocks go before a heading, or take the place of an empty one.
            let from = here.start + sign;
            let to = if after { here.end() } else { from };
            let caret = from + lines.chars().count();
            let new = if after { lines } else { lines + &gap };
            let mut edits = vec![Edit::new(from..to, new)];
            edits.extend(self.gap_before(doc, here.line + 1, 0).filter(|_| after));
            make(doc, edits, caret, doc::Kind::Whole);
            return true;
        }
        if from == at
            && (has_blocks || is_heading)
            && let Some(para) = self.para_at(doc, at)
        {
            let index = para.index(at);
            let spaces = para.text[..index].iter().rev().take_while(|c| c.is_whitespace());
            let spaces: String = spaces.collect();
            let start = if before {
                ""
            } else if has_blocks {
                &gap
            } else {
                &spaces
            };
            let start = start.to_owned() + &lines;
            let end = if after || !has_blocks { "" } else { &gap };
            let (edit, _) = self.cut_at(doc, &para, index, &(start.clone() + end));
            let signs = edit.text.find(&start).map_or(0, |at| edit.text[..at].chars().count());
            let caret = edit.range.start + signs + start.chars().count();
            let gap = self.gap_before(doc, here.line + 1, here.containers().len());
            let gap = gap
                .filter(|_| after || !has_blocks)
                .filter(|_| is_heading || has_blocks);
            make(
                doc,
                vec![edit].into_iter().chain(gap).collect(),
                caret,
                doc::Kind::Whole,
            );
            return true;
        }
        if from == at
            && !lines.contains(|c| SIGNS.contains(c))
            && let Some(para) = self.para_at(doc, at)
        {
            let index = para.index(at);
            let change = self.compose(doc, (&para, index), (&para, index), &lines, None);
            self.apply(doc, change, Vec::new(), doc::Kind::Whole);
            return true;
        }
        let new = lines;
        let caret = from + new.chars().count();
        make(doc, vec![Edit::new(from..at, new)], caret, doc::Kind::Whole);
        true
    }

    /// The text to copy for a range, with the signs that belong to it.
    pub fn balanced(&self, doc: &Document, range: Range<usize>) -> Option<String> {
        let (left, right) = (self.para_at(doc, range.start)?, self.para_at(doc, range.end)?);
        let sign = |range: &Range<usize>, para: &Para| doc.slice(para.at[range.start]..para.at[range.end]);
        let (a, b) = (left.index(range.start), right.index(range.end));
        let inside = |s: &&Span, i: usize| !s.open.is_empty() && s.open.end <= i && i <= s.close.start;
        let start = left
            .spans
            .iter()
            .filter(|s| inside(s, a) && left.at[s.close.start] < range.end);
        let start: String = start.map(|s| sign(&s.open, &left)).collect();
        let end = right
            .spans
            .iter()
            .rev()
            .filter(|s| inside(s, b) && right.at[s.open.start] >= range.start);
        let end: String = end.map(|s| sign(&s.close, &right)).collect();
        Some(start + &doc.slice(range) + &end)
    }
}

fn is_link(span: &Span) -> bool {
    matches!(
        span.kind,
        inline::Kind::Link(_) | inline::Kind::Image(_) | inline::Kind::Address(_)
    )
}

/// Goes back over spaces, and over signs with only spaces before them.
fn before_spaces(para: &Para, index: usize) -> usize {
    let mut at = index;
    loop {
        let sign = para.spans.iter().find(|s| !s.open.is_empty() && s.open.end == at);
        at = match sign {
            Some(span) => span.open.start,
            None if at > 0 && para.text[at - 1].is_whitespace() => at - 1,
            None => return at,
        };
    }
}

/// Goes over spaces, and over signs with only spaces after them.
fn after_spaces(para: &Para, index: usize) -> usize {
    let mut at = index;
    loop {
        let sign = para.spans.iter().find(|s| !s.close.is_empty() && s.close.start == at);
        at = match sign {
            Some(span) => span.close.end,
            None if para.text.get(at).is_some_and(|c| c.is_whitespace()) => at + 1,
            None => return at,
        };
    }
}

/// The nearest place that is not in the middle of a sign.
fn outside_signs(para: &Para, index: usize) -> usize {
    for span in &para.spans {
        if span.open.start < index && index < span.open.end {
            return span.open.end;
        }
        if span.close.start < index && index < span.close.end {
            return span.close.start;
        }
    }
    index
}

/// The looks of text typed between two parts of a paragraph: those of the spans that the place
/// is inside of. A link only counts in the middle of its text.
fn looks(para: &Para, index: usize, before: &Rich, after: &Rich) -> Vec<Mark> {
    let kinds: Vec<&inline::Kind> = para.around(index).map(|s| &s.kind).collect();
    let is_around = |mark: &Mark| match mark {
        Mark::Strong(_) => kinds.contains(&&inline::Kind::Strong),
        Mark::Emphasis(_) => kinds.contains(&&inline::Kind::Emphasis),
        Mark::Strike => kinds.contains(&&inline::Kind::Strike),
        Mark::Code(_) => kinds.contains(&&inline::Kind::Code),
        Mark::Link(_) => {
            let is_inside = |s: &&Span| is_link(s) && s.open.end < index && index < s.close.start;
            !after.is_empty() && !before.is_empty() && para.spans.iter().any(|s| is_inside(&s))
        }
    };
    let Some(cell) = before.cells.last().or(after.cells.first()) else {
        return Vec::new();
    };
    // After plain text, bold text can start here.
    let cell = if cell.marks.is_empty() {
        after.cells.first().unwrap_or(cell)
    } else {
        cell
    };
    cell.marks.iter().filter(|m| is_around(m)).copied().collect()
}

/// Gives the spaces at the end the looks of the text before them, when it goes on with those.
fn go_on(rich: &mut Rich, marks: &[Mark]) {
    let Some(last) = rich.cells.iter().rposition(|c| !c.shown.is_whitespace()) else {
        return;
    };
    let shared: Vec<Mark> = rich.cells[last]
        .marks
        .iter()
        .filter(|m| has(marks, **m))
        .copied()
        .collect();
    for cell in &mut rich.cells[last + 1..] {
        let new: Vec<Mark> = shared.iter().filter(|m| !has(&cell.marks, **m)).copied().collect();
        cell.marks.extend(new);
    }
}

/// For reading a line alone, as if every fence and comment had an end.
struct Closed;

impl blocks::Ahead for Closed {
    fn next(&self) -> Vec<char> {
        Vec::new()
    }

    fn closes(&self, _: char, _: usize) -> bool {
        true
    }

    fn comment_ends(&self) -> bool {
        true
    }
}
