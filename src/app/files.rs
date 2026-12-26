//! Opening and saving files. The disk work is done on threads, and their results are taken in
//! at the start of a frame.

use super::{App, Tab};
use crate::commands::{ALWAYS, CTRL, CTRL_SHIFT, Command, key};
use crate::diff;
use crate::doc::{Document, Edit};
use crate::encoding::{Encoding, Format};
use crate::files::{self, Expect, Loaded, News, NotSaved, Opened, Stamp};
use crate::fsutil::same_path;
use crate::notepad;
use crate::ui_ask::{Choice, Question};
use crate::view::View;
use eframe::egui::{self, Key};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// How long the app waits for a save when it closes.
const LONGEST_SAVE: Duration = Duration::from_secs(10);

/// What a thread found out or finished.
pub(super) enum Done {
    Opened(PathBuf, Result<Box<Opened>, String>),
    /// The file of a restored tab.
    Restored(u64, Result<Box<Opened>, String>),
    /// How many tabs Notepad++ has, and what is in them.
    NotepadCounted(usize),
    NotepadRead(Result<Vec<notepad::Tab>, String>),
    Saved(Saved),
    /// The file of the tab is not as the tab last saw it.
    Moved(u64),
    /// A look at the file of the tab, which had this stamp and this state of the text.
    News {
        tab: u64,
        seen: Option<Stamp>,
        state: u64,
        news: News,
    },
    /// The edits that turn this state of the text into the version on disk.
    Replacement {
        tab: u64,
        state: u64,
        loaded: Box<Loaded>,
        edits: Vec<Edit>,
    },
}

/// A save of the tab, of the state its text was in.
pub(super) struct Saved {
    tab: u64,
    state: u64,
    path: PathBuf,
    /// The user chose the place in a dialog.
    chosen: bool,
    result: Result<Loaded, NotSaved>,
}

/// The dialogs that ask for files. Tests put their own in place.
pub struct Dialogs {
    pub open: fn() -> Vec<PathBuf>,
    /// Given the name to suggest.
    pub save: fn(&str) -> Option<PathBuf>,
}

/// Brings results of threads to the window.
#[derive(Clone)]
pub(super) struct Reply {
    done: Sender<Done>,
    ctx: egui::Context,
}

impl Reply {
    pub fn send(&self, done: Done) {
        let _ = self.done.send(done);
        self.ctx.request_repaint();
    }
}

pub struct Files {
    pub dialogs: Dialogs,
    pub(super) reply: Reply,
    results: Receiver<Done>,
    /// The files that are being read.
    opening: Vec<PathBuf>,
    /// How many other reads are at work: of restored tabs, and of Notepad++.
    reading: usize,
    /// The tabs that are being saved, and whether to save them once more after that.
    saving: HashMap<u64, bool>,
}

impl Files {
    pub fn new(ctx: &egui::Context) -> Self {
        let (done, results) = channel();
        Self {
            dialogs: Dialogs {
                open: || rfd::FileDialog::new().pick_files().unwrap_or_default(),
                save: |name| rfd::FileDialog::new().set_file_name(name).save_file(),
            },
            reply: Reply { done, ctx: ctx.clone() },
            results,
            opening: Vec::new(),
            reading: 0,
            saving: HashMap::new(),
        }
    }

    pub(super) fn is_saving(&self, tab: u64) -> bool {
        self.saving.contains_key(&tab)
    }

    pub(super) fn start(&self, work: impl FnOnce(&Reply) + Send + 'static) {
        let reply = self.reply.clone();
        std::thread::spawn(move || work(&reply));
    }
}

pub const COMMANDS: &[Command] = &[
    Command {
        name: "Open file…",
        keys: &[key(CTRL, Key::O)],
        when: ALWAYS,
        run: |app, _| app.ask_open(),
    },
    Command {
        name: "Save",
        keys: &[key(CTRL, Key::S)],
        when: ALWAYS,
        run: |app, _| app.save(false),
    },
    Command {
        name: "Save as…",
        keys: &[key(CTRL_SHIFT, Key::S)],
        when: ALWAYS,
        run: |app, _| app.save(true),
    },
];

impl App {
    /// Puts `dialogs` in place of the Windows dialogs, for tests.
    pub fn set_dialogs(&mut self, dialogs: Dialogs) {
        self.files.dialogs = dialogs;
    }

    /// True while a file is being opened or saved.
    pub fn is_busy(&self) -> bool {
        !self.files.opening.is_empty() || self.files.reading > 0 || !self.files.saving.is_empty()
    }

    pub fn ask_open(&mut self) {
        let paths = (self.files.dialogs.open)();
        self.open(paths);
    }

    /// Opens files in tabs, in this order. A file that is open already comes to the front.
    pub fn open(&mut self, paths: Vec<PathBuf>) {
        let mut new = Vec::new();
        for path in paths {
            let path = std::path::absolute(&path).unwrap_or(path);
            if let Some(id) = self.tab_of(&path) {
                self.activate(id);
                self.read_again(id);
            } else if !self.files.opening.iter().any(|p| same_path(p, &path)) {
                self.files.opening.push(path.clone());
                new.push(path);
            }
        }
        if !new.is_empty() {
            self.files.start(move |reply| {
                for path in new {
                    let result = files::open(&path).map(Box::new);
                    reply.send(Done::Opened(path, result));
                }
            });
        }
    }

    /// Saves the tab in view, to a new place when `ask` or when it is a note.
    pub fn save(&mut self, ask: bool) {
        let tab = self.tab();
        let id = tab.id;
        if tab.loading.is_some() {
            return;
        }
        if tab.doc.read_only {
            let text = format!("{} is read-only, so there is nothing to save.", tab.title());
            return self.tell(text, false);
        }
        if let Some(path) = tab.path.clone().filter(|_| !ask) {
            return self.save_tab(id, path, false, tab.format);
        }
        let title = tab.title();
        let name = if tab.path.is_some() { title } else { file_name(&title) };
        if let Some(path) = (self.files.dialogs.save)(&name) {
            self.save_tab(id, path, true, self.tab().format);
        }
    }

    /// Saves a tab to `path`. Unless the user chose the place just now, a file there that
    /// another program changed is not replaced.
    fn save_tab(&mut self, id: u64, path: PathBuf, chosen: bool, format: Format) {
        let Some(tab) = self.tabs.iter().find(|t| t.id == id) else {
            return;
        };
        // One save at a time, so the last one is what the file holds.
        if let Some(again) = self.files.saving.get_mut(&id) {
            *again = true;
            return;
        }
        let (state, text) = (tab.doc.state(), tab.doc.text().clone());
        let expect = if chosen {
            Expect::Anything
        } else {
            Expect::This(tab.disk, tab.outside.base.clone())
        };
        self.files.saving.insert(id, false);
        self.files.start(move |reply| {
            let result = files::save(&path, &text, format, &expect);
            reply.send(Done::Saved(Saved {
                tab: id,
                state,
                path,
                chosen,
                result,
            }));
        });
    }

    /// Takes in what the threads finished.
    pub(crate) fn finish_file_work(&mut self) {
        while let Ok(done) = self.files.results.try_recv() {
            self.finish(done);
        }
    }

    /// Waits for the saves that still run when the app closes.
    pub(super) fn finish_saves(&mut self) {
        while !self.files.saving.is_empty()
            && let Ok(done) = self.files.results.recv_timeout(LONGEST_SAVE)
        {
            self.finish(done);
        }
    }

    fn finish(&mut self, done: Done) {
        match done {
            Done::Opened(path, result) => self.opened(path, result),
            Done::Restored(id, result) => {
                self.files.reading -= 1;
                self.restored(id, result);
            }
            Done::NotepadCounted(count) => {
                self.files.reading -= 1;
                self.offer_import(count);
            }
            Done::NotepadRead(result) => {
                self.files.reading -= 1;
                self.imported(result);
            }
            Done::Saved(saved) => self.saved(saved),
            Done::Moved(tab) => self.look_at(tab),
            Done::News { tab, seen, state, news } => self.take_news(tab, seen, state, news),
            Done::Replacement {
                tab,
                state,
                loaded,
                edits,
            } => self.replace_version(tab, state, *loaded, edits),
        }
    }

    /// Reads something for the tabs on a thread, while the app counts as busy.
    pub(super) fn read(&mut self, work: impl FnOnce() -> Done + Send + 'static) {
        self.files.reading += 1;
        self.files.start(move |reply| reply.send(work()));
    }

    fn opened(&mut self, path: PathBuf, result: Result<Box<Opened>, String>) {
        self.files.opening.retain(|p| *p != path);
        let opened = match result {
            Ok(opened) => *opened,
            Err(why) => {
                self.forget_recent(&path);
                return self.tell(format!("Couldn't open {}. {why}", path.display()), true);
            }
        };
        let mut tab = self.make_tab("");
        tab.doc = Document::from_rope(opened.loaded.base.text.clone());
        tab.view = View::with(opened.prepared, &tab.doc, tab.kind.presenter());
        tab.set_path(path.clone());
        tab.adopt(opened.loaded);
        // The empty note the app starts with makes room for the first file.
        if self.tabs.len() == 1 && self.tab().is_blank() {
            self.tabs.clear();
        }
        self.add_tab(tab);
        self.remember_recent(path);
    }

    fn saved(&mut self, saved: Saved) {
        let Saved { tab: id, path, .. } = saved;
        let again = self.files.saving.remove(&id).unwrap_or_default();
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        let close = tab.close_when_saved;
        tab.close_when_saved = close && again;
        match saved.result {
            Ok(loaded) => {
                tab.doc.mark_saved(saved.state);
                tab.set_path(path.clone());
                tab.adopt(loaded);
                let format = tab.format;
                self.remember_recent(path.clone());
                if again {
                    self.save_tab(id, path, false, format);
                } else if close && !self.tabs.iter().any(|t| t.id == id && t.doc.is_modified()) {
                    self.close_now(id);
                }
            }
            Err(NotSaved::Changed) => {
                if tab.doc.is_modified() {
                    let text = format!("{} isn't saved yet: choose which version to keep.", tab.title());
                    self.tell(text, false);
                }
                self.look_at(id);
            }
            Err(NotSaved::NoSuchCharacter(char)) => self.ask_for_utf8(id, path, saved.chosen, char),
            Err(NotSaved::Failed(why)) => self.tell(format!("Couldn't save {}. {why}", path.display()), true),
        }
    }

    /// The text has a character that the encoding of the file does not have.
    fn ask_for_utf8(&mut self, id: u64, path: PathBuf, chosen: bool, char: char) {
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
        self.ask(Question {
            title: format!("Save {name} as UTF-8?"),
            text: format!(
                "The file isn't saved yet. Its encoding, Windows-1252, doesn't support the character “{char}”. \
                 UTF-8 supports all Unicode characters, but a program that expects Windows-1252 may display accented \
                 characters incorrectly."
            ),
            choices: vec![
                Choice::new("Save as UTF-8", move |app, _| {
                    let ends = app.tabs.iter().find(|t| t.id == id).map(|t| t.format.ends);
                    let format = Format {
                        encoding: Encoding::Utf8,
                        bom: false,
                        ends: ends.unwrap_or_default(),
                    };
                    app.save_tab(id, path, chosen, format);
                }),
                Choice::new("Cancel", |_, _| {}),
            ],
        });
    }

    /// Finds the edits that lead to the version on disk, for `replace_version`.
    pub(super) fn find_replacement(&self, tab: &Tab, loaded: Loaded) {
        let (id, state, text) = (tab.id, tab.doc.state(), tab.doc.text().clone());
        self.files.start(move |reply| {
            reply.send(Done::Replacement {
                tab: id,
                state,
                edits: diff::edits(&text, &loaded.base.text),
                loaded: Box::new(loaded),
            });
        });
    }
}

/// A file name for a note with this title.
fn file_name(title: &str) -> String {
    let name: String = title
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                ' '
            } else {
                c
            }
        })
        .take(60)
        .collect();
    format!("{}.txt", name.trim().trim_end_matches('.'))
}
