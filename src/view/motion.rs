//! Where the caret goes: by character, word, row and page. It moves over what is shown, so it
//! never stops at characters a presenter leaves out.

use super::index::At;
use super::{Cx, Goal, View};
use crate::doc::Document;
use eframe::egui::{Pos2, Rect, pos2, vec2};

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
    let mut chars = doc.text().chars_at(from);
    match (chars.next(), chars.next()) {
        (Some('\r'), Some('\n')) => from + 2,
        (Some(first), _) if ends_line(first) => from + 1,
        _ => from + word_len(doc.text().chars_at(from).take_while(|&c| !ends_line(c))),
    }
}

/// The start of the word before `from`.
pub fn prev_word(doc: &Document, from: usize) -> usize {
    let mut chars = doc.text().chars_at(from);
    chars.reverse();
    match (chars.next(), chars.next()) {
        (Some('\n'), Some('\r')) => return from - 2,
        (Some('\n'), _) => return from - 1,
        _ => {}
    }
    let mut chars = doc.text().chars_at(from);
    chars.reverse();
    from - word_len_before(chars.take_while(|&c| c != '\n'))
}

/// How long the word that `text` starts with is, with the spaces after it.
pub fn word_len(text: impl Iterator<Item = char>) -> usize {
    let mut text = text.map(class).peekable();
    let first = text.peek().copied();
    let mut len = 0;
    while text.next_if(|&c| Some(c) == first).is_some() {
        len += 1;
    }
    len + text.take_while(|&c| c == Class::Space).count()
}

/// How far back the word before a place starts. `text` is what is before the place, read
/// backwards.
pub fn word_len_before(text: impl Iterator<Item = char>) -> usize {
    let mut text = text.map(class).peekable();
    let mut len = 0;
    while text.next_if(|&c| c == Class::Space).is_some() {
        len += 1;
    }
    let last = text.peek().copied();
    len + text.take_while(|&c| Some(c) == last).count()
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
        let end = self.laid(cx, before).end();
        self.stop_in(cx, before, end)
    }

    /// The position of the place `inside` of a piece. The end of a piece is no place to stop at
    /// when its line goes on: it is the start of the next piece, where the caret would show.
    fn stop_in(&mut self, cx: Cx<'_>, at: At, inside: usize) -> usize {
        let piece = self.index.piece(at);
        let is_cut = inside >= piece.chars && !piece.ends_line && self.index.next(at).is_some();
        let before = is_cut.then(|| self.laid(cx, at).prev(inside)).flatten();
        at.start + before.unwrap_or(inside)
    }

    /// The position in a piece nearest to `pos`, which is relative to the piece.
    pub(super) fn hit_in(&mut self, cx: Cx<'_>, at: At, pos: Pos2) -> usize {
        let inside = self.laid(cx, at).hit(pos);
        self.stop_in(cx, at, inside)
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
        let x = self.column(cx, from, caret);
        let y = if down { caret.bottom() + 1.0 } else { caret.top() - 1.0 };
        let rows = laid.text_rows(from - at.start);
        if y > *rows.start() && y < *rows.end() {
            return self.hit_in(cx, at, pos2(x, y));
        }
        let Some(beside) = self.beside(cx, at, down) else {
            return at.start + if down { laid.end() } else { laid.start() };
        };
        let y = if down { 0.0 } else { self.laid(cx, beside).height };
        self.hit_in(cx, beside, pos2(x, y))
    }

    /// The column to go to from `from`, where the caret shows as `caret`. It is the one that the
    /// moves up and down before this one started from, when nothing else happened since.
    fn column(&mut self, cx: Cx<'_>, from: usize, caret: Rect) -> f32 {
        let here = (cx.doc.version(), from);
        let x = self
            .goal
            .filter(|goal| goal.place == here)
            .map_or(caret.left(), |goal| goal.x);
        self.goal = Some(Goal { place: here, x });
        x
    }

    /// The position a page up or down: the caret stays where it is on screen, and the text moves.
    pub(super) fn page_beside(&mut self, cx: Cx<'_>, from: usize, down: bool) -> usize {
        let at = self.index.at_char(from);
        let caret = self.laid(cx, at).caret(from - at.start);
        let height = cx.area.height();
        let page = (height - caret.height()).max(caret.height()) * if down { 1.0 } else { -1.0 };
        let x = self.column(cx, from, caret);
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
        self.hit_in(cx, at, pos2(laid.room(from - at.start).1, y))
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
        if laid.room(text_start - at.start).0 > left {
            // Past the spaces of an empty cell, the caret would show in the next one.
            return start;
        }
        if from == text_start { start } else { text_start }
    }
}
