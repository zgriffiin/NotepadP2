//! Markdown as a finished document that can be edited. The document holds the Markdown text
//! all the time; this shows it without its signs, and keeps the signs right while it is edited.

mod across;
mod blocks;
mod cells;
mod code;
mod compose;
mod edit;
mod format;
mod inline;
mod items;
mod keys;
mod lines;
mod link;
mod para;
mod restyle;
mod rich;
mod show;
mod signs;
mod style;
mod table;
mod typing;

use super::{Format, Link, Look, Presenter, Shown, Source};
use crate::doc::{Change, Document, Kind};
use eframe::egui::{Context, Key, Modifiers};
use lines::Lines;
use std::ops::Range;

/// A table row with more characters than this shows as it is.
const LONGEST_ROW: usize = 2000;

#[derive(Default)]
pub struct Markdown {
    lines: Lines,
    tables: table::Tables,
    last: Option<(usize, para::Para)>,
    last_code: Option<code::Last>,
    pending: Option<edit::Pending>,
}

impl Markdown {
    /// Brings what is known of the lines up to date with the text.
    fn sync(&mut self, doc: &Document) {
        if self.lines.sync(doc) {
            self.last = None;
        }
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
        self.sync(doc);
        let steps = doc.steps();
        let done = self.press(doc, key, modifiers);
        doc.join_steps(steps);
        done
    }

    fn replace(&mut self, doc: &mut Document, range: Range<usize>, text: &str, kind: Kind) -> bool {
        self.sync(doc);
        let steps = doc.steps();
        let done = self.put(doc, range, text, kind);
        doc.join_steps(steps);
        done
    }

    fn copied(&mut self, doc: &Document, range: Range<usize>) -> Option<String> {
        self.sync(doc);
        self.balanced(doc, range)
    }

    fn format(&mut self, doc: &mut Document, format: Format) {
        self.sync(doc);
        let steps = doc.steps();
        self.change(doc, format);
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
        self.sync(doc);
        self.link_here(doc)
    }
}
