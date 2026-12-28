//! The offer to update, over the foot of the window. It waits while something else shows there.

use crate::app::App;
use crate::app::updates::State;
use crate::theme::Palette;
use crate::ui::over_foot;
use crate::widgets::{Kind, button, says_itself};
use eframe::egui::{Context, Label, RichText, Ui};

/// The width of the text.
const WIDTH: f32 = 380.0;

type Run = fn(&mut App);
type Choice = (&'static str, Kind, Run);

pub fn offer(app: &mut App, ctx: &Context, p: &Palette, above: f32) {
    // What is wrong in the text shows at the foot too.
    if app.is_telling() || app.problem().is_some() {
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
            buttons(ui, &choices)
        })
        .inner
    });
    if let Some(run) = run {
        app.later(move |app, _| run(app));
    }
}

fn buttons(ui: &mut Ui, choices: &[Choice]) -> Option<Run> {
    ui.horizontal(|ui| {
        let mut chosen = None;
        for (label, kind, run) in choices {
            if button(ui, label, *kind).clicked() {
                chosen = Some(*run);
            }
        }
        chosen
    })
    .inner
}

/// What to say, and the buttons for it.
fn contents(app: &App) -> Option<(String, Vec<Choice>)> {
    let page: Run = |app| {
        if let State::Offered(found) = &app.updates.state {
            let page = found.page.clone();
            app.open_link(&page);
        }
    };
    let not_now: Choice = ("Not now", Kind::Secondary, |app| app.updates.dismiss());
    Some(match &app.updates.state {
        State::Nothing => return None,
        State::Offered(found) if found.setup.is_some() => (
            format!(
                "NotepadP2 {} is available. Updating closes NotepadP2 and opens it again with your notes and unsaved \
                 changes.",
                found.version
            ),
            vec![
                ("Update now", Kind::Primary, |app| app.update_now()),
                ("What's new", Kind::Secondary, page),
                not_now,
            ],
        ),
        State::Offered(found) => (
            format!("NotepadP2 {} is available on its release page.", found.version),
            vec![("Open release page", Kind::Primary, page), not_now],
        ),
        State::Downloading(found) => (
            format!("Downloading NotepadP2 {}…", found.version),
            vec![("Cancel", Kind::Secondary, |app| app.cancel_download())],
        ),
        State::Ready(..) => ("The update starts when printing is finished.".into(), Vec::new()),
        State::Starting(_) => ("Starting the installer…".into(), Vec::new()),
    })
}
