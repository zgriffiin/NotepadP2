//! Printing, with the dialog and the printer of `common::printer`. The last test, run by hand,
//! writes PDF files to look at.

mod common;

use common::printer::{Answer, Wrong, all_rows, answer, check, letter, print, rows, text};
use common::{TestApp, file, folder, note, open, start, start_in, start_with};
use egui::{Key, Modifiers, Rect, pos2};
use egui_kittest::kittest::{NodeT, Queryable};
use notepadp2::print::{Choice, GdiPrinter, Ink, Paper, Which};
use std::sync::mpsc::channel;

fn is_told(app: &TestApp, text: &str) -> bool {
    app.labels().iter().any(|label| label == text)
}

#[test]
fn a_file_prints_as_text_dark_on_white_with_page_numbers() {
    let lines: Vec<String> = (1..=200)
        .map(|i| format!("UPDATE fees SET amount = {i}; -- \tline {i}"))
        .collect();
    let content = lines.join("\r\n") + "\r\n\r\n\r\n";
    let path = file("fees.sql", &content);
    let mut app = start_with(vec![path.clone()]);
    app.command("Use the dark theme");
    let pages = print(&mut app, Answer::default());
    assert!(is_told(
        &app,
        &format!("Sent fees.sql to the printer: {} pages.", pages.len())
    ));
    check(&pages, letter());
    assert_eq!(text(&pages), lines.join("\n").replace('\t', " "));
    assert_eq!(pages.len(), 4, "about 57 rows on a page, and no empty page at the end");
    for (index, page) in pages.iter().enumerate() {
        let foot = all_rows(page).split_off(rows(page).len());
        assert_eq!(foot, [format!("Page {}", index + 1)]);
    }
    let fonts = pages.iter().flat_map(|p| &p.inks).filter_map(|ink| match ink {
        Ink::Text(text) => Some(text.font.family.clone()),
        _ => None,
    });
    let fixed = fonts.filter(|family| *family == egui::FontFamily::Monospace).count();
    assert_eq!(fixed, 200, "each line is one text in the fixed-width font");
    assert_eq!(std::fs::read_to_string(path).unwrap(), content);
    assert!(!app.app().tab().doc.is_modified());
}

/// Prints, and returns the text, where it ends on the first page, and the foot of each page.
fn print_with_foot(app: &mut TestApp) -> (Vec<String>, f32, Vec<Vec<String>>) {
    let pages = print(app, Answer::default());
    check(&pages, letter());
    let is_text = |row: &String| row.starts_with("Line");
    let (text, foot): (Vec<_>, Vec<_>) = pages
        .iter()
        .map(|page| all_rows(page).into_iter().partition::<Vec<_>, _>(is_text))
        .unzip();
    let ends = pages[0].inks.iter().filter_map(|ink| match ink {
        Ink::Text(text) if text.text.starts_with("Line") => Some(text.at.y),
        _ => None,
    });
    (text.concat(), ends.fold(0.0, f32::max), foot)
}

#[test]
fn the_foot_of_the_page_is_as_chosen_in_the_settings() {
    let lines: Vec<String> = (1..=70).map(|i| format!("Line {i}")).collect();
    let path = file("fees.txt", lines.join("\n"));
    let data = folder();
    // Settings from before the footer could be chosen.
    std::fs::write(data.join("settings.json"), r#"{"wrap": false}"#).unwrap();
    // Each choice is made in the run before.
    let cases = [
        ("Page only", vec![vec!["Page 1"], vec!["Page 2"]]),
        (
            "File name and page",
            vec![vec!["fees.txt", "Page 1"], vec!["fees.txt", "Page 2"]],
        ),
        ("None", vec![vec![], vec![]]),
        ("Page only", vec![vec!["Page 1"], vec!["Page 2"]]),
    ];
    let mut ends = Vec::new();
    for (index, (choice, expected)) in cases.iter().enumerate() {
        let mut app = start_in(Some(data.clone()), vec![path.clone()]);
        assert!(!app.app().settings.wrap, "the other settings stay");
        app.ctrl(Key::Comma);
        let label = format!("Print footer: {choice}");
        let chosen = app.harness.get_by_label(&label).accesskit_node().toggled();
        assert_eq!(chosen, Some(egui::accesskit::Toggled::True), "{choice}");
        app.press(Key::Escape);
        let (text, end, foot) = print_with_foot(&mut app);
        assert_eq!(text, lines, "{choice}");
        assert_eq!(foot, *expected, "{choice}");
        ends.push(end);
        app.ctrl(Key::Comma);
        app.click(&format!("Print footer: {}", cases[(index + 1) % 4].0));
    }
    assert!(
        ends[2] > ends[0] + 10.0,
        "without a foot, its room is for the text: {ends:?}"
    );
    assert!(ends[2] < letter().sheet.bottom() - 50.0, "the margin stays: {ends:?}");
    assert!(ends[1] == ends[0] && ends[3] == ends[0], "{ends:?}");
}

#[test]
fn the_commands_box_finds_the_settings_of_the_footer() {
    for words in ["footer", "page number"] {
        let mut app = start();
        app.press(Key::F1);
        app.type_text(words);
        app.press(Key::Enter);
        assert!(app.sees("Print footer: Page only"), "{words}");
    }
}

#[test]
fn a_very_long_line_wraps_at_the_page_and_loses_nothing() {
    let item = |i: usize| format!("<Permit><Number>BLD-{i:06}</Number></Permit>");
    let xml: String = (0..6000).map(item).collect();
    let words = "a".repeat(3000);
    let cases = [("export.xml", format!("<All>{xml}</All>")), ("word.txt", words)];
    let small = Rect::from_min_max(pos2(0.0, 0.0), pos2(150.0, 100.0));
    for (name, content) in cases {
        for sheet in [letter().sheet, small] {
            let paper = Paper {
                sheet,
                printable: sheet.shrink(4.0),
            };
            if sheet == small && name == "export.xml" {
                continue;
            }
            let mut app = start_with(vec![file(name, &content)]);
            let answer = Answer {
                paper,
                ..Answer::default()
            };
            let pages = print(&mut app, answer);
            let printed: String = pages.iter().flat_map(rows).collect();
            assert!(printed == content, "{name}: {} of {}", printed.len(), content.len());
            if sheet != small {
                check(&pages, paper);
            }
        }
    }
}

#[test]
fn collapsed_sections_print_in_full() {
    let mut app = open("order.json", "{\n  \"items\": [\n    1,\n    2\n  ]\n}");
    app.command("Collapse all sections");
    assert!(!app.shown().contains("1,"), "{}", app.shown());
    let pages = print(&mut app, Answer::default());
    assert_eq!(text(&pages), app.text());
}

const MARKDOWN: &str = "\
# Permit *intake* guide

Bring the **signed** form, see [fees](https://example.org/fees).
Second line with `BP-14` and ~~BP-12~~.

- First item
  - Inner item
- [x] Done
- [ ] Open

3. Third

> A quote

| Type | Fee |
| --- | ---: |
| Residential | $180.00 |

```sql
SELECT * FROM permits
  WHERE a = b * c;
```

End
";

#[test]
fn markdown_prints_formatted_unless_its_source_shows() {
    let mut app = start_with(vec![file("guide.md", MARKDOWN)]);
    let pages = print(&mut app, Answer::default());
    check(&pages, letter());
    let expected = "\
Permit intake guide
Bring the signed form, see fees.
Second line with BP-14 and BP-12.
First item
Inner item
Done
Open
3. Third
A quote
Type Fee
Residential $180.00
sql
SELECT * FROM permits
  WHERE a = b * c;
End";
    let shown = text(&pages);
    // The columns of the table are far apart.
    let shown = shown
        .replace("Type\nFee", "Type Fee")
        .replace("Residential\n$", "Residential $");
    assert_eq!(shown, expected);
    let size = |start: &str| {
        let texts = pages[0].inks.iter().filter_map(|ink| match ink {
            Ink::Text(text) => Some(text),
            _ => None,
        });
        texts.into_iter().find(|t| t.text.starts_with(start)).unwrap().font.size
    };
    assert!(size("Permit") > 1.5 * size("Bring"));
    // The box of the code, the bar of the quote, the lines of the table, what is behind `BP-14`,
    // the line under the link and the one through the old form.
    let boxes = pages[0]
        .inks
        .iter()
        .filter(|ink| matches!(ink, Ink::Rect { .. }))
        .count();
    assert!(boxes >= 10, "{boxes}");
    let bullets = pages[0]
        .inks
        .iter()
        .filter(|ink| matches!(ink, Ink::Circle { .. }))
        .count();
    assert_eq!(bullets, 2);

    app.command("Show Markdown source");
    let pages = print(&mut app, Answer::default());
    let source: Vec<&str> = MARKDOWN.lines().filter(|line| !line.is_empty()).collect();
    assert_eq!(text(&pages), source.join("\n"));
}

/// Selects from the first `from` to the end of the next `to`.
fn select(app: &mut TestApp, from: &str, to: &str) {
    let text = app.text();
    let start = text.find(from).unwrap();
    let end = start + text[start..].find(to).unwrap() + to.len();
    let chars = |byte: usize| text[..byte].chars().count();
    let selection = notepadp2::doc::Selection::new(chars(start), chars(end));
    app.app_mut().tab_mut().doc.select(selection);
    app.settle();
}

#[test]
fn only_the_selection_prints_when_the_user_chooses_that() {
    let guide = include_str!("files/guide.md");
    // The name of the file, its text, the selection, and what prints.
    let cases = [
        ("notes.txt", "one two\nthree\nfour", "two", "fo", "two\nthree\nfo"),
        ("a.md", MARKDOWN, "First", "Done", "First item\nInner item\nDone"),
        ("b.md", MARKDOWN, "signed", "Second", "signed form, see fees.\nSecond"),
        // Signs in code stay signs, also when only a part of the code is selected.
        (
            "c.md",
            MARKDOWN,
            "SELECT *",
            "* c",
            "SELECT * FROM permits\n  WHERE a = b * c",
        ),
        ("d.md", guide, "Photos", "hall", "Photos\nThe new counter at city hall"),
    ];
    for (name, content, from, to, expected) in cases {
        let mut app = start_with(vec![file(name, content)]);
        select(&mut app, from, to);
        let answer = Answer {
            which: Which::Selection,
            ..Answer::default()
        };
        assert_eq!(text(&print(&mut app, answer)), expected, "{name}");
        // The rest prints as well when the user does not choose the selection.
        let all = text(&print(&mut app, Answer::default()));
        assert!(all.len() > expected.len(), "{name}: {all}");
    }
    let mut app = note("words");
    for selected in [false, true] {
        let tray = answer(&mut app, Answer::default());
        app.command("Print…");
        app.wait("the page", |app| !app.app().is_printing());
        assert_eq!(tray.lock().unwrap().has_selection, selected);
        app.press_with(Modifiers::SHIFT, Key::End);
    }
}

#[test]
fn the_chosen_pages_and_copies_print() {
    let content: String = (1..=300).map(|i| format!("line {i}\n")).collect();
    let mut app = start_with(vec![file("lines.txt", content)]);
    let count = print(&mut app, Answer::default()).len();
    assert_eq!(count, 6);
    let cases = [
        (Which::All, 2, true, vec![1, 2, 3, 4, 5, 6, 1, 2, 3, 4, 5, 6]),
        (Which::Pages(vec![2..=3]), 1, true, vec![2, 3]),
        (Which::Pages(vec![6..=6, 1..=2]), 1, true, vec![1, 2, 6]),
        (Which::Pages(vec![2..=3]), 2, false, vec![2, 2, 3, 3]),
        (Which::Pages(vec![5..=9999]), 0, true, vec![5, 6]),
    ];
    let one_side = cases.map(|(which, copies, collate, expected)| (which, copies, collate, false, expected));
    // On both sides of the paper, an empty page (0) lets the next copy start on a new sheet.
    let both_sides = [
        (Which::Pages(vec![1..=1]), 2, false, true, vec![1, 0, 1, 0]),
        (Which::All, 2, false, true, vec![1, 2, 1, 2, 3, 4, 3, 4, 5, 6, 5, 6]),
        (Which::Pages(vec![1..=3]), 2, true, true, vec![1, 2, 3, 0, 1, 2, 3, 0]),
        (Which::Pages(vec![1..=3]), 2, false, true, vec![1, 2, 1, 2, 3, 0, 3, 0]),
        (Which::Pages(vec![2..=3]), 2, false, true, vec![2, 3, 2, 3]),
        (Which::Pages(vec![1..=3]), 1, true, true, vec![1, 2, 3]),
    ];
    for (which, copies, collate, two_sided, expected) in one_side.into_iter().chain(both_sides) {
        let what = format!("{which:?}, {copies}, {collate}, {two_sided}");
        let answer = Answer {
            which,
            copies,
            collate,
            two_sided,
            ..Answer::default()
        };
        let pages = print(&mut app, answer);
        let numbers: Vec<usize> = pages.iter().map(|page| page.number).collect();
        assert_eq!(numbers, expected, "{what}");
        let of_first = pages.iter().filter(|page| page.number == expected[0]);
        assert!(
            of_first
                .map(|page| text(std::slice::from_ref(page)))
                .is_sorted_by(|a, b| a == b)
        );
    }
}

#[test]
fn what_goes_wrong_is_told_and_cancel_is_not() {
    let content: String = (1..=300).map(|i| format!("line {i}\n")).collect();
    let mut app = start_with(vec![file("lines.txt", content)]);
    let before = app.labels();
    app.app_mut().set_print_dialog(Box::new(|_| Ok(None)));
    app.ctrl(Key::P);
    assert_eq!(app.labels(), before, "cancelled");
    let far = Which::Pages(vec![9..=12]);
    let cases = [
        (Wrong::BoxCancelled, Which::All, None),
        (Wrong::NotAccepted, Which::All, Some("The printer is gone.")),
        (Wrong::SecondPage, Which::All, Some("The printer stopped taking pages.")),
        (
            Wrong::NotFinished,
            Which::All,
            Some("The printer did not finish the job."),
        ),
        (Wrong::Panics, Which::All, Some("Something went wrong in NotepadP2.")),
        (Wrong::Nothing, far, Some("The text has only 6 pages.")),
    ];
    for (wrong, which, why) in cases {
        let answer = Answer {
            which,
            wrong,
            ..Answer::default()
        };
        let tray = self::answer(&mut app, answer);
        app.ctrl(Key::P);
        app.wait("the end", |app| !app.app().is_printing());
        assert_eq!(tray.lock().unwrap().finished, 0);
        match why {
            None => assert_eq!(app.labels(), before, "cancelled"),
            Some(why) => {
                let told = format!("Couldn't print lines.txt. {why}");
                assert!(is_told(&app, &told), "{told}; {:?}", app.labels());
                app.click("Dismiss");
            }
        }
    }
    app.app_mut()
        .set_print_dialog(Box::new(|_| Err("The print dialog did not open.".into())));
    app.ctrl(Key::P);
    assert!(is_told(
        &app,
        "Couldn't print lines.txt. The print dialog did not open."
    ));
    // After all that, printing works.
    assert_eq!(print(&mut app, Answer::default()).len(), 6);
}

#[test]
fn the_window_stays_usable_while_a_text_prints() {
    let mut app = note("before");
    let (go, wait) = channel();
    let answer = Answer {
        wait: Some(wait),
        ..Answer::default()
    };
    let tray = self::answer(&mut app, answer);
    app.ctrl(Key::P);
    assert!(is_told(&app, "Printing before…"));
    app.type_text("changed ");
    assert_eq!(app.shown(), "changed before");
    app.ctrl(Key::N);
    app.type_text("another note");
    assert!(app.app().is_printing());
    go.send(()).unwrap();
    app.wait("the page", |app| !app.app().is_printing());
    assert!(is_told(&app, "Sent before to the printer: 1 page."));
    assert_eq!(text(&tray.lock().unwrap().pages), "before");
}

#[test]
fn an_empty_note_has_nothing_to_print() {
    let mut app = start();
    app.app_mut()
        .set_print_dialog(Box::new(|_| panic!("a dialog for nothing")));
    app.ctrl(Key::P);
    app.press(Key::F1);
    app.type_text("print");
    assert!(!app.sees("Print…"));
}

/// Writes PDF files to `target/pictures`: `cargo test --test print -- --ignored`. It needs
/// "Microsoft Print to PDF", which writes them without a dialog.
#[test]
#[ignore = "makes pages to look at"]
fn pdf_files() {
    let xml = "<PermitHeader><Number>BLD-2026-0042</Number><Status>Issued</Status></PermitHeader>".repeat(300);
    let signs = "Tabs:\tone\ttwo\nfi ffi flow office\nCafé, naïve, e\u{301}\n中文 ok, 日本語, 한국어\nΩ → ≤ ✓ ☐\n👷 🎉 done, 👩‍👩‍👧 family\nabc שלום def سلام عليكم end\nq\u{307} m\u{302} after\n";
    let row = |cell: &str| format!("|{}\n", format!(" {cell} |").repeat(20));
    let wide = row("Permit") + &row("---") + &row("[Residential](https://example.org)").repeat(3) + "\n2026. Budget\n";
    let files = [
        ("guide.md", include_str!("files/guide.md").to_owned()),
        ("export.xml", xml),
        ("signs.txt", signs.to_owned()),
        ("wide.md", wide),
        ("signs.md", format!("# Signs\n\n**bold** *{signs}*")),
    ];
    let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/pictures");
    std::fs::create_dir_all(&target).unwrap();
    for (name, content) in files {
        let path = folder().join("print.pdf");
        let mut app = start_with(vec![file(name, content)]);
        let output = path.clone();
        app.app_mut().set_print_dialog(Box::new(move |_| {
            let printer = Box::new(GdiPrinter::named("Microsoft Print to PDF", &output)?);
            Ok(Some(Choice {
                which: Which::All,
                copies: 1,
                collate: true,
                two_sided: false,
                printer,
            }))
        }));
        app.ctrl(Key::P);
        app.wait("the pages", |app| !app.app().is_printing());
        assert!(
            app.labels().iter().any(|l| l.starts_with("Sent ")),
            "{:?}",
            app.labels()
        );
        app.wait("the file", |_| {
            std::fs::read(&path).is_ok_and(|bytes| {
                bytes.ends_with(b"%%EOF\r\n") || bytes.ends_with(b"%%EOF\n") || bytes.ends_with(b"%%EOF")
            })
        });
        std::fs::copy(&path, target.join(format!("print-{name}.pdf"))).unwrap();
    }
}
