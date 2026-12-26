//! The message a starting NotepadP2 sends to a running one: the files to open. Without files it
//! asks the window to come to the front.
//!
//! Layout, all numbers little-endian u32: the magic `NPP2`, the number of paths, then for each
//! path its length in UTF-16 units and the units. Paths travel as UTF-16 because a Windows path
//! can hold text that a `String` cannot.

use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

const MAGIC: &[u8; 4] = b"NPP2";
/// The most paths one message carries.
pub const MAX_PATHS: usize = 1024;
/// The longest path Windows accepts, in UTF-16 units.
pub const MAX_PATH_UNITS: usize = 32_767;
/// The largest message, in bytes. The receiver reads no more than this.
pub const MAX_BYTES: usize = 1 << 20;

/// Why a message was not made or not accepted.
#[derive(Debug, PartialEq, Eq)]
pub enum Invalid {
    TooLarge,
    BadMagic,
    TooManyPaths,
    Truncated,
    /// Empty, too long, not absolute, or with a NUL in it.
    BadPath,
    TrailingBytes,
}

/// The message for `paths`, which must be absolute: the receiver runs in another folder.
pub fn encode(paths: &[PathBuf]) -> Result<Vec<u8>, Invalid> {
    check_count(paths.len())?;
    let mut out = Vec::with_capacity(8 + paths.len() * 64);
    out.extend_from_slice(MAGIC);
    push_u32(&mut out, paths.len());
    for path in paths {
        let units: Vec<u16> = path.as_os_str().encode_wide().collect();
        check_path(&units)?;
        push_u32(&mut out, units.len());
        for unit in units {
            out.extend_from_slice(&unit.to_le_bytes());
        }
        if out.len() > MAX_BYTES {
            return Err(Invalid::TooLarge);
        }
    }
    Ok(out)
}

/// The paths in a message, or why it is not a valid one.
pub fn decode(bytes: &[u8]) -> Result<Vec<PathBuf>, Invalid> {
    if bytes.len() > MAX_BYTES {
        return Err(Invalid::TooLarge);
    }
    let mut rest = bytes;
    if take(&mut rest, 4)? != MAGIC {
        return Err(Invalid::BadMagic);
    }
    let count = take_u32(&mut rest)?;
    check_count(count)?;
    let mut paths = Vec::with_capacity(count);
    for _ in 0..count {
        let len = take_u32(&mut rest)?;
        if len == 0 || len > MAX_PATH_UNITS {
            return Err(Invalid::BadPath);
        }
        let units: Vec<u16> = take(&mut rest, len * 2)?
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        check_path(&units)?;
        paths.push(PathBuf::from(OsString::from_wide(&units)));
    }
    if !rest.is_empty() {
        return Err(Invalid::TrailingBytes);
    }
    Ok(paths)
}

fn check_count(count: usize) -> Result<(), Invalid> {
    if count > MAX_PATHS {
        return Err(Invalid::TooManyPaths);
    }
    Ok(())
}

fn check_path(units: &[u16]) -> Result<(), Invalid> {
    let absolute = std::path::Path::new(&OsString::from_wide(units)).is_absolute();
    if units.is_empty() || units.len() > MAX_PATH_UNITS || units.contains(&0) || !absolute {
        return Err(Invalid::BadPath);
    }
    Ok(())
}

fn push_u32(out: &mut Vec<u8>, n: usize) {
    // Callers checked `n` against limits far below u32::MAX.
    out.extend_from_slice(&u32::try_from(n).unwrap_or(u32::MAX).to_le_bytes());
}

fn take<'a>(rest: &mut &'a [u8], n: usize) -> Result<&'a [u8], Invalid> {
    if rest.len() < n {
        return Err(Invalid::Truncated);
    }
    let (head, tail) = rest.split_at(n);
    *rest = tail;
    Ok(head)
}

fn take_u32(rest: &mut &[u8]) -> Result<usize, Invalid> {
    let bytes = take(rest, 4)?;
    let n = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    usize::try_from(n).map_err(|_| Invalid::TooLarge)
}
