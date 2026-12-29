//! Other programs: which windows are open, what they are called, their icons, and how to bring
//! them forward or start them.
use crate::gfx::Pixels;
use crate::win::{hwnd, id};
use glass_core::dock::Win;
use std::path::Path;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// The full path of the program a window belongs to.
pub fn exe_of(h: isize) -> Option<String> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd(h), Some(&mut pid));
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut buf, mut len) = ([0u16; 1024], 1024);
        let ok =
            QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
                .is_ok();
        let _ = CloseHandle(p);
        ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Is this a window a person would call "an open window"? The same test Alt+Tab applies.
fn listed(h: HWND) -> bool {
    unsafe {
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let mut cloaked = 0u32;
        // Windows on other virtual desktops and suspended Store apps exist but are "cloaked".
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        IsWindowVisible(h).as_bool()
            && GetWindow(h, GW_OWNER).is_err()
            && ex & WS_EX_TOOLWINDOW.0 == 0
            && cloaked == 0
            && GetWindowTextLengthW(h) > 0
    }
}

/// Every open window of other programs, oldest first.
pub fn windows() -> Vec<Win> {
    unsafe extern "system" fn each(h: HWND, out: LPARAM) -> BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<HWND>) };
        out.push(h);
        BOOL(1)
    }
    let mut all: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize));
    }
    let me = std::env::current_exe().unwrap_or_default();
    // Windows lists them front to back; the dock wants a steady order, so sort by the window's number.
    // shortcut: every Store app runs inside ApplicationFrameHost.exe and so shares one icon; tell them apart by their app id when the launcher needs it.
    let mut v: Vec<Win> = all
        .into_iter()
        .filter(|h| listed(*h))
        .filter_map(|h| {
            Some(Win {
                hwnd: id(h),
                exe: exe_of(id(h))?,
            })
        })
        .filter(|w| Path::new(&w.exe) != me)
        .collect();
    v.sort_by_key(|w| w.hwnd);
    v
}

pub fn foreground() -> isize {
    unsafe { id(GetForegroundWindow()) }
}

/// Does the window fill the whole primary screen, as a video or a game does?
pub fn fills_screen(h: isize) -> bool {
    unsafe {
        let mut r = RECT::default();
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd(h), &mut class) as usize;
        // The desktop itself also covers the screen.
        let desktop = matches!(
            String::from_utf16_lossy(&class[..n]).as_str(),
            "Progman" | "WorkerW"
        );
        let (w, hh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        h != 0
            && !desktop
            && GetWindowRect(hwnd(h), &mut r).is_ok()
            && r.left <= 0
            && r.top <= 0
            && r.right >= w
            && r.bottom >= hh
    }
}

/// What a program calls itself ("Notepad"), or else the name of its file.
pub fn name(exe: &str) -> String {
    let stem = || {
        Path::new(exe)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| exe.into())
    };
    if exe == BIN {
        return "Bin".into();
    }
    described(exe)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(stem)
}
/// The description a program carries in its file.
fn described(exe: &str) -> Option<String> {
    unsafe {
        let path = wide(exe);
        let size = GetFileVersionInfoSizeW(PCWSTR(path.as_ptr()), None);
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(PCWSTR(path.as_ptr()), None, size, data.as_mut_ptr() as _).ok()?;
        let (mut p, mut len) = (std::ptr::null_mut(), 0u32);
        // The descriptions are filed by language; take the first one there is.
        VerQueryValueW(
            data.as_ptr() as _,
            w!("\\VarFileInfo\\Translation"),
            &mut p,
            &mut len,
        )
        .ok()
        .ok()?;
        if len < 4 {
            return None;
        }
        let lang = std::slice::from_raw_parts(p as *const u16, 2);
        let key = wide(&format!(
            "\\StringFileInfo\\{:04x}{:04x}\\FileDescription",
            lang[0], lang[1]
        ));
        VerQueryValueW(data.as_ptr() as _, PCWSTR(key.as_ptr()), &mut p, &mut len)
            .ok()
            .ok()?;
        // `len` counts bytes, and the string is UTF-16: two bytes a character.
        // Reading `len` characters instead would reach twice as far as the string.
        let text = std::slice::from_raw_parts(p as *const u16, (len / 2) as usize);
        Some(
            String::from_utf16_lossy(text)
                .trim_end_matches('\0')
                .to_string(),
        )
    }
}

/// The Recycle Bin, as the shell names it. It sits at the end of the dock.
pub const BIN: &str = "shell:RecycleBinFolder";

/// Every app the Start menu knows: the full paths of its shortcuts, in a steady order.
pub fn start_menu() -> Vec<String> {
    let mut roots = vec![];
    for env in ["APPDATA", "PROGRAMDATA"] {
        if let Ok(d) = std::env::var(env) {
            roots.push(Path::new(&d).join(r"Microsoft\Windows\Start Menu\Programs"));
        }
    }
    let mut out = vec![];
    for root in &roots {
        walk(root, &mut out);
    }
    out.sort();
    out
}
fn walk(dir: &Path, out: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut deeper = vec![];
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            deeper.push(p);
        } else if p
            .extension()
            .is_some_and(|x| x.to_string_lossy().eq_ignore_ascii_case("lnk"))
        {
            out.push(p.to_string_lossy().into_owned());
        }
    }
    for d in deeper {
        walk(&d, out);
    }
}

/// The name a shortcut is shown by: its file name without the `.lnk` ending.
pub fn shown(path: &str) -> String {
    let p = Path::new(path);
    p.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.into())
}

/// The icon of a file or a shell place, `size` pixels square.
pub fn icon(path: &str, size: i32) -> Option<Pixels> {
    unsafe {
        let item: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None).ok()?;
        let bmp = item
            .GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY)
            .ok()?;
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; (size * size * 4) as usize];
        let dc = GetDC(None);
        // A negative height above asks for the rows from the top.
        let rows = GetDIBits(
            dc,
            bmp,
            0,
            size as u32,
            Some(bgra.as_mut_ptr() as _),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        let _ = DeleteObject(bmp.into());
        (rows == size).then_some(Pixels {
            w: size as u32,
            h: size as u32,
            bgra,
        })
    }
}

/// Start a program, or open a file or a shell place.
pub fn launch(path: &str) {
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide(path).as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}
pub fn activate(h: isize) {
    unsafe {
        if IsIconic(hwnd(h)).as_bool() {
            let _ = ShowWindow(hwnd(h), SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd(h));
    }
}
pub fn minimize(h: isize) {
    unsafe {
        // Posted, so a program that hangs cannot take the dock with it.
        let _ = PostMessageW(
            Some(hwnd(h)),
            WM_SYSCOMMAND,
            WPARAM(SC_MINIMIZE as usize),
            LPARAM(0),
        );
    }
}
pub fn close(h: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}
