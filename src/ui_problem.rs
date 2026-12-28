//! Says what is wrong in the text in view, in a corner over the text. A click goes there.

use crate::app::App;
use crate::theme::Palette;
use eframe::egui::{
    self, Align2, CornerRadius, CursorIcon, FontId, Id, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2,
    vec2,
};

/// The most room a line of the text takes.
const WIDTH: f32 = 520.0;

/// How much of the foot of the text it can cover, or a message that Format could not work.
pub const ROOM: f32 = 100.0;

/// `room` is the text area.
pub fn problem(app: &mut App, ui: &Ui, room: Rect, p: &Palette) {
    // A message has the foot of the window to itself.
    let Some(text) = app
        .problem()
        .map(|p| p.text.clone())
        .filter(|_| !app.is_telling() && !app.updates.is_working())
    else {
        return;
    };
    let corner = room.right_bottom() - vec2(24.0, 14.0);
    let clicked = egui::Area::new(Id::unique("problem"))
        .fixed_pos(corner)
        .pivot(Align2::RIGHT_BOTTOM)
        .show(ui.ctx(), |ui| button(ui, &text, (room.width() - 80.0).min(WIDTH), p))
        .inner;
    if clicked {
        app.later(|app, _| app.go_to_problem());
    }
}

fn button(ui: &mut Ui, text: &str, width: f32, p: &Palette) -> bool {
    let galley = ui
        .painter()
        .layout(text.to_owned(), FontId::proportional(13.0), p.text, width);
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(34.0, 14.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, text));
    let hot = response.hovered() || response.has_focus();
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(7),
        if hot { p.surface_hover } else { p.surface },
        Stroke::new(1.0, if hot { p.danger } else { p.border }),
        StrokeKind::Inside,
    );
    painter.circle_filled(pos2(rect.left() + 14.0, rect.center().y), 4.0, p.danger);
    painter.galley(rect.min + vec2(24.0, 7.0), galley, p.text);
    let response = response.on_hover_text("Go to the error (F8)");
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
