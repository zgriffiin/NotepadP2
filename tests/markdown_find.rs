//! Find and replace in the formatted view.

mod common;

use common::marks::{marked, open};
use common::says;
use egui::Key;

/// A match is in view and marked also when its text does not show. What the view leaves out there
/// then shows in a box, and what is typed over the match does not damage it.
#[test]
fn a_match_that_is_not_shown_can_be_reached_and_read() {
    let filler = "Some text to scroll past.\n\n".repeat(200);
    // The text, what to find, what the box says, and the source after typing "x" over the match.
    let cases = [
        ("the **permit** is late", "permit", "", "the **x‸** is late"),
        (
            "see [the site](https://a.org/permit) now",
            "permit",
            "https://a.org/permit",
            "see [the site](https://a.org/permit)x‸ now",
        ),
        (
            "| see | what |\n|--|--|\n| [the site](https://a.org/permit) | y |",
            "permit",
            "https://a.org/permit",
            "| see | what |\n|--|--|\n| [the site](https://a.org/permit)x‸ | y |",
        ),
        (
            "see [the site](u.md 'the permit') now",
            "permit",
            "u.md 'the permit'",
            "see [the site](u.md 'the permit')x‸ now",
        ),
        ("some **bold** text", "**", "**", "some x‸**bold** text"),
        ("## A heading", "##", "##", "## x‸A heading"),
        ("```sql\nselect 1\n```", "sql", "", "```x‸\nselect 1\n```"),
    ];
    for (text, find, unseen, typed) in cases {
        let mut app = open(&format!("{filler}{text}\n\n{filler}"));
        let shown: Vec<String> = open(text).shown().lines().map(str::to_owned).collect();
        let before = app.labels();
        app.ctrl(Key::F);
        app.type_text(find);
        app.wait("a match", |app| app.labels().iter().any(|l| l.starts_with("1 of ")));
        app.settle();
        for line in shown {
            assert!(app.shown().contains(&line), "{text}: {}", app.shown());
        }
        let is_box = |label: &String| !unseen.is_empty() && label == unseen;
        assert_eq!(
            app.labels().iter().any(is_box),
            !unseen.is_empty(),
            "{text}: {:?}",
            app.labels()
        );
        app.press(Key::Escape);
        assert_eq!(app.labels(), before, "{text}: the box goes with the search");
        app.type_text("x");
        assert_eq!(marked(&app), format!("{filler}{typed}\n\n{filler}"));
    }
}

/// Replacing changes the source, the shown and the hidden part of it alike.
#[test]
fn replace_all_changes_the_source_in_one_step() {
    let before = "# Permit\n\n- [ ] a **permit** at [the permit office](https://a.org/permit \"permit\")\n\n\
                  | permit | b |\n|:--|--|\n| `permit` | *c* |\n\n```permit\npermit\n```\n";
    let mut app = open(before);
    app.ctrl(Key::H);
    app.type_text("permit");
    app.press(Key::Tab);
    app.type_text("licence");
    app.click("Replace all");
    says(&mut app, "Replaced 9 matches");
    assert_eq!(
        app.text(),
        before.replace("permit", "licence").replace("Permit", "licence")
    );
    assert_eq!(
        app.shown(),
        "licence\n\n☐ a licence at the licence office\n\nlicence\tb\n\nlicence\tc\n\nlicence\nlicence\n\n"
    );
    app.ctrl(Key::Z);
    assert_eq!(app.text(), before);
}

/// "Replace" goes from match to match, also over those that are not shown.
#[test]
fn replace_goes_on_to_a_match_that_is_not_shown() {
    let mut app = open("a permit\n\n[site](permit.md)\n\n**permit** b");
    app.ctrl(Key::H);
    app.type_text("permit");
    app.press(Key::Tab);
    app.type_text("licence");
    says(&mut app, "1 of 3");
    app.click("Replace");
    says(&mut app, "1 of 2");
    assert!(app.sees("permit.md"));
    app.click("Replace");
    says(&mut app, "1 of 1");
    assert_eq!(app.text(), "a licence\n\n[site](licence.md)\n\n**permit** b");
    app.click("Replace");
    says(&mut app, "No matches");
    assert_eq!(app.text(), "a licence\n\n[site](licence.md)\n\n**licence** b");
}
