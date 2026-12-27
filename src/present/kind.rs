//! What kind of text a file holds, which decides how it is shown.

use super::{Colored, Plain, Presenter};
use crate::syntax::Language;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Plain,
    Markdown,
    Xml,
    /// Like XML, but tags may stay open, and spaces between tags show.
    Html,
    Json,
    /// JSON that may have comments and commas at the end of a list.
    JsonWithComments,
    Sql,
    Yaml,
    /// Settings with a name and a value on each line, such as .ini files.
    Config,
    Log,
    /// Program code in this language.
    Code(Language),
}

impl Kind {
    /// The kind of a file with this name. A note, which has no name, is plain text.
    pub fn of(path: Option<&Path>) -> Self {
        let name = path.and_then(Path::file_name).unwrap_or_default().to_string_lossy();
        // Also of a file whose name is only that, as ".env".
        let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
        match extension.to_lowercase().as_str() {
            "md" | "markdown" => Self::Markdown,
            "xml" | "xsd" | "xsl" | "xslt" | "config" | "svg" => Self::Xml,
            "html" | "htm" => Self::Html,
            "json" | "ionapi" => Self::Json,
            "jsonc" => Self::JsonWithComments,
            "sql" => Self::Sql,
            "yaml" | "yml" => Self::Yaml,
            "ini" | "cfg" | "conf" | "toml" | "properties" | "env" => Self::Config,
            "log" => Self::Log,
            "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "rs" | "java" | "cs" => Self::Code(Language::Braces),
            "py" => Self::Code(Language::Python),
            "ps1" | "psm1" => Self::Code(Language::PowerShell),
            "sh" => Self::Code(Language::Shell),
            "bat" | "cmd" => Self::Code(Language::Batch),
            "css" => Self::Code(Language::Css),
            _ => Self::Plain,
        }
    }

    /// The language whose colors the text has.
    pub fn language(self) -> Option<Language> {
        Some(match self {
            Self::Plain | Self::Markdown => return None,
            Self::Xml => Language::Xml,
            Self::Html => Language::Html,
            Self::Json | Self::JsonWithComments => Language::Json,
            Self::Sql => Language::Sql,
            Self::Yaml => Language::Yaml,
            Self::Config => Language::Settings,
            Self::Log => Language::Log,
            Self::Code(language) => language,
        })
    }

    /// The presenter for this kind of text.
    pub fn presenter(self) -> Box<dyn Presenter> {
        match self.language() {
            _ if self == Self::Markdown => Box::<super::markdown::Markdown>::default(),
            Some(language) => Box::new(Colored::new(language)),
            None => Box::new(Plain),
        }
    }
}
