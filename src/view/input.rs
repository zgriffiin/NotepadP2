//! The mouse and the keyboard in the text area.

use super::{Cx, View};
use crate::doc::{Document, Kind, Selection};
use crate::edits;
use crate::present::{Action, Look};
use eframe::egui::{Context, Event, EventFilter, Id, ImeEvent, Key, Modifiers, Pos2, Rect, Response, Ui, pos2};
use std::ops::Range;

const KEPT_KEYS: EventFilter = EventFilter {
    tab: true,
    horizontal_arrows: true,
    vertical_arrows: true,
    escape: false,
};

impl View {
    pub(super) fn pointer(&mut self, ui: &Ui, doc: &mut Document, look: &Look, area: Rect, response: &Response) {
        let Some(pos) = response.interact_pointer_pos().or(response.hover_pos()) else {
            return;
        };
        // While the mouse drags a selection, it can pass over the signs.
        if self.on_sign(pos) && !response.dragged() {
            return;
        }
        let (pressed, shift) = ui.input(|i| (i.pointer.primary_pressed(), i.modifiers.shift));
        let pressed = pressed && response.contains_pointer();
        if response.secondary_clicked() {
            response.request_focus();
            let at = self.hit(Cx { ui, doc, look, area }, pos);
            if !doc.selection().range().contains(&at) {
                doc.select(Selection::caret(at));
            }
            return;
        }
        if !(pressed || response.dragged_by(eframe::egui::PointerButton::Primary) || response.clicked()) {
            return;
        }
        self.goal_x = None;
        if pressed && self.act(ui, doc, area, pos) {
            response.request_focus();
            return;
        }
        let at = self.hit(Cx { ui, doc, look, area }, pos);
        if response.triple_clicked() {
            doc.select(edits::line_around(doc, at));
        } else if response.double_clicked() {
            let word = self.word_around(Cx { ui, doc, look, area }, at);
            doc.select(Selection::new(word.start, word.end));
        } else if pressed {
            response.request_focus();
            let anchor = if shift { doc.selection().anchor } else { at };
            doc.select(Selection::new(anchor, at));
        } else if response.dragged() {
            self.drag(ui, doc, area, pos, at);
        }
    }

    /// Selects up to the pointer, and scrolls while it is above or below the text.
    fn drag(&mut self, ui: &Ui, doc: &mut Document, area: Rect, pos: Pos2, at: usize) {
        doc.select(Selection::new(doc.selection().anchor, at));
        let outside = (pos.y - area.bottom()).max(0.0) + (pos.y - area.top()).min(0.0);
        if outside != 0.0 {
            self.anchor.below += outside * ui.input(|i| i.stable_dt).min(0.1) * 12.0;
            ui.ctx().request_repaint();
        }
    }

    /// The position in the text nearest to a point on screen.
    pub(super) fn hit(&mut self, cx: Cx<'_>, pos: Pos2) -> usize {
        self.place(cx);
        let y = pos.y - cx.area.top();
        let below = self.placed.iter().rev().find(|p| p.y <= y);
        let Some(placed) = below.or(self.placed.first()).cloned() else {
            return 0;
        };
        if placed.laid.skip {
            // The caret goes to the nearest place that it can stand in.
            let down = y > placed.y + placed.laid.height / 2.0;
            let beside = self.beside(cx, placed.at, down);
            let Some(at) = beside.or_else(|| self.beside(cx, placed.at, !down)) else {
                return placed.at.start;
            };
            let laid = self.laid(cx, at);
            let y = if at.start > placed.at.start { 0.0 } else { laid.height };
            return at.start + laid.hit(pos2(pos.x - cx.area.left() + self.left, y));
        }
        let inside = pos2(pos.x - cx.area.left() + self.left, y - placed.y);
        placed.at.start + placed.laid.hit(inside)
    }

    /// Where the caret goes when it is in a piece that it cannot stand in, as at the start of a
    /// file that starts with a sign.
    fn leave_hidden(&mut self, cx: Cx<'_>) -> Option<usize> {
        let selection = cx.doc.selection();
        let at = self.index.at_char(selection.head);
        if !selection.is_empty() || !self.index.piece(at).laid.as_ref().is_some_and(|l| l.skip) {
            return None;
        }
        if let Some(next) = self.beside(cx, at, true) {
            return Some(next.start + self.laid(cx, next).start());
        }
        let before = self.beside(cx, at, false)?;
        Some(before.start + self.laid(cx, before).end())
    }

    /// What is at a point on screen, other than text to place the caret in.
    pub(super) fn action_on(&self, area: Rect, pos: Pos2) -> Option<(usize, &Action)> {
        let y = pos.y - area.top();
        let placed = self.placed.iter().rev().find(|p| p.y <= y)?;
        let inside = pos2(pos.x - area.left() + self.left, y - placed.y);
        Some((placed.at.start, placed.laid.action(inside)?))
    }

    /// Does what a click here does, other than placing the caret. True when there was something.
    fn act(&mut self, ui: &Ui, doc: &mut Document, area: Rect, pos: Pos2) -> bool {
        let action = self.action_on(area, pos).map(|(start, action)| (start, action.clone()));
        match action {
            Some((start, Action::Check(at))) => {
                edits::toggle_check(doc, start + at);
                true
            }
            Some((_, Action::Open(address))) if ui.input(|i| i.modifiers.command) => {
                self.asked = Some(address);
                true
            }
            _ => false,
        }
    }

    pub(super) fn keys(&mut self, ui: &Ui, doc: &mut Document, look: &Look, area: Rect, id: Id) {
        // The text has the keyboard unless something else took it.
        if ui.memory(|m| m.focused().is_none()) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        if !ui.memory(|m| m.has_focus(id)) {
            return;
        }
        ui.memory_mut(|m| m.set_focus_lock_filter(id, KEPT_KEYS));
        self.leave_hidden(Cx { ui, doc, look, area })
            .inspect(|&at| doc.select(Selection::caret(at)));
        for event in ui.input(|i| i.filtered_events(&KEPT_KEYS)) {
            // Each key works on the text as the key before it left it.
            self.follow(doc);
            let before = (doc.version(), doc.selection());
            self.event(ui, doc, look, area, &event);
            if before != (doc.version(), doc.selection()) {
                self.reveal = true;
            }
        }
    }

    fn event(&mut self, ui: &Ui, doc: &mut Document, look: &Look, area: Rect, event: &Event) {
        let is_edit = !matches!(event, Event::Key { .. });
        if is_edit {
            self.goal_x = None;
        }
        match event {
            Event::Text(text) | Event::Ime(ImeEvent::Commit(text)) => {
                let kind = if doc.selection().is_empty() {
                    Kind::Typing
                } else {
                    Kind::Whole
                };
                self.put(doc, doc.selection().range(), text, kind);
            }
            Event::Paste(text) => self.put(doc, doc.selection().range(), text, Kind::Whole),
            Event::Copy => self.copy(ui.ctx(), doc),
            Event::Cut => self.cut(ui.ctx(), doc),
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                let done = !doc.read_only && self.presenter.key(doc, *key, *modifiers)
                    || self.move_caret(ui, doc, look, area, *key, *modifiers)
                    || self.delete_key(ui, doc, look, area, *key, modifiers.command);
                if !done {
                    self.edit_key(doc, *key, *modifiers);
                }
            }
            _ => {}
        }
    }

    /// Puts `text` in place of `range`.
    fn put(&mut self, doc: &mut Document, range: Range<usize>, text: &str, kind: Kind) {
        let text = edits::normalize(text);
        let nothing = doc.read_only || (range.is_empty() && text.is_empty());
        if !nothing && !self.presenter.replace(doc, range.clone(), &text, kind) {
            edits::replace(doc, range, &text, kind);
        }
    }

    /// Copies the selection, or the line when nothing is selected, and deletes it.
    pub fn cut(&mut self, ctx: &Context, doc: &mut Document) {
        self.copy(ctx, doc);
        self.put(doc, edits::selected_or_line(doc), "", Kind::Whole);
        self.reveal = true;
    }

    /// Copies the selection, or the line when nothing is selected.
    pub fn copy(&mut self, ctx: &Context, doc: &Document) {
        let range = edits::selected_or_line(doc);
        let text = self.presenter.copied(doc, range.clone());
        edits::copy(ctx, &text.unwrap_or_else(|| doc.slice(range)));
    }

    /// Moves the caret for a key that does that, and selects on the way when Shift is held.
    fn move_caret(
        &mut self,
        ui: &Ui,
        doc: &mut Document,
        look: &Look,
        area: Rect,
        key: Key,
        modifiers: Modifiers,
    ) -> bool {
        self.follow(doc);
        let selection = doc.selection();
        if !matches!(key, Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown) {
            self.goal_x = None;
        }
        let across = matches!(key, Key::ArrowLeft | Key::ArrowRight);
        let to = if across && !selection.is_empty() && !modifiers.shift && !modifiers.command {
            let range = selection.range();
            Some(if key == Key::ArrowLeft { range.start } else { range.end })
        } else {
            self.target(Cx { ui, doc, look, area }, selection.head, key, modifiers.command)
        };
        let Some(to) = to else { return false };
        let anchor = if modifiers.shift { selection.anchor } else { to };
        doc.select(Selection::new(anchor, to));
        true
    }

    fn target(&mut self, cx: Cx<'_>, from: usize, key: Key, command: bool) -> Option<usize> {
        Some(match key {
            Key::ArrowLeft if command => self.word_beside(cx, from, false),
            Key::ArrowRight if command => self.word_beside(cx, from, true),
            Key::ArrowLeft => self.char_before(cx, from),
            Key::ArrowRight => self.char_after(cx, from),
            Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown if command => return None,
            Key::ArrowUp => self.row_beside(cx, from, false),
            Key::ArrowDown => self.row_beside(cx, from, true),
            Key::PageUp => self.page_beside(cx, from, false),
            Key::PageDown => self.page_beside(cx, from, true),
            Key::Home if command => 0,
            Key::End if command => cx.doc.len(),
            Key::Home => self.row_start(cx, from),
            Key::End => self.row_end(cx, from),
            _ => return None,
        })
    }

    fn edit_key(&mut self, doc: &mut Document, key: Key, modifiers: Modifiers) {
        match key {
            Key::Enter => edits::new_line(doc),
            Key::Tab if modifiers.shift => edits::unindent(doc),
            Key::Tab if !modifiers.command => edits::indent(doc),
            Key::A if modifiers.command => {
                doc.select(Selection::new(0, doc.len()));
                self.goal_x = None;
            }
            _ => {}
        }
    }

    /// Deletes the selection, or else the character or word beside the caret. True for a key
    /// that does that.
    fn delete_key(&mut self, ui: &Ui, doc: &mut Document, look: &Look, area: Rect, key: Key, word: bool) -> bool {
        let selection = doc.selection();
        let head = selection.head;
        // The character beside the caret may be the last or the first of a collapsed section.
        match key {
            Key::Backspace => self.show_position(head.saturating_sub(1)),
            Key::Delete => self.show_position(head + 1),
            _ => return false,
        }
        let cx = Cx { ui, doc, look, area };
        let to = match key {
            Key::Backspace if word => self.word_beside(cx, head, false),
            Key::Backspace => self.char_before(cx, head),
            Key::Delete if word => self.word_beside(cx, head, true),
            _ => self.char_after(cx, head),
        };
        if selection.is_empty() {
            self.put(doc, head.min(to)..head.max(to), "", Kind::Deleting);
        } else {
            self.put(doc, selection.range(), "", Kind::Whole);
        }
        true
    }
}
