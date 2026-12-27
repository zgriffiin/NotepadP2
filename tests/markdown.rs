//! Reading Markdown in the formatted view: what shows, how the caret goes over what does not,
//! check boxes, links, and the change between the formatted text and its source.

mod common;

use common::{TestApp, file, start, start_with};
use egui::{Key, Modifiers, Pos2, vec2};
use notepadp2::doc::Selection;
use notepadp2::present::Kind;
use std::ffi::OsStr;
use std::sync::Mutex;

fn open(source: &str) -> TestApp {
    start_with(vec![file("text.md", source)])
}

/// Puts the caret in the text, and returns where that is on screen.
fn place(app: &mut TestApp, at: usize) -> Pos2 {
    app.app_mut().tab_mut().doc.select(Selection::caret(at));
    app.settle();
    let ime = app.harness.output().platform_output.ime;
    ime.expect("the caret is on screen").cursor_rect.center()
}

fn caret(app: &TestApp) -> usize {
    app.app().tab().doc.selection().head
}

#[test]
fn each_part_of_markdown_shows_as_a_reader_expects() {
    let cases = [
        // Headings
        ("# One #\n###### Six\n#no", "One\nSix\n#no"),
        ("Title\n===\n\nPart\n---", "Title\n\n\nPart\n"),
        // Text
        ("**a** __b__ *c* _d_ ~~e~~ ***f***", "a b c d e f"),
        ("a**b**c snake_case_name 2 * 3 * 4", "abc snake_case_name 2 * 3 * 4"),
        ("**not closed and *this", "**not closed and *this"),
        ("`a*b*` ``c`d`` \\*e\\*", "a*b* c`d *e*"),
        (
            "[a](b.md) ![cat](c.png) <https://d.org> https://e.org",
            "a cat https://d.org https://e.org",
        ),
        ("[https://a.org](https://b.org) c", "https://a.org c"),
        (
            "[name][ref] [other]\n\n[ref]: https://a.org",
            "name [other]\n\n[ref]: https://a.org",
        ),
        // Lists
        ("- a\n* b\n+ c", "• a\n• b\n• c"),
        ("7. a\n7. b\n\n1) c", "7. a\n8. b\n\n1) c"),
        ("- [ ] a\n- [x] b\n- [X] c", "☐ a\n☑ b\n☑ c"),
        ("- a\n  - b\n    more", "• a\n• b\nmore"),
        ("-\n1.\n#", "-\n1.\n#"),
        // Blocks
        ("> a\n> > b\nc", "a\nb\nc"),
        ("a\n\n---\n\nb", "a\n\n———\n\nb"),
        ("```rust\nlet a = *b*;\n```\nend", "rust\nlet a = *b*;\n\nend"),
        ("```\nnot closed", "```\nnot closed"),
        ("a\n\n    code *x*", "a\n\ncode *x*"),
        ("| a | *b* |\n|--|:-:|\n| c\\|d | |\n| e |", "a\tb\n\nc|d\t\ne"),
        ("a | b\nnot a table", "a | b\nnot a table"),
        // What this view does not know shows as its source.
        (
            "<b>x</b> [^1]\n\n<div>\n*y*\n</div>",
            "<b>x</b> [^1]\n\n<div>\n*y*\n</div>",
        ),
        ("---\ntitle: a\n---\nb", "\ntitle: a\n\nb"),
        ("---\nno end\n\nb", "———\nno end\n\nb"),
        ("---\n\n# T\n\n---\n\nend", "———\n\nT\n\n———\n\nend"),
        ("see <12:30> now", "see <12:30> now"),
        ("<Premise> a\n\n# T\n\n**b**", "<Premise> a\n\nT\n\nb"),
        ("<h1-title> foo **b**", "<h1-title> foo b"),
        ("| a | b |\n|--|--|\n| `x\\|y` | z |", "a\tb\n\nx|y\tz"),
        (
            "[Al]: We should **move** it\n\nAsk [Al]",
            "[Al]: We should move it\n\nAsk [Al]",
        ),
        // A backslash shows, unless it takes the meaning from a sign that would have one.
        ("\\\\server\\share\\", "\\\\server\\share\\"),
        ("C:\\Users\\dave_a\\.ssh\\my_file", "C:\\Users\\dave_a\\.ssh\\my_file"),
        ("C:\\temp\\\nnext", "C:\\temp\\\nnext"),
        ("\\# a\n\n1\\. b\n\n\\*c\\* \\[d](e)", "# a\n\n1. b\n\n*c* [d](e)"),
    ];
    for (source, shown) in cases {
        let app = open(source);
        assert_eq!(app.shown(), shown, "{source:?}");
    }
}

#[test]
fn a_varied_file_scrolls_from_start_to_end_and_saves_with_the_same_bytes() {
    let source = include_bytes!("files/guide.md");
    let path = file("guide.md", source);
    let mut app = start_with(vec![path.clone()]);
    let mut seen = String::new();
    for _ in 0..12 {
        seen += &app.shown();
        app.press(Key::PageDown);
    }
    for text in [
        "Permit intake guide",
        "moves from application to final inspection",
        "fee schedule online, or write to permits@example.org. The old form BP-12",
        "• The parcel number is",
        "☑ Assign a plan reviewer",
        "2. Choose the permit type.",
        "Note: A permit",
        "Residential\t$180.00\t5 days\tIncludes one inspection",
        "WHERE status = 'Open'",
        "Ctrl*Shift to select. A footnote[^1] and <kbd>Enter</kbd>",
        "Ask the front desk.",
    ] {
        assert!(seen.contains(text), "{text:?} never showed in {seen}");
    }
    // Every line can be reached and left, and a change that is undone leaves nothing behind.
    app.ctrl(Key::Home);
    for _ in 0..200 {
        app.press(Key::ArrowDown);
    }
    assert_eq!(caret(&app), app.text().chars().count());
    app.type_text("x");
    app.ctrl(Key::Z);
    app.type_text(" ");
    app.press(Key::Backspace);
    app.ctrl(Key::S);
    app.wait("the file to be saved", |app| {
        !app.app().is_busy() && !app.app().tab().doc.is_modified()
    });
    assert_eq!(std::fs::read_to_string(&path).unwrap(), str::from_utf8(source).unwrap());
}

/// Lines without an empty line between them are one paragraph, as when a list of names or a log
/// is in a Markdown file.
#[test]
fn a_paragraph_of_many_lines_scrolls_and_is_edited() {
    let lines: Vec<String> = (0..700).map(|i| format!("Line {i} is **bold**")).collect();
    let mut app = open(&lines.join("\n"));
    for keys in [[Key::End, Key::PageUp], [Key::Home, Key::PageDown]] {
        app.ctrl(keys[0]);
        for _ in 0..30 {
            app.press(keys[1]);
            let shown = app.shown();
            assert!(
                shown.lines().all(|l| l.starts_with("Line ") && l.ends_with(" is bold")),
                "{shown}"
            );
        }
    }
    app.ctrl(Key::End);
    app.type_text("er");
    app.press(Key::Home);
    app.press(Key::Backspace);
    let end = "Line 698 is **bold**Line 699 is **bold**er";
    assert!(app.text().ends_with(end), "{}", &app.text()[app.text().len() - 60..]);
}

#[test]
fn a_change_changes_nothing_else_in_the_file() {
    let source = String::from_utf8(include_bytes!("files/guide.md").to_vec()).unwrap();
    let mut app = open(&source);
    let at = source[..source.find("welcome letter").unwrap()].chars().count();
    place(&mut app, at + 7);
    app.type_text("!");
    assert_eq!(app.text(), source.replace("*welcome letter*", "*welcome! letter*"));
}

#[test]
fn the_caret_goes_over_signs_as_if_they_were_not_there() {
    let mut app = open("a **b** c\n\n- [x](y.md) z\n\n| a | b |\n|---|---|\n| c | d |");
    // From the start of the text to its end, a place for each shown character and no more.
    let mut places = vec![caret(&app)];
    loop {
        app.press(Key::ArrowRight);
        if places.last() == Some(&caret(&app)) {
            break;
        }
        places.push(caret(&app));
    }
    // The space between two blocks is not a place for the caret.
    let shown = "a b c\nx z\na\tb\nc\td";
    assert_eq!(places.len(), shown.chars().count() + 1, "{places:?}");
    for _ in 1..places.len() {
        assert_ne!(caret(&app), 0);
        app.press(Key::ArrowLeft);
    }
    assert_eq!(caret(&app), 0);
    let steps: [(Key, &str); 4] = [
        (Key::End, "a **b** c|"),
        (Key::Home, "|a **b** c"),
        (Key::ArrowDown, "a **b** c\n\n- [|x](y.md)"),
        (Key::End, "a **b** c\n\n- [x](y.md) z|"),
    ];
    for (key, before) in steps {
        app.press(key);
        assert_eq!(caret(&app), before.find('|').unwrap(), "{key:?}");
    }
}

#[test]
fn copied_text_has_signs_only_when_it_is_more_than_one_piece() {
    for (source, range, copied) in [
        ("a **bold word** b", 9..13, "word"),
        ("a **bold word** b", 0..8, "a **bold**"),
        ("see [the site](https://a.org)", 5..13, "the site"),
        ("- one\n- two", 2..11, "- one\r\n- two"),
        ("- one\n- two", 3..11, "ne\r\n- two"),
        ("> - one\n> - two", 4..15, "- one\r\n- two"),
        // From before the first sign on, each sign is there once.
        ("> - one\n> - two", 0..15, "> - one\r\n> - two"),
        ("- one\n- two", 0..11, "- one\r\n- two"),
        ("1. a\n2. b", 0..9, "1. a\r\n2. b"),
        ("- [ ] a\n\nb", 0..10, "- [ ] a\r\n\r\nb"),
        ("# Head\n\ntext", 0..12, "# Head\r\n\r\ntext"),
    ] {
        let mut app = open(source);
        let selection = Selection::new(range.start, range.end);
        app.app_mut().tab_mut().doc.select(selection);
        app.settle();
        assert_eq!(app.copy().as_deref(), Some(copied), "{source:?}");
    }
}

#[test]
fn a_click_on_a_check_box_checks_it() {
    let mut app = open("- [ ] first\n- [x] second");
    let at = place(&mut app, 6);
    app.click_at(at - vec2(14.0, 0.0), Modifiers::NONE);
    app.settle();
    assert_eq!(app.text(), "- [x] first\n- [x] second");
    app.click_at(at - vec2(14.0, 0.0), Modifiers::NONE);
    app.settle();
    assert_eq!(app.text(), "- [ ] first\n- [x] second");
    // A click on the text only places the caret.
    app.click_at(at + vec2(10.0, 0.0), Modifiers::NONE);
    assert_eq!(app.text(), "- [ ] first\n- [x] second");
}

/// What links opened outside of the app.
static OPENED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn note_opened(address: &OsStr) {
    OPENED.lock().unwrap().push(address.to_string_lossy().into_owned());
}

#[test]
fn a_link_opens_with_ctrl_and_only_what_is_safe() {
    let path = file("text.md", "");
    let folder = path.parent().unwrap();
    std::fs::write(folder.join("other page.md"), "# Other").unwrap();
    std::fs::write(folder.join("plan.pdf"), "").unwrap();
    std::fs::write(folder.join("Permit #12.pdf"), "").unwrap();
    std::fs::write(folder.join("#7.pdf"), "").unwrap();
    std::fs::write(folder.join("run.bat"), "echo hello").unwrap();
    std::fs::create_dir(folder.join("Handbook")).unwrap();
    std::fs::write(folder.join("Handbook.bat"), "echo hello").unwrap();
    let opened = |app: &mut TestApp| {
        app.wait("the link to be followed", |app| !app.app().is_busy());
        std::mem::take(&mut *OPENED.lock().unwrap())
    };
    let pdf = folder.join("plan.pdf").display().to_string();
    let number = folder.join("#7.pdf").display().to_string();
    let permit = folder.join("Permit #12.pdf").display().to_string();
    let no_link = "This link doesn't lead to a web page, an e-mail address or a file.";
    let far = "A link doesn't open a file on another computer. Open the file from Windows Explorer.";
    let missing = format!(
        "Couldn't open {}. There is no such file.",
        folder.join("no.md").display()
    );
    // With the sign at its end, Windows does not take it for `Handbook.bat`.
    let handbook = folder.join("Handbook").display().to_string() + "\\";
    let gone = missing.replace("no.md", "gone.pdf");
    let next = missing.replace("no.md", "Permit #13.pdf");
    let cases: [(&str, &[&str], &str); 21] = [
        ("Handbook", &[&handbook], ""),
        ("./Handbook", &[&handbook], ""),
        ("Handbook/.", &[&handbook], ""),
        ("Handbook//", &[&handbook], ""),
        ("Handbook/sub/..", &[&handbook], ""),
        (".%5CHandbook%5C%5C", &[&handbook], ""),
        ("https://example.org/a?b=c", &["https://example.org/a?b=c"], ""),
        ("mailto:clerk@example.org", &["mailto:clerk@example.org"], ""),
        ("plan.pdf#page=2", &[&pdf], ""),
        ("<Permit #12.pdf>", &[&permit], ""),
        ("<#7.pdf>", &[&number], ""),
        ("no.md", &[], &missing),
        ("gone.pdf#/../plan.pdf", &[], &gone),
        ("<Permit #13.pdf>", &[], &next),
        ("javascript:alert(1)", &[], no_link),
        ("ms-settings:display", &[], no_link),
        ("file://server/share/a.pdf", &[], far),
        ("//server/share/a.pdf", &[], far),
        ("\\\\\\\\server\\\\share\\\\a.pdf", &[], far),
        ("%5C%5Cserver/share/a.pdf", &[], far),
        ("#a-heading", &[], no_link),
    ];
    for (address, outside, message) in cases {
        std::fs::write(&path, format!("[here]({address}) it is")).unwrap();
        let mut app = start_with(vec![path.clone()]);
        app.app_mut().set_show(note_opened);
        let at = place(&mut app, 3);
        app.click_at(at, Modifiers::NONE);
        app.settle();
        assert_eq!(opened(&mut app), [""; 0], "a plain click on {address}");
        app.click_at(at, Modifiers::COMMAND);
        app.settle();
        assert_eq!(opened(&mut app), outside, "{address}");
        assert!(message.is_empty() || app.sees(message), "{address}: {:?}", app.labels());
        app.press_with(Modifiers::ALT, Key::Enter);
        assert_eq!(opened(&mut app), outside, "{address} with the keyboard");
        assert_eq!(app.tabs().len(), 1);
    }
    // Other files open here, so a link never starts a program.
    for (address, text) in [("other%20page.md", "# Other"), ("./run.bat", "echo hello")] {
        std::fs::write(&path, format!("[here]({address})")).unwrap();
        let mut app = start_with(vec![path.clone()]);
        app.app_mut().set_show(note_opened);
        let at = place(&mut app, 3);
        app.click_at(at, Modifiers::COMMAND);
        app.wait("the file to open", |app| app.tabs().len() == 2);
        assert_eq!(app.text(), text);
        assert_eq!(opened(&mut app), [""; 0]);
    }
}

/// The name of a user before an address can look like another site.
#[test]
fn the_hint_of_a_link_says_where_it_goes() {
    let long = "0".repeat(400);
    for (address, hint) in [
        (
            "https://bank.com/a",
            "https://bank.com/a\nCtrl+click to open".to_owned(),
        ),
        (
            "https://bank.com/a@b",
            "https://bank.com/a@b\nCtrl+click to open".to_owned(),
        ),
        (
            "https://bank.com@evil.org/x",
            "https://bank.com@evil.org/x\nThis opens evil.org\nCtrl+click to open".to_owned(),
        ),
        (
            "https:///bank.com@evil.org",
            "https:///bank.com@evil.org\nThis opens evil.org\nCtrl+click to open".to_owned(),
        ),
        (
            &format!("https://bank.com:{long}@evil.org/x"),
            format!(
                "https://bank.com:{}…\nThis opens evil.org\nCtrl+click to open",
                &long[..283]
            ),
        ),
    ] {
        let mut app = start_with(vec![file("text.md", format!("[here]({address}) it is"))]);
        let at = place(&mut app, 3);
        app.harness.hover_at(at);
        app.wait("the hint", |app| app.sees(&hint));
    }
}

#[test]
fn the_source_shows_until_the_file_is_closed() {
    let source = "# Title\n\nSome **bold** text";
    let path = file("text.md", source);
    let mut app = start_with(vec![path.clone()]);
    assert_eq!(app.shown(), "Title\n\nSome bold text");
    app.command("Show Markdown source");
    assert_eq!(app.shown(), source);
    // Signs are text here, and format commands are for the formatted text.
    app.ctrl(Key::End);
    app.type_text(" *");
    assert_eq!(app.shown(), format!("{source} *"));
    app.ctrl(Key::B);
    assert_eq!(app.text(), format!("{source} *"));
    app.press(Key::Backspace);
    app.press(Key::Backspace);
    app.ctrl(Key::S);
    app.wait("the file to be saved", |app| !app.app().is_busy());
    app.ctrl_shift(Key::M);
    assert_eq!(app.shown(), "Title\n\nSome bold text");
    app.ctrl_shift(Key::M);
    assert_eq!(app.shown(), source);
    app.ctrl(Key::W);
    app.app_mut().open(vec![path]);
    app.wait("the file to open", |app| !app.app().is_busy() && app.text() == source);
    assert_eq!(app.shown(), "Title\n\nSome bold text");
}

#[test]
fn a_note_shows_as_markdown_when_asked() {
    let mut app = start();
    app.type_text("# Title");
    assert_eq!(app.shown(), "# Title");
    app.command("Show as Markdown");
    assert_eq!(app.app().tab().kind, Kind::Markdown);
    assert_eq!(app.shown(), "Title");
    app.command("Show as plain text");
    assert_eq!(app.shown(), "# Title");
}

#[test]
fn markdown_commands_are_only_there_for_markdown() {
    let mut app = start_with(vec![file("text.txt", "a **b**")]);
    assert_eq!(app.shown(), "a **b**");
    let offers = |app: &mut TestApp, name: &str| {
        app.ctrl_shift(Key::P);
        app.type_text(name);
        let is_there = app.sees(name);
        app.press(Key::Escape);
        is_there
    };
    let names = [
        "Bold",
        "Heading 1",
        "Checklist",
        "Insert or change link",
        "Show Markdown source",
    ];
    for name in names {
        assert!(!offers(&mut app, name), "{name} in a text file");
    }
    app.app_mut().open(vec![file("text.md", "a **b**")]);
    app.wait("the file to open", |app| app.shown() == "a b");
    for name in names {
        assert!(offers(&mut app, name), "{name} in a Markdown file");
    }
    assert!(!offers(&mut app, "Open link"));
}

#[test]
fn a_file_that_is_read_only_cannot_be_edited_here_either() {
    // The file ends in the middle of a character.
    let source = b"# Plan\n\n- [ ] **task**\n- two\n\n[site](https://a.org) caf\xC3\xA9 caf\xC3";
    let path = file("damaged.md", source);
    let mut app = start_with(vec![path]);
    let before = app.text();
    assert!(app.app().tab().doc.read_only);
    assert!(app.shown().starts_with("Plan\n\n☐ task\n• two"), "{}", app.shown());
    let at = place(&mut app, before.find("**task").unwrap());
    app.click_at(at - vec2(14.0, 0.0), Modifiers::NONE);
    app.press_with(Modifiers::COMMAND, Key::Enter);
    for at in [2, 16, 20] {
        app.app_mut().tab_mut().doc.select(Selection::new(at, at + 3));
        for key in [Key::B, Key::Num2, Key::X, Key::V] {
            app.ctrl(key);
        }
        for key in [Key::Enter, Key::Tab, Key::Backspace, Key::Delete] {
            app.press(key);
        }
        app.type_text("new");
        app.paste("- two\nlines");
    }
    assert_eq!(app.text(), before);
    app.press(Key::F1);
    app.type_text("markdown");
    assert!(app.sees("Show Markdown source"));
    assert!(!app.sees("Insert or change link"));
}

#[test]
fn a_change_by_another_program_keeps_the_place_in_the_formatted_text() {
    let part = |i: usize| {
        format!("## Part {i}\n\nSome **bold {i}** text\n\n- [ ] task {i}\n\n| a | b |\n|---|---|\n| {i} | c |\n\n")
    };
    let parts: Vec<String> = (0..80).map(part).collect();
    let path = file("plan.md", parts.concat());
    let mut app = start_with(vec![path.clone()]);
    let at = app.text().find("bold 60").unwrap();
    app.app_mut().tab_mut().doc.select(Selection::caret(at - 1));
    app.press(Key::ArrowRight);
    let on_screen = place(&mut app, at);
    // Another program ticks a box, adds a list near the start, and code at the end.
    let mut new = parts.clone();
    new[2] = new[2].replace("[ ]", "[x]");
    new.insert(1, "- added **one**\n- added two\n\n".into());
    new.push("```\ncode\n```\n".into());
    std::fs::write(&path, new.concat()).unwrap();
    app.wait("the new text", |app| app.text() == new.concat());
    app.settle();
    let ime = app.harness.output().platform_output.ime;
    assert_eq!(ime.expect("the caret is on screen").cursor_rect.center(), on_screen);
    app.type_text("very ");
    assert!(app.text().contains("Some **very bold 60** text"));
    assert!(app.shown().contains("Some very bold 60 text"), "{}", app.shown());
    app.ctrl(Key::Home);
    assert!(app.shown().contains("• added one\n• added two"), "{}", app.shown());
    assert!(app.shown().contains("☑ task 2"), "{}", app.shown());
}
