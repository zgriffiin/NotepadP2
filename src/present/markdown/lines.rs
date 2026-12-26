//! What every line of a Markdown text is. The lines are read once, and after a change only
//! from there to where nothing is different any more.

use super::blocks::{self, Ahead, Kind, Leaf, Line, State};
use crate::doc::{Change, Document};
use ropey::Rope;
use std::collections::HashMap;
use std::ops::Range;

/// The part of a very long line that is looked at.
pub const LONGEST: usize = 20_000;
/// How far to look for the end of front matter or of a comment.
const SOON: usize = 200;

/// What is remembered of a line. The rest is read again when it is needed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Known {
    kind: Kind,
    after: State,
    continues: bool,
}

#[derive(Default)]
pub struct Lines {
    known: Vec<Known>,
    /// The version of the document this is right for.
    version: Option<u64>,
    /// The addresses of links that are used by name.
    addresses: HashMap<String, String>,
    /// The lines that look different since `take_dirty`.
    dirty: Option<Range<usize>>,
}

/// The text of a line, without its line end.
pub fn text_of(text: &Rope, line: usize) -> Vec<char> {
    let mut chars: Vec<char> = text.line(line).chars().take(LONGEST).collect();
    while matches!(chars.last(), Some('\n' | '\r')) {
        chars.pop();
    }
    chars
}

struct After<'a> {
    text: &'a Rope,
    line: usize,
}

impl After<'_> {
    fn lines(&self) -> impl Iterator<Item = ropey::RopeSlice<'_>> {
        self.text.lines_at((self.line + 1).min(self.text.len_lines()))
    }
}

impl Ahead for After<'_> {
    fn next(&self) -> Vec<char> {
        if self.line + 1 < self.text.len_lines() {
            text_of(self.text, self.line + 1)
        } else {
            Vec::new()
        }
    }

    fn closes(&self, sign: char, len: usize) -> bool {
        self.lines().any(|line| {
            let mut chars = line.chars().skip_while(|c| c.is_whitespace() || *c == '>').peekable();
            if chars.peek() != Some(&sign) {
                return false;
            }
            let rest: Vec<char> = chars.collect();
            blocks::fence(&rest).is_some_and(|(s, l, alone)| s == sign && alone && l >= len)
        })
    }

    fn comment_ends(&self) -> bool {
        let here = self.text.line(self.line);
        std::iter::once(here)
            .chain(self.lines().take(SOON))
            .any(|line| line.to_string().contains("-->"))
    }
}

/// True for the edge of front matter that ends soon.
fn starts_front_matter(text: &Rope) -> bool {
    let edge = |line: ropey::RopeSlice<'_>| line.len_chars() < 9 && line.to_string().trim_end() == "---";
    edge(text.line(0)) && text.lines_at(1).take(SOON).any(edge)
}

impl Lines {
    /// Brings this up to date with the text. Returns true when it was not.
    pub fn sync(&mut self, doc: &Document) -> bool {
        if self.version == Some(doc.version()) {
            return false;
        }
        let missed = self.version.and_then(|version| doc.changes_since(version));
        let missed: Vec<Change> = missed.map(|c| c.copied().collect()).unwrap_or_default();
        self.version = Some(doc.version());
        if let [change] = missed[..] {
            self.follow(doc.text(), change);
        } else {
            self.known = vec![Known::default(); doc.text().len_lines()];
            self.read(doc.text(), 0, doc.text().len_lines());
            self.find_addresses(doc.text());
            self.dirty = Some(0..self.known.len());
        }
        true
    }

    /// The characters of the lines that look different since the last call.
    pub fn take_dirty(&mut self, doc: &Document) -> Option<Range<usize>> {
        let lines = self.dirty.take()?;
        let text = doc.text();
        Some(text.line_to_char(lines.start)..text.line_to_char(lines.end.min(text.len_lines())))
    }

    fn follow(&mut self, text: &Rope, change: Change) {
        let first = text.char_to_line(change.start);
        let last = text.char_to_line(change.start + change.inserted);
        let old_last = last + self.known.len() - text.len_lines();
        let old = self
            .known
            .splice(first..=old_last, vec![Known::default(); last + 1 - first]);
        let old: Vec<Kind> = old.map(|k| k.kind).collect();
        let from = self.read_from(text, first..last + 1, &old);
        let to = self.read(text, from, last + 1);
        let new = &self.known[first..=last];
        if old.contains(&Kind::Definition) || new.iter().any(|k| k.kind == Kind::Definition) {
            let before = std::mem::take(&mut self.addresses);
            self.find_addresses(text);
            if before != self.addresses {
                self.dirty = Some(0..self.known.len());
                return;
            }
        }
        // The lines beside a change can be parts of the same paragraph or table.
        self.dirty = Some(self.block(from).start.saturating_sub(1)..self.block(to - 1).end + 2);
    }

    /// The first line that can be different after a change of `lines`, which were `old`.
    fn read_from(&self, text: &Rope, lines: Range<usize>, old: &[Kind]) -> usize {
        let mut from = lines.start.saturating_sub(1);
        if lines.start < SOON {
            from = 0;
        }
        let looks = |sign: &str| {
            lines
                .clone()
                .any(|line| text.line(line).chars().take(LONGEST).collect::<String>().contains(sign))
        };
        let was_fence = |kind: &Kind| matches!(kind, Kind::FenceOpen | Kind::FenceClose | Kind::FenceAlone);
        if old.iter().any(was_fence) || looks("```") || looks("~~~") {
            // A fence may now have an end, or lose it.
            let alone = self.known[..lines.start]
                .iter()
                .position(|k| k.kind == Kind::FenceAlone);
            let open = self.known[..lines.start]
                .iter()
                .rposition(|k| k.kind == Kind::FenceOpen);
            from = from.min(alone.unwrap_or(from)).min(open.unwrap_or(from));
        }
        if old.contains(&Kind::Html) || looks("-->") {
            from = from.min(lines.start.saturating_sub(SOON));
        }
        from
    }

    /// Reads the lines from `from` to at least `to`, and on until nothing changes. Returns the
    /// line after the last one that was read.
    fn read(&mut self, text: &Rope, from: usize, to: usize) -> usize {
        for line in from..self.known.len() {
            let read = Self::line_after(self.before(text, line), text, line);
            let known = Known {
                kind: read.kind,
                after: read.after,
                continues: read.continues,
            };
            if line >= to && self.known[line] == known {
                return line + 1;
            }
            self.known[line] = known;
        }
        self.known.len()
    }

    fn line_after(before: State, text: &Rope, line: usize) -> Line {
        let chars = text_of(text, line);
        if line == 0 && before.leaf == Leaf::Front {
            return Line {
                kind: Kind::FrontEdge,
                after: before,
                continues: false,
                item: None,
                text: 0..chars.len(),
            };
        }
        blocks::read(&before, &chars, &After { text, line })
    }

    fn before(&self, text: &Rope, line: usize) -> State {
        match line.checked_sub(1) {
            Some(before) => self.known[before].after,
            None if starts_front_matter(text) => State::front_matter(),
            None => State::default(),
        }
    }

    fn find_addresses(&mut self, text: &Rope) {
        self.addresses = self
            .known
            .iter()
            .enumerate()
            .rev() // Of two with the same name, the first counts.
            .filter(|(_, k)| k.kind == Kind::Definition)
            .filter_map(|(line, _)| {
                let chars = text_of(text, line);
                let start = chars.iter().position(|c| *c == '[')?;
                blocks::definition(&chars[start..])
            })
            .collect();
    }

    pub fn addresses(&self) -> &HashMap<String, String> {
        &self.addresses
    }

    pub fn len(&self) -> usize {
        self.known.len()
    }

    pub fn kind(&self, line: usize) -> Kind {
        self.known.get(line).map_or(Kind::Blank, |k| k.kind)
    }

    pub fn known(&self, line: usize) -> Option<&State> {
        self.known.get(line).map(|known| &known.after)
    }

    pub fn state(&self, line: usize) -> &State {
        &self.known[line].after
    }

    /// Everything about a line.
    pub fn line(&self, text: &Rope, line: usize) -> Line {
        Self::line_after(self.before(text, line), text, line)
    }

    /// The lines of the paragraph, the table or the code that `line` is part of.
    pub fn block(&self, line: usize) -> Range<usize> {
        let belongs = |line: usize| match self.known.get(line) {
            Some(known) => match known.kind {
                Kind::Paragraph => known.continues,
                Kind::Underline(_) | Kind::TableRule | Kind::TableRow | Kind::FenceClose | Kind::Front => true,
                Kind::Code => line > 0 && self.known[line - 1].after.leaf != Leaf::None,
                Kind::FrontEdge => line > 0,
                _ => false,
            },
            None => false,
        };
        let mut start = line.min(self.known.len() - 1);
        while belongs(start) {
            start -= 1;
        }
        let mut end = line + 1;
        while belongs(end) {
            end += 1;
        }
        start..end.min(self.known.len())
    }
}
