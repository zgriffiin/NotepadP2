//! The app stays fast however large a file is. The work is counted, not timed, so the tests
//! mean the same on every PC: a frame lays out about as many pieces of text as fit on screen.

mod common;

use common::{file, start_with};
use egui::Key;
use notepadp2::present::lines_read;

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

/// What a line of Markdown is depends on the lines before it. A key reads only a few of them again,
/// and the first one after the file opens does not wait for the others.
#[test]
fn a_key_reads_only_a_few_lines_of_markdown() {
    let guide = include_str!("files/guide.md").split_once("---\n\n").unwrap().1;
    let all = guide.repeat(300);
    let count = all.lines().count();
    let before = lines_read();
    let mut app = start_with(vec![file("guide.md", &all)]);
    app.wait("the text", |app| !app.text().is_empty());
    app.type_text("x");
    let read = lines_read() - before;
    // Until a thread has read all lines, each change reads the first thousand.
    assert!(read <= 3_000, "up to the first key, {read} of {count} lines are read");
    app.ctrl(Key::End);
    app.type_text("\n\n**last**");
    app.wait("the lines from the thread", |app| !app.shown().contains("**last**"));
    let steps: [(&str, Step); 5] = [
        ("a letter", &|app| app.harness.event(egui::Event::Text("x".into()))),
        ("Enter", &|app| app.harness.key_press(Key::Enter)),
        ("a list", &|app| app.harness.event(egui::Event::Text("- ".into()))),
        ("Backspace", &|app| app.harness.key_press(Key::Backspace)),
        ("pasted text", &|app| {
            app.harness.event(egui::Event::Paste("# one\n\ntwo\n".into()))
        }),
    ];
    for place in [Key::End, Key::Home] {
        app.ctrl(place);
        for (what, step) in steps {
            let before = lines_read();
            step(&mut app);
            app.harness.run_steps(3);
            let read = lines_read() - before;
            assert!(read <= 100, "{what} reads {read} of {count} lines");
        }
    }
    // Code that has ended far above is not read again.
    let one_code = "```sql\nselect 1\n```\n\n".to_owned() + &"Some **bold** words here.\n\n".repeat(20_000);
    let mut app = start_with(vec![file("one-code.md", &one_code)]);
    app.ctrl(Key::End);
    app.type_text("**last**");
    app.wait("the lines from the thread", |app| !app.shown().contains("**last**"));
    app.press(Key::Enter);
    for letter in "```sql".chars() {
        let before = lines_read();
        app.harness.event(egui::Event::Text(letter.into()));
        app.harness.run_steps(3);
        let read = lines_read() - before;
        assert!(read <= 100, "a letter of a sign for code reads {read} lines");
    }
}

/// The many matches of a short text are all counted and replaced, but only those near the caret
/// are marked, and the text and the search field stay as fast as without them.
#[test]
fn very_many_matches_do_not_slow_typing_down() {
    let element = "<Number>BLD-2026</Number><Note>a permit</Note>";
    let mut app = start_with(vec![file("one-line.xml", element.repeat(40_000))]);
    let says = |app: &mut common::TestApp, status: &str| app.wait(status, |app| app.sees(status));
    let cheap = |app: &mut common::TestApp, what: &str| {
        for _ in 0..3 {
            app.harness.step();
            let laid_out = app.app().tab().view.laid_out();
            assert!(laid_out <= PIECES, "{what}: laid out {laid_out} pieces in one frame");
        }
    };
    app.ctrl(Key::H);
    app.type_text("e");
    says(&mut app, "1 of 200,000");
    assert!(app.sees("Only the 100,000 nearest to the caret are marked"));
    // The last match is far from those that are kept, and so is the first one from there.
    app.press_with(egui::Modifiers::SHIFT, Key::Enter);
    says(&mut app, "200,000 of 200,000");
    app.press(Key::Enter);
    says(&mut app, "1 of 200,000");
    app.harness.event(egui::Event::Text("r".into()));
    cheap(&mut app, "typing in the field");
    says(&mut app, "1 of 120,000");
    // A match across the place where the long line is cut into pieces.
    app.press(Key::Tab);
    app.type_text("ER");
    app.click("Replace all");
    says(&mut app, "Replaced 120,000 matches");
    let changed = element.replace("er", "ER");
    assert!(app.text() == changed.repeat(40_000));
    app.press(Key::Escape);
    app.harness.event(egui::Event::Text("x".into()));
    cheap(&mut app, "typing in the text");
    app.ctrl(Key::Z);
    app.ctrl(Key::Z);
    assert!(app.text() == element.repeat(40_000));
}

/// Drawing without a reason costs battery and slows down everything else.
#[test]
fn nothing_is_drawn_while_nothing_happens() {
    let mut app = common::start_with_many_tabs(None);
    for front in [None, Some(Key::Comma), Some(Key::G), Some(Key::F)] {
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
    let find = |app: &mut common::TestApp, text: &str| {
        app.ctrl(Key::H);
        app.harness.event(egui::Event::Text(text.into()));
        app.harness.step();
        slowest_until(app, &format!("find {text}"), &|app| said(app, " of "));
    };
    app.ctrl(Key::Home);
    find(&mut app, "e");
    for _ in 0..3 {
        time("type a character in the text, with matches marked", &mut || {
            app.app_mut().tab_mut().doc.apply(
                vec![notepadp2::doc::Edit::new(0..0, "x")],
                notepadp2::doc::Selection::caret(1),
                notepadp2::doc::Kind::Typing,
            );
            app.harness.step();
        });
    }
    app.press(Key::Tab);
    app.type_text("ee");
    app.click("Replace all");
    slowest_until(&mut app, "replace all", &|app| said(app, "Replaced"));
    time("undo", &mut || app.app_mut().tab_mut().doc.undo());
    time("the frame after it", &mut || app.harness.step());

    let text = app.text();
    for _ in 0..10 {
        app.ctrl(Key::N);
        app.paste(&text);
    }
    app.ctrl_shift(Key::H);
    app.type_text("e");
    slowest_until(&mut app, "find e in 11 tabs", &|app| said(app, " in 11 tabs"));
    app.click("Replace all");
    app.press(Key::Enter);
    slowest_until(&mut app, "replace it in all of them", &|app| said(app, "Replaced"));
}

fn said(app: &common::TestApp, part: &str) -> bool {
    app.labels().iter().any(|label| label.contains(part))
}

/// Draws frames until `done`, and prints how long that took and how long the slowest frame was.
fn slowest_until(app: &mut common::TestApp, what: &str, done: &dyn Fn(&common::TestApp) -> bool) {
    let start = std::time::Instant::now();
    let mut slowest = std::time::Duration::ZERO;
    let mut last = true;
    while last {
        let frame = std::time::Instant::now();
        app.harness.step();
        slowest = slowest.max(frame.elapsed());
        last = !done(app);
    }
    println!("{what}: {:?}, slowest frame {slowest:?}", start.elapsed());
}

#[test]
fn a_window_without_anything_to_do_draws_no_frames() {
    let mut app = start_with(vec![file("plan.txt", "one\ntwo\n")]);
    app.type_text("x");
    app.settle();
    // Fails when each frame asks for another one.
    app.harness.run();
}
