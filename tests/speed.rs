//! The app stays fast however large a file is. The work is counted, not timed, so the tests
//! mean the same on every PC: a frame lays out about as many pieces of text as fit on screen.

mod common;

use common::{file, start_with};
use egui::Key;

/// A key or some text, given to the app.
type Step = &'static dyn Fn(&mut common::TestApp);

/// More than fits on the test window, with room for the piece above and below.
const PIECES: usize = 60;

#[test]
fn a_large_file_costs_only_what_is_on_screen() {
    let one_line = "<PermitHeader><Number>BLD-2026-0042</Number><Status>Issued</Status></PermitHeader>".repeat(22_000);
    let many_lines: String = (0..200_000)
        .map(|i| format!("2026-10-08 07:{:02}:12 event {i}\n", i % 60))
        .collect();
    let markdown = include_str!("files/guide.md")
        .split_once("---\n\n")
        .unwrap()
        .1
        .repeat(900);
    let rows = "\n  <Row id=\"7\">\n    <!-- a, b -->\n    <Number>42</Number>\n  </Row>".repeat(30_000);
    let many_rows = format!("<Rows>{rows}\n</Rows>");
    let items = "{\"number\": \"BLD-2026-0042\", \"fees\": [125.00, true]}, ".repeat(36_000);
    let one_list = format!("[{items}null]");
    let statements = "select 'a -- b' from t /* one\ntwo */ where n = 5;\n".repeat(36_000);
    let files = [
        ("one-line.xml", one_line),
        ("many-lines.log", many_lines),
        ("many-lines.xml", many_rows),
        ("one-line.json", one_list),
        ("many-lines.sql", statements),
        ("many-blocks.md", markdown),
        ("one-word.sql", "aGVsbG8".repeat(260_000)),
        ("dashes.yaml", "-".repeat(1_800_000)),
    ];
    for (name, content) in files {
        let mut app = start_with(vec![file(name, &content)]);
        assert!(app.text().len() > 1_700_000, "{name}: {}", app.text().len());
        app.wait("the check", |app| app.app().is_checked());
        let steps: [(&str, Step); 7] = [
            ("the end", &|app| {
                app.harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::End)
            }),
            ("typing", &|app| app.harness.event(egui::Event::Text("x".into()))),
            ("a page up", &|app| app.harness.key_press(Key::PageUp)),
            ("the start", &|app| {
                app.harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::Home)
            }),
            ("a comment from here on", &|app| {
                app.harness.event(egui::Event::Text("<!--/*".into()))
            }),
            ("collapse all", &|app| {
                app.harness.key_press_modifiers(egui::Modifiers::ALT, Key::Num0)
            }),
            ("over the collapsed sections", &|app| {
                app.harness.key_press(Key::PageDown)
            }),
        ];
        for (what, step) in steps {
            step(&mut app);
            for _ in 0..3 {
                app.harness.step();
                let laid_out = app.app().tab().view.laid_out();
                assert!(
                    laid_out <= PIECES,
                    "{name}, {what}: laid out {laid_out} pieces in one frame"
                );
            }
        }
    }
}

/// Drawing without a reason costs battery and slows down everything else.
#[test]
fn nothing_is_drawn_while_nothing_happens() {
    let mut app = common::start_with_many_tabs(None);
    for front in [None, Some(Key::Comma), Some(Key::G)] {
        if let Some(key) = front {
            app.ctrl(key);
        }
        app.harness.run_steps(30);
        for _ in 0..5 {
            app.harness.step();
            let output = &app.harness.output().viewport_output[&egui::ViewportId::ROOT];
            assert!(!output.repaint_delay.is_zero(), "{front:?}");
        }
    }
}

/// Times the real file work on this PC. Give the release build a file:
/// `MEASURE=<file> cargo test --release --test speed -- --ignored --nocapture`
#[test]
#[ignore = "measures this PC"]
fn measure() {
    let path = std::env::var_os("MEASURE").expect("MEASURE names a file");
    let time = |what: &str, work: &mut dyn FnMut()| {
        let start = std::time::Instant::now();
        work();
        println!("{what}: {:.1} ms", start.elapsed().as_secs_f64() * 1000.0);
    };
    let mut app = common::start();
    time("open", &mut || {
        app.app_mut().open(vec![path.clone().into()]);
        let mut longest = std::time::Duration::ZERO;
        let mut shown = false;
        while !shown {
            shown = !app.app().is_busy();
            let start = std::time::Instant::now();
            app.harness.step();
            longest = longest.max(start.elapsed());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        println!("the longest frame meanwhile: {:.1} ms", longest.as_secs_f64() * 1000.0);
    });
    time("go to the end", &mut || {
        app.harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::End);
        app.harness.step();
    });
    // Formatting works on a thread, so what counts is how long a frame takes meanwhile.
    let (mut longest, start) = (0.0_f64, std::time::Instant::now());
    app.harness
        .key_press_modifiers(egui::Modifiers::ALT | egui::Modifiers::SHIFT, Key::F);
    loop {
        let frame = std::time::Instant::now();
        app.harness.step();
        longest = longest.max(frame.elapsed().as_secs_f64() * 1000.0);
        if app.app().is_checked() {
            break;
        }
    }
    let all = start.elapsed().as_secs_f64() * 1000.0;
    println!("format: {all:.1} ms, longest frame {longest:.1} ms");
    time("collapse all", &mut || {
        app.harness.key_press_modifiers(egui::Modifiers::ALT, Key::Num0);
        app.harness.step();
    });
    for _ in 0..3 {
        time("type a character", &mut || {
            app.harness.event(egui::Event::Text("x".into()));
            app.harness.step();
        });
        time("page up", &mut || {
            app.harness.key_press(Key::PageUp);
            app.harness.step();
        });
    }
}

#[test]
fn a_window_without_anything_to_do_draws_no_frames() {
    let mut app = start_with(vec![file("plan.txt", "one\ntwo\n")]);
    app.type_text("x");
    app.settle();
    // Fails when each frame asks for another one.
    app.harness.run();
}
