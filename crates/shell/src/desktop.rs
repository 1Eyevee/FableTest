//! The desktop sheet: our own wallpaper, and the files of the Windows desktop shown our own way.
use crate::gfx::Color;
use glass_core::desktop::File;
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The files of the desktop: the ones of this user and the ones everyone shares.
pub fn files() -> Vec<File> {
    let mut v = vec![];
    for root in dirs() {
        let Ok(rd) = std::fs::read_dir(root) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            // desktop.ini is the folder's own settings, not a file to show.
            if p
                .file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("desktop.ini"))
            {
                continue;
            }
            v.push(File {
                name: shown(&p),
                path: p.to_string_lossy().into_owned(),
                dir: p.is_dir(),
            });
        }
    }
    glass_core::desktop::sorted(v)
}

/// The two Desktop folders: everyone's, and this user's.
fn dirs() -> Vec<PathBuf> {
    let mut v = vec![];
    for env in ["PUBLIC", "USERPROFILE"] {
        if let Ok(d) = std::env::var(env) {
            v.push(Path::new(&d).join("Desktop"));
        }
    }
    v
}

/// The name a file is shown by: its file name, and a shortcut without its `.lnk` ending.
fn shown(p: &Path) -> String {
    let name = p
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    match p.extension() {
        Some(e) if e.to_string_lossy().eq_ignore_ascii_case("lnk") => p
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or(name),
        _ => name,
    }
}

/// The painted wallpapers, by name. Anything unknown falls back to the first.
pub fn wallpaper(name: &str) -> (Color, Color) {
    match name.to_ascii_lowercase().trim() {
        "dusk" => (Color(0.16, 0.09, 0.14, 1.0), Color(0.44, 0.21, 0.22, 1.0)),
        "moss" => (Color(0.06, 0.12, 0.09, 1.0), Color(0.20, 0.34, 0.24, 1.0)),
        // "aurora", and whatever the name was not.
        _ => (Color(0.05, 0.08, 0.18, 1.0), Color(0.27, 0.16, 0.37, 1.0)),
    }
}

/// Put the real Windows desktop below us. Our sheet covers the screen, so Explorer's wallpaper
/// and icons must not sit on top of it. This touches nothing but their order, which Explorer
/// puts back whenever it restarts — and so do we, on the message that says it did.
pub fn under_real_desktop(sheet: isize) {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let mut class = [0u16; 32];
        let n = GetClassNameW(h, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        if (class == "Progman" || class == "WorkerW") && crate::win::id(h) != l.0 as isize {
            let _ = SetWindowPos(
                h,
                Some(HWND_BOTTOM),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
        BOOL(1)
    }
    unsafe {
        let _ = EnumWindows(
            Some(each),
            LPARAM(sheet as isize),
        );
    }
}