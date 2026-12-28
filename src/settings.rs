//! What the user chose, kept in `settings.json`. A setting that is missing has its default.

use crate::window_place::Place;
use serde::{Deserialize, Serialize};

pub const FILE: &str = "settings.json";
const TEXT_SIZE: f32 = 14.0;
/// The smallest and the largest text size.
pub const TEXT_SIZES: std::ops::RangeInclusive<f32> = 7.0..=56.0;
/// How many commands count as recently used.
const RECENT: usize = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TabsAt {
    #[default]
    Right,
    Top,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// What the line at the foot of a printed page says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrintFooter {
    NameAndPage,
    #[default]
    Page,
    Nothing,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub tabs_at: TabsAt,
    pub theme: Theme,
    pub wrap: bool,
    /// How much larger than normal the text is.
    pub zoom: f32,
    pub line_numbers: bool,
    pub print_footer: PrintFooter,
    /// Look for a newer version each time the app starts.
    pub update_check: bool,
    /// The width of the tab bar on the right.
    pub tabs_width: f32,
    /// The names of the commands last run from the commands box, the newest first.
    pub recent_commands: Vec<String>,
    /// Where the window was.
    pub window: Option<Place>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tabs_at: TabsAt::default(),
            theme: Theme::default(),
            wrap: true,
            zoom: 1.0,
            line_numbers: true,
            print_footer: PrintFooter::default(),
            update_check: false,
            tabs_width: 230.0,
            recent_commands: Vec::new(),
            window: None,
        }
    }
}

impl Settings {
    pub fn text_size(&self) -> f32 {
        (TEXT_SIZE * self.zoom).clamp(*TEXT_SIZES.start(), *TEXT_SIZES.end())
    }

    pub fn set_text_size(&mut self, size: f32) {
        self.zoom = size.clamp(*TEXT_SIZES.start(), *TEXT_SIZES.end()) / TEXT_SIZE;
    }

    pub fn used_command(&mut self, name: &str) {
        self.recent_commands.retain(|n| n != name);
        self.recent_commands.insert(0, name.to_owned());
        self.recent_commands.truncate(RECENT);
    }
}
