//! Draws the text area: marks and the selection, then the text, the line numbers and the caret.

use super::{Cx, Layer, Mark, Marks, Placed, View, sections, unseen};
use crate::present::Fill;
use crate::theme::Palette;
use eframe::egui::{self, Align2, Color32, FontId, Rect, Stroke, Ui, pos2, vec2};
use std::ops::Range;

const BLINK: f64 = 0.53;

impl View {
    /// The width of the line numbers, with room for at least three digits.
    pub(super) fn number_width(&self, ui: &Ui, size: f32) -> f32 {
        let digits = self.index.lines().to_string().len().max(3);
        let digit = ui.fonts_mut(|f| f.glyph_width(&number_font(size), '0'));
        let signs = if self.presenter.sections() { sections::SIGN } else { 0.0 };
        digits as f32 * digit + 14.0 + signs
    }

    pub(super) fn paint(&self, cx: Cx<'_>, frame: Rect, p: &Palette, focused: bool) {
        let painter = cx.ui.painter();
        painter.rect_filled(frame, 0.0, p.surface);
        // Without line numbers, the space before the text has room for long numbers of a list.
        let left = if self.numbered {
            cx.area.left() - 4.0
        } else {
            frame.left()
        };
        let text = cx
            .ui
            .painter()
            .with_clip_rect(Rect::from_x_y_ranges(left..=frame.right(), frame.y_range()).intersect(cx.ui.clip_rect()));
        let selection = cx.doc.selection();
        // The match a search is at has a color of its own, which stays clear without this one.
        let found = &self.marks[Layer::CurrentMatch as usize];
        let is_match = !focused && found.first().is_some_and(|(range, _)| *range == selection.range());
        let selected = if is_match {
            Color32::TRANSPARENT
        } else {
            selection_color(p, focused)
        };
        for placed in &self.placed {
            let origin = pos2(cx.area.left() - self.left, cx.area.top() + placed.y);
            let piece = self.piece_range(placed);
            if let Some(backdrop) = &placed.laid.backdrop {
                let room = Rect::from_min_size(origin, vec2(cx.area.width(), placed.laid.height));
                backdrop(&text, room);
            }
            fills(&text, placed, origin);
            for (range, mark) in self.marks.iter().flat_map(|marks| marks_in(marks, &piece)) {
                if *mark == Mark::Problem {
                    underline(&text, placed, origin, range, p.danger);
                } else {
                    let rects = unseen::mark_rects(placed, range, &piece);
                    if *mark == Mark::CurrentMatch {
                        outline(&text, &rects, origin, p.code.warning);
                    }
                    fill_rects(&text, rects, origin, mark_color(p, *mark));
                }
            }
            fill(&text, placed, origin, &selection.range(), selected);
            self.line_end_selected(&text, placed, origin, &selection.range(), selected);
            placed.laid.paint(&text, origin);
        }
        if self.numbered {
            self.numbers(cx, frame, p);
        }
        if focused {
            self.caret(cx, &text, p);
        }
    }

    fn piece_range(&self, placed: &Placed) -> Range<usize> {
        placed.at.start..placed.at.start + self.index.piece(placed.at).chars
    }

    /// A selected line end shows as a narrow block, so an empty line shows that it is selected.
    fn line_end_selected(
        &self,
        painter: &egui::Painter,
        placed: &Placed,
        origin: egui::Pos2,
        range: &Range<usize>,
        color: Color32,
    ) {
        let piece = self.piece_range(placed);
        let ends_line = self.index.piece(placed.at).ends_line;
        if ends_line && range.start < piece.end && range.end >= piece.end {
            let caret = placed.laid.caret(placed.laid.end()).translate(origin.to_vec2());
            painter.rect_filled(Rect::from_min_size(caret.min, vec2(6.0, caret.height())), 0.0, color);
        }
    }

    fn numbers(&self, cx: Cx<'_>, frame: Rect, p: &Palette) {
        let signs = if self.presenter.sections() { sections::SIGN } else { 0.0 };
        let caret_line = self.index.at_char(cx.doc.selection().head).line;
        for placed in &self.placed {
            if !self.index.starts_line(placed.at) {
                continue;
            }
            let row = placed.laid.caret(0);
            let y = cx.area.top() + placed.y + row.center().y;
            let color = if placed.at.line == caret_line {
                p.text
            } else {
                p.text_weak
            };
            cx.ui.painter().with_clip_rect(frame).text(
                pos2(cx.area.left() - 14.0 - signs, y),
                Align2::RIGHT_CENTER,
                placed.at.line + 1,
                number_font(cx.look.size),
                color,
            );
        }
    }

    fn caret(&self, cx: Cx<'_>, painter: &egui::Painter, p: &Palette) {
        let Some(caret) = self.caret_on_screen(cx.doc, cx.area) else {
            return;
        };
        let since = cx.ui.input(|i| i.time) - self.last_input;
        let on = ((since / BLINK) as u64).is_multiple_of(2);
        if cx.ui.input(|i| i.focused) {
            let next = BLINK - since.rem_euclid(BLINK);
            let next = std::time::Duration::from_secs_f64(next.max(0.01));
            cx.ui.ctx().request_repaint_after(next);
        }
        if on {
            painter.vline(caret.left(), caret.y_range(), Stroke::new(1.5, p.text));
        }
        cx.ui.output_mut(|o| {
            o.ime = Some(egui::output::IMEOutput {
                purpose: egui::IMEPurpose::Normal,
                rect: cx.area,
                cursor_rect: caret,
                should_interrupt_composition: false,
            });
        });
    }
}

/// The marks that touch a piece. They are in ascending order.
fn marks_in<'a>(marks: &'a Marks, piece: &Range<usize>) -> &'a [(Range<usize>, Mark)] {
    let from = marks.partition_point(|(r, _)| r.end <= piece.start);
    let to = marks.partition_point(|(r, _)| r.start < piece.end);
    &marks[from..to.max(from)]
}

fn number_font(size: f32) -> FontId {
    FontId::monospace(size * 0.85)
}

/// Fills the part of `range` that `placed` shows.
fn fill(painter: &egui::Painter, placed: &Placed, origin: egui::Pos2, range: &Range<usize>, color: Color32) {
    fill_rects(painter, rects(placed, range), origin, color);
}

/// Around the match a search is at. A stronger color behind it would make its text hard to read.
fn outline(painter: &egui::Painter, rects: &[Rect], origin: egui::Pos2, color: Color32) {
    for rect in rects {
        let rect = rect.translate(origin.to_vec2());
        painter.rect_stroke(rect, 2.0, Stroke::new(1.5, color), egui::StrokeKind::Outside);
    }
}

fn fill_rects(painter: &egui::Painter, rects: Vec<Rect>, origin: egui::Pos2, color: Color32) {
    for rect in rects {
        let rect = rect.translate(origin.to_vec2());
        // Without wrapping, most of a long line is beside the view.
        if painter.clip_rect().intersects(rect) {
            painter.rect_filled(rect, 2.0, color);
        }
    }
}

/// Underlines the part of `range` that `placed` shows, which leaves its colors readable.
fn underline(painter: &egui::Painter, placed: &Placed, origin: egui::Pos2, range: &Range<usize>, color: Color32) {
    for rect in rects(placed, range) {
        // A hidden character has no width of its own.
        let line = Rect::from_min_size(rect.left_bottom() - vec2(0.0, 2.0), vec2(rect.width().max(6.0), 2.5));
        painter.rect_filled(line.translate(origin.to_vec2()), 1.0, color);
    }
}

pub(super) fn rects(placed: &Placed, range: &Range<usize>) -> Vec<Rect> {
    if range.end <= placed.at.start || range.is_empty() {
        return Vec::new();
    }
    let start = placed.at.start;
    placed
        .laid
        .rects(&(range.start.saturating_sub(start)..range.end - start))
}

fn mark_color(p: &Palette, mark: Mark) -> Color32 {
    match mark {
        Mark::Match | Mark::CurrentMatch => p.mark,
        Mark::Pair => p.accent.gamma_multiply(0.22),
        Mark::Problem => p.danger,
    }
}

/// Behind selected text. Weak text on it keeps a contrast of 4.5 to 1.
fn selection_color(p: &Palette, focused: bool) -> Color32 {
    p.accent.gamma_multiply(if focused { 0.15 } else { 0.1 })
}

pub(super) fn fills(painter: &egui::Painter, placed: &Placed, origin: egui::Pos2) {
    for Fill { range, color, is_line } in &placed.laid.fills {
        for rect in placed.laid.rects(range) {
            let rect = rect.translate(origin.to_vec2());
            if *is_line {
                let y = rect.center().y + rect.height() * 0.33;
                painter.hline(
                    rect.x_range(),
                    painter.round_to_pixel_center(y),
                    Stroke::new(1.0, *color),
                );
            } else {
                // A little wider than the text, and lower than the row.
                painter.rect_filled(rect.expand2(vec2(2.5, -rect.height() * 0.1)), 4.0, *color);
            }
        }
    }
}
