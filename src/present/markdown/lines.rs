//! What every line of a Markdown text is. The lines are read once, and after a change only
//! from there to where nothing is different any more.

use super::ahead::{After, Seen};
use super::blocks::{self, Kind, Leaf, Line, State};
use super::inline::Addresses;
use super::signs;
use crate::doc::{Change, Document};
use eframe::egui::Context;
use ropey::Rope;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::sync::mpsc::{Receiver, channel};

/// The part of a very long line that is looked at.
pub const LONGEST: usize = 20_000;
/// How far to look for the end of front matter or of a comment.
pub const SOON: usize = 200;

/// A text with more characters is read on a thread when it opens, and until then only so many
/// lines of it.
const LARGE: usize = 200_000;
const FIRST: usize = 1_000;
/// How far from the first line that is not read a change can matter.
const MARGIN: usize = 300;
/// A change after which more lines are different is followed on a thread too.
const MOST_AT_ONCE: usize = 10_000;

thread_local! {
    /// How many lines were read on this thread.
    static READ: Cell<usize> = const { Cell::new(0) };
}

/// How many lines were read on this thread, so that a test can tell what a key costs.
pub fn lines_read() -> usize {
    READ.get()
}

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
    /// The first line that is not read yet, while a thread reads all of them.
    unread: Option<usize>,
    /// The lines that a thread is reading, with the version of the text they are for.
    coming: Option<Receiver<(u64, Self)>>,
    /// What is known of the lines further on in this version of the text.
    seen: RefCell<Seen>,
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

/// True for the edge of front matter that ends soon.
fn starts_front_matter(text: &Rope) -> bool {
    let edge = |line: ropey::RopeSlice<'_>| line.len_chars() < 9 && line.to_string().trim_end() == "---";
    // A rule can have such a rule further down too, but an empty line after it.
    let has_first = text.len_lines() > 1 && text.line(1).chars().any(|c| !c.is_whitespace());
    edge(text.line(0)) && has_first && text.lines_at(1).take(SOON).any(edge)
}

impl Lines {
    /// Brings this up to date before the text is shown. Returns true when it was not.
    pub fn start(&mut self, doc: &Document) -> bool {
        let was_behind = self.sync(doc);
        self.dirty = None;
        was_behind
    }

    /// Reads the rest of a large text on a thread. Returns true when it has come.
    pub fn poll(&mut self, doc: &Document, ctx: &Context) -> bool {
        if self.unread.is_none() {
            return false;
        }
        if let Some(coming) = &self.coming {
            let Ok((version, lines)) = coming.try_recv() else {
                return false;
            };
            self.coming = None;
            if doc.changes_since(version).is_some() {
                *self = lines;
                // Text may have been typed since then.
                self.sync(doc);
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

    pub fn read_all(&mut self, text: &Rope) {
        self.unread = None;
        self.seen = RefCell::default();
        self.known = vec![Known::default(); text.len_lines()];
        self.read(text, 0, text.len_lines());
        self.find_addresses(text);
        self.dirty = Some(0..self.known.len());
    }

    /// Reads the first lines of a large text, and leaves the others to a thread.
    fn read_first(&mut self, text: &Rope) {
        self.unread = None;
        self.seen = RefCell::default();
        self.known = vec![Known::default(); text.len_lines().min(FIRST)];
        self.read(text, 0, FIRST);
        self.known.resize(text.len_lines(), Known::default());
        self.dirty = Some(0..self.known.len());
        self.unread = Some(FIRST);
    }

    /// Brings this up to date with the text. Returns true when it was not.
    pub fn sync(&mut self, doc: &Document) -> bool {
        if self.version == Some(doc.version()) {
            return false;
        }
        let missed = self.version.and_then(|version| doc.changes_since(version));
        let missed = missed.and_then(|changes| changes.copied().reduce(Change::and));
        self.version = Some(doc.version());
        match missed.filter(|change| self.can_follow(doc.text(), change)) {
            Some(change) => self.follow(doc.text(), change),
            None if doc.len() > LARGE => self.read_first(doc.text()),
            None => self.read_all(doc.text()),
        }
        true
    }

    /// True for a change of lines that are known, without very much new text.
    fn can_follow(&self, text: &Rope, change: &Change) -> bool {
        let last = text.char_to_line(change.start + change.inserted) + self.known.len() - text.len_lines();
        change.inserted.saturating_sub(change.removed) <= LARGE
            && self.unread.is_none_or(|unread| last + MARGIN < unread)
    }

    /// True for a line of a list or another block that goes on where the lines are not read yet.
    pub fn is_cut(&self, line: usize) -> bool {
        let goes_on = |known: &Known| known.after.leaf != Leaf::None || !known.after.containers().is_empty();
        self.unread
            .and_then(|unread| self.known.get(line..unread))
            .is_some_and(|known| known.iter().all(goes_on))
    }

    /// False when a part of the lines around a range is not read yet.
    pub fn knows(&self, text: &Rope, range: &Range<usize>) -> bool {
        let last = text.char_to_line(range.end);
        self.unread.is_none_or(|unread| last + MARGIN < unread)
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
        self.unread = self.unread.map(|unread| unread + self.known.len() - before.1);
        let unread = self.unread;
        let from = self.read_from(text, first..last + 1, &old);
        let (to, is_other) = self.read(text, from, last + 1);
        if self.unread != unread {
            self.dirty = Some(0..self.known.len());
            return;
        }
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
            // Code that has ended before stays as it is.
            let is_inside = |known: &Known| matches!(known.after.leaf, Leaf::Fence { .. });
            let open = self.known[..lines.start].last().filter(|k| is_inside(k)).and_then(|_| {
                self.known[..lines.start]
                    .iter()
                    .rposition(|k| k.kind == Kind::FenceOpen)
            });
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
            if self.unread.is_some_and(|unread| line >= unread) {
                return (line, is_other);
            }
            if line > to + MOST_AT_ONCE {
                self.unread = Some(line);
                return (line, is_other);
            }
            is_other |= (old.kind == Kind::Definition) != (known.kind == Kind::Definition);
            is_other |= line < to && known.kind == Kind::Definition;
        }
        (self.known.len(), is_other)
    }

    fn line_after(&self, before: State, text: &Rope, line: usize, closes: Option<bool>) -> Line {
        READ.set(READ.get() + 1);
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
        self.unread.is_none_or(|unread| line + 1 < unread)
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
                Kind::Underline(_) | Kind::FenceClose | Kind::Front => true,
                Kind::TableRule | Kind::TableRow | Kind::WideRow => true,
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
