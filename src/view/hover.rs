//! What shows while the pointer is over the text.

use super::View;
use crate::present::Action;
use eframe::egui::{self, Rect, Response, Ui};

impl View {
    /// Shows what a click under the pointer does.
    pub(super) fn hover(&self, ui: &Ui, area: Rect, response: Response) -> Response {
        let action = response.hover_pos().and_then(|pos| self.action_on(area, pos));
        let is_command = ui.input(|i| i.modifiers.command);
        match action {
            Some((_, Action::Check(_))) => response.on_hover_cursor(egui::CursorIcon::PointingHand),
            Some((_, Action::Open(address))) => {
                let cursor = if is_command {
                    egui::CursorIcon::PointingHand
                } else {
                    egui::CursorIcon::Text
                };
                let site =
                    hidden_site(address).map_or(String::new(), |site| format!("\nThis opens {}", readable(site)));
                let hint = format!("{}{site}\nCtrl+click to open", readable(address));
                response.on_hover_cursor(cursor).on_hover_text_at_pointer(hint)
            }
            None => response.on_hover_cursor(egui::CursorIcon::Text),
        }
    }
}

/// The site of a web address that starts with the name of a user, which can look like another
/// site, as in `https://bank.com@evil.org`.
fn hidden_site(address: &str) -> Option<&str> {
    let (scheme, rest) = address.split_once("://")?;
    let is_web = ["http", "https"].iter().any(|s| scheme.eq_ignore_ascii_case(s));
    // Browsers take any number of these signs for two.
    let whole = rest
        .trim_start_matches(['/', '\\'])
        .split(['/', '\\', '?', '#'])
        .next()?;
    let (_, site) = whole.rsplit_once('@')?;
    is_web.then_some(site)
}

/// The start of an address, with a sign for each character that does not show.
pub(super) fn readable(address: &str) -> String {
    let is_seen = |c: char| {
        !c.is_control()
            && !matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
    };
    let start: String = address
        .chars()
        .take(300)
        .map(|c| if is_seen(c) { c } else { '\u{FFFD}' })
        .collect();
    let is_cut = address.chars().nth(300).is_some();
    start + if is_cut { "…" } else { "" }
}
