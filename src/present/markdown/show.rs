//! How each line of a formatted document looks.

use super::blocks::{self, Kind, Line};
use super::lines::{LONGEST, Lines, text_of};
use super::para::Para;
use super::style::{self, Base, Text, body, code_fill};
use super::table::Tables;
use crate::present::{Action, Look, Part, Run, Shown, Source, SourceMap, Target};
use eframe::egui::text::LayoutJob;
use eframe::egui::{Align2, CornerRadius, FontId, Painter, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};
use std::ops::Range;

/// The space beside code in its box.
const CODE_PAD: f32 = 14.0;

type Paint = Box<dyn Fn(&Painter, Rect) + Send + Sync>;

pub struct Shower<'a> {
    pub lines: &'a Lines,
    pub tables: &'a mut Tables,
    /// The paragraph shown last, by its first line, as the next line is often part of it too.
    pub last: &'a mut Option<(usize, Para)>,
    pub source: &'a Source<'a>,
    pub look: &'a Look,
}

/// A map for a piece that shows nothing, with the caret at `at`.
fn nothing(at: usize) -> SourceMap {
    SourceMap::new(vec![Run {
        shown: 0,
        source: at,
        len: 0,
    }])
}

/// Characters that show as they are, from `at` on.
fn as_is(at: usize, len: usize) -> SourceMap {
    SourceMap::new(vec![Run {
        shown: 0,
        source: at,
        len,
    }])
}

impl Shower<'_> {
    pub fn show(mut self) -> Shown {
        let source = self.source;
        let line = self.lines.line(source.doc.text(), source.line);
        let left = self.left(&line);
        let mut shown = match line.kind {
            Kind::Blank => self.blank(&line, left),
            Kind::Paragraph => self.paragraph(&line, left),
            Kind::Heading(level) => self.heading(&line, level, left),
            Kind::Rule => self.rule(&line, left),
            Kind::FenceOpen | Kind::FenceClose | Kind::FrontEdge | Kind::Code | Kind::Front => self.code(&line, left),
            Kind::FenceAlone | Kind::Html | Kind::Definition => self.quiet(&line, left),
            Kind::TableHead | Kind::TableRow => self.row(&line, left),
            Kind::Underline(_) | Kind::TableRule => Shown {
                skip: true,
                ..Shown::default()
            },
        };
        self.add_marker(&line, left, &mut shown);
        self.add_quotes(&line, &mut shown);
        if source.line == 0 {
            push_down(&mut shown, (body(self.look.size) * 0.7).round());
        }
        shown
    }

    fn body(&self) -> f32 {
        body(self.look.size)
    }

    /// How far the text of the line is indented by the lists and quotes it is in.
    fn left(&self, line: &Line) -> f32 {
        let steps = line.after.containers().iter();
        steps.map(|c| if c.is_quote() { 1.1 } else { 1.65 }).sum::<f32>() * self.body()
    }

    /// How far the text would be indented by the quotes alone, with the lists around them.
    fn quotes_left(&self, line: &Line) -> f32 {
        let containers = line.after.containers();
        let quotes = containers.iter().rposition(|c| c.is_quote()).map_or(0, |last| last + 1);
        let steps = containers[..quotes].iter();
        steps.map(|c| if c.is_quote() { 1.1 } else { 1.65 }).sum::<f32>() * self.body()
    }

    /// The part of the text of the line that this piece shows, relative to the piece.
    fn text_here(&self, line: &Line) -> Range<usize> {
        let len = self.source.text.chars().count();
        if !self.source.starts_line {
            return 0..len;
        }
        let start = line.text.start.min(len);
        start..if len < LONGEST {
            line.text.end.clamp(start, len)
        } else {
            len
        }
    }

    /// The paragraph of this line, and the part of it that this piece shows.
    fn para(&mut self, line: &Line) -> (Para, Range<usize>) {
        let (source, here) = (self.source, self.text_here(line));
        let text = source.doc.text();
        if text.line(source.line).len_chars() >= LONGEST {
            let chars: Vec<char> = source.text.chars().collect();
            let para = Para::new(self.lines, &chars, here, source.start);
            let len = para.text.len();
            return (para, 0..len);
        }
        let first = self.lines.block(source.line).start;
        let para = match self.last.take_if(|(line, _)| *line == first) {
            Some((_, para)) if para.start() <= source.start + here.start => para,
            _ => Para::of_paragraph(self.lines, source.doc, source.line),
        };
        let range = para.index(source.start + here.start)..para.index(source.start + here.end);
        *self.last = Some((first, para.clone()));
        (para, range)
    }

    fn with(&self, text: Text, left: f32) -> Shown {
        let mut text = text;
        Shown {
            fills: std::mem::take(&mut text.fills),
            targets: std::mem::take(&mut text.targets),
            parts: vec![text.at(left)],
            ..Shown::default()
        }
    }

    fn paragraph(&mut self, line: &Line, left: f32) -> Shown {
        let (para, range) = self.para(line);
        // A line of `=` or `-` after a paragraph makes a heading of it.
        let end = self.lines.block(self.source.line).end;
        if let Kind::Underline(level) = self.lines.kind(end - 1) {
            return self.heading_of(&para, range, level, left);
        }
        let mut base = Base::text(self.look);
        let done = self.checked(line) == Some(true);
        if done || line.after.containers().iter().any(|c| c.is_quote()) {
            base = base.weak(self.look);
        }
        let width = self.look.width - left;
        let text = style::text(&para, range, base, self.look, width, self.source.start);
        self.with(text, left)
    }

    fn heading(&mut self, line: &Line, level: u8, left: f32) -> Shown {
        let chars: Vec<char> = self.source.text.chars().collect();
        let para = Para::new(self.lines, &chars, self.text_here(line), self.source.start);
        let all = 0..para.text.len();
        self.heading_of(&para, all, level, left)
    }

    fn heading_of(&self, para: &Para, range: Range<usize>, level: u8, left: f32) -> Shown {
        let base = Base::heading(self.look, level);
        let width = self.look.width - left;
        let text = style::text(para, range, base, self.look, width, self.source.start);
        // The space above depends on what is before the heading; a document can start with one.
        let above = match level {
            1 => 0.9,
            2 => 0.8,
            _ => 0.5,
        };
        let next = self.source.line + 1;
        let tight = !matches!(self.lines.kind(next), Kind::Blank | Kind::Underline(_)) && next < self.lines.len();
        Shown {
            above: if self.source.line == 0 {
                0.0
            } else {
                (above * self.body()).round()
            },
            below: (self.body() * if tight { 0.4 } else { 0.0 }).round(),
            ..self.with(text, left)
        }
    }

    /// An empty line. The first one after a paragraph is only a space between the two.
    fn blank(&self, line: &Line, left: f32) -> Shown {
        // Text typed on an empty line without spaces is no longer in the list above it.
        let is_inside = self.source.text.ends_with(' ');
        let left = if is_inside { left } else { self.quotes_left(line) };
        let mut base = Base::text(self.look);
        let at = self.source.line;
        let is_gap = self.is_gap(at);
        if is_gap {
            base.row = (self.body() * 0.75).round();
            base.size = base.row * 0.7;
        }
        // Spaces show, so the caret moves when they are typed.
        let here = self.text_here(line);
        let spaces: String = self.source.text.chars().skip(here.start).filter(|_| !is_gap).collect();
        let part = if spaces.is_empty() {
            Part {
                job: base.empty(),
                map: nothing(here.start),
                left,
            }
        } else {
            Part {
                job: base.plain(self.look, &spaces),
                map: as_is(here.start, spaces.chars().count()),
                left,
            }
        };
        Shown {
            parts: vec![part],
            skip: is_gap && self.is_passed(at),
            ..Shown::default()
        }
    }

    fn is_blank(&self, line: usize) -> bool {
        self.lines.kind(line) == Kind::Blank
    }

    fn is_gap(&self, line: usize) -> bool {
        let last = self.lines.len() - 1;
        let after_text = line > 0 && !self.is_blank(line - 1);
        let before_text = line > 1 && line < last && !self.is_blank(line + 1) && !self.is_blank(line - 2);
        line < last && (after_text || before_text)
    }

    /// True for a space that the caret goes over. It stops where there is no other way to get
    /// between two blocks, as after a table.
    fn is_passed(&self, line: usize) -> bool {
        let is_text = |line: usize| {
            matches!(
                self.lines.kind(line),
                Kind::Paragraph | Kind::Heading(_) | Kind::Underline(_)
            )
        };
        line > 0 && (self.is_blank(line - 1) || is_text(line - 1))
    }

    fn rule(&self, line: &Line, left: f32) -> Shown {
        let color = self.look.palette.border;
        let row = Base::text(self.look).row;
        Shown {
            parts: vec![Part {
                job: Base::text(self.look).empty(),
                map: nothing(line.text.start),
                left,
            }],
            backdrop: Some(Box::new(move |painter, rect| {
                let y = rect.bottom() - row / 2.0;
                painter.hline(rect.left() + left..=rect.right(), y, Stroke::new(1.5, color));
            })),
            says: "———".into(),
            ..Shown::default()
        }
    }

    /// Text that has a meaning in Markdown but no look of its own.
    fn quiet(&self, line: &Line, left: f32) -> Shown {
        let here = self.text_here(line);
        let text: String = self.source.text.chars().skip(here.start).collect();
        let base = Base::code(self.look).weak(self.look);
        let map = as_is(here.start, text.chars().count());
        let mut job = base.plain(self.look, &text);
        job.wrap.max_width = self.look.width - left;
        Shown {
            parts: vec![Part { job, map, left }],
            ..Shown::default()
        }
    }

    /// A line of a box with code, or one of its ends.
    fn code(&self, line: &Line, left: f32) -> Shown {
        let at = self.source.line;
        let is_edge = matches!(line.kind, Kind::FenceOpen | Kind::FenceClose | Kind::FrontEdge);
        let boxed = |line: usize| {
            matches!(
                self.lines.kind(line),
                Kind::FenceOpen | Kind::FenceClose | Kind::FrontEdge | Kind::Code | Kind::Front
            )
        };
        let ends = matches!(line.kind, Kind::FenceClose) || (line.kind == Kind::FrontEdge && at > 0);
        let starts = line.kind == Kind::FenceOpen || (line.kind == Kind::FrontEdge && at == 0);
        let first = starts || at == 0 || (!is_edge && !boxed(at - 1));
        let last = ends || (!is_edge && !boxed(at + 1));
        let pad = (self.body() * 0.6).round();
        let mut shown = if is_edge {
            self.code_edge(line, left, starts)
        } else {
            let here = self.text_here(line);
            let text: String = self.source.text.chars().skip(here.start).take(here.len()).collect();
            let mut base = Base::code(self.look);
            if line.kind == Kind::Front {
                base = base.weak(self.look);
            }
            let mut job: LayoutJob = base.plain(self.look, &text);
            job.wrap.max_width = self.look.width - left - 2.0 * CODE_PAD;
            Shown {
                parts: vec![Part {
                    job,
                    map: as_is(here.start, here.len()),
                    left: left + CODE_PAD,
                }],
                above: if first { pad } else { 0.0 },
                below: if last { pad } else { 0.0 },
                ..Shown::default()
            }
        };
        let color = code_fill(self.look);
        shown.backdrop = Some(Box::new(move |painter, rect| {
            let round = |on: bool| if on { 8 } else { 0 };
            let corners = CornerRadius {
                nw: round(first),
                ne: round(first),
                sw: round(last),
                se: round(last),
            };
            // The lines overlap a little, so no seam shows between them.
            let mut rect = rect.with_min_x(rect.left() + left);
            rect.max.y += if last { 0.0 } else { 0.5 };
            painter.rect_filled(rect, corners, color);
        }));
        shown
    }

    /// The end of a box with code. The first line shows the language, when it has one.
    fn code_edge(&self, line: &Line, left: f32, starts: bool) -> Shown {
        let pad = (self.body() * 0.6).round();
        let mut base = Base::code(self.look).weak(self.look);
        base.size *= 0.86;
        let (text, at) = (&line.text, self.source.line);
        if line.kind == Kind::FenceOpen && !text.is_empty() {
            let info: String = self.source.text.chars().skip(text.start).take(text.len()).collect();
            return Shown {
                parts: vec![Part {
                    job: base.plain(self.look, &info),
                    map: as_is(text.start, text.len()),
                    left: left + CODE_PAD,
                }],
                above: (pad * 0.6).round(),
                ..Shown::default()
            };
        }
        // Below the last block of the text, the caret can stand to go on after it.
        let is_end = !starts && at + 1 == self.lines.len();
        base.row = pad;
        base.size = pad * 0.7;
        Shown {
            parts: vec![Part {
                job: base.empty(),
                map: nothing(self.source.text.chars().count()),
                left: left + CODE_PAD,
            }],
            skip: !is_end,
            ..Shown::default()
        }
    }

    fn row(&mut self, line: &Line, left: f32) -> Shown {
        let source = self.source;
        let width = self.look.width - left;
        let chars = text_of(source.doc.text(), source.line);
        if chars.len() > crate::present::markdown::LONGEST_ROW || !source.starts_line {
            return self.quiet(line, left);
        }
        let table = self.tables.at(self.lines, source.doc, source.line, self.look, width);
        let is_head = line.kind == Kind::TableHead;
        let mut base = Base::text(self.look);
        base.bold = is_head;
        let mut shown = Shown {
            above: (self.body() * 0.35).round(),
            below: (self.body() * 0.35).round(),
            ..Shown::default()
        };
        let cells = blocks::cells(&chars, line.text.clone());
        for (cell, column) in cells.into_iter().zip(&table.columns) {
            let para = Para::new(self.lines, &chars, cell, source.start);
            let mut text = style::text(&para, 0..para.text.len(), base, self.look, column.width, source.start);
            let spare = column.width - style::width_of(&text, self.look);
            shown.columns.push(left + column.left);
            shown.fills.append(&mut text.fills);
            shown.targets.append(&mut text.targets);
            let shift = spare.max(0.0) * column.align.to_factor();
            shown.parts.push(text.at(left + column.left + shift));
        }
        let (right, border) = (left + table.width, self.look.palette.border);
        let strong = self.look.palette.text_weak.gamma_multiply(0.6);
        let is_last = self.lines.block(source.line).end == source.line + 1;
        shown.backdrop = Some(Box::new(move |painter, rect| {
            let line = |y: f32, stroke: Stroke| {
                painter.hline(rect.left() + left..=rect.left() + right, y, stroke);
            };
            if is_head {
                line(rect.bottom() - 0.5, Stroke::new(1.5, strong));
            } else if !is_last {
                line(rect.bottom() - 0.5, Stroke::new(1.0, border));
            }
        }));
        shown
    }

    /// Whether the check box of the item that starts here is checked.
    fn checked(&self, line: &Line) -> Option<bool> {
        let task = line.item.as_ref()?.task?;
        self.source.text.chars().nth(task).map(|c| c != ' ')
    }

    /// Draws the bullet, the number or the check box of an item that starts here.
    fn add_marker(&self, line: &Line, left: f32, shown: &mut Shown) {
        let (Some(item), true) = (&line.item, self.source.starts_line) else {
            return;
        };
        let containers = line.after.containers();
        let Some(container) = containers.last() else { return };
        let body = self.body();
        let middle = shown.above + Base::text(self.look).row / 2.0;
        let at = vec2(left - body * 0.85, middle);
        let paint = if let (Some(task), Some(done)) = (item.task, self.checked(line)) {
            shown.says = if done { "☑ " } else { "☐ " }.into();
            shown.targets.push(Target {
                range: line.text.start..line.text.start,
                action: Action::Check(task),
            });
            check_box(self.look, at, done)
        } else if container.is_numbered() {
            shown.says = container.number() + " ";
            let (text, color) = (container.number(), self.look.palette.text_weak);
            let font = FontId::proportional(body);
            let at = vec2(left - body * 0.45, middle);
            let paint: Paint = Box::new(move |painter, rect| {
                painter.text(rect.min + at, Align2::RIGHT_CENTER, &text, font.clone(), color);
            });
            paint
        } else {
            shown.says = "• ".into();
            let lists = containers.iter().filter(|c| !c.is_quote()).count();
            // The middle of the small letters is a little below the middle of the row.
            bullet(self.look, at + vec2(0.0, body * 0.09), lists)
        };
        join(shown, paint);
    }

    /// Draws the bars beside a quote.
    fn add_quotes(&self, line: &Line, shown: &mut Shown) {
        let body = self.body();
        let mut left = 0.0;
        for container in line.after.containers() {
            if container.is_quote() {
                let color = self.look.palette.border;
                let paint: Paint = Box::new(move |painter, rect| {
                    let bar = Rect::from_min_max(
                        pos2(rect.left() + left, rect.top()),
                        pos2(rect.left() + left + 3.0, rect.bottom() + 0.5),
                    );
                    painter.rect_filled(bar, 0.0, color);
                });
                join(shown, paint);
            }
            left += body * if container.is_quote() { 1.1 } else { 1.65 };
        }
    }
}

/// Leaves space above the piece, and above what is drawn behind it.
fn push_down(shown: &mut Shown, by: f32) {
    shown.above += by;
    if let Some(paint) = shown.backdrop.take() {
        shown.backdrop = Some(Box::new(move |painter, rect| {
            paint(painter, rect.with_min_y(rect.top() + by))
        }));
    }
}

/// Draws one more thing behind the text.
fn join(shown: &mut Shown, paint: Paint) {
    shown.backdrop = Some(match shown.backdrop.take() {
        None => paint,
        Some(first) => Box::new(move |painter, rect| {
            first(painter, rect);
            paint(painter, rect);
        }),
    });
}

/// A disc, a circle, or a square, by how deep the list is.
fn bullet(look: &Look, at: Vec2, depth: usize) -> Paint {
    let (size, color) = (body(look.size), look.palette.text_weak);
    Box::new(move |painter, rect| {
        let center = rect.min + at;
        let stroke = Stroke::new(size * 0.075, color);
        match depth {
            1 => painter.circle_filled(center, size * 0.17, color),
            2 => painter.circle_stroke(center, size * 0.155, stroke),
            _ => painter.rect_filled(Rect::from_center_size(center, Vec2::splat(size * 0.29)), 0.0, color),
        };
    })
}

/// The rectangle of a check box around its middle.
pub fn check_rect(size: f32, center: eframe::egui::Pos2) -> Rect {
    Rect::from_center_size(center, Vec2::splat((size * 0.95).round()))
}

fn check_box(look: &Look, at: Vec2, done: bool) -> Paint {
    let (size, p) = (body(look.size), look.palette);
    Box::new(move |painter, rect| {
        let square = check_rect(size, rect.min + at);
        let corners = CornerRadius::same(3);
        if !done {
            let stroke = Stroke::new(1.3, p.text_weak);
            painter.rect_stroke(square, corners, stroke, StrokeKind::Inside);
            return;
        }
        painter.rect_filled(square, corners, p.accent);
        let place = |x: f32, y: f32| square.min + vec2(x, y) * square.width();
        let check = vec![place(0.24, 0.53), place(0.43, 0.71), place(0.77, 0.31)];
        painter.add(Shape::line(
            check,
            Stroke::new(size * 0.11, eframe::egui::Color32::WHITE),
        ));
    })
}
