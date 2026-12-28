//! Moving between the cells of a table, and adding rows.

use super::Markdown;
use super::blocks::{Kind, Leaf};
use super::edit::{Here, make};
use super::signs;
use super::typing::is_block;
use crate::doc::{self, Document, Edit, Selection};
use std::ops::Range;

impl Here {
    /// The start and the end of the text of each cell, in the document.
    fn cells(&self) -> Vec<Range<usize>> {
        let cells = signs::cells(&self.chars, self.read.text.clone());
        let place = |c: Range<usize>| self.start + c.start..self.start + c.end;
        cells.into_iter().map(place).collect()
    }

    /// A row without text for the table that this one is in.
    pub fn empty_row(&self) -> String {
        let columns = match self.read.after.leaf {
            Leaf::Table(columns) => usize::from(columns),
            _ => self.cells().len(),
        };
        format!("|{}", "  |".repeat(columns))
    }

    /// True when only spaces are between the start of this row and `pos`.
    pub fn is_row_start(&self, pos: usize) -> bool {
        let before = self.chars.get(self.read.text.start..pos.saturating_sub(self.start));
        before.is_none_or(|before| before.iter().all(|c| c.is_whitespace()))
    }

    /// What takes the place of the text of a cell, so that the row keeps all of its cells: the first
    /// and the last one can be without a sign beside them. Also returns where the caret goes in it.
    pub fn empty_cell(&self, cell: Range<usize>) -> Option<(&'static str, usize)> {
        let after = self.chars.get(cell.end - self.start..).unwrap_or_default();
        let is_last = after.iter().all(|c| c.is_whitespace());
        match (self.is_row_start(cell.start), is_last) {
            (true, true) => Some(("|  |", 2)),
            (true, false) => Some(("| ", 2)),
            (false, true) => Some((" |", 0)),
            (false, false) => None,
        }
    }

    /// Text for `range` of this row. A list, a quote or code at its start would end the table.
    pub fn kept_as_row(&self, doc: &Document, range: &Range<usize>, mut text: String) -> String {
        if !self.is_row_start(range.start) {
            return text;
        }
        let new = text.clone() + &doc.slice(range.end..self.end());
        let before = range.start.saturating_sub(self.start + self.read.text.start);
        let is_code = before + new.chars().take_while(|c| c.is_whitespace()).count() > 3;
        if is_block(&new) || (is_code && !new.trim().is_empty()) {
            text.insert(0, '|');
        }
        text
    }

    fn column(&self, at: usize) -> usize {
        let cell = signs::cell_at(&self.chars, self.read.text.clone(), at - self.start);
        cell.map_or(0, |(column, _)| column)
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
        let head = self.here(doc, block.start);
        let last = self.here(doc, block.end - 1);
        let start = format!("\n{}", last.prefix());
        let caret = last.end() + start.chars().count() + column.min(head.cells().len() - 1) * 3 + 2;
        let row = start + &head.empty_row();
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
        if is_empty && here.read.kind != Kind::TableHead {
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

    /// True for the caret after all of a cell, with another one beside it. The view can take that place
    /// for the start of the next cell, and Delete deletes nothing.
    pub fn is_past_cell(&self, doc: &Document) -> bool {
        let at = doc.selection().head;
        let here = self.here_at(doc, at);
        let is_row = matches!(here.read.kind, Kind::TableHead | Kind::TableRow);
        let (column, cells) = (here.column(at), here.cells());
        is_row && column + 1 < cells.len() && cells[column].end <= at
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
