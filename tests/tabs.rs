//! Tabs, the commands box and the settings.

mod common;

use common::{TestApp, file, folder, start, start_in, start_with, start_with_many_tabs};
use egui::Key;
use egui_kittest::kittest::Queryable;

#[test]
fn notes_are_named_by_their_first_line_and_closed_ones_come_back() {
    let mut app = start();
    assert_eq!(app.tabs(), ["New note"]);
    app.type_text("Council follow-up");
    app.ctrl(Key::N);
    app.type_text("Budget");
    assert_eq!(app.tabs(), ["Council follow-up", "Budget"]);
    app.click("Close Council follow-up");
    assert_eq!(app.tabs(), ["Budget"]);
    app.ctrl(Key::W);
    assert_eq!(app.tabs(), ["New note"]);
    app.ctrl_shift(Key::T);
    app.ctrl_shift(Key::T);
    assert_eq!(app.tabs(), ["New note", "Budget", "Council follow-up"]);
    assert_eq!(app.shown(), "Council follow-up");
    app.click("Budget");
    assert_eq!(app.shown(), "Budget");
}

#[test]
fn the_commands_box_finds_a_command_and_enter_runs_it() {
    let mut app = start();
    app.press(Key::F1);
    app.type_text("new no");
    assert!(app.sees("New note"));
    assert!(!app.sees("Undo"));
    app.press(Key::Enter);
    assert_eq!(app.tabs().len(), 2);
    app.type_text("typing goes to the note again");
    assert_eq!(app.text(), "typing goes to the note again");
}

#[test]
fn the_tabs_move_to_the_top_and_stay_there() {
    let data = folder();
    let place = |app: &common::TestApp| app.harness.get_by_label("New note (Ctrl+N)").rect().min;
    let mut app = start_in(Some(data.clone()), Vec::new());
    assert!(place(&app).x > 800.0, "the bar starts on the right");
    app.command("Show tabs at the top");
    let text = app.harness.get_by_label("Text").rect();
    assert!(
        text.top() > 30.0 && text.width() > 1000.0,
        "the text uses the whole width"
    );
    drop(app);
    let app = start_in(Some(data), Vec::new());
    assert!(app.harness.get_by_label("Text").rect().width() > 1000.0);
}

#[test]
fn closing_several_files_with_unsaved_changes_asks_for_each() {
    let open = || {
        let paths = ["a.txt", "b.txt", "c.txt", "clean.txt"].map(|name| file(name, "old"));
        let mut app = start_with(paths.to_vec());
        for name in ["a.txt", "b.txt", "c.txt"] {
            app.click(name);
            app.type_text("!");
        }
        app.ctrl(Key::N);
        app.type_text("Note");
        app.command("Close other tabs");
        assert_eq!(app.tabs(), ["a.txt", "b.txt", "c.txt", "Note"], "nothing to ask");
        (app, paths)
    };
    // The answers for c.txt, b.txt and a.txt, the tabs after that, and the files.
    let cases: [(&[&str], &[&str], [&str; 3]); 3] = [
        (&["Don't save", "Save", "Save"], &["Note"], ["!old", "!old", "old"]),
        (
            &["Save", "Don't save", "Cancel"],
            &["a.txt", "Note"],
            ["old", "old", "!old"],
        ),
        (&["Cancel"], &["a.txt", "b.txt", "c.txt", "Note"], ["old", "old", "old"]),
    ];
    for (answers, tabs, content) in cases {
        let (mut app, paths) = open();
        for (answer, name) in answers.iter().zip(["c.txt", "b.txt", "a.txt"]) {
            assert!(app.sees(&format!("Save changes to {name}?")), "{answers:?}");
            assert_eq!(app.app().tab().title(), name, "the file is in view behind the question");
            app.click(answer);
        }
        app.wait("the saves", |app| !app.app().is_busy());
        assert!(!app.sees("Don't save"), "Cancel also ends the questions after it");
        assert_eq!(app.tabs(), tabs, "{answers:?}");
        for (path, content) in paths.iter().zip(content) {
            assert_eq!(std::fs::read_to_string(path).unwrap(), content, "{answers:?}");
        }
    }
}

#[test]
fn pinned_tabs_and_their_order_come_back() {
    let data = folder();
    let mut app = start_with_many_tabs(Some(data.clone()));
    app.ctrl_shift(Key::PageDown);
    app.command("Pin tab");
    app.ctrl_shift(Key::PageUp);
    let state = |app: &TestApp| {
        let tabs = app.app().tabs.iter();
        let tabs: Vec<_> = tabs.map(|t| (t.id, t.title(), t.pinned)).collect();
        (tabs, app.app().active, app.shown())
    };
    let before = state(&app);
    assert_eq!(app.app().pinned(), 4);
    drop(app);
    assert_eq!(state(&start_in(Some(data), Vec::new())), before);
}

#[test]
fn closing_other_tabs_ends_at_the_tab_that_was_kept() {
    let paths = ["a.txt", "b.txt", "c.txt"].map(|name| file(name, "old"));
    for answer in ["Save", "Don't save"] {
        let mut app = start_with(paths.to_vec());
        app.type_text("!");
        for name in ["b.txt", "a.txt"] {
            app.click(name);
            app.command("Pin tab");
        }
        app.command("Close other tabs");
        app.click(answer);
        app.wait("the save", |app| !app.app().is_busy());
        assert_eq!((app.tabs().len(), app.app().tab().title().as_str()), (2, "a.txt"));
    }
}
