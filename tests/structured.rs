//! XML, JSON and other structured text: colors, Format and Make compact, errors, and pairs.

mod common;

use common::{TestApp, file, open, start, start_with};
use egui::epaint::Shape;
use egui::{Color32, Key, Modifiers};
use notepadp2::view::Layer;

/// Runs a command that lays out the text, and waits for it.
fn lay_out(app: &mut TestApp, command: &str) {
    app.command(command);
    app.checked();
}

/// Puts the caret before the first `text`, by typing nothing and moving there.
fn caret_before(app: &mut TestApp, text: &str) {
    let content = app.text();
    let at = content[..content.find(text).unwrap()].chars().count();
    app.ctrl(Key::Home);
    for _ in 0..at {
        app.harness.key_press(Key::ArrowRight);
        app.harness.step();
    }
    app.settle();
}

/// The names of the tabs that are XML and JSON, their text, the text after Format, and the text
/// after Make compact; `None` when it is the text itself.
const LAYOUTS: &[(&str, &str, &str, Option<&str>)] = &[
    (
        "plain.xml",
        "<?xml version=\"1.0\"?><a><b id=\"1\">x</b><c/></a>",
        "<?xml version=\"1.0\"?>\n<a>\n  <b id=\"1\">x</b>\n  <c/>\n</a>",
        None,
    ),
    (
        "indented.xml",
        "<a>\r\n\t<b>\r\n\t\t<c>1</c>\r\n\t</b>\r\n</a>\r\n",
        "<a>\n  <b>\n    <c>1</c>\n  </b>\n</a>\n",
        Some("<a><b><c>1</c></b></a>\n"),
    ),
    // Text beside elements: every space in it counts, also deeper down.
    (
        "mixed.xml",
        "<a><p>Read <b>this</b> <i>now</i>\n <u> <s/> </u></p><q/></a>",
        "<a>\n  <p>Read <b>this</b> <i>now</i>\n <u> <s/> </u></p>\n  <q/>\n</a>",
        None,
    ),
    // Only spaces, an entity, a no-break space, and CDATA are text too.
    (
        "spaces.xml",
        "<a> <b>  </b> <c>&#32;<d/></c> <e>\u{a0}<d/></e> <f><![CDATA[ ]]><d/></f> </a>",
        "<a>\n  <b>  </b>\n  <c>&#32;<d/></c>\n  <e>\u{a0}<d/></e>\n  <f><![CDATA[ ]]><d/></f>\n</a>",
        Some("<a><b>  </b><c>&#32;<d/></c><e>\u{a0}<d/></e><f><![CDATA[ ]]><d/></f></a>"),
    ),
    (
        "preserve.xml",
        "<a><b xml:space=\"preserve\"> <c/> </b><d x = 'xml:space'  xml:space = 'preserve' > <e/></d><f xml:space=\"default\"> <g/></f></a>",
        "<a>\n  <b xml:space=\"preserve\"> <c/> </b>\n  <d x = 'xml:space'  xml:space = 'preserve' > <e/></d>\n  <f xml:space=\"default\">\n    <g/>\n  </f>\n</a>",
        Some(
            "<a><b xml:space=\"preserve\"> <c/> </b><d x = 'xml:space'  xml:space = 'preserve' > <e/></d><f xml:space=\"default\"><g/></f></a>",
        ),
    ),
    // Declarations, instructions, comments and attributes stay as they are.
    (
        "declared.xml",
        "<!DOCTYPE a [<!ENTITY co \"Infor > <b>\"><!-- ]> --> ]><!-- one\n   two --><?sort by=\">\"?><a><!-- <b> --><b t=\"1 > 0 &amp; &co;\n 2\"\n   u='\"'/>&co;</a><?end?>",
        "<!DOCTYPE a [<!ENTITY co \"Infor > <b>\"><!-- ]> --> ]>\n<!-- one\n   two -->\n<?sort by=\">\"?>\n<a><!-- <b> --><b t=\"1 > 0 &amp; &co;\n 2\"\n   u='\"'/>&co;</a>\n<?end?>",
        None,
    ),
    (
        "drawing.svg",
        "<svg><g><text><tspan>a</tspan> <tspan>b</tspan></text></g></svg>",
        "<svg>\n  <g>\n    <text><tspan>a</tspan> <tspan>b</tspan></text>\n  </g>\n</svg>",
        None,
    ),
    // Numbers, strings and repeated names stay as they are written.
    (
        "data.json",
        "{\"n\":1.50,\"n\":-1E+3,\"big\":12345678901234567890,\"s\":\"\\u00e9 , : { \\\" é 👷\",\"e\":{ },\"l\":[ ],\"m\":[1,[true,null]]}",
        "{\n  \"n\": 1.50,\n  \"n\": -1E+3,\n  \"big\": 12345678901234567890,\n  \"s\": \"\\u00e9 , : { \\\" é 👷\",\n  \"e\": {},\n  \"l\": [],\n  \"m\": [\n    1,\n    [\n      true,\n      null\n    ]\n  ]\n}",
        Some(
            "{\"n\":1.50,\"n\":-1E+3,\"big\":12345678901234567890,\"s\":\"\\u00e9 , : { \\\" é 👷\",\"e\":{},\"l\":[],\"m\":[1,[true,null]]}",
        ),
    ),
    ("one.json", " \"text\" ", "\"text\"", Some("\"text\"")),
    // Comments stay beside the value they were beside.
    (
        "comment.jsonc",
        "[/*/ \" */\"a , b\"]",
        "[ /*/ \" */ \"a , b\"\n]",
        Some("[/*/ \" */\"a , b\"]"),
    ),
    (
        "settings.jsonc",
        "// top\n{\"a\": 1, // one\n/* b */ \"b\": /* two */ 2,\n}",
        "// top\n{\n  \"a\": 1, // one\n  /* b */ \"b\": /* two */ 2,\n}",
        Some("// top\n{\"a\":1,// one\n/* b */\"b\":/* two */2,}"),
    ),
];

#[test]
fn format_and_make_compact_change_only_spaces_without_meaning() {
    for &(name, content, formatted, compact) in LAYOUTS {
        let content = content.replace("\r\n", "\n");
        let compact = compact.unwrap_or(&content);
        let mut app = open(name, &content);
        lay_out(&mut app, "Format");
        assert_eq!(app.text(), formatted, "{name}, formatted");
        lay_out(&mut app, "Format");
        assert_eq!(app.text(), formatted, "{name}, formatted twice");
        lay_out(&mut app, "Make compact");
        assert_eq!(app.text(), compact, "{name}, compact");
        lay_out(&mut app, "Make compact");
        assert_eq!(app.text(), compact, "{name}, compact twice");
        lay_out(&mut app, "Format");
        assert_eq!(app.text(), formatted, "{name}, formatted again");
        while app.app().tab().doc.can_undo() {
            app.ctrl(Key::Z);
        }
        assert_eq!(app.text(), content, "{name}, after undo");
    }
}

#[test]
fn a_very_deep_text_does_not_grow_without_limit() {
    for (name, start, end) in [("deep.json", "[", "]"), ("deep.xml", "<a>", "</a>")] {
        let mut app = open(name, &[start.repeat(20_000), end.repeat(20_000)].concat());
        app.press_with(Modifiers::ALT | Modifiers::SHIFT, Key::F);
        app.checked();
        let text = app.text();
        assert!(
            text.lines().count() > 39_000 && text.len() < 10_000_000,
            "{name}: {}",
            text.len()
        );
    }
}

#[test]
fn format_is_one_undo_step_keeps_the_caret_in_its_word_and_the_line_ends_of_the_file() {
    let path = file("order.xml", "<order>\r\n<id>42</id><status>Issued</status></order>\r\n");
    let mut app = start_with(vec![path.clone()]);
    app.checked();
    caret_before(&mut app, "ued");
    lay_out(&mut app, "Format");
    app.type_text("|");
    let expected = "<order>\n  <id>42</id>\n  <status>Iss|ued</status>\n</order>\n";
    assert_eq!(app.text(), expected);
    assert_eq!(app.shown().trim_end(), expected.trim_end());
    app.press(Key::Backspace);
    app.ctrl(Key::S);
    app.wait("the save", |app| !app.app().is_busy());
    let saved = std::fs::read_to_string(&path).unwrap();
    assert_eq!(saved, expected.replace('|', "").replace('\n', "\r\n"));
    // One step for the "|" and its removal each, and one for Format.
    for _ in 0..3 {
        app.ctrl(Key::Z);
    }
    assert_eq!(app.text(), "<order>\n<id>42</id><status>Issued</status></order>\n");
    assert!(!app.app().tab().doc.can_undo());
}

#[test]
fn after_format_typing_goes_on_where_it_was() {
    let cases = [
        ("a.json", "{\"a\": 1|\n}", "{\n  \"a\": 1|\n}"),
        ("a.xml", "<a><b>1</b>|\n<c/></a>", "<a>\n  <b>1</b>|\n  <c/>\n</a>"),
    ];
    for (name, before, after) in cases {
        let (start, rest) = before.split_once('|').unwrap();
        let mut app = open(name, &[start, rest].concat());
        app.ctrl(Key::Home);
        for _ in start.chars() {
            app.press(Key::ArrowRight);
        }
        lay_out(&mut app, "Format");
        app.type_text("|");
        assert_eq!(app.text(), after);
    }
}

#[test]
fn a_note_with_data_can_be_formatted() {
    for (text, formatted) in [("<a><b/></a>", "<a>\n  <b/>\n</a>"), (" [1,2]", "[\n  1,\n  2\n]")] {
        let mut app = start();
        app.paste(text);
        lay_out(&mut app, "Format");
        assert_eq!(app.text(), formatted);
    }
    let mut app = start();
    app.paste("Call the council");
    app.ctrl_shift(Key::P);
    app.type_text("format");
    assert!(!app.sees("Format"), "text without data has nothing to format");
}

const OFFER: &str = "This file has very long lines. Format indents them; the file changes only when you save.";

#[test]
fn a_file_with_long_lines_offers_format_and_is_not_changed_without_it() {
    let rows = "<Row><Number>BLD-2026-0042</Number></Row>".repeat(6_000);
    let mut app = open("export.xml", &format!("<Rows>{rows}</Rows>"));
    let before = app.text();
    assert!(app.sees(OFFER));
    app.click("Format");
    app.wait("the format", |app| app.app().is_checked());
    assert!(!app.sees(OFFER));
    assert_eq!(app.text().lines().count(), 18_002);
    assert!(app.shown().contains("\n    <Number>BLD-2026-0042</Number>\n"));
    app.ctrl(Key::Z);
    assert!(app.text() == before, "undo brings the one line back");

    // The text changes while a thread formats it: both keys come in one frame, and the formatted
    // text is taken in at the start of a later one.
    let format = egui::Event::Key {
        key: Key::F,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::ALT | Modifiers::SHIFT,
    };
    let typed = egui::Event::Text(" ".into());
    app.harness.input_mut().events.extend([format, typed]);
    app.harness.step();
    let says = "The text changed in the meantime, so it was not formatted. Try again.";
    app.wait("the message", |app| app.sees(says));
    assert!(app.text() == format!(" {before}"));

    // The offer is about one file, so it does not stay beside another.
    let mut app = open("export.xml", &before);
    assert!(app.sees(OFFER));
    app.ctrl(Key::N);
    assert!(!app.sees("Format"));

    let app = open("short.xml", "<a>\n<b/></a>");
    assert!(!app.sees("Format"));
}

/// The color of the first `word` on screen.
fn color(app: &TestApp, word: &str) -> Color32 {
    fn find(shape: &Shape, word: &str) -> Option<Color32> {
        match shape {
            Shape::Vec(shapes) => shapes.iter().find_map(|s| find(s, word)),
            Shape::Text(text) => {
                let job = &text.galley.job;
                let at = egui::text::ByteIndex(job.text.find(word)?);
                let section = job.sections.iter().find(|s| s.byte_range.contains(&at));
                section.map(|s| s.format.color)
            }
            _ => None,
        }
    }
    // The tab bar can show the same word.
    let text = app.rect("Text");
    let mut shapes = app.harness.output().shapes.iter();
    let found = shapes.find_map(|s| find(&s.shape, word).filter(|_| s.shape.visual_bounding_rect().intersects(text)));
    found.unwrap_or_else(|| panic!("{word} is not on screen: {}", app.shown()))
}

#[test]
fn each_kind_of_text_has_its_colors() {
    // Words with the same color, for each color.
    let cases: [(&str, &str, &[&[&str]]); 9] = [
        // Its name has no extension.
        (".env", "# top\nname=yes", &[&["top"], &["name"], &["yes"]]),
        (
            "a.xml",
            "<!-- note --><Row id=\"seven\" by='x < 1'>words</Row><!-- last -->",
            &[&["note", "last"], &["Row"], &["id", "by"], &["seven"], &["words"]],
        ),
        (
            "a.html",
            "<p class=\"wide\">text</p><SCRIPT>let less = 1 < 2;</SCRIPT><style>",
            &[
                &["SCRIPT", "style", "p"],
                &["class"],
                &["wide"],
                &["text", "less", "let"],
            ],
        ),
        (
            "a.json",
            "{\"name\": \"value\", \"count\": 12, \"done\": true}",
            &[&["name", "count", "done"], &["value"], &["12", "true"]],
        ),
        (
            "a.sql",
            "SELECT id FROM permits -- open ones\nwhere state = 'it''s /* open */' /* two\nlines */ and n > 5",
            &[
                &["SELECT", "FROM", "where", "and"],
                &["id", "permits", "state"],
                &["open ones", "two", "lines"],
                &["it''s /*"],
            ],
        ),
        (
            "a.yaml",
            "# top\nserver:\n  - port: 80 # http\n    name: don't # stop\n    url: http://a#b",
            &[
                &["top", "http\n", "stop"],
                &["server", "port", "name", "url"],
                &["80"],
                &["don't", "http://a#b"],
            ],
        ),
        (
            "a.ini",
            "; top\n[section]\nname = \"value\"\nother=yes",
            &[&["top"], &["section"], &["name", "other"], &["value"], &["yes"]],
        ),
        (
            "a.log",
            "2026-12-26 07:15:02,120 ERROR no error here\n07:15 [warn] one\n07:16 WARN two\nINFO 1234",
            &[
                &["2026-12-26", "07:15:02,120", "07:16"],
                &["ERROR"],
                &["no error", "1234"],
                &["warn", "WARN"],
                &["INFO"],
            ],
        ),
        (
            "a.py",
            "def run(a):  # start\n    \"\"\"one\n    two\"\"\"\n    return 'three'",
            &[&["def", "return"], &["start"], &["one", "two", "three"], &["run"]],
        ),
    ];
    for (name, content, colors) in cases {
        let mut app = open(name, content);
        for theme in ["Use the dark theme", "Use the light theme"] {
            app.command(theme);
            let mut seen = Vec::new();
            for words in colors {
                let first = color(&app, words[0].trim_end());
                for word in *words {
                    assert_eq!(color(&app, word.trim_end()), first, "{name}: {word}, {theme}");
                }
                assert!(
                    !seen.contains(&first),
                    "{name}: {} looks like others, {theme}",
                    words[0]
                );
                seen.push(first);
            }
        }
    }
}

#[test]
fn colors_follow_what_is_typed_far_above() {
    let rows: String = (0..20_000).map(|i| format!("<row>number {i}</row>\n")).collect();
    let mut app = open("large.xml", &format!("<rows>\n{rows}</rows>"));
    let end = |app: &mut TestApp| {
        app.ctrl(Key::End);
        color(app, "rows")
    };
    let tag = end(&mut app);
    app.ctrl(Key::Home);
    app.type_text("<!--");
    app.ctrl(Key::End);
    app.wait("the color of a comment", |app| color(app, "rows") != tag);
    app.ctrl(Key::Home);
    app.type_text("<a/>");
    let comment = color(&app, "number");
    assert_ne!(comment, tag);
    app.ctrl(Key::Z);
    app.ctrl(Key::Z);
    app.ctrl(Key::End);
    app.wait("the color of a tag", |app| color(app, "rows") == tag);
}

#[test]
fn colors_follow_a_comment_that_starts_or_ends_above() {
    // Short enough to be read at once, with several marks in it.
    let rows: String = (0..200).map(|i| format!("select col{i} from t;\n")).collect();
    let mut app = open("rows.sql", &rows);
    let last = |app: &mut TestApp| {
        app.ctrl(Key::End);
        color(app, "col199")
    };
    let plain = last(&mut app);
    app.ctrl(Key::Home);
    app.type_text("/* ");
    let comment = last(&mut app);
    assert_ne!(comment, plain);
    app.ctrl(Key::Home);
    app.type_text("/**/");
    assert_eq!(last(&mut app), comment);
    app.ctrl(Key::Home);
    app.type_text("/* */ select 1; --");
    assert_eq!(last(&mut app), plain);
}

#[test]
fn the_tag_or_bracket_that_belongs_to_the_one_at_the_caret_is_marked() {
    // The text, with "|" for the caret, and what is marked.
    let cases = [
        ("a.xml", "<a><b| x=\"1\"><b/></b></a>", vec!["b@4", "b@18"]),
        ("a.xml", "<a><b x=\"1\"><b/></b|></a>", vec!["b@4", "b@18"]),
        ("a.xml", "<a>te|xt</a>", vec![]),
        ("a.xml", "<a><b/|></a>", vec![]),
        ("a.html", "|<P>a</p>", vec!["P@1", "p@6"]),
        ("a.json", "[[1]|, {}]", vec!["[@1", "]@3"]),
        ("a.json", "{\"é}\": |[2]}", vec!["[@7", "]@9"]),
        ("a.sql", "select |(')' + (1))", vec!["(@7", ")@17"]),
        ("a.html", "<ul><li>a<li>b</ul|>", vec!["ul@1", "ul@16"]),
    ];
    for (name, text, expected) in cases {
        let plain = text.replace('|', "");
        let mut app = open(name, &plain);
        caret_before(&mut app, &plain.clone()[text.find('|').unwrap()..]);
        let marks = app.app().tab().view.marks(Layer::Pair).to_vec();
        let text_of = |range: &std::ops::Range<usize>| -> String {
            let marked: String = plain.chars().skip(range.start).take(range.len()).collect();
            format!("{marked}@{}", range.start)
        };
        let marked: Vec<String> = marks.iter().map(|(range, _)| text_of(range)).collect();
        assert_eq!(marked, expected, "{text}");
    }
}

#[test]
fn a_long_line_of_xml_breaks_before_a_tag() {
    let rows = "<Row><Number>BLD-2026-0042</Number><Note>two words</Note></Row>".repeat(200);
    let mut app = open("export.xml", &rows);
    app.ctrl(Key::Home);
    let mut before = 0;
    for _ in 0..12 {
        app.press(Key::ArrowDown);
        app.press(Key::Home);
        let at = app.app().tab().doc.selection().head;
        assert!(at > before, "Down goes to the next row");
        let rest = &rows[at..];
        assert!(
            rest.starts_with('<') || rows[..at].ends_with(' '),
            "a row starts with {:?}",
            &rest[..20]
        );
        before = at;
    }
    // The caret passes over the row breaks one character at a time.
    app.press(Key::ArrowLeft);
    assert_eq!(app.app().tab().doc.selection().head, before - 1);
    app.press(Key::ArrowRight);
    assert_eq!(app.app().tab().doc.selection().head, before);
}
