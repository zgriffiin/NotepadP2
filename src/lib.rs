//! NotepadP2: a fast, simple text editor for Windows that never loses a note.

pub mod app;
pub mod commands;
pub mod doc;
mod edits;
mod files;
mod fsutil;
pub mod notepad;
pub mod present;
pub mod settings;
pub mod store;
pub mod theme;
mod ui;
mod ui_ask;
mod ui_commands;
mod ui_tabs;
pub mod view;
pub mod widgets;
mod window_limit;
