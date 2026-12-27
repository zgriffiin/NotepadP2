//! The app's own files, in its data folder. They are written on a thread of their own, so the
//! window never waits for the disk.

use crate::files::reason;
use crate::fsutil::replace_own;
use ropey::Rope;
use serde::{Serialize, de::DeserializeOwned};
use std::cell::RefCell;
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// What the thread does with a file.
enum Work {
    Write(Vec<u8>),
    Text(Rope),
    Delete,
}

type Job = (PathBuf, Work);
type Problem = Arc<Mutex<Option<String>>>;

/// How often a file is tried that another program, such as a virus scanner, holds for a moment.
const TRIES: u32 = 5;
/// After that, it is tried again this often,
const TRY_AGAIN: Duration = Duration::from_secs(1);
/// and for this long when the app closes.
const LONGEST_CLOSE: Duration = Duration::from_secs(10);
/// How long a start waits for a JSON file that another program holds.
const READ_WAIT: Duration = Duration::from_secs(2);

/// The data folder. Dropping it waits until everything is written.
pub struct Store {
    folder: Option<PathBuf>,
    writer: Option<(Sender<Job>, JoinHandle<()>)>,
    problem: Problem,
    /// The JSON files that could not be read. Nothing is written over them.
    unread: RefCell<HashSet<String>>,
}

impl Store {
    /// `%APPDATA%\NotepadP2`.
    pub fn default_folder() -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("APPDATA")?).join("NotepadP2"))
    }

    /// With `None`, nothing is read or written.
    pub fn new(folder: Option<PathBuf>) -> Self {
        let problem = Problem::default();
        let writer = folder.is_some().then(|| {
            let (jobs, queue) = channel();
            let problem = problem.clone();
            (jobs, std::thread::spawn(move || write_all(&queue, &problem)))
        });
        Self {
            folder,
            writer,
            problem,
            unread: RefCell::default(),
        }
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// Reads a JSON file; `None` when it is missing or damaged. It is an error when another
    /// program keeps it from being read. Then `save` leaves it as it is until the next start.
    pub fn load<T: DeserializeOwned>(&self, name: &str) -> io::Result<Option<T>> {
        let Some(folder) = &self.folder else { return Ok(None) };
        let end = Instant::now() + READ_WAIT;
        loop {
            match read(&folder.join(name)) {
                Ok(bytes) => return Ok(serde_json::from_slice(&bytes).ok()),
                Err(error) if !is_held(&error) => return Ok(None),
                Err(error) if Instant::now() > end => {
                    self.unread.borrow_mut().insert(name.to_owned());
                    return Err(error);
                }
                Err(_) => {}
            }
        }
    }

    /// What reads a text, on any thread. What is damaged in the text shows as "�".
    pub fn text_reader(&self, name: &str) -> impl FnOnce() -> io::Result<String> + Send + use<> {
        let path = self.folder.as_ref().map(|folder| folder.join(name));
        move || {
            let bytes = read(&path.ok_or(io::ErrorKind::NotFound)?)?;
            Ok(String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
        }
    }

    /// Writes a JSON file in the background. Files are written in the order of the calls.
    pub fn save(&self, name: &str, value: &impl Serialize) {
        if self.unread.borrow().contains(name) {
            return;
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(value) {
            self.send(name, Work::Write(bytes));
        }
    }

    pub fn save_text(&self, name: &str, text: &Rope) {
        self.send(name, Work::Text(text.clone()));
    }

    /// Deletes a file when all files before it are written.
    pub fn delete(&self, name: &str) {
        self.send(name, Work::Delete);
    }

    fn send(&self, name: &str, work: Work) {
        if let (Some(folder), Some((jobs, _))) = (&self.folder, &self.writer) {
            let _ = jobs.send((folder.join(name), work));
        }
    }

    /// Why files could not be written the last time. They are tried again until they are.
    pub fn problem(&self) -> Option<String> {
        self.problem.lock().ok()?.clone()
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        if let Some((jobs, thread)) = self.writer.take() {
            drop(jobs);
            let _ = thread.join();
        }
    }
}

fn write_all(queue: &Receiver<Job>, problem: &Problem) {
    // What is not done yet, because writing failed.
    let mut jobs: Vec<Job> = Vec::new();
    // When the app closed.
    let mut closed: Option<Instant> = None;
    loop {
        let next = if jobs.is_empty() {
            queue.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            queue.recv_timeout(TRY_AGAIN)
        };
        let is_closed = matches!(next, Err(RecvTimeoutError::Disconnected));
        for (path, work) in next.ok().into_iter().chain(queue.try_iter()) {
            // Of several versions of one file, only the newest is written.
            jobs.retain(|(other, _)| *other != path);
            jobs.push((path, work));
        }
        if !jobs.is_empty() {
            let why = work_off(&mut jobs);
            if let Ok(mut problem) = problem.lock() {
                *problem = why;
            }
        }
        if is_closed {
            let since = *closed.get_or_insert_with(Instant::now);
            if jobs.is_empty() || since.elapsed() > LONGEST_CLOSE {
                return;
            }
            std::thread::sleep(TRY_AGAIN / 4);
        }
    }
}

/// Does the jobs and keeps those that failed. Returns why the last one failed. Files that are
/// no longer needed are deleted when everything is written, so a crash in between, or a disk
/// that is full, loses nothing.
fn work_off(jobs: &mut Vec<Job>) -> Option<String> {
    let mut why = None;
    jobs.retain(|(path, work)| {
        let done = match work {
            Work::Write(bytes) => write(path, bytes),
            Work::Text(text) => write(path, text.to_string().as_bytes()),
            Work::Delete => return true,
        };
        done.map_err(|error| why = Some(reason(&error))).is_err()
    });
    if why.is_none() {
        for (path, _) in jobs.drain(..) {
            let _ = retry(|| std::fs::remove_file(&path));
        }
    }
    why
}

/// True when another program holds the file, or Windows does not give access to it now. After any
/// other error, such as one of the disk, the file counts as damaged.
fn is_held(error: &io::Error) -> bool {
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION};
    let code = error.raw_os_error().and_then(|code| u32::try_from(code).ok());
    matches!(
        code,
        Some(ERROR_ACCESS_DENIED | ERROR_LOCK_VIOLATION | ERROR_SHARING_VIOLATION)
    )
}

fn read(path: &Path) -> io::Result<Vec<u8>> {
    retry(|| std::fs::read(path))
}

fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    retry(|| replace_own(path, bytes))
}

/// Does it again a few times when another program holds the file for a moment.
pub(crate) fn retry<T>(mut work: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut tries = 1;
    loop {
        match work() {
            Err(error) if error.kind() != io::ErrorKind::NotFound && tries < TRIES => {
                std::thread::sleep(Duration::from_millis(10 << tries));
                tries += 1;
            }
            done => return done,
        }
    }
}
