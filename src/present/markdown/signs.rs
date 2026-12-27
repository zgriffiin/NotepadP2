//! The signs at the start of a line, and the parts of a line.

use super::blocks::{Ahead, Container, HtmlEnd};
use super::inline::url;
use std::ops::Range;
use std::sync::Arc;

/// Walks over a line, and counts columns so that a tab is as wide as it looks.
pub struct Cursor<'a> {
    pub text: &'a [char],
    pub at: usize,
    pub col: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(text: &'a [char]) -> Self {
        Self { text, at: 0, col: 0 }
    }

    pub fn rest(&self) -> &'a [char] {
        &self.text[self.at..]
    }

    pub fn step(&mut self) {
        self.col += match self.text[self.at] {
            '\t' => 4 - self.col % 4,
            _ => 1,
        };
        self.at += 1;
    }

    /// The width of the spaces here.
    pub fn indent(&self) -> usize {
        let mut ahead = Cursor { ..*self };
        while matches!(ahead.rest().first(), Some(' ' | '\t')) {
            ahead.step();
        }
        ahead.col - self.col
    }

    pub fn is_blank(&self) -> bool {
        self.rest().iter().all(|c| c.is_whitespace())
    }

    /// Goes over spaces, up to this width.
    pub fn skip(&mut self, width: usize) {
        let to = self.col + width;
        while self.col < to && matches!(self.rest().first(), Some(' ' | '\t')) {
            self.step();
        }
    }

    pub fn skip_spaces(&mut self) {
        self.skip(usize::MAX - self.col);
    }

    /// Goes over a `>` with the space after it.
    pub fn quote(&mut self) -> bool {
        let spaces = self.rest().iter().take_while(|c| **c == ' ').count();
        if spaces > 3 || self.rest().get(spaces) != Some(&'>') {
            return false;
        }
        self.skip(spaces);
        self.step();
        self.skip(1);
        true
    }

    /// Goes into the containers that go on in this line, and returns how many do.
    pub fn enter(&mut self, containers: &[Container]) -> usize {
        for (depth, container) in containers.iter().enumerate() {
            let goes_on = if container.is_quote() {
                self.quote()
            } else if self.is_blank() || self.indent() >= container.indent() {
                self.skip(container.indent());
                true
            } else {
                false
            };
            if !goes_on {
                return depth;
            }
        }
        containers.len()
    }
}

pub struct Marker {
    pub container: Container,
    pub range: Range<usize>,
}

/// The bullet or number at the cursor, after its spaces.
pub fn marker(cursor: &Cursor<'_>) -> Option<Marker> {
    let spaces = cursor.rest().iter().take_while(|c| **c == ' ').count();
    let rest = &cursor.rest()[spaces..];
    let digits = rest.iter().take(9).take_while(|c| c.is_ascii_digit()).count();
    let sign = *rest.get(digits)?;
    let fits = if digits == 0 {
        matches!(sign, '-' | '+' | '*')
    } else {
        matches!(sign, '.' | ')')
    };
    if !fits || rest.get(digits + 1).is_some_and(|c| !c.is_whitespace()) {
        return None;
    }
    let number: String = rest[..digits].iter().collect();
    let start = cursor.at + spaces;
    Some(Marker {
        container: Container {
            sign: sign as u8,
            indent: 0,
            number: number.parse().unwrap_or(0),
        },
        range: start..start + digits + 1,
    })
}

/// The spaces and tabs of a line from `base` on, and others that are `by` columns wider or
/// narrower. Tabs stay tabs.
pub fn indented(line: &[char], base: usize, by: isize) -> (Range<usize>, String) {
    let mut cursor = Cursor::new(line);
    while cursor.at < base {
        cursor.step();
    }
    let start = cursor.col;
    cursor.skip_spaces();
    let spaces = base..cursor.at;
    let to = start + (cursor.col - start).saturating_add_signed(by);
    if !line[spaces.clone()].contains(&'\t') {
        let gone = (cursor.col - start).saturating_sub(to - start);
        return if by > 0 {
            (base..base, " ".repeat(by.unsigned_abs()))
        } else {
            (base..base + gone, String::new())
        };
    }
    let (mut col, mut text) = (start, String::new());
    while col < to {
        let next = col + 4 - col % 4;
        let is_tab = next <= to;
        text.push(if is_tab { '\t' } else { ' ' });
        col = if is_tab { next } else { col + 1 };
    }
    (spaces, text)
}

/// The column of a character of a line.
pub fn column(line: &[char], at: usize) -> usize {
    let mut cursor = Cursor::new(line);
    while cursor.at < at {
        cursor.step();
    }
    cursor.col
}

/// A line of three or more `-`, `*` or `_`.
pub fn is_rule(text: &[char]) -> bool {
    let mut signs = text.iter().filter(|c| !c.is_whitespace());
    let Some(first) = signs.next().filter(|c| matches!(c, '-' | '*' | '_')) else {
        return false;
    };
    let others = signs.try_fold(0, |n, c| (c == first).then_some(n + 1));
    others.is_some_and(|n| n >= 2)
}

/// The level that a line of `=` or `-` gives the text above it. One sign alone is more likely
/// the start of something else.
pub fn underline(text: &[char]) -> Option<u8> {
    let end = text.iter().rposition(|c| !c.is_whitespace())? + 1;
    let sign = text[0];
    let level = match sign {
        '=' => 1,
        '-' => 2,
        _ => return None,
    };
    (end >= 2 && text[..end].iter().all(|c| *c == sign)).then_some(level)
}

/// The sign and the length of a code fence, and whether nothing else is on the line.
pub fn fence(text: &[char]) -> Option<(char, usize, bool)> {
    let sign = *text.first().filter(|c| matches!(c, '`' | '~'))?;
    let len = text.iter().take_while(|c| **c == sign).count();
    let info = &text[len..];
    let fits = len >= 3 && !(sign == '`' && info.contains(&'`'));
    fits.then(|| (sign, len, info.iter().all(|c| c.is_whitespace())))
}

/// Without the spaces at both ends.
pub fn trim(text: &[char], range: Range<usize>) -> Range<usize> {
    let inside = &text[range.clone()];
    let Some(first) = inside.iter().position(|c| !c.is_whitespace()) else {
        return range.start..range.start;
    };
    let last = inside.iter().rposition(|c| !c.is_whitespace()).unwrap_or(first);
    range.start + first..range.start + last + 1
}

/// Where the texts of the cells of a table row are.
pub fn cells(text: &[char], row: Range<usize>) -> Vec<Range<usize>> {
    let row = trim(text, row);
    let mut cells = Vec::new();
    let mut start = row.start + usize::from(text.get(row.start) == Some(&'|') && !row.is_empty());
    let mut at = start;
    while at < row.end {
        match text[at] {
            '\\' => at += 1,
            '|' => {
                cells.push(cell(text, start..at));
                start = at + 1;
            }
            _ => {}
        }
        at += 1;
    }
    if start < row.end {
        cells.push(cell(text, start..row.end));
    }
    cells
}

/// The text `range` of a line, with the spaces after it up to the caret at `at`: one that was only
/// just typed at the end of a cell or of a closed heading is a part of its text.
pub fn reach(line: &[char], range: Range<usize>, at: usize) -> Range<usize> {
    let spaces = line.get(range.end..at);
    let goes_on = spaces.is_some_and(|spaces| spaces.iter().all(|c| c.is_whitespace()));
    range.start..if goes_on { at } else { range.end }
}

/// The cell of a row that holds the place `at`, and its text.
pub fn cell_at(line: &[char], row: Range<usize>, at: usize) -> Option<(usize, Range<usize>)> {
    let cells = cells(line, row);
    let mut reached = cells.into_iter().map(|cell| reach(line, cell, at)).enumerate();
    let last = reached.clone().next_back();
    reached.find(|(_, cell)| at <= cell.end).or(last)
}

fn cell(text: &[char], room: Range<usize>) -> Range<usize> {
    let inside = trim(text, room.clone());
    if inside.is_empty() {
        // The caret in an empty cell stands after the first space, away from the sign.
        let at = (room.start + 1).min(room.end);
        return at..at;
    }
    inside
}

/// How the columns of a table line up, from the line of dashes under its first row.
pub fn alignments(text: &[char], row: Range<usize>) -> Option<Vec<eframe::egui::Align>> {
    use eframe::egui::Align;
    if !text[row.clone()].iter().any(|c| matches!(c, '|' | ':')) {
        return None;
    }
    let cells = cells(text, row);
    let align = |cell: &Range<usize>| {
        let cell = &text[cell.clone()];
        let (left, right) = (cell.first() == Some(&':'), cell.len() > 1 && cell.last() == Some(&':'));
        let dashes = &cell[usize::from(left)..cell.len() - usize::from(right)];
        let fits = !dashes.is_empty() && dashes.iter().all(|c| *c == '-');
        fits.then_some(match (left, right) {
            (true, true) => Align::Center,
            (false, true) => Align::Max,
            _ => Align::Min,
        })
    };
    cells.iter().map(align).collect()
}

pub const HTML_BLOCKS: &str = " address article aside base basefont blockquote body caption center col colgroup dd \
    details dialog dir div dl dt fieldset figcaption figure footer form frame frameset h1 h2 h3 h4 h5 h6 head \
    header hr html iframe legend li link main menu menuitem nav noframes ol optgroup option p param search \
    section summary table tbody td tfoot th thead title tr track ul ";

/// A name with more characters than this is not one of a tag above.
const LONGEST_TAG: usize = 20;

/// Where a block of HTML that starts here ends. `interrupts` is true inside a paragraph.
pub fn html(text: &[char], interrupts: bool, ahead: &dyn Ahead) -> Option<HtmlEnd> {
    if text.first() != Some(&'<') {
        return None;
    }
    if text.starts_with(&['<', '!', '-', '-']) {
        let ends = ahead.comment_ends();
        return Some(if ends { HtmlEnd::Comment } else { HtmlEnd::Blank });
    }
    let slashes = text[1..].iter().take_while(|c| **c == '/').count();
    let name = text[1 + slashes..].iter().take(LONGEST_TAG);
    let name: String = name.take_while(|c| c.is_ascii_alphanumeric() || **c == '-').collect();
    let name = name.to_lowercase();
    // `<premise>` is not `<pre>`.
    let after = text.get(1 + slashes + name.len());
    let is_whole = !name.is_empty() && after.is_none_or(|c| c.is_whitespace() || matches!(c, '>' | '/'));
    if is_whole && slashes == 0 && ["script", "style", "pre"].contains(&name.as_str()) {
        return Some(HtmlEnd::Tag);
    }
    if is_whole && HTML_BLOCKS.contains(&format!(" {name} ")) {
        return Some(HtmlEnd::Blank);
    }
    // Any other tag counts when it is alone on its line.
    let end = text.iter().rposition(|c| !c.is_whitespace())?;
    let alone = text[end] == '>' && text[1..end].iter().all(|c| !matches!(c, '<' | '>' | '@'));
    let is_address = text.contains(&':') && !text.contains(&'=');
    (alone && !interrupts && !name.is_empty() && !is_address).then_some(HtmlEnd::Blank)
}

pub fn html_ends(end: HtmlEnd, text: &[char]) -> bool {
    let line: String = text.iter().collect::<String>().to_lowercase();
    match end {
        HtmlEnd::Blank => false,
        HtmlEnd::Comment => line.contains("-->"),
        HtmlEnd::Tag => ["</script>", "</style>", "</pre>"].iter().any(|tag| line.contains(tag)),
    }
}

/// `[name]: address`, which can have a title after it, but not a footnote. With more text than
/// that, it is an ordinary note such as `[Anna]: ask about the fee`.
pub fn definition(text: &[char]) -> Option<(String, Arc<str>)> {
    if text.first() != Some(&'[') || text.get(1) == Some(&'^') {
        return None;
    }
    let close = text.iter().position(|c| *c == ']').filter(|&close| close > 1)?;
    if text.get(close + 1) != Some(&':') {
        return None;
    }
    let start = trim(text, close + 2..text.len()).start;
    let (url, end) = url(text, start)?;
    let title = trim(text, end..text.len());
    let is_title = match &text[title.clone()] {
        [] => true,
        ['"', .., '"'] | ['\'', .., '\''] | ['(', .., ')'] => title.start > end,
        _ => false,
    };
    (end > start && is_title).then(|| (name_of(&text[1..close]), url.into()))
}

/// The name of a link, in the form in which names are compared.
pub fn name_of(text: &[char]) -> String {
    let text: String = text.iter().collect::<String>().to_lowercase();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `[ ]` or `[x]` with a space after it.
pub fn task(text: &[char]) -> bool {
    matches!(text, ['[', ' ' | 'x' | 'X', ']', ' ' | '\t', ..])
}

/// The level of a heading and where its text is.
pub fn heading(text: &[char]) -> Option<(u8, Range<usize>)> {
    let level = text.iter().take_while(|c| **c == '#').count();
    // Without a space after them, the signs are not a heading yet.
    if !(1..=6).contains(&level) || !text.get(level).is_some_and(|c| c.is_whitespace()) {
        return None;
    }
    let inside = trim(text, level..text.len());
    if inside.is_empty() {
        return Some((level as u8, level + 1..text.len()));
    }
    let start = inside.start;
    let content = &text[inside.clone()];
    let signs = content.iter().rev().take_while(|c| **c == '#').count();
    let before = content.len() - signs;
    let closed = signs > 0 && (before == 0 || content[before - 1].is_whitespace());
    // A space that was typed at the end of the text is part of it.
    let end = if closed {
        trim(text, start..start + before).end
    } else {
        text.len()
    };
    Some((level as u8, start..end.max(start)))
}
