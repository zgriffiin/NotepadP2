//! Editing Markdown in the formatted view: what each key and command does to the source, and
//! what shows. Each case starts from a source with the caret as `‸`, or a selection as `«…»`.

mod common;

use common::{TestApp, file, start_with};
use egui::{Key, Modifiers};
use notepadp2::doc::Selection;

#[derive(Debug, Clone, Copy)]
enum Do {
    Press(Key),
    With(Modifiers, Key),
    Type(&'static str),
    Paste(&'static str),
    Run(&'static str),
}
use Do::{Paste, Press, Run, Type, With};

const ENTER: Do = Press(Key::Enter);
const BACK: Do = Press(Key::Backspace);
const DELETE: Do = Press(Key::Delete);
const TAB: Do = Press(Key::Tab);
const SHIFT_TAB: Do = With(Modifiers::SHIFT, Key::Tab);
const BOLD: Do = With(Modifiers::COMMAND, Key::B);
const ITALIC: Do = With(Modifiers::COMMAND, Key::I);

/// The app with this Markdown open, and the caret or the selection where the signs are.
fn open(marked: &str) -> TestApp {
    let source: String = marked.chars().filter(|c| !"‸«»".contains(*c)).collect();
    let mut app = start_with(vec![file("text.md", &source)]);
    let place = |sign: char| marked.chars().position(|c| c == sign);
    let selection = match (place('‸'), place('«'), place('»')) {
        (Some(at), _, _) => Selection::caret(at),
        (_, Some(from), Some(to)) => Selection::new(from, to - 1),
        _ => Selection::default(),
    };
    app.app_mut().tab_mut().doc.select(selection);
    app.settle();
    app
}

/// The source with the caret or the selection in it.
fn marked(app: &TestApp) -> String {
    let doc = &app.app().tab().doc;
    let range = doc.selection().range();
    let mut chars: Vec<char> = app.text().chars().collect();
    if range.is_empty() {
        chars.insert(range.start, '‸');
    } else {
        chars.insert(range.end, '»');
        chars.insert(range.start, '«');
    }
    chars.into_iter().collect()
}

fn act(app: &mut TestApp, step: Do) {
    match step {
        Press(key) => app.press(key),
        With(modifiers, key) => app.press_with(modifiers, key),
        Type(text) => text.chars().for_each(|c| app.type_text(&c.to_string())),
        Paste(text) => app.paste(text),
        Run(name) => app.command(name),
    }
}

/// The source before, what is done, the source after, and what shows then.
type Case = (&'static str, &'static [Do], &'static str, &'static str);

fn check(cases: &[Case]) {
    let mut wrong = Vec::new();
    for (before, steps, after, screen) in cases {
        let mut app = open(before);
        for step in *steps {
            act(&mut app, *step);
        }
        let (source, shown) = (marked(&app), app.shown());
        if source != *after || shown != *screen {
            wrong.push(format!(
                "{before:?} {steps:?}\n  source {source:?}\n  wanted {after:?}\n  screen {shown:?}\n  wanted {screen:?}"
            ));
        }
        // One undo for each step at most takes everything back.
        let original: String = before.chars().filter(|c| !"‸«»".contains(*c)).collect();
        for _ in 0..steps.len() * 8 {
            app.ctrl(Key::Z);
        }
        assert_eq!(app.text(), original, "undo after {before:?} {steps:?}");
    }
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
}

#[test]
fn typing_at_the_edges_of_bold_text_and_links() {
    check(&[
        ("a **bold‸**", &[Type("er")], "a **bolder‸**", "a bolder"),
        ("a **bold**‸", &[Type("er")], "a **bold**er‸", "a bolder"),
        ("a **bold‸**", &[Type(" text")], "a **bold text‸**", "a bold text"),
        ("a **bold‸**", &[Type(" ")], "a **bold** ‸", "a bold "),
        ("a **bold‸**", &[Type(" "), BACK], "a **bold‸**", "a bold"),
        ("a ‸**bold**", &[Type("x")], "a x‸**bold**", "a xbold"),
        ("**‸bold**", &[Type("x")], "**x‸bold**", "xbold"),
        // A letter right after a colon in bold would end the bold text in no Markdown at all.
        ("**Note:**‸ text", &[DELETE], "**Note**:‸text", "Note:text"),
        (
            "[site‸](https://a.org)",
            &[Type(" now")],
            "[site](https://a.org) now‸",
            "site now",
        ),
        (
            "[si‸te](https://a.org)",
            &[Type("x")],
            "[six‸te](https://a.org)",
            "sixte",
        ),
        ("use `code‸`", &[Type("s")], "use `codes‸`", "use codes"),
        // Signs that are typed show until their partner comes.
        ("‸", &[Type("**bold*")], "**bold*‸", "*bold"),
        ("‸", &[Type("**bold**")], "**bold**‸", "bold"),
        (
            "‸",
            &[Type("**bold** and *more*")],
            "**bold** and *more*‸",
            "bold and more",
        ),
        ("‸", &[Type("# Title")], "# Title‸", "Title"),
        ("‸", &[Type("#")], "#‸", "#"),
        ("‸", &[Type("- item")], "- item‸", "• item"),
        ("‸", &[Type("-")], "-‸", "-"),
        ("‸", &[Type("1. item")], "1. item‸", "1. item"),
        ("‸", &[Type("- [ ] task")], "- [ ] task‸", "☐ task"),
        ("‸", &[Type("> quote")], "> quote‸", "quote"),
        ("‸", &[Type("***bold***")], "***bold***‸", "bold"),
        ("‸", &[Type("2 * 3 * 4")], "2 * 3 * 4‸", "2 * 3 * 4"),
        ("‸", &[Type("[text](https://a.org)")], "[text](https://a.org)‸", "text"),
    ]);
}

#[test]
fn typing_beside_blocks_makes_a_paragraph_of_its_own() {
    check(&[
        ("# Title\n‸", &[Type("ab")], "# Title\n\nab‸", "Title\n\nab"),
        ("- a\n‸", &[Type("b")], "- a\n\nb‸", "• a\n\nb"),
        (
            "| a | b |\n|---|---|\n| 1 | 2 |\n‸\nend",
            &[Type("x")],
            "| a | b |\n|---|---|\n| 1 | 2 |\n\nx‸\n\nend",
            "a\tb\n\n1\t2\n\nx\n\nend",
        ),
        ("```\ncode\n```‸", &[Type("x")], "```\ncode\n```\n\nx‸", "\ncode\n\n\nx"),
        (
            "a\n\n‸---\n\nb",
            &[Type("x")],
            "a\n\n---\n\nx‸\n\nb",
            "a\n\n———\n\nx\n\nb",
        ),
        ("‸", &[Type("---"), ENTER, Type("x")], "---\n\nx‸", "———\n\nx"),
        ("> a\n>\n> ‸", &[Type("b")], "> a\n>\n> b‸", "a\n\nb"),
    ]);
}

#[test]
fn enter_starts_paragraphs_items_and_rows() {
    check(&[
        ("one‸", &[ENTER, Type("two")], "one\n\ntwo‸", "one\n\ntwo"),
        ("one ‸two", &[ENTER], "one\n\n‸two", "one\n\ntwo"),
        (
            "one‸",
            &[With(Modifiers::SHIFT, Key::Enter), Type("two")],
            "one  \ntwo‸",
            "one\ntwo",
        ),
        ("# Title‸", &[ENTER, Type("text")], "# Title\n\ntext‸", "Title\n\ntext"),
        ("# ‸Title", &[ENTER], "\n\n# ‸Title", "\n\nTitle"),
        ("a **bo‸ld** b", &[ENTER], "a **bo**\n\n**‸ld** b", "a bo\n\nld b"),
        ("a **bold‸**", &[ENTER, Type("b")], "a **bold**\n\nb‸", "a bold\n\nb"),
        ("- a‸", &[ENTER, Type("b")], "- a\n- b‸", "• a\n• b"),
        ("- a\n- ‸", &[ENTER, Type("b")], "- a\n\nb‸", "• a\n\nb"),
        (
            "- a\n  - b‸",
            &[ENTER, Type("c")],
            "- a\n  - b\n  - c‸",
            "• a\n• b\n• c",
        ),
        (
            "- a\n  - b\n  - ‸",
            &[ENTER, Type("c")],
            "- a\n  - b\n- c‸",
            "• a\n• b\n• c",
        ),
        (
            "1. a‸\n2. b\n3. c",
            &[ENTER, Type("x")],
            "1. a\n2. x‸\n3. b\n4. c",
            "1. a\n2. x\n3. b\n4. c",
        ),
        (
            "1. a\n1. b‸",
            &[ENTER, Type("c")],
            "1. a\n1. b\n1. c‸",
            "1. a\n2. b\n3. c",
        ),
        (
            "- a\n\n- b‸",
            &[ENTER, Type("c")],
            "- a\n\n- b\n\n- c‸",
            "• a\n\n• b\n\n• c",
        ),
        ("- [x] a‸", &[ENTER, Type("b")], "- [x] a\n- [ ] b‸", "☑ a\n☐ b"),
        ("* one ‸two", &[ENTER], "* one\n* ‸two", "• one\n• two"),
        ("> a‸", &[ENTER, Type("b")], "> a\n>\n> b‸", "a\n\nb"),
        ("> a‸", &[ENTER, ENTER, Type("b")], "> a\n>\nb‸", "a\n\nb"),
        (
            "```\n  a‸\n```",
            &[ENTER, Type("b")],
            "```\n  a\n  b‸\n```",
            "\n  a\n  b\n",
        ),
        ("```sql‸", &[ENTER, Type("x")], "```sql\nx‸\n```", "sql\nx\n"),
        (
            "| a | b‸ |\n|---|---|\n| 1 | 2 |",
            &[ENTER],
            "| a | b |\n|---|---|\n| 1 | 2‸ |",
            "a\tb\n\n1\t2",
        ),
        (
            "| a | b |\n|---|---|\n| 1‸ | 2 |",
            &[ENTER, Type("x")],
            "| a | b |\n|---|---|\n| 1 | 2 |\n| x‸ |  |",
            "a\tb\n\n1\t2\nx\t",
        ),
        (
            "| a | b |\n|---|---|\n| 1 | 2‸ |",
            &[ENTER, ENTER, Type("x")],
            "| a | b |\n|---|---|\n| 1 | 2 |\n\nx‸",
            "a\tb\n\n1\t2\n\nx",
        ),
        (
            "‸",
            &[Type("| a | b |"), ENTER, Type("1")],
            "| a | b |\n| --- | --- |\n| 1‸ |  |",
            "a\tb\n\n1\t",
        ),
    ]);
}

#[test]
fn backspace_takes_the_format_away_first_and_then_joins() {
    check(&[
        ("# ‸Title", &[BACK], "‸Title", "Title"),
        ("a\n\n## ‸Title", &[BACK, BACK], "a‸Title", "aTitle"),
        ("‸Title\n===\n\nb", &[BACK], "‸Title\n\nb", "Title\n\nb"),
        ("- ‸a", &[BACK], "‸a", "a"),
        ("- a\n- ‸b\n- c", &[BACK], "- a\n\n‸b\n\n- c", "• a\n\nb\n\n• c"),
        ("- [ ] ‸a", &[BACK], "‸a", "a"),
        ("- a\n  - ‸b", &[BACK], "- a\n\n  ‸b", "• a\n\nb"),
        ("> ‸a", &[BACK], "‸a", "a"),
        ("> a\n> b\n>\n> ‸c", &[BACK], "> a\n> b\n>\n\n‸c", "a\nb\n\n\nc"),
        ("a\n\n‸b", &[BACK], "a‸b", "ab"),
        ("a‸\n\nb", &[DELETE], "a‸b", "ab"),
        ("a‸\n\n# b", &[DELETE], "a‸b", "ab"),
        ("a\n‸b", &[BACK], "a‸b", "ab"),
        ("a\n\n‸\n\nb", &[BACK], "a‸\n\nb", "a\n\nb"),
        ("a\n\n---\n\n‸b", &[BACK], "a\n\n‸b", "a\n\nb"),
        ("a‸\n\n---\n\nb", &[DELETE], "a‸\n\nb", "a\n\nb"),
        // Code and tables keep their shape: the caret moves next to them, and nothing goes.
        ("```\ncode\n```\n\n‸b", &[BACK], "```\ncode‸\n```\n\nb", "\ncode\n\n\nb"),
        (
            "a‸\n\n| x | y |\n|---|---|",
            &[DELETE],
            "a‸\n\n| x | y |\n|---|---|",
            "a\n\nx\ty\n",
        ),
        ("| x | ‸y |\n|---|---|", &[BACK], "| x‸ | y |\n|---|---|", "x\ty\n"),
        (
            "| x | y |\n|---|---|\n| ‸ |  |",
            &[BACK],
            "| x | y‸ |\n|---|---|",
            "x\ty\n",
        ),
        ("**b‸** c", &[BACK], "‸ c", "c"),
        ("**bold ab‸**", &[BACK, BACK], "**bold** ‸", "bold "),
        ("**bold ab‸**", &[BACK, BACK, Type("x")], "**bold x‸**", "bold x"),
    ]);
}

#[test]
fn deleting_a_selection_leaves_no_sign_behind() {
    check(&[
        ("a «**bo»ld** c", &[DELETE], "a ‸**ld** c", "a ld c"),
        ("«a **bo»ld** c", &[DELETE], "**‸ld** c", "ld c"),
        ("a **bo«ld** c»", &[DELETE], "a **bo‸**", "a bo"),
        ("a «**bold**» c", &[DELETE], "a ‸ c", "a  c"),
        ("a **«bold»** c", &[DELETE], "a ‸ c", "a  c"),
        ("**b«o»ld**", &[Type("x")], "**bx‸ld**", "bxld"),
        ("«**bo»ld**", &[Type("x")], "**x‸ld**", "xld"),
        (
            "[li«nk](https://a.org) te»xt",
            &[DELETE],
            "[li‸](https://a.org)xt",
            "lixt",
        ),
        ("**bo«ld**\n\nand *it»alic*", &[DELETE], "**bo‸***alic*", "boalic"),
        ("**bo«ld**\n\nand **it»alic**", &[DELETE], "**bo‸alic**", "boalic"),
        ("# He«ad\n\nte»xt", &[DELETE], "# He‸xt", "Hext"),
        ("«# He»ad", &[DELETE], "# ‸ad", "ad"),
        ("«# Head\n\ntext»", &[DELETE], "‸", ""),
        ("- a«b\n- cd\n- e»f", &[DELETE], "- a‸f", "• af"),
        (
            "| a«b | cd |\n|---|---|\n| e»f | g |",
            &[DELETE],
            "| a‸ |  |\n|---|---|\n| f | g |",
            "a\t\n\nf\tg",
        ),
        (
            "x«y\n\n| ab | cd |\n|---|---|\n| e»f | g |",
            &[DELETE],
            "x‸\n\n|  |  |\n|---|---|\n| f | g |",
            "x\n\n\t\n\nf\tg",
        ),
        (
            "x«y\n\n```\nab\nc»d\n```\n\nz",
            &[DELETE],
            "x‸\n\n```\nd\n```\n\nz",
            "x\n\n\nd\n\n\nz",
        ),
        ("a«b\n\n```\ncode\n```\n\nc»d", &[DELETE], "a‸d", "ad"),
    ]);
}

#[test]
fn bold_and_italic_apply_to_the_selection_or_to_what_is_typed_next() {
    check(&[
        ("a «word» b", &[BOLD], "a **«word»** b", "a word b"),
        ("a **«word»** b", &[BOLD], "a «word» b", "a word b"),
        ("a «word » b", &[ITALIC], "a *«word* » b", "a word  b"),
        ("a tx«\n\n*»i**tem***", &[Type("x")], "a txx‸*i**tem***", "a txxitem"),
        ("a **bo«ld»**", &[BOLD], "a **bo**«ld»", "a bold"),
        ("«a **b** c»", &[BOLD], "**«a b c»**", "a b c"),
        ("**a «b» c**", &[ITALIC], "**a *«b»* c**", "a b c"),
        ("a «b *c* d»", &[BOLD], "a **«b *c* d»**", "a b c d"),
        ("**a «b**» c", &[ITALIC], "**a *«b»*** c", "a b c"),
        ("say‸", &[BOLD, Type(" hi")], "say **hi‸**", "say hi"),
        (
            "say ‸",
            &[BOLD, Type("hi"), BOLD, Type(" you")],
            "say **hi** you‸",
            "say hi you",
        ),
        ("a **bo‸ld**", &[BOLD, Type("x")], "a **bo**x‸**ld**", "a boxld"),
        ("‸", &[ITALIC, Type("so it is")], "*so it is‸*", "so it is"),
        ("«one\n\ntwo»", &[BOLD], "**«one**\n\n**two»**", "one\n\ntwo"),
        ("a «b» c", &[Run("Strikethrough")], "a ~~«b»~~ c", "a b c"),
        ("a «b*c» d", &[Run("Code")], "a `«b*c»` d", "a b*c d"),
        ("a `«b*c»` d", &[Run("Code")], "a «b\\*c» d", "a b*c d"),
        (
            "| «a» | b |\n|---|---|",
            &[BOLD],
            "| **«a»** | b |\n|---|---|",
            "a\tb\n",
        ),
        ("__a__ «b»", &[BOLD], "__a__ **«b»**", "a b"),
    ]);
}

#[test]
fn block_commands_change_the_selected_lines() {
    check(&[
        ("te‸xt", &[With(Modifiers::COMMAND, Key::Num1)], "# te‸xt", "text"),
        ("# te‸xt", &[Run("Heading 2")], "## te‸xt", "text"),
        ("## te‸xt", &[Run("Heading 2")], "te‸xt", "text"),
        ("te‸xt\n---", &[Run("Heading 3")], "### te‸xt", "text"),
        ("- te‸xt", &[Run("Heading 1")], "# te‸xt", "text"),
        ("### te‸xt", &[Run("Normal text")], "te‸xt", "text"),
        ("- a\n- ‸b", &[Run("Normal text")], "- a\n\n‸b", "• a\n\nb"),
        ("‸text", &[Run("Bulleted list")], "- ‸text", "• text"),
        ("‸", &[Run("Bulleted list"), Type("a")], "- a‸", "• a"),
        (
            "«a\n\nb\n\nc»",
            &[Run("Bulleted list")],
            "- «a\n- b\n- c»",
            "• a\n• b\n• c",
        ),
        ("- «a\n- b»", &[Run("Bulleted list")], "«a\n\nb»", "a\n\nb"),
        ("- «a\n- b»", &[Run("Numbered list")], "1. «a\n2. b»", "1. a\n2. b"),
        ("«a\nb»", &[Run("Check list")], "- [ ] «a\n- [ ] b»", "☐ a\n☐ b"),
        ("x\n‸a", &[Run("Bulleted list")], "x\n\n- ‸a", "x\n\n• a"),
        ("- [ ] ‸a", &[Run("Check or uncheck item")], "- [x] ‸a", "☑ a"),
        ("- [x] ‸a", &[Run("Check or uncheck item")], "- [ ] ‸a", "☐ a"),
        ("a\n\nb‸", &[Run("Quote")], "a\n\n> b‸", "a\n\nb"),
        ("> b‸", &[Run("Quote")], "b‸", "b"),
        ("«a\nb»", &[Run("Code")], "```\n«a\nb»\n```", "\na\nb\n"),
        ("```\na‸\n```", &[Run("Code")], "a‸", "a"),
        ("- a\n- b‸\n- c", &[TAB], "- a\n  - b‸\n- c", "• a\n• b\n• c"),
        ("- a\n  - b‸", &[SHIFT_TAB], "- a\n- b‸", "• a\n• b"),
        (
            "1. a\n2. b‸\n   - c",
            &[TAB],
            "1. a\n   1. b‸\n      - c",
            "1. a\n1. b\n• c",
        ),
        ("a‸", &[TAB, Type("b")], "a\tb‸", "a\tb"),
        ("‸a", &[TAB], "‸a", "a"),
        ("| a‸ | b |\n|---|---|", &[TAB], "| a | «b» |\n|---|---|", "a\tb\n"),
        (
            "| a | b‸ |\n|---|---|",
            &[TAB, Type("c")],
            "| a | b |\n|---|---|\n| c‸ |  |",
            "a\tb\n\nc\t",
        ),
        (
            "| a | b‸ |\n|---|---|",
            &[SHIFT_TAB],
            "| «a» | b |\n|---|---|",
            "a\tb\n",
        ),
    ]);
}

#[test]
fn pasted_markdown_becomes_what_it_says() {
    check(&[
        ("a ‸ b", &[Paste("**bold**")], "a **bold**‸ b", "a bold b"),
        (
            "‸",
            &[Paste("# Title\n\n- a\n- b\n")],
            "# Title\n\n- a\n- b\n‸",
            "Title\n\n• a\n• b\n",
        ),
        (
            "text‸",
            &[Paste("# Title\n\nmore")],
            "text\n\n# Title\n\nmore‸",
            "text\n\nTitle\n\nmore",
        ),
        (
            "one‸two",
            &[Paste("- a\n- b")],
            "one\n\n- a\n- b‸\n\ntwo",
            "one\n\n• a\n• b\n\ntwo",
        ),
        ("- ‸", &[Paste("- a\n- b")], "- a\n- b‸", "• a\n• b"),
        ("> q‸", &[Paste("a\nb")], "> qa\n> b‸", "qa\nb"),
        (
            "| ‸ | b |\n|---|---|",
            &[Paste("x|y\nz")],
            "| x\\|y z‸ | b |\n|---|---|",
            "x|y z\tb\n",
        ),
        (
            "```\n‸\n```",
            &[Paste("**a**\n# b")],
            "```\n**a**\n# b‸\n```",
            "\n**a**\n# b\n",
        ),
    ]);
}

#[test]
fn a_link_is_made_changed_and_removed_in_its_box() {
    let mut app = open("See «the site» now");
    app.ctrl(Key::K);
    app.type_text("example.org/a b");
    app.press(Key::Enter);
    assert_eq!(app.text(), "See [the site](<example.org/a b>) now");
    assert_eq!(app.shown(), "See the site now");
    app.press(Key::ArrowLeft);
    app.command("Insert link");
    app.ctrl(Key::A);
    app.type_text("https://example.org");
    app.click("Save link");
    assert_eq!(app.text(), "See [the site](https://example.org) now");
    app.press(Key::ArrowLeft);
    app.command("Insert link");
    app.click("Remove link");
    assert_eq!(app.text(), "See the site now");
}

/// Random edits all over a varied document: what shows never has a sign of bold or a link in
/// it, and undo takes everything back. `SEED=<number>` tries other edits.
#[test]
fn no_sign_shows_after_any_edit() {
    let source = "# Head **line**\n\nSome **bold** and *slanted* text, `code` and [a link](https://a.org).\n\n\
        - one **two** three\n- *four* five\n  - six [seven](b.md)\n\n> quote **with** *more*\n> and ~~less~~\n\n\
        | a **b** | c |\n|---|---|\n| *d* e | `f` g |\n\nLast ***words*** here\n";
    let mut app = open(source);
    let mut seed = std::env::var("SEED").map_or(7_u64, |s| s.parse().unwrap());
    let mut random = move |below: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((seed >> 33) % below).unwrap()
    };
    let moves = [
        Key::ArrowUp,
        Key::ArrowDown,
        Key::ArrowLeft,
        Key::ArrowRight,
        Key::Home,
        Key::End,
    ];
    for step in 0..400 {
        for _ in 0..random(12) {
            let shift = if random(2) == 0 {
                Modifiers::SHIFT
            } else {
                Modifiers::NONE
            };
            app.harness.key_press_modifiers(shift, moves[random(6)]);
            app.harness.step();
        }
        let before = marked(&app);
        let what = random(14);
        match what {
            0 | 1 => app.press(Key::Backspace),
            2 => app.press(Key::Delete),
            3 | 4 => app.type_text(["x", " ", "word"][random(3)]),
            5 => app.ctrl(Key::B),
            6 => app.ctrl(Key::I),
            7 => app.press(Key::Enter),
            8 => app.press(Key::Tab),
            9 => app.press_with(Modifiers::SHIFT, [Key::Tab, Key::Enter][random(2)]),
            10 => app.ctrl([Key::Num1, Key::Num2][random(2)]),
            11 => app.ctrl_shift([Key::L, Key::N][random(2)]),
            12 => app.paste(["two\nlines", "- an\n- item", "one"][random(3)]),
            _ => app.type_text("y"),
        }
        let shown = app.shown();
        let text = app.text();
        let rows = text.split("\n|---|---|\n").nth(1).unwrap_or("").lines();
        let mut rows = rows.take_while(|l| !l.trim().is_empty() && !l.starts_with(['#', '-', '>']));
        assert!(
            rows.all(|l| l.contains('|')),
            "step {step}, {what}: {before:?}\n{text:?}"
        );
        assert!(
            !shown.contains(['*', '~', '`', '[', ']', '#']) && !shown.contains("|"),
            "step {step}, {what}:\nbefore {before:?}\nafter  {:?}\n{shown}",
            marked(&app)
        );
        if app.text().len() < 150 {
            while app.app().tab().doc.can_undo() {
                app.harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
                app.harness.step();
            }
            assert_eq!(app.text(), source);
        }
    }
    while app.app().tab().doc.can_undo() {
        app.harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        app.harness.step();
    }
    assert_eq!(app.text(), source);
}
