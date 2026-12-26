//! Markdown as a finished document that can be edited. The document holds the Markdown text
//! all the time; this shows it without its signs, and keeps the signs right while it is edited.

mod across;
mod blocks;
mod cells;
mod edit;
mod format;
mod inline;
mod keys;
mod lines;
mod para;
mod rich;
mod show;
mod style;
mod table;

use super::{Format, Link, Look, Presenter, Shown, Source};
use crate::doc::{Change, Document, Kind};
use eframe::egui::{Key, Modifiers};
use lines::Lines;
use std::ops::Range;

/// A table row with more characters than this shows as it is.
const LONGEST_ROW: usize = 2000;

#[derive(Default)]
pub struct Markdown {
    lines: Lines,
    tables: table::Tables,
    last: Option<(usize, para::Para)>,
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
        self.sync(source.doc);
        show::Shower {
            lines: &self.lines,
            tables: &mut self.tables,
            last: &mut self.last,
            source,
            look,
        }
        .show()
    }

    fn changed(&mut self, doc: &Document, _change: Change) -> Option<Range<usize>> {
        self.sync(doc);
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
        self.sync(doc);
        self.press(doc, key, modifiers)
    }

    fn replace(&mut self, doc: &mut Document, range: Range<usize>, text: &str, kind: Kind) -> bool {
        self.sync(doc);
        self.put(doc, range, text, kind)
    }

    fn copied(&mut self, doc: &Document, range: Range<usize>) -> Option<String> {
        self.sync(doc);
        self.balanced(doc, range)
    }

    fn format(&mut self, doc: &mut Document, format: Format) {
        self.sync(doc);
        self.change(doc, format);
    }

    fn link(&mut self, doc: &Document) -> Link {
        self.sync(doc);
        self.link_here(doc)
    }
}
