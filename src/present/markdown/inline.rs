//! Bold, italic, code, links and the like inside a paragraph, found the way CommonMark does.

use super::escape::{Place, Word};
use super::signs::{name_of, trim};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

/// A paragraph with more signs than this shows them as they are, so it never takes long.
const MOST_SIGNS: usize = 8000;
/// The same for spans inside each other.
const MOST_NESTED: usize = 20;
/// How long the name of a link can be, and how many brackets an address can have in each other.
const LONGEST_NAME: usize = 999;
const DEEPEST: usize = 32;

/// The addresses of links that are used by name.
pub type Addresses = HashMap<String, Arc<str>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Strong,
    Emphasis,
    Strike,
    Code,
    Link(Arc<str>),
    Image(Arc<str>),
    /// An address in the text itself, which has no text of its own.
    Address(Arc<str>),
    /// A sign after a backslash that does not show.
    Escaped,
    /// HTML and footnotes, which show as they are.
    Quiet,
}

/// Text between an opening and a closing sign, by the places of its characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub kind: Kind,
    pub open: Range<usize>,
    pub close: Range<usize>,
}

impl Span {
    pub fn inside(&self) -> Range<usize> {
        self.open.end..self.close.start
    }

    /// True for a picture or a link without a text, of which no part can change.
    pub fn is_whole(&self) -> bool {
        self.inside().is_empty() && !self.open.is_empty()
    }

    pub fn whole(&self) -> Range<usize> {
        self.open.start..self.close.end
    }
}

/// A run of `*`, `_` or `~` that may open or close a span.
struct Run {
    sign: char,
    /// The signs that are not used yet.
    range: Range<usize>,
    len: usize,
    opens: bool,
    closes: bool,
}

struct Bracket {
    /// Where `[` or `![` is.
    open: Range<usize>,
    /// How many runs of signs came before it.
    runs: usize,
    /// The same for spans.
    spans: usize,
    active: bool,
}

struct Finder<'a> {
    text: &'a [char],
    place: Place,
    word: Word,
    addresses: &'a Addresses,
    at: usize,
    spans: Vec<Span>,
    runs: Vec<Run>,
    brackets: Vec<Bracket>,
    /// How many signs were looked at.
    signs: usize,
    /// Signs that do not come any more, so they are not looked for again and again.
    missing: Vec<&'static str>,
    /// Where signs were found, and from where on they were looked for.
    found: Vec<(&'static str, Range<usize>)>,
    /// Where the addresses without signs are.
    bare: Vec<usize>,
}

pub fn is_sign(c: char) -> bool {
    !c.is_alphanumeric() && !c.is_whitespace()
}

/// The spans in the text of a paragraph, in the order in which they start. A span that holds
/// another one comes before it.
pub fn spans(text: &[char], addresses: &Addresses, place: Place) -> Vec<Span> {
    let mut finder = Finder {
        text,
        place,
        word: Word::default(),
        addresses,
        at: 0,
        spans: Vec::new(),
        runs: Vec::new(),
        brackets: Vec::new(),
        signs: 0,
        missing: Vec::new(),
        found: Vec::new(),
        bare: Vec::new(),
    };
    while finder.at < text.len() {
        finder.step();
        if finder.signs > MOST_SIGNS {
            return Vec::new();
        }
    }
    finder.pair(0);
    let mut spans = finder.spans;
    spans.sort_by_key(|s| (s.open.start, std::cmp::Reverse(s.close.end)));
    let mut ends: Vec<usize> = Vec::new();
    for span in &spans {
        while ends.pop_if(|end| *end <= span.open.start).is_some() {}
        ends.push(span.close.end);
        if ends.len() > MOST_NESTED {
            return Vec::new();
        }
    }
    spans
}

impl Finder<'_> {
    fn step(&mut self) {
        let at = self.at;
        self.signs += usize::from("\\`<*_~[]".contains(self.text[at]));
        let end = match self.text[at] {
            '\\' => self.escape(),
            '`' => self.code(),
            '<' => self.angle(),
            sign @ ('*' | '_' | '~') => self.run(sign),
            '[' => self.open_bracket(at..at + 1),
            '!' if self.text.get(at + 1) == Some(&'[') => self.open_bracket(at..at + 2),
            ']' => self.close_bracket(),
            'h' | 'H' => self.bare_address(),
            _ => None,
        };
        self.at = end.unwrap_or(at + 1);
    }

    /// How far it is from `from` to the next `sign`.
    fn find(&mut self, from: usize, sign: &'static str) -> Option<usize> {
        if self.missing.contains(&sign) {
            return None;
        }
        let is_known = |(s, r): &&(&str, Range<usize>)| *s == sign && (r.start..=r.end).contains(&from);
        if let Some((_, range)) = self.found.iter().find(is_known) {
            return Some(range.end - from);
        }
        let chars: Vec<char> = sign.chars().collect();
        let found = self.text.get(from..)?.windows(chars.len()).position(|w| w == chars);
        if let Some(len) = found {
            self.found.retain(|(s, _)| *s != sign);
            self.found.push((sign, from..from + len));
        } else {
            self.missing.push(sign);
        }
        found
    }

    fn add(&mut self, kind: Kind, open: Range<usize>, close: Range<usize>) -> Option<usize> {
        let end = close.end;
        self.spans.push(Span { kind, open, close });
        Some(end)
    }

    fn escape(&mut self) -> Option<usize> {
        let at = self.at;
        self.text.get(at + 1).filter(|c| c.is_ascii_punctuation())?;
        if self.word.hides(self.text, at, self.place) {
            return self.add(Kind::Escaped, at..at + 1, at + 2..at + 2);
        }
        // The sign after it means nothing, but both show.
        Some(at + 2)
    }

    fn code(&mut self) -> Option<usize> {
        let len = |at: usize| self.text[at..].iter().take_while(|c| **c == '`').count();
        let ticks = len(self.at);
        let start = self.at + ticks;
        let mut end = start;
        while end < self.text.len() {
            match len(end) {
                0 => end += 1,
                n if n == ticks => {
                    // One space beside the signs belongs to them.
                    let inside = &self.text[start..end];
                    let padded = inside.len() > 2
                        && inside[0] == ' '
                        && inside[inside.len() - 1] == ' '
                        && inside.iter().any(|c| *c != ' ');
                    let pad = usize::from(padded);
                    if self.place == Place::Cell {
                        // The rows were cut into cells first, so this sign counts in code too.
                        for at in (start..end - 1).filter(|&i| self.text[i..].starts_with(&['\\', '|'])) {
                            self.add(Kind::Escaped, at..at + 1, at + 2..at + 2);
                        }
                    }
                    return self.add(Kind::Code, self.at..start + pad, end - pad..end + ticks);
                }
                n => end += n,
            }
        }
        Some(start)
    }

    /// `<https://…>`, `<name@place>`, or a tag of HTML.
    fn angle(&mut self) -> Option<usize> {
        let inside = &self.text[self.at + 1..];
        let first = *inside.first()?;
        if inside.starts_with(&['!', '-', '-']) {
            let len = self.find(self.at + 1, "-->")?;
            let end = self.at + 1 + len + 3;
            return self.add(Kind::Quiet, self.at..self.at, end..end);
        }
        let len = inside
            .iter()
            .position(|c| matches!(c, '>' | '<'))
            .filter(|&n| inside[n] == '>')?;
        let end = self.at + len + 2;
        let text: String = inside[..len].iter().collect();
        let spaced = text.contains(char::is_whitespace);
        if !spaced && let Some(url) = address(&text) {
            return self.add(Kind::Address(url.into()), self.at..self.at + 1, end - 1..end);
        }
        let is_tag = first.is_ascii_alphabetic() || matches!(first, '/' | '!' | '?');
        is_tag.then(|| self.add(Kind::Quiet, self.at..self.at, end..end))?
    }

    fn run(&mut self, sign: char) -> Option<usize> {
        let at = self.at;
        let len = self.text[at..].iter().take_while(|c| **c == sign).count();
        let end = at + len;
        let before = at.checked_sub(1).map_or(' ', |b| self.text[b]);
        let after = self.text.get(end).copied().unwrap_or(' ');
        let left = !after.is_whitespace() && (!is_sign(after) || before.is_whitespace() || is_sign(before));
        let right = !before.is_whitespace() && (!is_sign(before) || after.is_whitespace() || is_sign(after));
        let (opens, closes) = match sign {
            '_' => (left && (!right || is_sign(before)), right && (!left || is_sign(after))),
            _ => (left, right),
        };
        if (opens || closes) && (sign != '~' || len == 2) {
            self.runs.push(Run {
                sign,
                range: at..end,
                len,
                opens,
                closes,
            });
        }
        Some(end)
    }

    /// Pairs the runs of signs from `first` on, and forgets them.
    fn pair(&mut self, first: usize) {
        // Below this index no run opens for a closing run of this sign, length and side.
        let mut bottoms: HashMap<(char, usize, bool), usize> = HashMap::new();
        let mut closer = first;
        while closer < self.runs.len() {
            let run = &self.runs[closer];
            if !run.closes || run.range.is_empty() {
                closer += 1;
                continue;
            }
            let key = (run.sign, run.len % 3, run.opens);
            let bottom = bottoms.get(&key).copied().unwrap_or(first);
            let opener = (bottom..closer).rev().find(|&o| fits(&self.runs[o], run));
            let Some(opener) = opener else {
                bottoms.insert(key, closer);
                closer += 1;
                continue;
            };
            self.join(opener, closer);
            // What is between the two has no partner any more.
            for run in &mut self.runs[opener + 1..closer] {
                run.range.end = run.range.start;
            }
        }
        self.runs.truncate(first);
    }

    fn join(&mut self, opener: usize, closer: usize) {
        let (open, close) = (self.runs[opener].range.clone(), self.runs[closer].range.clone());
        let kind = match self.runs[closer].sign {
            '~' => Kind::Strike,
            _ if open.len() >= 2 && close.len() >= 2 => Kind::Strong,
            _ => Kind::Emphasis,
        };
        let len = if kind == Kind::Emphasis { 1 } else { 2 };
        self.runs[opener].range.end -= len;
        self.runs[closer].range.start += len;
        self.add(kind, open.end - len..open.end, close.start..close.start + len);
    }

    fn open_bracket(&mut self, open: Range<usize>) -> Option<usize> {
        let end = open.end;
        self.brackets.push(Bracket {
            open,
            runs: self.runs.len(),
            spans: self.spans.len(),
            active: true,
        });
        Some(end)
    }

    fn close_bracket(&mut self) -> Option<usize> {
        let bracket = self.brackets.pop().filter(|b| b.active)?;
        let text = bracket.open.end..self.at;
        if self.text.get(text.start) == Some(&'^') && bracket.open.len() == 1 {
            let end = self.at + 1;
            return self.add(Kind::Quiet, bracket.open.start..bracket.open.start, end..end);
        }
        let (url, end) = self.target().or_else(|| self.named(text))?;
        self.pair(bracket.runs);
        // An address in the text of a link is only text.
        let mut has_address = false;
        while self.bare.pop_if(|at| *at > bracket.open.start).is_some() {
            has_address = true;
        }
        if has_address {
            let inside = self.spans.split_off(bracket.spans);
            let is_text = |s: &Span| s.open.is_empty() && matches!(s.kind, Kind::Address(_));
            self.spans.extend(inside.into_iter().filter(|s| !is_text(s)));
        }
        let kind = if bracket.open.len() == 2 {
            Kind::Image(url)
        } else {
            // A link holds no other link.
            for before in self.brackets.iter_mut().filter(|b| b.open.len() == 1) {
                before.active = false;
            }
            Kind::Link(url)
        };
        self.add(kind, bracket.open, self.at..end)
    }

    /// `(address "title")` after the `]` here.
    fn target(&mut self) -> Option<(Arc<str>, usize)> {
        let text = self.text;
        let space = |mut at: usize| {
            while text.get(at).is_some_and(|c| c.is_whitespace()) {
                at += 1;
            }
            at
        };
        if text.get(self.at + 1) != Some(&'(') {
            return None;
        }
        let start = space(self.at + 2);
        let (url, end) = url(text, start)?;
        let mut at = space(end);
        if let Some(quote @ ('"' | '\'' | '(')) = text.get(at).filter(|_| at > end) {
            let last = match quote {
                '(' => ")",
                '"' => "\"",
                _ => "'",
            };
            let len = self.find(at + 1, last)?;
            at = space(at + len + 2);
        }
        (text.get(at) == Some(&')')).then(|| (url.into(), at + 1))
    }

    /// `[name]` after the `]` here, or the text itself as the name.
    fn named(&mut self, text: Range<usize>) -> Option<(Arc<str>, usize)> {
        let after = self.at + 1;
        let mut name = text;
        let mut end = after;
        if self.text.get(after) == Some(&'[') {
            let len = self.find(after, "]")?;
            end = after + len + 1;
            if len > 1 {
                name = after + 1..after + len;
            }
        }
        if name.len() > LONGEST_NAME {
            return None;
        }
        let url = self.addresses.get(&name_of(&self.text[name]))?;
        Some((url.clone(), end))
    }

    /// `https://…` in the text.
    fn bare_address(&mut self) -> Option<usize> {
        let at = self.at;
        if at > 0 && self.text[at - 1].is_alphanumeric() {
            return None;
        }
        let start: String = self.text[at..].iter().take(8).collect::<String>().to_lowercase();
        let scheme = ["https://", "http://"].iter().find(|s| start.starts_with(**s))?;
        let rest = &self.text[at..];
        // A closing bracket without an opening one is not part of the address, and `]` can end
        // the text of a link.
        let mut open = 0;
        let len = rest.iter().position(|c| {
            open += i32::from(*c == '[') - i32::from(*c == ']');
            open < 0 || c.is_whitespace() || matches!(c, '<' | '`' | '|')
        });
        let mut end = len.unwrap_or(rest.len());
        let count = |sign: char| rest[..end].iter().filter(|c| **c == sign).count();
        let mut spare = count(')').saturating_sub(count('('));
        while let Some(&last) = rest[..end].last() {
            if last == ')' && spare > 0 {
                spare -= 1;
            } else if !".,;:!?'\"*_~".contains(last) {
                break;
            }
            end -= 1;
        }
        if end <= scheme.len() {
            return None;
        }
        let url: String = rest[..end].iter().collect();
        self.bare.push(at);
        self.add(Kind::Address(url.into()), at..at, at + end..at + end)
    }
}

/// The rule of CommonMark for which opening signs a closing run can end.
fn fits(opener: &Run, closer: &Run) -> bool {
    let odd = (opener.closes || closer.opens)
        && (opener.len + closer.len).is_multiple_of(3)
        && !(opener.len.is_multiple_of(3) && closer.len.is_multiple_of(3));
    opener.sign == closer.sign && opener.opens && !opener.range.is_empty() && !odd
}

/// The address at `start` inside the brackets of a link, and where it ends.
pub fn url(text: &[char], start: usize) -> Option<(String, usize)> {
    if text.get(start) == Some(&'<') {
        let inside = &text[start + 1..];
        let len = inside.iter().position(|c| matches!(c, '<' | '>' | '\n'))?;
        return (inside[len] == '>').then(|| (inside[..len].iter().collect(), start + len + 2));
    }
    let (mut at, mut open) = (start, 0);
    let mut url = String::new();
    while let Some(&c) = text.get(at) {
        match c {
            '(' if open == DEEPEST => return None,
            '(' => open += 1,
            ')' if open == 0 => break,
            ')' => open -= 1,
            '\\' if text.get(at + 1).is_some_and(char::is_ascii_punctuation) => at += 1,
            _ if c.is_whitespace() => break,
            _ => {}
        }
        url.push(text[at]);
        at += 1;
    }
    (open == 0).then_some((url, at))
}

/// The address of text that is one, such as a web page or an e-mail address.
fn address(text: &str) -> Option<String> {
    let scheme = text.split(':').next().filter(|s| s.len() < text.len());
    let is_scheme = |s: &str| {
        s.len() > 1
            && s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    };
    if scheme.is_some_and(is_scheme) {
        return Some(text.to_owned());
    }
    mail(text)
}

/// The address of `name@place.net`.
fn mail(text: &str) -> Option<String> {
    let (name, place) = text.split_once('@')?;
    let fits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || "+.-_".contains(c));
    (fits(name) && fits(place)).then(|| format!("mailto:{text}"))
}

/// The part of the address of a picture that says which one it is.
pub fn file_name(text: &[char], url: Range<usize>) -> Range<usize> {
    let url = trim(text, url);
    let inside = &text[url.clone()];
    let end = inside.iter().position(|c| c.is_whitespace()).unwrap_or(inside.len());
    let start = inside[..end].iter().rposition(|c| *c == '/').map_or(0, |at| at + 1);
    url.start + start..url.start + end
}
