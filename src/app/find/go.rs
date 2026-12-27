//! Going from match to match, in the tab in view or over all tabs.

use super::Ask;
use crate::app::App;
use crate::doc::Selection;
use std::ops::Range;

impl App {
    /// Goes to a match in the tab in view. When it is not among those that are kept, a search
    /// around it comes first.
    pub(super) fn go(&mut self, ask: Ask) {
        let tab = self.tab();
        let (id, selection, end) = (tab.id, tab.doc.selection(), tab.doc.len());
        let range = selection.range();
        let from = match ask {
            Ask::First => 0,
            Ask::Last => end + 1,
            Ask::Nearest if self.find.went == Some((id, selection)) => self.find.origin,
            _ => range.start,
        };
        let Some(found) = self.find.found().filter(|found| found.total > 0) else {
            return;
        };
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

    /// Goes to the next or previous match over all tabs: in this tab until its last or first one,
    /// and then in the next or previous tab that has any.
    pub(super) fn go_in_tabs(&mut self, ask: Ask) {
        let selected = self.tab().doc.selection().range();
        if let Some(found) = self.find.found().filter(|found| found.total > 0) {
            let at = found.kept.partition_point(|r| r.start < selected.start);
            let on = found.kept.get(at).is_some_and(|r| *r == selected);
            let number = found.first + at;
            let is_end = match ask {
                Ask::Previous => number == 0,
                _ => number + usize::from(on) == found.total,
            };
            if !is_end || !found.covers(selected.start) {
                return self.go(ask);
            }
        }
        let (tabs, back) = (self.tabs.len(), ask == Ask::Previous);
        let beside = |step| (self.active + if back { tabs - step } else { step }) % tabs;
        let ids = (1..=tabs).map(|step| self.tabs[beside(step)].id);
        let has_any = |id: &u64| self.find.listed().any(|tab| tab.tab() == *id);
        if let Some(id) = ids.into_iter().find(has_any) {
            self.activate(id);
            self.find.tab = id;
            self.find.asks.push_front(if back { Ask::Last } else { Ask::First });
        }
    }

    /// Shows a match and selects it.
    pub fn go_to(&mut self, id: u64, range: Range<usize>) {
        self.activate(id);
        self.find.tab = id;
        let tab = self.tab_mut();
        tab.doc.select(Selection::new(range.start, range.end));
        tab.view.reveal_caret();
        let selection = tab.doc.selection();
        self.find.went = Some((id, selection));
    }
}
