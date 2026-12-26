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
        return decoded(text, encoding, bom, None);
    }
    let cut_off = encoding == Encoding::Utf8 && ends_inside_a_character(body);
    if cut_off || encoding != Encoding::Utf8 {
        return decoded(loosely(body, encoding), encoding, bom, Some(Problem::Unreadable));
    }
    decoded(from_windows_1252(bytes), Encoding::Windows1252, false, None)
}

fn decoded(text: String, encoding: Encoding, bom: bool, problem: Option<Problem>) -> Decoded {
    let count = Count::of(&text);
    let ends = if count.lf == 0 && count.cr > 0 {
        LineEnds::Cr
    } else if count.lf == count.crlf {
        LineEnds::CrLf
    } else {
        LineEnds::Lf
    };
    let no_text = count.holds_no_text(&text).then_some(Problem::NotText);
    Decoded {
        text: match ends {
            LineEnds::Lf => text,
            LineEnds::CrLf => without_cr(text),
            LineEnds::Cr => text.replace('\r', "\n"),
        },
        format: Format { encoding, bom, ends },
        problem: problem.or(no_text),
    }
}

/// What a text holds of the characters that tell about its format. One pass over the bytes finds
/// them all, because files can be large.
#[derive(Default)]
pub struct Count {
    pub lf: usize,
    pub crlf: usize,
    cr: usize,
    /// Control characters that text does not use.
    strange: usize,
}

impl Count {
    pub fn of(text: &str) -> Self {
        let mut count = Self::default();
        let mut before = 0;
        for byte in text.bytes() {
            match byte {
                b'\n' => {
                    count.lf += 1;
                    count.crlf += usize::from(before == b'\r');
                }
                b'\r' => count.cr += 1,
                b'\t' | 0x08 | 0x0C | 0x1B => {}
                0..=0x1F | 0x7F => count.strange += 1,
                _ => {}
            }
            before = byte;
        }
        count
    }

    /// True when more than one byte in twenty is a control character that text does not use.
    /// A few, as in some logs, do no harm: they are kept like any other character.
    fn holds_no_text(&self, text: &str) -> bool {
        self.strange > 4 && self.strange * 20 > text.len()
    }
}

/// Makes "\n" of every "\r\n", in place.
pub fn without_cr(text: String) -> String {
    let mut bytes = text.into_bytes();
    let mut kept = 0;
    for at in 0..bytes.len() {
        if bytes[at] != b'\r' || bytes.get(at + 1) != Some(&b'\n') {
            bytes[kept] = bytes[at];
            kept += 1;
        }
    }
    bytes.truncate(kept);
    String::from_utf8(bytes).expect("UTF-8 stays valid without an ASCII character")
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
    (!Count::of(&text).holds_no_text(&text)).then_some(encoding)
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
