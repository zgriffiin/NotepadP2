//! Finds and replaces text. This runs on threads, with a copy of the text (`src/app/find.rs`).
//! Results are in characters, as everywhere else; the `regex` crate counts in bytes.

use crate::doc::Edit;
use regex::{Captures, Match, Regex, RegexBuilder};
use ropey::Rope;
use ropey::str_utils::{byte_to_char_idx, char_to_byte_idx};
use std::collections::VecDeque;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};

/// How many matches of one tab are kept, to mark them and to go through them. The others are
/// counted.
pub const KEPT: usize = 100_000;
/// How many matches the list over all tabs shows of each tab.
pub const LISTED: usize = 1_000;
/// How much of its line a listed match shows before and after its start, in characters.
const BEFORE: usize = 40;
const AFTER: usize = 200;

/// What to find.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub text: String,
    pub case: bool,
    pub words: bool,
    pub regex: bool,
}

impl Query {
    fn matcher(&self) -> Result<Regex, String> {
        let build = |pattern: &str| {
            RegexBuilder::new(pattern)
                .case_insensitive(!self.case)
                .multi_line(true)
                // A file with both kinds of line ends keeps its "\r" characters.
                .crlf(true)
                .build()
                .map_err(|error| explain(&error))
        };
        let pattern = if self.regex {
            self.text.clone()
        } else {
            regex::escape(&self.text)
        };
        let alone = build(&pattern)?;
        if !self.words {
            return Ok(alone);
        }
        // Plain text that starts with a sign, such as "-draft", has no word to be whole there.
        let whole = |edge: Option<char>| self.regex || edge.is_some_and(|c| c.is_alphanumeric() || c == '_');
        let start = whole(self.text.chars().next());
        let end = whole(self.text.chars().next_back());
        build(&format!(
            "{}(?:{pattern}){}",
            if start { r"\b{start-half}" } else { "" },
            if end { r"\b{end-half}" } else { "" }
        ))
    }
}

/// What the crate says about the mistakes that are easy to make, and what the user reads.
const MISTAKES: &[(&str, &str)] = &[
    ("unclosed group", "a “(” has no “)”"),
    ("unopened group", "a “)” has no “(”"),
    ("unclosed character class", "a “[” has no “]”"),
    ("unclosed counted repetition", "a “{” has no “}”"),
    (
        "repetition operator missing expression",
        "nothing comes before a “*”, “+”, “?” or “{”",
    ),
    ("incomplete escape sequence", "nothing comes after the last “\\”"),
];

/// The problem with a pattern on one line, without the picture of it that the crate draws.
fn explain(error: &regex::Error) -> String {
    let whole = error.to_string();
    let why = match (error, whole.rsplit_once("error: ")) {
        (regex::Error::Syntax(_), Some((_, why))) => why.trim(),
        _ => "it is too large",
    };
    let known = MISTAKES.iter().find(|(said, _)| why.starts_with(said));
    format!("Regular expression error: {}", known.map_or(why, |(_, plain)| plain))
}

/// Turns ascending byte positions into character positions.
struct Chars<'a> {
    text: &'a str,
    byte: usize,
    char: usize,
}

impl<'a> Chars<'a> {
    fn new(text: &'a str) -> Self {
        Self { text, byte: 0, char: 0 }
    }

    fn at(&mut self, byte: usize) -> usize {
        self.char += byte_to_char_idx(&self.text[self.byte..byte], byte - self.byte);
        self.byte = byte;
        self.char
    }

    fn range(&mut self, bytes: &Range<usize>) -> Range<usize> {
        self.at(bytes.start)..self.at(bytes.end)
    }
}

/// The matches in one text: all of them counted, and those nearest to the caret kept.
#[derive(Default)]
pub struct Found {
    pub total: usize,
    /// The number of the first one that is kept, from 0.
    pub first: usize,
    pub kept: Vec<Range<usize>>,
}

impl Found {
    /// True when the matches around the position `at` are kept.
    pub fn covers(&self, at: usize) -> bool {
        let from_start = self.first == 0 || self.kept.first().is_some_and(|r| r.start <= at);
        let to_end = self.first + self.kept.len() == self.total || self.kept.last().is_some_and(|r| r.start >= at);
        from_start && to_end
    }
}

/// Finds all matches, and keeps those nearest to the position `centre`. When `stop` is set, it
/// ends early with a part of them.
pub fn find(text: &Rope, query: &Query, centre: usize, stop: &AtomicBool) -> Result<Found, String> {
    let matcher = query.matcher()?;
    let text = text.to_string();
    let mut chars = Chars::new(&text);
    let mut last = NONE_YET;
    let matches = matcher.find_iter(&text).take_while(|_| goes_on(stop));
    let mut matches = matches.filter_map(|found| whole(&text, found.range(), &mut last));
    let mut before = VecDeque::new();
    let mut after = Vec::new();
    let mut first = 0;
    for found in matches.by_ref() {
        let range = chars.range(&found);
        if range.start >= centre {
            after.push(range);
            if after.len() >= KEPT / 2 {
                break;
            }
            continue;
        }
        before.push_back(range);
        if before.len() > KEPT / 2 {
            before.pop_front();
            first += 1;
        }
    }
    let mut kept = Vec::from(before);
    kept.append(&mut after);
    let total = first + kept.len() + matches.count();
    Ok(Found { total, first, kept })
}

/// For `whole`, before the first match.
const NONE_YET: Range<usize> = Range {
    start: usize::MAX,
    end: 0,
};

/// The range of a match with whole line ends. One of two characters, "\r\n", which a text with
/// several kinds of line ends has, counts as one, as it does for the caret. `None` for a match
/// that is in the same line end as `last`, the one before.
fn whole(text: &str, found: Range<usize>, last: &mut Range<usize>) -> Option<Range<usize>> {
    let bytes = text.as_bytes();
    let inside = |at: usize| at > 0 && bytes[at - 1] == b'\r' && bytes.get(at) == Some(&b'\n');
    if found.is_empty() && inside(found.start) {
        return None;
    }
    let start = found.start - usize::from(inside(found.start));
    let end = found.end + usize::from(inside(found.end));
    if start < last.end || start == last.start {
        return None;
    }
    *last = start..end;
    Some(start..end)
}

fn goes_on(stop: &AtomicBool) -> bool {
    !stop.load(Ordering::Relaxed)
}

/// A match, for the list over all tabs.
pub struct Hit {
    pub range: Range<usize>,
    /// The number of its line, from 1.
    pub line: usize,
    /// Its line, or the part of a long line around it, and where the match is in that, in bytes.
    pub shown: String,
    pub mark: Range<usize>,
}

/// Counts all matches, and lists the first ones. `stop` is as for `find`.
pub fn list(text: &Rope, query: &Query, stop: &AtomicBool) -> Result<(usize, Vec<Hit>), String> {
    let matcher = query.matcher()?;
    let string = text.to_string();
    let mut chars = Chars::new(&string);
    let mut last = NONE_YET;
    let matches = matcher.find_iter(&string).take_while(|_| goes_on(stop));
    let mut matches = matches.filter_map(|found| whole(&string, found.range(), &mut last));
    let hits: Vec<Hit> = matches
        .by_ref()
        .take(LISTED)
        .map(|found| {
            let range = chars.range(&found);
            let (shown, mark) = line_around(&string, &found);
            Hit {
                line: text.char_to_line(range.start) + 1,
                range,
                shown,
                mark,
            }
        })
        .collect();
    Ok((hits.len() + matches.count(), hits))
}

/// The part of the line around a match that starts there, and where the match is in it.
fn line_around(text: &str, found: &Range<usize>) -> (String, Range<usize>) {
    let same_line = |(_, c): &(usize, char)| *c != '\n';
    let before = text[..found.start].char_indices().rev().take(BEFORE);
    let mut start = before.take_while(same_line).last().map_or(found.start, |(at, _)| at);
    let after = text[found.start..].char_indices().take(AFTER);
    let last = after.take_while(same_line).last();
    let end = found.start + last.map_or(0, |(at, c)| at + c.len_utf8());
    let cut = start > 0 && !text[..start].ends_with('\n');
    if !cut {
        let indent = text[start..found.start].trim_start();
        start = found.start - indent.len();
    }
    let dots = if cut { "…" } else { "" };
    let shown = format!("{dots}{}", text[start..end].replace(['\t', '\r'], " "));
    let mark = |at: usize| at.min(end) - start + dots.len();
    (shown, mark(found.start)..mark(found.end))
}

/// A part of the text to put in place of a match.
enum Part {
    Text(String),
    /// What this group of the pattern found; 0 is the whole match.
    Group(usize),
}

/// Reads "$1" and "\n" in the replacement for a regular expression. A "$" that names no group
/// of the pattern stays as it is.
fn parts(with: &str, groups: usize) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut text = String::new();
    let mut rest = with;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        let sign = rest.chars().next();
        let written = match (c, sign) {
            ('$', Some('$')) => '$',
            ('\\', Some('n')) => '\n',
            ('\\', Some('t')) => '\t',
            ('\\', Some('\\')) => '\\',
            ('$', _) if group(rest, groups).is_some() => {
                let (number, digits) = group(rest, groups).unwrap_or_default();
                parts.push(Part::Text(std::mem::take(&mut text)));
                parts.push(Part::Group(number));
                rest = &rest[digits..];
                continue;
            }
            _ => {
                text.push(c);
                continue;
            }
        };
        text.push(written);
        rest = &rest[1..];
    }
    parts.push(Part::Text(text));
    parts
}

/// The number of the group at the start of `text` and how many digits it has: the most digits
/// that name a group, so "$10" is group 1 and a "0" when there are fewer than ten.
fn group(text: &str, groups: usize) -> Option<(usize, usize)> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    (1..=digits.min(3)).rev().find_map(|digits| {
        let number = text[..digits].parse().ok()?;
        (number < groups).then_some((number, digits))
    })
}

fn fill_in(parts: &[Part], captures: &Captures<'_>) -> String {
    let text = |part: &Part| match part {
        Part::Text(text) => text.clone(),
        Part::Group(group) => captures.get(*group).map_or(String::new(), |g| g.as_str().to_owned()),
    };
    parts.iter().map(text).collect()
}

/// The edits that put `with` in place of every match, or only of the one that starts at `only`.
pub fn replace(text: &Rope, query: &Query, with: &str, only: Option<usize>) -> Result<Vec<Edit>, String> {
    let matcher = query.matcher()?;
    let text = text.to_string();
    let parts = if query.regex {
        parts(with, matcher.captures_len())
    } else {
        vec![Part::Text(with.to_owned())]
    };
    let filled = |captures: Captures<'_>| (captures.get_match().range(), fill_in(&parts, &captures));
    let changes: Vec<(Range<usize>, String)> = match (only, parts.as_slice()) {
        (Some(at), _) => {
            let captures = matcher.captures_at(&text, char_to_byte_idx(&text, at));
            captures.map(filled).into_iter().collect()
        }
        (None, [Part::Text(same)]) => matcher.find_iter(&text).map(|m| (m.range(), same.clone())).collect(),
        (None, _) => matcher.captures_iter(&text).map(filled).collect(),
    };
    let (mut chars, mut last) = (Chars::new(&text), NONE_YET);
    let mut edits = Vec::with_capacity(changes.len());
    for (found, mut with) in changes {
        let Some(mut range) = whole(&text, found.clone(), &mut last) else {
            continue;
        };
        if range.start < found.start && with.starts_with('\n') {
            // The line end stays, so it stays as it was.
            with.insert(0, '\r');
        }
        let goes_on = |next: Match<'_>| next.start() == found.end && !next.is_empty();
        if range.end > found.end && !matcher.find_at(&text, found.end).is_some_and(goes_on) {
            // Only the "\r" was found, as by someone who takes those away.
            range.end = found.end;
        }
        edits.push(Edit::new(chars.range(&range), with));
    }
    Ok(edits)
}
