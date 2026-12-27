//! Markdown tabs after the app starts again.

mod common;

use common::data::{note, start_on};
use common::{TestApp, file, folder, start_in};
use egui::Key;

fn wait(app: &mut TestApp) {
    app.wait("the file", |app| !app.app().is_busy());
}

/// What a user sees of the tab, and where the caret is.
fn place(app: &TestApp) -> (String, String, String, notepadp2::doc::Selection, Vec<String>) {
    let tab = app.app().tab();
    let caret = tab.doc.selection();
    (tab.title(), app.text(), app.shown(), caret, app.tabs())
}

/// Goes to a place in the middle of the text, types there, and scrolls the caret out of view.
fn work(app: &mut TestApp, typed: &str) {
    app.ctrl(Key::End);
    for _ in 0..4 {
        app.press(Key::PageUp);
    }
    app.type_text(typed);
    let at_caret = app.shown();
    app.harness.hover_at(app.rect("Text").center());
    app.harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 900.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    app.settle();
    assert_ne!(app.shown(), at_caret, "it scrolls");
}

/// Works on the text in one of its views, starts the app again, and closes and reopens the tab.
fn comes_back(text: &str, is_file: bool, source: bool, typed: &str) {
    let data = folder();
    let files = if is_file {
        vec![file("guide.md", text)]
    } else {
        Vec::new()
    };
    let mut app = start_in(Some(data.clone()), files);
    if !is_file {
        note(&mut app, text);
        app.command("Show as Markdown");
    }
    if source {
        app.command("Show Markdown source");
    }
    work(&mut app, typed);
    let before = place(&app);
    assert_eq!(before.2.contains("**"), source);
    drop(app);

    let mut app = start_on(&data);
    wait(&mut app);
    assert_eq!(place(&app), before);
    app.type_text("x");
    assert_ne!(app.text(), before.1, "typing goes on");
    app.ctrl(Key::Z);
    assert_eq!(app.text(), before.1);
    if typed.is_empty() || !is_file {
        app.ctrl(Key::W);
        app.ctrl_shift(Key::T);
        wait(&mut app);
        assert!(!app.shown().contains("**"), "formatted again");
    }
}

/// Each view comes back with the caret, the scroll position and what was typed, for a file with
/// and without unsaved text and for a note. Closing the tab ends the view of the source.
#[test]
fn a_markdown_tab_comes_back_in_the_view_it_had() {
    let text: String = (1..=300)
        .map(|i| format!("## Part {i}\n\nSome **bold** text and [a link](https://a.org).\n\n"))
        .collect();
    for (is_file, source, typed) in [
        (true, false, ""),
        (true, false, "new "),
        (true, true, ""),
        (true, true, "new "),
        (false, false, ""),
        (false, true, "new "),
    ] {
        println!("a file: {is_file}, source: {source}, typed: {typed:?}");
        comes_back(&text, is_file, source, typed);
    }
}
