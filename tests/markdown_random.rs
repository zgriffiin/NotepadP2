//! Random edits in the formatted view of Markdown.

mod common;

use common::TestApp;
use common::marks::{marked, open};
use egui::{Key, Modifiers};
use notepadp2::doc::Selection;

/// The addresses of the links have no letters, so all letters of the source show.
const SOURCE: &str = "# Head **line**\n\nSome **bold** and *slanted* text, `code` and [a link](1).\n\n\
    Under *the* line\n------\n\nSome lines\nof **one** single\nparagraph\n\n\
    # Closed head #\n\n- one **two** three\n- *four* five\n  - six [seven](2)\n\n\
    8. eight\n9. nine\n   - inner\n10. ten\n\n> quote **with** *more*\n> and ~~less~~\n\n\
    | a **b** | c |\n|---|---|\n| *d* e | `f` g |\n| h | i | too many |\n\nLast ***words*** here\n";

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

/// Moves the caret a few steps, sometimes with Shift, or leaves it where the last edit was.
fn wander(app: &mut TestApp, random: &mut Random) {
    let moves = [
        Key::ArrowUp,
        Key::ArrowDown,
        Key::ArrowLeft,
        Key::ArrowRight,
        Key::Home,
        Key::End,
        Key::End,
    ];
    for _ in 0..random.below(18).saturating_sub(6) {
        let shift = [Modifiers::SHIFT, Modifiers::NONE][random.below(2)];
        app.harness.key_press_modifiers(shift, moves[random.below(7)]);
        app.harness.step();
    }
}

/// Makes one of 14 edits, and returns the text that is typed or pasted, or a line end for Enter.
fn edit(app: &mut TestApp, what: usize, random: &mut Random) -> &'static str {
    let typed = match what {
        3 | 4 => ["x", " ", "word"][random.below(3)],
        12 => ["two\nlines", "- an\n- item", "one"][random.below(3)],
        13 => "y",
        7 => "\n",
        9 => ["", "\n"][random.below(2)],
        _ => "",
    };
    match what {
        0 => app.press(Key::Backspace),
        1 => {
            app.type_text(" ");
            app.press(Key::Backspace);
        }
        2 => app.press(Key::Delete),
        5 => app.ctrl(Key::B),
        6 => app.ctrl(Key::I),
        7 => app.press(Key::Enter),
        8 => app.press(Key::Tab),
        9 if typed.is_empty() => app.press_with(Modifiers::SHIFT, Key::Tab),
        9 => app.press_with(Modifiers::SHIFT, Key::Enter),
        10 => app.ctrl([Key::Num1, Key::Num2][random.below(2)]),
        11 => app.ctrl_shift([Key::L, Key::N][random.below(2)]),
        12 => app.paste(typed),
        _ => app.type_text(typed),
    }
    typed
}

/// The end of a line or of a cell.
const END: char = '¶';

/// The letters of a text, and where its lines and cells end. Several ends count as one.
fn letters(text: &str) -> String {
    let mut all = String::new();
    for c in text.chars() {
        if c.is_alphabetic() {
            all.push(c);
        } else if "\n\t|".contains(c) && !all.ends_with(END) {
            all.push(END);
        }
    }
    all
}

/// The letters around the caret or the selection.
struct Letters {
    text: String,
    before: String,
    selected: bool,
    after: String,
    /// What shows right before and right after the caret: a letter, a space or a line end.
    beside: (Option<char>, Option<char>),
    in_table: bool,
    /// True after the last sign of a row, where the caret shows in the last cell.
    after_row: bool,
    /// True before the first sign of a row, where the caret shows in the first cell.
    before_row: bool,
    in_heading: bool,
    /// True when only signs and spaces are between the caret and a tab.
    before_tab: bool,
}

impl Letters {
    fn of(app: &TestApp) -> Self {
        let range = app.app().tab().doc.selection().range();
        let text = app.text();
        let chars: Vec<char> = text.chars().collect();
        let (before, after) = (&chars[..range.start], &chars[range.end..]);
        let shows = |c: &&char| c.is_alphabetic() || c.is_whitespace();
        let line = before.iter().rev().take_while(|c| **c != '\n');
        let start: String = before[before.len() - line.clone().count()..].iter().collect();
        // The signs of a heading are before the caret, even when it is at the start of the line.
        // The same goes for the spaces before the text of a line or a cell.
        let is_marker = |c: char| " >-.".contains(c) || c.is_ascii_digit();
        let at_start = start.trim_matches(is_marker).is_empty();
        let signs = after.iter().take_while(|&&c| c == '#' || (at_start && is_marker(c)));
        let signs = signs.count();
        // The selection can start at the first sign of a row.
        let line_after = chars[range.start..].iter().take_while(|c| **c != '\n');
        // A row below others can do without the sign.
        let above = before.split(|c| *c == '\n').rev().nth(1).unwrap_or_default();
        let is_row_below = above.contains(&'|') && !(start.trim().is_empty() && after.first() == Some(&'\n'));
        let has_sign = line.clone().chain(line_after).any(|c| *c == '|');
        let in_table = has_sign || is_row_below;
        let spaces = after[signs..]
            .iter()
            .take_while(|c| **c == ' ' && (in_table || signs > 0 || at_start));
        let signs = signs + spaces.count();
        Self {
            before: letters(&before.iter().collect::<String>()),
            selected: !range.is_empty(),
            after: letters(&after.iter().collect::<String>()),
            beside: (
                before.iter().rev().find(shows).copied(),
                after.iter().skip(signs).find(shows).copied(),
            ),
            in_table,
            after_row: start.trim_end().ends_with('|')
                && after.iter().take_while(|c| **c != '\n').all(|c| c.is_whitespace()),
            before_row: start.trim().is_empty() && after.iter().find(|c| **c != ' ') == Some(&'|'),
            before_tab: after.iter().find(|c| c.is_alphabetic() || "\n\t".contains(**c)) == Some(&'\t'),
            in_heading: start.trim_start_matches([' ', '>', '-']).starts_with('#'),
            text,
        }
    }
}

/// What is wrong with the letters after an edit, if anything: they are the same as before, with
/// the typed ones where the caret was, and without the selected ones or the one that a key deletes.
fn moved_letters(what: usize, typed: &str, old: &Letters, new: &Letters) -> Option<String> {
    let plain = |text: &str| text.replace(END, "");
    let (left, right) = (
        |t: &str| t.trim_end_matches(END).to_owned(),
        |t: &str| t.trim_start_matches(END).to_owned(),
    );
    let is_letter = |c: Option<char>| c.is_some_and(char::is_alphabetic);
    let whole = |text: &Letters| letters(&text.text).trim_matches(END).to_owned();
    if old.text == new.text {
        return None;
    }
    let ends = (left(&new.before), right(&new.after));
    // A heading is one line, so lines that become part of one are joined.
    let is_after =
        |after: &str| ends.1 == right(after) || ((old.in_heading || new.in_heading) && plain(&ends.1) == plain(after));
    let typed_after = |before: &str| new.before == before.to_owned() + typed;
    let is_typed = typed_after(&old.before) || (old.after_row && typed_after(&left(&old.before)));
    let is_right = match what {
        // A space, and the Backspace that deletes it.
        1 => plain(&ends.0) == plain(&old.before) && plain(&ends.1) == plain(&old.after),
        0 | 2 => {
            let (mut before, mut after) = (left(&old.before), right(&old.after));
            let is_same = ends.0 == before && is_after(&after);
            if !old.selected && what == 0 && is_letter(old.beside.0) {
                before.pop();
            } else if !old.selected && what == 2 && is_letter(old.beside.1) {
                after.remove(0);
            }
            is_same || (ends.0 == left(&before) && is_after(&after))
        }
        3 | 4 | 13 if typed == " " => ends.0 == left(&old.before) && is_after(&old.after),
        3 | 4 | 13 => {
            is_typed && (new.after == old.after || ((old.selected || old.before_row) && is_after(&old.after)))
        }
        // A new row comes after the cells beside this one.
        7 | 9 if typed == "\n" && old.in_table => plain(&whole(new)) == plain(&(old.before.clone() + &old.after)),
        7 | 9 if typed == "\n" => {
            let is_line = left(&new.before) + "¶" == new.before;
            // A tab at the start of the new line goes.
            let is_exact = new.after == old.after || old.selected || old.before_tab;
            // It ends an empty item without a new line.
            (is_line || old.selected || new.before == old.before)
                && ends.0 == left(&old.before)
                && is_exact
                && is_after(&old.after)
        }
        10 | 11 => whole(new) == whole(old),
        12 => {
            let typed = typed.replace(|c: char| !c.is_alphabetic(), "");
            plain(&new.before) == plain(&old.before) + &typed && plain(&new.after) == plain(&old.after)
        }
        _ => plain(&whole(new)) == plain(&whole(old)),
    };
    (!is_right).then(|| {
        format!(
            "letters {:?} | {:?}\nbecame  {:?} | {:?}",
            old.before, old.after, new.before, new.after
        )
    })
}

/// True for a row with more cells than the two of the table.
fn is_wide(line: &str) -> bool {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    line.strip_suffix('|').unwrap_or(line).matches('|').count() > 1
}

/// True when all letters show, without any sign or a rule. A row with more cells than its table
/// shows as it is written.
fn is_clean(source: &str, shown: &str) -> bool {
    let (rows, rest): (Vec<&str>, Vec<&str>) = shown.lines().partition(|line| line.contains('|'));
    let wide = source.lines().filter(|line| is_wide(line)).count();
    let has_sign = rest.concat().contains(['*', '_', '~', '`', '[', ']', '#', '—']);
    let is_same = letters(source).trim_matches(END) == letters(shown).trim_matches(END);
    rows.len() <= wide && !has_sign && is_same
}

/// How many lines of the table do not look like a row.
fn broken_rows(text: &str) -> usize {
    let text = text.replace("\r\n", "\n");
    let rows = text.split("\n|---|---|\n").nth(1).unwrap_or("").lines();
    let rows = rows.take_while(|l| !l.trim().is_empty() && !l.starts_with(['#', '-', '>']));
    rows.filter(|l| !l.contains('|')).count()
}

/// The text without spaces at the ends of lines and cells, which show only while they are typed.
fn without_ends(shown: &str) -> String {
    let lines = shown.lines().map(|line| {
        let cells: Vec<&str> = line.split('\t').map(str::trim_end).collect();
        cells.join("\t").trim_end().to_owned()
    });
    lines.collect::<Vec<_>>().join("\n")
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
    // All of the text is on screen.
    app.harness.set_size(egui::vec2(1100.0, 8000.0));
    app.settle();
    let mut random = Random(std::env::var("SEED").map_or(7, |s| s.parse().unwrap()));
    for step in 0..400 {
        edit_once(&mut app, step, &mut random);
        if app.text().len() < 150 {
            undo_all(&mut app);
            assert_eq!(app.text(), source);
        }
    }
    undo_all(&mut app);
    assert_eq!(app.text(), source);
}

/// Makes an edit somewhere, and checks the text and what shows.
fn edit_once(app: &mut TestApp, step: usize, random: &mut Random) {
    wander(app, random);
    let (before, old) = (marked(app), Letters::of(app));
    let what = random.below(14);
    let typed = edit(app, what, random);
    let (shown, after) = (app.shown(), marked(app));
    let place = format!("step {step}, {what} {typed:?}:\nbefore {before:?}\nafter  {after:?}");
    assert!(
        app.text().split("\r\n").all(|part| !part.contains('\r')),
        "a line end broke in {place}"
    );
    assert!(keeps_links_whole(what, &before, &after), "a link broke in {place}");
    assert!(
        is_clean(&app.text(), &shown),
        "a sign shows, or text does not, in {place}\n{shown}"
    );
    // A row that shows as it is written can be deleted as any other line.
    assert!(
        broken_rows(&app.text()) <= broken_rows(&old.text) || old.text.lines().any(is_wide),
        "the table broke in {place}"
    );
    if let Some(wrong) = moved_letters(what, typed, &old, &Letters::of(app)) {
        panic!("text moved in {place}\n{wrong}");
    }
    // What shows is what the text says now, without anything from before the change.
    app.app_mut().tab_mut().show_source(false);
    app.settle();
    let again = app.shown();
    assert_eq!(without_ends(&again), without_ends(&shown), "shown again, {place}");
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
                _ => {
                    edit(&mut app, what, &mut random);
                }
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
