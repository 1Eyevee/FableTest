//! Windows and their messages. A window procedure only writes down what happened; the program
//! reads the list afterwards, so nothing is called back in the middle of something else.
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// What happened. The first number is the window; points are pixels inside it.
#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Move(isize, i32, i32),
    Leave(isize),
    /// A mouse button went down; `true` for the right one.
    Down(isize, bool, i32, i32),
    Key(isize, u16),
    /// One of our windows lost the keyboard.
    Inactive(isize),
    Timer,
    /// Ctrl+Alt+Shift+W, or another copy asked this one to leave.
    Quit,
    /// A window somewhere opened, closed, or came to the front.
    Shell,
    /// The screen changed its size.
    Display,
    /// Explorer started again and has a new taskbar.
    Explorer,
    /// Windows is signing out or shutting down.
    Ending,
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static WOKEN: Cell<bool> = const { Cell::new(false) };
    static TRACKED: Cell<isize> = const { Cell::new(0) };
    static IDS: Cell<[u32; 3]> = const { Cell::new([0; 3]) };
}

fn push(e: Ev) {
    QUEUE.with_borrow_mut(|q| {
        // Only the last place of the pointer matters.
        if matches!((&e, q.back()), (Ev::Move(a, ..), Some(Ev::Move(b, ..))) if a == b) {
            q.pop_back();
        }
        q.push_back(e);
    });
    // Windows handles many messages without waking the loop; a posted one wakes it.
    if !WOKEN.replace(true) {
        unsafe {
            let _ = PostThreadMessageW(GetCurrentThreadId(), WM_NULL, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn next() -> Option<Ev> {
    let e = QUEUE.with_borrow_mut(|q| q.pop_front());
    if e.is_none() {
        WOKEN.set(false);
    }
    e
}

pub fn id(h: HWND) -> isize {
    h.0 as isize
}
pub fn hwnd(id: isize) -> HWND {
    HWND(id as _)
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let me = id(h);
    let (x, y) = (
        (l.0 & 0xffff) as i16 as i32,
        (l.0 >> 16 & 0xffff) as i16 as i32,
    );
    let [shell, explorer, quit] = IDS.get();
    match m {
        WM_MOUSEMOVE => {
            if TRACKED.replace(me) != me {
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                let _ = unsafe { TrackMouseEvent(&mut t) };
            }
            push(Ev::Move(me, x, y));
        }
        // WM_MOUSELEAVE
        0x02A3 => {
            TRACKED.set(0);
            push(Ev::Leave(me));
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => push(Ev::Down(me, false, x, y)),
        WM_RBUTTONDOWN => push(Ev::Down(me, true, x, y)),
        WM_KEYDOWN => push(Ev::Key(me, w.0 as u16)),
        WM_ACTIVATE if w.0 & 0xffff == WA_INACTIVE as usize => push(Ev::Inactive(me)),
        // The bar and the dock never take the keyboard from the app in front.
        WM_MOUSEACTIVATE
            if unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32 & WS_EX_NOACTIVATE.0 != 0 =>
        {
            return LRESULT(MA_NOACTIVATE as isize)
        }
        WM_TIMER => push(Ev::Timer),
        WM_HOTKEY => push(Ev::Quit),
        WM_DISPLAYCHANGE | WM_DPICHANGED => push(Ev::Display),
        WM_QUERYENDSESSION => {
            push(Ev::Ending);
            return LRESULT(1);
        }
        // Alt+F4 on a menu must not destroy it behind our back.
        WM_CLOSE => {}
        _ if m == shell && shell != 0 => push(Ev::Shell),
        _ if m == explorer && explorer != 0 => push(Ev::Explorer),
        _ if m == quit && quit != 0 => push(Ev::Quit),
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

const CLASS: PCWSTR = w!("GlassDesktop");
const HOST: PCWSTR = w!("GlassDesktopHost");
const HOTKEY: i32 = 1;

fn quit_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("GlassDesktopQuit")) }
}

pub fn register() -> Result<()> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        IDS.set([
            RegisterWindowMessageW(w!("SHELLHOOK")),
            RegisterWindowMessageW(w!("TaskbarCreated")),
            quit_message(),
        ]);
        for name in [CLASS, HOST] {
            let wc = WNDCLASSW {
                style: CS_DBLCLKS,
                lpfnWndProc: Some(proc),
                hInstance: hi.into(),
                lpszClassName: name,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            };
            if RegisterClassW(&wc) == 0 {
                return Err(Error::from_thread());
            }
        }
        Ok(())
    }
}

/// The window that hears about the system: other windows, the clock, the way back to Windows. Never shown.
pub fn host(take_hotkey: bool) -> Result<isize> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            HOST,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hi.into()),
            None,
        )?;
        let _ = RegisterShellHookWindow(h);
        SetTimer(Some(h), 1, 1000, None);
        if take_hotkey {
            // Ctrl+Alt+Shift+W: the way back to normal Windows.
            let _ = RegisterHotKey(
                Some(h),
                HOTKEY,
                MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT,
                b'W' as u32,
            );
        }
        Ok(id(h))
    }
}

/// A window for one piece of glass. It has no picture of its own: the compositor draws into it.
/// `keys`: it may take the keyboard, as a menu does.
pub fn glass(x: i32, y: i32, w: i32, h: i32, keys: bool) -> Result<isize> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let ex = WS_EX_NOREDIRECTIONBITMAP
            | WS_EX_TOOLWINDOW
            | WS_EX_TOPMOST
            | if keys {
                WINDOW_EX_STYLE(0)
            } else {
                WS_EX_NOACTIVATE
            };
        let hw = CreateWindowExW(
            ex,
            CLASS,
            w!(""),
            WS_POPUP,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(hi.into()),
            None,
        )?;
        let on = BOOL(1);
        // Lets the window show, blurred, what is behind it.
        let _ = DwmSetWindowAttribute(hw, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
        // "Show desktop" and Win+Tab leave it alone.
        let _ = DwmSetWindowAttribute(hw, DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
        // It may cover a whole edge of the screen without counting as a full-screen program.
        let _ = SetPropW(hw, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
        Ok(id(hw))
    }
}
pub fn place(h: isize, x: i32, y: i32, w: i32, hh: i32) {
    unsafe {
        let _ = SetWindowPos(
            hwnd(h),
            Some(HWND_TOPMOST),
            x,
            y,
            w,
            hh,
            SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        );
    }
}
pub fn show(h: isize, on: bool) {
    unsafe {
        let _ = ShowWindow(hwnd(h), if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
}
/// Give a menu the keyboard, so that it closes when the user turns elsewhere.
pub fn focus(h: isize) {
    unsafe {
        let _ = ShowWindow(hwnd(h), SW_SHOW);
        let _ = SetForegroundWindow(hwnd(h));
    }
}
pub fn destroy(h: isize) {
    unsafe {
        let _ = DestroyWindow(hwnd(h));
    }
}
/// The primary screen in pixels, and how many pixels one unit of the interface is.
pub fn screen() -> (i32, i32, f32) {
    unsafe {
        (
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN),
            GetDpiForSystem() as f32 / 96.0,
        )
    }
}
/// Ask the copy that is running to leave. Returns whether there was one.
pub fn ask_to_quit() -> bool {
    unsafe {
        FindWindowW(HOST, None)
            .and_then(|h| PostMessageW(Some(h), quit_message(), WPARAM(0), LPARAM(0)))
            .is_ok()
    }
}
