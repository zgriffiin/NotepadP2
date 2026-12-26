//! Logs: the levels and the times stand out, the rest is plain.

use super::{State, Step, Token, char_at, run, space};

const LEVELS: [(Token, &[&str]); 4] = [
    (
        Token::Error,
        &[
            "error",
            "err",
            "fatal",
            "critical",
            "severe",
            "fail",
            "failed",
            "exception",
        ],
    ),
    (Token::Warning, &["warn", "warning"]),
    (Token::Info, &["info", "information", "notice"]),
    (Token::Debug, &["debug", "trace", "verbose"]),
];

pub fn step(text: &str, at: usize) -> Step {
    let first = char_at(text, at);
    let (token, end) = if first.is_whitespace() {
        (Token::Plain, space(text, at))
    } else if first.is_alphabetic() {
        let end = run(text, at, |c| c.is_alphanumeric() || c == '_');
        (level(text, at, end), end)
    } else if first.is_ascii_digit() {
        let end = run(text, at, |c| c.is_ascii_alphanumeric() || "-/:.,+".contains(c));
        let end = at + text[at..end].trim_end_matches(['-', '/', ':', '.', ',', '+']).len();
        (
            if is_time(&text[at..end]) {
                Token::Time
            } else {
                Token::Plain
            },
            end,
        )
    } else {
        (Token::Plain, at + first.len_utf8())
    };
    (token, end, State::Open)
}

/// The level a word stands for. In small letters it only counts where a level is written, as in
/// "[error]" or "warning:", and not in a sentence.
fn level(text: &str, at: usize, end: usize) -> Token {
    let word = &text[at..end];
    let marked = text[..at].ends_with(['[', '|', '<']) || text[end..].starts_with([']', '|', ':', '>']);
    if !marked && word.chars().any(char::is_lowercase) {
        return Token::Plain;
    }
    let word = word.to_lowercase();
    let found = LEVELS.iter().find(|(_, words)| words.contains(&word.as_str()));
    found.map_or(Token::Plain, |(token, _)| *token)
}

/// True for a date, a time, or both, such as "2026-12-26T07:15:02.120Z" and "12/26/2026".
fn is_time(run: &str) -> bool {
    let count = |sign: char| run.matches(sign).count();
    let digits = run.chars().all(|c| c.is_ascii_digit() || "-/:.,+TZ".contains(c));
    digits && (count(':') >= 1 || count('-') == 2 || count('/') == 2)
}
