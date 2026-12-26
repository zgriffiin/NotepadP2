//! Turns the bytes of a file into text and back, so that a file that is saved without a change
//! keeps every byte.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Encoding {
    #[default]
    Utf8,
    Utf16Le,
    Utf16Be,
    /// What is not UTF-8. Every byte has a character, so any file can be kept this way.
    Windows1252,
}

/// What a "\n" of the text is in the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineEnds {
    /// "\n". Also for a file with several kinds: its text keeps the "\r" characters, so a save
    /// changes no line that the user did not change.
    Lf,
    /// "\r\n", as Windows programs write. New files get it.
    #[default]
    CrLf,
    /// "\r", as very old Mac files have.
    Cr,
}

/// How a file stores its text, so a save keeps it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Format {
    pub encoding: Encoding,
    /// The file starts with a byte order mark.
    pub bom: bool,
    pub ends: LineEnds,
}

/// Why a file is shown but not edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// It holds something else than text, such as a program or a picture.
    NotText,
    /// Parts of it are no characters, so a save could not write them back.
    Unreadable,
}

pub struct Decoded {
    pub text: String,
    pub format: Format,
    pub problem: Option<Problem>,
}

const BOMS: [(&[u8], Encoding); 3] = [
    (b"\xEF\xBB\xBF", Encoding::Utf8),
    (b"\xFF\xFE", Encoding::Utf16Le),
    (b"\xFE\xFF", Encoding::Utf16Be),
];

/// The characters of the bytes 0x80 to 0x9F. The five bytes that Windows leaves undefined stand
/// for the control characters with their numbers, as in web browsers.
const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘', '’',
    '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
];

pub fn decode(bytes: &[u8]) -> Decoded {
    let marked = BOMS.iter().find(|(bom, _)| bytes.starts_with(bom));
    let (encoding, bom) = match marked {
        Some((_, encoding)) => (*encoding, true),
        None => (utf16_without_mark(bytes).unwrap_or(Encoding::Utf8), false),
    };
    let body = marked.map_or(bytes, |(bom, _)| &bytes[bom.len()..]);
    if let Some(text) = strictly(body, encoding) {
        let problem = holds_no_text(&text).then_some(Problem::NotText);
        return decoded(&text, encoding, bom, problem);
    }
    let cut_off = encoding == Encoding::Utf8 && ends_inside_a_character(body);
    if cut_off || encoding != Encoding::Utf8 {
        return decoded(&loosely(body, encoding), encoding, bom, Some(Problem::Unreadable));
    }
    let text = from_windows_1252(bytes);
    let problem = holds_no_text(&text).then_some(Problem::NotText);
    decoded(&text, Encoding::Windows1252, false, problem)
}

fn decoded(text: &str, encoding: Encoding, bom: bool, problem: Option<Problem>) -> Decoded {
    let ends = line_ends(text);
    let text = match ends {
        LineEnds::Lf => text.to_owned(),
        LineEnds::CrLf => text.replace("\r\n", "\n"),
        LineEnds::Cr => text.replace('\r', "\n"),
    };
    Decoded {
        text,
        format: Format { encoding, bom, ends },
        problem,
    }
}

fn line_ends(text: &str) -> LineEnds {
    let ends = text.matches('\n').count();
    if ends == 0 && text.contains('\r') {
        LineEnds::Cr
    } else if ends == text.matches("\r\n").count() {
        LineEnds::CrLf
    } else {
        LineEnds::Lf
    }
}

/// The text of bytes that are all right in `encoding`.
pub fn strictly(bytes: &[u8], encoding: Encoding) -> Option<String> {
    match encoding {
        Encoding::Utf8 => std::str::from_utf8(bytes).ok().map(str::to_owned),
        Encoding::Windows1252 => Some(from_windows_1252(bytes)),
        Encoding::Utf16Le | Encoding::Utf16Be => {
            let whole = bytes.len().is_multiple_of(2);
            whole
                .then(|| String::from_utf16(&units(bytes, encoding)).ok())
                .flatten()
        }
    }
}

/// The text with a replacement character for what cannot be read.
fn loosely(bytes: &[u8], encoding: Encoding) -> String {
    match encoding {
        Encoding::Utf16Le | Encoding::Utf16Be => String::from_utf16_lossy(&units(bytes, encoding)),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn units(bytes: &[u8], encoding: Encoding) -> Vec<u16> {
    let unit = if encoding == Encoding::Utf16Le {
        u16::from_le_bytes
    } else {
        u16::from_be_bytes
    };
    bytes.chunks_exact(2).map(|pair| unit([pair[0], pair[1]])).collect()
}

fn from_windows_1252(bytes: &[u8]) -> String {
    let char = |&byte: &u8| match byte {
        0x80..=0x9F => WINDOWS_1252[usize::from(byte - 0x80)],
        _ => char::from(byte),
    };
    bytes.iter().map(char).collect()
}

/// True for UTF-8 text that stops in the middle of a character, as when a program is still
/// writing it. The text before must prove that it is UTF-8: "é" at the end of a Windows-1252
/// file looks the same.
fn ends_inside_a_character(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes)
        .is_err_and(|error| error.error_len().is_none() && !bytes[..error.valid_up_to()].is_ascii())
}

/// Tells UTF-16 without a byte order mark: in most languages every second byte of many
/// characters is zero, and no other byte is.
fn utf16_without_mark(bytes: &[u8]) -> Option<Encoding> {
    let start = &bytes[..bytes.len().min(4096) & !1];
    let zeros = |from: usize| start.iter().skip(from).step_by(2).filter(|b| **b == 0).count();
    let (even, odd) = (zeros(0), zeros(1));
    let many = |count: usize| count * 4 > start.len() / 2;
    let encoding = match (even, odd) {
        (0, odd) if many(odd) => Encoding::Utf16Le,
        (even, 0) if many(even) => Encoding::Utf16Be,
        _ => return None,
    };
    let text = strictly(bytes, encoding)?;
    (!holds_no_text(&text)).then_some(encoding)
}

/// True when more than one character in twenty is a control character that text does not use.
/// A few, as in some logs, do no harm: they are kept like any other character.
fn holds_no_text(text: &str) -> bool {
    let used = ['\t', '\n', '\r', '\u{8}', '\u{C}', '\u{1B}'];
    let strange = text
        .chars()
        .filter(|c| c.is_ascii_control() && !used.contains(c))
        .count();
    strange * 20 > text.chars().count()
}

/// The bytes of `text` in `format`, or the first character that the encoding does not have.
pub fn encode(text: &str, format: Format) -> Result<Vec<u8>, char> {
    let text = match format.ends {
        LineEnds::Lf => text.to_owned(),
        LineEnds::CrLf => text.replace('\n', "\r\n"),
        LineEnds::Cr => text.replace('\n', "\r"),
    };
    let bom = BOMS.iter().find(|(_, e)| format.bom && *e == format.encoding);
    let mut bytes = bom.map_or_else(Vec::new, |(bom, _)| bom.to_vec());
    match format.encoding {
        Encoding::Utf8 => bytes.extend(text.into_bytes()),
        Encoding::Utf16Le => bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes)),
        Encoding::Utf16Be => bytes.extend(text.encode_utf16().flat_map(u16::to_be_bytes)),
        Encoding::Windows1252 => {
            for c in text.chars() {
                bytes.push(windows_1252_byte(c).ok_or(c)?);
            }
        }
    }
    Ok(bytes)
}

fn windows_1252_byte(c: char) -> Option<u8> {
    match u32::from(c) {
        code @ (0..=0x7F | 0xA0..=0xFF) => u8::try_from(code).ok(),
        _ => {
            let at = WINDOWS_1252.iter().position(|&other| other == c)?;
            u8::try_from(at + 0x80).ok()
        }
    }
}
