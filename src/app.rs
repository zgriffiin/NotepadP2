//! The state of the app. Drawing lives in the `ui_*` modules, and what the app can do in the
//! modules below, each with its list of commands.

pub mod files;
pub mod look;
pub mod structure;
pub mod tabs;
pub mod text;

use crate::settings::{self, Settings};
use crate::store::Store;
use crate::theme;
use crate::ui_commands::CommandsBox;
use eframe::egui;
use files::Files;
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
    pub(crate) files: Files,
    pub(crate) structure: structure::Work,
    pub(crate) commands_box: Option<CommandsBox>,
    pub(crate) message: Option<Message>,
    /// Closed tabs, to open again.
    pub(crate) closed: Vec<Tab>,
    next_tab: u64,
    pub(crate) later: Vec<Later>,
}

/// A line of text over the foot of the window.
pub struct Message {
    pub text: String,
    pub is_problem: bool,
    /// When it goes away, in the time of the UI. A problem stays until it is dismissed.
    pub until: Option<f64>,
    /// A button beside the text, and what it does.
    pub action: Option<(&'static str, Later)>,
    /// The tab it is about and the version of its text. The message goes away with either.
    pub about: Option<(u64, u64)>,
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
            files: Files::new(&cc.egui_ctx),
            structure: structure::Work::default(),
            commands_box: None,
            message: None,
            closed: Vec::new(),
            next_tab: 1,
            later: Vec::new(),
        };
        app.new_note();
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
            about: None,
        });
    }

    /// True while something in front of the text has the keyboard.
    pub fn dialog_open(&self) -> bool {
        self.commands_box.is_some()
    }
}
