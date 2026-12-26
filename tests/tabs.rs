//! Tabs, the commands box and the settings.

mod common;

use common::{folder, start, start_in};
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
