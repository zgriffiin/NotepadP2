//! Saving to a place that the user chooses, and through links.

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

/// Makes "Save as" answer with this path.
fn choose(app: &mut TestApp, path: PathBuf) {
    thread_local!(static CHOSEN: std::cell::RefCell<PathBuf> = std::cell::RefCell::default());
    CHOSEN.set(path);
    app.app_mut().set_dialogs(Dialogs {
        open: Vec::new,
        save: |_| Some(CHOSEN.with_borrow(PathBuf::clone)),
    });
}

#[test]
fn a_place_chosen_while_a_save_runs_gets_the_file_too() {
    let (path, other) = (file("plan.txt", "one"), folder().join("copy.txt"));
    let mut app = start_with(vec![path.clone()]);
    choose(&mut app, other.clone());
    app.type_text("my ");
    app.app_mut().save(false);
    app.app_mut().save(true);
    app.wait("the saves", |app| !app.app().is_busy());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "my one");
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "my one");
    assert_eq!(app.tabs(), ["copy.txt"]);
}

#[test]
fn a_save_that_still_waits_when_its_tab_is_closed_is_reported() {
    let (path, other) = (file("plan.txt", "one"), folder().join("copy.txt"));
    let mut app = start_with(vec![path]);
    choose(&mut app, other);
    app.app_mut().save(false);
    app.app_mut().save(true);
    let id = app.app().tab().id;
    app.app_mut().close_tab(id);
    app.wait("the problem", |app| app.sees("Dismiss"));
    assert!(app.labels().iter().any(|l| l.contains("copy.txt wasn't saved")));
}

/// Saves plan.txt as copy.txt, which another tab holds. Returns the window, its data folder and
/// the path of copy.txt.
fn save_onto_another_tab(changed: bool, pinned: bool) -> (TestApp, PathBuf, PathBuf) {
    let (data, plan, copy) = (folder(), file("plan.txt", "plan"), file("copy.txt", "copy"));
    let paths = vec![plan.clone(), copy.clone(), file("last.txt", "")];
    let mut app = start_in(Some(data.clone()), paths);
    app.click("copy.txt");
    if changed {
        app.type_text("my ");
    }
    if pinned {
        app.command("Pin tab");
    }
    app.click("plan.txt");
    app.type_text("new ");
    choose(&mut app, copy.clone());
    app.ctrl_shift(Key::S);
    app.wait("the save", |app| !app.app().is_busy());
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "new plan");
    assert_eq!(std::fs::read_to_string(&plan).unwrap(), "plan");
    assert_eq!((app.shown().as_str(), app.app().tab().pinned), ("new plan", pinned));
    (app, data, copy)
}

#[test]
fn save_as_onto_a_file_in_another_tab_leaves_one_tab() {
    for pinned in [false, true] {
        let (app, data, _) = save_onto_another_tab(false, pinned);
        assert_eq!(app.tabs(), ["copy.txt", "last.txt"]);
        drop(app);
        let app = start_in(Some(data), Vec::new());
        assert_eq!((app.tabs().len(), app.shown().as_str()), (2, "new plan"));
    }
}

#[test]
fn save_as_onto_a_file_with_unsaved_changes_in_another_tab_keeps_both() {
    let (mut app, _, copy) = save_onto_another_tab(true, false);
    assert_eq!(app.tabs(), ["copy.txt", "copy.txt", "last.txt"]);
    app.click("copy.txt (unsaved changes)");
    assert_eq!(app.shown(), "my copy");
    // The version that was saved is not replaced without a question. After the answer, one tab
    // is enough again.
    app.wait("the question", |app| app.sees("Keep my version"));
    app.click("Keep my version");
    save(&mut app);
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "my copy");
    assert_eq!(app.tabs(), ["copy.txt", "last.txt"]);
}

#[test]
fn a_tab_that_closes_after_its_save_leaves_the_other_tab_of_the_file() {
    let (mut app, _, copy) = save_onto_another_tab(true, false);
    app.command("Pin tab");
    app.click("copy.txt (unsaved changes)");
    app.wait("the question", |app| app.sees("Keep my version"));
    app.click("Keep my version");
    app.ctrl(Key::W);
    app.click("Save");
    app.wait("the save", |app| !app.app().is_busy());
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "my copy");
    assert_eq!(app.tabs(), ["copy.txt", "last.txt"]);
    assert!(app.sees("copy.txt (pinned)"));
}

/// The other file has the same size and time, as after a copy of a whole folder.
#[test]
fn a_save_through_a_link_that_leads_elsewhere_now_replaces_nothing() {
    use std::os::windows::fs::symlink_file;
    let (one, other, link) = (file("a.txt", "one"), file("a.txt", "two"), folder().join("link.txt"));
    let time = std::fs::metadata(&one).unwrap().modified().unwrap();
    let other_file = std::fs::File::options().write(true).open(&other).unwrap();
    other_file.set_modified(time).unwrap();
    drop(other_file);
    symlink_file(&one, &link).unwrap();
    let mut app = start_with(vec![link.clone()]);
    app.type_text("my ");
    std::fs::remove_file(&link).unwrap();
    symlink_file(&other, &link).unwrap();
    save(&mut app);
    app.wait("the question", |app| app.sees("Keep my version"));
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "two");
    drop(app);

    // It leads back to the first file while the app is closed.
    let data = folder();
    let mut app = start_in(Some(data.clone()), vec![link.clone()]);
    app.type_text("my ");
    drop(app);
    std::fs::remove_file(&link).unwrap();
    symlink_file(&one, &link).unwrap();
    let mut app = start_in(Some(data), Vec::new());
    save(&mut app);
    app.wait("the question", |app| app.sees("Keep my version"));
    assert_eq!(std::fs::read_to_string(&one).unwrap(), "one");
    app.click("Keep my version");
    save(&mut app);
    assert_eq!(std::fs::read_to_string(&one).unwrap(), "my two");
}

/// As when a server is away.
#[test]
fn a_link_to_a_folder_that_is_away_stays_a_link() {
    use std::os::windows::fs::symlink_file;
    let (real, links) = (file("real.txt", "real"), folder());
    let (link, second) = (links.join("link.txt"), links.join("second.txt"));
    symlink_file(&real, &link).unwrap();
    symlink_file("link.txt", &second).unwrap();
    for path in [&link, &second] {
        let mut app = start_with(vec![path.clone()]);
        app.type_text("my ");
        let (away, back) = (real.parent().unwrap(), links.join("away"));
        std::fs::rename(away, &back).unwrap();
        save(&mut app);
        assert!(
            app.labels().iter().any(|l| l.starts_with("Couldn't save")),
            "{:?}",
            app.labels()
        );
        assert!(link.is_symlink() && second.is_symlink());
        std::fs::rename(&back, away).unwrap();
        save(&mut app);
        assert!(std::fs::read_to_string(&real).unwrap().starts_with("my "));
    }
}

#[test]
fn a_save_through_a_link_asks_only_when_another_program_wrote() {
    let (real, link) = (file("real.txt", "one\ntwo"), folder().join("link.txt"));
    std::os::windows::fs::symlink_file(&real, &link).unwrap();
    let mut app = start_with(vec![link]);
    // What is left has no line end, so the file no longer shows which kind it has.
    app.ctrl(Key::A);
    app.type_text("three");
    save(&mut app);
    app.type_text("!");
    save(&mut app);
    assert!(!app.sees("Keep my version"), "{:?}", app.labels());
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "three!");
    // What another program wrote is no text, and one answer is enough.
    std::fs::write(&real, b"\x00\x01\xff\x00\x02").unwrap();
    app.type_text("?");
    save(&mut app);
    app.wait("the question", |app| app.sees("Keep my version"));
    app.click("Keep my version");
    save(&mut app);
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "three!?");
}

/// The links form a circle only when ".." starts at the folder as it is written.
#[test]
fn a_link_in_a_linked_folder_is_followed_from_the_real_folder() {
    use std::os::windows::fs::{symlink_dir, symlink_file};
    let base = folder();
    let deep = base.join("a").join("b");
    std::fs::create_dir_all(&deep).unwrap();
    symlink_dir(&deep, base.join("short")).unwrap();
    symlink_file("..\\x", deep.join("up")).unwrap();
    symlink_file("short\\up", base.join("x")).unwrap();
    let mut app = start();
    app.type_text("a note");
    choose(&mut app, base.join("short").join("up"));
    save(&mut app);
    assert_eq!(std::fs::read_to_string(deep.join("up")).unwrap(), "a note");
    assert!(base.join("x").is_symlink());
}

#[test]
fn a_save_through_a_link_writes_the_file_that_the_link_leads_to() {
    use std::os::windows::fs::symlink_file;
    let (real, links) = (file("real.txt", "old"), folder());
    let (link, second) = (links.join("link.txt"), links.join("second.txt"));
    symlink_file(&real, &link).unwrap();
    symlink_file("link.txt", &second).unwrap();
    let mut app = start_with(vec![second.clone()]);
    app.type_text("new ");
    save(&mut app);
    assert!(app.sees("second.txt") && !app.sees("Dismiss"), "{:?}", app.labels());
    // Another program changes the file itself, and that is not overwritten.
    std::fs::write(&real, "theirs").unwrap();
    app.type_text("x");
    save(&mut app);
    app.wait("the question", |app| app.sees("Keep my version"));
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "theirs");
    app.click("Keep my version");
    save(&mut app);
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "new xold");
    assert!(link.is_symlink() && second.is_symlink());
    assert_eq!(std::fs::read_dir(real.parent().unwrap()).unwrap().count(), 1);

    // "Save as" does the same. A link that leads nowhere becomes a file.
    let mut app = start();
    app.type_text("a note");
    choose(&mut app, link.clone());
    save(&mut app);
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "a note");
    std::fs::remove_file(&real).unwrap();
    app.type_text("!");
    save(&mut app);
    app.type_text("!");
    save(&mut app);
    assert_eq!(std::fs::read_to_string(&link).unwrap(), "a note!!");
    assert!(!link.is_symlink() && !real.exists());
}
