//! Writing files so that a failure never damages the file that is already there.

use std::fs::Metadata;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// How the names of temporary files start.
pub const TEMP: &str = ".notepadp2-";

/// True when two paths are the same text: Windows file names are not case sensitive, and `/`
/// and `\` mean the same. It never touches the file system.
pub fn same_path(a: &Path, b: &Path) -> bool {
    let text = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    text(a) == text(b)
}

/// Writes a new temporary file in the folder of `path` and flushes it to disk. Returns it with
/// its size and time, which it keeps when it is `put` in place.
pub fn write_temp(path: &Path, bytes: &[u8]) -> io::Result<(PathBuf, Metadata)> {
    let (temp, mut file) = create_temp(path)?;
    let written = file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| file.metadata());
    drop(file);
    match written {
        Ok(written) => Ok((temp, written)),
        Err(error) => {
            let _ = std::fs::remove_file(&temp);
            Err(error)
        }
    }
}

/// Replaces the file at `path` with the temporary file. When what was there is not `expected`,
/// it is put back, and the answer is false: another program wrote it at the last moment.
pub fn put(path: &Path, temp: &Path, expected: impl Fn(&Metadata) -> bool) -> io::Result<bool> {
    let backup = temp.with_extension("old");
    let Err(error) = replace(path, temp, &backup) else {
        // There is no backup when nothing was replaced.
        let Ok(old) = std::fs::metadata(&backup) else {
            return Ok(true);
        };
        if !expected(&old) {
            std::fs::rename(&backup, path).map_err(|error| {
                let message = format!("{error} The version of another program is in {}", backup.display());
                io::Error::new(error.kind(), message)
            })?;
            return Ok(false);
        }
        // The backup is the version the user just saved over.
        let _ = std::fs::remove_file(&backup);
        return Ok(true);
    };
    if !path.exists() {
        // A failed replace may have moved the target away; the temporary file may be the only
        // copy, so it stays.
        let message = format!("{error} The new file is in {}", temp.display());
        return Err(io::Error::new(error.kind(), message));
    }
    let _ = std::fs::remove_file(temp);
    Err(error)
}

/// Writes a file of the app: to a new temporary file, which then replaces it. A plain rename
/// has no moment without a file at `path`, also when the app is ended in the middle. It drops
/// the permissions and other data streams of the file before, which only matter for files of
/// the user.
pub fn replace_own(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let (temp, _) = write_temp(path, bytes)?;
    std::fs::rename(&temp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}

/// Creates a temporary file in the folder of `path`. Its name is short and does not depend on
/// the target's name, so it fits wherever the target fits. Creation is exclusive, so a file
/// that someone placed at the name is never written through or deleted; the next name is
/// tried instead. No one else can open the file while it is written.
fn create_temp(path: &Path) -> io::Result<(PathBuf, std::fs::File)> {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = path.parent().unwrap_or(Path::new(""));
    for n in 0..100 {
        let temp = dir.join(format!("{TEMP}{}-{n}.tmp", std::process::id()));
        // `replace` moves the old version to the backup name, so that name must be free too.
        if std::fs::symlink_metadata(temp.with_extension("old")).is_ok() {
            continue;
        }
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(&temp);
        match file {
            Ok(file) => return Ok((temp, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free temporary file name",
    ))
}

/// Moves `temp` over `target`. An existing target is replaced with `ReplaceFileW`, which keeps
/// the target's permissions and alternate data streams, such as Windows' "downloaded from the
/// internet" mark, so other programs still treat the file with care.
/// Permissions or streams that cannot be carried over do not stop the save; the file then
/// gets the folder's permissions, as a plain rename would give it.
///
/// The old version is moved to a backup name first, so it is never deleted before the new
/// file is in place: on most failures both files keep their names. After a success it is still
/// there.
fn replace(target: &Path, temp: &Path, backup: &Path) -> io::Result<()> {
    use windows_sys::Win32::Foundation::{
        ERROR_FILE_NOT_FOUND, ERROR_SYMLINK_NOT_SUPPORTED, ERROR_UNABLE_TO_MOVE_REPLACEMENT_2,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        REPLACEFILE_IGNORE_ACL_ERRORS, REPLACEFILE_IGNORE_MERGE_ERRORS, ReplaceFileW,
    };

    let (target_w, temp_w, backup_w) = (verbatim(target)?, verbatim(temp)?, verbatim(backup)?);
    // SAFETY: the three names are NUL-terminated UTF-16 strings that live until the call
    // returns, and the exclude and reserved arguments are null.
    let replaced = unsafe {
        ReplaceFileW(
            target_w.as_ptr(),
            temp_w.as_ptr(),
            backup_w.as_ptr(),
            REPLACEFILE_IGNORE_MERGE_ERRORS | REPLACEFILE_IGNORE_ACL_ERRORS,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if replaced != 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    match error.raw_os_error().and_then(|code| u32::try_from(code).ok()) {
        // There is no file to replace yet, or the target is a link, which a rename replaces
        // as before.
        Some(ERROR_FILE_NOT_FOUND | ERROR_SYMLINK_NOT_SUPPORTED) => std::fs::rename(temp, target),
        // The old version was moved to the backup name, but the new file was not moved in.
        Some(ERROR_UNABLE_TO_MOVE_REPLACEMENT_2) => finish_or_restore(target, temp, backup, error),
        // Any other failure leaves both files under their own names.
        _ => Err(error),
    }
}

/// Moves the new file in after a half-done replace, or else moves the old version back.
fn finish_or_restore(target: &Path, temp: &Path, backup: &Path, error: io::Error) -> io::Result<()> {
    if std::fs::rename(temp, target).is_ok() {
        return Ok(());
    }
    if std::fs::rename(backup, target).is_err() {
        let message = format!("{error} The original file is in {}", backup.display());
        return Err(io::Error::new(error.kind(), message));
    }
    Err(error)
}

/// `path` as an absolute, NUL-terminated `\\?\` path, so a Windows call accepts it beyond 260
/// characters, as the standard library's own file calls do.
fn verbatim(path: &Path) -> io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Prefix};

    let absolute = std::path::absolute(path)?;
    let wide: Vec<u16> = absolute.as_os_str().encode_wide().collect();
    // `\\server\share\…` becomes `\\?\UNC\server\share\…`; `C:\…` becomes `\\?\C:\…`.
    let (prefix, skip) = match absolute.components().next() {
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)) => (r"\\?\", 0),
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::UNC(..)) => (r"\\?\UNC", 1),
        _ => ("", 0),
    };
    Ok(prefix
        .encode_utf16()
        .chain(wide[skip..].iter().copied())
        .chain([0])
        .collect())
}

/// A file name for a note with this title.
pub fn file_name(title: &str, extension: &str) -> String {
    let name: String = title
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                ' '
            } else {
                c
            }
        })
        .take(60)
        .collect();
    format!("{}.{extension}", name.trim().trim_end_matches('.'))
}
