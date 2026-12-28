//! Links in the formatted view: the box that makes, changes and removes them.

mod common;

use common::TestApp;
use common::marks::{marked, open};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;

#[test]
fn a_link_is_made_changed_and_removed_in_its_box() {
    let mut app = open("See «the site» now");
    app.ctrl(Key::K);
    app.type_text("example.org/a b");
    app.press(Key::Enter);
    assert_eq!(app.text(), "See [the site](<example.org/a b>) now");
    assert_eq!(app.shown(), "See the site now");
    app.press(Key::ArrowLeft);
    app.command("Insert or change link");
    app.ctrl(Key::A);
    app.type_text("https://example.org");
    app.click("Save link");
    assert_eq!(app.text(), "See [the site](https://example.org) now");
    app.press(Key::ArrowLeft);
    app.command("Insert or change link");
    app.click("Remove link");
    assert_eq!(app.text(), "See the site now");
}

/// What is selected, what the box then has as the text, the text typed over it, the source
/// after the address is entered, and what shows.
const MADE: &[(&str, &str, &str, &str, &str)] = &[
    ("one ‸ two", "", "a site", "one [a site‸](u.md) two", "one a site two"),
    (
        "one «two\n\nthree» four",
        "two three",
        "",
        "one [two](u.md)\n\n[three](u.md) four",
        "one two\n\nthree four",
    ),
    ("- «a\n- b»", "a b", "", "- [a](u.md)\n- [b](u.md)", "• a\n• b"),
    (
        "| «aa | bb» |\n|--|--|\n| c | d |",
        "aa bb",
        "",
        "| [aa](u.md) | [bb](u.md) |\n|--|--|\n| c | d |",
        "aa\tbb\n\nc\td",
    ),
    (
        "one **«two** three» four",
        "two three",
        "",
        "one [**two** three](u.md) four",
        "one two three four",
    ),
    (
        "one **tw«o** three» four",
        "o three",
        "",
        "one **tw**[**o** three](u.md) four",
        "one two three four",
    ),
    ("«x [y](b.md) z»", "x y z", "", "[x y z](u.md)", "x y z"),
    ("a[«b» c", "b", "", "a[[b](u.md) c", "a[b c"),
    ("«a [b] c»", "a [b] c", "", "[a \\[b\\] c](u.md)", "a [b] c"),
    ("**«a» b**", "a", "new", "**[new](u.md) b**", "new b"),
    ("«one\n\ntwo»", "one two", "new", "[new](u.md)", "new"),
    (
        "see https://exa‸mple.org now",
        "https://example.org",
        "site",
        "see [site](u.md) now",
        "see site now",
    ),
    (
        "see https://exa«mple.org now»",
        "mple.org now",
        "",
        "see [https://example.org now](u.md)",
        "see https://example.org now",
    ),
    (
        "«see ![cat](c.png)»",
        "see cat",
        "",
        "[see ![cat](c.png)](u.md)",
        "see cat",
    ),
    ("# «Title»", "Title", "", "# [Title](u.md)", "Title"),
    ("‸", "", "new", "[new](u.md)", "new"),
    (
        "a [lin«k](x)\n\nb» c",
        "k b",
        "new",
        "a [lin](x)[new](u.md) c",
        "a linnew c",
    ),
    (
        "a «b\n\n[li»nk](x) c",
        "b li",
        "new",
        "a [new](u.md)[nk](x) c",
        "a newnk c",
    ),
    (
        "| a |\n|--|\n| [q‸](x) |",
        "q",
        "s\\|t",
        "| a |\n|--|\n| [s\\\\\\|t](u.md) |",
        // Only a second backslash keeps the first one from hiding the sign after it.
        "a\n\ns\\\\|t",
    ),
    ("‸", "", "t]x", "[t\\]x](u.md)", "t]x"),
    (
        "| a |\n|--|\n| ‸ |",
        "",
        "q|r",
        "| a |\n|--|\n| [q\\|r](u.md) |",
        "a\n\nq|r",
    ),
];

#[test]
fn a_link_is_made_of_all_kinds_of_text() {
    let mut wrong = Vec::new();
    for (before, text, typed, after, screen) in MADE.iter().copied() {
        let mut app = open(before);
        app.ctrl(Key::K);
        let text_field = |app: &TestApp| {
            let field = app.harness.get_by_role_and_label(Role::TextInput, "Text to display");
            (field.value(), field.rect().center())
        };
        let (field, place) = text_field(&app);
        if !typed.is_empty() {
            app.click_at(place, Modifiers::NONE);
            app.ctrl(Key::A);
            app.type_text(typed);
        }
        app.click_at(place + egui::vec2(0.0, 58.0), Modifiers::NONE);
        app.ctrl(Key::A);
        app.type_text("u.md");
        app.press(Key::Enter);
        let source = marked(&app);
        let is_right = [source.clone(), source.replace('‸', "")].contains(&after.to_owned());
        if !is_right || field.as_deref().unwrap_or("") != text || app.shown() != screen {
            wrong.push(format!(
                "{before:?}\n  source {source:?}\n  wanted {after:?}\n  field  {field:?}\n  screen {:?}",
                app.shown()
            ));
        }
        let original: String = before.chars().filter(|c| !"‸«»".contains(*c)).collect();
        app.ctrl(Key::Z);
        app.ctrl(Key::Z);
        assert_eq!(app.text(), original, "undo after {before:?}");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_link_can_go_to_a_folder_and_stand_beside_a_very_long_line() {
    let mut app = open("the «folder»");
    app.ctrl(Key::K);
    app.type_text("C:\\My Projects\\");
    app.press(Key::Enter);
    assert_eq!(app.text(), "the [folder](<C:\\My Projects/>)");
    assert_eq!(app.shown(), "the folder");

    let long = "long ".repeat(5_000);
    let mut app = open(&format!("«ab\n\ncd\n\nwo»{long}"));
    app.ctrl(Key::K);
    app.press_with(Modifiers::SHIFT, Key::Tab);
    app.ctrl(Key::A);
    app.type_text("new");
    app.press(Key::Tab);
    app.type_text("u.md");
    app.press(Key::Enter);
    let start: String = app.text().chars().take(20).collect();
    assert_eq!(start, "[new](u.md)long long");
}

#[test]
fn the_link_box_does_not_lose_what_is_typed() {
    // Where there can be no link, the box does not open.
    for source in ["```\nco‸de\n```", "a `co‸de` b", "![c«a»t](c.png)", "---\na: ‸b\n---\n"] {
        let mut app = open(source);
        app.ctrl(Key::K);
        assert!(app.sees("There can't be a link in this part of the text."), "{source}");
        assert!(!app.sees("Address"), "{source}");
    }
    let mut app = open("- [ ] «task»");
    app.ctrl(Key::K);
    app.press(Key::Enter);
    assert!(app.sees("Enter an address."));
    app.type_text("a.md");
    // Shortcuts for the text behind the box do nothing here.
    app.press_with(Modifiers::COMMAND, Key::Enter);
    app.ctrl(Key::B);
    app.ctrl(Key::Num1);
    assert_eq!(app.text(), "- [ ] task");
    assert!(app.sees("Address"));
    app.click("Insert");
    assert_eq!(app.text(), "- [ ] [task](a.md)");
}

/// The address of a link by name can have spaces in it too.
#[test]
fn a_link_by_name_leads_to_a_file_with_spaces() {
    let mut app = open("see [p‸lan]\n\n[plan]: <My Folder/x.pdf>");
    app.press_with(Modifiers::ALT, Key::Enter);
    app.wait("the link to be followed", |app| !app.app().is_busy());
    let end = "\\My Folder\\x.pdf. There is no such file.";
    let labels = app.labels();
    assert!(labels.iter().any(|label| label.ends_with(end)), "{labels:?}");
}
