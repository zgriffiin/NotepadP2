//! What the app keeps in its data folder, for the tests that look at it or damage it.

use super::{TestApp, start_in};
use egui::Key;
use std::fs::File;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

pub fn start_on(data: &Path) -> TestApp {
    start_in(Some(data.to_owned()), Vec::new())
}

pub fn session_file(data: &Path) -> PathBuf {
    data.join("session/session.json")
}

pub fn session_json(data: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(session_file(data)).unwrap()).unwrap()
}

/// Types a note in a tab of its own.
pub fn note(app: &mut TestApp, text: &str) {
    if !app.app().tab().is_blank() {
        app.ctrl(Key::N);
    }
    app.paste(text);
}

/// The files with text in the session folder, by the text in them.
pub fn text_file(data: &Path, content: &str) -> PathBuf {
    texts(data)
        .into_iter()
        .find(|path| std::fs::read_to_string(path).is_ok_and(|text| text == content))
        .unwrap_or_else(|| panic!("no file has {content:?}"))
}

pub fn texts(data: &Path) -> Vec<PathBuf> {
    let files = std::fs::read_dir(data.join("session")).unwrap();
    let paths = files.map(|f| f.unwrap().path());
    paths.filter(|p| p.extension().is_some_and(|e| e == "txt")).collect()
}

/// Holds a file, so no other program can read or replace it.
pub fn hold(path: &Path) -> File {
    let mut options = std::fs::OpenOptions::new();
    options.read(true).share_mode(0).open(path).unwrap()
}
