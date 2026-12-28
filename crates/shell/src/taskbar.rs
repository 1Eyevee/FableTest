//! The Windows taskbar: hiding it, keeping room on the screen for our bar and dock, and above all
//! putting everything back. What it was like is written to a file before anything is touched.
use crate::win::hwnd;
use glass_core::taskbar::Was;
use std::path::Path;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn data() -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        ..Default::default()
    }
}

/// Every taskbar window: the main one, and one for each further screen.
fn bars() -> Vec<HWND> {
    let mut v = vec![];
    unsafe {
        v.extend(FindWindowW(w!("Shell_TrayWnd"), None).ok());
        let mut after = None;
        while let Ok(h) = FindWindowExW(None, after, w!("Shell_SecondaryTrayWnd"), None) {
            v.push(h);
            after = Some(h);
        }
    }
    v
}
fn set_autohide(on: bool) {
    let mut d = data();
    d.hWnd = bars().first().copied().unwrap_or_default();
    // 2 is "always on top", the state of an ordinary taskbar.
    d.lParam = LPARAM(if on { ABS_AUTOHIDE as isize } else { 2 });
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut d) };
}
fn show(on: bool) {
    for h in bars() {
        unsafe {
            let _ = ShowWindow(h, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }
}

/// Hide the taskbar. `note` is the file that says how to put it back.
pub fn hide(note: &Path) {
    if !note.exists() {
        let was = Was {
            autohide: unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data()) } & ABS_AUTOHIDE as usize
                != 0,
        };
        // Without the note nothing is hidden: there would be no way to know how to undo it.
        if std::fs::write(note, was.to_text()).is_err() {
            return;
        }
    }
    // A taskbar that hides by itself gives its strip of the screen back to the windows.
    set_autohide(true);
    show(false);
}
/// Explorer shows its taskbar again now and then; hide it again.
pub fn keep_hidden(note: &Path) {
    if note.exists() {
        show(false);
    }
}
/// Put the taskbar back as it was. Does nothing if it was never hidden.
pub fn restore(note: &Path) {
    let Ok(text) = std::fs::read_to_string(note) else {
        return;
    };
    set_autohide(Was::parse(&text).autohide);
    show(true);
    let _ = std::fs::remove_file(note);
}

/// A strip along the top or the bottom of the primary screen that maximised windows stay out of.
pub struct Strip(isize);

impl Strip {
    /// `owner` is one of our windows; `height` is in pixels.
    pub fn new(owner: isize, bottom: bool, height: i32) -> Strip {
        let mut d = data();
        d.hWnd = hwnd(owner);
        unsafe {
            SHAppBarMessage(ABM_NEW, &mut d);
            let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            d.uEdge = if bottom { ABE_BOTTOM } else { ABE_TOP };
            d.rc = if bottom {
                RECT {
                    left: 0,
                    top: h - height,
                    right: w,
                    bottom: h,
                }
            } else {
                RECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: height,
                }
            };
            SHAppBarMessage(ABM_SETPOS, &mut d);
        }
        Strip(owner)
    }
}
impl Drop for Strip {
    fn drop(&mut self) {
        let mut d = data();
        d.hWnd = hwnd(self.0);
        unsafe { SHAppBarMessage(ABM_REMOVE, &mut d) };
    }
}
