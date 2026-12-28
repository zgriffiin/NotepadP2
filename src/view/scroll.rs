//! Scrolling. The view hangs on its first piece of text, so what the reader looks at stays put
//! when the estimated heights of other pieces turn out different.

use super::index::At;
use super::{Anchor, Cx, View};
use crate::theme::Palette;
use eframe::egui::{CornerRadius, Rect, Response, Sense, pos2, vec2};

/// The width of the scroll bar.
pub const BAR: f32 = 12.0;
const SHORTEST_THUMB: f32 = 28.0;

impl View {
    pub(super) fn wheel(&mut self, cx: Cx<'_>, response: &Response) {
        if !response.contains_pointer() {
            return;
        }
        let delta = cx.ui.input(|i| i.smooth_scroll_delta());
        self.anchor.below -= delta.y;
        self.scroll_sideways(cx, -delta.x);
    }

    fn scroll_sideways(&mut self, cx: Cx<'_>, by: f32) {
        let most = if cx.look.width.is_finite() {
            // Lines wrap, but a table in view can be wider than the view.
            let widest = self.placed.iter().map(|p| p.laid.width).fold(0.0, f32::max);
            widest - cx.area.width()
        } else {
            self.widest + 40.0 - cx.area.width()
        };
        self.left = (self.left + by).clamp(0.0, most.max(0.0));
    }

    /// Brings the caret into view, above the part at the foot that can be covered.
    pub(super) fn scroll_to_caret(&mut self, cx: Cx<'_>, foot: f32) {
        let head = cx.doc.selection().head;
        let at = self.index.at_char(head);
        let caret = self.laid(cx, at).caret(head - at.start);
        let height = cx.area.height();
        // One more row above and below the caret shows where the text goes on.
        let spare = caret.height().min(height / 4.0);
        match self.y_of(cx, at) {
            Some(y) => {
                let (top, bottom) = (
                    y + caret.top() - spare,
                    y + caret.bottom() + spare.max(foot.min((height - 2.0 * caret.height()).max(0.0))),
                );
                if top < 0.0 {
                    self.anchor.below += top;
                } else if bottom > height {
                    self.anchor.below += bottom - height;
                }
            }
            None => {
                self.anchor = Anchor {
                    start: at.start,
                    below: caret.top() - height / 3.0,
                };
            }
        }
        let x = caret.left() - self.left;
        if x < 0.0 {
            self.scroll_sideways(cx, x - 40.0);
        } else if x > cx.area.width() - 8.0 {
            self.scroll_sideways(cx, x - cx.area.width() + 40.0);
        }
    }

    /// The top of the piece `target`, from the top of the view; `None` when it is more than one
    /// view away.
    pub(super) fn y_of(&mut self, cx: Cx<'_>, target: At) -> Option<f32> {
        let limit = cx.area.height();
        let mut at = self.index.at_char(self.anchor.start);
        let mut y = -self.anchor.below;
        while at.start < target.start {
            y += self.laid(cx, at).height;
            at = self.index.next_shown(at).filter(|_| y <= limit)?;
        }
        while at.start > target.start {
            at = self.index.prev_shown(at).filter(|_| y >= -limit)?;
            y -= self.laid(cx, at).height;
        }
        Some(y)
    }

    /// Makes the anchor the piece at the top of the view, within the ends of the text.
    pub(super) fn settle(&mut self, cx: Cx<'_>, foot: f32) {
        self.settle_top(cx);
        let height = cx.area.height();
        // Text can scroll up until its end is in the middle of the view, or above what covers the foot.
        let end = (height / 2.0).min((height - foot).max(40.0));
        let mut left = -self.anchor.below;
        let mut next = Some(self.index.at_char(self.anchor.start));
        while let Some(at) = next.filter(|_| left < end) {
            left += self.laid(cx, at).height;
            next = self.index.next_shown(at);
        }
        if left < end {
            self.anchor.below -= end - left;
            self.settle_top(cx);
        }
        // Text that fits does not scroll at all.
        if self.index.height() <= f64::from(height - foot) {
            self.anchor = Anchor::default();
        }
    }

    fn settle_top(&mut self, cx: Cx<'_>) {
        let mut at = self.index.at_char(self.anchor.start);
        let mut below = self.anchor.below;
        while below < 0.0 {
            let Some(before) = self.index.prev_shown(at) else {
                below = 0.0;
                break;
            };
            at = before;
            below += self.laid(cx, at).height;
        }
        loop {
            let height = self.laid(cx, at).height;
            match self.index.next_shown(at) {
                Some(next) if below >= height => {
                    below -= height;
                    at = next;
                }
                _ => break,
            }
        }
        self.anchor = Anchor { start: at.start, below };
    }

    pub(super) fn scroll_bar(&mut self, cx: Cx<'_>, bar: Rect, p: &Palette) {
        let (view, total) = (f64::from(cx.area.height()), self.index.height());
        if total <= view {
            return;
        }
        let id = cx.ui.make_persistent_id("text-scroll-bar");
        let response = cx.ui.interact(bar, id, Sense::click_and_drag());
        let thumb = ((view / total) as f32 * bar.height()).max(SHORTEST_THUMB);
        let track = bar.height() - thumb;
        let reach = total - view / 2.0;
        if let Some(pos) = response.interact_pointer_pos() {
            let part = ((pos.y - bar.top() - thumb / 2.0) / track).clamp(0.0, 1.0);
            let (at, below) = self.index.at_y(f64::from(part) * reach);
            self.anchor = Anchor { start: at.start, below };
        }
        let at = self.index.at_char(self.anchor.start);
        let top = self.index.top(at) + f64::from(self.anchor.below);
        let y = bar.top() + ((top / reach) as f32).clamp(0.0, 1.0) * track;
        let hot = response.hovered() || response.dragged();
        let width = if hot { 8.0 } else { 5.0 };
        let rect = Rect::from_min_size(pos2(bar.right() - width - 2.0, y), vec2(width, thumb));
        let color = p.text_weak.gamma_multiply(if hot { 0.7 } else { 0.4 });
        cx.ui.painter().rect_filled(rect, CornerRadius::same(4), color);
    }
}
