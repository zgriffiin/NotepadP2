//! Shows text as it is, in one font and color.

use super::{Look, Part, Presenter, Shown, Source, SourceMap};
use eframe::egui::text::LayoutJob;

pub struct Plain;

impl Presenter for Plain {
    fn show(&mut self, source: &Source<'_>, look: &Look) -> Shown {
        let mut job = LayoutJob::single_section(source.text.to_owned(), look.code(look.palette.text));
        job.wrap.max_width = look.width;
        Shown {
            parts: vec![Part {
                job,
                map: SourceMap::default(),
                left: 0.0,
            }],
            ..Shown::default()
        }
    }
}
