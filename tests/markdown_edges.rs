//! Editing Markdown in rare places: wide indentation, unfinished blocks and very long lines.

mod common;

use common::marks::*;
use egui::{Key, Modifiers};

/// Lists made elsewhere are often indented with tabs or four spaces.
#[test]
fn items_with_wide_indentation_move_in_and_out() {
    check(&[
        ("- a\n\t- b‸", &[SHIFT_TAB], "- a\n- b‸", "• a\n• b"),
        (
            "- a\n    - b‸\n        - c",
            &[SHIFT_TAB],
            "- a\n- b‸\n    - c",
            "• a\n• b\n• c",
        ),
        (
            "1. a\n\t1. b\n\t2. ‸",
            &[ENTER],
            "1. a\n\t1. b\n2. ‸",
            "1. a\n1. b\n2. ",
        ),
        ("- a\n\t- b\n\t- c‸", &[TAB], "- a\n\t- b\n\t  - c‸", "• a\n• b\n• c"),
        ("- ‸a\n\t- b\n\t- c", &[BACK], "‸a\n\n  - b\n  - c", "a\n\n• b\n• c"),
    ]);
}

/// Unfinished blocks beside code, empty blocks, and pictures without a description.
#[test]
fn edits_beside_unfinished_blocks_leave_the_rest_as_it_is() {
    check(&[
        ("><x>«\n    »*tail one", &[BACK], "><x>‸*tail one", "<x>*tail one"),
        ("```sql‸\n```\nafter", &[Run("Code")], "‸\nafter", "\nafter"),
        ("![](a/b‸.png) c", &[BACK], "‸ c", "c"),
        ("![](a/b.png)‸ c", &[Type("x")], "![](a/b.png)x‸ c", "b.pngx c"),
        (
            "- «x\n- z»q",
            &[Paste("one"), With(Modifiers::COMMAND, Key::Z)],
            "- «x\n- z»q",
            "• x\n• zq",
        ),
    ]);
}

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

/// Ctrl+Enter checks a box, from any line of its item. Elsewhere it does nothing, as Alt+Enter
/// does without a link.
#[test]
fn enter_with_ctrl_or_alt_breaks_nothing() {
    const CTRL_ENTER: Do = With(Modifiers::COMMAND, Key::Enter);
    const ALT_ENTER: Do = With(Modifiers::ALT, Key::Enter);
    let table = "| a | b‸b |\n|---|---|\n| c | d |";
    let two = &[CTRL_ENTER, ALT_ENTER];
    check(&[
        (table, two, table, "a\tbb\n\nc\td"),
        ("# He‸ad", two, "# He‸ad", "Head"),
        ("te‸xt", two, "te‸xt", "text"),
        ("```\nco‸de\n```", two, "```\nco‸de\n```", "\ncode\n"),
        ("- [ ] one\n  tw‸o", &[CTRL_ENTER], "- [x] one\n  tw‸o", "☑ one\ntwo"),
        ("a\n\n- [ ] «one»", &[CTRL_ENTER], "a\n\n- [x] «one»", "a\n\n☑ one"),
    ]);
}

/// Screen readers say what the text at the caret is.
#[test]
fn what_is_at_the_caret_has_a_name() {
    use egui_kittest::kittest::{NodeT, Queryable};
    for (text, name) in [
        ("## a‸b", "Heading 2. "),
        ("a‸b\n===", "Heading 1. "),
        ("```\na‸b\n```", "Code. "),
        ("| a‸ | b |\n|--|--|", "Table. "),
        ("see [a‸b](u.md)", "Link, u.md. "),
        ("see ![a‸b](c.png)", "Picture, c.png. "),
        ("a‸b", ""),
    ] {
        let app = open(text);
        let area = app.harness.get_by_label("Text");
        let description = area.accesskit_node().description().unwrap_or_default();
        assert!(
            description.starts_with(&format!("{name}Line ")),
            "{text}: {description}"
        );
    }
}

/// An edit can be made in several steps. All that looks different after any of them shows anew.
#[test]
fn nothing_shows_as_it_was_before_an_edit() {
    check(&[
        (
            "«[a]: http://x.y»\n\nmore\n\nand\n\nSee [a] here.",
            &[Type("x")],
            "x‸\n\nmore\n\nand\n\nSee [a] here.",
            "x\n\nmore\n\nand\n\nSee [a] here.",
        ),
        (
            "a\n\n«<!--\nx»\n\n**b**\n\n- c\n\n**d**\n\n-->\n\nend",
            &[Type("x")],
            "a\n\nx‸\n\n**b**\n\n- c\n\n**d**\n\n-->\n\nend",
            "a\n\nx\n\nb\n\n• c\n\nd\n\n-->\n\nend",
        ),
    ]);
}

/// Enter over a selection is one step for undo everywhere, and a line end of two characters
/// stays whole where the lines around code go. Tab keeps the signs before code.
#[test]
fn enter_tab_and_code_in_one_step() {
    let back = With(Modifiers::SHIFT, Key::Tab);
    for (before, step, after) in [
        ("<div>«abc»def", Press(Key::Enter), "<div>\n‸def"),
        ("---\na: «b»c\n---\n", Press(Key::Enter), "---\na: \n‸c\n---\n"),
        ("x\n```\r\nco‸de\r\n```\r\nafter", Run("Code"), "x\nco‸de\r\nafter"),
        (
            "a «b\n\n```\r\nco»de\r\nx\r\n```\r\nend",
            BACK,
            "a ‸\n\n```\r\nde\r\nx\r\n```\r\nend",
        ),
        (
            "> ```\n> a«b\n>\n> c»d\n> ```",
            Press(Key::Tab),
            "> ```\n> \ta«b\n>\n> \tc»d\n> ```",
        ),
        ("> ```\n>   a«b\n> \tc»d\n> ```", back, "> ```\n> a«b\n> c»d\n> ```"),
        ("> t«w\n>\n>     tw»o", Press(Key::Tab), "> t«w\n>\n>     \ttw»o"),
        ("```\na«b\nc\n```\n»", Press(Key::Tab), "```\n\ta«b\n\tc\n```\n»"),
        (
            "One\r«Two»\nthree\r\nfour\n",
            Paste("a\nb"),
            "Onea\nb‸\r\nthree\r\nfour\n",
        ),
        (
            "One\r«Two\n\n```\nco»de\n```\nx\r\n",
            Paste("a\nb"),
            "Onea\nb‸\r\n\n```\nde\n```\nx\r\n",
        ),
        ("One\rT‸\nthree\r\nfour\n", BACK, "One‸\r\nthree\r\nfour\n"),
        ("```\na\n  b‸\n```", back, "```\na\nb‸\n```"),
    ] {
        let mut app = open(before);
        act(&mut app, step);
        assert_eq!(marked(&app), after, "{before:?}");
        app.ctrl(Key::Z);
        assert_eq!(app.text(), before.replace(['«', '»', '‸'], ""), "one undo");
    }
}
