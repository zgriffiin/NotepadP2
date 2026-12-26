//! Commands for how the app looks.

use super::App;
use crate::commands::{BASE, CTRL, Command, key};
use crate::settings::{TabsAt, Theme};
use eframe::egui::{self, Key, Modifiers, ThemePreference};

pub const COMMANDS: &[Command] = &[
    Command {
        name: "Wrap long lines",
        keys: &[key(Modifiers::ALT, Key::Z)],
        words: "word break",
        on: Some(|app| app.settings.wrap),
        run: |app, _| app.change_settings(|s| s.wrap = !s.wrap),
        ..BASE
    },
    Command {
        name: "Show line numbers",
        words: "hide margin",
        on: Some(|app| app.settings.line_numbers),
        run: |app, _| app.change_settings(|s| s.line_numbers = !s.line_numbers),
        ..BASE
    },
    Command {
        name: "Larger text",
        keys: &[key(CTRL, Key::Plus), key(CTRL, Key::Equals)],
        words: "font size zoom in bigger increase",
        run: |app, _| app.step_text_size(1.0),
        ..BASE
    },
    Command {
        name: "Smaller text",
        keys: &[key(CTRL, Key::Minus)],
        words: "font size zoom out decrease",
        run: |app, _| app.step_text_size(-1.0),
        ..BASE
    },
    Command {
        name: "Normal text size",
        keys: &[key(CTRL, Key::Num0)],
        words: "font zoom reset default 100%",
        when: |app| app.settings.zoom != 1.0,
        run: |app, _| app.change_settings(|s| s.zoom = 1.0),
        ..BASE
    },
    Command {
        name: "Show tabs at the top",
        words: "move bar position",
        when: |app| app.settings.tabs_at == TabsAt::Right,
        run: |app, _| app.change_settings(|s| s.tabs_at = TabsAt::Top),
        ..BASE
    },
    Command {
        name: "Show tabs on the right",
        words: "move bar position side",
        when: |app| app.settings.tabs_at == TabsAt::Top,
        run: |app, _| app.change_settings(|s| s.tabs_at = TabsAt::Right),
        ..BASE
    },
    Command {
        name: "Use the light theme",
        words: "bright white mode color",
        when: |app| app.settings.theme != Theme::Light,
        run: |app, ctx| app.set_theme(ctx, Theme::Light),
        ..BASE
    },
    Command {
        name: "Use the dark theme",
        words: "night black mode color",
        when: |app| app.settings.theme != Theme::Dark,
        run: |app, ctx| app.set_theme(ctx, Theme::Dark),
        ..BASE
    },
    Command {
        name: "Use the Windows theme",
        words: "system automatic light dark mode color",
        when: |app| app.settings.theme != Theme::System,
        run: |app, ctx| app.set_theme(ctx, Theme::System),
        ..BASE
    },
];

impl App {
    pub fn zoom_by(&mut self, factor: f32) {
        self.change_settings(|s| s.set_text_size(s.text_size() * factor));
    }

    /// Goes to the next whole text size, up or down.
    pub(crate) fn step_text_size(&mut self, by: f32) {
        self.change_settings(|s| s.set_text_size(s.text_size().round() + by));
    }

    pub(crate) fn set_theme(&mut self, ctx: &egui::Context, theme: Theme) {
        self.change_settings(|s| s.theme = theme);
        self.apply_theme(ctx);
    }

    pub(crate) fn apply_theme(&self, ctx: &egui::Context) {
        ctx.set_theme(match self.settings.theme {
            Theme::System => ThemePreference::System,
            Theme::Light => ThemePreference::Light,
            Theme::Dark => ThemePreference::Dark,
        });
    }
}
