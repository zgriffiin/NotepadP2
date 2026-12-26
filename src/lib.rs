//! NotepadP2: a fast, simple text editor for Windows that never loses a note.

pub mod app;
pub mod commands;
pub mod doc;
mod edits;
mod files;
mod fsutil;
pub mod present;
mod search;
pub mod settings;
pub mod store;
mod structure;
pub mod syntax;
pub mod theme;
mod ui;
mod ui_commands;
mod ui_find;
mod ui_go_to_line;
mod ui_menu;
mod ui_problem;
mod ui_settings;
mod ui_tabs;
pub mod view;
pub mod widgets;
mod window_limit;
mod window_place;
