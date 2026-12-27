//! Pictures of the window in `target/pictures`, to look at while working on the UI:
//! `cargo test --test pictures -- --ignored`. They are not compared with anything.

mod common;

use common::{TestApp, file, folder, start_with, start_with_many_tabs};
use egui::{Key, Modifiers, vec2};
use egui_kittest::kittest::Queryable;

#[test]
#[ignore = "makes pictures to look at"]
fn pictures() {
    let xml = "<PermitHeader><Number>BLD-2026-0042</Number><Status>Issued</Status></PermitHeader>".repeat(300);
    let log: String = (0..300)
        .map(|i| format!("07:{:02}:12  INFO  event {i} handled\n", i % 60))
        .collect();
    let mut app = start_with(vec![file("export.xml", xml), file("NGEvents.log", log)]);
    app.ctrl(Key::N);
    app.type_text("Council follow-up");
    app.press(Key::Enter);
    app.paste(
        "\n- Ask about the 👷 event log\n- Send the updated scope: 中文 ok\n\n\tIndented line\nLast line, selected",
    );
    app.press_with(egui::Modifiers::SHIFT, Key::Home);
    app.picture("note");
    app.click("export.xml");
    app.picture("xml");
    app.click("NGEvents.log");
    app.ctrl(Key::End);
    app.command("Use the dark theme");
    app.picture("log-dark");
    app.press(Key::F1);
    app.type_text("t");
    app.picture("commands-dark");
    app.press(Key::Escape);
    app.command("Use the light theme");
    app.command("Show tabs at the top");
    app.picture("top");
}

#[test]
#[ignore = "makes pictures to look at"]
fn markdown() {
    for theme in ["light", "dark"] {
        let mut app = start_with(vec![file("guide.md", include_bytes!("files/guide.md"))]);
        app.command(&format!("Use the {theme} theme"));
        for page in 1..=6 {
            app.picture(&format!("markdown-{page}-{theme}"));
            app.press(Key::PageDown);
        }
        app.ctrl(Key::A);
        app.picture(&format!("markdown-selected-{theme}"));
        app.ctrl(Key::Home);
        for _ in 0..6 {
            app.press(Key::ArrowDown);
        }
        app.press(Key::End);
        app.ctrl(Key::K);
        app.type_text("Handbook");
        app.press(Key::Tab);
        app.type_text("https://example.org");
        app.picture(&format!("markdown-link-{theme}"));
        app.press(Key::Escape);
        app.ctrl(Key::F);
        app.type_text("org/fees");
        app.wait("the match", |app| app.sees("1 of 1"));
        app.picture(&format!("markdown-find-{theme}"));
        app.press(Key::Escape);
        app.press(Key::F1);
        app.type_text("format");
        app.picture(&format!("markdown-commands-{theme}"));
        // Long numbers, a row with too many cells, and backslashes.
        let mut app = start_with(vec![file("rare.md", RARE)]);
        app.command(&format!("Use the {theme} theme"));
        app.picture(&format!("markdown-rare-{theme}"));
    }
}

const RARE: &str = "# Rare parts\n\n12345. Call the clerk\n12346. Send the plan\n\n| Permit | Status |\n|---|---|\n\
    | B-104 | Issued |\n| B-105 | Open | Dave | since May |\n\nThe plans are in \\\\server\\share\\plans and in \
    C:\\Users\\dave_a\\.ssh. A \\*star\\* stays a star.\n\n<Premise> holds the address.\n\n**Bold** after it.\n";

#[test]
#[ignore = "makes pictures to look at"]
fn find_pictures() {
    let log: String = (0..300)
        .map(|i| format!("07:{:02}:12  INFO  permit BLD-2026-{i:04} was issued\n", i % 60))
        .collect();
    let xml = "<PermitHeader><Number>BLD-2026-0042</Number><Status>Issued</Status></PermitHeader>".repeat(300);
    let mut app = start_with(vec![file("export.xml", xml), file("NGEvents.log", log)]);
    app.ctrl(Key::N);
    app.paste(
        "Council follow-up\n\n- Ask who signs the permit\n- The Permit office opens at 9\n\nSend the permits list",
    );
    for theme in ["light", "dark"] {
        app.command(&format!("Use the {theme} theme"));
        app.ctrl(Key::F);
        app.type_text("permit");
        app.wait("matches", |app| app.sees("1 of 3"));
        app.picture(&format!("find-{theme}"));
        app.ctrl(Key::H);
        app.press(Key::Tab);
        app.ctrl(Key::A);
        app.type_text("licence");
        app.picture(&format!("replace-{theme}"));
        app.press(Key::Escape);
        app.ctrl_shift(Key::H);
        app.wait("the list", |app| app.sees("901 of 903 in 3 tabs"));
        app.press(Key::Enter);
        app.press(Key::Enter);
        app.settle();
        app.picture(&format!("find-in-tabs-{theme}"));
        app.click("Replace all");
        app.wait("the question", |app| app.sees("Replace 903 matches in 3 tabs?"));
        app.picture(&format!("replace-in-tabs-{theme}"));
        app.click("Cancel");
        app.press(Key::Escape);
        app.click("Council follow-up");
        app.ctrl(Key::Home);
    }
    app.ctrl(Key::H);
    app.type_text("(permit");
    app.click("Regular expression");
    app.wait("the problem", |app| {
        app.sees("Regular expression error: a “(” has no “)”")
    });
    app.picture("find-wrong-pattern");
    app.harness.set_size(egui::vec2(480.0, 420.0));
    app.settle();
    app.picture("find-narrow");
    app.click("Regular expression");
    app.ctrl_shift(Key::H);
    app.type_text("permit");
    app.press(Key::Enter);
    app.settle();
    app.picture("find-in-tabs-narrow");
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures_of_files() {
    use common::{folder, start_in};
    let program = file("setup.exe", [&b"MZ\x90\0\x03"[..], &[0; 400]].concat());
    let gone = file("minutes.txt", "Minutes of the council meeting\r\n");
    let export = file("export.txt", b"Caf\xE9 permits\r\n");
    let plan = file("rollout-plan.txt", "Step 1: training\r\nStep 2: go-live\r\n");
    let data = folder();
    let files = vec![program, gone.clone(), export, plan.clone()];
    let mut app = start_in(Some(data.clone()), files);
    app.command("Use the light theme");
    app.type_text("Draft: ");
    std::fs::write(&plan, "Step 1: training for supervisors\r\n").unwrap();
    app.wait("the question", |app| app.sees("Load the new version"));
    app.picture("files-two-versions");
    app.click("minutes.txt");
    std::fs::remove_file(&gone).unwrap();
    app.wait("the notice", |app| app.sees("Save"));
    app.picture("files-gone");
    app.click("setup.exe");
    app.command("Use the dark theme");
    app.picture("files-not-text-dark");
    app.click("rollout-plan.txt (unsaved changes)");
    app.harness.set_size(egui::vec2(560.0, 420.0));
    app.settle();
    app.picture("files-two-versions-narrow-dark");
    app.harness.set_size(common::SIZE);
    app.command("Use the light theme");
    app.click("export.txt");
    app.type_text("Größe 中 ");
    app.ctrl(Key::S);
    app.wait("the question", |app| app.sees("Save as UTF-8"));
    app.picture("files-utf8");
    drop(app);
    let mut app = start_in(Some(data), Vec::new());
    app.press(Key::F1);
    app.type_text("open");
    app.picture("files-recent");
}

#[test]
#[ignore = "makes pictures to look at"]
fn structured_text() {
    let permit = "<Permit id=\"42\" type='building'><Number>BLD-2026-0042</Number><!-- as issued --><Status>Issued</Status><Fees><Fee code=\"PLAN\">125.00</Fee><Fee code=\"INSP\">80.00</Fee></Fees><Note>New deck &amp; stairs</Note></Permit>";
    let xml = format!("<?xml version=\"1.0\"?><Permits>{}</Permits>", permit.repeat(40));
    let json = "{\"permit\": \"BLD-2026-0042\", \"issued\": true, \"fees\": [{\"code\": \"PLAN\", \"amount\": 125.00}, {\"code\": \"INSP\", \"amount\": 80.00}], \"closed\": null}";
    let sql = "-- Open permits by type\nSELECT p.PermitType, COUNT(*) AS Total\nFROM dbo.Permit p\n  LEFT JOIN dbo.Fee f ON f.PermitId = p.Id\nWHERE p.Status IN ('Issued', 'On hold')\n  AND p.IssuedOn >= '2026-01-01' /* this year */\nGROUP BY p.PermitType\nHAVING COUNT(*) > 10;\n";
    let log = "2026-12-26 07:15:02,120 [12] INFO  Scheduler - Started 14 jobs\n2026-12-26 07:15:03,007 [12] DEBUG Scheduler - Next run in 60 s\n2026-12-26 07:15:09,411 [15] WARN  Billing - Rate table is a year old\n2026-12-26 07:15:10,002 [15] ERROR Billing - No meter for account 1042\n";
    let yaml = "# Local settings\nserver:\n  port: 8080\n  name: \"Test\"\n  secure: true\n";
    let files = [
        ("permits.xml", xml.as_str()),
        ("permit.json", json),
        ("permits.sql", sql),
        ("server.log", log),
        ("settings.yaml", yaml),
    ];
    let files = files.iter().map(|(name, content)| file(name, content)).collect();
    let mut app = start_with(files);
    for theme in ["light", "dark"] {
        app.command(&format!("Use the {theme} theme"));
        for name in ["permits.sql", "server.log", "settings.yaml"] {
            app.click(name);
            app.picture(&format!("{name}-{theme}"));
        }
        app.click("permits.xml");
        app.wait("the check", |app| app.app().is_checked());
        app.picture(&format!("permits-one-line-{theme}"));
        for name in ["permits.xml", "permit.json"] {
            app.click(name);
            app.wait("the check", |app| app.app().is_checked());
            app.press_with(Modifiers::ALT | Modifiers::SHIFT, Key::F);
            app.wait("the format", |app| app.app().is_checked());
            app.ctrl(Key::Home);
            for _ in 0..5 {
                app.press(Key::ArrowDown);
            }
            if name == "permits.xml" {
                app.click("Collapse line 13");
            }
            app.picture(&format!("{name}-{theme}"));
        }
        app.click("permits.xml (unsaved changes)");
        app.press(Key::End);
        app.press_with(Modifiers::COMMAND, Key::Backspace);
        app.press_with(Modifiers::COMMAND, Key::Backspace);
        app.wait("the check", |app| app.app().is_checked());
        app.picture(&format!("permits-error-{theme}"));
        for name in ["permits.xml", "permit.json"] {
            app.click(&format!("{name} (unsaved changes)"));
            while app.app().tab().doc.can_undo() {
                app.ctrl(Key::Z);
            }
        }
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn questions_and_messages() {
    let notepad = folder();
    let entries = "<File filename=\"new 1\" backupFilePath=\"C:\\backup\\new 1@2026\" />".repeat(33);
    std::fs::write(notepad.join("session.xml"), format!("{entries}</NotepadPlus>")).unwrap();
    let path = file("Council meeting follow-up.md", "# Council meeting\n");
    let data = folder();
    drop(common::start_in(Some(data.clone()), vec![path.clone()]));
    std::fs::remove_file(&path).unwrap();
    for theme in ["light", "dark"] {
        let mut app = common::start_beside(folder(), notepad.clone());
        app.command(&format!("Use the {theme} theme"));
        app.picture(&format!("import-{theme}"));
        app.harness.set_size(vec2(480.0, 320.0));
        app.settle();
        app.picture(&format!("import-narrow-{theme}"));
    }
    let path = file("Council meeting follow-up.md", "# Council meeting\n");
    let mut app = start_with(vec![path]);
    app.type_text("!");
    app.ctrl(Key::W);
    app.picture("save-question");
    let mut app = common::start_in(Some(data), Vec::new());
    app.settle();
    app.picture("file-is-gone");
    let gone: Vec<_> = (1..=5)
        .map(|i| format!("C:\\Records\\Permit fees 202{i}.xlsx"))
        .collect();
    for theme in ["light", "dark"] {
        app.command(&format!("Use the {theme} theme"));
        app.app_mut().open(gone.iter().map(Into::into).collect());
        app.wait("the problems", |app| !app.app().is_busy());
        let backup = "Couldn't back up your notes and unsaved changes. Keep NotepadP2 open, or save them to files, because \
                      the latest text may be lost when it closes. NotepadP2 tries again every second. Access is denied.";
        app.app_mut().tell(backup, true);
        app.app_mut().tell("Copied 3 matches.", false);
        app.settle();
        app.picture(&format!("problems-{theme}"));
        app.harness.set_size(vec2(480.0, 320.0));
        app.settle();
        app.picture(&format!("problems-narrow-{theme}"));
        app.harness.set_size(vec2(1000.0, 700.0));
        app.settle();
    }
}

/// Everything the "Look" section of docs/product.md names, in both themes.
#[test]
#[ignore = "makes pictures to look at"]
fn look() {
    for theme in ["light", "dark"] {
        let mut app = start_with_many_tabs(None);
        app.command(&format!("Use the {theme} theme"));
        let mut picture = |app: &mut TestApp, name: &str| app.picture(&format!("look-{name}-{theme}"));
        states(&mut app, "right", &mut picture);
        app.command("Show tabs at the top");
        states(&mut app, "top", &mut picture);
        for (scale, name) in [(1.5, "top-150"), (2.0, "top-200")] {
            app.harness.set_pixels_per_point(scale);
            app.settle();
            picture(&mut app, name);
        }
        app.command("Show tabs on the right");
        app.harness.set_size(vec2(480.0, 320.0));
        for (open, name) in [
            (None, "narrow"),
            (Some((Modifiers::COMMAND, Key::Comma)), "narrow-settings"),
            (Some((Modifiers::NONE, Key::F1)), "narrow-commands"),
            (Some((Modifiers::COMMAND, Key::G)), "narrow-line"),
        ] {
            if let Some((modifiers, key)) = open {
                app.press_with(modifiers, key);
            }
            app.settle();
            picture(&mut app, name);
        }
        app.press(Key::Escape);
        app.ctrl(Key::W);
        picture(&mut app, "narrow-message");
        app.command("Show tabs at the top");
        picture(&mut app, "narrow-top");
    }
}

/// The "New note" button after the last tab, with few tabs and with more than fit.
#[test]
#[ignore = "makes pictures to look at"]
fn new_note_button() {
    let new = "New note (Ctrl+N)";
    for theme in ["light", "dark"] {
        for count in [2, 35] {
            let mut app = if count == 2 {
                common::notes(&["Permit review meeting", ""])
            } else {
                start_with_many_tabs(None)
            };
            app.command(&format!("Use the {theme} theme"));
            for side in ["right", "top"] {
                if side == "top" {
                    app.command("Show tabs at the top");
                }
                for (size, name) in [(common::SIZE, "normal"), (vec2(480.0, 320.0), "small")] {
                    app.harness.set_size(size);
                    app.harness.hover_at(app.rect("Text").center());
                    app.harness.run_steps(20);
                    app.picture(&format!("new-{side}-{count}-{name}-{theme}"));
                }
                app.harness.hover_at(app.rect(new).center());
                app.harness.run_steps(30);
                app.picture(&format!("new-{side}-{count}-hover-{theme}"));
                app.harness.hover_at(app.rect("Text").center());
                app.press(Key::F6);
                app.press(Key::Tab);
                app.harness.run_steps(20);
                app.picture(&format!("new-{side}-{count}-focus-{theme}"));
                app.press(Key::Escape);
            }
        }
    }
}

fn states(app: &mut TestApp, place: &str, picture: &mut dyn FnMut(&mut TestApp, &str)) {
    let mut take = |app: &mut TestApp, name: &str| picture(app, &format!("{place}-{name}"));
    app.harness.hover_at(app.harness.get_by_label("Text").rect().center());
    app.settle();
    take(app, "tabs");
    app.press(Key::F6);
    take(app, "focus");
    app.press_with(Modifiers::SHIFT, Key::F10);
    take(app, "tab-menu-keys");
    app.press(Key::Escape);
    app.right_click("Readme.md (pinned)");
    take(app, "tab-menu");
    app.press(Key::Escape);
    app.ctrl(Key::A);
    app.right_click_at(app.harness.get_by_label("Text").rect().min + vec2(60.0, 30.0));
    take(app, "text-menu");
    app.press(Key::Escape);
    app.press(Key::F1);
    take(app, "commands");
    app.type_text("wrap");
    take(app, "commands-found");
    app.press(Key::Escape);
    app.ctrl(Key::G);
    take(app, "line");
    app.press(Key::Enter);
    take(app, "line-wrong");
    app.press(Key::Escape);
    app.ctrl(Key::Comma);
    take(app, "settings");
    app.press(Key::Escape);
}
