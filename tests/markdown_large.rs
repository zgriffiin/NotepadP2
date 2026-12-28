//! Editing Markdown with long lines, long blocks and a large text.

mod common;

use common::marks::*;
use egui::{Key, Modifiers};
use notepadp2::doc::Selection;

#[test]
fn a_very_long_line_keeps_all_of_its_text() {
    let long = "long ".repeat(5_000) + "TAIL";
    let cases: [(&str, &[Do], &str); 6] = [
        (
            "«one\n\nLONG\n\nthree»",
            &[Run("Bulleted list")],
            "- one\n- LONG\n- three",
        ),
        ("first\n\n‸one\nLONG\nlast", &[BACK], "firstone\nLONG\nlast"),
        ("first\n«\none»\nLONG\nlast", &[Type("x")], "first\n\nx\n\nLONG\nlast"),
        ("# LONG‸ more", &[Type("XYZ")], "# LONGXYZ more"),
        ("# LONG‸ more", &[BACK], "# SHORT more"),
        (
            "| a | b |\n|--|--|\n| LONG‸ | c |",
            &[Type("x")],
            "| a | b |\n|--|--|\n| LONGx | c |",
        ),
    ];
    for (before, steps, after) in cases {
        let fill = |text: &str| text.replace("LONG", &long).replace("SHORT", &long[..long.len() - 1]);
        let mut app = open(&fill(before));
        for step in steps {
            act(&mut app, *step);
        }
        assert!(
            app.text() == fill(after),
            "{before:?} {:?}",
            app.text().replace(&long, "LONG")
        );
    }
}

/// Work on a long block or a long selection takes a time that grows no faster than the text.
#[test]
fn long_blocks_and_selections_are_quick() {
    let code = "```sql\n".to_owned() + &"select 1\n".repeat(60_000) + "```\n";
    let list = "- item\n".repeat(30_000);
    let paragraph = "Some words.\n".repeat(30_000);
    let paragraphs = ("Some words in **bold** text here.\n".repeat(250) + "\n").repeat(40);
    let up = &[Press(Key::PageUp); 8];
    let all = With(Modifiers::COMMAND, Key::A);
    let cases: [(&str, String, &[Do], &str); 6] = [
        ("up in code", code, up, "select 1\n```\n"),
        ("numbers", list, &[all, Run("Numbered list")], "\n30000. item\n"),
        (
            "bullets of paragraphs",
            paragraphs,
            &[all, Run("Bulleted list")],
            "\n- Some words in **bold** text here.\n\n",
        ),
        ("bold", paragraph.clone(), &[all, BOLD], "**Some words.**\n"),
        (
            "bold over links",
            ("Some words [here](a.md) and there.\n".repeat(280) + "\n").repeat(20),
            &[all, BOLD],
            " [here](a.md) and there.**\n\n",
        ),
        (
            "check",
            paragraph,
            &[all, Run("Check or uncheck item")],
            "Some words.\n",
        ),
    ];
    for (name, text, steps, end) in cases {
        let mut app = open(&text);
        app.ctrl(Key::End);
        app.wait("all of the text", |app| !app.shown().contains("```"));
        let start = std::time::Instant::now();
        for step in steps {
            act(&mut app, *step);
        }
        let time = start.elapsed();
        println!("{name}: {time:?}");
        assert!(app.text().ends_with(end), "{name}");
        assert!(time.as_secs() < 20, "{name}: {time:?}");
    }
}

#[test]
fn a_selection_that_is_too_long_to_format_says_so() {
    let text = "Some words.\n".repeat(50_000);
    let mut app = open(&text);
    app.ctrl(Key::A);
    app.ctrl(Key::B);
    assert!(app.sees("Couldn't format that much text at once. Select up to 500,000 characters."));
    app.ctrl(Key::K);
    assert!(app.sees("Couldn't make a link of that much text. Select up to 5,000 characters."));
    assert_eq!(app.text(), text);
}

/// The first key can come before a thread has read all of a large text. A list that goes on in the
/// lines that are not read yet still keeps its numbers.
#[test]
fn a_long_list_keeps_its_numbers_while_it_is_read() {
    let item = |number: usize| format!("{number}. Permit {number} was issued to the owner");
    let list = |numbers: std::ops::RangeInclusive<usize>| numbers.map(|i| item(i) + "\n").collect::<String>();
    // Items that come after the new one have a number that is one higher.
    let next = |from: usize, to: usize| -> String {
        let old = (from..=to).map(|i| item(i).replacen(&i.to_string(), &(i + 1).to_string(), 1) + "\n");
        old.collect()
    };
    for (count, at) in [(6_000, 5), (12_000, 1_500)] {
        let mut app = open(&(list(1..=count) + "\n**end**"));
        if at > 1_000 {
            app.ctrl(Key::End);
            app.wait("the lines from the thread", |app| !app.shown().contains("**end**"));
        }
        let caret = list(1..=at).chars().count() - 1;
        app.app_mut().tab_mut().doc.select(Selection::caret(caret));
        app.press(Key::Enter);
        app.type_text("new");
        let first = format!("{}{}. new\n", list(1..=at), at + 1);
        assert!(
            app.text() == first.clone() + &next(at + 1, count) + "\n**end**",
            "Enter at {at}"
        );
        // An empty item ends the list there, and the items after it keep their numbers.
        app.press(Key::Enter);
        app.press(Key::Enter);
        let rest = next(at + 1, count) + "\n**end**";
        assert!(app.text() == first + "\n\n" + &rest, "the end of the list at {at}");
    }
}
