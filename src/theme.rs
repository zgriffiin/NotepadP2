//! Colors, fonts, and widget styling for the light and dark themes.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle,
    Theme, Visuals,
};
use std::sync::Arc;

pub const BOLD: &str = "bold";
pub const ICONS: &str = "icons";

/// Bold and italic text, for formatted views and highlighted code.
pub const BOLD_ITALIC: &str = "bold-italic";
pub const ITALIC: &str = "italic";
pub const CODE_BOLD: &str = "code-bold";
/// Code inside other text, on the same baseline.
pub const TEXT_CODE: &str = "text-code";
pub const TEXT_CODE_BOLD: &str = "text-code-bold";

/// Glyphs from Segoe Fluent Icons (Windows 11) or Segoe MDL2 Assets (Windows 10).
pub mod icon {
    pub const NEW: &str = "\u{E710}";
    pub const OPEN: &str = "\u{E838}";
    pub const SAVE: &str = "\u{E74E}";
    pub const MORE: &str = "\u{E712}";
    pub const CLOSE: &str = "\u{E711}";
    pub const UP: &str = "\u{E70E}";
    pub const DOWN: &str = "\u{E70D}";
    /// Beside a section that is collapsed or expanded.
    pub const COLLAPSED: &str = "\u{E76C}";
    pub const EXPANDED: &str = "\u{E70D}";
    pub const PIN: &str = "\u{E718}";
    pub const CHECK: &str = "\u{E73E}";
    pub const PLUS: &str = "\u{E710}";
    pub const MINUS: &str = "\u{E738}";
}

/// The text colors have a contrast of at least 4.5 to 1 on `bg`, `surface` and `surface_hover`,
/// and `text` and `text_weak` on `accent_soft` too.
#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_soft: Color32,
    /// Text on `accent`.
    pub on_accent: Color32,
    pub bg: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_weak: Color32,
    pub success: Color32,
    pub danger: Color32,
    /// Behind text that a search found, and behind the match it is at.
    pub mark: Color32,
    pub mark_current: Color32,
    pub code: Code,
}

/// The colors of code, XML, logs and the like. Each has a contrast of at least 4.5 to 1.
#[derive(Clone, Copy, PartialEq)]
pub struct Code {
    /// Brackets and other signs, which stay readable where they are marked.
    pub sign: Color32,
    pub comment: Color32,
    pub string: Color32,
    /// Numbers, `true` and `null`, and entities.
    pub value: Color32,
    /// Words of the language, and attributes.
    pub word: Color32,
    /// Tags, and the names of values.
    pub name: Color32,
    pub error: Color32,
    pub warning: Color32,
}

const LIGHT: Palette = Palette {
    accent: Color32::from_rgb(37, 99, 235),
    accent_hover: Color32::from_rgb(29, 78, 216),
    accent_soft: Color32::from_rgb(228, 236, 253),
    on_accent: Color32::WHITE,
    bg: Color32::from_rgb(244, 245, 247),
    surface: Color32::WHITE,
    surface_hover: Color32::from_rgb(238, 240, 243),
    border: Color32::from_rgb(222, 225, 230),
    text: Color32::from_rgb(31, 35, 40),
    text_weak: Color32::from_rgb(91, 98, 111),
    success: Color32::from_rgb(21, 128, 61),
    danger: Color32::from_rgb(200, 30, 30),
    mark: Color32::from_rgb(255, 236, 153),
    mark_current: Color32::from_rgb(255, 196, 77),
    code: Code {
        sign: Color32::from_rgb(82, 89, 101),
        comment: Color32::from_rgb(92, 112, 92),
        string: Color32::from_rgb(24, 112, 66),
        value: Color32::from_rgb(152, 78, 6),
        word: Color32::from_rgb(120, 66, 158),
        name: Color32::from_rgb(28, 86, 164),
        error: Color32::from_rgb(196, 30, 30),
        warning: Color32::from_rgb(148, 86, 0),
    },
};

const DARK: Palette = Palette {
    accent: Color32::from_rgb(96, 165, 250),
    accent_hover: Color32::from_rgb(130, 184, 252),
    accent_soft: Color32::from_rgb(38, 52, 78),
    on_accent: Color32::from_rgb(18, 22, 30),
    bg: Color32::from_rgb(24, 26, 30),
    surface: Color32::from_rgb(34, 37, 42),
    surface_hover: Color32::from_rgb(44, 48, 54),
    border: Color32::from_rgb(52, 56, 63),
    text: Color32::from_rgb(230, 232, 235),
    text_weak: Color32::from_rgb(154, 161, 171),
    success: Color32::from_rgb(34, 197, 94),
    danger: Color32::from_rgb(248, 113, 113),
    mark: Color32::from_rgb(92, 78, 22),
    mark_current: Color32::from_rgb(150, 105, 20),
    code: Code {
        sign: Color32::from_rgb(176, 183, 193),
        comment: Color32::from_rgb(142, 160, 142),
        string: Color32::from_rgb(146, 200, 152),
        value: Color32::from_rgb(226, 172, 118),
        word: Color32::from_rgb(200, 164, 228),
        name: Color32::from_rgb(132, 182, 240),
        error: Color32::from_rgb(248, 128, 124),
        warning: Color32::from_rgb(232, 184, 88),
    },
};

pub fn palette(ui: &egui::Ui) -> Palette {
    if ui.visuals().dark_mode { DARK } else { LIGHT }
}

fn visuals(p: &Palette, dark: bool) -> Visuals {
    let mut v = if dark { Visuals::dark() } else { Visuals::light() };
    v.panel_fill = p.bg;
    v.window_fill = p.surface;
    v.extreme_bg_color = p.surface;
    v.text_edit_bg_color = Some(p.surface);
    v.faint_bg_color = p.bg;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_shadow = Shadow {
        offset: [0, 12],
        blur: 36,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 140 } else { 50 }),
    };
    v.popup_shadow = Shadow {
        offset: [0, 4],
        blur: 14,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 110 } else { 35 }),
    };
    v.selection.bg_fill = p.accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, p.text);
    v.hyperlink_color = p.accent;
    v.weak_text_color = Some(p.text_weak);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.surface;
    w.noninteractive.weak_bg_fill = p.surface;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    for (state, fill, stroke) in [
        (&mut w.inactive, p.surface, p.border),
        (&mut w.hovered, p.surface_hover, p.text_weak),
        (&mut w.active, p.surface_hover, p.accent),
        (&mut w.open, p.surface_hover, p.border),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, stroke);
        state.fg_stroke = Stroke::new(1.0, p.text);
        state.expansion = 0.0;
    }
    for state in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        state.corner_radius = CornerRadius::same(6);
    }
    v
}

pub fn setup(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_visuals_of(Theme::Light, visuals(&LIGHT, false));
    ctx.set_visuals_of(Theme::Dark, visuals(&DARK, true));
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, bold(20.0)),
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.interact_size.y = 30.0;
        style.spacing.window_margin = Margin::same(16);
        style.spacing.menu_margin = Margin::same(6);
        style.spacing.scroll = egui::style::ScrollStyle {
            // A handle without a track, as the text area has.
            foreground_color: true,
            dormant_background_opacity: 0.0,
            active_background_opacity: 0.0,
            interact_background_opacity: 0.0,
            dormant_handle_opacity: 0.25,
            active_handle_opacity: 0.35,
            interact_handle_opacity: 0.5,
            ..egui::style::ScrollStyle::thin()
        };
        style.interaction.selectable_labels = false;
        // The mouse wheel scrolls the tab strip sideways without Shift.
        style.always_scroll_the_only_direction = true;
    });
    // Ctrl+Plus and Ctrl+Minus zoom the text, not the whole window.
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
}

/// Uses the Windows fonts, with egui's own fonts for symbols they do not have. A font that is
/// missing falls back to the regular one.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let mut add = |family: FontFamily, files: &[&str], rest: &[String]| {
        let mut names = rest.to_vec();
        let found = files
            .iter()
            .find_map(|file| Some((*file, std::fs::read(format!("C:/Windows/Fonts/{file}")).ok()?)));
        if let Some((file, bytes)) = found {
            fonts
                .font_data
                .insert(file.to_owned(), Arc::new(FontData::from_owned(bytes)));
            names.insert(0, file.to_owned());
        }
        fonts.families.insert(family, names.clone());
        names
    };
    let named = |name: &str| FontFamily::Name(name.into());
    let regular = add(FontFamily::Proportional, &["segoeui.ttf"], &fallback);
    add(named(BOLD), &["seguisb.ttf"], &regular);
    add(named(ITALIC), &["segoeuii.ttf"], &regular);
    add(named(BOLD_ITALIC), &["seguisbi.ttf"], &regular);
    add(named(ICONS), &["SegoeIcons.ttf", "segmdl2.ttf"], &fallback);
    // Signs that the code font does not have come from Segoe UI.
    let code = add(FontFamily::Monospace, &["consola.ttf"], &regular);
    add(named(CODE_BOLD), &["consolab.ttf"], &code);
    for (family, file) in [(TEXT_CODE, "consola.ttf"), (TEXT_CODE_BOLD, "consolab.ttf")] {
        add_lowered(&mut fonts, family, file, &code);
    }
    ctx.set_fonts(fonts);
    ctx.add_font_provider(Arc::new(egui_system_font_provider::SystemFontProvider::new()));
}

/// A font that is there already, moved down. A row centers the height of each font, which puts
/// the letters of the code font higher than those beside them.
fn add_lowered(fonts: &mut FontDefinitions, family: &str, file: &str, rest: &[String]) {
    let mut names = rest.to_vec();
    if let Some(data) = fonts.font_data.get(file) {
        let mut data = FontData::clone(data);
        data.tweak.y_offset_factor = 0.18;
        fonts.font_data.insert(family.to_owned(), Arc::new(data));
        names.insert(0, family.to_owned());
    }
    fonts.families.insert(FontFamily::Name(family.into()), names);
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

pub fn icons(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ICONS.into()))
}
