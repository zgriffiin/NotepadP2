//! Reading and writing the user's text files, and telling whether another program changed them.
//! Everything here waits for the disk, so it runs on threads.

use crate::diff;
use crate::doc::Edit;
use crate::encoding::{self, Count, Decoded, Encoding, Format, LineEnds, Problem};
use crate::fsutil::{follow_link, put, write_temp};
use crate::view::Prepared;
use ropey::Rope;
use serde::{Deserialize, Serialize};
use std::fs::{File, Metadata};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use std::time::Duration;

/// Larger files are refused: they could use up the memory, and with it the unsaved notes.
const LARGEST: u64 = 1 << 30;
/// How much of the start and the end of a file is compared to tell whether it only grew.
const EDGE: usize = 4096;
/// A file up to this size is compared whole.
const SMALL: u64 = 1 << 20;

/// The time and size of a file, which change when a program writes to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub modified: u64,
    pub size: u64,
}

impl Stamp {
    fn of(metadata: &Metadata) -> Self {
        Self {
            modified: metadata.last_write_time(),
            size: metadata.len(),
        }
    }

    /// The stamp of the file at `path`; `None` when there is no file.
    pub fn read(path: &Path) -> io::Result<Option<Self>> {
        match std::fs::metadata(path) {
            Ok(metadata) => Ok(Some(Self::of(&metadata))),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }
}

/// What a file held when it was last read or written.
#[derive(Clone)]
pub struct Base {
    pub text: Rope,
    pub format: Format,
    pub problem: Option<Problem>,
    /// The first and the last bytes of the file.
    start: Vec<u8>,
    end: Vec<u8>,
    /// Text was added from the end of the file, without reading the rest again.
    grown: bool,
}

impl Base {
    fn new(text: Rope, format: Format, problem: Option<Problem>, bytes: &[u8]) -> Self {
        Self {
            text,
            format,
            problem,
            start: bytes[..bytes.len().min(EDGE)].to_vec(),
            end: bytes[bytes.len().saturating_sub(EDGE)..].to_vec(),
            grown: false,
        }
    }
}

/// A file as it is on disk.
#[derive(Clone)]
pub struct Loaded {
    pub stamp: Stamp,
    pub base: Base,
}

/// A file with what a new tab needs to show it at once.
pub struct Opened {
    pub loaded: Loaded,
    pub prepared: Prepared,
}

/// What a look at a file on disk found, compared with its `Base`.
pub enum News {
    /// The same text. Its time may be another.
    Same(Stamp),
    /// Another text, with the edits that lead to it from the old one.
    Changed {
        loaded: Box<Loaded>,
        edits: Vec<Edit>,
        /// The text in the tab is this new text already.
        in_tab: bool,
    },
    Gone,
    /// It cannot be read now, as when another program locks it.
    Unknown,
}

pub enum NotSaved {
    /// Another program changed the file since it was read.
    Changed,
    /// The encoding of the file does not have this character.
    NoSuchCharacter(char),
    Failed(String),
}

/// What Windows says about an error, without its number.
pub fn reason(error: &io::Error) -> String {
    let text = error.to_string();
    let parts = text.split_once(" (os error ");
    let parts = parts.and_then(|(start, rest)| Some((start, rest.split_once(')')?.1)));
    parts.map_or(text.clone(), |(start, end)| format!("{start}{end}"))
}

pub fn open(path: &Path) -> Result<Opened, String> {
    let loaded = read(path)?;
    Ok(Opened {
        prepared: Prepared::new(&loaded.base.text),
        loaded,
    })
}

fn read(path: &Path) -> Result<Loaded, String> {
    if path.is_dir() {
        return Err("It is a folder.".into());
    }
    let file = File::open(path).map_err(|e| reason(&e))?;
    let mut stamp = Stamp::of(&file.metadata().map_err(|e| reason(&e))?);
    let mut bytes = Vec::new();
    if stamp.size <= LARGEST {
        bytes.reserve_exact(stamp.size as usize + 1);
        // One byte past the limit, so a file that grows meanwhile is noticed.
        let mut file = file.take(LARGEST + 1);
        file.read_to_end(&mut bytes).map_err(|e| reason(&e))?;
        stamp.size = bytes.len() as u64;
    }
    if stamp.size > LARGEST {
        return Err("It is larger than 1 GB.".into());
    }
    let Decoded { text, format, problem } = encoding::decode(&bytes);
    let base = Base::new(Rope::from_str(&text), format, problem, &bytes);
    Ok(Loaded { stamp, base })
}

/// Compares the file with what it held at `seen`. `text` is the text in the tab now.
pub fn look(path: &Path, seen: Option<Stamp>, base: Option<&Base>, text: &Rope) -> News {
    if let (Some(seen), Some(base)) = (seen, base)
        && let Some((loaded, added)) = growth(path, seen, base)
    {
        let end = base.text.len_chars();
        return News::Changed {
            loaded: Box::new(loaded),
            edits: vec![Edit::new(end..end, added)],
            in_tab: false,
        };
    }
    match settled(path) {
        Ok(true) => {}
        Ok(false) => return News::Gone,
        Err(_) => return News::Unknown,
    }
    let Ok(loaded) = read(path) else {
        return News::Unknown;
    };
    if base.is_some_and(|base| same(&loaded.base, base)) {
        return News::Same(loaded.stamp);
    }
    let old = base.map_or(text, |base| &base.text);
    News::Changed {
        edits: diff::edits(old, &loaded.base.text),
        in_tab: *text == loaded.base.text,
        loaded: Box::new(loaded),
    }
}

/// Text with a problem does not show every difference between two files.
fn same(a: &Base, b: &Base) -> bool {
    a.problem.is_none() && b.problem.is_none() && a.format == b.format && a.text == b.text
}

/// Waits until no program writes to the file, for about a second at most, and tells whether it
/// is there. Many programs empty or delete a file before they write the new version.
fn settled(path: &Path) -> io::Result<bool> {
    let mut stamp = Stamp::read(path)?;
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(120));
        let before = std::mem::replace(&mut stamp, Stamp::read(path)?);
        if stamp == before && stamp.is_some_and(|s| s.size > 0) {
            break;
        }
    }
    Ok(stamp.is_some())
}

/// The new version and the text that was added, when the file only grew, as a log does. Of a
/// large file it reads no more than the edges of what was there. `None` when only a full read can tell.
fn growth(path: &Path, seen: Stamp, base: &Base) -> Option<(Loaded, String)> {
    let mut file = File::open(path).ok()?;
    let mut stamp = Stamp::of(&file.metadata().ok()?);
    // The first line end decides about the format, and "\r" may be half of a line end.
    let format_known = base.text.len_lines() > 1 && base.format.ends != LineEnds::Cr && !base.end.ends_with(b"\r");
    if stamp.size <= seen.size || stamp.size > LARGEST || base.problem.is_some() || !format_known {
        return None;
    }
    let small = seen.size <= SMALL;
    let before = if small {
        encoding::encode(&base.text.to_string(), base.format).ok()?
    } else {
        base.start.clone()
    };
    let mut start = vec![0; before.len()];
    file.read_exact(&mut start).ok()?;
    let known = seen.size.checked_sub(base.end.len() as u64)?;
    file.seek(SeekFrom::Start(known)).ok()?;
    let mut end = Vec::new();
    file.take(LARGEST).read_to_end(&mut end).ok()?;
    let new = end.strip_prefix(base.end.as_slice())?;
    if start != before {
        return None;
    }
    let (added, used) = added_text(new, base)?;
    let end = &end[..base.end.len() + used];
    stamp.size = seen.size + used as u64;
    let mut text = base.text.clone();
    text.insert(text.len_chars(), &added);
    let base = Base {
        text,
        end: end[end.len().saturating_sub(EDGE)..].to_vec(),
        grown: base.grown || !small,
        ..base.clone()
    };
    Some((Loaded { stamp, base }, added))
}

/// The text of `new` bytes at the end of the file, and how many of them it uses: half a
/// character at the end waits for its other half. `None` when the format may have changed.
fn added_text(new: &[u8], base: &Base) -> Option<(String, usize)> {
    let mut used = new.len();
    match base.format.encoding {
        Encoding::Utf8 => {
            if let Err(error) = std::str::from_utf8(new) {
                used = error.error_len().is_none().then(|| error.valid_up_to())?;
            }
        }
        // The bytes before could be the start of a UTF-8 character that goes on here.
        Encoding::Windows1252 if !base.end[base.end.len().saturating_sub(3)..].is_ascii() => return None,
        _ => {}
    }
    let text = encoding::strictly(&new[..used], base.format.encoding)?;
    if base.format.ends == LineEnds::Lf {
        return Some((text, used));
    }
    let count = Count::of(&text);
    (count.lf == count.crlf).then(|| (encoding::without_cr(text), used))
}

/// What the file at a path must still hold for a save.
pub enum Expect {
    /// The user chose the place, so it does not matter what is there.
    Anything,
    /// What was read or saved last. A file that is gone is written again.
    This(Option<Stamp>, Option<Base>),
}

/// Writes the text, and returns what the file holds then. When another program changed the
/// file meanwhile, it is left as it is. A link stays a link: the file it leads to is written.
pub fn save(path: &Path, text: &Rope, format: Format, expect: &Expect) -> Result<Loaded, NotSaved> {
    let failed = |e: io::Error| NotSaved::Failed(reason(&e));
    let link = path;
    let path = &follow_link(link).map_err(failed)?;
    let bytes = encoding::encode(&text.to_string(), format).map_err(NotSaved::NoSuchCharacter)?;
    let there = match expect {
        Expect::Anything => None,
        Expect::This(seen, base) => Some(unchanged(path, *seen, base.as_ref(), path != link)?),
    };
    let (temp, written) = write_temp(path, &bytes).map_err(failed)?;
    // Writing a large file takes a while, so this looks again just before it is replaced.
    if let Some(there) = there
        && !Stamp::read(path).is_ok_and(|now| now == there)
    {
        let _ = std::fs::remove_file(&temp);
        return Err(NotSaved::Changed);
    }
    let expected = |old: &Metadata| there.is_none_or(|there| there == Some(Stamp::of(old)));
    if !put(path, &temp, expected).map_err(failed)? {
        return Err(NotSaved::Changed);
    }
    Ok(Loaded {
        stamp: Stamp::of(&written),
        base: Base::new(text.clone(), format, None, &bytes),
    })
}

/// The stamp of the file, when it still holds what it held before; `None` when it is gone. A link
/// may lead to another file now, so a stamp that is the same is not enough then.
fn unchanged(
    path: &Path,
    seen: Option<Stamp>,
    base: Option<&Base>,
    is_linked: bool,
) -> Result<Option<Stamp>, NotSaved> {
    let Some(now) = Stamp::read(path).map_err(|e| NotSaved::Failed(reason(&e)))? else {
        return Ok(None);
    };
    if seen == Some(now) && !is_linked && base.is_none_or(|base| !base.grown) {
        return Ok(Some(now));
    }
    let Some(base) = base else {
        return Err(NotSaved::Changed);
    };
    let loaded = read(path).map_err(NotSaved::Failed)?;
    // A stamp that is the same makes up for a problem in the text, and for a format that reads
    // in another way since the last save.
    let edges = |base: &Base| (base.start.clone(), base.end.clone());
    let is_kept = seen == Some(loaded.stamp) && loaded.base.text == base.text && edges(&loaded.base) == edges(base);
    if is_kept || same(&loaded.base, base) {
        Ok(Some(loaded.stamp))
    } else {
        Err(NotSaved::Changed)
    }
}
