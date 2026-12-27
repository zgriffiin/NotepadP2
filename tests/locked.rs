//! Lists of tabs that another program holds while the app starts. No tab and no text may be lost.

mod common;

use common::data::{hold, note, session_file, start_on};
use common::{TestApp, file, folder, start_in};
use egui::Key;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn is_told(app: &TestApp, start: &str) -> bool {
    app.labels().iter().any(|l| l.starts_with(start))
}

/// Two starts with a file each, so the list and the copy of it differ, and a note.
fn two_files_and_a_note() -> PathBuf {
    let data = folder();
    drop(start_in(Some(data.clone()), vec![file("a.txt", "A")]));
    let mut app = start_in(Some(data.clone()), vec![file("b.txt", "B")]);
    note(&mut app, "My note");
    drop(app);
    data
}

const TOLD: &str = "Your tabs couldn't be restored yet";

/// Starts twice while another program holds this file, and writes a note each time.
fn two_starts_without(list: &Path) {
    let _held = hold(list);
    for new in ["Meanwhile", "Later"] {
        let mut app = start_on(list.ancestors().nth(2).unwrap());
        assert!(is_told(&app, TOLD), "{:?}", app.labels());
        assert!(!app.tabs().iter().any(|t| t == "My note"));
        note(&mut app, new);
    }
}

/// The tabs come back once, and stay.
fn check_tabs(data: &Path, expected: &[&str]) {
    for _ in 0..2 {
        let app = start_on(data);
        assert_eq!(app.tabs(), expected);
        assert!(!is_told(&app, TOLD));
    }
}

#[test]
fn a_list_of_tabs_that_cannot_be_read_now_is_not_replaced() {
    let data = two_files_and_a_note();
    let list = session_file(&data);
    let before = std::fs::read(&list).unwrap();
    two_starts_without(&list);
    assert_eq!(std::fs::read(&list).unwrap(), before);
    check_tabs(&data, &["a.txt", "b.txt", "My note", "Meanwhile", "Later"]);
}

#[test]
fn the_copy_of_a_lost_list_that_cannot_be_read_now_is_not_replaced() {
    let data = two_files_and_a_note();
    std::fs::remove_file(session_file(&data)).unwrap();
    two_starts_without(&data.join("session/session.bak"));
    // The copy is from the start before, and the note is found by its text.
    check_tabs(&data, &["a.txt", "Meanwhile", "Later", "My note"]);
}

#[test]
fn a_list_of_tabs_that_another_program_holds_for_a_second_is_waited_for() {
    let data = two_files_and_a_note();
    let held = hold(&session_file(&data));
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(1));
        drop(held);
    });
    let app = start_on(&data);
    assert_eq!(app.tabs(), ["a.txt", "b.txt", "My note"]);
    assert!(!app.sees("Dismiss"), "{:?}", app.labels());
    release.join().unwrap();
}

#[test]
fn the_list_of_another_window_waits_until_it_can_be_read() {
    let data = folder();
    let first = start_on(&data);
    let mut second = start_in(Some(data.clone()), vec![file("a.txt", "A")]);
    note(&mut second, "My note");
    drop(second);
    drop(first);
    let held = hold(&data.join("session-2/session.json"));
    let app = start_on(&data);
    assert_eq!(app.tabs(), ["New note"]);
    assert!(is_told(&app, "Some tabs of another window couldn't be restored yet"));
    drop(app);
    drop(held);
    let app = start_on(&data);
    assert_eq!(app.tabs(), ["New note", "a.txt", "My note"]);
}

/// The list of the second folder stays when not all in it could be moved. It is old then, so a
/// later start does not go on with it.
#[test]
fn changes_from_two_starts_without_the_list_are_both_kept() {
    let data = two_files_and_a_note();
    let plan = file("plan.txt", "plan");
    let write = |text: &str| {
        let mut app = start_in(Some(data.clone()), vec![plan.clone()]);
        assert!(is_told(&app, TOLD), "{:?}", app.labels());
        app.type_text(text);
        note(&mut app, &format!("Note of {text}"));
    };
    let held = hold(&session_file(&data));
    write("first ");
    drop(held);
    let is_note = |path: &PathBuf| std::fs::read_to_string(path).is_ok_and(|text| text.starts_with("Note"));
    let mut files = std::fs::read_dir(data.join("session-2"))
        .unwrap()
        .map(|f| f.unwrap().path());
    let held = hold(&files.find(is_note).unwrap());
    assert!(is_told(&start_on(&data), "Some tabs of another window"));
    drop(held);
    let held = hold(&session_file(&data));
    write("second ");
    drop(held);
    let mut app = start_on(&data);
    let mut texts = Vec::new();
    for _ in app.tabs() {
        texts.push(app.text());
        app.ctrl(Key::Tab);
    }
    for text in [
        "first plan",
        "second plan",
        "Note of first ",
        "Note of second ",
        "My note",
    ] {
        assert!(texts.iter().any(|t| t == text), "{text} is not in {texts:?}");
    }
}

#[test]
fn settings_that_cannot_be_read_now_are_not_replaced() {
    let data = folder();
    let mut app = start_in(Some(data.clone()), vec![file("a.txt", "A")]);
    app.command("Use the dark theme");
    drop(app);
    let files = ["settings.json", "recent.json"].map(|name| data.join(name));
    let before = files.each_ref().map(|path| std::fs::read(path).unwrap());
    let held = files.each_ref().map(|path| hold(path));
    let mut app = start_in(Some(data), vec![file("b.txt", "B")]);
    drop(held);
    app.command("Use the light theme");
    drop(app);
    assert_eq!(files.map(|path| std::fs::read(path).unwrap()), before);
}

/// The copy of a damaged list is old, but what the list of another window says is not.
#[test]
fn a_failed_save_in_another_window_is_told_beside_a_damaged_list() {
    let data = folder();
    let first = start_on(&data);
    drop(start_in(Some(data.clone()), vec![file("a.txt", "A")]));
    drop(first);
    let second = data.join("session-2/session.json");
    let list = std::fs::read_to_string(&second).unwrap();
    std::fs::write(
        &second,
        list.replace("\"not_saved\": []", "\"not_saved\": [\"plan.txt\"]"),
    )
    .unwrap();
    std::fs::write(session_file(&data), "{").unwrap();
    let app = start_on(&data);
    assert!(is_told(&app, "The list of open tabs was damaged."));
    assert!(is_told(&app, "Couldn't save plan.txt before NotepadP2 closed."));
}
