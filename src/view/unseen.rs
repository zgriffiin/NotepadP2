//! A match of a search in text that is not shown, such as the address of a link: what is marked
//! in its place, and the text that it is in.

use super::hover::readable;
use super::laid::Laid;
use super::{Cx, Layer, Placed, View, paint};
use crate::theme::Palette;
use eframe::egui::{self, Rect, RichText, pos2, vec2};
use std::ops::Range;

/// Room for the box with the text that is not shown.
const ROOM: f32 = 40.0;

impl View {
    /// Shows the text around the match the search is at, when that is not shown itself. `foot`
    /// can be covered.
    pub(super) fn unseen_match(&self, cx: Cx<'_>, p: &Palette, foot: f32) {
        let Some((range, _)) = self.marks[Layer::CurrentMatch as usize].first() else {
            return;
        };
        let at = self.index.at_char(range.start);
        let Some(placed) = self.placed.iter().find(|placed| placed.at == at) else {
            return;
        };
        let inside = range.start - at.start..range.end - at.start;
        if inside.is_empty() || !placed.laid.rects(&inside).is_empty() {
            return;
        }
        let around = placed.laid.unseen_around(&inside, self.index.piece(at).chars);
        let text = cx.doc.slice(at.start + around.start..at.start + around.end);
        // The signs around the address of a link say nothing.
        let text = text.trim();
        let text = text
            .strip_prefix("](")
            .map_or(text, |t| t.strip_suffix(')').unwrap_or(t));
        let origin = pos2(cx.area.left() - self.left, cx.area.top() + placed.y);
        let Some(rect) = rects(&placed.laid, &inside).last().copied() else {
            return;
        };
        let rect = rect.translate(origin.to_vec2());
        let is_low = rect.bottom() + ROOM > cx.area.bottom() - foot;
        let (corner, align) = if is_low {
            (rect.left_top() - vec2(0.0, 4.0), egui::Align2::LEFT_BOTTOM)
        } else {
            (rect.left_bottom() + vec2(0.0, 4.0), egui::Align2::LEFT_TOP)
        };
        egui::Area::new(egui::Id::unique("unseen match"))
            .order(egui::Order::Foreground)
            .interactable(false)
            .pivot(align)
            .fixed_pos(corner)
            .constrain_to(cx.area)
            .show(cx.ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(cx.area.width().min(520.0));
                    ui.label(RichText::new(readable(text)).color(p.text));
                });
            });
    }
}

/// Where a mark on `range`, relative to the piece, goes. When the range is not shown, that is the
/// text of the link it belongs to, or else a narrow place where it would be.
fn rects(laid: &Laid, range: &Range<usize>) -> Vec<Rect> {
    let shown = laid.rects(range);
    if !shown.is_empty() || range.is_empty() {
        return shown;
    }
    match laid.link_around(range) {
        Some(link) => laid.rects(link),
        None => {
            let caret = laid.caret(range.start);
            vec![Rect::from_min_size(caret.min, vec2(4.0, caret.height()))]
        }
    }
}

/// As `rects`, for a range of the document that `placed` shows a part of.
pub(super) fn mark_rects(placed: &Placed, range: &Range<usize>, piece: &Range<usize>) -> Vec<Rect> {
    if piece.start <= range.start && range.end <= piece.end {
        rects(&placed.laid, &(range.start - piece.start..range.end - piece.start))
    } else {
        paint::rects(placed, range)
    }
}
