//! Structured text, such as XML and JSON: checking it while it is edited, laying it out, and
//! collapsing its sections. Checking and laying out read the whole text, so threads do it.

use super::closed::Closed;
use super::{App, Message, Tab};
use crate::commands::{BASE, CTRL_SHIFT, Command, Menu, key};
use crate::doc::{Edit, Kind as EditKind, Selection};
use crate::present::Kind;
use crate::structure::{self, Problem, Structure, Style};
use crate::view::{Layer, Mark};
use eframe::egui::{Context, Key, Modifiers};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// How long typing must pause before the text is checked, in seconds.
const PAUSE: f64 = 0.4;
/// A file with lines longer than this on average is hard to read without Format.
const LONG_LINES: usize = 400;

enum Done {
    Checked {
        tab: u64,
        version: u64,
        kind: Kind,
        structure: Structure,
    },
    LaidOut {
        tab: u64,
        version: u64,
        kind: Kind,
        style: Style,
        /// The new text and the caret in it; `None` when nothing changes.
        result: Result<Option<(String, usize)>, Problem>,
    },
}

/// The threads that are at work for all tabs.
pub struct Work {
    done: Sender<Done>,
    results: Receiver<Done>,
    /// True while a text is being laid out.
    laying_out: bool,
}

impl Default for Work {
    fn default() -> Self {
        let (done, results) = channel();
        Self {
            done,
            results,
            laying_out: false,
        }
    }
}

impl Work {
    fn start(&self, ctx: &Context, work: impl FnOnce() -> Done + Send + 'static) {
        let (done, ctx) = (self.done.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = done.send(work());
            ctx.request_repaint();
        });
    }
}

/// What is known about the structure of the text in a tab.
#[derive(Default)]
pub struct Checked {
    structure: Structure,
    /// The version of the text that this is right for.
    version: Option<u64>,
    working: bool,
    /// The last version of the text, and when it was first seen.
    seen: (u64, f64),
    /// The version of the text and the selection for which the pair is marked.
    paired: Option<(u64, Selection)>,
    /// True when the file was just opened, so Format may be offered for it.
    pub(crate) is_new: bool,
}

pub const COMMANDS: &[Command] = &[
    Command {
        name: "Format",
        keys: &[key(Modifiers::ALT.plus(Modifiers::SHIFT), Key::F)],
        words: "pretty print indent beautify",
        menu: Menu::Text,
        when: can_lay_out,
        run: |app, ctx| app.lay_out(ctx, Style::Open),
        ..BASE
    },
    Command {
        name: "Make compact",
        words: "minify one line",
        when: can_lay_out,
        run: |app, ctx| app.lay_out(ctx, Style::Compact),
        ..BASE
    },
    Command {
        name: "Go to the error",
        keys: &[key(Modifiers::NONE, Key::F8)],
        when: |app| app.problem().is_some(),
        run: |app, _| app.go_to_problem(),
        ..BASE
    },
    Command {
        name: "Collapse section",
        words: "fold",
        // The second is what Windows reports for the first on many keyboards.
        keys: &[
            key(CTRL_SHIFT, Key::OpenBracket),
            key(CTRL_SHIFT, Key::OpenCurlyBracket),
        ],
        when: has_sections,
        run: |app, _| {
            let tab = app.tab_mut();
            tab.view.collapse_at_caret(&mut tab.doc, true);
        },
        ..BASE
    },
    Command {
        name: "Expand section",
        words: "unfold",
        keys: &[
            key(CTRL_SHIFT, Key::CloseBracket),
            key(CTRL_SHIFT, Key::CloseCurlyBracket),
        ],
        when: has_sections,
        run: |app, _| {
            let tab = app.tab_mut();
            tab.view.collapse_at_caret(&mut tab.doc, false);
        },
        ..BASE
    },
    // Before the next one, whose shortcut is the same without Shift.
    Command {
        name: "Expand all sections",
        words: "unfold",
        keys: &[key(Modifiers::ALT.plus(Modifiers::SHIFT), Key::Num0)],
        when: has_sections,
        run: |app, _| {
            let tab = app.tab_mut();
            tab.view.collapse_all(&mut tab.doc, false);
        },
        ..BASE
    },
    Command {
        name: "Collapse all sections",
        words: "fold",
        keys: &[key(Modifiers::ALT, Key::Num0)],
        when: has_sections,
        run: |app, _| {
            let tab = app.tab_mut();
            tab.view.collapse_all(&mut tab.doc, true);
        },
        ..BASE
    },
];

fn has_sections(app: &App) -> bool {
    app.tab().view.has_sections()
}

fn can_lay_out(app: &App) -> bool {
    !app.structure.laying_out && data_kind(app.tab()).is_some()
}

/// The kind of data to lay out. A note or a plain text file can hold XML or JSON too.
fn data_kind(tab: &Tab) -> Option<Kind> {
    match tab.kind {
        _ if tab.doc.read_only => None,
        Kind::Xml | Kind::Json | Kind::JsonWithComments => Some(tab.kind),
        Kind::Plain => structure::guess(tab.doc.text()),
        _ => None,
    }
}

impl Tab {
    /// Starts to check the text when it changed and typing pauses.
    fn check(&mut self, work: &Work, ctx: &Context) {
        let version = self.doc.version();
        let checked = &mut self.checked;
        if checked.working || checked.version == Some(version) {
            return;
        }
        let now = ctx.input(|i| i.time);
        if checked.seen.0 != version {
            checked.seen = (version, now);
        }
        let left = PAUSE - (now - checked.seen.1);
        if checked.version.is_some() && left > 0.0 {
            ctx.request_repaint_after(Duration::from_secs_f64(left));
            return;
        }
        checked.working = true;
        let (tab, kind, text) = (self.id, self.kind, self.doc.text().clone());
        work.start(ctx, move || Done::Checked {
            tab,
            version,
            kind,
            structure: Structure::read(kind, &text),
        });
    }

    fn set_structure(&mut self, version: u64, kind: Kind, mut structure: Structure) {
        self.checked.working = false;
        if kind != self.kind || version != self.doc.version() {
            // Checked again once typing pauses. A text that was never checked does not wait.
            return;
        }
        self.view.set_sections(std::mem::take(&mut structure.sections));
        let problem = structure.problem.iter().map(|p| (p.range.clone(), Mark::Problem));
        self.view.set_marks(Layer::Problems, problem.collect());
        self.checked.structure = structure;
        self.checked.version = Some(version);
    }

    /// Marks the tag or bracket at the caret and the one that belongs to it. True when the
    /// marks are different now.
    fn mark_pair(&mut self) -> bool {
        let state = (self.doc.version(), self.doc.selection());
        // While the text is not checked yet, the marks move with it.
        if self.checked.version != Some(state.0) || self.checked.paired == Some(state) {
            return false;
        }
        self.checked.paired = Some(state);
        let selection = state.1;
        let caret = selection.is_empty().then_some(selection.head);
        let pair = caret.and_then(|caret| self.checked.structure.pair_at(caret));
        let marks = pair.into_iter().flatten().map(|range| (range, Mark::Pair));
        self.view.set_marks(Layer::Pair, marks.collect());
        true
    }

    /// Forgets the structure, as the text is now of another kind.
    pub(super) fn forget_structure(&mut self) {
        self.checked = Checked {
            is_new: self.checked.is_new,
            ..Checked::default()
        };
        self.view.set_marks(Layer::Problems, Vec::new());
        self.view.set_marks(Layer::Pair, Vec::new());
    }

    fn has_long_lines(&self) -> bool {
        self.doc.len() / self.doc.text().len_lines() > LONG_LINES
    }
}

impl App {
    /// Keeps up with the text in view. Called once in each frame.
    pub(crate) fn follow_structure(&mut self, ctx: &Context) {
        while let Ok(done) = self.structure.results.try_recv() {
            self.take_structure(done);
            ctx.request_repaint();
        }
        let tab = &mut self.tabs[self.active];
        if tab.kind.language().is_none() {
            return;
        }
        tab.check(&self.structure, ctx);
        if tab.mark_pair() {
            ctx.request_repaint();
        }
        if tab.checked.is_new && tab.checked.version.is_some() {
            tab.checked.is_new = false;
            self.offer_format();
        }
    }

    fn take_structure(&mut self, done: Done) {
        match done {
            Done::Checked {
                tab,
                version,
                kind,
                structure,
            } => {
                let mut tabs = self
                    .tabs
                    .iter_mut()
                    .chain(self.closed.iter_mut().filter_map(Closed::tab_mut));
                if let Some(tab) = tabs.find(|t| t.id == tab) {
                    tab.set_structure(version, kind, structure);
                }
            }
            Done::LaidOut {
                tab,
                version,
                kind,
                style,
                result,
            } => {
                self.structure.laying_out = false;
                let id = tab;
                let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
                    return;
                };
                if tab.doc.version() != version {
                    return self.tell(
                        "The text changed in the meantime, so it was not formatted. Try again.",
                        false,
                    );
                }
                match result {
                    Ok(Some((text, caret))) => tab.replace_text(kind, text, caret),
                    Ok(None) if style == Style::Open => self.tell("This text is already formatted.", false),
                    Ok(None) => self.tell("This text is already compact.", false),
                    Err(problem) => {
                        tab.doc.select(Selection::caret(problem.range.start));
                        tab.view.reveal_caret();
                        self.tell(format!("Couldn't format this text. {}", problem.text), false);
                        if let Some(message) = &mut self.message {
                            message.about = Some((id, version));
                        }
                    }
                }
            }
        }
    }

    /// Offers Format for a file that is hard to read without it.
    fn offer_format(&mut self) {
        let tab = self.tab();
        let can = data_kind(tab).is_some() && tab.checked.structure.problem.is_none();
        if !can || !tab.has_long_lines() || self.message.is_some() {
            return;
        }
        let id = tab.id;
        self.message = Some(Message {
            text: "This file has very long lines. Format indents them; the file changes only when you save.".into(),
            is_problem: false,
            until: None,
            about: Some((id, tab.doc.version())),
            action: Some((
                "Format",
                Box::new(move |app, ctx| {
                    app.activate(id);
                    app.lay_out(ctx, Style::Open);
                }),
            )),
        });
    }

    /// Lays out the text in view on a thread. It changes once that is done.
    fn lay_out(&mut self, ctx: &Context, style: Style) {
        let tab = self.tab();
        let Some(kind) = data_kind(tab) else { return };
        let (id, version, text) = (tab.id, tab.doc.version(), tab.doc.text().clone());
        let caret = tab.doc.selection().head;
        self.structure.laying_out = true;
        self.message.take_if(|m| !m.is_problem);
        self.structure.start(ctx, move || Done::LaidOut {
            tab: id,
            version,
            kind,
            style,
            result: structure::format(kind, &text, style, caret)
                .map(|(new, caret)| (text != new).then_some((new, caret))),
        });
    }

    /// The first error in the text in view.
    pub(crate) fn problem(&self) -> Option<&Problem> {
        self.tab().checked.structure.problem.as_ref()
    }

    pub(crate) fn go_to_problem(&mut self) {
        let tab = self.tab_mut();
        // The mark moves with the text, also before the next check.
        if let Some((range, _)) = tab.view.marks(Layer::Problems).first() {
            let at = range.start;
            tab.doc.select(Selection::caret(at));
            tab.view.reveal_caret();
        }
    }

    /// True when the text in view is checked, and no text is being laid out. For tests.
    pub fn is_checked(&self) -> bool {
        let tab = self.tab();
        let checked = tab.kind.language().is_none() || tab.checked.version == Some(tab.doc.version());
        checked && !self.structure.laying_out
    }
}

impl Tab {
    /// Puts the text that was laid out in place, as one undo step.
    fn replace_text(&mut self, kind: Kind, text: String, caret: usize) {
        let all = 0..self.doc.len();
        self.doc
            .apply(vec![Edit::new(all, text)], Selection::caret(caret), EditKind::Whole);
        if self.kind != kind {
            self.set_kind(kind);
        }
        // Nobody is typing, so the check does not wait for a pause.
        self.checked.version = None;
        self.view.reveal_caret();
    }
}
