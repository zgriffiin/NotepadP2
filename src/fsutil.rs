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

/// The file that a link leads to, over other links too; `path` itself for anything else, and for
/// the last link to a file that is gone. It is an error when the folder of that file is not there, as
/// when a server is away: a link that was replaced would not lead to it again.
pub fn follow_link(path: &Path) -> io::Result<PathBuf> {
    if !path.is_symlink() {
        return Ok(path.to_owned());
    }
    match std::fs::canonicalize(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // Windows starts at the real folder too, when a link leads to that.
            let folder = std::fs::canonicalize(path.parent().unwrap_or(path))?;
            let target = folder.join(std::fs::read_link(path)?);
            if target.is_symlink() {
                return follow_link(&target);
            }
            let is_gone = target.parent().is_some_and(Path::is_dir);
            if is_gone { Ok(path.to_owned()) } else { Err(error) }
        }
        file => file,
    }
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
    let mut swap = Swap {
        path,
        temp,
        expected,
        new: None,
        kept: None,
    };
    let done = patiently(|| swap.attempt());
    for end in [TEMPORARY, NEXT, OLD, ASIDE] {
        let left = temp.with_extension(end);
        if swap.kept.as_ref() != Some(&left) {
            let _ = std::fs::remove_file(left);
        }
    }
    done
}

/// Tries again for a while when another program is using the file, or created it just now.
fn patiently<T>(mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS, ERROR_SHARING_VIOLATION};
    let end = Instant::now() + PATIENCE;
    loop {
        match attempt() {
            Err(error)
                if matches!(
                    code(&error),
                    Some(ERROR_SHARING_VIOLATION | ERROR_ALREADY_EXISTS | ERROR_FILE_EXISTS)
                ) && Instant::now() < end =>
            {
                std::thread::sleep(Duration::from_millis(20));
            }
            done => return done,
        }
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

/// The work of `put`.
struct Swap<'a, F> {
    path: &'a Path,
    temp: &'a Path,
    expected: F,
    /// The name of the new file once it is ready to be moved to `path`.
    new: Option<PathBuf>,
    /// The name of a file that could not be moved back to `path`. It may be the only copy.
    kept: Option<PathBuf>,
}

impl<F: Fn(&Metadata) -> bool> Swap<'_, F> {
    fn attempt(&mut self) -> io::Result<bool> {
        if self.new.is_none() {
            self.new = self.prepare()?;
        }
        let held = match hold(self.path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let new = self.new.as_deref().unwrap_or(self.temp);
                // A link whose target is gone is replaced itself.
                let done = if self.path.is_symlink() {
                    std::fs::rename(new, self.path)
                } else {
                    move_to_free_name(new, self.path)
                };
                return done.map(|()| true);
            }
            held => held?,
        };
        // No one writes to the file from here on, so this is the time to compare it.
        if !(self.expected)(&held.metadata()?) {
            return Ok(false);
        }
        self.replace()
    }

    /// Gives the new file what `take_over` takes from the old one, and returns its name then.
    /// The old file stays in place, because this works on a second name of it. The answer is
    /// `None` when it cannot have a second name, as on some drives and in some cloud folders.
    fn prepare(&self) -> io::Result<Option<PathBuf>> {
        let next = self.temp.with_extension(NEXT);
        match std::fs::hard_link(self.path, &next) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Some(self.temp.to_owned())),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Err(error),
            Err(_) => return Ok(None),
        }
        let taken = take_over(&next, self.temp).inspect_err(|_| {
            // The next try starts again.
            let _ = std::fs::remove_file(&next);
            let _ = std::fs::remove_file(self.temp.with_extension(OLD));
        });
        Ok(Some(if taken? { next } else { self.temp.to_owned() }))
    }

    /// Replaces the held file at `path` without overwriting anything: the old file moves aside,
    /// and then the new one moves in.
    fn replace(&mut self) -> io::Result<bool> {
        let (aside, old) = (self.temp.with_extension(ASIDE), self.temp.with_extension(OLD));
        move_to_free_name(self.path, &aside)?;
        // A program that saves by renaming can do so while the file is held.
        if !std::fs::metadata(&aside).is_ok_and(|old| (self.expected)(&old)) {
            return self.put_back(&aside).map(|()| false);
        }
        let (new, original) = match &self.new {
            Some(new) => (Ok(new.as_path()), &aside),
            None => match take_over(&aside, self.temp) {
                Ok(true) => (Ok(aside.as_path()), &old),
                Ok(false) => (Ok(self.temp), &aside),
                Err(error) => (Err(error), if aside.exists() { &aside } else { &old }),
            },
        };
        let Err(error) = new.and_then(|new| move_to_free_name(new, self.path)) else {
            return Ok(true);
        };
        self.put_back(original)?;
        Err(error)
    }

    /// Moves a file back to `path`. When another program has put its own file there, both stay,
    /// and the error says where this one is.
    fn put_back(&mut self, original: &Path) -> io::Result<()> {
        let taken = "Another program wrote its own version.";
        let back = patiently(|| match move_to_free_name(original, self.path) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(io::Error::other(taken)),
            done => done,
        });
        back.map_err(|error| {
            self.kept = Some(original.to_owned());
            let message = format!("{error} The file from before is now {}", original.display());
            io::Error::other(message)
        })
    }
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
