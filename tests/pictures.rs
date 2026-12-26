//! Pictures of the window in `target/pictures`, to look at while working on the UI:
//! `cargo test --test pictures -- --ignored`. They are not compared with anything.

mod common;

use common::{TestApp, file, start_with, start_with_many_tabs};
use egui::{Key, Modifiers, vec2};
use egui_kittest::kittest::Queryable;

#[test]
#[ignore = "makes pictures to look at"]
fn pictures() {
    let xml = "<PermitHeader><Number>BLD-2026-0042</Number><Status>Issued</Status></PermitHeader>".repeat(300);
    let log: String = (0..300)
        .map(|i| format!("07:{:02}:12  INFO  event {i} handled\n", i % 60))
        .collect();
    let mut app = start_with(vec![file("export.xml", xml), file("NGEvents.log", log)]);
    app.ctrl(Key::N);
    app.type_text("Council follow-up");
    app.press(Key::Enter);
    app.paste(
        "\n- Ask about the 👷 event log\n- Send the updated scope: 中文 ok\n\n\tIndented line\nLast line, selected",
    );
    app.press_with(egui::Modifiers::SHIFT, Key::Home);
    app.picture("note");
    app.click("export.xml");
    app.picture("xml");
    app.click("NGEvents.log");
    app.ctrl(Key::End);
    app.command("Use the dark theme");
    app.picture("log-dark");
    app.press(Key::F1);
    app.type_text("t");
    app.picture("commands-dark");
    app.press(Key::Escape);
    app.command("Use the light theme");
    app.command("Show tabs at the top");
    app.picture("top");
}

#[test]
#[ignore = "makes pictures to look at"]
fn find_pictures() {
    let log: String = (0..300)
        .map(|i| format!("07:{:02}:12  INFO  permit BLD-2026-{i:04} was issued\n", i % 60))
        .collect();
    let xml = "<PermitHeader><Number>BLD-2026-0042</Number><Status>Issued</Status></PermitHeader>".repeat(300);
    let mut app = start_with(vec![file("export.xml", xml), file("NGEvents.log", log)]);
    app.ctrl(Key::N);
    app.paste(
        "Council follow-up\n\n- Ask who signs the permit\n- The Permit office opens at 9\n\nSend the permits list",
    );
    for theme in ["light", "dark"] {
        app.command(&format!("Use the {theme} theme"));
        app.ctrl(Key::F);
        app.type_text("permit");
        app.wait("matches", |app| app.sees("1 of 3"));
        app.picture(&format!("find-{theme}"));
        app.ctrl(Key::H);
        app.press(Key::Tab);
        app.ctrl(Key::A);
        app.type_text("licence");
        app.picture(&format!("replace-{theme}"));
        app.press(Key::Escape);
        app.ctrl_shift(Key::H);
        app.wait("the list", |app| app.sees("901 of 903 in 3 tabs"));
        app.press(Key::Enter);
        app.press(Key::Enter);
        app.settle();
        app.picture(&format!("find-in-tabs-{theme}"));
        app.click("Replace all");
        app.wait("the question", |app| app.sees("Replace 903 matches in 3 tabs?"));
        app.picture(&format!("replace-in-tabs-{theme}"));
        app.click("Cancel");
        app.press(Key::Escape);
        app.click("Council follow-up");
        app.ctrl(Key::Home);
    }
    app.ctrl(Key::H);
    app.type_text("(permit");
    app.click("Regular expression");
    app.wait("the problem", |app| {
        app.sees("Regular expression error: a “(” has no “)”")
    });
    app.picture("find-wrong-pattern");
    app.harness.set_size(egui::vec2(480.0, 420.0));
    app.settle();
    app.picture("find-narrow");
    app.click("Regular expression");
    app.ctrl_shift(Key::H);
    app.type_text("permit");
    app.press(Key::Enter);
    app.settle();
    app.picture("find-in-tabs-narrow");
}

/// Everything the "Look" section of docs/product.md names, in both themes.
#[test]
#[ignore = "makes pictures to look at"]
fn look() {
    for theme in ["light", "dark"] {
        let mut app = start_with_many_tabs(None);
        app.command(&format!("Use the {theme} theme"));
        let mut picture = |app: &mut TestApp, name: &str| app.picture(&format!("look-{name}-{theme}"));
        states(&mut app, "right", &mut picture);
        app.command("Show tabs at the top");
        states(&mut app, "top", &mut picture);
        for (scale, name) in [(1.5, "top-150"), (2.0, "top-200")] {
            app.harness.set_pixels_per_point(scale);
            app.settle();
            picture(&mut app, name);
        }
        app.command("Show tabs on the right");
        app.harness.set_size(vec2(480.0, 320.0));
        for (open, name) in [
            (None, "narrow"),
            (Some((Modifiers::COMMAND, Key::Comma)), "narrow-settings"),
            (Some((Modifiers::NONE, Key::F1)), "narrow-commands"),
            (Some((Modifiers::COMMAND, Key::G)), "narrow-line"),
        ] {
            if let Some((modifiers, key)) = open {
                app.press_with(modifiers, key);
            }
            app.settle();
            picture(&mut app, name);
        }
        app.press(Key::Escape);
        app.ctrl(Key::W);
        picture(&mut app, "narrow-message");
        app.command("Show tabs at the top");
        picture(&mut app, "narrow-top");
    }
}

fn states(app: &mut TestApp, place: &str, picture: &mut dyn FnMut(&mut TestApp, &str)) {
    let mut take = |app: &mut TestApp, name: &str| picture(app, &format!("{place}-{name}"));
    app.harness.hover_at(app.harness.get_by_label("Text").rect().center());
    app.settle();
    take(app, "tabs");
    app.press(Key::F6);
    take(app, "focus");
    app.press_with(Modifiers::SHIFT, Key::F10);
    take(app, "tab-menu-keys");
    app.press(Key::Escape);
    app.right_click("Readme.md (pinned)");
    take(app, "tab-menu");
    app.press(Key::Escape);
    app.ctrl(Key::A);
    app.right_click_at(app.harness.get_by_label("Text").rect().min + vec2(60.0, 30.0));
    take(app, "text-menu");
    app.press(Key::Escape);
    app.press(Key::F1);
    take(app, "commands");
    app.type_text("wrap");
    take(app, "commands-found");
    app.press(Key::Escape);
    app.ctrl(Key::G);
    take(app, "line");
    app.press(Key::Enter);
    take(app, "line-wrong");
    app.press(Key::Escape);
    app.ctrl(Key::Comma);
    take(app, "settings");
    app.press(Key::Escape);
}
