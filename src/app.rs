//! The state of the app. Drawing lives in the `ui_*` modules, and what the app can do in the
//! modules below, each with its list of commands.

pub mod files;
pub mod import;
pub mod look;
mod saved;
pub mod session;
pub mod tabs;
pub mod text;

use crate::settings::{self, Settings};
use crate::store::Store;
use crate::theme;
use crate::ui_ask::Question;
use crate::ui_commands::CommandsBox;
use eframe::egui;
use files::Files;
use session::{Closed, Session};
use std::collections::VecDeque;
use std::path::PathBuf;
pub use tabs::Tab;

/// Something the UI asks for, done after the frame is drawn.
pub(crate) type Later = Box<dyn FnOnce(&mut App, &egui::Context)>;

pub struct App {
    /// Never empty.
    pub tabs: Vec<Tab>,
    /// The index of the tab in view.
    pub active: usize,
    pub settings: Settings,
    pub(crate) store: Store,
    /// After the store, which still writes when the app ends and the session is unlocked.
    pub(crate) session: Session,
    pub(crate) files: Files,
    pub(crate) commands_box: Option<CommandsBox>,
    pub(crate) questions: VecDeque<Question>,
    pub(crate) message: Option<Message>,
    /// Closed tabs, to open again.
    pub(crate) closed: Vec<Closed>,
    next_tab: u64,
    /// Nothing was kept in the data folder before.
    is_first_start: bool,
    /// Where Notepad++ keeps its tabs.
    notepad: Option<PathBuf>,
    later: Vec<Later>,
}

/// The label of a button and what it does.
pub type Action = (&'static str, fn(&mut App));

/// A line of text over the foot of the window.
pub struct Message {
    pub text: String,
    pub is_problem: bool,
    /// When it goes away, in the time of the UI. A problem stays until it is dismissed.
    pub until: Option<f64>,
    /// A button for what the message offers. It then stays until the user answers.
    pub action: Option<Action>,
}

impl App {
    /// Starts the app with `files` open. Its own files are in `folder`; with `None` nothing is kept.
    pub fn new(cc: &eframe::CreationContext<'_>, files: Vec<PathBuf>, folder: Option<PathBuf>) -> Self {
        theme::setup(&cc.egui_ctx);
        let store = Store::new(folder);
        let mut app = Self {
            tabs: Vec::new(),
            active: 0,
            settings: store.load(settings::FILE).unwrap_or_default(),
            store,
            session: Session::default(),
            files: Files::new(&cc.egui_ctx),
            commands_box: None,
            questions: VecDeque::new(),
            message: None,
            closed: Vec::new(),
            next_tab: 1,
            is_first_start: false,
            notepad: None,
            later: Vec::new(),
        };
        app.is_first_start = app.start_session();
        app.apply_theme(&cc.egui_ctx);
        app.open(files);
        app
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    /// Does `action` after this frame is drawn.
    pub fn later(&mut self, action: impl FnOnce(&mut Self, &egui::Context) + 'static) {
        self.later.push(Box::new(action));
    }

    pub(crate) fn do_later(&mut self, ctx: &egui::Context) {
        for action in std::mem::take(&mut self.later) {
            action(self, ctx);
            ctx.request_repaint();
        }
    }

    /// Changes a setting and keeps it.
    pub fn change_settings(&mut self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings);
        self.store.save(settings::FILE, &self.settings);
    }

    /// Shows a message for a few seconds, or until it is dismissed when it `is_problem`.
    pub fn tell(&mut self, text: impl Into<String>, is_problem: bool) {
        self.message = Some(Message {
            text: text.into(),
            is_problem,
            until: None,
            action: None,
        });
    }

    /// True while something in front of the text has the keyboard.
    pub fn dialog_open(&self) -> bool {
        self.commands_box.is_some() || !self.questions.is_empty()
    }
}
