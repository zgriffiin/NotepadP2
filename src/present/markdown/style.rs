//! The type of the formatted view: sizes, spaces and colors.

use super::inline::Kind;
use super::para::Para;
use crate::present::{Action, Fill, Look, Part, Run, SourceMap, Target};
use crate::theme::{self, BOLD, BOLD_ITALIC, ITALIC, TEXT_CODE, TEXT_CODE_BOLD};
use eframe::egui::text::LayoutJob;
use eframe::egui::{Color32, FontFamily, FontId, Stroke, TextFormat};
use std::ops::Range;

/// The sign before the text that stands for a picture (Segoe Fluent Icons).
const PICTURE: &str = "\u{E8B9}";

const BOLD_TEXT: u8 = 1;
const ITALIC_TEXT: u8 = 2;
const STRUCK: u8 = 4;
const CODE: u8 = 8;
const LINK: u8 = 16;
const QUIET: u8 = 32;
const HIDDEN: u8 = 64;
const PICTURE_START: u8 = 128;

/// The size of body text for a text size of the app.
pub fn body(size: f32) -> f32 {
    size * 8.0 / 7.0
}

/// How the text of one paragraph, heading or cell looks before its spans count.
#[derive(Clone, Copy)]
pub struct Base {
    pub size: f32,
    pub row: f32,
    pub bold: bool,
    pub color: Color32,
}

impl Base {
    pub fn text(look: &Look) -> Self {
        let size = body(look.size);
        Self {
            size,
            row: (size * 1.6).round(),
            bold: false,
            color: look.palette.text,
        }
    }

    pub fn heading(look: &Look, level: u8) -> Self {
        let size = match level {
            1 => 1.8,
            2 => 1.42,
            3 => 1.18,
            4 | 5 => 1.02,
            _ => 0.92,
        } * body(look.size);
        Self {
            size,
            row: (size * 1.35).round(),
            bold: true,
            color: if level > 4 {
                look.palette.text_weak
            } else {
                look.palette.text
            },
        }
    }

    /// Lines of code, and text that is shown as it is in the file.
    pub fn code(look: &Look) -> Self {
        let size = body(look.size) * 0.875;
        Self {
            size,
            row: (size * 1.5).round(),
            bold: false,
            color: look.palette.text,
        }
    }

    pub fn weak(self, look: &Look) -> Self {
        Self {
            color: look.palette.text_weak,
            ..self
        }
    }

    fn format(&self, look: &Look, marks: u8) -> TextFormat {
        let has = |mark: u8| marks & mark != 0;
        let bold = self.bold || has(BOLD_TEXT);
        let named = |name: &str| FontFamily::Name(name.into());
        let family = match (has(CODE | QUIET), bold, has(ITALIC_TEXT)) {
            (true, true, _) => named(TEXT_CODE_BOLD),
            (true, false, _) => named(TEXT_CODE),
            (false, true, true) => named(BOLD_ITALIC),
            (false, true, false) => named(BOLD),
            (false, false, true) => named(ITALIC),
            (false, false, false) => FontFamily::Proportional,
        };
        let color = if has(LINK) {
            link_color(look)
        } else if has(QUIET | STRUCK) {
            look.palette.text_weak
        } else {
            self.color
        };
        TextFormat {
            // Consolas looks larger than Segoe UI of the same size.
            font_id: FontId::new(self.size * if has(CODE | QUIET) { 0.9 } else { 1.0 }, family),
            line_height: Some(self.row),
            strikethrough: if has(STRUCK) {
                Stroke::new(1.0, color)
            } else {
                Stroke::NONE
            },
            color,
            ..TextFormat::default()
        }
    }

    /// Text that is shown as it is, in the font for code.
    pub fn plain(&self, look: &Look, text: &str) -> LayoutJob {
        let format = TextFormat {
            font_id: FontId::monospace(self.size),
            color: self.color,
            line_height: Some(self.row),
            ..TextFormat::default()
        };
        let mut job = LayoutJob::single_section(text.to_owned(), format);
        job.wrap.max_width = look.width;
        job
    }

    /// Room for the caret where no text is shown.
    pub fn empty(&self) -> LayoutJob {
        LayoutJob::single_section(
            String::new(),
            TextFormat {
                font_id: FontId::proportional(self.size),
                line_height: Some(self.row),
                ..TextFormat::default()
            },
        )
    }
}

fn link_color(look: &Look) -> Color32 {
    if look.dark {
        Color32::from_rgb(122, 172, 255)
    } else {
        look.palette.accent_hover
    }
}

/// The part of a paragraph that a piece shows.
#[derive(Default)]
pub struct Text {
    pub job: LayoutJob,
    pub map: SourceMap,
    pub fills: Vec<Fill>,
    pub targets: Vec<Target>,
}

impl Text {
    pub fn at(self, left: f32) -> Part {
        Part {
            job: self.job,
            map: self.map,
            left,
        }
    }
}

/// Places in the document that count for how a piece looks.
#[derive(Clone, Copy)]
pub struct Places {
    /// Where the piece starts.
    pub start: usize,
    pub caret: usize,
}

/// The two or more spaces that break a line are a sign too, but not while they are typed.
fn breaks(para: &Para, caret: usize) -> impl Iterator<Item = Range<usize>> {
    let ends = (0..para.text.len()).filter(|&i| para.text[i] == '\n');
    let spaces = ends.map(|end| end - para.text[..end].iter().rev().take_while(|c| **c == ' ').count()..end);
    spaces.filter(move |s| s.len() > 1 && !(para.at[s.start] < caret && caret <= para.at[s.end]))
}

/// What counts for each character of a paragraph.
fn marks(para: &Para, caret: usize) -> Vec<u8> {
    let mut marks = vec![0; para.text.len()];
    let mut set = |range: Range<usize>, mark: u8| marks[range].iter_mut().for_each(|m| *m |= mark);
    for span in &para.spans {
        set(span.open.clone(), HIDDEN);
        set(span.close.clone(), HIDDEN);
        set(
            span.inside(),
            match span.kind {
                Kind::Strong => BOLD_TEXT,
                Kind::Emphasis => ITALIC_TEXT,
                Kind::Strike => STRUCK,
                Kind::Code => CODE,
                Kind::Link(_) | Kind::Address(_) | Kind::Image(_) => LINK,
                Kind::Escaped => 0,
                Kind::Quiet => QUIET,
            },
        );
    }
    for spaces in breaks(para, caret) {
        marks[spaces].iter_mut().for_each(|m| *m |= HIDDEN);
    }
    // Links and pictures without a text show their address, so there is something to see.
    for span in &para.spans {
        let shown = match span.kind {
            Kind::Link(_) | Kind::Image(_) if span.inside().is_empty() && span.close.len() > 3 => {
                super::inline::file_name(&para.text, span.close.start + 2..span.close.end - 1)
            }
            _ => span.inside(),
        };
        if span.inside().is_empty() {
            marks[shown.clone()].iter_mut().for_each(|m| *m = LINK);
        }
        if matches!(span.kind, Kind::Image(_)) && !shown.is_empty() {
            marks[shown.start] |= PICTURE_START;
        }
    }
    marks
}

/// Lays out the characters `range` of a paragraph.
pub fn text(para: &Para, range: Range<usize>, base: Base, look: &Look, width: f32, places: Places) -> Text {
    let marks = marks(para, places.caret);
    let start = places.start;
    let mut shown = Text::default();
    shown.job.wrap.max_width = width;
    let mut runs: Vec<Run> = Vec::new();
    let mut chars = 0;
    let mut at = range.start;
    while at < range.end {
        let mark = marks[at];
        let same = |i: &usize| {
            marks[*i] & !PICTURE_START == mark & !PICTURE_START && (*i == at || marks[*i] & PICTURE_START == 0)
        };
        let end = at + (at..range.end).take_while(same).count();
        if mark & HIDDEN == 0 {
            let mut space = 0.0;
            if mark & PICTURE_START != 0 {
                let mut icon = base.format(look, LINK);
                icon.font_id = theme::icons(base.size * 0.95);
                space = base.size * 0.35;
                shown.job.append(PICTURE, 0.0, icon);
                chars += 1;
            }
            let piece: String = para.text[at..end].iter().collect();
            shown.job.append(&piece, space, base.format(look, mark));
            runs.push(Run {
                shown: chars,
                source: para.at[at] - start,
                len: end - at,
            });
            chars += end - at;
        }
        at = end;
    }
    if runs.is_empty() {
        // The caret stands after what is hidden.
        let source = para.at[range.end] - start;
        shown.job = base.empty();
        runs.push(Run {
            shown: 0,
            source,
            len: 0,
        });
    }
    shown.map = SourceMap::new(runs);
    add_spans(&mut shown, para, &range, look, start);
    shown
}

/// Adds what is behind the text, and what it does when it is clicked.
fn add_spans(shown: &mut Text, para: &Para, range: &Range<usize>, look: &Look, start: usize) {
    for span in &para.spans {
        let whole = span.whole();
        let (from, to) = (whole.start.max(range.start), whole.end.min(range.end));
        if from >= to {
            continue;
        }
        let source = para.at[from] - start..para.at[to] - start;
        match &span.kind {
            Kind::Code => shown.fills.push(Fill {
                range: source,
                color: code_fill(look),
                is_line: false,
            }),
            Kind::Link(url) | Kind::Address(url) | Kind::Image(url) => {
                // Color alone would not tell a link from the text around it.
                shown.fills.push(Fill {
                    range: source.clone(),
                    color: link_color(look).gamma_multiply(0.6),
                    is_line: true,
                });
                shown.targets.push(Target {
                    range: source,
                    action: Action::Open(url.clone()),
                });
            }
            _ => {}
        }
    }
}

/// Behind code, inside text and in blocks.
pub fn code_fill(look: &Look) -> Color32 {
    look.palette.bg
}

/// The width of text on one row and that of its longest word, about as they are laid out.
pub fn widths_of(text: &Text, look: &Look) -> (f32, f32) {
    let (mut all, mut word, mut longest) = (0.0_f32, 0.0_f32, 0.0_f32);
    look.ctx.fonts_mut(|fonts| {
        for section in &text.job.sections {
            let format = &section.format;
            for c in text.job.text[section.byte_range.start.0..section.byte_range.end.0].chars() {
                let width = fonts.glyph_width(&format.font_id, c) + format.extra_letter_spacing;
                all += width;
                word = if c.is_whitespace() { 0.0 } else { word + width };
                longest = longest.max(word);
            }
        }
    });
    (all.ceil() + 2.0, longest.ceil() + 2.0)
}
