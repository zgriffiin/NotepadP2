<div align="center">

<img src="assets/notepadp2.png" width="96" alt="NotepadP2 icon">

# NotepadP2

**A fast, simple text editor for Windows that keeps your unsaved notes.**

Notes, Markdown, XML, JSON, SQL and logs, in tabs that come back every time you open the app.<br>
Free and open source, also for use at work. No account and no cloud.

[![Download for Windows](https://img.shields.io/badge/Download-NotepadP2%200.20-015bf4?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/zgriffiin/NotepadP2/releases/latest)

![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows&logoColor=white)
![MIT license](https://img.shields.io/badge/license-MIT-2e9d6a)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshot-dark.png">
  <img src="docs/screenshot.png" alt="NotepadP2 with a formatted Markdown document open and the list of tabs on the right" width="900">
</picture>

</div>

## Why NotepadP2

Many people keep a text editor such as Notepad++ open all day with dozens of tabs: notes that were never saved to a file, an XML export, a log, a to-do list. NotepadP2 is made for that. It has the tools for daily work with text files, and keeps them out of sight until you ask for them. The window shows your text, a list of tabs, and buttons for a new note, opening a file, saving, and all commands (**…**).

| | |
|---|---|
| ⚡ **Fast** | The window opens in a fraction of a second, and typing and scrolling stay smooth, even in an XML file that is a single line of two million characters. |
| 🛡️ **Keeps your notes** | Close the app or restart the PC without saving anything: your notes and unsaved changes come back. After a crash or a power cut, at most the last few seconds are missing. |
| 🎯 **Simple** | Every command is in one searchable list. Press Ctrl+Shift+P, or click **…**, and type what you want to do. |
| 🔒 **Private** | NotepadP2 sends your text nowhere. It has no account, collects no usage data, and connects to the internet only to look for updates, if you turn that on. |

## Install

1. Open the [latest release](https://github.com/zgriffiin/NotepadP2/releases/latest) and, under "Assets", click **`NotepadP2-setup-0.20.0.exe`**.
2. Run it, and choose to install only for you (no admin rights) or for all users of the PC (needs admin rights).
3. On the last page, choose to open Windows Settings if you want NotepadP2 to open your text files by default, and select NotepadP2 there for each file type you want. Windows does not let an app set that by itself.

NotepadP2 needs 64-bit Windows 10 or 11 and a graphics driver with OpenGL support. Nearly every PC has one. A few virtual machines do not; there, NotepadP2 says so when you start it.

**Windows warning:** the installer is not code-signed yet, so Microsoft Defender SmartScreen may say "Windows protected your PC". Click **More info**, then **Run anyway**. On a PC that your organization manages, "Run anyway" may be missing. In that case, ask your IT department; the source code is on this page, and the SHA-256 checksum of the installer is on the release page.

**Update:** in Settings (Ctrl+comma), turn on **Check for updates**. It is off until you do. Each time NotepadP2 starts, it then asks GitHub for the latest version and tells you when there is a newer one. **Update now** downloads the installer, checks the publisher's signature, and opens the new version with your notes and unsaved changes. You can also run a newer installer yourself. Version 0.10 has no update check, so install 0.20 over it once. To change between an installation only for you and one for all users, uninstall first.

**Uninstall:** use Settings > Apps > Installed apps. Your settings and your unsaved notes stay in `%APPDATA%\NotepadP2`, and are there again when you install NotepadP2 later. Delete that folder to remove them permanently.

## Features

### Tabs and notes

- **Tabs come back** when you start the app: their order, pinned tabs, scroll position, notes and unsaved changes.
- **Notes need no file.** Click "New note" at the end of the tabs, or press Ctrl+N, and type. The first line becomes the name of the note.
- **Closing a note does not ask.** "Reopen closed tab" (Ctrl+Shift+T) brings it back. 30 days after you close it, a note is deleted permanently.
- **Closing a file with unsaved changes asks** whether to save them.
- **Tabs are on the right**, where long names stay readable. Settings can move them to the top.
- **Coming from Notepad++?** "Import tabs from Notepad++" brings your open tabs and unsaved notes with you. It only reads them, so Notepad++ stays as it was. It finds a standard installation of Notepad++, not a portable copy.

### Markdown

- **Markdown files open formatted**, with headings, lists, check boxes, tables, links and code. You edit them in that view, as in a word processor.
- **Your file keeps its style.** What you did not change stays in the file exactly as it was.
- "Show Markdown source" (Ctrl+Shift+M) shows the text with its Markdown syntax.
- Images show their description, not the image itself.

### XML, JSON and other files

- **Syntax highlighting** for XML, HTML, JSON, SQL, YAML, settings files, logs, CSS, JavaScript, TypeScript, Java, C#, Python, Rust, PowerShell, and shell and batch scripts.
- **Format** (Alt+Shift+F) indents XML or JSON, and "Make compact" puts it on one line again. Neither changes the data.
- **Error checking:** when XML or JSON has an error, NotepadP2 marks the place and says what is wrong. F8 goes there.
- **Collapse** XML elements and JSON sections that you do not need to see.

### Find and replace

- **Find** (Ctrl+F) marks and counts the matches in the tab. **Replace** (Ctrl+H) changes one match or all of them, and one Undo takes it back.
- **Find in all tabs** (Ctrl+Shift+F) searches every open file and note. Ctrl+Shift+H replaces in all of them, and first shows how many matches there are.
- Match case, whole words and regular expressions are options.

### Files and printing

- **Safe saving:** a failed save never damages the file. NotepadP2 keeps the encoding and line endings of a file as they are.
- **Changes by other programs:** when another program changes an open file, the tab shows the new text. If you have unsaved changes, NotepadP2 asks which version to keep.
- **Printing** (Ctrl+P) uses the Windows print dialog. Markdown prints formatted. In Settings, choose what the footer shows: the page number, the file name and the page number, or nothing.
- **Light or dark theme**, or the same as Windows.

## Keyboard shortcuts

| Action | Shortcut |
|---|---|
| All commands | Ctrl+Shift+P or F1 |
| New note | Ctrl+N |
| Open / Save / Save as | Ctrl+O / Ctrl+S / Ctrl+Shift+S |
| Close tab / Reopen closed tab | Ctrl+W / Ctrl+Shift+T |
| Next / previous tab | Ctrl+Tab / Ctrl+Shift+Tab |
| Find / Replace | Ctrl+F / Ctrl+H |
| Find / Replace in all tabs | Ctrl+Shift+F / Ctrl+Shift+H |
| Next / previous match | F3 / Shift+F3 |
| Go to line | Ctrl+G |
| Format XML or JSON | Alt+Shift+F |
| Go to the error in XML or JSON | F8 |
| Markdown source / formatted | Ctrl+Shift+M |
| Bold / Italic / Link in Markdown | Ctrl+B / Ctrl+I / Ctrl+K |
| Wrap long lines | Alt+Z |
| Larger / smaller / normal text | Ctrl+Plus / Ctrl+Minus / Ctrl+0 |
| Print | Ctrl+P |
| Settings | Ctrl+Comma |

The command list shows the shortcut beside each command.

## Performance

Measured on a work laptop with integrated Intel graphics:

| | |
|---|---|
| Window on screen, with 40 notes (the first start after a restart of the PC can take a second or more) | **about 0.3 s** |
| Handling a key press, in an XML file that is one line of two million characters, or in a 56 MB log with 800,000 lines (measured in the automated speed test) | **3 ms or less** |
| Memory with 40 notes open | **about 55 MB** |
| Memory with that 56 MB log open | **about 200 MB** |

A large file scrolls like a small one, because NotepadP2 prepares only the text in view. Reading files, searching, checking XML and JSON, and printing run in the background.

## Limits

- **Unsaved notes are kept in your Windows profile, not in a backup.** NotepadP2 protects them against a crash, not against a broken or lost PC. Save what matters to a file in a folder that is backed up.
- **Files over 1 GB** do not open.
- **Hebrew and Arabic** words overlap in print.
- There are no macros, no plugins and no search in files that are not open. That is by design, to keep the app small.
- This is an early version. It comes without warranty or guaranteed support.

Found a problem, or missing something? [Open an issue](https://github.com/zgriffiin/NotepadP2/issues) (needs a GitHub account). Please leave out customer data and other confidential text, because everybody can read the issues.

## For developers

NotepadP2 is a native Windows program written in Rust with egui. To build it, you need Windows 10 or 11 and Rust 1.95 or later (MSVC toolchain):

```powershell
cargo build --release
```

This writes `target\release\notepadp2.exe`. `powershell -NoProfile -File scripts/check.ps1` runs the checks that every change must pass. `powershell -NoProfile -File scripts/build-installer.ps1` builds the installer and needs Inno Setup 6.7 or later. `scripts/sign-release.ps1` signs a release, and needs the publisher's key.

[docs/product.md](docs/product.md) describes what the app does and why, and [AGENTS.md](AGENTS.md) how the code is organized.

## License

NotepadP2 is released under the [MIT license](LICENSE). It is an independent project and is not connected with Notepad++.
