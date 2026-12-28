//! Typing, moving, selecting, undo, and the clipboard, as a user does them.

mod common;

use common::marks::{Case, Do, SHIFT_TAB, TAB, With, check};
use common::{TestApp, file, note, says, start, start_with};
use egui::{Key, Modifiers, vec2};
use egui_kittest::kittest::Queryable;
use notepadp2::doc::Selection;

fn head(app: &TestApp) -> usize {
    app.app().tab().doc.selection().head
}

/// Presses a key as Windows reports it, without the change of modifier keys that `press` adds.
fn press(app: &mut TestApp, key: Key) {
    app.harness.key_press(key);
    app.settle();
}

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
    for row in 0..100 {
        let from = head(&app);
        app.press(Key::ArrowUp);
        assert!(head(&app) < from, "row {row} from the end: Up stays at {from}");
    }
    app.type_text("|");
    let at = app.text().find('|').unwrap();
    assert!(at > 400_000 && at < before.len(), "the caret is near the end, at {at}");
    assert!(app.shown().contains('|'), "the view follows the caret");
    app.press(Key::Backspace);
    assert_eq!(app.text(), before);
}

/// A long line is cut into pieces. Where one ends and the next one starts, the keys and the mouse
/// work as anywhere else.
#[test]
fn the_caret_goes_through_all_rows_of_a_long_line_and_back() {
    let files = [
        ("notes.txt", "inspection ".repeat(400)),
        ("export.xml", "<Number>BLD-2026-0042</Number>".repeat(300)),
        ("guide.md", "An **inspection** of the site. ".repeat(302)),
    ];
    for (name, content) in files {
        let mut app = start_with(vec![file(name, content)]);
        app.press(Key::Home);
        for _ in 0..30 {
            press(&mut app, Key::ArrowRight);
        }
        let mut rows = vec![head(&app)];
        loop {
            press(&mut app, Key::ArrowDown);
            if head(&app) == *rows.last().unwrap() {
                break;
            }
            rows.push(head(&app));
        }
        // From the last row, Down goes to the end of the text, which is in that row too.
        rows.truncate(rows.len() - 2);
        assert!(rows.len() > 30, "{name}: {rows:?}");
        for row in rows.iter().rev() {
            press(&mut app, Key::ArrowUp);
            assert_eq!(head(&app), *row, "{name}: Up comes through the same places as Down");
        }
        for row in &rows {
            app.app_mut().tab_mut().doc.select(Selection::caret(*row));
            app.settle();
            press(&mut app, Key::End);
            let end = head(&app);
            press(&mut app, Key::End);
            assert_eq!(head(&app), end, "{name}: End stays at the end of the row");
            press(&mut app, Key::Home);
            assert!(head(&app) <= *row, "{name}: {end} is in the row of {row}");
        }
    }
}

#[test]
fn a_click_beside_a_row_of_a_long_line_goes_to_its_end() {
    let mut app = start_with(vec![file("notes.txt", "inspection ".repeat(400))]);
    let text = app.rect("Text");
    for row in 0..30 {
        let beside = egui::pos2(text.right() - 16.0, text.top() + 16.0 + 18.0 * row as f32);
        app.click_at(beside, Modifiers::NONE);
        let clicked = head(&app);
        press(&mut app, Key::End);
        assert_eq!(head(&app), clicked, "at height {}", beside.y);
    }
}

/// What is in view is part of the text, and no row is empty. A long line may be cut at any good
/// place.
fn shows_without_empty_rows(app: &TestApp) -> bool {
    let (shown, text) = (app.shown(), app.text().replace(['\r', '\n'], ""));
    shown.split('\n').all(|row| !row.is_empty()) && text.contains(&shown.replace('\n', ""))
}

#[test]
fn edits_where_a_long_line_is_cut_leave_no_empty_row() {
    let words = |count: usize| "inspection ".repeat(count);
    let line = |count: usize, rest: &str| words(count) + rest;
    let (ctrl, none) = (Modifiers::COMMAND, Modifiers::NONE);
    // The first piece ends after 182 words. What is selected, and the key.
    let (cut, second) = (182 * 11, 2 * 182 * 11);
    let cases = [
        (line(183, ""), cut..cut + 11, (none, Key::Backspace)),
        (line(183, ""), cut + 11..cut + 11, (ctrl, Key::Backspace)),
        (line(183, "\nlast"), cut + 11..cut + 11, (ctrl, Key::Backspace)),
        (line(183, "\r\nlast\nend"), cut + 11..cut + 11, (ctrl, Key::Backspace)),
        (line(370, ""), cut..second, (none, Key::Backspace)),
        (line(370, "\nlast"), 0..cut, (none, Key::Delete)),
        (line(370, "\nlast"), 2..cut, (none, Key::Delete)),
        (line(370, "\nlast"), 2..second - 2, (none, Key::Delete)),
        (line(370, "\nlast"), cut..second + 66 + 1, (none, Key::Delete)),
        (line(200, "\nlast"), cut..cut, (none, Key::Enter)),
        (line(200, "\nlast"), cut..cut, (none, Key::Delete)),
        (line(200, "\nlast"), cut..cut, (none, Key::Backspace)),
    ];
    for (content, range, (modifiers, key)) in cases {
        let what = format!("{key:?} at {range:?} of {}", content.len());
        let mut app = start_with(vec![file("notes.txt", &content)]);
        app.app_mut()
            .tab_mut()
            .doc
            .select(Selection::new(range.start, range.end));
        app.press_with(modifiers, key);
        let left = app.text();
        assert_ne!(left, content, "{what}");
        assert!(shows_without_empty_rows(&app), "{what}: {:?}", app.shown());
        let before = left.chars().count();
        app.app_mut().tab_mut().doc.select(Selection::caret(before.min(cut)));
        press(&mut app, Key::Backspace);
        assert_eq!(app.text().chars().count(), before - 1, "Backspace after {what}");
        for _ in 0..2 {
            app.ctrl(Key::Z);
        }
        assert_eq!(app.text(), content, "undo after {what}");
        assert!(shows_without_empty_rows(&app), "undo after {what}: {:?}", app.shown());
    }
}

#[test]
fn a_long_line_is_not_cut_in_front_of_its_line_end() {
    for end in ["\r\n", "\n"] {
        // The other line ends make it a file with both kinds.
        let content = format!("a\n{},{end}last\r\n", "x".repeat(2000));
        let app = start_with(vec![file("mixed.txt", content)]);
        assert_eq!(app.shown(), format!("a\n{},\nlast\n", "x".repeat(2000)), "{end:?}");
    }
}

/// Up and Down go back to the column they started from, until something else moves the caret.
#[test]
fn up_and_down_keep_their_column() {
    let text = "a long first line here\nab x\nx zeb long line here\nmore long text here";
    let end_then_down = |app: &mut TestApp| {
        app.ctrl(Key::Home);
        press(app, Key::End);
        press(app, Key::ArrowDown);
    };
    let mut app = note(text);
    end_then_down(&mut app);
    let middle = app.rect("Text").center();
    app.harness.hover_at(middle);
    app.settle();
    press(&mut app, Key::ArrowDown);
    app.type_text("|");
    assert_eq!(
        app.text(),
        text.replace("line here\nmore", "line here|\nmore"),
        "the mouse moved"
    );

    // Text that was typed and deleted again leaves the caret at the same place.
    let mut app = note(text);
    end_then_down(&mut app);
    app.type_text("y");
    press(&mut app, Key::Backspace);
    press(&mut app, Key::ArrowDown);
    app.type_text("|");
    assert_eq!(app.text(), text.replace("x zeb", "x ze|b"), "after typing");

    // F3 selects "zeb", with the caret after it.
    let mut app = note(text);
    app.ctrl(Key::F);
    app.type_text("zeb");
    says(&mut app, "1 of 1");
    app.press(Key::Escape);
    end_then_down(&mut app);
    press(&mut app, Key::F3);
    app.wait("the match", |app| !app.app().tab().doc.selection().is_empty());
    press(&mut app, Key::ArrowDown);
    app.type_text("|");
    assert_eq!(app.text(), text.replace("more long", "more |long"), "after a search");
}

#[test]
fn tab_indents_a_line_that_is_selected_as_a_whole() {
    const SHIFT: Modifiers = Modifiers::SHIFT;
    const WHOLE: Do = With(SHIFT, Key::ArrowDown);
    const TO_THE_END: Do = With(SHIFT, Key::End);
    let cases: [Case; 7] = [
        (
            "```\n‸one\ntwo\n```",
            &[WHOLE, TAB],
            "```\n«\tone\n»two\n```",
            "\n\tone\ntwo\n",
        ),
        (
            "```\none\n‸two\n```",
            &[WHOLE, TAB],
            "```\none\n«\ttwo\n```»",
            "\none\n\ttwo\n",
        ),
        (
            "```\n‸one\ntwo\n```",
            &[TO_THE_END, TAB],
            "```\n«\tone»\ntwo\n```",
            "\n\tone\ntwo\n",
        ),
        (
            "```\n‸one\n```",
            &[TO_THE_END, TAB, SHIFT_TAB],
            "```\n«one»\n```",
            "\none\n",
        ),
        // Home and End stop beside the signs of the quote or the list.
        ("> ```\n> «one»\n> ```", &[TAB], "> ```\n> «\tone»\n> ```", "\n\tone\n"),
        ("```\no«n»e\n```", &[TAB], "```\no\t‸e\n```", "\no\te\n"),
        ("```\none‸\n```", &[TAB], "```\none\t‸\n```", "\none\t\n"),
    ];
    check(&cases);
    // The keys, and what is left of the text.
    let plain: [(&[(Modifiers, Key)], &str); 5] = [
        (&[(SHIFT, Key::ArrowDown)], "\tone\ntwo"),
        (&[(SHIFT, Key::End)], "\tone\ntwo"),
        (&[(SHIFT, Key::ArrowRight)], "\tne\ntwo"),
        (&[], "\tone\ntwo"),
        (&[(Modifiers::NONE, Key::ArrowRight), (SHIFT, Key::End)], "o\t\ntwo"),
    ];
    for (keys, expected) in plain {
        let mut app = note("one\ntwo");
        for &(modifiers, key) in keys {
            app.press_with(modifiers, key);
        }
        app.press(Key::Tab);
        assert_eq!(app.text(), expected, "{keys:?}");
    }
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
