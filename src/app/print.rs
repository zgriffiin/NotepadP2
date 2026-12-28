//! Printing the tab in view: the dialog, and what the user hears of the job. The work is in
//! `src/print`.

use super::App;
use super::files::Done;
use crate::commands::{BASE, CTRL, Command, Menu, key};
use crate::present::Kind;
use crate::print::{self, Dialog, Job, NotStarted, Request, Running};
use eframe::egui::Key;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::panic::{AssertUnwindSafe, catch_unwind};

pub const COMMANDS: &[Command] = &[Command {
    name: "Print…",
    keys: &[key(CTRL, Key::P)],
    words: "printer paper pdf",
    when: |app| !app.tab().doc.is_empty() && app.tab().loading.is_none(),
    menu: Menu::Text,
    run: |app, _| app.print(),
    ..BASE
}];

pub(super) struct Printing {
    dialog: Dialog,
    /// The window, which owns the dialog (an `HWND`); 0 in tests.
    owner: isize,
    /// How many jobs run.
    jobs: usize,
}

impl Printing {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self {
            dialog: Box::new(print::ask),
            owner: match cc.window_handle().map(|handle| handle.as_raw()) {
                Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
                _ => 0,
            },
            jobs: 0,
        }
    }
}

impl App {
    /// Puts `dialog` in place of the print dialog, so a test never opens it or reaches a printer.
    pub fn set_print_dialog(&mut self, dialog: Dialog) {
        self.printing.dialog = dialog;
    }

    pub fn is_printing(&self) -> bool {
        self.printing.jobs > 0
    }

    /// Asks how to print the tab in view, and starts the job.
    fn print(&mut self) {
        let tab = self.tab();
        let name = tab.title();
        let selection = Some(tab.doc.selection().range()).filter(|range| !range.is_empty());
        let request = Request {
            has_selection: selection.is_some(),
            owner: self.printing.owner,
        };
        let mut choice = match (self.printing.dialog)(&request) {
            Ok(Some(choice)) => choice,
            Ok(None) => return,
            Err(why) => return self.not_printed(&name, &why),
        };
        match choice.printer.begin(&name) {
            Ok(()) => {}
            Err(NotStarted::Cancelled) => return,
            Err(NotStarted::Failed(why)) => return self.not_printed(&name, &why),
        }
        let tab = self.tab();
        let job = Job {
            name: name.clone(),
            footer: self.settings.print_footer,
            text: tab.doc.text().clone(),
            kind: if tab.is_formatted() {
                Kind::Markdown
            } else {
                Kind::Plain
            },
            selection,
            choice,
            running: Running::start(),
        };
        self.tell(format!("Printing {name}…"), false);
        self.printing.jobs += 1;
        self.files.start(move |reply| {
            // Without an answer, the user would wait for pages that never come.
            let result = catch_unwind(AssertUnwindSafe(|| print::print(job)));
            let result = result.unwrap_or_else(|_| Err("Something went wrong in NotepadP2.".into()));
            reply.send(Done::Printed(name, result));
        });
    }

    pub(super) fn printed(&mut self, name: &str, result: Result<usize, String>) {
        self.printing.jobs -= 1;
        match result {
            // A message that waits for an answer stays.
            Ok(_) if self.message.as_ref().is_some_and(super::Message::can_dismiss) => {}
            Ok(1) => self.tell(format!("Sent {name} to the printer: 1 page."), false),
            Ok(pages) => self.tell(format!("Sent {name} to the printer: {pages} pages."), false),
            Err(why) => self.not_printed(name, &why),
        }
    }

    fn not_printed(&mut self, name: &str, why: &str) {
        self.tell(format!("Couldn't print {name}. {why}"), true);
    }
}
