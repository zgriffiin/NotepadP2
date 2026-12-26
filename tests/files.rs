//! Opening and saving files.

mod common;

use common::{TestApp, file, folder, start, start_with};
use egui::Key;
use notepadp2::app::files::Dialogs;
use std::path::PathBuf;

/// Saves with Ctrl+S and waits until it is done.
fn save(app: &mut TestApp) {
    app.ctrl(Key::S);
    app.wait("the save", |app| !app.app().is_busy());
}

#[test]
fn a_save_keeps_the_line_ends_and_the_byte_order_mark() {
    let cases: [(&str, &[u8], &[u8]); 4] = [
        ("windows.txt", b"one\r\ntwo\r\n", b"!one\r\ntwo\r\n"),
        ("unix.txt", b"one\ntwo\n", b"!one\ntwo\n"),
        ("mixed.txt", b"one\r\ntwo\nthree", b"!one\r\ntwo\nthree"),
        ("marked.txt", b"\xEF\xBB\xBFone\r\n", b"\xEF\xBB\xBF!one\r\n"),
    ];
    for (name, content, expected) in cases {
        let path = file(name, content);
        let mut app = start_with(vec![path.clone()]);
        app.type_text("!");
        assert!(app.sees(&format!("{name} (unsaved changes)")));
        save(&mut app);
        assert!(app.sees(name), "{name} has no unsaved changes after the save");
        assert_eq!(std::fs::read(&path).unwrap(), expected, "{name}");
    }
}

#[test]
fn a_note_is_saved_where_the_user_chooses() {
    thread_local!(static CHOSEN: std::cell::RefCell<PathBuf> = std::cell::RefCell::default());
    let path = folder().join("agenda.md");
    CHOSEN.set(path.clone());
    let mut app = start();
    app.app_mut().set_dialogs(Dialogs {
        open: Vec::new,
        save: |name| (name == "Agenda for Monday.txt").then(|| CHOSEN.with_borrow(PathBuf::clone)),
    });
    app.type_text("# Agenda for Monday");
    assert_eq!(app.tabs(), ["Agenda for Monday"]);
    save(&mut app);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Agenda for Monday");
    assert_eq!(app.tabs(), ["agenda.md"]);
}

#[test]
fn a_file_opens_once_and_a_missing_file_is_reported() {
    let (a, b) = (file("a.txt", "a"), file("b.txt", "b"));
    let mut app = start_with(vec![a.clone()]);
    app.app_mut().open(vec![b, a, folder().join("gone.txt")]);
    app.wait("the files", |app| !app.app().is_busy());
    assert_eq!(app.tabs(), ["a.txt", "b.txt"]);
    assert!(
        app.labels()
            .iter()
            .any(|l| l.starts_with("Couldn't open") && l.contains("gone.txt"))
    );
    app.click("Dismiss");
    assert!(!app.sees("Dismiss"));
}
