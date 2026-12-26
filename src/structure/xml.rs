//! Says what is wrong with XML, and finds the pairs of its tags. HTML is read in the same way,
//! but nothing in it counts as wrong.

use super::pairs::{Closed, End, Matcher};
use super::xml_parts::{Kind, Part, Parts};
use super::{Reading, is_space, shorten};
use crate::syntax::is_name;
use std::ops::Range;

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
            Kind::Start if html && NEVER_CLOSED.contains(&name) => {}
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
                let spaces = text.len() - text.trim_start_matches(is_space).len();
                if is_outside && spaces < text.len() {
                    if text.trim().is_empty() {
                        reading.check_no_break(part.range.clone());
                    }
                    let start = part.range.start + spaces;
                    reading.report(start..start + text.trim_matches(is_space).len(), |line| {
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
            Kind::Declaration | Kind::Instruction => self.check_declaration(reading, part, is_outside),
            _ => {}
        }
        if matches!(part.kind, Kind::Start | Kind::Empty) {
            self.check_text(reading, part.range.clone());
        }
    }

    fn check_declaration(&mut self, reading: &mut Reading<'_>, part: &Part, is_outside: bool) {
        let text = &reading.text[part.range.clone()];
        match part.kind {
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
    }

    /// Checks the "&" signs, and looks for characters that XML does not allow.
    fn check_text(&self, reading: &mut Reading<'_>, range: Range<usize>) {
        let text = &reading.text[range.clone()];
        for (at, _) in text.match_indices('&') {
            let rest = &text[at + 1..];
            let name = &rest[..rest.find(|c: char| !(is_name(c) || c == '#')).unwrap_or(rest.len())];
            let start = range.start + at;
            let closed = rest[name.len()..].starts_with(';');
            if !closed && ENTITIES.contains(&name) {
                reading.report(start..start + 1 + name.len(), |line| {
                    format!("The &{name} on line {line} needs a semicolon after it.")
                });
            } else if name.is_empty() || !closed || !is_reference(name) {
                reading.report(start..start + 1, |line| {
                    format!("The & on line {line} must be written as &amp;.")
                });
            } else if !name.starts_with('#') && !ENTITIES.contains(&name) && !self.declared {
                let instead = if name == "nbsp" {
                    "&#160;"
                } else {
                    "the character itself"
                };
                reading.report(start..start + name.len() + 2, |line| {
                    format!(
                        "XML does not know &{}; on line {line}. Write {instead} instead.",
                        shorten(name)
                    )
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
