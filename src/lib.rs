//! NotepadP2: a fast, simple text editor for Windows that never loses a note.

pub mod app;
pub mod commands;
pub mod doc;
mod edits;
mod files;
mod fsutil;
pub mod present;
pub mod settings;
pub mod store;
mod structure;
pub mod syntax;
pub mod theme;
mod ui;
mod ui_commands;
mod ui_problem;
mod ui_tabs;
pub mod view;
pub mod widgets;
mod window_limit;
