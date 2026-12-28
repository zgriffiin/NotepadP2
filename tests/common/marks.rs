//! A Markdown source with the caret in it as `‸`, or the selection as `«…»`, and what is done
//! to it.

use super::{TestApp, file, start_with};
use egui::{Key, Modifiers};
use notepadp2::doc::Selection;

/// The app with this Markdown open, and the caret or the selection where the signs are.
pub fn open(marked: &str) -> TestApp {
    let source: String = marked.chars().filter(|c| !"‸«»".contains(*c)).collect();
    let mut app = start_with(vec![file("text.md", &source)]);
    let place = |sign: char| marked.chars().position(|c| c == sign);
    let selection = match (place('‸'), place('«'), place('»')) {
        (Some(at), _, _) => Selection::caret(at),
        (_, Some(from), Some(to)) => Selection::new(from, to - 1),
        _ => Selection::default(),
    };
    app.app_mut().tab_mut().doc.select(selection);
    app.settle();
    app
}

/// The source with the caret or the selection in it.
pub fn marked(app: &TestApp) -> String {
    let doc = &app.app().tab().doc;
    let range = doc.selection().range();
    let mut chars: Vec<char> = app.text().chars().collect();
    if range.is_empty() {
        chars.insert(range.start, '‸');
    } else {
        chars.insert(range.end, '»');
        chars.insert(range.start, '«');
    }
    chars.into_iter().collect()
}

#[derive(Debug, Clone, Copy)]
pub enum Do {
    Press(Key),
    With(Modifiers, Key),
    Type(&'static str),
    Paste(&'static str),
    Run(&'static str),
}
pub use Do::{Paste, Press, Run, Type, With};

pub const ENTER: Do = Press(Key::Enter);
pub const BACK: Do = Press(Key::Backspace);
pub const DELETE: Do = Press(Key::Delete);
pub const TAB: Do = Press(Key::Tab);
pub const SHIFT_TAB: Do = With(Modifiers::SHIFT, Key::Tab);
pub const BOLD: Do = With(Modifiers::COMMAND, Key::B);
pub const ITALIC: Do = With(Modifiers::COMMAND, Key::I);

pub fn act(app: &mut TestApp, step: Do) {
    match step {
        Press(key) => app.press(key),
        With(modifiers, key) => app.press_with(modifiers, key),
        Type(text) => text.chars().for_each(|c| app.type_text(&c.to_string())),
        Paste(text) => app.paste(text),
        Run(name) => app.command(name),
    }
}

/// How many undos at most take back a step that changed the text: typing has one for each word with
/// the spaces after it, and one more when it takes the place of a selection. All else is one.
fn undos(step: Do, has_selection: bool) -> usize {
    match step {
        Type(text) => {
            let starts = text.chars().zip(text.chars().skip(1));
            let words = starts.filter(|(a, b)| a.is_whitespace() && !b.is_whitespace());
            1 + words.count() + usize::from(has_selection)
        }
        _ => 1,
    }
}

/// The source before, what is done, the source after, and what shows then.
pub type Case = (&'static str, &'static [Do], &'static str, &'static str);

pub fn check(cases: &[Case]) {
    let mut wrong = Vec::new();
    for (before, steps, after, screen) in cases {
        let mut app = open(before);
        let (original, mut most) = (app.text(), 0);
        for step in *steps {
            let (text, has_selection) = (app.text(), !app.app().tab().doc.selection().is_empty());
            act(&mut app, *step);
            most += if app.text() == text {
                0
            } else {
                undos(*step, has_selection)
            };
        }
        let (source, shown) = (marked(&app), app.shown());
        if source != *after || shown != *screen {
            wrong.push(format!(
                "{before:?} {steps:?}\n  source {source:?}\n  wanted {after:?}\n  screen {shown:?}\n  wanted {screen:?}"
            ));
        }
        for _ in 0..most {
            app.ctrl(Key::Z);
        }
        if app.text() != original {
            wrong.push(format!("{before:?} {steps:?}\n  after {most} undos {:?}", app.text()));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
}
