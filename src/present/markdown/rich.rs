//! Text with its looks, apart from the signs that make them. Bold, italic and the like change
//! here, and `write` puts the signs back in places where Markdown accepts them.

use super::escape::{Place, Word};
use super::inline::{self, Addresses, Kind, Span, is_sign};
use super::para::Para;
use std::ops::Range;

/// A look of some text, with what is needed to write it as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Bold and italic keep the sign they were made with, `*` or `_`.
    Strong(char),
    Emphasis(char),
    Strike,
    /// One of the `wraps`.
    Link(usize),
    Code(usize),
}

/// The wrap of code that has none yet.
pub const NEW_CODE: usize = usize::MAX;

impl Mark {
    /// True for the same look, whatever sign makes it.
    pub fn is(self, other: Self) -> bool {
        match (self, other) {
            (Self::Strong(_), Self::Strong(_))
            | (Self::Emphasis(_), Self::Emphasis(_))
            | (Self::Code(_), Self::Code(_)) => true,
            _ => self == other,
        }
    }

    /// Looks whose signs do not work next to a space.
    fn is_tight(self) -> bool {
        matches!(self, Self::Strong(_) | Self::Emphasis(_) | Self::Strike)
    }
}

pub fn has(marks: &[Mark], mark: Mark) -> bool {
    marks.iter().any(|m| m.is(mark))
}

/// One shown character.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub shown: char,
    /// How it is written, such as with a backslash before it, when that is not just the character.
    pub raw: Option<String>,
    pub marks: Vec<Mark>,
}

#[derive(Clone, Default)]
pub struct Rich {
    pub cells: Vec<Cell>,
    /// What is written before and after the text of each link, picture and piece of code.
    wraps: Vec<(String, String)>,
    pub place: Place,
}

/// What is beside a text that is written.
#[derive(Clone, Copy)]
pub struct Beside<'a> {
    pub before: Option<char>,
    pub after: Option<char>,
    /// The addresses of links that are used by name.
    pub addresses: &'a Addresses,
}

/// Text with its signs, and where each character of it is.
pub struct Written {
    pub text: String,
    /// The places right before and right after each character, inside the signs around it.
    pub starts: Vec<usize>,
    pub ends: Vec<usize>,
}

const LOOKS: [Mark; 3] = [Mark::Strong('*'), Mark::Emphasis('*'), Mark::Strike];

impl Rich {
    /// The characters `range` of a paragraph. `raw` gives the source between two positions.
    pub fn new(para: &Para, range: Range<usize>, raw: impl Fn(Range<usize>) -> String) -> Self {
        let mut rich = Self {
            place: para.place,
            ..Self::default()
        };
        let mut marks = vec![Vec::new(); range.len()];
        let mut hidden = vec![false; range.len()];
        let mut before = vec![String::new(); range.len() + 1];
        let inside = |r: &Range<usize>| r.start.max(range.start)..r.end.min(range.end).max(r.start.max(range.start));
        let text = |r: Range<usize>| raw(para.at[r.start]..para.at[r.end]);
        for span in &para.spans {
            let whole = span.whole();
            if whole.end <= range.start || whole.start >= range.end || span.kind == Kind::Quiet {
                continue;
            }
            for sign in [&span.open, &span.close] {
                inside(sign).for_each(|i| hidden[i - range.start] = true);
            }
            // A picture without a text stays whole, and belongs to the part it starts in.
            let (place, raw) = match span.kind {
                Kind::Escaped => (span.inside().start, "\\".into()),
                _ if span.is_whole() => (whole.start, text(whole)),
                _ => (range.end, String::new()),
            };
            if place >= range.start && !raw.is_empty() {
                before[place - range.start] = raw;
            }
            let Some(mark) = rich.mark_of(para, span, &text) else {
                continue;
            };
            inside(&span.inside()).for_each(|i| marks[i - range.start].push(mark));
        }
        for index in range.clone() {
            let place = index - range.start;
            if hidden[place] {
                let raw = std::mem::take(&mut before[place]);
                if !raw.is_empty() {
                    let marks = std::mem::take(&mut marks[place]);
                    rich.cells.push(Cell {
                        shown: '\u{FFFC}',
                        raw: Some(raw),
                        marks,
                    });
                }
                continue;
            }
            let shown = para.text[index];
            // A line end also stands for the signs before the next line.
            let is_plain = shown != '\n' && before[place].is_empty();
            rich.cells.push(Cell {
                shown,
                raw: (!is_plain).then(|| std::mem::take(&mut before[place]) + &text(index..index + 1)),
                marks: std::mem::take(&mut marks[place]),
            });
        }
        rich
    }

    /// The look that a span gives to its text.
    fn mark_of(&mut self, para: &Para, span: &Span, text: &impl Fn(Range<usize>) -> String) -> Option<Mark> {
        let sign = para.text[span.whole().start];
        Some(match span.kind {
            _ if span.is_whole() => return None,
            Kind::Strong => Mark::Strong(sign),
            Kind::Emphasis => Mark::Emphasis(sign),
            Kind::Strike => Mark::Strike,
            Kind::Escaped | Kind::Quiet => return None,
            Kind::Address(_) if span.open.is_empty() => return None,
            Kind::Code => Mark::Code(self.wrap(text(span.open.clone()), text(span.close.clone()))),
            _ => Mark::Link(self.wrap(text(span.open.clone()), text(span.close.clone()))),
        })
    }

    pub fn wrap(&mut self, open: String, close: String) -> usize {
        self.wraps.push((open, close));
        self.wraps.len() - 1
    }

    /// Makes one link of all of it, in place of the links in it. Pictures stay.
    pub fn link(&mut self, address: &str) {
        let wrap = self.wrap("[".into(), format!("]({address})"));
        for cell in &mut self.cells {
            let is_picture = |m: &Mark| matches!(m, Mark::Link(w) if self.wraps[*w].0.starts_with('!'));
            cell.marks.retain(|m| !matches!(m, Mark::Link(_)) || is_picture(m));
            let is_text = !has(&cell.marks, Mark::Code(0)) && !cell.marks.iter().any(is_picture);
            if is_text && cell.raw.is_none() && matches!(cell.shown, '[' | ']') {
                cell.raw = Some(format!("\\{}", cell.shown));
            }
            cell.marks.push(Mark::Link(wrap));
        }
        self.keep_backslashes();
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Writes the line ends in another way.
    pub fn set_line_ends(&mut self, raw: &str) {
        for cell in self.cells.iter_mut().filter(|c| c.shown == '\n') {
            cell.shown = if raw.starts_with('\n') { '\n' } else { ' ' };
            cell.raw = Some(raw.to_owned());
        }
    }

    /// Adds the text after this one.
    pub fn append(&mut self, other: Self) {
        let cells = self.adopt(other);
        self.cells.extend(cells);
    }

    /// The characters of another text, with the links that they have added to those of this one.
    pub fn adopt(&mut self, other: Self) -> Vec<Cell> {
        let moved = self.wraps.len();
        self.wraps.extend(other.wraps);
        let mut cells = other.cells;
        for mark in cells.iter_mut().flat_map(|cell| &mut cell.marks) {
            match mark {
                Mark::Link(wrap) | Mark::Code(wrap) if *wrap != NEW_CODE => *wrap += moved,
                _ => {}
            }
        }
        cells
    }

    /// The first `start` characters, those between, and the last `end` ones.
    pub fn parted(mut self, start: usize, end: usize) -> (Self, Vec<Cell>, Vec<Cell>) {
        let after = self.cells.split_off(self.cells.len() - end);
        let gone = self.cells.split_off(start);
        (self, gone, after)
    }

    /// Adds text with these looks at the end. In a table, `|` would end the cell without a
    /// backslash. A sign that has one already keeps it.
    pub fn push(&mut self, text: &str, marks: &[Mark]) {
        let sign = text.strip_prefix('\\').filter(|sign| ["*", "_", "~"].contains(sign));
        for shown in sign.unwrap_or(text).chars() {
            let raw = self.raw_of(shown, sign.is_some());
            let marks = marks.to_vec();
            self.cells.push(Cell { shown, raw, marks });
        }
    }

    pub fn is_all(&self, range: Range<usize>, mark: Mark) -> bool {
        let mut cells = self.cells[range].iter().filter(|c| !c.shown.is_whitespace()).peekable();
        cells.peek().is_some() && cells.all(|c| has(&c.marks, mark))
    }

    pub fn set(&mut self, range: Range<usize>, mark: Mark, on: bool) {
        let text: Vec<char> = self.cells.iter().map(|c| c.shown).collect();
        let mut word = Word::default();
        for at in range {
            let (cell, is_new) = (&mut self.cells[at], matches!(mark, Mark::Code(_)));
            cell.marks.retain(|m| !m.is(mark));
            let is_code = has(&cell.marks, Mark::Code(0));
            if on {
                cell.marks.push(mark);
            }
            // Signs mean nothing inside code; outside of it they need a backslash.
            if is_new && !cell.shown.is_whitespace() && cell.shown != '\u{FFFC}' {
                let is_sign = !on && !is_code && "`*_[]<~".contains(cell.shown) && !word.is_in_path(&text, at);
                self.cells[at].raw = self.raw_of(self.cells[at].shown, is_sign);
            }
        }
        self.keep_backslashes();
    }

    /// Takes looks away from the ends of a run where their signs would not work: from spaces,
    /// and from a sign such as a colon with a letter right outside.
    fn tidy(&mut self, before: Option<char>, after: Option<char>) {
        let kinds: Vec<Mark> = self.cells.iter().flat_map(|c| c.marks.iter().copied()).collect();
        for mark in LOOKS {
            if !has(&kinds, mark) {
                continue;
            }
            let mut start = 0;
            while start < self.cells.len() {
                let end = self.run_end(start, mark);
                if end > start {
                    self.tidy_run(start..end, mark, before, after);
                }
                start = end.max(start + 1);
            }
        }
        if kinds.iter().any(|m| matches!(m, Mark::Link(_))) {
            self.tidy_links();
        }
        for mark in LOOKS {
            for other in LOOKS
                .into_iter()
                .filter(|o| !o.is(mark) && has(&kinds, *o) && has(&kinds, mark))
            {
                self.tidy_overlaps(mark, other);
            }
        }
    }

    /// A look that starts inside another one and goes on after its end is written in two parts,
    /// so the spaces between them do not have it.
    fn tidy_overlaps(&mut self, mark: Mark, other: Mark) {
        let mut at = 0;
        while at < self.cells.len() {
            let end = self.run_end(at, mark);
            let goes_on = end > at && self.cells.get(end).is_some_and(|c| has(&c.marks, other));
            let len = |run: &[Cell]| run.iter().rev().take_while(|c| has(&c.marks, other)).count();
            if goes_on && (1..end - at).contains(&len(&self.cells[at..end])) {
                self.free_spaces(end, other);
            }
            at = end.max(at + 1);
        }
    }

    /// Bold text that goes on across one end of a link is written in two parts, because the link
    /// stays one. Spaces where it is cut are not bold, as the signs would not work beside them.
    fn tidy_links(&mut self) {
        let mut at = 0;
        while at < self.cells.len() {
            let link = self.cells[at].marks.iter().find(|m| matches!(m, Mark::Link(_)));
            let Some(link) = link.copied() else {
                at += 1;
                continue;
            };
            let end = self.run_end(at, link);
            for mark in LOOKS {
                let goes_over = |i: usize| {
                    i > 0
                        && self.cells[i - 1..]
                            .iter()
                            .take(2)
                            .filter(|c| has(&c.marks, mark))
                            .count()
                            == 2
                };
                let is_all = self.cells[at..end].iter().all(|c| has(&c.marks, mark));
                let (at_start, at_end) = (goes_over(at) && !is_all, goes_over(end) && !is_all);
                if at_start {
                    self.free_spaces(at, mark);
                }
                if at_end {
                    self.free_spaces(end, mark);
                }
            }
            at = end;
        }
    }

    /// Takes a look away from the spaces around a place.
    fn free_spaces(&mut self, at: usize, mark: Mark) {
        let (before, after) = self.cells.split_at_mut(at);
        let before = before.iter_mut().rev().take_while(|c| c.shown.is_whitespace());
        let after = after.iter_mut().take_while(|c| c.shown.is_whitespace());
        before.chain(after).for_each(|cell| cell.marks.retain(|m| !m.is(mark)));
    }

    /// The end of the run of characters with this look that starts at `from`.
    fn run_end(&self, from: usize, mark: Mark) -> usize {
        let run = self.cells[from..].iter().take_while(|c| has(&c.marks, mark));
        from + run.count()
    }

    fn tidy_run(&mut self, run: Range<usize>, mark: Mark, before: Option<char>, after: Option<char>) {
        let shown = |i: usize| self.cells.get(i).map(|c| c.shown);
        let stuck = |edge: Option<char>, outside: Option<char>| match edge {
            Some(c) => c.is_whitespace() || (is_sign(c) && outside.is_some_and(char::is_alphanumeric)),
            None => false,
        };
        let (mut start, mut end) = (run.start, run.end);
        while start < end && stuck(shown(start), start.checked_sub(1).map_or(before, shown)) {
            start += 1;
        }
        while end > start && stuck(shown(end - 1), if end < self.cells.len() { shown(end) } else { after }) {
            end -= 1;
        }
        for edge in [run.start..start, end..run.end] {
            for cell in &mut self.cells[edge] {
                cell.marks.retain(|m| !m.is(mark));
            }
        }
    }

    /// The text with signs.
    pub fn write(&mut self, beside: Beside<'_>) -> Written {
        self.tidy(beside.before, beside.after);
        self.drop_backslashes(beside.before);
        let written = self.write_with(None);
        if self.is_right(&written.text, beside) {
            return written;
        }
        // Italic text beside bold text can need the other sign.
        let written = self.write_with(Some('_'));
        if self.is_right(&written.text, beside) {
            return written;
        }
        // Rather plain than with signs that show.
        for cell in &mut self.cells {
            cell.marks.retain(|m| !m.is_tight());
        }
        self.write_with(None)
    }

    /// True when the text means what this says.
    fn is_right(&self, text: &str, beside: Beside<'_>) -> bool {
        let Beside {
            before,
            after,
            addresses,
        } = beside;
        let chars: Vec<char> = before.into_iter().chain(text.chars()).chain(after).collect();
        let shown = usize::from(before.is_some())..chars.len() - usize::from(after.is_some());
        let para = Para {
            at: (0..=chars.len()).collect(),
            spans: inline::spans(&chars, addresses, self.place),
            place: self.place,
            text: chars.clone(),
        };
        let again = Self::new(&para, shown, |range| chars[range].iter().collect());
        let is_look = |m: &&Mark| m.is_tight() || matches!(m, Mark::Code(_));
        let same = |a: &Cell, b: &Cell| {
            let looks = |c: &Cell| c.marks.iter().filter(is_look).count();
            looks(a) == looks(b) && a.marks.iter().filter(is_look).all(|m| has(&b.marks, *m))
        };
        // The signs before the lines of a quote are part of a line end here, and not read again.
        let mut again = again.cells.iter();
        self.cells.iter().all(|cell| {
            let chars = match (cell.shown, &cell.raw) {
                ('\n' | '\\', Some(raw)) => raw.chars().count(),
                _ => 1,
            };
            let mut found = again.by_ref().take(chars);
            let first = found.next();
            found.for_each(drop);
            first.is_some_and(|c| c.shown == cell.shown && same(cell, c))
        }) && again.next().is_none()
    }

    fn write_with(&self, emphasis: Option<char>) -> Written {
        let mut written = Written {
            text: String::new(),
            starts: Vec::with_capacity(self.cells.len()),
            ends: Vec::with_capacity(self.cells.len()),
        };
        let mut open: Vec<(Mark, String)> = Vec::new();
        let mut len = 0;
        for (index, cell) in self.cells.iter().enumerate() {
            let mut keep = open.iter().take_while(|(m, _)| has(&cell.marks, *m)).count();
            let is_new = |m: &&Mark, open: &[(Mark, String)]| !open.iter().any(|(o, _)| o.is(**m));
            // Nothing starts inside code, so code ends first and starts again.
            let code = open.iter().position(|(m, _)| matches!(m, Mark::Code(_)));
            if let Some(code) = code.filter(|_| cell.marks.iter().any(|m| is_new(&m, &open[..keep]))) {
                keep = keep.min(code);
            }
            // A link stays one, so bold text that ends inside it starts again there.
            let is_link = |m: &&Mark| matches!(m, Mark::Link(_));
            for link in cell.marks.iter().filter(|m| is_link(m) && is_new(m, &open)) {
                let end = self.run_end(index, *link);
                let ends_inside = |(m, _): &(Mark, String)| !self.cells[index..end].iter().all(|c| has(&c.marks, *m));
                keep = keep.min(open.iter().position(ends_inside).unwrap_or(keep));
            }
            for (_, close) in open.drain(keep..).rev() {
                len += close.chars().count();
                written.text.push_str(&close);
            }
            let mut new: Vec<Mark> = cell.marks.iter().filter(|m| is_new(m, &open)).copied().collect();
            // The one that goes on the longest is the outer one.
            new.sort_by_key(|m| {
                let is_code = matches!(m, Mark::Code(_));
                (is_code, std::cmp::Reverse(self.run_end(index, *m)))
            });
            for mark in new {
                let (start, end) = self.signs(mark, index, emphasis);
                len += start.chars().count();
                written.text.push_str(&start);
                open.push((mark, end));
            }
            written.starts.push(len);
            match &cell.raw {
                Some(raw) => {
                    len += raw.chars().count();
                    written.text.push_str(raw);
                }
                None => {
                    len += 1;
                    written.text.push(cell.shown);
                }
            }
            written.ends.push(len);
        }
        for (_, close) in open.into_iter().rev() {
            written.text.push_str(&close);
        }
        written
    }

    /// The signs before and after text with this look that starts at `index`.
    fn signs(&self, mark: Mark, index: usize, emphasis: Option<char>) -> (String, String) {
        let both = |sign: String| (sign.clone(), sign);
        match mark {
            Mark::Strong(sign) => both(format!("{sign}{sign}")),
            Mark::Emphasis(sign) => both(emphasis.unwrap_or(sign).to_string()),
            Mark::Strike => both("~~".into()),
            Mark::Link(wrap) => self.wraps[wrap].clone(),
            Mark::Code(wrap) => {
                let run = index..self.run_end(index, mark);
                let text: String = self.cells[run].iter().map(|c| c.shown).collect();
                let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
                match self.wraps.get(wrap) {
                    Some((open, close)) if longest == 0 => (open.clone(), close.clone()),
                    _ => {
                        let ticks = "`".repeat(longest + 1);
                        let pad = if longest > 0 { " " } else { "" };
                        (format!("{ticks}{pad}"), format!("{pad}{ticks}"))
                    }
                }
            }
        }
    }
}
