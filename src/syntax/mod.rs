//! Cuts text into tokens for its colors. Every language works the same way: `step` reads the
//! next token from a position and a state, and gives the state after it. The state is all that
//! has to be remembered of the text before, so reading can start anywhere it is known.

mod log;
mod markup;
mod rules;
mod words;

pub use markup::is_name;
use rules::Rules;
use serde::{Deserialize, Serialize};

/// The longest token, in bytes. Longer comments and strings come in several tokens.
const LONGEST: usize = 512;

/// What a token is, which decides its color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    Plain,
    Comment,
    String,
    /// A number, a value with a name such as `true`, or an entity such as `&amp;`.
    Value,
    /// A word of the language, or an attribute.
    Word,
    /// A tag, or the name of a value.
    Name,
    /// Brackets, commas and other signs.
    Sign,
    Time,
    Error,
    Warning,
    Info,
    Debug,
}

/// What the text before a token leaves open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Open,
    Comment,
    LineComment,
    /// Inside the quotes with this number in the rules, and whether they hold a name.
    Quoted(u8, bool),
    /// After the "<" or "</" of a tag; true for "<".
    TagName(bool),
    Tag(Raw),
    /// Inside the value of an attribute; true for double quotes.
    Attribute(Raw, bool),
    CData,
    Instruction,
    /// Inside a declaration such as DOCTYPE, and whether inside its square brackets.
    Declaration(bool),
    Raw(Raw),
}

/// Whether the content of an HTML element is not HTML.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Raw {
    #[default]
    No,
    Script,
    Style,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    Xml,
    Html,
    Json,
    Sql,
    Yaml,
    Settings,
    Log,
    /// JavaScript, Java, C#, Rust and others with the same signs.
    Braces,
    Python,
    PowerShell,
    Shell,
    Batch,
    Css,
}

/// A token, the byte where it ends, and the state after it.
pub type Step = (Token, usize, State);

impl Language {
    /// The token at the byte `at`, which is not the end of `text`.
    pub fn step(self, text: &str, at: usize, state: State) -> Step {
        let rules: &Rules = match self {
            Self::Xml => return markup::step(text, at, state, false),
            Self::Html => return markup::step(text, at, state, true),
            Self::Log => return log::step(text, at),
            Self::Json => &words::JSON,
            Self::Sql => &words::SQL,
            Self::Yaml => &words::YAML,
            Self::Settings => &words::SETTINGS,
            Self::Braces => &words::BRACES,
            Self::Python => &words::PYTHON,
            Self::PowerShell => &words::POWERSHELL,
            Self::Shell => &words::SHELL,
            Self::Batch => &words::BATCH,
            Self::Css => &words::CSS,
        };
        rules.step(text, at, state)
    }
}

/// The next characters from `at` that are `good`, up to the longest token.
fn run(text: &str, at: usize, good: impl Fn(char) -> bool) -> usize {
    let window = &text[at..text.floor_char_boundary(at + LONGEST)];
    at + window.find(|c| !good(c)).unwrap_or(window.len())
}

/// The end of the text up to and with `close`, and whether it is there. When it is not near,
/// this is the end of the longest token.
fn up_to(text: &str, at: usize, close: &str) -> (usize, bool) {
    let window = &text[at..text.floor_char_boundary(at + LONGEST)];
    if let Some(found) = window.find(close) {
        return (at + found + close.len(), true);
    }
    if at + window.len() == text.len() {
        return (text.len(), false);
    }
    // The start of `close` may be at the end of the window.
    (text.floor_char_boundary(at + window.len() + 1 - close.len()), false)
}

/// White space up to and with the first line end, so a token ends where each line starts.
fn space(text: &str, at: usize) -> usize {
    let end = run(text, at, |c| c.is_whitespace() && c != '\n');
    end + usize::from(text[end..].starts_with('\n'))
}

fn char_at(text: &str, at: usize) -> char {
    text[at..].chars().next().unwrap_or(' ')
}
