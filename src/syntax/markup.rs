//! XML and HTML.

use super::{LONGEST, Raw, State, Step, Token, char_at, run, space, up_to};

pub fn is_name(c: char) -> bool {
    c.is_alphanumeric() || "-_:.".contains(c) || !c.is_ascii()
}

fn starts_name(c: char) -> bool {
    c.is_alphabetic() || "_:".contains(c)
}

pub fn step(text: &str, at: usize, state: State, html: bool) -> Step {
    let inside = |token: Token, close: &str| {
        let (end, closed) = up_to(text, at, close);
        (token, end, if closed { State::Open } else { state })
    };
    match state {
        State::Comment => inside(Token::Comment, "-->"),
        State::Instruction => inside(Token::Comment, "?>"),
        State::CData => cdata(text, at),
        State::Declaration(brackets) => declaration(text, at, brackets),
        State::TagName(opens) => tag_name(text, at, opens && html),
        State::Tag(raw) => tag(text, at, raw),
        State::Attribute(raw, double) => attribute(text, at, raw, double),
        State::Raw(Raw::Script) => raw(text, at, Raw::Script, "</script"),
        State::Raw(Raw::Style) => raw(text, at, Raw::Style, "</style"),
        _ => open(text, at),
    }
}

fn open(text: &str, at: usize) -> Step {
    let rest = &text[at..];
    let second = rest.chars().nth(1).unwrap_or(' ');
    match rest.as_bytes()[0] {
        b'<' if rest.starts_with("<!--") => (Token::Comment, at + 4, State::Comment),
        b'<' if rest.starts_with("<![CDATA[") => (Token::Comment, at + 9, State::CData),
        b'<' if second == '?' => (Token::Comment, at + 2, State::Instruction),
        b'<' if second == '!' => (Token::Comment, at + 2, State::Declaration(false)),
        b'<' if second == '/' => (Token::Sign, at + 2, State::TagName(false)),
        b'<' if starts_name(second) => (Token::Sign, at + 1, State::TagName(true)),
        b'<' => (Token::Plain, at + 1, State::Open),
        b'&' => {
            let end = run(text, at + 1, |c| c.is_alphanumeric() || c == '#');
            let is_entity = text[end..].starts_with(';');
            let token = if is_entity { Token::Value } else { Token::Plain };
            (token, end + usize::from(is_entity), State::Open)
        }
        b'\n' => (Token::Plain, at + 1, State::Open),
        _ => (Token::Plain, run(text, at, |c| !"<&\n".contains(c)), State::Open),
    }
}

/// Text in CDATA reads as the text it is; only its signs are set apart.
fn cdata(text: &str, at: usize) -> Step {
    if text[at..].starts_with("]]>") {
        return (Token::Comment, at + 3, State::Open);
    }
    let (end, closed) = up_to(text, at, "]]>");
    (Token::Plain, if closed { end - 3 } else { end }, State::CData)
}

fn declaration(text: &str, at: usize, brackets: bool) -> Step {
    let end = run(text, at, |c| !"[]>".contains(c));
    if end > at {
        return (Token::Comment, end, State::Declaration(brackets));
    }
    let state = match text.as_bytes()[at] {
        b'[' => State::Declaration(true),
        b']' => State::Declaration(false),
        _ if brackets => State::Declaration(true),
        _ => State::Open,
    };
    (Token::Comment, at + 1, state)
}

fn tag_name(text: &str, at: usize, may_be_raw: bool) -> Step {
    let end = run(text, at, is_name);
    if end == at {
        return tag(text, at, Raw::No);
    }
    let raw = match text[at..end].to_ascii_lowercase().as_str() {
        "script" if may_be_raw => Raw::Script,
        "style" if may_be_raw => Raw::Style,
        _ => Raw::No,
    };
    (Token::Name, end, State::Tag(raw))
}

fn tag(text: &str, at: usize, raw: Raw) -> Step {
    let first = char_at(text, at);
    match first {
        '>' if raw == Raw::No => (Token::Sign, at + 1, State::Open),
        '>' => (Token::Sign, at + 1, State::Raw(raw)),
        '"' | '\'' => (Token::String, at + 1, State::Attribute(raw, first == '"')),
        // The tag before is not finished.
        '<' => open(text, at),
        _ if first.is_whitespace() => (Token::Plain, space(text, at), State::Tag(raw)),
        _ if is_name(first) => (Token::Word, run(text, at, is_name), State::Tag(raw)),
        _ => (Token::Sign, at + first.len_utf8(), State::Tag(raw)),
    }
}

fn attribute(text: &str, at: usize, raw: Raw, double: bool) -> Step {
    let quote = if double { '"' } else { '\'' };
    // A "<" is not allowed in a value, so there the closing quote is missing.
    let end = run(text, at, |c| c != quote && c != '<');
    if text[end..].starts_with(quote) {
        (Token::String, end + 1, State::Tag(raw))
    } else if end == at {
        open(text, at)
    } else {
        (Token::String, end, State::Attribute(raw, double))
    }
}

/// A script or a style sheet inside HTML, up to its end tag.
fn raw(text: &str, at: usize, raw: Raw, close: &str) -> Step {
    let window = &text[at..text.floor_char_boundary(at + LONGEST)];
    let is_close = |at: &usize| {
        let tag = window.get(*at..*at + close.len());
        tag.is_some_and(|tag| tag.eq_ignore_ascii_case(close))
    };
    let end = match window.match_indices("</").map(|(at, _)| at).find(is_close) {
        Some(0) => return open(text, at),
        Some(found) => at + found,
        None if at + window.len() == text.len() => text.len(),
        // The start of the end tag may be at the end of the window.
        None => text.floor_char_boundary(at + window.len() + 1 - close.len()),
    };
    (Token::Plain, end, State::Raw(raw))
}
