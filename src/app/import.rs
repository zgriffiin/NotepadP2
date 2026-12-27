//! "Import tabs from Notepad++". Reading is done in `notepad.rs`, on a thread.

use super::files::Done;
use super::outside::Outside;
use super::saved::Origin;
use super::{App, Message, Tab};
use crate::commands::{BASE, Command};
use crate::doc::Document;
use crate::doc::{Edit, Selection};
use crate::files::Opened;
use crate::notepad;
use crate::view::{Anchor, View};
use ropey::Rope;
use std::path::PathBuf;

/// How many names of files a message lists.
const NAMES: usize = 3;

pub const COMMANDS: &[Command] = &[Command {
    name: "Import tabs from Notepad++",
    when: |app| app.notepad.is_some(),
    run: |app, _| app.import(),
    ..BASE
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
            text: format!(
                "Import {count} open {tabs} from Notepad++, including unsaved notes and changes? Notepad++ is not \
                 changed. You can also do this later from All commands (Ctrl+Shift+P)."
            ),
            is_problem: false,
            until: None,
            action: Some(("Import tabs", Box::new(|app, _| app.import()))),
            about: None,
        });
    }

    pub fn import(&mut self) {
        if let Some(folder) = self.notepad.clone() {
            self.read(move || Done::NotepadRead(notepad::read(&folder)));
            self.tell("Importing tabs from Notepad++…", false);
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
            self.tabs.retain(|tab| tab.id != id || !tab.is_blank());
        }
        self.active = self.active.min(self.tabs.len() - 1);
        if let Some(id) = in_view {
            self.activate(id);
        }
        // The user may be typing in the find field, which keeps the keyboard.
        self.find.moved_to(self.tab().id);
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
            text: from.hash,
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
            if tab.is_untouched(Some(tab.id) == open) {
                let edit = Edit::new(0..tab.doc.len(), text.to_string());
                tab.doc.follow_file(vec![edit], loaded.base.format);
                tab.doc.mark_modified();
                tab.origin = origin;
                if tab.path.is_some() {
                    // The changes were made to the version that Notepad++ knew. If the file is
                    // another one now, the user is asked before a save replaces that.
                    tab.disk = Some(loaded.stamp);
                    tab.outside = Outside::default();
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
        tab.doc.format = loaded.base.format;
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
    /// True when the user changed nothing since the tab was imported or, for `same_file`, since
    /// it was opened or saved.
    fn is_untouched(&self, same_file: bool) -> bool {
        let is_saved = same_file && !self.doc.is_modified();
        let as_imported = |text: &Rope| self.origin.as_ref().is_some_and(|o| o.text == notepad::hash(text));
        self.loading.is_none() && !self.doc.read_only && (is_saved || as_imported(self.doc.text()))
    }
}

/// True for "new 1", the name that Notepad++ gives a note. The first line says more.
fn is_default_name(name: &str) -> bool {
    let number = name.strip_prefix("new ");
    number.is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

fn summary(count: usize, failed: &[String]) -> String {
    let done = match count {
        0 if failed.is_empty() => return "There is nothing new to import from Notepad++.".into(),
        0 => String::new(),
        1 => "Imported 1 tab from Notepad++.".into(),
        _ => format!("Imported {count} tabs from Notepad++."),
    };
    let names = failed.iter().take(NAMES).cloned().collect::<Vec<_>>().join(", ");
    let failed = match failed.len() {
        0 => return done,
        1 => format!("Couldn't open {names}. It is still in Notepad++."),
        n if n <= NAMES => format!("Couldn't open {n} files: {names}. They are still in Notepad++."),
        n => format!(
            "Couldn't open {n} files: {names} and {} more. They are still in Notepad++.",
            n - NAMES
        ),
    };
    format!("{done} {failed}").trim_start().to_owned()
}
