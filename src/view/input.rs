//! The mouse and the keyboard in the text area.

use super::{Cx, View, motion};
use crate::doc::{Document, Selection};
use crate::edits;
use crate::present::Look;
use eframe::egui::{Event, EventFilter, Id, ImeEvent, Key, Modifiers, Pos2, Rect, Response, Ui, pos2};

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
        let at = self.hit(Cx { ui, doc, look, area }, pos);
        if response.triple_clicked() {
            doc.select(edits::line_around(doc, at));
        } else if response.double_clicked() {
            let word = motion::word_around(doc, at);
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
    fn hit(&mut self, cx: Cx<'_>, pos: Pos2) -> usize {
        self.place(cx);
        let y = pos.y - cx.area.top();
        let below = self.placed.iter().rev().find(|p| p.y <= y);
        let Some(placed) = below.or(self.placed.first()) else {
            return 0;
        };
        let inside = pos2(pos.x - cx.area.left() + self.left, y - placed.y);
        placed.at.start + placed.laid.hit(inside)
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
            Event::Text(text) | Event::Ime(ImeEvent::Commit(text)) => edits::type_text(doc, text),
            Event::Paste(text) => edits::paste(doc, text),
            Event::Copy => edits::copy(ui.ctx(), doc),
            Event::Cut => edits::cut(ui.ctx(), doc),
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                let done = self.presenter.key(doc, *key, *modifiers)
                    || self.move_caret(ui, doc, look, area, *key, *modifiers)
                    || self.delete_key(ui, doc, look, area, *key, modifiers.command);
                if !done {
                    self.edit_key(doc, *key, *modifiers);
                }
            }
            _ => {}
        }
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
            Key::ArrowLeft if command => self.out_of_hidden(motion::prev_word(cx.doc, from), false),
            Key::ArrowRight if command => self.out_of_hidden(motion::next_word(cx.doc, from), true),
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
        let Selection { head, .. } = doc.selection();
        // The character beside the caret may be the last or the first of a collapsed section.
        match key {
            Key::Backspace => self.show_position(head.saturating_sub(1)),
            Key::Delete => self.show_position(head + 1),
            _ => return false,
        }
        let cx = Cx { ui, doc, look, area };
        let to = match key {
            Key::Backspace if word => motion::prev_word(doc, head),
            Key::Backspace => self.char_before(cx, head),
            Key::Delete if word => motion::next_word(doc, head),
            _ => self.char_after(cx, head),
        };
        edits::delete(doc, head.min(to)..head.max(to));
        true
    }
}
