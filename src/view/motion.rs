//! Where the caret goes: by character, word, row and page. It moves over what is shown, so it
//! never stops at characters a presenter leaves out.

use super::index::At;
use super::{Cx, View};
use crate::doc::Document;
use eframe::egui::{pos2, vec2};

/// Characters that belong together when the caret moves by words.
#[derive(PartialEq, Eq, Clone, Copy)]
enum Class {
    Space,
    Word,
    Other,
}

fn class(c: char) -> Class {
    if c.is_whitespace() {
        Class::Space
    } else if c.is_alphanumeric() || c == '_' {
        Class::Word
    } else {
        Class::Other
    }
}

/// True for the characters of a line end.
fn ends_line(c: char) -> bool {
    c == '\n' || c == '\r'
}

/// The start of the next word after `from`.
pub fn next_word(doc: &Document, from: usize) -> usize {
    let text = doc.text();
    let mut chars = text.chars_at(from).peekable();
    let Some(first) = chars.peek().copied() else {
        return from;
    };
    let mut at = from;
    if chars.next_if_eq(&'\r').is_some() {
        return from + 1 + usize::from(chars.next() == Some('\n'));
    }
    while chars.next_if(|&c| class(c) == class(first) && !ends_line(c)).is_some() {
        at += 1;
    }
    if at == from {
        return from + 1;
    }
    while chars.next_if(|&c| class(c) == Class::Space && !ends_line(c)).is_some() {
        at += 1;
    }
    at
}

/// The start of the word before `from`.
pub fn prev_word(doc: &Document, from: usize) -> usize {
    let mut chars = doc.text().chars_at(from);
    chars.reverse();
    let mut chars = chars.peekable();
    let mut at = from;
    while chars.next_if(|&c| class(c) == Class::Space && c != '\n').is_some() {
        at -= 1;
    }
    let Some(last) = chars.peek().copied() else { return at };
    if last == '\n' {
        chars.next();
        let end = 1 + usize::from(chars.next() == Some('\r'));
        return if at == from { at - end } else { at };
    }
    while chars.next_if(|&c| class(c) == class(last)).is_some() {
        at -= 1;
    }
    at
}

/// How far the word at the start of `text` goes, with the spaces after it.
pub fn word_end(text: &[char]) -> usize {
    let Some(&first) = text.first() else { return 0 };
    let word = text.iter().take_while(|&&c| class(c) == class(first)).count();
    word + text[word..].iter().take_while(|&&c| class(c) == Class::Space).count()
}

/// Where the word at the end of `text` starts, when spaces after it do not count.
pub fn word_start(text: &[char]) -> usize {
    let spaces = text.iter().rev().take_while(|&&c| class(c) == Class::Space).count();
    let text = &text[..text.len() - spaces];
    let Some(&last) = text.last() else { return 0 };
    text.len() - text.iter().rev().take_while(|&&c| class(c) == class(last)).count()
}

/// The word, or the run of spaces or signs, around `at`.
pub fn around(text: &[char], at: usize) -> std::ops::Range<usize> {
    let after = text.get(at).copied();
    let before = at.checked_sub(1).and_then(|b| text.get(b)).copied();
    // At the end of a word, the word counts and not what follows it.
    let ends_word = before.map(class) == Some(Class::Word);
    let beside = if ends_word { before } else { after.or(before) };
    let Some(kind) = beside.map(class) else {
        return at..at;
    };
    let same = |c: &&char| class(**c) == kind;
    at - text[..at].iter().rev().take_while(same).count()..at + text[at..].iter().take_while(same).count()
}

impl View {
    /// The next piece, or the one before, that the caret can stand in.
    pub(super) fn beside(&mut self, cx: Cx<'_>, at: At, down: bool) -> Option<At> {
        let mut at = at;
        loop {
            at = if down {
                self.index.next_shown(at)
            } else {
                self.index.prev_shown(at)
            }?;
            if !self.laid(cx, at).skip {
                return Some(at);
            }
        }
    }

    pub(super) fn char_after(&mut self, cx: Cx<'_>, from: usize) -> usize {
        let at = self.index.at_char(from);
        let laid = self.laid(cx, at);
        if let Some(next) = laid.next(from - at.start) {
            return at.start + next;
        }
        match self.beside(cx, at, true) {
            Some(next) => next.start + self.laid(cx, next).start(),
            None => from,
        }
    }

    pub(super) fn char_before(&mut self, cx: Cx<'_>, from: usize) -> usize {
        let at = self.index.at_char(from);
        let laid = self.laid(cx, at);
        if let Some(before) = laid.prev(from - at.start) {
            return at.start + before;
        }
        let Some(before) = self.beside(cx, at, false) else {
            return at.start + laid.start().min(from - at.start);
        };
        let ends_line = self.index.piece(before).ends_line;
        let laid = self.laid(cx, before);
        let end = laid.end();
        // A cut inside a long line is not a character to stop at.
        let stop = if ends_line { end } else { laid.prev(end).unwrap_or(end) };
        before.start + stop
    }

    /// The start of the next word, or of the one before.
    pub(super) fn word_beside(&mut self, cx: Cx<'_>, from: usize, forward: bool) -> usize {
        let at = self.index.at_char(from);
        let laid = self.laid(cx, at);
        if !laid.is_whole() {
            let to = laid.word(from - at.start, forward).map(|to| at.start + to);
            return to.unwrap_or_else(|| {
                if forward {
                    self.char_after(cx, from)
                } else {
                    self.char_before(cx, from)
                }
            });
        }
        let to = if forward {
            next_word(cx.doc, from)
        } else {
            prev_word(cx.doc, from)
        };
        self.out_of_hidden(to, forward)
    }

    /// The word around `from`.
    pub(super) fn word_around(&mut self, cx: Cx<'_>, from: usize) -> std::ops::Range<usize> {
        let at = self.index.at_char(from);
        let word = self.laid(cx, at).word_around(from - at.start);
        at.start + word.start..at.start + word.end
    }

    /// The position `to`, or the nearest one in view on the way there when it is hidden.
    pub(super) fn out_of_hidden(&self, to: usize, forward: bool) -> usize {
        let at = self.index.at_char(to);
        if !self.index.is_hidden(at) {
            return to;
        }
        if forward && let Some(next) = self.index.next_shown(at) {
            return next.start;
        }
        let before = self.index.shown_from(at);
        before.start + self.index.piece(before).chars - 1
    }

    /// The position one row up or down, in the column the caret started from.
    pub(super) fn row_beside(&mut self, cx: Cx<'_>, from: usize, down: bool) -> usize {
        let at = self.index.at_char(from);
        let laid = self.laid(cx, at);
        let caret = laid.caret(from - at.start);
        let x = *self.goal_x.get_or_insert(caret.left());
        let y = if down { caret.bottom() + 1.0 } else { caret.top() - 1.0 };
        let rows = laid.text_rows(from - at.start);
        if y > *rows.start() && y < *rows.end() {
            return at.start + laid.hit(pos2(x, y));
        }
        let Some(beside) = self.beside(cx, at, down) else {
            return at.start + if down { laid.end() } else { laid.start() };
        };
        let laid = self.laid(cx, beside);
        let y = if down { 0.0 } else { laid.height };
        beside.start + laid.hit(pos2(x, y))
    }

    /// The position a page up or down: the caret stays where it is on screen, and the text moves.
    pub(super) fn page_beside(&mut self, cx: Cx<'_>, from: usize, down: bool) -> usize {
        let at = self.index.at_char(from);
        let caret = self.laid(cx, at).caret(from - at.start);
        let height = cx.area.height();
        let page = (height - caret.height()).max(caret.height()) * if down { 1.0 } else { -1.0 };
        let x = *self.goal_x.get_or_insert(caret.left());
        let y = self.y_of(cx, at).unwrap_or(0.0) + caret.center().y;
        self.anchor.below += page;
        self.settle(cx, 0.0);
        // At the end of the text the view moves less than a page, and the caret goes further.
        let moved = self.y_of(cx, at).map_or(page, |new| y - caret.center().y - new);
        let y = y + page - moved;
        let to = self.hit(cx, cx.area.min + vec2(x - self.left, y));
        let is_further = if down { to > from } else { to < from };
        if is_further {
            to
        } else {
            self.row_beside(cx, from, down)
        }
    }

    /// The end of the row the caret is on.
    pub(super) fn row_end(&mut self, cx: Cx<'_>, from: usize) -> usize {
        let at = self.index.at_char(from);
        let laid = self.laid(cx, at);
        let y = laid.caret(from - at.start).center().y;
        at.start + laid.hit(pos2(laid.room(from - at.start).1, y))
    }

    /// The start of the row, or, on the first row of a line, the first character that is not a
    /// space. Asked again from there, the start of the line.
    pub(super) fn row_start(&mut self, cx: Cx<'_>, from: usize) -> usize {
        let at = self.index.at_char(from);
        let laid = self.laid(cx, at);
        let y = laid.caret(from - at.start).center().y;
        // In a table, a cell has rows of its own.
        let left = laid.room(from - at.start).0;
        let start = at.start + laid.hit(pos2(left, y));
        if start != at.start + laid.hit(pos2(left, 0.0)) {
            return start;
        }
        let spaces = cx.doc.text().chars_at(start).take_while(|c| *c == ' ' || *c == '\t');
        let text_start = start + spaces.count();
        if from == text_start { start } else { text_start }
    }
}
