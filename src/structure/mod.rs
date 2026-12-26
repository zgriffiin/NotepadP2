//! What XML, JSON and code are built from: which tags and brackets belong together, which
//! sections can collapse, and the first error. It reads the whole text, so it runs on a thread.

mod json;
mod layout;
mod pairs;
mod xml;
mod xml_parts;

use crate::present::Kind;
use crate::syntax::{Language, State, Token};
use crate::view::Section;
pub use layout::{Style, format};
pub use pairs::End;
use pairs::Matcher;
use ropey::Rope;
use std::ops::Range;

/// The first thing that is wrong, and where. Positions are characters.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub range: Range<usize>,
    pub text: String,
}

#[derive(Default)]
pub struct Structure {
    /// The tags and brackets, in the order of the text.
    pub ends: Vec<End>,
    pub sections: Vec<Section>,
    pub problem: Option<Problem>,
}

/// A text that is being read. Positions are bytes, which the text is cheap to read with.
struct Reading<'a> {
    text: &'a str,
    rope: &'a Rope,
    /// The first problem that was found.
    problem: Option<Problem>,
}

impl<'a> Reading<'a> {
    fn new(text: &'a str, rope: &'a Rope) -> Self {
        Self {
            text,
            rope,
            problem: None,
        }
    }

    /// The number of the line with this byte, as people count.
    fn line(&self, byte: usize) -> usize {
        self.rope.byte_to_line(byte) + 1
    }

    /// Keeps the problem unless there is one already: what follows an error is often only wrong
    /// because of it. `say` gets the number of the line.
    fn report(&mut self, range: Range<usize>, say: impl FnOnce(usize) -> String) {
        if self.problem.is_none() {
            let text = say(self.line(range.start));
            self.problem = Some(Problem { range, text });
        }
    }

    /// Reports a no-break space, which is no space here and which nobody can see. Text that was
    /// copied from a web page or a document often has them.
    fn check_no_break(&mut self, range: Range<usize>) {
        if let Some(at) = self.text[range.clone()].find('\u{a0}') {
            let start = range.start + at;
            self.report(start..start + '\u{a0}'.len_utf8(), |line| {
                format!("Line {line} has a no-break space. Replace it with an ordinary space.")
            });
        }
    }

    fn finish(self, ends: Vec<End>, sections: bool) -> Structure {
        let mut structure = Structure {
            ends,
            sections: Vec::new(),
            problem: self.problem,
        };
        if self.rope.len_bytes() != self.rope.len_chars() {
            structure.count_in_characters(self.rope);
        }
        if sections {
            structure.sections = pairs::sections(&structure.ends, self.rope);
        }
        structure
    }
}

impl Structure {
    pub fn read(kind: Kind, rope: &Rope) -> Self {
        let mut text = rope.to_string();
        if kind == Kind::Html {
            // <P> and </p> belong together.
            text.make_ascii_lowercase();
        }
        let mut reading = Reading::new(&text, rope);
        match kind {
            Kind::Xml | Kind::Html => {
                let ends = xml::check(&mut reading, kind == Kind::Html);
                reading.finish(ends, true)
            }
            Kind::Json | Kind::JsonWithComments => {
                let ends = json::check(&mut reading, kind == Kind::JsonWithComments);
                reading.finish(ends, true)
            }
            _ => {
                // Brackets in logs and in plain text belong to no language.
                let language = kind.language().filter(|language| *language != Language::Log);
                let ends = language.map(|language| brackets(&text, language));
                reading.finish(ends.unwrap_or_default(), false)
            }
        }
    }

    fn count_in_characters(&mut self, rope: &Rope) {
        let chars = |range: &mut Range<usize>| {
            *range = rope.byte_to_char(range.start)..rope.byte_to_char(range.end);
        };
        for end in &mut self.ends {
            chars(&mut end.range);
            chars(&mut end.mark);
        }
        if let Some(problem) = &mut self.problem {
            chars(&mut problem.range);
        }
    }

    /// The tag or bracket at the caret and the one that belongs to it, as they are to be marked.
    pub fn pair_at(&self, caret: usize) -> Option<[Range<usize>; 2]> {
        let after = self.ends.partition_point(|end| end.range.start <= caret);
        // Between two brackets, the caret touches both; the one after it counts first.
        let touching = self.ends[..after].iter().rev().take(2);
        let mut found = touching.filter(|end| caret <= end.range.end);
        found.find_map(|end| {
            let partner = &self.ends[end.partner?];
            let mut pair = [end.mark.clone(), partner.mark.clone()];
            pair.sort_by_key(|range| range.start);
            Some(pair)
        })
    }
}

/// The brackets of code, which do not count inside strings and comments.
fn brackets(text: &str, language: Language) -> Vec<End> {
    let mut matcher = Matcher::default();
    let (mut at, mut state) = (0, State::Open);
    while at < text.len() {
        let (token, end, after) = language.step(text, at, state);
        if token == Token::Sign && end == at + 1 {
            matcher.bracket(text, at);
        }
        (at, state) = (end, after);
    }
    matcher.ends
}

/// The kind of data a note seems to hold, from its first character.
pub fn guess(rope: &Rope) -> Option<Kind> {
    match rope.chars().take(1000).find(|c| !c.is_whitespace())? {
        '<' => Some(Kind::Xml),
        '{' | '[' => Some(Kind::Json),
        _ => None,
    }
}

/// What XML and JSON count as white space. A no-break space, for one, is text.
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

/// Short enough to show in a sentence.
fn shorten(name: &str) -> String {
    const LONGEST: usize = 40;
    let mut short: String = name.chars().take(LONGEST).collect();
    if short.len() < name.len() {
        short.push('…');
    }
    short
}
