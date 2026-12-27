//! Files of the app that another program holds, or that are gone, and questions that come while
//! a file is saved. No text may be lost.

mod common;

use common::data::{hold, note, session_file, session_json, start_on, text_file, texts};
use common::{TestApp, file, folder, start_in, start_with};
use egui::Key;
use egui_kittest::kittest::Queryable;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::path::Path;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::ERROR_IO_PENDING;
use windows_sys::Win32::System::IO::{DeviceIoControl, OVERLAPPED};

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

/// The files whose problem shows, in the order on screen.
fn told(app: &TestApp) -> Vec<String> {
    let labels = app.labels().into_iter().filter(|l| l.starts_with("Couldn't open"));
    labels
        .map(|l| l[l.find("gone").unwrap()..l.find(".txt").unwrap()].to_owned())
        .collect()
}

#[test]
fn the_warning_that_notes_are_not_backed_up_stays_beside_other_messages() {
    let problem = "Couldn't back up your notes and unsaved changes.";
    let data = folder();
    let mut app = start_on(&data);
    note(&mut app, "0");
    drop(app);
    let mut app = start_on(&data);
    let gone: Vec<_> = (1..=6).map(|i| folder().join(format!("gone{i}.txt"))).collect();
    app.app_mut().open(gone.clone());
    wait(&mut app);
    assert_eq!(told(&app), ["gone6", "gone5", "gone4"], "the newest ones show");
    // One that comes again shows again.
    app.app_mut().open(gone[..1].to_vec());
    wait(&mut app);
    let held = hold(&text_file(&data, "0"));
    app.click("0");
    app.type_text("1");
    app.wait("the warning", |app| is_told(app, problem));
    app.ctrl(Key::N);
    app.command("Close other tabs");
    assert!(is_told(&app, "1 tab closed.") && is_told(&app, problem));
    assert_eq!(told(&app), ["gone1", "gone6"]);
    assert!(app.sees("Dismiss to see 4 more problems."), "{:?}", app.labels());
    // It goes away when the notes are backed up again. The other problems stay.
    drop(held);
    app.wait("the end of the warning", |app| !is_told(app, problem));
    for shown in [&["gone1", "gone6", "gone5"][..], &["gone4", "gone3", "gone2"], &[]] {
        assert_eq!(told(&app), shown);
        app.press(Key::Escape);
    }
}

/// No problem goes away before it could be read.
#[test]
fn long_problems_fit_in_the_smallest_window() {
    let mut app = start_with(Vec::new());
    app.harness.set_size(egui::vec2(480.0, 320.0));
    let long = "Permit fees, final version ".repeat(5);
    let gone = (1..=4).map(|i| folder().join(format!("gone{i}.txt {long}.txt")));
    app.app_mut().open(gone.collect());
    wait(&mut app);
    let mut seen = Vec::new();
    while app.sees("Dismiss") {
        let labels = app.labels();
        for label in labels
            .iter()
            .filter(|l| l.starts_with("Couldn't") || l.starts_with("Dismiss"))
        {
            let place = app.rect(label);
            assert!(place.top() > 0.0 && place.bottom() < 320.0, "{label} is at {place}");
        }
        seen.extend(told(&app));
        app.press(Key::Escape);
    }
    assert_eq!(seen, ["gone4", "gone3", "gone2", "gone1"]);

    // One that comes in the moment of the click stays.
    app.app_mut().tell("Couldn't open gone5.txt.", true);
    app.settle();
    app.harness.get_by_label("Dismiss").click_accesskit();
    app.app_mut().tell("Couldn't open gone6.txt.", true);
    app.settle();
    assert_eq!(told(&app), ["gone6"]);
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
fn a_closed_note_of_another_window_comes_back_once() {
    let data = folder();
    let first = start_on(&data);
    let mut second = start_on(&data);
    note(&mut second, "Held");
    note(&mut second, "Closed");
    second.ctrl(Key::W);
    drop(second);
    drop(first);
    let texts = std::fs::read_dir(data.join("session-2"))
        .unwrap()
        .map(|f| f.unwrap().path());
    let is_held = |p: &std::path::PathBuf| std::fs::read(p).is_ok_and(|text| text == b"Held");
    let held = hold(&texts.into_iter().find(is_held).unwrap());

    let mut app = start_on(&data);
    app.ctrl_shift(Key::T);
    wait(&mut app);
    assert_eq!(app.shown(), "Closed");
    drop(app);
    drop(held);
    // The list of the other window is read again. The note is known, and not closed there now.
    let mut app = start_on(&data);
    app.ctrl_shift(Key::T);
    wait(&mut app);
    assert_eq!(app.tabs(), ["New note", "Closed", "Held"]);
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

/// Asks Windows to tell when another program opens the file, and does not answer. Until this is
/// dropped, everyone who opens it waits, as for a server that hangs.
struct Hanging {
    _file: OwnedHandle,
    _state: Box<OVERLAPPED>,
}

impl Hanging {
    fn new(path: &Path) -> Self {
        const OVERLAPPED_ACCESS: u32 = 0x4000_0000;
        const REQUEST_LEVEL_1: u32 = 0x0009_0000;
        let mut options = std::fs::OpenOptions::new();
        let file = options.read(true).custom_flags(OVERLAPPED_ACCESS).open(path).unwrap();
        let handle = OwnedHandle::from(file);
        let mut state = Box::<OVERLAPPED>::default();
        let (none, mut length) = (std::ptr::null_mut(), 0);
        // SAFETY: the state lives as long as the handle, and there are no other buffers.
        let done = unsafe {
            let handle = handle.as_raw_handle();
            DeviceIoControl(handle, REQUEST_LEVEL_1, none, 0, none, 0, &mut length, &mut *state)
        };
        let is_waiting = std::io::Error::last_os_error().raw_os_error() == Some(ERROR_IO_PENDING as i32);
        assert!(done == 0 && is_waiting);
        Self {
            _file: handle,
            _state: state,
        }
    }
}

#[test]
fn closing_right_after_ctrl_s_waits_for_the_save() {
    let data = folder();
    let path = file("plan.md", "old");
    let mut app = start_in(Some(data.clone()), vec![path.clone()]);
    app.type_text("!");
    // The file answers after two seconds.
    let (ready, is_ready) = std::sync::mpsc::channel();
    let slow = path.clone();
    let answer = std::thread::spawn(move || {
        let hanging = Hanging::new(&slow);
        ready.send(()).unwrap();
        std::thread::sleep(Duration::from_secs(2));
        drop(hanging);
    });
    is_ready.recv().unwrap();
    app.ctrl(Key::S);
    assert!(app.app().is_busy());
    drop(app);
    answer.join().unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "!old");
    let app = start_on(&data);
    assert!(app.sees("plan.md") && !is_told(&app, "Couldn't save"));
}

#[test]
fn a_save_that_hangs_or_fails_while_the_app_closes_is_told_at_the_next_start() {
    for hangs in [true, false] {
        let data = folder();
        let path = file("plan.md", "old");
        let mut app = start_in(Some(data.clone()), vec![path.clone()]);
        app.type_text("!");
        let hanging = hangs.then(|| Hanging::new(&path));
        let held = (!hangs).then(|| hold(&path));
        app.harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::S);
        app.harness.step();
        let start = Instant::now();
        drop(app);
        assert!(start.elapsed() < Duration::from_secs(20), "it closes all the same");

        let mut app = start_on(&data);
        let told = format!("Couldn't save {} before NotepadP2 closed.", path.display());
        assert!(is_told(&app, &told), "{:?}", app.labels());
        assert_eq!(app.shown(), "!old");
        assert!(app.sees("plan.md (unsaved changes)"));
        app.press(Key::Escape);
        drop(app);
        assert!(!is_told(&start_on(&data), "Couldn't save"), "it is told once");
        drop((hanging, held));
    }
}

#[test]
fn a_failed_save_without_changes_is_not_told_at_the_next_start() {
    let data = folder();
    let path = file("plan.md", "old");
    let mut app = start_in(Some(data.clone()), vec![path.clone()]);
    let held = hold(&path);
    app.harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::S);
    app.harness.step();
    drop(app);
    drop(held);
    assert!(!is_told(&start_on(&data), "Couldn't save"));
}

#[test]
fn format_that_ends_after_its_tab_was_closed_changes_no_other_version() {
    let long = format!("[{}0]", "{\"permit\": 1042, \"issued\": true},".repeat(40_000));
    let path = file("permits.json", &long);
    let mut app = start_with(vec![path.clone()]);
    app.press_with(egui::Modifiers::ALT | egui::Modifiers::SHIFT, Key::F);
    app.ctrl(Key::W);
    assert!(!app.app().is_checked(), "Format still runs");
    std::fs::write(&path, "[\"newer\"]").unwrap();
    app.ctrl_shift(Key::T);
    wait(&mut app);
    app.wait("the end of Format", |app| app.app().is_checked());
    assert_eq!(app.text(), "[\"newer\"]");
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
