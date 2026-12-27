//! Find and replace, in the tab in view or in all tabs. The searches run on a thread, one at a
//! time. What the user asks for waits in `asks` until the results fit the text and the query.

mod go;
mod replace;
mod status;

use super::closed::Closed;
use super::{App, Front, Tab};
use crate::commands::{BASE, CTRL, CTRL_SHIFT, Command, key};
use crate::doc::{Made, Selection};
use crate::search::{self, Found, Hit, Query};
use crate::view::{Layer, Mark};
use eframe::egui::{self, Key, Modifiers};
pub use status::{count, number};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};

/// The longest selection that is filled in as the text to find, in characters.
const FILLED_IN: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    /// Go to the first match from where the user started to type what to find.
    Nearest,
    Next,
    Previous,
    /// Go to the first or the last match of the text.
    First,
    Last,
    /// Replace the match that is selected and go to the next one.
    Replace,
    ReplaceAll,
    /// The user agreed to replace so many matches in so many tabs.
    ReplaceInTabs(usize, usize),
}

/// A text at one moment: the tab and the version of its document, or `None` before it is read.
type Moment = (u64, Option<u64>);

impl Tab {
    fn moment(&self) -> Moment {
        (self.id, self.loading.is_none().then(|| self.doc.version()))
    }
}

/// The matches in the tab in view.
struct Here {
    of: Moment,
    query: Query,
    result: Result<Found, String>,
}

/// The matches of one tab in the list over all tabs.
pub struct InTab {
    of: Moment,
    pub total: usize,
    pub hits: Vec<Hit>,
}

impl InTab {
    pub fn tab(&self) -> u64 {
        self.of.0
    }
}

#[derive(Default)]
struct List {
    query: Query,
    tabs: Vec<Arc<InTab>>,
}

enum Done {
    Here(Here),
    List(List),
    /// What was asked, and the edits that do it.
    Replace(Ask, Vec<(Moment, Made)>),
}

/// The search or replace that runs on a thread.
struct Busy {
    /// Gets `None` from a search that was stopped.
    results: Receiver<Option<Done>>,
    since: f64,
    stop: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct Find {
    pub open: bool,
    pub all: bool,
    pub replacing: bool,
    pub query: Query,
    pub with: String,
    /// The find field is to take the keyboard, with its text selected.
    pub focus: bool,
    /// True while the question before a replace in all tabs is open.
    asking: bool,
    /// True while something in the panel has the keyboard.
    pub has_keyboard: bool,
    /// How much of the window the panel takes, from the foot.
    pub height: f32,
    /// How much of that the part above the list needs.
    pub fields_height: f32,
    /// True when a text was typed in a field since the last replace.
    pub typed: bool,
    /// True while a field has the keyboard and nothing was typed. Undo is then for the document,
    /// so it takes back a replace, and not for the field.
    pub undo_is_for_text: bool,
    /// What was asked for `tab` and is not done yet.
    asks: VecDeque<Ask>,
    tab: u64,
    here: Option<Here>,
    list: List,
    /// The place to keep matches around, when it is not the caret.
    centre: Option<usize>,
    /// The match the search went to last, and where the search for it started.
    went: Option<(u64, Selection)>,
    origin: usize,
    /// What a replace did, until the text changes again.
    outcome: Option<(Moment, String)>,
    /// The tab whose text has the marks.
    marked: Option<u64>,
    busy: Option<Busy>,
}

impl Find {
    /// To be called after the user changed what to find.
    pub fn query_changed(&mut self) {
        self.typed = true;
        self.asks.clear();
        self.outcome = None;
        self.stop_search();
        // In all tabs, going to a match as the user types would switch tabs under them.
        if !self.all {
            self.asks.push_back(Ask::Nearest);
        }
    }

    /// Ends a search whose results are not wanted anymore. A replace goes on.
    fn stop_search(&self) {
        if let Some(busy) = &self.busy {
            busy.stop.store(true, Ordering::Relaxed);
        }
    }

    /// Another tab is in view, for which nothing was asked. A file that finishes opening says so
    /// itself, because the keyboard then stays with the field the user may be typing in.
    pub fn moved_to(&mut self, tab: u64) {
        self.asks.retain(|ask| matches!(ask, Ask::ReplaceInTabs(..)));
        self.tab = tab;
    }

    pub fn ask(&mut self, ask: Ask) {
        self.outcome = None;
        self.asks.push_back(ask);
    }

    /// The tabs with matches, as last searched.
    pub fn listed(&self) -> impl Iterator<Item = &Arc<InTab>> {
        self.list.tabs.iter().filter(|tab| tab.total > 0)
    }

    /// The matches in the tab in view, if they are known.
    fn found(&self) -> Option<&Found> {
        self.here.as_ref().and_then(|h| h.result.as_ref().ok())
    }

    /// How many matches there are in how many tabs.
    fn totals(&self) -> (usize, usize) {
        (self.listed().map(|tab| tab.total).sum(), self.listed().count())
    }

    /// Starts work on a thread. It gets the flag that says to stop.
    fn start(&mut self, ctx: &egui::Context, work: impl FnOnce(&AtomicBool) -> Option<Done> + Send + 'static) {
        let (done, results) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        self.busy = Some(Busy {
            results,
            since: ctx.input(|i| i.time),
            stop: stop.clone(),
        });
        let ctx = ctx.clone();
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(status::PATIENCE));
        std::thread::spawn(move || {
            let _ = done.send(work(&stop));
            ctx.request_repaint();
        });
    }
}

pub const COMMANDS: &[Command] = &[
    Command {
        name: "Find",
        keys: &[key(CTRL, Key::F)],
        words: "search look for",
        run: |app, _| app.open_find(false, false),
        ..BASE
    },
    Command {
        name: "Replace",
        keys: &[key(CTRL, Key::H)],
        words: "search change substitute",
        run: |app, _| app.open_find(false, true),
        ..BASE
    },
    Command {
        name: "Find in all tabs",
        keys: &[key(CTRL_SHIFT, Key::F)],
        words: "search look for open notes",
        run: |app, _| app.open_find(true, false),
        ..BASE
    },
    Command {
        name: "Replace in all tabs",
        keys: &[key(CTRL_SHIFT, Key::H)],
        words: "search change substitute open notes",
        run: |app, _| app.open_find(true, true),
        ..BASE
    },
    Command {
        name: "Next match",
        keys: &[key(Modifiers::NONE, Key::F3)],
        run: |app, _| app.find_beside(Ask::Next),
        ..BASE
    },
    Command {
        name: "Previous match",
        keys: &[key(Modifiers::SHIFT, Key::F3)],
        run: |app, _| app.find_beside(Ask::Previous),
        ..BASE
    },
    Command {
        name: "Close find",
        keys: &[key(Modifiers::NONE, Key::Escape)],
        when: |app| app.find.open && !app.dialog_open(),
        run: |app, ctx| app.close_find(ctx),
        ..BASE
    },
];

impl App {
    fn open_find(&mut self, all: bool, replacing: bool) {
        self.front = None;
        let selected = self.selected_word();
        self.show_find(all, replacing);
        let find = &mut self.find;
        if let Some(text) = selected {
            find.query.text = if find.query.regex { regex::escape(&text) } else { text };
            find.outcome = None;
        }
    }

    fn show_find(&mut self, all: bool, replacing: bool) {
        let find = &mut self.find;
        if !find.open {
            // Closing took the marks away, so they are to be made again.
            find.here = None;
        }
        (find.open, find.all, find.replacing) = (true, all, replacing);
        find.focus = true;
        find.typed = false;
        find.asks.clear();
        find.stop_search();
    }

    /// The selected text, when it is within one line and the search did not select it.
    fn selected_word(&self) -> Option<String> {
        let tab = self.tab();
        let selection = tab.doc.selection();
        let len = selection.range().len();
        if len == 0 || len > FILLED_IN || self.find.went == Some((tab.id, selection)) {
            return None;
        }
        Some(tab.doc.slice(selection.range())).filter(|text| !text.contains('\n'))
    }

    /// Goes to the match after or before the caret, also while the panel is closed.
    fn find_beside(&mut self, ask: Ask) {
        if self.find.query.text.is_empty() {
            return self.open_find(false, false);
        }
        self.find.ask(ask);
    }

    /// Closes the panel. The text has the keyboard again.
    pub fn close_find(&mut self, ctx: &egui::Context) {
        self.find.open = false;
        self.find.undo_is_for_text = false;
        self.find.has_keyboard = false;
        self.find.stop_search();
        self.find.height = 0.0;
        self.find.asks.clear();
        self.find.list = List::default();
        self.clear_marks();
        drop_focus(ctx);
    }

    fn clear_marks(&mut self) {
        let marked = self.find.marked.take();
        // A closed tab can come back.
        let mut tabs = self
            .tabs
            .iter_mut()
            .chain(self.closed.iter_mut().filter_map(Closed::tab_mut));
        if let Some(tab) = tabs.find(|t| Some(t.id) == marked) {
            tab.view.set_marks(Layer::Find, Vec::new());
            tab.view.set_marks(Layer::CurrentMatch, Vec::new());
        }
    }

    /// The tab in view and the version of its text.
    fn moment(&self) -> Moment {
        self.tab().moment()
    }

    /// Takes in results, starts the search that is needed, and does what was asked. Called in
    /// every frame.
    pub(crate) fn find_work(&mut self, ctx: &egui::Context) {
        let is_open = matches!(self.front, Some(Front::Replace(..)));
        // Another question, such as one about a file, takes the keyboard from the panel as well.
        self.find.asking |= self.find.has_keyboard && !self.questions.is_empty();
        if self.find.asking && !is_open && (self.front.is_some() || !self.dialog_open()) {
            // The keyboard goes back to where the user was before the question.
            self.find.asking = false;
            self.find.focus = self.front.is_none();
        }
        if self.find.tab != self.tab().id {
            // The user went to another tab, for which nothing was asked, and works there now.
            self.find.focus = false;
            if self.find.has_keyboard && !self.dialog_open() {
                drop_focus(ctx);
            }
            self.find.moved_to(self.tab().id);
        }
        let done = self.find.busy.as_ref().and_then(|busy| {
            let done = busy.results.try_recv().ok()?;
            Some((done, goes_on(&busy.stop)))
        });
        if let Some((done, still_wanted)) = done {
            self.find.busy = None;
            match done {
                Some(Done::Here(here)) => self.take_matches(here),
                Some(Done::List(list)) => self.find.list = list,
                Some(Done::Replace(ask, edits)) => self.make_edits(ask, edits, still_wanted),
                None => {}
            }
        }
        if self.find.marked.is_some_and(|tab| tab != self.tab().id) || self.find.query.text.is_empty() {
            self.clear_marks();
            self.find.here = None;
        }
        self.search(ctx);
        if matches!(self.front, Some(Front::Replace(..))) && self.list_is_fresh() {
            // A text may change behind the question, as when a file finishes opening.
            let (matches, tabs, _) = self.replaceable();
            self.front = (matches > 0).then_some(Front::Replace(matches, tabs));
        }
        self.mark_current();
    }

    fn search(&mut self, ctx: &egui::Context) {
        let wanted = self.find.open || !self.find.asks.is_empty();
        if self.find.query.text.is_empty() {
            self.find.asks.clear();
            self.find.list = List::default();
            return;
        }
        while wanted && self.find.busy.is_none() {
            if !self.here_is_fresh() {
                self.search_here(ctx);
            } else if self.find.open && self.find.all && !self.list_is_fresh() {
                self.search_tabs(ctx);
            } else if !self.questions.is_empty() {
                // One question at a time, and nothing changes behind it.
                break;
            } else if let Some(ask) = self.find.asks.pop_front() {
                self.answer(ctx, ask);
            } else {
                break;
            }
        }
    }

    fn here_is_fresh(&self) -> bool {
        let here = self.find.here.as_ref().filter(|_| self.find.centre.is_none());
        here.is_some_and(|h| h.of == self.moment() && h.query == self.find.query)
    }

    fn list_is_fresh(&self) -> bool {
        let list = &self.find.list;
        let now = self.tabs.iter().map(Tab::moment);
        list.query == self.find.query && now.eq(list.tabs.iter().map(|t| t.of))
    }

    fn search_here(&mut self, ctx: &egui::Context) {
        let (of, query, doc) = (self.moment(), self.find.query.clone(), &self.tab().doc);
        let (text, caret) = (doc.text().clone(), doc.selection().range().start);
        let centre = self.find.centre.take().unwrap_or(caret);
        self.find.start(ctx, move |stop| {
            let result = search::find(&text, &query, centre, stop);
            // An empty text can have a match, but this one is not the text of the tab.
            let result = result.map(|found| if of.1.is_some() { found } else { Found::default() });
            goes_on(stop).then_some(Done::Here(Here { of, query, result }))
        });
    }

    /// Searches the tabs whose text changed since the last time, or all for something new.
    fn search_tabs(&mut self, ctx: &egui::Context) {
        let query = self.find.query.clone();
        let old = if self.find.list.query == query {
            self.find.list.tabs.as_slice()
        } else {
            &[]
        };
        let tabs: Vec<_> = self
            .tabs
            .iter()
            .map(|tab| {
                let of = tab.moment();
                let known = old.iter().find(|t| t.of == of).cloned();
                known.ok_or_else(|| (of, tab.doc.text().clone()))
            })
            .collect();
        self.find.start(ctx, move |stop| {
            let tabs = tabs.into_iter().take_while(|_| goes_on(stop)).map(|tab| {
                tab.unwrap_or_else(|(of, text)| {
                    let found = of.1.map(|_| search::list(&text, &query, stop));
                    // A wrong pattern is told by the search in the tab in view.
                    let (total, hits) = found.and_then(Result::ok).unwrap_or_default();
                    Arc::new(InTab { of, total, hits })
                })
            });
            let tabs = tabs.collect();
            goes_on(stop).then_some(Done::List(List { query, tabs }))
        });
    }

    fn take_matches(&mut self, here: Here) {
        if self.find.open && here.of == self.moment() {
            // The match may be in another tab than the one before.
            self.clear_marks();
            let ranges = here.result.iter().flat_map(|found| &found.kept);
            let marks = ranges.map(|r| (r.clone(), Mark::Match)).collect();
            self.tab_mut().view.set_marks(Layer::Find, marks);
            self.find.marked = Some(here.of.0);
        }
        self.find.here = Some(here);
    }

    fn mark_current(&mut self) {
        if self.find.marked.is_some() {
            let selected = self.tab().doc.selection().range();
            let marks = self.current().map(|_| (selected, Mark::CurrentMatch));
            let marks = marks.into_iter().collect();
            self.tab_mut().view.set_marks(Layer::CurrentMatch, marks);
        }
    }

    fn answer(&mut self, ctx: &egui::Context, ask: Ask) {
        if self.find.found().is_none_or(|found| found.total == 0) && !(self.find.open && self.find.all) {
            if !self.find.open {
                // F3 without the panel found nothing, and the panel says why.
                self.show_find(false, false);
            }
            return;
        }
        match ask {
            Ask::Replace if self.current().is_some() => self.start_replace(ctx, ask),
            Ask::Replace => self.answer(ctx, Ask::Next),
            Ask::ReplaceAll if self.find.all => self.ask_to_replace(ctx),
            // The texts changed since the user agreed, so they are asked again.
            Ask::ReplaceInTabs(matches, tabs) if self.replaceable().0 != matches || self.replaceable().1 != tabs => {
                self.ask_to_replace(ctx)
            }
            Ask::ReplaceAll | Ask::ReplaceInTabs(..) => self.start_replace(ctx, ask),
            Ask::Next | Ask::Previous if self.find.open && self.find.all => self.go_in_tabs(ask),
            Ask::Nearest | Ask::Next | Ask::Previous | Ask::First | Ask::Last => self.go(ask),
        }
    }
}

fn goes_on(stop: &AtomicBool) -> bool {
    !stop.load(Ordering::Relaxed)
}

/// Takes the keyboard from what has it. The text, or a dialog, takes it next.
pub fn drop_focus(ctx: &egui::Context) {
    ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
}
