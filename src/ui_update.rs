//! The offer to update, over the foot of the window, and how the update goes on.

use crate::app::App;
use crate::app::updates::State;
use crate::theme::Palette;
use crate::ui::over_foot;
use crate::widgets::{Kind, button, says_itself};
use eframe::egui::{Context, Label, RichText, Ui};

/// The width of the text.
const WIDTH: f32 = 380.0;

/// How much of the foot of the text it can cover.
pub const ROOM: f32 = 150.0;

type Run = fn(&mut App);
type Choice = (&'static str, Kind, Run);

/// True while the offer shows. It waits while something else is at the foot, such as the find
/// panel or what is wrong in the text.
pub fn offers(app: &App) -> bool {
    let is_free = !app.is_telling() && app.problem().is_none() && !app.find.open;
    is_free && matches!(app.updates.state, State::Offered(_))
}

/// True while the offer shows, or how the update goes on.
pub fn shows(app: &App) -> bool {
    offers(app) || (app.updates.is_working() && !app.is_telling())
}

pub fn update(app: &mut App, ctx: &Context, p: &Palette, above: f32) {
    if !shows(app) {
        return;
    }
    let Some((text, choices)) = contents(app) else { return };
    let (run, _) = over_foot(ctx, "update", above, p.border, p, |ui| {
        ui.vertical(|ui| {
            ui.set_max_width(WIDTH.min(ctx.content_rect().width() - 60.0));
            says_itself(&ui.add(Label::new(RichText::new(text).color(p.text)).wrap()));
            if !choices.is_empty() {
                ui.add_space(6.0);
            }
            ui.horizontal(|ui| choices.iter().filter_map(|choice| choose(ui, choice)).last())
                .inner
        })
        .inner
    });
    if let Some(run) = run {
        app.later(move |app, _| run(app));
    }
}

fn choose(ui: &mut Ui, &(label, kind, run): &Choice) -> Option<Run> {
    // With an id of its own, "Cancel" does not get the keyboard from "Update now".
    let button = ui.push_id(label, |ui| button(ui, label, kind)).inner;
    // The second click of a double-click was meant for the button that was there before.
    (button.clicked() && !button.double_clicked()).then_some(run)
}

/// What to say, and the buttons for it.
fn contents(app: &App) -> Option<(String, Vec<Choice>)> {
    let not_now: Choice = ("Not now", Kind::Secondary, |app| app.updates.dismiss());
    let cancel: Choice = ("Cancel", Kind::Secondary, |app| app.cancel_update());
    Some(match &app.updates.state {
        State::Nothing => return None,
        State::Offered(found) => match &found.setup {
            Some(setup) => {
                let rights = if setup.all_users {
                    " Windows asks for administrator rights."
                } else {
                    ""
                };
                let text = format!(
                    "NotepadP2 {} is available. Updating closes NotepadP2 and opens it again with all tabs, notes and \
                     unsaved changes.{rights}",
                    found.version
                );
                let update: Choice = ("Update now", Kind::Primary, |app| app.update_now());
                let news: Choice = ("What's new", Kind::Secondary, |app| app.open_release_page());
                (text, vec![update, news, not_now])
            }
            None => (
                format!(
                    "NotepadP2 {} is available. Download the installer from the web page and run it. Your tabs, notes \
                     and unsaved changes stay.",
                    found.version
                ),
                vec![
                    ("Open download page", Kind::Primary, |app| app.open_release_page()),
                    not_now,
                ],
            ),
        },
        State::Downloading(found) => (
            format!(
                "Downloading NotepadP2 {}… When it is done, NotepadP2 closes and opens again.",
                found.version
            ),
            vec![cancel],
        ),
        State::Ready(..) => ("The update starts when printing is finished.".into(), vec![cancel]),
        State::Starting(_) => ("Starting the installer…".into(), Vec::new()),
    })
}
