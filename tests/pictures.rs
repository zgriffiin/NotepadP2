//! Pictures of the window in `target/pictures`, to look at while working on the UI:
//! `cargo test --test pictures -- --ignored`. They are not compared with anything.

mod common;

use common::{file, start_with};
use egui::{Key, Modifiers};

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
    app.command("Move tabs to the top");
    app.picture("top");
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
