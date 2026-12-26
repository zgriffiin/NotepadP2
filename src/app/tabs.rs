//! Tabs: each holds a note or a file.

use super::App;
use super::outside::Outside;
use super::structure::Checked;
use crate::commands::{ALWAYS, BASE, CTRL, CTRL_SHIFT, Command, key};
use crate::doc::Document;
use crate::files::Stamp;
use crate::present::Kind;
use crate::view::View;
use eframe::egui::Key;
use std::path::PathBuf;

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
        self.view.present(kind.presenter());
        self.forget_structure();
    }

    /// The file name, or the first line with text of a note.
    pub fn title(&self) -> String {
        if let Some(path) = &self.path {
            let name = path.file_name().unwrap_or(path.as_os_str());
            return name.to_string_lossy().into_owned();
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
        self.path.is_none() && self.doc.is_empty()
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

    pub fn activate(&mut self, id: u64) {
        if let Some(index) = self.tabs.iter().position(|t| t.id == id) {
            self.active = index;
        }
    }

    /// Closes a tab. It is kept, so it can be opened again as it was.
    pub fn close_tab(&mut self, id: u64) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let mut tab = self.tabs.remove(index);
        if tab.shows_source {
            tab.show_source(false);
        }
        if !tab.is_blank() {
            self.closed.push(tab);
        }
        if self.active > index || self.active == self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        if self.tabs.is_empty() {
            self.new_note();
        }
    }

    pub fn reopen_tab(&mut self) {
        if let Some(mut tab) = self.closed.pop() {
            tab.outside.stop_looking();
            self.add_tab(tab);
        }
    }
}
