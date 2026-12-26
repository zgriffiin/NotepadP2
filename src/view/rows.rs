//! Wraps a text at places that its presenter chose.

use eframe::egui::text::{ByteIndex, LayoutJob, TextWrapping};
use eframe::egui::{Galley, Ui};
use std::sync::Arc;

/// Lays out `job` in rows that fit its width. A row starts at one of `breaks`, in ascending
/// characters, or anywhere when there is none in a whole row.
pub fn lay_out(ui: &Ui, job: LayoutJob, breaks: &[usize]) -> Arc<Galley> {
    let starts = row_starts(ui, &job, breaks);
    if starts.is_empty() {
        return ui.painter().layout_job(job);
    }
    let mut from = 0;
    let mut rows = Vec::with_capacity(starts.len() + 1);
    for to in starts.into_iter().chain([job.text.len()]) {
        rows.push(ui.painter().layout_job(part(&job, from, to)));
        from = to;
    }
    let mut galley = Galley::concat(Arc::new(job), &rows, ui.pixels_per_point());
    for row in &mut galley.rows {
        // `concat` takes its parts for lines, but no line ends here.
        row.ends_with_newline = false;
    }
    Arc::new(galley)
}

/// The bytes where rows after the first start.
fn row_starts(ui: &Ui, job: &LayoutJob, breaks: &[usize]) -> Vec<usize> {
    let width = job.wrap.max_width;
    let Some(font) = job.sections.first().map(|s| s.format.font_id.clone()) else {
        return Vec::new();
    };
    if breaks.is_empty() || width.is_infinite() {
        return Vec::new();
    }
    let mut starts = Vec::new();
    let mut breaks = breaks.iter().copied().peekable();
    // The best place to break this row, and how wide the row is up to there.
    let mut good: Option<(usize, f32)> = None;
    let mut x = 0.0;
    ui.fonts_mut(|fonts| {
        for (char, (byte, c)) in job.text.char_indices().enumerate() {
            if breaks.next_if_eq(&char).is_some() {
                good = Some((byte, x));
            }
            let glyph = fonts.glyph_width(&font, c);
            if x + glyph > width && x > 0.0 && !c.is_whitespace() {
                let (start, until) = good.take().unwrap_or((byte, x));
                starts.push(start);
                x -= until;
            }
            x += glyph;
        }
    });
    starts
}

/// The bytes `from..to` of a job, as one row.
fn part(job: &LayoutJob, from: usize, to: usize) -> LayoutJob {
    let mut part = LayoutJob {
        wrap: TextWrapping::no_max_width(),
        ..LayoutJob::default()
    };
    let first = job.sections.partition_point(|s| s.byte_range.end <= ByteIndex(from));
    for section in &job.sections[first..] {
        let (start, end) = (section.byte_range.start.0.max(from), section.byte_range.end.0.min(to));
        if start >= end {
            break;
        }
        part.append(&job.text[start..end], 0.0, section.format.clone());
    }
    part
}
