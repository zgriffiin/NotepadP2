//! Writing files so that a failure never damages the file that is already there.

use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How the names of temporary files start.
pub const TEMP: &str = ".notepadp2-";
/// How they end: the new file, and the names that `put` needs beside it.
const TEMPORARY: &str = "tmp";
const NEXT: &str = "next";
const OLD: &str = "old";
const ASIDE: &str = "aside";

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

/// How long a save waits for another program that has the file open.
const PATIENCE: Duration = Duration::from_secs(1);

/// Replaces the file at `path` with the temporary file, which is gone afterwards. When what is
/// there is not `expected`, it stays as it is, and the answer is false: another program wrote
/// it at the last moment.
pub fn put(path: &Path, temp: &Path, expected: impl Fn(&Metadata) -> bool) -> io::Result<bool> {
    let end = Instant::now() + PATIENCE;
    let mut new = None;
    let done = loop {
        match attempt(path, temp, &mut new, &expected) {
            Err(error) if passes(&error) && Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(20));
            }
            done => break done,
        }
    };
    if done.is_ok() || path.exists() {
        for end in [TEMPORARY, NEXT, OLD, ASIDE] {
            let _ = std::fs::remove_file(temp.with_extension(end));
        }
        return done;
    }
    // One of the files beside it may be the only copy, so they stay.
    done.map_err(|error| {
        let message = format!(
            "{error} Look for the file under the name {}",
            temp.with_extension("*").display()
        );
        io::Error::new(error.kind(), message)
    })
}

/// True when another program is using the file, or created it just now.
fn passes(error: &io::Error) -> bool {
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS, ERROR_SHARING_VIOLATION};
    matches!(
        code(error),
        Some(ERROR_SHARING_VIOLATION | ERROR_ALREADY_EXISTS | ERROR_FILE_EXISTS)
    )
}

/// Tries once. `new` is the name of the new file once it is ready to be moved to `path`.
fn attempt(
    path: &Path,
    temp: &Path,
    new: &mut Option<PathBuf>,
    expected: impl Fn(&Metadata) -> bool,
) -> io::Result<bool> {
    if new.is_none() {
        *new = prepare(path, temp)?;
    }
    let held = match hold(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let new = new.as_deref().unwrap_or(temp);
            // A link whose target is gone is replaced itself.
            let done = if path.is_symlink() {
                std::fs::rename(new, path)
            } else {
                move_to_free_name(new, path)
            };
            return done.map(|()| true);
        }
        held => held?,
    };
    // No one writes to the file from here on, so this is the time to compare it.
    if !expected(&held.metadata()?) {
        return Ok(false);
    }
    replace(path, temp, new.as_deref(), expected)
}

/// Opens the file so that no other program can write to it until the handle is closed. It
/// fails while another program has the file open to write.
fn hold(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ};
    OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .open(path)
}

/// Gives the new file what `take_over` takes from the old one, and returns its name then. The
/// old file stays in place, because this works on a second name of it. The answer is `None`
/// when it cannot have a second name, as on some drives and in some cloud folders.
fn prepare(path: &Path, temp: &Path) -> io::Result<Option<PathBuf>> {
    let next = temp.with_extension(NEXT);
    match std::fs::hard_link(path, &next) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Some(temp.to_owned())),
        Err(error) if passes(&error) => return Err(error),
        Err(_) => return Ok(None),
    }
    let taken = take_over(&next, temp).inspect_err(|_| {
        // The next try starts again.
        let _ = std::fs::remove_file(&next);
        let _ = std::fs::remove_file(temp.with_extension(OLD));
    });
    Ok(Some(if taken? { next } else { temp.to_owned() }))
}

/// Replaces the held file at `path` without overwriting anything: the old file moves aside, and
/// then the new one moves in. The answer is false when another program puts its own file at
/// `path` just before or in between. That file stays.
fn replace(path: &Path, temp: &Path, new: Option<&Path>, expected: impl Fn(&Metadata) -> bool) -> io::Result<bool> {
    let (aside, old) = (temp.with_extension(ASIDE), temp.with_extension(OLD));
    move_to_free_name(path, &aside)?;
    // A program that saves by renaming can do so while the file is held.
    if !std::fs::metadata(&aside).is_ok_and(|old| expected(&old)) {
        return match move_to_free_name(&aside, path) {
            Err(error) if !path.exists() => Err(error),
            _ => Ok(false),
        };
    }
    let (new, original) = match new {
        Some(new) => (Ok(new), &aside),
        None => match take_over(&aside, temp) {
            Ok(true) => (Ok(aside.as_path()), &old),
            Ok(false) => (Ok(temp), &aside),
            Err(error) => (Err(error), if aside.exists() { &aside } else { &old }),
        },
    };
    let Err(error) = new.and_then(|new| move_to_free_name(new, path)) else {
        return Ok(true);
    };
    if move_to_free_name(original, path).is_err() && path.exists() {
        return Ok(false);
    }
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
fn create_temp(path: &Path) -> io::Result<(PathBuf, File)> {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = path.parent().unwrap_or(Path::new(""));
    for n in 0..100 {
        let temp = dir.join(format!("{TEMP}{}-{n}.{TEMPORARY}", std::process::id()));
        let taken = |end| std::fs::symlink_metadata(temp.with_extension(end)).is_ok();
        if [NEXT, OLD, ASIDE].into_iter().any(taken) {
            continue;
        }
        let file = OpenOptions::new()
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

/// Gives the new file at `temp` the permissions and alternate data streams of the file at
/// `place`, such as Windows' "downloaded from the internet" mark, so other programs still treat
/// it with care. Then the new file is at `place`, and the old one has the name `OLD`.
/// Permissions or streams that cannot be carried over do not stop the save.
///
/// `ReplaceFileW` has a moment without a file at `place`, and overwrites what another program
/// creates there then. So `place` is never the name that other programs use.
///
/// The answer is false for a link, which cannot be replaced this way.
fn take_over(place: &Path, temp: &Path) -> io::Result<bool> {
    use windows_sys::Win32::Foundation::ERROR_SYMLINK_NOT_SUPPORTED;
    use windows_sys::Win32::Storage::FileSystem::{
        REPLACEFILE_IGNORE_ACL_ERRORS, REPLACEFILE_IGNORE_MERGE_ERRORS, ReplaceFileW,
    };

    let old = temp.with_extension(OLD);
    let (place_w, temp_w, old_w) = (verbatim(place)?, verbatim(temp)?, verbatim(&old)?);
    // SAFETY: the three names are NUL-terminated UTF-16 strings that live until the call
    // returns, and the exclude and reserved arguments are null.
    let replaced = unsafe {
        ReplaceFileW(
            place_w.as_ptr(),
            temp_w.as_ptr(),
            old_w.as_ptr(),
            REPLACEFILE_IGNORE_MERGE_ERRORS | REPLACEFILE_IGNORE_ACL_ERRORS,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if replaced != 0 {
        return Ok(true);
    }
    let error = io::Error::last_os_error();
    if code(&error) == Some(ERROR_SYMLINK_NOT_SUPPORTED) {
        return Ok(false);
    }
    Err(error)
}

/// Moves a file to `to`, and fails when there is a file already.
fn move_to_free_name(from: &Path, to: &Path) -> io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let (from, to) = (verbatim(from)?, verbatim(to)?);
    // SAFETY: both names are NUL-terminated UTF-16 strings that live until the call returns.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn code(error: &io::Error) -> Option<u32> {
    error.raw_os_error().and_then(|code| u32::try_from(code).ok())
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
