//! Glass Window: a liquid glass desktop on top of Windows 11.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod apps;
mod auth;
mod desktop;
mod gfx;
mod glass;
mod search;
mod signin;
mod taskbar;
mod win;

use glass_core::guard;
use std::os::windows::process::CommandExt;
use std::time::Instant;
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Console::{
    AttachConsole, GetConsoleMode, GetStdHandle, SetConsoleMode, ATTACH_PARENT_PROCESS,
    CONSOLE_MODE, ENABLE_ECHO_INPUT, STD_INPUT_HANDLE,
};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

const HELP: &str = "glass [option]
  (nothing)   start Glass Window in place of the Windows taskbar
  --try       start beside the Windows taskbar: nothing is hidden
  --quit      end the running copy and bring Windows back
  --restore   bring the Windows taskbar back, whatever happened
  --search    open the search field of the running copy
  --launcher  open the launcher of the running copy
  --controls  open the control panel of the running copy
  --gate      raise the sign-in gate as its own window
  --lock      ask the running copy to show the sign-in gate
  --notify    post a notification banner (title body)
  --set-credential  ask for a new Glass password (typed twice)
  --credential-status  say whether a Glass password is set (0 = set, 1 = not)
  --auth-check  check a typed password against the stored one (0 = matches)
  --version

The Windows key opens search. Ctrl+Alt+Shift+W brings Windows back at any time.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map_or("", |s| s.as_str());
    let number = |i: usize| arg(i).parse::<u32>().unwrap_or(0);
    unsafe {
        // A program without a console can still answer in the one it was started from.
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    match arg(0) {
        "" => run(false, 0),
        "--try" => run(true, 0),
        // How the guard starts it again after a crash, with the number of quick crashes so far.
        "--strikes" => run(false, number(1)),
        "--guard" => watch(number(1), number(2)),
        "--quit" => {
            win::ask_to_quit();
        }
        "--search" => {
            win::ask_search();
        }
        "--launcher" => {
            win::ask_launcher();
        }
        "--controls" => {
            win::ask_controls();
        }
        "--gate" => gate(),
        "--lock" => {
            win::ask_gate();
        }
        "--notify" => {
            let title = arg(1);
            let body = arg(2);
            // The message cannot ride the window message, so it is handed over
            // through a file: title on the first line, body from the second.
            let path = app::dir().join("notify.txt");
            let _ = std::fs::write(&path, format!("{title}\n{body}"));
            win::ask_notify();
        }
        "--set-credential" => set_credential(),
        "--credential-status" => std::process::exit(i32::from(!auth::has_credential())),
        "--auth-check" => auth_check(),
        "--restore" => taskbar::restore(&app::note()),
        "--version" => println!("{} {}", glass_core::APP, env!("CARGO_PKG_VERSION")),
        "--help" | "-h" | "/?" => println!("{HELP}"),
        other => {
            eprintln!("unknown option: {other}\n{HELP}");
            std::process::exit(2);
        }
    }
}

/// Start this program again with other options, cut loose from this copy.
/// The desktop raises the gate through it, as the guard starts it again.
pub(crate) fn spawn(args: &[String]) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    // 0x08: no console; 0x200: its own group, so that ending this copy's group leaves it alone.
    let _ = std::process::Command::new(exe)
        .args(args)
        .creation_flags(0x0000_0008 | 0x0000_0200)
        .spawn();
}

/// Raise the sign-in gate as its own program. It ends when the password is right
/// or stored, when Escape is pressed, or at once when sign-in is turned off.
fn gate() {
    if let Err(e) = signin::run() {
        eprintln!("the gate could not open: {e}");
        std::process::exit(1);
    }
}

/// Ask for a new Glass password twice and store it; the typing is never echoed.
fn set_credential() {
    let (first, second) = (secret(), secret());
    match (first, second) {
        (Some(a), Some(b)) if a == b && !a.is_empty() => {
            if let Err(e) = auth::set_credential(&a) {
                eprintln!("could not store the password: {e}");
                std::process::exit(1);
            }
            println!("the Glass password is set.");
        }
        _ => {
            eprintln!("the two passwords were not the same, or empty; nothing was stored.");
            std::process::exit(1);
        }
    }
}

/// Check a typed password against the stored Glass password; exit 0 when it matches.
fn auth_check() {
    let ok = secret().is_some_and(|p| auth::verify(&p).unwrap_or(false));
    std::process::exit(i32::from(!ok));
}

/// One line of input, with the console echo silenced while it is read; None when
/// the input ends, fails, or there is no console handle.
fn secret() -> Option<String> {
    let Ok(h) = (unsafe { GetStdHandle(STD_INPUT_HANDLE) }) else {
        return None;
    };
    let mut mode = CONSOLE_MODE(0);
    let console = unsafe { GetConsoleMode(h, &mut mode) }.is_ok();
    if console {
        let _ = unsafe { SetConsoleMode(h, mode & !ENABLE_ECHO_INPUT) };
    }
    let mut line = String::new();
    let got = std::io::stdin().read_line(&mut line).unwrap_or(0);
    if console {
        let _ = unsafe { SetConsoleMode(h, mode) };
    }
    if got == 0 {
        return None;
    }
    Some(line.trim_end_matches(['\r', '\n']).to_string())
}

/// How many times a copy asks for the single-instance mutex before it gives
/// up, and how long it waits between asks. A copy the guard starts again
/// after a crash can reach the mutex before the dying copy has let go of it,
/// and a silent exit there would spend the guard's restart for nothing; the
/// waits cover that release, which takes a moment at most. A live copy keeps
/// the mutex for good, so after the last ask this copy leaves as it always
/// has, and the count of quick crashes stays honest: a race is not a crash.
const SINGLE_INSTANCE_TRIES: u32 = 20;
const SINGLE_INSTANCE_WAIT: std::time::Duration = std::time::Duration::from_millis(100);

/// How long to wait before the ask that follows the failed ask numbered `n`,
/// counting from the first, which is asked at once. None after the last ask.
fn single_instance_wait(n: u32) -> Option<std::time::Duration> {
    (n + 1 < SINGLE_INSTANCE_TRIES).then_some(SINGLE_INSTANCE_WAIT)
}

/// The single-instance mutex, or None when another copy holds it and the
/// short wait has passed. The handle is kept for as long as this copy runs;
/// that is what holds the mutex.
fn single_instance() -> Option<HANDLE> {
    for n in 0..SINGLE_INSTANCE_TRIES {
        unsafe {
            if let Ok(h) = CreateMutexW(None, true, w!("GlassWindowSingle")) {
                if GetLastError() != ERROR_ALREADY_EXISTS {
                    return Some(h);
                }
            }
        }
        if let Some(w) = single_instance_wait(n) {
            std::thread::sleep(w);
        }
    }
    None
}

fn run(trial: bool, strikes: u32) {
    // Only one copy at a time. When the mutex is still held the copy waits a
    // short while and asks again, so that a copy the guard starts after a
    // crash does not leave silently on the dying copy's mutex.
    let Some(_lock) = single_instance() else {
        return;
    };
    if !trial {
        // A copy that did not end properly may have left the taskbar hidden.
        taskbar::restore(&app::note());
        spawn(&[
            "--guard".into(),
            std::process::id().to_string(),
            strikes.to_string(),
        ]);
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let _ = std::fs::write(
            app::dir().join("crash.txt"),
            format!("{} {}\n{p}\n", glass_core::APP, env!("CARGO_PKG_VERSION")),
        );
        before(p);
    }));
    if let Err(e) = app::run(trial) {
        let _ = std::fs::write(
            app::dir().join("crash.txt"),
            format!("{} {}\n{e}\n", glass_core::APP, env!("CARGO_PKG_VERSION")),
        );
        // The guard brings the taskbar back and decides whether to try again.
        std::process::exit(1);
    }
}

/// The guard: wait for the main copy to end, for whatever reason, and bring the taskbar back.
/// After a crash it starts the main copy again, unless it keeps crashing at once.
fn watch(pid: u32, strikes: u32) {
    let since = Instant::now();
    let mut code = 1;
    unsafe {
        if let Ok(p) = OpenProcess(
            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            false,
            pid,
        ) {
            WaitForSingleObject(p, INFINITE);
            let _ = GetExitCodeProcess(p, &mut code);
            let _ = CloseHandle(p);
        }
    }
    taskbar::restore(&app::note());
    let strikes = guard::strikes(strikes, since.elapsed().as_secs());
    if guard::restart(code, strikes) {
        spawn(&["--strikes".into(), strikes.to_string()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_asks_are_spaced_and_end() {
        // The first ask is at once; each failed ask is followed by a short
        // wait, and the last ask is followed by none, so the asks end.
        for n in 0..SINGLE_INSTANCE_TRIES - 1 {
            assert_eq!(single_instance_wait(n), Some(SINGLE_INSTANCE_WAIT));
        }
        assert_eq!(single_instance_wait(SINGLE_INSTANCE_TRIES - 1), None);
        assert_eq!(single_instance_wait(SINGLE_INSTANCE_TRIES), None);
    }

    #[test]
    fn the_wait_covers_the_release_without_dragging_on() {
        // The whole wait stays between one and two seconds: long enough for
        // a dying copy to let go of the mutex, short enough that a live copy
        // is not kept waiting long before this one leaves.
        let total: std::time::Duration = (0..SINGLE_INSTANCE_TRIES)
            .filter_map(single_instance_wait)
            .sum();
        assert!(total >= std::time::Duration::from_secs(1));
        assert!(total <= std::time::Duration::from_secs(2));
    }
}
