<div align="center">

<img src="assets/notepadp2.png" width="96" alt="NotepadP2 icon">

# NotepadP2

**A fast, simple text editor for Windows that never loses a note.**

Notes, Markdown, XML, JSON, SQL and logs, in tabs that are still there tomorrow.<br>
No account, no cloud, no toolbar to study.

[![Download for Windows](https://img.shields.io/badge/Download-NotepadP2%200.10-015bf4?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/zgriffiin/NotepadP2/releases/latest)

![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows&logoColor=white)
![Written in Rust](https://img.shields.io/badge/Rust-1.95-b7410e?logo=rust&logoColor=white)
![MIT license](https://img.shields.io/badge/license-MIT-2e9d6a)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshot-dark.png">
  <img src="docs/screenshot.png" alt="NotepadP2 with a formatted Markdown document open and the list of tabs on the right" width="900">
</picture>

</div>

## Why NotepadP2

Many people keep a text editor open all day with dozens of tabs: notes that were never saved to a file, an XML export, a log, a list for tomorrow. NotepadP2 is made for that. It has the tools for daily work with text files, and keeps them out of sight until you ask for them. The window shows your text, a list of tabs and a few buttons.

| | |
|---|---|
| ⚡ **Fast** | The window opens in a fraction of a second, and typing and scrolling stay smooth, even in an XML file that is a single line of two million characters. |
| 🛡️ **Nothing is lost** | Close the app or restart the PC without saving anything. Every tab comes back with its text, saved or not. After a crash or a power cut, at most the last few seconds are missing. |
| 🎯 **Calm** | Every command is in one searchable box. Press Ctrl+Shift+P and type what you want to do. |
| 🔒 **Private** | Your text stays on your PC. NotepadP2 does not connect to the internet, has no account and sends no usage data. |

## Performance

Measured with the release build on a work laptop with integrated Intel graphics:

| | |
|---|---|
| Window on screen after launch, with 40 notes | **about 0.3 s** |
| Typing a character in an XML file that is one line of two million characters | **about 1 ms** |
| Typing a character in a log of 56 MB and 800,000 lines | **under 1 ms** |
| Memory with 40 notes open | **about 55 MB** |
| Memory with that 56 MB log open | **about 200 MB** |

How NotepadP2 stays fast:

- **Only the text in view is laid out and drawn**, so a large file scrolls like a small one.
- **Slow work runs in the background.** Reading and saving files, searching, checking XML and JSON, and printing do not hold up the window.
- **No browser inside.** NotepadP2 is one native program, written in Rust with egui.

## Features

### Tabs and notes

- **Tabs come back** when you start the app: their order, pinned tabs, scroll position and all unsaved text.
- **Notes need no file.** Click "New note" at the end of the tabs, or press Ctrl+N, and type. The first line becomes the name of the note.
- **Closing a note does not ask.** "Reopen closed tab" (Ctrl+Shift+T) brings it back, for 30 days.
- **Tabs are on the right**, where long names stay readable. Settings can move them to the top.
- **Coming from Notepad++?** "Import tabs from Notepad++" brings your open tabs and unsaved notes with you. It only reads them, so Notepad++ stays as it was.

### Markdown

- **Markdown files open formatted**, with headings, lists, check boxes, tables, links and code as in a finished document. You edit them in that view, as in a word processor.
- **The file stays yours.** What you did not change stays in the file exactly as it was.
- "Show Markdown source" (Ctrl+Shift+M) shows the text with its Markdown signs.

### XML, JSON and other files

- **Colors** for XML, HTML, JSON, SQL, YAML, settings files, logs and program code.
- **Format** (Alt+Shift+F) lays out XML or JSON with indentation, and "Make compact" does the reverse. Neither changes the data.
- **Errors in plain words:** when XML or JSON has an error, NotepadP2 marks the place and says what is wrong. F8 goes there.
- **Collapse** XML elements and JSON sections that you do not need to see.

### Find and replace

- **Find** (Ctrl+F) marks and counts every match in the tab. **Replace** (Ctrl+H) changes one match or all of them, and one Undo takes it back.
- **Find in all tabs** (Ctrl+Shift+F) searches every open file and note. Ctrl+Shift+H replaces in all of them, and first shows how many matches there are.
- Match case, whole words and regular expressions are options.

### Files and printing

- **Safe saving:** a failed save never damages the file. NotepadP2 keeps the encoding and line ends of a file as they are.
- **Changes by other programs:** when another program changes an open file, the tab shows the new text. If you have unsaved changes, NotepadP2 asks which version to keep.
- **Printing** (Ctrl+P) uses the Windows print dialog. Markdown prints formatted. The foot of each page shows the page number, the name of the file as well, or nothing, as you choose in Settings.
- **Light and dark** themes, or as Windows is set.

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
| Go to the error | F8 |
| Markdown source / formatted | Ctrl+Shift+M |
| Bold / Italic / Link in Markdown | Ctrl+B / Ctrl+I / Ctrl+K |
| Wrap long lines | Alt+Z |
| Larger / smaller / normal text | Ctrl+Plus / Ctrl+Minus / Ctrl+0 |
| Print | Ctrl+P |
| Settings | Ctrl+Comma |

The commands box shows the shortcut beside each command.

## Install

1. Download **`NotepadP2-setup-0.10.0.exe`** from the [latest release](https://github.com/zgriffiin/NotepadP2/releases/latest).
2. Run it, and choose to install only for you (no admin rights) or for all users of the PC (needs admin rights).
3. On the last page, choose to open Windows Settings if you want NotepadP2 to open your text files by default. Windows does not let an app set that by itself.

The setup is not code-signed yet, so Windows may say "Windows protected your PC". Click **More info**, then **Run anyway**. On a PC that your organization manages, this choice may be missing; ask your IT department.

**Update:** run the newer setup. It closes NotepadP2 and opens it again with all tabs and text. To change between "only for me" and "all users", uninstall first.

**Uninstall:** use Settings > Apps > Installed apps. Your settings and your unsaved notes stay in `%APPDATA%\NotepadP2`, and are there again when you install NotepadP2 later. Delete that folder to remove them for good.

## Good to know

- **Unsaved notes are only on your PC.** NotepadP2 protects them against a crash, not against a broken or lost PC. Save what matters to a file in a folder that is backed up.
- **Pictures in Markdown** show their description, not the picture.
- **Hebrew and Arabic** words overlap in print.
- There are no macros, no plugins and no search in folders. That is on purpose, to keep the app small.

Found a problem, or missing something? [Open an issue](https://github.com/zgriffiin/NotepadP2/issues). Please leave out customer data and other confidential text, because issues are public.

## Build from source

You need Windows 10 or 11 and Rust 1.95 or later (MSVC toolchain).

```powershell
cargo build --release
```

This writes `target\release\notepadp2.exe`. `powershell -NoProfile -File scripts/check.ps1` runs the checks that every change must pass.

To build the setup wizard, install Inno Setup 6.7 or later and run `powershell -NoProfile -File scripts/build-installer.ps1`. It writes to `target\installer` and takes the version from `Cargo.toml`. The workflow "Installer" does the same on a GitHub machine, where it also installs, updates and uninstalls the app. Do not test the setup on a PC where NotepadP2 is in use.

[docs/product.md](docs/product.md) describes what the app does and why, and [AGENTS.md](AGENTS.md) how the code is organized.

## License

NotepadP2 is released under the [MIT license](LICENSE). It is an independent project and is not connected with Notepad++.
