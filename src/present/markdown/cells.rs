//! Moving between the cells of a table, and adding rows.

use super::Markdown;
use super::blocks::Kind;
use super::edit::{Here, make};
use super::signs;
use crate::doc::{self, Document, Edit, Selection};

impl Here {
    /// The start and the end of the text of each cell, in the document.
    fn cells(&self) -> Vec<std::ops::Range<usize>> {
        let cells = signs::cells(&self.chars, self.read.text.clone());
        let place = |c: std::ops::Range<usize>| self.start + c.start..self.start + c.end;
        cells.into_iter().map(place).collect()
    }

    fn column(&self, at: usize) -> usize {
        let cells = self.cells();
        let column = cells.iter().position(|c| at <= c.end);
        column.unwrap_or(cells.len().saturating_sub(1))
    }
}

impl Markdown {
    /// The next row, or the one before, without the line of dashes.
    fn row_beside(&self, doc: &Document, line: usize, back: bool) -> Option<Here> {
        let block = self.lines.block(line);
        let mut line = line;
        loop {
            line = if back { line.checked_sub(1)? } else { line + 1 };
            if !block.contains(&line) {
                return None;
            }
            if self.lines.kind(line) != Kind::TableRule {
                return Some(self.here(doc, line));
            }
        }
    }

    /// Adds an empty row at the end of the table, with the caret in `column`.
    fn add_row(&mut self, doc: &mut Document, line: usize, column: usize) {
        let block = self.lines.block(line);
        let columns = self.here(doc, block.start).cells().len();
        let last = self.here(doc, block.end - 1);
        let start = format!("\n{}|", last.prefix());
        let caret = last.end() + start.chars().count() + column.min(columns - 1) * 3 + 1;
        let row = start + &"  |".repeat(columns);
        make(
            doc,
            vec![Edit::new(last.end()..last.end(), row)],
            caret,
            doc::Kind::Whole,
        );
    }

    /// Enter goes to the row below, and adds one at the end. On an empty last row it leaves the
    /// table.
    pub fn enter_in_table(&mut self, doc: &mut Document, here: &Here, at: usize) {
        let column = here.column(at);
        if let Some(below) = self.row_beside(doc, here.line, false) {
            let cells = below.cells();
            let to = cells.get(column).or(cells.last()).map_or(below.end(), |c| c.end);
            doc.select(Selection::caret(to));
            return;
        }
        let is_empty = here.cells().iter().all(|c| c.is_empty());
        if is_empty && here.read.kind == Kind::TableRow {
            let prefix = here.prefix();
            let text = format!("{}\n{prefix}", prefix.trim_end());
            let caret = here.start + text.chars().count();
            make(
                doc,
                vec![Edit::new(here.start..here.end(), text)],
                caret,
                doc::Kind::Whole,
            );
            return;
        }
        self.add_row(doc, here.line, column);
    }

    /// Tab goes to the next cell, and Shift+Tab to the one before.
    pub fn next_cell(&mut self, doc: &mut Document, here: &Here, at: usize, back: bool) {
        let (column, cells) = (here.column(at), here.cells());
        let to = if back { column.checked_sub(1) } else { Some(column + 1) };
        if let Some(cell) = to.and_then(|to| cells.get(to)) {
            doc.select(Selection::new(cell.start, cell.end));
            return;
        }
        match self.row_beside(doc, here.line, back) {
            Some(row) => {
                let cells = row.cells();
                if let Some(cell) = if back { cells.last() } else { cells.first() } {
                    doc.select(Selection::new(cell.start, cell.end));
                }
            }
            None if !back => self.add_row(doc, here.line, 0),
            None => {}
        }
    }

    /// Backspace at the start of an empty row deletes the row.
    pub fn leave_table(&mut self, doc: &mut Document, here: &Here) -> bool {
        let cells = here.cells();
        let is_first = cells.first().is_some_and(|c| doc.selection().head <= c.start);
        if !is_first || !cells.iter().all(|c| c.is_empty()) {
            return false;
        }
        let Some(above) = self.row_beside(doc, here.line, true) else {
            return false;
        };
        let caret = above.cells().last().map_or(above.end(), |c| c.end);
        let edit = Edit::new(here.start - 1..here.end(), "");
        make(doc, vec![edit], caret, doc::Kind::Whole);
        true
    }
}
