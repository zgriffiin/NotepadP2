//! Text that is typed or pasted, in the kind of line it goes to.

use super::Markdown;
use super::blocks::{self, Kind};
use super::compose::is_link;
use super::edit::{Here, make, prefix_of};
use super::inline::Span;
use super::lines::text_of;
use super::para::Para;
use super::rich::Rich;
use crate::doc::{self, Document, Edit};
use std::ops::Range;

/// Signs that can start or end something. Typed ones are taken as they are.
pub const SIGNS: &str = "*_`~[]\\<";

impl Markdown {
    pub fn insert(&mut self, doc: &mut Document, at: usize, text: &str, kind: doc::Kind) -> bool {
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
    pub fn makes_code(&self, doc: &Document, here: &Here, at: usize, spaces: &str) -> bool {
        let is_text = matches!(here.read.kind, Kind::Paragraph | Kind::Heading(_));
        let before = here.chars[..here.read.text.start]
            .iter()
            .rev()
            .take_while(|c| c.is_whitespace());
        is_text && !here.is_empty() && self.is_start(doc, here, at) && before.count() + spaces.len() > 3
    }

    /// The first text of an empty item would take the line after it into its paragraph.
    pub fn keep_next_apart(&mut self, doc: &mut Document, here: &Here, at: usize) {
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
    pub fn insert_on_blank(&mut self, doc: &mut Document, here: &Here, at: usize, text: &str, kind: doc::Kind) -> bool {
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
    pub fn prefix_on_blank(&self, doc: &Document, here: &Here) -> String {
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
    pub fn with_pending(&mut self, doc: &Document, at: usize, text: &str) -> (String, usize) {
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
    pub fn insert_in_text(&mut self, doc: &mut Document, at: usize, text: &str, kind: doc::Kind) -> bool {
        let pending = self.take_pending(doc, at);
        let Some(para) = self.para_at(doc, at) else {
            return false;
        };
        let mut index = outside_signs(&para, para.index(at));
        let is_plain = pending.is_none() && !is_beside_sign(&para, index);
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
    pub fn paste_lines(&mut self, doc: &mut Document, here: &Here, at: usize, text: &str) -> bool {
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
            let (start, end) = if has_blocks {
                gaps(doc, &para, index, &gap)
            } else {
                (if before { "" } else { &*spaces }, "")
            };
            let start = start.to_owned() + &lines;
            let (edit, _) = self.cut_at(doc, &para, index, &(start.clone() + end));
            let signs = edit.text.find(&start).map_or(0, |at| edit.text[..at].chars().count());
            let caret = edit.range.start + signs + start.chars().count();
            let gap = self.gap_before(doc, here.line + 1, here.containers().len());
            let gap = gap.filter(|_| end.is_empty()).filter(|_| is_heading || has_blocks);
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
            let index = outside_signs(&para, para.index(at));
            if !is_beside_sign(&para, index) {
                crate::edits::replace(doc, para.at[index]..para.at[index], &lines, doc::Kind::Whole);
                return true;
            }
            let change = self.compose(doc, (&para, index), (&para, index), &lines, None);
            self.apply(doc, change, Vec::new(), doc::Kind::Whole);
            return true;
        }
        let new = lines;
        let caret = from + new.chars().count();
        make(doc, vec![Edit::new(from..at, new)], caret, doc::Kind::Whole);
        true
    }
}

/// What parts blocks from the text before and after them in a paragraph, which can go on in the
/// lines above and below.
fn gaps<'a>(doc: &Document, para: &Para, index: usize, gap: &'a str) -> (&'a str, &'a str) {
    let gap_beside = |part: Range<usize>| {
        let part = Rich::new(para, part, |r| doc.slice(r));
        if part.cells.iter().all(|c| c.shown.is_whitespace()) {
            ""
        } else {
            gap
        }
    };
    (gap_beside(0..index), gap_beside(index..para.text.len()))
}

/// True right before or after a sign, where the looks of the text can change.
fn is_beside_sign(para: &Para, index: usize) -> bool {
    let touches =
        |s: &Span| !s.open.is_empty() && [s.open.start, s.open.end, s.close.start, s.close.end].contains(&index);
    para.spans.iter().any(touches)
}

/// The nearest place that is not in the middle of a sign.
pub fn outside_signs(para: &Para, index: usize) -> usize {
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

/// For reading a line alone, as if every fence and comment had an end.
pub struct Closed;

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
