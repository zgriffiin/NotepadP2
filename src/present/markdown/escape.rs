//! Which backslashes are signs that do not show: only one that keeps the sign after it from
//! doing something here. Any other one is text, as in `\\server\share`.

use super::blocks::{self, Kind, Leaf, State};
use super::rich::{Cell, Mark, Rich, has};
use super::typing::Closed;
use std::ops::Range;

/// The kind of text a sign is in, as not all signs mean something everywhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// The lines of a paragraph.
    #[default]
    Lines,
    Heading,
    /// A cell of a table, where `\|` stands for a `|`.
    Cell,
}

/// The word that was looked at last. One can have very many backslashes.
#[derive(Default)]
pub struct Word {
    range: Range<usize>,
    is_path: bool,
}

impl Word {
    /// True when the backslash at `at`, which has a sign after it, does not show.
    pub fn hides(&mut self, text: &[char], at: usize, place: Place) -> bool {
        let next = text[at + 1];
        if place == Place::Cell && next == '|' {
            return true;
        }
        let has_meaning = match next {
            '*' | '_' | '~' | '`' | '[' | ']' | '<' => true,
            '!' => text.get(at + 2) == Some(&'['),
            '(' | ':' if at > 0 && text[at - 1] == ']' => true,
            '#' if place == Place::Heading => text[at + 1..].iter().all(|c| *c == '#' || c.is_whitespace()),
            _ => place == Place::Lines && starts_block(text, at),
        };
        has_meaning && !self.is_in_path(text, at)
    }

    /// True for a sign in the path of a file or a folder, such as `C:\_old` or `\\server\_old`.
    pub fn is_in_path(&mut self, text: &[char], at: usize) -> bool {
        if !self.range.contains(&at) {
            let is_space = |c: &char| c.is_whitespace();
            let start = text[..at].iter().rposition(is_space).map_or(0, |i| i + 1);
            let end = text[at..].iter().position(is_space).map_or(text.len(), |i| at + i);
            let word = &text[start..end];
            let is_drive = |w: &[char]| w[0].is_ascii_alphabetic() && w[1..] == [':', '\\'];
            self.is_path = word.starts_with(&['\\', '\\'])
                || word.windows(2).any(|w| w[0] == '\\' && w[1].is_alphanumeric())
                || word.windows(3).any(is_drive);
            self.range = start..end;
        }
        self.is_path
    }
}

/// True when the line would be more than text without the backslash at `at`: a heading, an item
/// or a quote, for example.
fn starts_block(text: &[char], at: usize) -> bool {
    let digits = text[..at].iter().rev().take_while(|c| c.is_ascii_digit()).count();
    let start = at - digits;
    if start > 0 && text[start - 1] != '\n' {
        return false;
    }
    let rest = text[at + 1..].iter().take_while(|c| **c != '\n');
    let line: Vec<char> = text[start..at].iter().chain(rest).copied().collect();
    let mut before = State::default();
    if start > 0 {
        before.leaf = Leaf::Paragraph;
    }
    let read = blocks::read(&before, &line, &Closed);
    read.kind != Kind::Paragraph || read.item.is_some() || !read.after.containers().is_empty()
}

impl Rich {
    /// A backslash right before another one that is a sign, or before the end of a link, is
    /// written twice, or it would take the meaning of that sign away.
    pub fn keep_backslashes(&mut self) {
        let mut slashes = 0;
        for at in 0..self.cells.len() {
            let cell = &self.cells[at];
            let is_slash = cell.shown == '\\' && cell.raw.is_none() && !has(&cell.marks, Mark::Code(0));
            slashes = if is_slash { slashes + 1 } else { 0 };
            let is_link = |cell: &Cell| cell.marks.iter().any(|m| matches!(m, Mark::Link(_)));
            let is_before_sign = match self.cells.get(at + 1) {
                Some(next) => {
                    next.raw.as_ref().is_some_and(|raw| raw.starts_with('\\')) || is_link(cell) && !is_link(next)
                }
                None => is_link(cell),
            };
            if slashes % 2 == 1 && is_before_sign {
                self.cells[at].raw = Some("\\\\".into());
            }
        }
    }

    /// Gives characters a look, or takes it away. `in_path` is false when the signs in a path need
    /// a backslash too, to stay text.
    pub fn set(&mut self, range: Range<usize>, mark: Mark, on: bool, in_path: bool) {
        let text: Vec<char> = self.cells.iter().map(|c| c.shown).collect();
        let mut word = Word::default();
        for at in range {
            let (cell, is_new) = (&mut self.cells[at], matches!(mark, Mark::Code(_)));
            cell.marks.retain(|m| !m.is(mark));
            let is_code = has(&cell.marks, Mark::Code(0));
            if on {
                cell.marks.push(mark);
            }
            // Signs mean nothing inside code; outside of it they need a backslash.
            if is_new && !cell.shown.is_whitespace() && cell.shown != '\u{FFFC}' {
                let is_sign =
                    !on && !is_code && "`*_[]<~".contains(cell.shown) && (!in_path || !word.is_in_path(&text, at));
                self.cells[at].raw = self.raw_of(self.cells[at].shown, is_sign);
            }
        }
        self.keep_backslashes();
    }

    /// The backslash that kept a line from being a heading or an item goes when the sign after
    /// it is not at the start of the line any more, because there it would show. So does the one
    /// before a `#` at the end of a heading, when the signs of bold text come after it.
    pub fn drop_backslashes(&mut self, before: Option<char>) {
        let is_start = |c: char| c.is_ascii_digit() || c == '\n';
        let mut starts = before.is_none_or(is_start);
        for cell in &mut self.cells {
            let is_alone = "#-+=>.)".contains(cell.shown) && self.place != Place::Heading;
            let is_last = cell.shown == '#' && self.place == Place::Heading && !cell.marks.is_empty();
            if (is_last || !starts && is_alone) && cell.raw.as_ref().is_some_and(|raw| raw.starts_with('\\')) {
                cell.raw = None;
            }
            starts = cell.shown == '\n' || (starts && cell.shown.is_ascii_digit());
        }
    }

    /// How a character is written when that is not just the character.
    pub fn raw_of(&self, c: char, is_sign: bool) -> Option<String> {
        let is_sign = is_sign || (c == '|' && self.place == Place::Cell);
        is_sign.then(|| format!("\\{c}"))
    }
}

/// Text to put between the brackets of a link, with the signs it needs there.
pub fn in_brackets(text: &str, place: Place) -> String {
    let mut new = String::new();
    // A backslash is only a sign before another one, so most stay as they are.
    let mut slashes = 0;
    for c in text.chars() {
        if matches!(c, '[' | ']') || (c == '|' && place == Place::Cell) {
            new += if slashes % 2 == 1 { "\\\\" } else { "\\" };
        }
        slashes = if c == '\\' { slashes + 1 } else { 0 };
        new.push(c);
    }
    if slashes % 2 == 1 {
        new.push('\\');
    }
    new
}
