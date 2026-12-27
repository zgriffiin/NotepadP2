//! One piece of text, laid out: where its characters are on screen.

use super::{motion, rows};
use crate::present::{Action, Backdrop, Fill, Look, Presenter, Side, Source, SourceMap, Target};
use eframe::egui::text::{CCursor, CharIndex};
use eframe::egui::{Color32, Galley, Painter, Pos2, Rect, Ui, Vec2, pos2, vec2};
use std::ops::Range;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

pub struct Laid {
    parts: Vec<LaidPart>,
    pub height: f32,
    pub width: f32,
    pub backdrop: Option<Backdrop>,
    pub fills: Vec<Fill>,
    /// The caret goes over the piece.
    pub skip: bool,
    /// It stays on one page with what follows it.
    pub keep: bool,
    targets: Vec<Target>,
    /// Where the room of each part starts, when it is wider than its text.
    columns: Vec<f32>,
    says: String,
    above: f32,
}

struct LaidPart {
    galley: Arc<Galley>,
    map: SourceMap,
    left: f32,
    /// How many characters are shown.
    len: usize,
}

/// A place between two shown characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Spot {
    part: usize,
    shown: usize,
}

impl Laid {
    pub fn new(ui: &Ui, presenter: &mut dyn Presenter, source: &Source<'_>, look: &Look) -> Self {
        let shown = presenter.show(source, look);
        let breaks = if shown.parts.len() == 1 { &shown.breaks[..] } else { &[] };
        let parts: Vec<LaidPart> = shown
            .parts
            .into_iter()
            .map(|part| LaidPart {
                len: part.job.text.chars().count(),
                galley: rows::lay_out(ui, part.job, breaks),
                map: part.map,
                left: part.left,
            })
            .collect();
        let tallest = parts.iter().map(|p| p.galley.size().y).fold(0.0, f32::max);
        let width = parts.iter().map(|p| p.left + p.galley.size().x).fold(0.0, f32::max);
        Self {
            height: shown.above + tallest + shown.below,
            width,
            above: shown.above,
            backdrop: shown.backdrop,
            fills: shown.fills,
            skip: shown.skip,
            keep: shown.keep,
            targets: shown.targets,
            columns: shown.columns,
            says: shown.says,
            parts,
        }
    }

    /// The shown text, with a tab between parts. Signs from the icon font have no text.
    pub fn text(&self) -> String {
        let texts: Vec<&str> = self.parts.iter().map(|p| p.galley.text()).collect();
        let text = self.says.clone() + &texts.join("\t");
        text.replace(|c| matches!(c, '\u{E000}'..='\u{F8FF}'), "")
    }

    pub fn paint(&self, painter: &Painter, origin: Pos2) {
        for part in &self.parts {
            let at = origin + vec2(part.left, self.above);
            painter.galley(at, part.galley.clone(), Color32::PLACEHOLDER);
        }
    }

    /// True for several texts side by side.
    pub fn is_table_row(&self) -> bool {
        self.parts.len() > 1
    }

    /// The rows of text of all parts, relative to the piece.
    fn rows(&self) -> impl Iterator<Item = Rect> {
        let rows = self.parts.iter().flat_map(|part| &part.galley.rows);
        rows.map(|row| row.rect().translate(vec2(0.0, self.above)))
    }

    /// Where the first row that ends below `y` ends.
    pub fn row_end(&self, y: f32) -> f32 {
        let ends = self.rows().map(|row| row.bottom()).filter(|end| *end > y + 0.01);
        ends.fold(self.height, f32::min)
    }

    /// The lowest place, at or above `y`, that is not in the middle of a row of text.
    pub fn between_rows(&self, y: f32) -> f32 {
        let mut rows: Vec<Rect> = self.rows().collect();
        rows.sort_by(|a, b| b.bottom().total_cmp(&a.bottom()));
        let above = |y: f32, row: &Rect| {
            if row.top() < y && y < row.bottom() {
                row.top()
            } else {
                y
            }
        };
        rows.iter().fold(y, above)
    }

    /// The caret for the source position `at`, relative to the piece.
    pub fn caret(&self, at: usize) -> Rect {
        let spot = self.spot(at);
        let Some(part) = self.parts.get(spot.part) else {
            return Rect::from_min_size(Pos2::ZERO, vec2(0.0, self.height));
        };
        let cursor = CCursor {
            index: CharIndex(spot.shown),
            prefer_next_row: true,
        };
        part.galley
            .pos_from_cursor(cursor)
            .translate(vec2(part.left, self.above))
    }

    /// The source position nearest to `pos`, which is relative to the piece.
    pub fn hit(&self, pos: Pos2) -> usize {
        let left = |(index, part): &(usize, &LaidPart)| self.columns.get(*index).copied().unwrap_or(part.left);
        let part = self.parts.iter().enumerate().rev().find(|p| left(p) <= pos.x);
        let Some(part) = part.map(|(_, part)| part).or(self.parts.first()) else {
            return 0;
        };
        // Above and below the text count as its first and last row.
        let mut inside: Vec2 = pos - pos2(part.left, self.above);
        inside.y = inside.y.min(part.galley.size().y - 1.0).max(1.0);
        let cursor = part.galley.cursor_from_pos(inside);
        let mut shown = cursor.index.0.min(part.len);
        // The end of a wrapped row is also the start of the next one, where the caret would
        // show. The place before the last character keeps it on the row that was asked for.
        let row = part.galley.layout_from_cursor(cursor).row;
        if !cursor.prefer_next_row && row + 1 < part.galley.rows.len() {
            shown = shown.saturating_sub(1);
        }
        // Text typed at the end of bold text is bold too, so the caret stays inside.
        part.map.to_source(shown, Side::Before)
    }

    /// The source position of the first shown character.
    pub fn start(&self) -> usize {
        self.parts.first().map_or(0, |p| p.map.to_source(0, Side::Before))
    }

    /// What a click on `pos` does, other than placing the caret.
    pub fn action(&self, pos: Pos2) -> Option<&Action> {
        let target = self.targets.iter().find(|target| match target.action {
            Action::Open(_) => self.rects(&target.range).iter().any(|r| r.contains(pos)),
            Action::Check(_) => {
                let row = self.caret(target.range.start);
                let box_width = row.height() * 1.4;
                (row.left() - box_width..row.left() - 4.0).contains(&pos.x) && row.y_range().contains(pos.y)
            }
        });
        target.map(|t| &t.action)
    }

    /// The address of the link at the source position `at`.
    pub fn address(&self, at: usize) -> Option<&str> {
        self.targets.iter().find_map(|target| match &target.action {
            Action::Open(address) if target.range.start <= at && at <= target.range.end => Some(&**address),
            _ => None,
        })
    }

    /// The link that `range` is a part of.
    pub fn link_around(&self, range: &Range<usize>) -> Option<&Range<usize>> {
        self.targets.iter().find_map(|target| match &target.action {
            Action::Open(_) if target.range.start <= range.start && range.end <= target.range.end => {
                Some(&target.range)
            }
            _ => None,
        })
    }

    /// All that is not shown around `range`, in a piece of `len` characters.
    pub fn unseen_around(&self, range: &Range<usize>, len: usize) -> Range<usize> {
        let starts = |part: &&LaidPart| part.map.to_source(0, Side::After) <= range.start;
        let part = self.parts.iter().rev().find(starts).or(self.parts.first());
        let Some(part) = part.filter(|part| part.len > 0) else {
            return 0..len;
        };
        let shown = part.map.to_shown(range.start).min(part.len);
        let before = match shown {
            0 => 0,
            _ => part.map.to_source(shown, Side::Before),
        };
        let link_end = self.link_around(range).map_or(len, |link| link.end);
        let after = if shown == part.len {
            link_end
        } else {
            part.map.to_source(shown, Side::After)
        };
        before.min(range.start)..after.max(range.end)
    }

    /// The left and the right edge of the room of the part that shows `at`.
    pub fn room(&self, at: usize) -> (f32, f32) {
        let part = self.spot(at).part;
        let left = self.columns.get(part).copied().unwrap_or(0.0);
        (
            left,
            self.columns.get(part + 1).map_or(f32::INFINITY, |next| next - 1.0),
        )
    }

    /// True when the shown text is just the text of the document.
    pub fn is_whole(&self) -> bool {
        self.parts.iter().all(|p| p.map.is_whole())
    }

    /// The source position after the shown character that follows `at`; `None` at the end.
    pub fn next(&self, at: usize) -> Option<usize> {
        let spot = self.spot(at);
        let part = self.parts.get(spot.part)?;
        let text = part.galley.text();
        let mut shown = spot.shown;
        for next in text[byte_of(text, shown)..].graphemes(true) {
            shown += next.chars().count();
            // A sign that is only shown has no place in the source.
            let to = part.map.to_source(shown, Side::Before);
            if to > at {
                return Some(to);
            }
        }
        let next = self.parts.get(spot.part + 1)?;
        Some(next.map.to_source(0, Side::Before))
    }

    /// The source position before the shown character that comes before `at`; `None` at the start.
    pub fn prev(&self, at: usize) -> Option<usize> {
        let spot = self.spot(at);
        let part = self.parts.get(spot.part)?;
        let text = part.galley.text();
        let mut shown = spot.shown;
        for before in text[..byte_of(text, shown)].graphemes(true).rev() {
            shown -= before.chars().count();
            let to = part.map.to_source(shown, Side::After);
            if to < at {
                return Some(to);
            }
        }
        let before = &self.parts[spot.part.checked_sub(1)?];
        Some(before.map.to_source(before.len, Side::Before))
    }

    /// The source position of the next word in the shown text, or of the one before; `None` at
    /// the end of a part.
    pub fn word(&self, at: usize, forward: bool) -> Option<usize> {
        let spot = self.spot(at);
        let part = self.parts.get(spot.part)?;
        let text: Vec<char> = part.galley.text().chars().collect();
        let to = if forward {
            part.map.to_source(
                motion::word_len(text[spot.shown..].iter().copied()) + spot.shown,
                Side::Before,
            )
        } else {
            let len = motion::word_len_before(text[..spot.shown].iter().rev().copied());
            part.map.to_source(spot.shown - len, Side::After)
        };
        let moved = if forward { to > at } else { to < at };
        moved.then_some(to)
    }

    /// The source characters of the word, or the run of signs, that is shown around `at`.
    pub fn word_around(&self, at: usize) -> Range<usize> {
        let spot = self.spot(at);
        let Some(part) = self.parts.get(spot.part) else {
            return at..at;
        };
        let text: Vec<char> = part.galley.text().chars().collect();
        let word = motion::around(&text, spot.shown);
        if word.is_empty() {
            return at..at;
        }
        part.map.to_source(word.start, Side::After)..part.map.to_source(word.end, Side::Before)
    }

    /// The source position after the last shown character.
    pub fn end(&self) -> usize {
        self.parts.last().map_or(0, |p| p.map.to_source(p.len, Side::Before))
    }

    /// Where the text with the source position `at` starts and ends.
    pub fn text_rows(&self, at: usize) -> std::ops::RangeInclusive<f32> {
        let part = self.parts.get(self.spot(at).part);
        self.above..=self.above + part.map_or(0.0, |p| p.galley.size().y)
    }

    /// The rectangles around the source characters `range`, relative to the piece.
    pub fn rects(&self, range: &Range<usize>) -> Vec<Rect> {
        let mut rects = Vec::new();
        for part in &self.parts {
            let (from, to) = (part.map.to_shown(range.start), part.map.to_shown(range.end));
            let mut row_start = 0;
            for row in &part.galley.rows {
                let row_len = row.char_count_excluding_newline().0;
                let (a, b) = (from.max(row_start), to.min(row_start + row_len));
                if a < b {
                    let x = |char: usize| part.left + row.pos.x + row.x_offset(CharIndex(char - row_start));
                    rects.push(Rect::from_min_max(
                        pos2(x(a), self.above + row.min_y()),
                        pos2(x(b), self.above + row.max_y()),
                    ));
                }
                row_start += row.char_count_including_newline().0;
            }
        }
        rects
    }

    /// The part that shows the source position `at`, and where in it.
    fn spot(&self, at: usize) -> Spot {
        let holds = |p: &LaidPart| at <= p.map.to_source(p.len, Side::Before);
        let part = self
            .parts
            .iter()
            .position(holds)
            .unwrap_or(self.parts.len().saturating_sub(1));
        let shown = self.parts.get(part).map_or(0, |p| p.map.to_shown(at).min(p.len));
        Spot { part, shown }
    }
}

fn byte_of(text: &str, char: usize) -> usize {
    text.char_indices().nth(char).map_or(text.len(), |(byte, _)| byte)
}
