//! The one bar of the window: the tabs with a few buttons, on the right or at the top.

mod strip;

use crate::app::{App, Tab};
use crate::commands::{CTRL, Menu};
use crate::settings::TabsAt;
use crate::theme::{self, Palette, icon};
use crate::widgets::{focus_ring_inside, icon_button, one_line};
use crate::{ui_commands, ui_go_to_line, ui_menu};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, EventFilter, FontId, Frame, Id, Key, Layout, Margin,
    Modifiers, PointerButton, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};

/// The height of a tab on the right, and at the top.
const ROW: f32 = 27.0;
const HEIGHT: f32 = 32.0;
const GAP: f32 = 1.0;
/// The room between the tabs and the "New note" button.
const BEFORE_NEW: f32 = 4.0;
/// The width of the bar on the right. It takes at most half of the window.
const NARROWEST_BAR: f32 = 150.0;
const WIDEST_BAR: f32 = 480.0;
/// The room for the three buttons.
const BUTTONS: f32 = 3.0 * 34.0;
/// The room for the pin, and for the close button.
const PIN: f32 = 18.0;
const CLOSE: f32 = 24.0;
const PAD: f32 = 10.0;

pub fn tab_id(id: u64) -> Id {
    Id::unique(("tab", id))
}

pub fn tabs(app: &mut App, ui: &mut Ui, p: &Palette) {
    // Ctrl+W closes other tabs through its command.
    if app.tab().pinned && !app.dialog_open() && ui.input_mut(|i| i.consume_key(CTRL, Key::W)) {
        app.close_unless_pinned(app.tab().id);
    }
    match app.settings.tabs_at {
        TabsAt::Right => on_the_right(app, ui, p),
        TabsAt::Top => at_the_top(app, ui, p),
    }
}

fn on_the_right(app: &mut App, ui: &mut Ui, p: &Palette) {
    let widest = (ui.available_width() / 2.0).clamp(NARROWEST_BAR, WIDEST_BAR);
    let width = app.settings.tabs_width.clamp(NARROWEST_BAR, widest);
    // The scroll bar has its place in the margin, so the tabs stay as wide when it shows.
    let bar = ui.spacing().scroll.allocated_width();
    let margin = Margin {
        right: (8.0 - bar) as i8,
        ..Margin::same(8)
    };
    let panel = egui::Panel::right("tabs-right")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(width)
        .frame(Frame::new().fill(p.bg).inner_margin(margin))
        .show(ui, |ui| {
            ui.horizontal(|ui| buttons(app, ui));
            ui.add_space(4.0);
            ui.spacing_mut().item_spacing.y = BEFORE_NEW;
            let room = ui.available_height() - BEFORE_NEW - ROW;
            let length = strip::length(app, ROW * app.tabs.len() as f32);
            let size = vec2(ui.available_width() - bar, ROW);
            strip::scroll_area(ui, false, length, room).show(ui, |ui| {
                let list = List::new(app, p, vec![size; app.tabs.len()], false);
                list.show(app, ui);
            });
            strip::new_note(app, ui, p, Some(size.x));
        });
    let rect = panel.response.rect;
    ui.painter()
        .vline(rect.left() + 0.5, rect.y_range(), Stroke::new(1.0, p.border));
    edge(app, ui, rect, width, widest, p);
}

/// The edge of the bar on the right, which changes its width.
fn edge(app: &mut App, ui: &Ui, bar: Rect, width: f32, widest: f32, p: &Palette) {
    let grip = Rect::from_x_y_ranges(bar.left()..=bar.left() + 6.0, bar.y_range());
    let id = Id::unique("tabs-width");
    let response = ui
        .interact(grip, id, Sense::drag())
        .on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal);
    response.widget_info(|| WidgetInfo {
        value: Some(f64::from(width)),
        ..WidgetInfo::labeled(egui::Role::Splitter, true, "Width of the tab bar")
    });
    if response.hovered() || response.dragged() || response.has_focus() {
        ui.painter()
            .vline(bar.left() + 1.0, bar.y_range(), Stroke::new(2.0, p.accent));
    }
    // A click on the edge does not change the width.
    let moves = response.dragged() && ui.input(|i| i.pointer.is_decidedly_dragging());
    if let Some(pos) = response.interact_pointer_pos().filter(|_| moves) {
        app.settings.tabs_width = (bar.right() - pos.x + grip.width() / 2.0).clamp(NARROWEST_BAR, widest);
    }
    if response.drag_stopped() {
        app.change_settings(|_| {});
    }
    if response.has_focus() {
        let arrows = EventFilter {
            horizontal_arrows: true,
            ..EventFilter::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(id, arrows));
        let pressed = |key| ui.input(|i| i.key_pressed(key));
        let by = f32::from(i8::from(pressed(Key::ArrowLeft)) - i8::from(pressed(Key::ArrowRight))) * 16.0;
        if by != 0.0 {
            app.change_settings(|s| s.tabs_width = (width + by).clamp(NARROWEST_BAR, widest));
        }
    }
}

fn at_the_top(app: &mut App, ui: &mut Ui, p: &Palette) {
    let frame = Frame::new().fill(p.bg).inner_margin(Margin::symmetric(8, 5));
    // The part of all tabs that is in view, from 0 to 1.
    let mut in_view = 0.0..=1.0;
    let panel = egui::Panel::top("tabs-top")
        .show_separator_line(false)
        .frame(frame)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = BEFORE_NEW;
                let room = ui.available_width() - BUTTONS - 8.0 - BEFORE_NEW - strip::NEW_NOTE;
                let widths = strip::widths(app, ui, room);
                let length = strip::length(app, widths.iter().sum());
                let sizes = widths.into_iter().map(|width| vec2(width, HEIGHT)).collect();
                let strip = strip::scroll_area(ui, true, length, room).show(ui, |ui| {
                    ui.horizontal(|ui| List::new(app, p, sizes, true).show(app, ui));
                });
                let (left, all) = (strip.state.clamped_offset().x, strip.content_size.x.max(1.0));
                in_view = left / all..=(left + strip.inner_rect.width()) / all;
                strip::new_note(app, ui, p, None);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let size = vec2(BUTTONS, HEIGHT);
                    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| buttons(app, ui));
                });
            });
        });
    let rect = panel.response.rect;
    ui.painter()
        .hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.border));
    // While not all tabs fit, a mark on that line shows where the ones in view are.
    if in_view.end() - in_view.start() < 0.999 {
        let at = |part: &f32| rect.left() + part * rect.width();
        let line = at(in_view.start())..=at(in_view.end());
        let stroke = Stroke::new(2.0, p.text_weak.gamma_multiply(0.5));
        ui.painter().hline(line, rect.bottom() - 1.0, stroke);
    }
}

fn buttons(app: &mut App, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.x = 2.0;
    if icon_button(ui, icon::OPEN, "Open file (Ctrl+O)", true).clicked() {
        app.later(|app, _| app.ask_open());
    }
    if icon_button(ui, icon::SAVE, "Save (Ctrl+S)", true).clicked() {
        app.later(|app, _| app.save(false));
    }
    ui_commands::button(app, ui);
}

fn title_font() -> FontId {
    FontId::proportional(13.0)
}

/// What the user does with a tab.
enum Act {
    Show(u64),
    Close(u64),
    /// Opens the right-click menu at a place, from the keyboard when true.
    Menu(u64, Pos2, bool),
    Move(u64, usize),
    /// Goes on to another tab with the keyboard: this many further, or back.
    Step(isize),
}

/// The tabs, one below the other or side by side.
struct List<'a> {
    p: &'a Palette,
    /// The size of each tab.
    sizes: Vec<Vec2>,
    across: bool,
    shown: u64,
}

impl<'a> List<'a> {
    fn new(app: &App, p: &'a Palette, sizes: Vec<Vec2>, across: bool) -> Self {
        Self {
            p,
            sizes,
            across,
            shown: app.tab().id,
        }
    }

    fn show(&self, app: &mut App, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = Vec2::splat(GAP);
        // Also when it gets the keyboard, because the list can be scrolled away from it.
        let has_keys = ui.memory(|m| m.has_focus(tab_id(self.shown)));
        let place = (self.shown, app.active, self.across, has_keys);
        let reveal = ui.data_mut(|d| {
            let before = d.get_temp_mut_or_default::<Option<_>>(Id::unique("tab-in-view"));
            before.replace(place) != Some(place)
        });
        let pinned = app.pinned();
        let mut act = None;
        let mut rects = Vec::with_capacity(app.tabs.len());
        let mut dragged = None;
        for (index, (tab, size)) in app.tabs.iter().zip(&self.sizes).enumerate() {
            if index == pinned && index > 0 {
                self.divider(ui);
            }
            let (response, did) = self.tab(ui, tab, *size);
            if tab.id == self.shown && reveal {
                response.scroll_to_me(None);
            }
            if response.dragged_by(PointerButton::Primary) || response.drag_stopped_by(PointerButton::Primary) {
                dragged = Some((index, response.dragged()));
            }
            rects.push(response.rect);
            act = did.or(act);
        }
        if let Some((from, held)) = dragged {
            let group = if from < pinned { 0..pinned } else { pinned..rects.len() };
            act = self
                .drag(ui, &rects, group, held)
                .map(|to| Act::Move(app.tabs[from].id, to));
        }
        match act {
            Some(Act::Show(id)) => app.later(move |app, _| app.activate(id)),
            Some(Act::Close(id)) => app.later(move |app, _| app.close_unless_pinned(id)),
            Some(Act::Step(by)) => app.later(move |app, ctx| {
                app.active = app.active.saturating_add_signed(by).min(app.tabs.len() - 1);
                ctx.memory_mut(|m| m.request_focus(tab_id(app.tab().id)));
            }),
            Some(Act::Move(id, to)) => app.later(move |app, _| app.move_tab(id, to)),
            Some(Act::Menu(id, at, by_key)) => app.later(move |app, ctx| {
                app.activate(id);
                app.open_menu(ctx, Menu::Tab, at, by_key);
            }),
            None => {}
        }
    }

    /// The line between the pinned tabs and the others.
    fn divider(&self, ui: &mut Ui) {
        let length = self.sizes[0];
        let size = if self.across {
            vec2(strip::DIVIDER, length.y)
        } else {
            vec2(length.x, strip::DIVIDER)
        };
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let stroke = Stroke::new(1.0, self.p.border);
        if self.across {
            ui.painter().vline(rect.center().x, rect.shrink(6.0).y_range(), stroke);
        } else {
            ui.painter()
                .hline(rect.shrink2(vec2(PAD, 0.0)).x_range(), rect.center().y, stroke);
        }
    }

    /// Shows where a dragged tab goes, among the tabs of its group. Returns that place once it
    /// is dropped. Escape stops the drag.
    fn drag(&self, ui: &Ui, rects: &[Rect], group: std::ops::Range<usize>, held: bool) -> Option<usize> {
        let pos = ui.input(|i| i.pointer.latest_pos())?;
        let along = |at: Pos2| if self.across { at.x } else { at.y };
        let before = |rect: &&Rect| along(rect.center()) < along(pos);
        let to = group.start + rects[group.clone()].iter().filter(before).count();
        if !held {
            return (!ui.input(|i| i.key_pressed(Key::Escape))).then_some(to);
        }
        ui.set_cursor_icon(CursorIcon::Grabbing);
        let stroke = Stroke::new(2.0, self.p.accent);
        let half = GAP / 2.0;
        let edge = if to < group.end {
            along(rects[to].min) - half
        } else {
            along(rects[to - 1].max) + half
        };
        // Within the part in view, so the line shows at both ends too.
        let view = ui.clip_rect();
        let edge = edge.clamp(along(view.min) + 1.0, along(view.max) - 1.0);
        if self.across {
            ui.painter().vline(edge, rects[0].y_range(), stroke);
        } else {
            ui.painter().hline(rects[0].x_range(), edge, stroke);
        }
        // Near an end, the list scrolls on, as far as there are more tabs.
        let before = along(view.min) - along(rects[0].min);
        let after = along(rects[rects.len() - 1].max) - along(view.max);
        let by = if along(pos) < along(view.min) + 20.0 {
            before.clamp(0.0, 6.0)
        } else if along(pos) > along(view.max) - 20.0 {
            -after.clamp(0.0, 6.0)
        } else {
            0.0
        };
        if by != 0.0 {
            let by = if self.across { vec2(by, 0.0) } else { vec2(0.0, by) };
            ui.scroll_with_delta_animation(by, egui::style::ScrollAnimation::none());
            ui.ctx().request_repaint();
        }
        None
    }

    /// Draws a tab, and tells what the user did with it.
    fn tab(&self, ui: &mut Ui, tab: &Tab, size: Vec2) -> (Response, Option<Act>) {
        let active = tab.id == self.shown;
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        // The Tab key stops only at the tab in view. From there, the arrow keys go to the others.
        let sense = if active {
            Sense::click_and_drag()
        } else {
            Sense::CLICK | Sense::DRAG
        };
        let response = ui.interact(rect, tab_id(tab.id), sense);
        let title = tab.title();
        let unsaved = tab.path.is_some() && tab.doc.is_modified();
        let label = match (tab.pinned, unsaved) {
            (false, false) => title.clone(),
            (false, true) => format!("{title} (unsaved changes)"),
            (true, false) => format!("{title} (pinned)"),
            (true, true) => format!("{title} (pinned, unsaved changes)"),
        };
        response.widget_info(|| WidgetInfo::selected(egui::Role::Tab, true, active, &label));

        let hot = response.contains_pointer() && !response.dragged();
        let closes = !tab.pinned && (hot || (active && !unsaved));
        if ui.is_rect_visible(rect) {
            self.paint(ui, tab, &response, &title, Look { hot, unsaved, closes });
        }
        let mut act = self.pointer(ui, tab.id, &response);
        if !tab.pinned && self.close(ui, tab, rect, closes, unsaved && !closes) {
            act = Some(Act::Close(tab.id));
        }
        if active && response.has_focus() {
            act = act.or(self.keys(ui, tab.id, &response));
        }
        let response = if response.dragged() {
            response
        } else {
            response.on_hover_ui(|ui| tooltip(ui, tab, active))
        };
        (response, act)
    }

    fn paint(&self, ui: &Ui, tab: &Tab, response: &Response, title: &str, look: Look) {
        let (p, rect) = (self.p, response.rect);
        let active = tab.id == self.shown;
        let fill = match (active, look.hot || response.dragged()) {
            (true, _) => p.accent_soft,
            (false, true) => p.surface_hover,
            (false, false) => Color32::TRANSPARENT,
        };
        ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
        if active {
            // A short bar marks the tab in view, so it does not depend on a faint color.
            let bar = if self.across {
                Rect::from_center_size(pos2(rect.center().x, rect.bottom() - 1.5), vec2(20.0, 3.0))
            } else {
                Rect::from_center_size(pos2(rect.left() + 1.5, rect.center().y), vec2(3.0, 14.0))
            };
            ui.painter().rect_filled(bar, CornerRadius::same(2), p.accent);
        }
        let color = if active || look.hot { p.text } else { p.text_weak };
        let mut left = rect.left() + PAD;
        if tab.pinned {
            let at = pos2(left - 1.0, rect.center().y);
            ui.painter()
                .text(at, Align2::LEFT_CENTER, icon::PIN, theme::icons(11.0), color);
            left += PIN;
        }
        // On the right, a title uses the room of the close button while that is not shown.
        let taken = (self.across && !tab.pinned) || look.closes || look.unsaved;
        let right = rect.right() - if taken { CLOSE + 2.0 } else { PAD - 2.0 };
        let name = one_line(ui, title, title_font(), color, right - left);
        ui.painter()
            .galley(pos2(left, rect.center().y - name.size().y / 2.0), name, color);
        if tab.pinned && look.unsaved {
            ui.painter().circle_filled(close_rect(rect).center(), 3.5, p.accent);
        }
        focus_ring_inside(ui, response, rect, p);
    }

    /// The close button. Its place shows a dot for unsaved changes while the button does not
    /// show. Returns true when it was clicked.
    fn close(&self, ui: &Ui, tab: &Tab, rect: Rect, shows: bool, dot: bool) -> bool {
        let rect = close_rect(rect);
        // The keyboard closes a tab with Ctrl+W, so the Tab key does not stop here.
        let close = ui.interact(rect, tab_id(tab.id).with("close"), Sense::CLICK);
        close.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, format!("Close {}", tab.title())));
        if shows {
            if close.hovered() {
                ui.painter().rect_filled(rect, CornerRadius::same(5), self.p.border);
            }
            let font = theme::icons(10.0);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                icon::CLOSE,
                font,
                self.p.text_weak,
            );
        } else if dot {
            ui.painter().circle_filled(rect.center(), 3.5, self.p.accent);
        }
        close.on_hover_text("Close tab").clicked()
    }

    fn pointer(&self, ui: &Ui, id: u64, response: &Response) -> Option<Act> {
        let pressed = response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed());
        if response.middle_clicked() {
            Some(Act::Close(id))
        } else if response.secondary_clicked() {
            let at = response.interact_pointer_pos().unwrap_or(response.rect.left_bottom());
            Some(Act::Menu(id, at, false))
        } else if response.clicked() && id == self.shown && response.has_focus() {
            // Enter on the tab in view goes to its text.
            response.surrender_focus();
            None
        } else if (pressed || response.clicked()) && id != self.shown {
            Some(Act::Show(id))
        } else {
            None
        }
    }

    /// The keys while the tab in view has the keyboard.
    fn keys(&self, ui: &Ui, id: u64, response: &Response) -> Option<Act> {
        let arrows = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..EventFilter::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, arrows));
        if ui_menu::key_pressed(ui) {
            return Some(Act::Menu(id, response.rect.left_bottom(), true));
        }
        let (back, on) = if self.across {
            (Key::ArrowLeft, Key::ArrowRight)
        } else {
            (Key::ArrowUp, Key::ArrowDown)
        };
        let steps = [(back, -1), (on, 1), (Key::Home, isize::MIN), (Key::End, isize::MAX)];
        let pressed = |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        steps
            .into_iter()
            .find(|(key, _)| pressed(*key))
            .map(|(_, by)| Act::Step(by))
    }
}

#[derive(Clone, Copy)]
struct Look {
    hot: bool,
    unsaved: bool,
    /// True while the close button shows.
    closes: bool,
}

fn close_rect(tab: Rect) -> Rect {
    Rect::from_center_size(pos2(tab.right() - 14.0, tab.center().y), Vec2::splat(20.0))
}

/// The whole title or path, and for the tab in view the place of the caret.
fn tooltip(ui: &mut Ui, tab: &Tab, active: bool) {
    ui.set_max_width(420.0);
    let name = tab
        .path
        .as_ref()
        .map_or_else(|| tab.title(), |path| path.display().to_string());
    ui.label(name);
    if active {
        ui.weak(ui_go_to_line::place(&tab.doc));
    }
}
