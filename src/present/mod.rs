//! How the text of a document is shown. The view asks a presenter for each piece of text it
//! puts on screen, so a presenter decides fonts and colors, and may leave characters out, as a
//! formatted view does with its markers. The document itself never changes for that: the source
//! map says which character of the document each shown character stands for.

mod colored;
mod kind;
mod plain;

pub use colored::Colored;
pub use kind::Kind;
pub use plain::Plain;

use crate::doc::{Change, Document};
use crate::theme::Palette;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Align, Color32, Context, FontId, Key, Modifiers, Painter, Rect};
use std::ops::Range;

/// The sizes and colors to show text with.
#[derive(Clone)]
pub struct Look {
    pub palette: Palette,
    pub dark: bool,
    /// The text size in points, with the zoom applied.
    pub size: f32,
    /// The width to wrap at; infinite when lines do not wrap.
    pub width: f32,
}

impl Look {
    pub fn code_font(&self) -> FontId {
        FontId::monospace(self.size)
    }

    /// The height of a row of code: a little more than the font asks for, so rows stand apart.
    pub fn row_height(&self) -> f32 {
        (self.size * 1.35).round()
    }

    /// Code or plain text in this color.
    pub fn code(&self, color: Color32) -> TextFormat {
        TextFormat {
            font_id: self.code_font(),
            color,
            line_height: Some(self.row_height()),
            valign: Align::Center,
            ..TextFormat::default()
        }
    }
}

/// One piece of text to show: a line, or a part of a very long line.
pub struct Source<'a> {
    pub doc: &'a Document,
    /// The text, without its line end.
    pub text: &'a str,
    /// The position of its first character in the document.
    pub start: usize,
    /// The number of its line, from 0.
    pub line: usize,
    pub starts_line: bool,
}

/// How one piece looks.
#[derive(Default)]
pub struct Shown {
    /// The texts, usually one. A table row has one for each cell.
    pub parts: Vec<Part>,
    /// Space above and below the texts.
    pub above: f32,
    pub below: f32,
    /// Draws what is behind the text, such as a bullet or a rule, in the rectangle of the piece.
    pub backdrop: Option<Backdrop>,
    /// Good places to start a row when a text of one part wraps, in shown characters. Without
    /// them, rows end at spaces and signs.
    pub breaks: Vec<usize>,
}

pub type Backdrop = Box<dyn Fn(&Painter, Rect) + Send + Sync>;

pub struct Part {
    pub job: LayoutJob,
    pub map: SourceMap,
    /// How far the text starts from the left edge.
    pub left: f32,
}

/// Which character of the source each shown character stands for. Without runs, every
/// character is shown. Positions are relative to the start of the piece.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SourceMap {
    runs: Vec<Run>,
}

/// `len` characters that are shown as they are in the source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub shown: usize,
    pub source: usize,
    pub len: usize,
}

/// Which side to choose for a shown position with left-out characters at it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Right after the shown character before the position.
    Before,
    /// Right before the shown character after the position.
    After,
}

impl SourceMap {
    /// The runs are in ascending order, both in shown and in source positions.
    pub fn new(runs: Vec<Run>) -> Self {
        Self { runs }
    }

    pub fn to_shown(&self, source: usize) -> usize {
        match self.runs.iter().rev().find(|r| r.source <= source) {
            Some(run) => run.shown + (source - run.source).min(run.len),
            None => self.runs.first().map_or(source, |first| first.shown),
        }
    }

    pub fn to_source(&self, shown: usize, side: Side) -> usize {
        let touches = |r: &&Run| r.shown <= shown && shown <= r.shown + r.len;
        let run = match side {
            Side::Before => self.runs.iter().find(touches),
            Side::After => self.runs.iter().rev().find(touches),
        };
        match run.or(self.runs.last()) {
            Some(run) => run.source + (shown.saturating_sub(run.shown)).min(run.len),
            None => shown,
        }
    }
}

pub trait Presenter {
    fn show(&mut self, source: &Source<'_>, look: &Look) -> Shown;

    /// Called after each change of the text, so a presenter can follow it. Several edits of one
    /// step, such as "Replace all", come as one change that covers them. Returns the
    /// characters, beyond the changed lines, that now look different.
    fn changed(&mut self, _doc: &Document, _change: Change) -> Option<Range<usize>> {
        None
    }

    /// Called at the start of each frame, for a presenter that works out how text looks on a
    /// thread. Returns the characters that now look different.
    fn poll(&mut self, _doc: &Document, _ctx: &Context) -> Option<Range<usize>> {
        None
    }

    /// True to leave room beside the line numbers for the signs that collapse sections.
    fn sections(&self) -> bool {
        false
    }

    /// True to show line numbers.
    fn line_numbers(&self) -> bool {
        true
    }

    /// The width of the text column for reading, centered in the window; `None` uses all of it.
    fn column(&self, _size: f32) -> Option<f32> {
        None
    }

    /// Handles a key in the text in a way of its own, such as continuing a list on Enter.
    /// Returns true when it did.
    fn key(&mut self, _doc: &mut Document, _key: Key, _modifiers: Modifiers) -> bool {
        false
    }
}
