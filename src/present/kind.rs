//! What kind of text a file holds, which decides how it is shown.

use super::{Plain, Presenter};
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Plain,
    Markdown,
    Xml,
    Json,
    Sql,
    Yaml,
    /// Settings with a name and a value on each line, such as .ini files.
    Config,
    Log,
    /// Program code of any language, such as .js, .py and .ps1.
    Code,
}

impl Kind {
    /// The kind of a file with this name. A note, which has no name, is plain text.
    pub fn of(path: Option<&Path>) -> Self {
        let extension = path.and_then(Path::extension).unwrap_or_default();
        match extension.to_string_lossy().to_lowercase().as_str() {
            "md" | "markdown" => Self::Markdown,
            "xml" | "xsd" | "xsl" | "xslt" | "config" | "html" | "htm" | "svg" => Self::Xml,
            "json" | "jsonc" | "ionapi" => Self::Json,
            "sql" => Self::Sql,
            "yaml" | "yml" => Self::Yaml,
            "ini" | "cfg" | "conf" | "toml" | "properties" | "env" => Self::Config,
            "log" => Self::Log,
            "js" | "mjs" | "cjs" | "ts" | "py" | "ps1" | "sh" | "bat" | "cmd" | "rs" | "css" | "java" | "cs" => {
                Self::Code
            }
            _ => Self::Plain,
        }
    }

    /// The presenter for this kind of text.
    pub fn presenter(self) -> Box<dyn Presenter> {
        match self {
            Self::Markdown => Box::<super::markdown::Markdown>::default(),
            _ => Box::new(Plain),
        }
    }
}
