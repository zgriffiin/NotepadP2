//! Making edits in a text: all of them, with what takes them back.

use super::{Change, Edit};
use ropey::Rope;
use ropey::str_utils::char_to_byte_idx;

/// Past this many edits at once, writing the text anew is faster than one edit after another.
const MANY_EDITS: usize = 2000;

/// Edits that are made already, in a copy of the text. A thread can do that for very many.
pub struct Made {
    pub(super) text: Rope,
    pub(super) edits: Vec<Edit>,
    pub(super) inverse: Vec<Edit>,
    pub(super) changes: Vec<Change>,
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
pub(super) fn make(text: &mut Rope, edits: &[Edit]) -> (Vec<Edit>, Vec<Change>) {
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
