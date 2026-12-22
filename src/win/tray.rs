//! The notification-area icon and its menu.

use super::settings::DELAYS;
use super::{autostart, wide};
use crate::render::icon_pixels;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const MESSAGE: u32 = WM_APP + 1;
const PAUSE: usize = 1;
const EXIT: usize = 2;
const AUTOSTART: usize = 3;
const DELAY: usize = 1_000;

pub enum Command {
    Pause,
    Delay(u64),
    /// Switch starting with Windows on or off.
    Autostart(bool),
    Exit,
}

/// The message Explorer sends to every window after it (re)starts.
pub fn taskbar_created() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) })
}

fn russian() -> bool {
    // The low ten bits are the primary language.
    unsafe { GetUserDefaultUILanguage() & 0x3FF == 0x19 }
}

fn text(russian_text: &'static str, english: &'static str) -> &'static str {
    if russian() { russian_text } else { english }
}

fn data(window: HWND, paused: bool) -> NOTIFYICONDATAW {
    let mut data: NOTIFYICONDATAW = unsafe { zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = window;
    data.uID = 1;
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = MESSAGE;
    data.hIcon = icon();
    let tip = if paused {
        text("Заросший курсор: пауза", "Overgrown Cursor: paused")
    } else {
        text("Заросший курсор", "Overgrown Cursor")
    };
    for (slot, unit) in data.szTip.iter_mut().zip(wide(tip)) {
        *slot = unit;
    }
    data
}

/// Put the icon in place; false if Explorer is not ready or too busy to take it. An icon
/// added late by a call that timed out makes a second add fail, so try to update it too.
pub fn add(window: HWND, paused: bool) -> bool {
    let data = data(window, paused);
    unsafe { Shell_NotifyIconW(NIM_ADD, &data) != 0 || Shell_NotifyIconW(NIM_MODIFY, &data) != 0 }
}

pub fn update(window: HWND, paused: bool) {
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &data(window, paused)) };
}

pub fn remove(window: HWND) {
    unsafe { Shell_NotifyIconW(NIM_DELETE, &data(window, false)) };
}

/// The icon is drawn once and lives as long as the process.
fn icon() -> HICON {
    static HANDLE: OnceLock<usize> = OnceLock::new();
    *HANDLE.get_or_init(|| draw_icon() as usize) as HICON
}

fn draw_icon() -> HICON {
    unsafe {
        let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()).max(16);
        let pixels = icon_pixels(size);
        let color = CreateBitmap(size, size, 1, 32, pixels.as_ptr().cast());
        // One bit per pixel in rows padded to 16 bits; ignored in favour of alpha.
        let zeros = vec![0u8; ((size + 15) / 16 * 2 * size) as usize];
        let mask = CreateBitmap(size, size, 1, 1, zeros.as_ptr().cast());
        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info);
        DeleteObject(color);
        DeleteObject(mask);
        icon
    }
}

/// Show the menu at the cursor and wait for a choice.
pub fn menu(window: HWND, paused: bool, delay: u64) -> Option<Command> {
    let autostart = autostart::is_on();
    let checked = |on: bool| if on { MF_CHECKED } else { MF_UNCHECKED };
    let chosen = unsafe {
        let menu = CreatePopupMenu();
        let delays = CreatePopupMenu();
        for seconds in DELAYS {
            let label = match seconds {
                15 => text("15 секунд", "15 seconds"),
                30 => text("30 секунд", "30 seconds"),
                60 => text("1 минуту", "1 minute"),
                120 => text("2 минуты", "2 minutes"),
                _ => text("5 минут", "5 minutes"),
            };
            let flags = MF_STRING | checked(seconds == delay);
            AppendMenuW(
                delays,
                flags,
                DELAY + seconds as usize,
                wide(label).as_ptr(),
            );
        }
        let label = wide(text("Пауза", "Pause"));
        AppendMenuW(menu, MF_STRING | checked(paused), PAUSE, label.as_ptr());
        let label = wide(text("Начинать расти через", "Start growing after"));
        AppendMenuW(menu, MF_POPUP, delays as usize, label.as_ptr());
        let label = wide(text("Запускать вместе с Windows", "Start with Windows"));
        let flags = MF_STRING | checked(autostart);
        AppendMenuW(menu, flags, AUTOSTART, label.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        let label = wide(text("Выход", "Exit"));
        AppendMenuW(menu, MF_STRING, EXIT, label.as_ptr());

        let mut point = POINT { x: 0, y: 0 };
        GetCursorPos(&mut point);
        // Without this the menu would stay open after a click elsewhere.
        SetForegroundWindow(window);
        let flags = TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY;
        let chosen = TrackPopupMenuEx(menu, flags, point.x, point.y, window, null_mut());
        PostMessageW(window, WM_NULL, 0, 0);
        DestroyMenu(menu); // also destroys the submenu
        chosen as usize
    };
    match chosen {
        PAUSE => Some(Command::Pause),
        EXIT => Some(Command::Exit),
        AUTOSTART => Some(Command::Autostart(!autostart)),
        id if id > DELAY => Some(Command::Delay((id - DELAY) as u64)),
        _ => None,
    }
}
