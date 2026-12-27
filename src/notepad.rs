//! Reads the open tabs of Notepad++: its list of tabs in `session.xml`, and the text it has not
//! saved in the folder `backup`. Nothing there is ever written, or opened for writing.

use crate::encoding::{Encoding, LineEnds};
use crate::files::{self, Base, Opened, Stamp};
use ropey::Rope;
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
    pub opened: Result<Opened, String>,
    /// The number of its unsaved text (`hash`).
    pub hash: u64,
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
    let opened = match (&unsaved, &path) {
        (Some(unsaved), _) => read_unsaved(&folder.join("backup").join(unsaved), path.as_deref(), tab),
        (None, Some(path)) => files::open(path),
        (None, None) => Err("It has no text.".into()),
    };
    let at = |name| {
        let opened = opened.as_ref().ok();
        opened.map_or(0, |o| characters(&o.loaded.base, number(tab, name)))
    };
    Tab {
        hash: opened.as_ref().map_or(0, |o| hash(&o.loaded.base.text)),
        anchor: at("startPos"),
        head: at("endPos"),
        line: usize::try_from(number(tab, "firstVisibleLine")).unwrap_or(0),
        name: name.to_owned(),
        path,
        unsaved,
        opened,
        pinned: text(tab, "tabPinned") == "yes",
        in_view,
    }
}

/// A number for a text that stays the same in later versions of the app (FNV-1a).
pub fn hash(text: &Rope) -> u64 {
    text.chars().fold(0xcbf2_9ce4_8422_2325, |hash, c| {
        (hash ^ u64::from(u32::from(c))).wrapping_mul(0x0100_0000_01b3)
    })
}

fn read_unsaved(backup: &Path, path: Option<&Path>, tab: &Attributes) -> Result<Opened, String> {
    let mut opened = files::open(backup)?;
    if opened.loaded.base.problem.is_some() {
        return Err("It is not a text.".into());
    }
    if let Some(path) = path {
        opened.loaded.stamp = version(path, tab);
    }
    Ok(opened)
}

/// The version of the file that Notepad++ read, before the changes that are not saved. It only
/// knows its time, so the size is that of the file now, and 0 when the time is another one.
fn version(path: &Path, tab: &Attributes) -> Stamp {
    let half = |name| number(tab, name) as u32;
    let modified =
        u64::from(half("originalFileLastModifTimestampHigh")) << 32 | u64::from(half("originalFileLastModifTimestamp"));
    let now = Stamp::read(path).ok().flatten();
    now.filter(|now| now.modified == modified)
        .unwrap_or(Stamp { modified, size: 0 })
}

/// How many characters of the text the first `bytes` bytes are. Notepad++ counts in the bytes
/// of UTF-8, or in characters in a text of an older encoding, with both signs of a line end.
fn characters(base: &Base, bytes: i64) -> usize {
    let line_end = if base.format.ends == LineEnds::CrLf { 2 } else { 1 };
    let wide = base.format.encoding != Encoding::Windows1252;
    let mut left = usize::try_from(bytes).unwrap_or(0);
    let fits = |c: &char| {
        let size = match c {
            '\n' => line_end,
            c if wide => c.len_utf8(),
            _ => 1,
        };
        let fits = left >= size;
        left = left.saturating_sub(size);
        fits
    };
    base.text.chars().take_while(fits).count()
}
