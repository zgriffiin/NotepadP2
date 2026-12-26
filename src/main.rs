#![windows_subsystem = "windows"]

use eframe::egui;
use notepadp2::app::App;
use notepadp2::notepad;
use notepadp2::store::Store;
use std::path::PathBuf;

fn main() -> eframe::Result {
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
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
    eframe::run_native(
        "NotepadP2",
        options,
        Box::new(|cc| {
            let app = App::new(cc, files, Store::default_folder());
            Ok(Box::new(app.with_notepad(notepad::default_folder())))
        }),
    )
}
