//! Opening and saving files. The disk work is done on threads, and their results are taken in
//! at the start of a frame.

use super::App;
use crate::commands::{ALWAYS, BASE, CTRL, CTRL_SHIFT, Command, key};
use crate::files::{self, Loaded};
use crate::fsutil::same_path;
use crate::present::Kind;
use eframe::egui::{self, Key};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

enum Done {
    Opened(PathBuf, Result<Loaded, String>),
    /// A save of the tab, of the state its text was in.
    Saved {
        tab: u64,
        state: u64,
        path: PathBuf,
        result: Result<(), String>,
    },
    /// The file of a link, to open here, or why it does not open.
    Found(Result<Option<PathBuf>, String>),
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
            ctx: ctx.clone(),
        }
    }

    /// Looks for the file of a link on a thread. When `find` returns one, it opens here.
    pub(super) fn look_up(&mut self, find: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static) {
        self.start(move || Done::Found(find()));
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
        ..BASE
    },
    Command {
        name: "Save",
        keys: &[key(CTRL, Key::S)],
        when: ALWAYS,
        run: |app, _| app.save(false),
        ..BASE
    },
    Command {
        name: "Save as…",
        keys: &[key(CTRL_SHIFT, Key::S)],
        when: ALWAYS,
        run: |app, _| app.save(true),
        ..BASE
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
            let open = |t: &&super::Tab| t.path.as_deref().is_some_and(|p| same_path(p, &path));
            if let Some(id) = self.tabs.iter().find(open).map(|t| t.id) {
                self.activate(id);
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
        let path = match &tab.path {
            Some(path) if !ask => Some(path.clone()),
            path => {
                let title = tab.title();
                let extension = if tab.kind == Kind::Markdown { "md" } else { "txt" };
                let name = if path.is_some() {
                    title
                } else {
                    file_name(&title, extension)
                };
                (self.files.dialogs.save)(&name)
            }
        };
        let Some(path) = path else { return };
        let (tab, format) = (self.tab(), self.tab().format);
        let (id, state, text) = (tab.id, tab.doc.state(), tab.doc.text().clone());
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
            self.files.busy -= 1;
            match done {
                Done::Opened(path, Ok(loaded)) => self.opened(path, &loaded),
                Done::Opened(path, Err(why)) => {
                    self.tell(format!("Couldn't open {}. {why}", path.display()), true);
                }
                Done::Saved {
                    tab,
                    state,
                    path,
                    result: Ok(()),
                } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab) {
                        tab.doc.mark_saved(state);
                        tab.set_path(path);
                    }
                }
                Done::Found(Ok(path)) => self.open(path.into_iter().collect()),
                Done::Found(Err(why)) => self.tell(why, true),
                Done::Saved {
                    path, result: Err(why), ..
                } => self.tell(format!("Couldn't save {}. {why}", path.display()), true),
            }
        }
    }

    fn opened(&mut self, path: PathBuf, loaded: &Loaded) {
        let mut tab = self.make_tab(&loaded.text);
        tab.set_path(path);
        tab.format = loaded.format;
        tab.checked.is_new = true;
        // The empty note the app starts with makes room for the first file.
        if self.tabs.len() == 1 && self.tab().is_blank() {
            self.tabs.clear();
        }
        self.add_tab(tab);
    }
}

/// A file name for a note with this title.
fn file_name(title: &str, extension: &str) -> String {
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
    format!("{}.{extension}", name.trim().trim_end_matches('.'))
}
