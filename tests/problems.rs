//! What the app says when XML or JSON has an error, and how it leads there.

mod common;

use common::open;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use notepadp2::view::Layer;

/// XML with an error: the text, what the app says, and what it marks.
const XML: &[(&str, &str, &str)] = &[
    (
        "<a>\n<Status>\n</a>",
        "The tag <Status> on line 2 is never closed.",
        "<Status",
    ),
    (
        "<a\u{a0}b=\"1\"/>",
        "Line 1 has a no-break space. Replace it with an ordinary space.",
        "\u{a0}",
    ),
    (
        "<a b=\u{a0}\"1\"/>",
        "Line 1 has a no-break space. Replace it with an ordinary space.",
        "\u{a0}",
    ),
    (
        "<a></\u{a0}a>",
        "Line 1 has a no-break space. Replace it with an ordinary space.",
        "\u{a0}",
    ),
    (
        "<a/>\n\u{a0}",
        "Line 2 has a no-break space. Replace it with an ordinary space.",
        "\u{a0}",
    ),
    ("<a>\n<b></b>", "The tag <a> on line 1 is never closed.", "<a"),
    (
        "<a>\n<Status>\n</Statsu></a>",
        "The end tag </Statsu> on line 3 does not match the start tag <Status> on line 2.",
        "</Statsu>",
    ),
    ("<a/>\n</b>", "The end tag </b> on line 2 has no start tag.", "</b>"),
    ("<a>\n<b\n<c/></a>", "The tag <b on line 2 has no closing >.", "<b"),
    (
        "<a id=1/>",
        "The value of the attribute id in <a> on line 1 needs quotes around it.",
        "id",
    ),
    ("<a id/>", "The attribute id in <a> on line 1 has no value.", "id"),
    (
        "<a><b id=\"1></b></a>",
        "The value of the attribute id in <b> on line 1 has no closing quote.",
        "id",
    ),
    (
        "<a id=\"1 < 2\"/>",
        "The < in the attribute id in <a> on line 1 must be written as &lt;.",
        "<",
    ),
    (
        "<a id=\"1\" id=\"2\"/>",
        "The tag <a> on line 1 has the attribute id twice.",
        "id",
    ),
    (
        "<a id=\"1\"x=\"2\"/>",
        "There is no space before the attribute x in <a> on line 1.",
        "x",
    ),
    ("<a>é &\nR&amp;D</a>", "The & on line 1 must be written as &amp;.", "&"),
    (
        "<a>&nbsp;</a>",
        "XML does not know &nbsp; on line 1. Write &#160; instead.",
        "&nbsp;",
    ),
    (
        "<a>R&amp D</a>",
        "The &amp on line 1 needs a semicolon after it.",
        "&amp",
    ),
    (
        "<a>\n< b></a>",
        "There is a space after the < on line 2. Remove it, or write &lt; if it is not a tag.",
        "<",
    ),
    ("<a>1 < 2</a>", "The < on line 1 must be written as &lt;.", "<"),
    ("<a>\n</</a>", "The end tag </ on line 2 has no name.", "</"),
    (
        "<a>\n<!-- b </a>",
        "The comment that starts on line 2 is never closed with -->.",
        "<!--",
    ),
    (
        "<a><!-- b -- c --></a>",
        "The comment on line 1 has -- inside it, which XML does not allow.",
        "--",
    ),
    ("<a/>\nend", "The text on line 2 is outside the outermost tag.", "end"),
    (
        "<a/><b/>",
        "The tag <b> on line 1 comes after the end of the outermost tag <a>. XML can have only one outermost tag.",
        "<b",
    ),
    (
        "<?xml verson=\"1.0\"?><a/>",
        "The XML declaration on line 1 must look like <?xml version=\"1.0\"?>.",
        "<?xml verson=\"1.0\"?>",
    ),
    (
        "<a>\n<!- b --></a>",
        "The <! on line 2 does not start a comment, CDATA or DOCTYPE.",
        "<!",
    ),
    (
        "\n<?xml version=\"1.0\"?><a/>",
        "The XML declaration on line 2 must be at the very start of the text.",
        "<?xml version=\"1.0\"?>",
    ),
    (
        "<a>\u{b}</a>",
        "Line 1 has a hidden control character (code 11), which XML does not allow.",
        "\u{b}",
    ),
];

/// JSON with an error, in the same way.
const JSON: &[(&str, &str, &str)] = &[
    ("{\"a\":\n[1, 2}", "The [ on line 2 is never closed.", "["),
    ("{\"a\": 1", "The { on line 1 is never closed.", "{"),
    ("[1]]", "The ] on line 1 has no [ before it.", "]"),
    ("[1\n2]", "There is no comma after the value on line 1.", "1"),
    ("[1,\n]", "The comma on line 1 has nothing after it. Remove it.", ","),
    ("[,1]", "The comma on line 1 has nothing before it.", ","),
    ("{\"a\" 1}", "There is no colon after the name on line 1.", "\"a\""),
    (
        "{\"a\", 1}",
        "There is a comma on line 1 where a colon and a value are missing.",
        ",",
    ),
    ("[\"a\": 1]", "The colon on line 1 does not belong there.", ":"),
    ("{\"a\":}", "A value is missing on line 1.", "}"),
    ("{a: 1}", "The name a on line 1 needs double quotes around it.", "a"),
    (
        "['a']",
        "The text on line 1 needs double quotes around it, not single ones.",
        "'a'",
    ),
    (
        "[1,\u{a0}2]",
        "Line 1 has a no-break space. Replace it with an ordinary space.",
        "\u{a0}",
    ),
    (
        "[True]",
        "True on line 1 is not a value. Text needs double quotes around it.",
        "True",
    ),
    ("[01]", "The number 01 on line 1 is not written as JSON allows.", "01"),
    ("[\"a]", "The text that starts on line 1 has no closing quote.", "\"a]"),
    // A file with both kinds of line ends.
    (
        "[\"a\r\n]\n",
        "The text that starts on line 1 has no closing quote.",
        "\"a",
    ),
    (
        "[\"C:\\Data\"]",
        "The \\ in the text on line 1 must be written as \\\\.",
        "\\",
    ),
    (
        "[\"a\tb\"]",
        "The text on line 1 has a tab or a control character. Write a tab as \\t.",
        "\t",
    ),
    (
        "[1] // one",
        "Line 1 has a comment, which JSON does not allow.",
        "// one",
    ),
    (
        "[1]\n/* one /",
        "The comment that starts on line 2 is never closed.",
        "/* one /",
    ),
    ("{}\n{}", "The text on line 2 comes after the end of the data.", "{"),
];

#[test]
fn an_error_is_explained_marked_and_reached_and_stops_format() {
    let named = |name: &'static str| {
        move |&(text, says, marks): &(&'static str, &'static str, &'static str)| (name, text, says, marks)
    };
    let cases = XML.iter().map(named("a.xml")).chain(JSON.iter().map(named("a.json")));
    for (name, text, says, marks) in cases {
        let mut app = open(name, text);
        assert!(app.sees(says), "{text:?}: {:?}", app.labels());
        let problems = app.app().tab().view.marks(Layer::Problems).to_vec();
        let range = problems[0].0.clone();
        let marked: String = text.chars().skip(range.start).take(range.len()).collect();
        assert_eq!((marked.as_str(), problems.len()), (marks, 1), "{text:?}");
        app.press(Key::F8);
        assert_eq!(app.app().tab().doc.selection().head, range.start, "{text:?}");
        app.ctrl(Key::End);
        app.press_with(Modifiers::ALT | Modifiers::SHIFT, Key::F);
        app.checked();
        assert_eq!(app.text(), text, "text with an error is not formatted");
        assert!(
            app.sees(&format!("Couldn't format this text. {says}")),
            "{:?}",
            app.labels()
        );
    }
}

#[test]
fn good_text_has_no_error_and_an_error_goes_away_when_it_is_corrected() {
    let good = [
        ("empty.xml", ""),
        ("names.xml", "<ns:a xmlns:ns='x' data-é=\"ü\"><_b.c/></ns:a >"),
        ("numbers.json", "[0, -0.5, 1e9, 1.25E-3]"),
        (
            "page.html",
            "<!doctype html><p>One<br>Two<img src=a.png><script>if (a < b && c) {}</script>",
        ),
        ("settings.jsonc", "{\"a\": [1, 2,], // two\n}"),
    ];
    for (name, content) in good {
        let app = open(name, content);
        assert!(
            app.app().tab().view.marks(Layer::Problems).is_empty(),
            "{name}: {:?}",
            app.labels()
        );
    }
    let says = "The tag <a> on line 1 is never closed.";
    let mut app = open("a.xml", "<a>\n");
    assert!(app.sees(says));
    app.ctrl(Key::End);
    app.type_text("</a>");
    app.wait("the error to go", |app| !app.sees(says));
    app.press(Key::Backspace);
    app.wait("another error", |app| {
        app.sees("The tag </a on line 2 has no closing >.")
    });
    app.click(&app.labels().into_iter().find(|l| l.contains("has no closing")).unwrap());
    app.type_text("|");
    assert_eq!(app.text(), "<a>\n|</a", "a click on the error goes there");
}

#[test]
fn the_error_is_reached_where_it_moved_to() {
    let mut app = open("a.xml", "<a>\n<b>\n</a>");
    app.ctrl(Key::Home);
    app.press(Key::End);
    app.type_text("0123456789");
    app.press(Key::F8);
    app.type_text("|");
    assert_eq!(app.text(), "<a>0123456789\n|<b>\n</a>");
}

#[test]
fn what_the_app_says_leaves_the_text_and_its_buttons_in_view() {
    // The error is on the last line in view, where the note about it is.
    let mut app = open(
        "low.xml",
        &format!("<a>\n{}<b x=1/>\n{}</a>", "<c/>\n".repeat(34), "<c/>\n".repeat(50)),
    );
    app.press(Key::F8);
    let shown = app.shown();
    let below = shown.split("<b x=1/>").nth(1).expect("the error is in view");
    assert!(below.lines().count() > 5, "{shown}");

    let rows = "<Row><Number>BLD-2026-0042</Number></Row>".repeat(100);
    let mut app = open("export.xml", &format!("<Rows>{rows}</Rows>"));
    let window = egui::vec2(480.0, 500.0);
    app.harness.set_size(window);
    app.settle();
    for button in ["Format", "Dismiss"] {
        let rect = app.harness.get_by_label(button).rect();
        assert!(rect.left() > 0.0 && rect.right() < window.x, "{button}: {rect}");
    }
}

#[test]
fn a_message_about_a_text_goes_away_with_it() {
    let says = "Couldn't format this text. The tag <a> on line 1 is never closed.";
    let mut app = open("bad.xml", "<a>\n");
    let fail = |app: &mut common::TestApp| {
        app.press_with(Modifiers::ALT | Modifiers::SHIFT, Key::F);
        app.checked();
        assert!(app.sees(says), "{:?}", app.labels());
    };
    fail(&mut app);
    app.ctrl(Key::N);
    assert!(!app.sees(says), "it is not about the new note");
    app.click("bad.xml");
    fail(&mut app);
    app.press(Key::Escape);
    assert!(!app.sees(says), "Escape dismisses it");
    fail(&mut app);
    app.type_text(" ");
    assert!(!app.sees(says), "the text it is about has changed");
}
