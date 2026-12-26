//! The tab bar, the right-click menus, the commands box, the settings window and "Go to line".

mod common;

use common::{TestApp, file, folder, start, start_in, start_with, start_with_many_tabs};
use egui::{Key, Modifiers, PointerButton, Rect, Vec2, ViewportCommand, pos2, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use std::cell::RefCell;
use std::path::{Path, PathBuf};

fn rect(app: &TestApp, label: &str) -> Rect {
    app.harness.get_by_label(label).rect()
}

/// True when the switch, choice or tab with this name is on.
fn is_on(app: &TestApp, label: &str) -> bool {
    app.harness.get_by_label(label).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

fn focused(app: &TestApp) -> Option<String> {
    let nodes = app.harness.root().children_recursive();
    nodes
        .filter(|n| n.is_focused())
        .find_map(|n| n.accesskit_node().label())
}

/// Notes with these texts, the last in view.
fn notes(texts: &[&str]) -> TestApp {
    let mut app = start();
    for (index, text) in texts.iter().enumerate() {
        if index > 0 {
            app.ctrl(Key::N);
        }
        app.type_text(text);
    }
    app
}

/// The commands on screen: the entries of the menu or of the commands box that is open.
fn menu(app: &TestApp) -> Vec<String> {
    let known: Vec<&str> = notepadp2::commands::all().map(|c| c.name).collect();
    let buttons = app.harness.query_all_by_role(egui::accesskit::Role::Button);
    let names = buttons.filter_map(|n| n.accesskit_node().label());
    names.filter(|l| known.contains(&l.as_str())).collect()
}

#[test]
fn pinned_tabs_come_first_and_do_not_close_by_accident() {
    let mut app = notes(&["one", "two", "three"]);
    app.right_click("two");
    assert_eq!(app.shown(), "two", "a right-click shows the tab");
    app.click("Pin tab");
    assert_eq!(app.tabs(), ["two", "one", "three"]);
    assert!(app.sees("two (pinned)") && !app.sees("Close two"));

    app.ctrl(Key::W);
    assert!(app.labels().iter().any(|l| l.starts_with("This tab is pinned.")));
    app.harness
        .get_by_label("two (pinned)")
        .click_button(PointerButton::Middle);
    app.settle();
    assert_eq!(app.tabs(), ["two", "one", "three"]);
    app.harness.get_by_label("one").click_button(PointerButton::Middle);
    app.settle();
    assert_eq!(app.tabs(), ["two", "three"]);
}

#[test]
fn tabs_are_pinned_and_unpinned_and_come_back_pinned() {
    let mut app = notes(&["two", "three"]);
    app.click("two");
    app.command("Pin tab");
    app.click("three");
    app.command("Pin tab");
    assert_eq!(app.tabs(), ["two", "three"], "a new pinned tab comes after the others");
    app.click("two (pinned)");
    app.command("Unpin tab");
    assert_eq!(app.tabs(), ["three", "two"]);
    app.right_click("three (pinned)");
    app.click("Close pinned tab");
    assert_eq!(app.tabs(), ["two"]);
    app.ctrl_shift(Key::T);
    assert_eq!(app.tabs(), ["three", "two"], "it comes back as a pinned tab");
}

#[test]
fn tabs_are_dragged_to_another_place_in_their_group() {
    for side in ["Move tabs to the right", "Move tabs to the top"] {
        let mut app = notes(&["a", "b", "c", "d"]);
        app.click("a");
        app.command("Pin tab");
        if side.ends_with("top") {
            app.command(side);
        }
        let center = |app: &TestApp, label: &str| rect(app, label).center();
        let after = vec2(6.0, 6.0);
        app.drag(center(&app, "b"), center(&app, "d") + after);
        assert_eq!(app.tabs(), ["a", "c", "d", "b"], "{side}");
        assert_eq!(app.shown(), "b", "{side}: the dragged tab is in view");
        app.drag(center(&app, "b"), center(&app, "a (pinned)") - after);
        assert_eq!(app.tabs(), ["a", "b", "c", "d"], "{side}: pinned tabs stay first");

        // Escape stops a drag.
        let (from, to) = (center(&app, "b"), center(&app, "d") + after);
        app.harness.hover_at(from);
        app.harness.drag_at(from);
        app.harness.step();
        app.harness.hover_at(to);
        app.settle();
        app.press(Key::Escape);
        app.harness.drop_at(to);
        app.settle();
        assert_eq!(app.tabs(), ["a", "b", "c", "d"], "{side}: Escape");

        app.click("c");
        app.press_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::PageUp);
        assert_eq!(app.tabs(), ["a", "c", "b", "d"], "{side}: with the keyboard");
        app.press_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::PageUp);
        assert_eq!(app.tabs(), ["a", "c", "b", "d"], "{side}: not into the pinned tabs");
    }
}

#[test]
fn with_many_tabs_the_one_in_view_is_always_shown() {
    let mut app = start_with_many_tabs(None);
    assert_eq!(app.tabs().len(), 35);
    for side in ["right", "top"] {
        if side == "top" {
            app.command("Move tabs to the top");
        }
        for index in [34, 0, 20] {
            app.app_mut().active = index;
            app.app_mut().tab_mut().pinned = index == 0;
            // The list scrolls there within a moment.
            app.harness.run_steps(20);
            let title = app.tabs()[index].clone();
            let tab = app
                .harness
                .get_all_by_role(egui::accesskit::Role::Tab)
                .find(|n| n.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True));
            let tab = tab.expect("the tab in view").rect();
            let window = Rect::from_min_size(pos2(0.0, 0.0), common::SIZE);
            assert!(window.contains_rect(tab), "{side}: {title} is at {tab:?}");
        }
    }
}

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
        menu(&app),
        ["Pin tab", "Close tab", "Close other tabs"],
        "a note has no path"
    );
    app.press(Key::Escape);
    assert!(menu(&app).is_empty());

    app.right_click("fees.sql");
    app.click("Show in Explorer");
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
}

#[test]
fn the_menu_of_the_text_edits_it() {
    let mut app = start();
    app.type_text("one two");
    let word = |app: &TestApp| rect(app, "Text").min + vec2(100.0, 16.0);
    let at = word(&app);
    app.right_click_at(at);
    assert_eq!(menu(&app), ["Paste", "Select all"], "nothing is selected");
    app.click("Select all");
    app.right_click_at(rect(&app, "Text").min + vec2(60.0, 16.0));
    let entries = menu(&app);
    assert_eq!(entries[..4], ["Cut", "Copy", "Paste", "Select all"]);
    assert!(entries.len() <= 8, "the menu stays short: {entries:?}");
    app.click("Cut");
    assert_eq!(app.text(), "");
    app.ctrl(Key::Z);
    assert_eq!(app.text(), "one two");

    // With the menu open, a right-click elsewhere moves the menu and the caret there.
    let start = rect(&app, "Text").min + vec2(40.0, 16.0);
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
    assert_eq!(focused(&app).as_deref(), Some("Cut"));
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
        let names = menu(app);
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
    assert!(app.sees("Line number") && !app.sees("Find a command"));
    app.ctrl(Key::N);
    assert!(!app.sees("Line number"));
    assert_eq!(app.tabs().len(), 2);
}

#[test]
fn settings_apply_at_once() {
    let mut app = start();
    app.ctrl(Key::Comma);
    assert_eq!(focused(&app).as_deref(), Some("Tabs: Right"));
    assert!(is_on(&app, "Tabs: Right") && is_on(&app, "Wrap long lines") && is_on(&app, "Show line numbers"));
    app.click("Tabs: Top");
    assert!(rect(&app, "New note (Ctrl+N)").top() < 20.0 && rect(&app, "Text").left() < 1.0);
    app.click("Theme: Dark");
    assert!(app.harness.ctx.global_style().visuals.dark_mode);
    app.click("Theme: Light");
    assert!(!app.harness.ctx.global_style().visuals.dark_mode);
    app.press(Key::Escape);
    app.type_text("!");
    assert!(app.text().ends_with('!'), "the text has the keyboard again");
}

#[test]
fn settings_stay_after_a_restart() {
    let data = folder();
    let mut app = start_in(Some(data.clone()), Vec::new());
    let before = app.app().settings.text_size();
    app.ctrl(Key::Comma);
    app.click("Tabs: Top");
    app.click("Theme: Light");
    app.click("Larger text");
    app.ctrl(Key::Plus);
    assert!(
        app.sees(&format!("Text size: {}", before + 2.0)),
        "the window stays open"
    );
    app.click("Wrap long lines");
    app.click("Show line numbers");
    drop(app);

    let mut app = start_in(Some(data), Vec::new());
    app.ctrl(Key::Comma);
    assert!(is_on(&app, "Tabs: Top") && is_on(&app, "Theme: Light"));
    assert!(!is_on(&app, "Wrap long lines") && !is_on(&app, "Show line numbers"));
    assert!(app.sees(&format!("Text size: {}", before + 2.0)));
    app.click("Close settings");
    assert!(!app.sees("Theme: Light"));
}

#[test]
fn go_to_line_goes_there_and_tells_the_place() {
    let lines: String = (1..=1500).map(|i| format!("line {i}\n")).collect();
    let mut app = start_with(vec![file("a.txt", lines)]);
    app.press(Key::ArrowDown);
    app.press_with(Modifiers::SHIFT, Key::End);
    app.ctrl(Key::G);
    assert!(app.sees("Line 2 of 1,501, column 7, 6 characters selected"));
    app.type_text("x");
    app.press(Key::Enter);
    assert!(app.sees("Enter a number from 1 to 1,501."));
    app.press(Key::Backspace);
    app.type_text("1200");
    app.press(Key::Enter);
    assert!(!app.sees("Line number"));
    assert!(app.shown().contains("line 1200\n"));
    app.type_text("here ");
    assert!(app.text().contains("\nhere line 1200\n"));
    // Past the end is the last line.
    app.ctrl(Key::G);
    app.type_text("99999");
    app.press(Key::Enter);
    app.type_text("end");
    assert!(app.text().ends_with("line 1500\nend"));
    app.harness.hover_at(rect(&app, "a.txt (unsaved changes)").center());
    app.wait("the tooltip", |app| app.sees("Line 1,501 of 1,501, column 4"));
}

#[test]
fn the_width_of_the_bar_is_changed_and_remembered() {
    let data = folder();
    let mut app = start_in(Some(data.clone()), Vec::new());
    let width = |app: &TestApp| common::SIZE.x - rect(app, "Width of the tab bar").left();
    let edge = rect(&app, "Width of the tab bar").center();
    app.drag(edge, edge - vec2(100.0, 0.0));
    let wide = width(&app);
    assert!((325.0..=335.0).contains(&wide), "{wide}");
    drop(app);
    let mut app = start_in(Some(data.clone()), Vec::new());
    assert_eq!(width(&app), wide);
    // A narrow window keeps room for the text, and does not change the width that was chosen.
    app.harness.set_size(Vec2::new(480.0, 400.0));
    app.settle();
    assert_eq!(rect(&app, "Width of the tab bar").left(), 240.0);
    app.harness.set_size(common::SIZE);
    app.settle();
    assert_eq!(width(&app), wide);
    app.harness.get_by_label("Width of the tab bar").focus();
    app.settle();
    app.press(Key::ArrowRight);
    assert_eq!(width(&app), wide - 16.0);
}

#[test]
fn the_arrow_keys_go_through_the_tabs() {
    let mut app = notes(&["one", "two", "three"]);
    app.press(Key::F6);
    assert_eq!(focused(&app).as_deref(), Some("three"));
    app.press(Key::ArrowUp);
    assert_eq!(focused(&app).as_deref(), Some("two"));
    assert_eq!(app.shown(), "two");
    app.press(Key::Home);
    assert_eq!(focused(&app).as_deref(), Some("one"));
}

#[test]
fn escape_goes_from_the_bar_back_to_the_text() {
    let mut app = notes(&["one"]);
    app.press(Key::F6);
    app.press_with(Modifiers::SHIFT, Key::Tab);
    assert_eq!(focused(&app).as_deref(), Some("All commands (Ctrl+Shift+P)"));
    app.press(Key::Tab);
    app.press_with(Modifiers::SHIFT, Key::F10);
    assert_eq!(focused(&app).as_deref(), Some("Pin tab"));
    app.press(Key::Enter);
    assert!(app.sees("one (pinned)"));
    for back in [Key::Escape, Key::F6, Key::Enter] {
        app.press(Key::F6);
        assert_eq!(focused(&app).as_deref(), Some("one (pinned)"));
        app.press(back);
        assert_eq!(focused(&app).as_deref(), Some("Text"), "{back:?}");
    }
}

#[test]
fn the_place_of_the_window_is_kept() {
    let data = folder();
    let show = |app: &mut TestApp, at: Rect, maximized: bool| {
        let window = app
            .harness
            .input_mut()
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default();
        window.outer_rect = Some(at);
        window.maximized = Some(maximized);
        app.harness.run_steps(30);
    };
    let place = Rect::from_min_size(pos2(40.0, 50.0), vec2(900.0, 600.0));
    let mut app = start_in(Some(data.clone()), Vec::new());
    show(&mut app, place, false);
    let whole = Rect::from_min_size(pos2(-8.0, -8.0), vec2(1936.0, 1056.0));
    show(&mut app, whole, true);
    drop(app);
    let app = start_in(Some(data), Vec::new());
    let kept = app.app().settings.window.unwrap();
    assert_eq!((kept.x, kept.y, kept.width, kept.height), (40, 50, 900, 600));
    assert!(kept.maximized, "and it goes back to the place it had before");
}
