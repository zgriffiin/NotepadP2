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
fn pictures_of_files() {
    use common::start_in;
    let program = file("setup.exe", [&b"MZ\x90\0\x03"[..], &[0; 400]].concat());
    let gone = file("minutes.txt", "Minutes of the council meeting\r\n");
    let export = file("export.txt", b"Caf\xE9 permits\r\n");
    let plan = file("rollout-plan.txt", "Step 1: training\r\nStep 2: go-live\r\n");
    let data = folder();
    let files = vec![program, gone.clone(), export, plan.clone()];
    let mut app = start_in(Some(data.clone()), files);
    app.command("Use the light theme");
    app.type_text("Draft: ");
    std::fs::write(&plan, "Step 1: training for supervisors\r\n").unwrap();
    app.wait("the question", |app| app.sees("Load the new version"));
    app.picture("files-two-versions");
    app.click("minutes.txt");
    std::fs::remove_file(&gone).unwrap();
    app.wait("the notice", |app| app.sees("Save"));
    app.picture("files-gone");
    app.click("setup.exe");
    app.command("Use the dark theme");
    app.picture("files-not-text-dark");
    app.click("rollout-plan.txt (unsaved changes)");
    app.harness.set_size(egui::vec2(560.0, 420.0));
    app.settle();
    app.picture("files-two-versions-narrow-dark");
    app.harness.set_size(common::SIZE);
    app.command("Use the light theme");
    app.click("export.txt");
    app.type_text("Größe 中 ");
    app.ctrl(Key::S);
    app.wait("the question", |app| app.sees("Save as UTF-8"));
    app.picture("files-utf8");
    drop(app);
    let mut app = start_in(Some(data), Vec::new());
    app.press(Key::F1);
    app.type_text("open");
    app.picture("files-recent");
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
