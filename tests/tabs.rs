//! Tabs, the commands box and the settings.

mod common;

use common::{TestApp, file, folder, notes, start, start_in, start_with, start_with_many_tabs};
use egui::{Key, Modifiers, Rect, Vec2, vec2};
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

const NEW: &str = "New note (Ctrl+N)";
const SIDES: [(&str, bool); 2] = [("Show tabs on the right", false), ("Show tabs at the top", true)];

/// Where the tabs are, also those that are scrolled out of view.
fn places(app: &TestApp) -> Vec<Rect> {
    let tabs = app.harness.get_all_by_role(egui::accesskit::Role::Tab);
    tabs.map(|tab| tab.rect()).collect()
}

fn go_to_side(app: &mut TestApp, (command, top): (&str, bool)) {
    if top {
        app.command(command);
    }
}

/// The room between the last tab and the button.
fn gap(app: &TestApp, top: bool) -> f32 {
    let (last, new) = (*places(app).last().unwrap(), app.rect(NEW));
    if top {
        new.left() - last.right()
    } else {
        new.top() - last.bottom()
    }
}

#[test]
fn the_new_note_button_follows_the_last_tab() {
    for (command, top) in SIDES {
        for texts in [&["one"][..], &["one", "two"]] {
            let mut app = notes(texts);
            go_to_side(&mut app, (command, top));
            new_note_goes_to_the_end(&mut app, top);
        }
        let mut app = start_with_many_tabs(None);
        go_to_side(&mut app, (command, top));
        new_note_goes_to_the_end(&mut app, top);
    }
}

/// Clicks the button, which is right after the last tab before and after that.
fn new_note_goes_to_the_end(app: &mut TestApp, top: bool) {
    let count = app.tabs().len();
    let what = format!("top: {top}, {count} tabs");
    let new = app.rect(NEW);
    if top {
        assert!(new.right() < app.rect("Open file (Ctrl+O)").left(), "{what}");
    } else {
        assert_eq!(new.x_range(), places(app)[0].x_range(), "{what}: as wide as a tab");
        assert!(new.top() > app.rect("Save (Ctrl+S)").bottom(), "{what}");
    }
    let is_after_the_last = |app: &TestApp| (gap(app, top) - 4.0).abs() < 0.1;
    assert!(count > 30 || is_after_the_last(app), "{what}");
    app.right_click(NEW);
    assert!(!app.sees("Pin tab"), "{what}: it is not a tab");
    // Longer than between the clicks of a double-click.
    app.harness.run_steps(20);
    app.click(NEW);
    app.harness.run_steps(20);
    assert_eq!(app.tabs().len(), count + 1, "{what}");
    assert!(is_after_the_last(app), "{what}: the new note is in view");
    app.type_text("Agenda");
    assert_eq!(app.text(), "Agenda", "{what}: the caret is in the text");
}

/// Each frame counts, because what is right only one frame later flickers.
#[test]
fn the_new_note_button_does_not_jump_while_the_window_is_resized() {
    // With 20 tabs, the size where they just fit is between the smallest and the largest window.
    let texts: Vec<String> = (0..20).map(|i| format!("Note {i:02} {}", "x".repeat(i))).collect();
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    // How much the window grows each time, and the room after the button.
    for (side, by, after) in [(SIDES[0], vec2(0.0, 5.0), 8.0), (SIDES[1], vec2(30.0, 0.0), 118.0)] {
        let mut app = notes(&texts);
        go_to_side(&mut app, side);
        app.harness.set_size(SMALL);
        app.press(Key::F6);
        app.harness.run_steps(20);
        assert!(
            places(&app)[0].min.to_vec2().min_elem() < 0.0,
            "{side:?}: it is scrolled to the end"
        );
        let mut before = end_of_button(&app, side.1);
        let mut fitting = 0;
        // It grows until all tabs fit, and shrinks again.
        for step in (0..=100).chain((0..=100).rev()) {
            let size = SMALL + by * step as f32;
            app.harness.set_size(size);
            app.harness.step();
            let (end, what) = (end_of_button(&app, side.1), format!("{side:?}, {size:?}"));
            let room = if side.1 { size.x } else { size.y } - after;
            fitting += i32::from(is_placed(&app, side.1, room, &what));
            assert!((end - before).abs() <= by.max_elem() + 0.5, "{what}: it jumped");
            before = end;
        }
        assert!(
            (20..180).contains(&fitting),
            "{side:?}: {fitting} of the sizes had room"
        );
    }
}

const SMALL: Vec2 = Vec2::new(480.0, 320.0);

fn end_of_button(app: &TestApp, top: bool) -> f32 {
    let new = app.rect(NEW);
    if top { new.right() } else { new.bottom() }
}

/// Checks the place of the button when the tabs and the button have `room`. Returns true when
/// all tabs fit.
fn is_placed(app: &TestApp, top: bool, room: f32, what: &str) -> bool {
    let (end, gap) = (end_of_button(app, top), gap(app, top));
    assert!(end <= room + 0.1, "{what}: it ends at {end}, not before {room}");
    assert!(gap < 4.1, "{what}: {gap} of empty room after the last tab");
    let fits = end < room - 0.5;
    assert!(!fits || gap > 3.9, "{what}: it covers the last tab by {gap}");
    if !top {
        // Always the same width, also when the scroll bar shows.
        let across = egui::Rangef::new(app.rect("Width of the tab bar").left() + 8.0, SMALL.x - 8.0);
        assert_eq!(app.rect(NEW).x_range(), across, "{what}");
        assert_eq!(places(app)[0].x_range(), across, "{what}");
    }
    fits
}

#[test]
fn a_tab_dropped_on_the_new_note_button_becomes_the_last_one() {
    for side in SIDES {
        for many in [false, true] {
            let mut app = if many {
                start_with_many_tabs(None)
            } else {
                notes(&["a", "b", "c"])
            };
            go_to_side(&mut app, side);
            app.harness.run_steps(20);
            let index = if many { 6 } else { 0 };
            let title = app.tabs()[index].clone();
            app.drag(places(&app)[index].center(), app.rect(NEW).center());
            let tabs = app.tabs();
            assert!(!many || tabs.len() == 35);
            if many {
                // The list scrolls meanwhile, so it goes behind the last tab that was in view.
                assert!(tabs.iter().position(|t| *t == title).unwrap() > index, "{side:?}");
            } else {
                assert_eq!(tabs, ["b", "c", "a"], "{side:?}");
            }
        }
    }
}

#[test]
fn a_double_click_that_closes_the_last_tab_makes_no_note() {
    let mut app = notes(&["one", "two", "three"]);
    let close = app.rect("Close three").center();
    for _ in 0..2 {
        app.click_at(close, Modifiers::NONE);
    }
    app.settle();
    assert_eq!(app.tabs(), ["one", "two"]);
    assert!(app.rect(NEW).contains(close), "the button is there now");
    app.harness.run_steps(20);
    app.click_at(close, Modifiers::NONE);
    app.settle();
    assert_eq!(app.tabs(), ["one", "two", "New note"], "a click of its own does");
}

#[test]
fn the_keyboard_reaches_the_new_note_button() {
    for side in SIDES {
        for key in [Key::Enter, Key::Space] {
            let mut app = notes(&["one", "two"]);
            go_to_side(&mut app, side);
            app.press(Key::F6);
            app.press(Key::Tab);
            assert_eq!(app.focused().as_deref(), Some(NEW), "{side:?}");
            app.press(if side.1 { Key::ArrowLeft } else { Key::ArrowUp });
            assert_eq!(app.focused().as_deref(), Some("two"), "{side:?}");
            app.press(Key::Tab);
            app.press_with(Modifiers::SHIFT, Key::Tab);
            assert_eq!(app.focused().as_deref(), Some("two"), "{side:?}");
            app.press(Key::Tab);
            app.press(key);
            assert_eq!(app.tabs(), ["one", "two", "New note"], "{side:?}, {key:?}");
            assert_eq!(app.focused().as_deref(), Some("Text"), "{side:?}, {key:?}");
            app.type_text("three");
            assert_eq!(app.text(), "three", "{side:?}, {key:?}");
        }
    }
}

#[test]
fn tabs_that_all_fit_stay_in_place_while_one_is_dragged_to_an_end() {
    for side in SIDES {
        let mut app = notes(&["a", "b", "c"]);
        go_to_side(&mut app, side);
        let before = places(&app);
        app.harness.hover_at(before[1].center());
        app.harness.drag_at(before[1].center());
        app.harness.step();
        for end in [app.rect(NEW).center(), before[0].center()] {
            app.harness.hover_at(end);
            for _ in 0..5 {
                app.harness.step();
                assert_eq!(places(&app), before, "{side:?}");
            }
        }
    }
}
