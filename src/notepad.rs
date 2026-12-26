//! Reads the open tabs of Notepad++: its list of tabs in `session.xml`, and the text it has not
//! saved in the folder `backup`. Nothing there is ever written, or opened for writing.

use crate::files::{self, Loaded, Stamp};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A tab of Notepad++.
pub struct Tab {
    /// The file it holds; `None` for a note.
    pub path: Option<PathBuf>,
    /// The name of a note.
    pub name: String,
    /// The name of the file in `backup` with its unsaved text.
    pub unsaved: Option<String>,
    pub loaded: Result<Loaded, String>,
    pub pinned: bool,
    pub in_view: bool,
    /// Where the selection starts, and the caret, in characters.
    pub anchor: usize,
    pub head: usize,
    /// The first line in view.
    pub line: usize,
}

type Attributes = HashMap<String, String>;

/// `%APPDATA%\Notepad++`.
pub fn default_folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Notepad++"))
}

/// How many tabs there are to import.
pub fn count(folder: &Path) -> usize {
    let tabs = session(folder).unwrap_or_default();
    tabs.iter().filter(|(tab, _)| has_content(tab)).count()
}

/// Reads all tabs, in their order. The files are read side by side, because one of them can be
/// on a slow network.
pub fn read(folder: &Path) -> Result<Vec<Tab>, String> {
    let tabs = session(folder)?;
    let read = |(tab, in_view): &(Attributes, bool)| read_tab(folder, tab, *in_view);
    Ok(std::thread::scope(|scope| {
        let threads: Vec<_> = tabs
            .iter()
            .filter(|(tab, _)| has_content(tab))
            .map(|tab| scope.spawn(move || read(tab)))
            .collect();
        threads.into_iter().filter_map(|t| t.join().ok()).collect()
    }))
}

/// The entries of the session, each with true for the tab in view.
fn session(folder: &Path) -> Result<Vec<(Attributes, bool)>, String> {
    let path = folder.join("session.xml");
    let mut tries = 0;
    let xml = loop {
        let xml = match std::fs::read(&path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.to_string()),
        };
        // Notepad++ writes the file every few seconds, so it can be half there.
        if xml.contains("</NotepadPlus>") {
            break xml;
        }
        tries += 1;
        if tries == 5 {
            return Err("Its list of tabs is damaged.".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let (mut tabs, mut active_view, mut view, mut index, mut active) = (Vec::new(), 0, 0, 0, 0);
    for tag in xml.split('<').filter_map(|part| part.split('>').next()) {
        let attributes = attributes(tag);
        let number = |name| number(&attributes, name);
        match tag.split_whitespace().next() {
            Some("Session") => active_view = number("activeView"),
            Some("mainView") => (view, index, active) = (0, 0, number("activeIndex")),
            Some("subView") => (view, index, active) = (1, 0, number("activeIndex")),
            Some("File") => {
                tabs.push((attributes, view == active_view && index == active));
                index += 1;
            }
            _ => {}
        }
    }
    Ok(tabs)
}

/// The attributes of a tag. The values are always in quotes, with the signs of XML escaped.
fn attributes(tag: &str) -> Attributes {
    let mut found = Attributes::new();
    let mut rest = tag;
    while let Some((name, value)) = rest.split_once("=\"") {
        let Some((value, after)) = value.split_once('"') else {
            break;
        };
        let name = name.split_whitespace().last().unwrap_or_default();
        found.insert(name.to_owned(), unescape(value));
        rest = after;
    }
    found
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let sign = rest.find(';').and_then(|end| Some((sign(&rest[1..end])?, end + 1)));
        let (sign, length) = sign.unwrap_or(('&', 1));
        out.push(sign);
        rest = &rest[length..];
    }
    out + rest
}

fn sign(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix('x') {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => number.parse(),
            };
            char::from_u32(code.ok()?)
        }
    }
}

fn number(tab: &Attributes, name: &str) -> i64 {
    tab.get(name).and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn text<'a>(tab: &'a Attributes, name: &str) -> &'a str {
    tab.get(name).map_or("", String::as_str)
}

/// False for an empty note, which has neither a file nor unsaved text.
fn has_content(tab: &Attributes) -> bool {
    !text(tab, "backupFilePath").is_empty() || Path::new(text(tab, "filename")).is_absolute()
}

fn read_tab(folder: &Path, tab: &Attributes, in_view: bool) -> Tab {
    let name = text(tab, "filename");
    let path = Some(PathBuf::from(name)).filter(|path| path.is_absolute());
    let unsaved = Path::new(text(tab, "backupFilePath")).file_name();
    let unsaved = unsaved.map(|name| name.to_string_lossy().into_owned());
    let loaded = match (&unsaved, &path) {
        (Some(unsaved), _) => files::read(&folder.join("backup").join(unsaved)).map(|loaded| Loaded {
            stamp: path.as_deref().and_then(|path| base(path, tab)),
            ..loaded
        }),
        (None, Some(path)) => files::read(path),
        (None, None) => Err("It has no text.".into()),
    };
    let at = |name| {
        let loaded = loaded.as_ref().ok();
        loaded.map_or(0, |l| characters(l, number(tab, name)))
    };
    Tab {
        anchor: at("startPos"),
        head: at("endPos"),
        line: usize::try_from(number(tab, "firstVisibleLine")).unwrap_or(0),
        name: name.to_owned(),
        path,
        unsaved,
        loaded,
        pinned: text(tab, "tabPinned") == "yes",
        in_view,
    }
}

/// The version of the file that Notepad++ read, before the changes that are not saved. It only
/// knows its time, so the size is that of the file now, and 0 when the time is another one.
fn base(path: &Path, tab: &Attributes) -> Option<Stamp> {
    let half = |name| number(tab, name) as u32;
    let modified =
        u64::from(half("originalFileLastModifTimestampHigh")) << 32 | u64::from(half("originalFileLastModifTimestamp"));
    let now = Stamp::of(path).filter(|now| now.modified == modified);
    Some(now.unwrap_or(Stamp { modified, size: 0 }))
}

/// How many characters of the text the first `bytes` bytes are. Notepad++ counts in the bytes
/// of UTF-8, with both signs of a line end.
fn characters(loaded: &Loaded, bytes: i64) -> usize {
    let line_end = if loaded.format.crlf { 2 } else { 1 };
    let mut left = usize::try_from(bytes).unwrap_or(0);
    let fits = |c: &char| {
        let size = if *c == '\n' { line_end } else { c.len_utf8() };
        let fits = left >= size;
        left = left.saturating_sub(size);
        fits
    };
    loaded.text.chars().take_while(fits).count()
}
