//! A print dialog and a printer in place of those of Windows, which keep what would be on the
//! pages.

use super::TestApp;
use egui::{Key, Rect, pos2};
use notepadp2::print::{Choice, Ink, NotStarted, Page, Paper, Printer, Which};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

/// A letter sheet, whose outer quarter inch does not print.
pub fn letter() -> Paper {
    let sheet = Rect::from_min_max(pos2(0.0, 0.0), pos2(612.0, 792.0));
    Paper {
        sheet,
        printable: sheet.shrink(18.0),
    }
}

/// What a printer got.
#[derive(Default)]
pub struct Tray {
    /// The names of the jobs that started.
    pub jobs: Vec<String>,
    pub pages: Vec<Page>,
    pub finished: usize,
    /// Whether the dialog offered to print the selection.
    pub has_selection: bool,
}

/// What goes wrong.
#[derive(Clone, Copy, PartialEq)]
pub enum Wrong {
    Nothing,
    BoxCancelled,
    NotAccepted,
    SecondPage,
    Panics,
    NotFinished,
}

pub struct TestPrinter {
    tray: Arc<Mutex<Tray>>,
    paper: Paper,
    wrong: Wrong,
    /// Waits for this before the first page.
    wait: Option<Receiver<()>>,
}

impl Printer for TestPrinter {
    fn begin(&mut self, name: &str) -> Result<(), NotStarted> {
        match self.wrong {
            Wrong::BoxCancelled => return Err(NotStarted::Cancelled),
            Wrong::NotAccepted => return Err(NotStarted::Failed("The printer is gone.".into())),
            _ => {}
        }
        self.tray.lock().unwrap().jobs.push(name.into());
        Ok(())
    }

    fn paper(&self) -> Paper {
        self.paper
    }

    fn page(&mut self, page: &Page) -> Result<(), String> {
        if let Some(wait) = self.wait.take() {
            wait.recv().unwrap();
        }
        assert!(self.wrong != Wrong::Panics, "a page that the test does not want");
        let mut tray = self.tray.lock().unwrap();
        if self.wrong == Wrong::SecondPage && !tray.pages.is_empty() {
            return Err("The printer stopped taking pages.".into());
        }
        tray.pages.push(page.clone());
        Ok(())
    }

    fn finish(&mut self) -> Result<(), String> {
        if self.wrong == Wrong::NotFinished {
            return Err("The printer did not finish the job.".into());
        }
        self.tray.lock().unwrap().finished += 1;
        Ok(())
    }
}

/// How the dialog of the test answers.
pub struct Answer {
    pub which: Which,
    pub copies: usize,
    pub collate: bool,
    pub two_sided: bool,
    pub paper: Paper,
    pub wrong: Wrong,
    pub wait: Option<Receiver<()>>,
}

impl Default for Answer {
    fn default() -> Self {
        Self {
            which: Which::All,
            copies: 1,
            collate: true,
            two_sided: false,
            paper: letter(),
            wrong: Wrong::Nothing,
            wait: None,
        }
    }
}

/// Makes the next dialog give this answer.
pub fn answer(app: &mut TestApp, answer: Answer) -> Arc<Mutex<Tray>> {
    let tray = Arc::new(Mutex::new(Tray::default()));
    let (mut answer, given) = (Some(answer), tray.clone());
    app.app_mut().set_print_dialog(Box::new(move |request| {
        let Answer {
            which,
            copies,
            collate,
            two_sided,
            paper,
            wrong,
            wait,
        } = answer.take().expect("one dialog");
        given.lock().unwrap().has_selection = request.has_selection;
        Ok(Some(Choice {
            which,
            copies,
            collate,
            two_sided,
            printer: Box::new(TestPrinter {
                tray: given.clone(),
                paper,
                wrong,
                wait,
            }),
        }))
    }));
    tray
}

/// Prints with Ctrl+P, and returns the pages.
pub fn print(app: &mut TestApp, how: Answer) -> Vec<Page> {
    let tray = answer(app, how);
    app.ctrl(Key::P);
    app.wait("the pages", |app| !app.app().is_printing());
    let mut tray = tray.lock().unwrap();
    assert_eq!((tray.jobs.len(), tray.finished), (1, 1), "one job, printed to its end");
    std::mem::take(&mut tray.pages)
}

/// The rows of text on a page, without the page number at its foot. Signs from the icon font are left out.
pub fn rows(page: &Page) -> Vec<String> {
    let mut rows = all_rows(page);
    let last = rows.pop().unwrap();
    let text = last.strip_suffix(&format!("Page {}", page.number)).expect(&last);
    // On a very low sheet, the number stands beside the last row of the text.
    if !text.is_empty() {
        rows.push(text.trim_end().to_owned());
    }
    rows
}

pub fn all_rows(page: &Page) -> Vec<String> {
    let mut rows: Vec<(f32, f32, String)> = Vec::new();
    for ink in &page.inks {
        let Ink::Text(text) = ink else { continue };
        let end = text.at.x + text.ends.last().unwrap();
        let words = text.text.replace(|c| matches!(c, '\u{E000}'..='\u{F8FF}'), "");
        match rows.last_mut() {
            Some((y, x, row)) if (*y - text.at.y).abs() < 3.0 && text.at.x > *x - 1.0 && text.at.x - *x < 30.0 => {
                let gap = if text.at.x - *x > 2.0 { " " } else { "" };
                *row += &(gap.to_owned() + &words);
                *x = end;
            }
            _ => rows.push((text.at.y, end, words)),
        }
    }
    rows.into_iter().map(|(_, _, row)| row.trim_end().to_owned()).collect()
}

/// All that `pages` say.
pub fn text(pages: &[Page]) -> String {
    pages.iter().flat_map(rows).collect::<Vec<_>>().join("\n")
}

/// Checks what holds for every page: dark ink, inside of the margins.
pub fn check(pages: &[Page], paper: Paper) {
    let margin = (paper.sheet.width() * 0.1).min(54.0);
    let room = paper.sheet.shrink2(egui::vec2(margin - 1.0, 18.0));
    for text in pages.iter().flat_map(|page| &page.inks).filter_map(|ink| match ink {
        Ink::Text(text) => Some(text),
        _ => None,
    }) {
        let end = text.at.x + text.ends.last().unwrap();
        assert!(
            room.contains(text.at) && end <= room.right(),
            "outside the margins: {text:?}"
        );
        assert_eq!(text.ends.len(), text.text.chars().count());
        let [r, g, b, _] = text.color.to_array().map(f32::from);
        let light = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        assert!(light < 120.0 || text.text == "✔", "too light: {text:?}");
    }
}
