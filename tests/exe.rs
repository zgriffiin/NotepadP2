//! Tests of the built notepadp2.exe: there is one window, and what is opened from Windows
//! Explorer goes there. Each test has a data folder of its own (`common::process`).

mod common;

use common::file;
use common::process::{Data, Process, WINDOW_LIMIT, a_window_shows, ends_without_a_window, wait_until};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::Duration;
use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, PostMessageW, SW_MINIMIZE, ShowWindowAsync, WM_CLOSE};

const SOON: Duration = Duration::from_secs(15);

#[test]
fn a_second_start_hands_its_file_to_the_window_or_brings_it_to_the_front() {
    let data = Data::new("hand-over");
    let mut open = Process::start(&data, &[file("first.txt", "first")]);
    if !a_window_shows(std::slice::from_mut(&mut open)) {
        return;
    }
    wait_until("the first file", SOON, || open.windows() == ["first.txt – NotepadP2"]);
    ends_without_a_window(&mut Process::start(&data, &[file("second.txt", "second")]));
    wait_until("the second file", SOON, || open.windows() == ["second.txt – NotepadP2"]);

    let window = open.window().unwrap();
    // SAFETY: `window` is the window of the process that this test started and still runs.
    let is_minimized = || unsafe { IsIconic(window) != 0 };
    // SAFETY: as above.
    unsafe { ShowWindowAsync(window, SW_MINIMIZE) };
    wait_until("the window to be minimized", SOON, is_minimized);
    ends_without_a_window(&mut Process::start(&data, &[]));
    wait_until("the window to come back", SOON, || !is_minimized());
    assert_eq!(open.windows().len(), 1);
}

#[test]
fn files_opened_together_open_one_window() {
    let data = Data::new("together");
    let files = ["p.txt", "q.txt", "r.txt"].map(|name| file(name, name));
    // As Explorer does for three selected files: one process per file, at the same moment.
    let mut processes = files.map(|file| Process::start(&data, &[file]));
    if !a_window_shows(&mut processes) {
        return;
    }
    let mut running = 3;
    wait_until("two of the three to end", WINDOW_LIMIT, || {
        running = processes
            .iter_mut()
            .filter_map(|p| (!p.has_ended()).then_some(()))
            .count();
        running == 1
    });
    // The one window opened all three files.
    wait_until("all files to open", SOON, || {
        let mut opened = data.recent_files();
        opened.sort();
        opened == ["p.txt", "q.txt", "r.txt"]
    });
    assert_eq!(processes.iter().map(|p| p.windows().len()).sum::<usize>(), 1);
}

#[test]
fn a_file_opened_while_the_window_closes_gets_a_new_window() {
    let data = Data::new("closing");
    let mut old = Process::start(&data, &[]);
    if !a_window_shows(std::slice::from_mut(&mut old)) {
        return;
    }
    // SAFETY: the window belongs to the process that this test started.
    unsafe { PostMessageW(old.window().unwrap(), WM_CLOSE, 0, 0) };
    let new = Process::start(&data, &[file("next.txt", "next")]);
    // The file is opened by the old window when it came just before the close, or else by a new
    // one, and never by both.
    let title = ["next.txt – NotepadP2"];
    wait_until("the file", WINDOW_LIMIT, || {
        old.windows() == title || new.windows() == title
    });
    assert_eq!(old.windows().len() + new.windows().len(), 1);
}

#[test]
fn another_program_that_writes_to_the_pipe_does_no_harm() {
    let data = Data::new("pipe");
    let mut open = Process::start(&data, &[]);
    if !a_window_shows(std::slice::from_mut(&mut open)) {
        return;
    }
    let end = format!("-{}", open.pid());
    let is_ours = |path: &PathBuf| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with("NotepadP2-") && name.ends_with(&end)
    };
    let pipes = std::fs::read_dir(r"\\.\pipe\").unwrap();
    let pipe = pipes
        .filter_map(|p| Some(p.ok()?.path()))
        .find(is_ours)
        .expect("the pipe");
    let relative = [b"NPP2\x01\0\0\0\x05\0\0\0".as_slice(), b"a\0.\0t\0x\0t\0"].concat();
    let messages: [&[u8]; 5] = [
        b"",
        b"GET / HTTP/1.1\r\n\r\n",
        b"NPP2\xFF\xFF\xFF\xFF",
        b"NPP2\x01\0\0\0\xFF\xFF\xFF\xFF",
        &relative,
    ];
    for message in messages {
        let mut client = None;
        wait_until("the pipe to be free", SOON, || {
            client = std::fs::OpenOptions::new().read(true).write(true).open(&pipe).ok();
            client.is_some()
        });
        let mut client = client.unwrap();
        client.write_all(&(message.len() as u32).to_le_bytes()).unwrap();
        client.write_all(message).unwrap();
        let mut answer = [9];
        client.read_exact(&mut answer).unwrap();
        assert_eq!(answer, [0], "{message:?} is declined");
    }
    ends_without_a_window(&mut Process::start(&data, &[file("good.txt", "good")]));
    wait_until("the file", SOON, || open.windows() == ["good.txt – NotepadP2"]);
}

#[test]
fn a_process_that_is_ended_comes_back_with_its_tabs() {
    let data = Data::new("ended");
    let mut old = Process::start(&data, &[file("kept.txt", "kept")]);
    if !a_window_shows(std::slice::from_mut(&mut old)) {
        return;
    }
    wait_until("the tab to be kept", SOON, || data.has_kept("kept.txt"));
    drop(old);
    let new = Process::start(&data, &[]);
    wait_until("the tab", WINDOW_LIMIT, || new.windows() == ["kept.txt – NotepadP2"]);
}
