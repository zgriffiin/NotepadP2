//! The app's own files, in its data folder. They are written on a thread of their own, so the
//! window never waits for the disk.

use crate::fsutil::replace_own;
use ropey::Rope;
use serde::{Serialize, de::DeserializeOwned};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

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

/// The data folder. Dropping it waits until everything is written.
pub struct Store {
    folder: Option<PathBuf>,
    writer: Option<(Sender<Job>, JoinHandle<()>)>,
    problem: Problem,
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
        }
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// Reads a JSON file; `None` when it is missing or damaged.
    pub fn load<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        serde_json::from_slice(&self.read(name).ok()?).ok()
    }

    /// Reads a text. What is damaged in it shows as "�".
    pub fn load_text(&self, name: &str) -> io::Result<String> {
        let bytes = self.read(name)?;
        Ok(String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
    }

    fn read(&self, name: &str) -> io::Result<Vec<u8>> {
        let folder = self.folder.as_ref().ok_or(io::ErrorKind::NotFound)?;
        retry(|| std::fs::read(folder.join(name)))
    }

    /// Writes a JSON file in the background. Files are written in the order of the calls.
    pub fn save(&self, name: &str, value: &impl Serialize) {
        if let Ok(bytes) = serde_json::to_vec_pretty(value) {
            self.send(name, Work::Write(bytes));
        }
    }

    pub fn save_text(&self, name: &str, text: &Rope) {
        self.send(name, Work::Text(text.clone()));
    }

    /// Deletes a file after the files before it are written, and only when all of them were.
    pub fn delete(&self, name: &str) {
        self.send(name, Work::Delete);
    }

    fn send(&self, name: &str, work: Work) {
        if let (Some(folder), Some((jobs, _))) = (&self.folder, &self.writer) {
            let _ = jobs.send((folder.join(name), work));
        }
    }

    /// Why a file could not be written, once.
    pub fn take_problem(&self) -> Option<String> {
        self.problem.lock().ok()?.take()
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
    while let Ok(first) = queue.recv() {
        // Of several versions of one file, only the newest is written.
        let mut jobs = vec![first];
        while let Ok((path, work)) = queue.try_recv() {
            jobs.retain(|(other, _)| *other != path);
            jobs.push((path, work));
        }
        // Files that are no longer needed go last, so a crash in between loses nothing.
        jobs.sort_by_key(|(_, work)| matches!(work, Work::Delete));
        let mut failed = false;
        for (path, work) in jobs {
            let done = match work {
                Work::Write(bytes) => write(&path, &bytes),
                Work::Text(text) => write(&path, text.to_string().as_bytes()),
                Work::Delete => {
                    if !failed {
                        let _ = retry(|| std::fs::remove_file(&path));
                    }
                    continue;
                }
            };
            if let Err(error) = done {
                failed = true;
                if let Ok(mut problem) = problem.lock() {
                    *problem = Some(error.to_string());
                }
            }
        }
    }
}

fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    retry(|| replace_own(path, bytes))
}

fn retry<T>(mut work: impl FnMut() -> io::Result<T>) -> io::Result<T> {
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
