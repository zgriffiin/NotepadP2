//! Puts text with its looks together, and writes a paragraph again with the signs it needs.

use super::Markdown;
use super::blocks::Kind;
use super::edit::{Here, smallest};
use super::inline::{self, Span};
use super::para::Para;
use super::rich::{Beside, Cell, Mark, Rich, has};
use super::signs::Cursor;
use crate::doc::{Document, Edit};
use std::ops::Range;

/// A change of a paragraph that is ready to be made.
pub struct Change {
    pub edit: Option<Edit>,
    pub caret: usize,
    /// The looks at the caret, when they are not those of the text there.
    pub pending: Option<Vec<Mark>>,
    /// False when the text had to lose its looks.
    pub is_right: bool,
}

/// Text with another look, and where it is after the change.
pub struct Marked {
    pub edit: Option<Edit>,
    pub selected: Range<usize>,
}

impl Markdown {
    pub fn beside(&self, before: Option<char>, after: Option<char>) -> Beside<'_> {
        Beside {
            before,
            after,
            addresses: self.lines.addresses(),
        }
    }

    /// The looks that text typed at the caret has.
    pub fn looks_at(&mut self, doc: &Document, at: usize) -> Vec<Mark> {
        let marks = self.looks_now(doc, at);
        self.pending = None;
        marks
    }

    /// The same, and the looks that wait for the next text go on waiting.
    pub fn looks_now(&self, doc: &Document, at: usize) -> Vec<Mark> {
        if let Some(marks) = self.pending_at(doc, at) {
            return marks;
        }
        let Some(para) = self.para_at(doc, at) else {
            return Vec::new();
        };
        let index = para.index(at);
        let around = window(&para, index..index);
        let before = Rich::new(&para, around.start..index, |r| doc.slice(r));
        let after = Rich::new(&para, index..around.end, |r| doc.slice(r));
        looks(&para, index, &before.cells, &after.cells)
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
        // Spaces at the start of a text could make code of it.
        let b = if is_start && text.trim().is_empty() {
            after_spaces(right, b)
        } else {
            b
        };
        let mut from = a;
        if marks.is_some() {
            // Bold text goes on after the spaces that follow it.
            from -= left.text[..a].iter().rev().take_while(|c| is_between(**c)).count();
        }
        let (first, last) = if is_same {
            let around = window(left, from..b);
            (around.start, around.end)
        } else {
            (window(left, from..a).start, end_of_lines(right, b))
        };
        let first = if is_start { 0 } else { first };
        let raw = |r| doc.slice(r);
        let (mut rich, gone, after) = if is_same {
            // Read as one, so that a link with a part deleted stays one link.
            let len = |range| Rich::new(left, range, raw).cells.len();
            Rich::new(left, first..last, raw).parted(len(first..a), len(b..last))
        } else {
            let mut after = Rich::new(right, b..last, raw);
            self.start_lines_as(doc, left.at[a], &mut after);
            let start = if is_start { a } else { first };
            let whole = Rich::new(left, start..left.text.len(), raw);
            let len = Rich::new(left, start..a, raw).cells.len();
            let (mut rich, gone, _) = whole.parted(len, 0);
            let after = rich.adopt(after);
            (rich, gone, after)
        };
        let marks = match marks {
            Some(marks) => {
                go_on(&mut rich, &marks);
                marks
            }
            None if a == b && is_same => looks(left, a, &rich.cells, &after),
            // Text in place of other text looks like the first of it.
            None => looks_of_first(&gone, &rich.cells),
        };
        rich.push(text, &marks);
        let caret = rich.cells.len();
        rich.cells.extend(after);
        let wanted = caret.checked_sub(1).map(|last| rich.cells[last].marks.clone());
        let before = first.checked_sub(1).map(|i| left.text[i]);
        let written = rich.write(self.beside(before, right.text.get(last).copied()));
        let start = left.at[first];
        let at_start = written.starts.first().filter(|_| first == 0);
        let place = match caret.checked_sub(1) {
            Some(last) => written.ends[last],
            None => at_start.copied().unwrap_or(0),
        };
        let pending = wanted.filter(|wanted| {
            let marks = &rich.cells[caret - 1].marks;
            wanted.iter().any(|m| !has(marks, *m))
        });
        Change {
            edit: smallest(doc, start..right.at[last], &written.text),
            caret: start + place,
            pending,
            is_right: written.is_right,
        }
    }

    /// Lines that move to the block at `at` start as that one does.
    fn start_lines_as(&self, doc: &Document, at: usize, moved: &mut Rich) {
        let here = self.here_at(doc, at);
        let is_paragraph = here.read.kind == Kind::Paragraph;
        let prefix = format!("\n{}", here.prefix());
        moved.set_line_ends(if is_paragraph { &prefix } else { " " });
    }

    /// Cuts a paragraph in two at `index`, with `start` between the two parts, and returns where
    /// the second one starts. The spaces at the cut go, and spans go on in the second part. With
    /// `below`, which comes before the second part, the caret stays above that.
    pub fn cut_at(&self, doc: &Document, para: &Para, index: usize, start: &str, below: &str) -> (Edit, usize) {
        let (from, to) = (before_spaces(para, index), after_spaces(para, index));
        let around = window(para, from..to);
        let raw = |r| doc.slice(r);
        let mut left = Rich::new(para, around.start..from, raw);
        let mut right = Rich::new(para, to..around.end, raw);
        let before = around.start.checked_sub(1).map(|i| para.text[i]);
        let left = left.write(self.beside(before, start.chars().next()));
        let right = right.write(self.beside(start.chars().last(), para.text.get(around.end).copied()));
        let text = left.text + start;
        let signs = right.starts.first().filter(|_| below.is_empty()).copied().unwrap_or(0);
        let caret = para.at[around.start] + text.chars().count() + signs;
        let edit = Edit::new(para.at[around.start]..para.at[around.end], text + below + &right.text);
        (edit, caret)
    }

    /// Gives the characters `range` of a paragraph a look, or takes it away.
    pub fn with_mark(&self, doc: &Document, para: &Para, range: Range<usize>, mark: Mark, on: bool) -> Marked {
        let around = window(para, range.clone());
        let raw = |r| doc.slice(r);
        let before = Rich::new(para, around.start..range.start, raw).cells.len();
        let len = Rich::new(para, range, raw).cells.len();
        let outside = around.start.checked_sub(1).map(|i| para.text[i]);
        let write = |in_path| {
            let mut rich = Rich::new(para, around.clone(), raw);
            rich.set(before..before + len, mark, on, in_path);
            rich.write(self.beside(outside, para.text.get(around.end).copied()))
        };
        // In most paths, signs mean nothing.
        let written = Some(write(true)).filter(|written| written.is_right);
        let written = written.unwrap_or_else(|| write(false));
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
    /// the lines beside it. `para` is that paragraph, when it has several lines.
    pub fn line_alone(&self, doc: &Document, here: &Here, para: Option<&Para>) -> String {
        let Some(para) = para else {
            return here.chars[here.read.text.clone()].iter().collect();
        };
        let line = para.index(here.text_start())..para.index(here.end());
        Rich::new(para, line, |r| doc.slice(r))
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

    /// The text to copy for a range, with the signs that belong to it.
    pub fn balanced(&self, doc: &Document, range: Range<usize>) -> Option<String> {
        let (left, right) = (self.para_at(doc, range.start), self.para_at(doc, range.end));
        if left.is_none() && right.is_none() {
            return None;
        }
        let is_block = |left: &Para| range.start == left.start() && range.end > left.end();
        let is_block = left.as_ref().is_some_and(is_block);
        // From before the text of a line on, its signs are in the range.
        let has_signs = left.as_ref().is_some_and(|left| range.start < left.start());
        let (left, right) = (left.unwrap_or_default(), right.unwrap_or_default());
        let sign = |range: &Range<usize>, para: &Para| doc.slice(para.at[range.start]..para.at[range.end]);
        let holds = |s: &&Span, para: &Para, pos: usize| {
            let is_inside = |i: usize| !s.open.is_empty() && s.open.end <= i && i <= s.close.start;
            !para.at.is_empty() && is_inside(para.index(pos))
        };
        let start = left.spans.iter();
        let start = start.filter(|s| holds(s, &left, range.start) && left.at[s.close.start] < range.end);
        let start: String = start.map(|s| sign(&s.open, &left)).collect();
        let end = right.spans.iter().rev();
        let end = end.filter(|s| holds(s, &right, range.end) && right.at[s.open.start] >= range.start);
        let end: String = end.map(|s| sign(&s.close, &right)).collect();
        let (first, text) = if has_signs {
            (String::new(), doc.slice(range))
        } else {
            self.lines_to_copy(doc, range)
        };
        let first = if is_block { first } else { String::new() };
        Some(first + &start + &text + &end)
    }

    /// The sign of a heading or an item before the text where the range starts, and the text of
    /// the range without the signs of the quotes and items that all of it is inside of.
    fn lines_to_copy(&self, doc: &Document, range: Range<usize>) -> (String, String) {
        let first = self.here_at(doc, range.start);
        let above = first.line.checked_sub(1).map(|line| *self.lines.state(line));
        let mut cursor = Cursor::new(&first.chars);
        let mut outer = cursor.enter(above.unwrap_or_default().containers());
        while first.containers().get(outer).is_some_and(|c| c.is_quote()) && cursor.quote() {
            outer += 1;
        }
        let outer = &first.containers()[..outer.min(first.containers().len())];
        let sign = first.chars.get(cursor.at..first.read.text.start).unwrap_or_default();
        let sign: String = sign.iter().collect::<String>().trim_start().to_owned();
        let text = doc.slice(range);
        if outer.is_empty() || !text.contains('\n') {
            return (sign, text);
        }
        let mut lines = text.split('\n');
        let mut inside = lines.next().unwrap_or_default().to_owned();
        for line in lines {
            let line: Vec<char> = line.chars().collect();
            let mut cursor = Cursor::new(&line);
            cursor.enter(outer);
            inside.push('\n');
            inside.extend(cursor.rest());
        }
        (sign, inside)
    }
}

/// The part of the paragraph around `range` that has all of the spans that touch it.
pub fn window(para: &Para, range: Range<usize>) -> Range<usize> {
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

/// Goes back over spaces, and over signs with only spaces before them.
pub fn before_spaces(para: &Para, index: usize) -> usize {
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
pub fn after_spaces(para: &Para, index: usize) -> usize {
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

pub fn is_link(span: &Span) -> bool {
    matches!(
        span.kind,
        inline::Kind::Link(_) | inline::Kind::Image(_) | inline::Kind::Address(_)
    )
}

/// The looks of text typed between two parts of a paragraph: those of the spans that the place
/// is inside of. A link only counts in the middle of its text.
pub fn looks(para: &Para, index: usize, before: &[Cell], after: &[Cell]) -> Vec<Mark> {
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
    let Some(cell) = before.last().or(after.first()) else {
        return Vec::new();
    };
    // After plain text, bold text can start here.
    let cell = if cell.marks.is_empty() {
        after.first().unwrap_or(cell)
    } else {
        cell
    };
    cell.marks.iter().filter(|m| is_around(m)).copied().collect()
}

/// True for what bold text goes on after, though it cannot end with it.
fn is_between(c: char) -> bool {
    c.is_whitespace() || c == '\\'
}

/// Gives the spaces at the end the looks of the text before them, when it goes on with those.
pub fn go_on(rich: &mut Rich, marks: &[Mark]) {
    let Some(last) = rich.cells.iter().rposition(|c| !is_between(c.shown)) else {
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

/// Where the part to write again ends: at the end of the paragraph, when it has more lines.
fn end_of_lines(para: &Para, from: usize) -> usize {
    let has_more = para.text[from..].contains(&'\n');
    window(para, from..if has_more { para.text.len() } else { from }).end
}

/// The looks of the first character of `gone`, for text in its place. A link and code only go on
/// when they start before it.
pub fn looks_of_first(gone: &[Cell], before: &[Cell]) -> Vec<Mark> {
    let goes_on = |mark: &Mark| before.last().is_some_and(|c| has(&c.marks, *mark));
    let marks = gone.first().map(|c| c.marks.clone()).unwrap_or_default();
    let is_kept = |m: &Mark| !matches!(m, Mark::Link(_) | Mark::Code(_)) || goes_on(m);
    marks.into_iter().filter(is_kept).collect()
}
