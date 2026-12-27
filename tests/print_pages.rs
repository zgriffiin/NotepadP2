//! How a printed text is spread over the pages, with the printer of `common::printer`.

mod common;

use common::printer::{Answer, all_rows, check, letter, print, rows, text};
use common::{file, start_with};
use egui::{Key, Rect, pos2};
use notepadp2::print::{Ink, Page, Paper};

#[test]
fn nothing_is_lost_at_the_edges_of_the_paper() {
    let sheet = |width, height| {
        let sheet = Rect::from_min_max(pos2(0.0, 0.0), pos2(width, height));
        Paper {
            sheet,
            printable: sheet,
        }
    };
    let words = "one two three four five six seven eight nine ten";
    let numbers = "2026. Budget\n\ntext\n\n123456789. Permit";
    let lines = "line\n".repeat(50) + "   \n  \n";
    let signs = "abc שלום def q\u{307} m\u{302} سلام 🇺🇸 end";
    let headings = (0..60).map(|i| format!("## Item {i}\n")).collect::<String>();
    let items = headings.replace("## ", "");
    // The name of the file, its text, the paper, how many pages come out, and what they say.
    let cases = [
        (
            "list.md",
            numbers,
            letter(),
            Some(1),
            "2026. Budget text 123456789. Permit",
        ),
        ("label.md", &format!("# {words}"), sheet(200.0, 34.0), None, words),
        ("label.txt", words, sheet(120.0, 14.0), None, words),
        ("signs.txt", signs, letter(), Some(1), signs),
        ("agenda.md", &headings, letter(), Some(4), items.trim_end()),
        ("task.md", "Text\n\n- [ ] ", letter(), Some(1), "Text"),
        ("spaces.txt", &lines, letter(), Some(1), lines.trim_end()),
    ];
    for (name, content, paper, count, expected) in cases {
        let mut app = start_with(vec![file(name, content)]);
        let answer = Answer {
            paper,
            ..Answer::default()
        };
        let pages = print(&mut app, answer);
        assert!(
            count.is_none_or(|count| pages.len() == count),
            "{name}: {}",
            pages.len()
        );
        let printed: Vec<String> = pages.iter().flat_map(rows).collect();
        // `rows` takes signs that stand apart as words of their own.
        let gap = if name == "signs.txt" { "" } else { " " };
        let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(gap);
        assert_eq!(words(&printed.join(" ")), words(expected), "{name}");
        // The box of a task without a text.
        let boxes = pages[0]
            .inks
            .iter()
            .filter(|ink| matches!(ink, Ink::Rect { .. }))
            .count();
        assert_eq!(boxes, usize::from(name == "task.md"), "{name}");
    }
    let name = format!("{}.txt", "long name ".repeat(18));
    let mut app = start_with(vec![file(&name, "text")]);
    app.ctrl(Key::Comma);
    app.click("Print footer: File name and page");
    app.press(Key::Escape);
    let foot = all_rows(&print(&mut app, Answer::default())[0]).join(" ");
    assert!(foot.contains('…'), "{foot}");
}

/// The window shows the end of a large text before it is read as Markdown. Paper waits for that.
#[test]
fn all_of_a_large_text_prints_formatted() {
    let mut app = start_with(vec![file("large.md", "Some **bold** words here.\n\n".repeat(9_000))]);
    let printed = text(&print(&mut app, Answer::default()));
    assert_eq!(printed.matches("bold").count(), 9_000);
    assert!(!printed.contains("**"));
}

#[test]
fn without_a_foot_the_text_stays_where_the_printer_can_print() {
    let lines = "line\n".repeat(120);
    let mut app = start_with(vec![file("lines.txt", &lines)]);
    app.ctrl(Key::Comma);
    app.click("Print footer: None");
    app.press(Key::Escape);
    let mut paper = letter();
    paper.printable.max.y -= 100.0;
    let answer = Answer {
        paper,
        ..Answer::default()
    };
    let pages = print(&mut app, answer);
    assert_eq!(pages.iter().flat_map(all_rows).count(), 120);
    let mut inks = pages.iter().flat_map(|page| &page.inks);
    let is_in = |ink: &Ink| matches!(ink, Ink::Text(text) if text.at.y < paper.printable.bottom());
    assert!(inks.all(is_in));
}

#[test]
fn headings_stay_with_their_text_and_table_rows_stay_whole() {
    let long = "The fire department reviews the plans again. ".repeat(6);
    for before in 30..60 {
        let lines = "One line\n\n".repeat(before / 2) + &"x  \n".repeat(before % 2);
        let content =
            format!("{lines}\n# Costs\n\n## Fees\n\nThe fees\n\n| A | B |\n| - | - |\n| cell | {long} |\n\nEnd");
        let mut app = start_with(vec![file("a.md", content)]);
        let pages = print(&mut app, Answer::default());
        check(&pages, letter());
        let page_of = |start: &str| {
            pages
                .iter()
                .position(|p| rows(p).iter().any(|row| row.starts_with(start)))
        };
        assert_eq!(page_of("Costs"), page_of("The fees"), "{before}");
        assert_eq!(page_of("Fees"), page_of("The fees"), "{before}");
        let holds = |p: &&Page| text(std::slice::from_ref(p)).contains("fire department");
        assert_eq!(pages.iter().filter(holds).count(), 1, "{before}");
        let all = text(&pages).replace('\n', " ");
        assert_eq!(all.matches("plans").count(), 6, "{before}");
    }
}

#[test]
fn a_wide_table_fits_on_the_page() {
    for columns in [8, 14, 20, 60] {
        let row = |cell: &dyn Fn(usize) -> String| {
            let cells: Vec<String> = (0..columns).map(cell).collect();
            format!("| {} |\n", cells.join(" | "))
        };
        let head = row(&|i| format!("Column{i}"));
        let table = head + &row(&|_| "---".into()) + &row(&|i| format!("[Value{i}](https://example.org)"));
        let mut app = start_with(vec![file("wide.md", table)]);
        let pages = print(&mut app, Answer::default());
        check(&pages, letter());
        let printed = text(&pages).replace(['\n', ' '], "");
        assert!(!printed.contains(['|', '[']), "{columns}: {printed}");
        // In very narrow columns, the words wrap.
        let signs = |c| printed.matches(c).count();
        assert_eq!((signs('V'), signs('C')), (columns, columns), "{columns}: {printed}");
        for i in (0..columns).filter(|_| columns < 20) {
            assert!(printed.contains(&format!("Value{i}")), "{columns}: {printed}");
        }
    }
}

#[test]
fn a_table_with_too_many_columns_shows_its_signs() {
    let row = |cell: &str| format!("|{}\n", format!("{cell}|").repeat(200));
    let mut app = start_with(vec![file("wide.md", row("W") + &row("---") + &row("x"))]);
    let printed = text(&print(&mut app, Answer::default())).replace('\n', "");
    assert_eq!(printed.matches("W|").count(), 200, "{printed}");
}
