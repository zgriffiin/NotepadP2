//! Files of the app that another program holds, or that are gone, and questions that come while
//! a file is saved. No text may be lost.

mod common;

use common::data::{note, session_file, session_json, start_on, text_file, texts};
use common::{TestApp, file, folder, start_in, start_with};
use egui::Key;
use std::fs::File;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

/// Holds a file, so no other program can read or replace it.
fn hold(path: &Path) -> File {
    let mut options = std::fs::OpenOptions::new();
    options.read(true).share_mode(0).open(path).unwrap()
}

fn is_told(app: &TestApp, start: &str) -> bool {
    app.labels().iter().any(|l| l.starts_with(start))
}

fn wait(app: &mut TestApp) {
    app.wait("the files", |app| !app.app().is_busy());
}

#[test]
fn text_that_cannot_be_written_while_the_app_closes_is_tried_again() {
    let data = folder();
    let mut app = start_on(&data);
    note(&mut app, "old");
    drop(app);
    let mut app = start_on(&data);
    let held = hold(&text_file(&data, "old"));
    app.type_text(" and new");
    app.ctrl(Key::N);
    app.ctrl(Key::W);
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        drop(held);
    });
    drop(app);
    release.join().unwrap();
    assert_eq!(start_on(&data).text(), "old and new");
}

#[test]
fn the_user_is_told_each_time_writing_starts_to_fail() {
    let problem = "Couldn't back up your notes and unsaved changes.";
    let data = folder();
    let mut app = start_on(&data);
    note(&mut app, "0");
    drop(app);
    let mut app = start_on(&data);
    for (kept, new) in [("0", "01"), ("01", "012")] {
        let held = hold(&text_file(&data, kept));
        app.type_text(&new[new.len() - 1..]);
        app.wait("the message", |app| is_told(app, problem));
        app.press(Key::Escape);
        assert!(
            !is_told(&app, problem),
            "Esc closes it, and it does not come back at once"
        );
        drop(held);
        let is_kept = |path| std::fs::read_to_string(path).is_ok_and(|text| text == new);
        app.wait("the text on disk", |_| texts(&data).into_iter().any(is_kept));
        // The list of tabs is written after the text.
        std::thread::sleep(Duration::from_millis(500));
        app.settle();
    }
}

#[test]
fn a_kept_text_that_cannot_be_read_keeps_its_tab_and_its_file() {
    let data = folder();
    let path = file("plan.md", "old");
    let mut app = start_in(Some(data.clone()), vec![path.clone()]);
    app.type_text("!");
    note(&mut app, "My note");
    drop(app);
    let (note_text, file_text) = (text_file(&data, "My note"), text_file(&data, "!old"));
    let held = (hold(&note_text), hold(&file_text));

    let mut app = start_on(&data);
    assert!(is_told(&app, "Couldn't open this note."));
    app.click("plan.md");
    assert!(is_told(
        &app,
        &format!("Couldn't open the unsaved changes to {}.", path.display())
    ));
    app.type_text("lost?");
    app.ctrl(Key::S);
    wait(&mut app);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "old");
    // Closing and opening such a tab again changes nothing.
    app.ctrl(Key::W);
    app.ctrl_shift(Key::T);
    wait(&mut app);
    drop(app);
    let mut app = start_on(&data);
    drop(held);
    app.click("Try again");
    wait(&mut app);
    assert_eq!(app.shown(), "!old");
    assert!(app.sees("plan.md (unsaved changes)"));
    app.app_mut().active = 0;
    app.settle();
    app.click("Try again");
    wait(&mut app);
    assert_eq!(app.shown(), "My note");
}

#[test]
fn unsaved_changes_that_could_not_be_read_outlive_the_same_file_opened_again() {
    // Closes the file that was opened again first, or not.
    for closes in [true, false] {
        let data = folder();
        let path = file("plan.md", "old");
        let mut app = start_in(Some(data.clone()), vec![path.clone()]);
        app.type_text("!");
        drop(app);
        let held = hold(&text_file(&data, "!old"));
        let mut app = start_on(&data);
        drop(held);
        app.ctrl(Key::W);
        app.app_mut().open(vec![path]);
        wait(&mut app);
        assert_eq!(app.shown(), "old");
        if closes {
            app.ctrl(Key::W);
            app.ctrl_shift(Key::T);
            wait(&mut app);
        }
        app.ctrl_shift(Key::T);
        wait(&mut app);
        assert_eq!(app.shown(), "!old");
        drop(app);
        assert_eq!(start_on(&data).shown(), "!old");
    }
}

#[test]
fn a_tab_of_another_window_waits_until_its_text_can_be_read() {
    let data = folder();
    let path = file("plan.md", "old");
    let first = start_on(&data);
    let mut second = start_in(Some(data.clone()), vec![path.clone()]);
    second.type_text("!");
    drop(second);
    drop(first);
    std::fs::write(&path, "from another program").unwrap();
    let mut texts = std::fs::read_dir(data.join("session-2"))
        .unwrap()
        .map(|f| f.unwrap().path());
    let held = hold(&texts.find(|p| p.extension().is_some_and(|e| e == "txt")).unwrap());

    let app = start_on(&data);
    assert_eq!(app.tabs(), ["New note"]);
    assert!(is_told(&app, "Some tabs of another window couldn't be restored yet"));
    drop(app);
    drop(held);
    let mut app = start_on(&data);
    app.click("plan.md (unsaved changes)");
    assert_eq!(app.shown(), "!old");
    app.ctrl(Key::S);
    app.wait("the question", |app| app.sees("Keep my version"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "from another program");
}

#[test]
fn a_closed_note_whose_text_is_gone_is_told() {
    let data = folder();
    let mut app = start_on(&data);
    note(&mut app, "My note");
    note(&mut app, "Closed first");
    app.ctrl(Key::W);
    app.ctrl(Key::W);
    drop(app);
    let mut app = start_on(&data);
    std::fs::remove_file(text_file(&data, "My note")).unwrap();
    app.ctrl_shift(Key::T);
    wait(&mut app);
    assert!(is_told(&app, "Couldn't restore the text of a note"));
    app.ctrl_shift(Key::T);
    wait(&mut app);
    assert_eq!(app.shown(), "Closed first", "it does not block the one before it");
}

#[test]
fn a_damaged_list_of_tabs_leads_to_no_other_file() {
    let data = folder();
    let mut app = start_on(&data);
    note(&mut app, "My note");
    drop(app);
    let other = data.join("1-1.txt");
    std::fs::write(&other, "not a note").unwrap();
    let mut json = session_json(&data);
    json["tabs"][0]["text"] = "../1-1.txt".into();
    std::fs::write(session_file(&data), json.to_string()).unwrap();
    for _ in 0..2 {
        let app = start_on(&data);
        assert_eq!(app.tabs(), ["My note"]);
    }
    assert!(other.exists());
}

#[test]
fn ctrl_w_during_a_save_does_not_touch_the_next_tab() {
    // Writing this takes a moment.
    let large = "A line of a large file\n".repeat(400_000);
    let (next, slow) = (file("next.txt", "old"), file("slow.txt", &large));
    let mut app = start_with(vec![next.clone(), slow.clone()]);
    app.click("next.txt");
    app.type_text("!");
    app.click("slow.txt");
    app.type_text("!");
    app.ctrl(Key::W);
    app.press(Key::Enter);
    app.ctrl(Key::W);
    assert!(app.app().is_busy() && !app.sees("Don't save"), "the save still runs");
    wait(&mut app);
    assert_eq!(app.tabs(), ["next.txt"]);
    assert_eq!(std::fs::read_to_string(&next).unwrap(), "old");
    assert!(std::fs::read_to_string(&slow).unwrap().starts_with("!A line"));
}

#[test]
fn a_file_that_has_to_become_utf8_still_closes() {
    for (answer, tabs, content) in [
        ("Cancel", "export.txt", &b"Caf\xE9"[..]),
        ("Save as UTF-8", "New note", "中Café".as_bytes()),
    ] {
        let path = file("export.txt", b"Caf\xE9");
        let mut app = start_with(vec![path.clone()]);
        app.type_text("中");
        app.ctrl(Key::W);
        app.click("Save");
        app.wait("the question", |app| app.sees("Save as UTF-8"));
        app.click(answer);
        wait(&mut app);
        assert_eq!(app.tabs(), [tabs], "{answer}");
        assert_eq!(std::fs::read(&path).unwrap(), content);
        if answer == "Cancel" {
            app.ctrl(Key::W);
            assert!(app.sees("Don't save"), "it can be closed again");
        }
    }
}
