//! What the text at the caret looks like, and what changes it.

use super::View;
use super::laid::Laid;
use crate::doc::Document;
use crate::present::{Format, Link};

impl View {
    /// Changes how the selected text looks, where the presenter can.
    pub fn format(&mut self, doc: &mut Document, format: Format) {
        if !doc.read_only {
            self.presenter.format(doc, format);
            self.reveal = true;
        }
    }

    /// True when the selected text, or the text typed next, looks like this.
    pub fn is_on(&self, doc: &Document, format: &Format) -> bool {
        self.presenter.is_on(doc, format)
    }

    /// The link at the caret, or the selected text to make one of; `None` where there cannot be
    /// a link.
    pub fn link(&mut self, doc: &Document) -> Option<Link> {
        self.presenter.link(doc)
    }

    /// The address of the link at the caret, when that is in view.
    pub fn address_at_caret(&self, doc: &Document) -> Option<String> {
        let (laid, at) = self.laid_at_caret(doc)?;
        laid.address(at).map(str::to_owned)
    }

    /// True when the caret is in an item with a check box, or items may be selected.
    pub fn has_check(&self, doc: &Document) -> bool {
        !doc.selection().is_empty() || self.laid_at_caret(doc).is_some_and(|(laid, _)| laid.has_check())
    }

    /// The piece with the caret, when it is in view, and the place of the caret in it.
    fn laid_at_caret(&self, doc: &Document) -> Option<(&Laid, usize)> {
        let head = doc.selection().head;
        let at = self.index.at_char(head);
        let laid = self.index.piece(at).laid.as_ref()?;
        Some((laid, head.checked_sub(at.start)?))
    }
}
