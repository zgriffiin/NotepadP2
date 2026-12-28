//! Typing characters that can be signs in Markdown.

mod common;

use common::marks::*;
use egui::Key;

/// A `#` at the end of a heading is a part of its text, and not a sign that closes it.
#[test]
fn a_number_sign_stays_in_its_heading() {
    check(&[
        (
            "## Permit‸",
            &[Type(" #1042 Elm")],
            "## Permit #1042 Elm‸",
            "Permit #1042 Elm",
        ),
        ("## ‸", &[Type("#5 Elm")], "## #5 Elm‸", "#5 Elm"),
        ("## In C‸", &[Type(" #")], "## In C \\#‸", "In C #"),
        ("## In C‸", &[Type("#")], "## In C#‸", "In C#"),
        ("## Permit #12‸", &[BACK, BACK, Type("3")], "## Permit #3‸", "Permit #3"),
        ("## Permit #«5 Elm»", &[DELETE, Type("6")], "## Permit #6‸", "Permit #6"),
        ("## Permit #«5 Elm»", &[DELETE], "## Permit \\#‸", "Permit #"),
        (
            "Permit #‸",
            &[Run("Heading 2"), Type("5")],
            "## Permit #5‸",
            "Permit #5",
        ),
        ("## **Lot‸**", &[Type(" #5")], "## **Lot #5‸**", "Lot #5"),
        ("## Lot‸", &[BOLD, Type(" #5")], "## Lot **#5‸**", "Lot #5"),
        ("## Lot‸", &[Type(" #")], "## Lot \\#‸", "Lot #"),
        ("## Lot \\#‸\n\nb", &[DELETE], "## Lot #‸b", "Lot #b"),
        ("## Lot‸", &[Type(" # #")], "## Lot # \\#‸", "Lot # #"),
        ("## «Lot \\#»", &[BOLD], "## **«Lot #»**", "Lot #"),
        ("## **«Lot #»**", &[BOLD], "## «Lot \\#»", "Lot #"),
        ("## Lot \\#‸", &[Run("Normal text")], "Lot #‸", "Lot #"),
        ("‸", &[Paste("# One #")], "# One #‸", "One"),
        ("# One‸ #", &[BACK], "# On‸ #", "On"),
        (
            "a «b\n\n# One #\n\n»c",
            &[BOLD],
            "a **«b**\n\n# **One»** #\n\nc",
            "a b\n\nOne\n\nc",
        ),
    ]);
}

/// A sign that is typed does not end the look that was chosen for the text.
#[test]
fn a_chosen_look_stays_with_a_sign() {
    check(&[
        ("say ‸", &[BOLD, Type("[draft]")], "say **[draft]‸**", "say [draft]"),
        // It does not become one with the signs beside it.
        ("say **a‸** b", &[Type("2*3")], "say **a2\\*3‸** b", "say a2*3 b"),
        ("**a‸**", &[Type("*b")], "**a\\*b‸**", "a*b"),
        ("say **a‸** b", &[Type("\\x")], "say **a\\x‸** b", "say a\\x b"),
        ("*a‸*", &[Type("\\")], "*a*\\‸", "a\\"),
        ("say **a‸** b", &[Type("\\ ")], "say **a**\\ ‸ b", "say a\\  b"),
        ("«C:\\temp\\»", &[BOLD], "**«C:\\temp**\\»", "C:\\temp\\"),
        (
            "see ‸",
            &[Type("**2*3** **a*b*c**")],
            "see **2*3** **a*b*c**‸",
            "see 2*3 abc",
        ),
        (
            "see ‸",
            &[BOLD, Type("C:\\temp\\app*.log")],
            "see **C:\\temp\\app***.log‸",
            "see C:\\temp\\app*.log",
        ),
        (
            "**see C:\\temp\\a‸**",
            &[Type("*")],
            "**see C:\\temp\\a***‸",
            "see C:\\temp\\a*",
        ),
        ("‸", &[Type("**b** ***c***")], "**b** ***c***‸", "b c"),
        (
            "see [site‸](https://a.org)",
            &[Paste("a_b\nc")],
            "see [site](https://a.org)a_b\nc‸",
            "see sitea_b\nc",
        ),
    ]);
}

/// The signs in a path mean nothing, so they get no backslashes when code ends or starts there.
#[test]
fn code_on_and_off_leaves_a_path_as_it_is() {
    for path in [r"C:\*.txt", r"\\srv\*x*", r"D:\_old\a_b"] {
        let mut app = open("‸");
        app.type_text(path);
        app.ctrl(Key::A);
        for text in [format!("`{path}`"), path.to_owned()].iter().cycle().take(6) {
            app.command("Code");
            assert_eq!(app.text(), *text);
        }
    }
}
