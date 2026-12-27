//! Printing: the print dialog, and a job that lays out the pages and sends them to the printer.
//!
//! The dialog runs on the UI thread, like the open and save dialogs, and so does the start of
//! the job, because some drivers ask then where to save the output. Everything else runs on a
//! thread. It shows the text page by page with the presenters of the window, in an egui context
//! of its own (`sheets.rs`), and draws what comes out onto the printer as text and lines
//! (`gdi.rs`), so print stays sharp and a PDF can be searched. A page is only kept until it is
//! sent, so the length of the text does not matter.

mod devmode;
mod gdi;
mod page;
mod sheets;
mod win;

pub use gdi::GdiPrinter;
pub use page::{Ink, Page, Text};
pub use win::ask;

use crate::present::Kind;
use crate::settings::PrintFooter;
use eframe::egui::Rect;
use ropey::Rope;
use sheets::{Foot, Sheets};
use std::ops::{Range, RangeInclusive};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// How long NotepadP2 waits for the next page after its window closed. A printer that takes longer
/// does not answer any more.
const LONGEST: Duration = Duration::from_secs(300);

/// Which pages the user chose in the dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Which {
    All,
    /// Only the selected text.
    Selection,
    /// Pages by their numbers, from 1. They print in the order of the text.
    Pages(Vec<RangeInclusive<usize>>),
}

/// What the dialog needs to know.
pub struct Request {
    pub has_selection: bool,
    /// The window, which owns the dialog (an `HWND`); 0 when it is not known.
    pub owner: isize,
}

/// What the user chose in the dialog.
pub struct Choice {
    pub which: Which,
    /// The copies that NotepadP2 prints itself: all of them, unless the printer makes them.
    pub copies: usize,
    /// Print each copy whole before the next, and not each page several times in a row.
    pub collate: bool,
    /// The printer prints on both sides of the paper, so each copy has to start on a new sheet.
    pub two_sided: bool,
    pub printer: Box<dyn Printer>,
}

/// Shows the print dialog. `Ok(None)` means that the user cancelled.
pub type Dialog = Box<dyn FnMut(&Request) -> Result<Option<Choice>, String>>;

/// Why a print job did not start.
#[derive(Debug, PartialEq, Eq)]
pub enum NotStarted {
    /// The user cancelled a box that the driver opened, such as "Save Print Output As".
    Cancelled,
    Failed(String),
}

/// The sheet of paper, in points of 1/72 inch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paper {
    /// The whole sheet, with its corner at 0.
    pub sheet: Rect,
    /// The part that the printer can print on.
    pub printable: Rect,
}

/// Where a job goes. It moves to the thread of the job once the job has started. When it is
/// dropped before it is finished, the printer drops what it got.
pub trait Printer: Send {
    /// Starts the job, named `name` in the list of the printer. It runs on the UI thread, right
    /// after the dialog, because a driver may open a box of its own here.
    fn begin(&mut self, name: &str) -> Result<(), NotStarted>;
    fn paper(&self) -> Paper;
    /// Prints a page on a sheet of its own.
    fn page(&mut self, page: &Page) -> Result<(), String>;
    /// Ends the job, so the printer prints it.
    fn finish(&mut self) -> Result<(), String>;
}

/// What to print.
pub struct Job {
    /// The name of the file or note, for the foot of each page.
    pub name: String,
    pub footer: PrintFooter,
    pub text: Rope,
    /// `Kind::Markdown` prints formatted.
    pub kind: Kind,
    pub selection: Option<Range<usize>>,
    /// The job on this printer has started.
    pub choice: Choice,
    pub running: Running,
}

/// How many jobs run.
static RUNNING: AtomicUsize = AtomicUsize::new(0);
/// How many pages all jobs have sent.
static SENT: AtomicUsize = AtomicUsize::new(0);
/// Whether the process ends without waiting for the jobs.
static STOPPED: AtomicBool = AtomicBool::new(false);

/// Counts as a job that runs until it is dropped.
pub struct Running(());

impl Running {
    pub fn start() -> Self {
        RUNNING.fetch_add(1, Ordering::SeqCst);
        Self(())
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Makes `finish` not wait, because something else that still runs must not go on.
pub fn stop() {
    STOPPED.store(true, Ordering::SeqCst);
}

/// Waits for the jobs that still run after the window closed, for as long as pages come out.
pub fn finish() {
    let (mut sent, mut since) = (0, Instant::now());
    while RUNNING.load(Ordering::SeqCst) > 0 && !STOPPED.load(Ordering::SeqCst) && since.elapsed() < LONGEST {
        let now = SENT.load(Ordering::SeqCst);
        if now != sent {
            (sent, since) = (now, Instant::now());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Prints a job, and returns how many pages one copy has.
pub fn print(job: Job) -> Result<usize, String> {
    let Job {
        name,
        footer,
        text,
        kind,
        selection,
        choice,
        running,
    } = job;
    let Choice {
        which,
        copies,
        collate,
        two_sided,
        mut printer,
    } = choice;
    let copies = copies.max(1);
    let (sets, repeats) = if collate { (copies, 1) } else { (1, copies) };
    let sides = if two_sided && copies > 1 { 2 } else { 1 };
    let selection = selection.filter(|_| which == Which::Selection);
    let name = (footer == PrintFooter::NameAndPage).then_some(name);
    let foot = (footer != PrintFooter::Nothing).then_some(Foot { name });
    let mut sheets = Sheets::new(foot, &text, kind, selection, printer.paper());
    let mut sent = 0;
    for _ in 0..sets {
        sheets.start();
        sent = 0;
        // The pages of one sheet, which repeat together.
        let mut sheet = Vec::new();
        while let Some(page) = sheets.next().filter(|page| page.number <= last(&which)) {
            if is_wanted(&which, page.number) {
                sent += 1;
                sheet.push(page);
                if sheet.len() == sides {
                    send(printer.as_mut(), &sheet, repeats)?;
                    sheet.clear();
                }
            }
        }
        if !sheet.is_empty() {
            // The back of the last sheet stays empty, so the next copy starts on a new one.
            let (number, inks) = (0, Vec::new());
            sheet.push(Page { number, inks });
            send(printer.as_mut(), &sheet, repeats)?;
        }
        if sent == 0 {
            return Err(match sheets.printed() {
                1 => "The text has only one page.".into(),
                pages => format!("The text has only {pages} pages."),
            });
        }
    }
    printer.finish()?;
    drop(running);
    Ok(sent)
}

fn send(printer: &mut dyn Printer, sheet: &[Page], repeats: usize) -> Result<(), String> {
    for _ in 0..repeats {
        for page in sheet {
            printer.page(page)?;
            SENT.fetch_add(1, Ordering::SeqCst);
        }
    }
    Ok(())
}

fn is_wanted(which: &Which, number: usize) -> bool {
    match which {
        Which::All | Which::Selection => true,
        Which::Pages(pages) => pages.iter().any(|range| range.contains(&number)),
    }
}

fn last(which: &Which) -> usize {
    match which {
        Which::All | Which::Selection => usize::MAX,
        Which::Pages(pages) => pages.iter().map(|range| *range.end()).max().unwrap_or(0),
    }
}
