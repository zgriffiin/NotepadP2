//! Commands for how the app looks.

use super::App;
use crate::commands::{ALWAYS, CTRL, Command, key};
use crate::settings::{TabsAt, Theme};
use eframe::egui::{self, Key, Modifiers, ThemePreference};

pub const COMMANDS: &[Command] = &[
    Command {
        name: "Wrap long lines",
        keys: &[key(Modifiers::ALT, Key::Z)],
        when: ALWAYS,
        run: |app, _| app.change_settings(|s| s.wrap = !s.wrap),
    },
    Command {
        name: "Larger text",
        keys: &[key(CTRL, Key::Equals), key(CTRL, Key::Plus)],
        when: ALWAYS,
        run: |app, _| app.zoom_by(1.1),
    },
    Command {
        name: "Smaller text",
        keys: &[key(CTRL, Key::Minus)],
        when: ALWAYS,
        run: |app, _| app.zoom_by(1.0 / 1.1),
    },
    Command {
        name: "Normal text size",
        keys: &[key(CTRL, Key::Num0)],
        when: ALWAYS,
        run: |app, _| app.change_settings(|s| s.zoom = 1.0),
    },
    Command {
        name: "Move tabs to the top",
        keys: &[],
        when: |app| app.settings.tabs_at == TabsAt::Right,
        run: |app, _| app.change_settings(|s| s.tabs_at = TabsAt::Top),
    },
    Command {
        name: "Move tabs to the right",
        keys: &[],
        when: |app| app.settings.tabs_at == TabsAt::Top,
        run: |app, _| app.change_settings(|s| s.tabs_at = TabsAt::Right),
    },
    Command {
        name: "Use the light theme",
        keys: &[],
        when: |app| app.settings.theme != Theme::Light,
        run: |app, ctx| app.set_theme(ctx, Theme::Light),
    },
    Command {
        name: "Use the dark theme",
        keys: &[],
        when: |app| app.settings.theme != Theme::Dark,
        run: |app, ctx| app.set_theme(ctx, Theme::Dark),
    },
    Command {
        name: "Use the Windows theme",
        keys: &[],
        when: |app| app.settings.theme != Theme::System,
        run: |app, ctx| app.set_theme(ctx, Theme::System),
    },
];

impl App {
    pub fn zoom_by(&mut self, factor: f32) {
        self.change_settings(|s| s.zoom = (s.zoom * factor).clamp(0.5, 4.0));
    }

    fn set_theme(&mut self, ctx: &egui::Context, theme: Theme) {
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
