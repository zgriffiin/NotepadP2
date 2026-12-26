//! Find and replace, in one tab and in all of them.

mod common;

use common::{TestApp, file, start, start_with};
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use notepadp2::view::Layer;

/// Waits until the panel says `status`.
fn says(app: &mut TestApp, status: &str) {
    app.wait(status, |app| app.sees(status));
}

/// The app with a note that holds `text`, with the caret at its start.
fn note(text: &str) -> TestApp {
    let mut app = start();
    app.paste(text);
    app.ctrl(Key::Home);
    app
}

/// The names of the lines in the list over all tabs.
fn listed(app: &TestApp) -> Vec<String> {
    let labels = app.labels().into_iter();
    labels.filter(|label| label.contains(", line ")).collect()
}

#[test]
fn enter_and_f3_go_through_the_matches_and_escape_gives_the_text_the_keyboard() {
    let mut app = note("The permit is late.\nA Permit, two PERMITS.\nDone");
    app.ctrl(Key::F);
    app.type_text("permit");
    says(&mut app, "1 of 3");
    let shift = Modifiers::SHIFT;
    let steps = [
        (Modifiers::NONE, Key::Enter, "2 of 3"),
        (Modifiers::NONE, Key::F3, "3 of 3"),
        (Modifiers::NONE, Key::Enter, "1 of 3"),
        (shift, Key::Enter, "3 of 3"),
        (shift, Key::F3, "2 of 3"),
    ];
    for (modifiers, key, status) in steps {
        app.press_with(modifiers, key);
        says(&mut app, status);
    }
    let marked = |app: &TestApp| app.app().tab().view.marked(Layer::Find);
    assert_eq!(marked(&app), 3);
    app.press(Key::Escape);
    assert!(!app.sees("2 of 3"));
    assert_eq!(marked(&app), 0);
    assert_eq!(app.copy().as_deref(), Some("Permit"));
    // F3 goes on without the panel, and what is typed goes into the text.
    app.press(Key::F3);
    app.wait("the next match", |app| app.app().tab().doc.selection().anchor > 30);
    assert!(!app.sees("Find"));
    app.type_text("licence");
    assert_eq!(app.text(), "The permit is late.\nA Permit, two licenceS.\nDone");
}

#[test]
fn the_selected_word_is_filled_in_and_the_count_follows_the_text() {
    let mut app = note("beta alpha beta");
    app.press_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::ArrowRight);
    app.press_with(Modifiers::SHIFT, Key::ArrowLeft);
    app.ctrl(Key::F);
    says(&mut app, "1 of 2");
    assert_eq!(app.harness.get_by_label("Find").value().as_deref(), Some("beta"));
    // The filled-in text is selected, so typing puts something else in its place.
    app.type_text("alp");
    says(&mut app, "1 of 1");
    app.type_text("x");
    says(&mut app, "No matches");
    app.press(Key::Backspace);
    says(&mut app, "1 of 1");
    // Text typed at the caret counts at once.
    let text = app.harness.get_by_label("Text").rect().min;
    app.click_at(text + egui::vec2(500.0, 16.0), Modifiers::NONE);
    app.type_text(" alp alp");
    says(&mut app, "3 matches");
    app.ctrl(Key::Z);
    says(&mut app, "1 match");
}

/// Every case is replaced, which shows exactly what was found.
#[test]
fn what_matches() {
    const CASE: &str = "Match case";
    const WORDS: &str = "Whole words";
    const REGEX: &str = "Regular expression";
    type Case = (
        &'static [&'static str],
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    );
    let cases: &[Case] = &[
        // Options, the text, what to find, what to put there, and the result.
        (&[], "Permit permit PERMITS", "permit", "x", "x x xS"),
        (&[CASE], "Permit permit PERMITS", "permit", "x", "Permit x PERMITS"),
        (&[], "É é e", "é", "x", "x x e"),
        (&[], "a.b axb $1", "a.b", "$1", "$1 axb $1"),
        (&[], r"C:\new", r"\n", "/n", "C:/new"),
        (&[], "aaaaa", "aa", "b", "bba"),
        (&[], "👷 中文 中文", "中文", "👷", "👷 👷 👷"),
        (
            &[WORDS],
            "cat café caf cat_ cats cat",
            "cat",
            "x",
            "x café caf cat_ cats x",
        ),
        (&[WORDS], "caf café écaf", "caf", "x", "x café écaf"),
        (&[WORDS], "été étés l'été", "été", "x", "x étés l'x"),
        (&[WORDS], "a-draft -draft -drafts", "-draft", "x", "ax x -drafts"),
        (&[WORDS, CASE], "Cat cat cats", "cat", "x", "Cat x cats"),
        (&[REGEX], "12 and 345", r"(\d)(\d+)", "$2$1", "21 and 453"),
        (&[REGEX], "a b", r"(\w)", "$1$1$10$2", "aaa0$2 bbb0$2"),
        (&[REGEX], "one\ntwo\n\nthree", "^", "> ", "> one\n> two\n> \n> three"),
        (&[REGEX], "one\ntwo\n\nthree", "$", ";", "one;\ntwo;\n;\nthree;"),
        (&[REGEX], "axb", "x*", "-", "-a-b-"),
        (&[REGEX], "a\n\n\nb", r"\n+", "\\n", "a\nb"),
        (&[REGEX], "a.*b\na b", "a.*b", "x", "x\nx"),
        (&[REGEX], "a,b", ",", r"\t\\", "a\t\\b"),
        (&[REGEX, WORDS], "cat cats concat", "cat|dog", "x", "x cats concat"),
        (&[REGEX, CASE], "Ab ab", "[a-z]+", "x", "Ax x"),
    ];
    for &(options, text, find, with, expected) in cases {
        let mut app = note(text);
        app.ctrl(Key::H);
        app.type_text(find);
        for option in options {
            app.click(option);
        }
        // The keyboard is in the find field again after the clicks. Tab goes to the other one.
        app.press(Key::Tab);
        app.type_text(with);
        app.click("Replace all");
        app.wait(&format!("{find} in {text}"), |app| {
            app.labels().iter().any(|label| label.starts_with("Replaced "))
        });
        assert_eq!(app.text(), expected, "{find} in {text} with {options:?}");
        app.ctrl(Key::Z);
        assert_eq!(app.text(), text, "undo takes back all of it");
    }
}

#[test]
fn a_file_with_both_kinds_of_line_ends_keeps_them() {
    let mut app = start_with(vec![file("mixed.txt", "one\r\ntwo\nthree\r\n")]);
    app.ctrl(Key::H);
    app.type_text("e$");
    app.click("Regular expression");
    says(&mut app, "1 of 2");
    app.press(Key::Tab);
    app.type_text("E");
    app.click("Replace all");
    says(&mut app, "Replaced 2 matches");
    assert_eq!(app.text(), "onE\r\ntwo\nthreE\r\n");
}

#[test]
fn replace_changes_one_match_and_goes_to_the_next() {
    let mut app = note("red car, red bus, red bike");
    app.ctrl(Key::H);
    app.type_text("red");
    says(&mut app, "1 of 3");
    app.press(Key::Enter);
    says(&mut app, "2 of 3");
    app.press(Key::Tab);
    app.type_text("reddish");
    app.press(Key::Enter);
    says(&mut app, "3 of 3");
    assert_eq!(app.text(), "red car, reddish bus, red bike");
    app.click("Replace");
    says(&mut app, "1 of 3");
    assert_eq!(app.text(), "red car, reddish bus, reddish bike");
    app.ctrl(Key::Z);
    assert_eq!(app.text(), "red car, reddish bus, red bike");
}

#[test]
fn a_wrong_pattern_says_what_is_wrong_and_changes_nothing() {
    let mut app = note("a (b)");
    app.ctrl(Key::H);
    app.type_text("(b");
    says(&mut app, "1 of 1");
    app.click("Regular expression");
    says(&mut app, "Regular expression error: a “(” has no “)”");
    app.click("Replace all");
    app.press(Key::Tab);
    app.press(Key::Enter);
    app.press_with(Modifiers::SHIFT, Key::Tab);
    assert_eq!(app.text(), "a (b)");
    app.type_text(")");
    says(&mut app, "1 of 1");
    // The part that may repeat is far too large, which is told as well.
    app.ctrl(Key::A);
    app.type_text(r"(\w{900}){900}");
    says(&mut app, "Regular expression error: it is too large");
}

/// Two files and a note with the word "permit" in two of them.
fn three_tabs() -> TestApp {
    let mut app = start_with(vec![
        file("notes.md", "# Permit list\n\nNo others"),
        file("empty.log", "nothing here"),
    ]);
    app.ctrl(Key::N);
    app.paste(&format!("Call\n\tthe permit office about {}permit", "a ".repeat(60)));
    app
}

#[test]
fn all_tabs_are_listed_with_their_lines_and_the_next_match_is_one_key_away() {
    let mut app = three_tabs();
    app.ctrl_shift(Key::F);
    app.type_text("permit");
    says(&mut app, "3 matches in 2 tabs");
    let lines = listed(&app);
    assert_eq!(lines[0], "notes.md, line 1: # Permit list");
    assert!(lines[1].starts_with("Call, line 2: the permit office"), "{lines:?}");
    assert!(lines[2].starts_with("Call, line 2: …") && lines[2].ends_with("a permit"));
    assert!(app.sees("notes.md: 1 match") && app.sees("Call: 2 matches"));
    app.click("notes.md, line 1: # Permit list");
    says(&mut app, "1 of 3 in 2 tabs");
    assert!(app.shown().contains("Permit list"));
    assert_eq!(app.copy().as_deref(), Some("Permit"));
    app.press(Key::F3);
    app.press(Key::F3);
    says(&mut app, "3 of 3 in 2 tabs");
    app.type_text("licence");
    assert!(app.text().ends_with("a licence"));
    says(&mut app, "2 matches in 2 tabs");
    // From the field, Enter does the same as F3.
    app.ctrl_shift(Key::F);
    app.press(Key::Enter);
    app.wait("the first match", |app| app.shown().contains("Permit list"));
    app.press(Key::Escape);
    assert!(listed(&app).is_empty());
}

/// More matches in a tab than the list shows: the keys still go through all of them.
#[test]
fn the_next_match_in_all_tabs_leaves_none_out() {
    let many = file("many.txt", "red\n".repeat(1_500));
    let mut app = start_with(vec![many]);
    app.ctrl(Key::N);
    app.type_text("one red");
    app.ctrl_shift(Key::F);
    app.type_text("red");
    says(&mut app, "1,501 matches in 2 tabs");
    assert!(app.sees("many.txt: the first 1,000 of 1,500 matches"));
    let shift = Modifiers::SHIFT;
    for (modifiers, status) in [
        (Modifiers::NONE, "1 of 1,501 in 2 tabs"),
        (shift, "1,501 of 1,501 in 2 tabs"),
        (shift, "1,500 of 1,501 in 2 tabs"),
        (shift, "1,499 of 1,501 in 2 tabs"),
        (Modifiers::NONE, "1,500 of 1,501 in 2 tabs"),
        (Modifiers::NONE, "1,501 of 1,501 in 2 tabs"),
    ] {
        app.press_with(modifiers, Key::Enter);
        says(&mut app, status);
    }
}

/// What is typed or clicked in the panel never changes the text behind it.
#[test]
fn the_keyboard_stays_in_the_panel() {
    let mut app = note("hello red");
    app.type_text("My ");
    app.ctrl_shift(Key::H);
    app.type_text("zzz");
    says(&mut app, "No matches");
    app.click("Replace all");
    app.type_text("y");
    // Undo is for the field, as long as the user types there and nothing was replaced.
    app.click("Replace all");
    app.ctrl(Key::Z);
    assert_eq!(app.text(), "My hello red");
    app.ctrl(Key::A);
    app.type_text("red");
    says(&mut app, "1 match in 1 tab");
    app.press(Key::Enter);
    says(&mut app, "1 of 1 in 1 tab");
    app.click("My hello red: 1 match");
    app.type_text("Q");
    assert_eq!(app.text(), "My hello red");
    app.paste(&"x".repeat(6_000));
    assert!(app.sees("Couldn't paste. This field takes up to 5,000 characters."));
    // F3 without the panel says it when there is nothing to go to.
    app.press(Key::Escape);
    assert!(!app.sees("Find"));
    app.press(Key::F3);
    says(&mut app, "No matches");
    app.press(Key::Escape);
    app.ctrl(Key::Z);
    assert_eq!(app.text(), "hello red");
    // A new note takes the keyboard, also while the panel is open.
    app.ctrl(Key::F);
    app.ctrl(Key::N);
    app.type_text("next");
    assert_eq!(app.text(), "next");
    // A file that finishes opening does not.
    app.ctrl(Key::F);
    app.type_text("per");
    app.app_mut().open(vec![file("new.txt", "a permit")]);
    app.wait("the file", |app| app.tabs().contains(&"new.txt".into()));
    app.type_text("mit");
    assert_eq!(app.text(), "a permit");
    says(&mut app, "1 of 1");
}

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
        std::thread::sleep(std::time::Duration::from_millis(50));
        app.settle();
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
        app.app_mut().open(vec![file("long.txt", &long)]);
        app.wait("the long file", |app| app.tabs().len() == 2);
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
        let marks = tab.view.marked(Layer::Find) + tab.view.marked(Layer::CurrentMatch);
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
    assert_eq!(app.app().tab().view.marked(Layer::Find), 0);
}

#[test]
fn the_panel_fits_in_the_smallest_window() {
    for place in ["Show tabs on the right", "Show tabs at the top"] {
        let mut app = note("one red");
        if !place.contains("right") {
            app.command(place);
        }
        app.harness.set_size(egui::vec2(480.0, 320.0));
        app.settle();
        app.ctrl_shift(Key::H);
        app.type_text("red");
        app.press(Key::Enter);
        app.wait("the match", |app| app.labels().iter().any(|l| l.contains(", line 1")));
        let text = app.harness.get_by_label("Text").rect();
        let find = app.harness.get_by_label("Find").rect();
        let row = listed(&app).remove(0);
        let row = app.harness.get_by_label(&row).rect();
        assert!(text.height() > 40.0, "{place}: some text shows");
        assert!(find.top() > text.bottom(), "{place}: the text does not cover the field");
        assert!(
            row.top() > find.bottom() && row.bottom() <= 320.0,
            "{place}: a line of the list shows"
        );
    }
}

#[test]
fn replace_in_all_tabs_asks_first_and_each_tab_has_its_undo() {
    let mut app = three_tabs();
    let before = app.text();
    app.ctrl_shift(Key::H);
    app.type_text("permit");
    app.press(Key::Tab);
    app.type_text("licence");
    app.click("Replace all");
    says(&mut app, "Replace 3 matches in 2 tabs?");
    app.press(Key::Escape);
    assert!(!app.sees("Replace 3 matches in 2 tabs?"));
    // The keyboard is in the find field again, with its text selected. Undo is for that field,
    // because nothing was replaced.
    app.type_text("Permit");
    app.ctrl(Key::Z);
    assert_eq!(app.text(), before);
    app.ctrl(Key::A);
    app.type_text("permit");
    app.click("Replace all");
    says(&mut app, "Replace 3 matches in 2 tabs?");
    app.press(Key::Enter);
    says(&mut app, "Replaced 3 matches in 2 tabs");
    assert!(app.text().contains("the licence office"));
    app.ctrl(Key::Z);
    assert_eq!(app.text(), before);
    app.click("notes.md (unsaved changes)");
    assert_eq!(app.text(), "# licence list\n\nNo others");
    app.ctrl(Key::Z);
    assert_eq!(app.text(), "# Permit list\n\nNo others");
}
