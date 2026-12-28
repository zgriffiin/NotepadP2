#![windows_subsystem = "windows"]

use eframe::egui;
use notepadp2::app::App;
use notepadp2::instance::{self, Launch};
use notepadp2::notepad;
use notepadp2::print;
use notepadp2::store::Store;
use notepadp2::update::Outside;
use std::path::PathBuf;

fn main() -> eframe::Result {
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let data = Store::default_folder();
    // `lock` makes this the only window for this data folder until everything is written.
    let (inbox, lock) = match instance::start(&files, data.as_deref()) {
        Launch::HandedOver => return Ok(()),
        Launch::Open(inbox, lock) => (inbox, lock),
        Launch::Blocked => {
            rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Warning)
                .set_title("NotepadP2")
                .set_description("NotepadP2 is open already, but its window doesn't answer. Close that window, or end NotepadP2 in Task Manager, and try again.")
                .show();
            return Ok(());
        }
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("NotepadP2")
        .with_inner_size([1100.0, 720.0])
        .with_min_inner_size([480.0, 320.0])
        .with_drag_and_drop(true);
    // The same drawing as the exe's icon (assets/notepadp2.ico), made by scripts/make-icon.ps1.
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/notepadp2.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let result = eframe::run_native(
        "NotepadP2",
        options,
        Box::new(move |cc| {
            let mut app = App::new(cc, files, data)
                .with_notepad(notepad::default_folder())
                .with_updates(Outside::default());
            app.receive_files(inbox, &cc.egui_ctx);
            Ok(Box::new(app))
        }),
    );
    // Another window can open while this one still prints.
    drop(lock);
    print::finish();
    if let Err(error) = &result {
        // The app has no console, so without this it would end without a word.
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("NotepadP2 can't show its window")
            .set_description(format!("NotepadP2 couldn't show its window, so it closed. The usual reason is a graphics driver without OpenGL support, for example on a virtual machine. Update the graphics driver, or ask your IT department.\n\nYour notes are not affected.\n\nDetails: {error}"))
            .show();
    }
    result
}
