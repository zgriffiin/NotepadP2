//! What the app keeps between two starts. Each test starts the app on a data folder, works as a
//! user does, ends it, starts it again, and compares what is on screen.

mod common;

use common::data::{note, session_file, session_json, start_on, text_file, texts};
use common::{TestApp, file, folder, says, start_in};
use egui::Key;
use notepadp2::present::Kind;
use std::path::Path;

/// Every tab with what it shows, clicking through them.
fn all_shown(app: &mut TestApp) -> Vec<(String, String)> {
    let ids: Vec<u64> = app.app().tabs.iter().map(|t| t.id).collect();
    let show = |id| {
        app.app_mut().activate(id);
        app.settle();
        (app.app().tab().title(), app.shown())
    };
    ids.into_iter().map(show).collect()
}

#[test]
fn all_tabs_come_back_as_they_were() {
    let data = folder();
    let long: String = (0..500).map(|i| format!("Line {i}\n")).collect();
    let (clean, changed) = (file("export.xml", &long), file("plan.md", "# Plan\r\n"));
    let mut app = start_in(Some(data.clone()), vec![clean.clone()]);
    app.app_mut().open(vec![changed.clone()]);
    app.wait("the files", |app| app.tabs().len() == 2);
    app.type_text("My ");
    note(&mut app, "Council follow-up 👷\n");
    app.app_mut().tab_mut().set_kind(Kind::Markdown);
    app.command("Pin tab");
    app.ctrl(Key::N);
    note(&mut app, "Budget\n\nabc");
    app.press(Key::ArrowLeft);
    app.ctrl(Key::N);
    app.click("export.xml");
    app.press_with(egui::Modifiers::COMMAND, Key::End);
    for _ in 0..4 {
        app.press(Key::PageUp);
    }
    let (tabs, shown, caret) = (app.tabs(), app.shown(), app.app().tab().doc.selection());
    assert!(
        shown.contains("Line 350") && !shown.contains("Line 1\n"),
        "scrolled: {shown}"
    );
    let all = all_shown(&mut app);
    app.click("export.xml");
    drop(app);

    let mut app = start_on(&data);
    assert_eq!(app.tabs(), tabs);
    assert_eq!(app.shown(), shown, "the same tab at the same place");
    assert_eq!(app.app().tab().doc.selection(), caret);
    assert!(app.sees("plan.md (unsaved changes)") && app.sees("export.xml"));
    assert_eq!(all_shown(&mut app), all);
    let kept = app
        .app()
        .tabs
        .iter()
        .find(|t| t.title().starts_with("Council"))
        .unwrap();
    assert!(kept.pinned && kept.kind == Kind::Markdown);
    app.click("Budget");
    app.type_text("!");
    assert_eq!(app.text(), "Budget\n\nab!c", "typing goes on at the caret");
}

#[test]
fn unsaved_changes_of_a_file_come_back_until_they_are_saved() {
    let data = folder();
    let path = file("plan.md", "# Plan\r\n");
    let mut app = start_in(Some(data.clone()), vec![path.clone()]);
    app.type_text("My ");
    drop(app);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"# Plan\r\n",
        "closing writes no file of the user"
    );
    let mut app = start_on(&data);
    assert!(app.sees("plan.md (unsaved changes)"));
    app.type_text("own ");
    app.ctrl(Key::S);
    // The window closes while the file is still being written.
    drop(app);
    // The formatted view has the caret in the heading, after its hidden sign.
    assert_eq!(std::fs::read(&path).unwrap(), b"# My own Plan\r\n");
    let app = start_on(&data);
    assert!(app.sees("plan.md"), "it has no unsaved changes: {:?}", app.labels());
    assert!(texts(&data).is_empty(), "its text is in the file");
}

#[test]
fn closed_tabs_come_back_for_30_days() {
    let data = folder();
    let path = file("log.txt", "from the file");
    let mut app = start_in(Some(data.clone()), vec![path.clone()]);
    note(&mut app, "First");
    note(&mut app, "Second");
    app.ctrl(Key::W);
    app.ctrl(Key::W);
    app.ctrl(Key::W);
    assert_eq!(app.tabs(), ["New note"]);
    drop(app);

    let mut app = start_on(&data);
    assert_eq!(app.tabs(), ["New note"]);
    app.ctrl_shift(Key::T);
    app.wait("the file", |app| !app.app().is_busy());
    assert_eq!((app.tabs().len(), app.shown().as_str()), (2, "from the file"));
    app.ctrl_shift(Key::T);
    app.wait("the text", |app| !app.app().is_busy());
    assert_eq!(app.shown(), "First");
    drop(app);

    // "Second" was closed 29 days ago, and then 31 days ago.
    for (days, there) in [(29, true), (31, false)] {
        let mut json = session_json(&data);
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
        json["closed"][0]["at"] = (now - days * 24 * 60 * 60).into();
        std::fs::write(session_file(&data), json.to_string()).unwrap();
        drop(start_on(&data));
        let kept = texts(&data)
            .iter()
            .any(|p| std::fs::read_to_string(p).unwrap() == "Second");
        assert_eq!(kept, there, "after {days} days");
    }
    let mut app = start_on(&data);
    app.press(Key::F1);
    app.type_text("Reopen");
    assert!(!app.sees("Reopen closed tab"), "there is no closed tab any more");
}

#[test]
fn closing_a_file_with_unsaved_changes_asks() {
    // The answer, whether the tab is still open, and the file after it.
    let cases = [
        ("Save", false, "!old"),
        ("Don't save", false, "old"),
        ("Cancel", true, "old"),
    ];
    for (answer, open, content) in cases {
        let data = folder();
        let path = file("plan.md", "old");
        let mut app = start_in(Some(data.clone()), vec![path.clone()]);
        app.type_text("!");
        app.ctrl(Key::N);
        app.click("Close plan.md");
        assert!(app.sees("Save changes to plan.md?"));
        app.type_text("x");
        app.ctrl(Key::Z);
        app.click(answer);
        app.wait("the save", |app| !app.app().is_busy());
        assert!(!app.sees("Save changes to plan.md?"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content, "{answer}");
        let tabs: &[&str] = if open { &["plan.md", "New note"] } else { &["New note"] };
        assert_eq!(app.tabs(), tabs, "{answer}");
        if open {
            assert_eq!(app.text(), "!old", "the text did not change behind the question");
        } else {
            app.ctrl_shift(Key::T);
            app.wait("the file", |app| !app.app().is_busy());
            assert_eq!(app.shown(), content, "it opens again as it is on disk");
        }
    }
}

#[test]
fn the_keyboard_answers_the_question_and_a_failed_save_closes_nothing() {
    let path = file("plan.md", "old");
    let mut app = start_in(None, vec![path.clone()]);
    app.type_text("!");
    app.ctrl(Key::W);
    app.press(Key::Escape);
    assert_eq!(app.tabs(), ["plan.md"]);

    let mut only_read = std::fs::metadata(&path).unwrap().permissions();
    only_read.set_readonly(true);
    std::fs::set_permissions(&path, only_read.clone()).unwrap();
    app.ctrl(Key::W);
    app.press(Key::Enter);
    app.wait("the save", |app| !app.app().is_busy());
    assert!(app.labels().iter().any(|l| l.starts_with("Couldn't save")));
    assert_eq!((app.tabs(), app.text().as_str()), (vec!["plan.md".into()], "!old"));

    #[allow(clippy::permissions_set_readonly_false)] // Windows only.
    only_read.set_readonly(false);
    std::fs::set_permissions(&path, only_read).unwrap();
    app.ctrl(Key::W);
    app.press(Key::Enter);
    app.wait("the save", |app| !app.app().is_busy());
    assert_eq!(app.tabs(), ["New note"]);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "!old");
}

/// Something that happens to the files of the app.
type Damage = fn(&Path);

#[test]
fn damaged_files_of_the_app_cost_one_tab_at_most() {
    let half = |data: &Path| {
        let bytes = std::fs::read(session_file(data)).unwrap();
        std::fs::write(session_file(data), &bytes[..bytes.len() / 2]).unwrap();
    };
    let one_tab = |data: &Path| {
        let mut json = session_json(data);
        json["tabs"][1] = "damaged".into();
        std::fs::write(session_file(data), json.to_string()).unwrap();
    };
    let cases: [(&str, Damage, &[&str]); 9] = [
        ("half a list of tabs", half, &["One", "Two", "Three"]),
        (
            "no list",
            |d| std::fs::remove_file(session_file(d)).unwrap(),
            &["One", "Two", "Three"],
        ),
        (
            "no list and a damaged copy",
            |d| {
                std::fs::write(session_file(d), [0; 500]).unwrap();
                std::fs::write(d.join("session/session.bak"), "{").unwrap();
            },
            &["One", "Two", "Three"],
        ),
        ("a damaged tab in the list", one_tab, &["One", "Three", "Two"]),
        (
            "a text that is gone",
            |d| std::fs::remove_file(text_file(d, "Two")).unwrap(),
            &["One", "Three"],
        ),
        (
            "an empty text",
            |d| std::fs::write(text_file(d, "Two"), "").unwrap(),
            &["One", "New note", "Three"],
        ),
        (
            "a text with other bytes",
            |d| std::fs::write(text_file(d, "Two"), b"\xFFTwo").unwrap(),
            &["One", "\u{FFFD}Two", "Three"],
        ),
        (
            "a half-written file",
            |d| std::fs::write(d.join("session/.notepadp2-1-0.tmp"), "Tw").unwrap(),
            &["One", "Two", "Three"],
        ),
        (
            "damaged settings",
            |d| std::fs::write(d.join("settings.json"), "{").unwrap(),
            &["One", "Two", "Three"],
        ),
    ];
    for (what, damage, tabs) in cases {
        let data = folder();
        let mut app = start_on(&data);
        for text in ["One", "Two", "Three"] {
            note(&mut app, text);
        }
        drop(app);
        damage(&data);
        for start in ["first", "second"] {
            let app = start_on(&data);
            assert_eq!(app.tabs(), tabs, "{what}, {start} start");
        }
        assert!(!data.join("session/.notepadp2-1-0.tmp").exists());
    }
}

#[test]
fn a_text_that_was_written_just_before_a_crash_is_found() {
    let data = folder();
    let path = file("plan.md", "old");
    let mut app = start_in(Some(data.clone()), vec![path]);
    note(&mut app, "Known");
    app.ctrl(Key::N);
    drop(app);
    let json = session_json(&data);
    // The app ended after it wrote these texts and before it wrote the list of tabs.
    let id = |index: usize| json["tabs"][index]["id"].as_u64().unwrap();
    let new = id(2) + 1000;
    for (tab, text) in [(id(0), "old and new"), (id(2), "Just typed"), (new, "A new tab")] {
        std::fs::write(data.join(format!("session/{tab}-{}.txt", new + 1)), text).unwrap();
    }
    let mut app = start_on(&data);
    assert_eq!(app.tabs(), ["plan.md", "Known", "Just typed", "A new tab"]);
    app.click("plan.md (unsaved changes)");
    assert_eq!(app.shown(), "old and new");
}

#[test]
fn a_file_that_cannot_be_opened_keeps_its_tab() {
    let data = folder();
    let path = file("on-the-network.txt", "text");
    let mut app = start_in(Some(data.clone()), vec![path.clone()]);
    app.press(Key::End);
    drop(app);
    let away = path.with_extension("away");
    std::fs::rename(&path, &away).unwrap();
    for _ in 0..2 {
        let mut app = start_on(&data);
        assert_eq!(app.tabs(), ["on-the-network.txt"]);
        assert!(app.labels().iter().any(|l| l.starts_with("Couldn't open")));
        app.type_text("lost?");
        app.ctrl(Key::S);
        assert!(!path.exists(), "nothing is saved in place of the file");
    }
    let mut app = start_on(&data);
    // A file that is not there is not searched, and the app says so.
    app.ctrl(Key::H);
    app.type_text("text");
    says(&mut app, "on-the-network.txt is not open yet, so it was not searched");
    // Also not with a pattern that an empty text would match.
    app.click("Regular expression");
    app.ctrl(Key::H);
    app.type_text("^");
    app.click("Replace all");
    says(&mut app, "on-the-network.txt is not open yet, so it was not searched");
    app.click("Regular expression");
    app.ctrl(Key::N);
    app.type_text("A text");
    app.ctrl_shift(Key::H);
    app.type_text("text");
    says(
        &mut app,
        "1 match in 1 tab. 1 tab that is not open yet was not searched",
    );
    app.click("Replace all");
    says(&mut app, "Replace 1 match in 1 tab?");
    let question = app.labels().into_iter().find(|l| l.starts_with("Every match"));
    assert!(
        question
            .unwrap()
            .ends_with(" 1 tab that is not open yet is not searched.")
    );
    app.press(Key::Enter);
    says(
        &mut app,
        "Replaced 1 match in 1 tab. 1 tab that is not open yet was not searched",
    );
    app.click("on-the-network.txt");
    std::fs::rename(&away, &path).unwrap();
    app.click("Try again");
    app.wait("the file", |app| !app.app().is_busy());
    // The search over all tabs takes in the text that came late.
    says(&mut app, "1 match in 1 tab");
    app.press(Key::Escape);
    app.type_text("!");
    assert_eq!(app.text(), "text!");
}

#[test]
fn two_windows_do_not_harm_each_other() {
    let data = folder();
    let mut first = start_on(&data);
    note(&mut first, "In the first window");
    let mut second = start_on(&data);
    note(&mut second, "In the second window");
    note(&mut second, "Closed there");
    second.ctrl(Key::W);
    note(&mut first, "Also in the first");
    drop(second);
    drop(first);
    for _ in 0..2 {
        let app = start_on(&data);
        assert_eq!(
            app.tabs(),
            ["In the first window", "Also in the first", "In the second window"]
        );
    }
    let mut app = start_on(&data);
    app.ctrl_shift(Key::T);
    app.wait("the text", |app| !app.app().is_busy());
    assert_eq!(app.shown(), "Closed there");
}

#[test]
fn a_file_that_changed_while_the_app_was_closed_is_not_overwritten() {
    let data = folder();
    let (changed, gone) = (file("plan.md", "old"), file("gone.md", "old"));
    let mut app = start_in(Some(data.clone()), vec![changed.clone(), gone.clone()]);
    app.type_text("!");
    app.click("plan.md");
    app.type_text("!");
    drop(app);
    std::fs::write(&changed, "from another program").unwrap();
    std::fs::remove_file(&gone).unwrap();

    let mut app = start_on(&data);
    assert_eq!(app.shown(), "!old");
    app.ctrl(Key::S);
    app.wait("the question", |app| app.sees("Keep my version"));
    assert_eq!(std::fs::read_to_string(&changed).unwrap(), "from another program");
    // The question is asked again when the app closes before the answer.
    drop(app);
    let mut app = start_on(&data);
    app.wait("the question", |app| app.sees("Load the new version"));
    assert_eq!(app.shown(), "!old");
    app.click("Load the new version");
    app.wait("the new version", |app| app.text() == "from another program");

    app.click("gone.md (unsaved changes)");
    let is_told = |app: &TestApp| app.labels().iter().any(|l| l.contains("was deleted, moved or renamed"));
    app.wait("the notice", is_told);
    drop(app);
    let mut app = start_on(&data);
    app.wait("the notice after another start", is_told);
    app.ctrl(Key::S);
    app.wait("the save", |app| !app.app().is_busy());
    assert_eq!(std::fs::read_to_string(&gone).unwrap(), "!old");
}

/// Also in tabs that nobody looked at since the start.
#[test]
fn a_replace_in_all_tabs_is_kept() {
    let data = folder();
    let paths = [file("clean.md", "one permit"), file("changed.md", "two permits")];
    let mut app = start_in(Some(data.clone()), paths.to_vec());
    app.wait("the files", |app| app.tabs().len() == 2);
    app.click("changed.md");
    app.type_text("My ");
    note(&mut app, "Note permit");
    note(&mut app, "Last permit");
    drop(app);

    let mut app = start_on(&data);
    app.ctrl_shift(Key::H);
    app.type_text("permit");
    app.press(Key::Tab);
    app.type_text("licence");
    says(&mut app, "4 matches in 4 tabs");
    app.click("Replace all");
    says(&mut app, "Replace 4 matches in 4 tabs?");
    app.press(Key::Enter);
    says(&mut app, "Replaced 4 matches in 4 tabs");
    let new = ["one licence", "My two licences", "Note licence", "Last licence"];
    // They are on disk a moment later, so a crash does not lose them.
    app.wait("the texts", |_| {
        let kept: Vec<_> = texts(&data).iter().flat_map(std::fs::read_to_string).collect();
        new.iter().all(|text| kept.iter().any(|kept| kept == text))
    });
    drop(app);

    let mut app = start_on(&data);
    let names = ["clean.md", "changed.md", "Note licence", "Last licence"];
    let expected = std::iter::zip(names, new).map(|(name, text)| (name.to_owned(), text.to_owned()));
    assert_eq!(all_shown(&mut app), expected.collect::<Vec<_>>());
    assert!(app.sees("clean.md (unsaved changes)") && app.sees("changed.md (unsaved changes)"));
    assert_eq!(std::fs::read_to_string(&paths[0]).unwrap(), "one permit");
}

#[test]
fn a_replace_in_a_tab_out_of_view_keeps_its_place() {
    let data = folder();
    let lines: String = (0..400).map(|i| format!("Line {i}\n")).collect();
    let mut app = start_in(Some(data.clone()), Vec::new());
    note(&mut app, &format!("Long\n{lines}"));
    let top = app.shown().lines().next().unwrap().to_owned();
    assert!(top.starts_with("Line 3"), "scrolled: {top}");
    note(&mut app, "Other");
    app.ctrl_shift(Key::H);
    app.type_text("Line");
    app.press(Key::Tab);
    app.type_text("A longer line");
    says(&mut app, "400 matches in 1 tab");
    app.click("Replace all");
    says(&mut app, "Replace 400 matches in 1 tab?");
    app.press(Key::Enter);
    says(&mut app, "Replaced 400 matches in 1 tab");
    drop(app);

    let mut app = start_on(&data);
    app.click("Long");
    let expected = top.replace("Line", "A longer line");
    assert_eq!(app.shown().lines().next(), Some(&*expected));
}
