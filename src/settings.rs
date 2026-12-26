//! What the user chose, kept in `settings.json`. A setting that is missing has its default.

use serde::{Deserialize, Serialize};

pub const FILE: &str = "settings.json";
const TEXT_SIZE: f32 = 14.0;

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub tabs_at: TabsAt,
    pub theme: Theme,
    pub wrap: bool,
    /// How much larger than normal the text is.
    pub zoom: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tabs_at: TabsAt::default(),
            theme: Theme::default(),
            wrap: true,
            zoom: 1.0,
        }
    }
}

impl Settings {
    pub fn text_size(&self) -> f32 {
        TEXT_SIZE * self.zoom.clamp(0.5, 4.0)
    }
}
