//! The update check: when it looks, what it offers, and that it only starts an installer that the
//! publisher signed. The app does all of it for real, except that a table stands in for the
//! internet and nothing is started.

mod common;
#[path = "update/world.rs"]
mod world;

use common::printer::{Answer, answer};
use common::{TestApp, folder, start_in};
use egui::Key;
use notepadp2::update::Install;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::mpsc::channel;
use world::{DOWNLOADS, LATEST, OTHER_KEY, SETUP, SUMS, World, gate};

const OFFER: &str = "NotepadP2 9.9.9 is available. Updating closes NotepadP2 and opens it again with all tabs, notes \
                     and unsaved changes.";
const ONLY_PAGE: &str = "NotepadP2 9.9.9 is available. Download the installer from GitHub and run it. Your tabs, notes \
                         and unsaved changes are kept.";
const DOWNLOADING: &str = "Downloading NotepadP2 9.9.9… NotepadP2 then restarts and keeps all your text.";
const SWITCH: &str = "Check for updates when NotepadP2 starts";

/// A data folder in which the user turned the check on in Settings.
fn turned_on() -> PathBuf {
    let data = folder();
    let mut app = start_in(Some(data.clone()), Vec::new());
    app.ctrl(Key::Comma);
    app.click(SWITCH);
    data
}

/// Waits until the check has its answer. That shows on screen only when there is a new version.
fn checked(app: &mut TestApp) {
    app.wait("the check", |app| !app.app().is_checking_for_updates());
}

#[test]
fn it_never_connects_until_the_user_turns_it_on() {
    let data = folder();
    let (mut app, log) = World::new().start(data.clone());
    app.type_text("My note");
    app.ctrl(Key::Comma);
    assert!(app.sees(SWITCH));
    app.press(Key::Escape);
    checked(&mut app);
    assert!(log.asked().is_empty() && !app.sees(OFFER));
    app.ctrl(Key::Comma);
    app.click(SWITCH);
    drop(app);

    let (mut app, log) = World::new().start(data.clone());
    app.wait("the offer", |app| app.sees(OFFER));
    assert_eq!(log.asked(), [LATEST], "only the question, no download");
    assert_eq!(app.focused().as_deref(), Some("Text"), "the user goes on typing");
    app.ctrl(Key::Comma);
    app.click(SWITCH);
    drop(app);

    let (mut app, log) = World::new().start(data);
    checked(&mut app);
    assert!(log.asked().is_empty() && !app.sees(OFFER));
}

#[test]
fn update_now_starts_the_signed_installer_for_the_same_users() {
    let data = turned_on();
    for (install, arguments) in [
        (Install::ThisUser, "/SILENT /NORESTART /CURRENTUSER /TEXTISKEPT"),
        (Install::AllUsers, "/SILENT /NORESTART /ALLUSERS /TEXTISKEPT"),
    ] {
        let mut world = World::new();
        world.install = install;
        let (mut app, log) = world.start(data.clone());
        app.wait("the offer", |app| app.sees("Update now"));
        let rights = format!("{OFFER} Windows asks for administrator rights.");
        assert_eq!(app.sees(&rights), install == Install::AllUsers);
        app.command("Update NotepadP2");
        let news = "The installer closes NotepadP2 and opens the new version.";
        app.wait("the installer", |app| app.sees(news));
        let expected = ("NotepadP2-setup-9.9.9.exe".into(), SETUP.into(), arguments.into());
        assert_eq!(*log.started.lock().unwrap(), [expected]);
        assert_eq!(log.downloads(), 1);
        // The installer did not close the app, because the user refused it admin rights.
        app.wait("the offer comes back", |app| app.sees("Update now"));
        // The next start deletes the installer, which has done its work.
        std::fs::create_dir(log.downloads.join("other")).unwrap();
        let mut world = World::new();
        world.version = "9.9.9";
        let (mut app, next) = world.start(data.clone());
        checked(&mut app);
        assert!(!app.sees(OFFER));
        assert_eq!(next.downloads(), 0);
    }
}

#[test]
fn an_installer_that_is_not_the_signed_one_never_starts() {
    let data = turned_on();
    type Change = fn(&mut World);
    let cases: [(&str, Change); 6] = [
        ("The update is not signed by the publisher of NotepadP2.", |w| {
            w.key = OTHER_KEY;
        }),
        ("The update is not signed by the publisher of NotepadP2.", |w| {
            w.put("SHA256SUMS.txt", &SUMS.replace('a', "b"));
        }),
        ("The update is not signed by the publisher of NotepadP2.", |w| {
            w.put("SHA256SUMS.txt.minisig", "no signature");
        }),
        ("The download is damaged. Try again later.", |w| {
            w.put("NotepadP2-setup-9.9.9.exe", "another program");
        }),
        (
            "The download from GitHub didn't finish. Check your internet connection, and then try again.",
            |w| {
                w.pages.remove(&format!("{DOWNLOADS}v9.9.9/NotepadP2-setup-9.9.9.exe"));
            },
        ),
        // The signed list of an older release, offered as a newer one.
        ("The release has no checksum for the installer.", |w| {
            w.release("v10.0.0", DOWNLOADS);
            for name in ["SHA256SUMS.txt", "SHA256SUMS.txt.minisig"] {
                let page = w.pages[&format!("{DOWNLOADS}v9.9.9/{name}")].clone();
                w.pages.insert(format!("{DOWNLOADS}v10.0.0/{name}"), page);
            }
        }),
    ];
    for (why, change) in cases {
        let mut world = World::new();
        change(&mut world);
        let (mut app, log) = world.start(data.clone());
        app.wait("the offer", |app| app.sees("Update now"));
        app.click("Update now");
        let problem = format!("Couldn't download the update. {why}");
        app.wait(&problem, |app| app.sees(&problem));
        assert!(log.has_started_nothing(), "{why}");
        assert_eq!(log.downloads(), 0, "{why}");
        app.click("Dismiss");
        assert!(app.sees("Update now"), "it can be tried again");
    }
}

#[test]
fn only_a_newer_release_is_offered_and_only_from_its_own_page() {
    let data = turned_on();
    for (tag, version) in [
        ("v0.20.0", "0.20.0"),
        ("v0.9.0", "0.20.0"),
        ("v9.9.9-beta", "0.20.0"),
        ("v9.9", "0.20.0"),
        ("../v9.9.9", "0.20.0"),
        ("latest", "0.20.0"),
    ] {
        let mut world = World::new();
        world.release(tag, DOWNLOADS);
        world.version = version;
        let (mut app, _) = world.start(data.clone());
        checked(&mut app);
        assert!(!app.labels().iter().any(|l| l.contains("is available")), "{tag}");
    }
    // Without a signed installer at the right place, and for a copy that no installer made, it
    // only leads to the page.
    type Change = fn(&mut World);
    let cases: [(&str, Change); 5] = [
        ("another site", |w| {
            w.release("v9.9.9", "https://example.com/zgriffiin/NotepadP2/releases/download/")
        }),
        ("another project", |w| {
            w.release("v9.9.9", "https://github.com/other/NotepadP2/releases/download/")
        }),
        ("a longer path", |w| w.release("v9.9.9", &format!("{DOWNLOADS}../"))),
        ("no signature", |w| {
            let answer = String::from_utf8(w.pages[LATEST].clone()).unwrap();
            w.pages.insert(LATEST.into(), answer.replace(".minisig", ".old").into());
        }),
        ("copied by hand", |w| w.install = Install::ByHand),
    ];
    for (what, change) in cases {
        let mut world = World::new();
        change(&mut world);
        let (mut app, _) = world.start(data.clone());
        app.wait(what, |app| app.sees(ONLY_PAGE));
        assert!(!app.sees("Update now"), "{what}");
    }
}

static PAGE: Mutex<String> = Mutex::new(String::new());

#[test]
fn the_offer_can_wait_and_shows_what_is_new() {
    let data = turned_on();
    let (mut app, _) = World::new().start(data.clone());
    app.app_mut()
        .set_show(|page| *PAGE.lock().unwrap() = page.to_string_lossy().into_owned());
    app.wait("the offer", |app| app.sees(OFFER));
    app.click("What's new");
    app.wait("the page", |app| !app.app().is_busy());
    assert_eq!(
        *PAGE.lock().unwrap(),
        "https://github.com/zgriffiin/NotepadP2/releases/tag/v9.9.9"
    );
    assert!(app.sees(OFFER));
    app.press(Key::Escape);
    assert!(!app.sees(OFFER));
    app.ctrl_shift(Key::P);
    app.type_text("update");
    assert!(!app.sees("Update NotepadP2"));
    drop(app);

    let (mut app, _) = World::new().start(data.clone());
    app.wait("the offer comes back at the next start", |app| app.sees(OFFER));
    app.ctrl(Key::Comma);
    app.click(SWITCH);
    assert!(!app.sees(OFFER), "turned off");
    app.click(SWITCH);
    drop(app);
    let (mut app, log) = World::new().start(data);
    app.wait("the offer", |app| app.sees(OFFER));
    app.click("Not now");
    assert!(!app.sees(OFFER) && log.has_started_nothing());
}

#[test]
fn the_offer_waits_for_other_things() {
    let (mut app, _) = World::new().start(turned_on());
    app.wait("the offer", |app| app.sees(OFFER));
    app.app_mut().tell("Something else comes first.", true);
    app.settle();
    assert!(!app.sees(OFFER));
    app.press(Key::Escape);
    assert!(app.sees(OFFER));
    // Escape closes the find panel, and does nothing to an offer that an error in the text hides.
    app.ctrl(Key::F);
    assert!(!app.sees(OFFER));
    app.press(Key::Escape);
    assert!(app.sees(OFFER));
    app.app_mut().open(vec![common::file("export.xml", "<a><b></a>")]);
    app.wait("the file", |app| !app.app().is_busy());
    app.checked();
    app.settle();
    assert!(!app.sees(OFFER));
    app.press(Key::Escape);
    app.ctrl(Key::N);
    assert!(app.sees(OFFER));
}

#[test]
fn the_offer_never_covers_what_is_typed() {
    let mut world = World::new();
    // Its text is longer: it also tells about administrator rights.
    world.install = Install::AllUsers;
    let (mut app, _) = world.start(turned_on());
    let offer = format!("{OFFER} Windows asks for administrator rights.");
    app.wait("the offer", |app| app.sees(&offer));
    // Tabs at the top leave the least height for the text.
    app.command("Show tabs at the top");
    for size in [common::SIZE, egui::vec2(480.0, 320.0)] {
        app.harness.set_size(size);
        app.paste(&"A line\n".repeat(60));
        app.settle();
        let ime = app.harness.output().platform_output.ime;
        let caret = ime.expect("the text has the keyboard").cursor_rect;
        assert!(
            caret.bottom() < app.rect(&offer).top(),
            "{caret:?} {:?} at {size:?}",
            app.rect(&offer)
        );
    }
}

#[test]
fn a_download_can_be_cancelled_and_started_again() {
    let mut world = World::new();
    let open = gate(&mut world);
    let (mut app, log) = world.start(turned_on());
    app.wait("the offer", |app| app.sees(OFFER));
    app.click("Update now");
    app.wait("the download", |app| app.sees(DOWNLOADING));
    assert_ne!(
        app.focused().as_deref(),
        Some("Cancel"),
        "Enter again does not cancel it"
    );
    app.press(Key::Escape);
    assert!(app.sees("Cancel"), "nor does Escape");
    app.click("Cancel");
    assert!(app.sees(OFFER));
    open.send(()).unwrap();
    app.wait("the late download is deleted", |_| {
        log.asked().iter().any(|url| url.ends_with(".exe")) && log.downloads() == 0
    });
    assert!(app.sees(OFFER) && log.has_started_nothing());
    app.click("Update now");
    open.send(()).unwrap();
    app.wait("the installer", |_| !log.has_started_nothing());
}

#[test]
fn a_refused_installer_leaves_the_app_as_it_was() {
    let mut world = World::new();
    world.refuses = Some("Windows did not start the installer (error 5).");
    let (mut app, log) = world.start(turned_on());
    app.type_text("My note");
    app.wait("the offer", |app| app.sees(OFFER));
    app.click("Update now");
    let problem = "Couldn't start the update. Windows did not start the installer (error 5).";
    app.wait("the problem", |app| app.sees(problem));
    assert_eq!((app.text().as_str(), log.downloads()), ("My note", 0));
    app.click("Dismiss");
    assert!(app.sees(OFFER));
}

/// The setup waits only a short time for a NotepadP2 that prints, so the app waits first. What
/// happens to the file meanwhile does not matter, because it is checked again.
#[test]
fn it_waits_for_the_printer_and_then_checks_the_installer_again() {
    type Change = fn(&Path);
    let cases: [(&str, Change); 5] = [
        ("", |_| {}),
        ("cancelled", |_| {}),
        ("The downloaded file changed.", |setup| {
            std::fs::write(setup, "another program").unwrap();
        }),
        ("The downloaded file could not be read.", |setup| {
            std::fs::remove_file(setup).unwrap();
        }),
        ("The downloaded file is not where NotepadP2 saved it.", |setup| {
            let folder = setup.parent().unwrap();
            let moved = folder.with_file_name("moved");
            std::fs::rename(folder, &moved).unwrap();
            let link = Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(folder)
                .arg(&moved)
                .output();
            assert!(link.unwrap().status.success());
        }),
    ];
    let data = turned_on();
    for (why, change) in cases {
        let mut world = World::new();
        let open = gate(&mut world);
        let (mut app, log) = world.start(data.clone());
        app.wait("the offer", |app| app.sees(OFFER));
        app.click("Update now");
        app.type_text("A page");
        let (go, wait) = channel();
        let wait = Some(wait);
        answer(
            &mut app,
            Answer {
                wait,
                ..Answer::default()
            },
        );
        app.ctrl(Key::P);
        open.send(()).unwrap();
        app.wait("the wait", |app| {
            app.sees("The update starts when printing is finished.")
        });
        if why == "cancelled" {
            app.click("Cancel");
            app.wait("the file is deleted", |_| log.downloads() == 0);
            assert!(app.sees(OFFER));
            go.send(()).unwrap();
            app.wait("the end", |app| !app.app().is_printing());
            assert!(log.has_started_nothing());
            continue;
        }
        assert!(log.has_started_nothing());
        let folder = std::fs::read_dir(&log.downloads)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let rights = Command::new("icacls").arg(&folder).output().unwrap();
        let rights = String::from_utf8_lossy(&rights.stdout).into_owned();
        assert!(!rights.contains("(I)"), "only its own rights: {rights}");
        assert_eq!(rights.matches("(OI)(CI)").count(), 3, "nobody else has any: {rights}");
        change(&folder.join("NotepadP2-setup-9.9.9.exe"));
        go.send(()).unwrap();
        if why.is_empty() {
            app.wait("the installer", |_| !log.has_started_nothing());
        } else {
            let problem = format!("Couldn't start the update. {why}");
            app.wait(&problem, |app| app.labels().iter().any(|l| l.starts_with(&problem)));
            assert!(log.has_started_nothing());
        }
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn pictures() {
    for theme in ["light", "dark"] {
        let mut world = World::new();
        let _open = gate(&mut world);
        let (mut app, _) = world.start(turned_on());
        app.wait("the offer", |app| app.sees(OFFER));
        app.command(&format!("Use the {theme} theme"));
        app.paste(&"A note with enough lines to fill the window.\n".repeat(60));
        for (size, name) in [(common::SIZE, "normal"), (egui::vec2(480.0, 320.0), "small")] {
            app.harness.set_size(size);
            app.settle();
            app.picture(&format!("update-{name}-{theme}"));
            app.ctrl(Key::Comma);
            app.picture(&format!("update-settings-{name}-{theme}"));
            app.press(Key::Escape);
        }
        app.click("Update now");
        app.picture(&format!("update-download-{theme}"));
        let mut world = World::new();
        world.install = Install::ByHand;
        let (mut app, _) = world.start(turned_on());
        app.wait("the offer", |app| app.sees(ONLY_PAGE));
        app.command(&format!("Use the {theme} theme"));
        app.picture(&format!("update-page-{theme}"));
    }
}
