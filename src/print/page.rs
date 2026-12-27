//! What stands on a page, as text and simple forms, made from the shapes that egui would draw.

use crate::theme;
use eframe::egui::epaint::text::Glyph;
use eframe::egui::epaint::{ClippedShape, TextShape};
use eframe::egui::text::{LayoutJob, LayoutSection};
use eframe::egui::{Color32, FontFamily, FontId, Pos2, Rect, Shape, Stroke, pos2, vec2};

/// A page, in points of 1/72 inch from the top left corner of the sheet.
#[derive(Clone, Debug)]
pub struct Page {
    /// From 1.
    pub number: usize,
    /// What to draw, in this order.
    pub inks: Vec<Ink>,
}

#[derive(Clone, Debug)]
pub enum Ink {
    Text(Text),
    /// A transparent `fill` or an empty `line` is not drawn.
    Rect {
        rect: Rect,
        corner: f32,
        fill: Color32,
        line: Stroke,
    },
    Circle {
        center: Pos2,
        radius: f32,
        fill: Color32,
        line: Stroke,
    },
    Line {
        points: Vec<Pos2>,
        line: Stroke,
    },
}

/// Text on one row in one font and color.
#[derive(Clone, Debug)]
pub struct Text {
    pub text: String,
    /// Where it starts, on the line that the letters stand on.
    pub at: Pos2,
    /// How far from the start each character ends.
    pub ends: Vec<f32>,
    pub font: FontId,
    pub color: Color32,
}

/// Turns the shapes of a page into what a printer draws. Only what is in the clip rectangle of
/// a shape is taken: of text, the characters whose middle is in it.
pub fn inks(shapes: Vec<ClippedShape>) -> Vec<Ink> {
    let mut inks = Vec::new();
    for ClippedShape { clip_rect, shape, .. } in shapes {
        add(&shape, clip_rect, &mut inks);
    }
    inks
}

fn add(shape: &Shape, clip: Rect, inks: &mut Vec<Ink>) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|shape| add(shape, clip, inks)),
        Shape::Text(text) => add_text(text, clip, inks),
        Shape::Rect(shape) => {
            let rect = shape.rect.intersect(clip);
            if rect.is_positive() {
                let (top, bottom) = (shape.corner_radius.nw, shape.corner_radius.sw);
                let corner = f32::from(top.max(bottom));
                inks.push(Ink::Rect {
                    rect,
                    corner,
                    fill: on_white(shape.fill),
                    line: line(shape.stroke),
                });
                // The first and the last row of a box with code are only round at one end.
                let middle = corner.min(rect.height() / 2.0);
                if top < bottom {
                    add_bar(rect.with_max_y(rect.bottom() - middle), shape.fill, inks);
                } else if bottom < top {
                    add_bar(rect.with_min_y(rect.top() + middle), shape.fill, inks);
                }
            }
        }
        // All lines between two points are level or upright.
        Shape::LineSegment { points, stroke } => {
            let half = stroke.width / 2.0;
            let mut rect = Rect::from_two_pos(points[0], points[1]);
            rect = if rect.height() < rect.width() {
                rect.expand2(vec2(0.0, half))
            } else {
                rect.expand2(vec2(half, 0.0))
            };
            add_bar(rect.intersect(clip), stroke.color, inks);
        }
        Shape::Circle(circle) if clip.contains(circle.center) => inks.push(Ink::Circle {
            center: circle.center,
            radius: circle.radius,
            fill: on_white(circle.fill),
            line: line(circle.stroke),
        }),
        Shape::Path(path) if clip.contains(Rect::from_points(&path.points).center()) => {
            let color = match &path.stroke.color {
                eframe::egui::epaint::ColorMode::Solid(color) => *color,
                eframe::egui::epaint::ColorMode::UV(_) => Color32::BLACK,
            };
            inks.push(Ink::Line {
                points: path.points.clone(),
                line: line(Stroke::new(path.stroke.width, color)),
            });
        }
        // The presenters draw nothing else.
        _ => {}
    }
}

/// A filled rectangle without a line around it.
fn add_bar(rect: Rect, color: Color32, inks: &mut Vec<Ink>) {
    if rect.is_positive() {
        inks.push(Ink::Rect {
            rect,
            corner: 0.0,
            fill: on_white(color),
            line: Stroke::NONE,
        });
    }
}

fn line(stroke: Stroke) -> Stroke {
    Stroke::new(stroke.width, on_white(stroke.color))
}

/// The color that a see-through color has on white paper. One that is not seen stays so.
fn on_white(color: Color32) -> Color32 {
    let [r, g, b, a] = color.to_array();
    if a == 0 {
        return Color32::TRANSPARENT;
    }
    let mix = |part: u8| part.saturating_add(255 - a);
    Color32::from_rgb(mix(r), mix(g), mix(b))
}

fn add_text(shape: &TextShape, clip: Rect, inks: &mut Vec<Ink>) {
    let job = &shape.galley.job;
    let mut chars = job.text.char_indices();
    for row in &shape.galley.rows {
        let origin = shape.pos + row.pos.to_vec2();
        let is_in = clip.y_range().contains(origin.y + row.size.y / 2.0);
        // The text being put together, and its section.
        let mut run: Option<(Text, &LayoutSection)> = None;
        for glyph in &row.glyphs {
            let Some((byte, c)) = chars.next() else { break };
            // The sign at the end of a name that is too long is not in the text of the job. For
            // all others the text counts, because an accent has the letter before it as its `chr`.
            let c = if glyph.chr == '…' { '…' } else { c };
            let x = origin.x + glyph.pos.x;
            if !is_in || !clip.x_range().contains(x + glyph.advance_width / 2.0) || is_joined(glyph) {
                continue;
            }
            let Some(section) = section_at(job, byte) else { continue };
            let y = origin.y + baseline(glyph) + lowered(&section.format.font_id);
            let goes_on = |(text, s): &(Text, &LayoutSection)| {
                let end = text.at.x + text.ends.last().copied().unwrap_or_default();
                std::ptr::eq(*s, section) && (x - end).abs() < 1.0
            };
            if !run.as_ref().is_some_and(goes_on) {
                finish(run.take(), inks);
            }
            let (text, _) = run.get_or_insert_with(|| {
                let start = Text {
                    text: String::new(),
                    at: pos2(x, y),
                    ends: Vec::new(),
                    font: section.format.font_id.clone(),
                    color: on_white(if section.format.color == Color32::PLACEHOLDER {
                        shape.fallback_color
                    } else {
                        section.format.color
                    }),
                };
                (start, section)
            });
            text.text.push(if c == '\t' { ' ' } else { c });
            // The widths are exact, but the places of the glyphs are rounded to pixels.
            let start = text.ends.last().copied().unwrap_or_default();
            text.ends.push(start + glyph.advance_width);
        }
        finish(run, inks);
        if row.ends_with_newline {
            chars.next();
        }
    }
}

/// Where the letters of the font stand in the row. For a character that comes from another font,
/// egui centers the two fonts, but on paper all characters stand on one line.
fn baseline(glyph: &Glyph) -> f32 {
    let centered = glyph.font_face_ascent + 0.5 * (glyph.font_height - glyph.font_face_height);
    glyph.pos.y - centered + glyph.font_ascent
}

/// True for the second and later signs of an emoji that is made of several. On paper, the first
/// one stands for all of them.
fn is_joined(glyph: &Glyph) -> bool {
    glyph.advance_width == 0.0 && matches!(glyph.chr, '\u{2600}'..='\u{27BF}' | '\u{1F000}'..='\u{1FBFF}')
}

fn finish(run: Option<(Text, &LayoutSection)>, inks: &mut Vec<Ink>) {
    let Some((text, section)) = run else { return };
    let through = section.format.strikethrough;
    if !through.is_empty() {
        let y = text.at.y - text.font.size * 0.27;
        let width = text.ends.last().copied().unwrap_or_default();
        let bar = Rect::from_min_size(pos2(text.at.x, y), vec2(width, through.width * 0.7));
        add_bar(bar, through.color, inks);
    }
    if !text.text.is_empty() {
        inks.push(Ink::Text(text));
    }
}

fn section_at(job: &LayoutJob, byte: usize) -> Option<&LayoutSection> {
    let after = job.sections.partition_point(|s| s.byte_range.start.0 <= byte);
    job.sections.get(after.checked_sub(1)?)
}

/// How much lower this font goes, so that code inside other text stands on the same line as that
/// text. A row centers the height of each font, and the letters of Consolas are lower than
/// those of Segoe UI.
fn lowered(font: &FontId) -> f32 {
    let is_text_code = |name: &str| matches!(name, theme::TEXT_CODE | theme::TEXT_CODE_BOLD);
    match &font.family {
        FontFamily::Name(name) if is_text_code(name) => font.size * 0.3,
        _ => 0.0,
    }
}
