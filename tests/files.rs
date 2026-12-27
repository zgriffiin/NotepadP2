//! Opening and saving files.

mod common;

use common::{TestApp, file, folder, start, start_in, start_with};
use egui::Key;
use notepadp2::app::files::Dialogs;
use std::path::PathBuf;

/// Saves with Ctrl+S and waits until it is done.
fn save(app: &mut TestApp) {
    app.ctrl(Key::S);
    app.wait("the save", |app| !app.app().is_busy());
}

/// Every byte that a text in Windows-1252 can have.
fn windows_1252() -> Vec<u8> {
    let used = (0x20..=0xFF).filter(|b| *b != 0x7F);
    b"\xE9t\xE9\r\n".iter().copied().chain(used).collect()
}

fn utf16(text: &str, bytes: fn(u16) -> [u8; 2]) -> Vec<u8> {
    text.encode_utf16().flat_map(bytes).collect()
}

/// A file: its name, its byte order mark, the bytes after it, and what "!" is in it.
type Case = (&'static str, &'static [u8], Vec<u8>, &'static [u8]);

#[test]
fn a_save_changes_only_what_was_edited_in_every_encoding() {
    let text = "Größe 中文 👷\r\nzwei\r\n";
    let cases: Vec<Case> = vec![
        ("windows.txt", b"", b"one\r\ntwo\r\n".to_vec(), b"!"),
        ("unix.txt", b"", b"one\ntwo\n".to_vec(), b"!"),
        ("old-mac.txt", b"", b"one\rtwo\r".to_vec(), b"!"),
        ("mixed.txt", b"", b"one\r\ntwo\nthree\rfour\r\r\n\r\n".to_vec(), b"!"),
        ("empty.txt", b"", Vec::new(), b"!"),
        ("utf8.txt", b"", text.into(), b"!"),
        ("marked.txt", b"\xEF\xBB\xBF", text.into(), b"!"),
        ("only-mark.txt", b"\xEF\xBB\xBF", Vec::new(), b"!"),
        ("utf16le.txt", b"\xFF\xFE", utf16(text, u16::to_le_bytes), b"!\0"),
        ("utf16be.txt", b"\xFE\xFF", utf16(text, u16::to_be_bytes), b"\0!"),
        ("utf16le-no-mark.txt", b"", utf16("one\ntwo", u16::to_le_bytes), b"!\0"),
        ("utf16be-no-mark.txt", b"", utf16("one\ntwo", u16::to_be_bytes), b"\0!"),
        ("windows-1252.txt", b"", windows_1252(), b"!"),
        ("last-byte.txt", b"", b"caf\xE9".to_vec(), b"!"),
        (
            "some-zeros.log",
            b"",
            [b"07:12 INFO started\r\n".repeat(20), vec![0; 9]].concat(),
            b"!",
        ),
    ];
    for (name, mark, body, bang) in cases {
        let content = [mark, &body].concat();
        let path = file(name, &content);
        let mut app = start_with(vec![path.clone()]);
        save(&mut app);
        assert_eq!(std::fs::read(&path).unwrap(), content, "{name}, saved without a change");
        app.type_text("!");
        assert!(app.sees(&format!("{name} (unsaved changes)")));
        app.ctrl(Key::End);
        app.type_text("!");
        save(&mut app);
        assert!(app.sees(name), "{name} has no unsaved changes after the save");
        let expected = [mark, bang, &body, bang].concat();
        assert_eq!(std::fs::read(&path).unwrap(), expected, "{name}, edited");
    }
}

#[test]
fn edits_in_a_file_with_mixed_line_ends_keep_the_other_line_ends() {
    use egui::Modifiers;
    const CTRL: Modifiers = Modifiers::COMMAND;
    const NONE: Modifiers = Modifiers::NONE;
    // Keys, what is typed after them, and what the file holds then.
    type Edit = (&'static [(Modifiers, Key)], &'static str, &'static [u8]);
    let cases: [Edit; 8] = [
        (&[(NONE, Key::End)], "!", b"one!\r\ntwo\nthree\r\n"),
        (
            &[(NONE, Key::End), (NONE, Key::Enter)],
            "x",
            b"one\r\nx\r\ntwo\nthree\r\n",
        ),
        (
            &[(NONE, Key::ArrowDown), (NONE, Key::End), (NONE, Key::Enter)],
            "x",
            b"one\r\ntwo\nx\nthree\r\n",
        ),
        (&[(NONE, Key::End), (NONE, Key::Delete)], "-", b"one-two\nthree\r\n"),
        (&[(NONE, Key::End), (CTRL, Key::Delete)], "-", b"one-two\nthree\r\n"),
        (
            &[(NONE, Key::ArrowDown), (NONE, Key::Backspace)],
            "-",
            b"one-two\nthree\r\n",
        ),
        (
            &[(NONE, Key::ArrowDown), (CTRL, Key::Backspace)],
            "-",
            b"one-two\nthree\r\n",
        ),
        (
            &[(CTRL, Key::ArrowRight), (NONE, Key::ArrowRight)],
            "!",
            b"one\r\n!two\nthree\r\n",
        ),
    ];
    for (keys, typed, expected) in cases {
        let path = file("mixed.txt", b"one\r\ntwo\nthree\r\n");
        let mut app = start_with(vec![path.clone()]);
        assert_eq!(app.shown(), "one\ntwo\nthree\n");
        for (modifiers, key) in keys {
            app.press_with(*modifiers, *key);
        }
        app.type_text(typed);
        save(&mut app);
        let saved = std::fs::read(&path).unwrap();
        assert_eq!(
            String::from_utf8_lossy(&saved),
            String::from_utf8_lossy(expected),
            "{keys:?}"
        );
    }
}

#[test]
fn a_character_that_does_not_fit_the_encoding_is_reported_before_the_save() {
    let content = b"Caf\xE9 Z\xFCrich\r\n";
    let path = file("export.txt", content);
    let mut app = start_with(vec![path.clone()]);
    app.type_text("中");
    app.app_mut().save(false);
    app.press(Key::F1);
    app.wait("the question", |app| !app.app().is_busy());
    assert!(!app.sees("Find a command or an open tab"), "only the question is open");
    assert!(app.sees("Save export.txt as UTF-8?"));
    assert_eq!(std::fs::read(&path).unwrap(), content, "nothing is written yet");
    app.click("Cancel");
    assert!(app.sees("export.txt (unsaved changes)"));
    save(&mut app);
    app.click("Save as UTF-8");
    app.wait("the save", |app| !app.app().is_busy());
    assert!(app.sees("export.txt"));
    assert_eq!(std::fs::read(&path).unwrap(), "中Café Zürich\r\n".as_bytes());
}

#[test]
fn a_file_that_is_not_text_is_shown_but_never_changed() {
    let mut number = 1_u32;
    let compressed: Vec<u8> = std::iter::repeat_with(|| {
        number = number.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        number.to_be_bytes()[0]
    })
    .take(20_000)
    .collect();
    let program = [
        &b"MZ\x90\0\x03\0\0\0"[..],
        &[0; 300],
        b"This program cannot be run in DOS mode",
    ]
    .concat();
    let not_text = "is a binary file, so it is read-only in NotepadP2.";
    let damaged = "can't be read as text. It is read-only, because saving would lose those parts.";
    let cases: [(&str, Vec<u8>, &str); 5] = [
        ("export.xml", b"\xFF\xFE<\0a\0>\0\x3D\xD8<\0/\0a\0>\0".to_vec(), damaged),
        ("picture.png", compressed, not_text),
        ("program.exe", program, not_text),
        ("half-a-surrogate.txt", b"\xFF\xFEa\0\x3D\xD8b\0".to_vec(), damaged),
        ("cut-off.log", "Zürich 中".as_bytes()[..9].to_vec(), damaged),
    ];
    for (name, content, notice) in cases {
        let path = file(name, &content);
        let mut app = start_with(vec![path.clone()]);
        let labels = app.labels();
        let notice_shows = labels.iter().any(|l| l.contains(name) && l.ends_with(notice));
        assert!(notice_shows, "{labels:?}");
        let shown = app.text();
        app.type_text("x");
        app.paste("y");
        app.press(Key::Delete);
        app.press(Key::F1);
        assert!(!app.sees("Format"), "{name} cannot be laid out");
        app.press(Key::Escape);
        assert_eq!(app.text(), shown, "{name}");
        save(&mut app);
        assert!(app.sees(&format!("{name} is read-only, so there is nothing to save.")));
        assert_eq!(std::fs::read(&path).unwrap(), content, "{name}");
    }
}

#[test]
fn recent_files_are_in_the_commands_box_also_after_a_restart() {
    let data = folder();
    let (a, b) = (file("budget.sql", "select 1"), file("minutes.txt", "Minutes"));
    let mut app = start_in(Some(data.clone()), vec![a.clone(), b.clone()]);
    let entry = |path: &PathBuf| {
        let name = path.file_name().unwrap().to_string_lossy();
        format!("Open recent: {name} ({})", path.parent().unwrap().display())
    };
    app.press(Key::F1);
    app.type_text("recent");
    assert!(!app.sees(&entry(&a)), "it is open already");
    app.press(Key::Escape);
    app.ctrl(Key::W);
    app.ctrl(Key::W);
    drop(app);

    std::fs::remove_file(&b).unwrap();
    let mut app = start_in(Some(data), Vec::new());
    app.press(Key::F1);
    app.type_text("recent budget");
    assert!(!app.sees(&entry(&b)));
    app.press(Key::Enter);
    app.wait("the file", |app| !app.app().is_busy());
    assert_eq!(app.shown(), "select 1");
    app.press(Key::F1);
    // By its folder.
    let folder = b.parent().unwrap().file_name().unwrap().to_str().unwrap();
    app.type_text(&format!("minutes {folder}"));
    app.click(&entry(&b));
    app.wait("the file", |app| !app.app().is_busy());
    assert!(app.labels().iter().any(|l| l.starts_with("Couldn't open")));
    app.press(Key::F1);
    app.type_text("minutes");
    assert!(!app.sees(&entry(&b)), "a file that is gone leaves the list");
}

#[test]
fn files_sent_by_another_start_open_here_until_the_window_closes() {
    let mut app = start();
    let (postbox, inbox) = notepadp2::instance::inbox();
    let ctx = app.harness.ctx.clone();
    app.app_mut().receive_files(inbox, &ctx);
    assert!(postbox.post(vec![file("sent.txt", "sent")]));
    app.wait("the file", |app| app.tabs() == ["sent.txt"]);
    // A file that arrives just before the window closes keeps the window open.
    assert!(postbox.post(vec![file("late.txt", "late")]));
    ask_to_close(&mut app);
    app.wait("the file", |app| app.tabs() == ["sent.txt", "late.txt"]);
    // So does one that shows, but only just.
    ask_to_close(&mut app);
    app.settle();
    assert!(postbox.post(vec![file("later.txt", "later")]), "the window stays");
    app.wait("the file", |app| app.tabs() == ["sent.txt", "late.txt", "later.txt"]);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    ask_to_close(&mut app);
    assert!(
        !postbox.post(vec![file("too-late.txt", "")]),
        "a closing window declines"
    );
}

/// Closes the window as its close button does.
fn ask_to_close(app: &mut TestApp) {
    let viewport = app
        .harness
        .input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default();
    viewport.events.push(egui::ViewportEvent::Close);
    app.harness.step();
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
    app.app_mut().open(vec![b.clone(), b, a, folder().join("gone.txt")]);
    app.wait("the files", |app| !app.app().is_busy());
    assert_eq!(app.tabs(), ["a.txt", "b.txt"]);
    assert!(
        app.labels()
            .iter()
            .any(|l| l.starts_with("Couldn't open") && l.contains("gone.txt"))
    );
    app.click("Dismiss");
    assert!(!app.sees("Dismiss"));
    app.app_mut().open(vec![folder()]);
    app.wait("the folder", |app| !app.app().is_busy());
    assert!(app.labels().iter().any(|l| l.ends_with("It is a folder.")));
}

#[test]
fn a_place_chosen_while_a_save_runs_gets_the_file_too() {
    thread_local!(static CHOSEN: std::cell::RefCell<PathBuf> = std::cell::RefCell::default());
    let (path, other) = (file("plan.txt", "one"), folder().join("copy.txt"));
    CHOSEN.set(other.clone());
    let mut app = start_with(vec![path.clone()]);
    app.app_mut().set_dialogs(Dialogs {
        open: Vec::new,
        save: |_| Some(CHOSEN.with_borrow(PathBuf::clone)),
    });
    app.type_text("my ");
    app.app_mut().save(false);
    app.app_mut().save(true);
    app.wait("the saves", |app| !app.app().is_busy());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "my one");
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "my one");
    assert_eq!(app.tabs(), ["copy.txt"]);
}

#[test]
fn a_save_that_fails_after_its_tab_was_closed_is_reported() {
    let path = file("plan.txt", "one");
    let mut app = start_with(vec![path.clone()]);
    protect(&path, true);
    app.app_mut().save(false);
    app.ctrl(Key::W);
    app.wait("the problem", |app| app.sees("Dismiss"));
    protect(&path, false);
    let told = |l: &String| l.contains("plan.txt wasn't saved") && l.contains("Reopen closed tab");
    assert!(app.labels().iter().any(told));
}

/// Sets the "Read-only" box of a file in Windows.
fn protect(path: &std::path::Path, on: bool) {
    let mut permissions = std::fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(on);
    std::fs::set_permissions(path, permissions).unwrap();
}

#[test]
fn a_file_that_another_program_locks_stays_a_recent_file() {
    use std::os::windows::fs::OpenOptionsExt;
    let (data, path) = (folder(), file("budget.sql", "select 1"));
    let mut app = start_in(Some(data.clone()), vec![path.clone()]);
    app.ctrl(Key::W);
    drop(app);
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&path)
        .unwrap();
    let mut app = start_in(Some(data), vec![path.clone()]);
    assert!(app.labels().iter().any(|l| l.starts_with("Couldn't open")));
    drop(lock);
    app.press(Key::F1);
    app.type_text("recent budget");
    app.press(Key::Enter);
    app.wait("the file", |app| !app.app().is_busy());
    assert_eq!(app.shown(), "select 1");
}

#[test]
fn a_save_that_still_waits_when_its_tab_is_closed_is_reported() {
    thread_local!(static CHOSEN: std::cell::RefCell<PathBuf> = std::cell::RefCell::default());
    let (path, other) = (file("plan.txt", "one"), folder().join("copy.txt"));
    CHOSEN.set(other);
    let mut app = start_with(vec![path]);
    app.app_mut().set_dialogs(Dialogs {
        open: Vec::new,
        save: |_| Some(CHOSEN.with_borrow(PathBuf::clone)),
    });
    app.app_mut().save(false);
    app.app_mut().save(true);
    let id = app.app().tab().id;
    app.app_mut().close_tab(id);
    app.wait("the problem", |app| app.sees("Dismiss"));
    assert!(app.labels().iter().any(|l| l.contains("copy.txt wasn't saved")));
}

#[test]
fn files_opened_together_have_their_tabs_in_the_order_given() {
    let large = "A line of a large file\n".repeat(200_000);
    let names = ["large.txt", "b.txt", "a.txt", "c.txt"];
    let paths = names.map(|name| file(name, if name == "large.txt" { &large } else { name }));
    let app = start_with(paths.to_vec());
    assert_eq!(app.tabs(), names);
}

#[test]
fn a_save_keeps_the_permissions_and_the_mark_of_a_downloaded_file() {
    let path = file("plan.txt", "one");
    keeps_permissions_and_mark(&path);
    // A file cannot have more names than this, so the save cannot use another one.
    let (path, names) = (file("plan.txt", "one"), folder());
    let more = (0..2000).take_while(|n| std::fs::hard_link(&path, names.join(n.to_string())).is_ok());
    assert_eq!(more.count(), 1023);
    keeps_permissions_and_mark(&path);
}

fn keeps_permissions_and_mark(path: &std::path::Path) {
    let mark = format!("{}:Zone.Identifier", path.display());
    std::fs::write(&mark, "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
    let icacls = |more: &[&str]| {
        let run = std::process::Command::new("icacls").arg(path).args(more).output();
        String::from_utf8_lossy(&run.unwrap().stdout).into_owned()
    };
    let before = icacls(&[]);
    // "Everyone", by its number, because its name depends on the language of Windows.
    icacls(&["/grant", "*S-1-1-0:(R)"]);
    let granted = icacls(&[]);
    assert_ne!(granted, before);
    let mut app = start_with(vec![path.to_owned()]);
    app.type_text("my ");
    save(&mut app);
    assert_eq!(std::fs::read_to_string(path).unwrap(), "my one");
    assert!(std::fs::read_to_string(&mark).unwrap().contains("ZoneId=3"));
    assert_eq!(icacls(&[]), granted);
    let folder = std::fs::read_dir(path.parent().unwrap()).unwrap();
    assert_eq!(folder.count(), 1, "nothing is left beside the file");
}
