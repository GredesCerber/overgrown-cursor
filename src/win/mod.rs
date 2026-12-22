//! The Windows host: one hidden control window (timer, tray, messages) and one
//! click-through overlay window that exists on screen only while something is growing.

mod autostart;
mod cursor;
mod settings;
mod surface;
mod tray;

use crate::growth::{Idle, Plan, Shed};
use crate::render::{Canvas, Layout, colors};
use crate::shape::Shape;
use cursor::Cursor;
use settings::Settings;
use std::cell::RefCell;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use surface::Surface;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::RemoteDesktop::*;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TIMER: usize = 1;
/// Movements up to this many pixels are sensor jitter.
const TOLERANCE: i32 = 4;
const BARE_MS: u32 = 1_000;
const GROWING_MS: u32 = 250;
const SHEDDING_MS: u32 = 10;
const FULLSCREEN_CHECK_MS: u64 = 2_000;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn error(what: &str) -> String {
    format!("{what}: {}", std::io::Error::last_os_error())
}

/// The cursor's current growth.
struct Growth {
    seed: u64,
    handle: HCURSOR,
    shape: Shape,
    plan: Plan,
    canvas: Canvas,
    position: (i32, i32),
    /// The program in front has switched to a fully transparent cursor.
    blank: bool,
    /// Progress now on the screen; `None` while hidden.
    drawn: Option<f32>,
    checked: u64,
}

struct Falling {
    shed: Shed,
    colors: Vec<u32>,
    canvas: Canvas,
    position: (i32, i32),
    last: u64,
}

enum State {
    Bare,
    Growing(Box<Growth>),
    Shedding(Box<Falling>),
}

struct App {
    control: HWND,
    surface: Surface,
    settings: Settings,
    paused: bool,
    idle: Idle,
    state: State,
    timer_ms: u32,
    raw_input: bool,
    /// Whether the tray icon is in place. Without it the user could not exit.
    icon: bool,
}

/// A reset that arrived while the app was busy; the next tick carries it out.
static RESET: AtomicBool = AtomicBool::new(false);

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn now() -> u64 {
    unsafe { GetTickCount64() }
}

/// Run `f` on the app, unless it is already running further up the stack.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|app| app.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Run until the user exits. `delay_ms` overrides the saved start delay for this run.
pub fn run(delay_ms: Option<u64>) -> Result<(), String> {
    unsafe {
        let name = wide("Local\\OvergrownCursor");
        let mutex = CreateMutexW(null(), 0, name.as_ptr());
        if mutex.is_null() {
            return Err(error("CreateMutexW"));
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let class = wide("OvergrownCursorControl");
        let definition = WNDCLASSW {
            lpfnWndProc: Some(control_proc),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        if RegisterClassW(&definition) == 0 {
            return Err(error("RegisterClassW"));
        }
        // An ordinary hidden window, not a message-only one: those miss broadcasts such as
        // TaskbarCreated and WM_DISPLAYCHANGE.
        let control = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            wide("Overgrown Cursor").as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            definition.hInstance,
            null(),
        );
        if control.is_null() {
            return Err(error("CreateWindowExW"));
        }
        let settings = Settings::load();
        let mut app = App {
            control,
            surface: Surface::new()?,
            paused: false,
            idle: Idle::new(
                delay_ms.unwrap_or(settings.delay_seconds * 1_000),
                now(),
                Cursor::now().map_or((0, 0), |c| c.position),
            ),
            settings,
            state: State::Bare,
            timer_ms: 0,
            raw_input: false,
            icon: tray::add(control, false),
        };
        app.schedule();
        APP.with(|slot| *slot.borrow_mut() = Some(app));
        WTSRegisterSessionNotification(control, NOTIFY_FOR_THIS_SESSION);

        let mut message: MSG = zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        Ok(())
    }
}

impl App {
    fn tick(&mut self) {
        if RESET.swap(false, Ordering::Relaxed) {
            self.clear(now());
        }
        if !self.icon {
            self.icon = tray::add(self.control, self.paused);
        }
        if !self.paused {
            self.advance(now());
        }
        self.schedule();
    }

    fn advance(&mut self, now: u64) {
        // No cursor information, for example on the lock screen: wait.
        let Some(cursor) = Cursor::now() else {
            return self.clear(now);
        };
        let moved = self.idle.observe(now, cursor.position, TOLERANCE);
        match &mut self.state {
            State::Bare => {
                if !moved && self.idle.progress(now).is_some() {
                    self.start(now, cursor);
                }
            }
            State::Growing(growth) if moved => {
                let Some(progress) = growth.drawn else {
                    return self.clear(now);
                };
                let State::Growing(growth) = std::mem::replace(&mut self.state, State::Bare) else {
                    return;
                };
                let pieces = growth.plan.visible(progress);
                self.state = State::Shedding(Box::new(Falling {
                    shed: Shed::new(pieces, growth.plan.bounds, now),
                    colors: colors(pieces),
                    canvas: growth.canvas,
                    position: growth.position,
                    last: now,
                }));
            }
            State::Growing(growth) => {
                if now - growth.checked >= FULLSCREEN_CHECK_MS {
                    growth.checked = now;
                    if fullscreen_active() {
                        return self.clear(now);
                    }
                }
                if cursor.showing && cursor.handle != growth.handle {
                    growth.handle = cursor.handle;
                    // The program changed the pointer under a resting mouse: regrow the
                    // same amount on the new shape.
                    let shape = cursor.shape();
                    growth.blank = shape.is_none();
                    let changed = shape.filter(|s| *s != growth.shape);
                    if let Some(next) =
                        changed.and_then(|s| Growth::new(growth.seed, cursor, s, now))
                    {
                        **growth = next;
                    }
                }
                if !cursor.showing || growth.blank {
                    if growth.drawn.take().is_some() {
                        self.surface.hide();
                    }
                    return;
                }
                let progress = self.idle.progress(now);
                if progress.is_some() && growth.drawn != progress {
                    growth.drawn = progress;
                    let progress = progress.unwrap_or(0.0);
                    growth.canvas.draw_growth(&growth.plan, progress);
                    self.surface.present(&growth.canvas, growth.position);
                }
            }
            State::Shedding(falling) => {
                falling.shed.advance((now - falling.last) as f32 / 1_000.0);
                falling.last = now;
                if falling.shed.done() {
                    self.state = State::Bare;
                    self.surface.hide();
                } else {
                    falling.canvas.draw_shed(&falling.shed, &falling.colors);
                    self.surface.present(&falling.canvas, falling.position);
                }
            }
        }
    }

    fn start(&mut self, now: u64, cursor: Cursor) {
        if fullscreen_active() {
            self.idle.restart(now, cursor.position);
            return;
        }
        if !cursor.showing {
            return;
        }
        let growth = cursor
            .shape()
            .and_then(|shape| Growth::new(now, cursor, shape, now));
        if let Some(growth) = growth {
            self.state = State::Growing(Box::new(growth));
        }
    }

    /// Remove everything at once, without shedding, and count idle time from now.
    fn clear(&mut self, now: u64) {
        self.state = State::Bare;
        self.surface.hide();
        self.idle.restart(now, self.idle.anchor());
    }

    fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        self.clear(now());
        self.schedule();
        tray::update(self.control, paused);
    }

    fn set_delay(&mut self, seconds: u64) {
        self.settings.delay_seconds = seconds;
        self.settings.save();
        self.clear(now());
        self.idle.set_delay(seconds * 1_000, now());
        self.schedule();
    }

    /// Set the timer and raw input to what the current state needs, and no more.
    fn schedule(&mut self) {
        let (ms, slack) = match self.state {
            _ if self.paused && self.icon => (0, 0),
            _ if self.paused => (BARE_MS, 200),
            State::Bare => match self.idle.until_start(now()) {
                0 => (BARE_MS, 200),
                left => (left.clamp(15, BARE_MS as u64) as u32, 100),
            },
            State::Growing(_) => (GROWING_MS, 50),
            State::Shedding(_) => (SHEDDING_MS, 0),
        };
        if ms != self.timer_ms {
            self.timer_ms = ms;
            unsafe {
                if ms == 0 {
                    KillTimer(self.control, TIMER);
                } else {
                    SetCoalescableTimer(self.control, TIMER, ms, None, slack);
                }
            }
        }
        let wanted = !self.paused && matches!(self.state, State::Growing(_));
        if wanted != self.raw_input {
            self.raw_input = wanted;
            let device = RAWINPUTDEVICE {
                usUsagePage: 1, // generic desktop
                usUsage: 2,     // mouse
                dwFlags: if wanted {
                    RIDEV_INPUTSINK
                } else {
                    RIDEV_REMOVE
                },
                hwndTarget: if wanted { self.control } else { null_mut() },
            };
            // If this fails, the timer still notices movement within about 250 ms.
            unsafe { RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) };
        }
    }
}

impl Growth {
    fn new(seed: u64, cursor: Cursor, shape: Shape, now: u64) -> Option<Self> {
        let plan = Plan::new(&shape.mask, seed)?;
        let layout = Layout::new(plan.bounds, shape.cell);
        Some(Self {
            seed,
            handle: cursor.handle,
            position: shape.canvas_position(cursor.position, layout),
            canvas: Canvas::new(layout),
            shape,
            plan,
            blank: false,
            drawn: None,
            checked: now,
        })
    }
}

/// A fullscreen game, video or presentation is in front.
fn fullscreen_active() -> bool {
    let mut state = 0;
    let known = unsafe { SHQueryUserNotificationState(&mut state) } >= 0;
    known
        && matches!(
            state,
            QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE
        )
}

unsafe extern "system" fn control_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_TIMER | WM_INPUT => {
            with_app(App::tick);
        }
        tray::MESSAGE if matches!(lparam as u32, WM_RBUTTONUP | WM_LBUTTONUP) => {
            let state = with_app(|app| (app.paused, app.settings.delay_seconds));
            if let Some((paused, delay)) = state {
                // The menu runs its own message loop, so the app must not be borrowed here.
                match tray::menu(window, paused, delay) {
                    Some(tray::Command::Pause) => {
                        with_app(|app| app.set_paused(!paused));
                    }
                    Some(tray::Command::Delay(seconds)) => {
                        with_app(|app| app.set_delay(seconds));
                    }
                    Some(tray::Command::Autostart(on)) => autostart::set(on),
                    Some(tray::Command::Exit) => unsafe {
                        DestroyWindow(window);
                    },
                    None => {}
                }
            }
            return 0;
        }
        WM_WTSSESSION_CHANGE | WM_DISPLAYCHANGE => {
            RESET.store(true, Ordering::Relaxed);
            with_app(App::tick);
        }
        // Sent for all kinds of settings, wallpaper included. The cursor size may be among
        // them, so look at the cursor again, but keep the growth.
        WM_SETTINGCHANGE => {
            with_app(|app| {
                if let State::Growing(growth) = &mut app.state {
                    growth.handle = null_mut();
                }
            });
        }
        WM_DESTROY => {
            tray::remove(window);
            unsafe { WTSUnRegisterSessionNotification(window) };
            let app = APP.with(|slot| slot.try_borrow_mut().ok().and_then(|mut a| a.take()));
            drop(app);
            unsafe { PostQuitMessage(0) };
            return 0;
        }
        _ if message == tray::taskbar_created() => {
            with_app(|app| {
                app.icon = tray::add(window, app.paused);
                app.schedule();
            });
        }
        _ => {}
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
