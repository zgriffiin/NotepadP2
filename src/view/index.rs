//! Where every piece of the text is on the page, without laying out the text.
//!
//! The text is cut into pieces: one per line, and several for a very long line, so a file that
//! is one line of two million characters is as fast as any other. A piece knows its length and
//! its height, which is an estimate until the piece is first shown. The pieces are kept in
//! chunks that know their sums, so a position is found without walking through all pieces.

use super::laid::Laid;
use crate::doc::Change;
use ropey::{Rope, RopeSlice};
use std::ops::Range;
use std::sync::Arc;

/// A line longer than this is cut into pieces, at a good place soon after it.
pub const PIECE: usize = 2000;
/// The longest a piece gets while looking for a good place to cut.
const PIECE_MAX: usize = PIECE + 400;
/// With less than this left, a piece is joined with the rest of its line.
const SHORT: usize = PIECE / 2;
const CHUNK: usize = 256;

pub struct Piece {
    /// The length in characters, with the line end.
    pub chars: usize,
    /// True when the piece ends with a line end.
    pub ends_line: bool,
    /// Zero while the piece is hidden.
    pub height: f32,
    /// True inside a section that is collapsed.
    hidden: bool,
    /// The piece as last shown.
    pub laid: Option<Arc<Laid>>,
}

#[derive(Default)]
struct Chunk {
    pieces: Vec<Piece>,
    chars: usize,
    lines: usize,
    height: f64,
    /// True when none of the pieces is in view, so they can be passed at once.
    hidden: bool,
}

impl Chunk {
    fn new(pieces: Vec<Piece>) -> Self {
        Self {
            chars: pieces.iter().map(|p| p.chars).sum(),
            lines: pieces.iter().filter(|p| p.ends_line).count(),
            height: pieces.iter().map(|p| f64::from(p.height)).sum(),
            hidden: pieces.iter().all(|p| p.hidden),
            pieces,
        }
    }
}

/// One piece and where it starts. It is only right until the text changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct At {
    chunk: usize,
    piece: usize,
    /// The position of its first character.
    pub start: usize,
    /// The number of the line it is on, from 0.
    pub line: usize,
}

/// Guesses the height of a piece that was never shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    pub chars_per_row: f32,
    pub row_height: f32,
}

impl Estimate {
    fn height(&self, chars: usize) -> f32 {
        (chars as f32 / self.chars_per_row).ceil().max(1.0) * self.row_height
    }
}

pub struct Index {
    chunks: Vec<Chunk>,
    estimate: Estimate,
}

impl Index {
    pub fn new(text: &Rope, estimate: Estimate) -> Self {
        let mut index = Self {
            chunks: Vec::new(),
            estimate,
        };
        index.chunks = chunked(cut(text.slice(..), true, estimate));
        index
    }

    /// Forgets how the pieces looked, and estimates their heights again.
    pub fn reset(&mut self, estimate: Estimate) {
        self.estimate = estimate;
        for chunk in &mut self.chunks {
            for piece in &mut chunk.pieces {
                piece.laid = None;
                piece.height = if piece.hidden {
                    0.0
                } else {
                    estimate.height(piece.chars)
                };
            }
            chunk.height = chunk.pieces.iter().map(|p| f64::from(p.height)).sum();
        }
    }

    pub fn estimate(&self) -> Estimate {
        self.estimate
    }

    pub fn height(&self) -> f64 {
        self.chunks.iter().map(|c| c.height).sum()
    }

    pub fn lines(&self) -> usize {
        self.chunks.iter().map(|c| c.lines).sum::<usize>() + 1
    }

    pub fn piece(&self, at: At) -> &Piece {
        &self.chunks[at.chunk].pieces[at.piece]
    }

    pub fn is_hidden(&self, at: At) -> bool {
        self.piece(at).hidden
    }

    /// Hides the pieces that start in these ranges, and no others. The ranges are in ascending
    /// order and hold whole lines.
    pub fn hide(&mut self, ranges: &[Range<usize>]) {
        let mut ranges = ranges.iter().peekable();
        let (mut start, estimate) = (0, self.estimate);
        for chunk in &mut self.chunks {
            for piece in &mut chunk.pieces {
                while ranges.next_if(|range| range.end <= start).is_some() {}
                let hidden = ranges.peek().is_some_and(|range| range.contains(&start));
                if piece.hidden != hidden {
                    piece.hidden = hidden;
                    piece.laid = None;
                    piece.height = if hidden { 0.0 } else { estimate.height(piece.chars) };
                }
                start += piece.chars;
            }
            chunk.height = chunk.pieces.iter().map(|p| f64::from(p.height)).sum();
            chunk.hidden = chunk.pieces.iter().all(|p| p.hidden);
        }
    }

    /// The piece at `at`, or the nearest one before it that is not hidden.
    pub fn shown_from(&self, at: At) -> At {
        if self.is_hidden(at) {
            self.prev_shown(at).unwrap_or(at)
        } else {
            at
        }
    }

    /// The next piece that is not hidden.
    pub fn next_shown(&self, at: At) -> Option<At> {
        let mut next = self.next(at)?;
        while self.is_hidden(next) {
            let chunk = &self.chunks[next.chunk];
            if chunk.hidden && next.piece == 0 {
                next.piece = chunk.pieces.len() - 1;
                next.start += chunk.chars - chunk.pieces[next.piece].chars;
                next.line += chunk.lines - usize::from(chunk.pieces[next.piece].ends_line);
            }
            next = self.next(next)?;
        }
        Some(next)
    }

    /// The piece before this one that is not hidden.
    pub fn prev_shown(&self, at: At) -> Option<At> {
        let mut before = self.prev(at)?;
        while self.is_hidden(before) {
            let chunk = &self.chunks[before.chunk];
            let last = chunk.pieces.len() - 1;
            if chunk.hidden && before.piece == last {
                before.start -= chunk.chars - chunk.pieces[last].chars;
                before.line -= chunk.lines - usize::from(chunk.pieces[last].ends_line);
                before.piece = 0;
            }
            before = self.prev(before)?;
        }
        Some(before)
    }

    /// Keeps how the piece looks, and its true height.
    pub fn set_laid(&mut self, at: At, laid: Arc<Laid>) {
        let chunk = &mut self.chunks[at.chunk];
        let piece = &mut chunk.pieces[at.piece];
        if piece.hidden {
            return;
        }
        chunk.height += f64::from(laid.height) - f64::from(piece.height);
        piece.height = laid.height;
        piece.laid = Some(laid);
    }

    /// Forgets how the pieces look that touch the characters `start..end`.
    pub fn forget(&mut self, start: usize, end: usize) {
        let mut at = Some(self.at_char(start));
        while let Some(here) = at.filter(|a| a.start <= end) {
            self.chunks[here.chunk].pieces[here.piece].laid = None;
            at = self.next(here);
        }
    }

    /// Frees the pieces that `keep` does not want.
    pub fn free(&mut self, keep: impl Fn(usize) -> bool) {
        let mut start = 0;
        for chunk in &mut self.chunks {
            for piece in &mut chunk.pieces {
                if piece.laid.is_some() && !keep(start) {
                    piece.laid = None;
                }
                start += piece.chars;
            }
        }
    }

    /// The piece with the character `char`; the last piece for the end of the text.
    pub fn at_char(&self, char: usize) -> At {
        let (mut start, mut line) = (0, 0);
        let last = self.chunks.len() - 1;
        for (chunk, c) in self.chunks.iter().enumerate() {
            if chunk < last && start + c.chars <= char {
                start += c.chars;
                line += c.lines;
                continue;
            }
            for (piece, p) in c.pieces.iter().enumerate() {
                if start + p.chars > char || (chunk == last && piece + 1 == c.pieces.len()) {
                    return At {
                        chunk,
                        piece,
                        start,
                        line,
                    };
                }
                start += p.chars;
                line += usize::from(p.ends_line);
            }
        }
        unreachable!("the last piece is always found")
    }

    /// The piece at height `y` from the top, and how far into the piece that is.
    pub fn at_y(&self, y: f64) -> (At, f32) {
        let (mut top, mut start, mut line) = (0.0, 0, 0);
        let last = self.chunks.len() - 1;
        for (chunk, c) in self.chunks.iter().enumerate() {
            if chunk < last && top + c.height <= y {
                top += c.height;
                start += c.chars;
                line += c.lines;
                continue;
            }
            for (piece, p) in c.pieces.iter().enumerate() {
                let height = f64::from(p.height);
                if top + height > y || (chunk == last && piece + 1 == c.pieces.len()) {
                    let at = At {
                        chunk,
                        piece,
                        start,
                        line,
                    };
                    return (at, (y - top).clamp(0.0, height) as f32);
                }
                top += height;
                start += p.chars;
                line += usize::from(p.ends_line);
            }
        }
        (self.first(), 0.0)
    }

    /// How far the piece is from the top of the text.
    pub fn top(&self, at: At) -> f64 {
        let before: f64 = self.chunks[..at.chunk].iter().map(|c| c.height).sum();
        let pieces = &self.chunks[at.chunk].pieces[..at.piece];
        before + pieces.iter().map(|p| f64::from(p.height)).sum::<f64>()
    }

    pub fn first(&self) -> At {
        At {
            chunk: 0,
            piece: 0,
            start: 0,
            line: 0,
        }
    }

    pub fn next(&self, at: At) -> Option<At> {
        let piece = self.piece(at);
        let (chunk, next) = if at.piece + 1 < self.chunks[at.chunk].pieces.len() {
            (at.chunk, at.piece + 1)
        } else if at.chunk + 1 < self.chunks.len() {
            (at.chunk + 1, 0)
        } else {
            return None;
        };
        Some(At {
            chunk,
            piece: next,
            start: at.start + piece.chars,
            line: at.line + usize::from(piece.ends_line),
        })
    }

    pub fn prev(&self, at: At) -> Option<At> {
        let (chunk, piece) = if at.piece > 0 {
            (at.chunk, at.piece - 1)
        } else {
            let chunk = at.chunk.checked_sub(1)?;
            (chunk, self.chunks[chunk].pieces.len() - 1)
        };
        let before = &self.chunks[chunk].pieces[piece];
        Some(At {
            chunk,
            piece,
            start: at.start - before.chars,
            line: at.line - usize::from(before.ends_line),
        })
    }

    /// True when the piece is the first of its line.
    pub fn starts_line(&self, at: At) -> bool {
        self.prev(at).is_none_or(|before| self.piece(before).ends_line)
    }

    /// Follows one change of the text. `text` is the text after it.
    pub fn follow(&mut self, change: Change, text: &Rope) {
        let mut first = self.at_char(change.start);
        let before = self.prev(first).filter(|&before| !self.piece(before).ends_line);
        // Where a long line is cut, a piece could end up empty, or with only a line end.
        if let Some(before) = before.filter(|_| change.start - first.start < 2) {
            first = before;
        } else if self.grow_in_place(first, change, text) {
            return;
        }
        let mut last = self.at_char(change.start + change.removed);
        let is_short = |end: usize| end - first.start + change.inserted - change.removed < SHORT;
        if !self.piece(last).ends_line && is_short(last.start + self.piece(last).chars) {
            last = self.next(last).unwrap_or(last);
        }
        let end = last.start + self.piece(last).chars - change.removed + change.inserted;
        let at_end = self.next(last).is_none();
        let new = cut(text.slice(first.start..end), at_end, self.estimate);
        let skipped: usize = self.chunks[first.chunk..last.chunk]
            .iter()
            .map(|c| c.pieces.len())
            .sum();
        let mut pieces: Vec<Piece> = Vec::new();
        for chunk in &mut self.chunks[first.chunk..=last.chunk] {
            pieces.append(&mut chunk.pieces);
        }
        pieces.splice(first.piece..=skipped + last.piece, new);
        self.chunks.splice(first.chunk..=last.chunk, chunked(pieces));
    }

    /// Typing inside one line only changes the length of its piece.
    fn grow_in_place(&mut self, at: At, change: Change, text: &Rope) -> bool {
        let piece = &self.chunks[at.chunk].pieces[at.piece];
        let line_end = usize::from(piece.ends_line);
        let inside = change.start + change.removed <= at.start + piece.chars - line_end;
        let chars = piece.chars + change.inserted;
        let shortest = if piece.ends_line || self.next(at).is_none() {
            0
        } else {
            SHORT
        };
        if !inside || !(shortest..=2 * PIECE_MAX).contains(&(chars - change.removed)) {
            return false;
        }
        let inserted = text.slice(change.start..change.start + change.inserted);
        if inserted.chars().any(|c| c == '\n') {
            return false;
        }
        let chunk = &mut self.chunks[at.chunk];
        chunk.chars = chunk.chars + change.inserted - change.removed;
        let piece = &mut chunk.pieces[at.piece];
        piece.chars = chars - change.removed;
        piece.laid = None;
        true
    }
}

fn chunked(pieces: Vec<Piece>) -> Vec<Chunk> {
    let mut chunks = Vec::with_capacity(pieces.len() / CHUNK + 1);
    let mut pieces = pieces.into_iter().peekable();
    while pieces.peek().is_some() {
        chunks.push(Chunk::new(pieces.by_ref().take(CHUNK).collect()));
    }
    chunks
}

/// Cuts text into pieces. With `at_end`, the text runs to the end of the document, so a line
/// end is followed by one more, empty line.
fn cut(text: RopeSlice<'_>, at_end: bool, estimate: Estimate) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    let piece = |chars: usize, ends_line: bool| Piece {
        chars,
        ends_line,
        height: estimate.height(chars),
        hidden: false,
        laid: None,
    };
    let mut chars = 0;
    let mut text = text.chunks().flat_map(str::chars);
    while let Some(c) = text.next() {
        chars += 1;
        let good_place = chars >= PIECE_MAX || (chars >= PIECE && matches!(c, ' ' | '\t' | '>' | ',' | ';'));
        // A line end stays with the text before it.
        let ends_here = || {
            let mut rest = text.clone();
            matches!(
                (rest.next(), rest.next()),
                (None | Some('\n'), _) | (Some('\r'), Some('\n'))
            )
        };
        if c == '\n' || (good_place && !ends_here()) {
            pieces.push(piece(chars, c == '\n'));
            chars = 0;
        }
    }
    if chars > 0 || (at_end && pieces.last().is_none_or(|p| p.ends_line)) {
        pieces.push(piece(chars, false));
    }
    pieces
}
