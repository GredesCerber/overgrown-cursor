//! Reads the current system cursor: where it is, whether it shows, and its shape.

use super::wide;
use crate::shape::{Shape, shown_size};
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetSystemMetricsForDpi, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy)]
pub struct Cursor {
    pub position: (i32, i32),
    pub handle: HCURSOR,
    pub showing: bool,
}

impl Cursor {
    pub fn now() -> Option<Self> {
        unsafe {
            let mut info: CURSORINFO = zeroed();
            info.cbSize = size_of::<CURSORINFO>() as u32;
            (GetCursorInfo(&mut info) != 0).then_some(Self {
                position: (info.ptScreenPos.x, info.ptScreenPos.y),
                handle: info.hCursor,
                showing: info.flags == CURSOR_SHOWING && !info.hCursor.is_null(),
            })
        }
    }

    /// The cursor's outline at the size it has on the screen.
    pub fn shape(&self) -> Option<Shape> {
        unsafe {
            let mut info: ICONINFO = zeroed();
            if GetIconInfo(self.handle, &mut info) == 0 {
                return None;
            }
            let color = (!info.hbmColor.is_null())
                .then(|| pixels(info.hbmColor))
                .flatten();
            let mask = pixels(info.hbmMask);
            DeleteObject(info.hbmColor);
            DeleteObject(info.hbmMask);

            let (mask_size, mask) = mask?;
            let hotspot = (info.xHotspot as i32, info.yHotspot as i32);
            let white = |x: i32, y: i32| {
                let index = (y * mask_size.0 + x) as usize;
                mask.get(index).is_some_and(|p| p & 0xFF_FFFF != 0)
            };
            match color {
                Some((size, color)) => {
                    let has_alpha = color.iter().any(|p| p >> 24 != 0);
                    Shape::new(size, hotspot, self.shown(size.0), |x, y| {
                        if has_alpha {
                            color[(y * size.0 + x) as usize] >> 24 >= 0x80
                        } else {
                            !white(x, y)
                        }
                    })
                }
                // Monochrome: the AND mask is on top of the XOR mask in one bitmap.
                None => {
                    let size = (mask_size.0, mask_size.1 / 2);
                    Shape::new(size, hotspot, self.shown(size.0), |x, y| {
                        !white(x, y) || white(x, y + size.1)
                    })
                }
            }
        }
    }

    /// Width on the screen of a cursor whose bitmap is `width` pixels wide.
    fn shown(&self, width: i32) -> i32 {
        // The user's size setting applies to the system's own cursors only.
        const SYSTEM: [*const u16; 16] = [
            IDC_ARROW,
            IDC_IBEAM,
            IDC_WAIT,
            IDC_CROSS,
            IDC_UPARROW,
            IDC_SIZENWSE,
            IDC_SIZENESW,
            IDC_SIZEWE,
            IDC_SIZENS,
            IDC_SIZEALL,
            IDC_NO,
            IDC_HAND,
            IDC_APPSTARTING,
            IDC_HELP,
            IDC_PIN,
            IDC_PERSON,
        ];
        unsafe {
            if !SYSTEM
                .iter()
                .any(|&id| LoadCursorW(null_mut(), id) == self.handle)
            {
                return width;
            }
            let mut base = 32u32;
            let mut length = size_of::<u32>() as u32;
            let status = RegGetValueW(
                HKEY_CURRENT_USER,
                wide("Control Panel\\Cursors").as_ptr(),
                wide("CursorBaseSize").as_ptr(),
                RRF_RT_REG_DWORD,
                null_mut(),
                (&mut base as *mut u32).cast(),
                &mut length,
            );
            if status != 0 || !(16..=512).contains(&base) {
                base = 32;
            }
            let point = POINT {
                x: self.position.0,
                y: self.position.1,
            };
            let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
            let (mut dpi, mut dpi_y) = (96, 96);
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
            shown_size(base as i32, GetSystemMetricsForDpi(SM_CXCURSOR, dpi))
        }
    }
}

type Pixels = ((i32, i32), Vec<u32>);

/// A bitmap as top-down 32-bit pixels.
unsafe fn pixels(bitmap: HBITMAP) -> Option<Pixels> {
    unsafe {
        let mut info: BITMAP = zeroed();
        let length = size_of::<BITMAP>() as i32;
        if GetObjectW(bitmap, length, (&mut info as *mut BITMAP).cast()) == 0
            || !(1..=1024).contains(&info.bmWidth)
            || !(1..=2048).contains(&info.bmHeight)
        {
            return None;
        }
        let (width, height) = (info.bmWidth, info.bmHeight);
        let mut data = vec![0u32; (width * height) as usize];
        let mut header: BITMAPINFO = zeroed();
        header.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..zeroed()
        };
        let screen = GetDC(null_mut());
        let lines = GetDIBits(
            screen,
            bitmap,
            0,
            height as u32,
            data.as_mut_ptr().cast(),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(null_mut(), screen);
        (lines == height).then_some(((width, height), data))
    }
}
