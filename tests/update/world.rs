//! A table in place of the internet, and an app that takes an update from there.

use super::common::{self, TestApp, folder};
use notepadp2::app::App;
use notepadp2::update::{Install, Outside};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

/// A key made for this test. It signed the checksums below, with `minisign -S`.
pub const KEY: &str = "untrusted comment: test\nU0ylxFxrrFcrkr0xtNDry7NjA/IJ7vGpMZhPUwv2oN6JIIVscL3QI+sX\n";
pub const OTHER_KEY: &str = "untrusted comment: test\nU0xzEBeTplPedWSPd4OtYu56UCP/YqCcuQOB83iupaexspjc+x9pMt1g\n";
const SIGNATURE: &str = include_str!("SHA256SUMS.txt.minisig");
pub const SUMS: &str = "c739e08eaf56e5731aa7be20e30ee0578d382ef57d041bb7e026feea13b82c90  NotepadP2-setup-9.9.9.exe\n";
pub const SETUP: &str = "a newer setup";

pub const LATEST: &str = "https://api.github.com/repos/zgriffiin/NotepadP2/releases/latest";
pub const DOWNLOADS: &str = "https://github.com/zgriffiin/NotepadP2/releases/download/";
/// What is on GitHub, and what the app did.
pub struct World {
    pub pages: HashMap<String, Vec<u8>>,
    /// The app with this key, version and installation looks for an update.
    pub key: &'static str,
    pub version: &'static str,
    pub install: Install,
    /// The download of the installer waits for a word from here.
    pub gate: Option<Receiver<()>>,
    /// Why Windows does not start the installer.
    pub refuses: Option<&'static str>,
}

/// What a run of the app asked for and started.
#[derive(Clone, Default)]
pub struct Log {
    pub asked: Arc<Mutex<Vec<String>>>,
    /// The file name, the content and the arguments of each installer that was started.
    pub started: Arc<Mutex<Vec<(String, String, String)>>>,
    pub downloads: PathBuf,
}

impl World {
    /// Version 9.9.9 is out.
    pub fn new() -> Self {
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

    pub fn put(&mut self, name: &str, content: &str) {
        self.pages.insert(format!("{DOWNLOADS}v9.9.9/{name}"), content.into());
    }

    /// GitHub describes this tag as the latest release, with its files at `downloads`.
    pub fn release(&mut self, tag: &str, downloads: &str) {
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
    pub fn start(self, data: PathBuf) -> (TestApp, Log) {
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
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    pub fn has_started_nothing(&self) -> bool {
        self.started.lock().unwrap().is_empty()
    }

    pub fn downloads(&self) -> usize {
        std::fs::read_dir(&self.downloads).unwrap().count()
    }
}

/// Lets a download go on when it is dropped, or when it is told.
pub fn gate(world: &mut World) -> Sender<()> {
    let (open, gate) = channel();
    world.gate = Some(gate);
    open
}
