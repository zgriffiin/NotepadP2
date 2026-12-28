//! The update check: when it looks, what it offers, and that it only starts an installer that the
//! publisher signed. The app does all of it for real, except that a table stands in for the
//! internet and nothing is started.

mod common;

use common::printer::{Answer, answer};
use common::{TestApp, folder, start_in};
use egui::Key;
use notepadp2::app::App;
use notepadp2::update::{Install, Outside};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

/// A key made for this test. It signed the checksums below, with `minisign -S`.
const KEY: &str = "untrusted comment: test\nU0ylxFxrrFcrkr0xtNDry7NjA/IJ7vGpMZhPUwv2oN6JIIVscL3QI+sX\n";
const OTHER_KEY: &str = "untrusted comment: test\nU0xzEBeTplPedWSPd4OtYu56UCP/YqCcuQOB83iupaexspjc+x9pMt1g\n";
const SIGNATURE: &str = include_str!("update/SHA256SUMS.txt.minisig");
const SUMS: &str = "c739e08eaf56e5731aa7be20e30ee0578d382ef57d041bb7e026feea13b82c90  NotepadP2-setup-9.9.9.exe\n";
const SETUP: &str = "a newer setup";

const LATEST: &str = "https://api.github.com/repos/zgriffiin/NotepadP2/releases/latest";
const DOWNLOADS: &str = "https://github.com/zgriffiin/NotepadP2/releases/download/";
const OFFER: &str = "NotepadP2 9.9.9 is available. Updating closes NotepadP2 and opens it again with your notes and \
                     unsaved changes.";
const ONLY_PAGE: &str = "NotepadP2 9.9.9 is available on its release page.";
const SWITCH: &str = "Check for updates when NotepadP2 starts";

/// What is on GitHub, and what the app did.
struct World {
    pages: HashMap<String, Vec<u8>>,
    /// The app with this key, version and installation looks for an update.
    key: &'static str,
    version: &'static str,
    install: Install,
    /// The download of the installer waits for a word from here.
    gate: Option<Receiver<()>>,
    /// Why Windows does not start the installer.
    refuses: Option<&'static str>,
}

/// What a run of the app asked for and started.
#[derive(Clone, Default)]
struct Log {
    asked: Arc<Mutex<Vec<String>>>,
    /// The file name, the content and the arguments of each installer that was started.
    started: Arc<Mutex<Vec<(String, String, String)>>>,
    downloads: PathBuf,
}

impl World {
    /// Version 9.9.9 is out.
    fn new() -> Self {
        let mut world = Self {
            pages: HashMap::new(),
            key: KEY,
            version: "0.20.0",
            install: Install::ThisUser,
            gate: None,
            refuses: None,
        };
        world.release("v9.9.9", DOWNLOADS);
        for (name, content) in [
            ("NotepadP2-setup-9.9.9.exe", SETUP),
            ("SHA256SUMS.txt", SUMS),
            ("SHA256SUMS.txt.minisig", SIGNATURE),
        ] {
            world.put(name, content);
        }
        world
    }

    fn put(&mut self, name: &str, content: &str) {
        self.pages.insert(format!("{DOWNLOADS}v9.9.9/{name}"), content.into());
    }

    /// GitHub describes this tag as the latest release, with its files at `downloads`.
    fn release(&mut self, tag: &str, downloads: &str) {
        let version = tag.trim_start_matches('v');
        let names = [
            &format!("NotepadP2-setup-{version}.exe"),
            "SHA256SUMS.txt",
            "SHA256SUMS.txt.minisig",
        ];
        let assets = names.map(|n| format!(r#"{{"name":"{n}","browser_download_url":"{downloads}{tag}/{n}"}}"#));
        let answer = format!(r#"{{"tag_name":"{tag}","assets":[{}]}}"#, assets.join(","));
        self.pages.insert(LATEST.into(), answer.into());
    }

    /// Starts the app in this world.
    fn start(self, data: PathBuf) -> (TestApp, Log) {
        let log = Log {
            downloads: folder(),
            ..Log::default()
        };
        let (asked, started) = (log.asked.clone(), log.started.clone());
        let (pages, refuses, gate) = (self.pages, self.refuses, self.gate.map(Mutex::new));
        let outside = Outside {
            version: self.version.into(),
            install: self.install,
            key: self.key.into(),
            folder: Some(log.downloads.clone()),
            get: Box::new(move |url, limit, _| {
                asked.lock().unwrap().push(url.to_owned());
                if let Some(gate) = gate.as_ref().filter(|_| url.ends_with(".exe")) {
                    let _ = gate.lock().unwrap().recv();
                }
                let page = pages.get(url).filter(|page| page.len() <= limit);
                page.cloned().ok_or_else(|| "The server answered 404.".into())
            }),
            start: Box::new(move |setup, arguments| {
                if let Some(why) = refuses {
                    return Err(why.into());
                }
                let name = setup.file_name().unwrap().to_string_lossy().into_owned();
                let content = std::fs::read_to_string(setup).unwrap();
                assert!(std::fs::write(setup, "another").is_err(), "nothing can change it now");
                started.lock().unwrap().push((name, content, arguments.into()));
                Ok(())
            }),
        };
        let app = common::start_app(move |cc| App::new(cc, Vec::new(), Some(data)).with_updates(outside));
        (app, log)
    }
}

impl Log {
    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    fn has_started_nothing(&self) -> bool {
        self.started.lock().unwrap().is_empty()
    }

    fn downloads(&self) -> usize {
        std::fs::read_dir(&self.downloads).unwrap().count()
    }
}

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

/// Lets a download go on when it is dropped, or when it is told.
fn gate(world: &mut World) -> Sender<()> {
    let (open, gate) = channel();
    world.gate = Some(gate);
    open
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
        (Install::ThisUser, "/SILENT /NORESTART /CURRENTUSER"),
        (Install::AllUsers, "/SILENT /NORESTART /ALLUSERS"),
    ] {
        let mut world = World::new();
        world.install = install;
        let (mut app, log) = world.start(data.clone());
        app.wait("the offer", |app| app.sees(OFFER));
        app.click("Update now");
        app.wait("the installer", |app| app.sees("The installer is starting…"));
        let expected = ("NotepadP2-setup-9.9.9.exe".into(), SETUP.into(), arguments.into());
        assert_eq!(*log.started.lock().unwrap(), [expected]);
        assert!(!app.sees("Update now"));
        assert_eq!(log.downloads(), 1);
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
        ("The server answered 404.", |w| {
            w.pages.remove(&format!("{DOWNLOADS}v9.9.9/NotepadP2-setup-9.9.9.exe"));
        }),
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
    let (mut app, log) = World::new().start(data.clone());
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
    app.type_text("Escape and the button take it away");
    app.app_mut().tell("Something else comes first.", true);
    app.settle();
    assert!(!app.sees(OFFER));
    app.press(Key::Escape);
    assert!(app.sees(OFFER));
    app.press(Key::Escape);
    assert!(!app.sees(OFFER));
    drop(app);

    let (mut app, _) = World::new().start(data);
    app.wait("the offer comes back at the next start", |app| app.sees(OFFER));
    app.click("Not now");
    assert!(!app.sees(OFFER) && log.has_started_nothing());
}

#[test]
fn a_download_can_be_cancelled_and_started_again() {
    let mut world = World::new();
    let open = gate(&mut world);
    let (mut app, log) = world.start(turned_on());
    app.wait("the offer", |app| app.sees(OFFER));
    app.click("Update now");
    app.wait("the download", |app| app.sees("Downloading NotepadP2 9.9.9…"));
    app.press(Key::Escape);
    assert!(app.sees("Cancel"), "Escape does not cancel it");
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
    world.refuses = Some("Windows could not start it (error 5).");
    let (mut app, log) = world.start(turned_on());
    app.type_text("My note");
    app.wait("the offer", |app| app.sees(OFFER));
    app.click("Update now");
    let problem = "Couldn't start the update. Windows could not start it (error 5).";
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
    let cases: [(&str, Change); 4] = [
        ("", |_| {}),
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
    let data = turned_on();
    for theme in ["light", "dark"] {
        let mut world = World::new();
        let _open = gate(&mut world);
        let (mut app, _) = world.start(data.clone());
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
        let (mut app, _) = world.start(data.clone());
        app.wait("the offer", |app| app.sees(ONLY_PAGE));
        app.picture(&format!("update-page-{theme}"));
    }
}
