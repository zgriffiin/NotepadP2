//! Commands for Markdown: how the text looks, and links.

use super::files::{Done, Files};
use super::{App, Front, Tab};
use crate::commands::{BASE, CTRL, CTRL_SHIFT, Command, Menu, key};
use crate::present::{Format, Kind, Plain, Presenter};
use crate::ui_link::LinkBox;
use eframe::egui::{Key, Modifiers};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Files that open in their own programs. Any other file opens here, as text, so a link never
/// starts a program.
const DOCUMENTS: &str = " pdf docx xlsx pptx doc xls ppt png jpg jpeg gif webp bmp svg ";

/// The longest selection to format at once, in characters. A longer one would hold the app up.
const MOST_FORMATTED: usize = 500_000;
/// The same for the text of a link, which goes into a field.
const MOST_LINKED: usize = 5_000;

/// What the commands that change the formatted text have in common.
const FORMAT: Command = Command {
    when: |app| app.tab().is_formatted() && !app.tab().doc.read_only,
    ..BASE
};

pub const COMMANDS: &[Command] = &[
    Command {
        name: "Bold",
        keys: &[key(CTRL, Key::B)],
        words: "strong format",
        on: Some(|app| app.is_on(&Format::Bold)),
        run: |app, _| app.format(Format::Bold),
        ..FORMAT
    },
    Command {
        name: "Italic",
        keys: &[key(CTRL, Key::I)],
        words: "emphasis format",
        on: Some(|app| app.is_on(&Format::Italic)),
        run: |app, _| app.format(Format::Italic),
        ..FORMAT
    },
    Command {
        name: "Strikethrough",
        words: "crossed out format",
        on: Some(|app| app.is_on(&Format::Strike)),
        run: |app, _| app.format(Format::Strike),
        ..FORMAT
    },
    Command {
        name: "Heading 1",
        keys: &[key(CTRL, Key::Num1)],
        words: "title format",
        on: Some(|app| app.is_on(&Format::Heading(1))),
        run: |app, _| app.format(Format::Heading(1)),
        ..FORMAT
    },
    Command {
        name: "Heading 2",
        keys: &[key(CTRL, Key::Num2)],
        words: "title format",
        on: Some(|app| app.is_on(&Format::Heading(2))),
        run: |app, _| app.format(Format::Heading(2)),
        ..FORMAT
    },
    Command {
        name: "Heading 3",
        keys: &[key(CTRL, Key::Num3)],
        words: "title format",
        on: Some(|app| app.is_on(&Format::Heading(3))),
        run: |app, _| app.format(Format::Heading(3)),
        ..FORMAT
    },
    Command {
        name: "Normal text",
        keys: &[key(CTRL_SHIFT, Key::N)],
        words: "paragraph body format",
        on: Some(|app| app.is_on(&Format::Heading(0))),
        run: |app, _| app.format(Format::Heading(0)),
        ..FORMAT
    },
    Command {
        name: "Bulleted list",
        keys: &[key(CTRL_SHIFT, Key::L)],
        words: "items format",
        on: Some(|app| app.is_on(&Format::Bullets)),
        run: |app, _| app.format(Format::Bullets),
        ..FORMAT
    },
    Command {
        name: "Numbered list",
        words: "items format",
        on: Some(|app| app.is_on(&Format::Numbers)),
        run: |app, _| app.format(Format::Numbers),
        ..FORMAT
    },
    Command {
        name: "Checklist",
        words: "items tasks to-do format",
        on: Some(|app| app.is_on(&Format::Checks)),
        run: |app, _| app.format(Format::Checks),
        ..FORMAT
    },
    Command {
        name: "Check or uncheck item",
        keys: &[key(CTRL, Key::Enter)],
        words: "task done to-do",
        when: |app| (FORMAT.when)(app) && app.tab().view.has_check(&app.tab().doc),
        run: |app, _| app.format(Format::Check),
        ..BASE
    },
    Command {
        name: "Quote",
        words: "format",
        on: Some(|app| app.is_on(&Format::Quote)),
        run: |app, _| app.format(Format::Quote),
        ..FORMAT
    },
    Command {
        name: "Code",
        words: "format",
        on: Some(|app| app.is_on(&Format::Code)),
        run: |app, _| app.format(Format::Code),
        ..FORMAT
    },
    Command {
        name: "Insert or change link",
        keys: &[key(CTRL, Key::K)],
        words: "remove address web page",
        menu: Menu::Text,
        run: |app, _| {
            let tab = app.tab_mut();
            if tab.doc.selection().range().len() > MOST_LINKED {
                return app.tell(
                    "Couldn't make a link of that much text. Select up to 5,000 characters.",
                    true,
                );
            }
            match tab.view.link(&tab.doc) {
                Some(link) => app.toggle(Front::Link(LinkBox::new(link))),
                None => app.tell("There can't be a link in this part of the text.", true),
            }
        },
        ..FORMAT
    },
    Command {
        name: "Open link",
        keys: &[key(Modifiers::ALT, Key::Enter)],
        words: "follow go to address web page",
        when: |app| app.tab().is_formatted() && app.tab().view.address_at_caret(&app.tab().doc).is_some(),
        menu: Menu::Text,
        run: |app, _| {
            if let Some(address) = app.tab().view.address_at_caret(&app.tab().doc) {
                app.open_link(&address);
            }
        },
        ..BASE
    },
    Command {
        name: "Show Markdown source",
        keys: &[key(CTRL_SHIFT, Key::M)],
        words: "signs raw text view",
        when: |app| app.tab().is_formatted(),
        run: |app, _| app.tab_mut().show_source(true),
        ..BASE
    },
    Command {
        name: "Show formatted",
        keys: &[key(CTRL_SHIFT, Key::M)],
        words: "Markdown view",
        when: |app| app.tab().shows_source,
        run: |app, _| app.tab_mut().show_source(false),
        ..BASE
    },
    Command {
        name: "Show as Markdown",
        words: "note format view",
        when: |app| app.tab().path.is_none() && app.tab().kind != Kind::Markdown,
        run: |app, _| app.tab_mut().set_kind(Kind::Markdown),
        ..BASE
    },
    Command {
        name: "Show as plain text",
        words: "note Markdown view",
        when: |app| app.tab().path.is_none() && app.tab().kind == Kind::Markdown,
        run: |app, _| app.tab_mut().set_kind(Kind::Plain),
        ..BASE
    },
];

impl Tab {
    /// True when the tab shows Markdown as a finished document.
    pub fn is_formatted(&self) -> bool {
        self.kind == Kind::Markdown && !self.shows_source
    }

    /// Shows the Markdown text with its signs, or formatted.
    pub fn show_source(&mut self, on: bool) {
        self.shows_source = on;
        self.present();
        self.view.reveal_caret();
    }

    /// Shows the text as the tab is to show it now. The place in it stays.
    pub(super) fn present(&mut self) {
        self.view.present(self.presenter());
    }

    pub(super) fn presenter(&self) -> Box<dyn Presenter> {
        if self.shows_source {
            Box::new(Plain)
        } else {
            self.kind.presenter()
        }
    }
}

impl App {
    /// Changes how the selected text looks.
    pub fn format(&mut self, format: Format) {
        if self.tab().doc.selection().range().len() > MOST_FORMATTED {
            return self.tell(
                "Couldn't format that much text at once. Select up to 500,000 characters.",
                true,
            );
        }
        let tab = self.tab_mut();
        tab.view.format(&mut tab.doc, format);
    }

    fn is_on(&self, format: &Format) -> bool {
        let tab = self.tab();
        tab.view.is_on(&tab.doc, format)
    }

    /// Puts `show` in place of what opens an address or a document in Windows, for tests.
    pub fn set_show(&mut self, show: fn(&OsStr)) {
        self.show = show;
    }

    /// Opens the file that a link leads to, if it is one for this app.
    pub(super) fn link_found(&mut self, found: Result<Option<PathBuf>, String>) {
        self.files.links -= 1;
        match found {
            Ok(path) => self.open(path.into_iter().collect()),
            Err(why) => self.tell(why, true),
        }
    }

    /// Opens the address of a link: a web page, a mail or a document in their own programs, and
    /// any other file here. Nothing else opens.
    pub fn open_link(&mut self, address: &str) {
        let show = self.show;
        let scheme = address.to_lowercase();
        if ["http://", "https://", "mailto:"].iter().any(|s| scheme.starts_with(s)) {
            let address = address.to_owned();
            self.files.look_up(move || {
                show(address.as_ref());
                Ok(None)
            });
            return;
        }
        let folder = self.tab().path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        // The name of a file can have a `#` in it, which else starts the name of a part of it.
        let (start, rest) = address.split_at(address.find(['#', '?']).unwrap_or(address.len()));
        let part = file_of(start, folder.clone());
        // Such a name does not lead out of the folder that its start names.
        let leads_out = decoded(rest).split(['/', '\\']).any(|part| part.trim() == "..");
        let whole = file_of(address, folder).ok().filter(|_| !leads_out);
        self.files.look_up(move || {
            let path = match &whole {
                Some(whole) if whole.exists() => whole.clone(),
                _ => part?,
            };
            if !path.exists() {
                let path = whole.unwrap_or(path);
                return Err(format!("Couldn't open {}. There is no such file.", path.display()));
            }
            if path.is_dir() {
                // Without the sign at its end, Windows would rather start a program that has the
                // name of the folder, such as `Handbook.bat` beside `Handbook`.
                show(path.join("").as_os_str());
                return Ok(None);
            }
            let extension = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
            if DOCUMENTS.contains(&format!(" {extension} ")) {
                show(path.as_os_str());
                return Ok(None);
            }
            Ok(Some(path))
        });
    }
}

impl Files {
    /// Looks for the file of a link on a thread. When `find` returns one, it opens here.
    pub(super) fn look_up(&mut self, find: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static) {
        self.links += 1;
        self.start(move |reply| reply.send(Done::Found(find())));
    }
}

/// Opens an address or a document as Windows Explorer does.
pub fn show(address: &OsStr) {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = address.encode_wide().chain([0]).collect();
    let none = std::ptr::null();
    // SAFETY: the address ends with a zero and lives until the call returns; the rest is unset.
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            none,
            wide.as_ptr(),
            none,
            none,
            windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
    }
}

const NO_ADDRESS: &str = "This link doesn't lead to a web page, an e-mail address or a file.";
const FAR: &str = "A link doesn't open a file on another computer. Open the file from Windows Explorer.";
const NO_FOLDER: &str = "Save this note first. The path in this link starts from the folder that the note is in.";

/// The file that the address of a link names, or why there is none. A path to another computer
/// is not one, because even asking whether the file is there sends the user's name to it.
fn file_of(address: &str, folder: Option<PathBuf>) -> Result<PathBuf, &'static str> {
    let starts = |scheme: &str| {
        address
            .get(..scheme.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(scheme))
    };
    let address = match () {
        () if starts("file:///") => &address[8..],
        () if starts("file://") => return Err(FAR),
        () => address,
    };
    let path = decoded(address).replace('/', "\\");
    let drive = path.as_bytes().get(1) == Some(&b':');
    if path.starts_with("\\\\") {
        return Err(FAR);
    }
    if path.is_empty() || (path.contains(':') && !(drive && path.matches(':').count() == 1)) {
        return Err(NO_ADDRESS);
    }
    let path = if drive {
        PathBuf::from(path)
    } else {
        folder.ok_or(NO_FOLDER)?.join(path)
    };
    // Without parts such as `.\`, which would make Windows look for a program after all (see
    // `open_link`), and which could hide a path to another computer.
    let path = std::path::absolute(path).map_err(|_| NO_ADDRESS)?;
    if path.to_string_lossy().starts_with("\\\\") {
        return Err(FAR);
    }
    Ok(path)
}

/// Text with characters such as `%20` in their usual form.
fn decoded(text: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = text.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let code = after.get(..2).filter(|_| first == b'%');
        let code = code.and_then(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok());
        bytes.push(code.unwrap_or(first));
        rest = if code.is_some() { &after[2..] } else { after };
    }
    String::from_utf8_lossy(&bytes).into_owned()
}
