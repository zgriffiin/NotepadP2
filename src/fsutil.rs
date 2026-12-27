//! Writing files so that a failure never damages the file that is already there.

use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The ends of more names beside the temporary file, for the steps of `replace`.
const NEXT: &str = "next";
const OLD: &str = "old";
const ASIDE: &str = "aside";

/// True when two paths are the same text: Windows file names are not case sensitive, and `/`
/// and `\` mean the same. It never touches the file system.
pub fn same_path(a: &Path, b: &Path) -> bool {
    let text = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    text(a) == text(b)
}

/// Writes to a new temporary file in the same folder, flushes it to disk, then replaces the
/// target with it.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let (temp, _) = write_temp(path, bytes)?;
    put(path, &temp, |_| true).map(|_| ())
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

/// How long a save waits for another program that has the file open to write to it.
const PATIENCE: Duration = Duration::from_secs(1);

/// Replaces the file at `path` with the temporary file, which is gone afterwards. When what is
/// there is not `expected`, it stays as it is, and the answer is false: another program wrote
/// it at the last moment.
pub fn put(path: &Path, temp: &Path, expected: impl Fn(&Metadata) -> bool) -> io::Result<bool> {
    let done = put_when_free(path, temp, expected);
    for left in [temp, &temp.with_extension(NEXT), &temp.with_extension(OLD)] {
        let _ = std::fs::remove_file(left);
    }
    done
}

fn put_when_free(path: &Path, temp: &Path, expected: impl Fn(&Metadata) -> bool) -> io::Result<bool> {
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS, ERROR_SHARING_VIOLATION};
    let end = Instant::now() + PATIENCE;
    loop {
        let error = match hold(path) {
            Ok(held) if !expected(&held.metadata()?) => return Ok(false),
            Ok(held) => return replace(path, temp, &held),
            Err(error) if error.kind() == io::ErrorKind::NotFound => match move_to_free_name(temp, path) {
                Ok(()) => return Ok(true),
                Err(error) => error,
            },
            Err(error) => error,
        };
        // Another program is writing the file, or created it just now.
        let passes = matches!(
            code(&error),
            Some(ERROR_SHARING_VIOLATION | ERROR_ALREADY_EXISTS | ERROR_FILE_EXISTS)
        );
        if !passes || Instant::now() > end {
            return Err(error);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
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

fn code(error: &io::Error) -> Option<u32> {
    error.raw_os_error().and_then(|code| u32::try_from(code).ok())
}

/// Creates a temporary file in the folder of `path`. Its name is short and does not depend on
/// the target's name, so it fits wherever the target fits. Creation is exclusive, so a file
/// that someone placed at the name is never written through or deleted; the next name is
/// tried instead. No one else can open the file while it is written.
fn create_temp(path: &Path) -> io::Result<(PathBuf, File)> {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = path.parent().unwrap_or(Path::new(""));
    for n in 0..100 {
        let temp = dir.join(format!(".notepadp2-{}-{n}.tmp", std::process::id()));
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

/// Moves `temp` over `target`, which is `held` so that no one writes to it meanwhile. One
/// rename does it, so there is no moment without a file at `target`: a file that another
/// program creates in such a moment would be lost.
fn replace(target: &Path, temp: &Path, held: &File) -> io::Result<bool> {
    if held.metadata()?.permissions().readonly() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let next = temp.with_extension(NEXT);
    // Some drives have no second names. They rarely have permissions of their own either.
    let from = if std::fs::hard_link(target, &next).is_ok() && take_over(&next, temp)? {
        &next
    } else {
        temp
    };
    if std::fs::rename(from, target).is_ok() {
        return Ok(true);
    }
    replace_in_steps(target, from, &temp.with_extension(ASIDE))
}

/// Replaces a held file on a drive, such as a network drive, that cannot rename over an open
/// file: the old file moves aside first. The answer is false when another program creates a
/// file in the moment without one. That file stays.
fn replace_in_steps(target: &Path, from: &Path, aside: &Path) -> io::Result<bool> {
    move_to_free_name(target, aside)?;
    let moved = move_to_free_name(from, target);
    if moved.is_err() && move_to_free_name(aside, target).is_ok() {
        return moved.map(|()| true);
    }
    if moved.is_err() && !target.exists() {
        let message = format!("The original file is now {}", aside.display());
        return Err(io::Error::other(message));
    }
    let _ = std::fs::remove_file(aside);
    Ok(moved.is_ok())
}

/// Gives the new file the permissions and alternate data streams of the old one, such as
/// Windows' "downloaded from the internet" mark, so other programs still treat it with care.
/// `ReplaceFileW` does that, but it takes the old file away before it moves the new one in.
/// So it works on `next`, a second name of the old file, where the new file is afterwards.
/// Permissions or streams that cannot be carried over do not stop the save.
///
/// The answer is false for a link, which cannot be replaced this way.
fn take_over(next: &Path, temp: &Path) -> io::Result<bool> {
    use windows_sys::Win32::Foundation::ERROR_SYMLINK_NOT_SUPPORTED;
    use windows_sys::Win32::Storage::FileSystem::{
        REPLACEFILE_IGNORE_ACL_ERRORS, REPLACEFILE_IGNORE_MERGE_ERRORS, ReplaceFileW,
    };

    let old = temp.with_extension(OLD);
    let (next_w, temp_w, old_w) = (verbatim(next)?, verbatim(temp)?, verbatim(&old)?);
    // SAFETY: the three names are NUL-terminated UTF-16 strings that live until the call
    // returns, and the exclude and reserved arguments are null.
    let replaced = unsafe {
        ReplaceFileW(
            next_w.as_ptr(),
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
