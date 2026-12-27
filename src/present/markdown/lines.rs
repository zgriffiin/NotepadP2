//! What every line of a Markdown text is. The lines are read once, and after a change only
//! from there to where nothing is different any more.

use super::blocks::{self, Ahead, Kind, Leaf, Line, State};
use super::inline::Addresses;
use super::signs;
use crate::doc::{Change, Document};
use eframe::egui::Context;
use ropey::Rope;
use std::cell::RefCell;
use std::ops::Range;
use std::sync::mpsc::{Receiver, channel};

/// The part of a very long line that is looked at.
pub const LONGEST: usize = 20_000;
/// How far to look for the end of front matter or of a comment.
const SOON: usize = 200;

/// A text with more characters is read on a thread when it opens, and until then only so many
/// lines of it.
const LARGE: usize = 200_000;
const FIRST: usize = 1_000;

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
    addresses: Addresses,
    /// The lines that look different since `take_dirty`.
    dirty: Option<Range<usize>>,
    /// True while only the first lines of a large text are read.
    is_start: bool,
    /// The lines that a thread is reading, with the version of the text they are for.
    coming: Option<Receiver<(u64, Self)>>,
    /// What is known of the lines further on in this version of the text.
    seen: RefCell<Seen>,
}

/// What was found when looking ahead, so that no part of the text is looked at again and again.
#[derive(Default)]
struct Seen {
    /// Fences that do not end: the sign, the line from where, and the length from which on.
    open: Vec<(char, usize, usize)>,
    /// The ends of code that were found: the sign, the line and the length.
    ends: Vec<(char, usize, usize)>,
    /// The lines that were searched for the end of a comment, which is in the last one of them
    /// when it was `found`.
    comment: Range<usize>,
    found: bool,
    /// The block that was asked for last. It can have very many lines.
    block: Range<usize>,
}

/// The text of a line, without its line end. Of a very long one, only the start.
pub fn text_of(text: &Rope, line: usize) -> Vec<char> {
    without_end(text.line(line).chars().take(LONGEST).collect())
}

/// All of the text of a line, for edits.
pub fn whole_text_of(text: &Rope, line: usize) -> Vec<char> {
    without_end(text.line(line).chars().collect())
}

pub fn is_long(text: &Rope, line: usize) -> bool {
    text.line(line).len_chars() >= LONGEST
}

fn without_end(mut chars: Vec<char>) -> Vec<char> {
    // Any other "\r" is a part of the text, as it is for the caret.
    if chars.pop_if(|c| *c == '\n').is_some() {
        chars.pop_if(|c| *c == '\r');
    }
    chars
}

struct After<'a> {
    text: &'a Rope,
    line: usize,
    seen: &'a RefCell<Seen>,
    /// Whether a fence on this line has an end, when that is known.
    closes: Option<bool>,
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
        if let Some(closes) = self.closes {
            return closes;
        }
        let mut seen = self.seen.borrow_mut();
        let is_known = |(s, line, l): &(char, usize, usize)| *s == sign && *line <= self.line && *l <= len;
        if seen.open.iter().any(is_known) {
            return false;
        }
        let is_ahead = |(s, line, l): &(char, usize, usize)| *s == sign && *line > self.line && *l >= len;
        if seen.ends.iter().any(is_ahead) {
            return true;
        }
        let end = self.lines().enumerate().find_map(|(i, line)| {
            let mut chars = line.chars().skip_while(|c| c.is_whitespace() || *c == '>').peekable();
            if chars.peek() != Some(&sign) {
                return None;
            }
            let rest: Vec<char> = chars.collect();
            let (_, l, _) = signs::fence(&rest).filter(|(s, l, alone)| *s == sign && *alone && *l >= len)?;
            Some((sign, self.line + 1 + i, l))
        });
        let list = if end.is_some() { &mut seen.ends } else { &mut seen.open };
        list.retain(|(s, ..)| *s != sign);
        list.push(end.unwrap_or((sign, self.line, len)));
        end.is_some()
    }

    fn comment_ends(&self) -> bool {
        let mut seen = self.seen.borrow_mut();
        let last = (self.line + SOON).min(self.text.len_lines() - 1);
        if !(seen.comment.start..=seen.comment.end).contains(&self.line) {
            seen.comment = self.line..self.line;
            seen.found = false;
        } else if seen.found && seen.comment.end > self.line {
            return seen.comment.end - 1 <= last;
        }
        let from = seen.comment.end;
        let ends = |line: &ropey::RopeSlice<'_>| line.chars().take(LONGEST).collect::<String>().contains("-->");
        let mut lines = self.text.lines_at(from).take((last + 1).saturating_sub(from));
        let place = lines.position(|line| ends(&line));
        seen.found = place.is_some();
        seen.comment.end = place.map_or((last + 1).max(from), |place| from + place + 1);
        seen.found
    }
}

/// True for the edge of front matter that ends soon.
fn starts_front_matter(text: &Rope) -> bool {
    let edge = |line: ropey::RopeSlice<'_>| line.len_chars() < 9 && line.to_string().trim_end() == "---";
    edge(text.line(0)) && text.lines_at(1).take(SOON).any(edge)
}

impl Lines {
    /// Reads the lines, or, of a large text, the first ones, when none are read yet. Returns
    /// true when it did.
    pub fn start(&mut self, doc: &Document) -> bool {
        if self.is_start && self.version == Some(doc.version()) {
            return false;
        }
        if self.version.is_some() || doc.len() <= LARGE {
            let was_behind = self.sync(doc);
            self.dirty = None;
            return was_behind;
        }
        let text = doc.text();
        self.known = vec![Known::default(); text.len_lines()];
        self.known.truncate(FIRST);
        self.read(text, 0, FIRST);
        self.known.resize(text.len_lines(), Known::default());
        self.version = Some(doc.version());
        self.is_start = true;
        true
    }

    /// Reads the rest of a large text on a thread. Returns true when it has come.
    pub fn poll(&mut self, doc: &Document, ctx: &Context) -> bool {
        if !self.is_start {
            return false;
        }
        if let Some(coming) = &self.coming {
            let Ok((version, lines)) = coming.try_recv() else {
                return false;
            };
            self.coming = None;
            if version == doc.version() {
                *self = lines;
                return true;
            }
        }
        let (done, coming) = channel();
        self.coming = Some(coming);
        let (text, version, ctx) = (doc.text().clone(), doc.version(), ctx.clone());
        std::thread::spawn(move || {
            let mut lines = Self::default();
            lines.read_all(&text);
            lines.version = Some(version);
            let _ = done.send((version, lines));
            ctx.request_repaint();
        });
        false
    }

    fn read_all(&mut self, text: &Rope) {
        self.seen = RefCell::default();
        self.known = vec![Known::default(); text.len_lines()];
        self.read(text, 0, text.len_lines());
        self.find_addresses(text);
        self.dirty = Some(0..self.known.len());
        self.is_start = false;
        self.coming = None;
    }

    /// Brings this up to date with the text. Returns true when it was not.
    pub fn sync(&mut self, doc: &Document) -> bool {
        if self.version == Some(doc.version()) && !self.is_start {
            return false;
        }
        let missed = self.version.and_then(|version| doc.changes_since(version));
        let missed = missed.and_then(|changes| changes.copied().reduce(Change::and));
        self.version = Some(doc.version());
        match missed.filter(|_| !self.is_start) {
            Some(change) => self.follow(doc.text(), change),
            None => self.read_all(doc.text()),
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
        self.seen = RefCell::default();
        let before = (self.dirty.take(), self.known.len());
        let first = text.char_to_line(change.start);
        let last = text.char_to_line(change.start + change.inserted);
        let old_last = last + self.known.len() - text.len_lines();
        let old = self
            .known
            .splice(first..=old_last, vec![Known::default(); last + 1 - first]);
        let old: Vec<Kind> = old.map(|k| k.kind).collect();
        let from = self.read_from(text, first..last + 1, &old);
        let (to, is_other) = self.read(text, from, last + 1);
        if is_other || old.contains(&Kind::Definition) {
            let old = std::mem::take(&mut self.addresses);
            self.find_addresses(text);
            if old != self.addresses {
                self.dirty = Some(0..self.known.len());
                return;
            }
        }
        // The lines beside a change can be parts of the same paragraph or table.
        let mut dirty = self.block(from).start.saturating_sub(1)..self.block(to - 1).end + 2;
        if let (Some(old), len) = before {
            // Those of an earlier change that were not taken yet, wherever this one moved them.
            let (more, less) = (
                self.known.len().saturating_sub(len),
                len.saturating_sub(self.known.len()),
            );
            dirty.start = dirty.start.min(old.start.saturating_sub(less));
            dirty.end = dirty.end.max(old.end + more);
        }
        self.dirty = Some(dirty);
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
    /// line after the last one that was read, and whether an address of a link may be different.
    fn read(&mut self, text: &Rope, from: usize, to: usize) -> (usize, bool) {
        let mut is_other = false;
        for line in from..self.known.len() {
            let read = self.line_after(self.before(text, line), text, line, None);
            let known = Known {
                kind: read.kind,
                after: read.after,
                continues: read.continues,
            };
            let old = std::mem::replace(&mut self.known[line], known);
            if line >= to && old == known {
                return (line + 1, is_other);
            }
            is_other |= (old.kind == Kind::Definition) != (known.kind == Kind::Definition);
            is_other |= line < to && known.kind == Kind::Definition;
        }
        (self.known.len(), is_other)
    }

    fn line_after(&self, before: State, text: &Rope, line: usize, closes: Option<bool>) -> Line {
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
        blocks::read(
            &before,
            &chars,
            &After {
                text,
                line,
                seen: &self.seen,
                closes,
            },
        )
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
                signs::definition(&chars[start..])
            })
            .collect();
    }

    /// True when this is right for the text as it is now.
    pub fn is_current(&self, doc: &Document) -> bool {
        self.version == Some(doc.version())
    }

    pub fn addresses(&self) -> &Addresses {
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

    /// False for a line of a large text that was only just opened.
    pub fn is_read(&self, line: usize) -> bool {
        !self.is_start || line + 1 < FIRST
    }

    /// Everything about a line.
    pub fn line(&self, text: &Rope, line: usize) -> Line {
        let closes = self.is_read(line).then(|| self.kind(line) == Kind::FenceOpen);
        self.line_after(self.before(text, line), text, line, closes)
    }

    /// The lines of the paragraph, the table or the code that `line` is part of.
    pub fn block(&self, line: usize) -> Range<usize> {
        let last = self.seen.borrow().block.clone();
        if last.contains(&line) {
            return last;
        }
        let belongs = |line: usize| match self.known.get(line) {
            Some(known) => match known.kind {
                Kind::Paragraph => known.continues,
                Kind::Underline(_) | Kind::TableRule | Kind::TableRow | Kind::FenceClose | Kind::Front => true,
                // Indented code has no lines that open or close it.
                Kind::Code => known.after.leaf != Leaf::None,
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
        let block = start..end.min(self.known.len());
        self.seen.borrow_mut().block = block.clone();
        block
    }
}
