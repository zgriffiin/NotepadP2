//! The scanner that program code, SQL, JSON, YAML and settings files share. What differs between
//! them is in the tables of `words`.

use super::{LONGEST, State, Step, Token, char_at, run, space, up_to};

pub struct Rules {
    pub line_comments: &'static [&'static str],
    pub block_comment: Option<(&'static str, &'static str)>,
    /// Longer signs first, as `"""` also starts with `"`.
    pub quotes: &'static [Quote],
    /// The words of the language, sorted, in lower case when `ignore_case`.
    pub words: &'static [&'static str],
    /// Values with a name, such as `true`, sorted in the same way.
    pub values: &'static [&'static str],
    pub ignore_case: bool,
    pub names: Names,
}

pub struct Quote {
    pub open: &'static str,
    pub close: &'static str,
    /// The sign that takes away the meaning of the next character.
    pub escape: Option<u8>,
    /// True when the text may go on over line ends.
    pub lines: bool,
}

/// Where the names of values are.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Names {
    None,
    /// `name: value` at the start of a line.
    Colon,
    /// `name = value` at the start of a line, and `[section]`.
    Equals,
    /// `"name": value` anywhere.
    Quoted,
}

/// The longest name of a value that is looked for.
const LONGEST_NAME: usize = 200;

impl Rules {
    pub fn step(&self, text: &str, at: usize, state: State) -> Step {
        match state {
            State::Comment => {
                let close = self.block_comment.map_or("\n", |(_, close)| close);
                let (end, closed) = up_to(text, at, close);
                (Token::Comment, end, if closed { State::Open } else { state })
            }
            State::LineComment if !text[at..].starts_with('\n') => {
                (Token::Comment, run(text, at, |c| c != '\n'), state)
            }
            State::Quoted(quote, name) => self.quoted(text, at, quote, name),
            _ => self.open(text, at),
        }
    }

    fn open(&self, text: &str, at: usize) -> Step {
        let first = char_at(text, at);
        if first.is_whitespace() {
            return (Token::Plain, space(text, at), State::Open);
        }
        let started = self.comment(text, at).or_else(|| self.quote(text, at));
        if let Some(step) = started.or_else(|| self.name(text, at)) {
            return step;
        }
        let (token, end) = if first.is_alphabetic() || "_$@".contains(first) {
            self.word(text, at)
        } else if first.is_ascii_digit() {
            (
                Token::Value,
                run(text, at, |c| c.is_ascii_alphanumeric() || "._".contains(c)),
            )
        } else {
            (Token::Sign, at + first.len_utf8())
        };
        (token, end, State::Open)
    }

    fn comment(&self, text: &str, at: usize) -> Option<Step> {
        let rest = &text[at..];
        if let Some((open, _)) = self.block_comment
            && rest.starts_with(open)
        {
            return Some((Token::Comment, at + open.len(), State::Comment));
        }
        let after_space = text[..at].chars().next_back().is_none_or(char::is_whitespace);
        let sign = self.line_comments.iter().find(|sign| {
            // "#" and ";" also have other meanings right after a word.
            let anywhere = sign.len() == 2;
            let start = rest.get(..sign.len()).unwrap_or_default();
            start.eq_ignore_ascii_case(sign) && (anywhere || after_space)
        })?;
        Some((Token::Comment, at + sign.len(), State::LineComment))
    }

    fn quote(&self, text: &str, at: usize) -> Option<Step> {
        let number = self.quotes.iter().position(|q| text[at..].starts_with(q.open))?;
        let quote = &self.quotes[number];
        let start = at + quote.open.len();
        // An apostrophe, as in "don't". One letter before a quote, as in N'text', belongs to it.
        let word = text[..at].chars().rev().take(2).filter(|c| c.is_alphanumeric());
        if quote.open == "'" && word.count() == 2 {
            return Some((Token::Plain, start, State::Open));
        }
        let (end, how) = quote.end(text, start);
        if how == Ends::AtLineEnd {
            // A lone quote, as in "the 5' pipe".
            return Some((Token::Sign, start, State::Open));
        }
        let name = self.names == Names::Quoted && text[end..].trim_start().starts_with(':');
        let token = if name { Token::Name } else { Token::String };
        Some((token, start, State::Quoted(number as u8, name)))
    }

    fn quoted(&self, text: &str, at: usize, number: u8, name: bool) -> Step {
        let quote = &self.quotes[usize::from(number)];
        let (end, how) = quote.end(text, at);
        if end == at {
            return self.open(text, at);
        }
        let state = match how {
            Ends::Later => State::Quoted(number, name),
            Ends::Closed | Ends::AtLineEnd => State::Open,
        };
        (if name { Token::Name } else { Token::String }, end, state)
    }

    /// The name of a value or of a section, at the start of a line.
    fn name(&self, text: &str, at: usize) -> Option<Step> {
        let sign = match self.names {
            Names::Colon => ':',
            Names::Equals => '=',
            Names::None | Names::Quoted => return None,
        };
        let rest = &text[at..text.floor_char_boundary(at + LONGEST_NAME)];
        // This is asked for every token, so the cheap question comes first.
        if !rest.contains(sign) && !rest.starts_with('[') {
            return None;
        }
        // An indentation that is longer than this is no list of names.
        let near = text.ceil_char_boundary(at.saturating_sub(LONGEST_NAME));
        let before = text[near..at].trim_end_matches([' ', '\t', '-']);
        if !(before.ends_with('\n') || (before.is_empty() && near == 0)) {
            return None;
        }
        let line = rest.split('\n').next().unwrap_or_default();
        if self.names == Names::Equals && line.starts_with('[') {
            return Some((Token::Word, at + line.trim_end().len(), State::Open));
        }
        // "a:b" is no name in YAML and in CSS.
        let alone = |i: usize| line[i + 1..].chars().next().is_none_or(char::is_whitespace);
        let ends = |&(i, c): &(usize, char)| c == sign && (c == '=' || alone(i));
        let (end, _) = line.char_indices().find(ends)?;
        let name = line[..end].trim_end();
        (!name.is_empty()).then_some((Token::Name, at + name.len(), State::Open))
    }

    fn word(&self, text: &str, at: usize) -> (Token, usize) {
        let start = at + char_at(text, at).len_utf8();
        let end = run(text, start, |c| c.is_alphanumeric() || c == '_');
        let word = &text[at..end];
        let lower = if self.ignore_case {
            word.to_lowercase()
        } else {
            word.to_owned()
        };
        let is_in = |list: &[&str]| list.binary_search(&lower.as_str()).is_ok();
        let token = if is_in(self.words) {
            Token::Word
        } else if is_in(self.values) {
            Token::Value
        } else {
            Token::Plain
        };
        (token, end)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ends {
    Closed,
    /// The line ends first, in quotes that do not go on over line ends.
    AtLineEnd,
    /// Not within the longest token.
    Later,
}

impl Quote {
    /// Where the text from `at` ends, inside these quotes.
    fn end(&self, text: &str, at: usize) -> (usize, Ends) {
        let bytes = text.as_bytes();
        let limit = (at + LONGEST).min(bytes.len());
        let mut end = at;
        while end < limit {
            if Some(bytes[end]) == self.escape {
                end += 2;
            } else if bytes[end..].starts_with(self.close.as_bytes()) {
                return (end + self.close.len(), Ends::Closed);
            } else if bytes[end] == b'\n' && !self.lines {
                return (end, Ends::AtLineEnd);
            } else {
                end += 1;
            }
        }
        (text.ceil_char_boundary(end), Ends::Later)
    }
}
