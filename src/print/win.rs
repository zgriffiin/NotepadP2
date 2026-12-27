//! The Windows print dialog. Its `unsafe` code, and that of the print job (`gdi.rs`) and the
//! printer settings (`devmode.rs`), is all of the `unsafe` code for printing.

use super::devmode::Owned;
use super::gdi::GdiPrinter;
use super::{Choice, Request, Which};
use windows_sys::Win32::Foundation::{HWND, LPARAM, S_OK, WPARAM};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows_sys::Win32::UI::Controls::Dialogs::{
    COMMON_DLG_ERRORS, PD_ALLPAGES, PD_COLLATE, PD_ENABLEPRINTHOOK, PD_NOCURRENTPAGE, PD_NOSELECTION, PD_PAGENUMS,
    PD_PRINTTOFILE, PD_RESULT_PRINT, PD_RETURNDC, PD_SELECTION, PRINTDLGEXW, PRINTDLGW, PRINTPAGERANGE,
    START_PAGE_GENERAL,
};
use windows_sys::core::{BOOL, HRESULT};

/// The most page ranges the dialog accepts, such as `1-3, 7`.
const MAX_RANGES: usize = 64;

/// The last page that can be asked for. The dialog wants to know how many there are, but the
/// pages are only laid out after it.
const LAST_PAGE: u16 = 9999;

const NO_DIALOG: &str =
    "Windows couldn't open the print dialog. Check in Windows Settings that a printer is installed, then try again.";

/// Shows the Windows print dialog in front of the window. The one of Windows 11 cannot print a
/// selection, so with a selection it is the classic one, which can.
pub fn ask(request: &Request) -> Result<Option<Choice>, String> {
    // An HWND is a pointer-sized handle; 0 gives null.
    let owner = std::ptr::with_exposed_provenance_mut(request.owner as usize);
    if request.has_selection {
        ask_classic(owner)
    } else {
        ask_usual(owner)
    }
}

/// The dialog that Windows shows for `PrintDlgExW`.
fn ask_usual(owner: HWND) -> Result<Option<Choice>, String> {
    let mut ranges = [PRINTPAGERANGE::default(); MAX_RANGES];
    // No PD_USEDEVMODECOPIESANDCOLLATE: with it, the Copies box is off for a driver that
    // cannot make copies, and `nCopies` is always 1. Without it, the dialog returns the
    // copies and the collate choice in `nCopies` and `PD_COLLATE`.
    let mut dialog = PRINTDLGEXW {
        lStructSize: size_of::<PRINTDLGEXW>() as u32,
        hwndOwner: owner,
        Flags: PD_ALLPAGES | PD_RETURNDC | PD_NOCURRENTPAGE | PD_NOSELECTION,
        nMaxPageRanges: MAX_RANGES as u32,
        lpPageRanges: ranges.as_mut_ptr(),
        nMinPage: 1,
        nMaxPage: u32::from(LAST_PAGE),
        nCopies: 1,
        nStartPage: START_PAGE_GENERAL,
        ..Default::default()
    };
    // SAFETY: comdlg32's PrintDlgExW has exactly this signature (commdlg.h).
    let print_dlg_ex = unsafe { std::mem::transmute::<Loaded, PrintDlgEx>(load(c"PrintDlgExW")?) };
    // SAFETY: `dialog` is fully set up with its true size, and `lpPageRanges` points to
    // `nMaxPageRanges` ranges that outlive the call. The dialog is modal and runs its own
    // message loop on this (the window's) thread, like the open and save dialogs.
    let result = unsafe { print_dlg_ex(&raw mut dialog) };
    // Owns what the dialog allocated from here on, so it is freed on every path.
    let owned = Owned {
        dc: dialog.hDC,
        devmode: dialog.hDevMode,
        devnames: dialog.hDevNames,
    };
    if result != S_OK {
        return Err(NO_DIALOG.into());
    }
    if dialog.dwResultAction != PD_RESULT_PRINT {
        return Ok(None);
    }
    let count = (dialog.nPageRanges as usize).min(ranges.len());
    choice(dialog.Flags, dialog.nCopies, &ranges[..count], owned).map(Some)
}

/// The classic dialog (`PrintDlgW`), which offers the selection. Windows 11 puts its own dialog,
/// without that choice, in the place of this one too, except when the caller has a hook.
fn ask_classic(owner: HWND) -> Result<Option<Choice>, String> {
    let mut dialog = PRINTDLGW {
        lStructSize: size_of::<PRINTDLGW>() as u32,
        hwndOwner: owner,
        Flags: PD_ALLPAGES | PD_RETURNDC | PD_ENABLEPRINTHOOK,
        nFromPage: 1,
        nToPage: 1,
        nMinPage: 1,
        nMaxPage: LAST_PAGE,
        nCopies: 1,
        lpfnPrintHook: Some(no_hook),
        ..Default::default()
    };
    let print_dlg = load(c"PrintDlgW")?;
    let last_error = load(c"CommDlgExtendedError")?;
    // SAFETY: comdlg32's PrintDlgW has exactly this signature (commdlg.h).
    let print_dlg = unsafe { std::mem::transmute::<Loaded, PrintDlg>(print_dlg) };
    // SAFETY: as above, for CommDlgExtendedError.
    let last_error = unsafe { std::mem::transmute::<Loaded, LastError>(last_error) };
    // SAFETY: `dialog` is fully set up with its true size, and the hook is a function that lives
    // as long as the program. The dialog is modal, as in `ask_usual`.
    let printed = unsafe { print_dlg(&raw mut dialog) } != 0;
    // Owns what the dialog allocated from here on, so it is freed on every path.
    let owned = Owned {
        dc: dialog.hDC,
        devmode: dialog.hDevMode,
        devnames: dialog.hDevNames,
    };
    if !printed {
        // SAFETY: the function takes nothing. It returns 0 when the user cancelled.
        return match unsafe { last_error() } {
            0 => Ok(None),
            _ => Err(NO_DIALOG.into()),
        };
    }
    let pages = PRINTPAGERANGE {
        nFromPage: u32::from(dialog.nFromPage),
        nToPage: u32::from(dialog.nToPage),
    };
    choice(dialog.Flags, u32::from(dialog.nCopies), &[pages], owned).map(Some)
}

/// Leaves every message of the classic dialog to Windows.
unsafe extern "system" fn no_hook(_: HWND, _: u32, _: WPARAM, _: LPARAM) -> usize {
    0
}

/// What the user chose in a confirmed dialog, and the printer for the job.
fn choice(flags: u32, copies: u32, ranges: &[PRINTPAGERANGE], mut owned: Owned) -> Result<Choice, String> {
    let mut devmode = owned.devmode()?;
    let copies = split_copies(devmode.copies(), copies, flags & PD_COLLATE != 0);
    if !copies.by_driver {
        devmode.one_copy();
    }
    let two_sided = devmode.two_sided();
    let printer = GdiPrinter::new(owned.take_dc()?, Some(devmode), output(flags));
    Ok(Choice {
        which: chosen(flags, ranges),
        copies: copies.count,
        collate: copies.collate,
        two_sided,
        printer: Box::new(printer),
    })
}

/// Where the job goes, as `DOCINFOW.lpszOutput` takes it: with "Print to file" chosen, the
/// `FILE:` port, which asks for the file name; otherwise `None`, the printer itself.
fn output(flags: u32) -> Option<Vec<u16>> {
    (flags & PD_PRINTTOFILE != 0).then(|| "FILE:".encode_utf16().chain([0]).collect())
}

/// Who makes the copies, and how NotepadP2 makes them when it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Copies {
    by_driver: bool,
    /// The copies NotepadP2 prints itself, at least 1.
    count: usize,
    collate: bool,
}

/// A driver that makes copies has them in its settings (`devmode_copies`), and then NotepadP2
/// prints once. Otherwise the settings ask for one copy, and NotepadP2 repeats the pages, as many
/// times as the dialog's Copies box (`dialog_copies`) says. The copies are never made twice.
/// When the dialog returns `collate`, the driver does not do that, so the copies are NotepadP2's.
fn split_copies(devmode_copies: i16, dialog_copies: u32, collate: bool) -> Copies {
    let by_driver = devmode_copies > 1 && !collate;
    let asked = dialog_copies.max(u32::try_from(devmode_copies).unwrap_or(1)).max(1);
    Copies {
        by_driver,
        count: if by_driver { 1 } else { asked as usize },
        collate,
    }
}

type PrintDlgEx = unsafe extern "system" fn(*mut PRINTDLGEXW) -> HRESULT;
type PrintDlg = unsafe extern "system" fn(*mut PRINTDLGW) -> BOOL;
type LastError = unsafe extern "system" fn() -> COMMON_DLG_ERRORS;
type Loaded = unsafe extern "system" fn() -> isize;

/// A function of comdlg32.dll, loaded when a dialog first opens, so NotepadP2 does not load that
/// library at start-up. It stays loaded afterwards.
fn load(function: &std::ffi::CStr) -> Result<Loaded, String> {
    let failed = || NO_DIALOG.to_string();
    let name: Vec<u16> = "comdlg32.dll".encode_utf16().chain([0]).collect();
    // SAFETY: `name` is a null-terminated wide string; the library is looked up in System32 only.
    let module = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if module.is_null() {
        return Err(failed());
    }
    // SAFETY: `module` is loaded and the name is a null-terminated ANSI string.
    unsafe { GetProcAddress(module, function.as_ptr().cast()) }.ok_or_else(failed)
}

/// The pages the user chose in a confirmed dialog. A range may run backwards.
fn chosen(flags: u32, ranges: &[PRINTPAGERANGE]) -> Which {
    if flags & PD_SELECTION != 0 {
        Which::Selection
    } else if flags & PD_PAGENUMS != 0 {
        let pages = |r: &PRINTPAGERANGE| {
            let (from, to) = (r.nFromPage as usize, r.nToPage as usize);
            from.min(to)..=from.max(to)
        };
        Which::Pages(ranges.iter().map(pages).collect())
    } else {
        Which::All
    }
}
