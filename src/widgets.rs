//! Small custom-painted widgets used across the UI.

use crate::theme::{self, Palette};
use eframe::egui::{
    self, Color32, CornerRadius, FontId, Rect, Response, Sense, Stroke, StrokeKind, Ui, WidgetInfo, vec2,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Secondary,
}

/// A text button. `label` is also its accessible name.
pub fn button(ui: &mut Ui, label: &str, kind: Kind) -> Response {
    let p = theme::palette(ui);
    let font = if kind == Kind::Secondary {
        FontId::proportional(14.0)
    } else {
        theme::bold(14.0)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Color32::PLACEHOLDER);
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 32.0, 34.0), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    if ui.is_rect_visible(rect) {
        let hot = resp.hovered() || resp.is_pointer_button_down_on();
        let (fill, stroke, fg) = match kind {
            Kind::Primary => (
                if hot { p.accent_hover } else { p.accent },
                Stroke::NONE,
                Color32::WHITE,
            ),
            Kind::Secondary => (
                if hot { p.surface_hover } else { p.surface },
                Stroke::new(1.0, p.border),
                p.text,
            ),
        };
        ui.painter()
            .rect(rect, CornerRadius::same(7), fill, stroke, StrokeKind::Inside);
        // On a filled button the ring needs a gap, or it only makes the button look larger.
        let gap = if kind == Kind::Primary { 2.0 } else { 0.0 };
        focus_ring(ui, &resp, rect.expand(gap), &p);
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    }
    resp
}

/// A square icon button. `label` is its tooltip and accessible name.
pub fn icon_button(ui: &mut Ui, icon: &str, label: &str, enabled: bool) -> Response {
    let p = theme::palette(ui);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), sense);
    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, enabled, label));
    if ui.is_rect_visible(rect) {
        let hot = enabled && (resp.hovered() || resp.is_pointer_button_down_on());
        if hot {
            ui.painter().rect_filled(rect, CornerRadius::same(6), p.surface_hover);
        }
        focus_ring(ui, &resp, rect, &p);
        let color = if enabled {
            p.text
        } else {
            p.text_weak.gamma_multiply(0.5)
        };
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            icon,
            theme::icons(16.0),
            color,
        );
    }
    resp.on_hover_text(label)
}

pub fn focus_ring(ui: &Ui, resp: &Response, rect: Rect, p: &Palette) {
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(2.0, p.accent),
            StrokeKind::Outside,
        );
    }
}

/// One line of text, shortened with an ellipsis to fit `max_width`.
pub fn one_line(ui: &Ui, text: &str, font: FontId, color: Color32, max_width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping {
        max_width,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    ui.painter().layout_job(job)
}
