//! Where the caret goes: by character, word, row and page. It moves over what is shown, so it
//! never stops at characters a presenter leaves out.

use super::{Cx, View};
use crate::doc::Document;
use eframe::egui::pos2;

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

/// The word, or the run of spaces or signs, around `at`.
pub fn word_around(doc: &Document, at: usize) -> std::ops::Range<usize> {
    let text = doc.text();
    let after = text.get_char(at).filter(|&c| !ends_line(c));
    let before = at
        .checked_sub(1)
        .and_then(|b| text.get_char(b))
        .filter(|&c| !ends_line(c));
    // At the end of a word, the word counts and not what follows it.
    let ends_word = before.map(class) == Some(Class::Word);
    let beside = if ends_word { before } else { after.or(before) };
    let Some(kind) = beside.map(class) else {
        return at..at;
    };
    let same = |c: &char| class(*c) == kind && !ends_line(*c);
    let mut back = text.chars_at(at);
    back.reverse();
    at - back.take_while(same).count()..at + text.chars_at(at).take_while(same).count()
}

impl View {
    pub(super) fn char_after(&mut self, cx: Cx<'_>, from: usize) -> usize {
        let at = self.index.at_char(from);
        let laid = self.laid(cx, at);
        if let Some(next) = laid.next(from - at.start) {
            return at.start + next;
        }
        self.index.next_shown(at).map_or(from, |next| next.start)
    }

    pub(super) fn char_before(&mut self, cx: Cx<'_>, from: usize) -> usize {
        let at = self.index.at_char(from);
        let laid = self.laid(cx, at);
        if let Some(before) = laid.prev(from - at.start) {
            return at.start + before;
        }
        let Some(before) = self.index.prev_shown(at) else {
            return 0;
        };
        let ends_line = self.index.piece(before).ends_line;
        let laid = self.laid(cx, before);
        let end = laid.end();
        // A cut inside a long line is not a character to stop at.
        let stop = if ends_line { end } else { laid.prev(end).unwrap_or(end) };
        before.start + stop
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
        let rows = laid.text_rows();
        if y > *rows.start() && y < *rows.end() {
            return at.start + laid.hit(pos2(x, y));
        }
        let beside = if down {
            self.index.next_shown(at)
        } else {
            self.index.prev_shown(at)
        };
        let Some(beside) = beside else {
            return if down { cx.doc.len() } else { 0 };
        };
        let laid = self.laid(cx, beside);
        let y = if down { 0.0 } else { laid.height };
        beside.start + laid.hit(pos2(x, y))
    }

    /// The position a page up or down.
    pub(super) fn page_beside(&mut self, cx: Cx<'_>, from: usize, down: bool) -> usize {
        let row = cx.look.row_height();
        let rows = ((cx.area.height() / row) as usize).saturating_sub(1).max(1);
        let page = rows as f32 * row;
        self.anchor.below += if down { page } else { -page };
        (0..rows).fold(from, |at, _| self.row_beside(cx, at, down))
    }

    /// The end of the row the caret is on.
    pub(super) fn row_end(&mut self, cx: Cx<'_>, from: usize) -> usize {
        let at = self.index.at_char(from);
        let laid = self.laid(cx, at);
        let y = laid.caret(from - at.start).center().y;
        at.start + laid.hit(pos2(f32::INFINITY, y))
    }

    /// The start of the row, or, on the first row of a line, the first character that is not a
    /// space. Asked again from there, the start of the line.
    pub(super) fn row_start(&mut self, cx: Cx<'_>, from: usize) -> usize {
        let at = self.index.at_char(from);
        let laid = self.laid(cx, at);
        let y = laid.caret(from - at.start).center().y;
        let start = at.start + laid.hit(pos2(0.0, y));
        if start != at.start + laid.hit(pos2(0.0, 0.0)) {
            return start;
        }
        let spaces = cx.doc.text().chars_at(start).take_while(|c| *c == ' ' || *c == '\t');
        let text_start = start + spaces.count();
        if from == text_start { start } else { text_start }
    }
}
