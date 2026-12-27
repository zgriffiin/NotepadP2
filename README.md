# NotepadP2

A fast, simple text editor for Windows that never loses a note. It opens notes, Markdown, XML, JSON, SQL and logs in tabs, keeps everything you type, and hides its commands until you ask for them (Ctrl+Shift+P).

It is in development. [docs/product.md](docs/product.md) describes what it does and will do, and [AGENTS.md](AGENTS.md) how to build and test it.

## Installing

The setup wizard, `NotepadP2-setup-<version>.exe`, installs NotepadP2 for you only, without admin rights, or for all users of the PC. It adds NotepadP2 to the Start menu and to "Open with" for text, Markdown, XML, JSON, SQL, log and settings files. It does not change which app opens them by default: the last page offers to open Windows Settings, where you choose. Windows itself uses NotepadP2 for a file type that no other app opens. An install for all users replaces the "Open with" entries of NotepadP2 that belong to the person who runs it, because Windows would otherwise prefer those.

To update, run the newer setup. It closes NotepadP2 and opens it again with all tabs and text. To change between "for you only" and "for all users", uninstall first.

Uninstalling keeps your settings, and the notes and changes that you have not saved to a file, in `%APPDATA%\NotepadP2`. They are restored when you install NotepadP2 again.

## Building the setup wizard

`powershell -NoProfile -File scripts/build-installer.ps1` writes it to `target\installer`. It needs Inno Setup 6.7 or later, and takes the version from `Cargo.toml`.

The workflow "Installer" builds it on a GitHub machine, and installs, updates and uninstalls it there (`scripts/test-installer.ps1`). Start it by hand after a change to the installer: `gh workflow run installer.yml --ref <branch>`. Do not test the setup on a PC where NotepadP2 is in use.
