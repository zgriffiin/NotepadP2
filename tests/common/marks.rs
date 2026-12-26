//! A Markdown source with the caret in it as `‸`, or the selection as `«…»`.

use super::{TestApp, file, start_with};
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
