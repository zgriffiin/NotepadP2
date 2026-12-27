//! The app is ended in the middle of its work, as by a crash or a power cut.

mod common;

use common::data::{session_file, text_file};
use common::{folder, start_in};
use egui::Key;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Tells the test that it is the process to end, and gives it the data folder.
const CHILD: &str = "NOTEPADP2_TEST_DATA";

/// The app in a process of its own, which types numbers until it is ended.
fn type_until_ended(data: &Path) {
    let mut app = start_in(Some(data.to_owned()), Vec::new());
    // The run before may have ended between a number and its line end.
    if !app.text().ends_with('\n') {
        app.press(Key::Enter);
    }
    let first = app.text().lines().count();
    for number in first.. {
        app.type_text(&number.to_string());
        app.press(Key::Enter);
        println!("typed {number}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Starts the app in a process of its own and ends that after `lasts` milliseconds. Returns the
/// numbers it typed, each with the time.
fn run_and_end(data: &Path, lasts: u64) -> Vec<(Instant, usize)> {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["a_crash_loses_a_few_seconds_at_most", "--exact", "--nocapture"])
        .env(CHILD, data)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut typed: Vec<(Instant, usize)> = Vec::new();
    let output = BufReader::new(child.stdout.take().unwrap());
    for line in output.lines().map_while(Result::ok) {
        if let Some(number) = line.split("typed ").nth(1) {
            typed.push((Instant::now(), number.parse().unwrap()));
        }
        if typed
            .first()
            .is_some_and(|(at, _)| at.elapsed() > Duration::from_millis(lasts))
        {
            child.kill().unwrap();
        }
    }
    child.wait().unwrap();
    let ran = typed.first().map(|(at, _)| at.elapsed());
    assert!(
        ran > Some(Duration::from_millis(lasts)),
        "it ended by itself after {ran:?}"
    );
    typed
}

#[test]
fn a_crash_loses_a_few_seconds_at_most() {
    if let Some(data) = std::env::var_os(CHILD) {
        return type_until_ended(Path::new(&data));
    }
    let data = folder();
    // Both notes are kept before the first run, so a run can end at any moment.
    let mut app = start_in(Some(data.clone()), Vec::new());
    app.type_text("A note beside it");
    app.ctrl(Key::N);
    app.type_text("0\n");
    app.wait("both notes to be kept while the app runs", |_| {
        let json = std::fs::read(session_file(&data)).unwrap_or_default();
        let list: serde_json::Value = serde_json::from_slice(&json).unwrap_or_default();
        list["tabs"].as_array().is_some_and(|tabs| tabs.len() == 2)
    });
    text_file(&data, "A note beside it");
    drop(app);
    for lasts in [3400, 5300] {
        let typed = run_and_end(&data, lasts);
        let (end, _) = *typed.last().unwrap();
        let safe = typed
            .iter()
            .take_while(|(at, _)| *at + Duration::from_secs(5) < end)
            .last();

        let app = start_in(Some(data.clone()), Vec::new());
        let text = app.text();
        let numbers: Vec<usize> = text.lines().map(|line| line.parse().unwrap_or(usize::MAX)).collect();
        assert!(
            numbers.iter().enumerate().all(|(i, n)| i == *n),
            "in order: {numbers:?}"
        );
        assert!(
            safe.is_none_or(|(_, number)| numbers.len() > *number),
            "{safe:?} was typed more than 5 seconds before the end, and {} are here",
            numbers.len()
        );
        assert_eq!(app.tabs().len(), 2);
        assert!(app.sees("A note beside it"));
    }
}
