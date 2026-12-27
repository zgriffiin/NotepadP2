//! Random edits in the formatted view of Markdown.

mod common;

use common::TestApp;
use common::marks::{marked, open};
use egui::{Key, Modifiers};
use notepadp2::doc::Selection;

const SOURCE: &str = "# Head **line**\n\nSome **bold** and *slanted* text, `code` and [a link](https://a.org).\n\n\
    - one **two** three\n- *four* five\n  - six [seven](b.md)\n\n> quote **with** *more*\n> and ~~less~~\n\n\
    | a **b** | c |\n|---|---|\n| *d* e | `f` g |\n\nLast ***words*** here\n";

/// Numbers that are the same in each run with the same seed.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((self.0 >> 33) % limit).unwrap()
    }
}

/// Moves the caret a few steps, sometimes with Shift.
fn wander(app: &mut TestApp, random: &mut Random) {
    let moves = [
        Key::ArrowUp,
        Key::ArrowDown,
        Key::ArrowLeft,
        Key::ArrowRight,
        Key::Home,
        Key::End,
    ];
    for _ in 0..random.below(12) {
        let shift = [Modifiers::SHIFT, Modifiers::NONE][random.below(2)];
        app.harness.key_press_modifiers(shift, moves[random.below(6)]);
        app.harness.step();
    }
}

fn edit(app: &mut TestApp, what: usize, random: &mut Random) {
    match what {
        0 | 1 => app.press(Key::Backspace),
        2 => app.press(Key::Delete),
        3 | 4 => app.type_text(["x", " ", "word"][random.below(3)]),
        5 => app.ctrl(Key::B),
        6 => app.ctrl(Key::I),
        7 => app.press(Key::Enter),
        8 => app.press(Key::Tab),
        9 => app.press_with(Modifiers::SHIFT, [Key::Tab, Key::Enter][random.below(2)]),
        10 => app.ctrl([Key::Num1, Key::Num2][random.below(2)]),
        11 => app.ctrl_shift([Key::L, Key::N][random.below(2)]),
        12 => app.paste(["two\nlines", "- an\n- item", "one"][random.below(3)]),
        _ => app.type_text("y"),
    }
}

/// Every line of the table is still a row.
fn is_table_whole(text: &str) -> bool {
    let rows = text.split("\n|---|---|\n").nth(1).unwrap_or("").lines();
    let mut rows = rows.take_while(|l| !l.trim().is_empty() && !l.starts_with(['#', '-', '>']));
    rows.all(|l| l.contains('|'))
}

fn undo_all(app: &mut TestApp) {
    while app.app().tab().doc.can_undo() {
        app.harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        app.harness.step();
    }
}

/// Random edits all over a varied document: what shows never has a sign of bold or a link in
/// it, and undo takes everything back. `SEED=<number>` tries other edits.
#[test]
fn no_sign_shows_after_any_edit() {
    edit_all_over(SOURCE);
}

/// In a file with several kinds of line ends, these stay whole too.
#[test]
fn no_line_end_breaks_after_any_edit() {
    let lines = SOURCE.split_inclusive('\n').enumerate();
    let mixed = lines.map(|(i, line)| {
        if i % 3 == 0 {
            line.to_owned()
        } else {
            line.replace('\n', "\r\n")
        }
    });
    edit_all_over(&mixed.collect::<String>());
}

/// Text that is typed or deleted never makes a second link of one.
fn keeps_links_whole(what: usize, before: &str, after: &str) -> bool {
    let links = |text: &str| text.matches("](").count();
    !matches!(what, 0..=4 | 13) || links(after) <= links(before)
}

fn edit_all_over(source: &str) {
    let mut app = open(source);
    let mut random = Random(std::env::var("SEED").map_or(7, |s| s.parse().unwrap()));
    for step in 0..400 {
        wander(&mut app, &mut random);
        let before = marked(&app);
        let what = random.below(14);
        edit(&mut app, what, &mut random);
        let (shown, after) = (app.shown(), marked(&app));
        assert!(
            app.text().split("\r\n").all(|part| !part.contains('\r')),
            "step {step}, {what}:\nbefore {before:?}\nafter  {after:?}"
        );
        assert!(
            keeps_links_whole(what, &before, &after),
            "step {step}, {what}:\nbefore {before:?}\nafter  {after:?}"
        );
        let is_clean = !shown.contains(['*', '~', '`', '[', ']', '#', '|']);
        assert!(
            is_clean && is_table_whole(&app.text().replace("\r\n", "\n")),
            "step {step}, {what}:\nbefore {before:?}\nafter  {after:?}\n{shown}"
        );
        // What shows is what the text says now, without anything from before the change.
        let place = app.app().tab().view.anchor();
        app.app_mut().tab_mut().show_source(false);
        app.settle();
        if app.app().tab().view.anchor() == place {
            assert_eq!(
                app.shown(),
                shown,
                "step {step}, {what}:\nbefore {before:?}\nafter  {after:?}"
            );
        }
        if app.text().len() < 150 {
            undo_all(&mut app);
            assert_eq!(app.text(), source);
        }
    }
    undo_all(&mut app);
    assert_eq!(app.text(), source);
}

/// Pieces of Markdown in any order, many of them broken or empty.
const PIECES: [&str; 40] = [
    "![](a/b.png)",
    "[](x)",
    "[a](b)",
    "![c](d)",
    "```\n```",
    "```\n\n```",
    "```",
    "~~~\nx",
    "\n",
    "\n\n",
    "\r",
    "\r\n",
    " ",
    "    ",
    "\t",
    "- ",
    "1. ",
    "- [ ] ",
    "> ",
    "# ",
    "a",
    "b c",
    "**",
    "*",
    "_",
    "~~",
    "`",
    "``",
    "| a | b |\n|--|--|\n| c |\n",
    "|",
    "---",
    "===",
    "<!--",
    "-->",
    "<b>",
    "\\",
    "[a]: b",
    "https://a.org/(b))",
    "é👍🏽",
    "[^1]",
];

/// Whatever is in the file, and wherever the caret is, no edit crashes, and undo takes all of
/// them back.
#[test]
fn no_edit_crashes() {
    let commands = [
        "Code",
        "Quote",
        "Checklist",
        "Numbered list",
        "Heading 3",
        "Strikethrough",
        "Normal text",
    ];
    let mut random = Random(std::env::var("SEED").map_or(7, |s| s.parse().unwrap()));
    for _ in 0..60 {
        let count = 1 + random.below(12);
        let source: String = (0..count).map(|_| PIECES[random.below(40)]).collect();
        let mut app = open(&source);
        let source = app.text();
        let mut steps = Vec::new();
        for _ in 0..12 {
            let len = app.app().tab().doc.len() as u64 + 1;
            let (a, b) = (random.below(len), random.below(len));
            let selection = Selection::new(a, if random.below(2) == 0 { a } else { b });
            app.app_mut().tab_mut().doc.select(selection);
            let what = random.below(18);
            steps.push((marked(&app), what));
            // Shown when this crashes.
            println!("{:?}", steps.last().unwrap());
            match what {
                14 | 15 => app.command(commands[random.below(7)]),
                16 => {
                    app.ctrl(Key::K);
                    app.type_text("u");
                    app.press(Key::Enter);
                    app.press(Key::Escape);
                }
                17 => app.ctrl(Key::X),
                _ => edit(&mut app, what, &mut random),
            }
            app.harness.step();
        }
        while app.app().tab().doc.can_undo() {
            app.ctrl(Key::Z);
        }
        assert_eq!(app.text(), source, "{steps:?}");
    }
}

/// Signs that never end do not make the app look through the text again for each of them.
#[test]
fn a_file_full_of_open_signs_opens_quickly() {
    let named = format!("[a]: {}\n\n{}", "x".repeat(19_000), "[a] ".repeat(20_000));
    let many = |text: &str| text.repeat(100_000 / text.len());
    let sources = [
        many("```a\n"),
        many("<!--"),
        many("<!--\n"),
        many("[](a ("),
        many("[](a"),
        many("[a](b \""),
        many("["),
        many("[a]["),
        many("*a _b "),
        many("`a``b"),
        many("> "),
        many("- "),
        many("\\a\\*"),
        format!("https://a.org/{}", ")".repeat(100_000)),
        "[".repeat(50_000) + &"]".repeat(50_000),
        "- ".repeat(9_000) + "x",
        many("> ```a\nx\n") + "```\n",
        many("- ```a\n") + "```\n",
        many("[](a (") + ")",
        "![".repeat(2_600) + &"a](b)".repeat(2_600),
        format!("| a | b |\n|--|--|\n| {} | b |\n", "a ".repeat(9_000))
            + &format!("| {} | b |\n", "a ".repeat(4_000)).repeat(20),
        named,
    ];
    for source in sources {
        let start = std::time::Instant::now();
        let mut app = open(&source);
        app.type_text("a");
        app.press(Key::End);
        app.press(Key::ArrowLeft);
        app.type_text("c");
        app.ctrl(Key::End);
        app.type_text("b");
        let time = start.elapsed();
        // The slowest took minutes before; this leaves room for a slow computer.
        assert!(time.as_secs() < 20, "{time:?} for {}", &source[..20]);
        println!("{time:?} {:?}", &source[..20]);
    }
}
