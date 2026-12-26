//! Shows text with the colors of its language.
//!
//! What the text before a piece leaves open, such as a comment, is remembered at marks: places
//! in the text about a thousand characters apart. A piece is read from the mark before it. The
//! marks of a large text are made on a thread; until they are there, a piece is read as if
//! nothing before it was open.

use super::{Look, Part, Presenter, Shown, Source, SourceMap};
use crate::doc::{Change, Document};
use crate::syntax::{Language, State, Token};
use crate::theme::Palette;
use eframe::egui::text::LayoutJob;
use eframe::egui::{Color32, Context};
use std::ops::Range;
use std::sync::mpsc::{Receiver, channel};

/// How far apart the marks are, in bytes: at the next line start after `NEAR`, or anywhere after `FAR`.
const NEAR: usize = 1024;
const FAR: usize = 4096;
/// The most characters to read again in a frame after a change. More is done on a thread.
const AT_ONCE: usize = 16_000;
/// How many characters after a piece can decide its colors, as the colon after a name does.
const AFTER: usize = 64;

type Marks = Vec<(usize, State)>;

pub struct Colored {
    language: Language,
    /// The state at some positions, in ascending order.
    marks: Marks,
    /// The version of the text the marks are right for.
    version: Option<u64>,
    /// The marks a thread is making, with the version of the text they are for.
    coming: Option<Receiver<(u64, Marks)>>,
}

impl Colored {
    pub fn new(language: Language) -> Self {
        Self {
            language,
            marks: Vec::new(),
            version: None,
            coming: None,
        }
    }

    /// The nearest mark at or before the character `at`; `None` when it is too far away to read
    /// from there.
    fn mark_before(&self, at: usize) -> Option<(usize, State)> {
        let after = self.marks.partition_point(|(mark, _)| *mark <= at);
        let mark = after
            .checked_sub(1)
            .map_or((0, State::Open), |before| self.marks[before]);
        (at - mark.0 <= AT_ONCE).then_some(mark)
    }

    /// Reads on after a change until the states are what they were, and corrects the marks up to
    /// there. Returns where that is, or `None` when it is too far.
    fn catch_up(&mut self, doc: &Document, change: Change) -> Option<usize> {
        let (start, mut state) = self.mark_before(change.start)?;
        let changed_end = change.start + change.inserted;
        let text = doc.slice(start..(start + AT_ONCE).min(doc.len()));
        let whole = start + AT_ONCE >= doc.len();
        let mut next = self
            .marks
            .partition_point(|(mark, _)| *mark < changed_end.max(start + 1));
        let (mut byte, mut char, mut last) = (0, start, 0);
        let mut marks = Vec::new();
        while byte < text.len() {
            let (_, end, after) = self.language.step(&text, byte, state);
            char += text[byte..end].chars().count();
            (byte, state) = (end, after);
            while self.marks.get(next).is_some_and(|(mark, _)| *mark < char) {
                next += 1;
            }
            if self.marks.get(next) == Some(&(char, state)) {
                self.correct(start, next, marks);
                return Some(char);
            }
            if is_mark(&text[..byte], last) {
                marks.push((char, state));
                last = byte;
            }
        }
        whole.then(|| {
            self.correct(start, self.marks.len(), marks);
            doc.len()
        })
    }

    /// Puts `marks` in place of those after the character `start` and before the mark `next`.
    fn correct(&mut self, start: usize, next: usize, marks: Marks) {
        let first = self.marks.partition_point(|(mark, _)| *mark <= start);
        self.marks.splice(first..next.max(first), marks);
    }

    /// Puts new marks in place, and returns the characters that may look different now.
    fn take(&mut self, version: u64, marks: Marks, len: usize) -> Range<usize> {
        let first_time = self.marks.is_empty();
        let old = std::mem::replace(&mut self.marks, marks);
        self.version = Some(version);
        if first_time {
            return 0..len;
        }
        let same = old.iter().zip(&self.marks).take_while(|(a, b)| a == b).count();
        let start = same.checked_sub(1).map_or(0, |last| old[last].0);
        let ends = old.iter().rev().zip(self.marks.iter().rev());
        let same_end = ends.take_while(|(a, b)| a == b).count();
        let end = same_end.checked_sub(1).map_or(len, |last| old[old.len() - 1 - last].0);
        start..end.max(start)
    }
}

/// True when a mark goes at the end of `text`, with the one before it at the byte `last`.
fn is_mark(text: &str, last: usize) -> bool {
    let far = text.len() - last;
    far >= FAR || (far >= NEAR && text.ends_with('\n'))
}

/// Reads the whole text and makes the marks.
fn read(language: Language, text: &str) -> Marks {
    let mut marks = Vec::with_capacity(text.len() / NEAR);
    let (mut byte, mut char, mut state) = (0, 0, State::Open);
    let mut last = 0;
    while byte < text.len() {
        let (_, end, after) = language.step(text, byte, state);
        char += text[byte..end].chars().count();
        (byte, state) = (end, after);
        if is_mark(&text[..byte], last) {
            marks.push((char, state));
            last = byte;
        }
    }
    marks
}

impl Presenter for Colored {
    fn show(&mut self, source: &Source<'_>, look: &Look) -> Shown {
        let (from, mut state) = self.mark_before(source.start).unwrap_or((source.start, State::Open));
        let end = source.start + source.text.chars().count();
        let before = source.doc.slice(from..source.start);
        let after = source.doc.slice(end..(end + AFTER).min(source.doc.len()));
        let text = [before.as_str(), source.text, &after].concat();
        let piece = before.len()..before.len() + source.text.len();
        let mut job = LayoutJob::default();
        let mut byte = 0;
        while byte < piece.end {
            let (token, end, after) = self.language.step(&text, byte, state);
            let shown = byte.max(piece.start)..end.min(piece.end);
            if !shown.is_empty() {
                job.append(&text[shown], 0.0, look.code(color(&look.palette, token)));
            }
            (byte, state) = (end, after);
        }
        if piece.is_empty() {
            job.append("", 0.0, look.code(look.palette.text));
        }
        job.wrap.max_width = look.width;
        Shown {
            breaks: breaks(self.language, source.text),
            parts: vec![Part {
                job,
                map: SourceMap::default(),
                left: 0.0,
            }],
            ..Shown::default()
        }
    }

    fn changed(&mut self, doc: &Document, change: Change) -> Option<Range<usize>> {
        let removed = change.start..change.start + change.removed;
        self.marks
            .retain(|(mark, _)| *mark <= removed.start || *mark > removed.end);
        for (mark, _) in &mut self.marks {
            *mark = change.moved(*mark);
        }
        let follows = self.version.is_some_and(|version| version + 1 == doc.version());
        self.version = None;
        if !follows {
            return None;
        }
        let end = self.catch_up(doc, change);
        self.version = end.map(|_| doc.version());
        Some(change.start..end.unwrap_or(change.start + AT_ONCE).min(doc.len()))
    }

    fn poll(&mut self, doc: &Document, ctx: &Context) -> Option<Range<usize>> {
        let came = self.coming.as_ref().and_then(|coming| coming.try_recv().ok());
        let mut different = None;
        if let Some((version, marks)) = came {
            self.coming = None;
            if version == doc.version() && self.version != Some(version) {
                different = Some(self.take(version, marks, doc.len()));
            }
        }
        if self.version == Some(doc.version()) || self.coming.is_some() {
            return different;
        }
        let (language, text, version) = (self.language, doc.text().clone(), doc.version());
        if text.len_chars() <= AT_ONCE {
            return Some(self.take(version, read(language, &text.to_string()), doc.len()));
        }
        let (done, coming) = channel();
        self.coming = Some(coming);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = done.send((version, read(language, &text.to_string())));
            ctx.request_repaint();
        });
        None
    }

    fn sections(&self) -> bool {
        matches!(self.language, Language::Xml | Language::Html | Language::Json)
    }
}

pub(super) fn color(p: &Palette, token: Token) -> Color32 {
    match token {
        Token::Plain => p.text,
        Token::Sign => p.code.sign,
        Token::Debug => p.text_weak,
        Token::Comment | Token::Time => p.code.comment,
        Token::String => p.code.string,
        Token::Value => p.code.value,
        Token::Word => p.code.word,
        Token::Name | Token::Info => p.code.name,
        Token::Error => p.code.error,
        Token::Warning => p.code.warning,
    }
}

/// Where the rows of a long line start best: at a tag or a new item, and after spaces.
fn breaks(language: Language, text: &str) -> Vec<usize> {
    let chars: Vec<char> = text.chars().collect();
    let good: fn(char, char, char) -> bool = match language {
        // An end tag stays with the text before it, but not with another tag.
        Language::Xml | Language::Html => |before, c, next| c == '<' && (next != '/' || before == '>'),
        Language::Json => |before, _, _| before == ',',
        _ => return Vec::new(),
    };
    let starts_row = |at: &usize| {
        let (before, c) = (chars[at - 1], chars[*at]);
        let next = chars.get(at + 1).copied().unwrap_or(' ');
        c != ' ' && (before == ' ' || good(before, c, next))
    };
    (1..chars.len()).filter(starts_row).collect()
}
