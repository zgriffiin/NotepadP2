//! Tests of the built notepadp2.exe: there is one window, and what is opened from Windows
//! Explorer goes there. Each test has a data folder of its own (`common::process`).

mod common;

use common::process::{Data, Process, WINDOW_LIMIT, a_window_shows, ends_without_a_window, wait_until};
use common::{file, folder};
use notepadp2::instance::{self, Launch};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::Stdio;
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

/// The part of a process that still prints after its window closed. The test below starts it.
#[test]
#[ignore = "a part of the test below"]
fn a_process_without_a_window() {
    let Some(data) = std::env::var_os("TEST_DATA").map(PathBuf::from) else {
        return;
    };
    let Launch::Open(inbox, lock) = instance::start(&[], Some(&data)) else {
        panic!("no window yet");
    };
    assert!(inbox.close());
    drop(lock);
    std::fs::write(data.join(std::process::id().to_string()), "").unwrap();
    // Until the test ends.
    let _ = std::io::stdin().read(&mut [0]);
}

/// Sends a file as a second start does. The test below starts it.
#[test]
#[ignore = "a part of the test below"]
fn a_second_start() {
    let Some(data) = std::env::var_os("TEST_DATA").map(PathBuf::from) else {
        return;
    };
    let sent = instance::start(&[data.join("sent.txt")], Some(&data));
    assert!(matches!(sent, Launch::HandedOver));
}

#[test]
fn a_file_goes_to_the_window_also_while_closed_ones_still_print() {
    let data = folder();
    let start = |test: &str| {
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command.args(["--exact", test, "--ignored"]).env("TEST_DATA", &data);
        command.stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap()
    };
    let mut closed = Vec::new();
    for count in 1..=3 {
        closed.push(start("a_process_without_a_window"));
        wait_until("the process", WINDOW_LIMIT, || {
            std::fs::read_dir(&data).unwrap().count() == count
        });
    }
    let Launch::Open(inbox, _lock) = instance::start(&[], Some(&data)) else {
        panic!("the closed ones hold up a new window");
    };
    let mut sender = start("a_second_start");
    let is_sent = sender.wait().unwrap().success();
    for mut process in closed {
        drop(process.stdin.take());
        process.wait().unwrap();
    }
    assert!(is_sent);
    assert_eq!(inbox.take(), [data.join("sent.txt")]);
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
