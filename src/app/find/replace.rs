//! Replacing what was found. The edits are worked out on a thread.

use super::{Ask, Done, Moment, count};
use crate::app::App;
use crate::doc::{Edit, Kind, Selection};
use crate::search;
use eframe::egui;

impl App {
    /// Makes the edits for a replace on a thread.
    pub(super) fn start_replace(&mut self, ctx: &egui::Context, ask: Ask) {
        let texts: Vec<_> = self
            .tabs
            .iter()
            .filter(|tab| ask == Ask::ReplaceInTabs || tab.id == self.tab().id)
            .map(|tab| ((tab.id, tab.doc.version()), tab.doc.text().clone()))
            .collect();
        let only = (ask == Ask::Replace).then(|| self.tab().doc.selection().range().start);
        let (query, with) = (self.find.query.clone(), self.find.with.clone());
        self.find.start(ctx, move || {
            let edits = texts.into_iter().map(|(of, text)| {
                let edits = search::replace(&text, &query, &with, only).unwrap_or_default();
                (of, edits)
            });
            Done::Replace(ask, edits.collect())
        });
    }

    /// Makes the edits of a replace, in each tab as one undo step.
    pub(super) fn make_edits(&mut self, ask: Ask, edits: Vec<(Moment, Vec<Edit>)>) {
        let is_now = |of: Moment| self.tabs.iter().any(|t| (t.id, t.doc.version()) == of);
        if !edits.iter().all(|(of, _)| is_now(*of)) {
            // A text changed in the meantime, so the edits do not fit it.
            return self.find.asks.push_front(ask);
        }
        let (mut matches, mut tabs) = (0, 0);
        for ((id, _), edits) in edits {
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id && !edits.is_empty()) {
                (matches, tabs) = (matches + edits.len(), tabs + 1);
                let after = after(&edits, tab.doc.selection(), ask);
                tab.doc.apply(edits, after, Kind::Whole);
            }
        }
        if ask == Ask::Replace {
            self.tab_mut().view.reveal_caret();
            return self.find.asks.push_front(Ask::Next);
        }
        self.find.outcome = Some((self.moment(), replaced(ask, matches, tabs)));
    }
}

/// What a replace did.
fn replaced(ask: Ask, matches: usize, tabs: usize) -> String {
    let text = format!("Replaced {}", count(matches, "match", "matches"));
    if ask == Ask::ReplaceInTabs {
        format!("{text} in {}", count(tabs, "tab", "tabs"))
    } else {
        text
    }
}

/// The selection after a replace: right after the match that was replaced, or, when all were,
/// the caret at the same text as before.
fn after(edits: &[Edit], before: Selection, ask: Ask) -> Selection {
    let mut at = before.head;
    if ask == Ask::Replace {
        at = edits.first().map_or(at, |e| e.range.end);
    }
    let (mut added, mut taken) = (0, 0);
    for edit in edits.iter().take_while(|e| e.range.end <= at) {
        added += edit.text.chars().count();
        taken += edit.range.len();
    }
    Selection::caret(at + added - taken)
}
