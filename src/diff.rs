//! Finds what changed between two versions of a text, by lines, so the caret, the scroll
//! position and undo follow what another program did to a file.

use crate::doc::Edit;
use ropey::Rope;
use std::collections::HashMap;
use std::ops::Range;

/// More edits than this are joined, so a view can follow them one by one.
const MOST_EDITS: usize = 100;

/// Lines of the old text, and the lines of the new text in their place.
type Hunk = (Range<usize>, Range<usize>);

/// The edits that turn `old` into `new`, in ascending order.
pub fn edits(old: &Rope, new: &Rope) -> Vec<Edit> {
    let (old_text, new_text) = (old.to_string(), new.to_string());
    let a: Vec<&str> = old_text.split_inclusive('\n').collect();
    let b: Vec<&str> = new_text.split_inclusive('\n').collect();
    let hunks = hunks(&a, &b);
    let together = hunks.len().div_ceil(MOST_EDITS).max(1);
    hunks
        .chunks(together)
        .map(|group| {
            let (first, last) = (&group[0], &group[group.len() - 1]);
            let start = old.line_to_char(first.0.start);
            let end = old.line_to_char(last.0.end);
            Edit::new(start..end, b[first.1.start..last.1.end].concat())
        })
        .collect()
}

/// The places where the lines differ. Lines that are in both texts only once, in the same
/// order, hold the texts together, as in a patience diff.
fn hunks(a: &[&str], b: &[&str]) -> Vec<Hunk> {
    let mut hunks = Vec::new();
    let (mut from_a, mut from_b) = (0, 0);
    let anchors = in_order(&only_once(a, b));
    for (at_a, at_b) in anchors.into_iter().chain([(a.len(), b.len())]) {
        let (old, new) = (&a[from_a..at_a], &b[from_b..at_b]);
        let same_start = old.iter().zip(new).take_while(|(x, y)| x == y).count();
        let (old, new) = (&old[same_start..], &new[same_start..]);
        let same_end = old
            .iter()
            .rev()
            .zip(new.iter().rev())
            .take_while(|(x, y)| x == y)
            .count();
        let hunk = (
            from_a + same_start..at_a - same_end,
            from_b + same_start..at_b - same_end,
        );
        if !hunk.0.is_empty() || !hunk.1.is_empty() {
            hunks.push(hunk);
        }
        (from_a, from_b) = (at_a, at_b);
    }
    hunks
}

/// The places of the lines that each text has exactly once, in the order of the old text.
fn only_once(a: &[&str], b: &[&str]) -> Vec<(usize, usize)> {
    let mut seen: HashMap<&str, (usize, usize, usize, usize)> = HashMap::new();
    for (at, line) in a.iter().enumerate() {
        let entry = seen.entry(line).or_default();
        (entry.0, entry.1) = (entry.0 + 1, at);
    }
    for (at, line) in b.iter().enumerate() {
        if let Some(entry) = seen.get_mut(line) {
            (entry.2, entry.3) = (entry.2 + 1, at);
        }
    }
    let mut pairs: Vec<(usize, usize)> = seen
        .into_values()
        .filter(|(in_a, _, in_b, _)| (*in_a, *in_b) == (1, 1))
        .map(|(_, at_a, _, at_b)| (at_a, at_b))
        .collect();
    pairs.sort_unstable();
    pairs
}

/// The longest run of pairs that go up in the new text too.
fn in_order(pairs: &[(usize, usize)]) -> Vec<(usize, usize)> {
    // `ends[n]` is the pair with the lowest place that ends a run of n + 1 pairs.
    let mut ends: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = Vec::with_capacity(pairs.len());
    for (index, (_, at)) in pairs.iter().enumerate() {
        let run = ends.partition_point(|&end| pairs[end].1 < *at);
        before.push(run.checked_sub(1).map(|r| ends[r]));
        if run == ends.len() {
            ends.push(index);
        } else {
            ends[run] = index;
        }
    }
    let mut run: Vec<(usize, usize)> = std::iter::successors(ends.last().copied(), |&index| before[index])
        .map(|index| pairs[index])
        .collect();
    run.reverse();
    run
}
