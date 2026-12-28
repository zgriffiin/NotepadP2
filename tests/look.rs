//! The tab bar, the settings window and "Go to line".

mod common;

use common::{TestApp, file, folder, notes, start, start_in, start_with, start_with_many_tabs};
use egui::{Key, Modifiers, PointerButton, Rect, Vec2, pos2, vec2};
use egui_kittest::kittest::{NodeT, Queryable};

/// True when the switch, choice or tab with this name is on.
fn is_on(app: &TestApp, label: &str) -> bool {
    app.harness.get_by_label(label).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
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
    assert!(app.labels().iter().any(|l| l.starts_with("“two” is pinned.")));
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
    for side in ["Show tabs on the right", "Show tabs at the top"] {
        let mut app = notes(&["a", "b", "c", "d"]);
        app.click("a");
        app.command("Pin tab");
        if side.ends_with("top") {
            app.command(side);
        }
        let center = |app: &TestApp, label: &str| app.rect(label).center();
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
        app.type_text("!");
        assert_eq!(
            app.text(),
            "c!",
            "{side}: at the end of its group, it does not select text"
        );
    }
}

#[test]
fn with_many_tabs_the_one_in_view_is_always_shown() {
    let mut app = start_with_many_tabs(None);
    assert_eq!(app.tabs().len(), 35);
    for side in ["right", "top"] {
        if side == "top" {
            app.command("Show tabs at the top");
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
fn settings_apply_at_once() {
    let mut app = start();
    app.ctrl(Key::Comma);
    assert_eq!(app.focused().as_deref(), Some("Tabs: Right"));
    assert!(is_on(&app, "Tabs: Right") && is_on(&app, "Wrap long lines") && is_on(&app, "Show line numbers"));
    app.click("Tabs: Top");
    assert!(app.rect("New note (Ctrl+N)").top() < 20.0 && app.rect("Text").left() < 1.0);
    app.click("Theme: Dark");
    assert!(app.harness.ctx.global_style().visuals.dark_mode);
    app.click("Theme: Light");
    assert!(!app.harness.ctx.global_style().visuals.dark_mode);
    // The smallest window shows all of it.
    app.harness.set_size(vec2(480.0, 320.0));
    app.settle();
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(480.0, 320.0)).shrink(10.0);
    for label in [
        "Close settings",
        "Tabs: Right",
        "Theme: Same as Windows",
        "Larger text",
        "Wrap long lines",
        "Show line numbers",
        "Print footer: File name and page",
        "Print footer: Page only",
        "Print footer: None",
        "Check for updates when NotepadP2 starts",
    ] {
        assert!(window.contains_rect(app.rect(label)), "{label}");
    }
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
    app.app_mut().settings.set_text_size(56.0);
    app.ctrl(Key::Plus);
    assert!(app.sees("Text size: 56"), "also at the largest size");
    app.app_mut().settings.set_text_size(before + 2.0);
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
    app.type_text("1,200");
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
    app.harness.hover_at(app.rect("a.txt (unsaved changes)").center());
    app.wait("the tooltip", |app| app.sees("Line 1,501 of 1,501, column 4"));
}

#[test]
fn the_width_of_the_bar_is_changed_and_remembered() {
    let data = folder();
    let mut app = start_in(Some(data.clone()), Vec::new());
    let width = |app: &TestApp| common::SIZE.x - app.rect("Width of the tab bar").left();
    let edge = app.rect("Width of the tab bar").center();
    app.drag(edge, edge - vec2(100.0, 0.0));
    let wide = width(&app);
    assert!((325.0..=335.0).contains(&wide), "{wide}");
    drop(app);
    let mut app = start_in(Some(data.clone()), Vec::new());
    assert_eq!(width(&app), wide);
    let edge = app.rect("Width of the tab bar").center();
    app.click_at(edge, Modifiers::NONE);
    assert_eq!(width(&app), wide, "a click does not change it");
    // A narrow window keeps room for the text, and does not change the width that was chosen.
    app.harness.set_size(Vec2::new(480.0, 400.0));
    app.settle();
    assert_eq!(app.rect("Width of the tab bar").left(), 240.0);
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
    assert_eq!(app.focused().as_deref(), Some("three"));
    app.press(Key::ArrowUp);
    assert_eq!(app.focused().as_deref(), Some("two"));
    assert_eq!(app.shown(), "two");
    app.press(Key::Home);
    assert_eq!(app.focused().as_deref(), Some("one"));
}

#[test]
fn the_tab_bar_gets_the_keyboard_from_everywhere() {
    let mut app = start_with_many_tabs(None);
    let tab = Some("Release notes 2026.1.md".to_owned());
    app.command("Go to the tab bar");
    assert_eq!(app.focused(), tab, "from the commands box");
    app.press(Key::Escape);
    app.ctrl(Key::Comma);
    app.press(Key::F6);
    assert_eq!(app.focused(), tab, "from the settings");
    app.press(Key::Escape);

    // It comes in view when the list was scrolled away from it.
    app.harness.hover_at(app.rect("Release notes 2026.1.md").center());
    app.harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -900.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    app.harness.run_steps(20);
    let list = app.rect("Save (Ctrl+S)").bottom();
    let top = |app: &TestApp| app.rect("Release notes 2026.1.md").top();
    assert!(top(&app) < list);
    app.press(Key::F6);
    app.harness.run_steps(20);
    assert!(top(&app) > list);
}

#[test]
fn escape_dismisses_a_problem() {
    let mut app = notes(&["one"]);
    app.app_mut().tell("Couldn't save the file.", true);
    app.ctrl(Key::Comma);
    app.press(Key::Escape);
    assert!(app.sees("Dismiss") && !app.sees("Close settings"));
    app.press(Key::Escape);
    assert!(!app.sees("Dismiss"));
}

#[test]
fn escape_goes_from_the_bar_back_to_the_text() {
    let mut app = notes(&["one"]);
    app.press(Key::F6);
    app.press_with(Modifiers::SHIFT, Key::Tab);
    assert_eq!(app.focused().as_deref(), Some("All commands (Ctrl+Shift+P)"));
    app.press(Key::Tab);
    app.press_with(Modifiers::SHIFT, Key::F10);
    assert_eq!(app.focused().as_deref(), Some("Pin tab"));
    app.press(Key::Escape);
    assert_eq!(app.focused().as_deref(), Some("one"), "from the menu to its tab");
    app.press_with(Modifiers::SHIFT, Key::F10);
    app.press(Key::Enter);
    assert!(app.sees("one (pinned)"));
    for back in [Key::Escape, Key::F6, Key::Enter] {
        app.press(Key::F6);
        assert_eq!(app.focused().as_deref(), Some("one (pinned)"));
        app.press(back);
        assert_eq!(app.focused().as_deref(), Some("Text"), "{back:?}");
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
    let whole = Rect::from_min_size(pos2(-8.0, -8.0), vec2(1936.0, 1056.0));
    let beside = whole.translate(vec2(1920.0, 0.0));
    // Maximized, it keeps the place it goes back to, on the screen where it is.
    for (whole, x, y) in [(whole, 40, 50), (beside, 2430, 50)] {
        let mut app = start_in(Some(data.clone()), Vec::new());
        show(&mut app, place, false);
        show(&mut app, whole, true);
        drop(app);
        let app = start_in(Some(data.clone()), Vec::new());
        let kept = app.app().settings.window.unwrap();
        assert_eq!((kept.x, kept.y, kept.width, kept.height), (x, y, 900, 600));
        assert!(kept.maximized);
    }
}
