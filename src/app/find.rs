//! Find and replace, in the tab in view or in all tabs. The searches run on a thread, one at a
//! time. What the user asks for waits in `asks` until the results fit the text and the query.

mod replace;
mod status;

use super::App;
use crate::commands::{ALWAYS, CTRL, CTRL_SHIFT, Command, key};
use crate::doc::{Edit, Selection};
use crate::search::{self, Found, Hit, Query};
use crate::view::{Layer, Mark};
use eframe::egui::{self, Key, Modifiers};
pub use status::{count, number};
use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;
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
    /// The user agreed to replace in all tabs.
    ReplaceInTabs,
}

/// A text at one moment: the tab and the version of its document.
type Moment = (u64, u64);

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
    Replace(Ask, Vec<(Moment, Vec<Edit>)>),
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
    /// How many matches in how many tabs to replace, while the user is asked.
    pub confirm: Option<(usize, usize)>,
    /// How much of the window the panel takes, from the foot.
    pub height: f32,
    asks: VecDeque<Ask>,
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
    /// The search or replace that runs on a thread, and when it started.
    busy: Option<(Receiver<Done>, f64)>,
}

impl Find {
    /// To be called after the user changed what to find.
    pub fn query_changed(&mut self) {
        self.asks.clear();
        self.outcome = None;
        // In all tabs, going to a match as the user types would switch tabs under them.
        if !self.all {
            self.asks.push_back(Ask::Nearest);
        }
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

    fn start(&mut self, ctx: &egui::Context, work: impl FnOnce() -> Done + Send + 'static) {
        let (done, results) = channel();
        self.busy = Some((results, ctx.input(|i| i.time)));
        let ctx = ctx.clone();
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(status::PATIENCE));
        std::thread::spawn(move || {
            let _ = done.send(work());
            ctx.request_repaint();
        });
    }
}

pub const COMMANDS: &[Command] = &[
    Command {
        name: "Find",
        keys: &[key(CTRL, Key::F)],
        when: ALWAYS,
        run: |app, _| app.open_find(false, false),
    },
    Command {
        name: "Replace",
        keys: &[key(CTRL, Key::H)],
        when: ALWAYS,
        run: |app, _| app.open_find(false, true),
    },
    Command {
        name: "Find in all tabs",
        keys: &[key(CTRL_SHIFT, Key::F)],
        when: ALWAYS,
        run: |app, _| app.open_find(true, false),
    },
    Command {
        name: "Replace in all tabs",
        keys: &[key(CTRL_SHIFT, Key::H)],
        when: ALWAYS,
        run: |app, _| app.open_find(true, true),
    },
    Command {
        name: "Next match",
        keys: &[key(Modifiers::NONE, Key::F3)],
        when: ALWAYS,
        run: |app, _| app.find_beside(Ask::Next),
    },
    Command {
        name: "Previous match",
        keys: &[key(Modifiers::SHIFT, Key::F3)],
        when: ALWAYS,
        run: |app, _| app.find_beside(Ask::Previous),
    },
    Command {
        name: "Close find",
        keys: &[key(Modifiers::NONE, Key::Escape)],
        when: |app| app.find.open && !app.dialog_open(),
        run: |app, ctx| app.close_find(ctx),
    },
];

impl App {
    fn open_find(&mut self, all: bool, replacing: bool) {
        self.commands_box = None;
        let selected = self.selected_word();
        let find = &mut self.find;
        if !find.open {
            // Closing took the marks away, so they are to be made again.
            find.here = None;
        }
        (find.open, find.all, find.replacing) = (true, all, replacing);
        find.focus = true;
        if let Some(text) = selected {
            find.query.text = if find.query.regex { regex::escape(&text) } else { text };
            find.outcome = None;
        }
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
        self.find.height = 0.0;
        self.find.asks.clear();
        self.find.list = List::default();
        self.clear_marks();
        drop_focus(ctx);
    }

    fn clear_marks(&mut self) {
        let marked = self.find.marked.take();
        if let Some(tab) = self.tabs.iter_mut().find(|t| Some(t.id) == marked) {
            tab.view.set_marks(Layer::Find, Vec::new());
            tab.view.set_marks(Layer::CurrentMatch, Vec::new());
        }
    }

    /// The tab in view and the version of its text.
    fn moment(&self) -> Moment {
        (self.tab().id, self.tab().doc.version())
    }

    /// Takes in results, starts the search that is needed, and does what was asked. Called in
    /// every frame.
    pub(crate) fn find_work(&mut self, ctx: &egui::Context) {
        if let Some(done) = self.find.busy.as_ref().and_then(|(results, _)| results.try_recv().ok()) {
            self.find.busy = None;
            match done {
                Done::Here(here) => self.take_matches(here),
                Done::List(list) => self.find.list = list,
                Done::Replace(ask, edits) => self.make_edits(ask, edits),
            }
        }
        if self.find.marked.is_some_and(|tab| tab != self.tab().id) || self.find.query.text.is_empty() {
            self.clear_marks();
            self.find.here = None;
        }
        self.search(ctx);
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
        let now = self.tabs.iter().map(|t| (t.id, t.doc.version()));
        list.query == self.find.query && now.eq(list.tabs.iter().map(|t| t.of))
    }

    fn search_here(&mut self, ctx: &egui::Context) {
        let (of, query, doc) = (self.moment(), self.find.query.clone(), &self.tab().doc);
        let (text, caret) = (doc.text().clone(), doc.selection().range().start);
        let centre = self.find.centre.take().unwrap_or(caret);
        self.find.start(ctx, move || {
            let result = search::find(&text, &query, centre);
            Done::Here(Here { of, query, result })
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
                let of = (tab.id, tab.doc.version());
                let known = old.iter().find(|t| t.of == of).cloned();
                known.ok_or_else(|| (of, tab.doc.text().clone()))
            })
            .collect();
        self.find.start(ctx, move || {
            let tabs = tabs.into_iter().map(|tab| {
                tab.unwrap_or_else(|(of, text)| {
                    // A wrong pattern is told by the search in the tab in view.
                    let (total, hits) = search::list(&text, &query).unwrap_or_default();
                    Arc::new(InTab { of, total, hits })
                })
            });
            let tabs = tabs.collect();
            Done::List(List { query, tabs })
        });
    }

    fn take_matches(&mut self, here: Here) {
        if self.find.open && here.of == self.moment() {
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
            return;
        }
        match ask {
            Ask::Replace if self.current().is_some() => self.start_replace(ctx, ask),
            Ask::Replace => self.answer(ctx, Ask::Next),
            Ask::ReplaceAll if self.find.all => {
                let totals: Vec<usize> = self.find.listed().map(|t| t.total).collect();
                self.find.confirm = (!totals.is_empty()).then(|| (totals.iter().sum(), totals.len()));
                drop_focus(ctx);
            }
            Ask::ReplaceAll | Ask::ReplaceInTabs => self.start_replace(ctx, ask),
            Ask::Next | Ask::Previous if self.find.open && self.find.all => self.go_in_list(ask),
            Ask::Nearest | Ask::Next | Ask::Previous | Ask::First | Ask::Last => self.go(ask),
        }
    }

    /// Goes to a match in the tab in view. When it is not among those that are kept, a search
    /// around it comes first.
    fn go(&mut self, ask: Ask) {
        let tab = self.tab();
        let (id, selection, end) = (tab.id, tab.doc.selection(), tab.doc.len());
        let range = selection.range();
        let from = match ask {
            Ask::First => 0,
            Ask::Last => end + 1,
            Ask::Nearest if self.find.went == Some((id, selection)) => self.find.origin,
            _ => range.start,
        };
        let Some(found) = self.find.found() else { return };
        let at = found.kept.partition_point(|r| r.start < from);
        let on = found.kept.get(at).is_some_and(|r| *r == range);
        let number = found.first + at;
        let (to, wrapped) = match ask {
            Ask::Previous | Ask::Last => (number.checked_sub(1), Ask::Last),
            Ask::Next => (Some(number + usize::from(on)), Ask::First),
            _ => (Some(number), Ask::First),
        };
        let to = to.filter(|to| *to < found.total);
        let kept = to.and_then(|to| found.kept.get(to.checked_sub(found.first)?));
        match kept.filter(|_| found.covers(from)).cloned() {
            Some(range) => {
                self.find.origin = if ask == Ask::Nearest { from } else { range.start };
                self.go_to(id, range);
            }
            None if to.is_none() => self.go(wrapped),
            None => {
                self.find.centre = Some(from);
                self.find.asks.push_front(ask);
            }
        }
    }

    /// Goes to the next or previous match of the list, over all tabs.
    fn go_in_list(&mut self, ask: Ask) {
        let selected = self.tab().doc.selection().range();
        let active = self.tab().id;
        let mut hits = Vec::new();
        let mut at = 0;
        let mut on = false;
        for tab in &self.find.list.tabs {
            if tab.tab() == active {
                let before = tab.hits.partition_point(|h| h.range.start < selected.start);
                at = hits.len() + before;
                on = tab.hits.get(before).is_some_and(|h| h.range == selected);
            }
            hits.extend(tab.hits.iter().map(|hit| (tab.tab(), &hit.range)));
        }
        if hits.is_empty() {
            return;
        }
        let to = match ask {
            Ask::Previous => at + hits.len() - 1,
            _ => at + usize::from(on),
        };
        let (tab, range) = hits[to % hits.len()];
        let range = range.clone();
        self.go_to(tab, range);
    }

    /// Shows a match and selects it.
    pub fn go_to(&mut self, id: u64, range: Range<usize>) {
        self.activate(id);
        let tab = self.tab_mut();
        tab.doc.select(Selection::new(range.start, range.end));
        tab.view.reveal_caret();
        let selection = tab.doc.selection();
        self.find.went = Some((id, selection));
    }
}

/// Takes the keyboard from what has it. The text, or a dialog, takes it next.
fn drop_focus(ctx: &egui::Context) {
    ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
}
