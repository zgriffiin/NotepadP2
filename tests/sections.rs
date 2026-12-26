//! Sections that collapse to their first line.

mod common;

use common::{TestApp, file, open, says, start_with};
use egui::{Key, Modifiers};

const XML: &str = "<orders>\n  <order>\n    <id>1</id>\n    <lines>\n      <line/>\n      <line/>\n    </lines>\n  </order>\n  <order>\n    <id>2</id>\n  </order>\n</orders>";

/// Puts the caret at the start of a line, counted from 1, by its position.
fn to_line(app: &mut TestApp, line: usize) {
    app.ctrl(Key::Home);
    for _ in 1..line {
        app.press(Key::ArrowDown);
    }
}

/// Where a line with this text starts in the document.
fn line_of(app: &TestApp) -> usize {
    let head = app.app().tab().doc.selection().head;
    app.app().tab().doc.text().char_to_line(head) + 1
}

#[test]
fn sections_collapse_from_the_line_numbers() {
    let mut app = open("orders.xml", XML);
    app.click("Collapse line 2");
    assert_eq!(
        app.shown(),
        "<orders>\n  <order>\n  </order>\n  <order>\n    <id>2</id>\n  </order>\n</orders>"
    );
    assert!(app.sees("5 lines collapsed"));
    assert_eq!(app.text(), XML, "the text itself stays");
    app.click("5 lines collapsed");
    assert_eq!(app.shown(), XML);

    // On a second click, the sign beside the line expands it as well.
    app.click("Collapse line 2");
    app.click("Expand line 2");
    assert_eq!(app.shown(), XML);
}

#[test]
fn commands_collapse_the_innermost_section_around_the_caret_or_all() {
    let mut app = open("orders.xml", XML);
    to_line(&mut app, 5);
    app.command("Collapse section");
    assert!(app.sees("2 lines collapsed"));
    assert_eq!(line_of(&app), 4, "the caret moves to the line that stays");
    app.command("Collapse section");
    assert!(app.sees("5 lines collapsed"));
    app.command("Expand section");
    assert!(app.sees("2 lines collapsed"), "the section inside stays collapsed");

    app.command("Collapse all sections");
    assert_eq!(
        app.shown(),
        "<orders>\n  <order>\n  </order>\n  <order>\n  </order>\n</orders>"
    );
    app.command("Expand all sections");
    assert_eq!(app.shown(), XML);
}

#[test]
fn json_and_html_collapse_too_and_plain_text_does_not() {
    let mut app = open(
        "a.json",
        "{\n  \"list\": [\n    1,\n    2\n  ],\n  \"b\": {\n    \"c\": 1\n  }\n}",
    );
    app.click("Collapse line 2");
    assert_eq!(app.shown(), "{\n  \"list\": [\n  ],\n  \"b\": {\n    \"c\": 1\n  }\n}");
    let mut app = open("a.html", "<ul>\n<li>One\n<li>Two\n</ul>");
    app.click("Collapse line 1");
    assert_eq!(app.shown(), "<ul>\n</ul>");
    let app = open("a.txt", XML);
    assert!(!app.labels().iter().any(|label| label.starts_with("Collapse")));
}

#[test]
fn html_sections_do_not_depend_on_the_case_of_the_tags() {
    let mut app = open("a.html", "<STYLE>\nx\n</style>\n<DIV>\nhello\n</div>");
    app.click("Collapse line 4");
    assert_eq!(app.shown(), "<STYLE>\nx\n</style>\n<DIV>\n</div>");
}

#[test]
fn the_caret_passes_over_a_collapsed_section() {
    let none = Modifiers::NONE;
    let ctrl = Modifiers::COMMAND;
    // From the first line after the section: the key, and the line it goes to.
    let from_below = [(none, Key::ArrowUp), (none, Key::ArrowLeft), (ctrl, Key::ArrowLeft)];
    let from_above = [(none, Key::ArrowDown), (none, Key::ArrowRight), (ctrl, Key::ArrowRight)];
    let mut app = open("orders.xml", XML);
    app.click("Collapse line 2");
    for (modifiers, key) in from_below {
        to_line(&mut app, 3);
        assert_eq!(line_of(&app), 8);
        app.press_with(modifiers, key);
        assert_eq!(line_of(&app), 2, "{key:?}");
    }
    for (modifiers, key) in from_above {
        to_line(&mut app, 2);
        app.press(Key::End);
        app.press_with(modifiers, key);
        assert_eq!(line_of(&app), 8, "{key:?}");
    }
    assert!(app.sees("5 lines collapsed"), "moving expands nothing");
}

#[test]
fn an_edit_or_undo_inside_a_collapsed_section_expands_it_and_nothing_hidden_is_lost() {
    // Keys pressed at the start or at the end of a line in view, counted on screen.
    let mut app = open("orders.xml", XML);
    app.click("Collapse line 2");
    to_line(&mut app, 3);
    app.press(Key::Home);
    app.press(Key::Home);
    app.press(Key::Backspace);
    assert!(!app.sees("5 lines collapsed"));
    assert_eq!(app.text(), XML.replace("</lines>\n  </order>", "</lines>  </order>"));
    app.ctrl(Key::Z);
    app.checked();

    app.click("Collapse line 2");
    to_line(&mut app, 2);
    app.press(Key::End);
    app.press(Key::Delete);
    assert!(!app.sees("5 lines collapsed"));
    assert_eq!(app.text(), XML.replacen("<order>\n", "<order>", 1));
    app.ctrl(Key::Z);
    app.checked();

    // Typing on the lines around the section leaves it collapsed.
    app.click("Collapse line 2");
    to_line(&mut app, 2);
    app.press(Key::End);
    app.type_text("<new/>");
    app.checked();
    assert!(app.sees("5 lines collapsed"));
    // A new line there is inside the section, so it has to show.
    app.press(Key::Enter);
    app.type_text("<newer/>");
    app.checked();
    assert!(app.shown().contains("<new/>\n  <newer/>\n    <id>1</id>"));
    while app.app().tab().doc.can_undo() {
        app.ctrl(Key::Z);
    }
    app.checked();
    assert_eq!(app.text(), XML);

    // An edit made before the section was collapsed is undone inside it.
    to_line(&mut app, 3);
    app.press(Key::End);
    app.type_text("<x/>");
    app.checked();
    app.click("Collapse line 2");
    app.ctrl(Key::Z);
    assert_eq!(app.shown(), XML, "undo shows what it changed");
}

#[test]
fn what_selects_hidden_text_expands_it() {
    let mut app = open("orders.xml", XML);
    app.command("Collapse all sections");
    let at = XML.find("<line/>").unwrap();
    let tab = app.app_mut().tab_mut();
    // As a search does.
    tab.doc.select(notepadp2::doc::Selection::new(at, at + 7));
    tab.view.reveal_caret();
    app.settle();
    assert!(app.shown().contains("<line/>"));
    assert!(app.sees("1 line collapsed"), "the other section stays collapsed");
    // A selection over a collapsed section takes all of it.
    app.command("Collapse all sections");
    app.ctrl(Key::A);
    assert_eq!(app.copy().unwrap().replace("\r\n", "\n"), XML);
    app.press(Key::Delete);
    assert_eq!(app.text(), "");
    app.ctrl(Key::Z);
    assert_eq!(app.shown(), XML);
}

/// Random keys, clicks and undo on collapsed sections: what is on screen is always lines of the
/// document, and the caret is always on one of them.
#[test]
fn the_screen_shows_the_document_without_the_hidden_lines() {
    let orders: String = (0..150)
        .map(|i| {
            format!("  <order>\n    <id>{i}</id>\n    <lines>\n      <a/>\n      <b/>\n    </lines>\n  </order>\n")
        })
        .collect();
    let mut app = open("orders.xml", &format!("<orders>\n{orders}</orders>"));
    let mut seed = 7_u64;
    let mut random = move |below: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(seed >> 33).unwrap() % below
    };
    let moves = [
        Key::ArrowUp,
        Key::ArrowDown,
        Key::PageUp,
        Key::PageDown,
        Key::Home,
        Key::End,
        Key::ArrowLeft,
    ];
    for step in 0..250 {
        let shift = if random(4) == 0 {
            Modifiers::SHIFT
        } else {
            Modifiers::NONE
        };
        app.harness.key_press_modifiers(shift, moves[random(moves.len())]);
        app.harness.step();
        match random(8) {
            0 => app.press(Key::Enter),
            1 => app.press(Key::Backspace),
            2 => app.press(Key::Delete),
            3 => app.type_text("x"),
            4 => app.ctrl(Key::Z),
            5 => app.press_with(Modifiers::ALT, Key::Num0),
            _ => {
                let signs = app.labels();
                let mut signs = signs
                    .iter()
                    .filter(|l| l.starts_with("Collapse line") || l.starts_with("Expand line"));
                if let Some(sign) = signs.nth(random(5)).cloned() {
                    app.click(&sign);
                }
            }
        }
        let (text, shown) = (app.text(), app.shown());
        let mut lines = text.lines().chain(["", ""]);
        for line in shown.lines() {
            assert!(
                lines.any(|l| l == line),
                "step {step}: {line:?} is out of place in:\n{shown}"
            );
        }
        assert!(
            shown.lines().count() > 8 || text.lines().count() < 20,
            "step {step}: almost empty"
        );
    }
    app.command("Expand all sections");
    while app.app().tab().doc.can_undo() {
        app.harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        app.harness.step();
    }
    assert_eq!(app.text(), format!("<orders>\n{orders}</orders>"));
}

#[test]
fn typing_beside_a_collapsed_section_leaves_it_collapsed() {
    for name in ["orders.xml", "orders.html"] {
        let mut app = open(name, XML);
        app.command("Collapse all sections");
        let sees = |app: &mut TestApp| {
            app.checked();
            app.sees("5 lines collapsed") && app.sees("1 line collapsed")
        };
        // Right before the tag that starts it.
        to_line(&mut app, 2);
        app.press(Key::Home);
        app.type_text(" ");
        assert!(sees(&mut app), "{name}");
        // While a comment is typed above, everything after it is a comment for a moment.
        app.ctrl(Key::Home);
        app.press(Key::End);
        app.type_text("<!--");
        assert!(sees(&mut app), "{name}");
        app.type_text(" x -->");
        assert!(sees(&mut app), "{name}");
        app.command("Expand all sections");
        assert!(app.shown().contains("<id>2</id>"), "{name}");
    }
}

#[test]
fn an_error_takes_no_sections_away() {
    let mut app = open("orders.xml", &XML.replace("<id>2</id>", "<oops"));
    app.click("Collapse line 2");
    app.ctrl(Key::End);
    app.type_text("\n<new>\n1\n</new>");
    app.checked();
    assert!(
        app.sees("5 lines collapsed") && app.sees("Collapse line 13"),
        "{:?}",
        app.labels()
    );
}

#[test]
fn an_edit_of_many_lines_keeps_a_collapsed_section_elsewhere() {
    // So many sections and lines that the sections move in one go.
    let xml = format!("<a>\n{}</a>", "<b>\n1\n</b>\n".repeat(1_500));
    let mut app = open("many.xml", &xml);
    app.ctrl(Key::End);
    app.press(Key::ArrowUp);
    app.command("Collapse section");
    assert!(app.sees("1 line collapsed"));
    app.ctrl(Key::Home);
    for _ in 0..240 {
        app.press_with(Modifiers::SHIFT, Key::ArrowDown);
    }
    app.press(Key::Tab);
    assert_eq!(
        app.text().matches("\n    <b>").count() + app.text().matches("\n\t<b>").count(),
        80
    );
    app.checked();
    app.ctrl(Key::End);
    assert!(app.sees("1 line collapsed"));
    app.ctrl(Key::Z);
    assert_eq!(app.text(), xml);
    app.checked();
    app.ctrl(Key::End);
    assert!(app.sees("1 line collapsed"));
}

/// A match in a section that is collapsed is found, and going there expands the section.
#[test]
fn a_match_in_a_collapsed_section_comes_into_view() {
    let permit = |number, note| format!("  <Permit>\n    <Number>{number}</Number>\n    {note}\n  </Permit>\n");
    let permits = [permit(1, "red deck"), permit(2, "stairs"), permit(3, "red roof")].concat();
    let xml = format!("<Permits>\n{permits}</Permits>\n");
    let mut app = start_with(vec![file("permits.xml", &xml)]);
    app.checked();
    let collapse = |app: &mut TestApp| {
        app.command("Collapse all sections");
        let shown = app.shown();
        assert!(!shown.contains("red") && !shown.contains("stairs"), "{shown}");
    };
    let sees = |app: &TestApp, notes: [bool; 3]| {
        let shown = app.shown();
        assert_eq!(["deck", "stairs", "roof"].map(|n| shown.contains(n)), notes, "{shown}");
    };
    collapse(&mut app);
    // As the user types, with the keys, and with a click in the list over all tabs.
    app.ctrl(Key::F);
    app.type_text("red");
    says(&mut app, "1 of 2");
    sees(&app, [true, false, false]);
    app.press(Key::Enter);
    says(&mut app, "2 of 2");
    sees(&app, [true, false, true]);
    app.press(Key::Escape);
    assert_eq!(app.copy().as_deref(), Some("red"));
    collapse(&mut app);
    // The caret is at the last section now.
    app.press(Key::F3);
    app.wait("the match", |app| app.shown().contains("roof"));
    collapse(&mut app);
    app.ctrl_shift(Key::F);
    app.wait("the list", |app| app.sees("permits.xml, line 12: red roof"));
    app.click("permits.xml, line 12: red roof");
    sees(&app, [false, false, true]);
    // A replace expands the sections it changes. The others stay collapsed.
    app.press(Key::Escape);
    collapse(&mut app);
    app.ctrl(Key::H);
    app.type_text("red");
    app.wait("the matches", |app| app.sees("2 of 2") || app.sees("1 of 2"));
    app.press(Key::Escape);
    collapse(&mut app);
    app.ctrl(Key::H);
    app.press(Key::Tab);
    app.type_text("blue");
    app.click("Replace all");
    says(&mut app, "Replaced 2 matches");
    sees(&app, [true, false, true]);
    assert_eq!(app.text(), xml.replace("red", "blue"));
    app.ctrl(Key::Z);
    assert_eq!(app.text(), xml);
    assert!(!app.shown().contains("stairs"));
}
