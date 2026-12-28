//! Keeps the tabs and all text that is not in a file, so they are there again after closing, a
//! crash or a restart. What is on disk, and in which order it is written, is in `saved.rs`.

use super::closed::{Closed, What};
use super::files::Done;
use super::saved::{self, ClosedRecord, Found, Record, Saved, Slot};
use super::{App, Tab};
use crate::doc::{Document, Selection};
use crate::files::{self, Opened};
use crate::view::{Anchor, View};
use eframe::egui;
use ropey::Rope;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

/// Text is kept when nothing changed for this long,
const PAUSE: Duration = Duration::from_millis(500);
/// and at least this often while it changes.
const LONGEST: Duration = Duration::from_secs(3);
/// Closed tabs are kept for 30 days, in seconds.
const CLOSED_KEPT: u64 = 30 * 24 * 60 * 60;
/// How the warning starts that writing fails.
pub(super) const NOT_KEPT: &str = "Couldn't back up your notes and unsaved changes.";

/// The text of a tab as it is on disk.
pub struct Kept {
    name: String,
    text: Rope,
}

/// A restored tab whose file is still being read.
pub struct Loading {
    pub record: Record,
    /// Why the file could not be read.
    pub problem: Option<String>,
}

#[derive(Default)]
pub struct Session {
    slot: Option<Slot>,
    /// A number made from everything that is kept, as it was in the last frame.
    seen: u64,
    /// The first and the last change that are not kept yet.
    changed: Option<(Instant, Instant)>,
    /// A text of the session is no longer on disk.
    is_missing: bool,
    /// The names of what could not be saved before the app closed, to tell at the next start.
    not_saved: Vec<String>,
    /// The user was told that writing fails.
    told: bool,
}

pub(super) fn now() -> u64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

impl App {
    /// Brings back the tabs of the last time, or starts with an empty note. Returns true when
    /// the app starts for the first time.
    pub(super) fn start_session(&mut self) -> bool {
        // Tabs keep their numbers, so new ones start higher than any before.
        let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        self.next_tab = since.map_or(1, |d| u64::try_from(d.as_nanos()).unwrap_or(1));
        let mut is_first_start = false;
        if self.store.folder().is_some() {
            match Slot::open(&self.store) {
                Ok((slot, found)) => {
                    self.session.slot = Some(slot);
                    is_first_start = found.is_first_start;
                    self.restore_all(found);
                }
                Err(why) => self.tell(format!("Notes can't be kept after you close the app. {why}"), true),
            }
        }
        if self.tabs.is_empty() {
            self.new_note();
        }
        is_first_start
    }

    fn restore_all(&mut self, found: Found) {
        let Saved {
            active,
            tabs,
            closed,
            not_saved,
            ..
        } = found.saved;
        let ids = tabs.iter().chain(closed.iter().map(|c| &c.tab)).map(|r| r.id);
        self.next_tab = self.next_tab.max(ids.max().unwrap_or(0));
        // The file in view is read first.
        let (first, rest): (Vec<_>, Vec<_>) = tabs.into_iter().enumerate().partition(|(_, r)| r.id == active);
        let mut restored: Vec<(usize, Tab)> = Vec::new();
        for (place, record) in first.into_iter().chain(rest) {
            let text = self.text_reader(&record).map(|read| read());
            restored.extend(self.restore(record, text).map(|tab| (place, tab)));
        }
        // Pinned tabs come first, also those of another window that ended.
        restored.sort_by_key(|(place, tab)| (!tab.pinned, *place));
        if found.is_damaged {
            let texts = if self.session.is_missing {
                "The text of some notes is no longer on this PC"
            } else {
                "All notes and unsaved changes are restored"
            };
            let text = format!(
                "The list of open tabs was damaged. {texts}, and some files may be missing from the tabs. Open those \
                 again."
            );
            self.tell(text, true);
        } else if self.session.is_missing {
            let text =
                "Some notes or unsaved changes couldn't be restored, because their text is no longer on this PC.";
            self.tell(text, true);
        }
        if let Some(why) = found.unread {
            let text = format!(
                "Your tabs couldn't be restored yet, because the file that lists them can't be read. Your notes and \
                 unsaved changes are still on this PC. Close NotepadP2 and start it again to restore them. New \
                 notes are kept too, and all tabs come back together then. {}",
                files::reason(&why)
            );
            self.tell(text, true);
        }
        if found.is_held {
            let text = "Some tabs of another window couldn't be restored yet, because another program is using their \
                        files. Close NotepadP2 and start it again to restore them.";
            self.tell(text, true);
        }
        if !not_saved.is_empty() {
            let names = not_saved.join(", ");
            let text = format!(
                "Couldn't save {names} before NotepadP2 closed. Your changes are restored here, but they are not in \
                 the file yet. Save again."
            );
            self.tell(text, true);
        }
        self.tabs = restored.into_iter().map(|(_, tab)| tab).collect();
        self.activate(active);
        let record = |c: ClosedRecord| Closed {
            at: c.at,
            what: What::Record(c.tab),
        };
        self.closed = closed.into_iter().map(record).collect();
        // A file that was gone may still be gone, which looks the same as before.
        let gone = self.tabs.iter().filter(|t| t.path.is_some() && t.disk.is_none());
        for id in gone.map(|t| t.id).collect::<Vec<_>>() {
            self.look_at(id);
        }
    }

    /// Reads the kept text of a tab, when it has one.
    fn text_reader(&self, record: &Record) -> Option<impl FnOnce() -> io::Result<String> + Send + use<>> {
        let slot = self.session.slot.as_ref()?;
        Some(slot.text_reader(&self.store, record.text.as_ref()?))
    }

    /// Makes the tab again, with its kept text. The text of a file without unsaved changes comes
    /// later, because the disk or the network can be slow. `None` when the text of a note is gone.
    fn restore(&mut self, mut record: Record, text: Option<io::Result<String>>) -> Option<Tab> {
        let mut kept = None;
        if let (Some(name), Some(text)) = (&record.text, text) {
            match text {
                Ok(text) => kept = Some((name.clone(), text)),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    self.session.is_missing = true;
                    record.path.as_ref()?;
                    record.text = None;
                }
                Err(error) => return Some(Tab::unread(record, Some(files::reason(&error)))),
            }
        }
        let mut tab = Tab::new(record.id, kept.as_ref().map_or("", |(_, text)| text));
        tab.pinned = record.pinned;
        tab.name.clone_from(&record.name);
        tab.origin.clone_from(&record.origin);
        match record.path() {
            Some(path) => tab.set_path(path),
            None => tab.set_kind(record.kind),
        }
        if record.shows_source {
            tab.shows_source = true;
            tab.present();
        }
        match kept {
            Some((name, _)) => {
                tab.doc.format = record.format;
                tab.disk = record.disk;
                tab.doc.mark_modified();
                tab.show_place(&record);
                let text = tab.doc.text().clone();
                tab.kept = Some(Kept { name, text });
            }
            None if tab.path.is_some() => {
                self.read_restored(record.id, record.path().unwrap_or_default());
                tab.wait_for(record, None);
            }
            None => {}
        }
        Some(tab)
    }

    /// Takes in the file of a restored tab.
    pub(super) fn restored(&mut self, id: u64, result: Result<Box<Opened>, String>) {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        match result {
            Ok(opened) => {
                let Some(loading) = tab.loading.take() else { return };
                tab.doc = Document::from_rope(opened.loaded.base.text.clone());
                tab.view = View::with(opened.prepared, &tab.doc, tab.presenter());
                tab.adopt(opened.loaded);
                tab.show_place(&loading.record);
            }
            Err(error) => {
                if let Some(loading) = &mut tab.loading {
                    loading.problem = Some(error);
                }
            }
        }
    }

    fn read_restored(&mut self, id: u64, path: PathBuf) {
        self.read(move || Done::Restored(id, files::open(&path).map(Box::new)));
    }

    /// Reads a restored tab once more, after that failed.
    pub fn read_again(&mut self, id: u64) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let failed = self.tabs[index].loading.as_ref().filter(|l| l.problem.is_some());
        let Some(record) = failed.map(|l| l.record.clone()) else {
            return;
        };
        self.tabs[index] = Tab {
            pinned: self.tabs[index].pinned,
            ..self.reread(record)
        };
    }

    /// A tab that gets its text a moment later.
    pub(super) fn reread(&mut self, record: Record) -> Tab {
        let id = record.id;
        match self.text_reader(&record) {
            Some(read) => self.read(move || Done::TextRead(id, read())),
            None if record.path.is_some() => self.read_restored(id, record.path().unwrap_or_default()),
            // An empty note.
            None => return self.restore(record, None).unwrap_or_else(|| self.make_tab("")),
        }
        Tab::unread(record, None)
    }

    /// Takes in the kept text of a tab that was opened again.
    pub(super) fn text_read(&mut self, id: u64, text: io::Result<String>) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let Some(loading) = &self.tabs[index].loading else {
            return;
        };
        let (record, pinned) = (loading.record.clone(), self.tabs[index].pinned);
        let is_note = record.path.is_none();
        self.session.is_missing = false;
        match self.restore(record, Some(text)) {
            Some(tab) => self.tabs[index] = Tab { pinned, ..tab },
            None => {
                self.close_now(id);
                // There is nothing left to open again.
                self.closed.retain(|c| c.record().id != id);
                self.find.moved_to(self.tab().id);
            }
        }
        if self.session.is_missing {
            let whose = if is_note {
                "the text of a note"
            } else {
                "the unsaved changes to a file"
            };
            self.tell(
                format!("Couldn't restore {whose}, because the text is no longer on this PC."),
                true,
            );
        }
    }

    /// Writes what changed, a moment after the last change. Call it in every frame: it only
    /// looks at a few numbers of each tab.
    pub(crate) fn keep_session(&mut self, ctx: &egui::Context) {
        if self.session.slot.is_none() {
            return;
        }
        let now = Instant::now();
        self.tell_problem();
        if self.session.told {
            // The warning goes away as soon as writing works again.
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        let seen = self.fingerprint();
        if seen != std::mem::replace(&mut self.session.seen, seen) {
            let first = self.session.changed.map_or(now, |(first, _)| first);
            self.session.changed = Some((first, now));
        }
        let Some((first, last)) = self.session.changed else {
            return;
        };
        let due = (last + PAUSE).min(first + LONGEST);
        if now >= due {
            self.write_session();
            // Looks whether that worked.
            ctx.request_repaint_after(Duration::from_secs(1));
        } else {
            ctx.request_repaint_after(due - now);
        }
    }

    /// True when closing the window loses no text.
    pub(super) fn keeps_text(&self) -> bool {
        self.session.slot.is_some() && self.store.problem().is_none()
    }

    /// Tells the user when writing fails, once until it works again.
    fn tell_problem(&mut self) {
        let problem = self.store.problem();
        let is_new = problem.is_some() && !self.session.told;
        let was_told = std::mem::replace(&mut self.session.told, problem.is_some());
        if problem.is_none() && was_told {
            self.problems.retain(|problem| !problem.text.starts_with(NOT_KEPT));
        }
        if let Some(why) = problem.filter(|_| is_new) {
            let text = format!(
                "{NOT_KEPT} Keep NotepadP2 open, or save them to files, because the latest text may be lost when \
                 it closes. NotepadP2 tries again every second. {why}"
            );
            self.tell(text, true);
        }
    }

    /// Changes when something changes that is kept.
    fn fingerprint(&self) -> u64 {
        let mut hash = DefaultHasher::new();
        (self.active, self.closed.len()).hash(&mut hash);
        for tab in &self.tabs {
            let (selection, top) = (tab.doc.selection(), tab.view.anchor());
            (tab.id, tab.doc.version(), tab.doc.state(), tab.doc.is_modified()).hash(&mut hash);
            (selection.anchor, selection.head, top.start, top.below.to_bits()).hash(&mut hash);
            (tab.pinned, tab.kind, tab.shows_source).hash(&mut hash);
            (tab.loading.is_some(), &tab.path).hash(&mut hash);
            tab.origin.hash(&mut hash);
        }
        hash.finish()
    }

    /// Writes the texts that changed and then the session, in the background.
    fn write_session(&mut self) {
        self.session.changed = None;
        let Some(slot) = &mut self.session.slot else { return };
        let now = now();
        self.closed.retain(|c| c.at + CLOSED_KEPT > now);
        let closed = self.closed.iter_mut().filter_map(Closed::tab_mut);
        for tab in self.tabs.iter_mut().chain(closed) {
            if !tab.has_own_text() {
                tab.kept = None;
                continue;
            }
            let text = tab.doc.text();
            if tab.kept.as_ref().is_some_and(|kept| kept.text.is_instance(text)) {
                continue;
            }
            let name = tab.kept.take().map(|kept| kept.name).unwrap_or_else(|| {
                self.next_tab += 1;
                saved::text_name(tab.id, self.next_tab)
            });
            slot.save_text(&self.store, &name, text);
            tab.kept = Some(Kept {
                name,
                text: text.clone(),
            });
        }
        let saved = Saved {
            active: self.tabs[self.active].id,
            tabs: self.tabs.iter().map(Tab::record).collect(),
            closed: self.closed.iter().map(Closed::saved).collect(),
            gone: Vec::new(),
            not_saved: std::mem::take(&mut self.session.not_saved),
        };
        slot.save(&self.store, saved);
    }
}

/// Keeps the last changes when the window closes. The store then waits until they are written.
impl Drop for App {
    fn drop(&mut self) {
        // After a crash in the middle of a change, what was kept before it is better.
        if !std::thread::panicking() {
            // Windows can end the app while it waits for a save.
            self.write_session();
            self.session.not_saved = self.finish_saves();
            self.write_session();
            // A save that hangs must end with the process. Later, it could replace what another
            // window has saved since.
            if !self.files.saving.is_empty() {
                crate::print::stop();
            }
        }
    }
}

impl Tab {
    /// A tab whose text is on disk but is not read yet, or could not be read.
    fn unread(record: Record, problem: Option<String>) -> Self {
        let mut tab = Self::new(record.id, "");
        tab.pinned = record.pinned;
        tab.name.clone_from(&record.name);
        tab.origin.clone_from(&record.origin);
        if let Some(path) = record.path() {
            tab.set_path(path);
        }
        tab.shows_source = record.shows_source;
        tab.wait_for(record, problem);
        tab
    }

    /// Until the text is here, no command can change or save the tab.
    fn wait_for(&mut self, record: Record, problem: Option<String>) {
        self.loading = Some(Loading { record, problem });
        self.doc.read_only = true;
    }

    /// True when the tab has text that is in no file of the user.
    fn has_own_text(&self) -> bool {
        self.loading.is_none()
            && if self.path.is_some() {
                self.doc.is_modified()
            } else {
                !self.doc.is_empty()
            }
    }

    pub(super) fn record(&self) -> Record {
        let (selection, top) = (self.doc.selection(), self.view.anchor_in(&self.doc));
        let record = Record {
            id: self.id,
            path: self.path.as_deref().map(saved::path_text),
            name: self.name.clone(),
            text: self.kept.as_ref().map(|kept| kept.name.clone()),
            kind: self.kind,
            shows_source: self.shows_source,
            format: self.doc.format,
            pinned: self.pinned,
            anchor: selection.anchor,
            head: selection.head,
            top: top.start,
            below: top.below,
            disk: self.disk,
            origin: self.origin.clone(),
        };
        match &self.loading {
            // The place in the text is not used yet.
            Some(loading) => Record {
                pinned: self.pinned,
                shows_source: self.shows_source,
                ..loading.record.clone()
            },
            None => record,
        }
    }

    /// Puts the caret and the scroll position where they were.
    pub(super) fn show_place(&mut self, record: &Record) {
        self.doc.select(Selection::new(record.anchor, record.head));
        self.view.scroll_to(Anchor {
            start: record.top.min(self.doc.len()),
            below: record.below,
        });
    }
}
