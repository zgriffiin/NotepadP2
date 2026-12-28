//! Markdown as a finished document that can be edited. The document holds the Markdown text
//! all the time; this shows it without its signs, and keeps the signs right while it is edited.

mod across;
mod ahead;
mod blocks;
mod cells;
mod code;
mod compose;
mod edit;
mod escape;
mod format;
mod inline;
mod items;
mod keys;
mod lines;
mod link;
mod para;
mod restyle;
mod rich;
mod settle;
mod show;
mod signs;
mod style;
mod table;
mod typing;

use super::{Format, Link, Look, Presenter, Shown, Source};
use crate::doc::{Change, Document, Kind, TYPING_PAUSE};
use eframe::egui::{Context, Key, Modifiers};
use lines::Lines;
pub use lines::lines_read;
use std::ops::Range;
use std::time::Instant;

/// A table row with more characters than this shows as it is.
const LONGEST_ROW: usize = 2000;

#[derive(Default)]
pub struct Markdown {
    lines: Lines,
    tables: table::Tables,
    last: Option<(usize, para::Para)>,
    last_code: Option<code::Last>,
    pending: Option<edit::Pending>,
    typed: Option<Typed>,
}

/// Text that was typed last. Letters that change the signs around them are one step with those
/// before them, as other typed letters are.
struct Typed {
    version: u64,
    caret: usize,
    at: Instant,
    ends_word: bool,
}

impl Markdown {
    /// Brings what is known of the lines up to date with the text.
    fn sync(&mut self, doc: &Document) {
        if self.lines.sync(doc) {
            self.last = None;
        }
    }

    /// The same before an edit. False when the lines around the selection are not read yet: they
    /// show as they are, so they are edited as plain text.
    fn sync_at(&mut self, doc: &Document, range: &Range<usize>) -> bool {
        self.sync(doc);
        let knows = self.lines.knows(doc.text(), range);
        if knows && self.lines.is_cut(doc.text().char_to_line(range.end)) {
            self.lines.read_all(doc.text());
        }
        knows
    }

    /// Makes one undo step of those after the first `before`, and of the word that is typed.
    fn join_typed(&mut self, doc: &mut Document, before: usize, text: &str, was_saved: bool, place: (u64, usize)) {
        let is_space = |c: Option<char>| c.is_some_and(char::is_whitespace);
        let last = self.typed.take().filter(|last| {
            let is_same_word = !last.ends_word || is_space(text.chars().next());
            (last.version, last.caret) == place && is_same_word && last.at.elapsed() < TYPING_PAUSE && !was_saved
        });
        doc.join_steps(before - usize::from(last.is_some() && before > 0));
        self.typed = Some(Typed {
            version: doc.version(),
            caret: doc.selection().head,
            at: Instant::now(),
            ends_word: is_space(text.chars().last()),
        });
    }
}

impl Presenter for Markdown {
    fn show(&mut self, source: &Source<'_>, look: &Look) -> Shown {
        if self.lines.start(source.doc) {
            self.last = None;
        }
        show::Shower {
            lines: &self.lines,
            tables: &mut self.tables,
            last: &mut self.last,
            last_code: &mut self.last_code,
            source,
            look,
        }
        .show()
    }

    fn changed(&mut self, doc: &Document, _change: Change) -> Option<Range<usize>> {
        self.sync(doc);
        self.lines.take_dirty(doc)
    }

    fn read_all(&mut self, doc: &Document) {
        self.sync(doc);
        if !self.lines.knows(doc.text(), &(0..doc.len())) {
            self.lines.read_all(doc.text());
        }
    }

    fn poll(&mut self, doc: &Document, ctx: &Context) -> Option<Range<usize>> {
        if self.lines.poll(doc, ctx) {
            self.last = None;
        }
        // An edit may have needed the rest at once.
        self.lines.take_dirty(doc)
    }

    fn line_numbers(&self) -> bool {
        false
    }

    fn column(&self, size: f32) -> Option<f32> {
        // About 100 characters, so text that was cut into lines of that length keeps them.
        Some((style::body(size) * 48.0).round())
    }

    fn key(&mut self, doc: &mut Document, key: Key, modifiers: Modifiers) -> bool {
        if !matches!(key, Key::Enter | Key::Backspace | Key::Delete | Key::Tab) {
            return false;
        }
        if !self.sync_at(doc, &doc.selection().range()) {
            return false;
        }
        let (steps, ends) = (doc.steps(), self.ends(doc, &doc.selection().range(), Some("")));
        let done = self.press(doc, key, modifiers);
        self.settle(doc, ends);
        doc.join_steps(steps);
        done
    }

    fn replace(&mut self, doc: &mut Document, range: Range<usize>, text: &str, kind: Kind) -> bool {
        self.sync(doc);
        // A letter changes nothing in the lines below, so it does not wait for them.
        let is_letter = range.is_empty() && !text.contains('\n') && self.lines.knows(doc.text(), &range);
        if !is_letter && !self.sync_at(doc, &range) {
            return false;
        }
        let ends = self.ends(doc, &range, Some(text));
        let (steps, was_saved, place) = (doc.steps(), !doc.is_modified(), (doc.version(), range.start));
        let done = self.put(doc, range, text, kind);
        self.settle(doc, ends);
        if kind == Kind::Typing && done {
            self.join_typed(doc, steps, text, was_saved, place);
        } else {
            doc.join_steps(steps);
        }
        done
    }

    fn copied(&mut self, doc: &Document, range: Range<usize>) -> Option<String> {
        if !self.sync_at(doc, &range) {
            return None;
        }
        self.balanced(doc, range)
    }

    fn format(&mut self, doc: &mut Document, format: Format) {
        if !self.sync_at(doc, &doc.selection().range()) {
            // Not a key that is typed, so it can wait for the text to be read.
            self.lines.read_all(doc.text());
        }
        let (steps, ends) = (doc.steps(), self.ends(doc, &doc.selection().range(), None));
        self.change(doc, format);
        self.settle(doc, ends);
        doc.join_steps(steps);
    }

    fn is_on(&self, doc: &Document, format: &Format) -> bool {
        self.is_on(doc, format)
    }

    fn has_check(&self, doc: &Document) -> bool {
        self.is_check_near(doc)
    }

    fn name_here(&self, doc: &Document) -> String {
        if self.lines.is_current(doc) {
            self.name_here(doc)
        } else {
            String::new()
        }
    }

    fn link(&mut self, doc: &Document) -> Option<Link> {
        if !self.sync_at(doc, &doc.selection().range()) {
            self.lines.read_all(doc.text());
        }
        self.link_here(doc)
    }
}
