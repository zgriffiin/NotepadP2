//! Typing, moving, selecting, undo, and the clipboard, as a user does them.

mod common;

use common::{file, start, start_with};
use egui::{Key, Modifiers, vec2};
use egui_kittest::kittest::Queryable;

#[test]
fn typed_text_shows_and_undo_takes_it_back_in_steps() {
    let mut app = start();
    for text in ["Call", " ", "the ", "council"] {
        app.type_text(text);
    }
    app.press(Key::Enter);
    app.type_text("Tuesday");
    assert_eq!(app.text(), "Call the council\nTuesday");
    assert_eq!(app.shown(), "Call the council\nTuesday");
    app.ctrl(Key::Z);
    assert_eq!(app.text(), "Call the council\n");
    while app.app().tab().doc.can_undo() {
        app.ctrl(Key::Z);
    }
    assert_eq!(app.text(), "");
    for _ in 0..9 {
        app.ctrl(Key::Y);
    }
    assert_eq!(app.text(), "Call the council\nTuesday");
}

#[test]
fn a_new_line_keeps_the_indentation_and_tab_indents_the_selected_lines() {
    let mut app = start();
    app.type_text("    one");
    app.press(Key::Enter);
    app.type_text("two");
    assert_eq!(app.text(), "    one\n    two");
    app.ctrl(Key::A);
    app.press(Key::Tab);
    assert_eq!(app.text(), "\t    one\n\t    two");
    app.press_with(Modifiers::SHIFT, Key::Tab);
    app.press_with(Modifiers::SHIFT, Key::Tab);
    assert_eq!(app.text(), "one\ntwo");
}

#[test]
fn keys_move_by_character_word_row_and_text() {
    let mut app = start();
    app.paste("first line\nsecond 👩‍🔧 line\n\nlast");
    let ctrl = Modifiers::COMMAND;
    // Each key, and what is typed there, on a fresh undo.
    let cases: [(&[(Modifiers, Key)], &str); 7] = [
        (&[(ctrl, Key::Home)], "|first line\nsecond 👩‍🔧 line\n\nlast"),
        (
            &[(ctrl, Key::Home), (ctrl, Key::ArrowRight)],
            "first |line\nsecond 👩‍🔧 line\n\nlast",
        ),
        (
            &[(ctrl, Key::Home), (Modifiers::NONE, Key::End)],
            "first line|\nsecond 👩‍🔧 line\n\nlast",
        ),
        (&[(Modifiers::NONE, Key::Home)], "first line\nsecond 👩‍🔧 line\n\n|last"),
        (
            &[(Modifiers::NONE, Key::ArrowUp)],
            "first line\nsecond 👩‍🔧 line\n|\nlast",
        ),
        (
            &[(ctrl, Key::ArrowLeft), (ctrl, Key::ArrowLeft)],
            "first line\nsecond 👩‍🔧 line\n|\nlast",
        ),
        // An emoji made of several code points counts as one character.
        (
            &[
                (Modifiers::NONE, Key::ArrowUp),
                (Modifiers::NONE, Key::ArrowUp),
                (ctrl, Key::ArrowRight),
                (Modifiers::NONE, Key::ArrowRight),
            ],
            "first line\nsecond 👩‍🔧| line\n\nlast",
        ),
    ];
    for (keys, expected) in cases {
        app.ctrl(Key::End);
        for &(modifiers, key) in keys {
            app.press_with(modifiers, key);
        }
        app.type_text("|");
        assert_eq!(app.text(), expected, "{keys:?}");
        app.ctrl(Key::Z);
    }
}

#[test]
fn backspace_and_delete_take_characters_words_and_the_selection() {
    let mut app = start();
    app.type_text("alpha beta gamma");
    app.press(Key::Backspace);
    assert_eq!(app.text(), "alpha beta gamm");
    app.ctrl(Key::Backspace);
    assert_eq!(app.text(), "alpha beta ");
    app.ctrl(Key::Home);
    app.press(Key::Delete);
    assert_eq!(app.text(), "lpha beta ");
    app.ctrl(Key::Delete);
    assert_eq!(app.text(), "beta ");
    app.press_with(Modifiers::SHIFT, Key::End);
    app.type_text("x");
    assert_eq!(app.text(), "x");
}

#[test]
fn the_mouse_places_the_caret_and_selects() {
    let mut app = start();
    app.paste("alpha beta\ngamma delta");
    let text = app.harness.get_by_label("Text").rect().min;
    // Two characters into the first row, past the line numbers.
    let first = text + vec2(80.0, 16.0);
    app.click_at(first, Modifiers::NONE);
    app.click_at(first, Modifiers::NONE);
    assert_eq!(app.copy().as_deref(), Some("alpha"));
    app.drag(text + vec2(20.0, 16.0), text + vec2(900.0, 36.0));
    assert_eq!(app.copy().as_deref(), Some("alpha beta\r\ngamma delta"));
}

#[test]
fn copy_without_a_selection_takes_the_line_and_paste_makes_one_kind_of_line_end() {
    let mut app = start();
    app.paste("one\r\ntwo\rthree");
    assert_eq!(app.text(), "one\ntwo\nthree");
    app.press(Key::ArrowUp);
    assert_eq!(app.copy().as_deref(), Some("two\r\n"));
}

#[test]
fn long_lines_wrap_until_the_user_turns_it_off() {
    let mut app = start();
    app.paste(&"word ".repeat(100));
    app.ctrl(Key::Home);
    // With wrapping, the line has more rows, so Down stays in it.
    app.press(Key::ArrowDown);
    app.type_text("|");
    assert!(app.text().contains("| word") || app.text().contains("|word"));
    assert!(app.text().find('|').unwrap() > 50);
    app.ctrl(Key::Z);
    app.command("Wrap long lines");
    app.ctrl(Key::Home);
    app.press(Key::ArrowDown);
    app.type_text("|");
    assert!(app.text().ends_with('|'), "one row, so Down goes to the end");
}

#[test]
fn a_file_with_a_mark_in_the_middle_of_a_long_line_can_be_edited_anywhere() {
    let path = file("export.xml", "<row><id>1</id></row>".repeat(20_000));
    let mut app = start_with(vec![path]);
    let before = app.text();
    app.ctrl(Key::End);
    for _ in 0..30 {
        app.press(Key::ArrowUp);
    }
    app.type_text("|");
    let at = app.text().find('|').unwrap();
    assert!(at > 400_000 && at < before.len(), "the caret is near the end, at {at}");
    assert!(app.shown().contains('|'), "the view follows the caret");
    app.press(Key::Backspace);
    assert_eq!(app.text(), before);
}

/// Hundreds of random edits, with the text on screen compared to the document after each one.
#[test]
fn the_screen_always_shows_the_document() {
    let mut app = start();
    let start: String = (0..700).map(|i| format!("line {i}\n")).collect();
    app.paste(&start);
    // The same numbers in every run.
    let mut seed = 42_u64;
    let mut random = move |below: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % below
    };
    let moves = [
        Key::ArrowUp,
        Key::ArrowDown,
        Key::PageUp,
        Key::PageDown,
        Key::Home,
        Key::End,
    ];
    for step in 0..400 {
        let shift = if random(3) == 0 {
            Modifiers::SHIFT
        } else {
            Modifiers::NONE
        };
        let key = moves[usize::try_from(random(6)).unwrap()];
        app.harness.key_press_modifiers(shift, key);
        app.harness.step();
        match random(7) {
            0 => app.press(Key::Enter),
            1 => app.press(Key::Backspace),
            2 => app.press(Key::Delete),
            3 => app.type_text("typed"),
            4 => app.paste("pasted\n\nin three lines"),
            5 => app.ctrl(Key::Z),
            _ => app.ctrl(Key::Y),
        }
        let (text, shown) = (app.text(), app.shown());
        assert!(text.contains(&shown), "step {step}: shown is not in the text:\n{shown}");
        let line = text[..text.find(&shown).unwrap()].matches('\n').count();
        assert!(
            shown.lines().count() > 10 || line == 0,
            "step {step}: the view is almost empty"
        );
    }
    while app.app().tab().doc.can_undo() {
        app.harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        app.harness.step();
    }
    assert_eq!(app.text(), "");
    assert_eq!(app.shown(), "");
}
