//! Commands for Markdown: how the text looks, and links.

use super::{App, Front, Tab};
use crate::commands::{BASE, CTRL, CTRL_SHIFT, Command, Menu, key};
use crate::present::{Format, Kind, Plain};
use crate::ui_link::LinkBox;
use eframe::egui::{Key, Modifiers};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Files that open in their own programs. Any other file opens here, as text, so a link never
/// starts a program.
const DOCUMENTS: &str = " pdf docx xlsx pptx doc xls ppt png jpg jpeg gif webp bmp svg ";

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
        run: |app, _| app.format(Format::Bold),
        ..FORMAT
    },
    Command {
        name: "Italic",
        keys: &[key(CTRL, Key::I)],
        words: "emphasis format",
        run: |app, _| app.format(Format::Italic),
        ..FORMAT
    },
    Command {
        name: "Strikethrough",
        words: "crossed out format",
        run: |app, _| app.format(Format::Strike),
        ..FORMAT
    },
    Command {
        name: "Heading 1",
        keys: &[key(CTRL, Key::Num1)],
        words: "title format",
        run: |app, _| app.format(Format::Heading(1)),
        ..FORMAT
    },
    Command {
        name: "Heading 2",
        keys: &[key(CTRL, Key::Num2)],
        words: "title format",
        run: |app, _| app.format(Format::Heading(2)),
        ..FORMAT
    },
    Command {
        name: "Heading 3",
        keys: &[key(CTRL, Key::Num3)],
        words: "title format",
        run: |app, _| app.format(Format::Heading(3)),
        ..FORMAT
    },
    Command {
        name: "Normal text",
        keys: &[key(CTRL_SHIFT, Key::N)],
        words: "paragraph body format",
        run: |app, _| app.format(Format::Heading(0)),
        ..FORMAT
    },
    Command {
        name: "Bulleted list",
        keys: &[key(CTRL_SHIFT, Key::L)],
        words: "items format",
        run: |app, _| app.format(Format::Bullets),
        ..FORMAT
    },
    Command {
        name: "Numbered list",
        words: "items format",
        run: |app, _| app.format(Format::Numbers),
        ..FORMAT
    },
    Command {
        name: "Checklist",
        words: "items tasks to-do format",
        run: |app, _| app.format(Format::Checks),
        ..FORMAT
    },
    Command {
        name: "Check or uncheck item",
        keys: &[key(CTRL, Key::Enter)],
        words: "task done to-do",
        run: |app, _| app.format(Format::Check),
        ..FORMAT
    },
    Command {
        name: "Quote",
        words: "format",
        run: |app, _| app.format(Format::Quote),
        ..FORMAT
    },
    Command {
        name: "Code",
        words: "format",
        run: |app, _| app.format(Format::Code),
        ..FORMAT
    },
    Command {
        name: "Insert link",
        keys: &[key(CTRL, Key::K)],
        words: "change remove address web page",
        menu: Menu::Text,
        run: |app, _| {
            let tab = app.tab_mut();
            let link = LinkBox::new(tab.view.link(&tab.doc));
            app.toggle(Front::Link(link));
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
        self.view
            .present(if on { Box::new(Plain) } else { self.kind.presenter() });
        self.view.reveal_caret();
    }
}

impl App {
    /// Changes how the selected text looks.
    pub fn format(&mut self, format: Format) {
        let tab = self.tab_mut();
        tab.view.format(&mut tab.doc, format);
    }

    /// Puts `show` in place of what opens an address or a document in Windows, for tests.
    pub fn set_show(&mut self, show: fn(&OsStr)) {
        self.show = show;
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
        let Some(path) = file_of(address, folder) else {
            self.tell(
                "This link doesn't lead to a web page, an e-mail address or a file.",
                true,
            );
            return;
        };
        self.files.look_up(move || {
            if !path.exists() {
                return Err(format!("Couldn't open {}. There is no such file.", path.display()));
            }
            let extension = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
            if path.is_dir() || DOCUMENTS.contains(&format!(" {extension} ")) {
                show(path.as_os_str());
                return Ok(None);
            }
            Ok(Some(path))
        });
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

/// The file that the address of a link names. A path to another computer is not one, because
/// even asking whether the file is there sends the user's name to it.
fn file_of(address: &str, folder: Option<PathBuf>) -> Option<PathBuf> {
    let address = address.split(['#', '?']).next().filter(|a| !a.is_empty())?;
    let address = match address.get(..8) {
        Some(scheme) if scheme.eq_ignore_ascii_case("file:///") => &address[8..],
        _ => address,
    };
    let path = decoded(address).replace('/', "\\");
    let drive = path.as_bytes().get(1) == Some(&b':');
    if path.starts_with("\\\\") || (path.contains(':') && !(drive && path.matches(':').count() == 1)) {
        return None;
    }
    let path = if drive { PathBuf::from(path) } else { folder?.join(path) };
    let is_far = path.to_string_lossy().starts_with("\\\\");
    (!is_far).then_some(path)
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
