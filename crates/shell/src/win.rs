//! Windows and their messages. A window procedure only writes down what happened; the program
//! reads the list afterwards, so nothing is called back in the middle of something else.
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, waveOutGetNumDevs, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDIO_VOLUME_NOTIFICATION_DATA,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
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
    /// The left button went down a second time in the same place.
    Dbl(isize, i32, i32),
    /// A character of text typed into a window that takes the keyboard.
    Char(isize, u16),
    Key(isize, u16),
    /// The Windows key was tapped by itself: search opens instead of the Windows Start menu.
    WinKey,
    /// Alt+Tab was pressed: the app switcher opens instead of Windows' own.
    AltTab,
    /// The launcher was asked for, from the dock or from `glass --launcher`.
    Launcher,
    /// The control panel was asked for, from the bar or from `glass --controls`.
    Controls,
    /// A notification was asked for, from `glass --notify`.
    Notify,
    /// The sign-in gate was asked for: the menu's Lock, Win+L, or `glass --lock`.
    Gate,
    /// The settings window was asked for: the menu's Settings… or `glass --settings`.
    Settings,
    /// The session was unlocked after a real lock; the gate covers it again.
    SessionUnlock,
    /// The volume of the default playback endpoint changed: the level, 0 to 100,
    /// and whether the endpoint is muted.
    Volume(u8, bool),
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
    static IDS: Cell<[u32; 11]> = const { Cell::new([0; 11]) };
}

/// The window the keyboard hook tells, and the message it is sent; set before the thread starts.
static HOOKED: AtomicIsize = AtomicIsize::new(0);
static HOOK_MSG: AtomicU32 = AtomicU32::new(0);
static HOOK_MSG2: AtomicU32 = AtomicU32::new(0);
static HOOK_MSG3: AtomicU32 = AtomicU32::new(0);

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
    let [shell, explorer, quit, winkey, launcher, controls, notify, alttab, volume, gate, settings] =
        IDS.get();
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
        WM_LBUTTONDOWN => push(Ev::Down(me, false, x, y)),
        WM_LBUTTONDBLCLK => push(Ev::Dbl(me, x, y)),
        WM_RBUTTONDOWN => push(Ev::Down(me, true, x, y)),
        WM_KEYDOWN => push(Ev::Key(me, w.0 as u16)),
        WM_CHAR => push(Ev::Char(me, w.0 as u16)),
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
        // The session was unlocked after a real lock (CAD, the Windows lock
        // screen, a resume): the gate covers the session again. A lock event
        // needs nothing: the real lock screen covers everything until the
        // unlock comes and raises the gate.
        WM_WTSSESSION_CHANGE if w.0 as u32 == WTS_SESSION_UNLOCK => push(Ev::SessionUnlock),
        _ if m == shell && shell != 0 => push(Ev::Shell),
        _ if m == explorer && explorer != 0 => push(Ev::Explorer),
        _ if m == quit && quit != 0 => push(Ev::Quit),
        _ if m == winkey && winkey != 0 => push(Ev::WinKey),
        _ if m == alttab && alttab != 0 => push(Ev::AltTab),
        _ if m == launcher && launcher != 0 => push(Ev::Launcher),
        _ if m == controls && controls != 0 => push(Ev::Controls),
        _ if m == notify && notify != 0 => push(Ev::Notify),
        _ if m == gate && gate != 0 => push(Ev::Gate),
        _ if m == settings && settings != 0 => push(Ev::Settings),
        _ if m == volume && volume != 0 => push(Ev::Volume(w.0 as u8, l.0 != 0)),
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

const CLASS: PCWSTR = w!("GlassWindow");
const HOST: PCWSTR = w!("GlassWindowHost");
const HOTKEY: i32 = 1;

fn quit_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("GlassWindowQuit")) }
}
fn winkey_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("GlassWindowWinKey")) }
}
fn alttab_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("GlassWindowAltTab")) }
}
fn launcher_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("GlassWindowOpenLauncher")) }
}
fn controls_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("GlassWindowOpenControls")) }
}
fn notify_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("GlassWindowNotify")) }
}
fn gate_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("GlassWindowGate")) }
}
fn settings_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("GlassWindowOpenSettings")) }
}
fn volume_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("GlassWindowVolume")) }
}

pub fn register() -> Result<()> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        IDS.set([
            RegisterWindowMessageW(w!("SHELLHOOK")),
            RegisterWindowMessageW(w!("TaskbarCreated")),
            quit_message(),
            winkey_message(),
            launcher_message(),
            controls_message(),
            notify_message(),
            alttab_message(),
            volume_message(),
            gate_message(),
            settings_message(),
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
        // The session's lock and unlock: the gate covers the session again
        // after a real unlock. The registration dies with the window.
        let _ = WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION);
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
/// A window for the desktop sheet: it covers the screen from below every other window and is
/// never activated. Like the glass it has no picture of its own: the compositor draws into it.
pub fn sheet(x: i32, y: i32, w: i32, h: i32) -> Result<isize> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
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
        // "Show desktop" and Win+Tab leave it alone, as they do the glass.
        let _ = DwmSetWindowAttribute(hw, DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
        let _ = SetPropW(hw, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
        Ok(id(hw))
    }
}
/// Send a window to the very bottom of the z-order.
pub fn bottom(h: isize) {
    unsafe {
        let _ = SetWindowPos(
            hwnd(h),
            Some(HWND_BOTTOM),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        );
    }
}
/// Move a window without touching the top-most band, and without giving it the keyboard.
pub fn place_sheet(h: isize, x: i32, y: i32, w: i32, hh: i32) {
    unsafe {
        let _ = SetWindowPos(
            hwnd(h),
            Some(HWND_NOTOPMOST),
            x,
            y,
            w,
            hh,
            SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        );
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
    notify(quit_message())
}
/// Ask the running copy to open search. The Windows key does the same.
pub fn ask_search() -> bool {
    notify(winkey_message())
}
/// Ask the running copy to open the launcher.
pub fn ask_launcher() -> bool {
    notify(launcher_message())
}
/// Ask the running copy to open the control panel.
pub fn ask_controls() -> bool {
    notify(controls_message())
}
/// Ask the running copy to post a notification. The title and body travel in
/// the file the caller left in `app::dir()`; this only sends the signal.
pub fn ask_notify() -> bool {
    notify(notify_message())
}
/// Ask the running copy to raise the sign-in gate.
pub fn ask_gate() -> bool {
    notify(gate_message())
}
/// Ask the running copy to open the settings window.
pub fn ask_settings() -> bool {
    notify(settings_message())
}
/// Whether the desktop's host window is up. The gate watches this: when the
/// desktop is gone for good — the hatch, a quit, or a guard that gave up — the
/// cover should lift with it.
pub fn host_present() -> bool {
    unsafe { FindWindowW(HOST, None) }.is_ok()
}
fn notify(msg: u32) -> bool {
    // The running copy may still be starting up: its host window appears a moment
    // after the process does, and a command posted before that is lost. Look for
    // the window a few times before giving up, so `--quit` sent just after a start
    // (or after the guard restarts a crashed copy) still gets through.
    for _ in 0..20 {
        unsafe {
            if let Ok(h) = FindWindowW(HOST, None) {
                return PostMessageW(Some(h), msg, WPARAM(0), LPARAM(0)).is_ok();
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

/// A thread of its own that watches the keyboard: the Windows key tapped by itself opens search
/// instead of the Windows Start menu, and Win+L raises the glass gate instead of Windows' lock
/// screen. Every other key, and the Windows key held with another one (Win+E and the rest),
/// passes through untouched. `host` hears about the tap.
pub fn hook(host: isize) -> Result<()> {
    HOOKED.store(host, Ordering::SeqCst);
    HOOK_MSG.store(winkey_message(), Ordering::SeqCst);
    HOOK_MSG2.store(alttab_message(), Ordering::SeqCst);
    HOOK_MSG3.store(gate_message(), Ordering::SeqCst);
    std::thread::Builder::new()
        .name("keys".into())
        .spawn(keys)
        .map_err(|_| Error::from_thread())?;
    Ok(())
}

// The left and right Windows keys, and the keys that make a Windows shortcut of one.
const VK_LWIN: u32 = 0x5B;
const VK_RWIN: u32 = 0x5C;
const VK_CONTROL: i32 = 0x11;
const VK_SHIFT: i32 = 0x10;
const VK_MENU: i32 = 0x12;
const VK_TAB: u32 = 0x09;
/// The L of Win+L, the Glass lock.
const VK_L: u32 = 0x4C;

/// Whether a key event is the Glass lock: L pressed while the Windows key is
/// held by itself, with no Ctrl, Alt or Shift down. Pure, so the rule is
/// tested without a keyboard; the hook asks the state of the keys itself.
fn is_glass_lock(
    vk: u32,
    keydown: bool,
    win_held: bool,
    ctrl: bool,
    alt: bool,
    shift: bool,
) -> bool {
    keydown && vk == VK_L && win_held && !(ctrl || alt || shift)
}

fn keys() {
    let Ok(hi) = (unsafe { GetModuleHandleW(None) }) else {
        return;
    };
    // A low-level hook only works on a thread that reads messages.
    if unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), Some(hi.into()), 0) }.is_err() {
        return;
    }
    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {}
}

/// Whether the Windows key is down and we swallowed its press.
static HELD: AtomicBool = AtomicBool::new(false);
/// Whether Win+L is in flight: its repeats and its release are swallowed too,
/// so Windows never sees half of a combo it must not act on.
static LOCK_HELD: AtomicBool = AtomicBool::new(false);
/// Whether an Alt+Tab press is in flight: its Tab releases are swallowed too, and
/// Alt's release ends the sequence (it is let through, so Windows does not keep Alt down).
static TAB_HELD: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn keyboard(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if n < 0 {
        return unsafe { CallNextHookEx(None, n, w, l) };
    }
    let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
    if k.vkCode == VK_LWIN || k.vkCode == VK_RWIN {
        // Held with Ctrl, Alt or Shift it stays a Windows shortcut.
        let other = unsafe {
            GetAsyncKeyState(VK_CONTROL) < 0
                || GetAsyncKeyState(VK_SHIFT) < 0
                || GetAsyncKeyState(VK_MENU) < 0
        };
        if w.0 == WM_KEYDOWN as usize && !other {
            HELD.store(true, Ordering::SeqCst);
            unsafe {
                let _ = PostMessageW(
                    Some(hwnd(HOOKED.load(Ordering::SeqCst))),
                    HOOK_MSG.load(Ordering::SeqCst),
                    WPARAM(0),
                    LPARAM(0),
                );
            }
            // The Start menu must not open.
            return LRESULT(1);
        }
        if w.0 == WM_KEYUP as usize && HELD.swap(false, Ordering::SeqCst) {
            return LRESULT(1);
        }
    }
    if is_glass_lock(
        k.vkCode,
        w.0 == WM_KEYDOWN as usize,
        HELD.load(Ordering::SeqCst),
        unsafe { GetAsyncKeyState(VK_CONTROL) < 0 },
        unsafe { GetAsyncKeyState(VK_MENU) < 0 },
        unsafe { GetAsyncKeyState(VK_SHIFT) < 0 },
    ) {
        // Win+L shows the glass gate: the press is swallowed, never reaches
        // Windows, and the running copy is told to raise the gate. Only the
        // first press tells; the repeats are swallowed as well.
        if !LOCK_HELD.swap(true, Ordering::SeqCst) {
            unsafe {
                let _ = PostMessageW(
                    Some(hwnd(HOOKED.load(Ordering::SeqCst))),
                    HOOK_MSG3.load(Ordering::SeqCst),
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
        return LRESULT(1);
    }
    if w.0 == WM_KEYUP as usize && k.vkCode == VK_L && LOCK_HELD.load(Ordering::SeqCst) {
        // The release of a swallowed Win+L, so Windows is left with no key down.
        LOCK_HELD.store(false, Ordering::SeqCst);
        return LRESULT(1);
    }
    if k.vkCode == VK_TAB {
        // Alt+Tab opens the app switcher. Ctrl+Alt+Tab and plain Tab pass through.
        let alt = unsafe { GetAsyncKeyState(VK_MENU) < 0 };
        let ctrl = unsafe { GetAsyncKeyState(VK_CONTROL) < 0 };
        if w.0 == WM_KEYDOWN as usize && alt && !ctrl {
            TAB_HELD.store(true, Ordering::SeqCst);
            unsafe {
                let _ = PostMessageW(
                    Some(hwnd(HOOKED.load(Ordering::SeqCst))),
                    HOOK_MSG2.load(Ordering::SeqCst),
                    WPARAM(0),
                    LPARAM(0),
                );
            }
            // Windows' own switcher must not open.
            return LRESULT(1);
        }
        if w.0 == WM_KEYUP as usize && TAB_HELD.load(Ordering::SeqCst) {
            return LRESULT(1);
        }
    }
    if w.0 == WM_KEYUP as usize && k.vkCode == VK_MENU as u32 {
        // Alt's release ends the Alt+Tab we swallowed, if one was in flight. Its
        // press was let through to Windows, so the release is let through too:
        // swallowing it would leave Alt stuck down, turning every later key into
        // Alt+key. Resetting is a no-op when no Alt+Tab was swallowed.
        TAB_HELD.store(false, Ordering::SeqCst);
    }
    unsafe { CallNextHookEx(None, n, w, l) }
}

// ---- Volume ----

/// The window the volume thread tells, and the message it is sent; set before the thread starts.
static VOL_HOST: AtomicIsize = AtomicIsize::new(0);
static VOL_MSG: AtomicU32 = AtomicU32::new(0);

/// A thread of its own that watches the volume of the default playback endpoint: when it
/// changes, the host hears about it and the pop-up is shown. The thread stays for the life
/// of the program, as the COM apartment and the registration live with it. This is a
/// courtesy, not a necessity: a machine with no sound hardware is skipped by a device
/// count before the audio stack is touched at all, and any other failure ends the watch
/// quietly, so the app runs on without it and the Err may be ignored.
pub fn volume(host: isize) -> Result<()> {
    VOL_HOST.store(host, Ordering::SeqCst);
    VOL_MSG.store(volume_message(), Ordering::SeqCst);
    std::thread::Builder::new()
        .name("volume".into())
        .spawn(volume_watch)
        .map_err(|_| Error::from_thread())?;
    Ok(())
}

/// Hears a volume change on the volume thread and tells the host window.
#[implement(IAudioEndpointVolumeCallback)]
struct VolumeNotify;

impl IAudioEndpointVolumeCallback_Impl for VolumeNotify_Impl {
    fn OnNotify(&self, pnotify: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        if pnotify.is_null() {
            return Ok(());
        }
        let data = unsafe { &*pnotify };
        let level = (data.fMasterVolume * 100.0).clamp(0.0, 100.0).round() as u8;
        unsafe {
            let _ = PostMessageW(
                Some(hwnd(VOL_HOST.load(Ordering::SeqCst))),
                VOL_MSG.load(Ordering::SeqCst),
                WPARAM(level as usize),
                LPARAM(data.bMuted.as_bool() as isize),
            );
        }
        Ok(())
    }
}

fn volume_watch() {
    // A machine with no sound hardware has nothing to watch, and its Core
    // Audio stack may be missing altogether: asking that stack for the
    // default endpoint can take the whole process down with an access
    // violation, before any crash file could be written. The old, simple
    // device count is asked first; it never touches the audio stack. Zero
    // devices ends the watch quietly and the app runs on without it.
    if unsafe { waveOutGetNumDevs() } == 0 {
        return;
    }
    // The callback is delivered on this thread's COM apartment.
    if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
        // No COM on this thread: nothing to watch, and nothing made to undo.
        return;
    }
    // A machine may have no default endpoint, or no volume interface, even
    // with sound hardware. Any of those ends the watch quietly and the app
    // runs on without it. The apartment was made here, so it is undone on
    // the way out.
    if volume_setup().is_err() {
        unsafe {
            CoUninitialize();
        }
    }
}

/// Finds the default playback endpoint and signs up for its volume changes,
/// then stays here: the registration lives as long as this thread does. Every
/// step can fail on a machine without sound; each failure ends this function
/// with an Err, and `volume_watch` undoes the apartment.
fn volume_setup() -> Result<()> {
    let enumerator = unsafe {
        CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)?
    };
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia)? };
    let endpoint = unsafe { device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)? };
    let notify: IAudioEndpointVolumeCallback = VolumeNotify.into();
    unsafe { endpoint.RegisterControlChangeNotify(&notify)? };
    // Stay here: the apartment and the registration live as long as this thread does.
    loop {
        std::thread::park();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_win_l_with_no_other_modifier_is_the_glass_lock() {
        // L pressed while Win is held by itself: the glass lock.
        assert!(is_glass_lock(VK_L, true, true, false, false, false));
        // A modifier makes it a Windows shortcut, as every held Win combo is.
        assert!(!is_glass_lock(VK_L, true, true, true, false, false));
        assert!(!is_glass_lock(VK_L, true, true, false, true, false));
        assert!(!is_glass_lock(VK_L, true, true, false, false, true));
        // Without the Windows key held, L is just L.
        assert!(!is_glass_lock(VK_L, true, false, false, false, false));
        // The release is not a press, and another key is not L.
        assert!(!is_glass_lock(VK_L, false, true, false, false, false));
        assert!(!is_glass_lock(VK_TAB, true, true, false, false, false));
    }
}
