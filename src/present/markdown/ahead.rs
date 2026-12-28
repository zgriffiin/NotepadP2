//! Looks at the lines after one, as far as they say what that one is.

use super::blocks::Ahead;
use super::lines::{LONGEST, SOON, text_of};
use super::signs;
use ropey::Rope;
use std::cell::RefCell;
use std::ops::Range;

/// What was found when looking ahead, so that no part of the text is looked at again and again.
#[derive(Default)]
pub struct Seen {
    /// Fences that do not end: the sign, the line from where, and the length from which on.
    open: Vec<(char, usize, usize)>,
    /// The ends of code that were found: the sign, the line and the length.
    ends: Vec<(char, usize, usize)>,
    /// The lines that were searched for the end of a comment, which is in the last one of them
    /// when it was `found`.
    comment: Range<usize>,
    found: bool,
    /// The block that was asked for last. It can have very many lines.
    pub block: Range<usize>,
}

/// The lines after `line`.
pub struct After<'a> {
    pub text: &'a Rope,
    pub line: usize,
    pub seen: &'a RefCell<Seen>,
    /// Whether a fence on this line has an end, when that is known.
    pub closes: Option<bool>,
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
