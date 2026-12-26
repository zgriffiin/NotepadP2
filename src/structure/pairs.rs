//! Finds which start and end belong together, also in text with errors.

use crate::view::Section;
use ropey::Rope;
use std::collections::HashMap;
use std::ops::Range;

/// A start or end tag, or a bracket.
#[derive(Clone, Debug, PartialEq)]
pub struct End {
    pub range: Range<usize>,
    /// The part to mark: the name in a tag, or the bracket.
    pub mark: Range<usize>,
    /// The index of the end that belongs to it.
    pub partner: Option<usize>,
}

/// What a closing tag or bracket closes.
#[derive(Debug, PartialEq)]
pub enum Closed {
    /// The one opened last.
    Last,
    /// One opened earlier. The one opened last, with this index, stays open.
    Earlier(usize),
    /// Nothing. The index is of the one opened last.
    Nothing(Option<usize>),
}

#[derive(Default)]
pub struct Matcher<'a> {
    pub ends: Vec<End>,
    /// The open ones, with their names.
    open: Vec<(usize, &'a str)>,
    /// How many are open by name, so a name that is not open is known without a search.
    names: HashMap<&'a str, usize>,
}

impl<'a> Matcher<'a> {
    pub fn open(&mut self, name: &'a str, range: Range<usize>, mark: Range<usize>) {
        self.open.push((self.ends.len(), name));
        *self.names.entry(name).or_default() += 1;
        self.ends.push(End {
            range,
            mark,
            partner: None,
        });
    }

    pub fn close(&mut self, name: &str, range: Range<usize>, mark: Range<usize>) -> Closed {
        let this = self.ends.len();
        self.ends.push(End {
            range,
            mark,
            partner: None,
        });
        let last = self.open.last().map(|(index, _)| *index);
        if self.names.get(name).is_none_or(|count| *count == 0) {
            return Closed::Nothing(last);
        }
        while let Some((index, open)) = self.open.pop() {
            if let Some(count) = self.names.get_mut(open) {
                *count -= 1;
            }
            if open == name {
                self.ends[index].partner = Some(this);
                self.ends[this].partner = Some(index);
                return if last == Some(index) {
                    Closed::Last
                } else {
                    Closed::Earlier(last.unwrap_or(index))
                };
            }
        }
        Closed::Nothing(None)
    }

    /// The bracket at the byte `at`, if there is one. `None` when it is no bracket or opens.
    pub fn bracket(&mut self, text: &'a str, at: usize) -> Option<Closed> {
        let range = at..at + 1;
        match text.get(range.clone())? {
            open @ ("{" | "[" | "(") => {
                self.open(open, range.clone(), range);
                None
            }
            "}" => Some(self.close("{", range.clone(), range)),
            "]" => Some(self.close("[", range.clone(), range)),
            ")" => Some(self.close("(", range.clone(), range)),
            _ => None,
        }
    }

    /// The index of the one opened last that is still open.
    pub fn last_open(&self) -> Option<usize> {
        self.open.last().map(|(index, _)| *index)
    }

    /// The name of the one opened last.
    pub fn last_name(&self) -> Option<&'a str> {
        self.open.last().map(|(_, name)| *name)
    }
}

/// The sections that can collapse: from the line after a start up to the line of its end. For a
/// line where several start, only the outermost. `ends` counts in characters.
pub fn sections(ends: &[End], rope: &Rope) -> Vec<Section> {
    let mut sections = Vec::new();
    let (mut line, mut line_end) = (0, 0);
    let mut used = None;
    for end in ends {
        let Some(partner) = end.partner.map(|index| &ends[index]) else {
            continue;
        };
        if partner.range.start < end.range.start {
            continue;
        }
        // Most lines hold several tags, so the line is only looked up when it is left.
        if end.range.start >= line_end {
            line = rope.char_to_line(end.range.start);
            line_end = rope.line_to_char(line + 1);
        }
        if used == Some(line) || partner.range.start < line_end {
            continue;
        }
        let hidden = line_end..rope.line_to_char(rope.char_to_line(partner.range.start));
        if !hidden.is_empty() {
            used = Some(line);
            sections.push(Section {
                head: end.range.start,
                hidden,
            });
        }
    }
    sections
}
