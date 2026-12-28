//! The state of the app. Drawing lives in the `ui_*` modules, and what the app can do in the
//! modules below, each with its list of commands.

pub mod arrange;
mod closed;
pub mod files;
pub mod find;
pub mod import;
pub mod look;
pub mod markdown;
pub mod outside;
pub mod print;
pub mod recent;
mod saved;
pub mod session;
pub mod structure;
pub mod tabs;
pub mod text;
pub mod updates;

use crate::commands::Command;
use crate::instance::Inbox;
use crate::settings::{self, Settings};
use crate::store::Store;
use crate::theme;
use crate::ui_ask::Question;
use crate::ui_commands::CommandsBox;
use crate::ui_go_to_line::GoToLine;
use crate::ui_link::LinkBox;
use crate::ui_menu::OpenMenu;
use crate::window_place::{self, WindowPlace};
use closed::Closed;
use eframe::egui;
use files::Files;
use find::Find;
use outside::Watcher;
use session::Session;
use std::collections::VecDeque;
use std::mem::discriminant;
use std::path::{Path, PathBuf};
pub use tabs::Tab;
use updates::Updates;

/// Something the UI asks for, done after the frame is drawn.
pub type Later = Box<dyn FnOnce(&mut App, &egui::Context)>;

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
    /// Opens an address or a document in the program that Windows has for it.
    pub(crate) show: fn(&std::ffi::OsStr),
    pub(crate) find: Find,
    watcher: Watcher,
    /// The files that were open lately, the latest first.
    recent: Vec<PathBuf>,
    /// Files that another NotepadP2 sent to this window.
    inbox: Option<Inbox>,
    pub(crate) questions: VecDeque<Question>,
    pub(crate) structure: structure::Work,
    printing: print::Printing,
    pub(crate) updates: Updates,
    pub(crate) front: Option<Front>,
    pub(crate) menu: Option<OpenMenu>,
    pub(crate) window: WindowPlace,
    /// The title the window has.
    pub(crate) window_title: String,
    /// Shows a file in Windows Explorer. Tests put their own in place.
    pub explorer: fn(&Path),
    pub(crate) message: Option<Message>,
    /// What went wrong, until the user dismisses it: the newest first, after the warning that
    /// notes are not backed up. The first ones show.
    pub(crate) problems: Vec<Told>,
    /// Closed tabs, to open again.
    pub(crate) closed: Vec<Closed>,
    next_tab: u64,
    /// Nothing was kept in the data folder before.
    is_first_start: bool,
    /// Where Notepad++ keeps its tabs.
    notepad: Option<PathBuf>,
    pub(crate) later: Vec<Later>,
}

/// What is open in front of the text. There is one at a time.
pub(crate) enum Front {
    Commands(CommandsBox),
    GoToLine(GoToLine),
    Link(LinkBox),
    /// With true once it was drawn.
    Settings(bool),
    /// The question before so many matches in so many tabs are replaced.
    Replace(usize, usize),
}

impl Message {
    /// True for one that stays long enough to be in the way.
    pub(crate) fn can_dismiss(&self) -> bool {
        self.about.is_some() || self.is_offer()
    }

    /// True for one that offers something at any time. It stays until the user answers.
    pub(crate) fn is_offer(&self) -> bool {
        self.action.is_some() && self.about.is_none()
    }
}

/// A problem that the user was told about.
pub(crate) struct Told {
    pub(crate) text: String,
    /// True when it was on screen in the last frame.
    pub(crate) is_shown: bool,
}

/// A line of text over the foot of the window, other than a problem.
pub struct Message {
    pub text: String,
    /// When it goes away, in the time of the UI.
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
        let files_work = Files::new(&cc.egui_ctx);
        let mut app = Self {
            tabs: Vec::new(),
            active: 0,
            settings: store.load(settings::FILE).ok().flatten().unwrap_or_default(),
            recent: store.load(recent::FILE).ok().flatten().unwrap_or_default(),
            store,
            show: markdown::show,
            find: Find::default(),
            session: Session::default(),
            watcher: Watcher::new(files_work.reply.clone()),
            files: files_work,
            inbox: None,
            questions: VecDeque::new(),
            structure: structure::Work::default(),
            printing: print::Printing::new(cc),
            updates: Updates::default(),
            front: None,
            menu: None,
            window: WindowPlace::default(),
            window_title: String::new(),
            explorer: arrange::show_in_explorer,
            message: None,
            problems: Vec::new(),
            closed: Vec::new(),
            next_tab: 1,
            is_first_start: false,
            notepad: None,
            later: Vec::new(),
        };
        window_place::restore(cc, app.settings.window);
        app.is_first_start = app.start_session();
        app.apply_theme(&cc.egui_ctx);
        app.open(files);
        app
    }

    /// Opens, from now on, the files that arrive in `inbox`.
    pub fn receive_files(&mut self, inbox: Inbox, ctx: &egui::Context) {
        inbox.wake_with(ctx);
        self.inbox = Some(inbox);
    }

    /// Opens the files that arrived since the last frame. A window that is closing takes no
    /// more, but it stays when some arrived just before.
    pub(crate) fn open_received(&mut self, ctx: &egui::Context) {
        let Some(inbox) = &self.inbox else { return };
        if ctx.input(|i| i.viewport().close_requested()) {
            if inbox.close() {
                return;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        let paths = inbox.take();
        self.open(paths);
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

    /// Shows a message for a few seconds, or until it is dismissed when it `is_problem`. A
    /// problem joins those that are told already.
    pub fn tell(&mut self, text: impl Into<String>, is_problem: bool) {
        let text = text.into();
        if !is_problem {
            self.message = Some(Message {
                text,
                until: None,
                action: None,
                about: None,
            });
            return;
        }
        // Such as that the work has started, which failed now.
        self.message.take_if(|message| !message.can_dismiss());
        let is_backup = |text: &str| text.starts_with(session::NOT_KEPT);
        self.problems
            .retain(|told| told.text != text && !(is_backup(&text) && is_backup(&told.text)));
        let place = usize::from(!is_backup(&text) && self.problems.first().is_some_and(|told| is_backup(&told.text)));
        let is_shown = false;
        self.problems.insert(place, Told { text, is_shown });
    }

    /// True while a message or a problem shows.
    pub(crate) fn is_telling(&self) -> bool {
        self.message.is_some() || !self.problems.is_empty()
    }

    /// Takes away the problems that show.
    pub(crate) fn dismiss_problems(&mut self) {
        self.problems.retain(|told| !told.is_shown);
    }

    /// True while something in front of the text has the keyboard.
    pub fn dialog_open(&self) -> bool {
        self.front.is_some() || self.menu.is_some() || !self.questions.is_empty()
    }

    /// Opens this in front of the text, or closes it when it is open.
    pub(crate) fn toggle(&mut self, front: Front) {
        self.front = if self.has_in_front(&front) { None } else { Some(front) };
    }

    fn has_in_front(&self, front: &Front) -> bool {
        self.front
            .as_ref()
            .is_some_and(|f| discriminant(f) == discriminant(front))
    }

    /// Runs a command whose shortcut was pressed. What is open in front makes room for it, but
    /// a command for how the app looks, such as the text size, leaves it open.
    pub(crate) fn run_shortcut(&mut self, command: &Command, ctx: &egui::Context) {
        self.menu = None;
        let front = self.front.as_ref().map(discriminant);
        (command.run)(self, ctx);
        let changes_look = look::COMMANDS.iter().any(|c| c.name == command.name);
        if !changes_look && self.front.as_ref().map(discriminant) == front {
            self.front = None;
        }
    }
}
