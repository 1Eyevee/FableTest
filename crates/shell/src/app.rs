//! The program: a menu bar along the top, a dock at the bottom, and the menus they open. One
//! thread waits for something to happen, changes what it knows, and repaints what that touches.
use crate::apps::{self, BIN};
use crate::autostart;
use crate::desktop;
use crate::gfx::{rect, Align, Color, Gfx, Pixels, Rect};
use crate::glass::{Glass, Sheet};
use crate::search::Act as Found;
use crate::search::{self, Hit};
use crate::signin;
use crate::taskbar::{self, Strip};
use crate::win::{self, Ev};
use glass_core::config::Config;
use glass_core::desktop::File;
use glass_core::dock::{self, Item, Slot};
use glass_core::guard::{HEALTHY, LIMIT};
use glass_core::settings::{self, Field, Kind};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use windows::core::Result;
use windows::Win32::System::Power::{GetSystemPowerStatus, SetSuspendState, SYSTEM_POWER_STATUS};
use windows::Win32::System::Shutdown::{
    ExitWindowsEx, LockWorkStation, EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::*;

// Sizes, in units of the interface (1/96 inch).
const BAR_H: f32 = 30.0;
/// Space between icons, and between the icons and the edge of the dock.
const GAP: f32 = 8.0;
const PAD: f32 = 9.0;
/// Space between the dock and the bottom of the screen.
const FLOAT: f32 = 8.0;
/// Room in the dock's window around the glass, for icons that grow and for the shadow.
const AIR: f32 = 30.0;
const ROW: f32 = 28.0;
const TEXT: Color = Color::WHITE;
/// The launcher's own place in the dock, where a program's path would be.
const LAUNCHER: &str = "glass:launcher";
/// One desktop icon's cell, and the icon inside it.
const CELL_W: f32 = 92.0;
const CELL_H: f32 = 92.0;
const DESK_ICON: f32 = 48.0;
/// Room around the desktop icons: below the bar, and above the dock.
const DESK_TOP: f32 = BAR_H + 14.0;
const DESK_SIDE: f32 = 14.0;
const DESK_BOTTOM: f32 = 104.0;
/// The launcher: icon, gaps, and the room at the top for its search field.
const LAUNCH_ICON: f32 = 64.0;
const LAUNCH_GAP: f32 = 26.0;
const LAUNCH_LABEL: f32 = 15.0;
const LAUNCH_TOP: f32 = 96.0;
/// The search field: its width, the field's height, one line of results, and the padding.
const FIND_W: f32 = 620.0;
const FIELD_H: f32 = 52.0;
const LINE_H: f32 = 42.0;
const FIND_PAD: f32 = 10.0;
/// The settings window: its glass, the room around it for the shadow, one row,
/// and the two buttons at the bottom.
const SET_W: f32 = 560.0;
const SET_H: f32 = 460.0;
const SET_EDGE: f32 = 18.0;
const SET_ROW: f32 = 52.0;
const SET_BTN_W: f32 = 120.0;
const SET_RESTART_W: f32 = 190.0;
const SET_BTN_H: f32 = 34.0;
/// The exit code the settings window leaves with when it asks the guard to
/// start the program again: any code but 0 restarts it (`guard::restart`), and
/// a dedicated one tells a settings restart apart from a crash, which ends 1.
const RESTART_CODE: i32 = 3;
/// How long a raised gate has to show itself before its absence counts as a
/// quick death: a gate that dies — or never lives — within this window of its
/// raise earns a strike. Five seconds is generous for a start that takes well
/// under a second; a machine slow enough to outlast it earns a single strike,
/// which the gate's next clean lift takes away again.
const GATE_QUICK_MS: u64 = 5_000;

/// Where the program keeps its files: `%LOCALAPPDATA%\GlassWindow`.
pub fn dir() -> PathBuf {
    let d = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("GlassWindow");
    let _ = std::fs::create_dir_all(&d);
    d
}
/// The note that exists while the Windows taskbar is hidden.
pub fn note() -> PathBuf {
    dir().join("taskbar.txt")
}
/// The marker that exists while the sign-in gate is up, like `note()` for the
/// taskbar. A gate that crashed or was killed leaves it behind, and the desktop
/// then starts a gate again, so the session stays covered.
pub fn gate_note() -> PathBuf {
    dir().join("gate.txt")
}
/// Whether a gate is due: its marker stands and no gate is alive. Pure, so the
/// rule is tested without Windows: a gate that is up is left alone, and a
/// marker without a gate — a crash, or a desktop the guard restarted — raises
/// one again.
fn gate_due(marker: bool, alive: bool) -> bool {
    marker && !alive
}

/// The baseline of the strike clock: one instant, taken the first time the
/// clock is asked. The clock counts from here on, and never from the wall —
/// a step of the system clock cannot move it.
static STRIKE_BASE: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// Milliseconds since the strike clock's baseline — a monotonic clock, so a
/// wall-clock step cannot misjudge the quick-death window. The gate's own
/// host watch keeps its own wall clock.
fn now_ms() -> u64 {
    STRIKE_BASE
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64
}

/// A gate the desktop raised: when the raise happened, and since when the gate
/// has been seen alive, `None` until a look first finds it up.
struct Raised {
    at: u64,
    alive_since: Option<u64>,
}

/// The desktop's strike counter for gates that die almost immediately, the
/// same shape as the guard's counter for the desktop itself
/// (`glass_core::guard`) — the same limits, the same give-up — though this
/// count starts from zero after a healthy life, where the guard's starts from
/// one: a raise whose gate dies within `GATE_QUICK_MS` of the raise — or never
/// lives to show itself — earns a strike, and `LIMIT` quick deaths in a row
/// make the once-a-second watch stop raising gates on its own. A gate that
/// lives past `HEALTHY` seconds, or that lifts cleanly — its marker gone with
/// no gate alive — resets the count, and a give-up never outlives its own
/// marker.
///
/// What the owner sees on a give-up: the marker the dead gate left standing is
/// kept, so the state stays inspectable and a manual `glass --gate` still
/// works; no new note is written, as the guard writes none when it gives up —
/// it quietly stops, and so does the watch. A raise the owner asks for (the
/// menu's Lock, `--lock`, Win+L) is never refused, and a healthy manual gate
/// re-arms the watch. The count lives in the desktop's memory: a desktop the
/// guard restarts starts the count fresh, while the guard's own counter, for
/// its part, counts a run that lived `HEALTHY` seconds as one.
#[derive(Default)]
struct GateStrikes {
    /// Quick deaths in a row; `LIMIT` or more means the watch gives up.
    strikes: u32,
    /// The gate being watched, from its raise until it ends or proves healthy.
    raised: Option<Raised>,
}

impl GateStrikes {
    /// Note that a gate was just raised, so its life and death can be counted.
    /// A gate already being watched is not pushed aside: the watch raises one
    /// gate at a time, and a raise asked for by hand lands on the same beat.
    fn note_raise(&mut self, now: u64) {
        if self.raised.is_none() {
            self.raised = Some(Raised {
                at: now,
                alive_since: None,
            });
        }
    }

    /// One look at the gate, at `now` milliseconds: whether its marker stands
    /// and whether a gate is alive, and whether the watch should raise one.
    /// The rule is pure, so it is tested without a window, a process, or a
    /// file. The raise the look asks for is noted with `note_raise` at once,
    /// so the raised gate is watched from its first second.
    fn step(&mut self, marker: bool, alive: bool, now: u64) -> bool {
        // A marker that is gone means the gate lifted cleanly or sign-in was
        // switched off: whatever stands the counter's purpose is over, the
        // count starts fresh, and a give-up never outlives its own marker.
        if !marker {
            self.strikes = 0;
            self.raised = None;
            return false;
        }
        if let Some(r) = &mut self.raised {
            if alive {
                // The gate is up and left alone. A life of `HEALTHY` seconds
                // proves it works: the count starts fresh, and the watch —
                // given up or not — is armed again.
                match r.alive_since {
                    Some(since) if now.saturating_sub(since) >= HEALTHY * 1000 => {
                        self.strikes = 0;
                        self.raised = None;
                    }
                    Some(_) => {}
                    None => r.alive_since = Some(now),
                }
                return false;
            }
            // The gate is gone and its marker stands. Never seen alive, it had
            // the quick window to show itself and did not: within the window
            // the verdict waits — it may yet be starting up — and once the
            // window has run, the raise earns a strike. Seen alive, it died
            // between the last look and this one: inside the window that is a
            // quick death; past it, the gate lived long enough and earns
            // nothing, and the count stands as it was for the next raise.
            let lived = now.saturating_sub(r.at);
            if r.alive_since.is_none() {
                if lived < GATE_QUICK_MS {
                    return false;
                }
                self.raised = None;
                self.strikes += 1;
                return false;
            }
            self.raised = None;
            if lived < GATE_QUICK_MS {
                self.strikes += 1;
            }
            return false;
        }
        // Nothing is being watched: the old rule, with the strikes' limit on
        // top — the marker stands, no gate lives, and the watch has not given
        // up. A gate the desktop did not raise is left to its own way out.
        gate_due(marker, alive) && self.strikes < LIMIT
    }
}
/// The notification payload that `glass --notify` left behind: the title on
/// the first line, the body from the second on. The file is gone afterwards.
fn notify_payload() -> (String, String) {
    let path = dir().join("notify.txt");
    let payload = std::fs::read_to_string(&path).ok().map(|text| {
        let mut lines = text.lines();
        let title = lines.next().unwrap_or_default().to_string();
        let body = lines.collect::<Vec<_>>().join("\n");
        (title, body)
    });
    let _ = std::fs::remove_file(&path);
    payload
        .filter(|(title, _)| !title.is_empty())
        .unwrap_or_else(|| {
            (
                "Test".to_string(),
                "This is a test notification.".to_string(),
            )
        })
}

/// Something a click can ask for.
#[derive(Clone, Debug)]
enum Act {
    Open(String),
    /// Open a file or a folder by its full path.
    Path(String),
    /// Put text on the clipboard, as a sum's answer.
    Copy(String),
    /// Search the web for a phrase.
    Web(String),
    Pin(String),
    Unpin(String),
    Close(String),
    Sleep,
    Restart,
    ShutDown,
    /// Show the glass gate: the cover over the already-unlocked session.
    Lock,
    /// Show the real Windows lock screen, `LockWorkStation()`.
    LockReal,
    SignOut,
    /// Open the settings window: the menu's Settings… row or `glass --settings`.
    Settings,
    Quit,
}

/// Put the PC to sleep. The menu's Sleep line and the gate's first power button
/// both use this, so there is one way to sleep.
pub fn sleep() {
    unsafe {
        SetSuspendState(false, false, false);
    }
}
/// Restart Windows. The menu's Restart line and the gate's second power button.
pub fn restart() {
    quiet("shutdown.exe", "/r /t 0");
}
/// Shut Windows down. The menu's Shut Down line and the gate's third power button.
pub fn shutdown() {
    quiet("shutdown.exe", "/s /t 0");
}
/// Start a program without a console window flashing up.
fn quiet(exe: &str, arg: &str) {
    let _ = std::process::Command::new(exe)
        .args(arg.split(' '))
        .creation_flags(0x0800_0000)
        .spawn();
}

/// An open menu: lines to click, and `None` for a dividing line.
struct Menu {
    glass: Glass,
    rows: Vec<Option<(String, Act)>>,
    hover: Option<usize>,
}

/// The desktop sheet, and what stands on it.
struct Desk {
    sheet: Sheet,
    files: Vec<File>,
    /// The path of the selected file, if one is.
    sel: Option<String>,
}

/// The launcher while it is open: every app of the Start menu, and the ones the query keeps.
struct Launch {
    glass: Glass,
    paths: Vec<String>,
    names: Vec<String>,
    /// What has been typed in its field.
    query: String,
    /// The places in the grid, as indexes into `paths` and `names`.
    shown: Vec<usize>,
}

/// The search field while it is open.
struct Find {
    glass: Glass,
    query: String,
    hits: Vec<Hit>,
    sel: usize,
}

/// The control panel while it is open: a dropdown from the menu bar.
struct Controls {
    glass: Glass,
}

/// The settings window while it is open: the rows of the config, the one the
/// keyboard and the painting stand on, and the edits so far as a config of
/// their own, saved as a whole.
struct Settings {
    glass: Glass,
    /// The edits so far: a copy of the config the rows edit.
    draft: Config,
    /// The row the keyboard stands on, an index into `settings::ROWS`.
    sel: usize,
    /// Whether glass starts with Windows: the Run key's state, read when the
    /// window opens and after every flip. It lives in the registry, not in the
    /// config, so it is never part of the draft.
    autostart: bool,
    /// A failure the note line shows — a write to the Run key that did not
    /// work. The window never ends on it; the next edit clears it.
    err: String,
}

/// The app switcher while it is open: a row of large app icons.
#[allow(dead_code)]
struct Switcher {
    glass: Glass,
    /// The apps to show, in the order they were opened.
    apps: Vec<String>,
    /// The one chosen so far.
    sel: usize,
}

/// A notification banner waiting to be shown or already shown.
#[allow(dead_code)]
struct Notice {
    glass: Glass,
    /// The headline text.
    title: String,
    /// The body text, if any.
    body: String,
    /// When it was posted, for ordering and fading.
    at: std::time::Instant,
}

/// The volume pop-up: a glass overlay that appears when volume changes.
struct VolumePopUp {
    glass: Glass,
    /// The volume level, 0 to 100.
    level: u8,
    /// Whether the endpoint is muted.
    muted: bool,
    /// When it was last shown or changed, for fading.
    at: std::time::Instant,
}

pub struct App {
    gfx: Gfx,
    cfg: Config,
    /// Beside the Windows taskbar, hiding nothing.
    trial: bool,
    bar: Glass,
    dock: Glass,
    menu: Option<Menu>,
    /// The parts of the screen kept free of maximised windows.
    strips: Vec<Strip>,
    items: Vec<Item>,
    /// The window in front that is not one of ours.
    front: isize,
    title: String,
    clock: String,
    /// Where the pointer is over the dock, from the middle of its window.
    pointer: Option<f32>,
    icons: HashMap<String, Option<Pixels>>,
    /// A video or a game has the whole screen, so the bar and the dock are away.
    away: bool,
    /// Our desktop sheet, when we are in charge of the screen.
    desk: Option<Desk>,
    /// The launcher, while it is open.
    launch: Option<Launch>,
    /// The search field, while it is open.
    find: Option<Find>,
    /// The control panel, while it is open.
    controls: Option<Controls>,
    /// The settings window, while it is open.
    settings: Option<Settings>,
    /// The app switcher, while it is open.
    switcher: Option<Switcher>,
    /// Notification banners, newest last.
    notices: Vec<Notice>,
    /// The volume pop-up, if it is showing.
    volume: Option<VolumePopUp>,
    /// The gate strikes: gates that die almost at once after a raise, and the
    /// watch's patience with them. See `GateStrikes`.
    gates: GateStrikes,
}

fn clock() -> String {
    let t = unsafe { GetLocalTime() };
    glass_core::time::menu_clock(
        t.wDayOfWeek as u32,
        t.wDay as u32,
        t.wMonth as u32,
        t.wHour as u32,
        t.wMinute as u32,
    )
}
/// The charge in percent, on a PC that has a battery.
fn battery() -> Option<u8> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    (s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100).then_some(s.BatteryLifePercent)
}

impl App {
    pub fn new(trial: bool) -> Result<App> {
        let gfx = Gfx::new()?;
        let file = dir().join("config.toml");
        let cfg = Config::parse(&std::fs::read_to_string(&file).unwrap_or_default());
        if !file.exists() {
            let _ = std::fs::write(&file, cfg.to_text());
        }
        // Auto sign-in means the session was never locked, so Windows never
        // raises the gate by itself: the marker stands while the desktop is
        // up, and the once-a-second watch raises the gate within a second —
        // the cover stands over every desktop start, guard restarts included.
        // A trial run beside the taskbar leaves it alone, and the gate takes
        // the marker over, with its own pid, when it starts.
        if !trial && cfg.signin.enabled && !signin::alive() {
            let _ = std::fs::write(gate_note(), "");
        }
        let (w, h, k) = win::screen();
        let bar = Glass::new(
            &gfx,
            (0, 0, w, (BAR_H * k).round() as i32),
            k,
            false,
            cfg.live_glass,
        )?;
        let dock = Glass::new(&gfx, (0, 0, 1, 1), k, false, cfg.live_glass)?;
        // In charge of the screen: a sheet of our own below everything, with the desktop files
        // on it. In a trial the real desktop stays as it is.
        let desk = if trial {
            None
        } else {
            let sheet = Sheet::new(&gfx, (0, 0, w, h), k)?;
            win::bottom(sheet.hwnd);
            desktop::under_real_desktop(sheet.hwnd);
            Some(Desk {
                sheet,
                files: desktop::files(),
                sel: None,
            })
        };
        let mut app = App {
            gfx,
            cfg,
            trial,
            bar,
            dock,
            menu: None,
            strips: vec![],
            items: vec![],
            front: 0,
            title: String::new(),
            clock: clock(),
            pointer: None,
            icons: HashMap::new(),
            away: false,
            desk,
            launch: None,
            find: None,
            controls: None,
            settings: None,
            switcher: None,
            notices: vec![],
            volume: None,
            gates: GateStrikes::default(),
        };
        app.bar.shape(
            &app.gfx,
            rect(-1.0, -1.0, w as f32 / k + 2.0, BAR_H + 1.0),
            0.0,
        )?;
        app.look()?;
        app.take_screen();
        win::show(app.bar.hwnd, true);
        win::show(app.dock.hwnd, true);
        if app.desk.is_some() {
            let (top, bottom) = desktop::wallpaper(&app.cfg.wallpaper);
            app.desk
                .as_ref()
                .unwrap()
                .sheet
                .wallpaper(&app.gfx, top, bottom)?;
            app.paint_desk()?;
            win::show(app.desk.as_ref().unwrap().sheet.hwnd, true);
        }
        Ok(app)
    }

    /// Hide the taskbar and keep room for the bar and the dock.
    fn take_screen(&mut self) {
        if self.trial {
            return;
        }
        taskbar::hide(&note());
        let k = self.bar.scale;
        self.strips.clear();
        self.strips = vec![
            Strip::new(self.bar.hwnd, false, (BAR_H * k).round() as i32),
            Strip::new(
                self.dock.hwnd,
                true,
                ((FLOAT + self.plate_h() + 4.0) * k).round() as i32,
            ),
        ];
    }

    fn plate_h(&self) -> f32 {
        self.cfg.dock.icon + PAD + 13.0
    }
    fn ours(&self, h: isize) -> bool {
        h == self.bar.hwnd
            || h == self.dock.hwnd
            || self.desk.as_ref().is_some_and(|d| d.sheet.hwnd == h)
            || self.launch.as_ref().is_some_and(|l| l.glass.hwnd == h)
            || self.find.as_ref().is_some_and(|f| f.glass.hwnd == h)
            || self.controls.as_ref().is_some_and(|c| c.glass.hwnd == h)
            || self.settings.as_ref().is_some_and(|s| s.glass.hwnd == h)
            || self.switcher.as_ref().is_some_and(|s| s.glass.hwnd == h)
            || self.volume.as_ref().is_some_and(|v| v.glass.hwnd == h)
            || self.notices.iter().any(|n| n.glass.hwnd == h)
            || self.menu.as_ref().is_some_and(|m| m.glass.hwnd == h)
    }

    /// Look at the other programs again, and repaint what changed.
    fn look(&mut self) -> Result<()> {
        let mut items = dock::items(&self.cfg.dock.pins, &apps::windows());
        items.insert(
            0,
            Item {
                exe: LAUNCHER.into(),
                pinned: true,
                windows: vec![],
            },
        );
        items.push(Item {
            exe: BIN.into(),
            pinned: true,
            windows: vec![],
        });
        let f = apps::foreground();
        if f != 0 && !self.ours(f) {
            self.front = f;
        }
        let away = apps::fills_screen(self.front);
        if away != self.away {
            self.away = away;
            win::show(self.bar.hwnd, !away);
            win::show(self.dock.hwnd, !away);
        }
        // With nothing in front, the bar carries the name of the system, as a Mac says "Finder".
        let title = apps::exe_of(self.front)
            .filter(|e| {
                !e.to_lowercase().ends_with("explorer.exe")
                    || items.iter().any(|i| i.windows.contains(&self.front))
            })
            .map_or(self.cfg.name.clone(), |e| apps::name(&e));
        let now = clock();
        if title != self.title || now != self.clock || self.items.is_empty() {
            (self.title, self.clock) = (title, now);
            self.paint_bar()?;
        }
        if items != self.items {
            self.items = items;
            self.place_dock()?;
        }
        Ok(())
    }

    fn paint_bar(&self) -> Result<()> {
        let (w, _) = self.bar.size();
        let (g, right) = (
            &self.gfx,
            format!(
                "{}{} ⚙",
                battery().map_or(String::new(), |b| format!("{b}%  ")),
                self.clock
            ),
        );
        self.bar.paint(g, |p| {
            p.text(
                "◆",
                rect(0.0, 0.0, 42.0, BAR_H),
                13.0,
                400,
                TEXT,
                Align::Center,
            );
            p.text(
                &self.title,
                rect(42.0, 0.0, w / 2.0, BAR_H),
                13.0,
                700,
                TEXT,
                Align::Left,
            );
            p.text(
                &right,
                rect(w / 2.0, 0.0, w / 2.0 - 14.0, BAR_H),
                13.0,
                500,
                TEXT,
                Align::Right,
            );
        })
    }

    /// Size the dock's window for the icons it holds, then paint it.
    fn place_dock(&mut self) -> Result<()> {
        let (sw, sh, k) = win::screen();
        let w = dock::widest(self.items.len(), self.cfg.dock.icon, GAP) + 2.0 * (PAD + AIR);
        let h = AIR + self.plate_h() + FLOAT;
        // In a trial the Windows taskbar is still there, below the dock.
        let lift = if self.trial { 56.0 } else { 0.0 };
        let (pw, ph) = ((w * k).round() as i32, (h * k).round() as i32);
        self.dock
            .place(((sw - pw) / 2, sh - ph - (lift * k) as i32, pw, ph))?;
        self.paint_dock()
    }
    /// Where each icon is in the dock's window right now.
    fn slots(&self) -> Vec<Slot> {
        dock::slots(
            self.items.len(),
            self.cfg.dock.icon,
            GAP,
            self.pointer.filter(|_| self.cfg.dock.magnify),
        )
    }
    fn icon_rect(&self, s: &Slot) -> Rect {
        let (w, _) = self.dock.size();
        // Icons stand on one line and grow upwards from it.
        rect(
            w / 2.0 + s.x,
            AIR + PAD + self.cfg.dock.icon - s.size,
            s.size,
            s.size,
        )
    }
    fn paint_dock(&mut self) -> Result<()> {
        let slots = self.slots();
        let (Some(first), Some(last)) = (slots.first(), slots.last()) else {
            return Ok(());
        };
        let (w, _) = self.dock.size();
        let plate = rect(
            w / 2.0 + first.x - PAD,
            AIR,
            last.x + last.size - first.x + 2.0 * PAD,
            self.plate_h(),
        );
        self.dock.shape(&self.gfx, plate, 22.0)?;
        for i in &self.items {
            // Large enough to stay sharp when it grows on a dense screen.
            self.icons
                .entry(i.exe.to_lowercase())
                .or_insert_with(|| apps::icon(&i.exe, 128));
        }
        let front = self.front;
        self.dock.paint(&self.gfx, |p| {
            for (i, s) in self.items.iter().zip(&slots) {
                let r = self.icon_rect(s);
                let key = i.exe.to_lowercase();
                if i.exe == LAUNCHER {
                    // Nine little squares: the launcher's own mark.
                    let side = s.size * 0.74;
                    let (x0, y0) = (r.x + (r.w - side) / 2.0, r.y + (r.h - side) / 2.0);
                    for gy in 0..3 {
                        for gx in 0..3 {
                            p.fill(
                                rect(
                                    x0 + gx as f32 * side / 3.0,
                                    y0 + gy as f32 * side / 3.0,
                                    side / 3.0 - 2.5,
                                    side / 3.0 - 2.5,
                                ),
                                2.0,
                                TEXT.alpha(0.92),
                            );
                        }
                    }
                } else {
                    match &self.icons[&key] {
                        Some(px) => p.image(&key, px, r, 1.0),
                        // A program without an icon gets its first letter.
                        None => {
                            p.fill(r.inset(3.0), 11.0, Color::WHITE.alpha(0.25));
                            p.text(
                                &apps::name(&i.exe)
                                    .chars()
                                    .take(1)
                                    .collect::<String>()
                                    .to_uppercase(),
                                r,
                                s.size * 0.45,
                                600,
                                TEXT,
                                Align::Center,
                            );
                        }
                    }
                }
                if i.exe == BIN {
                    // A fine line sets the bin apart from the apps.
                    p.fill(
                        rect(r.x - GAP / 2.0 - 0.5, plate.y + 12.0, 1.0, plate.h - 24.0),
                        0.5,
                        Color::WHITE.alpha(0.35),
                    );
                }
                if !i.windows.is_empty() {
                    // A dot under what is running; a wider one under the app in front.
                    let dot = if i.windows.contains(&front) {
                        12.0
                    } else {
                        4.0
                    };
                    p.fill(
                        rect(
                            r.x + r.w / 2.0 - dot / 2.0,
                            plate.y + plate.h - 8.0,
                            dot,
                            4.0,
                        ),
                        2.0,
                        TEXT.alpha(0.9),
                    );
                }
            }
        })
    }

    /// Open a menu with its top left corner at a point of the screen, in pixels. `up`: its bottom left instead.
    fn open_menu(
        &mut self,
        rows: Vec<Option<(String, Act)>>,
        x: i32,
        y: i32,
        up: bool,
    ) -> Result<()> {
        // Room around the glass for its shadow.
        const EDGE: f32 = 18.0;
        let k = self.bar.scale;
        let text = rows
            .iter()
            .flatten()
            .map(|r| self.gfx.measure(&r.0, 13.0, 400))
            .fold(120.0, f32::max);
        let (w, h) = (
            text + 44.0,
            rows.iter()
                .map(|r| if r.is_some() { ROW } else { 9.0 })
                .sum::<f32>()
                + 12.0,
        );
        let (pw, ph) = (((w + 2.0 * EDGE) * k) as i32, ((h + 2.0 * EDGE) * k) as i32);
        let (sw, _, _) = win::screen();
        let e = (EDGE * k) as i32;
        let at = (
            (x - e).clamp(0, (sw - pw).max(0)),
            if up { y - ph + e } else { y - e },
            pw,
            ph,
        );
        let glass = Glass::new(&self.gfx, at, k, true, self.cfg.live_glass)?;
        glass.shape(&self.gfx, rect(EDGE, EDGE, w, h), 12.0)?;
        self.menu = Some(Menu {
            glass,
            rows,
            hover: None,
        });
        self.paint_menu()?;
        win::focus(self.menu.as_ref().map_or(0, |m| m.glass.hwnd));
        Ok(())
    }
    /// The lines of the open menu, each with its place in the menu's window.
    fn menu_rows(m: &Menu) -> Vec<(usize, Rect)> {
        let (w, _) = m.glass.size();
        let mut y = 18.0 + 6.0;
        let mut out = vec![];
        for (i, r) in m.rows.iter().enumerate() {
            let h = if r.is_some() { ROW } else { 9.0 };
            if r.is_some() {
                out.push((i, rect(18.0 + 6.0, y, w - 36.0 - 12.0, h)));
            }
            y += h;
        }
        out
    }
    fn paint_menu(&self) -> Result<()> {
        let Some(m) = &self.menu else { return Ok(()) };
        let (w, _) = m.glass.size();
        m.glass.paint(&self.gfx, |p| {
            let mut y = 18.0 + 6.0;
            for (i, row) in m.rows.iter().enumerate() {
                match row {
                    Some((label, _)) => {
                        let r = rect(18.0 + 6.0, y, w - 36.0 - 12.0, ROW);
                        if m.hover == Some(i) {
                            p.fill(r, 7.0, Color::WHITE.alpha(0.22));
                        }
                        p.text(
                            label,
                            rect(r.x + 10.0, r.y, r.w - 20.0, r.h),
                            13.0,
                            400,
                            TEXT,
                            Align::Left,
                        );
                        y += ROW;
                    }
                    None => {
                        p.fill(
                            rect(18.0 + 14.0, y + 4.0, w - 36.0 - 28.0, 1.0),
                            0.0,
                            Color::WHITE.alpha(0.25),
                        );
                        y += 9.0;
                    }
                }
            }
        })
    }

    /// The menu under the mark in the corner of the bar.
    fn system_menu(&mut self) -> Result<()> {
        let line = |s: &str, a: Act| Some((s.to_string(), a));
        let rows = vec![
            line("Sleep", Act::Sleep),
            line("Restart…", Act::Restart),
            line("Shut Down…", Act::ShutDown),
            None,
            line("Lock", Act::Lock),
            line("Lock for real", Act::LockReal),
            line("Sign Out", Act::SignOut),
            line("Settings…", Act::Settings),
            None,
            line("Back to Windows", Act::Quit),
        ];
        let k = self.bar.scale;
        self.open_menu(rows, (6.0 * k) as i32, ((BAR_H + 4.0) * k) as i32, false)
    }
    /// The menu of an icon in the dock.
    fn app_menu(&mut self, i: usize, x: i32) -> Result<()> {
        let Some(item) = self.items.get(i).cloned() else {
            return Ok(());
        };
        let line = |s: &str, a: Act| Some((s.to_string(), a));
        let mut rows = vec![line(
            if item.windows.is_empty() {
                "Open"
            } else {
                "Show"
            },
            Act::Open(item.exe.clone()),
        )];
        if item.exe != BIN && item.exe != LAUNCHER {
            rows.push(
                if self.cfg.dock.pins.iter().any(|p| dock::same(p, &item.exe)) {
                    line("Remove from Dock", Act::Unpin(item.exe.clone()))
                } else {
                    line("Keep in Dock", Act::Pin(item.exe.clone()))
                },
            );
        }
        if !item.windows.is_empty() {
            rows.extend([None, line("Quit", Act::Close(item.exe.clone()))]);
        }
        let (dx, dy, ..) = self.dock.at;
        self.open_menu(
            rows,
            dx + x - (70.0 * self.dock.scale) as i32,
            dy + ((AIR - 6.0) * self.dock.scale) as i32,
            true,
        )
    }

    // ---- The desktop sheet ----

    /// Where each desktop icon stands, in units of the interface.
    fn desk_cells(&self) -> Vec<(f32, f32)> {
        let Some(d) = &self.desk else {
            return vec![];
        };
        let (w, h) = d.sheet.size();
        glass_core::desktop::cells(
            d.files.len(),
            DESK_SIDE,
            DESK_TOP,
            (w - 2.0 * DESK_SIDE).max(0.0),
            (h - DESK_TOP - DESK_BOTTOM).max(0.0),
            CELL_W,
            CELL_H,
        )
    }
    fn paint_desk(&mut self) -> Result<()> {
        let Some(d) = &self.desk else {
            return Ok(());
        };
        let files = d.files.clone();
        let cells = self.desk_cells();
        let sel = d.sel.clone();
        for f in &files {
            self.icons
                .entry(f.path.to_lowercase())
                .or_insert_with(|| apps::icon(&f.path, 128));
        }
        d.sheet.paint(&self.gfx, |p| {
            // The selected file stands out behind its icon and name.
            if let Some(i) = sel
                .as_ref()
                .and_then(|sp| files.iter().position(|f| &f.path == sp))
            {
                if let Some((cx, cy)) = cells.get(i) {
                    p.fill(
                        rect(cx - 3.0, cy - 3.0, CELL_W - 2.0, CELL_H - 8.0),
                        7.0,
                        Color::WHITE.alpha(0.24),
                    );
                }
            }
            for (f, (cx, cy)) in files.iter().zip(&cells) {
                let r = rect(
                    cx + (CELL_W - DESK_ICON) / 2.0,
                    cy + 4.0,
                    DESK_ICON,
                    DESK_ICON,
                );
                let key = f.path.to_lowercase();
                match &self.icons[&key] {
                    Some(px) => p.image(&key, px, r, 1.0),
                    None => {
                        p.fill(r.inset(4.0), 8.0, Color::WHITE.alpha(0.22));
                        p.text(
                            &f.name.chars().take(1).collect::<String>().to_uppercase(),
                            r,
                            DESK_ICON * 0.42,
                            600,
                            TEXT,
                            Align::Center,
                        );
                    }
                }
                let t = fit(&self.gfx, &f.name, CELL_W + 12.0, 11.5, 400);
                p.text(
                    &t,
                    rect(cx - 6.0, cy + DESK_ICON + 8.0, CELL_W + 12.0, 16.0),
                    11.5,
                    400,
                    TEXT,
                    Align::Center,
                );
            }
        })
    }

    // ---- The launcher ----

    /// Open the launcher over everything: every app of the Start menu in a grid, with a field
    /// at the top that keeps the grid as letters are typed.
    fn open_launcher(&mut self) -> Result<()> {
        let (sw, sh, k) = win::screen();
        let glass = Glass::new(&self.gfx, (0, 0, sw, sh), k, true, self.cfg.live_glass)?;
        glass.shape(&self.gfx, rect(0.0, 0.0, sw as f32 / k, sh as f32 / k), 0.0)?;
        let (mut paths, mut names) = (vec![], vec![]);
        let mut seen = std::collections::HashSet::new();
        for p in apps::start_menu() {
            let n = apps::shown(&p);
            if seen.insert(n.to_lowercase()) {
                paths.push(p);
                names.push(n);
            }
        }
        let shown = glass_core::launcher::filter(&names, "");
        self.launch = Some(Launch {
            glass,
            paths,
            names,
            query: String::new(),
            shown,
        });
        self.paint_launcher()?;
        win::focus(self.launch.as_ref().map_or(0, |l| l.glass.hwnd));
        Ok(())
    }
    fn launcher_cells(&self) -> Vec<glass_core::launcher::Cell> {
        let Some(l) = &self.launch else {
            return vec![];
        };
        let (w, h) = l.glass.size();
        glass_core::launcher::grid(
            l.shown.len(),
            w,
            h,
            LAUNCH_TOP,
            LAUNCH_ICON,
            LAUNCH_GAP,
            LAUNCH_LABEL,
        )
    }
    fn paint_launcher(&mut self) -> Result<()> {
        let Some(l) = &self.launch else {
            return Ok(());
        };
        let (w, _) = l.glass.size();
        let cells = self.launcher_cells();
        let names: Vec<String> = l.shown.iter().map(|i| l.names[*i].clone()).collect();
        let paths: Vec<String> = l.shown.iter().map(|i| l.paths[*i].clone()).collect();
        for p in &paths {
            self.icons
                .entry(p.to_lowercase())
                .or_insert_with(|| apps::icon(p, 128));
        }
        let query = l.query.clone();
        l.glass.paint(&self.gfx, |p| {
            // The field at the top: a hint until letters are typed.
            let fw = 360.0;
            p.fill(
                rect(w / 2.0 - fw / 2.0, 26.0, fw, 40.0),
                20.0,
                Color::WHITE.alpha(0.16),
            );
            p.text(
                if query.is_empty() {
                    "Search apps"
                } else {
                    query.as_str()
                },
                rect(w / 2.0 - fw / 2.0 + 18.0, 26.0, fw - 36.0, 40.0),
                14.0,
                400,
                if query.is_empty() {
                    TEXT.alpha(0.6)
                } else {
                    TEXT
                },
                Align::Left,
            );
            for ((name, path), cell) in names.iter().zip(&paths).zip(&cells) {
                let r = rect(cell.x, cell.y, LAUNCH_ICON, LAUNCH_ICON);
                let key = path.to_lowercase();
                match &self.icons[&key] {
                    Some(px) => p.image(&key, px, r, 1.0),
                    None => {
                        p.fill(r.inset(4.0), 10.0, Color::WHITE.alpha(0.22));
                        p.text(
                            &name.chars().take(1).collect::<String>().to_uppercase(),
                            r,
                            LAUNCH_ICON * 0.42,
                            600,
                            TEXT,
                            Align::Center,
                        );
                    }
                }
                let t = fit(&self.gfx, name, LAUNCH_ICON + 30.0, 12.0, 500);
                p.text(
                    &t,
                    rect(
                        cell.x - 15.0,
                        cell.y + LAUNCH_ICON + 3.0,
                        LAUNCH_ICON + 30.0,
                        LAUNCH_LABEL,
                    ),
                    12.0,
                    500,
                    TEXT,
                    Align::Center,
                );
            }
        })
    }
    /// The app a click in the launcher lands on, if any.
    fn launcher_hit(&self, ux: f32, uy: f32) -> Option<String> {
        let hit = self.launcher_cells().iter().position(|c| {
            rect(
                c.x - 8.0,
                c.y - 4.0,
                LAUNCH_ICON + 16.0,
                LAUNCH_ICON + LAUNCH_LABEL + 10.0,
            )
            .contains(ux, uy)
        })?;
        self.launch
            .as_ref()
            .and_then(|l| l.shown.get(hit).and_then(|&si| l.paths.get(si)))
            .cloned()
    }
    /// Keep only the apps whose names match what has been typed.
    fn filter_launcher(&mut self) {
        if let Some(l) = self.launch.as_mut() {
            l.shown = glass_core::launcher::filter(&l.names, &l.query);
        }
    }

    // ---- The search field ----

    /// Open the search field over everything, in the upper middle of the screen.
    fn open_find(&mut self) -> Result<()> {
        if self.find.is_some() {
            return Ok(());
        }
        let k = self.bar.scale;
        let glass = Glass::new(&self.gfx, (0, 0, 1, 1), k, true, self.cfg.live_glass)?;
        self.find = Some(Find {
            glass,
            query: String::new(),
            hits: vec![],
            sel: 0,
        });
        self.place_find()?;
        win::focus(self.find.as_ref().map_or(0, |f| f.glass.hwnd));
        Ok(())
    }
    /// Size the search window for its lines, put it in place, and paint it.
    fn place_find(&mut self) -> Result<()> {
        // Room around the glass for its shadow.
        const EDGE: f32 = 18.0;
        let Some(f) = self.find.as_mut() else {
            return Ok(());
        };
        let k = f.glass.scale;
        let w = FIND_W + 2.0 * EDGE;
        let h = FIELD_H + 2.0 * FIND_PAD + f.hits.len() as f32 * LINE_H + 2.0 * EDGE;
        let (sw, sh, _) = win::screen();
        let (pw, ph) = ((w * k) as i32, (h * k) as i32);
        f.glass.place(((sw - pw) / 2, sh / 5, pw, ph))?;
        let (gw, gh) = f.glass.size();
        f.glass.shape(
            &self.gfx,
            rect(EDGE, EDGE, gw - 2.0 * EDGE, gh - 2.0 * EDGE),
            16.0,
        )?;
        self.paint_find()
    }
    fn paint_find(&self) -> Result<()> {
        let Some(f) = &self.find else {
            return Ok(());
        };
        let (w, _) = f.glass.size();
        f.glass.paint(&self.gfx, |p| {
            // The field itself.
            p.fill(
                rect(FIND_PAD, FIND_PAD, w - 2.0 * FIND_PAD, FIELD_H),
                14.0,
                Color::WHITE.alpha(0.16),
            );
            let (size, placeholder) = (17.0, f.query.is_empty());
            let shown = if placeholder {
                "Search"
            } else {
                f.query.as_str()
            };
            p.text(
                shown,
                rect(
                    FIND_PAD + 18.0,
                    FIND_PAD,
                    w - 2.0 * FIND_PAD - 36.0,
                    FIELD_H,
                ),
                size,
                400,
                if placeholder { TEXT.alpha(0.55) } else { TEXT },
                Align::Left,
            );
            // One line per thing found; the chosen one stands out.
            for (i, hit) in f.hits.iter().enumerate() {
                let y = FIND_PAD + FIELD_H + FIND_PAD / 2.0 + i as f32 * LINE_H;
                let r = rect(FIND_PAD + 6.0, y, w - 2.0 * FIND_PAD - 12.0, LINE_H - 5.0);
                if i == f.sel {
                    p.fill(r, 8.0, Color::WHITE.alpha(0.22));
                }
                let t = fit(&self.gfx, &hit.title, r.w * 0.6, 13.5, 500);
                p.text(
                    &t,
                    rect(r.x + 14.0, r.y, r.w * 0.62, r.h),
                    13.5,
                    500,
                    TEXT,
                    Align::Left,
                );
                let n = fit(&self.gfx, &hit.note, r.w * 0.34, 11.0, 400);
                p.text(
                    &n,
                    rect(r.x + r.w * 0.64, r.y + 2.0, r.w * 0.36 - 10.0, r.h),
                    11.0,
                    400,
                    TEXT.alpha(0.6),
                    Align::Right,
                );
            }
        })
    }
    /// Search again for what is in the field.
    fn refresh_find(&mut self) -> Result<()> {
        if let Some(f) = self.find.as_mut() {
            f.hits = search::collect(&f.query);
            f.sel = f.sel.min(f.hits.len().saturating_sub(1));
        }
        self.place_find()
    }
    /// Do what the chosen line says.
    fn activate_find(&mut self) -> Result<bool> {
        let hit = self
            .find
            .as_ref()
            .and_then(|f| f.hits.get(f.sel))
            .map(|h| h.act.clone());
        self.find = None;
        match hit {
            Some(Found::Open(path)) => {
                self.act(Act::Path(path))?;
            }
            Some(Found::Copy(text)) => {
                self.act(Act::Copy(text))?;
            }
            Some(Found::Web(phrase)) => {
                self.act(Act::Web(phrase))?;
            }
            None => {}
        }
        Ok(true)
    }

    /// Open the control panel as a dropdown from the menu bar, on the right.
    fn open_controls(&mut self) -> Result<()> {
        if self.controls.is_some() {
            return Ok(());
        }
        let k = self.bar.scale;
        let glass = Glass::new(&self.gfx, (0, 0, 1, 1), k, true, self.cfg.live_glass)?;
        self.controls = Some(Controls { glass });
        self.place_controls()?;
        win::focus(self.controls.as_ref().map_or(0, |c| c.glass.hwnd));
        Ok(())
    }
    /// Size the control panel for its contents, put it in place, and paint it.
    fn place_controls(&mut self) -> Result<()> {
        const EDGE: f32 = 12.0;
        const W: f32 = 280.0;
        let Some(c) = self.controls.as_mut() else {
            return Ok(());
        };
        let k = c.glass.scale;
        // Height will depend on contents; for now a fixed size.
        let h = 320.0;
        let (sw, _, _) = win::screen();
        let (pw, ph) = ((W * k) as i32, (h * k) as i32);
        // Position below the menu bar, on the right side.
        let x = sw - pw - (20.0 * k) as i32;
        let y = (BAR_H * k) as i32 + (4.0 * k) as i32;
        c.glass.place((x, y, pw, ph))?;
        let (gw, gh) = c.glass.size();
        c.glass.shape(
            &self.gfx,
            rect(EDGE, EDGE, gw - 2.0 * EDGE, gh - 2.0 * EDGE),
            12.0,
        )?;
        self.paint_controls()
    }
    /// Paint the control panel contents.
    fn paint_controls(&self) -> Result<()> {
        let Some(c) = &self.controls else {
            return Ok(());
        };
        let (w, _) = c.glass.size();
        c.glass.paint(&self.gfx, |p| {
            // Placeholder contents for now.
            p.text(
                "Control Panel",
                rect(12.0, 12.0, w - 24.0, 24.0),
                14.0,
                700,
                TEXT,
                Align::Left,
            );
            p.text(
                "Wi-Fi",
                rect(12.0, 48.0, w - 24.0, 20.0),
                12.0,
                500,
                TEXT,
                Align::Left,
            );
            p.text(
                "Bluetooth",
                rect(12.0, 76.0, w - 24.0, 20.0),
                12.0,
                500,
                TEXT,
                Align::Left,
            );
            p.text(
                "Sound",
                rect(12.0, 104.0, w - 24.0, 20.0),
                12.0,
                500,
                TEXT,
                Align::Left,
            );
            p.text(
                "Brightness",
                rect(12.0, 132.0, w - 24.0, 20.0),
                12.0,
                500,
                TEXT,
                Align::Left,
            );
            p.text(
                "Dark / Light",
                rect(12.0, 160.0, w - 24.0, 20.0),
                12.0,
                500,
                TEXT,
                Align::Left,
            );
        })
    }

    // ---- The settings window ----

    /// Open the settings window over everything, in the middle of the screen,
    /// with the config as it stands: the rows edit a draft of it, saved as a
    /// whole. The menu's Settings…, `glass --settings`, and the ask behind
    /// both all come here.
    fn open_settings(&mut self) -> Result<()> {
        if self.settings.is_some() {
            return Ok(());
        }
        let k = self.bar.scale;
        let (sw, sh, _) = win::screen();
        let (w, h) = (
            ((SET_W + 2.0 * SET_EDGE) * k) as i32,
            ((SET_H + 2.0 * SET_EDGE) * k) as i32,
        );
        let glass = Glass::new(
            &self.gfx,
            ((sw - w) / 2, (sh - h) / 2, w, h),
            k,
            true,
            self.cfg.live_glass,
        )?;
        glass.shape(&self.gfx, rect(SET_EDGE, SET_EDGE, SET_W, SET_H), 16.0)?;
        self.settings = Some(Settings {
            glass,
            draft: self.cfg.clone(),
            sel: 0,
            autostart: autostart::autostart_enabled(),
            err: String::new(),
        });
        self.paint_settings()?;
        win::focus(self.settings.as_ref().map_or(0, |s| s.glass.hwnd));
        Ok(())
    }
    /// Paint the settings window: the title, the rows with their controls, the
    /// note line, and the two buttons. The draft's values are shown, the row
    /// the keyboard stands on stands out, and a text row shows a caret while
    /// it is the focused one.
    fn paint_settings(&self) -> Result<()> {
        let Some(s) = &self.settings else {
            return Ok(());
        };
        let (w, h) = s.glass.size();
        let (rows, save, restart) = settings_parts(w, h);
        // A failure the note line shows wins over the row's hint, until the
        // next edit clears it.
        let note = if s.err.is_empty() {
            settings_note(&s.draft, &self.cfg, s.sel)
        } else {
            s.err.clone()
        };
        s.glass.paint(&self.gfx, |p| {
            p.text(
                "Settings",
                rect(36.0, 24.0, w - 72.0, 28.0),
                17.0,
                600,
                TEXT,
                Align::Left,
            );
            for (i, (row, r)) in settings::ROWS.iter().zip(&rows).enumerate() {
                if i == s.sel {
                    p.fill(*r, 9.0, Color::WHITE.alpha(0.1));
                }
                p.text(
                    row.label,
                    rect(r.x, r.y, 168.0, r.h),
                    13.5,
                    500,
                    TEXT,
                    Align::Left,
                );
                match row.kind {
                    Kind::Toggle => {
                        let on = match row.field {
                            Field::LiveGlass => s.draft.live_glass,
                            Field::SigninEnabled => s.draft.signin.enabled,
                            Field::Autostart => s.autostart,
                            _ => false,
                        };
                        // A switch: a pill, and a knob that stands at the
                        // right when it is on.
                        let track = rect(r.x + r.w - 48.0, r.y + (r.h - 26.0) / 2.0, 48.0, 26.0);
                        p.fill(
                            track,
                            13.0,
                            if on {
                                Color::WHITE.alpha(0.5)
                            } else {
                                Color::WHITE.alpha(0.16)
                            },
                        );
                        let knob = if on {
                            track.x + track.w - 23.0
                        } else {
                            track.x + 3.0
                        };
                        p.fill(
                            rect(knob, track.y + 3.0, 20.0, 20.0),
                            10.0,
                            Color::WHITE.alpha(0.92),
                        );
                    }
                    Kind::Text => {
                        let field = rect(r.x + 180.0, r.y, r.w - 180.0, r.h);
                        p.fill(field, 10.0, Color::WHITE.alpha(0.12));
                        let value = text_of(&s.draft, row.field).unwrap_or("");
                        p.text(
                            value,
                            rect(field.x + 12.0, field.y, field.w - 24.0, field.h),
                            13.0,
                            400,
                            TEXT,
                            Align::Left,
                        );
                        if i == s.sel {
                            // A caret after the text, kept inside the field.
                            let wide = p.gfx.measure(value, 13.0, 400);
                            let cx = (field.x + 13.0 + wide).min(field.x + field.w - 6.0);
                            p.fill(
                                rect(cx, field.y + 9.0, 1.5, field.h - 18.0),
                                0.75,
                                Color::WHITE.alpha(0.8),
                            );
                        }
                    }
                }
            }
            p.text(
                &note,
                rect(36.0, 380.0, w - 72.0, 18.0),
                11.5,
                400,
                Color::WHITE.alpha(0.65),
                Align::Left,
            );
            for (b, label) in [(save, "Save"), (restart, "Apply and restart")] {
                p.fill(b, 10.0, Color::WHITE.alpha(0.16));
                p.text(label, b, 13.0, 500, TEXT, Align::Center);
            }
        })
    }
    /// Save the draft the way `save` does, apply the fields that apply live,
    /// and close the window. Returns whether `live_glass` changed: it is read
    /// once, when the windows are built, so taking it needs the program to run
    /// again — which the guard does when the process ends on any code but 0,
    /// under its strike limit (`glass_core::guard`).
    fn save_settings(&mut self) -> Result<bool> {
        let Some(s) = self.settings.take() else {
            return Ok(false);
        };
        let changed = settings::changes(&self.cfg, &s.draft);
        if changed.is_empty() {
            return Ok(false);
        }
        let restart = changed.needs_restart();
        self.cfg = s.draft;
        self.save();
        // The fields that apply live: the wallpaper is repainted here, the
        // name reaches the menu bar on the next look, and the sign-in fields
        // reach the next gate, which re-reads the config when it is raised.
        if changed.live.contains(&Field::Wallpaper) {
            if let Some(d) = &self.desk {
                let (top, bottom) = desktop::wallpaper(&self.cfg.wallpaper);
                d.sheet.wallpaper(&self.gfx, top, bottom)?;
            }
        }
        Ok(restart)
    }
    /// The field the keyboard stands on.
    fn field_at(&self) -> Option<Field> {
        self.settings
            .as_ref()
            .and_then(|s| settings::ROWS.get(s.sel))
            .map(|r| r.field)
    }
    /// Move the keyboard to another row, `by` rows at a time, wrapping around.
    fn move_settings(&mut self, by: i32) {
        if let Some(s) = self.settings.as_mut() {
            let n = settings::ROWS.len() as i32;
            s.sel = (s.sel as i32 + by).rem_euclid(n) as usize;
            // A note about the row left behind is noise on the row arrived at.
            s.err.clear();
        }
    }
    /// Flip the switch of the row the keyboard stands on, when it is one. The
    /// start-with-Windows switch is no field of the config: its state lives in
    /// the Run key, so the flip is written there at once — live, no restart —
    /// and a write that fails is said in the note line; the window never ends
    /// on it.
    fn flip_settings(&mut self) {
        let Some(field) = self.field_at() else {
            return;
        };
        match field {
            Field::Autostart => {
                let on = autostart::autostart_enabled();
                match autostart::set_autostart(!on) {
                    Ok(()) => {
                        if let Some(s) = self.settings.as_mut() {
                            s.autostart = !on;
                            s.err.clear();
                        }
                    }
                    Err(e) => {
                        if let Some(s) = self.settings.as_mut() {
                            s.err = format!("could not change start with Windows: {e}");
                        }
                    }
                }
            }
            Field::LiveGlass => {
                if let Some(s) = self.settings.as_mut() {
                    s.draft.live_glass = !s.draft.live_glass;
                    s.err.clear();
                }
            }
            Field::SigninEnabled => {
                if let Some(s) = self.settings.as_mut() {
                    s.draft.signin.enabled = !s.draft.signin.enabled;
                    s.err.clear();
                }
            }
            _ => {}
        }
    }
    /// Type a character into the text row the keyboard stands on.
    fn type_settings(&mut self, ch: char) {
        if let (Some(field), Some(s)) = (self.field_at(), self.settings.as_mut()) {
            if let Some(t) = text_mut(&mut s.draft, field) {
                t.push(ch);
            }
        }
    }
    /// Delete the last character of the text row the keyboard stands on.
    fn erase_settings(&mut self) {
        if let (Some(field), Some(s)) = (self.field_at(), self.settings.as_mut()) {
            if let Some(t) = text_mut(&mut s.draft, field) {
                t.pop();
            }
        }
    }

    /// Open the app switcher: a row of large app icons in the centre of the screen.
    fn open_switcher(&mut self) -> Result<()> {
        if self.switcher.is_some() {
            return Ok(());
        }
        let k = self.bar.scale;
        let glass = Glass::new(&self.gfx, (0, 0, 1, 1), k, true, self.cfg.live_glass)?;
        // Gather the running apps (excluding ours).
        let apps = apps::windows()
            .into_iter()
            .filter(|w| !self.ours(w.hwnd))
            .map(|w| w.exe)
            .collect();
        self.switcher = Some(Switcher {
            glass,
            apps,
            sel: 0,
        });
        self.place_switcher()?;
        win::focus(self.switcher.as_ref().map_or(0, |s| s.glass.hwnd));
        Ok(())
    }
    /// Size the app switcher for its apps, put it in the centre, and paint it.
    fn place_switcher(&mut self) -> Result<()> {
        const EDGE: f32 = 18.0;
        const ICON: f32 = 96.0;
        const GAP: f32 = 24.0;
        let Some(s) = self.switcher.as_mut() else {
            return Ok(());
        };
        let k = s.glass.scale;
        let n = s.apps.len().max(1);
        let w = (n as f32 * (ICON + GAP) - GAP + 2.0 * EDGE).max(300.0);
        let h = ICON + 2.0 * EDGE + 40.0;
        let (sw, sh, _) = win::screen();
        let (pw, ph) = ((w * k) as i32, (h * k) as i32);
        let x = (sw - pw) / 2;
        let y = (sh - ph) / 2;
        s.glass.place((x, y, pw, ph))?;
        let (gw, gh) = s.glass.size();
        s.glass.shape(
            &self.gfx,
            rect(EDGE, EDGE, gw - 2.0 * EDGE, gh - 2.0 * EDGE),
            16.0,
        )?;
        self.paint_switcher()
    }
    /// Paint the app switcher contents.
    fn paint_switcher(&self) -> Result<()> {
        let Some(s) = &self.switcher else {
            return Ok(());
        };
        let (w, h) = s.glass.size();
        s.glass.paint(&self.gfx, |p| {
            const ICON: f32 = 96.0;
            const GAP: f32 = 24.0;
            let n = s.apps.len().max(1);
            let total = n as f32 * (ICON + GAP) - GAP;
            let x0 = (w - total) / 2.0;
            for (i, exe) in s.apps.iter().enumerate() {
                let x = x0 + i as f32 * (ICON + GAP);
                let y = (h - (ICON + 40.0)) / 2.0;
                let r = rect(x, y, ICON, ICON);
                // Highlight the chosen one.
                if i == s.sel {
                    p.fill(r.inset(4.0), 10.0, Color::WHITE.alpha(0.25));
                }
                // Placeholder: just the first letter of the app name.
                let name = apps::name(exe);
                let letter = name.chars().take(1).collect::<String>().to_uppercase();
                p.fill(r, 12.0, Color::WHITE.alpha(0.15));
                p.text(&letter, r, ICON * 0.5, 600, TEXT, Align::Center);
                // The name under the icon.
                let t = fit(&self.gfx, &name, ICON + GAP, 11.0, 400);
                p.text(
                    &t,
                    rect(x - GAP / 2.0, y + ICON + 4.0, ICON + GAP, 16.0),
                    11.0,
                    400,
                    TEXT.alpha(0.8),
                    Align::Center,
                );
            }
        })
    }

    /// Post a notification: a glass banner in the top right that fades after a few seconds.
    fn post_notice(&mut self, title: &str, body: &str) -> Result<()> {
        let k = self.bar.scale;
        let glass = Glass::new(&self.gfx, (0, 0, 1, 1), k, true, self.cfg.live_glass)?;
        self.notices.push(Notice {
            glass,
            title: title.to_string(),
            body: body.to_string(),
            at: std::time::Instant::now(),
        });
        let hwnd = self.notices.last().map_or(0, |n| n.glass.hwnd);
        self.place_notices()?;
        // Show the new banner without stealing the keyboard from whatever is open.
        win::show(hwnd, true);
        Ok(())
    }
    /// Size and place every notification banner, then paint them.
    fn place_notices(&mut self) -> Result<()> {
        const EDGE: f32 = 16.0;
        const W: f32 = 320.0;
        const H: f32 = 80.0;
        const GAP: f32 = 8.0;
        let (sw, _, _) = win::screen();
        let k = self.bar.scale;
        let (pw, ph) = ((W * k) as i32, (H * k) as i32);
        // Stack them from the top right, newest at the bottom of the stack.
        for (i, n) in self.notices.iter_mut().enumerate() {
            let y = (EDGE + i as f32 * (H + GAP)) * k;
            let x = sw - pw - (EDGE * k) as i32;
            n.glass.place((x, y as i32, pw, ph))?;
            let (gw, gh) = n.glass.size();
            n.glass.shape(
                &self.gfx,
                rect(EDGE, EDGE, gw - 2.0 * EDGE, gh - 2.0 * EDGE),
                12.0,
            )?;
        }
        self.paint_notices()
    }
    /// Paint every notification banner.
    fn paint_notices(&self) -> Result<()> {
        for n in &self.notices {
            let (w, _) = n.glass.size();
            n.glass.paint(&self.gfx, |p| {
                p.text(
                    &n.title,
                    rect(12.0, 12.0, w - 24.0, 24.0),
                    14.0,
                    700,
                    TEXT,
                    Align::Left,
                );
                p.text(
                    &n.body,
                    rect(12.0, 40.0, w - 24.0, 32.0),
                    12.0,
                    400,
                    TEXT.alpha(0.8),
                    Align::Left,
                );
            })?;
        }
        Ok(())
    }

    /// Show the volume pop-up: a glass overlay with a volume bar.
    fn show_volume(&mut self, level: u8, muted: bool) -> Result<()> {
        let k = self.bar.scale;
        let glass = Glass::new(&self.gfx, (0, 0, 1, 1), k, true, self.cfg.live_glass)?;
        self.volume = Some(VolumePopUp {
            glass,
            level,
            muted,
            at: std::time::Instant::now(),
        });
        self.place_volume()?;
        // Show the pop-up without taking the keyboard from whatever is open.
        let hwnd = self.volume.as_ref().map_or(0, |v| v.glass.hwnd);
        win::show(hwnd, true);
        Ok(())
    }
    /// Size and place the volume pop-up, then paint it.
    fn place_volume(&mut self) -> Result<()> {
        const EDGE: f32 = 16.0;
        const W: f32 = 200.0;
        const H: f32 = 120.0;
        let (sw, sh, _) = win::screen();
        let k = self.bar.scale;
        let (pw, ph) = ((W * k) as i32, (H * k) as i32);
        // Centre it on the screen.
        let x = (sw - pw) / 2;
        let y = (sh - ph) / 2;
        if let Some(v) = self.volume.as_mut() {
            v.glass.place((x, y, pw, ph))?;
            let (gw, gh) = v.glass.size();
            v.glass.shape(
                &self.gfx,
                rect(EDGE, EDGE, gw - 2.0 * EDGE, gh - 2.0 * EDGE),
                16.0,
            )?;
        }
        self.paint_volume()
    }
    /// Paint the volume pop-up: a bar and the percentage, or that it is muted.
    fn paint_volume(&self) -> Result<()> {
        let Some(v) = &self.volume else {
            return Ok(());
        };
        let (w, h) = v.glass.size();
        v.glass.paint(&self.gfx, |p| {
            const BAR_H: f32 = 24.0;
            const BAR_W: f32 = 160.0;
            let x = (w - BAR_W) / 2.0;
            let y = (h - BAR_H) / 2.0;
            // Background bar.
            p.fill(rect(x, y, BAR_W, BAR_H), 8.0, Color::WHITE.alpha(0.15));
            // Filled part: nothing at all when muted.
            let shown = if v.muted { 0 } else { v.level };
            let fill = (shown as f32 / 100.0) * BAR_W;
            p.fill(rect(x, y, fill, BAR_H), 8.0, Color::WHITE.alpha(0.6));
            // The level, or that it is muted.
            let text = if v.muted {
                "Muted".to_string()
            } else {
                format!("{}%", v.level)
            };
            p.text(
                &text,
                rect(x, y + BAR_H + 8.0, BAR_W, 20.0),
                12.0,
                500,
                TEXT,
                Align::Center,
            );
        })
    }

    /// Raise the sign-in gate over everything: what is open is put away, and the
    /// gate program is started unless one is already up. The menu's Lock, Win+L,
    /// `glass --lock`, and the session unlocking after a real lock all come here.
    fn raise_gate(&mut self) -> Result<()> {
        self.menu = None;
        self.launch = None;
        self.find = None;
        self.controls = None;
        self.switcher = None;
        self.spawn_gate();
        Ok(())
    }
    /// Start the gate program unless a gate is already up. Called by `raise_gate`
    /// and by the once-a-second watch for a gate that died and left its marker.
    /// Every gate the desktop raises is noted with the strike counter, so its
    /// quick deaths are counted whoever asked for it.
    fn spawn_gate(&mut self) {
        if !signin::alive() {
            crate::spawn(&["--gate".into()]);
            self.gates.note_raise(now_ms());
        }
    }

    /// Write the config to its file, whole (see `write_whole`): the gate
    /// re-reads it when it is raised, and a half-written file would fall back
    /// to the defaults, which turn sign-in back on.
    fn save(&self) {
        write_whole(&dir().join("config.toml"), &self.cfg.to_text());
    }
    /// Returns `false` when the program should end.
    fn act(&mut self, a: Act) -> Result<bool> {
        match a {
            Act::Open(exe) if exe == LAUNCHER => self.open_launcher()?,
            Act::Open(exe) => match self
                .items
                .iter()
                .find(|i| i.exe == exe)
                .map(|i| i.windows.clone())
            {
                // A click on the app in front puts it away, as on the Windows taskbar.
                Some(w) if w.contains(&self.front) => apps::minimize(self.front),
                Some(w) if !w.is_empty() => apps::activate(w[w.len() - 1]),
                _ => apps::launch(&exe),
            },
            Act::Path(path) => apps::launch(&path),
            Act::Copy(text) => copy(&text),
            Act::Web(phrase) => apps::launch(&web(&phrase)),
            Act::Pin(exe) => {
                self.cfg.dock.pins.push(exe);
                self.save();
            }
            Act::Unpin(exe) => {
                self.cfg.dock.pins.retain(|p| !dock::same(p, &exe));
                self.save();
            }
            Act::Close(exe) => {
                for w in self
                    .items
                    .iter()
                    .filter(|i| i.exe == exe)
                    .flat_map(|i| &i.windows)
                {
                    apps::close(*w);
                }
            }
            Act::Sleep => sleep(),
            Act::Restart => restart(),
            Act::ShutDown => shutdown(),
            Act::Lock => self.raise_gate()?,
            Act::LockReal => unsafe {
                let _ = LockWorkStation();
            },
            Act::SignOut => unsafe {
                let _ = ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED);
            },
            Act::Settings => self.open_settings()?,
            Act::Quit => return Ok(false),
        }
        self.look()?;
        Ok(true)
    }

    /// Something happened. Returns `false` when the program should end.
    pub fn on(&mut self, e: Ev) -> Result<bool> {
        let k = self.bar.scale;
        match e {
            Ev::Move(h, x, _) if h == self.dock.hwnd => {
                self.pointer = Some(x as f32 / k - self.dock.size().0 / 2.0);
                self.paint_dock()?;
            }
            Ev::Leave(h) if h == self.dock.hwnd => {
                self.pointer = None;
                self.paint_dock()?;
            }
            Ev::Down(h, right, x, y) if h == self.dock.hwnd => {
                let (ux, uy) = (x as f32 / k, y as f32 / k);
                let hit = self.slots().iter().position(|s| {
                    self.icon_rect(s)
                        .contains(ux, uy.min(AIR + PAD + self.cfg.dock.icon - 1.0))
                });
                match hit {
                    Some(i) if right => self.app_menu(i, x)?,
                    Some(i) => return self.act(Act::Open(self.items[i].exe.clone())),
                    None => {}
                }
            }
            Ev::Down(h, _, x, _) if h == self.bar.hwnd && (x as f32 / k) < 42.0 => {
                self.system_menu()?
            }
            Ev::Down(h, _, x, _) if h == self.bar.hwnd => {
                // The gear icon on the far right opens the control panel.
                let (w, _) = self.bar.size();
                if (x as f32 / k) > w - 40.0 {
                    self.open_controls()?;
                }
            }
            Ev::Move(h, x, y) if self.menu.as_ref().is_some_and(|m| m.glass.hwnd == h) => {
                let m = self.menu.as_mut().unwrap();
                let hover = Self::menu_rows(m)
                    .into_iter()
                    .find(|(_, r)| r.contains(x as f32 / k, y as f32 / k))
                    .map(|(i, _)| i);
                if hover != m.hover {
                    m.hover = hover;
                    self.paint_menu()?;
                }
            }
            Ev::Down(h, _, x, y) if self.menu.as_ref().is_some_and(|m| m.glass.hwnd == h) => {
                let m = self.menu.take().unwrap();
                let row = Self::menu_rows(&m)
                    .into_iter()
                    .find(|(_, r)| r.contains(x as f32 / k, y as f32 / k))
                    .map(|(i, _)| i);
                if let Some((_, a)) = row.and_then(|i| m.rows[i].clone()) {
                    return self.act(a);
                }
            }
            // Escape, or a click anywhere else, closes the menu.
            Ev::Key(h, 0x1B) | Ev::Inactive(h)
                if self.menu.as_ref().is_some_and(|m| m.glass.hwnd == h) =>
            {
                self.menu = None
            }
            // The desktop: one click chooses, two open, the right one asks.
            Ev::Down(h, right, x, y) if self.desk.as_ref().is_some_and(|d| d.sheet.hwnd == h) => {
                let (ux, uy) = (x as f32 / k, y as f32 / k);
                let hit = self.desk_cells().iter().position(|(cx, cy)| {
                    rect(cx - 3.0, cy - 3.0, CELL_W - 2.0, CELL_H - 8.0).contains(ux, uy)
                });
                match (hit, right) {
                    (Some(i), true) => {
                        let path = self
                            .desk
                            .as_ref()
                            .and_then(|d| d.files.get(i))
                            .map(|f| f.path.clone());
                        if let Some(path) = path {
                            self.open_menu(
                                vec![Some(("Open".into(), Act::Path(path)))],
                                x,
                                y,
                                false,
                            )?;
                        }
                    }
                    (Some(i), false) => {
                        if let Some(d) = self.desk.as_mut() {
                            d.sel = d.files.get(i).map(|f| f.path.clone());
                        }
                    }
                    (None, _) => {
                        if let Some(d) = self.desk.as_mut() {
                            d.sel = None;
                        }
                    }
                }
                self.paint_desk()?;
            }
            Ev::Dbl(h, x, y) if self.desk.as_ref().is_some_and(|d| d.sheet.hwnd == h) => {
                let (ux, uy) = (x as f32 / k, y as f32 / k);
                let hit = self.desk_cells().iter().position(|(cx, cy)| {
                    rect(cx - 3.0, cy - 3.0, CELL_W - 2.0, CELL_H - 8.0).contains(ux, uy)
                });
                if let (Some(i), Some(d)) = (hit, self.desk.as_ref()) {
                    if let Some(f) = d.files.get(i) {
                        apps::launch(&f.path);
                    }
                }
            }
            // The launcher: a click opens an app or ends it; typing keeps the grid.
            Ev::Down(h, _, x, y) if self.launch.as_ref().is_some_and(|l| l.glass.hwnd == h) => {
                let (ux, uy) = (x as f32 / k, y as f32 / k);
                // The field at the top is not a click away.
                if uy >= LAUNCH_TOP - 12.0 {
                    let path = self.launcher_hit(ux, uy);
                    self.launch = None;
                    if let Some(p) = path {
                        apps::launch(&p);
                    }
                }
            }
            Ev::Char(h, c) if self.launch.as_ref().is_some_and(|l| l.glass.hwnd == h) => {
                if let Some(ch) = char::from_u32(c as u32).filter(|c| !c.is_control()) {
                    if let Some(l) = self.launch.as_mut() {
                        l.query.push(ch);
                    }
                    self.filter_launcher();
                    self.paint_launcher()?;
                }
            }
            Ev::Key(h, 0x1B) if self.launch.as_ref().is_some_and(|l| l.glass.hwnd == h) => {
                self.launch = None
            }
            Ev::Key(h, 0x08) if self.launch.as_ref().is_some_and(|l| l.glass.hwnd == h) => {
                if let Some(l) = self.launch.as_mut() {
                    l.query.pop();
                }
                self.filter_launcher();
                self.paint_launcher()?;
            }
            Ev::Key(h, 0x0D) if self.launch.as_ref().is_some_and(|l| l.glass.hwnd == h) => {
                let path = self
                    .launch
                    .as_ref()
                    .and_then(|l| l.shown.first().and_then(|&si| l.paths.get(si)))
                    .cloned();
                self.launch = None;
                if let Some(p) = path {
                    apps::launch(&p);
                }
            }
            Ev::Inactive(h) if self.launch.as_ref().is_some_and(|l| l.glass.hwnd == h) => {
                self.launch = None
            }
            // The search field: typing searches, the arrows choose, Return does it.
            Ev::Char(h, c) if self.find.as_ref().is_some_and(|f| f.glass.hwnd == h) => {
                if let Some(ch) = char::from_u32(c as u32).filter(|c| !c.is_control()) {
                    if let Some(f) = self.find.as_mut() {
                        f.query.push(ch);
                    }
                    self.refresh_find()?;
                }
            }
            Ev::Key(h, 0x1B) if self.find.as_ref().is_some_and(|f| f.glass.hwnd == h) => {
                self.find = None
            }
            Ev::Key(h, 0x08) if self.find.as_ref().is_some_and(|f| f.glass.hwnd == h) => {
                if let Some(f) = self.find.as_mut() {
                    f.query.pop();
                }
                self.refresh_find()?;
            }
            Ev::Key(h, vk) if self.find.as_ref().is_some_and(|f| f.glass.hwnd == h) => match vk {
                // Return does what the chosen line says.
                0x0D => return self.activate_find(),
                0x26 => {
                    if let Some(f) = self.find.as_mut() {
                        f.sel = f.sel.saturating_sub(1);
                    }
                    self.paint_find()?;
                }
                0x28 => {
                    if let Some(f) = self.find.as_mut() {
                        f.sel = (f.sel + 1).min(f.hits.len().saturating_sub(1));
                    }
                    self.paint_find()?;
                }
                _ => {}
            },
            Ev::Inactive(h) if self.find.as_ref().is_some_and(|f| f.glass.hwnd == h) => {
                self.find = None
            }
            Ev::Key(h, 0x1B) if self.controls.as_ref().is_some_and(|c| c.glass.hwnd == h) => {
                self.controls = None
            }
            Ev::Inactive(h) if self.controls.as_ref().is_some_and(|c| c.glass.hwnd == h) => {
                self.controls = None
            }
            // The settings window: the rows edit a draft of the config. Escape
            // closes without saving, the arrows and Tab move between rows,
            // Space flips a switch, Backspace and typing edit the text row,
            // and Enter saves; a click elsewhere puts it away, like the menu
            // and the launcher do.
            Ev::Key(h, 0x1B) if self.settings.as_ref().is_some_and(|s| s.glass.hwnd == h) => {
                self.settings = None
            }
            Ev::Char(h, c) if self.settings.as_ref().is_some_and(|s| s.glass.hwnd == h) => {
                if let Some(ch) = char::from_u32(c as u32).filter(|c| !c.is_control()) {
                    self.type_settings(ch);
                    self.paint_settings()?;
                }
            }
            Ev::Key(h, vk) if self.settings.as_ref().is_some_and(|s| s.glass.hwnd == h) => {
                match vk {
                    // Tab and the down arrow move on; Shift+Tab and the up
                    // arrow move back, wrapping around at the ends.
                    0x09 | 0x28 => {
                        let back = vk == 0x09 && unsafe { GetAsyncKeyState(0x10) } < 0;
                        self.move_settings(if back { -1 } else { 1 });
                        self.paint_settings()?;
                    }
                    0x26 => {
                        self.move_settings(-1);
                        self.paint_settings()?;
                    }
                    0x20 => {
                        self.flip_settings();
                        self.paint_settings()?;
                    }
                    0x08 => {
                        self.erase_settings();
                        self.paint_settings()?;
                    }
                    // Enter saves. A change to `live_glass` is saved to the
                    // file and takes effect when the program next runs; the
                    // window's note says so while the change stands.
                    0x0D => {
                        self.save_settings()?;
                        self.look()?;
                    }
                    _ => {}
                }
            }
            Ev::Down(h, _, x, y) if self.settings.as_ref().is_some_and(|s| s.glass.hwnd == h) => {
                let (w, h) = self
                    .settings
                    .as_ref()
                    .map_or((0.0, 0.0), |s| s.glass.size());
                let (rows, save, restart) = settings_parts(w, h);
                let (ux, uy) = (x as f32 / k, y as f32 / k);
                if restart.contains(ux, uy) {
                    // Apply and restart: save, and leave the program to the
                    // guard, which starts it again on any code but 0.
                    if self.save_settings()? {
                        std::process::exit(RESTART_CODE);
                    }
                } else if save.contains(ux, uy) {
                    self.save_settings()?;
                    self.look()?;
                } else if let Some(i) = rows.iter().position(|r| r.contains(ux, uy)) {
                    if let Some(s) = self.settings.as_mut() {
                        s.sel = i;
                    }
                    if settings::ROWS[i].kind == Kind::Toggle {
                        self.flip_settings();
                    }
                    self.paint_settings()?;
                }
            }
            Ev::Inactive(h) if self.settings.as_ref().is_some_and(|s| s.glass.hwnd == h) => {
                self.settings = None
            }
            Ev::Key(h, 0x1B) if self.volume.as_ref().is_some_and(|v| v.glass.hwnd == h) => {
                self.volume = None
            }
            Ev::Inactive(h) if self.volume.as_ref().is_some_and(|v| v.glass.hwnd == h) => {
                self.volume = None
            }
            Ev::Key(h, 0x1B) if self.switcher.as_ref().is_some_and(|s| s.glass.hwnd == h) => {
                self.switcher = None
            }
            Ev::Inactive(h) if self.switcher.as_ref().is_some_and(|s| s.glass.hwnd == h) => {
                self.switcher = None
            }
            Ev::Down(h, _, _, _) if self.notices.iter().any(|n| n.glass.hwnd == h) => {
                // Click on a notification dismisses it.
                self.notices.retain(|n| n.glass.hwnd != h);
            }
            Ev::Down(h, _, _, _) if self.volume.as_ref().is_some_and(|v| v.glass.hwnd == h) => {
                // A click on the volume pop-up puts it away.
                self.volume = None;
            }
            // The Windows key was tapped, Alt+Tab was pressed, or the launcher was asked for.
            Ev::WinKey => self.open_find()?,
            Ev::AltTab => self.open_switcher()?,
            Ev::Launcher => self.open_launcher()?,
            Ev::Controls => self.open_controls()?,
            // The settings window was asked for: the menu's Settings… or
            // `glass --settings`.
            Ev::Settings => self.open_settings()?,
            // The gate was asked for: the menu's Lock, Win+L, `glass --lock`,
            // or the session unlocking after a real lock.
            Ev::Gate | Ev::SessionUnlock => self.raise_gate()?,
            Ev::Notify => {
                let (title, body) = notify_payload();
                self.post_notice(&title, &body)?;
            }
            // The volume of the sound endpoint changed: show the pop-up, or move the
            // one that is already there and start its fade again.
            Ev::Volume(level, muted) => {
                if self.volume.is_some() {
                    if let Some(v) = self.volume.as_mut() {
                        v.level = level;
                        v.muted = muted;
                        v.at = std::time::Instant::now();
                    }
                    self.paint_volume()?;
                } else {
                    self.show_volume(level, muted)?;
                }
            }
            Ev::Timer => {
                if !self.trial {
                    taskbar::keep_hidden(&note());
                }
                // A gate that was up and is gone — a crash, or a kill — leaves
                // its marker; start a gate again so the session stays covered,
                // be it the gate itself that died or the desktop that was
                // restarted by the guard. Gates that die almost at once are
                // counted, and three quick deaths in a row silence the watch
                // until a clean lift or a healthy life resets it (`GateStrikes`).
                if self
                    .gates
                    .step(gate_note().exists(), signin::alive(), now_ms())
                {
                    self.spawn_gate();
                }
                // Banners fade away a few seconds after they were posted.
                let stale = self
                    .notices
                    .iter()
                    .any(|n| n.at.elapsed() >= std::time::Duration::from_secs(5));
                if stale {
                    self.notices
                        .retain(|n| n.at.elapsed() < std::time::Duration::from_secs(5));
                    if !self.notices.is_empty() {
                        self.place_notices()?;
                    }
                }
                // The volume pop-up fades a few seconds after the last change.
                if self
                    .volume
                    .as_ref()
                    .is_some_and(|v| v.at.elapsed() >= std::time::Duration::from_secs(3))
                {
                    self.volume = None;
                }
                // The desktop files can change while we are not looking.
                let mut changed = false;
                if let Some(d) = &mut self.desk {
                    let now = desktop::files();
                    if now != d.files {
                        let sel = d.sel.take().filter(|sp| now.iter().any(|f| &f.path == sp));
                        d.files = now;
                        d.sel = sel;
                        changed = true;
                    }
                }
                if changed {
                    self.paint_desk()?;
                }
                self.look()?;
            }
            Ev::Shell => {
                if !self.trial {
                    taskbar::keep_hidden(&note());
                }
                self.look()?;
            }
            Ev::Explorer => self.take_screen(),
            Ev::Display => {
                let (w, h, k) = win::screen();
                self.bar.place((0, 0, w, (BAR_H * k).round() as i32))?;
                self.bar.shape(
                    &self.gfx,
                    rect(-1.0, -1.0, w as f32 / k + 2.0, BAR_H + 1.0),
                    0.0,
                )?;
                self.paint_bar()?;
                self.place_dock()?;
                if let Some(d) = self.desk.as_mut() {
                    d.sheet.place(&self.gfx, (0, 0, w, h))?;
                }
                if self.desk.is_some() {
                    self.paint_desk()?;
                }
                // A full-screen window of the old size would not fit the new screen.
                self.launch = None;
                if self.find.is_some() {
                    self.place_find()?;
                }
                if self.volume.is_some() {
                    self.place_volume()?;
                }
                self.take_screen();
            }
            Ev::Quit | Ev::Ending => return Ok(false),
            _ => {}
        }
        Ok(true)
    }
}

impl Drop for App {
    fn drop(&mut self) {
        // Give the screen back before the taskbar returns to it.
        self.strips.clear();
        if !self.trial {
            taskbar::restore(&note());
        }
    }
}

/// Where each part of the settings window is, in units of the interface, from
/// the window's corner: one rectangle per row, and the two buttons at the
/// bottom. Pure, so the click and key handling is tested without a window.
fn settings_parts(w: f32, h: f32) -> (Vec<Rect>, Rect, Rect) {
    let rows = (0..settings::ROWS.len())
        .map(|i| rect(36.0, 64.0 + i as f32 * SET_ROW, w - 72.0, SET_ROW - 8.0))
        .collect();
    let save = rect(36.0, h - 56.0, SET_BTN_W, SET_BTN_H);
    let restart = rect(w - 36.0 - SET_RESTART_W, h - 56.0, SET_RESTART_W, SET_BTN_H);
    (rows, save, restart)
}

/// The note the bottom line shows: that a restart is due when `live_glass` is
/// in the diff, else what the row the keyboard stands on takes. Pure, so the
/// rule is tested without a window.
fn settings_note(draft: &Config, cfg: &Config, sel: usize) -> String {
    if settings::changes(cfg, draft).needs_restart() {
        return "Live glass needs a restart to take effect".into();
    }
    match settings::ROWS.get(sel).map(|r| r.field) {
        Some(Field::Name) => "The name of your system, shown in the menu bar".into(),
        Some(Field::Wallpaper) => format!(
            "A painted name — {} — or the path of a picture",
            settings::WALLPAPERS.join(", ")
        ),
        Some(Field::LiveGlass) => "Blur what is behind the glass; off paints plain panels".into(),
        Some(Field::SigninEnabled) => "Whether the sign-in gate stands at boot and on Lock".into(),
        Some(Field::SigninPicture) => "The path of a picture, or empty for a painted circle".into(),
        Some(Field::Autostart) => "Start Glass Window when you sign in".into(),
        None => String::new(),
    }
}

/// The text a field's row holds in a config, or `None` for a field that is not
/// a line of text.
fn text_of(cfg: &Config, field: Field) -> Option<&str> {
    match field {
        Field::Name => Some(&cfg.name),
        Field::Wallpaper => Some(&cfg.wallpaper),
        Field::SigninPicture => Some(&cfg.signin.picture),
        _ => None,
    }
}
/// The same line as a mutable one, for typing and erasing.
fn text_mut(cfg: &mut Config, field: Field) -> Option<&mut String> {
    match field {
        Field::Name => Some(&mut cfg.name),
        Field::Wallpaper => Some(&mut cfg.wallpaper),
        Field::SigninPicture => Some(&mut cfg.signin.picture),
        _ => None,
    }
}

/// Write `text` to `path` whole: first to a temporary name beside it, then
/// renamed over the old file. The rename is atomic on the same volume, so a
/// reader — the gate, which re-reads the config when it is raised — sees
/// either the old file or the new one, never half of either. A failed rename
/// removes the temporary and leaves the old file standing.
fn write_whole(path: &Path, text: &str) {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    if std::fs::write(&tmp, text)
        .and_then(|_| std::fs::rename(&tmp, path))
        .is_err()
    {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// A line of text cut short, with an ellipsis, so that it fits `width`.
fn fit(gfx: &Gfx, text: &str, width: f32, size: f32, weight: u16) -> String {
    let wide = gfx.measure(text, size, weight);
    if wide <= width || wide <= 0.0 {
        return text.into();
    }
    let keep = (text.chars().count() as f32 * width / wide)
        .floor()
        .max(1.0) as usize;
    let mut s: String = text.chars().take(keep).collect();
    s.push('…');
    s
}

/// Put text on the clipboard, replacing whatever was there.
fn copy(text: &str) {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    unsafe {
        if OpenClipboard(None).is_err() || EmptyClipboard().is_err() {
            return;
        }
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        if let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
            let ptr = GlobalLock(mem);
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr as *mut u16, wide.len());
                let _ = GlobalUnlock(mem);
            }
            let _ = SetClipboardData(13, Some(HANDLE(mem.0)));
        }
        let _ = CloseClipboard();
    }
}

/// The address of a web search for `phrase`, every byte that is not safe put as `%xx`.
fn web(phrase: &str) -> String {
    let mut q = String::new();
    for b in phrase.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                q.push(b as char)
            }
            b' ' => q.push('+'),
            _ => q.push_str(&format!("%{b:02X}")),
        }
    }
    format!("https://www.google.com/search?q={q}")
}

/// Run until the user leaves.
pub fn run(trial: bool) -> Result<()> {
    win::register()?;
    let host = win::host(true)?;
    // A thread of its own watches the volume of the sound endpoint. Watching is
    // a courtesy, not a necessity: a machine with no sound, or one where the
    // thread cannot start, runs on without it, so a failure here is let pass.
    let _ = win::volume(host);
    // A thread of its own watches the Windows key, but only when we are in charge of the screen.
    if !trial {
        win::hook(host)?;
    }
    let mut app = App::new(trial)?;
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            while let Some(e) = win::next() {
                if !app.on(e)? {
                    return Ok(());
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gate_is_due_when_its_marker_stands_and_none_is_alive() {
        assert!(gate_due(true, false), "a dead gate leaves its marker");
        assert!(!gate_due(true, true), "a gate that is up is left alone");
        assert!(!gate_due(false, false), "no marker, no gate");
        assert!(!gate_due(false, true));
    }

    #[test]
    fn the_normal_path_is_untouched_by_the_counter() {
        let mut g = GateStrikes::default();
        // No marker: nothing is ever raised, with or without a gate alive.
        assert!(!g.step(false, false, 0));
        assert!(!g.step(false, true, 1_000));
        // A gate that is up is left alone.
        assert!(!g.step(true, true, 2_000));
        // A marker without a gate, and no strikes counted: the old rule raises.
        assert!(g.step(true, false, 3_000));
    }

    #[test]
    fn a_gate_that_never_shows_itself_earns_a_strike_when_the_window_runs_out() {
        let mut g = GateStrikes::default();
        let t = 1_000_000;
        assert!(
            g.step(true, false, t),
            "the marker stands and no gate lives"
        );
        g.note_raise(t);
        assert!(!g.step(true, false, t + 1_000), "the window still runs");
        assert!(!g.step(true, false, t + 4_999), "the window still runs");
        assert!(!g.step(true, false, t + 5_000), "the verdict, not a raise");
        assert_eq!(g.strikes, 1, "the gate never showed itself: a quick death");
        // The next look raises again, while the strikes have not run out.
        assert!(g.step(true, false, t + 6_000));
    }

    #[test]
    fn a_gate_that_dies_inside_the_window_counts_and_one_past_it_does_not() {
        let mut g = GateStrikes::default();
        let t = 0;
        assert!(g.step(true, false, t));
        g.note_raise(t);
        assert!(!g.step(true, true, t + 1_000), "the gate is up");
        // Gone by the next look, inside the five-second window: a quick death.
        assert!(!g.step(true, false, t + 3_000));
        assert_eq!(g.strikes, 1);
        // The next raise: the gate shows itself and lives past the window
        // before it dies — no strike, and the count stands as it was.
        let t1 = 10_000;
        assert!(g.step(true, false, t1));
        g.note_raise(t1);
        assert!(!g.step(true, true, t1 + 1_000));
        assert!(!g.step(true, false, t1 + 6_000));
        assert_eq!(
            g.strikes, 1,
            "a gate that lived past the window earns nothing"
        );
    }

    #[test]
    fn a_healthy_gate_resets_the_count() {
        let mut g = GateStrikes::default();
        // Two quick deaths first.
        for round in 0..2u64 {
            let raised = round * 10_000;
            assert!(g.step(true, false, raised));
            g.note_raise(raised);
            assert!(!g.step(true, false, raised + 5_000));
        }
        assert_eq!(g.strikes, 2);
        // Then a raise whose gate shows itself and lives past HEALTHY seconds.
        let t = 50_000;
        assert!(g.step(true, false, t));
        g.note_raise(t);
        assert!(!g.step(true, true, t + 1_000));
        assert!(!g.step(true, true, t + 1_000 + HEALTHY * 1000 - 1));
        assert_eq!(g.strikes, 2, "the healthy life is not complete yet");
        assert!(!g.step(true, true, t + 1_000 + HEALTHY * 1000));
        assert_eq!(g.strikes, 0, "a healthy life resets the count");
    }

    #[test]
    fn three_quick_deaths_and_the_watch_gives_up() {
        let mut g = GateStrikes::default();
        for round in 0..3u64 {
            let raised = round * 10_000;
            assert!(g.step(true, false, raised), "the watch raises");
            g.note_raise(raised);
            assert!(!g.step(true, false, raised + 5_000), "the window runs out");
            assert_eq!(g.strikes, round as u32 + 1);
        }
        // The marker stands, the gate is due by the old rule — and the watch
        // stays silent: the give-up does not wear off with time.
        assert!(!g.step(true, false, 30_000));
        assert!(!g.step(true, false, 90_000));
    }

    #[test]
    fn a_clean_lift_resets_the_count_and_rearms_the_watch() {
        let mut g = GateStrikes::default();
        // Two quick deaths.
        for round in 0..2u64 {
            let raised = round * 10_000;
            assert!(g.step(true, false, raised));
            g.note_raise(raised);
            assert!(!g.step(true, false, raised + 5_000));
        }
        assert_eq!(g.strikes, 2);
        // A raise whose gate lifts cleanly: the marker is gone by the next look.
        let t = 50_000;
        assert!(g.step(true, false, t));
        g.note_raise(t);
        assert!(!g.step(false, false, t + 2_000), "a clean lift");
        assert_eq!(g.strikes, 0, "the clean lift resets the count");
        // The watch is armed again: a marker that stands is raised once more.
        assert!(g.step(true, false, t + 3_000));
    }

    #[test]
    fn a_manual_gate_that_lives_healthy_rearms_a_given_up_watch() {
        let mut g = GateStrikes::default();
        // Three quick deaths: the watch gives up, and the marker stands.
        for round in 0..3u64 {
            let raised = round * 10_000;
            assert!(g.step(true, false, raised));
            g.note_raise(raised);
            assert!(!g.step(true, false, raised + 5_000));
        }
        assert!(!g.step(true, false, 90_000), "the watch stays silent");
        // The owner asks for a gate by hand; the raise is noted and watched.
        let t = 100_000;
        g.note_raise(t);
        assert!(!g.step(true, true, t + 1_000), "the manual gate is up");
        assert!(!g.step(true, true, t + 1_000 + HEALTHY * 1000));
        assert_eq!(g.strikes, 0, "a healthy manual gate re-arms the watch");
        // A marker that stands is raised by the watch again.
        assert!(g.step(true, false, t + 200_000));
    }

    #[test]
    fn a_second_raise_note_leaves_the_watched_gate_unpushed() {
        let mut g = GateStrikes::default();
        let t = 1_000;
        g.note_raise(t);
        // A second raise is noted while the first is still being watched: the
        // watch raises one gate at a time, so the note lands on the gate
        // already watched and leaves its time standing.
        g.note_raise(t + 2_000);
        assert_eq!(
            g.raised.as_ref().map(|r| r.at),
            Some(t),
            "the watched gate keeps its raise time"
        );
        // The verdict counts from the first raise: when the window runs out,
        // the quick death earns its strike — it does not wait for the second
        // note's time.
        assert!(!g.step(true, false, t + GATE_QUICK_MS), "the verdict");
        assert_eq!(g.strikes, 1);
    }

    #[test]
    fn a_manual_gate_that_quick_dies_past_the_limit_and_the_watch_stays_silent() {
        let mut g = GateStrikes::default();
        // Three quick deaths: the watch gives up, and the marker stands.
        for round in 0..3u64 {
            let raised = round * 10_000;
            assert!(g.step(true, false, raised), "the watch raises");
            g.note_raise(raised);
            assert!(!g.step(true, false, raised + 5_000));
        }
        assert_eq!(g.strikes, 3, "the watch gives up");
        // The owner asks for a gate by hand — never refused — and it dies
        // almost at once: the quick death is counted all the same, and the
        // count passes the limit.
        let t = 50_000;
        g.note_raise(t);
        assert!(!g.step(true, false, t + 5_000), "the verdict, not a raise");
        assert_eq!(g.strikes, 4, "the count passes the limit");
        // The watch stays silent: the marker stands, the gate is due by the
        // old rule — and the limit is passed, now and later.
        assert!(!g.step(true, false, t + 6_000));
        assert!(!g.step(true, false, t + 200_000));
    }

    #[test]
    fn the_save_writes_whole_and_leaves_no_temporary() {
        let dir = std::env::temp_dir().join("glass-write-whole-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        write_whole(&path, "first");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first");
        // The old file is replaced whole, and the temporary name is gone.
        write_whole(&path, "second");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
        assert!(!dir.join("config.toml.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_settings_parts_stand_inside_the_window_and_do_not_overlap() {
        let (w, h) = (SET_W + 2.0 * SET_EDGE, SET_H + 2.0 * SET_EDGE);
        let (rows, save, restart) = settings_parts(w, h);
        assert_eq!(rows.len(), settings::ROWS.len());
        for r in &rows {
            assert!(
                r.x >= SET_EDGE && r.x + r.w <= w - SET_EDGE,
                "a row stands inside"
            );
            assert!(
                r.y >= SET_EDGE && r.y + r.h <= h - SET_EDGE,
                "a row stands inside"
            );
        }
        for pair in rows.windows(2) {
            assert!(
                pair[0].y + pair[0].h <= pair[1].y,
                "the rows do not overlap"
            );
        }
        for b in [save, restart] {
            assert!(b.x >= SET_EDGE && b.x + b.w <= w - SET_EDGE);
            assert!(b.y >= SET_EDGE && b.y + b.h <= h - SET_EDGE);
        }
        assert!(save.x + save.w <= restart.x, "the buttons do not overlap");
    }

    #[test]
    fn the_note_says_when_a_restart_is_due_and_else_what_a_row_takes() {
        let cfg = Config::default();
        let draft = Config {
            live_glass: false,
            ..Default::default()
        };
        assert_eq!(
            settings_note(&draft, &cfg, 0),
            "Live glass needs a restart to take effect",
            "the restart note wins over every row's hint"
        );
        let draft = Config::default();
        assert_eq!(
            settings_note(&draft, &cfg, 1),
            "A painted name — aurora, dusk, moss — or the path of a picture"
        );
        assert!(settings_note(&draft, &cfg, 4).contains("painted circle"));
        assert!(
            settings_note(&draft, &cfg, 5).contains("sign in"),
            "the start-with-Windows row says what it does"
        );
        assert_eq!(settings_note(&draft, &cfg, 99), "");
    }
}
