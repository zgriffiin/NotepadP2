# NotepadP2: rules for agents

NotepadP2 is a Windows-only text editor in Rust with egui/eframe. What it must do, and the decisions behind it, are in [docs/product.md](docs/product.md). Read that first.

## Setup and running

- Toolchain: Rust 1.95 (MSVC). `cargo build`, then start it detached so it outlives your turn, with a data folder that is not the user's: `$env:APPDATA='C:\tmp\npp2'; Start-Process target\debug\notepadp2.exe -ArgumentList '"C:\path\to\file.txt"'`. It is a desktop app; it uses no port.
- A test or manual run never uses the user's own data folder (`%APPDATA%\NotepadP2`), and never writes to `%APPDATA%\Notepad++`.
- A running exe from this worktree locks `target\debug\notepadp2.exe`: stop the one you started by its process ID. Never end `notepadp2.exe` by name.

## Gate and tests

- Gate (CI runs the same): `powershell -NoProfile -File scripts/check.ps1`. It runs cargo-deny, `cargo fmt --check`, `cargo clippy --all-targets -D warnings`, a 500-line file limit and `cargo test`. Limits: 100 lines per function, cognitive complexity 10.
- **Write end-to-end tests only** (the owner's decision). They are in `tests/`, drive the whole app through `common::TestApp` (keys, clicks, commands), and check what is on screen (`shown`, `sees`), the text, and the files on disk. No unit tests inside `src/`. When there are many cases of one kind, loop over a table in one test.
- Find widgets by their accessible label, so every widget needs one (`widget_info`).
- See the UI: `cargo test --test pictures -- --ignored` writes PNG files to `target/pictures`. Add your screen there, look at it in light and dark, and use the pictures for reviews.
- See the print: `cargo test --test print -- --ignored` writes PDF files to `target/pictures` with "Microsoft Print to PDF", without a dialog. All other print tests use a dialog and a printer of their own (`App::set_print_dialog`): a test never opens the real dialog or reaches a real printer.
- Installer: `installer/notepadp2.iss` (Inno Setup), built by `scripts/build-installer.ps1` and tested on a GitHub machine by the workflow "Installer", which is started by hand (`gh workflow run installer.yml --ref <branch>`). Never run the setup on the owner's PC.
- Speed: `tests/speed.rs` counts how many pieces of text a frame lays out, and how many lines of Markdown a key reads. `measure` in it and `scripts/measure-start.ps1` time the release build. Run `cargo build --release` before `measure-start.ps1`: `cargo test --release` leaves a `notepadp2.exe` with the graphics layer of the tests, which takes five times the memory.

## Design

- **Speed comes first.** A frame may only do work for the text in view. Never walk the whole text in a frame, and never do disk work on the UI thread: use a thread and take the result in at the start of a later frame, as `src/app/files.rs` does. Work on the whole text (searching, checking, formatting) runs on a thread with a cheap copy of the rope (`doc.text().clone()`), and its result is dropped when `doc.version()` has moved on.
- **Every feature is a command** (`src/commands.rs`): a name, its shortcuts, when it can be used, and what it runs. A feature module in `src/app/` has its own `COMMANDS` list, which `commands::groups` joins. A command ends with `..BASE`, and can add search words (`words`), a check mark (`on`) and a place in a right-click menu (`menu: Menu::Text` or `Menu::Tab`, at most about eight entries). Do not add buttons to the bar.
- **Every change of text goes through `Document::apply`** (`src/doc.rs`), so undo, the view and "unsaved changes" agree. Positions are characters, not bytes. Lines end with "\n".
- **How text looks is a `Presenter`** (`src/present/`): it turns one piece of text (a line, or a part of a very long line) into styled text, and may leave characters out through a `SourceMap`. `Kind::presenter` chooses it. The view (`src/view/`) does scrolling, the caret, selection and marks for all of them.
- **Markdown** (`src/present/markdown/`) is a presenter that hides signs, and the document always holds the source. What is typed, pasted or deleted goes through `Presenter::replace`, which writes only the signs that the change needs: `lines.rs` knows the kind of each line, `para.rs` the text and spans of a block, `rich.rs` and `compose.rs` write a changed part again, `escape.rs` knows which backslashes show, and `settle.rs` puts right what an edit changed at the end of a heading or a cell. `lines.rs` reads a large text on a thread; until that is done, only its first lines are known. After a change there, run `tests/markdown_random.rs` with a few other seeds (`$env:SEED=8`).
- **A file is kept byte for byte.** `src/encoding.rs` turns bytes into text and back. In a file with several kinds of line ends the text keeps its "\r" characters, and the view leaves them out. What cannot be written back as it was opens with `doc.read_only`, and then `Document::apply` does nothing.
- **A save never replaces a version it has not seen.** `Tab::disk` and `Tab::outside.base` are what the file held last (`src/app/outside.rs`); `files::save` compares them with the disk first. Send every save through `App::save_tab`.
- There is one window for each data folder (`src/instance`), held by a named mutex, so a run with its own `APPDATA` is separate from the user's window.
- Something to do whose name is only known at run time, such as a recent file, is an `Extra` (`commands::extras`).
- **The update check** (`src/update/`, `src/app/updates.rs`) is the only code that uses the network, and only when `Settings::update_check` is on. What it reaches outside the app is in `update::Outside`, which tests replace. No setup starts without a valid signature of its checksum.
- **Colors** come from the small scanners in `src/syntax/`: one shape for all languages, with tables in `words.rs`. Pairs, sections, errors and Format are in `src/structure/`, which reads the whole text and so runs on a thread (`src/app/structure.rs`). Any kind of text can have sections that collapse: give them to `View::set_sections`.
- **Printing** (`src/print/`) shows the text with the same presenters, in an egui context without a window on a thread, one frame for each sheet of paper (`sheets.rs`, `src/view/on_paper.rs`). `page.rs` turns the shapes of that frame into text and simple forms, which `gdi.rs` draws on the printer. A presenter that draws a new kind of shape needs it in `page.rs`; `Look::fits` is true on paper, where nothing may be wider than the page.
- What opens in front of the text (the commands box, "Go to line", Settings) is a `Front` (`src/app.rs`), one at a time, drawn with `widgets::in_front`. Colors come from `theme::Palette`; text needs a contrast of 4.5 to 1.
- `App::tell` says something for a few seconds, or adds a problem that stays until it is dismissed. Messages and problems show at the same time.
- UI code asks for changes with `app.later(...)`, which runs after the frame is drawn.
- The app's own files go through `Store` (`src/store.rs`), which writes them in the background and safely. The user's files go through `files::save`, so a failed save never damages them. A file of the app that another program holds at the start is told apart from a damaged one, and `Store::save` does not write over it until the next start.
- **What a tab must remember after a restart is in `Record`** (`src/app/saved.rs`, which also says which files are written and in what order), and its change is in `App::fingerprint` (`src/app/session.rs`). A text leaves the disk when its tab is in neither `app.tabs` nor `app.closed`, so close tabs with `App::close_tab` only. A tab with `loading` set has no text yet.
- Text on screen follows the `ui-ux` skill. Icons come from the Windows icon font.
- Pin new crates to versions at least 48 hours old, and prefer a small amount of code to a new crate.

## Releases

Each release needs the owner's approval. The version is in `Cargo.toml`, `Cargo.lock` and `README.md` (the badge and the name of the setup).

1. Merge the version, run the workflow "Installer" on `main`, and download its artifact. Check that the run is of the reviewed commit. Never publish a setup built on the owner's PC, because it contains his Windows account name.
2. `scripts/sign-release.ps1 -Setup <the setup>`. The owner types the password of the key: ask with `request_secret` (`delivery: "file"`), give it to the script on stdin, and delete the file.
3. Publish `v<version>` with the setup, `SHA256SUMS.txt` and `SHA256SUMS.txt.minisig`, and put the checksum in the notes too. Without the signature, "Update now" does not work.
4. `gh workflow run installer.yml -f update=true` updates an old version to the published one.

## Commits

Run the gate before each commit. Work on a branch; `main` changes only through a pull request with a green `check`. Other threads work on other features at the same time: keep to your feature's files where you can, and merge `origin/main` into your branch before you mark a pull request ready.
