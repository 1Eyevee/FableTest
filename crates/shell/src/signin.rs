//! The gate window: a full-screen glass cover over the already-unlocked session. It shows the
//! account's picture and name, a glass password field with a blinking caret, the hint line, and
//! the three power buttons. The right password — or a stored one in the setup flow — lifts the
//! cover and ends the program; Escape ends the gate without lifting it.

use crate::app;
use crate::auth::{self, AccountInfo};
use crate::gfx::{rect, Align, Color, Gfx, Pixels, Rect};
use crate::glass::Glass;
use crate::win::{self, Ev};
use glass_core::config::Config;
use glass_core::signin::{self, GateLayout, GateState};
use std::path::{Path, PathBuf};
use windows::core::{Result, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, GENERIC_READ};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory2, GUID_WICPixelFormat32bppBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Threading::{CreateMutexW, OpenMutexW, MUTEX_ALL_ACCESS};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, SetTimer, TranslateMessage, MSG,
};

/// What a finished line asks the world to do: nothing, store a new password, or
/// check a typed one against the stored one.
#[derive(Debug, PartialEq)]
enum Ask {
    Nothing,
    Store(String),
    Verify(String),
}

/// The note the setup flow shows when the credential file is there but could
/// not be read: the owner chooses a new password, and is told why.
const CORRUPT_FILE_NOTE: &str = "the stored Glass password could not be read — choose a new one";

/// The gate's own state, apart from its window: what is typed, the first line of a
/// setup awaiting its second, and the note the hint line shows. It is pure: the
/// window asks the world what `enter` returns and tells the answer back with
/// `answered`, so every rule here can be tested without a window.
struct Gate {
    state: GateState,
    typed: String,
    first: Option<String>,
    note: String,
}

impl Gate {
    /// A gate with a readable credential asks for it; one without starts the
    /// setup flow. A file that is there but could not be read starts the setup
    /// flow too, and leaves a note, so the owner is not left choosing a new
    /// password without being told the old one could not be read.
    fn new(stored: auth::Stored) -> Gate {
        let state = match stored {
            auth::Stored::Usable => GateState::Locked {
                attempts: 0,
                cool_until_ms: 0,
            },
            auth::Stored::Absent | auth::Stored::Corrupt => GateState::Setup,
        };
        let note = if stored == auth::Stored::Corrupt {
            CORRUPT_FILE_NOTE.to_string()
        } else {
            String::new()
        };
        Gate {
            state,
            typed: String::new(),
            first: None,
            note,
        }
    }

    /// A character typed into the field. Control characters and typing during a
    /// cooldown are let pass; starting a new line clears the old note.
    fn type_char(&mut self, ch: char, now_ms: u64) {
        if !signin::accepts_input(&self.state, now_ms) || ch.is_control() {
            return;
        }
        if self.typed.is_empty() {
            self.note.clear();
        }
        self.typed.push(ch);
    }

    /// Backspace deletes one character; during a cooldown nothing is deleted.
    fn backspace(&mut self, now_ms: u64) {
        if signin::accepts_input(&self.state, now_ms) {
            self.typed.pop();
        }
    }

    /// Return was pressed. A finished line is handed to the world as `Store` or
    /// `Verify`; its answer comes back through `answered`.
    fn enter(&mut self, now_ms: u64) -> Ask {
        if !signin::accepts_input(&self.state, now_ms) || self.typed.is_empty() {
            return Ask::Nothing;
        }
        match self.state {
            GateState::Setup => match self.first.take() {
                // The first line is kept; the field waits for its second.
                None => {
                    self.first = Some(std::mem::take(&mut self.typed));
                    self.note.clear();
                    Ask::Nothing
                }
                // The same line twice: store it.
                Some(first) if first == self.typed => {
                    self.note.clear();
                    Ask::Store(std::mem::take(&mut self.typed))
                }
                // Not the same: the setup starts over.
                Some(_) => {
                    self.typed.clear();
                    self.note = "The two passwords were not the same".into();
                    Ask::Nothing
                }
            },
            _ => {
                self.note.clear();
                Ask::Verify(std::mem::take(&mut self.typed))
            }
        }
    }

    /// The world answered: `ok` true for a right password, or for a stored one.
    fn answered(&mut self, now_ms: u64, ok: bool) {
        self.typed.clear();
        if ok {
            self.state = signin::submit(&self.state, now_ms, true);
            self.note.clear();
            return;
        }
        match self.state {
            // Storing failed; the setup starts over, and the window says why.
            GateState::Setup => self.first = None,
            _ => {
                self.state = signin::submit(&self.state, now_ms, false);
                self.note = "Wrong password, try again".into();
            }
        }
    }

    /// A note for the hint line, for an error the window itself met.
    fn say(&mut self, text: &str) {
        self.note = text.into();
    }

    /// The hint line: the cooldown countdown while one runs, else the note, else
    /// what the gate asks for.
    fn hint(&self, now_ms: u64) -> String {
        let wait = signin::wait_ms(&self.state, now_ms);
        if wait > 0 {
            return format!("Wait {}s", wait.saturating_add(999) / 1000);
        }
        if !self.note.is_empty() {
            return self.note.clone();
        }
        match self.state {
            GateState::Open => String::new(),
            GateState::Setup if self.first.is_some() => "Type it again".into(),
            GateState::Setup => "Choose a Glass password".into(),
            GateState::Locked { .. } => "Enter your Glass password".into(),
        }
    }

    /// The field's content: one dot per character typed, never the character.
    fn masked(&self) -> String {
        signin::mask(self.typed.chars().count())
    }

    /// Whether the field takes typing now.
    fn accepts(&self, now_ms: u64) -> bool {
        signin::accepts_input(&self.state, now_ms)
    }

    /// Whether the gate is open: the right answer, or a stored password.
    fn open(&self) -> bool {
        self.state == GateState::Open
    }
}

/// How often the gate looks at the clock, in milliseconds: the caret blinks and
/// the countdown moves on this beat.
const TICK_MS: u32 = 500;
/// The caret's half-period, in milliseconds: it blinks twice a second.
const CARET_MS: u64 = 500;
/// The labels of the power buttons, in the order `layout().power` gives them.
const POWER: [&str; 3] = ["Sleep", "Restart", "Shut Down"];
/// The longest side a decoded picture keeps, in pixels: account pictures are
/// small, and a config path could name anything.
const MAX_SIDE: u32 = 512;

/// Milliseconds since the Unix epoch, the clock the gate's state keeps.
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Whether the caret shows at `now_ms`: it blinks on this beat.
fn caret_on(now_ms: u64) -> bool {
    now_ms / CARET_MS % 2 == 0
}

/// The config the gate reads: the same file the desktop keeps.
fn config() -> Config {
    Config::parse(&std::fs::read_to_string(app::dir().join("config.toml")).unwrap_or_default())
}

/// The mutex the gate holds while it is up. One gate at a time: a second
/// `--gate` sees it and ends, and the desktop asks `alive()` before starting one.
const SINGLE: &str = "GlassWindowGateSingle";

/// Whether a gate is up: the mutex exists while the gate program holds it, and
/// is gone when the gate ends or crashes. The desktop asks once a second, so a
/// gate that died leaves the session covered again.
pub fn alive() -> bool {
    let wide: Vec<u16> = SINGLE.encode_utf16().chain([0]).collect();
    unsafe {
        match OpenMutexW(MUTEX_ALL_ACCESS, false, PCWSTR::from_raw(wide.as_ptr())) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            Err(_) => false,
        }
    }
}

/// Removes the gate's marker when the gate program ends, on every way out but
/// a kill. The desktop reads the marker to know a gate should be up; a gate
/// that ended — by the password, by Escape, by the session ending — must not
/// leave it standing, or the desktop would raise a gate nobody asked for.
struct Marker;
impl Drop for Marker {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(app::gate_note());
    }
}

/// One of the gate's rectangles, in the units the painter works in.
fn at(r: glass_core::signin::Rect) -> Rect {
    rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32)
}

/// What the window shows: the gate's state, the account, its decoded picture, the
/// layout of the screen, and the button the pointer hovers over.
struct View {
    gate: Gate,
    acct: AccountInfo,
    picture: Option<Pixels>,
    layout: GateLayout,
    hover: Option<usize>,
}

/// How long the desktop's host window may be missing before the cover lifts.
/// The guard answers a crash in well under a second, so anything past this is
/// the desktop being gone for good: the hatch, a quit, or a guard that gave up.
const HOST_GRACE_MS: u64 = 5_000;

/// The desktop's host window, watched so the cover lifts when the desktop is
/// gone for good. The watch arms the first time the window is seen; a gate
/// raised with no desktop at all never arms, and never lifts on its own.
struct HostWatch {
    armed: bool,
    gone_since: Option<u64>,
}

/// What one look at the host window says: stay up, or lift the cover.
#[derive(PartialEq, Debug)]
enum Watch {
    Stay,
    Lift,
}

impl HostWatch {
    fn new(host_present: bool) -> Self {
        HostWatch {
            armed: host_present,
            gone_since: None,
        }
    }
    /// One look, at `now` milliseconds. The grace runs from the first miss;
    /// the window coming back resets it, so a crash the guard restarts never
    /// outlasts it.
    fn step(&mut self, host_present: bool, now: u64) -> Watch {
        if host_present {
            self.armed = true;
            self.gone_since = None;
            return Watch::Stay;
        }
        if !self.armed {
            return Watch::Stay;
        }
        let since = *self.gone_since.get_or_insert(now);
        if now.saturating_sub(since) >= HOST_GRACE_MS {
            Watch::Lift
        } else {
            Watch::Stay
        }
    }
}

/// Run the gate as its own program. It paints nothing and ends at once when
/// sign-in is turned off in the config, or when a gate is already up; otherwise
/// it raises the full-screen cover and stays until the password is right or
/// stored, until Escape, until the desktop is gone — the hatch, a quit, or a
/// guard that gave up — or until Windows ends the session.
pub fn run() -> Result<()> {
    let name: Vec<u16> = SINGLE.encode_utf16().chain([0]).collect();
    unsafe {
        // One gate at a time: the mutex lives as long as this program does, and
        // a second gate ends at once instead of covering the first.
        let _gate = CreateMutexW(None, true, PCWSTR::from_raw(name.as_ptr()));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
    }
    let cfg = config();
    if !cfg.signin.enabled {
        // A marker a crashed gate left behind must not survive: the desktop
        // would raise a gate that ends at once, over and over.
        let _ = std::fs::remove_file(app::gate_note());
        return Ok(());
    }
    // From here on, every way out of this function removes the marker: the
    // password, Escape, the session ending, an error, or a panic. A kill leaves
    // it, and the desktop then starts a gate again.
    let _marker = Marker;
    let _ = std::fs::write(app::gate_note(), format!("{}\n", std::process::id()));
    // Decoding a picture needs COM on this thread; the call does nothing when the
    // thread already has it.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    win::register()?;
    let gfx = Gfx::new()?;
    let (w, h, k) = win::screen();
    let acct = auth::account();
    let mut view = View {
        gate: Gate::new(auth::stored()),
        picture: picture_of(&cfg, &acct),
        layout: signin::layout(w as f64 / k as f64, h as f64 / k as f64),
        acct,
        hover: None,
    };
    let mut glass = Glass::new(&gfx, (0, 0, w, h), k, true, cfg.live_glass)?;
    let mut shown = (view.gate.hint(now_ms()), caret_on(now_ms()));
    let mut watch = HostWatch::new(win::host_present());
    paint(&glass, &gfx, &view, now_ms())?;
    win::focus(glass.hwnd);
    unsafe {
        let _ = SetTimer(Some(win::hwnd(glass.hwnd)), 1, TICK_MS, None);
    }
    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        while let Some(e) = win::next() {
            let now = now_ms();
            match e {
                Ev::Char(h, c) if h == glass.hwnd => {
                    if let Some(ch) = char::from_u32(c as u32) {
                        view.gate.type_char(ch, now);
                        paint(&glass, &gfx, &view, now)?;
                    }
                }
                Ev::Key(h, vk) if h == glass.hwnd => match vk {
                    // Escape ends the gate; the session underneath stays as it was.
                    0x1B => return Ok(()),
                    0x08 => {
                        view.gate.backspace(now);
                        paint(&glass, &gfx, &view, now)?;
                    }
                    0x0D => {
                        submit(&mut view.gate, now);
                        if view.gate.open() {
                            return Ok(());
                        }
                        paint(&glass, &gfx, &view, now)?;
                    }
                    _ => {}
                },
                // Only the left button presses a power line; a right click does
                // nothing here, so a stray button cannot shut the PC down.
                Ev::Down(h, false, x, y) if h == glass.hwnd => {
                    let (ux, uy) = (x as f32 / k, y as f32 / k);
                    if let Some(i) = view
                        .layout
                        .power
                        .iter()
                        .position(|b| at(*b).contains(ux, uy))
                    {
                        match i {
                            0 => app::sleep(),
                            1 => app::restart(),
                            _ => app::shutdown(),
                        }
                    }
                }
                Ev::Move(h, x, y) if h == glass.hwnd => {
                    let (ux, uy) = (x as f32 / k, y as f32 / k);
                    let hover = view
                        .layout
                        .power
                        .iter()
                        .position(|b| at(*b).contains(ux, uy));
                    if hover != view.hover {
                        view.hover = hover;
                        paint(&glass, &gfx, &view, now)?;
                    }
                }
                Ev::Leave(h) if h == glass.hwnd => {
                    if view.hover.take().is_some() {
                        paint(&glass, &gfx, &view, now)?;
                    }
                }
                Ev::Timer => {
                    // The desktop gone for good lifts the cover: the hatch, a
                    // quit, or a guard that gave up. A crash the guard answers
                    // in well under a second never outlasts the grace.
                    if watch.step(win::host_present(), now) == Watch::Lift {
                        return Ok(());
                    }
                    let hint = view.gate.hint(now);
                    let blink = caret_on(now);
                    // Only a changed hint, or a caret flip while the field takes
                    // typing, is worth a repaint.
                    if hint != shown.0 || (view.gate.accepts(now) && blink != shown.1) {
                        shown = (hint, blink);
                        paint(&glass, &gfx, &view, now)?;
                    }
                }
                Ev::Display => {
                    let (dw, dh, dk) = win::screen();
                    glass.place((0, 0, dw, dh))?;
                    view.layout = signin::layout(dw as f64 / dk as f64, dh as f64 / dk as f64);
                    paint(&glass, &gfx, &view, now)?;
                }
                // The gate does not close when the pointer turns elsewhere, and the
                // Windows key and Alt+Tab hooks are not installed in this program;
                // the rest is none of its business. Windows ending the session ends
                // it too.
                Ev::Quit | Ev::Ending => return Ok(()),
                _ => {}
            }
        }
    }
    Ok(())
}

/// Hand a finished line to the world: store a new password, or check a typed one,
/// and tell the gate the answer back. A password that cannot be checked counts as
/// wrong, so a broken check can never open the gate.
fn submit(gate: &mut Gate, now: u64) {
    match gate.enter(now) {
        Ask::Nothing => {}
        Ask::Store(pw) => match auth::set_credential(&pw) {
            Ok(()) => gate.answered(now, true),
            Err(e) => {
                gate.answered(now, false);
                gate.say(&format!("could not store the password: {e}"));
            }
        },
        Ask::Verify(pw) => match auth::verify(&pw) {
            Ok(true) => gate.answered(now, true),
            Ok(false) => gate.answered(now, false),
            // A check that cannot run counts as wrong, so a broken gate can never
            // open; the note says why, instead of blaming the password.
            Err(e) => {
                gate.answered(now, false);
                gate.say(&format!("the password could not be checked: {e}"));
            }
        },
    }
}

/// The picture to show on the gate: the one the config names, else the newest the
/// account folders hold. None when there is none, or it cannot be read; the gate
/// then paints a circle with the account's initial.
fn picture_of(cfg: &Config, acct: &AccountInfo) -> Option<Pixels> {
    let named = cfg.signin.picture.trim();
    let path = if named.is_empty() {
        acct.picture.clone()?
    } else {
        PathBuf::from(named)
    };
    decode(&path)
}

/// Decode a picture file: its centre cropped to a square of at most `MAX_SIDE`,
/// cut to a circle with an antialiased edge, and premultiplied, so the graphics
/// card shows it round and soft-edged. None when the file is not a picture this
/// machine can read.
fn decode(path: &Path) -> Option<Pixels> {
    let factory: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory2, None, CLSCTX_INPROC_SERVER).ok()? };
    let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain([0]).collect();
    let decoder = unsafe {
        factory
            .CreateDecoderFromFilename(
                PCWSTR::from_raw(wide.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?
    };
    let frame = unsafe { decoder.GetFrame(0).ok()? };
    let converter = unsafe { factory.CreateFormatConverter().ok()? };
    unsafe {
        let _ = converter.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        );
    };
    let src: &IWICBitmapSource = (&converter).into();
    let (mut w, mut h) = (0u32, 0u32);
    unsafe {
        let _ = src.GetSize(&mut w, &mut h);
    }
    if w == 0 || h == 0 {
        return None;
    }
    let side = w.min(h).min(MAX_SIDE);
    let crop = WICRect {
        X: ((w - side) / 2) as i32,
        Y: ((h - side) / 2) as i32,
        Width: side as i32,
        Height: side as i32,
    };
    let mut bgra = vec![0u8; (side * side * 4) as usize];
    unsafe {
        src.CopyPixels(&crop, side * 4, &mut bgra).ok()?;
    }
    Some(circle(bgra, side))
}

/// Cut a square of BGRA pixels to a circle: every pixel outside the circle turns
/// transparent, the edge fades over half a pixel, and the colours are multiplied
/// by their opacity, as the graphics card's bitmaps expect.
fn circle(bgra: Vec<u8>, side: u32) -> Pixels {
    let n = side as f64;
    let c = (n - 1.0) / 2.0;
    let r = n / 2.0;
    let mut out = bgra;
    for y in 0..side {
        for x in 0..side {
            let d = (((x as f64) - c).powi(2) + ((y as f64) - c).powi(2)).sqrt();
            // The edge fades over half a pixel, so the circle is not jagged.
            let cover = (r - d + 0.5).clamp(0.0, 1.0);
            let i = ((y * side + x) * 4) as usize;
            let a = out[i + 3] as f64 / 255.0 * cover;
            for j in 0..3 {
                let j = j as usize;
                out[i + j] = (out[i + j] as f64 * a).round() as u8;
            }
            out[i + 3] = (a * 255.0).round() as u8;
        }
    }
    Pixels {
        w: side,
        h: side,
        bgra: out,
    }
}

/// Paint the whole gate: the picture circle, the name, the field with its dots and
/// caret, the hint line, and the three power buttons.
fn paint(glass: &Glass, gfx: &Gfx, v: &View, now: u64) -> Result<()> {
    let (wu, hu) = glass.size();
    // The glass covers the whole window, square to the screen's edges.
    glass.shape(gfx, rect(-1.0, -1.0, wu + 2.0, hu + 2.0), 0.0)?;
    let l = v.layout;
    glass.paint(gfx, |p| {
        // The picture: the account's, in a circle, or a painted circle with its
        // initial when there is no picture to show.
        let c = l.picture;
        let side = (2.0 * c.r) as f32;
        let spot = rect((c.cx - c.r) as f32, (c.cy - c.r) as f32, side, side);
        match &v.picture {
            Some(px) => p.image("picture", px, spot, 1.0),
            None => {
                p.fill(spot, side / 2.0, Color(1.0, 1.0, 1.0, 0.16));
                if let Some(ch) = v
                    .acct
                    .display_name
                    .chars()
                    .next()
                    .and_then(|c| c.to_uppercase().next())
                {
                    p.text(
                        &ch.to_string(),
                        spot,
                        (c.r as f32 * 0.9).round(),
                        600,
                        Color::WHITE,
                        Align::Center,
                    );
                }
            }
        }
        p.text(
            &v.acct.display_name,
            at(l.name),
            (l.name.h * 0.66).round() as f32,
            600,
            Color::WHITE,
            Align::Center,
        );
        // The field: the glass box, the dots, and the caret that blinks while the
        // field takes typing.
        let f = at(l.field);
        let radius = (l.field.h / 3.0).min(12.0) as f32;
        p.fill(f, radius, Color(1.0, 1.0, 1.0, 0.1));
        let size = (l.field.h * 0.42).round() as f32;
        let dots = v.gate.masked();
        p.text(&dots, f, size, 400, Color::WHITE, Align::Center);
        if v.gate.accepts(now) && caret_on(now) {
            let wide = gfx.measure(&dots, size, 400);
            let mid = f.x + f.w / 2.0;
            let cx = if dots.is_empty() {
                mid
            } else {
                mid + wide / 2.0 + 2.0
            };
            let ch = (size * 1.2).min(f.h - 8.0);
            p.fill(
                rect(cx, f.y + (f.h - ch) / 2.0, 2.0, ch),
                1.0,
                Color::WHITE.alpha(0.85),
            );
        }
        p.text(
            &v.gate.hint(now),
            at(l.hint),
            (l.hint.h * 0.7).round() as f32,
            400,
            Color::WHITE.alpha(0.8),
            Align::Center,
        );
        // The power buttons, the one under the pointer a little brighter.
        let bsize = (l.power[0].h * 0.36).clamp(11.0, 16.0).round() as f32;
        for (i, b) in l.power.iter().enumerate() {
            let r = at(*b);
            let tint = if v.hover == Some(i) {
                Color(1.0, 1.0, 1.0, 0.22)
            } else {
                Color(1.0, 1.0, 1.0, 0.1)
            };
            p.fill(r, (l.power[0].h / 3.0).min(12.0) as f32, tint);
            p.text(POWER[i], r, bsize, 500, Color::WHITE, Align::Center);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::Stored;

    #[test]
    fn a_gate_with_no_desktop_never_lifts_on_its_own() {
        let mut w = HostWatch::new(false);
        for t in 0..60_000 {
            assert_eq!(w.step(false, t), Watch::Stay, "at {t} ms");
        }
    }
    #[test]
    fn the_cover_lifts_when_the_desktop_stays_gone() {
        let mut w = HostWatch::new(true);
        assert_eq!(w.step(false, 1_000), Watch::Stay);
        assert_eq!(w.step(false, 1_000 + HOST_GRACE_MS - 500), Watch::Stay);
        assert_eq!(w.step(false, 1_000 + HOST_GRACE_MS), Watch::Lift);
    }
    #[test]
    fn a_desktop_that_comes_back_resets_the_grace() {
        let mut w = HostWatch::new(true);
        w.step(false, 1_000);
        w.step(true, 2_000); // the guard restarted it in time
        assert_eq!(w.step(false, 3_000), Watch::Stay);
        assert_eq!(w.step(false, 3_000 + HOST_GRACE_MS - 1), Watch::Stay);
        assert_eq!(w.step(false, 3_000 + HOST_GRACE_MS), Watch::Lift);
    }
    #[test]
    fn a_desktop_seen_later_arms_the_watch() {
        let mut w = HostWatch::new(false);
        w.step(true, 500);
        assert_eq!(w.step(false, 1_000), Watch::Stay);
        assert_eq!(w.step(false, 1_000 + HOST_GRACE_MS), Watch::Lift);
    }

    /// Type a line, one character at a time.
    fn type_line(g: &mut Gate, line: &str, now: u64) {
        for ch in line.chars() {
            g.type_char(ch, now);
        }
    }

    #[test]
    fn the_setup_asks_for_its_line_twice_and_stores_the_same_one() {
        let mut g = Gate::new(Stored::Absent);
        assert_eq!(g.state, GateState::Setup);
        assert_eq!(g.hint(0), "Choose a Glass password");
        type_line(&mut g, "abc", 0);
        assert_eq!(g.masked(), "•••");
        assert_eq!(g.enter(0), Ask::Nothing);
        assert_eq!(g.first.as_deref(), Some("abc"));
        assert_eq!(g.typed, "");
        assert_eq!(g.hint(0), "Type it again");
        type_line(&mut g, "abc", 0);
        assert_eq!(g.enter(0), Ask::Store("abc".into()));
        g.answered(0, true);
        assert!(g.open());
        assert_eq!(g.hint(0), "");
    }

    #[test]
    fn a_setup_line_that_is_not_typed_twice_starts_over() {
        let mut g = Gate::new(Stored::Absent);
        type_line(&mut g, "abc", 0);
        g.enter(0);
        type_line(&mut g, "abd", 0);
        assert_eq!(g.enter(0), Ask::Nothing);
        assert_eq!(g.first, None);
        assert_eq!(g.typed, "");
        assert_eq!(g.hint(0), "The two passwords were not the same");
        // A failed store also starts over, and the window says why.
        type_line(&mut g, "abc", 0);
        g.enter(0);
        type_line(&mut g, "abc", 0);
        assert_eq!(g.enter(0), Ask::Store("abc".into()));
        g.answered(0, false);
        assert_eq!(g.first, None);
        assert!(!g.open());
        g.say("could not store the password");
        assert_eq!(g.hint(0), "could not store the password");
    }

    #[test]
    fn an_empty_line_is_never_asked_for() {
        let mut g = Gate::new(Stored::Absent);
        assert_eq!(g.enter(0), Ask::Nothing);
        let mut l = Gate::new(Stored::Usable);
        assert_eq!(l.enter(0), Ask::Nothing);
        type_line(&mut l, "x", 0);
        l.backspace(0);
        assert_eq!(l.enter(0), Ask::Nothing);
    }

    #[test]
    fn the_locked_gate_checks_and_counts() {
        let mut g = Gate::new(Stored::Usable);
        assert_eq!(g.hint(0), "Enter your Glass password");
        type_line(&mut g, "x", 0);
        assert_eq!(g.enter(0), Ask::Verify("x".into()));
        assert_eq!(g.typed, "", "the field empties while the check runs");
        g.answered(100, false);
        assert_eq!(
            g.state,
            GateState::Locked {
                attempts: 1,
                cool_until_ms: 0
            }
        );
        assert_eq!(g.hint(100), "Wrong password, try again");
        type_line(&mut g, "y", 100);
        assert_eq!(g.enter(100), Ask::Verify("y".into()));
        g.answered(200, true);
        assert!(g.open());
    }

    #[test]
    fn a_cooldown_silences_the_field_and_counts_down() {
        let mut g = Gate::new(Stored::Usable);
        for i in 0..5 {
            type_line(&mut g, "x", i as u64);
            g.enter(i as u64);
            g.answered(i as u64, false);
        }
        let wait = signin::wait_ms(&g.state, 4);
        assert_eq!(wait, 30_000, "the fifth wrong try cools for thirty seconds");
        assert_eq!(g.hint(4), "Wait 30s");
        assert_eq!(g.hint(1_004), "Wait 29s");
        assert!(!g.accepts(4));
        type_line(&mut g, "z", 4);
        g.backspace(4);
        assert_eq!(g.typed, "", "nothing is typed during the cooldown");
        assert_eq!(g.enter(4), Ask::Nothing);
        // Once the cooldown has ended, the field takes typing again.
        assert!(g.accepts(30_004));
        type_line(&mut g, "z", 30_004);
        assert_eq!(g.enter(30_004), Ask::Verify("z".into()));
    }

    #[test]
    fn control_characters_never_reach_the_field() {
        let mut g = Gate::new(Stored::Usable);
        g.type_char('\r', 0);
        g.type_char('\n', 0);
        g.type_char('\u{0}', 0);
        assert_eq!(g.typed, "");
        assert_eq!(g.masked(), "");
    }

    #[test]
    fn the_caret_blinks_twice_a_second() {
        assert!(caret_on(0));
        assert!(!caret_on(500));
        assert!(caret_on(1000));
    }

    #[test]
    fn the_circle_cuts_its_corners_and_premultiplies() {
        // An 8×8 opaque red square: the corners turn fully transparent, a pixel
        // near the edge keeps part of its colour, and the centre keeps all of it.
        // The colours are multiplied by the opacity that is left.
        let mut bgra = vec![0u8; 8 * 8 * 4];
        let (chunks, _) = bgra.as_chunks_mut::<4>();
        for px in chunks {
            px[2] = 255; // red
            px[3] = 255; // opaque
        }
        let px = circle(bgra, 8);
        assert_eq!((px.w, px.h), (8, 8));
        let at_px = |x: u32, y: u32| {
            let i = ((y * 8 + x) * 4) as usize;
            [px.bgra[i], px.bgra[i + 1], px.bgra[i + 2], px.bgra[i + 3]]
        };
        assert_eq!(at_px(0, 0), [0, 0, 0, 0], "the corner is cut away");
        assert_eq!(at_px(7, 7), [0, 0, 0, 0]);
        // The centre keeps its full red.
        assert_eq!(at_px(3, 3), [0, 0, 255, 255]);
        // A pixel near the edge keeps part of its red and part of its opacity.
        let edge = at_px(1, 0);
        assert!(edge[3] > 0 && edge[3] < 255, "the edge fades: {}", edge[3]);
        assert_eq!(edge[2], edge[3], "the red follows the opacity");
        assert_eq!(edge[0], 0);
        assert_eq!(edge[1], 0);
    }

    #[test]
    fn a_corrupt_file_starts_the_setup_with_a_note() {
        let mut g = Gate::new(Stored::Corrupt);
        assert_eq!(
            g.state,
            GateState::Setup,
            "the setup flow recovers a corrupt file"
        );
        assert_eq!(
            g.hint(0),
            CORRUPT_FILE_NOTE,
            "the note says the old password could not be read"
        );
        // The first character typed clears the note; the setup then goes on as
        // usual, and the gate opens on the newly stored password.
        type_line(&mut g, "a", 0);
        assert_eq!(g.hint(0), "Choose a Glass password");
        assert_eq!(g.enter(0), Ask::Nothing);
        type_line(&mut g, "a", 0);
        assert_eq!(g.enter(0), Ask::Store("a".into()));
        g.answered(0, true);
        assert!(g.open());
    }

    #[test]
    fn an_absent_file_starts_the_setup_in_silence() {
        let g = Gate::new(Stored::Absent);
        assert_eq!(g.state, GateState::Setup);
        assert_eq!(
            g.hint(0),
            "Choose a Glass password",
            "no note when there was never a file"
        );
    }
}
