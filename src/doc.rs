//! The text of one tab: its content, selection, and undo history. Positions are counted in
//! characters from the start of the text. Lines end with "\n".
//!
//! Every change goes through `Document::apply`, so undo, the view and "unsaved changes" always
//! agree about what happened.

use crate::encoding::Format;
use ropey::Rope;
use std::collections::VecDeque;
use std::ops::Range;
use std::time::{Duration, Instant};

/// Typing that pauses longer than this starts a new undo step.
const TYPING_PAUSE: Duration = Duration::from_secs(2);
/// How much text that other programs replaced is kept for undo, in bytes.
const REPLACED_KEPT: usize = 64 << 20;
/// How many changes a view can catch up on one by one. Past that, it starts over.
const CHANGES_KEPT: usize = 256;

/// Replaces `range` with `text`.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub range: Range<usize>,
    pub text: String,
}

impl Edit {
    pub fn new(range: Range<usize>, text: impl Into<String>) -> Self {
        Self {
            range,
            text: text.into(),
        }
    }
}

/// One replacement that happened, for views that follow the text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    pub start: usize,
    pub removed: usize,
    pub inserted: usize,
}

impl Change {
    /// Where the character at `at` is after this change.
    pub fn moved(&self, at: usize) -> usize {
        if at <= self.start {
            at
        } else if at < self.start + self.removed {
            // Inside what was replaced: as far into what came in its place.
            self.start + (at - self.start).min(self.inserted)
        } else {
            at - self.removed + self.inserted
        }
    }
}

/// The selected text, from where it was started (`anchor`) to the caret (`head`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    pub fn caret(at: usize) -> Self {
        Self { anchor: at, head: at }
    }

    pub fn new(anchor: usize, head: usize) -> Self {
        Self { anchor, head }
    }

    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
}

/// What an edit is, which decides whether it joins the undo step before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Typing,
    Deleting,
    /// Always an undo step of its own.
    Whole,
}

struct Step {
    edits: Vec<Edit>,
    inverse: Vec<Edit>,
    selection_before: Selection,
    selection_after: Selection,
    /// The state of the text before and after, to tell whether it matches the saved file.
    state_before: u64,
    state_after: u64,
    kind: Kind,
    at: Instant,
    /// How the file stored the text before and after, when another program changed that too.
    formats: Option<(Format, Format)>,
    /// It is undone and redone together with the step before it.
    goes_on: bool,
}

impl Step {
    fn size(&self) -> usize {
        self.edits.iter().chain(&self.inverse).map(|e| e.text.len()).sum()
    }
}

pub struct Document {
    text: Rope,
    selection: Selection,
    undo: Vec<Step>,
    redo: Vec<Step>,
    state: u64,
    next_state: u64,
    saved_state: u64,
    version: u64,
    changes: VecDeque<Change>,
    /// How a save stores the text.
    pub format: Format,
    /// The text cannot be edited, because a save could not write it back as it was.
    pub read_only: bool,
}

impl Document {
    /// A document whose text counts as saved.
    pub fn new(text: &str) -> Self {
        Self::from_rope(Rope::from_str(text))
    }

    pub fn from_rope(text: Rope) -> Self {
        Self {
            text,
            selection: Selection::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            state: 0,
            next_state: 1,
            saved_state: 0,
            version: 0,
            changes: VecDeque::new(),
            format: Format::default(),
            read_only: false,
        }
    }

    pub fn text(&self) -> &Rope {
        &self.text
    }

    pub fn len(&self) -> usize {
        self.text.len_chars()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn slice(&self, range: Range<usize>) -> String {
        self.text.slice(range).to_string()
    }

    pub fn selection(&self) -> Selection {
        self.selection
    }

    pub fn select(&mut self, selection: Selection) {
        self.selection = Selection::new(self.stop(selection.anchor), self.stop(selection.head));
        // Text typed after the caret moved is a new undo step.
        if let Some(step) = self.undo.last_mut()
            && step.selection_after != self.selection
        {
            step.kind = Kind::Whole;
        }
    }

    /// A place for the caret at or before `at`: within the text, and not inside a line end of
    /// two characters, which a text with several kinds of line ends has.
    fn stop(&self, at: usize) -> usize {
        let at = at.min(self.len());
        let char = |at: usize| self.text.get_char(at);
        let inside = at > 0 && char(at) == Some('\n') && char(at - 1) == Some('\r');
        at - usize::from(inside)
    }

    pub fn is_modified(&self) -> bool {
        self.state != self.saved_state
    }

    /// The state of the text, to pass to `mark_saved` when a save of that state succeeds.
    pub fn state(&self) -> u64 {
        self.state
    }

    pub fn mark_saved(&mut self, state: u64) {
        self.saved_state = state;
    }

    /// Makes the text count as different from the saved file, as for a restored tab.
    pub fn mark_modified(&mut self) {
        self.saved_state = u64::MAX;
    }

    /// Goes up with every change of the text.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// The changes since `version`, oldest first, or `None` when they are no longer known.
    pub fn changes_since(&self, version: u64) -> Option<impl Iterator<Item = &Change>> {
        let missed = usize::try_from(self.version - version).ok()?;
        let skip = self.changes.len().checked_sub(missed)?;
        Some(self.changes.iter().skip(skip))
    }

    /// Makes `edits` as one undo step, then selects `after`. The edits are in the positions of
    /// the text before any of them, in ascending order, and do not overlap.
    pub fn apply(&mut self, edits: Vec<Edit>, after: Selection, kind: Kind) {
        if self.read_only {
            return;
        }
        if edits.is_empty() {
            return self.select(after);
        }
        debug_assert!(edits.windows(2).all(|w| w[0].range.end <= w[1].range.start));
        self.redo.clear();
        let selection_before = self.selection;
        let inverse = self.replace(&edits);
        self.selection = Selection::new(after.anchor.min(self.len()), after.head.min(self.len()));
        let state_before = self.state;
        self.state = self.next_state;
        self.next_state += 1;
        let step = Step {
            edits,
            inverse,
            selection_before,
            selection_after: self.selection,
            state_before,
            state_after: self.state,
            kind,
            at: Instant::now(),
            formats: None,
            goes_on: false,
        };
        // A saved state keeps its own step, so undo can come back to it.
        let joined = state_before != self.saved_state && self.undo.last_mut().is_some_and(|last| join(last, &step));
        if !joined {
            self.undo.push(step);
        }
    }

    /// Follows a change that another program made to the file, after which the text counts as
    /// saved. The same text stays selected, and undo brings the old text back, with the way it
    /// was stored. Text added at the end of a file without changes here, as to a log, is not a
    /// step to undo.
    pub fn follow_file(&mut self, edits: Vec<Edit>, format: Format) {
        let end = self.len();
        if let [edit] = edits.as_slice()
            && edit.range == (end..end)
            && format == self.format
            && !self.is_modified()
        {
            self.replace(&edits);
        } else if !edits.is_empty() {
            let mut after = self.selection;
            for edit in edits.iter().rev() {
                let change = Change {
                    start: edit.range.start,
                    removed: edit.range.len(),
                    inserted: edit.text.chars().count(),
                };
                after = Selection::new(change.moved(after.anchor), change.moved(after.head));
            }
            let read_only = std::mem::take(&mut self.read_only);
            self.apply(edits, after, Kind::Whole);
            self.read_only = read_only;
            self.select(self.selection);
            if let Some(step) = self.undo.last_mut() {
                step.formats = (format != self.format).then_some((self.format, format));
            }
            self.forget_old_steps();
        }
        if self.read_only {
            // What could not be read as text must not come back as text that can be saved.
            self.undo.clear();
            self.redo.clear();
        }
        self.format = format;
        self.saved_state = self.state;
    }

    /// A program that writes a large file again and again would use up the memory.
    fn forget_old_steps(&mut self) {
        let mut size = 0;
        let kept = self.undo.iter().rev().take_while(|step| {
            size += step.size();
            size <= REPLACED_KEPT
        });
        let kept = kept.count().max(1);
        self.undo.drain(..self.undo.len().saturating_sub(kept));
    }

    pub fn can_undo(&self) -> bool {
        !self.read_only && !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.read_only && !self.redo.is_empty()
    }

    /// How many steps can be undone.
    pub fn steps(&self) -> usize {
        self.undo.len()
    }

    /// Makes one step of those after the first `before`.
    pub fn join_steps(&mut self, before: usize) {
        for step in self.undo.iter_mut().skip(before + 1) {
            step.goes_on = true;
        }
    }

    pub fn undo(&mut self) {
        while let Some(mut step) = self.undo.pop() {
            self.replace(&step.inverse);
            self.selection = step.selection_before;
            self.state = step.state_before;
            if let Some((before, after)) = &mut step.formats {
                // It may have changed since, without a change of the text.
                *after = std::mem::replace(&mut self.format, *before);
            }
            self.redo.push(step);
            if !self.redo.last().is_some_and(|step| step.goes_on) {
                break;
            }
        }
    }

    pub fn redo(&mut self) {
        while let Some(mut step) = self.redo.pop() {
            self.replace(&step.edits);
            self.selection = step.selection_after;
            self.state = step.state_after;
            if let Some((before, after)) = &mut step.formats {
                *before = std::mem::replace(&mut self.format, *after);
            }
            self.undo.push(step);
            if !self.redo.last().is_some_and(|step| step.goes_on) {
                break;
            }
        }
    }

    /// Makes the edits, last one first so the positions of the others stay right, and returns
    /// the edits that take them back.
    fn replace(&mut self, edits: &[Edit]) -> Vec<Edit> {
        let mut inverse = Vec::with_capacity(edits.len());
        for edit in edits.iter().rev() {
            let removed = self.slice(edit.range.clone());
            self.text.remove(edit.range.clone());
            self.text.insert(edit.range.start, &edit.text);
            let inserted = edit.text.chars().count();
            self.note(Change {
                start: edit.range.start,
                removed: edit.range.len(),
                inserted,
            });
            inverse.push((edit.range.clone(), inserted, removed));
        }
        // From here on the positions are those of the new text, in ascending order.
        let (mut added, mut taken) = (0, 0);
        inverse
            .into_iter()
            .rev()
            .map(|(range, inserted, removed)| {
                let start = range.start + added - taken;
                added += inserted;
                taken += range.len();
                Edit::new(start..start + inserted, removed)
            })
            .collect()
    }

    fn note(&mut self, change: Change) {
        self.version += 1;
        self.changes.push_back(change);
        if self.changes.len() > CHANGES_KEPT {
            self.changes.pop_front();
        }
    }
}

/// Adds `step` to `last` when both are the same run of typing or deleting.
fn join(last: &mut Step, step: &Step) -> bool {
    let same_run = last.kind == step.kind
        && step.kind != Kind::Whole
        && step.at.duration_since(last.at) < TYPING_PAUSE
        && last.edits.len() == 1
        && step.edits.len() == 1;
    if !same_run {
        return false;
    }
    let (old, new) = (&mut last.edits[0], &step.edits[0]);
    let (old_inverse, new_inverse) = (&mut last.inverse[0], &step.inverse[0]);
    match step.kind {
        Kind::Typing => {
            let follows = new.range.is_empty() && new.range.start == old_inverse.range.end;
            let new_word = old.text.ends_with(char::is_whitespace) && !new.text.starts_with(char::is_whitespace);
            if !follows || new_word || new.text.contains('\n') {
                return false;
            }
            old.text.push_str(&new.text);
            old_inverse.range.end = new_inverse.range.end;
        }
        // A deletion that also writes something, as in formatted text, is a step of its own.
        Kind::Deleting if !old.text.is_empty() || !new.text.is_empty() => return false,
        Kind::Deleting if new.range.end == old.range.start => {
            old.range.start = new.range.start;
            old_inverse.range = new.range.start..new.range.start;
            old_inverse.text.insert_str(0, &new_inverse.text);
        }
        Kind::Deleting if new.range.start == old.range.start => {
            old.range.end += new.range.len();
            old_inverse.text.push_str(&new_inverse.text);
        }
        _ => return false,
    }
    last.selection_after = step.selection_after;
    last.state_after = step.state_after;
    last.at = step.at;
    true
}
