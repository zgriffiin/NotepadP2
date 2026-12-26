//! Reading and writing text files, on threads of their own.

use crate::fsutil::write_atomically;
use std::path::Path;

/// How a file stores its text, so a save keeps it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Format {
    /// Lines end with "\r\n". In a file with both kinds, the text keeps its "\r" characters
    /// and this is false, so a save changes no line the user did not change.
    pub crlf: bool,
    /// The file starts with a UTF-8 byte order mark.
    pub bom: bool,
}

pub struct Loaded {
    pub text: String,
    pub format: Format,
}

const BOM: &[u8] = b"\xEF\xBB\xBF";

pub fn read(path: &Path) -> Result<Loaded, String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let bom = bytes.starts_with(BOM);
    let text = std::str::from_utf8(if bom { &bytes[BOM.len()..] } else { &bytes })
        .map_err(|_| "It is not a UTF-8 text file.".to_owned())?;
    let ends = text.matches('\n').count();
    let crlf = ends > 0 && ends == text.matches("\r\n").count();
    let text = if crlf {
        text.replace("\r\n", "\n")
    } else {
        text.to_owned()
    };
    Ok(Loaded {
        text,
        format: Format { crlf, bom },
    })
}

pub fn write(path: &Path, text: &str, format: Format) -> Result<(), String> {
    let mut bytes = if format.bom { BOM.to_vec() } else { Vec::new() };
    if format.crlf {
        bytes.extend(text.replace('\n', "\r\n").into_bytes());
    } else {
        bytes.extend(text.as_bytes());
    }
    write_atomically(path, &bytes).map_err(|error| error.to_string())
}
