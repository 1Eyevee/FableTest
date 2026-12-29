//! The program: a menu bar along the top, a dock at the bottom, and the menus they open. One
//! thread waits for something to happen, changes what it knows, and repaints what that touches.
use crate::apps::{self, BIN};
use crate::gfx::{rect, Align, Color, Gfx, Pixels, Rect};
use crate::glass::Glass;
use crate::taskbar::{self, Strip};
use crate::win::{self, Ev};
use glass_core::config::Config;
use glass_core::dock::{self, Item, Slot};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use windows::core::Result;
use windows::Win32::System::Power::{GetSystemPowerStatus, SetSuspendState, SYSTEM_POWER_STATUS};
use windows::Win32::System::Shutdown::{
    ExitWindowsEx, LockWorkStation, EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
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

/// Where the program keeps its files: `%LOCALAPPDATA%\GlassDesktop`.
pub fn dir() -> PathBuf {
    let d =
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("GlassDesktop");
    let _ = std::fs::create_dir_all(&d);
    d
}
/// The note that exists while the Windows taskbar is hidden.
pub fn note() -> PathBuf {
    dir().join("taskbar.txt")
}

/// Something a click can ask for.
#[derive(Clone, Debug)]
enum Act {
    Open(String),
    Pin(String),
    Unpin(String),
    Close(String),
    Sleep,
    Restart,
    ShutDown,
    Lock,
    SignOut,
    Quit,
}

/// An open menu: lines to click, and `None` for a dividing line.
struct Menu {
    glass: Glass,
    rows: Vec<Option<(String, Act)>>,
    hover: Option<usize>,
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
        let (w, _, k) = win::screen();
        let bar = Glass::new(
            &gfx,
            (0, 0, w, (BAR_H * k).round() as i32),
            k,
            false,
            cfg.live_glass,
        )?;
        let dock = Glass::new(&gfx, (0, 0, 1, 1), k, false, cfg.live_glass)?;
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
            || self.menu.as_ref().is_some_and(|m| m.glass.hwnd == h)
    }

    /// Look at the other programs again, and repaint what changed.
    fn look(&mut self) -> Result<()> {
        let mut items = dock::items(&self.cfg.dock.pins, &apps::windows());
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
                "{}{}",
                battery().map_or(String::new(), |b| format!("{b}%      ")),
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
            line("Lock Screen", Act::Lock),
            line("Sign Out", Act::SignOut),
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
        if item.exe != BIN {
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

    fn save(&self) {
        let _ = std::fs::write(dir().join("config.toml"), self.cfg.to_text());
    }
    /// Returns `false` when the program should end.
    fn act(&mut self, a: Act) -> Result<bool> {
        let quiet = |exe: &str, arg: &str| {
            // 0x08000000: without a console window flashing up.
            let _ = std::process::Command::new(exe)
                .args(arg.split(' '))
                .creation_flags(0x0800_0000)
                .spawn();
        };
        match a {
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
            Act::Sleep => unsafe {
                SetSuspendState(false, false, false);
            },
            Act::Restart => quiet("shutdown.exe", "/r /t 0"),
            Act::ShutDown => quiet("shutdown.exe", "/s /t 0"),
            Act::Lock => unsafe {
                let _ = LockWorkStation();
            },
            Act::SignOut => unsafe {
                let _ = ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED);
            },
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
            Ev::Timer | Ev::Shell => {
                if !self.trial {
                    taskbar::keep_hidden(&note());
                }
                self.look()?;
            }
            Ev::Explorer => self.take_screen(),
            Ev::Display => {
                let (w, _, k) = win::screen();
                self.bar.place((0, 0, w, (BAR_H * k).round() as i32))?;
                self.bar.shape(
                    &self.gfx,
                    rect(-1.0, -1.0, w as f32 / k + 2.0, BAR_H + 1.0),
                    0.0,
                )?;
                self.paint_bar()?;
                self.place_dock()?;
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

/// Run until the user leaves.
pub fn run(trial: bool) -> Result<()> {
    win::register()?;
    let _host = win::host(true)?;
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
