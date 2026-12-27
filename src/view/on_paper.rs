//! Shows a text on pages of paper, piece after piece, as the view shows it on screen. Nothing is
//! collapsed or marked there.

use super::index::{At, Estimate, Index};
use super::laid::Laid;
use super::{Placed, lay_out, paint};
use crate::doc::{Change, Document};
use crate::present::{Kind, Look, Presenter};
use eframe::egui::{Rect, Ui, vec2};
use std::ops::Range;
use std::sync::Arc;

/// How many rows of text need room below a heading, so that it is not the last on a page.
const BELOW_HEADING: f32 = 4.0;

pub struct OnPaper {
    doc: Document,
    presenter: Box<dyn Presenter>,
    index: Index,
    look: Look,
    /// The characters to show.
    range: Range<usize>,
    /// The piece to go on with, and how much of its height is on the pages before.
    next: Option<(At, f32)>,
}

/// The part of a piece that shows.
struct Part {
    /// From where to where in the height of the piece.
    top: f32,
    bottom: f32,
    /// The rectangles around the characters, when they are not all shown.
    only: Option<Vec<Rect>>,
}

impl OnPaper {
    /// Shows the text of `doc`, or the part `only` of it.
    pub fn new(doc: Document, kind: Kind, only: Option<Range<usize>>, look: Look) -> Self {
        let mut presenter = kind.presenter();
        // Reads all of a long text now, and not on a thread while its start is shown.
        presenter.changed(
            &doc,
            Change {
                start: 0,
                removed: 0,
                inserted: 0,
            },
        );
        let estimate = Estimate {
            chars_per_row: 1.0,
            row_height: 1.0,
        };
        let index = Index::new(doc.text(), estimate);
        let mut range = only.unwrap_or(0..doc.len());
        // Empty lines at the end would make an empty page. The last line with text stays whole.
        let end = range.end;
        while range.end > range.start && doc.text().char(range.end - 1).is_whitespace() {
            range.end -= 1;
        }
        while range.end < end && !matches!(doc.text().char(range.end), '\n' | '\r') {
            range.end += 1;
        }
        let next = Some((index.at_char(range.start), 0.0));
        Self {
            doc,
            presenter,
            index,
            look,
            range,
            next,
        }
    }

    pub fn is_over(&self) -> bool {
        self.next.is_none()
    }

    /// Fills one page with what comes next.
    pub fn page(&mut self, ui: &Ui, room: Rect) {
        let mut y = 0.0;
        while let Some((at, done)) = self.next {
            let laid = Arc::new(self.laid(ui, at));
            let part = self.part(at, &laid);
            let top = part.top.max(done);
            let is_first = y == 0.0;
            let is_space = laid.skip && laid.backdrop.is_none();
            if !(is_first && is_space) {
                let free = room.height() - y;
                if !is_first && laid.keep {
                    let height = part.bottom - top + self.below_heading(ui, at, room.height());
                    // What does not fit on one page anyway, such as a long list of headings, goes on.
                    if height > free && height <= room.height() {
                        return;
                    }
                }
                let Some(bottom) = Self::bottom(&laid, top, part.bottom, free, is_first) else {
                    return;
                };
                self.paint(ui, at, &laid, &part, top..bottom, room.translate(vec2(0.0, y)));
                y += bottom - top;
                if bottom < part.bottom {
                    self.next = Some((at, bottom));
                    return;
                }
            }
            self.next = self.after(at).map(|at| (at, 0.0));
        }
    }

    fn laid(&mut self, ui: &Ui, at: At) -> Laid {
        lay_out(ui, &self.doc, &self.index, at, self.presenter.as_mut(), &self.look)
    }

    /// The next piece to show.
    fn after(&self, at: At) -> Option<At> {
        self.index.next(at).filter(|at| at.start < self.range.end)
    }

    /// The room that has to be below the heading at `at`: for more headings right after it, and
    /// for some rows of text. What is more than `most` is not measured.
    fn below_heading(&mut self, ui: &Ui, at: At, most: f32) -> f32 {
        let mut below = BELOW_HEADING * self.look.row_height();
        let mut next = self.after(at);
        while let Some(at) = next.filter(|_| below <= most) {
            let laid = self.laid(ui, at);
            if !laid.keep && !laid.skip {
                break;
            }
            below += laid.height;
            next = self.after(at);
        }
        below
    }

    /// How far down the piece fits into `free`, when it shows from `top` to `end`. `None` when
    /// it goes to the next page.
    fn bottom(laid: &Laid, top: f32, end: f32, free: f32, is_first: bool) -> Option<f32> {
        let rest = end - top;
        if !is_first && rest > free && laid.is_table_row() {
            return None;
        }
        // Heights are sums of many parts.
        if rest <= free + 0.01 {
            return Some(end);
        }
        let bottom = laid.between_rows(top + free);
        if bottom > top {
            Some(bottom)
        } else if is_first {
            // A row that is taller than the page. The ones after it go on pages of their own.
            Some(laid.row_end(top).min(end))
        } else {
            None
        }
    }

    /// The part of a piece that is in the range to show.
    fn part(&self, at: At, laid: &Laid) -> Part {
        let piece = self.index.piece(at);
        let end = at.start + piece.chars - usize::from(piece.ends_line);
        let (starts, ends) = (self.range.start <= at.start, end <= self.range.end);
        let mut part = Part {
            top: 0.0,
            bottom: laid.height,
            only: None,
        };
        if starts && ends {
            return part;
        }
        let rects = laid.rects(&(self.range.start.saturating_sub(at.start)..self.range.end - at.start));
        if !starts {
            part.top = rects.iter().map(|r| r.top()).fold(laid.height, f32::min);
        }
        if !ends {
            part.bottom = rects.iter().map(|r| r.bottom()).fold(part.top, f32::max);
        }
        part.only = Some(rects);
        part
    }

    /// Paints `rows` of the piece at the top of `room`.
    fn paint(&self, ui: &Ui, at: At, laid: &Arc<Laid>, part: &Part, rows: Range<f32>, room: Rect) {
        let origin = room.min - vec2(0.0, rows.start);
        let window = Rect::from_min_size(room.min, vec2(room.width(), rows.end - rows.start));
        // What is behind code is a little wider than the code, and the long number of a list item
        // starts in the margin.
        let window = window.expand2(vec2(4.0, 0.0)).with_min_x(0.0);
        let painter = ui.painter().with_clip_rect(window);
        if let Some(backdrop) = &laid.backdrop {
            backdrop(&painter, Rect::from_min_size(origin, vec2(room.width(), laid.height)));
        }
        let placed = Placed {
            at,
            y: 0.0,
            laid: laid.clone(),
        };
        let clips = match &part.only {
            None => vec![window],
            Some(rects) => {
                let on_page = rects.iter().map(|rect| rect.translate(origin.to_vec2()));
                on_page.map(|rect| rect.intersect(window)).collect()
            }
        };
        for clip in clips.into_iter().filter(|clip| clip.is_positive()) {
            let painter = painter.with_clip_rect(clip);
            paint::fills(&painter, &placed, origin);
            laid.paint(&painter, origin);
        }
    }
}
