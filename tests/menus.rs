//! The right-click menus and the commands box.

mod common;

use common::{TestApp, file, folder, notes, start, start_in, start_with};
use egui::{Key, Modifiers, ViewportCommand, vec2};
use egui_kittest::kittest::Queryable;
use std::cell::RefCell;
use std::path::{Path, PathBuf};

#[test]
fn the_menu_of_a_tab_works_on_that_tab() {
    thread_local!(static SHOWN: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) });
    let path = file("fees.sql", "SELECT 1");
    let mut app = start_with(vec![path.clone()]);
    app.app_mut().explorer = |path: &Path| SHOWN.with_borrow_mut(|s| s.push(path.to_owned()));
    for text in ["one", "two"] {
        app.ctrl(Key::N);
        app.type_text(text);
    }
    app.right_click("one");
    assert_eq!(
        app.menu(),
        ["Pin tab", "Close tab", "Close other tabs"],
        "a note has no path"
    );
    app.press(Key::Escape);
    assert!(app.menu().is_empty());

    app.right_click("fees.sql");
    app.click("Show in File Explorer");
    assert_eq!(SHOWN.take(), std::slice::from_ref(&path));
    app.right_click("fees.sql");
    app.harness.get_by_label("Copy path").click();
    let mut copied = None;
    for _ in 0..3 {
        app.harness.step();
        let commands = &app.harness.output().platform_output.commands;
        copied = copied.or(commands.iter().find_map(|c| match c {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        }));
    }
    assert_eq!(copied, Some(path.display().to_string()));

    app.click("two");
    app.command("Pin tab");
    app.right_click("one");
    app.click("Close other tabs");
    assert_eq!(app.tabs(), ["two", "one"], "pinned tabs stay");
    assert!(app.sees("1 tab closed. To reopen it, press Ctrl+Shift+T."));
}

#[test]
fn the_menu_of_the_text_edits_it() {
    let mut app = start();
    app.type_text("one two");
    let word = |app: &TestApp| app.rect("Text").min + vec2(100.0, 16.0);
    let at = word(&app);
    app.right_click_at(at);
    assert_eq!(app.menu(), ["Paste", "Select all", "Print…"], "nothing is selected");
    app.click("Select all");
    app.right_click_at(app.rect("Text").min + vec2(60.0, 16.0));
    let entries = app.menu();
    assert_eq!(entries[..4], ["Cut", "Copy", "Paste", "Select all"]);
    assert!(entries.len() <= 8, "the menu stays short: {entries:?}");
    app.click("Cut");
    assert_eq!(app.text(), "");
    app.ctrl(Key::Z);
    assert_eq!(app.text(), "one two");

    // With the menu open, a right-click elsewhere moves the menu and the caret there.
    let start = app.rect("Text").min + vec2(40.0, 16.0);
    app.click_at(word(&app), Modifiers::NONE);
    app.right_click_at(word(&app));
    app.right_click_at(start);
    app.press(Key::Escape);
    app.type_text("_");
    assert_eq!(app.text(), "_one two");
    app.ctrl(Key::Z);
    app.ctrl(Key::A);

    // From the keyboard, and Paste asks the window for the clipboard.
    app.press_with(Modifiers::SHIFT, Key::F10);
    assert_eq!(app.focused().as_deref(), Some("Cut"));
    app.press(Key::ArrowDown);
    app.press(Key::ArrowDown);
    app.harness.key_down(Key::Enter);
    app.harness.step();
    let mut asked = app.harness.output().viewport_output.values().flat_map(|v| &v.commands);
    assert!(asked.any(|c| *c == ViewportCommand::RequestPaste));
    app.harness.key_up(Key::Enter);
    app.settle();
    app.paste("three");
    assert_eq!(app.text(), "three", "the text has the keyboard again");
}

#[test]
fn the_commands_box_finds_what_a_person_means() {
    let data = folder();
    let mut app = start_in(Some(data.clone()), Vec::new());
    let first = |app: &mut TestApp, typed: &str| {
        app.press(Key::F1);
        app.type_text(typed);
        let names = app.menu();
        app.press(Key::Escape);
        names[0].clone()
    };
    for (typed, expected) in [
        ("wrap", "Wrap long lines"),
        ("font", "Larger text"),
        ("dark", "Use the dark theme"),
        ("options", "Settings"),
        ("line", "Go to line"),
        ("go", "Go to line"),
        ("text size", "Normal text size"),
        ("ettings", "Settings"),
    ] {
        if typed == "text size" {
            app.command("Larger text");
        }
        assert_eq!(first(&mut app, typed), expected, "{typed}");
    }
    assert_eq!(first(&mut app, ""), "Larger text", "the command used last is on top");
    drop(app);
    let mut app = start_in(Some(data), Vec::new());
    assert_eq!(first(&mut app, ""), "Larger text", "also after a restart");

    // It also finds an open tab.
    app.type_text("Budget for January");
    app.ctrl(Key::N);
    app.press(Key::F1);
    app.type_text("budg");
    app.press(Key::Enter);
    assert_eq!(app.shown(), "Budget for January");
}

#[test]
fn shortcuts_make_way_for_what_is_open_in_front() {
    let mut app = start();
    app.type_text("kept");
    app.press(Key::F1);
    app.type_text("x");
    app.ctrl(Key::Z);
    app.ctrl(Key::A);
    app.press(Key::Escape);
    app.type_text("!");
    assert_eq!(app.text(), "kept!", "undo and select all belong to the text field");
    app.press(Key::F1);
    app.ctrl(Key::G);
    assert!(app.sees("Line number") && !app.sees("Find a command or an open tab"));
    app.ctrl(Key::N);
    assert!(!app.sees("Line number"));
    assert_eq!(app.tabs().len(), 2);
}

/// A shortcut with Shift does not do what the same one without Shift does, also when its own
/// command cannot be used now.
#[test]
fn shift_does_not_run_the_command_without_shift() {
    let mut app = notes(&["one"]);
    app.ctrl_shift(Key::Z);
    assert_eq!(app.text(), "one", "there is nothing to redo, and nothing is undone");
    app.ctrl(Key::Z);
    app.ctrl_shift(Key::Z);
    assert_eq!(app.text(), "one", "redo");
    app.ctrl_shift(Key::N);
    assert_eq!(app.tabs(), ["one"], "numbered lists are for Markdown");
    // On many keyboards, these keys need Shift.
    let size = app.app().settings.text_size();
    app.ctrl_shift(Key::Plus);
    app.ctrl_shift(Key::Equals);
    assert_eq!(app.app().settings.text_size(), size + 2.0);
    app.ctrl_shift(Key::Minus);
    assert_eq!(app.app().settings.text_size(), size + 1.0);
}

#[test]
fn closed_tabs_come_back_in_their_order() {
    let mut app = notes(&["one", "two", "three", "four"]);
    app.ctrl(Key::N);
    app.right_click("four");
    app.click("Close other tabs");
    assert!(app.sees("3 tabs closed. To reopen them one at a time, press Ctrl+Shift+T."));
    for _ in 0..3 {
        app.ctrl_shift(Key::T);
    }
    assert_eq!(app.tabs(), ["four", "one", "two", "three"]);
}

#[test]
fn a_menu_closes_when_another_tab_comes_in_view() {
    let mut app = notes(&["mine", "other"]);
    app.right_click("mine");
    assert!(app.sees("Pin tab"));
    app.app_mut().open(vec![file("late.txt", "late")]);
    app.wait("the file to open", |app| !app.app().is_busy());
    assert_eq!(app.shown(), "late");
    assert!(app.menu().is_empty(), "it would work on the wrong tab");
}

#[test]
fn a_menu_makes_way_for_the_text() {
    let mut app = notes(&["one two three"]);
    let text = app.rect("Text").min;
    app.right_click_at(text + vec2(300.0, 300.0));
    assert!(app.sees("Paste"));
    app.drag(text + vec2(20.0, 16.0), text + vec2(300.0, 16.0));
    assert!(app.menu().is_empty(), "a drag beside it closes it");
    app.type_text("x");
    assert_eq!(app.text(), "x");

    // The Tab key closes it, from the first entry and from the last.
    for (key, entry) in [(Key::ArrowDown, "Paste"), (Key::ArrowUp, "Print…")] {
        app.press_with(Modifiers::SHIFT, Key::F10);
        while app.focused().as_deref() != Some(entry) {
            app.press(key);
        }
        app.press(Key::Tab);
        assert!(app.menu().is_empty(), "{entry}");
        assert_eq!(app.focused().as_deref(), Some("Text"), "{entry}");
    }
    assert_eq!(app.text(), "x");
}
