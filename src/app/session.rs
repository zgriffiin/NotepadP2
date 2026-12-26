//! Keeps the tabs and all text that is not in a file, so they are there again after closing, a
//! crash or a restart. What is on disk, and in which order it is written, is in `saved.rs`.

use super::files::Done;
use super::saved::{self, ClosedRecord, Found, Record, Saved, Slot};
use super::{App, Tab};
use crate::doc::{Document, Selection};
use crate::files::{self, Opened};
use crate::view::{Anchor, View};
use eframe::egui;
use ropey::Rope;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

/// Text is kept when nothing changed for this long,
const PAUSE: Duration = Duration::from_millis(500);
/// and at least this often while it changes.
const LONGEST: Duration = Duration::from_secs(3);
/// After a write failed, it is tried again.
const TRY_AGAIN: Duration = Duration::from_secs(5);
/// Closed tabs are kept for 30 days, in seconds.
const CLOSED_KEPT: u64 = 30 * 24 * 60 * 60;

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

/// A closed tab, to open again.
pub struct Closed {
    /// When it was closed, in seconds since 1970.
    at: u64,
    what: What,
}

enum What {
    /// A note closed since the app started, with its undo history.
    Tab(Box<Tab>),
    Record(Record),
}

#[derive(Default)]
pub struct Session {
    slot: Option<Slot>,
    /// A number made from everything that is kept, as it was in the last frame.
    seen: u64,
    /// The first and the last change that are not kept yet.
    changed: Option<(Instant, Instant)>,
    /// How many texts could not be read.
    unread: usize,
    /// The user was told that writing fails.
    told: bool,
}

fn now() -> u64 {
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
            active, tabs, closed, ..
        } = found.saved;
        let ids = tabs.iter().chain(closed.iter().map(|c| &c.tab)).map(|r| r.id);
        self.next_tab = self.next_tab.max(ids.max().unwrap_or(0));
        // The file in view is read first.
        let (first, rest): (Vec<_>, Vec<_>) = tabs.into_iter().enumerate().partition(|(_, r)| r.id == active);
        let mut restored: Vec<(usize, Tab)> = Vec::new();
        for (place, record) in first.into_iter().chain(rest) {
            restored.extend(self.restore(record).map(|tab| (place, tab)));
        }
        restored.sort_by_key(|(place, _)| *place);
        if found.is_damaged {
            let text = "The list of tabs was damaged. Your notes are here, but some files may have to be opened again.";
            self.tell(text, true);
        } else if self.session.unread > 0 {
            let text = "Couldn't read the text of some notes. NotepadP2 tries again when it starts the next time.";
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

    /// Makes the tab again. The text of a file without unsaved changes comes later, because
    /// the disk or the network can be slow. `None` when the text of a note cannot be read.
    fn restore(&mut self, record: Record) -> Option<Tab> {
        let kept = record.text.as_ref().and_then(|name| {
            let slot = self.session.slot.as_mut()?;
            let text = slot.load_text(&self.store, name);
            if text.is_err() {
                slot.leave_text(name);
                self.session.unread += 1;
            }
            Some((name.clone(), text.ok()?))
        });
        if kept.is_none() && record.text.is_some() && record.path.is_none() {
            return None;
        }
        let mut tab = Tab::new(record.id, kept.as_ref().map_or("", |(_, text)| text));
        tab.pinned = record.pinned;
        tab.name.clone_from(&record.name);
        tab.origin.clone_from(&record.origin);
        match record.path() {
            Some(path) => tab.set_path(path),
            None => tab.set_kind(record.kind),
        }
        match kept {
            Some((name, _)) => {
                tab.format = record.format;
                tab.disk = record.disk;
                tab.doc.mark_modified();
                tab.show_place(&record);
                let text = tab.doc.text().clone();
                tab.kept = Some(Kept { name, text });
            }
            None if tab.path.is_some() => {
                self.read_restored(record.id, record.path().unwrap_or_default());
                tab.loading = Some(Loading { record, problem: None });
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
                tab.view = View::with(opened.prepared, &tab.doc, tab.kind.presenter());
                tab.adopt(opened.loaded);
                tab.show_place(&loading.record);
            }
            Err(why) => {
                if let Some(loading) = &mut tab.loading {
                    loading.problem = Some(why);
                }
            }
        }
    }

    fn read_restored(&mut self, id: u64, path: PathBuf) {
        self.read(move || Done::Restored(id, files::open(&path).map(Box::new)));
    }

    /// Reads the file of a restored tab once more, after that failed.
    pub fn read_again(&mut self, id: u64) {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        if let (Some(loading), Some(path)) = (&mut tab.loading, &tab.path)
            && loading.problem.take().is_some()
        {
            let path = path.clone();
            self.read_restored(id, path);
        }
    }

    /// Puts a tab that left the window with the closed ones. Text of a file that is not saved
    /// is given up here, so ask first.
    pub(super) fn keep_closed(&mut self, tab: Tab) {
        let what = if tab.path.is_some() {
            // Its file has the text. It is read again then, because it may change until then.
            let path = tab.path.clone();
            self.closed
                .retain(|c| c.record().path().is_none() || c.record().path() != path);
            What::Record(Record {
                text: None,
                ..tab.record()
            })
        } else {
            What::Tab(Box::new(tab))
        };
        if !matches!(&what, What::Tab(tab) if tab.is_blank()) {
            self.closed.push(Closed { at: now(), what });
        }
    }

    pub fn reopen_tab(&mut self) {
        let Some(closed) = self.closed.pop() else { return };
        let tab = match closed.what {
            What::Tab(tab) => Some(*tab),
            What::Record(record) => {
                if let Some(path) = record.path()
                    && let Some(id) = self.tab_of(&path)
                {
                    return self.activate(id);
                }
                self.restore(record)
            }
        };
        match tab {
            Some(tab) => self.add_tab(tab),
            None => self.tell("Couldn't read the text of the closed note.", true),
        }
    }

    /// True when a note of Notepad++ is here, open or closed, with this text.
    pub(super) fn has_origin(&self, origin: &saved::Origin) -> bool {
        let closed = self.closed.iter().filter_map(|c| match &c.what {
            What::Tab(tab) => tab.origin.as_ref(),
            What::Record(record) => record.origin.as_ref(),
        });
        let open = self.tabs.iter().filter_map(|t| t.origin.as_ref());
        open.chain(closed).any(|o| o == origin)
    }

    /// Writes what changed, a moment after the last change. Call it in every frame: it only
    /// looks at a few numbers of each tab.
    pub(crate) fn keep_session(&mut self, ctx: &egui::Context) {
        if self.session.slot.is_none() {
            return;
        }
        let now = Instant::now();
        if let Some(why) = self.store.take_problem() {
            self.write_again(&why, now);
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

    fn write_again(&mut self, why: &str, now: Instant) {
        for tab in &mut self.tabs {
            if let Some(kept) = &mut tab.kept {
                kept.text = Rope::new();
            }
        }
        for closed in &mut self.closed {
            if let What::Tab(tab) = &mut closed.what
                && let Some(kept) = &mut tab.kept
            {
                kept.text = Rope::new();
            }
        }
        let first = now + TRY_AGAIN;
        self.session.changed = Some((first, first));
        if !std::mem::replace(&mut self.session.told, true) {
            let text = format!("Couldn't keep your notes on this PC. NotepadP2 tries again every few seconds. {why}");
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
            (tab.pinned, tab.kind as u8, tab.loading.is_some(), &tab.path).hash(&mut hash);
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
        let closed = self.closed.iter_mut().filter_map(|c| match &mut c.what {
            What::Tab(tab) => Some(&mut **tab),
            What::Record(_) => None,
        });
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
        };
        slot.save(&self.store, saved);
    }
}

/// Keeps the last changes when the window closes. The store then waits until they are written.
impl Drop for App {
    fn drop(&mut self) {
        // After a crash in the middle of a change, what was kept before it is better.
        if !std::thread::panicking() {
            self.finish_saves();
            self.write_session();
        }
    }
}

impl Closed {
    fn record(&self) -> Record {
        match &self.what {
            What::Tab(tab) => tab.record(),
            What::Record(record) => record.clone(),
        }
    }

    fn saved(&self) -> ClosedRecord {
        ClosedRecord {
            at: self.at,
            tab: self.record(),
        }
    }
}

impl Tab {
    /// True when the tab has text that is in no file of the user.
    fn has_own_text(&self) -> bool {
        self.loading.is_none()
            && if self.path.is_some() {
                self.doc.is_modified()
            } else {
                !self.doc.is_empty()
            }
    }

    fn record(&self) -> Record {
        let (selection, top) = (self.doc.selection(), self.view.anchor());
        let record = Record {
            id: self.id,
            path: self.path.as_deref().map(saved::path_text),
            name: self.name.clone(),
            text: self.kept.as_ref().map(|kept| kept.name.clone()),
            kind: self.kind,
            format: self.format,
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
