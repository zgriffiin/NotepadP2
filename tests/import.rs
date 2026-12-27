//! "Import tabs from Notepad++", from a made-up folder of Notepad++.

mod common;

use common::{TestApp, file, folder, start_beside};
use egui::Key;
use std::path::{Path, PathBuf};

fn wait(app: &mut TestApp) {
    app.wait("the files", |app| !app.app().is_busy());
}

fn import(app: &mut TestApp) {
    app.command("Import tabs from Notepad++");
    wait(app);
}

/// Every file in a folder, with its content and the time it was changed.
fn everything_in(folder: &Path) -> Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap().map(Result::unwrap) {
        if entry.path().is_dir() {
            found.extend(everything_in(&entry.path()));
        } else {
            let changed = entry.metadata().unwrap().modified().unwrap();
            found.push((entry.path(), std::fs::read(entry.path()).unwrap(), changed));
        }
    }
    found
}

/// An entry of the session: its name, its unsaved text, and more attributes.
fn entry(notepad: &Path, name: &str, unsaved: Option<&str>, more: &str) -> String {
    let short = Path::new(name).file_name().unwrap().to_str().unwrap();
    let backup = unsaved.map(|text| {
        let path = notepad.join("backup").join(format!("{short}@2026-01-02_030405"));
        std::fs::write(&path, text).unwrap();
        path.display().to_string().replace('&', "&amp;")
    });
    format!(
        "<File {more} lang=\"None\" filename=\"{}\" backupFilePath=\"{}\" />\r\n",
        name.replace('&', "&amp;"),
        backup.unwrap_or_default()
    )
}

fn write_session(notepad: &Path, entries: &[String], in_view: usize) {
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<NotepadPlus>\r\n<Session activeView=\"0\">\r\n\
         <mainView activeIndex=\"{in_view}\">\r\n{}</mainView>\r\n<subView activeIndex=\"0\" />\r\n</Session>\r\n</NotepadPlus>",
        entries.concat()
    );
    std::fs::write(notepad.join("session.xml"), xml).unwrap();
}

fn notepad_folder() -> PathBuf {
    let notepad = folder();
    std::fs::create_dir(notepad.join("backup")).unwrap();
    notepad
}

#[test]
fn the_tabs_of_notepad_plus_plus_come_over_once() {
    let notepad = notepad_folder();
    let entry = |name: &str, unsaved, more| entry(&notepad, name, unsaved, more);
    let (clean, changed) = (file("R&D notes.txt", "on disk"), file("plan.md", "old"));
    let gone = folder().join("gone.sql");
    let long: String = (0..300).map(|i| format!("Line {i}\r\n")).collect();
    let entries = [
        entry("new 1", Some("Shopping list\r\nmilk"), "tabPinned=\"yes\""),
        entry("Ideas & plans", Some("👷 é here"), "startPos=\"7\" endPos=\"7\""),
        entry("new 12", None, ""),
        entry(clean.to_str().unwrap(), None, ""),
        entry(gone.to_str().unwrap(), None, ""),
        entry(changed.to_str().unwrap(), Some("new and old"), ""),
        entry(
            "new 7",
            Some(&long),
            "firstVisibleLine=\"200\" startPos=\"20\" endPos=\"20\"",
        ),
    ];
    write_session(&notepad, &entries, 6);

    let mut app = start_beside(folder(), notepad);
    let offer = "Import 6 open tabs from Notepad++, including unsaved notes and changes? Notepad++ is not changed. \
                 You can also do this later from All commands (Ctrl+Shift+P).";
    assert!(app.sees(offer));
    app.click("Import tabs");
    wait(&mut app);
    let tabs = ["Shopping list", "Ideas & plans", "R&D notes.txt", "plan.md", "Line 0"];
    assert_eq!(app.tabs(), tabs);
    let pinned: Vec<bool> = app.app().tabs.iter().map(|t| t.pinned).collect();
    assert_eq!(pinned, [true, false, false, false, false]);
    assert!(app.shown().starts_with("Line 200\n"), "the tab in view, at its place");
    assert_eq!(app.app().tab().doc.selection().head, 18, "20 bytes with two line ends");
    app.click("Ideas & plans");
    app.type_text("|");
    assert_eq!(app.text(), "👷 é| here");
    app.click("plan.md (unsaved changes)");
    assert_eq!(app.text(), "new and old");
    let told = format!(
        "Imported 5 tabs from Notepad++. Couldn't open {}. It is still in Notepad++.",
        gone.display()
    );
    assert!(app.sees(&told), "{:?}", app.labels());
}

#[test]
fn the_offer_fits_a_narrow_window() {
    let notepad = notepad_folder();
    write_session(&notepad, &[entry(&notepad, "new 1", Some("Text"), "")], 0);
    let mut app = start_beside(folder(), notepad);
    app.harness.set_size(egui::vec2(480.0, 320.0));
    app.settle();
    let offer = app.labels().into_iter().find(|l| l.starts_with("Import 1 open tab"));
    let (text, first, second) = (app.rect(&offer.unwrap()), app.rect("Import tabs"), app.rect("Not now"));
    assert!(text.left() > 0.0 && text.right() <= first.left());
    assert!(first.right() <= second.left() && second.right() < 480.0);
}

#[test]
fn a_second_import_brings_nothing_twice() {
    let notepad = notepad_folder();
    let path = file("plan.md", "text");
    let entries = [
        entry(&notepad, "new 1", Some("Shopping list"), ""),
        entry(&notepad, "new 2", Some("Budget"), ""),
        entry(&notepad, path.to_str().unwrap(), None, ""),
    ];
    write_session(&notepad, &entries, 0);
    let before = everything_in(&notepad);
    let data = folder();
    let mut app = start_beside(data.clone(), notepad.clone());
    app.click("Import tabs");
    wait(&mut app);
    assert_eq!(app.tabs(), ["Shopping list", "Budget", "plan.md"]);
    drop(app);

    let mut app = start_beside(data, notepad.clone());
    assert!(!app.sees("Import tabs"), "it is offered on the first start only");
    app.click("Shopping list");
    app.ctrl(Key::W);
    let left = app.tabs();
    import(&mut app);
    assert_eq!(app.tabs(), left, "nothing comes twice, also not what was closed here");
    assert_eq!(everything_in(&notepad), before, "Notepad++ stays as it was");
}

#[test]
fn text_that_changed_in_notepad_plus_plus_later_is_not_missed() {
    let notepad = notepad_folder();
    let write = |texts: [&str; 2]| {
        let entries = [("new 1", texts[0]), ("new 2", texts[1])];
        write_session(
            &notepad,
            &entries.map(|(name, text)| entry(&notepad, name, Some(text), "")),
            0,
        );
    };
    write(["Left alone", "Changed here"]);
    let mut app = start_beside(folder(), notepad.clone());
    app.click("Not now");
    assert!(!app.sees("Import tabs"));
    import(&mut app);
    app.click("Changed here");
    app.type_text("Also ");
    write(["Left alone, longer", "Changed there"]);
    import(&mut app);
    // A note that was not changed here is brought up to date. Otherwise both are kept.
    assert_eq!(app.tabs(), ["Left alone, longer", "Also Changed here", "Changed there"]);
    import(&mut app);
    assert_eq!(app.tabs().len(), 3);
}

#[test]
fn an_import_into_an_open_file_does_not_let_a_save_replace_a_newer_version() {
    let notepad = notepad_folder();
    let path = file("plan.md", "newer");
    // Notepad++ read the file at another time than that of the version on disk.
    let stale = "originalFileLastModifTimestamp=\"1\" originalFileLastModifTimestampHigh=\"1\"";
    let name = path.to_str().unwrap();
    write_session(
        &notepad,
        &[entry(&notepad, name, Some("older\r\nand edited"), stale)],
        0,
    );
    let mut app = start_beside(folder(), notepad);
    app.app_mut().open(vec![path.clone()]);
    wait(&mut app);
    import(&mut app);
    assert_eq!(app.text(), "older\nand edited");
    app.ctrl(Key::S);
    app.wait("the question", |app| app.sees("Keep my version"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "newer");
    app.click("Keep my version");
    app.ctrl(Key::S);
    wait(&mut app);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "older\r\nand edited");
}

#[test]
fn an_import_leaves_a_note_alone_that_became_a_file_here() {
    static PLACE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    PLACE.set(folder().join("list.txt")).unwrap();
    let notepad = notepad_folder();
    let write = |text| write_session(&notepad, &[entry(&notepad, "new 1", Some(text), "")], 0);
    write("Shopping");
    let mut app = start_beside(folder(), notepad.clone());
    import(&mut app);
    app.app_mut().set_dialogs(notepadp2::app::files::Dialogs {
        open: Vec::new,
        save: |_| PLACE.get().cloned(),
    });
    app.type_text("My ");
    app.ctrl(Key::S);
    wait(&mut app);
    write("Shopping, changed there");
    import(&mut app);
    assert_eq!(app.tabs(), ["list.txt", "Shopping, changed there"]);
    app.click("list.txt");
    assert_eq!(app.text(), "My Shopping");
}

#[test]
fn an_empty_note_of_notepad_plus_plus_can_get_text_later() {
    let notepad = notepad_folder();
    let write = |text| write_session(&notepad, &[entry(&notepad, "new 1", Some(text), "")], 0);
    write("");
    let mut app = start_beside(folder(), notepad.clone());
    import(&mut app);
    write("Text at last");
    import(&mut app);
    assert_eq!(app.tabs(), ["Text at last"]);
}

#[test]
fn without_tabs_of_notepad_plus_plus_nothing_is_offered() {
    let cases = [
        (None, "There is nothing new to import from Notepad++."),
        (
            Some("<NotepadPlus><Session"),
            "Couldn't import from Notepad++. Its list of tabs is damaged.",
        ),
        (
            Some("<NotepadPlus></NotepadPlus>"),
            "There is nothing new to import from Notepad++.",
        ),
    ];
    for (session, told) in cases {
        let notepad = folder();
        if let Some(xml) = session {
            std::fs::write(notepad.join("session.xml"), xml).unwrap();
        }
        let mut app = start_beside(folder(), notepad);
        assert!(!app.sees("Import tabs"));
        import(&mut app);
        assert!(app.sees(told), "{:?}", app.labels());
        assert_eq!(app.tabs(), ["New note"]);
    }
}

#[test]
fn an_import_leaves_the_keyboard_with_the_find_field() {
    let notepad = notepad_folder();
    let selected = entry(&notepad, "new 1", Some("Shopping list"), "startPos=\"0\" endPos=\"8\"");
    write_session(&notepad, &[selected], 0);
    let mut app = start_beside(folder(), notepad);
    app.click("Not now");
    app.type_text("My note");
    app.ctrl(Key::F);
    app.type_text("li");
    app.app_mut().import();
    wait(&mut app);
    assert_eq!(app.text(), "Shopping list");
    app.type_text("st");
    assert_eq!(app.text(), "Shopping list", "what is typed goes into the field");
    common::says(&mut app, "1 of 1");
}
