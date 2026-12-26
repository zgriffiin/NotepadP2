//! The app's own files, in its data folder. They are written on a thread of their own, so the
//! window never waits for the disk.

use crate::fsutil::write_atomically;
use serde::{Serialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

/// Files for the thread to write, by name, with what goes in them.
type Job = (PathBuf, Vec<u8>);

/// The data folder. Dropping it waits until everything is written.
pub struct Store {
    folder: Option<PathBuf>,
    writer: Option<(Sender<Job>, JoinHandle<()>)>,
}

impl Store {
    /// `%APPDATA%\NotepadP2`.
    pub fn default_folder() -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("APPDATA")?).join("NotepadP2"))
    }

    /// With `None`, nothing is read or written.
    pub fn new(folder: Option<PathBuf>) -> Self {
        let writer = folder.is_some().then(|| {
            let (jobs, queue) = channel();
            (jobs, std::thread::spawn(move || write_all(&queue)))
        });
        Self { folder, writer }
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// Reads a JSON file; `None` when it is missing or damaged.
    pub fn load<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        let bytes = std::fs::read(self.folder.as_ref()?.join(name)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// Writes a JSON file in the background.
    pub fn save(&self, name: &str, value: &impl Serialize) {
        if let (Some(folder), Some((jobs, _)), Ok(bytes)) =
            (&self.folder, &self.writer, serde_json::to_vec_pretty(value))
        {
            let _ = jobs.send((folder.join(name), bytes));
        }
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

fn write_all(queue: &Receiver<Job>) {
    while let Ok(first) = queue.recv() {
        // Of several versions of one file, only the newest is written.
        let mut jobs = vec![first];
        while let Ok((path, bytes)) = queue.try_recv() {
            jobs.retain(|(other, _)| *other != path);
            jobs.push((path, bytes));
        }
        for (path, bytes) in jobs {
            if let Some(folder) = path.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let _ = write_atomically(&path, &bytes);
        }
    }
}
