//! Text that is typed or pasted, in the kind of line it goes to.

use super::Markdown;
use super::blocks::{self, Kind};
use super::compose::{after_spaces, before_spaces, is_link};
use super::edit::{Here, Pending, make, prefix_of};
use super::inline::{self, Span};
use super::lines::text_of;
use super::para::Para;
use super::rich::Rich;
use crate::doc::{self, Document, Edit};
use std::ops::Range;

/// Signs that can start or end something. Typed ones are taken as they are.
pub const SIGNS: &str = "*_`~[]\\<";

impl Markdown {
    pub fn insert(&mut self, doc: &mut Document, at: usize, text: &str, kind: doc::Kind) -> bool {
        let here = self.here_at(doc, at);
        self.keep_next_apart(doc, &here, at);
        if text.trim_start().is_empty() && !text.contains('\n') && self.makes_code(doc, &here, at, text) {
            return true;
        }
        let spaces = here.text_start()..here.end();
        if here.read.item.is_some() && here.is_empty() && !spaces.is_empty() && !text.trim().is_empty() {
            // Spaces before the text could make code of it.
            make(doc, vec![Edit::new(spaces.clone(), "")], spaces.start, kind);
            self.sync(doc);
            return self.put(doc, spaces.start..spaces.start, text, kind);
        }
        match here.read.kind {
            Kind::Blank => self.insert_on_blank(doc, &here, at, text, kind),
            Kind::Paragraph | Kind::Heading(_) if text.contains('\n') => self.paste_lines(doc, &here, at, text),
            Kind::Paragraph | Kind::Heading(_) | Kind::TableHead | Kind::TableRow => {
                self.insert_in_line(doc, &here, at, text, kind);
                true
            }
            Kind::WideRow => self.put(doc, at..at, text, kind),
            Kind::Rule if at == here.end() && text.chars().all(|c| "-*_ ".contains(c)) => false,
            Kind::Rule if at == here.end() && !text.contains(' ') && here.chars.last() == Some(&'*') => false,
            Kind::Rule | Kind::FenceClose | Kind::Underline(_) | Kind::TableRule => {
                self.insert_below(doc, &here, text);
                true
            }
            Kind::Code if text.contains('\n') && !here.containers().is_empty() => {
                let text = text.replace('\n', &format!("\n{}", here.prefix()));
                crate::edits::replace(doc, at..at, &text, kind);
                true
            }
            _ => false,
        }
    }

    /// Text for the text of a line, which stays one line.
    fn insert_in_line(&mut self, doc: &mut Document, here: &Here, at: usize, text: &str, kind: doc::Kind) {
        let mut text = self.escaped(here, text);
        if matches!(here.read.kind, Kind::TableHead | Kind::TableRow) {
            text = here.kept_as_row(doc, &(at..at), text);
        }
        if let Kind::Heading(_) = here.read.kind
            && doc.slice(at.min(here.end())..here.end()).trim().is_empty()
        {
            if self.goes_after_signs(doc, at, &text, kind) {
                return;
            }
            text = self.kept_in_heading(doc, at, text);
        }
        if !self.insert_in_text(doc, at, &text, kind) {
            // A row can have no cells, or have the caret before the first one.
            crate::edits::replace(doc, at..at, &text, kind);
        }
    }

    /// A `#` after a space at the end of a heading would be a sign that closes it and does not show,
    /// so it gets a backslash.
    fn kept_in_heading(&self, doc: &Document, at: usize, mut text: String) -> String {
        let name = text.trim_end().trim_end_matches('#').len();
        let is_apart = |c: Option<char>| c.is_none_or(char::is_whitespace);
        let before = || at.checked_sub(1).and_then(|at| doc.text().get_char(at));
        if name < text.trim_end().len() && is_apart(text[..name].chars().next_back().or_else(before)) {
            text.insert(name, '\\');
        }
        text
    }

    /// Puts more text after such a `#`, which then needs no backslash. False when there is none.
    fn goes_after_signs(&mut self, doc: &mut Document, at: usize, text: &str, kind: doc::Kind) -> bool {
        let Some(para) = self.para_at(doc, at) else {
            return false;
        };
        let before: String = para.text[..para.index(at)].iter().collect();
        let before = before.trim_end();
        let start = before.trim_end_matches('#');
        let goes_on = !text.trim().is_empty() && !text.trim().starts_with('#');
        if !goes_on || start.len() == before.len() || !start.ends_with('\\') {
            return false;
        }
        let sign = start.chars().count() - 1;
        let is_sign = |s: &Span| s.kind == inline::Kind::Escaped && s.open.start == sign;
        if !para.spans.iter().any(is_sign) {
            return false;
        }
        let sign = para.at[sign];
        let edits = vec![Edit::new(sign..sign + 1, ""), Edit::new(at..at, text)];
        make(doc, edits, at - 1 + text.chars().count(), kind);
        true
    }

    /// A backslash at the end of a cell would take the `|` after it into the cell.
    pub fn keep_cell_end(&mut self, doc: &mut Document, range: &Range<usize>, text: &str) {
        let is_row = matches!(
            self.lines.kind(doc.text().char_to_line(range.end)),
            Kind::TableHead | Kind::TableRow | Kind::WideRow
        );
        if !is_row || doc.text().get_char(range.end) != Some('|') {
            return;
        }
        let mut before = doc.text().chars_at(range.start);
        before.reverse();
        let slashes = text.chars().rev().chain(before).take_while(|c| *c == '\\').count();
        if slashes % 2 == 1 {
            make(
                doc,
                vec![Edit::new(range.end..range.end, " ")],
                range.end,
                doc::Kind::Whole,
            );
            self.sync(doc);
        }
    }

    /// True when these spaces at the start of a paragraph would make code of it. In an item, they
    /// would move its text away from the lines below that are inside of it.
    pub fn makes_code(&self, doc: &Document, here: &Here, at: usize, spaces: &str) -> bool {
        let is_text = matches!(here.read.kind, Kind::Paragraph | Kind::Heading(_));
        let before = here.chars[..here.read.text.start]
            .iter()
            .rev()
            .take_while(|c| c.is_whitespace());
        let is_wide = here.read.item.is_some() || before.count() + spaces.len() > 3;
        is_text && is_wide && !here.is_empty() && self.is_start(doc, here, at)
    }

    /// The first text of an empty item would take the line after it into its paragraph.
    pub fn keep_next_apart(&mut self, doc: &mut Document, here: &Here, at: usize) {
        if here.read.item.is_none() || !here.is_empty() {
            return;
        }
        if let Some(gap) = self.gap_before(doc, here.line + 1, here.containers().len()) {
            make(doc, vec![gap], at, doc::Kind::Whole);
            self.sync(doc);
        }
    }

    /// An empty line before a line that would go on in the paragraph above it.
    /// `depth` is how many quotes and items that paragraph is in.
    pub fn gap_before(&self, doc: &Document, next: usize, depth: usize) -> Option<Edit> {
        let is_text = matches!(self.lines.kind(next), Kind::Paragraph | Kind::TableHead);
        let next = self.here(doc, Some(next).filter(|_| is_text)?);
        // Some items cannot start right after text.
        let is_text = next.read.item.as_ref().is_none_or(|item| {
            let is_other = next.is_empty() || (item.marker.len() > 1 && next.chars[item.marker.start] != '1');
            is_other && next.containers().len() > depth
        });
        (is_text && self.lines.block(next.line).start == next.line)
            .then(|| Edit::new(next.start..next.start, next.prefix().trim_end().to_owned() + "\n"))
    }

    /// Starts a paragraph after a block that text cannot be part of.
    pub fn insert_below(&mut self, doc: &mut Document, here: &Here, text: &str) {
        let prefix = here.prefix();
        let text = text.replace('\n', &format!("\n{prefix}"));
        let text = format!("\n{}\n{prefix}{text}", prefix.trim_end());
        let caret = here.end() + text.chars().count();
        let next = here.line + 1;
        let more = next < self.lines.len() && !self.is_blank(next);
        let edit = Edit::new(here.end()..here.end(), if more { text + "\n" } else { text });
        make(doc, vec![edit], caret, doc::Kind::Whole);
    }

    /// Text on an empty line is a paragraph of its own, so it keeps away from its neighbors.
    pub fn insert_on_blank(&mut self, doc: &mut Document, here: &Here, at: usize, text: &str, kind: doc::Kind) -> bool {
        if text.trim().is_empty() {
            return false;
        }
        let line = here.line;
        let (text, inside) = self.with_pending(doc, at, text);
        let text = &text;
        let above = line > 0 && !self.is_blank(line - 1);
        // After a line that ends with a break, the paragraph goes on.
        let is_text = above && self.lines.kind(line - 1) == Kind::Paragraph;
        let goes_on = is_text && text_of(doc.text(), line - 1).ends_with(&[' ', ' ']);
        let above = above && !goes_on;
        let next = (line + 1 < self.lines.len()).then(|| self.here(doc, line + 1));
        let is_rest = |next: &Here| {
            next.read.kind == Kind::Paragraph && next.read.item.is_none() && next.containers() == here.containers()
        };
        let below = next.is_some_and(|next| next.read.kind != Kind::Blank && !(goes_on && is_rest(&next)));
        let prefix = self.prefix_on_blank(doc, here);
        let is_kept = here.chars.iter().copied().eq(prefix.chars());
        let range = if is_kept { at..at } else { here.start..here.end() };
        let start = if is_kept { "" } else { &prefix };
        let is_quote = here.containers().last().is_some_and(|c| c.is_quote());
        let space = if is_quote && !prefix.ends_with(' ') { " " } else { "" };
        let mut new = if above {
            format!("{}\n{prefix}{space}", start.trim_end())
        } else {
            format!("{start}{space}")
        };
        new += &text.replace('\n', &format!("\n{prefix}{space}"));
        let caret = range.start + new.chars().count() - inside;
        if below && !text.ends_with('\n') {
            new += "\n";
        }
        if new == *text && inside == 0 {
            return false;
        }
        make(doc, vec![Edit::new(range, new)], caret, kind);
        true
    }

    /// What is before text that is typed on an empty line.
    pub fn prefix_on_blank(&self, doc: &Document, here: &Here) -> String {
        let prefix: String = here.chars.iter().collect();
        if !prefix.contains('>') && prefix.chars().count() >= here.prefix().len() + 4 {
            // Spaces before the text would make code of it.
            return here.prefix();
        }
        // Between two parts of an item, text is a part of it too.
        let Some(next) = (here.line..self.lines.len()).find(|line| !self.is_blank(*line)) else {
            return prefix;
        };
        let next = self.here(doc, next);
        let around = &next.containers()[..next.containers().len() - usize::from(next.read.item.is_some())];
        let shared = here
            .containers()
            .iter()
            .zip(around)
            .take_while(|(a, b)| a.is_quote() == b.is_quote());
        let inside = prefix_of(&here.containers()[..shared.count()]);
        if prefix.chars().count() < inside.trim_end_matches("> ").len() {
            inside
        } else {
            prefix
        }
    }

    /// Text for a place without any, with the looks that were chosen there, and how many signs
    /// come after it.
    pub fn with_pending(&mut self, doc: &Document, at: usize, text: &str) -> (String, usize) {
        let Some(marks) = self.take_pending(doc, at).filter(|_| !text.contains('\n')) else {
            return (text.to_owned(), 0);
        };
        let mut rich = Rich::default();
        rich.push(text, &marks);
        let written = rich.write(self.beside(None, None));
        let end = written.ends.last().copied().unwrap_or(0);
        let signs = written.text.chars().count() - end;
        (written.text, signs)
    }

    /// Text typed or pasted in a line of text.
    pub fn insert_in_text(&mut self, doc: &mut Document, at: usize, text: &str, kind: doc::Kind) -> bool {
        let pending = self.take_pending(doc, at);
        let Some(para) = self.para_at(doc, at) else {
            return false;
        };
        let mut index = outside_signs(&para, para.index(at));
        let has_signs = text.contains(|c| SIGNS.contains(c));
        if pending.is_none() && is_inside_same(&para, index, text) {
            let change = self.compose(doc, (&para, index), (&para, index), &format!("\\{text}"), None);
            self.apply(doc, change, Vec::new(), kind);
            return true;
        }
        let is_plain = pending.is_none() && (has_signs || !is_beside_sign(&para, index));
        if !is_plain {
            let change = self.compose(doc, (&para, index), (&para, index), text, pending.clone());
            if !has_signs || change.pending.is_none() {
                self.apply(doc, change, Vec::new(), kind);
                return true;
            }
        }
        // Text after a link is not part of it.
        while let Some(link) = para.around(index).find(|s| is_link(s) && s.close.start == index) {
            index = link.close.end;
        }
        crate::edits::replace(doc, para.at[index]..para.at[index], text, kind);
        // The chosen looks go on waiting when they do not work with the sign that was typed.
        self.pending = pending.map(|marks| Pending {
            at: doc.selection().head,
            version: doc.version(),
            marks,
        });
        true
    }

    /// Pastes text of several lines, which can hold blocks of their own.
    pub fn paste_lines(&mut self, doc: &mut Document, here: &Here, at: usize, text: &str) -> bool {
        let is_item = |line: &str| read_alone(line).item.is_some();
        let is_block = |line: &str| is_block(line) || line.trim_start().starts_with('|');
        let at = at.max(here.text_start());
        let (first, last) = (text.lines().next().unwrap_or(""), text.lines().last().unwrap_or(""));
        let text = text.trim_end_matches('\n');
        let (before, after) = (
            self.is_start(doc, here, at),
            doc.slice(at..here.end()).trim().is_empty(),
        );
        let (mut from, mut prefix) = (at, here.prefix());
        if before && here.read.item.is_some() && after && is_block(first) {
            // A list pasted into an empty item takes its place.
            let outer = &here.containers()[..here.containers().len() - 1];
            prefix = prefix_of(outer);
            from = here.start + here.read.item.as_ref().map_or(0, |i| i.marker.start);
        }
        let marker = here.read.text.clone().skip_while(|&i| here.chars[i].is_whitespace());
        let marker = marker.map(|i| here.chars[i]).collect::<String>();
        if is_item(first)
            && after
            && is_item(&format!("{} x", marker.trim_end()))
            && marker.trim_end().len() + 1 == marker.len()
        {
            // An item right below other text is none before it has a text.
            from = here.end() - marker.chars().count();
            let indent = from - here.start - here.read.text.start;
            prefix += &" ".repeat(indent);
        }
        if from == at && is_item(first) && self.paste_items(doc, here, at, text) {
            return true;
        }
        let lines = text.replace('\n', &format!("\n{prefix}"));
        let gap = format!("\n{}\n{prefix}", prefix.trim_end());
        let has_blocks = is_block(first) || is_block(last) || text.contains("\n\n");
        let is_heading = matches!(here.read.kind, Kind::Heading(_));
        if let Some(sign) = here
            .chars
            .iter()
            .position(|c| *c == '#')
            .filter(|_| is_heading && before && has_blocks)
        {
            // Blocks go before a heading, or take the place of an empty one.
            let from = here.start + sign;
            let to = if after { here.end() } else { from };
            let caret = from + lines.chars().count();
            let new = if after { lines } else { lines + &gap };
            let mut edits = vec![Edit::new(from..to, new)];
            edits.extend(self.gap_before(doc, here.line + 1, 0).filter(|_| after));
            make(doc, edits, caret, doc::Kind::Whole);
            return true;
        }
        if from == at
            && (has_blocks || is_heading)
            && let Some(para) = self.para_at(doc, at)
        {
            let index = para.index(at);
            let spaces = para.text[..index].iter().rev().take_while(|c| c.is_whitespace());
            let spaces: String = spaces.collect();
            let (start, end) = if has_blocks {
                gaps(doc, &para, index, &gap)
            } else {
                (if before { "" } else { &*spaces }, "")
            };
            // The signs at the end of a heading stay with its first part.
            let signs = self.heading_end(doc, &para).filter(|_| index > 0 || !has_blocks);
            let next = signs.as_ref().map_or(here.line, |end| doc.text().char_to_line(end.end)) + 1;
            let under = signs.clone().filter(|_| next > here.line + 1).map(|end| doc.slice(end));
            let start = under.unwrap_or_default() + start + &lines;
            let (edit, caret) = self.cut_at(doc, &para, index, &start, end);
            let gap = self.gap_before(doc, next, here.containers().len());
            let edits = [edit].into_iter().chain(signs.map(|end| Edit::new(end, "")));
            make(
                doc,
                edits.chain(gap.filter(|_| end.is_empty())).collect(),
                caret,
                doc::Kind::Whole,
            );
            return true;
        }
        if from == at {
            return self.insert_in_text(doc, at, &lines, doc::Kind::Whole);
        }
        let new = lines;
        let caret = from + new.chars().count();
        make(doc, vec![Edit::new(from..at, new)], caret, doc::Kind::Whole);
        true
    }
}

impl Markdown {
    /// Pastes items beside an item without others inside of it, as ones of the same list. False in
    /// the middle of its text.
    fn paste_items(&mut self, doc: &mut Document, here: &Here, at: usize, text: &str) -> bool {
        let block = self.lines.block(here.line);
        let first = self.here(doc, block.start);
        let Some((item, para)) = first.read.item.as_ref().zip(self.para_at(doc, at)) else {
            return false;
        };
        let (index, depth) = (para.index(at), first.containers().len() - 1);
        let prefix = prefix_of(&first.containers()[..depth]);
        let lines = text.replace('\n', &format!("\n{prefix}"));
        let (edit, caret) = if before_spaces(&para, index) == 0 {
            let start = first.start + item.marker.start;
            let caret = start + lines.chars().count();
            (Edit::new(start..start, format!("{lines}\n{prefix}")), caret)
        } else if after_spaces(&para, index) == para.text.len()
            && self.items_end(doc, first.line, depth, first.line) == block.end
        {
            let lines = format!("\n{prefix}{lines}");
            let caret = para.end() + lines.chars().count();
            (Edit::new(para.end()..para.end(), lines), caret)
        } else {
            return false;
        };
        make(doc, vec![edit], caret, doc::Kind::Whole);
        true
    }
}

/// True for a line that is not only text.
pub fn is_block(line: &str) -> bool {
    let read = read_alone(line);
    read.kind != Kind::Paragraph || !read.after.containers().is_empty()
}

/// What a line is without any others.
fn read_alone(line: &str) -> blocks::Line {
    let line: Vec<char> = line.trim_start().chars().collect();
    blocks::read(&blocks::State::default(), &line, &Closed)
}

/// What parts blocks from the text before and after them in a paragraph, which can go on in the
/// lines above and below.
fn gaps<'a>(doc: &Document, para: &Para, index: usize, gap: &'a str) -> (&'a str, &'a str) {
    let gap_beside = |part: Range<usize>| {
        let part = Rich::new(para, part, |r| doc.slice(r));
        if part.cells.iter().all(|c| c.shown.is_whitespace()) {
            ""
        } else {
            gap
        }
    };
    (gap_beside(0..index), gap_beside(index..para.text.len()))
}

/// True right before or after a sign, where the looks of the text can change.
fn is_beside_sign(para: &Para, index: usize) -> bool {
    let touches =
        |s: &Span| !s.open.is_empty() && [s.open.start, s.open.end, s.close.start, s.close.end].contains(&index);
    para.spans.iter().any(touches)
}

/// True for one sign that is typed inside of bold text, for example, right beside a sign of the same
/// kind. The two would become one, and the text after it would go before it.
fn is_inside_same(para: &Para, index: usize, text: &str) -> bool {
    let mut chars = text.chars();
    let (Some(sign), None) = (chars.next(), chars.next()) else {
        return false;
    };
    let is_beside = |s: &Span| {
        let at_edge = s.open.end == index || s.close.start == index;
        at_edge && !s.open.is_empty() && !s.close.is_empty() && para.text[s.open.start] == sign
    };
    "*_~".contains(sign) && para.spans.iter().any(is_beside)
}

/// The nearest place that is not in the middle of a sign.
pub fn outside_signs(para: &Para, index: usize) -> usize {
    for span in &para.spans {
        if span.open.start < index && index < span.open.end {
            return span.open.end;
        }
        if span.close.start < index && index < span.close.end {
            return span.close.start;
        }
    }
    index
}

/// For reading a line alone, as if every fence and comment had an end.
pub struct Closed;

impl blocks::Ahead for Closed {
    fn next(&self) -> Vec<char> {
        Vec::new()
    }

    fn closes(&self, _: char, _: usize) -> bool {
        true
    }

    fn comment_ends(&self) -> bool {
        true
    }
}
