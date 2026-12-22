//! Prints what Windows reports about the current cursor, displays and pointing devices.
//! Usage: cargo run --example probe [cursor.png]
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    use std::mem::{size_of, zeroed};
    use std::ptr::null_mut;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::HiDpi::*;
    use windows_sys::Win32::UI::Input::*;
    use windows_sys::Win32::UI::Shell::SHQueryUserNotificationState;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut ci: CURSORINFO = zeroed();
        ci.cbSize = size_of::<CURSORINFO>() as u32;
        println!(
            "GetCursorInfo ok={} flags={} pos=({},{}) handle={:?}",
            GetCursorInfo(&mut ci),
            ci.flags,
            ci.ptScreenPos.x,
            ci.ptScreenPos.y,
            ci.hCursor
        );
        let monitor = MonitorFromPoint(ci.ptScreenPos, MONITOR_DEFAULTTONEAREST);
        let (mut dx, mut dy) = (0, 0);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        println!(
            "dpi={dx} SM_CXCURSOR={} at dpi={} screens={}",
            GetSystemMetrics(SM_CXCURSOR),
            GetSystemMetricsForDpi(SM_CXCURSOR, dx),
            GetSystemMetrics(SM_CMONITORS)
        );
        for (name, handle) in [
            ("current", ci.hCursor),
            ("arrow", LoadCursorW(null_mut(), IDC_ARROW)),
            ("ibeam", LoadCursorW(null_mut(), IDC_IBEAM)),
            ("sizeall", LoadCursorW(null_mut(), IDC_SIZEALL)),
        ] {
            let mut info: ICONINFO = zeroed();
            let ok = GetIconInfo(handle, &mut info);
            let mut bm: BITMAP = zeroed();
            let bitmap = if info.hbmColor.is_null() {
                info.hbmMask
            } else {
                info.hbmColor
            };
            GetObjectW(
                bitmap,
                size_of::<BITMAP>() as i32,
                (&mut bm as *mut BITMAP).cast(),
            );
            println!(
                "{name}: ok={ok} color={} size={}x{} bpp={} hotspot=({},{})",
                !info.hbmColor.is_null(),
                bm.bmWidth,
                bm.bmHeight,
                bm.bmBitsPixel,
                info.xHotspot,
                info.yHotspot
            );
            DeleteObject(info.hbmMask);
            DeleteObject(info.hbmColor);
        }
        let mut state = 0;
        SHQueryUserNotificationState(&mut state);
        println!("notification state={state}");
        let mut count = 0u32;
        GetRawInputDeviceList(
            null_mut(),
            &mut count,
            size_of::<RAWINPUTDEVICELIST>() as u32,
        );
        let mut list: Vec<RAWINPUTDEVICELIST> = vec![zeroed(); count as usize];
        GetRawInputDeviceList(
            list.as_mut_ptr(),
            &mut count,
            size_of::<RAWINPUTDEVICELIST>() as u32,
        );
        println!(
            "raw mouse devices={}",
            list.iter().filter(|d| d.dwType == RIM_TYPEMOUSE).count()
        );
    }
}
