//! "Import tabs from Notepad++". Reading is done in `notepad.rs`, on a thread.

use super::files::Done;
use super::saved::Origin;
use super::{App, Message, Tab};
use crate::commands::Command;
use crate::doc::Document;
use crate::doc::{Edit, Kind as EditKind, Selection};
use crate::files::Opened;
use crate::notepad;
use crate::view::{Anchor, View};
use ropey::Rope;
use std::path::PathBuf;

/// How many names of files a message lists.
const NAMES: usize = 3;

pub const COMMANDS: &[Command] = &[Command {
    name: "Import tabs from Notepad++",
    keys: &[],
    when: |app| app.notepad.is_some(),
    run: |app, _| app.import(),
}];

impl App {
    /// Lets the user import the tabs of Notepad++, which keeps them in `folder`. The first time
    /// the app starts, it offers that.
    #[must_use]
    pub fn with_notepad(mut self, folder: Option<PathBuf>) -> Self {
        if let Some(folder) = &folder
            && self.is_first_start
        {
            let folder = folder.clone();
            self.read(move || Done::NotepadCounted(notepad::count(&folder)));
        }
        self.notepad = folder;
        self
    }

    pub(super) fn offer_import(&mut self, count: usize) {
        if count == 0 || self.message.is_some() {
            return;
        }
        let tabs = if count == 1 { "tab" } else { "tabs" };
        self.message = Some(Message {
            text: format!("Import {count} open {tabs} from Notepad++? You can also do this later from All commands."),
            is_problem: false,
            until: None,
            action: Some(("Import tabs", App::import)),
        });
    }

    pub fn import(&mut self) {
        if let Some(folder) = self.notepad.clone() {
            self.read(move || Done::NotepadRead(notepad::read(&folder)));
        }
    }

    pub(super) fn imported(&mut self, result: Result<Vec<notepad::Tab>, String>) {
        let tabs = match result {
            Ok(tabs) => tabs,
            Err(why) => return self.tell(format!("Couldn't import from Notepad++. {why}"), true),
        };
        let only_blank = self.tabs.len() == 1 && self.tab().is_blank();
        let blank = only_blank.then(|| self.tab().id);
        let (mut count, mut failed, mut in_view) = (0, Vec::new(), None);
        for mut tab in tabs {
            let is_in_view = tab.in_view;
            let opened = std::mem::replace(&mut tab.opened, Err(String::new()));
            match opened {
                Ok(opened) => {
                    if let Some(id) = self.take_in(tab, opened) {
                        count += 1;
                        in_view = in_view.or(is_in_view.then_some(id));
                    }
                }
                Err(_) => failed.push(tab.path.map_or(tab.name, |path| path.display().to_string())),
            }
        }
        if let Some(id) = blank.filter(|_| count > 0) {
            self.tabs.retain(|tab| tab.id != id);
        }
        self.active = self.active.min(self.tabs.len() - 1);
        if let Some(id) = in_view {
            self.activate(id);
        }
        let is_problem = !failed.is_empty();
        self.tell(summary(count, &failed), is_problem);
    }

    /// Opens a tab of Notepad++ here, or brings a tab that was imported before up to date.
    /// Returns its id, or `None` when nothing is new.
    fn take_in(&mut self, from: notepad::Tab, opened: Opened) -> Option<u64> {
        let Opened { loaded, prepared } = opened;
        let text = &loaded.base.text;
        let origin = from.unsaved.as_ref().map(|name| Origin {
            name: name.clone(),
            text: hash(text.chars()),
        });
        let same = |t: &Tab| {
            origin
                .as_ref()
                .is_some_and(|o| t.origin.as_ref().is_some_and(|t| t.name == o.name))
        };
        let open = from.path.as_ref().and_then(|path| self.tab_of(path));
        let there = self.tabs.iter().position(|t| same(t) || Some(t.id) == open);
        let is_known = match &origin {
            Some(origin) => self.has_origin(origin),
            None => there.is_some(),
        };
        if is_known {
            return None;
        }
        if let Some(index) = there {
            let tab = &mut self.tabs[index];
            if tab.is_untouched() {
                let selection = tab.doc.selection();
                let edit = Edit::new(0..tab.doc.len(), text.to_string());
                tab.doc.apply(vec![edit], selection, EditKind::Whole);
                tab.origin = origin;
                if tab.path.is_some() {
                    tab.disk = Some(loaded.stamp);
                }
                return Some(tab.id);
            }
        }
        // It changed there and here. Both are kept, the one from there as a note.
        let path = from.path.clone().filter(|_| there.is_none());
        let mut tab = self.make_tab("");
        tab.doc = Document::from_rope(text.clone());
        tab.view = View::with(prepared, &tab.doc, tab.kind.presenter());
        tab.name = match &from.path {
            Some(path) => path
                .file_name()
                .map(|name| format!("{} from Notepad++", name.to_string_lossy())),
            None => Some(from.name).filter(|name| !is_default_name(name)),
        };
        if let Some(path) = path {
            tab.set_path(path);
            tab.name = None;
            tab.disk = Some(loaded.stamp);
        }
        tab.format = loaded.base.format;
        if origin.is_some() {
            tab.doc.mark_modified();
        } else {
            tab.adopt(loaded);
        }
        tab.origin = origin;
        tab.pinned = from.pinned;
        tab.doc.select(Selection::new(from.anchor, from.head));
        let line = from.line.min(tab.doc.text().len_lines() - 1);
        tab.view.scroll_to(Anchor {
            start: tab.doc.text().line_to_char(line),
            below: 0.0,
        });
        let id = tab.id;
        self.add_tab(tab);
        Some(id)
    }
}

impl Tab {
    /// True when the user changed nothing since the tab was opened or imported.
    fn is_untouched(&self) -> bool {
        let is_saved = self.path.is_some() && !self.doc.is_modified();
        let as_imported = |text: &Rope| self.origin.as_ref().is_some_and(|o| o.text == hash(text.chars()));
        self.loading.is_none() && (is_saved || as_imported(self.doc.text()))
    }
}

/// True for "new 1", the name that Notepad++ gives a note. The first line says more.
fn is_default_name(name: &str) -> bool {
    let number = name.strip_prefix("new ");
    number.is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// A number for a text that stays the same in later versions of the app (FNV-1a).
fn hash(text: impl Iterator<Item = char>) -> u64 {
    text.fold(0xcbf2_9ce4_8422_2325, |hash, c| {
        (hash ^ u64::from(u32::from(c))).wrapping_mul(0x0100_0000_01b3)
    })
}

fn summary(count: usize, failed: &[String]) -> String {
    let done = match count {
        0 => "There is nothing new to import from Notepad++.".to_owned(),
        1 => "Imported 1 tab from Notepad++.".to_owned(),
        _ => format!("Imported {count} tabs from Notepad++."),
    };
    let names = failed.iter().take(NAMES).cloned().collect::<Vec<_>>().join(", ");
    match failed.len() {
        0 => done,
        1 => format!("{done} Couldn't open {names}."),
        n if n <= NAMES => format!("{done} Couldn't open {n} files: {names}."),
        n => format!("{done} Couldn't open {n} files: {names} and {} more.", n - NAMES),
    }
}
