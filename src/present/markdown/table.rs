//! The widths of the columns of a table, which all its rows share.

use super::blocks::Kind;
use super::lines::{Lines, text_of};
use super::para::Para;
use super::signs;
use super::style::{self, Base};
use crate::doc::Document;
use crate::present::Look;
use eframe::egui::Align;
use std::rc::Rc;

/// How many rows are measured. A row after them that needs more room wraps.
const MEASURED: usize = 200;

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
}

/// The tables that were shown last.
#[derive(Default)]
pub struct Tables {
    known: Vec<(Key, Rc<Table>)>,
}

impl Tables {
    /// The table that `line` is a row of.
    pub fn at(&mut self, lines: &Lines, doc: &Document, line: usize, look: &Look, width: f32) -> Rc<Table> {
        let block = lines.block(line);
        let key = Key {
            line: block.start,
            version: doc.version(),
            width,
            size: look.size,
        };
        if let Some((_, table)) = self.known.iter().find(|(k, _)| *k == key) {
            return table.clone();
        }
        self.known.retain(|(k, _)| k.version == key.version);
        let table = Rc::new(measure(lines, doc, block, look, width));
        self.known.push((key, table.clone()));
        table
    }
}

fn measure(lines: &Lines, doc: &Document, block: std::ops::Range<usize>, look: &Look, room: f32) -> Table {
    let text = doc.text();
    let rule = text_of(text, block.start + 1);
    let aligns = signs::alignments(&rule, lines.line(text, block.start + 1).text).unwrap_or_default();
    let mut widths = vec![0.0_f32; aligns.len()];
    for line in block.take(MEASURED).filter(|&l| lines.kind(l) != Kind::TableRule) {
        let mut base = Base::text(look);
        base.bold = lines.kind(line) == Kind::TableHead;
        let chars = text_of(text, line);
        let cells = signs::cells(&chars, lines.line(text, line).text);
        for (cell, width) in cells.into_iter().zip(&mut widths) {
            let para = Para::new(lines, &chars, cell, 0);
            let shown = style::text(&para, 0..para.text.len(), base, look, f32::INFINITY, 0);
            *width = width.max(style::width_of(&shown, look));
        }
    }
    let gap = style::body(look.size) * 1.5;
    let count = widths.len() as f32;
    let spare = room - gap * (count - 1.0);
    fit(&mut widths, spare.max(count * gap), gap * 1.5);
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

/// Makes the widths fit in `room`: narrow columns keep theirs, and the wide ones share the
/// rest. An empty column stays wide enough to click in.
fn fit(widths: &mut [f32], room: f32, least: f32) {
    for width in widths.iter_mut() {
        *width = width.max(least);
    }
    if widths.iter().sum::<f32>() <= room {
        return;
    }
    let mut order: Vec<usize> = (0..widths.len()).collect();
    order.sort_by(|a, b| widths[*a].total_cmp(&widths[*b]));
    let mut rest = room;
    for (done, index) in order.iter().enumerate() {
        let share = rest / (widths.len() - done) as f32;
        widths[*index] = widths[*index].min(share);
        rest -= widths[*index];
    }
}
