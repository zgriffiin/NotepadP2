//! Small custom-painted widgets used across the UI.

use crate::app::App;
use crate::commands::{Command, keys_text};
use crate::theme::{self, Palette, icon};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Id, Rect, Response, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2,
    vec2,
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
            Kind::Primary => (if hot { p.accent_hover } else { p.accent }, Stroke::NONE, p.on_accent),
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

/// Shows that a control has the keyboard.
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

/// The same for a control whose neighbors leave no room around it.
pub fn focus_ring_inside(ui: &Ui, resp: &Response, rect: Rect, p: &Palette) {
    if resp.has_focus() {
        let stroke = Stroke::new(2.0, p.accent);
        ui.painter()
            .rect_stroke(rect, CornerRadius::same(6), stroke, StrokeKind::Inside);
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

/// A row in the commands box or in a right-click menu.
pub struct Entry<'a> {
    pub name: &'a str,
    /// Its name for screen readers, when `name` alone does not say enough.
    pub label: &'a str,
    /// On the right: the shortcut.
    pub hint: String,
    /// For a choice that is on or off.
    pub on: Option<bool>,
}

impl<'a> Entry<'a> {
    pub fn of(app: &App, ctx: &egui::Context, command: &Command) -> Self {
        Self {
            name: command.name,
            label: command.name,
            hint: command.keys.first().map_or(String::new(), |k| keys_text(ctx, k)),
            on: command.on.map(|on| on(app)),
        }
    }
}

const ENTRY_FONT: FontId = FontId::new(14.0, egui::FontFamily::Proportional);
const HINT_FONT: FontId = FontId::new(12.0, egui::FontFamily::Proportional);
/// The room for the check mark of a choice.
const CHECK: f32 = 22.0;

/// A path to show as a hint. A long one loses its first folders, because the last ones tell
/// more.
pub fn hint_end(ui: &Ui, path: &str, max_width: f32) -> String {
    let fits = |text: &str| {
        let text = ui
            .painter()
            .layout_no_wrap(text.to_owned(), HINT_FONT, Color32::PLACEHOLDER);
        text.size().x <= max_width
    };
    if fits(path) {
        return path.to_owned();
    }
    let end = |at: usize| format!("…{}", &path[at..]);
    let folders = path.match_indices('\\').skip(1).map(|(at, _)| end(at));
    // The end of the last folder, when even that is too long.
    let last = path.rfind('\\').unwrap_or(0);
    let characters = path[last..].char_indices().map(|(at, _)| end(last + at));
    let shorter = folders.chain(characters).find(|text| fits(text));
    shorter.unwrap_or_default()
}

/// The width that shows all of the entry.
pub fn entry_width(ui: &Ui, entry: &Entry<'_>) -> f32 {
    let width = |text: &str, font| {
        let text = ui.painter().layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
        text.size().x
    };
    width(entry.name, ENTRY_FONT) + width(&entry.hint, HINT_FONT) + CHECK + 44.0
}

/// Draws the entry. `chosen` is the one that Enter runs while a text field has the keyboard.
pub fn entry(ui: &mut Ui, entry: &Entry<'_>, chosen: bool, size: egui::Vec2, p: &Palette) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(egui::Role::Button, true, entry.label);
        info.selected = entry.on.or(chosen.then_some(true));
        info
    });
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let fill = match (chosen, response.hovered()) {
        (true, _) => p.accent_soft,
        (false, true) => p.surface_hover,
        (false, false) => Color32::TRANSPARENT,
    };
    ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    focus_ring_inside(ui, &response, rect, p);
    let middle = rect.center().y;
    let hint = ui.painter().text(
        pos2(rect.right() - 10.0, middle),
        Align2::RIGHT_CENTER,
        &entry.hint,
        HINT_FONT,
        p.text_weak,
    );
    let mut right = hint.left() - 12.0;
    if entry.on == Some(true) {
        let at = pos2(right, middle);
        let font = theme::icons(12.0);
        let check = ui.painter().text(at, Align2::RIGHT_CENTER, icon::CHECK, font, p.text);
        right = check.left() - 8.0;
    }
    let left = rect.left() + 10.0;
    let name = one_line(ui, entry.name, ENTRY_FONT, p.text, right - left);
    ui.painter()
        .galley(pos2(left, middle - name.size().y / 2.0), name, p.text);
    response
}

/// A thin line between groups of entries.
pub fn line(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter().hline(
        rect.shrink2(vec2(8.0, 0.0)).x_range(),
        rect.center().y,
        Stroke::new(1.0, p.border),
    );
}

/// Makes a screen reader say this text when it appears, without the user going there.
pub fn says_itself(text: &Response) {
    text.ctx
        .accesskit_node_builder(text.id, |node| node.set_live(egui::accesskit::Live::Polite));
}

/// Shows what is open in front of the text, over a light veil. Returns what `contents` returns,
/// and true when a click beside it or Escape closes it.
pub fn in_front<R>(
    ctx: &egui::Context,
    name: &str,
    width: f32,
    p: &Palette,
    contents: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    let screen = ctx.content_rect().size();
    let id = Id::unique(name);
    let area = egui::Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0.0, (screen.y * 0.08).min(60.0)));
    let modal = egui::Modal::new(id)
        .area(area)
        .backdrop_color(Color32::from_black_alpha(24))
        .frame(
            egui::Frame::new()
                .fill(p.surface)
                .stroke(Stroke::new(1.0, p.border))
                .shadow(ctx.global_style().visuals.popup_shadow)
                .corner_radius(CornerRadius::same(10))
                .inner_margin(10.0),
        )
        .show(ctx, |ui| {
            ui.set_width(width.min(screen.x - 44.0));
            contents(ui)
        });
    let close = modal.should_close();
    (modal.inner, close)
}

/// A few choices side by side, of which one is chosen. Returns the one that was clicked, and
/// the widget of the chosen one.
pub fn choices<T: Copy + PartialEq>(ui: &mut Ui, group: &str, all: &[(&str, T)], chosen: T) -> (Option<T>, Id) {
    let p = theme::palette(ui);
    let (mut clicked, mut widget) = (None, Id::NULL);
    egui::Frame::new()
        .fill(p.bg)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(2.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (name, value) in all {
                    let on = *value == chosen;
                    let (font, color) = if on {
                        (theme::bold(13.0), p.text)
                    } else {
                        (FontId::proportional(13.0), p.text_weak)
                    };
                    let text = ui.painter().layout_no_wrap((*name).to_owned(), font, color);
                    // The widest form of the text, so the choices do not move when one is chosen.
                    let bold = ui
                        .painter()
                        .layout_no_wrap((*name).to_owned(), theme::bold(13.0), color);
                    let (rect, response) = ui.allocate_exact_size(vec2(bold.size().x + 22.0, 26.0), Sense::click());
                    let label = format!("{group}: {name}");
                    response.widget_info(|| WidgetInfo::selected(egui::Role::RadioButton, true, on, &label));
                    let fill = match (on, response.hovered()) {
                        (true, _) => p.surface,
                        (false, true) => p.surface_hover,
                        (false, false) => Color32::TRANSPARENT,
                    };
                    let stroke = Stroke::new(1.0, if on { p.text_weak } else { Color32::TRANSPARENT });
                    ui.painter()
                        .rect(rect, CornerRadius::same(5), fill, stroke, StrokeKind::Inside);
                    focus_ring_inside(ui, &response, rect, &p);
                    ui.painter().galley(rect.center() - text.size() / 2.0, text, color);
                    if response.clicked() {
                        clicked = Some(*value);
                    }
                    if on {
                        widget = response.id;
                    }
                }
            });
        });
    (clicked, widget)
}

/// A switch. Its name is beside it, so `label` is only for screen readers.
pub fn switch(ui: &mut Ui, label: &str, on: bool) -> Response {
    let p = theme::palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(40.0, 22.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(egui::Role::Switch, true, on, label));
    let round = CornerRadius::same(11);
    let (fill, stroke, knob) = if on {
        (p.accent, Stroke::NONE, p.on_accent)
    } else {
        (p.surface, Stroke::new(1.0, p.text_weak), p.text_weak)
    };
    ui.painter().rect(rect, round, fill, stroke, StrokeKind::Inside);
    let x = if on { rect.right() - 11.0 } else { rect.left() + 11.0 };
    ui.painter().circle_filled(pos2(x, rect.center().y), 6.0, knob);
    focus_ring(ui, &response, rect.expand(2.0), &p);
    response
}
