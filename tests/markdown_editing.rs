//! Editing Markdown in the formatted view: what each key and command does to the source, and
//! what shows. Each case starts from a source with the caret as `‸`, or a selection as `«…»`.

mod common;

use common::TestApp;
use common::marks::{marked, open};
use egui::{Key, Modifiers};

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
        ("a\n\n```\n‸\n```\n\nb", &[BACK], "a\n\n‸\n\nb", "a\n\n\n\nb"),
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
        ("«a\nb»", &[Run("Checklist")], "- [ ] «a\n- [ ] b»", "☐ a\n☐ b"),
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
fn home_and_end_stay_in_a_table_cell() {
    let table = "| aa | b ‸b |\n|--|--|\n| c | d |";
    check(&[
        (
            table,
            &[Press(Key::Home), Type("x")],
            "| aa | x‸b b |\n|--|--|\n| c | d |",
            "aa\txb b\n\nc\td",
        ),
        (
            table,
            &[Press(Key::End), Type("x")],
            "| aa | b bx‸ |\n|--|--|\n| c | d |",
            "aa\tb bx\n\nc\td",
        ),
        (
            "| a‸a | b |\n|--|--|",
            &[Press(Key::End), Type("x")],
            "| aax‸ | b |\n|--|--|",
            "aax\tb\n",
        ),
    ]);
}
