//! Reads XML: cuts it into tags, texts and the rest, and says what is wrong with it. HTML is
//! read in the same way, but nothing in it counts as wrong.

use super::pairs::{Closed, End, Matcher};
use super::{Reading, shorten};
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

/// HTML elements that never have an end tag.
const NEVER_CLOSED: [&str; 13] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr",
];
const ENTITIES: [&str; 5] = ["amp", "lt", "gt", "quot", "apos"];

/// Finds the pairs of tags, and reports the first problem unless it is HTML.
pub fn check(reading: &mut Reading<'_>, html: bool) -> Vec<End> {
    let text = reading.text;
    let mut matcher = Matcher::default();
    let mut parts = Parts::new(text, html);
    let mut outside = Outside::default();
    while let Some(part) = parts.next(reading) {
        if !html {
            outside.check(reading, &part, matcher.last_open().is_none());
        }
        let name = &text[part.name.clone()];
        match part.kind {
            Kind::Start if html && NEVER_CLOSED.contains(&name.to_ascii_lowercase().as_str()) => {}
            Kind::Start => matcher.open(name, part.range, part.name),
            Kind::Close => {
                let closed = matcher.close(name, part.range.clone(), part.name);
                check_close(reading, &matcher, name, part.range, &closed);
            }
            _ => {}
        }
    }
    if let Some(open) = matcher.last_open() {
        never_closed(reading, &matcher.ends[open]);
    }
    if html {
        reading.problem = None;
    }
    matcher.ends
}

fn never_closed(reading: &mut Reading<'_>, open: &End) {
    let name = shorten(&reading.text[open.mark.clone()]);
    let range = open.range.start..open.mark.end;
    reading.report(range, |line| {
        format!("The tag <{name}> on line {line} is never closed.")
    });
}

fn check_close(reading: &mut Reading<'_>, matcher: &Matcher<'_>, name: &str, range: Range<usize>, closed: &Closed) {
    match closed {
        Closed::Last => {}
        Closed::Earlier(open) => never_closed(reading, &matcher.ends[*open]),
        Closed::Nothing(Some(open)) => {
            let open = &matcher.ends[*open];
            let (start, start_line) = (
                shorten(&reading.text[open.mark.clone()]),
                reading.line(open.range.start),
            );
            reading.report(range, |line| {
                let name = shorten(name);
                format!(
                    "The end tag </{name}> on line {line} does not match the start tag <{start}> on line {start_line}."
                )
            });
        }
        Closed::Nothing(None) => reading.report(range, |line| {
            let name = shorten(name);
            format!("The end tag </{name}> on line {line} has no start tag.")
        }),
    }
}

/// What may stand outside the outermost tag.
#[derive(Default)]
struct Outside {
    /// The name of the outermost tag.
    root: Option<String>,
    declared: bool,
}

impl Outside {
    fn check(&mut self, reading: &mut Reading<'_>, part: &Part, is_outside: bool) {
        let text = &reading.text[part.range.clone()];
        match part.kind {
            Kind::Text => {
                let spaces = text.len() - text.trim_start().len();
                if is_outside && spaces < text.len() {
                    let start = part.range.start + spaces;
                    reading.report(start..start + text.trim().len(), |line| {
                        format!("The text on line {line} is outside the outermost tag.")
                    });
                }
                self.check_text(reading, part.range.clone());
            }
            Kind::CData if is_outside => reading.report(part.range.clone(), |line| {
                format!("The CDATA on line {line} is outside the outermost tag.")
            }),
            Kind::Start | Kind::Empty if is_outside => {
                let name = shorten(&reading.text[part.name.clone()]);
                if let Some(root) = &self.root {
                    reading.report(part.range.start..part.name.end, |line| {
                        format!(
                            "The tag <{name}> on line {line} comes after the end of the outermost tag <{root}>. \
                             XML can have only one outermost tag."
                        )
                    });
                }
                self.root.get_or_insert(name);
            }
            Kind::Declaration if is_outside && self.root.is_none() && text.starts_with("<!DOCTYPE") => {
                self.declared = true;
            }
            Kind::Declaration => reading.report(part.range.start..part.range.start + 2, |line| {
                format!("The <! on line {line} does not start a comment, CDATA or DOCTYPE.")
            }),
            Kind::Instruction if part.range.start > 0 && is_xml_declaration(text) => {
                reading.report(part.range.clone(), |line| {
                    format!("The XML declaration on line {line} must be at the very start of the text.")
                });
            }
            Kind::Instruction if text.starts_with("<?xml ") && !is_complete(text) => {
                reading.report(part.range.clone(), |line| {
                    format!("The XML declaration on line {line} must look like <?xml version=\"1.0\"?>.")
                });
            }
            _ => {}
        }
        if matches!(part.kind, Kind::Start | Kind::Empty) {
            self.check_text(reading, part.range.clone());
        }
    }

    /// Checks the "&" signs, and looks for characters that XML does not allow.
    fn check_text(&self, reading: &mut Reading<'_>, range: Range<usize>) {
        let text = &reading.text[range.clone()];
        for (at, _) in text.match_indices('&') {
            let rest = &text[at + 1..];
            let name = &rest[..rest.find(|c: char| !(is_name(c) || c == '#')).unwrap_or(rest.len())];
            let start = range.start + at;
            if name.is_empty() || !rest[name.len()..].starts_with(';') || !is_reference(name) {
                reading.report(start..start + 1, |line| {
                    format!("The & on line {line} must be written as &amp;.")
                });
            } else if !name.starts_with('#') && !ENTITIES.contains(&name) && !self.declared {
                reading.report(start..start + name.len() + 2, |line| {
                    let name = shorten(name);
                    format!("XML does not know &{name}; on line {line}. Write the character itself.")
                });
            }
        }
        let hidden = |b: &u8| *b < 0x20 && !b"\t\n\r".contains(b);
        if let Some(at) = text.bytes().position(|b| hidden(&b)) {
            let (start, code) = (range.start + at, text.as_bytes()[at]);
            reading.report(start..start + 1, |line| {
                format!("Line {line} has a hidden control character (code {code}), which XML does not allow.")
            });
        }
    }
}

/// True for the name of an entity, and for a number such as "#160" and "#xA0".
fn is_reference(name: &str) -> bool {
    match (name.strip_prefix("#x"), name.strip_prefix('#')) {
        (Some(hex), _) => u32::from_str_radix(hex, 16).is_ok(),
        (_, Some(number)) => number.parse::<u32>().is_ok(),
        _ => true,
    }
}

fn is_xml_declaration(text: &str) -> bool {
    let after = text.strip_prefix("<?xml").unwrap_or_default();
    after.starts_with(char::is_whitespace)
}

/// True when the XML declaration has a version, and after it nothing but an encoding and
/// "standalone".
fn is_complete(declaration: &str) -> bool {
    let mut rest = declaration.trim_start_matches("<?xml").trim_end_matches("?>");
    let mut found = 0;
    for name in ["version", "encoding", "standalone"] {
        let Some(after) = rest.trim_start().strip_prefix(name) else {
            continue;
        };
        let value = after.trim_start().strip_prefix('=').unwrap_or_default().trim_start();
        let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            return false;
        };
        let Some((_, after)) = value[1..].split_once(quote) else {
            return false;
        };
        rest = after;
        found += 1;
    }
    found > 0 && declaration.contains("version") && rest.trim().is_empty()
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
            let without_name = ["</", "<>"].into_iter().find(|sign| rest.starts_with(sign));
            let len = without_name.map_or(1, str::len);
            reading.report(at..at + len, |line| match without_name {
                Some(sign) => format!("The tag {sign} on line {line} has no name."),
                None => format!("The < on line {line} must be written as &lt;."),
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
            self.raw = match self.text[name.clone()].to_ascii_lowercase().as_str() {
                "script" => Some("</script"),
                "style" => Some("</style"),
                _ => None,
            };
        }
        (if empty { Kind::Empty } else { Kind::Start }, name)
    }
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
            b'<' if here.starts_with("<!--") => here.find("-->")? + 3,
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
            self.skip(char::is_whitespace);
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
                let name = shorten(&self.text[self.name.clone()]);
                reading.report(start..self.name.end, |line| {
                    format!("The tag <{name} on line {line} has no closing >.")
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
        self.skip(char::is_whitespace);
        if !self.text[self.at..].starts_with('=') {
            return reading.report(range, |line| {
                format!("The attribute {shown} in <{tag}> on line {line} has no value.")
            });
        }
        self.at += 1;
        self.skip(char::is_whitespace);
        self.value(reading, range, &format!("{shown} in <{tag}>"));
    }

    /// Reads the value of the attribute with its name at `range`.
    fn value(&mut self, reading: &mut Reading<'_>, range: Range<usize>, what: &str) {
        let rest = &self.text[self.at..];
        let Some(quote) = rest.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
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
        let tag_end = rest[end..].find('>').unwrap_or(rest.len());
        if let Some(close) = rest[end..].find(quote).filter(|close| *close < tag_end) {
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
