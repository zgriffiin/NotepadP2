//! Find and replace work on a thread. What the user does before it is done, or while a question is
//! open, never changes a text they did not mean.

mod common;

use common::{file, note, says, start_with};
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use notepadp2::doc::Edit;
use notepadp2::view::Layer;

/// A search takes a moment. What was asked for one tab, or for one tab only, is not done to
/// others when the user goes on before that.
#[test]
fn keys_that_come_before_the_search_is_done_do_no_harm() {
    let mut app = start_with(vec![file("other.txt", "red one")]);
    app.ctrl(Key::N);
    app.type_text("red two");
    app.ctrl(Key::F);
    app.harness.event(egui::Event::Text("zzz".into()));
    app.harness.step();
    app.ctrl_shift(Key::F);
    says(&mut app, "No matches");
    app.ctrl(Key::H);
    app.press(Key::Tab);
    app.type_text("blue");
    app.press_with(Modifiers::SHIFT, Key::Tab);
    app.ctrl(Key::A);
    app.harness.event(egui::Event::Text("red".into()));
    app.harness.step();
    app.harness.get_by_label("Replace all").click();
    app.harness.step();
    app.ctrl(Key::Tab);
    says(&mut app, "1 match");
    assert_eq!(app.text(), "red one");
    // A replace that is ready just after that is not told at the text that comes into view.
    for frames in 0..6 {
        let mut app = note("red one");
        app.ctrl(Key::N);
        app.type_text("red two");
        app.ctrl(Key::H);
        app.type_text("red");
        says(&mut app, "1 of 1");
        app.harness.get_by_label("Replace all").click();
        app.harness.run_steps(frames);
        app.harness.key_press_modifiers(Modifiers::COMMAND, Key::Tab);
        for _ in 0..4 {
            app.harness.step();
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        assert_eq!(app.text(), "red one");
        assert!(!app.sees("Replaced 1 match"), "after {frames} frames");
    }
}

/// A replace in a long text takes a moment too.
#[test]
fn keys_that_come_before_a_replace_is_done_do_no_harm() {
    let long = "red ".repeat(300_000);
    for frames in 0..4 {
        let mut app = start_with(vec![file("other.txt", "red one")]);
        // A note, which closes without a question also when the replace is done first.
        app.ctrl(Key::N);
        app.paste(&long);
        app.ctrl(Key::Home);
        app.ctrl(Key::H);
        app.type_text("red");
        app.press(Key::Tab);
        app.type_text("blue");
        says(&mut app, "1 of 300,000");
        app.harness.get_by_label("Replace all").click();
        app.harness.run_steps(frames);
        app.ctrl(Key::W);
        says(&mut app, "1 match");
        std::thread::sleep(std::time::Duration::from_millis(300));
        app.settle();
        assert_eq!(app.text(), "red one", "closed after {frames} frames");
    }
    // Escape after the last match is replaced closes the panel, which stays closed.
    let long = "a ".repeat(500_000);
    for frames in 0..6 {
        let mut app = note(&format!("red {long}"));
        app.ctrl(Key::H);
        app.type_text("red");
        says(&mut app, "1 of 1");
        app.press(Key::Tab);
        app.harness.key_press(Key::Enter);
        app.harness.run_steps(frames);
        app.press(Key::Escape);
        app.wait("the replace", |app| app.text().starts_with(" a") || frames == 0);
        std::thread::sleep(std::time::Duration::from_millis(100));
        app.settle();
        assert!(!app.sees("Find"), "Escape after {frames} frames");
    }
}

/// A question of the app takes the keyboard for a moment, and the find field gets it back.
#[test]
fn a_question_that_opens_while_the_user_searches_does_no_harm() {
    let mut app = start_with(vec![file("export.txt", b"Caf\xE9 permit\n")]);
    app.type_text("\u{4E2D}");
    let before = app.text();
    // The field is open before the save starts, because a question that is there first ignores
    // Ctrl+F.
    app.ctrl(Key::F);
    app.type_text("per");
    app.ctrl(Key::S);
    app.wait("the question", |app| app.sees("Save as UTF-8"));
    app.press(Key::Escape);
    app.type_text("permit");
    assert_eq!(app.text(), before);
    says(&mut app, "1 of 1");
}

/// Another program changes the file. What was found or replaced in the version before is dropped.
#[test]
fn a_file_that_is_loaded_again_is_searched_again() {
    let path = file("log.txt", "red one");
    let mut app = start_with(vec![path.clone()]);
    app.ctrl(Key::F);
    app.type_text("red");
    says(&mut app, "1 of 1");
    std::fs::write(&path, "red one, and a red one").unwrap();
    app.wait("the new version", |app| app.sees("1 of 2") || app.sees("2 matches"));

    let long = "red ".repeat(100_000);
    let done = long.replace("red", "blue");
    for frames in 0..5 {
        let mut app = start_with(vec![file("long.txt", &long)]);
        app.ctrl(Key::H);
        app.type_text("red");
        says(&mut app, "1 of 100,000");
        app.press(Key::Tab);
        app.type_text("blue");
        app.harness.get_by_label("Replace all").click();
        app.harness.run_steps(frames);
        // The new version has one more at its start, and comes at this very moment.
        let doc = &mut app.app_mut().tab_mut().doc;
        doc.follow_file(vec![Edit::new(0..0, "red ")], doc.format);
        app.wait("the replace", |app| app.text().ends_with("blue blue "));
        let text = app.text();
        let whole = text == format!("blue {done}") || text == format!("red {done}");
        assert!(whole, "after {frames} frames: {}", &text[..40]);
    }
}

#[test]
fn the_question_counts_a_tab_that_opens_behind_it() {
    let mut app = note("red");
    app.ctrl_shift(Key::H);
    app.type_text("red");
    app.press(Key::Tab);
    app.type_text(&"blue ".repeat(100));
    app.click("Replace all");
    says(&mut app, "Replace 1 match in 1 tab?");
    let short = format!("{}…", "blue ".repeat(16));
    assert!(app.sees(&format!(
        "Every match of “red”, in capital or small letters, becomes “{short}”."
    )));
    app.app_mut().open(vec![file("more.txt", "red red")]);
    says(&mut app, "Replace 3 matches in 2 tabs?");
    // A shortcut closes the question, and nothing is replaced in the tab that comes into view.
    app.ctrl(Key::H);
    assert!(!app.sees("Replace 3 matches in 2 tabs?"));
    app.press(Key::Escape);
    assert_eq!(app.text(), "red red");
    app.ctrl_shift(Key::H);
    app.click("Replace all");
    says(&mut app, "Replace 3 matches in 2 tabs?");
    app.press(Key::Enter);
    says(&mut app, "Replaced 3 matches in 2 tabs");
}

#[test]
fn no_marks_stay_behind_in_a_tab() {
    let mut app = start_with(vec![file("a.txt", "red one"), file("b.txt", "red two")]);
    app.ctrl_shift(Key::F);
    app.type_text("red");
    says(&mut app, "2 matches in 2 tabs");
    for _ in 0..3 {
        app.harness.key_press(Key::Enter);
        // Each search is done before the next frame.
        for _ in 0..4 {
            app.harness.step();
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    }
    app.press(Key::Escape);
    for tab in &app.app().tabs {
        let marks = tab.view.marks(Layer::Find).len() + tab.view.marks(Layer::CurrentMatch).len();
        assert_eq!(marks, 0, "{}", tab.title());
    }
    // A tab that is closed and opened again.
    let mut app = note("red red");
    app.ctrl(Key::F);
    app.type_text("red");
    says(&mut app, "1 of 2");
    app.ctrl(Key::W);
    app.press(Key::Escape);
    app.ctrl_shift(Key::T);
    assert_eq!(app.text(), "red red");
    assert_eq!(app.app().tab().view.marks(Layer::Find).len(), 0);
}
