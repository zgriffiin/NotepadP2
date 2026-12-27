//! The widths of the columns of a table, which all its rows share.

use super::blocks::Kind;
use super::escape::Place;
use super::lines::{Lines, text_of};
use super::para::Para;
use super::signs;
use super::style::{self, Base, Places};
use crate::doc::Document;
use crate::present::Look;
use eframe::egui::Align;
use std::rc::Rc;

/// How many rows are measured. A row after them that needs more room wraps.
const MEASURED: usize = 200;
/// The same for characters, so that typing stays quick in a table with very long cells.
const MOST_CHARS: usize = 200_000;

pub struct Column {
    pub left: f32,
    pub width: f32,
    pub align: Align,
}

#[derive(Default)]
pub struct Table {
    pub columns: Vec<Column>,
    pub width: f32,
}

/// What a table was measured for.
#[derive(Clone, Copy, PartialEq)]
struct Key {
    line: usize,
    version: u64,
    width: f32,
    size: f32,
    must_fit: bool,
}

/// How many tables are known at a time. A print job shows all tables of a text.
const KNOWN: usize = 100;

/// The tables that were shown last.
#[derive(Default)]
pub struct Tables {
    known: Vec<(Key, Rc<Table>)>,
}

impl Tables {
    /// The table that `line` is a row of. When it `must_fit`, long words wrap too, so that it is
    /// never wider than `width`.
    pub fn at(
        &mut self,
        lines: &Lines,
        doc: &Document,
        line: usize,
        look: &Look,
        width: f32,
        must_fit: bool,
    ) -> Rc<Table> {
        let block = lines.block(line);
        let key = Key {
            line: block.start,
            version: doc.version(),
            width,
            size: look.size,
            must_fit,
        };
        if let Some((_, table)) = self.known.iter().find(|(k, _)| *k == key) {
            return table.clone();
        }
        self.known.retain(|(k, _)| k.version == key.version);
        if self.known.len() >= KNOWN {
            self.known.remove(0);
        }
        let table = Rc::new(measure(lines, doc, block, look, width, must_fit));
        self.known.push((key, table.clone()));
        table
    }
}

fn measure(
    lines: &Lines,
    doc: &Document,
    block: std::ops::Range<usize>,
    look: &Look,
    room: f32,
    must_fit: bool,
) -> Table {
    let text = doc.text();
    let rule = text_of(text, block.start + 1);
    let aligns = signs::alignments(&rule, lines.line(text, block.start + 1).text).unwrap_or_default();
    let mut widths = vec![0.0_f32; aligns.len()];
    // The longest word of each column, so that numbers and words stay whole.
    let mut least = widths.clone();
    let mut count = 0;
    let caret = doc.selection().head;
    let is_row = |line: &usize| matches!(lines.kind(*line), Kind::TableHead | Kind::TableRow);
    for line in block.take(MEASURED).filter(is_row) {
        let mut base = Base::text(look);
        base.bold = lines.kind(line) == Kind::TableHead;
        let chars = text_of(text, line);
        let cells = signs::cells(&chars, lines.line(text, line).text);
        for (cell, (width, least)) in cells.into_iter().zip(widths.iter_mut().zip(&mut least)) {
            let cell = signs::reach(&chars, cell, caret.saturating_sub(text.line_to_char(line)));
            let para = Para::new(lines, &chars, cell, 0, Place::Cell);
            let places = Places { start: 0, caret };
            let shown = style::text(&para, 0..para.text.len(), base, look, f32::INFINITY, places);
            let (all, word) = style::widths_of(&shown, look);
            (*width, *least) = (width.max(all), least.max(word));
        }
        count += chars.len();
        if count > MOST_CHARS {
            break;
        }
    }
    let mut gap = style::body(look.size) * 1.5;
    if must_fit {
        gap = gap.min(room / (3.0 * widths.len() as f32));
    }
    let spare = room - gap * (widths.len() as f32 - 1.0);
    // An empty column stays wide enough to click in.
    widths.iter_mut().for_each(|width| *width = width.max(gap * 1.5));
    if widths.iter().sum::<f32>() > spare {
        // Very long words, such as addresses, are cut.
        let most = style::body(look.size) * 10.0;
        least.iter_mut().for_each(|width| *width = width.min(most));
        fit(&mut widths, &least, spare);
        if must_fit && widths.iter().sum::<f32>() > spare {
            least.fill(0.0);
            fit(&mut widths, &least, spare);
        }
    }
    let mut left = 0.0;
    let columns = widths.into_iter().zip(aligns).map(|(width, align)| {
        let column = Column { left, width, align };
        left += width + gap;
        column
    });
    let columns: Vec<Column> = columns.collect();
    Table {
        width: columns.last().map_or(0.0, |c| c.left + c.width),
        columns,
    }
}

/// Makes the widths fit in `room` as far as that goes: narrow columns keep theirs, and the wide
/// ones share the rest, but none gets less than its `least`.
fn fit(widths: &mut [f32], least: &[f32], room: f32) {
    let mut open: Vec<usize> = (0..widths.len()).collect();
    let mut rest = room;
    while !open.is_empty() {
        let share = (rest / open.len() as f32).max(0.0);
        let too_wide = open.iter().position(|&i| least[i] > share);
        let Some(place) = too_wide.or_else(|| open.iter().position(|&i| widths[i] <= share)) else {
            open.iter().for_each(|&i| widths[i] = share);
            return;
        };
        let index = open.remove(place);
        widths[index] = widths[index].min(least[index].max(share));
        rest -= widths[index];
    }
}
