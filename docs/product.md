# NotepadP2: what it is

A fast text editor for Windows that replaces Notepad++ for daily work: notes that are never saved to a file, Markdown documents, XML exports, logs, SQL and settings files. It keeps the useful parts of Notepad++ and hides them, so the window shows the text, a list of tabs with a button for a new note at its end, and three more buttons.

## Principles

1. **Speed.** The window shows at once, and typing and scrolling never wait, also in an XML file that is one line of two million characters.
2. **Nothing is lost.** Closing the app or restarting the PC loses no text, saved or not. A crash or a power cut loses a few seconds at most.
3. **One bar.** The tabs, a New note button after the last tab, and three buttons (Open file, Save, All commands) are the only controls in the window. A new note opens at the end of the list, so its button is where the note appears; when the tabs do not fit, the button stays in view and the tabs scroll. Everything else is in the commands box (Ctrl+Shift+P), on a shortcut, or on right-click.

## How it is used

It is made for somebody who has dozens of tabs open, for months. Most tabs are notes that exist only there, and the others are files. Most files are Markdown, then text, XML, SQL, logs, settings, JSON and e-mail (.eml) files. Lines wrap. XML often arrives as one long line. Searches are nearly always one plain word.

## Decisions by the owner (December 26, 2026)

- Tabs are on the right, with an option to move them to the top.
- Markdown opens formatted and is edited there. The source is one command away. The next Markdown file opens formatted again.
- Search covers the open tab, and also all open tabs and notes, with replace in both. There is no search in folders.
- Tests are end-to-end only, through the UI where possible.
- Left out: macros, plugins, a Run menu, project panels, a document map, split view, auto-complete, custom languages.
- For later, only if missed: column editing, sorting lines and removing duplicates, comparing two files.

## Features

### Tabs and notes that stay

- All tabs come back when the app starts: order, pinned tabs, the tab in view, the caret and the scroll position, and all text that is not saved to a file, for notes and for files with unsaved changes. Undo history does not need to come back.
- Text is kept a moment after typing stops, and at least every few seconds while typing, in the background. A crash or power cut loses a few seconds at most. A damaged file of the app never stops it from starting and never loses the other notes.
- Closing the app never asks anything.
- Closing a note does not ask. It goes to the closed tabs, and "Reopen closed tab" brings it back, also after a restart. Closed notes are kept for 30 days. Closing a file with unsaved changes asks: Save, Don't save, Cancel.
- A note is named by its first line.
- "Import tabs from Notepad++" reads its session and unsaved notes and opens them here: names, order, pinned tabs and text. It only reads, so Notepad++ stays as it was. A file that is gone is skipped and reported. Importing twice does not make doubles.

### Files

- Files open from the command line, by drag and drop, and from Windows Explorer into the window that is open.
- Encoding and line ends are detected and kept: UTF-8 with or without a byte order mark, UTF-16, and Windows-1252. A save changes nothing but what the user changed. When a character does not fit the file's encoding, the app says so and offers to save as UTF-8.
- When another program changes an open file, the tab shows the new text if there are no unsaved changes, and otherwise asks which version to keep. A file that was deleted stays open and says so.
- "Save as" onto a file that another tab has leaves one tab. When the other tab has unsaved changes, both stay.
- Recent files are in the commands box.
- A file that is not text opens read-only or is refused with a clear message, and is never damaged.

### Find and replace

- Ctrl+F finds in the tab in view: all matches are marked, with a count ("3 of 41"). Enter and Shift+Enter, or F3 and Shift+F3, go to the next and the previous one. The selected word is filled in.
- Ctrl+H adds replace: one, or all as one undo step.
- Ctrl+Shift+F finds in all open tabs and notes, listed by tab with the line of each match; choosing one goes there. Ctrl+Shift+H replaces in all of them after showing how many there are, with undo in each tab.
- Match case, whole words and regular expressions are options in the same small panel, off at first.

### XML, JSON and other structured text

- Colors for XML and HTML, JSON, SQL, YAML, settings files, logs (levels and times) and program code, in both themes. Colors never delay typing or scrolling.
- "Format" lays out XML or JSON with indentation, as one undo step; "Make compact" does the reverse. Formatting never changes what the data means: text with spaces in it, CDATA, comments and declarations stay as they are. HTML is not laid out, because spaces between its tags show on the page.
- When XML or JSON has an error, the app marks the place and says in plain words what is wrong and on which line. A command goes there.
- Sections (XML elements, JSON objects and lists) collapse and expand, from the line numbers and with commands.
- The matching start or end tag, or bracket, is marked at the caret.

### Markdown

- A Markdown file opens formatted: headings, bold and italic, lists, check boxes, quotes, code, links, tables and rules look as in a finished document, in a comfortable reading column. The Markdown signs are hidden.
- It is edited in that view as in a word processor: typing, Enter in a list, Ctrl+B and Ctrl+I, headings and lists by command, a click on a check box. What the user did not touch stays in the file exactly as it was.
- "Show Markdown source" shows the text with its signs, for that tab, until it is closed, also after the app starts again.
- Enter starts a new paragraph and Shift+Enter a new line in it. Each line of the source stays a line, so a paragraph that was written over several lines is not joined.
- A link opens with Ctrl+click or a command, never with a plain click, and only web pages, e-mail addresses and files that exist open. Pictures show their description. HTML and other parts that the view does not format show as they are written, and so does a table row with more cells than the table has columns.
- Windows and network paths show as they are written. NotepadP2 hides a backslash only where it cancels formatting that the app itself applies, such as `\*`, so `\\server\share` shows both backslashes. Showing a file never changes it.
- Find and replace work on the text of the file, so they also reach what the formatted view hides. A match in the address of a link marks the link and shows the address.
- Notes are plain text. "Show as Markdown" formats a note, and that is remembered for the note.

### Look

- Light, dark, or as Windows is set. Tabs right or top. Text size. A small settings window holds these few choices.
- Right-click on the text offers the few commands that fit there; on a tab: pin, close, close others, copy the path, show in Explorer.
- Tabs can be pinned (they stay first and do not close by accident) and dragged to another place.
- "Go to line" (Ctrl+G).

### Printing

- "Print…" (Ctrl+P, and on right-click) opens the Windows print dialog: printer, pages, copies, and only the selected text when there is a selection. The print dialog of Windows 11 cannot offer a selection, so with selected text the classic Windows dialog opens.
- Markdown in the formatted view prints formatted, without its signs. A heading stays with the text below it, and a table that is too wide for the page prints in smaller type; when that is not enough, long words wrap in their column. With more than about 60 columns, its Markdown source prints instead. Everything else, Markdown source included, prints as plain text in a fixed-width font.
- Lines wrap at the page and nothing is cut off. Collapsed sections print in full.
- Not yet: Hebrew and Arabic words, and the letters beside them, overlap in print, and an emoji that is made of several prints as its first one.
- Print is always dark on white, in one text size, whatever the theme and the zoom are. At its foot, each page has the page number. In Settings, that line can also show the name of the file or note, or be left out, which gives its room to the text. On a printer that prints on both sides, each copy starts on a new sheet.
- The window stays usable while a long text prints. A job that was started also prints to its end when the window is closed meanwhile. When printing fails, the app says why.

### Installer

- A setup wizard installs NotepadP2 for one person, without admin rights, or for all users of the PC, and adds it to the Start menu and to "Open with" for the file types it is made for. It does not change which app opens them by default: its last page offers to open Windows Settings for that.
- A newer setup updates the app: it closes NotepadP2 and opens it again with all tabs and text.
- Uninstalling keeps the settings and all text that is not saved to a file. They are there again after the next install.

### Updates

- "Check for updates" in Settings is off until the user turns it on (decided by the owner on December 28, 2026: the same as in Folio). NotepadP2 connects to the internet for nothing else.
- When it is on, NotepadP2 asks GitHub for the latest release at each start, in the background, and offers a newer one over the foot of the window. A check that fails is not reported. The offer takes no keyboard focus, and waits while something else shows at the foot. The command "Update NotepadP2" does the same as its button.
- "Update now" downloads the setup and starts it only if the publisher signed it. The setup closes NotepadP2 and opens it again with all tabs and text, for the same users as before. "Not now" takes the offer away until the next start.
- A copy that no setup installed gets a link to the release page instead, and so does everybody when a release has no signature.
