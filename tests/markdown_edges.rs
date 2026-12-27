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

/// A space at the end of a cell or of a heading with signs after it is a part of its text, so what
/// is typed next goes there too.
#[test]
fn a_second_word_goes_where_the_first_one_is() {
    check(&[
        (
            "| a‸ | b |\n|---|---|",
            &[Type(" b")],
            "| a b‸ | b |\n|---|---|",
            "a b\tb\n",
        ),
        (
            "| a | ‸ |\n|---|---|",
            &[Type("c d e")],
            "| a | c d e‸ |\n|---|---|",
            "a\tc d e\n",
        ),
        ("# One‸ #", &[Type(" x")], "# One x‸ #", "One x"),
        // Only one letter goes, also where the line goes on below.
        ("one‸\ntwo", &[Type(" "), BACK], "one‸\ntwo", "one\ntwo"),
        ("one‸\ntwo", &[Type("  "), BACK, BACK], "one‸\ntwo", "one\ntwo"),
        ("a | b\n--|--\nc‸ | d", &[BACK], "a | b\n--|--\n| ‸ | d", "a\tb\n\n\td"),
        (
            "| **a**‸ | **`f` g** |\n|---|---|",
            &[DELETE],
            "| **a**‸ | **`f` g** |\n|---|---|",
            "a\tf g\n",
        ),
        ("a | b\n--|--\nc | d‸", &[BACK], "a | b\n--|--\nc | ‸ |", "a\tb\n\nc\t"),
        // What is typed over a selection goes where that starts.
        (
            "a | b\n--|--\nc | d«\ne» | f",
            &[Type("x")],
            "a | b\n--|--\nc | dx‸\n|  | f",
            "a\tb\n\nc\tdx\n\tf",
        ),
        // Home stays in an empty cell.
        (
            "| ‸  | `f` |\n|---|---|",
            &[Press(Key::Home), DELETE, Type("x")],
            "| x‸  | `f` |\n|---|---|",
            "x\tf\n",
        ),
    ]);
}

/// A row with more cells than its table shows as it is written, so none of its text is hidden.
#[test]
fn a_row_with_too_many_cells_shows_all_of_them() {
    let table = "| a | b |\n|--|--|\n| c | d‸ | e |";
    check(&[
        (
            table,
            &[Type("x")],
            "| a | b |\n|--|--|\n| c | dx‸ | e |",
            "a\tb\n\n| c | dx | e |",
        ),
        (
            "| a | b |\n|--|--|\n‸| c | d | e |",
            &[Paste("- x\n- y")],
            "| a | b |\n|--|--|\n|- x - y‸| c | d | e |",
            "a\tb\n\n|- x - y| c | d | e |",
        ),
        (
            "a | b\n--|--\n‸c | d",
            &[Paste("- x\n- y")],
            "a | b\n--|--\n|- x - y‸c | d",
            "a\tb\n\n- x - yc\td",
        ),
        (
            "| a | b |\n|--|--|\n«| c | d | e |»",
            &[BACK, Type("x")],
            "| a | b |\n|--|--|\n| x‸ |  |",
            "a\tb\n\nx\t",
        ),
        (
            "| a | b |\n|--|--|\n  «c | d | e»",
            &[BACK, Type("x")],
            "| a | b |\n|--|--|\n  | x‸ |  |",
            "a\tb\n\nx\t",
        ),
    ]);
}

#[test]
fn enter_at_the_end_of_a_line_starts_a_paragraph_there() {
    const SHIFT_ENTER: Do = With(Modifiers::SHIFT, Key::Enter);
    check(&[
        ("one‸\ntwo", &[ENTER, Type("x")], "one\n\nx‸\n\ntwo", "one\n\nx\n\ntwo"),
        ("one‸\ntwo", &[SHIFT_ENTER, Type("x")], "one  \nx‸\ntwo", "one\nx\ntwo"),
        (
            "- one‸\n  two",
            &[ENTER, Type("x")],
            "- one\n- x‸\n\n  two",
            "• one\n• x\n\ntwo",
        ),
        // A heading keeps its signs, or the line under it.
        (
            "Photos‸\n------",
            &[ENTER, Type("x")],
            "Photos\n------\n\nx‸",
            "Photos\n\n\nx",
        ),
        ("One ‸two\n---", &[ENTER], "One\n---\n\n‸two", "One\n\n\ntwo"),
        ("# One‸ #", &[ENTER, Type("x")], "# One #\n\nx‸", "One\n\nx"),
        ("# ‸One #", &[BACK], "‸One", "One"),
        // Without any text, that line would be a rule.
        ("«\n\n# O»ne #", &[DELETE], "‸ne", "ne"),
        ("«Photos»\n------\n\nb", &[DELETE], "‸\n\nb", "\n\nb"),
        ("one\nt‸\n---", &[BACK], "one‸\n---", "one\n"),
        ("«\na\n\ntwo»\n---\n\nb", &[DELETE], "‸\n\nb", "\n\nb"),
    ]);
}

#[test]
fn delete_on_an_empty_line_keeps_the_sign_of_the_next_one() {
    check(&[
        ("‸\n# Title", &[DELETE], "# ‸Title", "Title"),
        ("«a\n\n# »H", &[DELETE], "# ‸H", "H"),
        ("‸\n- a\n- b", &[DELETE], "- ‸a\n- b", "• a\n• b"),
        ("‸\n> a", &[DELETE], "> ‸a", "a"),
    ]);
}

/// The numbers after a new item go on, and what is inside of an item stays inside when its number
/// gets longer.
#[test]
fn numbers_of_a_list_go_on_after_an_edit() {
    check(&[
        (
            "8. a‸\n9. b\n   - sub\n10. c",
            &[ENTER],
            "8. a\n9. ‸\n10. b\n    - sub\n11. c",
            "8. a\n9. \n10. b\n• sub\n11. c",
        ),
        (
            "1. a\n   1. b\n   2. c‸\n2. e",
            &[ENTER, ENTER, Type("d")],
            "1. a\n   1. b\n   2. c\n2. d‸\n3. e",
            "1. a\n1. b\n2. c\n2. d\n3. e",
        ),
        (
            "1. a\n   1. b\n2. c‸\n3. d",
            &[TAB],
            "1. a\n   1. b\n   2. c‸\n2. d",
            "1. a\n1. b\n2. c\n2. d",
        ),
    ]);
}

/// A sign that is typed does not end the look that was chosen for the text.
#[test]
fn a_chosen_look_stays_with_a_sign() {
    check(&[
        ("say ‸", &[BOLD, Type("[draft]")], "say **[draft]‸**", "say [draft]"),
        (
            "see [site‸](https://a.org)",
            &[Paste("a_b\nc")],
            "see [site](https://a.org)a_b\nc‸",
            "see sitea_b\nc",
        ),
    ]);
}

/// Code that is started above other code gets an end of its own.
#[test]
fn new_code_above_other_code_has_an_end() {
    check(&[(
        "‸\n\ntext\n\n```sql\nselect 1\n```",
        &[Type("```"), ENTER, Type("x")],
        "```\nx‸\n```\n\ntext\n\n```sql\nselect 1\n```",
        "\nx\n\n\ntext\n\nsql\nselect 1\n",
    )]);
}

/// What is cut and pasted at the same place comes back.
#[test]
fn text_that_is_cut_and_pasted_again_is_the_same() {
    for (before, after) in [
        ("- a\n- «b\n- c»\n- d", "- a\n- b\n- c\n- d"),
        ("# «Head\n\ntext»", "# Head\n\ntext"),
        ("1. a\n2. «b\n3. c»", "1. a\n2. b\n3. c"),
    ] {
        let mut app = open(before);
        let copied = app.copy().unwrap();
        app.press(Key::Delete);
        app.paste(&copied);
        assert_eq!(app.text(), after, "copied {copied:?}");
    }
}

/// Long numbers of a list go into the space beside the text, and are not cut off there.
#[test]
fn a_long_list_number_shows_as_a_whole() {
    let app = open("123456. one‸\n123457. two");
    let shapes = &app.harness.output().shapes;
    let number = shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.text() == "123456." => {
            Some((text.visual_bounding_rect(), shape.clip_rect))
        }
        _ => None,
    });
    let (number, room) = number.expect("the number is on screen");
    assert!(room.contains_rect(number), "{number} in {room}");
}
