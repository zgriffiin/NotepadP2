//! Pictures of the window in `target/pictures`, to look at while working on the UI:
//! `cargo test --test pictures -- --ignored`. They are not compared with anything.

mod common;

use common::{file, start_with};
use egui::Key;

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
    app.command("Move tabs to the top");
    app.picture("top");
}

#[test]
#[ignore = "makes pictures to look at"]
fn markdown() {
    let mut app = start_with(vec![file("guide.md", include_bytes!("files/guide.md"))]);
    let press = |app: &mut common::TestApp, times: usize| {
        for _ in 0..times {
            app.press(Key::PageDown);
        }
    };
    app.command("Use the light theme");
    app.picture("markdown-1");
    press(&mut app, 1);
    app.picture("markdown-2");
    press(&mut app, 1);
    app.picture("markdown-3");
    app.command("Use the dark theme");
    app.picture("markdown-3-dark");
    app.ctrl(Key::Home);
    app.picture("markdown-1-dark");
    press(&mut app, 1);
    app.press_with(egui::Modifiers::SHIFT, Key::PageDown);
    app.picture("markdown-2-dark");
}
