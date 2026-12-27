//! One window for each data folder. Files opened from Windows Explorer go to the window that is
//! open, and a start without files brings it to the front.
//!
//! The NotepadP2 with the window holds a named mutex until everything is written, so two processes
//! never write the same notes and settings. One that still prints after its window closed no
//! longer holds it, and declines files. The names of the mutex and the pipe come from the
//! data folder. A test that has a data folder of its own never reaches the user's window.
//!
//! The window's process listens on a pipe named after its process ID. A NotepadP2 that starts
//! and finds the mutex taken sends its files there and ends. When the window is closing it
//! declines; the new process then waits until the old one has ended, so it reads everything the
//! old one kept, and opens a window. When the window cannot be reached at all, the new process
//! says so and ends (`Launch::Blocked`).
//!
//! A sender only trusts a pipe that this user's own notepadp2.exe serves in this session, and
//! every wait on a pipe, on either side, has a deadline. The receiver answers twice: "received"
//! once it has read the message, and then whether the window takes the files. It passes files on
//! only when the first answer was read, so a sender that gave up does not lead to a file that
//! opens twice.
//!
//! Explorer starts one NotepadP2 per file for a multiple selection. A second mutex makes those
//! look in turn: the first one creates its pipe before it lets go, so the others find it.

mod inbox;
pub mod message;
mod pipe;
mod win;

pub use inbox::{Inbox, Postbox, inbox};
use pipe::{Connection, Pipe, PipeServer};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
pub use win::NamedLock;

/// How long a NotepadP2 waits for others started at the same moment. One of them may wait for a
/// window that is closing.
const LAUNCH_WAIT: Duration = Duration::from_secs(30);
/// How long it waits for a window that is closing to be gone. That one waits up to ten seconds
/// for a save, and then up to ten for its own files.
const CLOSING_WAIT: Duration = Duration::from_secs(25);
/// How long a sender waits for a receiver that is busy with another sender.
const PIPE_WAIT: Duration = Duration::from_secs(2);
/// How long a receiver gives a sender to write its message.
const READ_WAIT: Duration = Duration::from_secs(2);
/// How long a receiver gives a sender to read an answer and close its end.
const REPLY_WAIT: Duration = Duration::from_secs(2);
/// How long a sender takes to write its message and read each answer. It is longer than the
/// receiver's `READ_WAIT`, so a receiver that read the message has said so by then.
const ANSWER_WAIT: Duration = Duration::from_secs(5);
/// How long a sender waits in all. It is longer than one try can take.
const SEND_WAIT: Duration = Duration::from_secs(15);
/// The answer of a receiver whose window does not take the files.
const DECLINED: u8 = 0;
/// The answer of a receiver whose window takes the files.
const ACCEPTED: u8 = 1;
/// The answer of a receiver that has read the message.
const RECEIVED: u8 = 2;

/// What this NotepadP2 does after it looked for an open window.
pub enum Launch {
    /// The open window took the files, or came to the front; this process ends.
    HandedOver,
    /// Open the window. Files sent later arrive in the inbox. The lock makes this the only
    /// window, so it is kept until everything is written.
    Open(Inbox, NamedLock),
    /// There is a window, but it could not be reached.
    Blocked,
}

/// Sends `files` to the open window of the data folder `data`, or else prepares this process
/// to have the window.
pub fn start(files: &[PathBuf], data: Option<&Path>) -> Launch {
    let names = Names::new(data);
    let _turn = NamedLock::acquire(&names.lock("launch"), LAUNCH_WAIT);
    let window = names.lock("window");
    let lock = match NamedLock::acquire(&window, Duration::ZERO) {
        Some(lock) => lock,
        None if hand_over(&names, files) => return Launch::HandedOver,
        None => match NamedLock::acquire(&window, CLOSING_WAIT) {
            Some(lock) => lock,
            None => return Launch::Blocked,
        },
    };
    let (postbox, inbox) = inbox();
    // Made before `_turn` is released, so a NotepadP2 started with the next file finds it.
    if let Ok(server) = PipeServer::create(&names.pipe(std::process::id())) {
        let _ = std::thread::Builder::new()
            .name("receiver".into())
            .spawn(move || receive(server, &postbox));
    }
    Launch::Open(inbox, lock)
}

/// The names of the pipe and the mutexes for one data folder, in this session.
#[derive(Clone)]
struct Names(String);

impl Names {
    fn new(data: Option<&Path>) -> Self {
        let folder = data.map_or_else(String::new, |d| d.to_string_lossy().to_lowercase());
        // FNV-1a: a short name for the folder that is the same in every version of the program.
        let id = folder.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        Self(format!("NotepadP2-{id:016x}"))
    }

    /// `Local\` is the namespace of this session only.
    fn lock(&self, what: &str) -> String {
        format!(r"Local\{}-{what}", self.0)
    }

    fn pipe(&self, pid: u32) -> String {
        format!(r"\\.\pipe\{}{pid}", self.pipe_prefix())
    }

    fn pipe_prefix(&self) -> String {
        format!("{}-{}-", self.0, win::session_id())
    }

    /// The processes of this program that listen for this data folder. There can be several: one
    /// with the window, and others that still print after theirs closed.
    fn listeners(&self) -> Vec<u32> {
        let prefix = self.pipe_prefix();
        let entries = std::fs::read_dir(r"\\.\pipe\").into_iter().flatten();
        entries
            .filter_map(|entry| entry.ok()?.file_name().to_str()?.strip_prefix(&prefix)?.parse().ok())
            .filter(|&pid| pipe::runs_this_program(pid))
            .collect()
    }
}

/// Sends `files` to the open window. True when it took them.
fn hand_over(names: &Names, files: &[PathBuf]) -> bool {
    // The receiver runs in another folder, so relative paths are made absolute here.
    let paths: Vec<PathBuf> = files
        .iter()
        .map(|file| std::path::absolute(file).unwrap_or_else(|_| file.clone()))
        .collect();
    let Some(message) = message::encode(&paths) else {
        return false;
    };
    let names = names.clone();
    // On a thread of its own, so a receiver that stopped answering cannot hold up this start.
    let (answer, answers) = channel();
    let sender = std::thread::Builder::new().name("hand-over".into()).spawn(move || {
        // One without a window declines at once.
        let mut listeners = names.listeners().into_iter();
        let _ = answer.send(listeners.any(|pid| send(&names.pipe(pid), pid, &message).unwrap_or(false)));
    });
    sender.is_ok() && answers.recv_timeout(SEND_WAIT).unwrap_or(false)
}

/// Sends the message to the pipe `name` of process `pid`. True when its window took the files.
fn send(name: &str, pid: u32, message: &[u8]) -> io::Result<bool> {
    let mut pipe = pipe::connect(name, pid, PIPE_WAIT)?;
    // Only a verified NotepadP2 may bring its window to the front.
    win::allow_foreground(pid);
    let deadline = Instant::now() + ANSWER_WAIT;
    let length = u32::try_from(message.len()).map_err(io::Error::other)?;
    pipe.write_all(&length.to_le_bytes(), deadline)?;
    pipe.write_all(message, deadline)?;
    let mut answer = [DECLINED];
    pipe.read_exact(&mut answer, deadline)?;
    if answer[0] != RECEIVED {
        return Ok(false);
    }
    pipe.read_exact(&mut answer, Instant::now() + ANSWER_WAIT)?;
    Ok(answer[0] == ACCEPTED)
}

fn receive(mut server: PipeServer, postbox: &Postbox) {
    let session = win::session_id();
    loop {
        match server.accept() {
            Ok(mut connection) => {
                if connection.client_session() == Some(session) {
                    serve(&mut connection, postbox);
                }
            }
            // A sender that left before it was accepted; wait a little, so a pipe that keeps
            // failing does not keep this thread busy.
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// Answers one sender. Every wait on it is bounded, so one that stops reading or writing
/// holds up this thread for a few seconds at most.
fn serve(connection: &mut Connection<'_>, postbox: &Postbox) {
    // A sender that does not hear that the message arrived gives up, so nothing is posted
    // after a failed answer.
    let taken = read_request(connection.pipe(), Instant::now() + READ_WAIT)
        .is_ok_and(|paths| reply(connection, RECEIVED) && postbox.post(paths));
    if taken {
        win::bring_own_window_to_front();
    }
    reply(connection, if taken { ACCEPTED } else { DECLINED });
    connection.wait_for_close(Instant::now() + REPLY_WAIT);
}

/// Writes one answer byte. False when the sender did not take it in time.
fn reply(connection: &mut Connection<'_>, answer: u8) -> bool {
    connection
        .pipe()
        .write_all(&[answer], Instant::now() + REPLY_WAIT)
        .is_ok()
}

/// Reads one message. Its length comes first and is checked before anything else is read.
fn read_request(pipe: &mut Pipe, deadline: Instant) -> io::Result<Vec<PathBuf>> {
    let mut length = [0u8; 4];
    pipe.read_exact(&mut length, deadline)?;
    let length = usize::try_from(u32::from_le_bytes(length)).map_err(io::Error::other)?;
    if length > message::MAX_BYTES {
        return Err(io::Error::other("message too large"));
    }
    let mut bytes = vec![0u8; length];
    pipe.read_exact(&mut bytes, deadline)?;
    message::decode(&bytes).ok_or_else(|| io::Error::other("not a message of this program"))
}
