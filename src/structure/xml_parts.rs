//! Cuts XML and HTML into tags, texts and the rest, and says what is wrong inside each.

use super::{Reading, is_space, shorten};
use crate::syntax::is_name;
use std::collections::HashSet;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    CData,
    Comment,
    Instruction,
    Declaration,
    /// A start tag.
    Start,
    /// A tag without content, such as `<br/>`.
    Empty,
    /// An end tag.
    Close,
}

/// A part of the text, in bytes.
#[derive(Clone, Debug)]
pub struct Part {
    pub kind: Kind,
    pub range: Range<usize>,
    /// The name in a tag.
    pub name: Range<usize>,
}

/// Goes through the parts of a text. They follow each other without gaps.
pub struct Parts<'a> {
    text: &'a str,
    html: bool,
    at: usize,
    /// The HTML element whose content is not HTML, such as a script.
    raw: Option<&'static str>,
}

impl<'a> Parts<'a> {
    pub fn new(text: &'a str, html: bool) -> Self {
        Self {
            text,
            html,
            at: 0,
            raw: None,
        }
    }

    pub fn next(&mut self, reading: &mut Reading<'_>) -> Option<Part> {
        let start = self.at;
        let rest = &self.text[start..];
        if rest.is_empty() {
            return None;
        }
        let mut name = start..start;
        let mut kind = Kind::Text;
        self.at = if let Some(raw) = self.raw.take() {
            start + rest.find(raw).unwrap_or(rest.len())
        } else if let Some((marked, end)) = marked(reading, rest, start) {
            kind = marked;
            end
        } else if is_tag(rest) {
            (kind, name) = self.tag(reading, start);
            self.at
        } else {
            self.text_end(reading, start)
        };
        if self.at == start {
            return self.next(reading);
        }
        Some(Part {
            kind,
            range: start..self.at,
            name,
        })
    }

    /// The end of the text from `start`, at the next tag. A lone "<" is reported and skipped.
    fn text_end(&self, reading: &mut Reading<'_>, start: usize) -> usize {
        let mut at = start;
        while let Some(found) = self.text[at..].find('<') {
            at += found;
            let rest = &self.text[at..];
            if is_tag(rest) || rest.starts_with("<!") || rest.starts_with("<?") {
                return at;
            }
            let space = rest[1..].len() - rest[1..].trim_start().len();
            let len = if rest.starts_with("</") || rest.starts_with("<>") {
                2
            } else {
                1
            };
            if rest.starts_with("</\u{a0}") {
                reading.check_no_break(at..at + 4);
            }
            reading.report(at..at + len, |line| match &rest[..len] {
                "</" => format!("The end tag </ on line {line} has no name."),
                "<>" => format!("The tag <> on line {line} has no name."),
                _ if space > 0 && looks_like_tag(&rest[1 + space..]) => {
                    format!("There is a space after the < on line {line}. Remove it, or write &lt; if it is not a tag.")
                }
                _ => format!("The < on line {line} must be written as &lt;."),
            });
            at += 1;
        }
        self.text.len()
    }

    /// Reads the tag at `start` and moves to its end.
    fn tag(&mut self, reading: &mut Reading<'_>, start: usize) -> (Kind, Range<usize>) {
        let closes = self.text[start..].starts_with("</");
        let name_start = start + 1 + usize::from(closes);
        let rest = &self.text[name_start..];
        let name = name_start..name_start + rest.find(|c| !is_name(c)).unwrap_or(rest.len());
        reading.check_no_break(name.clone());
        let mut tag = Tag {
            text: self.text,
            at: name.end,
            name: name.clone(),
            seen: HashSet::new(),
        };
        let empty = tag.finish(reading, start);
        self.at = tag.at;
        if closes {
            return (Kind::Close, name);
        }
        if self.html && !empty {
            self.raw = match &self.text[name.clone()] {
                "script" => Some("</script"),
                "style" => Some("</style"),
                _ => None,
            };
        }
        (if empty { Kind::Empty } else { Kind::Start }, name)
    }
}

/// True for a name that is followed by ">" before any other "<", as in a tag.
fn looks_like_tag(rest: &str) -> bool {
    let end = rest.find(['<', '>']);
    rest.starts_with(char::is_alphabetic) && end.is_some_and(|end| rest[end..].starts_with('>'))
}

/// True when a tag starts here: "<" or "</" and a name.
fn is_tag(rest: &str) -> bool {
    let Some(after) = rest.strip_prefix('<') else {
        return false;
    };
    let name = after.strip_prefix('/').unwrap_or(after);
    name.starts_with(|c: char| c.is_alphabetic() || c == '_' || c == ':')
}

/// A comment, CDATA, an instruction or a declaration at the start of `rest`, and where it ends.
fn marked(reading: &mut Reading<'_>, rest: &str, start: usize) -> Option<(Kind, usize)> {
    let (kind, what, open, close) = if rest.starts_with("<!--") {
        (Kind::Comment, "comment", "<!--", "-->")
    } else if rest.starts_with("<![CDATA[") {
        (Kind::CData, "CDATA", "<![CDATA[", "]]>")
    } else if rest.starts_with("<?") {
        (Kind::Instruction, "instruction <?", "<?", "?>")
    } else if rest.starts_with("<!") {
        (Kind::Declaration, "declaration", "<!", ">")
    } else {
        return None;
    };
    let end = if kind == Kind::Declaration {
        declaration_end(rest)
    } else {
        rest[open.len()..].find(close).map(|end| open.len() + end + close.len())
    };
    let Some(end) = end else {
        reading.report(start..start + open.len(), |line| {
            format!("The {what} that starts on line {line} is never closed with {close}.")
        });
        return Some((kind, start + rest.len()));
    };
    if kind == Kind::Comment
        && let Some(dashes) = rest[4..end - 3].find("--")
    {
        let at = start + 4 + dashes;
        reading.report(at..at + 2, |line| {
            format!("The comment on line {line} has -- inside it, which XML does not allow.")
        });
    }
    Some((kind, start + end))
}

/// The end of a DOCTYPE, which can hold other declarations in square brackets, comments and quotes.
fn declaration_end(rest: &str) -> Option<usize> {
    let mut depth = 0_usize;
    let mut at = 0;
    while at < rest.len() {
        let here = &rest[at..];
        let first = here.as_bytes()[0];
        at += match first {
            b'<' if here.starts_with("<!--") => here[4..].find("-->")? + 7,
            b'<' if here.starts_with("<?") => here.find("?>")? + 2,
            b'"' | b'\'' => here[1..].find(char::from(first))? + 2,
            _ => 1,
        };
        match first {
            b'<' if !here.starts_with("<!--") && !here.starts_with("<?") => depth += 1,
            b'>' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 && first == b'>' {
            return Some(at);
        }
        at += rest[at..].bytes().take_while(|b| !b.is_ascii()).count();
    }
    None
}

/// A tag that is being read, after its name.
struct Tag<'a> {
    text: &'a str,
    at: usize,
    name: Range<usize>,
    /// The attributes so far.
    seen: HashSet<&'a str>,
}

impl Tag<'_> {
    /// Reads the attributes and moves to the end. True for a tag that closes itself.
    fn finish(&mut self, reading: &mut Reading<'_>, start: usize) -> bool {
        loop {
            let before = self.at;
            self.skip(is_space);
            let rest = &self.text[self.at..];
            if rest.starts_with("/>") {
                self.at += 2;
                return true;
            }
            if rest.starts_with('>') {
                self.at += 1;
                return false;
            }
            if rest.is_empty() || rest.starts_with('<') {
                let tag = shorten(&self.text[start..self.name.end]);
                reading.report(start..self.name.end, |line| {
                    format!("The tag {tag} on line {line} has no closing >.")
                });
                return false;
            }
            self.attribute(reading, before == self.at);
        }
    }

    fn skip(&mut self, good: fn(char) -> bool) {
        let rest = &self.text[self.at..];
        self.at += rest.find(|c| !good(c)).unwrap_or(rest.len());
    }

    fn attribute(&mut self, reading: &mut Reading<'_>, no_space: bool) {
        let tag = shorten(&self.text[self.name.clone()]);
        let start = self.at;
        self.skip(is_name);
        let range = start..self.at;
        if range.is_empty() {
            let sign = self.text[start..].chars().next().unwrap_or(' ');
            self.at += sign.len_utf8();
            return reading.report(start..self.at, |line| {
                format!("The {sign} in the tag <{tag}> on line {line} does not belong there.")
            });
        }
        reading.check_no_break(range.clone());
        let name = &self.text[range.clone()];
        let shown = shorten(name);
        if no_space {
            reading.report(range.clone(), |line| {
                format!("There is no space before the attribute {shown} in <{tag}> on line {line}.")
            });
        }
        if !self.seen.insert(name) {
            reading.report(range.clone(), |line| {
                format!("The tag <{tag}> on line {line} has the attribute {shown} twice.")
            });
        }
        self.skip(is_space);
        if !self.text[self.at..].starts_with('=') {
            return reading.report(range, |line| {
                format!("The attribute {shown} in <{tag}> on line {line} has no value.")
            });
        }
        self.at += 1;
        self.skip(is_space);
        self.value(reading, range, &format!("{shown} in <{tag}>"));
    }

    /// Reads the value of the attribute with its name at `range`.
    fn value(&mut self, reading: &mut Reading<'_>, range: Range<usize>, what: &str) {
        let rest = &self.text[self.at..];
        let Some(quote) = rest.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            if rest.starts_with('\u{a0}') {
                reading.check_no_break(self.at..self.at + 2);
            }
            self.skip(|c| !c.is_whitespace() && !"<>".contains(c));
            return reading.report(range, |line| {
                format!("The value of the attribute {what} on line {line} needs quotes around it.")
            });
        };
        let end = rest[1..].find([quote, '<']).map_or(rest.len(), |end| end + 1);
        if rest[end..].starts_with(quote) {
            self.at += end + 1;
            return;
        }
        let close = rest[end..].find(quote);
        if let Some(close) = close.filter(|close| !rest[end..end + close].contains('>')) {
            // The quote comes before the next tag ends, so the "<" is part of the value.
            let at = self.at + end;
            self.at = at + close + 1;
            return reading.report(at..at + 1, |line| {
                format!("The < in the attribute {what} on line {line} must be written as &lt;.")
            });
        }
        self.at += end;
        reading.report(range, |line| {
            format!("The value of the attribute {what} on line {line} has no closing quote.")
        });
    }
}
