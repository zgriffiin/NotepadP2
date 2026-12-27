//! A print job on a Windows printer. Text goes to the printer as text, in the Windows fonts that
//! it was laid out with, and each letter at its place.

use super::devmode::{DevMode, NO_SETTINGS};
use super::{Ink, NotStarted, Page, Paper, Printer, Text};
use crate::theme;
use eframe::egui::{Color32, FontFamily, Pos2, Rect, Stroke, pos2, vec2};
use std::collections::HashMap;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows_sys::Win32::Foundation::{ERROR_CANCELLED, GetLastError, POINT};
use windows_sys::Win32::Graphics::Gdi::{
    BS_SOLID, CreateDCW, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DeleteDC, DeleteObject, Ellipse, ExtCreatePen,
    ExtTextOutW, GGI_MARK_NONEXISTING_GLYPHS, GetDeviceCaps, GetGlyphIndicesW, GetStockObject, HDC, HGDIOBJ, HORZRES,
    LOGBRUSH, LOGPIXELSX, LOGPIXELSY, NULL_BRUSH, NULL_PEN, PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY,
    PHYSICALWIDTH, PS_ENDCAP_FLAT, PS_GEOMETRIC, PS_JOIN_MITER, PS_SOLID, Polyline, ResetDCW, RoundRect, SP_USERABORT,
    SelectObject, SetBkMode, SetTextAlign, SetTextColor, TA_BASELINE, TA_LEFT, TRANSPARENT, VERTRES,
};
use windows_sys::Win32::Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
use windows_sys::core::BOOL;

/// The points in an inch.
const POINTS: f32 = 72.0;

const NOT_ACCEPTED: &str = "The printer didn't accept the job. Check that it's on and connected. If you print to a PDF that is open in another program, close it there first.";
const STOPPED: &str =
    "The printer stopped before the end, so some pages may be missing. Check the printer, then print again.";

/// A font of Windows: its name, its weight, and whether it is italic.
type Face = (&'static str, i32, bool);

/// Fonts for characters that the font of the text does not have, the first that has it.
const OTHERS: [&str; 9] = [
    "Segoe UI",
    "Segoe UI Symbol",
    "Segoe UI Emoji",
    "Segoe MDL2 Assets",
    "Microsoft YaHei UI",
    "Yu Gothic UI",
    "Malgun Gothic",
    "Nirmala UI",
    "Leelawadee UI",
];

/// A print job on a Windows printer through GDI. The device context, and the job when it is not
/// finished, end when it is dropped.
pub struct GdiPrinter {
    dc: HDC,
    /// The settings from the dialog; `None` leaves those of the printer.
    devmode: Option<DevMode>,
    /// A file to print into instead of the printer, as `DOCINFOW.lpszOutput` takes it.
    output: Option<Vec<u16>>,
    started: bool,
    /// Windows did not draw something, so a page is not whole.
    failed: bool,
    /// The fonts that were made, by face and height.
    fonts: HashMap<(Face, i32), HGDIOBJ>,
    /// The face that has a character of a font.
    faces: HashMap<(Face, char), Face>,
}

// SAFETY: the device context and the fonts are owned by this value alone and used by one thread
// at a time: the job starts on the UI thread, and then its own thread takes them over. GDI
// objects may be used from any thread.
unsafe impl Send for GdiPrinter {}

impl GdiPrinter {
    /// A job on the printer that `dc` is a device context of. `devmode` holds its settings for a
    /// single copy, or for all of them when the printer makes them.
    pub(super) fn new(dc: HDC, devmode: Option<DevMode>, output: Option<Vec<u16>>) -> Self {
        Self {
            dc,
            devmode,
            output,
            started: false,
            failed: false,
            fonts: HashMap::new(),
            faces: HashMap::new(),
        }
    }

    /// Opens a printer by its name, to print into the file `output` without a dialog. For looking
    /// at pages while working on them; the app asks with `print::ask`.
    pub fn named(name: &str, output: &Path) -> Result<Self, String> {
        let wide = |text: &std::ffi::OsStr| text.encode_wide().chain([0]).collect::<Vec<u16>>();
        let device = wide(name.as_ref());
        // SAFETY: `device` is a null-terminated wide string that lives through the call; no
        // settings are passed, so the driver uses its defaults.
        let dc = unsafe { CreateDCW(std::ptr::null(), device.as_ptr(), std::ptr::null(), std::ptr::null()) };
        if dc.is_null() {
            return Err(format!("The printer \"{name}\" was not found."));
        }
        Ok(Self::new(dc, None, Some(wide(output.as_os_str()))))
    }

    fn cap(&self, index: u32) -> f32 {
        // SAFETY: `dc` is a live device context owned by this value.
        unsafe { GetDeviceCaps(self.dc, index as i32) as f32 }
    }

    /// Draws a page. The job has started, and `StartPage` was called.
    fn draw(&mut self, page: &Page) {
        let scale = vec2(self.cap(LOGPIXELSX), self.cap(LOGPIXELSY)) / POINTS;
        // The printer counts from the corner of the part it can print on.
        let corner = pos2(self.cap(PHYSICALOFFSETX), self.cap(PHYSICALOFFSETY));
        let place = |at: Pos2| pos2(at.x * scale.x - corner.x, at.y * scale.y - corner.y);
        for ink in &page.inks {
            match ink {
                Ink::Text(text) => self.text(text, place(text.at), scale.x, scale.y),
                Ink::Rect {
                    rect,
                    corner,
                    fill,
                    line,
                } => {
                    let rect = Rect::from_min_max(place(rect.min), place(rect.max));
                    let round = (corner * 2.0 * scale.y) as i32;
                    self.with_tools(*fill, *line, scale.y, |dc| {
                        // Without a pen, Windows leaves out the right and the bottom edge.
                        let edge = i32::from(line.is_empty());
                        let (left, top) = (rect.left().round() as i32, rect.top().round() as i32);
                        let (right, bottom) = (rect.right().round() as i32, rect.bottom().round() as i32);
                        let (right, bottom) = (right.max(left + 1) + edge, bottom.max(top + 1) + edge);
                        // SAFETY: `dc` is live and inside a started page.
                        unsafe { RoundRect(dc, left, top, right, bottom, round, round) }
                    });
                }
                Ink::Circle {
                    center,
                    radius,
                    fill,
                    line,
                } => {
                    let (middle, radius) = (place(*center), *radius * scale);
                    let (min, max) = (middle - radius, middle + radius);
                    self.with_tools(*fill, *line, scale.y, |dc| {
                        // SAFETY: as for `RoundRect`.
                        unsafe {
                            Ellipse(
                                dc,
                                min.x.round() as i32,
                                min.y.round() as i32,
                                max.x.round() as i32 + 1,
                                max.y.round() as i32 + 1,
                            )
                        }
                    });
                }
                Ink::Line { points, line } => {
                    let points = points.iter().map(|at| place(*at));
                    let points: Vec<POINT> = points
                        .map(|at| POINT {
                            x: at.x.round() as i32,
                            y: at.y.round() as i32,
                        })
                        .collect();
                    self.with_tools(Color32::TRANSPARENT, *line, scale.y, |dc| {
                        // SAFETY: as for `RoundRect`; the points live through the call.
                        unsafe { Polyline(dc, points.as_ptr(), points.len() as i32) }
                    });
                }
            }
        }
    }

    /// Draws with a brush of the color `fill` and a pen for `line`.
    fn with_tools(&mut self, fill: Color32, line: Stroke, scale: f32, draw: impl FnOnce(HDC) -> BOOL) {
        // SAFETY: `dc` is live. The two objects are made here, and are deleted after the ones
        // that were there before are back in place. Objects of the system are not deleted by it.
        unsafe {
            let brush = if fill == Color32::TRANSPARENT {
                GetStockObject(NULL_BRUSH)
            } else {
                CreateSolidBrush(color(fill))
            };
            let pen = if line.is_empty() {
                GetStockObject(NULL_PEN)
            } else {
                let style = LOGBRUSH {
                    lbStyle: BS_SOLID,
                    lbColor: color(line.color),
                    lbHatch: 0,
                };
                let width = (line.width * scale).round().max(1.0) as u32;
                let kind = PS_GEOMETRIC | PS_SOLID | PS_ENDCAP_FLAT | PS_JOIN_MITER;
                ExtCreatePen(kind as u32, width, &raw const style, 0, std::ptr::null())
            };
            let before = [SelectObject(self.dc, brush), SelectObject(self.dc, pen)];
            self.failed |= draw(self.dc) == 0;
            for object in before {
                SelectObject(self.dc, object);
            }
            DeleteObject(brush);
            DeleteObject(pen);
        }
    }

    /// Draws text from `at` on, each character as wide as it was laid out. What another font has
    /// to draw is a piece of its own.
    fn text(&mut self, text: &Text, at: Pos2, scale_x: f32, scale_y: f32) {
        let height = (text.font.size * scale_y).round() as i32;
        let wanted = face(&text.font.family);
        let start = |index: usize| match index.checked_sub(1) {
            Some(before) => (at.x + text.ends[before] * scale_x).round() as i32,
            None => at.x.round() as i32,
        };
        let mut piece: Vec<u16> = Vec::new();
        let mut widths: Vec<i32> = Vec::new();
        let mut from = (start(0), wanted);
        for (index, c) in text.text.chars().enumerate().take(text.ends.len()) {
            if is_unseen(c) {
                continue;
            }
            let has = self.face_with(wanted, c, height);
            if has != from.1 {
                self.write(&piece, &widths, from, at.y, height, text.color);
                (piece, widths, from) = (Vec::new(), Vec::new(), (start(index), has));
            }
            let mut units = [0; 2];
            let units = c.encode_utf16(&mut units);
            piece.extend_from_slice(units);
            widths.push(start(index + 1) - start(index));
            widths.extend(units[1..].iter().map(|_| 0));
        }
        self.write(&piece, &widths, from, at.y, height, text.color);
    }

    fn write(&mut self, units: &[u16], widths: &[i32], from: (i32, Face), y: f32, height: i32, ink: Color32) {
        if units.is_empty() {
            return;
        }
        let font = self.font(from.1, height);
        // SAFETY: `dc` is live and inside a started page. The text and its widths have the same
        // length and live through the call. The font stays until this value is dropped.
        let drawn = unsafe {
            let before = SelectObject(self.dc, font);
            SetBkMode(self.dc, TRANSPARENT as i32);
            SetTextAlign(self.dc, TA_LEFT | TA_BASELINE);
            SetTextColor(self.dc, color(ink));
            let drawn = ExtTextOutW(
                self.dc,
                from.0,
                y.round() as i32,
                0,
                std::ptr::null(),
                units.as_ptr(),
                units.len() as u32,
                widths.as_ptr(),
            );
            SelectObject(self.dc, before);
            drawn != 0
        };
        self.failed |= !drawn;
    }

    fn font(&mut self, face: Face, height: i32) -> HGDIOBJ {
        *self.fonts.entry((face, height)).or_insert_with(|| {
            let (name, weight, italic) = face;
            let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
            // SAFETY: the name is a null-terminated wide string that lives through the call. A
            // negative height is that of the letters, without the space between rows.
            unsafe {
                CreateFontW(
                    -height,
                    0,
                    0,
                    0,
                    weight,
                    u32::from(italic),
                    0,
                    0,
                    DEFAULT_CHARSET.into(),
                    0,
                    0,
                    0,
                    0,
                    name.as_ptr(),
                )
            }
        })
    }

    /// `wanted` when it has the character, and otherwise the first of the other fonts that does.
    fn face_with(&mut self, wanted: Face, c: char, height: i32) -> Face {
        if c.is_ascii() {
            return wanted;
        }
        if let Some(face) = self.faces.get(&(wanted, c)) {
            return *face;
        }
        let others = OTHERS.map(|name| (name, wanted.1, wanted.2));
        let mut all = std::iter::once(wanted).chain(others);
        let found = match u16::try_from(u32::from(c)) {
            Ok(unit) => all.find(|face| self.has(*face, unit, height)).unwrap_or(wanted),
            // Windows does not say which font has these.
            Err(_) if u32::from(c) >= 0x20000 => ("SimSun-ExtB", wanted.1, wanted.2),
            Err(_) => ("Segoe UI Emoji", 400, false),
        };
        self.faces.insert((wanted, c), found);
        found
    }

    fn has(&mut self, face: Face, unit: u16, height: i32) -> bool {
        let font = self.font(face, height);
        let mut glyph = 0;
        // SAFETY: `dc` and the font are live, and one character in gives one index out.
        unsafe {
            let before = SelectObject(self.dc, font);
            GetGlyphIndicesW(self.dc, &raw const unit, 1, &raw mut glyph, GGI_MARK_NONEXISTING_GLYPHS);
            SelectObject(self.dc, before);
        }
        glyph != 0xFFFF
    }
}

/// The font of Windows that `theme::setup` uses for this family.
fn face(family: &FontFamily) -> Face {
    match family {
        FontFamily::Proportional => ("Segoe UI", 400, false),
        FontFamily::Monospace => ("Consolas", 400, false),
        FontFamily::Name(name) => match &**name {
            theme::BOLD => ("Segoe UI Semibold", 600, false),
            theme::ITALIC => ("Segoe UI", 400, true),
            theme::BOLD_ITALIC => ("Segoe UI Semibold", 600, true),
            theme::CODE_BOLD | theme::TEXT_CODE_BOLD => ("Consolas", 700, false),
            theme::ICONS => ("Segoe Fluent Icons", 400, false),
            _ => ("Consolas", 400, false),
        },
    }
}

/// True for characters that only change the one before them, or join two. Windows would draw
/// some of them as a box.
fn is_unseen(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{2060}'..='\u{2064}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}')
}

/// A color as Windows writes it.
fn color(color: Color32) -> u32 {
    u32::from_le_bytes([color.r(), color.g(), color.b(), 0])
}

impl Printer for GdiPrinter {
    fn begin(&mut self, name: &str) -> Result<(), NotStarted> {
        if let Some(devmode) = &self.devmode {
            // The device context of the dialog may still ask for the copies that NotepadP2 makes.
            // SAFETY: `dc` is a live printer device context, and the pointer is to a DEVMODEW
            // with its driver data, which this value owns alone.
            if unsafe { ResetDCW(self.dc, devmode.as_ptr()) }.is_null() {
                return Err(NotStarted::Failed(NO_SETTINGS.into()));
            }
        }
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let info = DOCINFOW {
            cbSize: size_of::<DOCINFOW>() as i32,
            lpszDocName: name.as_ptr(),
            lpszOutput: self.output.as_ref().map_or(std::ptr::null(), |o| o.as_ptr()),
            ..Default::default()
        };
        // SAFETY: `info` and the strings it points to live through the call.
        let job = unsafe { StartDocW(self.dc, &raw const info) };
        if job <= 0 {
            // SAFETY: takes no arguments; read at once, before another call changes it.
            let error = unsafe { GetLastError() };
            return Err(if job == SP_USERABORT || error == ERROR_CANCELLED {
                NotStarted::Cancelled
            } else {
                NotStarted::Failed(NOT_ACCEPTED.into())
            });
        }
        self.started = true;
        Ok(())
    }

    fn paper(&self) -> Paper {
        let scale = vec2(self.cap(LOGPIXELSX), self.cap(LOGPIXELSY)) / POINTS;
        let corner = pos2(self.cap(PHYSICALOFFSETX), self.cap(PHYSICALOFFSETY));
        let printable = Rect::from_min_size(corner, vec2(self.cap(HORZRES), self.cap(VERTRES)));
        let sheet = vec2(self.cap(PHYSICALWIDTH), self.cap(PHYSICALHEIGHT));
        Paper {
            sheet: Rect::from_min_size(Pos2::ZERO, sheet / scale),
            printable: Rect::from_min_max(
                (printable.min.to_vec2() / scale).to_pos2(),
                (printable.max.to_vec2() / scale).to_pos2(),
            ),
        }
    }

    fn page(&mut self, page: &Page) -> Result<(), String> {
        // SAFETY: `dc` is a live printer device context with a started job.
        if unsafe { StartPage(self.dc) } <= 0 {
            return Err(STOPPED.into());
        }
        self.draw(page);
        // SAFETY: as for StartPage.
        if unsafe { EndPage(self.dc) } <= 0 || self.failed {
            return Err(STOPPED.into());
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<(), String> {
        // SAFETY: `dc` is a live printer device context with a started job.
        if unsafe { EndDoc(self.dc) } <= 0 {
            return Err(STOPPED.into());
        }
        self.started = false;
        Ok(())
    }
}

impl Drop for GdiPrinter {
    fn drop(&mut self) {
        // SAFETY: this value owns the device context and the fonts, and deletes each once, here.
        // No font is selected in the device context any more.
        unsafe {
            if self.started {
                AbortDoc(self.dc);
            }
            DeleteDC(self.dc);
            for font in self.fonts.values() {
                DeleteObject(*font);
            }
        }
    }
}
