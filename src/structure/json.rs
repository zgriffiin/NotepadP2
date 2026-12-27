//! Reads JSON: cuts it into tokens, and says what is wrong with it.

use super::pairs::{Closed, End, Matcher};
use super::{Reading, is_space, shorten};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Open,
    Close,
    Comma,
    Colon,
    String,
    /// A number, `true`, or anything else without quotes.
    Word,
    Comment,
}

#[derive(Clone, Debug)]
pub struct Part {
    pub kind: Kind,
    pub range: Range<usize>,
}

/// The token at or after the byte `at`; between tokens there is only white space.
pub fn next(text: &str, at: usize) -> Option<Part> {
    let rest = &text[at..];
    let start = at + rest.find(|c| !is_space(c))?;
    let rest = &text[start..];
    let (kind, len) = match rest.as_bytes()[0] {
        b'{' | b'[' => (Kind::Open, 1),
        b'}' | b']' => (Kind::Close, 1),
        b',' => (Kind::Comma, 1),
        b':' => (Kind::Colon, 1),
        b'"' => (Kind::String, string_len(rest)),
        b'/' if rest.starts_with("//") => (Kind::Comment, rest.find('\n').unwrap_or(rest.len())),
        b'/' if rest.starts_with("/*") => (Kind::Comment, rest[2..].find("*/").map_or(rest.len(), |end| end + 4)),
        _ => {
            let ends = |(at, c): (usize, char)| at > 0 && (is_space(c) || "{}[],:\"/".contains(c));
            (
                Kind::Word,
                rest.char_indices()
                    .find(|&c| ends(c))
                    .map_or(rest.len(), |(end, _)| end),
            )
        }
    };
    Some(Part {
        kind,
        range: start..start + len,
    })
}

/// The length of the string at the start of `rest`, up to the line end when it is not closed.
fn string_len(rest: &str) -> usize {
    let bytes = rest.as_bytes();
    let mut at = 1;
    while at < bytes.len() {
        match bytes[at] {
            b'"' => return at + 1,
            b'\n' => return at - usize::from(at > 1 && bytes[at - 1] == b'\r'),
            b'\\' if bytes.get(at + 1).is_some_and(|b| *b != b'\n') => at += 2,
            _ => at += 1,
        }
    }
    rest.ceil_char_boundary(at)
}

/// What may come next.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Expect {
    Value,
    /// After "[".
    FirstValue,
    /// After "{".
    FirstName,
    Name,
    Colon,
    /// A comma or the closing bracket.
    More,
    /// Nothing: the data is complete.
    End,
}

/// Finds the pairs of brackets, and reports the first problem. `relaxed` allows comments and
/// a comma after the last item.
pub fn check(reading: &mut Reading<'_>, relaxed: bool) -> Vec<End> {
    let text = reading.text;
    let mut matcher = Matcher::default();
    let mut grammar = Grammar {
        relaxed,
        expect: Expect::Value,
        before: 0..0,
    };
    let mut at = 0;
    while let Some(part) = next(text, at) {
        at = part.range.end;
        if reading.problem.is_none() {
            grammar.check(reading, &part, matcher.last_name());
        }
        let is_bracket = matches!(part.kind, Kind::Open | Kind::Close);
        if is_bracket && let Some(closed) = matcher.bracket(text, part.range.start) {
            check_close(reading, &matcher, part.range.clone(), &closed);
        }
        if part.kind == Kind::Close && matcher.last_open().is_none() {
            grammar.expect = Expect::End;
        }
    }
    if let Some(open) = matcher.last_open() {
        never_closed(reading, matcher.ends[open].range.clone());
    } else if !matches!(grammar.expect, Expect::End) && !text.trim_matches(is_space).is_empty() {
        reading.report(grammar.before.clone(), |line| {
            format!("The text ends after line {line}, where a value is missing.")
        });
    }
    matcher.ends
}

fn never_closed(reading: &mut Reading<'_>, range: Range<usize>) {
    let bracket = &reading.text[range.clone()];
    reading.report(range, |line| format!("The {bracket} on line {line} is never closed."));
}

fn check_close(reading: &mut Reading<'_>, matcher: &Matcher<'_>, range: Range<usize>, closed: &Closed) {
    let bracket = &reading.text[range.clone()];
    match closed {
        Closed::Last => {}
        Closed::Earlier(open) => never_closed(reading, matcher.ends[*open].range.clone()),
        Closed::Nothing(_) => {
            let open = if bracket == "}" { "{" } else { "[" };
            reading.report(range, |line| {
                format!("The {bracket} on line {line} has no {open} before it.")
            });
        }
    }
}

struct Grammar {
    relaxed: bool,
    expect: Expect,
    /// The token before.
    before: Range<usize>,
}

impl Grammar {
    /// Checks one token. `inside` is the bracket around it.
    fn check(&mut self, reading: &mut Reading<'_>, part: &Part, inside: Option<&str>) {
        let range = part.range.clone();
        if part.kind == Kind::Comment {
            let comment = &reading.text[range.clone()];
            if comment.starts_with("/*") && !(comment.len() >= 4 && comment.ends_with("*/")) {
                reading.report(range, |line| {
                    format!("The comment that starts on line {line} is never closed.")
                });
            } else if !self.relaxed {
                reading.report(range, |line| {
                    format!("Line {line} has a comment, which JSON does not allow.")
                });
            }
            return;
        }
        match part.kind {
            Kind::Colon | Kind::Comma => self.check_sign(reading, part),
            Kind::Close => self.check_close(reading, part),
            _ => self.check_value(reading, part),
        }
        self.expect = match (part.kind, inside) {
            (Kind::Open, _) if reading.text[range.clone()] == *"{" => Expect::FirstName,
            (Kind::Open, _) => Expect::FirstValue,
            (Kind::Colon, _) => Expect::Value,
            (Kind::Comma, Some("{")) => Expect::Name,
            (Kind::Comma, _) => Expect::Value,
            (Kind::String, _) if matches!(self.expect, Expect::FirstName | Expect::Name) => Expect::Colon,
            (_, None) => Expect::End,
            _ => Expect::More,
        };
        self.before = range;
    }

    fn check_sign(&self, reading: &mut Reading<'_>, part: &Part) {
        let right = match self.expect {
            Expect::Colon => part.kind == Kind::Colon,
            Expect::More => part.kind == Kind::Comma,
            _ => false,
        };
        if right {
            return;
        }
        let sign = if part.kind == Kind::Comma { "comma" } else { "colon" };
        reading.report(part.range.clone(), |line| match (self.expect, sign) {
            (Expect::End, _) => format!("The {sign} on line {line} comes after the end of the data."),
            (Expect::Colon, _) => format!("There is a comma on line {line} where a colon and a value are missing."),
            (Expect::More, _) => format!("The {sign} on line {line} does not belong there."),
            _ => format!("The {sign} on line {line} has nothing before it."),
        });
    }

    fn check_close(&self, reading: &mut Reading<'_>, part: &Part) {
        let after_comma = &reading.text[self.before.clone()] == ",";
        match self.expect {
            Expect::More | Expect::FirstName | Expect::FirstValue => {}
            _ if after_comma && self.relaxed => {}
            _ if after_comma => reading.report(self.before.clone(), |line| {
                format!("The comma on line {line} has nothing after it. Remove it.")
            }),
            Expect::End => {}
            _ => reading.report(part.range.clone(), |line| format!("A value is missing on line {line}.")),
        }
    }

    fn check_value(&self, reading: &mut Reading<'_>, part: &Part) {
        let range = part.range.clone();
        if part.kind == Kind::Word {
            reading.check_no_break(range.clone());
        }
        match self.expect {
            Expect::More => {
                return reading.report(self.before.clone(), |line| {
                    format!("There is no comma after the value on line {line}.")
                });
            }
            Expect::Colon => {
                return reading.report(self.before.clone(), |line| {
                    format!("There is no colon after the name on line {line}.")
                });
            }
            Expect::End => {
                return reading.report(range, |line| {
                    format!("The text on line {line} comes after the end of the data.")
                });
            }
            Expect::FirstName | Expect::Name if part.kind != Kind::String => {
                let name = shorten(&reading.text[range.clone()]);
                return reading.report(range, |line| {
                    format!("The name {name} on line {line} needs double quotes around it.")
                });
            }
            _ => {}
        }
        match part.kind {
            Kind::String => check_string(reading, range),
            Kind::Word => check_word(reading, range),
            _ => {}
        }
    }
}

fn check_string(reading: &mut Reading<'_>, range: Range<usize>) {
    let string = &reading.text[range.clone()];
    let mut bytes = string.bytes().enumerate().skip(1);
    while let Some((at, byte)) = bytes.next() {
        let start = range.start + at;
        if byte == b'"' {
            return;
        }
        if byte < 0x20 {
            return reading.report(start..start + 1, |line| {
                format!("The text on line {line} has a tab or a control character. Write a tab as \\t.")
            });
        }
        if byte != b'\\' {
            continue;
        }
        let escaped = &string[at + 1..];
        let good = match bytes.next() {
            Some((_, b'u')) => {
                let digits = escaped.bytes().skip(1).take(4).filter(u8::is_ascii_hexdigit);
                digits.count() == 4
            }
            Some((_, sign)) => b"\"\\/bfnrt".contains(&sign),
            None => false,
        };
        if !good {
            return reading.report(start..start + 1, |line| {
                format!("The \\ in the text on line {line} must be written as \\\\.")
            });
        }
    }
    reading.report(range, |line| {
        format!("The text that starts on line {line} has no closing quote.")
    });
}

fn check_word(reading: &mut Reading<'_>, range: Range<usize>) {
    let word = &reading.text[range.clone()];
    if matches!(word, "true" | "false" | "null") || is_number(word) {
        return;
    }
    let shown = shorten(word);
    reading.report(range, |line| {
        if word.starts_with('\'') {
            format!("The text on line {line} needs double quotes around it, not single ones.")
        } else if word.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c)) {
            format!("The number {shown} on line {line} is not written as JSON allows.")
        } else {
            format!("{shown} on line {line} is not a value. Text needs double quotes around it.")
        }
    });
}

/// True for a number as JSON writes it, such as "-1.50e+3".
fn is_number(word: &str) -> bool {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let word = word.strip_prefix('-').unwrap_or(word);
    let (number, exponent) = word.split_once(['e', 'E']).unwrap_or((word, "0"));
    let (whole, part) = number.split_once('.').unwrap_or((number, "0"));
    let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
    digits(whole) && (whole == "0" || !whole.starts_with('0')) && digits(part) && digits(exponent)
}
