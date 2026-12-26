//! Pictures of the window in `target/pictures`, to look at while working on the UI:
//! `cargo test --test pictures -- --ignored`. They are not compared with anything.

mod common;

use common::{file, folder, start_with};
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
fn questions_and_messages() {
    let notepad = folder();
    let entries = "<File filename=\"new 1\" backupFilePath=\"C:\\backup\\new 1@2026\" />".repeat(33);
    std::fs::write(notepad.join("session.xml"), format!("{entries}</NotepadPlus>")).unwrap();
    let path = file("Council meeting follow-up.md", "# Council meeting\n");
    let data = folder();
    drop(common::start_in(Some(data.clone()), vec![path.clone()]));
    std::fs::remove_file(&path).unwrap();
    for theme in ["light", "dark"] {
        let mut app = common::start_beside(folder(), notepad.clone());
        app.command(&format!("Use the {theme} theme"));
        app.picture(&format!("import-{theme}"));
    }
    let path = file("Council meeting follow-up.md", "# Council meeting\n");
    let mut app = start_with(vec![path]);
    app.type_text("!");
    app.ctrl(Key::W);
    app.picture("save-question");
    let mut app = common::start_in(Some(data), Vec::new());
    app.settle();
    app.picture("file-is-gone");
}
