//! Lays out the text on sheets of paper, one at a time. Each sheet is a frame of an egui
//! context that has no window, so all that shows text on screen also shows it on paper.

use super::{Page, Paper, page};
use crate::doc::Document;
use crate::present::{Kind, Look};
use crate::theme;
use crate::view::OnPaper;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{Color32, Context, FontId, RawInput, Rect, TextFormat, Ui, ViewportId, pos2, vec2};
use ropey::Rope;
use std::ops::Range;

/// The size of plain text and code. The other sizes follow from it, as they do on screen.
const SIZE: f32 = 9.5;
/// The space around the text, in points. A small sheet, such as a label, gets less.
const MARGIN: f32 = 54.0;
/// The size of the line at the foot, and the room it takes.
const FOOT_SIZE: f32 = 8.0;
const FOOT: f32 = 24.0;
/// The places a letter can start at are this much finer than a point.
const PIXELS_PER_POINT: f32 = 4.0;

/// The line at the foot of each page: the number of the page, and a name before it.
pub struct Foot {
    pub name: Option<String>,
}

pub struct Sheets {
    ctx: Context,
    foot: Option<Foot>,
    text: Rope,
    kind: Kind,
    selection: Option<Range<usize>>,
    paper: Paper,
    /// Where the text goes.
    room: Rect,
    on_paper: Option<OnPaper>,
    printed: usize,
}

impl Sheets {
    pub fn new(foot: Option<Foot>, text: &Rope, kind: Kind, selection: Option<Range<usize>>, paper: Paper) -> Self {
        let ctx = Context::default();
        theme::setup(&ctx);
        // Of plain text, only the selected part is needed. Formatted text needs what is around
        // it, such as the start of a list or the end of a block of code.
        let (text, selection) = match selection {
            Some(range) if kind != Kind::Markdown => (text.slice(range).into(), None),
            selection => (text.clone(), selection),
        };
        let margin = |side: f32| MARGIN.min(side * 0.1);
        let (width, height) = (paper.sheet.width(), paper.sheet.height());
        let mut room = paper
            .sheet
            .shrink2(vec2(margin(width), margin(height)))
            .intersect(paper.printable);
        if foot.is_some() {
            room.max.y -= FOOT.min(height * 0.1);
        }
        Self {
            ctx,
            foot,
            text,
            kind,
            selection,
            paper,
            room,
            on_paper: None,
            printed: 0,
        }
    }

    /// Starts with the first page, also after the last one.
    pub fn start(&mut self) {
        let look = Look {
            palette: theme::LIGHT,
            dark: false,
            size: SIZE,
            width: self.room.width(),
            fits: true,
            ctx: self.ctx.clone(),
        };
        let doc = Document::from_rope(self.text.clone());
        self.on_paper = Some(OnPaper::new(doc, self.kind, self.selection.clone(), look));
        self.printed = 0;
    }

    /// How many pages came out since the start.
    pub fn printed(&self) -> usize {
        self.printed
    }

    /// The next page, or `None` after the last one.
    pub fn next(&mut self) -> Option<Page> {
        let mut on_paper = self.on_paper.take_if(|text| !text.is_over())?;
        self.printed += 1;
        let mut input = RawInput {
            screen_rect: Some(self.paper.sheet),
            ..RawInput::default()
        };
        if let Some(viewport) = input.viewports.get_mut(&ViewportId::ROOT) {
            viewport.native_pixels_per_point = Some(PIXELS_PER_POINT);
        }
        // A second pass for the same page would go on with the text.
        self.ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::MIN);
        let mut output = self.ctx.clone().run_ui(input, |ui| {
            on_paper.page(ui, self.room);
            if let Some(foot) = &self.foot {
                self.draw_foot(ui, foot);
            }
        });
        let shapes = std::mem::take(&mut output.shapes);
        output.drop_without_applying_deltas();
        self.on_paper = Some(on_paper);
        Some(Page {
            number: self.printed,
            inks: page::inks(shapes),
        })
    }

    fn draw_foot(&self, ui: &Ui, foot: &Foot) {
        let line = |text: &str, width: f32| {
            let format = TextFormat::simple(FontId::proportional(FOOT_SIZE), theme::LIGHT.text_weak);
            let mut job = LayoutJob::single_section(text.to_owned(), format);
            job.wrap = TextWrapping::truncate_at_width(width);
            ui.painter().layout_job(job)
        };
        let number = line(&format!("Page {}", self.printed), self.room.width());
        let y = self.room.bottom() + FOOT.min(self.paper.sheet.height() * 0.1) - number.size().y;
        let right = pos2(self.room.right() - number.size().x, y);
        if let Some(name) = &foot.name {
            let name = line(name, (right.x - self.room.left() - 2.0 * FOOT_SIZE).max(0.0));
            ui.painter().galley(pos2(self.room.left(), y), name, Color32::BLACK);
        }
        ui.painter().galley(right, number, Color32::BLACK);
    }
}
