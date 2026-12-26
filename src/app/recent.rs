//! The files that were open lately, in the commands box.

use super::App;
use crate::commands::Entry;
use crate::fsutil::same_path;
use std::path::{Path, PathBuf};

pub const FILE: &str = "recent.json";
const MOST: usize = 30;

impl App {
    /// Puts a file at the top of the list.
    pub(super) fn remember_recent(&mut self, path: PathBuf) {
        self.recent.retain(|p| !same_path(p, &path));
        self.recent.insert(0, path);
        self.recent.truncate(MOST);
        self.store.save(FILE, &self.recent);
    }

    /// Takes a file off the list, because it could not be opened.
    pub(super) fn forget_recent(&mut self, path: &Path) {
        let before = self.recent.len();
        self.recent.retain(|p| !same_path(p, path));
        if self.recent.len() != before {
            self.store.save(FILE, &self.recent);
        }
    }
}

/// An entry for each recent file that is not open now, the latest first.
pub fn entries(app: &App) -> Vec<Entry> {
    let is_open = |path: &Path| {
        let paths = app.tabs.iter().filter_map(|t| t.path.as_deref());
        paths.into_iter().any(|p| same_path(p, path))
    };
    app.recent
        .iter()
        .filter(|path| !is_open(path))
        .map(|path| {
            let path = path.clone();
            Entry {
                name: format!(
                    "Open recent: {}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ),
                detail: path.parent().unwrap_or(Path::new("")).display().to_string(),
                run: Box::new(move |app, _| app.open(vec![path.clone()])),
            }
        })
        .collect()
}
