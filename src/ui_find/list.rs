//! The list of matches in all tabs, under the fields of the panel.

use crate::app::App;
use crate::app::find::{InTab, count, drop_focus, number};
use crate::search::{Hit, LISTED};
use crate::theme::{self, Palette};
use crate::widgets::{focus_ring, one_line};
use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Id, Rect, Response, RichText, Sense, Ui, WidgetInfo, pos2, vec2,
};

use std::borrow::Cow;
use std::ops::Range;

const HIT: f32 = 24.0;

/// The matches in all tabs: the name of each tab, and under it the lines.
pub fn list(app: &mut App, ui: &mut Ui, p: &Palette) {
    if app.find.query.text.is_empty() {
        ui.label(RichText::new("Type what to find in all open tabs and notes.").color(p.text_weak));
        ui.allocate_space(ui.available_size());
        return;
    }
    let tabs: Vec<_> = app.find.listed().cloned().collect();
    let chosen = chosen(app, &tabs);
    let key = Id::unique("find-chosen");
    let before = ui.data_mut(|d| {
        let before = d.get_temp::<Option<usize>>(key).flatten();
        d.insert_temp(key, chosen);
        before
    });
    let reveal = chosen.filter(|_| chosen != before);
    let rows: usize = tabs.iter().map(|tab| tab.hits.len() + 1).sum();
    let mut go = None;
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show_rows(ui, HIT, rows, |ui, shown| {
            let top = ui.max_rect().top() - shown.start as f32 * HIT;
            if let Some(row) = reveal {
                // The name of the tab above the first match comes into view with it.
                let y = top + row.saturating_sub(1) as f32 * HIT;
                let rect = Rect::from_min_size(pos2(ui.max_rect().left(), y), vec2(10.0, 2.0 * HIT));
                ui.scroll_to_rect(rect, None);
            }
            let mut first = 0;
            let mut sticky = None;
            for tab in &tabs {
                let own = first..first + tab.hits.len() + 1;
                let title = title(app, tab);
                for row in shown.start.max(own.start)..shown.end.min(own.end) {
                    match row.checked_sub(first + 1) {
                        None => tab_row(ui, tab, &title, p),
                        Some(at) => {
                            let hit = &tab.hits[at];
                            if hit_row(ui, hit, &title, chosen == Some(row), p).clicked() {
                                go = Some((tab.tab(), hit.range.clone()));
                            }
                        }
                    }
                }
                let scrolled_away = top + own.start as f32 * HIT < ui.clip_rect().top() - 1.0;
                if scrolled_away && own.contains(&at_top(ui, top)) {
                    sticky = Some((tab, title));
                }
                first = own.end;
            }
            if let Some((tab, title)) = sticky {
                sticky_tab_row(ui, tab, &title, p);
            }
        });
    if let Some((tab, range)) = go {
        app.later(move |app, ctx| {
            drop_focus(ctx);
            app.go_to(tab, range);
        });
    }
}

/// The row of the match that is selected in the text.
fn chosen(app: &App, tabs: &[std::sync::Arc<InTab>]) -> Option<usize> {
    let before = tabs.iter().take_while(|tab| tab.tab() != app.tab().id);
    let rows: usize = before.map(|tab| tab.hits.len() + 1).sum();
    Some(rows + 1 + app.chosen_hit()?)
}

/// Keeps the name of the tab in view above its lines while they scroll.
fn sticky_tab_row(ui: &mut Ui, tab: &InTab, title: &str, p: &Palette) {
    let mut rect = ui.clip_rect();
    rect.set_height(HIT);
    ui.painter().rect_filled(rect, 0.0, p.bg);
    rect.min.x = ui.max_rect().left();
    rect.max.x = ui.max_rect().right();
    // It takes the clicks, so none goes to the line it covers.
    let response = ui.interact(rect, Id::unique("find-sticky"), Sense::CLICK);
    let name = format!("{title}: {}", matches_in(tab));
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, &name));
    paint_tab_row(ui, rect, tab, title, p);
}

fn title(app: &App, tab: &InTab) -> String {
    let open = app.tabs.iter().find(|t| t.id == tab.tab());
    open.map(|t| t.title()).unwrap_or_default()
}

/// The row at the top of the view, when row 0 is at height `top`.
fn at_top(ui: &Ui, top: f32) -> usize {
    ((ui.clip_rect().top() - top) / HIT).max(0.0) as usize
}

fn matches_in(tab: &InTab) -> String {
    let matches = count(tab.total, "match", "matches");
    if tab.total > tab.hits.len() {
        format!("the first {} of {matches}", number(LISTED))
    } else {
        matches
    }
}

fn tab_row(ui: &mut Ui, tab: &InTab, title: &str, p: &Palette) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HIT), Sense::hover());
    let name = format!("{title}: {}", matches_in(tab));
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, &name));
    paint_tab_row(ui, rect, tab, title, p);
}

fn paint_tab_row(ui: &Ui, rect: Rect, tab: &InTab, title: &str, p: &Palette) {
    let name = one_line(ui, title, theme::bold(13.0), p.text, rect.width() * 0.6);
    let width = name.size().x;
    let painter = ui.painter();
    painter.galley(pos2(rect.left(), rect.center().y - name.size().y / 2.0), name, p.text);
    painter.text(
        pos2(rect.left() + width + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        matches_in(tab),
        FontId::proportional(12.0),
        p.text_weak,
    );
}

/// The line of a match, from closer to the match when only so many characters fit.
fn near(hit: &Hit, fits: usize) -> (Cow<'_, str>, Range<usize>) {
    let before = hit.shown[..hit.mark.start].chars().count();
    let left_out = before.saturating_sub(fits / 3);
    if left_out == 0 || hit.shown[..hit.mark.end].chars().count() < fits {
        return (Cow::Borrowed(&hit.shown), hit.mark.clone());
    }
    let start = hit.shown.char_indices().nth(left_out).map_or(0, |(at, _)| at);
    let moved = |at: usize| at - start + "…".len();
    let shown = format!("…{}", &hit.shown[start..]);
    (Cow::Owned(shown), moved(hit.mark.start)..moved(hit.mark.end))
}

fn hit_row(ui: &mut Ui, hit: &Hit, title: &str, chosen: bool, p: &Palette) -> Response {
    const NUMBER: f32 = 56.0;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HIT), Sense::click());
    let name = format!("{title}, line {}: {}", hit.line, hit.shown);
    response.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, chosen, &name));
    let fill = match (chosen, response.hovered() || response.has_focus()) {
        (true, _) => p.accent_soft,
        (false, true) => p.surface_hover,
        (false, false) => Color32::TRANSPARENT,
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(5), fill);
    painter.text(
        pos2(rect.left() + NUMBER, rect.center().y),
        Align2::RIGHT_CENTER,
        number(hit.line),
        FontId::monospace(12.0),
        p.text_weak,
    );
    focus_ring(ui, &response, rect.shrink(3.0), p);
    let font = FontId::monospace(13.0);
    let room = rect.width() - NUMBER - 20.0;
    let fits = room / ui.fonts_mut(|f| f.glyph_width(&font, '0'));
    let (shown, mark) = near(hit, fits as usize);
    let mut line = LayoutJob::default();
    let plain = TextFormat::simple(font, p.text);
    let marked = TextFormat {
        background: if chosen { p.mark_current } else { p.mark },
        ..plain.clone()
    };
    line.append(&shown[..mark.start], 0.0, plain.clone());
    line.append(&shown[mark.clone()], 0.0, marked);
    line.append(&shown[mark.end..], 0.0, plain);
    line.wrap = TextWrapping {
        max_width: room,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let line = painter.layout_job(line);
    let at = pos2(rect.left() + NUMBER + 12.0, rect.center().y - line.size().y / 2.0);
    painter.galley(at, line, p.text);
    response
}
