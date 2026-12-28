//! The text of a paragraph, a heading or a table cell, with the spans in it. A paragraph can
//! take several lines; the signs of quotes and lists before each of them are left out.

use super::blocks::Kind;
use super::escape::Place;
use super::inline::{self, Span};
use super::lines::{Lines, is_long, text_of};
use super::signs;
use crate::doc::Document;
use std::ops::Range;

/// A paragraph with more lines than this is shown line by line.
const MOST_LINES: usize = 300;
/// The same for one with more characters.
const MOST_CHARS: usize = 100_000;

#[derive(Clone, Default)]
pub struct Para {
    pub text: Vec<char>,
    /// The position of each character in the document, and of the end.
    pub at: Vec<usize>,
    pub spans: Vec<Span>,
    pub place: Place,
}

impl Para {
    /// The text `range` of a line that starts at `start`.
    pub fn new(lines: &Lines, line: &[char], range: Range<usize>, start: usize, place: Place) -> Self {
        let mut para = Self {
            text: line[range.clone()].to_vec(),
            at: (start + range.start..=start + range.end).collect(),
            spans: Vec::new(),
            place,
        };
        para.find_spans(lines);
        para
    }

    fn find_spans(&mut self, lines: &Lines) {
        self.spans = inline::spans(&self.text, lines.addresses(), self.place);
    }

    /// The whole paragraph that `line` is part of.
    pub fn of_paragraph(lines: &Lines, doc: &Document, line: usize) -> Self {
        let text = doc.text();
        let block = lines.block(line);
        let chars = text.line_to_char(block.end) - text.line_to_char(block.start);
        let is_large = block.len() > MOST_LINES || chars > MOST_CHARS;
        let block = if is_large || block.clone().any(|line| is_long(text, line)) {
            line..line + 1
        } else {
            block
        };
        let mut para = Self::default();
        for line in block.filter(|&l| lines.kind(l) == Kind::Paragraph) {
            let start = text.line_to_char(line);
            let read = lines.line(text, line);
            let chars = text_of(text, line);
            if para.at.pop().is_some() {
                para.text.push('\n');
                let before = text.line_to_char(line - 1) + text_of(text, line - 1).len();
                para.at.push(before);
            }
            para.at.extend(start + read.text.start..=start + read.text.end);
            para.text.extend(&chars[read.text]);
        }
        para.find_spans(lines);
        para
    }

    /// The paragraph, heading or cell at a position; `None` where signs mean nothing.
    pub fn at(lines: &Lines, doc: &Document, pos: usize) -> Option<Self> {
        let text = doc.text();
        let line = text.char_to_line(pos);
        let start = text.line_to_char(line);
        let caret = pos - start;
        match lines.kind(line) {
            _ if is_long(text, line) => None,
            Kind::Paragraph => Some(Self::of_paragraph(lines, doc, line)),
            Kind::Heading(_) => {
                let chars = text_of(text, line);
                let range = signs::reach(&chars, lines.line(text, line).text, caret);
                Some(Self::new(lines, &chars, range, start, Place::Heading))
            }
            Kind::TableHead | Kind::TableRow => {
                let chars = text_of(text, line);
                let (_, cell) = signs::cell_at(&chars, lines.line(text, line).text, caret)?;
                Some(Self::new(lines, &chars, cell, start, Place::Cell))
            }
            _ => None,
        }
    }

    pub fn start(&self) -> usize {
        self.at[0]
    }

    pub fn end(&self) -> usize {
        self.at[self.text.len()]
    }

    /// The first character at or after a position.
    pub fn index(&self, pos: usize) -> usize {
        self.at.partition_point(|&at| at < pos).min(self.text.len())
    }

    /// The spans that text typed at `index` would be inside of, the outer ones first.
    pub fn around(&self, index: usize) -> impl Iterator<Item = &Span> {
        self.spans
            .iter()
            .filter(move |s| s.inside().start <= index && index <= s.inside().end && s.open.end > s.open.start)
    }
}
