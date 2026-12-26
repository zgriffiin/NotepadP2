//! Lays out XML and JSON: with each element or value on a line of its own, or without any space
//! between them. Only white space that means nothing changes. Everything else is copied as it is.

use super::xml_parts as xml;
use super::{Problem, Reading, Structure, json};
use crate::present::Kind;
use ropey::Rope;
use std::ops::Range;

const INDENT: &str = "  ";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Indented, on many lines.
    Open,
    Compact,
}

/// The text laid out, and where the character `caret` is in it. Text with an error is not laid
/// out, because it is not known what it means.
pub fn format(kind: Kind, rope: &Rope, style: Style, caret: usize) -> Result<(String, usize), Problem> {
    let structure = Structure::read(kind, rope);
    if let Some(problem) = structure.problem {
        return Err(problem);
    }
    let text = rope.to_string();
    let mut out = Out {
        source: &text,
        text: String::with_capacity(text.len() * 3 / 2),
        style,
        depth: 0,
        caret: rope.char_to_byte(caret),
        new_caret: None,
    };
    if kind == Kind::Xml {
        lay_out_xml(&text, rope, &mut out);
    } else {
        lay_out_json(&text, &mut out);
    }
    if text.ends_with('\n') && !out.text.is_empty() {
        out.text.push('\n');
    }
    let caret = out.new_caret.unwrap_or(out.text.len());
    let caret = out.text[..caret].chars().count();
    Ok((out.text, caret))
}

/// The text that is being made.
struct Out<'a> {
    source: &'a str,
    text: String,
    style: Style,
    depth: usize,
    /// The caret in the source, and once it is passed, in the new text.
    caret: usize,
    new_caret: Option<usize>,
}

impl Out<'_> {
    fn copy(&mut self, range: Range<usize>) {
        if self.new_caret.is_none() && self.caret < range.end {
            self.new_caret = Some(self.text.len() + self.caret.saturating_sub(range.start));
        }
        self.text.push_str(&self.source[range]);
    }

    fn new_line(&mut self) {
        if self.style == Style::Open && !self.text.is_empty() {
            self.text.push('\n');
            self.text.push_str(&INDENT.repeat(self.depth));
        }
    }
}

/// An element or something else in the content of an element.
struct Node {
    part: xml::Part,
    /// For a start tag: the index of its end tag, and whether the space inside means nothing.
    end: usize,
    spaces_are_free: bool,
}

fn lay_out_xml(text: &str, rope: &Rope, out: &mut Out<'_>) {
    let nodes = nodes(text, rope);
    let mut at = 0;
    while let Some(node) = nodes.get(at) {
        let range = node.part.range.clone();
        at += 1;
        match node.part.kind {
            // Only white space comes here: other text is copied with its element.
            xml::Kind::Text => continue,
            xml::Kind::Close => out.depth = out.depth.saturating_sub(1),
            _ => {}
        }
        out.new_line();
        if node.part.kind == xml::Kind::Start && !node.spaces_are_free {
            out.copy(range.start..nodes[node.end].part.range.end);
            at = node.end + 1;
            continue;
        }
        out.copy(range);
        out.depth += usize::from(node.part.kind == xml::Kind::Start);
    }
}

/// An element that is open while the nodes are read.
struct Element {
    index: usize,
    has_elements: bool,
    /// It has text, or says that its spaces have a meaning.
    keeps_spaces: bool,
}

/// All parts of the text, with what is known of each element. The text has no errors.
fn nodes(text: &str, rope: &Rope) -> Vec<Node> {
    let mut reading = Reading::new(text, rope);
    let mut parts = xml::Parts::new(text, false);
    let mut nodes: Vec<Node> = Vec::new();
    let mut open: Vec<Element> = Vec::new();
    let mut is_drawing = None;
    while let Some(part) = parts.next(&mut reading) {
        let index = nodes.len();
        let content = &text[part.range.clone()];
        if let Some(parent) = open.last_mut() {
            parent.has_elements |= matches!(part.kind, xml::Kind::Start | xml::Kind::Empty);
            let is_text = part.kind == xml::Kind::Text && !content.trim_matches(is_space).is_empty();
            parent.keeps_spaces |= is_text || part.kind == xml::Kind::CData;
        }
        match part.kind {
            xml::Kind::Start => {
                let name = &text[part.name.clone()];
                let is_drawing = *is_drawing.get_or_insert(name == "svg");
                // Spaces between the parts of a text show in a drawing.
                let keeps_spaces = keeps_spaces(content) || (is_drawing && name == "text");
                open.push(Element {
                    index,
                    has_elements: false,
                    keeps_spaces,
                });
            }
            xml::Kind::Close => {
                if let Some(element) = open.pop() {
                    nodes[element.index].end = index;
                    nodes[element.index].spaces_are_free = element.has_elements && !element.keeps_spaces;
                }
            }
            _ => {}
        }
        nodes.push(Node {
            part,
            end: index,
            spaces_are_free: false,
        });
    }
    nodes
}

/// What XML counts as white space. A no-break space, for one, is text.
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

/// True for a start tag with xml:space="preserve".
fn keeps_spaces(tag: &str) -> bool {
    tag.match_indices("xml:space").any(|(at, found)| {
        let after = &tag[at + found.len()..];
        let value = after.trim_start().strip_prefix('=').unwrap_or_default().trim_start();
        value.starts_with("\"preserve\"") || value.starts_with("'preserve'")
    })
}

fn lay_out_json(text: &str, out: &mut Out<'_>) {
    let mut before: Option<json::Part> = None;
    // The kind of the last token that is no comment.
    let mut value = None;
    let mut next = json::next(text, 0);
    while let Some(part) = next {
        if part.kind == json::Kind::Close {
            out.depth = out.depth.saturating_sub(1);
        }
        if let Some(before) = &before {
            match json_gap(text, before, value, &part) {
                Gap::None => {}
                Gap::Space if out.style == Style::Compact => {}
                Gap::Space => out.text.push(' '),
                Gap::Line => out.new_line(),
                Gap::LineAlways if out.style == Style::Compact => out.text.push('\n'),
                Gap::LineAlways => out.new_line(),
            }
        }
        out.copy(part.range.clone());
        out.depth += usize::from(part.kind == json::Kind::Open);
        if part.kind != json::Kind::Comment {
            value = Some(part.kind);
        }
        next = json::next(text, part.range.end);
        before = Some(part);
    }
}

/// What goes between two tokens. In compact text, only `LineAlways` does.
enum Gap {
    None,
    Space,
    Line,
    /// After a comment that ends with its line.
    LineAlways,
}

/// The gap between `before` and `part`. `value` is the last token that is no comment.
fn json_gap(text: &str, before: &json::Part, value: Option<json::Kind>, part: &json::Part) -> Gap {
    use json::Kind::{Close, Colon, Comma, Comment, Open};
    if before.kind == Comment && text[before.range.clone()].starts_with("//") {
        return Gap::LineAlways;
    }
    let same_line = !text[before.range.end..part.range.start].contains('\n');
    match (before.kind, part.kind) {
        (_, Comment) if same_line => Gap::Space,
        (_, Comment) => Gap::Line,
        (_, Comma | Colon) | (Open, Close) => Gap::None,
        (_, Close) => Gap::Line,
        (Comment, _) if same_line => Gap::Space,
        _ if matches!(value, Some(Open | Comma)) => Gap::Line,
        _ => Gap::Space,
    }
}
