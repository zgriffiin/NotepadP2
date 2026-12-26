//! Sections of the text that collapse to their first line. Any kind of text can have them: the
//! owner of the view says where they are. The hidden lines take no room, and the caret never
//! stays in them: what puts it there, such as a search, expands the section.

use super::{Cx, View};
use crate::doc::{Change, Document, Selection};
use crate::theme::{Palette, icon, icons};
use eframe::egui::{Align2, CornerRadius, CursorIcon, FontId, Pos2, Rect, Sense, WidgetInfo, pos2, vec2};
use std::collections::HashSet;
use std::ops::Range;

/// The width of the signs beside the line numbers.
pub(super) const SIGN: f32 = 16.0;

/// A part of the text that can collapse.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    /// Where it starts, in the line that stays in view.
    pub head: usize,
    /// The whole lines that it hides, from the line after the head.
    pub hidden: Range<usize>,
}

/// All sections, by their heads in ascending order. At most one starts on a line.
#[derive(Default)]
pub(super) struct Sections {
    all: Vec<Section>,
    /// The collapsed ones, also in ascending order. Most often there are few.
    collapsed: Vec<Section>,
}

/// The most moves of sections in one frame, for changes that are followed one by one.
const MOVES: usize = 200_000;

impl Sections {
    /// Moves the sections with several changes, each made to the text after the one before.
    pub fn follow_all(&mut self, changes: &[Change]) {
        let Some(whole) = changes.iter().copied().reduce(joined) else {
            return;
        };
        let steps = |sections: &[Section]| {
            if changes.len() * sections.len() <= MOVES {
                changes.to_vec()
            } else {
                vec![whole]
            }
        };
        // The sections between the changes are back after the next check.
        for change in steps(&self.all) {
            move_all(&mut self.all, change);
        }
        for change in steps(&self.collapsed) {
            self.move_collapsed(change);
        }
    }

    /// Moves the sections with a change of the text. A change inside a collapsed one expands it;
    /// true when that happened.
    pub fn follow(&mut self, change: Change) -> bool {
        move_all(&mut self.all, change);
        self.move_collapsed(change)
    }

    fn move_collapsed(&mut self, change: Change) -> bool {
        let end = change.start + change.removed;
        let before = self.collapsed.len();
        let changes = |hidden: &Range<usize>| change.start < hidden.end && end >= hidden.start;
        self.collapsed.retain(|section| !changes(&section.hidden));
        move_all(&mut self.collapsed, change);
        before != self.collapsed.len()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The hidden lines, without overlaps.
    fn hidden(&self) -> Vec<Range<usize>> {
        let mut hidden: Vec<Range<usize>> = Vec::new();
        for section in &self.collapsed {
            match hidden.last_mut() {
                Some(last) if section.hidden.start < last.end => last.end = last.end.max(section.hidden.end),
                _ => hidden.push(section.hidden.clone()),
            }
        }
        hidden
    }

    fn is_collapsed(&self, section: &Section) -> bool {
        self.collapsed.binary_search_by_key(&section.head, |s| s.head).is_ok()
    }

    /// The section that starts on this line.
    fn on_line(&self, doc: &Document, line: usize, start: usize) -> Option<&Section> {
        let next = self.all.partition_point(|section| section.head < start);
        let section = self.all.get(next)?;
        (doc.text().char_to_line(section.head) == line).then_some(section)
    }

    /// The innermost section around `at` that is collapsed or not. The line of its start and
    /// the line of its end count as inside.
    fn around(&self, doc: &Document, at: usize, collapsed: bool) -> Option<&Section> {
        let text = doc.text();
        let line = text.char_to_line(at);
        let (start, end) = (text.line_to_char(line), text.line_to_char(line + 1));
        let after = self.all.partition_point(|section| section.head < end);
        let is_around = |s: &&Section| s.hidden.end >= start && self.is_collapsed(s) == collapsed;
        self.all[..after].iter().rev().find(is_around)
    }

    /// The collapsed section whose hidden lines start at `at`.
    fn hidden_from(&self, at: usize) -> Option<&Section> {
        let index = self.collapsed.binary_search_by_key(&at, |s| s.hidden.start).ok()?;
        self.collapsed.get(index)
    }
}

/// Moves sections with a change of the text.
fn move_all(sections: &mut Vec<Section>, change: Change) {
    // Without the line end before or in the last hidden line, a section no longer hides whole lines.
    let end = change.start + change.removed;
    let taken = |at: usize| change.start < at && at <= end;
    sections.retain(|s| !(taken(s.hidden.start) || taken(s.hidden.end)));
    for section in sections {
        // What is typed right before the head stays before it.
        let before = change.removed == 0 && change.start == section.head;
        section.head = change.moved(section.head) + if before { change.inserted } else { 0 };
        section.hidden = change.moved(section.hidden.start)..change.moved(section.hidden.end);
    }
}

/// One change that spans both, of which `next` came after `first`.
fn joined(first: Change, next: Change) -> Change {
    let start = first.start.min(next.start);
    let between = (first.start + first.inserted).max(next.start + next.removed);
    Change {
        start,
        removed: between - first.inserted + first.removed - start,
        inserted: between - next.removed + next.inserted - start,
    }
}

impl View {
    /// Says where the sections are, in ascending order of their heads. What is collapsed stays
    /// so, also when it is not among them: while a comment is typed, everything after it is no
    /// section for a moment.
    pub fn set_sections(&mut self, mut sections: Vec<Section>) {
        let collapsed = std::mem::take(&mut self.sections.collapsed);
        if !collapsed.is_empty() {
            let found = |old: &Section| sections.binary_search_by_key(&old.head, |s| s.head).ok();
            let (mut now, mut gone) = (Vec::new(), Vec::new());
            for old in collapsed {
                match found(&old) {
                    Some(index) => now.push(sections[index].clone()),
                    None => gone.push(old),
                }
            }
            // Two that start on the same line hide lines from the same place.
            let starts: HashSet<usize> = gone.iter().map(|section| section.hidden.start).collect();
            sections.retain(|section| !starts.contains(&section.hidden.start));
            sections.extend_from_slice(&gone);
            sections.sort_by_key(|section| section.head);
            now.append(&mut gone);
            now.sort_by_key(|section| section.head);
            self.sections.collapsed = now;
            self.sections.all = sections;
            self.hide();
        } else {
            self.sections.all = sections;
        }
    }

    pub fn has_sections(&self) -> bool {
        !self.sections.all.is_empty()
    }

    /// Collapses the innermost section around the caret, or expands it.
    pub fn collapse_at_caret(&mut self, doc: &mut Document, collapse: bool) {
        let around = self.sections.around(doc, doc.selection().head, !collapse);
        if let Some(section) = around.cloned() {
            self.toggle(doc, &section);
        }
    }

    /// Collapses all sections, or expands them. One that holds all the others stays open, as
    /// the text would be a single line without it.
    pub fn collapse_all(&mut self, doc: &mut Document, collapse: bool) {
        let all = &self.sections.all;
        let holds_all = match all.as_slice() {
            [first, .., last] => first.hidden.end > last.head,
            _ => false,
        };
        self.sections.collapsed = if collapse {
            all[usize::from(holds_all)..].to_vec()
        } else {
            Vec::new()
        };
        self.after_collapse(doc);
    }

    fn toggle(&mut self, doc: &mut Document, section: &Section) {
        let collapsed = &mut self.sections.collapsed;
        match collapsed.binary_search_by_key(&section.head, |s| s.head) {
            Ok(index) => drop(collapsed.remove(index)),
            Err(index) => collapsed.insert(index, section.clone()),
        }
        self.after_collapse(doc);
    }

    /// Hides what is collapsed. A caret in there moves to the line that stays in view.
    fn after_collapse(&mut self, doc: &mut Document) {
        self.hide();
        let selection = doc.selection();
        let hidden = self.sections.hidden();
        let holds = |at: usize| hidden.iter().find(|range| range.contains(&at));
        if let Some(range) = holds(selection.head).or(holds(selection.anchor)) {
            doc.select(Selection::caret(range.start - 1));
        }
        self.reveal = true;
    }

    /// Takes the hidden lines out of view, and puts back those that no longer are.
    pub(super) fn hide(&mut self) {
        self.index.hide(&self.sections.hidden());
        let top = self.index.at_char(self.anchor.start);
        if self.index.is_hidden(top) {
            self.anchor.start = self.index.shown_from(top).start;
            self.anchor.below = 0.0;
        }
        self.shown_selection = None;
    }

    /// Expands the sections that hide the caret or the other end of the selection.
    pub(super) fn show_selection(&mut self, doc: &Document) {
        let selection = doc.selection();
        if self.sections.collapsed.is_empty() || self.shown_selection == Some(selection) {
            return;
        }
        self.show_position(selection.head);
        self.show_position(selection.anchor);
        self.shown_selection = Some(selection);
    }

    pub(super) fn show_position(&mut self, at: usize) {
        let before = self.sections.collapsed.len();
        self.sections.collapsed.retain(|section| !section.hidden.contains(&at));
        if before != self.sections.collapsed.len() {
            self.hide();
        }
    }

    /// Draws the signs beside the lines where a section starts, and the number of hidden lines
    /// after a collapsed one. A click on either collapses or expands.
    pub(super) fn section_signs(&mut self, cx: Cx<'_>, frame: Rect, p: &Palette) -> Option<Section> {
        let mut signs = Vec::new();
        let mut clicked = None;
        for placed in &self.placed {
            let origin = pos2(cx.area.left() - self.left, cx.area.top() + placed.y);
            if self.index.starts_line(placed.at)
                && let Some(section) = self.sections.on_line(cx.doc, placed.at.line, placed.at.start)
            {
                let row = placed.laid.caret(0).translate(vec2(0.0, origin.y));
                let sign = Rect::from_min_max(pos2(frame.left(), row.top()), pos2(cx.area.left() - 2.0, row.bottom()));
                signs.push(sign);
                if self.sign(cx, sign, placed.at.line, section, p) {
                    clicked = Some(section.clone());
                }
            }
            let end = placed.at.start + self.index.piece(placed.at).chars;
            if let Some(section) = self.sections.hidden_from(end) {
                let after = placed.laid.caret(placed.laid.end()).translate(origin.to_vec2());
                if let Some((rect, was_clicked)) = hidden_lines(cx, after.right_top(), section, p) {
                    signs.push(rect);
                    if was_clicked {
                        clicked = Some(section.clone());
                    }
                }
            }
        }
        self.signs = signs;
        clicked
    }

    /// The sign beside a line number. True when it was clicked.
    fn sign(&self, cx: Cx<'_>, rect: Rect, line: usize, section: &Section, p: &Palette) -> bool {
        let collapsed = self.sections.is_collapsed(section);
        let id = cx.ui.make_persistent_id(("section", line));
        let response = cx.ui.interact(rect, id, Sense::click());
        response.widget_info(|| {
            let what = if collapsed { "Expand" } else { "Collapse" };
            WidgetInfo::labeled(eframe::egui::Role::Button, true, format!("{what} line {}", line + 1))
        });
        let center = pos2(cx.area.left() - SIGN / 2.0 - 2.0, rect.center().y);
        let sign = if collapsed { icon::COLLAPSED } else { icon::EXPANDED };
        let color = if response.hovered() || response.has_focus() || collapsed {
            p.text
        } else {
            p.text_weak
        };
        let painter = cx.ui.painter();
        painter.text(center, Align2::CENTER_CENTER, sign, icons(cx.look.size * 0.65), color);
        response.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    /// Opens or closes the section that was clicked.
    pub(super) fn section_clicked(&mut self, doc: &mut Document, section: Option<Section>) {
        if let Some(section) = section {
            self.toggle(doc, &section);
            self.reveal = false;
        }
    }

    /// True over a sign, where a click does not place the caret.
    pub(super) fn on_sign(&self, pos: Pos2) -> bool {
        self.signs.iter().any(|rect| rect.contains(pos))
    }
}

/// How many lines are hidden, right after the text. Returns where, and whether it was clicked;
/// `None` when the row has no room for it.
fn hidden_lines(cx: Cx<'_>, after: Pos2, section: &Section, p: &Palette) -> Option<(Rect, bool)> {
    let text = cx.doc.text();
    let lines = text.char_to_line(section.hidden.end) - text.char_to_line(section.hidden.start);
    let label = if lines == 1 {
        "1 line collapsed".to_owned()
    } else {
        format!("{lines} lines collapsed")
    };
    let font = FontId::proportional(cx.look.size * 0.85);
    let galley = cx.ui.painter().layout_no_wrap(label.clone(), font, p.text);
    let size = vec2(galley.size().x + 12.0, cx.look.row_height() - 2.0);
    let rect = Rect::from_min_size(after + vec2(8.0, 1.0), size);
    if rect.right() > cx.area.right() {
        return None;
    }
    let response = cx
        .ui
        .interact(rect, cx.ui.make_persistent_id(("hidden", section.head)), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(eframe::egui::Role::Button, true, &label));
    let fill = if response.hovered() || response.has_focus() {
        p.border
    } else {
        p.surface_hover
    };
    let painter = cx.ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    painter.galley(rect.center() - galley.size() / 2.0, galley, p.text);
    Some((rect, response.on_hover_cursor(CursorIcon::PointingHand).clicked()))
}
