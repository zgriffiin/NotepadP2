//! Tabs: each holds a note or a file.

use super::App;
use super::outside::Outside;
use super::saved::Origin;
use super::session::{Kept, Loading};
use super::structure::Checked;
use crate::commands::{ALWAYS, BASE, CTRL, CTRL_SHIFT, Command, key};
use crate::doc::Document;
use crate::files::Stamp;
use crate::fsutil::same_path;
use crate::present::Kind;
use crate::ui_ask::{Choice, Question};
use crate::view::View;
use eframe::egui::Key;
use std::path::{Path, PathBuf};

/// The longest title a note gets from its first line, in characters.
const TITLE: usize = 60;
const UNTITLED: &str = "New note";

pub struct Tab {
    pub id: u64,
    pub doc: Document,
    pub view: View,
    /// The file it was opened from or saved to; `None` for a note.
    pub path: Option<PathBuf>,
    /// What kind of text it holds. Change it with `set_kind`.
    pub kind: Kind,
    /// Shows Markdown with its signs, until the tab is closed.
    pub shows_source: bool,
    /// The version of the file that the text comes from.
    pub disk: Option<Stamp>,
    pub outside: Outside,
    pub pinned: bool,
    /// The name of a note that is not named by its first line.
    pub name: Option<String>,
    /// The note of Notepad++ it was imported from.
    pub(crate) origin: Option<Origin>,
    /// Its text on disk, when that is in no file of the user.
    pub(crate) kept: Option<Kept>,
    /// Set while the text is not here yet. Such a tab shows no text to change or save.
    pub(crate) loading: Option<Loading>,
    /// Close it when the save that runs succeeds.
    pub(crate) close_when_saved: bool,
    /// What is known about the structure of the text.
    pub(super) checked: Checked,
}

impl Tab {
    pub fn new(id: u64, text: &str) -> Self {
        let doc = Document::new(text);
        Self {
            id,
            view: View::new(&doc, Kind::Plain.presenter()),
            doc,
            path: None,
            kind: Kind::Plain,
            shows_source: false,
            disk: None,
            outside: Outside::default(),
            pinned: false,
            name: None,
            origin: None,
            kept: None,
            loading: None,
            close_when_saved: false,
            checked: Checked::default(),
        }
    }

    /// Makes the tab hold the file at `path`, shown as that kind of file.
    pub fn set_path(&mut self, path: PathBuf) {
        let kind = Kind::of(Some(&path));
        self.path = Some(path);
        if kind != self.kind {
            self.set_kind(kind);
        }
    }

    pub fn set_kind(&mut self, kind: Kind) {
        self.kind = kind;
        self.shows_source = false;
        self.present();
        self.forget_structure();
    }

    /// The file name, or the name or the first line with text of a note.
    pub fn title(&self) -> String {
        if let Some(path) = &self.path {
            let name = path.file_name().unwrap_or(path.as_os_str());
            return name.to_string_lossy().into_owned();
        }
        if let Some(name) = &self.name {
            return name.clone();
        }
        // `lines()` would read a very long line to its end.
        let text = self.doc.text();
        let line = (0..text.len_lines().min(50)).map(|i| text.line(i)).find_map(|line| {
            let start: String = line.chars().take(TITLE * 2).collect();
            let start = start.trim_start_matches(|c: char| c.is_whitespace() || "#*->".contains(c));
            let title: String = start.trim_end().chars().take(TITLE).collect();
            (!title.is_empty()).then_some(title)
        });
        line.unwrap_or_else(|| UNTITLED.into())
    }

    /// True for a note without text, which has nothing to keep.
    pub fn is_blank(&self) -> bool {
        self.path.is_none() && self.doc.is_empty() && self.loading.is_none()
    }
}

pub const COMMANDS: &[Command] = &[
    Command {
        name: "New note",
        keys: &[key(CTRL, Key::N)],
        when: ALWAYS,
        run: |app, _| app.new_note(),
        ..BASE
    },
    Command {
        name: "Reopen closed tab",
        keys: &[key(CTRL_SHIFT, Key::T)],
        when: |app| !app.closed.is_empty(),
        run: |app, _| app.reopen_tab(),
        ..BASE
    },
    Command {
        name: "Next tab",
        keys: &[key(CTRL, Key::Tab)],
        when: |app| app.tabs.len() > 1,
        run: |app, _| app.active = (app.active + 1) % app.tabs.len(),
        ..BASE
    },
    Command {
        name: "Previous tab",
        keys: &[key(CTRL_SHIFT, Key::Tab)],
        when: |app| app.tabs.len() > 1,
        run: |app, _| app.active = (app.active + app.tabs.len() - 1) % app.tabs.len(),
        ..BASE
    },
];

impl App {
    /// A tab with `text`, not yet in the list of tabs.
    pub fn make_tab(&mut self, text: &str) -> Tab {
        self.next_tab += 1;
        Tab::new(self.next_tab, text)
    }

    /// Opens an empty note in front.
    pub fn new_note(&mut self) {
        let tab = self.make_tab("");
        self.add_tab(tab);
    }

    /// Adds a tab at the end, or after the other pinned tabs when it is pinned, and shows it.
    pub fn add_tab(&mut self, tab: Tab) {
        self.active = if tab.pinned { self.pinned() } else { self.tabs.len() };
        self.tabs.insert(self.active, tab);
    }

    /// The tab that holds the file at `path`.
    pub fn tab_of(&self, path: &Path) -> Option<u64> {
        let holds = |t: &&Tab| t.path.as_deref().is_some_and(|p| same_path(p, path));
        self.tabs.iter().find(holds).map(|t| t.id)
    }

    pub fn activate(&mut self, id: u64) {
        if let Some(index) = self.tabs.iter().position(|t| t.id == id) {
            self.active = index;
        }
    }

    /// Closes a tab, after a question when it is a file with unsaved changes. "Reopen closed
    /// tab" brings it back.
    pub fn close_tab(&mut self, id: u64) {
        let Some(tab) = self.tabs.iter().find(|t| t.id == id) else {
            return;
        };
        // It closes when the save that runs is done.
        if tab.close_when_saved {
            return;
        }
        if tab.path.is_none() || !tab.doc.is_modified() || tab.loading.is_some() {
            return self.close_now(id);
        }
        let (name, path) = (tab.title(), tab.path.as_deref().unwrap_or(Path::new("")).display());
        let (title, text) = if tab.outside.is_gone() {
            let text = format!(
                "{path} was deleted, moved or renamed. If you save, it is created there again. If you don't save, the text will be lost."
            );
            (format!("Save {name}?"), text)
        } else {
            let text = format!("If you don't save, your changes to {path} will be lost.");
            (format!("Save changes to {name}?"), text)
        };
        let back = self.tab().id;
        self.ask(Question {
            title,
            text,
            choices: vec![
                Choice::new("Save", move |app, _| {
                    app.activate(id);
                    if app.tab().id == id {
                        app.tab_mut().close_when_saved = true;
                        app.save(false);
                    }
                    app.after_question(back);
                }),
                Choice::new("Don't save", move |app, _| {
                    app.close_now(id);
                    app.after_question(back);
                }),
                // It also ends the closing of several tabs.
                Choice::new("Cancel", |app, _| app.questions.retain(|q| q.closes.is_none())),
            ],
            closes: Some(id),
        });
    }

    /// Shows the tab that the next question is about, or else the one that was in view before.
    fn after_question(&mut self, back: u64) {
        let next = self.questions.front().and_then(|question| question.closes);
        self.activate(next.unwrap_or(back));
    }

    /// Closes a tab without a question. Unsaved changes of a file are lost.
    pub(super) fn close_now(&mut self, id: u64) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let mut tab = self.tabs.remove(index);
        if tab.shows_source {
            tab.show_source(false);
        }
        self.keep_closed(tab);
        if self.active > index || self.active == self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        if self.tabs.is_empty() {
            self.new_note();
        }
    }
}
