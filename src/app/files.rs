//! Opening and saving files. The disk work is done on threads, and their results are taken in
//! at the start of a frame.

use super::{App, Tab};
use crate::commands::{BASE, CTRL, CTRL_SHIFT, Command, key};
use crate::diff;
use crate::doc::{Document, Edit};
use crate::encoding::{Encoding, Format};
use crate::files::{self, Expect, Loaded, News, NotSaved, Opened, Stamp};
use crate::fsutil::{self, same_path};
use crate::notepad;
use crate::present::Kind;
use crate::ui_ask::{Choice, Question};
use crate::view::View;
use eframe::egui::{self, Key};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// How long the app waits for a save when it closes.
const LONGEST_SAVE: Duration = Duration::from_secs(10);

/// What a thread found out or finished.
pub(super) enum Done {
    Opened(PathBuf, Result<Box<Opened>, NotOpened>),
    /// The file of a restored tab.
    Restored(u64, Result<Box<Opened>, String>),
    /// The kept text of a tab that is opened again.
    TextRead(u64, io::Result<String>),
    /// How many tabs Notepad++ has, and what is in them.
    NotepadCounted(usize),
    NotepadRead(Result<Vec<notepad::Tab>, String>),
    Saved(Saved),
    /// The file of the tab is not as the tab last saw it.
    Moved(u64),
    /// The look with this number at the file of the tab, whose text had this state.
    News {
        tab: u64,
        look: u64,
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
    /// A print job, by the name of its text, and how many pages it has.
    Printed(String, Result<usize, String>),
    /// The file of a link, to open here, or why it does not open.
    Found(Result<Option<PathBuf>, String>),
}

/// Why a file did not open, and whether it is no longer there.
pub(super) struct NotOpened {
    why: String,
    gone: bool,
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

/// What to do after a save of a tab, asked for while it runs.
pub(super) enum Next {
    Nothing,
    /// Save once more, to the same file.
    Again,
    /// Save to a place that the user chose.
    To(PathBuf),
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
    /// The tabs that are being saved, one save at a time, so the last one is what the file holds.
    pub(super) saving: HashMap<u64, Next>,
    /// How many links are being followed.
    pub(super) links: usize,
    /// How many looks at files were started.
    pub(super) looks: u64,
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
            links: 0,
            looks: 0,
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
        run: |app, _| app.ask_open(),
        ..BASE
    },
    Command {
        name: "Save",
        keys: &[key(CTRL, Key::S)],
        run: |app, _| app.save(false),
        ..BASE
    },
    Command {
        name: "Save as…",
        keys: &[key(CTRL_SHIFT, Key::S)],
        run: |app, _| app.save(true),
        ..BASE
    },
];

impl App {
    /// Puts `dialogs` in place of the Windows dialogs, for tests.
    pub fn set_dialogs(&mut self, dialogs: Dialogs) {
        self.files.dialogs = dialogs;
    }

    /// True while a file is being opened or saved, or a link is followed.
    pub fn is_busy(&self) -> bool {
        let files = &self.files;
        !files.opening.is_empty() || files.reading > 0 || !files.saving.is_empty() || files.links > 0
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
                    let result = files::open(&path).map(Box::new).map_err(|why| NotOpened {
                        why,
                        // Without its folder, the drive may only be away.
                        gone: matches!(Stamp::read(&path), Ok(None)) && path.parent().is_some_and(Path::exists),
                    });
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
            return self.save_tab(id, path, false);
        }
        let title = tab.title();
        let extension = if tab.kind == Kind::Markdown { "md" } else { "txt" };
        let name = if tab.path.is_some() {
            title
        } else {
            fsutil::file_name(&title, extension)
        };
        if let Some(path) = (self.files.dialogs.save)(&name) {
            self.save_tab(id, path, true);
        }
    }

    /// Saves a tab to `path`. Unless the user chose the place just now, a file there that
    /// another program changed is not replaced.
    fn save_tab(&mut self, id: u64, path: PathBuf, chosen: bool) {
        let Some(tab) = self.tabs.iter().find(|t| t.id == id) else {
            return;
        };
        if let Some(next) = self.files.saving.get_mut(&id) {
            if chosen {
                *next = Next::To(path);
            } else if matches!(next, Next::Nothing) {
                *next = Next::Again;
            }
            return;
        }
        let (state, text, format) = (tab.doc.state(), tab.doc.text().clone(), tab.doc.format);
        let expect = if chosen {
            Expect::Anything
        } else {
            Expect::This(tab.disk, tab.outside.base.clone())
        };
        self.files.saving.insert(id, Next::Nothing);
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

    /// Waits for the saves that still run when the app closes. Returns the names of what is not
    /// saved, because the save failed or takes too long.
    pub(super) fn finish_saves(&mut self) -> Vec<String> {
        let end = Instant::now() + LONGEST_SAVE;
        let mut failed = Vec::new();
        while !self.files.saving.is_empty()
            && let Ok(done) = self
                .files
                .results
                .recv_timeout(end.saturating_duration_since(Instant::now()))
        {
            if let Done::Saved(saved) = &done {
                failed.retain(|id| *id != saved.tab);
                failed.extend(saved.result.is_err().then_some(saved.tab));
            }
            self.finish(done);
        }
        let has_changes = |t: &Tab| t.path.is_none() || t.doc.is_modified();
        let is_lost = |t: &&Tab| has_changes(t) && (failed.contains(&t.id) || self.files.is_saving(t.id));
        let name = |t: &Tab| {
            t.path
                .as_ref()
                .map_or_else(|| t.title(), |path| path.display().to_string())
        };
        self.tabs.iter().filter(is_lost).map(name).collect()
    }

    fn finish(&mut self, done: Done) {
        match done {
            Done::Opened(path, result) => self.opened(path, result),
            Done::Restored(id, result) => {
                self.files.reading -= 1;
                self.restored(id, result);
            }
            Done::TextRead(id, result) => {
                self.files.reading -= 1;
                self.text_read(id, result);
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
            Done::News { tab, look, state, news } => self.take_news(tab, look, state, news),
            Done::Replacement {
                tab,
                state,
                loaded,
                edits,
            } => self.replace_version(tab, state, *loaded, edits),
            Done::Printed(name, result) => self.printed(&name, result),
            Done::Found(found) => self.link_found(found),
        }
    }

    /// Reads something for the tabs on a thread, while the app counts as busy.
    pub(super) fn read(&mut self, work: impl FnOnce() -> Done + Send + 'static) {
        self.files.reading += 1;
        self.files.start(move |reply| reply.send(work()));
    }

    fn opened(&mut self, path: PathBuf, result: Result<Box<Opened>, NotOpened>) {
        self.files.opening.retain(|p| *p != path);
        let opened = match result {
            Ok(opened) => *opened,
            Err(NotOpened { why, gone }) => {
                if gone {
                    self.forget_recent(&path);
                }
                return self.tell(format!("Couldn't open {}. {why}", path.display()), true);
            }
        };
        let mut tab = self.make_tab("");
        tab.doc = Document::from_rope(opened.loaded.base.text.clone());
        tab.view = View::with(opened.prepared, &tab.doc, tab.kind.presenter());
        tab.set_path(path.clone());
        tab.adopt(opened.loaded);
        tab.checked.is_new = true;
        // The empty note the app starts with makes room for the first file.
        if self.tabs.len() == 1 && self.tab().is_blank() {
            self.tabs.clear();
        }
        self.find.moved_to(tab.id);
        self.add_tab(tab);
        self.remember_recent(path);
    }

    fn saved(&mut self, saved: Saved) {
        let Saved { tab: id, path, .. } = saved;
        let next = self.files.saving.remove(&id).unwrap_or(Next::Nothing);
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return match (next, saved.result) {
                (Next::Nothing, Ok(_)) => {}
                (Next::To(path), _) => self.closed_before_save(&path),
                _ => self.closed_before_save(&path),
            };
        };
        match saved.result {
            Ok(loaded) => {
                tab.doc.mark_saved(saved.state);
                tab.set_path(path.clone());
                // Undo during the save may have changed how the text is stored.
                let format = tab.doc.format;
                tab.adopt(loaded);
                tab.doc.format = format;
                self.remember_recent(path.clone());
                match next {
                    Next::Nothing => self.close_saved(id),
                    Next::Again => self.save_tab(id, path, false),
                    Next::To(path) => self.save_tab(id, path, true),
                }
            }
            Err(why) => {
                if let Next::To(path) = next {
                    if let NotSaved::Failed(why) = why {
                        self.tell(format!("Couldn't save {}. {why}", path.display()), true);
                    }
                    return self.save_tab(id, path, true);
                }
                self.not_saved(id, path, saved.chosen, why);
            }
        }
    }

    /// Closes a tab that was waiting for its save, unless its text changed meanwhile.
    fn close_saved(&mut self, id: u64) {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        if std::mem::take(&mut tab.close_when_saved) && !tab.doc.is_modified() {
            self.close_now(id);
        }
    }

    fn not_saved(&mut self, id: u64, path: PathBuf, chosen: bool, why: NotSaved) {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        if let NotSaved::NoSuchCharacter(char) = why {
            // After the answer, the tab still closes.
            return self.ask_for_utf8(id, path, chosen, char);
        }
        tab.close_when_saved = false;
        if let NotSaved::Failed(why) = why {
            return self.tell(format!("Couldn't save {}. {why}", path.display()), true);
        }
        if let Some(tab) = self.tabs.iter().find(|t| t.id == id && t.doc.is_modified()) {
            let text = format!("{} isn't saved yet: choose which version to keep.", tab.title());
            self.tell(text, false);
        }
        self.look_at(id);
    }

    /// The tab was closed while its save ran, and not all of it was saved.
    fn closed_before_save(&mut self, path: &Path) {
        let text = format!(
            "{} wasn't saved, and its tab was closed. Use “Reopen closed tab” (Ctrl+Shift+T), then save it again.",
            path.display()
        );
        self.tell(text, true);
    }

    /// The text has a character that the encoding of the file does not have.
    fn ask_for_utf8(&mut self, id: u64, path: PathBuf, chosen: bool, char: char) {
        // A character that does not show is named by its number.
        let char = if char.is_control()
            || char.is_whitespace()
            || matches!(char, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
        {
            format!("U+{:04X}", u32::from(char))
        } else {
            format!("“{char}”")
        };
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
        self.ask(Question {
            title: format!("Save {name} as UTF-8?"),
            text: format!(
                "The file isn't saved yet. Its encoding, Windows-1252, doesn't support the character {char}. \
                 UTF-8 supports all Unicode characters, but a program that expects Windows-1252 may display accented \
                 characters incorrectly."
            ),
            choices: vec![
                Choice::new("Save as UTF-8", move |app, _| {
                    if let Some(tab) = app.tabs.iter_mut().find(|t| t.id == id) {
                        tab.doc.format = Format {
                            encoding: Encoding::Utf8,
                            bom: false,
                            ..tab.doc.format
                        };
                    }
                    app.save_tab(id, path, chosen);
                }),
                Choice::new("Cancel", move |app, _| {
                    if let Some(tab) = app.tabs.iter_mut().find(|t| t.id == id) {
                        tab.close_when_saved = false;
                    }
                }),
            ],
            closes: None,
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
