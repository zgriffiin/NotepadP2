//! The update check: started with the app when the user turned it on, the offer it shows, and
//! "Update now". The work is in `src/update`.

use super::App;
use super::files::Done;
use crate::commands::{BASE, Command};
use crate::update::{Download, Found, Outside};
use std::sync::Arc;

pub const COMMANDS: &[Command] = &[Command {
    name: "Update NotepadP2",
    words: "new version upgrade install",
    when: |app| matches!(app.updates.state, State::Offered(_)),
    run: |app, _| app.update_now(),
    ..BASE
}];

#[derive(Default)]
pub struct Updates {
    /// `None` in tests, so none of them connects.
    outside: Option<Arc<Outside>>,
    pub(crate) state: State,
    is_checking: bool,
    /// Counts the downloads, so the end of one that was cancelled is told apart.
    download: u64,
}

#[derive(Default)]
pub(crate) enum State {
    #[default]
    Nothing,
    Offered(Found),
    Downloading(Found),
    /// Downloaded and checked. It starts when nothing prints, because the setup waits for that
    /// only a short time.
    Ready(Found, Download),
    /// Windows starts the setup.
    Starting(Found),
}

/// What a thread found out or finished.
pub(super) enum News {
    Checked(Option<Found>),
    Downloaded(u64, Result<Download, String>),
    Started(Result<(), String>),
}

impl Updates {
    /// Takes the offer away until the next start.
    pub(crate) fn dismiss(&mut self) {
        if matches!(self.state, State::Offered(_)) {
            self.state = State::Nothing;
        }
    }

    /// Offers the update again. A setup that was ready is given back.
    fn offer_again(&mut self) -> Option<Download> {
        let (state, download) = match std::mem::take(&mut self.state) {
            State::Downloading(found) | State::Starting(found) => (State::Offered(found), None),
            State::Ready(found, download) => (State::Offered(found), Some(download)),
            state => (state, None),
        };
        self.state = state;
        download
    }

    /// True after "Update now", until the setup has started.
    pub(crate) fn is_working(&self) -> bool {
        !matches!(self.state, State::Nothing | State::Offered(_))
    }
}

impl App {
    /// Looks for a newer version, when the user turned that on.
    #[must_use]
    pub fn with_updates(mut self, outside: Outside) -> Self {
        let outside = Arc::new(outside);
        self.updates.outside = Some(Arc::clone(&outside));
        self.updates.is_checking = self.settings.update_check;
        if self.updates.is_checking {
            self.files
                .start(move |reply| reply.send(Done::Update(News::Checked(outside.check()))));
        }
        self
    }

    pub fn is_checking_for_updates(&self) -> bool {
        self.updates.is_checking
    }

    /// Downloads the setup, or shows the release page when there is none for this copy.
    pub(crate) fn update_now(&mut self) {
        let Some(outside) = self.updates.outside.clone() else {
            return;
        };
        let State::Offered(found) = &self.updates.state else {
            return;
        };
        let (found, Some(setup)) = (found.clone(), found.setup.clone()) else {
            return self.open_release_page();
        };
        self.updates.state = State::Downloading(found);
        self.updates.download += 1;
        let id = self.updates.download;
        self.files
            .start(move |reply| reply.send(Done::Update(News::Downloaded(id, outside.download(&setup)))));
    }

    pub(crate) fn open_release_page(&mut self) {
        if let State::Offered(found) = &self.updates.state {
            let page = found.page.clone();
            self.open_link(&page);
        }
    }

    /// Stops the update before the setup starts. A download ends on its own, and its file is
    /// deleted.
    pub(crate) fn cancel_update(&mut self) {
        self.updates.download += 1;
        if let Some(download) = self.updates.offer_again() {
            self.files.start(|_| download.discard());
        }
    }

    pub(super) fn take_update_news(&mut self, news: News) {
        match news {
            News::Checked(found) => {
                self.updates.is_checking = false;
                // The user may have turned it off meanwhile.
                if let Some(found) = found.filter(|_| self.settings.update_check) {
                    self.updates.state = State::Offered(found);
                }
            }
            News::Downloaded(id, Ok(download)) => match std::mem::take(&mut self.updates.state) {
                State::Downloading(found) if id == self.updates.download => {
                    self.updates.state = State::Ready(found, download);
                }
                state => {
                    self.updates.state = state;
                    self.files.start(|_| download.discard());
                }
            },
            News::Downloaded(id, Err(why)) => {
                if id == self.updates.download {
                    self.updates.offer_again();
                    self.tell(format!("Couldn't download the update. {why}"), true);
                }
            }
            News::Started(Ok(())) => {
                // The setup closes this window soon, unless the user refuses it admin rights.
                self.updates.offer_again();
                self.tell("The installer closes NotepadP2 and opens the new version.", false);
            }
            News::Started(Err(why)) => {
                self.updates.offer_again();
                self.tell(format!("Couldn't start the update. {why}"), true);
            }
        }
    }

    /// Starts the setup that is ready. It closes the app, which keeps all text.
    pub(crate) fn start_ready_update(&mut self) {
        if self.is_printing() || !matches!(self.updates.state, State::Ready(..)) {
            return;
        }
        let Some(outside) = self.updates.outside.clone() else {
            return;
        };
        if let State::Ready(found, download) = std::mem::take(&mut self.updates.state) {
            self.updates.state = State::Starting(found);
            let keeps_text = self.keeps_text();
            self.files.start(move |reply| {
                let started = outside.install(&download, keeps_text);
                if started.is_err() {
                    download.discard();
                }
                reply.send(Done::Update(News::Started(started)));
            });
        }
    }
}
