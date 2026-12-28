//! The update check: is there a newer release of NotepadP2, and how to install it. It works as in
//! Folio, which signs its releases with the same key.
//!
//! NotepadP2 connects to the internet only here, and only when the user turned on "Check for
//! updates" in Settings. What reaches the network or another program is in [`Outside`], so tests
//! put their own in its place. Everything here may block, so it runs on a thread.
//!
//! A setup is started only when the publisher signed the list of checksums that it is in. It
//! closes NotepadP2, which keeps all text, and opens it again (`installer/notepadp2.iss`).

mod files;
mod net;

use crate::fsutil::same_path;
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LATEST: &str = "https://api.github.com/repos/zgriffiin/NotepadP2/releases/latest";
/// The only place a setup may be downloaded from.
const DOWNLOADS: &str = "https://github.com/zgriffiin/NotepadP2/releases/download/";
/// The release pages; the tag is added at the end.
const RELEASE_PAGES: &str = "https://github.com/zgriffiin/NotepadP2/releases/tag/";
/// The publisher's public key, as `minisign -G` writes it.
const RELEASE_KEY: &str = include_str!("../../installer/release-key.pub");

/// The largest setup that is downloaded or checked. It has about 5 MB.
const MAX_SETUP: usize = 256 * 1024 * 1024;
const MAX_ANSWER: usize = 1024 * 1024;
const MAX_SUMS: usize = 64 * 1024;
/// With one of minisign's post-quantum keys, a signature has about 10 KB.
const MAX_SIGNATURE: usize = 32 * 1024;
/// The most time the check, and the whole download of a setup, may take.
const CHECK_TIME: Duration = Duration::from_secs(60);
const DOWNLOAD_TIME: Duration = Duration::from_secs(5 * 60);

/// A release newer than this NotepadP2.
#[derive(Clone)]
pub struct Found {
    /// Such as `0.20.0`.
    pub version: String,
    /// The release page: what changed, and the downloads.
    pub page: String,
    /// The setup that updates this copy. `None` when no setup installed it, or when the release
    /// has no signed one; the user then gets the release page.
    pub setup: Option<Setup>,
}

/// A setup, the release's `SHA256SUMS.txt`, and the publisher's signature of that.
#[derive(Clone)]
pub struct Setup {
    name: String,
    url: String,
    sums_url: String,
    signature_url: String,
    /// Windows asks for admin rights.
    pub all_users: bool,
}

/// A downloaded setup that matched its checksum. It is checked again before it starts.
pub struct Download {
    path: PathBuf,
    sha256: [u8; 32],
}

/// How this copy was installed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Install {
    /// Not by the setup, so no setup can update it.
    ByHand,
    AllUsers,
    /// For this Windows account only.
    ThisUser,
}

/// Gets an address, with at most so many bytes, before this time.
type Get = dyn Fn(&str, usize, Instant) -> Result<Vec<u8>, String> + Send + Sync;
/// Starts a setup with these arguments.
type Start = dyn Fn(&Path, &str) -> Result<(), String> + Send + Sync;

/// This copy of NotepadP2, and what the update check reaches outside it.
pub struct Outside {
    pub version: String,
    pub install: Install,
    /// The public key that the releases are signed with.
    pub key: String,
    /// Where downloaded setups are kept.
    pub folder: Option<PathBuf>,
    pub get: Box<Get>,
    pub start: Box<Start>,
}

impl Default for Outside {
    /// The releases on GitHub.
    fn default() -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").into(),
            install: this_install(),
            key: RELEASE_KEY.into(),
            // Not in the temporary folder: on some PCs other accounts can replace that folder,
            // and with it what the path of the download leads to.
            folder: std::env::var_os("LOCALAPPDATA").map(|f| PathBuf::from(f).join("NotepadP2").join("updates")),
            get: Box::new(net::get),
            start: Box::new(|setup, arguments| net::shell_open(&setup.to_string_lossy(), arguments)),
        }
    }
}

impl Outside {
    /// Looks for a newer release. `None` also when the check failed, which is not shown.
    pub fn check(&self) -> Option<Found> {
        // The setup of an earlier update is done by now, because it started this NotepadP2.
        if let Some(folder) = &self.folder {
            files::remove_old_downloads(folder);
        }
        let answer = (self.get)(LATEST, MAX_ANSWER, Instant::now() + CHECK_TIME).ok()?;
        self.newer_release(&serde_json::from_slice(&answer).ok()?)
    }

    /// Reads GitHub's description of the latest release.
    fn newer_release(&self, release: &Value) -> Option<Found> {
        let tag = release.get("tag_name")?.as_str()?;
        if !safe_part(tag) || !is_newer(tag, &self.version) {
            return None;
        }
        let version = tag.strip_prefix('v').unwrap_or(tag);
        let url = |name: &str| {
            let mut assets = release.get("assets")?.as_array()?.iter();
            let asset = assets.find(|a| a.get("name").and_then(Value::as_str) == Some(name))?;
            let url = asset.get("browser_download_url")?.as_str()?;
            (is_download_url(url) && url.ends_with(&format!("/{name}"))).then(|| url.to_owned())
        };
        let setup = || {
            let name = format!("NotepadP2-setup-{version}.exe");
            Some(Setup {
                url: url(&name)?,
                sums_url: url("SHA256SUMS.txt")?,
                signature_url: url("SHA256SUMS.txt.minisig")?,
                name,
                all_users: self.install == Install::AllUsers,
            })
        };
        Some(Found {
            version: version.to_owned(),
            page: format!("{RELEASE_PAGES}{tag}"),
            setup: if self.install == Install::ByHand { None } else { setup() },
        })
    }

    /// Downloads the setup into a new private folder, and checks it.
    pub fn download(&self, setup: &Setup) -> Result<Download, String> {
        let deadline = Instant::now() + DOWNLOAD_TIME;
        // Windows' own reasons are only codes here.
        let get = |url: &str, limit| {
            let failed = "The download from GitHub didn't finish. Check your internet connection, and then try again.";
            (self.get)(url, limit, deadline).map_err(|_| failed.to_owned())
        };
        let sums = get(&setup.sums_url, MAX_SUMS)?;
        let signature = get(&setup.signature_url, MAX_SIGNATURE)?;
        // No checksum is read before the signature of the list is checked.
        verify_signature(&self.key, &sums, &String::from_utf8_lossy(&signature))?;
        let expected = checksum_for(&String::from_utf8_lossy(&sums), &setup.name)
            .ok_or("The release has no checksum for the installer.")?;
        let bytes = get(&setup.url, MAX_SETUP)?;
        if net::sha256(&bytes)? != expected {
            return Err("The download is damaged. Try again later.".into());
        }
        let path = self.new_folder()?.join(&setup.name);
        let written = std::fs::File::create_new(&path).and_then(|mut file| file.write_all(&bytes));
        written.map_err(|e| format!("The download could not be saved. {e}"))?;
        Ok(Download { path, sha256: expected })
    }

    /// A new folder that only this account can change. One that is there already is never used,
    /// because somebody else may have made it.
    fn new_folder(&self) -> Result<PathBuf, String> {
        let failed = |why: String| format!("There is no folder for the download. {why}");
        let base = self.folder.as_ref();
        let base = base.ok_or_else(|| failed("LOCALAPPDATA is not set.".into()))?;
        std::fs::create_dir_all(base).map_err(|e| failed(e.to_string()))?;
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let time = since.map_or(0, |d| d.as_nanos());
        let path = base.join(format!("NotepadP2-update-{}-{time}", std::process::id()));
        files::create_private_folder(&path).map_err(|e| failed(e.to_string()))?;
        Ok(path)
    }

    /// Starts the setup, if the file is still the one that was checked. It updates without
    /// questions, for the same users as before. Without `keeps_text`, it checks first whether
    /// NotepadP2 can keep its text.
    pub fn install(&self, download: &Download, keeps_text: bool) -> Result<(), String> {
        let users = if self.install == Install::AllUsers {
            "/ALLUSERS"
        } else {
            "/CURRENTUSER"
        };
        let kept = if keeps_text { " /TEXTISKEPT" } else { "" };
        files::start_if_unchanged(&download.path, &download.sha256, || {
            (self.start)(&download.path, &format!("/SILENT /NORESTART {users}{kept}"))
        })
    }
}

impl Download {
    /// Deletes a setup that will not be used.
    pub fn discard(self) {
        let _ = std::fs::remove_file(&self.path);
        if let Some(folder) = self.path.parent() {
            let _ = std::fs::remove_dir(folder);
        }
    }
}

/// How the running copy was installed: the setup puts its uninstaller beside it, and an
/// installation for all users is in Program Files.
fn this_install() -> Install {
    let exe = std::env::current_exe().ok();
    let Some(folder) = exe.as_deref().and_then(Path::parent) else {
        return Install::ByHand;
    };
    if !folder.join("unins000.exe").is_file() {
        return Install::ByHand;
    }
    let programs = std::env::var_os("ProgramFiles").map(PathBuf::from);
    if programs.is_some_and(|programs| folder.ancestors().any(|f| same_path(f, &programs))) {
        Install::AllUsers
    } else {
        Install::ThisUser
    }
}

/// A version as `[major, minor, patch]`, and whether it has a pre-release part (`1.1.0-beta`).
/// A leading `v` is allowed. Anything else, build metadata (`+…`) included, is not a version.
fn parse_version(text: &str) -> Option<([u64; 3], bool)> {
    let text = text.strip_prefix('v').unwrap_or(text);
    let (core, pre) = match text.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (text, None),
    };
    if pre.is_some_and(|pre| pre.is_empty() || !pre.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'))
    {
        return None;
    }
    let mut parts = core.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts
            .next()
            .filter(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))?;
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some((numbers, pre.is_some()))
}

/// True when the release tagged `tag` is newer than the `current` version. Pre-releases are
/// never offered; a pre-release build is older than the release of the same number.
fn is_newer(tag: &str, current: &str) -> bool {
    let (Some((new, new_pre)), Some((now, now_pre))) = (parse_version(tag), parse_version(current)) else {
        return false;
    };
    !new_pre && (new > now || (new == now && now_pre))
}

/// A part of a download URL: letters, digits, `.`, `-` and `_`, and not `.` or `..`.
fn safe_part(part: &str) -> bool {
    !part.is_empty()
        && part != "."
        && part != ".."
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// True for `https://github.com/zgriffiin/NotepadP2/releases/download/<tag>/<file>` and nothing
/// else: no other site, no query, no `..`.
fn is_download_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix(DOWNLOADS) else {
        return false;
    };
    let mut parts = rest.split('/');
    let (Some(tag), Some(file), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    safe_part(tag) && safe_part(file)
}

/// Checks that `signature` (the text of a `.minisig` file) is the publisher's signature of
/// `signed`, with the public key `key` (the text of a `.pub` file). Only the prehashed format
/// that `minisign -S` writes counts, not the legacy one.
fn verify_signature(key: &str, signed: &[u8], signature: &str) -> Result<(), String> {
    let valid = minisign_verify::PublicKey::decode(key)
        .and_then(|key| {
            let signature = minisign_verify::Signature::decode(signature)?;
            key.verify(signed, &signature, false)
        })
        .is_ok();
    if valid {
        Ok(())
    } else {
        Err("The update is not signed by the publisher of NotepadP2.".into())
    }
}

/// The SHA-256 that a `SHA256SUMS.txt` lists for `name`. Lines read `<hex>  <name>` (a `*`
/// before the name is allowed). `None` when the name is missing or listed with two hashes.
fn checksum_for(sums: &str, name: &str) -> Option<[u8; 32]> {
    let mut found = None;
    for line in sums.trim_start_matches('\u{feff}').lines() {
        let Some((hex, file)) = line.trim_end().split_once(' ') else {
            continue;
        };
        let file = file.trim_start();
        if file.strip_prefix('*').unwrap_or(file) != name {
            continue;
        }
        let hash = parse_sha256(hex)?;
        if found.is_some_and(|f| f != hash) {
            return None;
        }
        found = Some(hash);
    }
    found
}

/// 64 hexadecimal digits.
fn parse_sha256(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut hash = [0; 32];
    for (byte, pair) in hash.iter_mut().zip(hex.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(hash)
}
