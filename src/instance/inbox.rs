//! Passes files from the thread that receives them to the window.
//!
//! Files wait here until the window takes them, however long a dialog keeps it busy. The window
//! closes the inbox when it closes, under the same lock, so a file is either taken by this
//! window or declined, and then the NotepadP2 that sent it opens it.

use eframe::egui;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// A window that got something this shortly before it was closed stays open: the user closed it
/// before the file showed.
const JUST_NOW: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Shared {
    waiting: Mutex<Waiting>,
    wake: OnceLock<egui::Context>,
}

#[derive(Default)]
struct Waiting {
    paths: Vec<PathBuf>,
    /// When the last start of NotepadP2 was taken, with files or without.
    arrived: Option<Instant>,
    closed: bool,
}

impl Shared {
    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The window's end.
pub struct Inbox(Arc<Shared>);

/// The receiving thread's end.
#[derive(Clone)]
pub struct Postbox(Arc<Shared>);

/// A connected postbox and inbox.
pub fn inbox() -> (Postbox, Inbox) {
    let shared = Arc::new(Shared::default());
    (Postbox(shared.clone()), Inbox(shared))
}

impl Postbox {
    /// Puts `paths` in for the window and wakes it. False when the window is closing.
    pub fn post(&self, paths: Vec<PathBuf>) -> bool {
        let mut waiting = self.0.waiting();
        if waiting.closed {
            return false;
        }
        waiting.paths.extend(paths);
        waiting.arrived = Some(Instant::now());
        drop(waiting);
        // Before the window exists there is nothing to wake; its first frame takes the paths.
        if let Some(ctx) = self.0.wake.get() {
            ctx.request_repaint();
        }
        true
    }
}

impl Inbox {
    /// Lets the postbox wake the window when paths arrive.
    pub fn wake_with(&self, ctx: &egui::Context) {
        let _ = self.0.wake.set(ctx.clone());
    }

    /// The paths that arrived since the last call. The inbox is open again after `close`,
    /// because a window that asks for files is not closing.
    pub fn take(&self) -> Vec<PathBuf> {
        let mut waiting = self.0.waiting();
        waiting.closed = false;
        std::mem::take(&mut waiting.paths)
    }

    /// Takes no more files, because the window closes. False when files wait to be opened, or
    /// something arrived just now; the window then has to stay.
    pub fn close(&self) -> bool {
        let mut waiting = self.0.waiting();
        let just_now = waiting.arrived.is_some_and(|at| at.elapsed() < JUST_NOW);
        waiting.closed = waiting.paths.is_empty() && !just_now;
        waiting.closed
    }
}
