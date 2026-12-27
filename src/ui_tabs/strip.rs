//! Where the tabs and the "New note" button after them go. All of it follows from the sizes of
//! the tabs in the same frame, so nothing jumps when the tabs no longer fit, or fit again.

use super::{CLOSE, GAP, HEIGHT, PAD, PIN, ROW, title_font};
use crate::app::App;
use crate::theme::{self, Palette, icon};
use crate::widgets::{focus_ring_inside, one_line};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, IdSalt, ScrollArea, Sense, Ui, Vec2, WidgetInfo, emath::GuiRounding,
    pos2, vec2,
};
use egui::scroll_area::{ScrollBarVisibility, State};

/// The width of a tab at the top. When not all of them fit, the widest ones get narrower first,
/// down to `CROWDED`. Then the tabs scroll.
const WIDEST_TAB: f32 = 220.0;
const CROWDED: f32 = 150.0;
/// The room for the line between the pinned tabs and the others.
pub const DIVIDER: f32 = 7.0;
/// The width of the "New note" button at the top.
pub const NEW_NOTE: f32 = 32.0;

/// The length of all tabs with what is between them, when the tabs alone take `tabs`.
pub fn length(app: &App, tabs: f32) -> f32 {
    let has_divider = (1..app.tabs.len()).contains(&app.pinned());
    let divider = if has_divider { DIVIDER + GAP } else { 0.0 };
    tabs + GAP * (app.tabs.len() - 1) as f32 + divider
}

/// How wide each tab is at the top: as wide as its title, within limits.
pub fn widths(app: &App, ui: &Ui, room: f32) -> Vec<f32> {
    let natural: Vec<f32> = app
        .tabs
        .iter()
        .map(|tab| {
            let title = one_line(ui, &tab.title(), title_font(), Color32::PLACEHOLDER, WIDEST_TAB);
            let beside = if tab.pinned { PIN } else { CLOSE };
            (title.size().x + 2.0 * PAD + beside).ceil().min(WIDEST_TAB)
        })
        .collect();
    let fits = |widest: f32| length(app, natural.iter().map(|w| w.min(widest)).sum()) <= room;
    if fits(WIDEST_TAB) {
        return natural;
    }
    let (mut widest, mut too_wide) = (CROWDED, WIDEST_TAB);
    for _ in 0..12 {
        let middle = f32::midpoint(widest, too_wide);
        if fits(middle) {
            widest = middle;
        } else {
            too_wide = middle;
        }
    }
    natural.into_iter().map(|w| w.min(widest).floor_ui()).collect()
}

/// The area where tabs with this `length` scroll. It ends at the last tab, or after `room` when
/// they do not fit.
pub fn scroll_area(ui: &Ui, across: bool, length: f32, room: f32) -> ScrollArea {
    let hidden = (length - room).max(0.0);
    // The id that the area makes of its name.
    let name = "tabs";
    let id = ui.make_persistent_id(IdSalt::new(name));
    let state = State::load(ui.ctx(), id);
    let offset = state.map_or(Vec2::ZERO, |state| state.clamped_offset());
    // An area that grows at its end would show empty room there for one frame.
    if across {
        let area = ScrollArea::horizontal()
            .max_width(length.min(room))
            .min_scrolled_width(0.0)
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden);
        let past = offset.x > hidden;
        if past {
            area.horizontal_scroll_offset(hidden)
        } else {
            area
        }
    } else {
        let bar = if hidden > 0.0 {
            ScrollBarVisibility::AlwaysVisible
        } else {
            ScrollBarVisibility::AlwaysHidden
        };
        let area = ScrollArea::vertical()
            .auto_shrink(false)
            .max_height(length.min(room))
            .min_scrolled_height(0.0)
            .scroll_bar_visibility(bar);
        let past = offset.y > hidden;
        if past {
            area.vertical_scroll_offset(hidden)
        } else {
            area
        }
    }
    .id_salt(name)
}

/// The button after the last tab: a row with its name, or at the top only the icon. It is
/// smaller and weaker than a tab, so it does not look like one.
pub fn new_note(app: &mut App, ui: &mut Ui, p: &Palette, row: Option<f32>) {
    let label = "New note (Ctrl+N)";
    let size = row.map_or(vec2(NEW_NOTE, HEIGHT), |width| vec2(width, ROW));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, label));
    let hot = response.hovered() || response.is_pointer_button_down_on();
    if hot {
        ui.painter().rect_filled(rect, CornerRadius::same(6), p.surface_hover);
    }
    let color = if hot { p.text } else { p.text_weak };
    let middle = rect.center().y;
    if row.is_some() {
        let at = pos2(rect.left() + PAD, middle);
        let plus = ui
            .painter()
            .text(at, Align2::LEFT_CENTER, icon::NEW, theme::icons(11.0), color);
        let at = pos2(plus.right() + 7.0, middle);
        ui.painter()
            .text(at, Align2::LEFT_CENTER, "New note", FontId::proportional(12.0), color);
    } else {
        let font = theme::icons(13.0);
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, icon::NEW, font, color);
    }
    focus_ring_inside(ui, &response, rect, p);
    let response = response.on_hover_text(label);
    // Closing the last tab puts the button under the pointer, where a double-click goes on.
    let goes_on = response.double_clicked() || response.triple_clicked();
    if response.clicked() && !goes_on {
        // After this frame, so that the key that ran it does not type into the text.
        app.later(move |app, ctx| {
            ctx.memory_mut(|m| m.surrender_focus(response.id));
            app.new_note();
        });
    }
}
