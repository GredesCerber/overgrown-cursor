//! Checks the real program on the real screen in about a minute. Do not touch the mouse.
//! Usage: cargo run --release --example live_check -- <overgrown-cursor.exe> [seconds]
//! With `--tray` instead of the path it only clicks the icon of the copy now running.
//! With `--autostart <exe>` it only checks starting with Windows and leaves the mouse alone.
//!
//! It opens small windows of its own, clicks only inside them, moves the cursor by a few
//! dozen pixels and puts it back.
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    check::main();
}

#[cfg(windows)]
mod check {
    use std::mem::{size_of, zeroed};
    use std::os::windows::io::AsRawHandle;
    use std::process::{Child, Command};
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::ProcessStatus::*;
    use windows_sys::Win32::System::Registry::*;
    use windows_sys::Win32::System::Threading::GetProcessTimes;
    use windows_sys::Win32::System::WindowsProgramming::QueryProcessCycleTime;
    use windows_sys::Win32::UI::HiDpi::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    use windows_sys::Win32::UI::Shell::{NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    static CLICKS: AtomicU32 = AtomicU32::new(0);
    static FAILED: AtomicU32 = AtomicU32::new(0);
    /// What our windows show while the cursor is over them; null means the arrow.
    static CURSOR: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(null_mut());

    /// Windows re-asks for the cursor at any time, so answer the same every time.
    fn set_cursor(cursor: HCURSOR) {
        CURSOR.store(cursor, Ordering::Relaxed);
        unsafe { SetCursor(cursor) };
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn report(ok: bool, what: &str) {
        println!("{} {what}", if ok { "ok  " } else { "FAIL" });
        FAILED.fetch_add(!ok as u32, Ordering::Relaxed);
    }

    fn position() -> (i32, i32) {
        let mut p = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut p) };
        (p.x, p.y)
    }

    /// Handle our own windows' messages for a while.
    fn pump(time: Duration) {
        let end = Instant::now() + time;
        while Instant::now() < end {
            unsafe {
                let mut m: MSG = zeroed();
                while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&m);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn wait_until(limit_ms: u64, mut done: impl FnMut() -> bool) -> Option<u128> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(limit_ms) {
            if done() {
                return Some(start.elapsed().as_millis());
            }
            pump(Duration::from_millis(5));
        }
        None
    }

    fn overlay() -> HWND {
        unsafe { FindWindowW(wide("OvergrownCursorOverlay").as_ptr(), null()) }
    }

    fn overlay_shown() -> bool {
        let window = overlay();
        !window.is_null() && unsafe { IsWindowVisible(window) != 0 }
    }

    fn mouse(dx: i32, dy: i32, flags: u32) {
        unsafe {
            let mut input: INPUT = zeroed();
            input.r#type = INPUT_MOUSE;
            input.Anonymous.mi.dx = dx;
            input.Anonymous.mi.dy = dy;
            input.Anonymous.mi.dwFlags = flags;
            SendInput(1, &input, size_of::<INPUT>() as i32);
        }
    }

    unsafe extern "system" fn proc(w: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if m == WM_LBUTTONDOWN {
            CLICKS.fetch_add(1, Ordering::Relaxed);
        }
        if m == WM_SETCURSOR && !CURSOR.load(Ordering::Relaxed).is_null() {
            unsafe { SetCursor(CURSOR.load(Ordering::Relaxed)) };
            return 1;
        }
        unsafe { DefWindowProcW(w, m, wp, lp) }
    }

    fn window(x: i32, y: i32, w: i32, h: i32) -> HWND {
        unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                wide("OvergrownLiveCheck").as_ptr(),
                wide("live check").as_ptr(),
                WS_POPUP | WS_VISIBLE,
                x,
                y,
                w,
                h,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        }
    }

    fn cpu_seconds(app: &Child) -> f64 {
        unsafe {
            let mut t: [FILETIME; 4] = zeroed();
            let [a, b, kernel, user] = &mut t;
            GetProcessTimes(app.as_raw_handle(), a, b, kernel, user);
            [kernel, user]
                .iter()
                .map(|f| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e7)
                .sum()
        }
    }

    /// Finer than `cpu_seconds`, whose 15 ms steps are too coarse for an idle program.
    fn cycles(app: &Child) -> u64 {
        let mut count = 0;
        unsafe { QueryProcessCycleTime(app.as_raw_handle(), &mut count) };
        count
    }

    /// Cycle counter speed, measured on this thread's clock.
    fn cycles_per_second() -> f64 {
        let clock = || unsafe { std::arch::x86_64::_rdtsc() };
        let (from, start) = (clock(), Instant::now());
        std::thread::sleep(Duration::from_millis(500));
        (clock() - from) as f64 / start.elapsed().as_secs_f64()
    }

    fn private_mb(app: &Child) -> f64 {
        unsafe {
            let mut m: PROCESS_MEMORY_COUNTERS_EX = zeroed();
            let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
            GetProcessMemoryInfo(app.as_raw_handle(), (&raw mut m).cast(), size);
            m.PrivateUsage as f64 / 1_048_576.0
        }
    }

    fn start(exe: &str, delay: &str) -> Child {
        // Settings go to a folder of our own, not to the user's.
        Command::new(exe)
            .args(["--delay-ms", delay])
            .env("APPDATA", settings_folder())
            .spawn()
            .unwrap()
    }

    fn settings_folder() -> std::path::PathBuf {
        std::env::temp_dir().join("overgrown-cursor-live-check")
    }

    /// Open the tray menu as a right click on the icon does, and choose with keys posted
    /// to the program itself.
    fn choose(keys: &[u16]) {
        let control = control();
        unsafe {
            PostMessageW(control, WM_APP + 1, 1, WM_RBUTTONUP as LPARAM);
            if wait_until(3_000, || menu_open(control)).is_none() {
                println!("     the menu did not open for the keys");
            }
            pump(Duration::from_millis(200));
            for &key in keys {
                PostMessageW(control, WM_KEYDOWN, key as WPARAM, 0);
                pump(Duration::from_millis(200));
            }
        }
        if wait_until(3_000, || !menu_open(control)).is_none() {
            println!("     the menu did not close after the keys");
        }
        pump(Duration::from_millis(200));
    }

    /// The app's control window, once the app has started.
    fn control() -> HWND {
        let find = || unsafe { FindWindowW(wide("OvergrownCursorControl").as_ptr(), null()) };
        if wait_until(5_000, || !find().is_null()).is_none() {
            println!("     the program has not started within 5 s");
        }
        find()
    }

    /// The app's own menu is open, not some other program's.
    fn menu_open(control: HWND) -> bool {
        unsafe {
            let mut info: GUITHREADINFO = zeroed();
            info.cbSize = size_of::<GUITHREADINFO>() as u32;
            let thread = GetWindowThreadProcessId(control, null_mut());
            thread != 0
                && GetGUIThreadInfo(thread, &mut info) != 0
                && info.flags & GUI_INMENUMODE != 0
        }
    }

    fn stop(mut app: Child) -> bool {
        let control = control();
        unsafe { PostMessageW(control, WM_CLOSE, 0, 0) };
        let ended = wait_until(2_000, || app.try_wait().unwrap().is_some()).is_some();
        if !ended {
            let _ = app.kill();
        }
        ended && app.wait().unwrap().success()
    }

    fn load(app: &Child, seconds: u64, phase: &str) {
        let (speed, before, home) = (cycles_per_second(), cycles(app), position());
        pump(Duration::from_secs(seconds));
        let used = (cycles(app) - before) as f64 / speed * 600.0 / seconds as f64;
        let memory = private_mb(app);
        if position() != home {
            println!("     ({phase}: the mouse was touched, numbers are off)");
        }
        report(
            used < 0.3 && memory < 15.0,
            &format!("{phase}: {used:.3} s of CPU per 10 min, {memory:.1} MB private"),
        );
    }

    /// What Windows is told to run at sign-in, if anything.
    fn autostart_command() -> Option<String> {
        let mut data = [0u16; 1024];
        let mut length = size_of_val(&data) as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run").as_ptr(),
                wide("OvergrownCursor").as_ptr(),
                RRF_RT_REG_SZ,
                null_mut(),
                data.as_mut_ptr().cast(),
                &mut length,
            )
        };
        let end = data.iter().position(|&unit| unit == 0)?;
        (status == 0).then(|| String::from_utf16_lossy(&data[..end]))
    }

    /// Switch starting with Windows on and off again, unless the user already uses it.
    fn check_autostart(exe: &str) {
        if autostart_command().is_some() {
            println!("     starting with Windows is already set up here: not touching it");
            return;
        }
        choose(&[VK_DOWN, VK_DOWN, VK_DOWN, VK_RETURN]);
        let on = wait_until(5_000, || autostart_command().is_some());
        println!("     startup entry after {on:?} ms");
        let command = autostart_command().unwrap_or_default();
        let path = command.trim_matches('"');
        let same = match (std::fs::canonicalize(path), std::fs::canonicalize(exe)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        let quoted = command.starts_with('"') && command.ends_with('"');
        report(
            same && quoted,
            "tray: start with Windows is saved for this very file",
        );
        choose(&[VK_DOWN, VK_DOWN, VK_DOWN, VK_RETURN]);
        let off = wait_until(5_000, || autostart_command().is_none());
        report(
            off.is_some(),
            &format!("tray: and removed again after {off:?} ms"),
        );
    }

    fn click(at: (i32, i32)) {
        unsafe { SetCursorPos(at.0, at.1) };
        pump(Duration::from_millis(300));
        mouse(0, 0, MOUSEEVENTF_LEFTDOWN);
        mouse(0, 0, MOUSEEVENTF_LEFTUP);
        pump(Duration::from_millis(900));
    }

    fn icon_centre(control: HWND) -> Option<(i32, i32)> {
        unsafe {
            let mut id: NOTIFYICONIDENTIFIER = zeroed();
            id.cbSize = size_of::<NOTIFYICONIDENTIFIER>() as u32;
            id.hWnd = control;
            id.uID = 1;
            let mut r: RECT = zeroed();
            (Shell_NotifyIconGetRect(&id, &mut r) == 0)
                .then_some(((r.left + r.right) / 2, (r.top + r.bottom) / 2))
        }
    }

    /// Click the real icon with the real mouse, see the menu open, and close it.
    fn click_icon() {
        unsafe {
            let home = position();
            let control = control();
            let menu_open = || menu_open(control);
            let icon = wait_until(5_000, || icon_centre(control).is_some());
            report(
                icon.is_some(),
                &format!("the icon is in the tray after {icon:?} ms"),
            );
            // An auto-hidden taskbar slides in first, and a hidden icon reports the place of
            // the overflow arrow until that is open: so look again before every click.
            let mut opened = false;
            for _ in 0..3 {
                let Some(at) = icon_centre(control) else {
                    break;
                };
                SetCursorPos(at.0, at.1);
                pump(Duration::from_millis(1_000));
                let Some(at) = icon_centre(control) else {
                    break;
                };
                println!("     clicking at {at:?}");
                click(at);
                opened = menu_open();
                if opened {
                    break;
                }
            }
            report(opened, "a real click on the tray icon opens the menu");
            if opened {
                PostMessageW(control, WM_KEYDOWN, VK_ESCAPE as WPARAM, 0);
                pump(Duration::from_millis(300));
                report(!menu_open(), "escape closes the menu");
            }
            SetCursorPos(home.0, home.1);
        }
    }

    pub fn main() {
        let mut args = std::env::args().skip(1);
        let exe = args.next().expect("path to overgrown-cursor.exe");
        if exe == "--tray" {
            unsafe {
                SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            }
            click_icon();
            std::process::exit((FAILED.load(Ordering::Relaxed) > 0) as i32);
        }
        if exe == "--autostart" {
            let exe = args.next().expect("path to overgrown-cursor.exe");
            let app = start(&exe, "3000000");
            check_autostart(&exe);
            report(stop(app), "exits cleanly");
            std::process::exit((FAILED.load(Ordering::Relaxed) > 0) as i32);
        }
        let seconds: u64 = args.next().map_or(20, |s| s.parse().unwrap());
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let class = wide("OvergrownLiveCheck");
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: GetModuleHandleW(null()),
                lpszClassName: class.as_ptr(),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: GetStockObject(WHITE_BRUSH),
                ..zeroed()
            });
        }
        assert!(
            overlay().is_null(),
            "exit the running Overgrown Cursor first"
        );
        let home = position();

        let app = start(&exe, "3000000");
        pump(Duration::from_millis(1_000));
        report(!overlay_shown(), "nothing on screen before the delay");
        let mut second = start(&exe, "1");
        let second_left = wait_until(2_000, || second.try_wait().unwrap().is_some()).is_some();
        report(second_left, "a second copy exits at once");
        load(&app, seconds, "bare");
        report(stop(app), "exits cleanly");

        // A window of ours right under the cursor, so that clicks can hurt nothing.
        let target = window(home.0 - 200, home.1 - 200, 400, 400);
        let app = start(&exe, "1000");
        let shown = wait_until(4_000, overlay_shown);
        report(shown.is_some(), "grows after the delay");
        pump(Duration::from_millis(4_500));
        unsafe {
            let mut r: RECT = zeroed();
            GetWindowRect(overlay(), &mut r);
            let inside = home.0 > r.left && home.0 < r.right && home.1 > r.top && home.1 < r.bottom;
            report(inside, "the overlay is around the cursor");
            let mut passes = true;
            for y in (r.top.max(home.1 - 190)..r.bottom.min(home.1 + 190)).step_by(6) {
                for x in (r.left.max(home.0 - 190)..r.right.min(home.0 + 190)).step_by(6) {
                    passes &= WindowFromPoint(POINT { x, y }) == target;
                }
            }
            report(
                passes,
                "every point under the growth belongs to the window below",
            );
            if WindowFromPoint(POINT {
                x: home.0,
                y: home.1,
            }) == target
            {
                mouse(0, 0, MOUSEEVENTF_LEFTDOWN);
                mouse(0, 0, MOUSEEVENTF_LEFTUP);
                pump(Duration::from_millis(300));
            }
            report(
                CLICKS.load(Ordering::Relaxed) == 1,
                "a real click reaches the window below",
            );
            report(
                GetForegroundWindow() != overlay(),
                "the overlay did not take focus",
            );
        }
        report(overlay_shown(), "a click without movement keeps the growth");
        load(&app, seconds, "fully overgrown");

        let before = cpu_seconds(&app);
        mouse(60, 0, MOUSEEVENTF_MOVE);
        let gone = wait_until(4_000, || !overlay_shown());
        report(
            gone.is_some_and(|ms| (1_300..2_000).contains(&ms)),
            &format!("moving sheds everything, gone after {gone:?} ms"),
        );
        println!(
            "     shedding cost {:.3} s of CPU",
            cpu_seconds(&app) - before
        );
        unsafe { SetCursorPos(home.0, home.1) };

        report(wait_until(5_000, overlay_shown).is_some(), "grows again");
        unsafe {
            let monitor = MonitorFromWindow(target, MONITOR_DEFAULTTONEAREST);
            let mut info: MONITORINFO = zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(monitor, &mut info);
            let r = info.rcMonitor;
            let full = window(r.left, r.top, r.right - r.left, r.bottom - r.top);
            SetForegroundWindow(full);
            let front = GetForegroundWindow() == full;
            let hidden = wait_until(5_000, || !overlay_shown());
            pump(Duration::from_millis(2_500));
            let stays = !overlay_shown();
            DestroyWindow(full);
            println!("     (test window got the foreground: {front})");
            report(
                hidden.is_some() && stays,
                &format!("hides for a fullscreen window after {hidden:?} ms"),
            );
        }
        report(
            wait_until(6_000, overlay_shown).is_some(),
            "returns after fullscreen",
        );
        unsafe {
            let size = || {
                let mut r: RECT = zeroed();
                GetWindowRect(overlay(), &mut r);
                (r.right - r.left, r.bottom - r.top)
            };
            let arrow = size();
            set_cursor(LoadCursorW(null_mut(), IDC_SIZEALL));
            pump(Duration::from_millis(700));
            let changed = overlay_shown() && size() != arrow;
            report(changed, "follows a new cursor shape without movement");
            let (and, xor) = ([0xFFu8; 128], [0u8; 128]);
            let blank = CreateCursor(
                null_mut(),
                0,
                0,
                32,
                32,
                and.as_ptr().cast(),
                xor.as_ptr().cast(),
            );
            set_cursor(blank);
            let hidden = wait_until(1_000, || !overlay_shown()).is_some();
            report(hidden, "hides around a transparent cursor");
            set_cursor(LoadCursorW(null_mut(), IDC_ARROW));
            let back = wait_until(1_000, overlay_shown).is_some();
            report(back && size() == arrow, "returns with the visible cursor");
            DestroyCursor(blank);

            let control = FindWindowW(wide("OvergrownCursorControl").as_ptr(), null());
            PostMessageW(control, WM_SETTINGCHANGE, 0, 0);
            let restarted = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
            PostMessageW(control, restarted, 0, 0);
            pump(Duration::from_millis(600));
            report(
                overlay_shown(),
                "keeps growing through setting and taskbar messages",
            );
            PostMessageW(control, WM_DISPLAYCHANGE, 0, 0);
            let hidden = wait_until(500, || !overlay_shown()).is_some();
            let back = wait_until(4_000, overlay_shown).is_some();
            report(hidden && back, "starts over when the display changes");
        }
        choose(&[VK_DOWN, VK_RETURN]);
        report(!overlay_shown(), "tray: pause clears the cursor");
        pump(Duration::from_millis(2_000));
        report(!overlay_shown(), "tray: nothing grows while paused");
        choose(&[VK_DOWN, VK_RETURN]);
        let resumed = wait_until(4_000, overlay_shown).is_some();
        report(resumed, "tray: grows again after the pause");
        report(stop(app), "exits cleanly while overgrown");

        // Growth takes four delays with the same number of redraws whatever the delay is, so
        // a short one shows what growing costs on top of waiting.
        let app = start(&exe, "3000");
        wait_until(5_000, overlay_shown);
        let (speed, before) = (cycles_per_second(), cycles(&app));
        pump(Duration::from_millis(12_000));
        println!(
            "     growing from the first speck to the spider cost {:.3} s of CPU",
            (cycles(&app) - before) as f64 / speed
        );
        report(stop(app), "exits cleanly after growing");

        let file = settings_folder()
            .join("OvergrownCursor")
            .join("settings.txt");
        let _ = std::fs::remove_file(&file);
        let mut app = start(&exe, "3000000");
        pump(Duration::from_millis(500));
        click_icon();
        choose(&[VK_DOWN, VK_DOWN, VK_RIGHT, VK_RETURN]);
        wait_until(2_000, || file.exists());
        let saved = std::fs::read_to_string(&file).unwrap_or_default();
        report(
            saved.trim() == "delay_seconds=15",
            &format!("tray: the start delay is saved ({})", saved.trim()),
        );
        let _ = std::fs::remove_file(&file);
        check_autostart(&exe);
        choose(&[VK_UP, VK_RETURN]);
        let ended = wait_until(2_000, || app.try_wait().unwrap().is_some()).is_some();
        report(ended, "tray: exit ends the program");
        if !ended {
            let _ = app.kill();
        }
        report(overlay().is_null(), "no window is left behind");
        unsafe { DestroyWindow(target) };
        std::process::exit((FAILED.load(Ordering::Relaxed) > 0) as i32);
    }
}
