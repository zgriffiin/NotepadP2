//! Helpers for the end-to-end tests. They run the whole app without a window, press keys and
//! click as a user does, and read what is on screen through the accessibility tree.
#![allow(dead_code)] // Each test file uses some of them.

pub mod data;
pub mod marks;
pub mod printer;
pub mod process;

use eframe::CreationContext;
use egui::{Event, Key, Modifiers, OutputCommand, PointerButton, Pos2, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use notepadp2::app::App;
use notepadp2::app::outside::Differs;
use std::cell::RefCell;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// The size of the window in the tests.
pub const SIZE: Vec2 = Vec2::new(1100.0, 720.0);

/// A folder that is deleted when the test ends. Each test runs on a thread of its own.
struct Cleanup(PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

thread_local! {
    static FOLDERS: RefCell<Vec<Cleanup>> = const { RefCell::new(Vec::new()) };
}

/// A new, empty folder for one test.
pub fn folder() -> PathBuf {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let name = format!(
        "notepadp2-test-{}-{}",
        std::process::id(),
        MADE.fetch_add(1, Ordering::Relaxed)
    );
    let folder = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&folder).unwrap();
    FOLDERS.with(|folders| folders.borrow_mut().push(Cleanup(folder.clone())));
    folder
}

/// Writes a file in a new folder and returns its path.
pub fn file(name: &str, content: impl AsRef<[u8]>) -> PathBuf {
    let path = folder().join(name);
    std::fs::write(&path, content).unwrap();
    path
}

/// The app with one empty note, which keeps nothing.
pub fn start() -> TestApp {
    start_in(None, Vec::new())
}

/// The app with `files` open, once they are.
pub fn start_with(files: Vec<PathBuf>) -> TestApp {
    start_in(None, files)
}

/// The app with its data in `data`. Drop it, and start another with the same folder, to test
/// what it keeps.
pub fn start_in(data: Option<PathBuf>, files: Vec<PathBuf>) -> TestApp {
    start_app(move |cc| App::new(cc, files, data))
}

/// The app beside the Notepad++ that keeps its tabs in `notepad`.
pub fn start_beside(data: PathBuf, notepad: PathBuf) -> TestApp {
    start_app(move |cc| App::new(cc, Vec::new(), Some(data)).with_notepad(Some(notepad)))
}

fn start_app(app: impl FnOnce(&CreationContext<'_>) -> App) -> TestApp {
    let harness = Harness::builder()
        .with_size(SIZE)
        .with_step_dt(1.0 / 30.0)
        .build_eframe(|cc| app(cc));
    let mut app = TestApp { harness };
    app.wait("the files to open", |app| !app.app().is_busy());
    app
}

/// The app with this file open and its text checked.
pub fn open(name: &str, content: &str) -> TestApp {
    let mut app = start_with(vec![file(name, content)]);
    app.checked();
    app
}

/// Waits until the find panel says `status`.
pub fn says(app: &mut TestApp, status: &str) {
    app.wait(status, |app| app.sees(status));
}

/// The app with a note that holds `text`, with the caret at its start.
pub fn note(text: &str) -> TestApp {
    let mut app = start();
    app.paste(text);
    app.ctrl(Key::Home);
    app
}

/// Notes with these texts, the last in view.
pub fn notes(texts: &[&str]) -> TestApp {
    let mut app = start();
    for (index, text) in texts.iter().enumerate() {
        if index > 0 {
            app.ctrl(Key::N);
        }
        app.type_text(text);
    }
    app
}

/// Titles of notes as the owner has them: many, and long.
const NOTES: [&str; 9] = [
    "Permit review meeting, questions for the building department",
    "Utility billing go-live checklist",
    "SELECT * FROM PermitHeader WHERE Status = 'Issued'",
    "Call back about the backflow device import",
    "Data conversion: accounts that have no service address",
    "Agenda",
    "Fee schedule changes for January, still to be confirmed by finance",
    "Inspection types to add before the training",
    "2026-11-03 notes",
];

/// The app with 35 tabs: 10 files, and then notes, of which two files and a note are pinned.
/// A file is in view.
pub fn start_with_many_tabs(data: Option<PathBuf>) -> TestApp {
    let names = [
        "Readme.md",
        "export-permits.xml",
        "NGEvents.log",
        "fees.sql",
        "appsettings.json",
        "Cutover plan.md",
        "message.eml",
        "web.config",
        "accounts.csv.txt",
        "Release notes 2026.1.md",
    ];
    let mut app = start_in(data, Vec::new());
    for name in names {
        app.app_mut().open(vec![file(name, "one\ntwo\nthree\n")]);
        app.wait("the file to open", |app| !app.app().is_busy());
    }
    for i in 0..25 {
        app.ctrl(Key::N);
        app.type_text(NOTES[i % NOTES.len()]);
    }
    for index in [0, 5, 10] {
        app.app_mut().active = index;
        app.command("Pin tab");
    }
    app.app_mut().active = 10;
    app.settle();
    app
}

pub struct TestApp {
    pub harness: Harness<'static, App>,
}

impl TestApp {
    pub fn app(&self) -> &App {
        self.harness.state()
    }

    pub fn app_mut(&mut self) -> &mut App {
        self.harness.state_mut()
    }

    /// Draws a few frames, so what was asked for is done.
    pub fn settle(&mut self) {
        self.harness.run_steps(3);
    }

    /// Draws frames until `done`; fails after thirty seconds.
    pub fn wait(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while !done(self) {
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {what}; on screen: {:?}",
                self.labels()
            );
            self.harness.step();
            std::thread::sleep(Duration::from_millis(5));
        }
        self.settle();
    }

    /// Gives the window the focus again, so it looks at all files at once.
    pub fn focus_again(&mut self) {
        self.harness.input_mut().focused = false;
        self.settle();
        self.harness.input_mut().focused = true;
    }

    /// Waits for what a change on disk brings. The window gets the focus first, so the test does
    /// not wait for the look that comes every second.
    pub fn wait_for_news(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        self.focus_again();
        self.wait(what, done);
    }

    /// Waits until the app knows the version of the file in view that is on disk now.
    pub fn wait_until_seen(&mut self, path: &Path) {
        let file = std::fs::metadata(path).unwrap();
        let on_disk = (file.last_write_time(), file.len());
        self.wait_for_news("a look at the file", |app| {
            let tab = app.app().tab();
            let seen = match &tab.outside.news {
                Some(Differs::Changed(new)) => Some(new.stamp),
                _ => tab.disk,
            };
            seen.is_some_and(|seen| (seen.modified, seen.size) == on_disk)
        });
    }

    /// Waits until XML, JSON and the like is checked, and laid out when that was asked for.
    pub fn checked(&mut self) {
        self.wait("the check", |app| app.app().is_checked());
    }

    /// The whole text of the tab in view, as it would be saved.
    pub fn text(&self) -> String {
        self.app().tab().doc.text().to_string()
    }

    /// The text that is on screen, as a screen reader gets it.
    pub fn shown(&self) -> String {
        self.harness.get_by_label("Text").value().unwrap_or_default()
    }

    /// The titles of the tabs, in order.
    pub fn tabs(&self) -> Vec<String> {
        self.app().tabs.iter().map(|t| t.title()).collect()
    }

    /// The names of the buttons and fields on screen, and the texts beside them.
    pub fn labels(&self) -> Vec<String> {
        let nodes = self.harness.root().children_recursive();
        nodes.filter_map(|n| n.accesskit_node().label().or(n.value())).collect()
    }

    /// Where what has this label is.
    pub fn rect(&self, label: &str) -> egui::Rect {
        self.harness.get_by_label(label).rect()
    }

    /// The name of what has the keyboard.
    pub fn focused(&self) -> Option<String> {
        let nodes = self.harness.root().children_recursive();
        nodes
            .filter(|n| n.is_focused())
            .find_map(|n| n.accesskit_node().label())
    }

    /// The commands on screen: the entries of the menu or of the commands box that is open.
    pub fn menu(&self) -> Vec<String> {
        let known: Vec<&str> = notepadp2::commands::all().map(|c| c.name).collect();
        let buttons = self.harness.query_all_by_role(egui::accesskit::Role::Button);
        let names = buttons.filter_map(|n| n.accesskit_node().label());
        names.filter(|l| known.contains(&l.as_str())).collect()
    }

    pub fn sees(&self, label: &str) -> bool {
        self.harness.query_all_by_label(label).next().is_some()
    }

    pub fn type_text(&mut self, text: &str) {
        self.harness.event(Event::Text(text.into()));
        self.settle();
    }

    pub fn paste(&mut self, text: &str) {
        self.harness.event(Event::Paste(text.into()));
        self.settle();
    }

    pub fn press(&mut self, key: Key) {
        self.press_with(Modifiers::NONE, key);
    }

    pub fn press_with(&mut self, modifiers: Modifiers, key: Key) {
        self.harness.key_press_modifiers(modifiers, key);
        self.settle();
    }

    pub fn ctrl(&mut self, key: Key) {
        self.press_with(Modifiers::COMMAND, key);
    }

    pub fn ctrl_shift(&mut self, key: Key) {
        self.press_with(Modifiers::COMMAND | Modifiers::SHIFT, key);
    }

    /// Clicks what has this label.
    pub fn click(&mut self, label: &str) {
        self.harness.get_by_label(label).click();
        self.settle();
    }

    /// Right-clicks what has this label.
    pub fn right_click(&mut self, label: &str) {
        self.harness.get_by_label(label).click_secondary();
        self.settle();
    }

    pub fn right_click_at(&mut self, pos: Pos2) {
        self.harness.hover_at(pos);
        for pressed in [true, false] {
            let event = Event::PointerButton {
                pos,
                button: PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.harness.event(event);
        }
        self.settle();
    }

    /// Runs a command from the commands box, as a user does who types its name.
    pub fn command(&mut self, name: &str) {
        self.ctrl_shift(Key::P);
        self.type_text(name);
        self.click(name);
    }

    pub fn click_at(&mut self, pos: Pos2, modifiers: Modifiers) {
        self.harness.hover_at(pos);
        for pressed in [true, false] {
            let button = PointerButton::Primary;
            let event = Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers,
            };
            self.harness.event_modifiers(event, modifiers);
            self.harness.step();
        }
    }

    /// Presses on `from`, moves in steps to `to`, and releases there.
    pub fn drag(&mut self, from: Pos2, to: Pos2) {
        self.harness.hover_at(from);
        self.harness.step();
        self.harness.drag_at(from);
        self.harness.step();
        for i in 1..=10 {
            self.harness.hover_at(from + (to - from) * (i as f32 / 10.0));
            self.harness.step();
        }
        self.harness.drop_at(to);
        self.settle();
    }

    /// Presses Ctrl+C, as the window reports it, and returns what was copied.
    pub fn copy(&mut self) -> Option<String> {
        self.harness.event(Event::Copy);
        self.harness.step();
        let commands = &self.harness.output().platform_output.commands;
        commands.iter().find_map(|c| match c {
            OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
    }

    /// Saves a picture of the window to `target/pictures`, to look at while working on the UI:
    /// `cargo test --test <file> -- --ignored`. Not for automatic comparison.
    pub fn picture(&mut self, name: &str) {
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/pictures");
        std::fs::create_dir_all(&folder).unwrap();
        let picture = self.harness.render().expect("a picture of the window");
        picture.save(folder.join(format!("{name}.png"))).unwrap();
    }
}
