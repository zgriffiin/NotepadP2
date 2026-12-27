//! Replacing what was found. The new texts are made on a thread, because there may be very many
//! matches in very many tabs.

use super::{Ask, Done, Moment, count, drop_focus};
use crate::app::{App, Front, Tab};
use crate::doc::{Kind, Made, Selection};
use crate::search;
use eframe::egui;

impl App {
    /// Makes the edits for a replace on a thread.
    pub(super) fn start_replace(&mut self, ctx: &egui::Context, ask: Ask) {
        let in_tabs = matches!(ask, Ask::ReplaceInTabs(..));
        if !in_tabs && self.tab().doc.read_only {
            let text = format!("{} is read-only, so nothing was replaced", self.tab().title());
            self.find.outcome = Some((self.moment(), text));
            return;
        }
        let texts: Vec<_> = self
            .tabs
            .iter()
            .filter(|tab| {
                if in_tabs {
                    !tab.doc.read_only
                } else {
                    tab.id == self.tab().id
                }
            })
            .map(|tab| (tab.moment(), tab.doc.text().clone()))
            .collect();
        let only = (ask == Ask::Replace).then(|| self.tab().doc.selection().range().start);
        let (query, with) = (self.find.query.clone(), self.find.with.clone());
        self.find.start(ctx, move |_| {
            let made = texts.into_iter().filter_map(|(of, text)| {
                let edits = search::replace(&text, &query, &with, only).unwrap_or_default();
                (!edits.is_empty()).then(|| (of, Made::new(text, edits)))
            });
            Some(Done::Replace(ask, made.collect()))
        });
    }

    /// How many matches in how many tabs a replace in all tabs changes, and how many tabs with
    /// matches it leaves as they are, because they are read-only.
    pub(super) fn replaceable(&self) -> (usize, usize, usize) {
        let is_read_only = |id| self.tabs.iter().any(|tab| tab.id == id && tab.doc.read_only);
        self.find.listed().fold((0, 0, 0), |(matches, tabs, read_only), found| {
            if is_read_only(found.tab()) {
                (matches, tabs, read_only + 1)
            } else {
                (matches + found.total, tabs + 1, read_only)
            }
        })
    }

    /// Asks before a replace in all tabs. Without anything to replace it says so.
    pub(super) fn ask_to_replace(&mut self, ctx: &egui::Context) {
        let (matches, tabs, read_only) = self.replaceable();
        if matches > 0 {
            self.front = Some(Front::Replace(matches, tabs));
            self.find.asking = true;
            drop_focus(ctx);
        } else if read_only > 0 {
            let text = "All matches are in read-only tabs, so nothing was replaced".into();
            self.find.outcome = Some((self.moment(), text));
        }
    }

    /// Puts the edits of a replace into the tabs, in each as one undo step. It is `still_wanted`
    /// as long as the user did not change what to find.
    pub(super) fn make_edits(&mut self, ask: Ask, edits: Vec<(Moment, Made)>, still_wanted: bool) {
        // A file that was loaded again can be read-only now, also with the same text.
        let is_now = |of: Moment| {
            let mut tabs = self.tabs.iter();
            tabs.any(|t| t.moment() == of && !t.doc.read_only)
        };
        if !edits.iter().all(|(of, _)| is_now(*of)) {
            // A text changed or was closed in the meantime, so the edits do not fit it. Before a
            // replace in all tabs the user is asked again.
            let again = match ask {
                Ask::ReplaceInTabs(..) => Some(Ask::ReplaceAll),
                _ => edits.iter().any(|((id, _), _)| *id == self.tab().id).then_some(ask),
            };
            if let Some(again) = again.filter(|_| still_wanted) {
                self.find.asks.push_front(again);
            }
            return;
        }
        if !edits.is_empty() {
            self.find.typed = false;
        }
        let (mut matches, tabs) = (0, edits.len());
        let active = self.tab().id;
        let in_tab = edits.first().map(|((id, _), _)| *id).filter(|_| ask == Ask::ReplaceAll);
        for ((id, _), made) in edits {
            matches += made.edits().len();
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                // The caret stays at the same text, or goes after the match that was replaced.
                let replaced = made.edits().first().filter(|_| ask == Ask::Replace);
                let caret = replaced.map_or(tab.doc.selection().head, |edit| edit.range.end);
                let after = Selection::caret(made.moved(caret));
                tab.doc.put(made, after, Kind::Whole);
                if ask == Ask::Replace && id == active {
                    tab.view.reveal_caret();
                    if self.find.open {
                        // Before what was asked since, such as another replace.
                        self.find.asks.push_front(Ask::Next);
                    }
                }
            }
        }
        let text = format!("Replaced {}", count(matches, "match", "matches"));
        let text = match ask {
            Ask::Replace => return,
            Ask::ReplaceInTabs(..) => {
                let left = match self.replaceable().2 {
                    0 => String::new(),
                    left => format!(
                        ". Matches in {} were not replaced",
                        count(left, "read-only tab", "read-only tabs")
                    ),
                };
                let unread = self.unread("was not searched", "were not searched");
                let unread = unread.map_or(String::new(), |unread| format!(". {unread}"));
                format!("{text} in {}{left}{unread}", count(tabs, "tab", "tabs"))
            }
            _ => text,
        };
        // It is said at the text that changed, also when the user went to another one since.
        let changed = self.tabs.iter().find(|t| in_tab.is_some_and(|id| t.id == id));
        let of = changed.map_or(self.moment(), Tab::moment);
        self.find.outcome = Some((of, text));
    }
}
