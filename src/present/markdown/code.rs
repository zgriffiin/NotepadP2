//! Boxes with code, and the colors of code that names its language, as in "```sql".

use super::blocks::{Kind, Line};
use super::lines::{Lines, text_of};
use super::show::{Shower, as_is, nothing};
use super::style::{Base, code_fill};
use crate::present::colored::color;
use crate::present::{Kind as FileKind, Look, Part, Shown, Source};
use crate::syntax::{Language, State};
use eframe::egui::CornerRadius;
use eframe::egui::text::LayoutJob;
use std::path::Path;

/// The space beside code in its box.
pub const CODE_PAD: f32 = 14.0;

/// How many lines before a line are read for what they leave open, such as a comment.
const BEFORE: usize = 200;

/// The line of code that was shown last, because the next one is often shown after it.
#[derive(Clone, Copy)]
pub struct Last {
    version: u64,
    line: usize,
    language: Option<Language>,
    /// What the lines before it leave open.
    before: State,
    state: State,
}

/// The line `text` of a piece of code, in the colors of its language.
fn colored(lines: &Lines, last: &mut Option<Last>, source: &Source<'_>, text: &str, look: &Look) -> LayoutJob {
    let base = Base::code(look);
    let version = source.doc.version();
    let (language, before) = match last.filter(|last| last.version == version) {
        Some(last) if last.line + 1 == source.line => (last.language, last.state),
        // The next part of a very long line.
        Some(last) if last.line == source.line => (last.language, last.before),
        _ => before(lines, source),
    };
    let mut now = Last {
        version,
        line: source.line,
        language,
        before,
        state: before,
    };
    let mut job = base.plain(look, if language.is_some() { "" } else { text });
    if let Some(language) = language {
        let format = job.sections[0].format.clone();
        job.sections.clear();
        now.state = read(language, text, before, |part, token| {
            let mut format = format.clone();
            format.color = color(&look.palette, token);
            job.append(part, 0.0, format);
        });
        if job.sections.is_empty() {
            job.append("", 0.0, format);
        }
    }
    *last = Some(now);
    job
}

/// Reads one line, and returns what it leaves open.
fn read(language: Language, text: &str, state: State, mut each: impl FnMut(&str, crate::syntax::Token)) -> State {
    let line = text.to_owned() + "\n";
    let (mut byte, mut state) = (0, state);
    while byte < line.len() {
        let (token, end, after) = language.step(&line, byte, state);
        let part = &line[byte..end.min(text.len()).max(byte)];
        if !part.is_empty() {
            each(part, token);
        }
        (byte, state) = (end, after);
    }
    state
}

/// The language of the code that this line is part of, and what the lines before it leave open.
fn before(lines: &Lines, source: &Source<'_>) -> (Option<Language>, State) {
    let text = source.doc.text();
    let first = lines.block(source.line).start;
    let language = Some(first).filter(|line| lines.kind(*line) == Kind::FenceOpen);
    let language = language.and_then(|first| {
        let line = lines.line(text, first);
        let info: String = text_of(text, first)[line.text].iter().collect();
        language_of(&info)
    });
    let mut state = State::default();
    if let Some(language) = language {
        for line in (first + 1).max(source.line.saturating_sub(BEFORE))..source.line {
            let here = lines.line(text, line).text;
            let code: String = text_of(text, line)[here].iter().collect();
            state = read(language, &code, state, |_, _| {});
        }
    }
    (language, state)
}

fn language_of(info: &str) -> Option<Language> {
    let name = info.split([' ', ',', '{']).next()?.to_lowercase();
    let extension = match name.as_str() {
        "javascript" | "typescript" | "rust" | "java" | "csharp" | "c#" | "c" | "cpp" | "go" => "js",
        "python" => "py",
        "powershell" | "pwsh" => "ps1",
        "bash" | "shell" | "zsh" | "console" => "sh",
        "batch" => "bat",
        "json5" => "jsonc",
        name => name,
    };
    FileKind::of(Some(Path::new(&format!("code.{extension}")))).language()
}

impl Shower<'_> {
    /// A line of a box with code, or one of its ends.
    pub fn code(&mut self, line: &Line, left: f32) -> Shown {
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
            let mut job: LayoutJob = if line.kind == Kind::Front {
                Base::code(self.look).weak(self.look).plain(self.look, &text)
            } else {
                colored(self.lines, self.last_code, self.source, &text, self.look)
            };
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
    pub fn code_edge(&self, line: &Line, left: f32, starts: bool) -> Shown {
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
}
