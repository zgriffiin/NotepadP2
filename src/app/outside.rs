//! What other programs do to the files in the tabs. A thread looks at the time and size of the
//! file in view every second, and at all files when the window gets the focus. When one differs,
//! another thread reads the file. A log that grows is read only from where it ended.

use super::files::{Done, Reply};
use super::{App, Tab};
use crate::commands::{BASE, Command};
use crate::doc::Edit;
use crate::files::{self, Base, Loaded, News, Stamp};
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(1);

/// What a tab knows about its file on disk.
#[derive(Default)]
pub struct Outside {
    /// What the file held when it was last read or saved. A tab without unsaved changes has
    /// the same text.
    pub base: Option<Base>,
    pub news: Option<Differs>,
    /// The number of the look at the file that is under way. Its news no longer counts once the
    /// tab knows another version.
    looking: Option<u64>,
}

impl Outside {
    pub(super) fn is_gone(&self) -> bool {
        matches!(self.news, Some(Differs::Gone { .. }))
    }
}

/// How the file differs from what the tab knows, until the user decides.
pub enum Differs {
    /// The file has another text, and the tab has unsaved changes.
    Changed(Box<Loaded>),
    /// The file is no longer there. `saved` is the state of the text that it held.
    Gone { saved: Option<u64> },
}

pub const COMMANDS: &[Command] = &[
    Command {
        name: "Load the new version",
        when: |app| matches!(&app.tab().outside.news, Some(Differs::Changed(new)) if new.base.problem.is_none()),
        run: |app, _| app.load_new_version(app.tab().id),
        ..BASE
    },
    Command {
        name: "Keep my version",
        when: |app| matches!(app.tab().outside.news, Some(Differs::Changed(_))),
        run: |app, _| app.keep_my_version(),
        ..BASE
    },
];

impl Tab {
    /// Takes what the file holds now as what the tab knows about it.
    pub(super) fn adopt(&mut self, loaded: Loaded) {
        self.disk = Some(loaded.stamp);
        self.doc.format = loaded.base.format;
        self.doc.read_only = loaded.base.problem.is_some();
        self.outside.base = Some(loaded.base);
        self.outside.news = None;
        self.outside.looking = None;
    }

    /// Puts another version of the file in the tab.
    fn follow(&mut self, edits: Vec<Edit>, loaded: Loaded) {
        self.doc.follow_file(edits, loaded.base.format);
        // The view can follow one change at a time cheaply, also while it is not drawn.
        self.view.follow(&self.doc);
        self.adopt(loaded);
    }

    /// The version of the file that was looked at last.
    fn seen(&self) -> Option<Stamp> {
        match &self.outside.news {
            Some(Differs::Changed(loaded)) => Some(loaded.stamp),
            _ => self.disk,
        }
    }
}

impl App {
    /// Tells the thread what to look at. Costs nothing while that stays the same.
    pub(crate) fn watch_files(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.focused);
        if std::mem::replace(&mut self.watcher.focused, focused) != focused && focused {
            let all = self.tabs.iter().filter_map(Watched::of).collect();
            let _ = self.watcher.orders.send(Order::LookNow(all));
        }
        let tab = &self.tabs[self.active];
        let same = match &self.watcher.in_view {
            Some(w) => (Some(&w.path), w.tab, w.seen) == (tab.path.as_ref(), tab.id, tab.seen()),
            None => tab.path.is_none() || tab.loading.is_some(),
        };
        if !same {
            self.watcher.in_view = Watched::of(tab);
            let _ = self.watcher.orders.send(Order::InView(self.watcher.in_view.clone()));
        }
    }

    /// Reads the file of a tab on a thread, to see what changed.
    pub(super) fn look_at(&mut self, id: u64) {
        if self.files.is_saving(id) {
            return;
        }
        let is_free = |t: &Tab| t.outside.looking.is_none() && t.loading.is_none();
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id && is_free(t)) else {
            return;
        };
        let Some(path) = tab.path.clone() else { return };
        self.files.looks += 1;
        let look = self.files.looks;
        tab.outside.looking = Some(look);
        let state = tab.doc.state();
        let (disk, base, text) = (tab.disk, tab.outside.base.clone(), tab.doc.text().clone());
        self.files.start(move |reply| {
            let news = files::look(&path, disk, base.as_ref(), &text);
            reply.send(Done::News {
                tab: id,
                look,
                state,
                news,
            });
        });
    }

    pub(super) fn take_news(&mut self, id: u64, look: u64, state: u64, news: News) {
        let saving = self.files.is_saving(id);
        let tab = self.tabs.iter_mut().find(|t| t.id == id);
        // After a save in between, this is about an older version.
        let Some(tab) = tab.filter(|t| t.outside.looking == Some(look)) else {
            return;
        };
        tab.outside.looking = None;
        if saving || matches!(news, News::Unknown) {
            return;
        }
        if matches!(news, News::Gone) {
            return tab.file_is_gone();
        }
        if let Some(Differs::Gone { saved: Some(saved) }) = tab.outside.news {
            // It is back, so the text it held counts as saved again.
            tab.doc.mark_saved(saved);
        }
        match news {
            News::Same(stamp) => {
                tab.disk = Some(stamp);
                tab.outside.news = None;
            }
            News::Changed {
                loaded, edits, in_tab, ..
            } => {
                if !tab.doc.is_modified() {
                    tab.follow(edits, *loaded);
                } else if in_tab && tab.doc.state() == state {
                    tab.doc.mark_saved(state);
                    tab.adopt(*loaded);
                } else if tab.doc.state() != state && tab.doc.text().len_bytes() == loaded.base.text.len_bytes() {
                    // It may be what was typed since the look began.
                    self.look_at(id);
                } else {
                    tab.outside.news = Some(Differs::Changed(loaded));
                }
            }
            News::Gone | News::Unknown => {}
        }
    }

    fn load_new_version(&self, id: u64) {
        if let Some(tab) = self.tabs.iter().find(|t| t.id == id)
            && let Some(Differs::Changed(new)) = &tab.outside.news
            && new.base.problem.is_none()
        {
            self.find_replacement(tab, Loaded::clone(new));
        }
    }

    /// Puts the version on disk in the tab. Undo brings back what was there.
    pub(super) fn replace_version(&mut self, id: u64, state: u64, loaded: Loaded, edits: Vec<Edit>) {
        // After typing in the meantime the edits do not fit, and the question is still there.
        let tab = self.tabs.iter_mut().find(|t| t.id == id && t.doc.state() == state);
        if let Some(tab) = tab.filter(|t| matches!(t.outside.news, Some(Differs::Changed(_)))) {
            // When an even newer version came meanwhile, the next look brings the tab from this
            // one to that.
            tab.follow(edits, loaded);
        }
    }

    fn keep_my_version(&mut self) {
        let tab = self.tab_mut();
        if let Some(Differs::Changed(loaded)) = tab.outside.news.take() {
            // From now on a save replaces the version that the user has decided against.
            tab.disk = Some(loaded.stamp);
            tab.outside.base = Some(loaded.base);
            tab.outside.looking = None;
            tab.doc.mark_modified();
        }
    }
}

impl Tab {
    /// The text is now only here, so it counts as not saved.
    fn file_is_gone(&mut self) {
        self.disk = None;
        if matches!(self.outside.news, Some(Differs::Gone { .. })) {
            return;
        }
        let saved = (!self.doc.is_modified()).then(|| self.doc.state());
        self.outside.news = Some(Differs::Gone { saved });
        if !self.doc.read_only {
            self.doc.mark_modified();
        }
    }
}

/// A file to look at, and the version the tab knows.
#[derive(Clone)]
struct Watched {
    tab: u64,
    path: PathBuf,
    seen: Option<Stamp>,
}

impl Watched {
    fn of(tab: &Tab) -> Option<Self> {
        if tab.loading.is_some() {
            return None;
        }
        Some(Self {
            tab: tab.id,
            path: tab.path.clone()?,
            seen: tab.seen(),
        })
    }
}

enum Order {
    /// The tab in view, to look at every second; `None` for a note.
    InView(Option<Watched>),
    LookNow(Vec<Watched>),
}

/// The thread that looks at the files. It ends when this is dropped.
pub struct Watcher {
    orders: Sender<Order>,
    in_view: Option<Watched>,
    focused: bool,
}

impl Watcher {
    pub(super) fn new(reply: Reply) -> Self {
        let (orders, queue) = channel();
        std::thread::spawn(move || watch(&queue, &reply));
        Self {
            orders,
            in_view: None,
            focused: false,
        }
    }
}

fn watch(orders: &Receiver<Order>, reply: &Reply) {
    let mut in_view: Option<Watched> = None;
    let mut next = Instant::now();
    loop {
        // With a note in view there is nothing to wake up for.
        let order = match in_view {
            Some(_) => orders.recv_timeout(next.saturating_duration_since(Instant::now())),
            None => orders.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match order {
            Ok(Order::InView(watched)) => {
                let tab = |w: &Option<Watched>| w.as_ref().map(|w| w.tab);
                if tab(&watched) != tab(&in_view) {
                    next = Instant::now();
                }
                in_view = watched;
            }
            Ok(Order::LookNow(all)) => {
                // A network that does not answer holds up only this look.
                let reply = reply.clone();
                std::thread::spawn(move || all.iter().for_each(|w| report(w, &reply)));
            }
            Err(RecvTimeoutError::Timeout) => {
                next = Instant::now() + EVERY;
                in_view.iter().for_each(|w| report(w, reply));
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn report(watched: &Watched, reply: &Reply) {
    if is_other(&watched.path, watched.seen) {
        reply.send(Done::Moved(watched.tab));
    }
}

/// True when the file is not the version `seen`. A file that cannot be read now, as on a
/// network that is away, counts as the same.
fn is_other(path: &Path, seen: Option<Stamp>) -> bool {
    Stamp::read(path).is_ok_and(|now| now != seen)
}
