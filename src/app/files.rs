//! Opening and saving files. The disk work is done on threads, and their results are taken in
//! at the start of a frame.

use super::App;
use crate::commands::{ALWAYS, CTRL, CTRL_SHIFT, Command, key};
use crate::files::{self, Loaded, Stamp};
use crate::notepad;
use eframe::egui::{self, Key};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// How long the app waits for a save when it closes.
const LONGEST_SAVE: Duration = Duration::from_secs(10);

enum Done {
    Opened(PathBuf, Result<Loaded, String>),
    /// The file of a restored tab.
    Restored(u64, Result<Loaded, String>),
    /// How many tabs Notepad++ has, and what is in them.
    NotepadCounted(usize),
    NotepadRead(Result<Vec<notepad::Tab>, String>),
    /// A save of the tab, of the state its text was in.
    Saved {
        tab: u64,
        state: u64,
        path: PathBuf,
        result: Result<Option<Stamp>, String>,
    },
}

/// The dialogs that ask for files. Tests put their own in place.
pub struct Dialogs {
    pub open: fn() -> Vec<PathBuf>,
    /// Given the name to suggest.
    pub save: fn(&str) -> Option<PathBuf>,
}

pub struct Files {
    pub dialogs: Dialogs,
    done: Sender<Done>,
    results: Receiver<Done>,
    /// How many threads are at work.
    busy: usize,
    /// How many of them save a file.
    saving: usize,
    ctx: egui::Context,
}

impl Files {
    pub fn new(ctx: &egui::Context) -> Self {
        let (done, results) = channel();
        Self {
            dialogs: Dialogs {
                open: || rfd::FileDialog::new().pick_files().unwrap_or_default(),
                save: |name| rfd::FileDialog::new().set_file_name(name).save_file(),
            },
            done,
            results,
            busy: 0,
            saving: 0,
            ctx: ctx.clone(),
        }
    }

    fn start(&mut self, work: impl FnOnce() -> Done + Send + 'static) {
        self.busy += 1;
        let (done, ctx) = (self.done.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = done.send(work());
            ctx.request_repaint();
        });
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

    /// True while a file is being read or written.
    pub fn is_busy(&self) -> bool {
        self.files.busy > 0
    }

    pub fn ask_open(&mut self) {
        let paths = (self.files.dialogs.open)();
        self.open(paths);
    }

    /// Opens files in tabs. A file that is open already comes to the front.
    pub fn open(&mut self, paths: Vec<PathBuf>) {
        for path in paths {
            let path = std::path::absolute(&path).unwrap_or(path);
            if let Some(id) = self.tab_of(&path) {
                self.activate(id);
                self.read_again(id);
                continue;
            }
            self.files.start(move || {
                let result = files::read(&path);
                Done::Opened(path, result)
            });
        }
    }

    /// Saves the tab in view, to a new place when `ask` or when it is a note.
    pub fn save(&mut self, ask: bool) {
        let tab = self.tab();
        if tab.loading.is_some() {
            return;
        }
        let path = match &tab.path {
            Some(path) if !ask => Some(path.clone()),
            path => {
                let title = tab.title();
                let name = if path.is_some() { title } else { file_name(&title) };
                (self.files.dialogs.save)(&name)
            }
        };
        let Some(path) = path else { return };
        let (tab, format) = (self.tab(), self.tab().format);
        let (id, state, text) = (tab.id, tab.doc.state(), tab.doc.text().clone());
        self.files.saving += 1;
        self.files.start(move || Done::Saved {
            result: files::write(&path, &text.to_string(), format),
            tab: id,
            state,
            path,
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
        while self.files.saving > 0
            && let Ok(done) = self.files.results.recv_timeout(LONGEST_SAVE)
        {
            self.finish(done);
        }
    }

    /// Reads the file of a restored tab.
    pub(super) fn read_restored(&mut self, id: u64, path: PathBuf) {
        self.files.start(move || Done::Restored(id, files::read(&path)));
    }

    pub(super) fn count_notepad_tabs(&mut self, folder: PathBuf) {
        self.files.start(move || Done::NotepadCounted(notepad::count(&folder)));
    }

    pub(super) fn read_notepad(&mut self, folder: PathBuf) {
        self.files.start(move || Done::NotepadRead(notepad::read(&folder)));
    }

    fn finish(&mut self, done: Done) {
        self.files.busy -= 1;
        match done {
            Done::Opened(path, Ok(loaded)) => self.opened(path, &loaded),
            Done::Opened(path, Err(why)) => {
                self.tell(format!("Couldn't open {}. {why}", path.display()), true);
            }
            Done::Restored(id, result) => self.restored(id, result),
            Done::NotepadCounted(count) => self.offer_import(count),
            Done::NotepadRead(result) => self.imported(result),
            Done::Saved {
                tab,
                state,
                path,
                result,
            } => {
                self.files.saving -= 1;
                self.saved(tab, state, path, result);
            }
        }
    }

    fn saved(&mut self, id: u64, state: u64, path: PathBuf, result: Result<Option<Stamp>, String>) {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        let close = std::mem::take(&mut tab.close_when_saved);
        match result {
            Ok(stamp) => {
                tab.doc.mark_saved(state);
                tab.set_path(path);
                tab.disk = stamp;
                if close && !tab.doc.is_modified() {
                    self.close_now(id);
                }
            }
            Err(why) => self.tell(format!("Couldn't save {}. {why}", path.display()), true),
        }
    }

    fn opened(&mut self, path: PathBuf, loaded: &Loaded) {
        let mut tab = self.make_tab(&loaded.text);
        tab.set_path(path);
        tab.format = loaded.format;
        tab.disk = loaded.stamp;
        // The empty note the app starts with makes room for the first file.
        if self.tabs.len() == 1 && self.tab().is_blank() {
            self.tabs.clear();
        }
        self.add_tab(tab);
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
