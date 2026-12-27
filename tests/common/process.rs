//! Helpers for the tests that start the built notepadp2.exe (`tests/exe.rs`).
//!
//! Each test has its own data folder (`APPDATA`). There is one window for each data folder, so
//! no window and no notes of the user are touched, and each test ends only the processes it
//! started. They send no input to any window.

use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetWindowLongW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    WS_EX_TOOLWINDOW,
};

/// The data folder that the processes of one test share. It is deleted when the test ends, also
/// when it fails. Declare it before the processes, so they end first.
pub struct Data(PathBuf);

impl Data {
    pub fn new(test: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("notepadp2-exe-{}-{test}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a data folder for the test");
        Self(folder)
    }

    /// The names of the recent files, which the app adds when a file opens.
    pub fn recent_files(&self) -> Vec<String> {
        let json = std::fs::read(self.0.join("NotepadP2").join("recent.json")).unwrap_or_default();
        let paths: Vec<PathBuf> = serde_json::from_slice(&json).unwrap_or_default();
        paths
            .iter()
            .filter_map(|path| Some(path.file_name()?.to_str()?.to_owned()))
            .collect()
    }

    /// True when the session that is on disk has a tab with this file.
    pub fn has_kept(&self, name: &str) -> bool {
        let session = self.0.join("NotepadP2/session/session.json");
        std::fs::read_to_string(session).is_ok_and(|json| json.contains(name))
    }
}

impl Drop for Data {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A process this test started. It is ended, by its process handle, when the test ends.
pub struct Process {
    pub child: Child,
    /// What it printed on stderr: Rust prints the error of a `main` that fails there.
    stderr: PathBuf,
}

impl Process {
    pub fn start(data: &Data, files: &[PathBuf]) -> Self {
        static STARTED: AtomicUsize = AtomicUsize::new(0);
        let stderr = data
            .0
            .join(format!("stderr-{}.txt", STARTED.fetch_add(1, Ordering::Relaxed)));
        let child = Command::new(env!("CARGO_BIN_EXE_notepadp2"))
            .args(files)
            .env("APPDATA", &data.0)
            .stderr(std::fs::File::create(&stderr).expect("a file for the error output"))
            .spawn()
            .expect("notepadp2.exe starts");
        Self { child, stderr }
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn has_ended(&mut self) -> bool {
        self.child.try_wait().expect("the process can be asked").is_some()
    }

    /// The titles of this process's visible top-level windows.
    pub fn windows(&self) -> Vec<String> {
        visible_windows()
            .into_iter()
            .filter(|&(_, pid)| pid == self.pid())
            .map(|(window, _)| title(window))
            .collect()
    }

    /// The window of this process.
    pub fn window(&self) -> Option<HWND> {
        let mut windows = visible_windows().into_iter();
        windows.find(|&(_, pid)| pid == self.pid()).map(|(window, _)| window)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Waits until one of `processes` shows a window. A process that ends with an error before that
/// fails the test. One that ended after it handed its files over is no failure.
pub fn a_window_shows(processes: &mut [Process]) {
    wait_until("a window", WINDOW_LIMIT, || {
        processes.iter_mut().any(|process| {
            if let Some(status) = process.child.try_wait().expect("the process can be asked")
                && !status.success()
            {
                let stderr = std::fs::read_to_string(&process.stderr).unwrap_or_default();
                panic!("NotepadP2 ended with {status} before it showed a window: {stderr}");
            }
            !process.windows().is_empty()
        })
    });
}

fn visible_windows() -> Vec<(HWND, u32)> {
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> i32 {
        // SAFETY: `list` is the vector passed to EnumWindows below, alive during the call.
        unsafe {
            // Tool windows, such as the hidden helper window of the window library, are
            // not windows the user works in.
            let tool = GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0;
            if IsWindowVisible(window) != 0 && !tool {
                let mut pid = 0;
                GetWindowThreadProcessId(window, &raw mut pid);
                (*(list as *mut Vec<(HWND, u32)>)).push((window, pid));
            }
        }
        1
    }
    let mut list: Vec<(HWND, u32)> = Vec::new();
    // SAFETY: `add` only uses the pointer to `list` while EnumWindows runs.
    unsafe { EnumWindows(Some(add), &raw mut list as LPARAM) };
    list
}

fn title(window: HWND) -> String {
    let mut text = [0u16; 512];
    // SAFETY: the buffer is writable for the length given.
    let len = unsafe { GetWindowTextW(window, text.as_mut_ptr(), 512) };
    String::from_utf16_lossy(&text[..usize::try_from(len).unwrap_or(0)])
}

/// Checks `done` every 20 ms until it is true; fails after `limit`.
pub fn wait_until(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + limit;
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Long enough for a debug build to open its window on a slow CI machine.
pub const WINDOW_LIMIT: Duration = Duration::from_secs(30);

/// Waits until `sender` ends, checking that it never shows a window. It must end well before
/// a window would show for the user.
pub fn ends_without_a_window(sender: &mut Process) {
    wait_until("the second process to end", Duration::from_secs(15), || {
        assert!(sender.windows().is_empty(), "the second process showed a window");
        sender.has_ended()
    });
    let status = sender.child.wait().unwrap();
    assert!(status.success(), "ended with {status}");
}
