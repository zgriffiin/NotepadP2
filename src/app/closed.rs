//! Closed tabs, which can be opened again for 30 days.

use super::saved::{ClosedRecord, Origin, Record};
use super::session::now;
use super::{App, Tab};
use crate::fsutil::same_path;

/// A closed tab, to open again.
pub struct Closed {
    /// When it was closed, in seconds since 1970.
    pub(super) at: u64,
    pub(super) what: What,
}

pub(super) enum What {
    /// A note closed since the app started, with its undo history.
    Tab(Box<Tab>),
    Record(Record),
}

impl App {
    /// Puts a tab that left the window with the closed ones. Text of a file that is not saved
    /// is given up here, so ask first.
    pub(super) fn keep_closed(&mut self, tab: Tab) {
        let what = if tab.path.is_some() || tab.loading.is_some() {
            // Its file has the text. It is read again then, because it may change until then.
            let path = tab.path.clone();
            // A closed tab that still has unsaved text, because that could not be read, stays.
            self.closed.retain(|c| {
                let other = c.record();
                other.text.is_some() || other.path.is_none() || other.path() != path
            });
            let mut record = tab.record();
            if tab.loading.is_none() {
                record.text = None;
            }
            if tab.doc.is_modified() {
                // Another import can bring the changes back that the user gave up here.
                record.origin = None;
            }
            What::Record(record)
        } else {
            What::Tab(Box::new(tab))
        };
        if !matches!(&what, What::Tab(tab) if tab.is_blank()) {
            self.closed.push(Closed { at: now(), what });
        }
    }

    /// Closes a tab that was waiting for its save, unless its text changed meanwhile. When it
    /// stays, another tab with the same file is no longer needed, unless that has unsaved changes.
    pub(super) fn close_saved(&mut self, id: u64) {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        if std::mem::take(&mut tab.close_when_saved) && !tab.doc.is_modified() {
            self.close_now(id);
        } else {
            self.close_doubles(id);
        }
    }

    /// Closes the other tabs that hold the file of this one, and nothing else.
    fn close_doubles(&mut self, id: u64) {
        let path = self.tabs.iter().find(|t| t.id == id).and_then(|t| t.path.clone());
        let Some(path) = path else { return };
        let is_double = |t: &&Tab| {
            let same = t.path.as_deref().is_some_and(|p| same_path(p, &path));
            let unread = t.loading.as_ref().is_some_and(|l| l.record.text.is_some());
            t.id != id && same && !t.doc.is_modified() && !unread && !self.files.is_saving(t.id)
        };
        let doubles: Vec<u64> = self.tabs.iter().filter(is_double).map(|t| t.id).collect();
        for double in doubles {
            let Some(index) = self.tabs.iter().position(|t| t.id == double) else {
                continue;
            };
            // The tab that stays takes over what the user did to the other one.
            if self.active == index {
                self.activate(id);
            }
            if self.tabs[index].pinned
                && let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id && !t.pinned)
            {
                tab.pinned = true;
                self.move_tab(id, index);
            }
            self.close_now(double);
        }
    }

    pub fn reopen_tab(&mut self) {
        let Some(closed) = self.closed.pop() else { return };
        let tab = match closed.what {
            What::Tab(tab) => *tab,
            What::Record(mut record) => {
                if let Some(path) = record.path().filter(|_| record.text.is_none())
                    && let Some(id) = self.tab_of(&path)
                {
                    return self.activate(id);
                }
                if record.text.is_none() {
                    // What a thread still does for the closed file does not reach this tab. A tab
                    // with a text keeps its id, by which `saved::adopt` knows it.
                    self.next_tab += 1;
                    record.id = self.next_tab;
                }
                self.reread(record)
            }
        };
        self.add_tab(tab);
    }

    /// True when a note of Notepad++ is here, open or closed, with this text.
    pub(super) fn has_origin(&self, origin: &Origin) -> bool {
        let closed = self.closed.iter().filter_map(|c| match &c.what {
            What::Tab(tab) => tab.origin.as_ref(),
            What::Record(record) => record.origin.as_ref(),
        });
        let open = self.tabs.iter().filter_map(|t| t.origin.as_ref());
        open.chain(closed).any(|o| o == origin)
    }
}

impl Closed {
    /// The tab itself, when it was closed since the app started and is no file.
    pub(super) fn tab_mut(&mut self) -> Option<&mut Tab> {
        match &mut self.what {
            What::Tab(tab) => Some(tab),
            What::Record(_) => None,
        }
    }

    pub(super) fn record(&self) -> Record {
        match &self.what {
            What::Tab(tab) => tab.record(),
            What::Record(record) => record.clone(),
        }
    }

    pub(super) fn saved(&self) -> ClosedRecord {
        ClosedRecord {
            at: self.at,
            tab: self.record(),
        }
    }
}
