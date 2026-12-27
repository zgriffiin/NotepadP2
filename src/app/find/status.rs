//! What the panel for find and replace says about the search.

use crate::app::App;

/// A search that takes longer than this says so, in seconds.
pub(super) const PATIENCE: f64 = 0.3;

/// The most the question before a replace quotes of a text, in characters.
const QUOTED: usize = 80;

pub struct Status {
    pub text: String,
    pub is_problem: bool,
}

impl App {
    /// What to say about the search now.
    pub fn find_status(&self, now: f64) -> Option<Status> {
        let find = &self.find;
        if find.query.text.is_empty() {
            return None;
        }
        let say = |text: String| {
            Some(Status {
                text,
                is_problem: false,
            })
        };
        if let Some((_, text)) = find.outcome.as_ref().filter(|(of, _)| *of == self.moment()) {
            return say(text.clone());
        }
        if find.busy.as_ref().is_some_and(|busy| now - busy.since > PATIENCE) {
            return say("Searching…".into());
        }
        let found = match &find.here.as_ref()?.result {
            Ok(found) => found,
            Err(why) => {
                return Some(Status {
                    text: why.clone(),
                    is_problem: true,
                });
            }
        };
        if !find.all && self.tab().loading.is_some() {
            return say(format!(
                "{} is not open yet, so it was not searched",
                self.tab().title()
            ));
        }
        if !find.all {
            return say(counted(found.total, self.current()));
        }
        if find.list.query.text.is_empty() {
            return None;
        }
        let (total, tabs) = find.totals();
        let matches = counted(total, self.current_in_tabs());
        let matches = if total == 0 {
            matches
        } else {
            format!("{matches} in {}", count(tabs, "tab", "tabs"))
        };
        say(match self.unread("was not searched", "were not searched") {
            Some(unread) => format!("{matches}. {unread}"),
            None => matches,
        })
    }

    /// Says how many tabs have no text yet, because their file is being read or cannot be.
    pub(super) fn unread(&self, one: &str, many: &str) -> Option<String> {
        let unread = self.tabs.iter().filter(|tab| tab.loading.is_some()).count();
        let (one, many) = (
            format!("tab that is not open yet {one}"),
            format!("tabs that are not open yet {many}"),
        );
        (unread > 0).then(|| count(unread, &one, &many))
    }

    /// The number of the match that is selected, from 0.
    pub(super) fn current(&self) -> Option<usize> {
        let found = self.find.found().filter(|_| self.here_is_fresh())?;
        let selected = self.tab().doc.selection().range();
        let at = found.kept.binary_search_by_key(&selected.start, |r| r.start).ok()?;
        (found.kept[at] == selected).then_some(found.first + at)
    }

    /// The number of the match that is selected among those of all tabs, from 0.
    fn current_in_tabs(&self) -> Option<usize> {
        let current = self.current().filter(|_| self.list_is_fresh())?;
        let before = self.find.listed().take_while(|t| t.tab() != self.tab().id);
        Some(before.map(|t| t.total).sum::<usize>() + current)
    }

    /// Which of the listed matches of the tab in view is selected.
    pub fn chosen_hit(&self) -> Option<usize> {
        let selected = self.tab().doc.selection().range();
        let hits = &self.find.listed().find(|t| t.tab() == self.tab().id)?.hits;
        let at = hits.binary_search_by_key(&selected.start, |h| h.range.start).ok()?;
        (hits[at].range == selected).then_some(at)
    }

    /// True when the text has more matches than are marked.
    pub fn some_unmarked(&self) -> bool {
        let found = self.find.found();
        !self.find.query.text.is_empty() && found.is_some_and(|f| f.total > f.kept.len())
    }

    /// What a replace in all tabs does, for the question before it.
    pub fn replace_question(&self) -> String {
        let (query, with) = (&self.find.query, &self.find.with);
        let any_case = if query.case {
            ""
        } else {
            ", in capital or small letters,"
        };
        let becomes = if with.is_empty() {
            "is deleted".into()
        } else {
            format!("becomes “{}”", short(with))
        };
        let left = match self.replaceable().2 {
            0 => String::new(),
            left => format!(
                " Matches in {} are not replaced.",
                count(left, "read-only tab", "read-only tabs")
            ),
        };
        let unread = self.unread("is not searched", "are not searched");
        let unread = unread.map_or(String::new(), |unread| format!(" {unread}."));
        format!(
            "Every match of “{}”{any_case} {becomes}.{left}{unread}",
            short(&query.text)
        )
    }
}

/// The text, or the start of one that is too long for a sentence.
fn short(text: &str) -> String {
    match text.char_indices().nth(QUOTED) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

fn counted(total: usize, current: Option<usize>) -> String {
    match (total, current) {
        (0, _) => "No matches".into(),
        (total, Some(at)) => format!("{} of {}", number(at + 1), number(total)),
        (total, None) => count(total, "match", "matches"),
    }
}

pub fn count(count: usize, one: &str, many: &str) -> String {
    format!("{} {}", number(count), if count == 1 { one } else { many })
}

/// A number with commas between the thousands.
pub fn number(number: usize) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}
