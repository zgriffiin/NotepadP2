//! The session on disk. Each window of the app has a folder of its own (`session`, and
//! `session-2` and so on while more windows are open), with:
//! - `session.json`: the tabs and the closed tabs, without their text;
//! - `session.bak`: the same as it was when the app last started, for when that one is damaged;
//! - `<tab>-<number>.txt`: the text of a tab that is not in a file of the user. A name is never
//!   used again, so a text that `session.json` does not know is always one that was written
//!   after it, and belongs to that tab.

use crate::encoding::Format;
use crate::files::Stamp;
use crate::fsutil::TEMP;
use crate::present::Kind;
use crate::store::{Store, retry};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::fs::{File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

const FILE: &str = "session.json";
const BACKUP: &str = "session.bak";
/// How many deleted texts the session remembers, in case the app ends before they are gone.
const GONE_KEPT: usize = 200;
/// A window that is closing still writes for a moment.
const WAIT: Duration = Duration::from_millis(1000);

/// A tab, without its text.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub id: u64,
    pub path: Option<String>,
    /// The name of a note that is not named by its first line.
    pub name: Option<String>,
    /// The file with its text; `None` when the text is in `path`, or when there is none.
    pub text: Option<String>,
    pub kind: Kind,
    /// Markdown shows with its signs.
    pub shows_source: bool,
    pub format: Format,
    pub pinned: bool,
    /// Where the selection starts, and the caret.
    pub anchor: usize,
    pub head: usize,
    /// The scroll position.
    pub top: usize,
    pub below: f32,
    pub disk: Option<Stamp>,
    pub origin: Option<Origin>,
}

/// The note of Notepad++ that a tab was imported from.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Origin {
    /// The name of its file, which stays the same.
    pub name: String,
    /// A number made from its text, to tell whether it changed there or here.
    pub text: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ClosedRecord {
    /// When it was closed, in seconds since 1970.
    pub at: u64,
    pub tab: Record,
}

/// Each tab is read by itself, so one that is damaged, or that a later version wrote, does not
/// take the others with it.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub active: u64,
    #[serde(deserialize_with = "each")]
    pub tabs: Vec<Record>,
    #[serde(deserialize_with = "each")]
    pub closed: Vec<ClosedRecord>,
    /// The texts that are deleted after this is written.
    pub gone: Vec<String>,
    /// The names of what could not be saved to a file before the app closed.
    pub not_saved: Vec<String>,
}

fn each<'a, T: DeserializeOwned, D: Deserializer<'a>>(list: D) -> Result<Vec<T>, D::Error> {
    let values = Vec::<Value>::deserialize(list)?.into_iter();
    Ok(values.filter_map(|v| serde_json::from_value(v).ok()).collect())
}

impl Saved {
    /// `None` when there is no list, or a damaged one.
    fn load(store: &Store, name: &str) -> io::Result<Option<Self>> {
        let mut saved: Option<Self> = store.load(name)?;
        // Any other name could lead to a file that is not a text of the app.
        for record in saved.iter_mut().flat_map(Self::records) {
            record.text = record.text.take().filter(|name| parts(name).is_some());
        }
        Ok(saved)
    }

    fn records(&mut self) -> impl Iterator<Item = &mut Record> {
        self.tabs.iter_mut().chain(self.closed.iter_mut().map(|c| &mut c.tab))
    }
}

/// What was found when the app started.
#[derive(Default)]
pub struct Found {
    pub saved: Saved,
    /// Nothing was kept here before.
    pub is_first_start: bool,
    /// The list of tabs could not be read, so some tabs may be missing.
    pub is_damaged: bool,
    /// Another program holds texts of a window that ended, so its tabs come at a later start.
    pub is_held: bool,
    /// Why the tabs of the last time cannot be read now. This start has a folder of its own then,
    /// as another window has, and a later one brings both together.
    pub unread: Option<io::Error>,
}

/// The folder of this window in the data folder.
pub struct Slot {
    name: String,
    /// The session files of windows that ended, whose tabs are in this one now.
    adopted: Vec<String>,
    /// Names of texts that are, or may be, on disk.
    texts: HashSet<String>,
    gone: Vec<String>,
    /// Windows takes these locks back when the app ends, however it ends.
    _locks: Vec<File>,
}

impl Slot {
    /// Takes a folder that no other window uses, and reads what is in it. The first window also
    /// takes the tabs of other windows that ended.
    pub fn open(store: &Store) -> Result<(Self, Found), String> {
        let folder = store.folder().ok_or("There is no data folder.")?;
        let (mut number, mut lock) = free_slot(folder, 1)?;
        let mut unread = None;
        let mut found = loop {
            match read(store, &slot_name(number)) {
                // Only an empty folder will do instead of one that cannot be read. The tabs of
                // any other may be in the first one too, with later changes.
                Ok(found) if unread.is_none() || found.is_first_start => break found,
                Ok(_) => {}
                Err(why) => {
                    unread.get_or_insert(why);
                }
            }
            (number, lock) = free_slot(folder, number + 1)?;
        };
        // The notes are only out of reach, so there is nothing to import.
        found.is_first_start &= unread.is_none();
        found.unread = unread;
        let mut locks = vec![lock];
        let name = slot_name(number);
        let mut adopted = Vec::new();
        for other in (2..).map(slot_name).take_while(|other| folder.join(other).is_dir()) {
            if number == 1
                && let Ok(Some(lock)) = lock_slot(&folder.join(&other))
            {
                locks.push(lock);
                if adopt(store, &mut found.saved, &name, &other) {
                    adopted.push(format!("{other}/{FILE}"));
                    adopted.push(format!("{other}/{BACKUP}"));
                } else {
                    found.is_held = true;
                }
            }
        }
        let mut texts = texts_in(&folder.join(&name));
        let mut gone = std::mem::take(&mut found.saved.gone);
        gone.retain(|text| texts.remove(text));
        for text in gone.iter().chain(&half_written(&folder.join(&name))) {
            store.delete(&format!("{name}/{text}"));
        }
        attach_new_texts(&mut found.saved, &texts);
        let slot = Self {
            name,
            adopted,
            texts,
            gone,
            _locks: locks,
        };
        Ok((slot, found))
    }

    /// Writes the text of a tab under `name`, before the session that knows it.
    pub fn save_text(&mut self, store: &Store, name: &str, text: &ropey::Rope) {
        store.save_text(&format!("{}/{name}", self.name), text);
        self.texts.insert(name.to_owned());
    }

    /// What reads the text, on any thread.
    pub fn text_reader(&self, store: &Store, name: &str) -> impl FnOnce() -> io::Result<String> + Send + use<> {
        store.text_reader(&format!("{}/{name}", self.name))
    }

    /// Writes the session, and then deletes the texts it no longer has.
    pub fn save(&mut self, store: &Store, mut saved: Saved) {
        let used: HashSet<String> = saved.records().filter_map(|r| r.text.clone()).collect();
        let unused: Vec<String> = self.texts.difference(&used).cloned().collect();
        self.gone.extend(unused.iter().cloned());
        self.gone.drain(..self.gone.len().saturating_sub(GONE_KEPT));
        saved.gone.clone_from(&self.gone);
        store.save(&format!("{}/{FILE}", self.name), &saved);
        for text in unused {
            store.delete(&format!("{}/{text}", self.name));
            self.texts.remove(&text);
        }
        for file in self.adopted.drain(..) {
            store.delete(&file);
        }
    }
}

fn slot_name(number: usize) -> String {
    if number == 1 {
        "session".into()
    } else {
        format!("session-{number}")
    }
}

/// The number of the first folder from `first` on that no window uses, and the lock on it.
fn free_slot(folder: &Path, first: usize) -> Result<(usize, File), String> {
    let end = std::time::Instant::now() + WAIT;
    for number in first.. {
        loop {
            if let Some(lock) = lock_slot(&folder.join(slot_name(number)))? {
                return Ok((number, lock));
            }
            // Only the first one is worth waiting for: a window that closes now has it.
            if number > 1 || std::time::Instant::now() > end {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    unreachable!("a new folder is always free")
}

/// `None` when another window has it.
fn lock_slot(folder: &Path) -> Result<Option<File>, String> {
    let open = || {
        std::fs::create_dir_all(folder)?;
        let path = folder.join("lock");
        File::options().create(true).truncate(false).write(true).open(path)
    };
    let file = open().map_err(|e| e.to_string())?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error.to_string()),
    }
}

/// Reads the session in a folder, or else the one from the start before. It is an error when
/// another program keeps one of them from being read.
fn read(store: &Store, slot: &str) -> io::Result<Found> {
    let (file, backup) = (format!("{slot}/{FILE}"), format!("{slot}/{BACKUP}"));
    if let Some(saved) = Saved::load(store, &file)? {
        store.save(&backup, &saved);
        return Ok(Found {
            saved,
            ..Found::default()
        });
    }
    let there = |name: &str| store.folder().is_some_and(|f| f.join(name).exists());
    let was_used = there(&file) || there(&backup);
    let mut saved = Saved::load(store, &backup)?.unwrap_or_default();
    // The session that knew which texts are no longer needed is lost, so all are kept. What the
    // copy says about saves is from an earlier time.
    saved.gone.clear();
    saved.not_saved.clear();
    let texts = store.folder().map(|f| texts_in(&f.join(slot))).unwrap_or_default();
    Ok(Found {
        saved,
        is_first_start: !was_used && texts.is_empty(),
        is_damaged: was_used,
        ..Found::default()
    })
}

/// Moves the tabs of a window that ended into `saved`. Its session file is deleted when `saved`
/// is on disk; if the app ends before that, the same tabs are found again and known by their ids.
/// A tab whose text cannot be moved now stays there, and then this returns false. So do all of
/// them when their list cannot be read now.
fn adopt(store: &Store, saved: &mut Saved, slot: &str, other: &str) -> bool {
    let Some(folder) = store.folder() else { return false };
    let Ok(Found { saved: found, .. }) = read(store, other) else {
        return false;
    };
    let mut held = HashSet::new();
    for text in texts_in(&folder.join(other)) {
        let from = folder.join(other).join(&text);
        if found.gone.contains(&text) {
            let _ = std::fs::remove_file(from);
        } else if retry(|| std::fs::rename(&from, folder.join(slot).join(&text))).is_err() {
            held.insert(text);
        }
    }
    let is_here = |r: &Record| r.text.as_ref().is_none_or(|text| !held.contains(text));
    let known: HashSet<u64> = saved.records().map(|r| r.id).collect();
    let paths: HashSet<String> = saved.tabs.iter().filter_map(|r| r.path.clone()).collect();
    let is_new = |r: &Record| {
        let open = r.text.is_none() && r.path.as_ref().is_none_or(|p| paths.contains(p));
        !known.contains(&r.id) && !open && is_here(r)
    };
    saved.tabs.extend(found.tabs.into_iter().filter(is_new));
    let closed = found
        .closed
        .into_iter()
        .filter(|c| !known.contains(&c.tab.id) && is_here(&c.tab));
    saved.closed.extend(closed);
    saved.closed.sort_by_key(|c| c.at);
    saved.not_saved.extend(found.not_saved);
    held.is_empty()
}

fn names_in(folder: &Path) -> impl Iterator<Item = String> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries.filter_map(|e| e.file_name().into_string().ok())
}

fn texts_in(folder: &Path) -> HashSet<String> {
    names_in(folder).filter(|name| parts(name).is_some()).collect()
}

/// Files that the app was writing when it was ended. The versions before them are in place.
fn half_written(folder: &Path) -> Vec<String> {
    names_in(folder).filter(|name| name.starts_with(TEMP)).collect()
}

/// The tab and the number in the name of a text.
fn parts(name: &str) -> Option<(u64, u64)> {
    let (tab, number) = name.strip_suffix(".txt")?.split_once('-')?;
    Some((tab.parse().ok()?, number.parse().ok()?))
}

/// The name for a new text of a tab.
pub fn text_name(tab: u64, number: u64) -> String {
    format!("{tab}-{number}.txt")
}

/// Gives texts that were written after the session to their tabs. A text whose tab is not known
/// becomes a note.
fn attach_new_texts(saved: &mut Saved, texts: &HashSet<String>) {
    let used: HashSet<String> = saved.records().filter_map(|r| r.text.clone()).collect();
    let mut new: Vec<&String> = texts.difference(&used).collect();
    new.sort_by_key(|name| parts(name));
    for name in new {
        let Some((id, number)) = parts(name) else { continue };
        let is_closed = saved.closed.iter().any(|c| c.tab.id == id);
        let tab = saved.tabs.iter_mut().find(|r| r.id == id);
        let is_newer = |r: &Record| r.text.as_deref().and_then(parts).is_none_or(|(_, n)| n < number);
        match tab {
            Some(tab) if is_newer(tab) => tab.text = Some(name.clone()),
            tab => {
                let id = if tab.is_some() || is_closed { number } else { id };
                saved.tabs.push(Record {
                    id,
                    text: Some(name.clone()),
                    ..Record::default()
                });
            }
        }
    }
}

/// `path` as the session keeps it.
pub fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

impl Record {
    pub fn path(&self) -> Option<PathBuf> {
        self.path.as_ref().map(PathBuf::from)
    }
}
