//! Links: the one at the caret, and how one is made, changed and removed.

use super::Markdown;
use super::blocks::Kind;
use super::compose::{Marked, looks, looks_of_first, window};
use super::edit::{make, smallest};
use super::format::joined;
use super::inline::{self, Span};
use super::para::Para;
use super::rich::{Mark, Rich};
use crate::doc::{self, Document, Edit, Selection};
use crate::present::Link;
use std::ops::Range;
use std::sync::Arc;

impl Markdown {
    /// The link around the selection, and its place.
    fn link_around(&self, doc: &Document) -> Option<(Span, Para)> {
        let range = doc.selection().range();
        let para = self.para_at(doc, range.start)?;
        let (a, b) = (para.index(range.start), para.index(range.end));
        let holds = |s: &&Span| {
            let is_link = matches!(s.kind, inline::Kind::Link(_) | inline::Kind::Address(_));
            is_link && s.inside().start <= a && b <= s.inside().end
        };
        let span = para.spans.iter().find(holds)?.clone();
        (range.end <= para.end()).then_some((span, para))
    }

    /// The address of the link at the caret.
    pub fn address_here(&self, doc: &Document) -> Option<Arc<str>> {
        match self.link_around(doc)?.0.kind {
            inline::Kind::Link(address) | inline::Kind::Address(address) => Some(address),
            _ => None,
        }
    }

    fn picture_here(&self, doc: &Document) -> Option<Arc<str>> {
        let at = doc.selection().head;
        let para = self.para_at(doc, at)?;
        let index = para.index(at);
        para.spans.iter().find_map(|span| match &span.kind {
            inline::Kind::Image(address) if span.whole().start <= index && index <= span.whole().end => {
                Some(address.clone())
            }
            _ => None,
        })
    }

    /// The link at the caret, or the selected text to make one of. `None` where there cannot be
    /// one, as in code.
    pub fn link_here(&self, doc: &Document) -> Option<Link> {
        let range = doc.selection().range();
        if let Some((span, para)) = self.link_around(doc) {
            return Some(Link {
                text: self.shown(doc, para.at[span.open.end]..para.at[span.close.start]),
                address: self.address_here(doc)?.to_string(),
            });
        }
        let is_closed = |para: Para| {
            let (a, b) = (para.index(range.start), para.index(range.end));
            let holds = |s: &Span| {
                let is_code = matches!(s.kind, inline::Kind::Code) && range.is_empty();
                is_code || matches!(s.kind, inline::Kind::Image(_))
            };
            range.end <= para.end() && para.around(a).any(|s| holds(s) && b <= s.inside().end)
        };
        if self.para_at(doc, range.start).is_some_and(is_closed) {
            return None;
        }
        let parts = self.selected_parts(doc);
        let can_be = if range.is_empty() {
            let line = doc.text().char_to_line(range.start);
            self.is_blank(line) || self.para_at(doc, range.start).is_some()
        } else {
            !parts.is_empty()
        };
        let texts: Vec<String> = parts.into_iter().map(|part| self.shown(doc, part)).collect();
        can_be.then(|| Link {
            text: texts.join(" "),
            address: String::new(),
        })
    }

    /// The text of a range as it shows, on one line.
    fn shown(&self, doc: &Document, range: Range<usize>) -> String {
        let Some(para) = self.para_at(doc, range.start) else {
            return String::new();
        };
        let inside = para.index(range.start)..para.index(range.end);
        let rich = Rich::new(&para, inside, |r| doc.slice(r));
        let shown = rich.cells.iter().map(|c| if c.shown == '\n' { ' ' } else { c.shown });
        shown.collect()
    }

    /// Makes a link of the selected text, or changes the one at the caret. Without an address,
    /// only the text stays.
    pub fn set_link(&mut self, doc: &mut Document, link: &Link) {
        let Some(old) = self.link_here(doc) else { return };
        if let Some((span, para)) = self.link_around(doc) {
            return self.change_link(doc, &span, &para, link, &old);
        }
        let address = written_address(link.address.trim());
        if address.is_empty() {
            return;
        }
        let range = doc.selection().range();
        let is_new = link.text != old.text || old.text.trim().is_empty();
        let parts = self.selected_parts(doc);
        if is_new && parts.len() > 1 {
            // The new text takes the place of all that was selected.
            let is_put = self.put(doc, range, "", doc::Kind::Whole);
            self.sync(doc);
            if let Some((span, para)) = self.link_around(doc)
                && matches!(span.kind, inline::Kind::Link(_))
            {
                // What is left of another link stays as it is.
                let is_start = para.index(doc.selection().head) == span.inside().start;
                let beside = if is_start { span.open.start } else { span.close.end };
                doc.select(Selection::caret(para.at[beside]));
            }
            if is_put && self.link_here(doc).is_some() {
                return self.set_link(doc, link);
            }
            // A very long line has no paragraphs.
            let new = format!("[{}]({address})", escaped(text_of(link)));
            return crate::edits::replace(doc, doc.selection().range(), &new, doc::Kind::Whole);
        }
        let text = is_new.then(|| text_of(link));
        if self.para_at(doc, range.start).is_none() && range.is_empty() {
            let new = format!("[{}]({address})", escaped(text.unwrap_or_default()));
            if !self.put(doc, range.clone(), &new, doc::Kind::Whole) {
                crate::edits::replace(doc, range, &new, doc::Kind::Whole);
            }
            return;
        }
        let parts = if range.is_empty() { vec![range] } else { parts };
        let (mut edits, mut caret) = (Vec::new(), doc.selection().head);
        let (mut added, mut removed) = (0, 0);
        for part in parts {
            let Some(para) = self.para_at(doc, part.start) else {
                continue;
            };
            let part = para.index(part.start)..para.index(part.end);
            let linked = self.linked(doc, &para, part, &address, text);
            caret = linked.selected.end + added - removed;
            if let Some(edit) = linked.edit {
                added += edit.text.chars().count();
                removed += edit.range.len();
                edits.push(edit);
            }
        }
        doc.apply(joined(doc, edits), Selection::caret(caret), doc::Kind::Whole);
    }

    /// The characters `range` of a paragraph, or `text` in place of them, as a link. The looks of
    /// the text stay, and links in it go.
    fn linked(&self, doc: &Document, para: &Para, range: Range<usize>, address: &str, text: Option<&str>) -> Marked {
        let range = whole_parts(para, range);
        let around = window(para, range.clone());
        let raw = |r| doc.slice(r);
        let mut rich = Rich::new(para, around.start..range.start, raw);
        let mut inside = Rich::new(para, range.clone(), raw);
        let after = Rich::new(para, range.end..around.end, raw);
        if let Some(text) = text {
            let marks = if inside.is_empty() {
                looks(para, range.start, &rich.cells, &after.cells)
            } else {
                looks_of_first(&inside.cells, &rich.cells)
            };
            let is_kept = |m: &&Mark| !matches!(m, Mark::Link(_) | Mark::Code(_));
            let marks: Vec<Mark> = marks.iter().filter(is_kept).copied().collect();
            inside = Rich::default();
            inside.push(text, &marks);
        }
        inside.link(address);
        if text.is_some() && self.is_in_table(doc, para.start()) {
            // Without the backslash, it would end the cell.
            let ends = inside.cells.iter_mut().filter(|c| c.shown == '|');
            ends.for_each(|cell| cell.raw = Some("\\|".into()));
        }
        rich.append(inside);
        let len = rich.cells.len();
        rich.append(after);
        let before = around.start.checked_sub(1).map(|i| para.text[i]);
        let written = rich.write(self.beside(before, para.text.get(around.end).copied()));
        let start = para.at[around.start];
        let end = start + len.checked_sub(1).map_or(0, |last| written.ends[last]);
        Marked {
            edit: smallest(doc, start..para.at[around.end], &written.text),
            selected: end..end,
        }
    }

    fn is_in_table(&self, doc: &Document, at: usize) -> bool {
        matches!(self.here_at(doc, at).read.kind, Kind::TableHead | Kind::TableRow)
    }

    fn change_link(&self, doc: &mut Document, span: &Span, para: &Para, link: &Link, old: &Link) {
        let whole = para.at[span.open.start]..para.at[span.close.end];
        let is_same = link.text == old.text;
        let address = written_address(link.address.trim());
        let is_bare = matches!(span.kind, inline::Kind::Address(_));
        let new = if (is_bare && link == old) || (is_bare && address.is_empty() && is_same) {
            return;
        } else if is_bare && is_same {
            // The text of a bare address is the address, so it changes with it.
            format!("[{}]({address})", escaped(link.address.trim()))
        } else {
            // The text keeps its looks when it stays the same.
            let text = if is_same {
                doc.slice(para.at[span.open.end]..para.at[span.close.start])
            } else if self.is_in_table(doc, whole.start) {
                escaped(text_of(link)).replace('|', "\\|")
            } else {
                escaped(text_of(link))
            };
            if address.is_empty() {
                text
            } else {
                format!("[{text}]({address})")
            }
        };
        let caret = whole.start + new.chars().count();
        let edits: Vec<Edit> = smallest(doc, whole, &new).into_iter().collect();
        make(doc, edits, caret, doc::Kind::Whole);
    }

    /// What is at the caret, for those who cannot see how it looks.
    pub fn name_here(&self, doc: &Document) -> String {
        let line = doc.text().char_to_line(doc.selection().head);
        // The line under a heading can say that it is one.
        let last = self.lines.kind(self.lines.block(line).end - 1);
        let block = match self.lines.kind(line) {
            Kind::Heading(level) => format!("Heading {level}"),
            Kind::Paragraph if let Kind::Underline(level) = last => format!("Heading {level}"),
            Kind::Code => "Code".into(),
            Kind::TableHead | Kind::TableRow => "Table".into(),
            _ => String::new(),
        };
        let link = self.address_here(doc).map(|address| format!("Link, {address}"));
        let link = link.or_else(|| Some(format!("Picture, {}", self.picture_here(doc)?)));
        let names: Vec<String> = [block].into_iter().chain(link).filter(|n| !n.is_empty()).collect();
        names.join(", ")
    }
}

/// The part to make a link of: without the spaces at its ends, and with all of a picture or an
/// address that it has a part of.
fn whole_parts(para: &Para, range: Range<usize>) -> Range<usize> {
    let mut range = range;
    let is_space = |i: usize| para.text[i].is_whitespace();
    if !range.clone().all(is_space) {
        while is_space(range.start) {
            range.start += 1;
        }
        while is_space(range.end - 1) {
            range.end -= 1;
        }
    }
    for span in &para.spans {
        let whole = span.whole();
        let is_one = matches!(span.kind, inline::Kind::Image(_) | inline::Kind::Address(_));
        if is_one && whole.start < range.end && range.start < whole.end {
            range = range.start.min(whole.start)..range.end.max(whole.end);
        }
    }
    range
}

/// The text for a link, which is its address when it has none.
fn text_of(link: &Link) -> &str {
    if link.text.trim().is_empty() {
        link.address.trim()
    } else {
        &link.text
    }
}

fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\").replace('[', "\\[").replace(']', "\\]")
}

/// The address as it is written in a link.
fn written_address(address: &str) -> String {
    let address = if address.starts_with("www.") {
        format!("https://{address}")
    } else if address.contains('@') && !address.contains([':', '/', '\\', ' ']) {
        format!("mailto:{address}")
    } else {
        // In a table, `|` would end the cell.
        address.replace(['<', '>', '\n'], "").replace('|', "%7C")
    };
    // A backslash before another sign, as at the end of a path, would hide that sign.
    let mut next = address.chars().skip(1);
    let address: String = address
        .chars()
        .map(|c| match next.next() {
            Some(after) if !after.is_ascii_punctuation() => c,
            _ if c == '\\' => '/',
            _ => c,
        })
        .collect();
    if address.contains([' ', '(', ')']) {
        format!("<{address}>")
    } else {
        address
    }
}
