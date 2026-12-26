//! The text of one tab: its content, selection, and undo history. Positions are counted in
//! characters from the start of the text. Lines end with "\n".
//!
//! Every change goes through `Document::apply`, so undo, the view and "unsaved changes" always
//! agree about what happened.

use ropey::Rope;
use ropey::str_utils::char_to_byte_idx;
use std::collections::VecDeque;
use std::ops::Range;
use std::time::{Duration, Instant};

/// Typing that pauses longer than this starts a new undo step.
const TYPING_PAUSE: Duration = Duration::from_secs(2);
/// How many changes are kept for views to catch up on, besides those of the last step.
const CHANGES_KEPT: usize = 256;
/// Past this many edits at once, writing the text anew is faster than one edit after another.
const MANY_EDITS: usize = 2000;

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
        } else {
            at.saturating_sub(self.removed).max(self.start) + self.inserted
        }
    }

    /// One change that covers this one and the one after it.
    pub fn and(self, next: Self) -> Self {
        let start = self.start.min(next.start);
        // Where both end in the text between the two changes.
        let end = (self.start + self.inserted).max(next.start + next.removed);
        Self {
            start,
            removed: end - start + self.removed - self.inserted,
            inserted: end - start + next.inserted - next.removed,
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
}

impl Document {
    /// A document whose text counts as saved.
    pub fn new(text: &str) -> Self {
        Self {
            text: Rope::from_str(text),
            selection: Selection::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            state: 0,
            next_state: 1,
            saved_state: 0,
            version: 0,
            changes: VecDeque::new(),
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
        let end = self.len();
        self.selection = Selection::new(selection.anchor.min(end), selection.head.min(end));
        // Text typed after the caret moved is a new undo step.
        if let Some(step) = self.undo.last_mut()
            && step.selection_after != self.selection
        {
            step.kind = Kind::Whole;
        }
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
        if edits.is_empty() {
            return self.select(after);
        }
        let made = Made::new(std::mem::take(&mut self.text), edits);
        self.put(made, after, kind);
    }

    /// As `apply`, for edits that were made in a copy of the text as it is now.
    pub fn put(&mut self, made: Made, after: Selection, kind: Kind) {
        self.redo.clear();
        let selection_before = self.selection;
        self.text = made.text;
        self.note(made.changes);
        self.selection = Selection::new(after.anchor.min(self.len()), after.head.min(self.len()));
        let state_before = self.state;
        self.state = self.next_state;
        self.next_state += 1;
        let step = Step {
            edits: made.edits,
            inverse: made.inverse,
            selection_before,
            selection_after: self.selection,
            state_before,
            state_after: self.state,
            kind,
            at: Instant::now(),
        };
        // A saved state keeps its own step, so undo can come back to it.
        let joined = state_before != self.saved_state && self.undo.last_mut().is_some_and(|last| join(last, &step));
        if !joined {
            self.undo.push(step);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(step) = self.undo.pop() {
            self.replace(&step.inverse);
            self.selection = step.selection_before;
            self.state = step.state_before;
            self.redo.push(step);
        }
    }

    pub fn redo(&mut self) {
        if let Some(step) = self.redo.pop() {
            self.replace(&step.edits);
            self.selection = step.selection_after;
            self.state = step.state_after;
            self.undo.push(step);
        }
    }

    /// Makes the edits of an undo or a redo.
    fn replace(&mut self, edits: &[Edit]) {
        let (_, changes) = make(&mut self.text, edits);
        self.note(changes);
    }

    fn note(&mut self, changes: Vec<Change>) {
        self.version += changes.len() as u64;
        if changes.len() >= CHANGES_KEPT {
            self.changes = changes.into();
            return;
        }
        self.changes.extend(changes);
        let too_many = self.changes.len().saturating_sub(CHANGES_KEPT);
        self.changes.drain(..too_many);
    }
}

/// Edits that are made already, in a copy of the text. A thread can do that for very many.
pub struct Made {
    text: Rope,
    edits: Vec<Edit>,
    inverse: Vec<Edit>,
    changes: Vec<Change>,
}

impl Made {
    /// The edits are as `Document::apply` wants them.
    pub fn new(mut text: Rope, edits: Vec<Edit>) -> Self {
        debug_assert!(edits.windows(2).all(|w| w[0].range.end <= w[1].range.start));
        let (inverse, changes) = make(&mut text, &edits);
        Self {
            text,
            edits,
            inverse,
            changes,
        }
    }

    pub fn edits(&self) -> &[Edit] {
        &self.edits
    }

    /// Where the position `at` is after the edits.
    pub fn moved(&self, at: usize) -> usize {
        match self.edits.partition_point(|e| e.range.end <= at) {
            0 => at,
            before => at - self.edits[before - 1].range.end + self.inverse[before - 1].range.end,
        }
    }
}

/// Makes the edits in `text`. Returns the edits that take them back, and the changes for views.
fn make(text: &mut Rope, edits: &[Edit]) -> (Vec<Edit>, Vec<Change>) {
    let removed = if edits.len() > MANY_EDITS {
        write_anew(text, edits)
    } else {
        edit_in_place(text, edits)
    };
    let mut changes = Vec::with_capacity(edits.len());
    let mut inverse = Vec::with_capacity(edits.len());
    let (mut added, mut taken) = (0, 0);
    for (edit, removed) in edits.iter().zip(removed) {
        let inserted = edit.text.chars().count();
        changes.push(Change {
            start: edit.range.start,
            removed: edit.range.len(),
            inserted,
        });
        let start = edit.range.start + added - taken;
        added += inserted;
        taken += edit.range.len();
        inverse.push(Edit::new(start..start + inserted, removed));
    }
    // The last one counts as first, so each is in the positions of the text it changed.
    changes.reverse();
    (inverse, changes)
}

/// Makes the edits and returns the texts they took away. The last one goes first, so the
/// positions of the others stay right.
fn edit_in_place(text: &mut Rope, edits: &[Edit]) -> Vec<String> {
    let mut removed = Vec::with_capacity(edits.len());
    for edit in edits.iter().rev() {
        removed.push(text.slice(edit.range.clone()).to_string());
        text.remove(edit.range.clone());
        text.insert(edit.range.start, &edit.text);
    }
    removed.reverse();
    removed
}

/// As `edit_in_place`, for very many edits.
fn write_anew(text: &mut Rope, edits: &[Edit]) -> Vec<String> {
    let old = text.to_string();
    let mut new = String::with_capacity(old.len());
    let mut removed = Vec::with_capacity(edits.len());
    // How far the old text is copied, in bytes and in characters.
    let (mut byte, mut char) = (0, 0);
    for edit in edits {
        let start = byte + char_to_byte_idx(&old[byte..], edit.range.start - char);
        let end = start + char_to_byte_idx(&old[start..], edit.range.len());
        new.push_str(&old[byte..start]);
        new.push_str(&edit.text);
        removed.push(old[start..end].to_owned());
        (byte, char) = (end, edit.range.end);
    }
    new.push_str(&old[byte..]);
    *text = Rope::from_str(&new);
    removed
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
