//! Where the window was: kept in the settings, and put back at the next start, on a screen
//! that exists.

use crate::app::App;
use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde::{Deserialize, Serialize};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromPoint, MonitorFromRect,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};

/// How long the window must stay in place before that is kept, in seconds.
const PAUSE: f64 = 0.5;
/// How far the invisible border of a window can be outside the screen, in pixels.
const BORDER: i32 = 16;

/// The window with its border, in pixels of the desktop. While it is maximized, this is where
/// it goes back to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
}

/// Where the window was last seen, and since when.
#[derive(Default)]
pub struct WindowPlace {
    seen: Option<Place>,
    since: f64,
}

/// Puts the window where it was. Call it before the window shows.
pub fn restore(cc: &eframe::CreationContext<'_>, place: Option<Place>) {
    let (Some(place), Ok(handle)) = (place, cc.window_handle()) else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let at = on_a_screen(place);
    // On its way to a screen with another display scale, the window changes its size to match
    // that scale. The second call gives it the size it had there.
    for _ in 0..2 {
        // SAFETY: the handle is NotepadP2's own live window, and this is its thread.
        unsafe {
            SetWindowPos(
                handle.hwnd.get() as HWND,
                std::ptr::null_mut(),
                at.x,
                at.y,
                at.width,
                at.height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
    }
    if place.maximized
        && let Some(window) = cc.winit_window()
    {
        egui_winit::set_maximized(window, true);
    }
}

/// The place itself when all corners of the window are on a screen, and otherwise the nearest
/// place on a screen, made smaller when it does not fit.
fn on_a_screen(place: Place) -> Place {
    let right = place.x.saturating_add(place.width);
    let bottom = place.y.saturating_add(place.height);
    let corners = [
        (place.x.saturating_add(BORDER), place.y.saturating_add(BORDER)),
        (right.saturating_sub(BORDER), place.y.saturating_add(BORDER)),
        (place.x.saturating_add(BORDER), bottom.saturating_sub(BORDER)),
        (right.saturating_sub(BORDER), bottom.saturating_sub(BORDER)),
    ];
    // SAFETY: these calls only read their arguments, and write to `info`, which outlives them.
    let screen = unsafe {
        let visible = |(x, y)| !MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL).is_null();
        if corners.into_iter().all(visible) {
            return place;
        }
        let rect = RECT {
            left: place.x,
            top: place.y,
            right,
            bottom,
        };
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST), &mut info) == 0 {
            return place;
        }
        info.rcWork
    };
    let width = place.width.clamp(0, screen.right - screen.left);
    let height = place.height.clamp(0, screen.bottom - screen.top);
    Place {
        x: place.x.clamp(screen.left, screen.right - width),
        y: place.y.clamp(screen.top, screen.bottom - height),
        width,
        height,
        ..place
    }
}

impl App {
    /// Keeps the place of the window once it stays there, or when the window closes.
    pub(crate) fn keep_window_place(&mut self, ctx: &egui::Context) {
        let (window, scale, now) = ctx.input(|i| (i.viewport().clone(), i.pixels_per_point(), i.time));
        if window.minimized == Some(true) || window.fullscreen == Some(true) {
            return;
        }
        let Some(rect) = window.outer_rect else { return };
        let rect = rect * scale;
        let mut place = Place {
            x: rect.left().round() as i32,
            y: rect.top().round() as i32,
            width: rect.width().round() as i32,
            height: rect.height().round() as i32,
            maximized: window.maximized == Some(true),
        };
        if place.maximized
            && let Some(before) = self.settings.window
        {
            // It can be maximized on another screen than before. It goes back to its place there.
            let within = |at: i32, size: i32, start: i32, all: i32| {
                let middle = at.saturating_add(size / 2);
                let is_there = (start..start.saturating_add(all)).contains(&middle);
                if is_there {
                    at
                } else {
                    start.saturating_add(all.saturating_sub(size).max(0) / 2)
                }
            };
            place = Place {
                x: within(before.x, before.width, place.x, place.width),
                y: within(before.y, before.height, place.y, place.height),
                maximized: true,
                ..before
            };
        }
        if self.window.seen != Some(place) {
            self.window = WindowPlace {
                seen: Some(place),
                since: now,
            };
        }
        if self.settings.window == Some(place) {
            return;
        }
        let left = self.window.since + PAUSE - now;
        if left <= 0.0 || window.close_requested() {
            self.change_settings(|s| s.window = Some(place));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
    }
}
