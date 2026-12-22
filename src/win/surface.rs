//! The overlay: a layered, topmost window that ignores all input and never takes focus.

use super::{error, wide};
use crate::render::Canvas;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub struct Surface {
    window: HWND,
    image: Option<Image>,
    visible: bool,
}

/// A device context holding a 32-bit bitmap we can write to.
struct Image {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u32,
    size: (i32, i32),
}

impl Image {
    fn new(size: (i32, i32)) -> Option<Self> {
        unsafe {
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.0,
                biHeight: -size.1,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..zeroed()
            };
            let dc = CreateCompatibleDC(null_mut());
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            Some(Self {
                dc,
                bitmap,
                previous: SelectObject(dc, bitmap),
                bits: bits.cast(),
                size,
            })
        }
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

impl Surface {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let class = wide("OvergrownCursorOverlay");
            let definition = WNDCLASSW {
                lpfnWndProc: Some(overlay_proc),
                hInstance: GetModuleHandleW(null()),
                lpszClassName: class.as_ptr(),
                ..zeroed()
            };
            if RegisterClassW(&definition) == 0 {
                return Err(error("RegisterClassW"));
            }
            let window = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                class.as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                definition.hInstance,
                null(),
            );
            if window.is_null() {
                return Err(error("CreateWindowExW"));
            }
            Ok(Self {
                window,
                image: None,
                visible: false,
            })
        }
    }

    /// Show `canvas` with its top-left corner at a screen position.
    pub fn present(&mut self, canvas: &Canvas, (x, y): (i32, i32)) {
        let size = canvas.layout.pixels();
        if self.image.as_ref().is_none_or(|i| i.size != size) {
            self.image = Image::new(size);
        }
        let Some(image) = &self.image else { return };
        assert_eq!(canvas.pixels.len(), (size.0 * size.1) as usize);
        unsafe {
            // SAFETY: the bitmap was created with exactly `size` 32-bit pixels, and the
            // canvas has as many (checked above).
            std::ptr::copy_nonoverlapping(canvas.pixels.as_ptr(), image.bits, canvas.pixels.len());
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(
                self.window,
                null_mut(),
                &POINT { x, y },
                &SIZE {
                    cx: size.0,
                    cy: size.1,
                },
                image.dc,
                &POINT { x: 0, y: 0 },
                0,
                &blend,
                ULW_ALPHA,
            );
            if !self.visible {
                self.visible = true;
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
                SetWindowPos(self.window, HWND_TOPMOST, 0, 0, 0, 0, flags);
            }
        }
    }

    pub fn hide(&mut self) {
        if self.visible {
            self.visible = false;
            unsafe { ShowWindow(self.window, SW_HIDE) };
        }
        self.image = None;
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.window) };
    }
}

unsafe extern "system" fn overlay_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}
