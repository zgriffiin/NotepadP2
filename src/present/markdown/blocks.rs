//! What one line of Markdown is, given what was open before it: a heading, a list item, a line
//! of code, a row of a table. It follows CommonMark and the tables of GitHub.

use super::signs::{
    Cursor, Marker, alignments, cells, definition, fence, heading, html, html_ends, is_rule, marker, task, trim,
    underline,
};
use std::ops::Range;

/// How many quotes and lists inside each other are told apart.
const DEEPEST: usize = 6;

/// A quote or a list item that lines are inside of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Container {
    /// `>` for a quote, the bullet of an item, or the sign after the number of an item.
    pub sign: u8,
    /// How far the text of an item is indented.
    pub indent: u8,
    /// The number of an item in a numbered list, counted from the first one.
    pub number: u32,
}

impl Container {
    pub fn is_quote(self) -> bool {
        self.sign == b'>'
    }

    /// The number and the sign after it, as in `1.` or `1)`.
    pub fn number(self) -> String {
        format!("{}{}", self.number, char::from(self.sign))
    }

    pub fn is_numbered(self) -> bool {
        matches!(self.sign, b'.' | b')')
    }

    pub fn indent(self) -> usize {
        usize::from(self.indent)
    }
}

/// The block that goes on after a line, inside the quotes and items.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Leaf {
    #[default]
    None,
    Paragraph,
    /// The first row of a table with so many columns, with its line of dashes to come.
    TableHead(u16),
    Table(u16),
    Fence {
        sign: u8,
        len: u8,
        indent: u8,
    },
    Front,
    Html(HtmlEnd),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HtmlEnd {
    Blank,
    Comment,
    /// The end tag of `<script>`, `<style>` or `<pre>`.
    Tag,
}

/// What is open after a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    open: [Container; DEEPEST],
    depth: u8,
    pub leaf: Leaf,
}

impl State {
    pub fn containers(&self) -> &[Container] {
        &self.open[..usize::from(self.depth)]
    }

    fn cut(&mut self, depth: usize) {
        self.open[depth..].fill(Container::default());
        self.depth = u8::try_from(depth).unwrap_or(u8::MAX);
        self.leaf = Leaf::None;
    }

    fn push(&mut self, container: Container) {
        if let Some(place) = self.open.get_mut(usize::from(self.depth)) {
            *place = container;
            self.depth += 1;
        }
    }

    pub fn front_matter() -> Self {
        Self {
            leaf: Leaf::Front,
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Blank,
    Paragraph,
    Heading(u8),
    /// The line under a heading that is made of `=` or `-`, with the level it gives.
    Underline(u8),
    Rule,
    FenceOpen,
    FenceClose,
    /// A fence without an end, which shows as it is.
    FenceAlone,
    Code,
    /// The line before and the line after the settings at the top of a file.
    FrontEdge,
    Front,
    Html,
    TableHead,
    TableRule,
    TableRow,
    /// A row with more cells than its table has columns, which shows as it is.
    WideRow,
    /// The address of a link that is used by name elsewhere.
    Definition,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The bullet or the number with its sign.
    pub marker: Range<usize>,
    /// The place of the mark between the brackets of a check box.
    pub task: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub kind: Kind,
    pub after: State,
    /// True when the line goes on with the paragraph of the line before it.
    pub continues: bool,
    /// The list item that starts on this line.
    pub item: Option<Item>,
    /// Where the text of the line is, without the signs around it.
    pub text: Range<usize>,
}

/// What a line may need to know about the lines after it.
pub trait Ahead {
    fn next(&self) -> Vec<char>;
    /// True when a later line ends a fence of this sign and length.
    fn closes(&self, sign: char, len: usize) -> bool;
    /// True when `-->` comes soon.
    fn comment_ends(&self) -> bool;
}

/// What is known while a line is read.
struct Reader<'a> {
    cursor: Cursor<'a>,
    state: State,
    item: Option<Item>,
    /// True while the line may go on with the paragraph before it.
    continues: bool,
    ahead: &'a dyn Ahead,
}

/// Reads one line, given what was open `before` it.
pub fn read(before: &State, text: &[char], ahead: &dyn Ahead) -> Line {
    let mut cursor = Cursor::new(text);
    let kept = cursor.enter(before.containers());
    let all = kept == before.containers().len();
    let mut reader = Reader {
        cursor,
        state: *before,
        item: None,
        continues: all && before.leaf == Leaf::Paragraph,
        ahead,
    };
    if all && let Some(line) = reader.inside(before.leaf) {
        return line;
    }
    if reader.cursor.is_blank() {
        reader.state.cut(kept);
        return reader.line(Kind::Blank, text.len());
    }
    let started = reader.start_containers(before, kept);
    if !started && !all {
        if before.leaf == Leaf::Paragraph && !reader.starts_block() {
            reader.continues = true;
            return reader.paragraph();
        }
        reader.state.cut(kept);
    }
    reader.leaf(if started || !all { Leaf::None } else { before.leaf })
}

impl Reader<'_> {
    /// Finishes the line: its text goes from the cursor to `end`.
    fn line(&mut self, kind: Kind, end: usize) -> Line {
        Line {
            kind,
            after: self.state,
            continues: self.continues && kind == Kind::Paragraph,
            item: self.item.take(),
            text: self.cursor.at.min(end)..end,
        }
    }

    /// A line inside code, front matter or HTML, where signs mean nothing.
    fn inside(&mut self, leaf: Leaf) -> Option<Line> {
        let (rest, end) = (self.cursor.rest(), self.cursor.text.len());
        match leaf {
            Leaf::Fence { sign, len, indent } => {
                let spaces = self.cursor.indent();
                let closes = spaces < 4
                    && fence(&rest[rest.iter().take_while(|c| c.is_whitespace()).count()..])
                        .is_some_and(|(s, l, alone)| alone && s == char::from(sign) && l >= usize::from(len));
                if closes {
                    self.state.leaf = Leaf::None;
                    return Some(self.line(Kind::FenceClose, end));
                }
                self.cursor.skip(usize::from(indent));
                Some(self.line(Kind::Code, end))
            }
            Leaf::Front => {
                let edge: String = rest.iter().collect();
                let closes = matches!(edge.trim_end(), "---" | "...");
                if closes {
                    self.state.leaf = Leaf::None;
                }
                Some(self.line(if closes { Kind::FrontEdge } else { Kind::Front }, end))
            }
            Leaf::Html(ends) if ends != HtmlEnd::Blank || !self.cursor.is_blank() => {
                if html_ends(ends, rest) {
                    self.state.leaf = Leaf::None;
                }
                Some(self.line(Kind::Html, end))
            }
            _ => None,
        }
    }

    /// Goes into the quotes and list items that start on this line. True when there are any.
    fn start_containers(&mut self, before: &State, kept: usize) -> bool {
        let mut depth = kept;
        while depth < 2 * DEEPEST && self.cursor.indent() < 4 {
            let spaces = self.cursor.rest().iter().take_while(|c| c.is_whitespace()).count();
            let rest = &self.cursor.rest()[spaces..];
            if is_rule(rest) || (self.continues && underline(rest).is_some()) {
                break;
            }
            let container = if self.cursor.quote() {
                Container {
                    sign: b'>',
                    ..Container::default()
                }
            } else if let Some(found) = marker(&self.cursor).filter(|m| self.may_start(m)) {
                let sibling = before.containers().get(depth).filter(|_| depth == kept);
                self.start_item(found, sibling)
            } else {
                break;
            };
            if depth == kept {
                self.state.cut(kept);
                self.continues = false;
            }
            self.state.push(container);
            depth += 1;
            if self.cursor.is_blank() {
                break;
            }
        }
        depth > kept
    }

    /// Inside a paragraph, only an item with text starts a list, and only with number 1.
    fn may_start(&self, marker: &Marker) -> bool {
        let empty = self.cursor.text[marker.range.end..].iter().all(|c| c.is_whitespace());
        !self.continues || (!empty && (!marker.container.is_numbered() || marker.container.number == 1))
    }

    fn start_item(&mut self, marker: Marker, sibling: Option<&Container>) -> Container {
        let Marker { mut container, range } = marker;
        let col = self.cursor.col;
        self.cursor.skip_spaces();
        while self.cursor.at < range.end {
            self.cursor.step();
        }
        let spaces = self.cursor.indent();
        let wide = self.cursor.is_blank() || spaces > 4;
        self.cursor.skip(if wide { 1 } else { spaces });
        let indent = self.cursor.col - col;
        container.indent = u8::try_from(indent.max(range.len() + 1)).unwrap_or(u8::MAX);
        if let Some(before) = sibling.filter(|s| s.sign == container.sign && s.is_numbered()) {
            container.number = before.number.saturating_add(1);
        }
        let task = task(self.cursor.rest()).then(|| self.cursor.at + 1);
        if task.is_some() {
            (0..3).for_each(|_| self.cursor.step());
            self.cursor.skip(1);
        }
        self.item = Some(Item { marker: range, task });
        container
    }

    /// True for text that ends the paragraph before it.
    fn starts_block(&self) -> bool {
        let spaces = self.cursor.rest().iter().take_while(|c| c.is_whitespace()).count();
        let rest = &self.cursor.rest()[spaces..];
        self.cursor.indent() < 4
            && (is_rule(rest)
                || heading(rest).is_some()
                || self.opens_fence(rest)
                || html(rest, true, self.ahead).is_some())
    }

    fn opens_fence(&self, rest: &[char]) -> bool {
        fence(rest).is_some_and(|(sign, len, _)| self.ahead.closes(sign, len))
    }

    fn paragraph(&mut self) -> Line {
        self.cursor.skip_spaces();
        self.state.leaf = Leaf::Paragraph;
        self.line(Kind::Paragraph, self.cursor.text.len())
    }

    /// What the text of the line is, after the signs of quotes and items.
    fn leaf(&mut self, before: Leaf) -> Line {
        self.state.leaf = Leaf::None;
        let end = self.cursor.text.len();
        if self.item.is_some() && self.cursor.at == end && self.cursor.text.last().is_some_and(|c| *c != ' ') {
            // A bullet that was only just typed is a sign as long as no space follows it.
            if let Some(item) = self.item.take_if(|item| item.task.is_none()) {
                self.cursor.at = item.marker.start;
                self.state.cut(self.state.containers().len() - 1);
            }
            return self.line(Kind::Paragraph, end);
        }
        if self.cursor.is_blank() {
            let kind = if self.item.is_some() {
                Kind::Paragraph
            } else {
                Kind::Blank
            };
            return self.line(kind, end);
        }
        let indent = self.cursor.indent();
        if indent >= 4 {
            if self.continues {
                return self.paragraph();
            }
            self.cursor.skip(4);
            return self.line(Kind::Code, end);
        }
        let start = self.cursor.at + self.cursor.rest().iter().take_while(|c| c.is_whitespace()).count();
        let rest = &self.cursor.text[start..];
        if let Some(level) = underline(rest).filter(|_| self.continues) {
            return self.line(Kind::Underline(level), end);
        }
        if is_rule(rest) {
            return self.line(Kind::Rule, end);
        }
        if let Some((level, text)) = heading(rest) {
            self.cursor.at = start + text.start;
            return self.line(Kind::Heading(level), start + text.end);
        }
        self.block(before, start, indent)
    }

    /// Code, HTML, a definition, a table, or else a paragraph.
    fn block(&mut self, before: Leaf, start: usize, indent: usize) -> Line {
        let end = self.cursor.text.len();
        let rest = &self.cursor.text[start..];
        if let Some((sign, len, _)) = fence(rest) {
            if !self.ahead.closes(sign, len) {
                return self.line(Kind::FenceAlone, end);
            }
            self.state.leaf = Leaf::Fence {
                sign: sign as u8,
                len: u8::try_from(len).unwrap_or(u8::MAX),
                indent: u8::try_from(indent).unwrap_or(0),
            };
            let info = trim(self.cursor.text, start + len..end);
            self.cursor.at = info.start;
            return self.line(Kind::FenceOpen, info.end);
        }
        if let Some(ends) = html(rest, self.continues, self.ahead) {
            if !html_ends(ends, rest) {
                self.state.leaf = Leaf::Html(ends);
            }
            return self.line(Kind::Html, end);
        }
        if !self.continues && definition(rest).is_some() {
            return self.line(Kind::Definition, end);
        }
        match before {
            Leaf::TableHead(columns) => {
                self.state.leaf = Leaf::Table(columns);
                return self.line(Kind::TableRule, end);
            }
            Leaf::Table(columns) => {
                self.state.leaf = before;
                let is_wide = cells(self.cursor.text, start..end).len() > usize::from(columns);
                return self.line(if is_wide { Kind::WideRow } else { Kind::TableRow }, end);
            }
            _ => {}
        }
        if let Some(columns) = self.heads_table(start) {
            self.state.leaf = Leaf::TableHead(columns);
            return self.line(Kind::TableHead, end);
        }
        self.paragraph()
    }

    /// The number of columns, when the next line is the line of dashes of a table with as many.
    fn heads_table(&self, start: usize) -> Option<u16> {
        let text = self.cursor.text;
        if !text[start..].contains(&'|') {
            return None;
        }
        let next = self.ahead.next();
        let mut cursor = Cursor::new(&next);
        let inside = cursor.enter(self.state.containers()) == self.state.containers().len();
        let columns = inside
            .then(|| alignments(&next, cursor.at..next.len()))
            .flatten()
            .map(|a| a.len());
        let columns = columns.filter(|n| *n > 0 && *n == cells(text, start..text.len()).len())?;
        u16::try_from(columns).ok()
    }
}
