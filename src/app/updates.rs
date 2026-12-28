//! The update check: started with the app when the user turned it on, the offer it shows, and
//! "Update now". The work is in `src/update`.

use super::App;
use super::files::Done;
use crate::update::{Download, Found, Outside};
use std::sync::Arc;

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
    /// Windows starts the setup, and may ask for admin rights first.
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

    /// Offers the update again.
    fn offer_again(&mut self) {
        self.state = match std::mem::take(&mut self.state) {
            State::Downloading(found) | State::Starting(found) => State::Offered(found),
            state => state,
        };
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

    pub(crate) fn update_now(&mut self) {
        let Some(outside) = self.updates.outside.clone() else {
            return;
        };
        let State::Offered(found) = &self.updates.state else {
            return;
        };
        let (found, Some(setup)) = (found.clone(), found.setup.clone()) else {
            return;
        };
        self.updates.state = State::Downloading(found);
        self.updates.download += 1;
        let id = self.updates.download;
        self.files
            .start(move |reply| reply.send(Done::Update(News::Downloaded(id, outside.download(&setup)))));
    }

    /// Stops waiting for the download. It ends on its own, and its file is deleted.
    pub(crate) fn cancel_download(&mut self) {
        self.updates.download += 1;
        self.updates.offer_again();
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
                self.updates.state = State::Nothing;
                self.tell("The installer is starting…", false);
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
            self.files.start(move |reply| {
                let started = outside.install(&download);
                if started.is_err() {
                    download.discard();
                }
                reply.send(Done::Update(News::Started(started)));
            });
        }
    }
}
