//! The text area: shows a document and edits it. Only the pieces of text in view are laid out,
//! so the size of the document does not matter for how fast it scrolls and types.

mod index;
mod input;
mod laid;
mod motion;
mod paint;
mod rows;
mod scroll;
mod sections;

use crate::doc::{Change, Document, Selection};
use crate::present::{Action, Format, Link, Look, Presenter, Source};
use crate::theme::{self, Palette};
use eframe::egui::{self, Rect, Response, Sense, Ui, pos2};
use index::{At, Estimate, Index};
use laid::Laid;
use ropey::Rope;
pub use sections::Section;
use sections::Sections;
use std::ops::Range;
use std::sync::Arc;

/// The name of the text area for screen readers and tests.
pub const LABEL: &str = "Text";
/// How many pieces stay laid out while they are out of view.
const LAID_KEPT: usize = 600;
/// Space between the text and what is beside it.
const MARGIN: f32 = 12.0;
/// Space above the first line.
const TOP: f32 = 8.0;

/// What a marked range of text is, which decides its color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Match,
    CurrentMatch,
    Problem,
    /// A bracket or tag that belongs to the one at the caret.
    Pair,
}

/// Who marks the text. Each has marks of its own, so one does not wipe out those of another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Pair,
    Problems,
    Find,
}

const LAYERS: usize = 3;

type Marks = Vec<(Range<usize>, Mark)>;

/// How the text area is to show its text.
#[derive(Clone, Copy, PartialEq)]
pub struct Options {
    /// The text size in points, with the zoom applied.
    pub size: f32,
    pub wrap: bool,
    pub line_numbers: bool,
    /// True while something else, such as a dialog, has the keyboard.
    pub blocked: bool,
    /// How much at the foot can be covered, so the last lines scroll out of there.
    pub foot: f32,
}

/// The place at the top of the view: a piece, by the position of its first character, and how
/// far the view starts below the top of it. It stays right when heights turn out different.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Anchor {
    pub start: usize,
    pub below: f32,
}

/// A piece in view. `y` is from the top of the view.
#[derive(Clone)]
struct Placed {
    at: At,
    y: f32,
    laid: Arc<Laid>,
}

pub struct View {
    index: Index,
    presenter: Box<dyn Presenter>,
    /// The version of the document the index is up to date with.
    version: u64,
    look: Option<Look>,
    pixels_per_point: f32,
    anchor: Anchor,
    /// How far the text is scrolled sideways, when lines do not wrap.
    left: f32,
    widest: f32,
    placed: Vec<Placed>,
    /// The column the caret goes back to while it moves up and down.
    goal_x: Option<f32>,
    /// Scroll to the caret in the next frame.
    reveal: bool,
    /// The marks of each layer, the first drawn first.
    marks: [Marks; LAYERS],
    sections: Sections,
    /// Where the signs to collapse sections are on screen.
    signs: Vec<Rect>,
    /// The selection that is known to be out of the collapsed sections.
    shown_selection: Option<Selection>,
    /// True while line numbers show.
    numbered: bool,
    last_input: f64,
    /// The address of a link that was clicked.
    asked: Option<String>,
    /// How many pieces are laid out now, and how many the last frame laid out.
    laid_now: usize,
    laid_out: usize,
}

/// What laying out text needs.
#[derive(Clone, Copy)]
struct Cx<'a> {
    ui: &'a Ui,
    doc: &'a Document,
    look: &'a Look,
    /// Where the text is on screen.
    area: Rect,
}

/// The slow part of making a view for a large text, which can be done on a thread.
pub struct Prepared(Index);

impl Prepared {
    pub fn new(text: &Rope) -> Self {
        let estimate = Estimate {
            chars_per_row: 100.0,
            row_height: 18.0,
        };
        Self(Index::new(text, estimate))
    }
}

impl View {
    pub fn new(doc: &Document, presenter: Box<dyn Presenter>) -> Self {
        Self::with(Prepared::new(doc.text()), doc, presenter)
    }

    /// `prepared` was made from the text of `doc` as it is now.
    pub fn with(prepared: Prepared, doc: &Document, presenter: Box<dyn Presenter>) -> Self {
        Self {
            index: prepared.0,
            presenter,
            version: doc.version(),
            look: None,
            pixels_per_point: 0.0,
            anchor: Anchor::default(),
            left: 0.0,
            widest: 0.0,
            placed: Vec::new(),
            goal_x: None,
            reveal: false,
            marks: Default::default(),
            sections: Sections::default(),
            signs: Vec::new(),
            shown_selection: None,
            numbered: false,
            last_input: 0.0,
            asked: None,
            laid_now: 0,
            laid_out: 0,
        }
    }

    /// Shows the text in another way. The scroll position and the selection stay.
    pub fn present(&mut self, presenter: Box<dyn Presenter>) {
        self.presenter = presenter;
        self.look = None;
        self.sections.clear();
        self.hide();
    }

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

    /// The address of the link that was clicked since the last call.
    pub fn take_asked(&mut self) -> Option<String> {
        self.asked.take()
    }

    /// Scrolls to the caret in the next frame.
    pub fn reveal_caret(&mut self) {
        self.reveal = true;
    }

    pub fn anchor(&self) -> Anchor {
        self.anchor
    }

    pub fn scroll_to(&mut self, anchor: Anchor) {
        self.anchor = anchor;
    }

    /// Marks ranges of text, in ascending order, in place of the marks this layer had. When the
    /// text changes, the marks move with it until they are set again.
    pub fn set_marks(&mut self, layer: Layer, marks: Marks) {
        self.marks[layer as usize] = marks;
    }

    /// What this layer marks now.
    pub fn marks(&self, layer: Layer) -> &[(Range<usize>, Mark)] {
        &self.marks[layer as usize]
    }

    fn move_marks(&mut self, change: Change) {
        for (range, _) in self.marks.iter_mut().flatten() {
            *range = change.moved(range.start)..change.moved(range.end);
        }
    }

    /// How many pieces of text the last frame laid out, for the speed tests.
    pub fn laid_out(&self) -> usize {
        self.laid_out
    }

    /// Shows the text in all of the room `ui` has left.
    pub fn show(&mut self, ui: &mut Ui, doc: &mut Document, options: Options) -> Response {
        let p = theme::palette(ui);
        let room = ui.available_rect_before_wrap();
        ui.allocate_rect(room, Sense::hover());
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(room));
        ui.set_clip_rect(room.intersect(ui.clip_rect()));
        self.laid_out = 0;
        let (frame, bar) = room.split_left_right_at_x(room.right() - scroll::BAR);
        self.numbered = options.line_numbers && self.presenter.line_numbers();
        let (area, look) = self.areas(ui, &p, frame, options);
        self.follow(doc);
        if let Some(range) = self.presenter.poll(doc, ui.ctx()) {
            self.index.forget(range.start, range.end);
        }
        self.apply_look(ui, look.clone());

        let id = ui.make_persistent_id("text-area");
        let response = ui.interact(frame, id, Sense::click_and_drag());
        let before = (doc.version(), doc.selection());
        if !options.blocked {
            self.pointer(ui, doc, &look, area, &response);
            self.keys(ui, doc, &look, area, id);
        }
        self.follow(doc);
        self.show_selection(doc);
        if before != (doc.version(), doc.selection()) {
            self.last_input = ui.input(|i| i.time);
        }

        let cx = Cx {
            ui,
            doc,
            look: &look,
            area,
        };
        self.wheel(cx, &response);
        self.scroll_bar(cx, bar, &p);
        if std::mem::take(&mut self.reveal) {
            self.scroll_to_caret(cx, options.foot);
        }
        self.settle(cx, options.foot);
        self.place(cx);
        self.paint(cx, frame, &p, ui.memory(|m| m.has_focus(id)));
        let clicked = self.section_signs(cx, frame, &p);
        if clicked.is_some() {
            ui.ctx().request_repaint();
        }
        self.section_clicked(doc, clicked);
        self.tidy();
        self.describe(ui, doc, &response);
        self.hover(ui, area, response)
    }

    /// Shows what a click under the pointer does.
    fn hover(&self, ui: &Ui, area: Rect, response: Response) -> Response {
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
                let hint = format!("{address}\nCtrl+click to open");
                response.on_hover_cursor(cursor).on_hover_text_at_pointer(hint)
            }
            None => response.on_hover_cursor(egui::CursorIcon::Text),
        }
    }

    /// The room for the text, beside the line numbers, and how it is to look there.
    fn areas(&self, ui: &Ui, p: &Palette, frame: Rect, options: Options) -> (Rect, Look) {
        let mut area = frame.shrink2(egui::vec2(MARGIN, 0.0));
        area.min.y += TOP;
        if self.numbered {
            area.min.x += self.number_width(ui, options.size);
        } else if self.presenter.sections() {
            // The signs that collapse sections stay without the numbers.
            area.min.x += sections::SIGN;
        }
        if let Some(column) = self.presenter.column(options.size) {
            let spare = (area.width() - column).max(0.0) / 2.0;
            area = area.shrink2(egui::vec2(spare, 0.0));
        }
        let look = Look {
            palette: *p,
            dark: ui.visuals().dark_mode,
            size: options.size,
            width: if options.wrap {
                area.width().max(80.0)
            } else {
                f32::INFINITY
            },
            ctx: ui.ctx().clone(),
        };
        (area, look)
    }

    /// Follows the changes of the text since the last call.
    pub fn follow(&mut self, doc: &Document) {
        if self.version == doc.version() {
            return;
        }
        let changes: Option<Vec<_>> = doc.changes_since(self.version).map(|c| c.copied().collect());
        self.version = doc.version();
        // The index needs the text right after each change, which is only known for the last one.
        match changes.as_deref() {
            Some([change]) => {
                self.index.follow(*change, doc.text());
                self.move_marks(*change);
                self.anchor.start = change.moved(self.anchor.start);
                if self.sections.follow(*change) {
                    self.hide();
                }
                if let Some(range) = self.presenter.changed(doc, *change) {
                    self.index.forget(range.start, range.end);
                }
            }
            _ => {
                for change in changes.iter().flatten() {
                    self.move_marks(*change);
                    self.anchor.start = change.moved(self.anchor.start);
                    self.presenter.changed(doc, *change);
                }
                match &changes {
                    Some(changes) => self.sections.follow_all(changes),
                    None => self.sections.clear(),
                }
                self.index = Index::new(doc.text(), self.index.estimate());
                self.hide();
            }
        }
    }

    /// Starts over with the layout when the look changed.
    fn apply_look(&mut self, ui: &Ui, look: Look) {
        let pixels_per_point = ui.pixels_per_point();
        let same = self.pixels_per_point == pixels_per_point
            && self.look.as_ref().is_some_and(|old| {
                (old.size, old.width, old.dark, old.palette) == (look.size, look.width, look.dark, look.palette)
            });
        if same {
            return;
        }
        let font = look.code_font();
        let char_width = ui.fonts_mut(|f| f.glyph_width(&font, '0'));
        self.index.reset(Estimate {
            chars_per_row: (look.width / char_width).max(1.0),
            row_height: look.row_height(),
        });
        self.pixels_per_point = pixels_per_point;
        self.look = Some(look);
        self.widest = 0.0;
        self.laid_now = 0;
    }

    /// How the piece at `at` looks; it is laid out when it is not yet.
    fn laid(&mut self, cx: Cx<'_>, at: At) -> Arc<Laid> {
        let piece = self.index.piece(at);
        if let Some(laid) = &piece.laid {
            return laid.clone();
        }
        let end = at.start + piece.chars - usize::from(piece.ends_line);
        let mut text = cx.doc.slice(at.start..end);
        // In a text with several kinds of line ends, "\r" is a part of some of them.
        if piece.ends_line && text.ends_with('\r') {
            text.pop();
        }
        let source = Source {
            doc: cx.doc,
            text: &text,
            start: at.start,
            line: at.line,
            starts_line: self.index.starts_line(at),
        };
        let laid = Arc::new(Laid::new(cx.ui, self.presenter.as_mut(), &source, cx.look));
        self.index.set_laid(at, laid.clone());
        self.widest = self.widest.max(laid.width);
        self.laid_now += 1;
        self.laid_out += 1;
        laid
    }

    /// Lines up the pieces in view.
    fn place(&mut self, cx: Cx<'_>) {
        self.placed.clear();
        let mut y = -self.anchor.below;
        let mut next = Some(self.index.at_char(self.anchor.start));
        while let Some(at) = next.filter(|_| y < cx.area.height()) {
            let laid = self.laid(cx, at);
            let height = laid.height;
            self.placed.push(Placed { at, y, laid });
            y += height;
            next = self.index.next_shown(at);
        }
    }

    /// Frees pieces that were laid out and are no longer in view.
    fn tidy(&mut self) {
        if self.laid_now <= LAID_KEPT {
            return;
        }
        if let (Some(first), Some(last)) = (self.placed.first(), self.placed.last()) {
            let shown = first.at.start..=last.at.start;
            self.index.free(|start| shown.contains(&start));
        }
        self.laid_now = self.placed.len();
    }

    /// Tells screen readers what is in view.
    fn describe(&self, ui: &Ui, doc: &Document, response: &Response) {
        response.widget_info(|| {
            let texts: Vec<String> = self.placed.iter().map(|p| p.laid.text()).collect();
            let text = texts.join("\n");
            egui::WidgetInfo {
                label: Some(LABEL.into()),
                ..egui::WidgetInfo::text_edit(ui.is_enabled(), &text, &text, "")
            }
        });
        let (id, line) = (response.id, self.index.at_char(doc.selection().head).line + 1);
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_role(egui::accesskit::Role::MultilineTextInput);
            let place = format!("Line {line} of {}", self.index.lines());
            let name = self.presenter.name_here(doc);
            let separator = if name.is_empty() { "" } else { ". " };
            node.set_description(name + separator + &place);
        });
    }

    /// Where the caret is on screen, if it is in view.
    fn caret_on_screen(&self, doc: &Document, area: Rect) -> Option<Rect> {
        let head = doc.selection().head;
        let at = self.index.at_char(head);
        let placed = self.placed.iter().find(|p| p.at == at)?;
        let origin = pos2(area.left() - self.left, area.top() + placed.y);
        Some(placed.laid.caret(head - at.start).translate(origin.to_vec2()))
    }
}
