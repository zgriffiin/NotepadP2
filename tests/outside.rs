//! Files that other programs change, delete and write to while they are open here.

mod common;

use common::{TestApp, file, start_with};
use egui::Key;
use notepadp2::app::outside::Differs;
use notepadp2::files::Stamp;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

/// The button of the question which version to keep.
const TWO_VERSIONS: &str = "Load the new version";
/// The button of the notice that the file is gone.
const GONE: &str = "Save";

fn append(path: &Path, bytes: &[u8]) {
    let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
    file.write_all(bytes).unwrap();
}

fn save(app: &mut TestApp) {
    app.ctrl(Key::S);
    app.wait("the save", |app| !app.app().is_busy());
}

/// Draws frames for long enough to notice a change on disk.
fn wait_a_while(app: &mut TestApp) {
    let end = Instant::now() + Duration::from_millis(2500);
    while Instant::now() < end {
        app.harness.step();
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Gives the window the focus again, so it looks at all files at once.
fn focus_again(app: &mut TestApp) {
    app.harness.input_mut().focused = false;
    app.settle();
    app.harness.input_mut().focused = true;
}

/// Waits for what a change on disk brings. The window gets the focus first, so the test does not
/// wait for the look that comes every second.
fn wait_for_news(app: &mut TestApp, what: &str, done: impl Fn(&TestApp) -> bool) {
    focus_again(app);
    app.wait(what, done);
}

/// Waits until the app knows the version of the file that is on disk now.
fn wait_until_seen(app: &mut TestApp, path: &Path) {
    let on_disk = Stamp::read(path).unwrap();
    wait_for_news(app, "a look at the file", |app| {
        let tab = app.app().tab();
        let seen = match &tab.outside.news {
            Some(Differs::Changed(new)) => Some(new.stamp),
            _ => tab.disk,
        };
        seen == on_disk
    });
}

/// The first line in view.
fn top_line(app: &TestApp) -> String {
    let text = app.app().tab().doc.text();
    let line = text.char_to_line(app.app().tab().view.anchor().start);
    text.line(line).to_string()
}

#[test]
fn a_change_by_another_program_shows_and_the_reader_keeps_the_place() {
    let line = |i: usize| format!("Line {i} of the plan\r\n");
    let lines: Vec<String> = (0..400).map(line).collect();
    let path = file("plan.md", lines.concat());
    let mut app = start_with(vec![path.clone()]);
    app.ctrl(Key::End);
    for _ in 0..6 {
        app.press(Key::PageUp);
    }
    app.press(Key::End);
    let (top, before) = (top_line(&app), app.text());
    let head = app.app().tab().doc.selection().head;
    let caret_line = before[..head].lines().last().unwrap().to_owned();

    // Changes above, at and below the place, in one save of the other program.
    let mut new = lines.clone();
    new[3] = "Changed near the start\r\n".into();
    new.insert(10, "Added\r\n".repeat(7));
    new[399].push_str("Added near the end\r\n");
    std::fs::write(&path, new.concat()).unwrap();
    let expected = new.concat().replace("\r\n", "\n");
    app.wait("the new text", |app| app.text() == expected);

    assert!(app.sees("plan.md"), "there are no unsaved changes");
    assert_eq!(top_line(&app), top, "the scroll position");
    app.type_text("|");
    assert!(app.text().contains(&format!("\n{caret_line}|\n")), "the caret");
    app.ctrl(Key::Z);
    app.ctrl(Key::Z);
    assert_eq!(app.text(), before, "undo brings the old version back");
}

#[test]
fn a_log_that_grows_shows_what_was_added() {
    let start: String = (0..300).map(|i| format!("07:12 INFO event {i}\r\n")).collect();
    let path = file("service.log", &start);
    let mut app = start_with(vec![path.clone()]);
    let mut expected = start.replace("\r\n", "\n");
    let shown = app.shown();
    // The last ones cut a character, and a line end, in two.
    let added: [&[u8]; 5] = [
        b"07:13 INFO more\r\n",
        b"07:14 WARN half a line",
        b" and its end\r\n07:15 Z\xC3",
        b"\xBCrich\r",
        b"\nlast\r\n",
    ];
    let texts = [
        "07:13 INFO more\n",
        "07:14 WARN half a line",
        " and its end\n07:15 Z",
        "ürich",
        "\nlast\n",
    ];
    for (bytes, text) in added.into_iter().zip(texts) {
        append(&path, bytes);
        expected += text;
        wait_for_news(&mut app, "the new lines", |app| {
            app.text().replace('\r', "") == expected
        });
    }
    assert_eq!(app.text(), expected);
    assert_eq!(app.shown(), shown, "the view stays where it was");
    assert!(app.sees("service.log"), "there are no unsaved changes");
    save(&mut app);
    let content = [start.as_bytes(), &added.concat()].concat();
    assert_eq!(std::fs::read(&path).unwrap(), content);

    // A log that starts over.
    std::fs::write(&path, "07:16 INFO new log\r\n").unwrap();
    wait_for_news(&mut app, "the new log", |app| app.text() == "07:16 INFO new log\n");
}

/// "plan.txt" with an unsaved change here, and changed twice by another program.
fn two_versions() -> (std::path::PathBuf, TestApp) {
    let path = file("plan.txt", "one\ntwo\n");
    let mut app = start_with(vec![path.clone()]);
    app.type_text("mine ");
    std::fs::write(&path, "one\ntheirs\n").unwrap();
    wait_for_news(&mut app, "the question", |app| app.sees(TWO_VERSIONS));
    assert_eq!(app.text(), "mine one\ntwo\n");
    save(&mut app);
    let on_disk = std::fs::read_to_string(&path).unwrap();
    assert_eq!(on_disk, "one\ntheirs\n", "a save waits for the answer");
    std::fs::write(&path, "one\ntheirs again\n").unwrap();
    wait_until_seen(&mut app, &path);
    (path, app)
}

/// Saves the version made here, which has no question left.
fn mine_is_saved(path: &Path, app: &mut TestApp) {
    assert!(app.sees("plan.txt (unsaved changes)") && !app.sees(TWO_VERSIONS));
    save(app);
    assert_eq!(std::fs::read_to_string(path).unwrap(), "mine one\ntwo\n");
    assert!(app.sees("plan.txt") && !app.sees(TWO_VERSIONS));
}

#[test]
fn with_unsaved_changes_the_new_version_can_be_loaded_and_undone() {
    let (path, mut app) = two_versions();
    app.click(TWO_VERSIONS);
    app.wait("the new version", |app| app.text() == "one\ntheirs again\n");
    assert!(app.sees("plan.txt") && !app.sees(TWO_VERSIONS));
    app.ctrl(Key::Z);
    assert_eq!(app.text(), "mine one\ntwo\n", "nothing is lost");
    mine_is_saved(&path, &mut app);
}

#[test]
fn with_unsaved_changes_my_version_can_be_kept() {
    let (path, mut app) = two_versions();
    // From the keyboard, in the commands box.
    app.press(Key::F1);
    app.type_text("keep my");
    app.press(Key::Enter);
    mine_is_saved(&path, &mut app);
}

#[test]
fn a_save_right_after_a_change_by_another_program_does_not_overwrite_it() {
    let path = file("plan.txt", "one\n");
    let mut app = start_with(vec![path.clone()]);
    app.type_text("mine ");
    std::fs::write(&path, "theirs\n").unwrap();
    save(&mut app);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "theirs\n");
    wait_for_news(&mut app, "the question", |app| app.sees(TWO_VERSIONS));

    // A log that was edited here while its beginning changed and its end grew.
    let start = "first\n".to_owned() + &"line\n".repeat(3000);
    let path = file("big.log", &start);
    let mut app = start_with(vec![path.clone()]);
    append(&path, b"more\n");
    wait_for_news(&mut app, "the new line", |app| app.text().ends_with("more\n"));
    let changed = start.replacen("line\nline\n", "line\nLINE\n", 1000) + "more\nand more\n";
    app.type_text("mine ");
    std::fs::write(&path, &changed).unwrap();
    save(&mut app);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), changed);
}

#[test]
fn our_own_saves_and_a_file_with_the_same_text_are_no_news() {
    let path = file("plan.txt", "one\n");
    let mut app = start_with(vec![path.clone()]);
    for text in ["a", "b", "c"] {
        app.type_text(text);
        app.ctrl(Key::S);
    }
    app.wait("the saves", |app| !app.app().is_busy());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "abcone\n");
    app.type_text("d");
    std::fs::write(&path, "abcone\n").unwrap();
    wait_until_seen(&mut app, &path);
    assert!(!app.sees(TWO_VERSIONS), "{:?}", app.labels());
    save(&mut app);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "abcdone\n");
    // The other program makes the change that was made here.
    app.type_text("e");
    std::fs::write(&path, "abcdeone\n").unwrap();
    wait_for_news(&mut app, "the same text", |app| app.sees("plan.txt"));
}

#[test]
fn a_deleted_file_stays_open_and_says_so() {
    let path = file("plan.txt", "one\n");
    let mut app = start_with(vec![path.clone()]);
    std::fs::remove_file(&path).unwrap();
    app.wait("the notice", |app| app.sees(GONE));
    assert_eq!(app.shown(), "one\n");
    assert!(app.sees("plan.txt (unsaved changes)"));
    app.click(GONE);
    app.wait("the save", |app| !app.app().is_busy());
    assert!(app.sees("plan.txt") && !app.sees(GONE));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\n");

    // It comes back by itself, with another text.
    std::fs::remove_file(&path).unwrap();
    app.wait("the notice", |app| app.sees(GONE));
    std::fs::write(&path, "back\n").unwrap();
    app.wait("the file", |app| app.text() == "back\n");
    assert!(app.sees("plan.txt") && !app.sees(GONE));
}

#[test]
fn a_program_that_deletes_the_file_to_write_it_anew_is_no_deletion() {
    let path = file("plan.txt", "one\ntwo\n");
    let mut app = start_with(vec![path.clone()]);
    app.ctrl(Key::End);
    std::fs::remove_file(&path).unwrap();
    app.harness.step();
    let writer = std::thread::spawn({
        let path = path.clone();
        move || {
            std::thread::sleep(Duration::from_millis(300));
            std::fs::write(&path, "one\ntwo\nthree\n").unwrap();
        }
    });
    app.wait("the new version", |app| {
        assert!(!app.sees(GONE));
        app.text() == "one\ntwo\nthree\n"
    });
    writer.join().unwrap();
}

#[test]
fn files_out_of_view_are_looked_at_when_the_window_gets_the_focus() {
    let (a, b) = (file("a.txt", "a"), file("b.txt", "b"));
    let mut app = start_with(vec![a.clone(), b]);
    app.harness.input_mut().focused = false;
    app.settle();
    std::fs::write(&a, "changed").unwrap();
    app.harness.input_mut().focused = true;
    app.wait("the change", |app| app.app().tabs[0].doc.text() == "changed");
    assert_eq!(app.shown(), "b", "the tab in view stays");
}

/// Starts a look at the files, which waits until no program writes to them any more.
fn start_a_look(app: &mut TestApp) {
    focus_again(app);
    let end = Instant::now() + Duration::from_millis(60);
    while Instant::now() < end {
        app.harness.step();
    }
}

#[test]
fn a_look_that_ends_after_a_new_version_was_loaded_does_no_harm() {
    let path = file("plan.txt", "one\ntwo\n");
    let mut app = start_with(vec![path.clone()]);
    app.type_text("mine ");
    std::fs::write(&path, "zero\none\ntwo\n").unwrap();
    wait_for_news(&mut app, "the question", |app| app.sees(TWO_VERSIONS));
    std::fs::write(&path, "one\ntwo\nthree\n").unwrap();
    start_a_look(&mut app);
    app.click(TWO_VERSIONS);
    app.wait("the last version", |app| app.text() == "one\ntwo\nthree\n");
    save(&mut app);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\ntwo\nthree\n");
}

#[test]
fn a_tab_that_was_closed_during_a_look_still_follows_its_file() {
    let path = file("plan.txt", "one\n");
    let mut app = start_with(vec![path.clone()]);
    std::fs::write(&path, "two\n").unwrap();
    start_a_look(&mut app);
    app.ctrl(Key::W);
    wait_a_while(&mut app);
    app.ctrl_shift(Key::T);
    app.wait("the new version", |app| app.text() == "two\n");
}

#[test]
fn undo_after_another_program_stored_the_file_in_another_way_gives_the_old_bytes() {
    let utf16: Vec<u8> = "zero\r\nZürich\r\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let marked = [b"\xFF\xFE", utf16.as_slice()].concat();
    let cases: [(&[u8], &[u8]); 4] = [
        (b"one\r\ntwo\r\n", b"one\r\ntwo\nthree\n"),
        (b"one\r\ntwo\nthree\n", b"one\r\ntwo\r\n"),
        (b"one\rtwo\r", b"one\ntwo\nthree\n"),
        (b"Z\xFCrich\r\n", &marked),
    ];
    for (old, new) in cases {
        let path = file("plan.txt", old);
        let mut app = start_with(vec![path.clone()]);
        let before = app.text();
        std::fs::write(&path, new).unwrap();
        wait_for_news(&mut app, "the new version", |app| app.text() != before);
        // Also while a save still runs.
        app.app_mut().save(false);
        app.ctrl(Key::Z);
        assert_eq!(app.text(), before);
        save(&mut app);
        assert_eq!(std::fs::read(&path).unwrap(), old, "undone");
        app.ctrl(Key::Y);
        save(&mut app);
        assert_eq!(std::fs::read(&path).unwrap(), new, "done again");
    }
}

#[test]
fn a_new_version_that_is_not_text_does_not_replace_unsaved_changes() {
    let path = file("plan.txt", "one\n");
    let mut app = start_with(vec![path.clone()]);
    app.type_text("mine ");
    std::fs::write(&path, [0_u8; 500]).unwrap();
    wait_for_news(&mut app, "the question", |app| app.sees("Keep my version"));
    assert!(!app.sees(TWO_VERSIONS));
    app.click("Keep my version");
    save(&mut app);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine one\n");
}

#[test]
fn undo_brings_my_version_back_when_the_new_one_only_adds_to_it() {
    let path = file("plan.txt", "one\n");
    let mut app = start_with(vec![path.clone()]);
    app.type_text("mine ");
    std::fs::write(&path, "mine one\nmore\n").unwrap();
    wait_for_news(&mut app, "the question", |app| app.sees(TWO_VERSIONS));
    app.click(TWO_VERSIONS);
    app.wait("the new version", |app| app.text() == "mine one\nmore\n");
    app.ctrl(Key::Z);
    assert_eq!(app.text(), "mine one\n");
}

#[test]
fn a_change_in_the_middle_of_a_file_that_also_grew_shows() {
    let start = "line\n".repeat(5000);
    let path = file("list.txt", &start);
    let mut app = start_with(vec![path.clone()]);
    let mut changed = start.clone() + "more\n";
    changed.replace_range(12_500..12_504, "LINE");
    std::fs::write(&path, &changed).unwrap();
    wait_for_news(&mut app, "the new version", |app| app.text() == changed);
}

#[test]
fn a_change_while_a_save_is_being_written_is_not_overwritten() {
    let start = "A line of a large file\n".repeat(50_000);
    // Some programs write into the file, others put a new file in its place.
    for (round, renames) in [false, true].into_iter().cycle().take(20).enumerate() {
        let path = file("large.txt", &start);
        let theirs = file("theirs.txt", "theirs\n");
        let mut app = start_with(vec![path.clone()]);
        app.type_text("x");
        let writer = std::thread::spawn({
            let path = path.clone();
            move || {
                wait_for_new_version(&path);
                // Windows may refuse for the moment in which the save replaces the file.
                while if renames {
                    std::fs::rename(&theirs, &path).is_err()
                } else {
                    std::fs::write(&path, "theirs\n").is_err()
                } {}
            }
        });
        save(&mut app);
        writer.join().unwrap();
        // Also when the save was faster, because the other program wrote last then.
        let text = std::fs::read(&path).unwrap();
        assert!(text == b"theirs\n", "its text is lost in round {round}");
        wait_for_news(&mut app, "the news", |app| {
            app.sees(TWO_VERSIONS) || app.text() == "theirs\n"
        });
    }
}

#[test]
fn a_file_that_takes_the_name_during_a_save_does_not_cost_the_one_before() {
    for round in 0..10 {
        let path = file("plan.txt", "one\n");
        let mut app = start_with(vec![path.clone()]);
        app.type_text("x");
        let (done, over) = std::sync::mpsc::channel();
        let other = std::thread::spawn({
            let path = path.clone();
            move || {
                while over.try_recv().is_err() {
                    if let Ok(mut new) = std::fs::File::create_new(&path) {
                        new.write_all(b"theirs\n").unwrap();
                        return;
                    }
                }
            }
        });
        save(&mut app);
        let _ = done.send(());
        other.join().unwrap();
        if std::fs::read(&path).unwrap() == b"theirs\n" {
            let folder = std::fs::read_dir(path.parent().unwrap()).unwrap().flatten();
            let mut texts = folder.map(|f| std::fs::read(f.path()).unwrap());
            assert!(texts.any(|text| text == b"one\n"), "round {round}");
            wait_for_news(&mut app, "the question", |app| app.sees(TWO_VERSIONS));
        }
    }
}

/// Waits until the new version of a save is there beside the file, and is written.
fn wait_for_new_version(path: &Path) {
    let end = Instant::now() + Duration::from_secs(3);
    let is_temporary = |f: &std::fs::DirEntry| f.path().extension().is_some_and(|e| e == "tmp");
    while Instant::now() < end {
        let mut files = std::fs::read_dir(path.parent().unwrap()).unwrap().flatten();
        if let Some(new) = files.find(is_temporary) {
            while std::fs::File::open(new.path()).is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound) {}
            return;
        }
    }
}

#[test]
fn a_program_that_has_the_file_open_during_a_save_keeps_what_it_writes() {
    let path = file("plan.txt", "one\n");
    let mut app = start_with(vec![path.clone()]);
    app.type_text("x");
    let mut open = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    let writer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        open.write_all(b"theirs\n").unwrap();
    });
    save(&mut app);
    writer.join().unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "theirs\n");
    wait_for_news(&mut app, "the question", |app| app.sees(TWO_VERSIONS));
    assert_eq!(app.text(), "xone\n");
}

#[test]
fn a_file_that_another_program_keeps_open_to_write_is_not_replaced() {
    let path = file("plan.txt", "one\n");
    let mut app = start_with(vec![path.clone()]);
    app.type_text("x");
    let open = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    save(&mut app);
    let told = |l: &String| l.contains("used by another process");
    assert!(app.labels().iter().any(told), "{:?}", app.labels());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\n");
    drop(open);
    save(&mut app);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "xone\n");
}

#[test]
fn redo_keeps_what_another_program_did_to_the_line_ends_last() {
    let path = file("plan.txt", "one\r\ntwo\n");
    let mut app = start_with(vec![path.clone()]);
    std::fs::write(&path, "one\r\ntwo\r\n").unwrap();
    wait_for_news(&mut app, "the new line ends", |app| app.text() == "one\ntwo\n");
    std::fs::write(&path, "one\ntwo\n").unwrap();
    wait_until_seen(&mut app, &path);
    app.ctrl(Key::Z);
    app.ctrl(Key::Y);
    app.type_text("x");
    save(&mut app);
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.replace('x', ""), "one\ntwo\n");
}

#[test]
fn undo_does_not_bring_back_a_version_that_could_not_be_read() {
    let good = [b"\xFF\xFEa\0b\0".as_slice(), b"\xFF\xFEa\0c\0"];
    let path = file("plan.txt", good[0]);
    let mut app = start_with(vec![path.clone()]);
    std::fs::write(&path, b"\xFF\xFEa\0\x3D\xD8b\0").unwrap();
    wait_for_news(&mut app, "the damaged text", |app| app.text().contains('\u{FFFD}'));
    std::fs::write(&path, good[1]).unwrap();
    wait_for_news(&mut app, "the new text", |app| app.text() == "ac");
    app.ctrl(Key::Z);
    save(&mut app);
    assert_eq!(std::fs::read(&path).unwrap(), good[1]);
}
