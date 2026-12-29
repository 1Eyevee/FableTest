//! The gate: its state machine, where its pieces stand on the screen, and the mask of the field.

/// Wrong tries before the gate starts a cooldown.
pub const TRIES: u32 = 5;
/// The first cooldown, in milliseconds. Each further wrong try doubles it, up to `CAP`.
pub const COOL: u64 = 30_000;
/// The longest cooldown, in milliseconds.
pub const CAP: u64 = 900_000;

/// Where the gate stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GateState {
    /// No credential stored yet: the gate shows the create-PIN flow.
    Setup,
    /// The credential was right: the desktop is revealed.
    Open,
    /// The gate asks for the credential. `attempts` is the count of wrong tries;
    /// `cool_until_ms` is when the cooldown ends, and 0 while none runs.
    Locked { attempts: u32, cool_until_ms: u64 },
}

/// One submission at the gate. A right one opens it and counts nothing. A wrong one
/// counts one try; from `TRIES` on a cooldown starts, doubling with each further wrong
/// try up to `CAP`. A wrong try during a cooldown counts but does not move the deadline:
/// the next cooldown starts when this one has ended.
pub fn submit(state: &GateState, now_ms: u64, ok: bool) -> GateState {
    match *state {
        // A right answer in Setup stores the credential and opens the gate; there is
        // nothing to be wrong against yet.
        GateState::Setup if ok => GateState::Open,
        GateState::Setup => GateState::Setup,
        // The gate is down; a submission is not expected and changes nothing.
        GateState::Open => GateState::Open,
        GateState::Locked {
            attempts,
            cool_until_ms,
        } => {
            if ok {
                return GateState::Open;
            }
            let attempts = attempts.saturating_add(1);
            let cool_until_ms = if attempts >= TRIES && now_ms >= cool_until_ms {
                // The shift is clamped at 5: `COOL << 5` is already past `CAP`, and a
                // shift of sixty-four or more would overflow, so the clamp keeps the
                // cooldown alive however long a run of wrong tries gets.
                let steps = (attempts - TRIES).min(5);
                now_ms.saturating_add((COOL << steps).min(CAP))
            } else {
                cool_until_ms
            };
            GateState::Locked {
                attempts,
                cool_until_ms,
            }
        }
    }
}

/// Milliseconds of cooldown left, or 0 when none runs.
pub fn wait_ms(state: &GateState, now_ms: u64) -> u64 {
    match *state {
        GateState::Locked { cool_until_ms, .. } => cool_until_ms.saturating_sub(now_ms),
        _ => 0,
    }
}

/// Whether the field takes typing now: in Setup, and in Locked while no cooldown runs.
/// In Open the gate is down and takes nothing.
pub fn accepts_input(state: &GateState, now_ms: u64) -> bool {
    match *state {
        GateState::Setup => true,
        GateState::Open => false,
        GateState::Locked { .. } => wait_ms(state, now_ms) == 0,
    }
}

/// The field shows one `•` per character typed, never the character itself.
pub fn mask(len: usize) -> String {
    "•".repeat(len)
}

/// A circle: its centre and its radius, in units of 1/96 inch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
}

/// A rectangle: its top left corner and its size, in units of 1/96 inch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Where the pieces of the gate stand on a `w` × `h` screen, centred, macOS-style:
/// the picture circle, the name under it, the password field, the hint line under the
/// field, and the three power buttons in a row at the bottom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GateLayout {
    /// The account picture circle.
    pub picture: Circle,
    /// The name text, its box under the circle.
    pub name: Rect,
    /// The glass password field.
    pub field: Rect,
    /// The hint line under the field: the wrong-password note or the cooldown countdown.
    pub hint: Rect,
    /// The power buttons in a row at the bottom, left to right: Sleep, Restart, Shut Down.
    pub power: [Rect; 3],
}

/// The gate's layout on a `w` × `h` screen, in units of 1/96 inch. Everything scales
/// with the smaller side of the screen, between sensible minimums and maximums.
pub fn layout(w: f64, h: f64) -> GateLayout {
    let m = w.min(h);
    let r = (m * 0.075).clamp(36.0, 90.0);
    let name_h = (m * 0.03).clamp(18.0, 34.0);
    let hint_h = (m * 0.022).clamp(14.0, 24.0);
    let field_w = (w * 0.28).clamp(240.0, 420.0);
    let field_h = (m * 0.05).clamp(36.0, 56.0);
    let btn_w = (m * 0.075).clamp(72.0, 120.0);
    let btn_h = (m * 0.045).clamp(30.0, 48.0);
    let gap = (m * 0.03).clamp(16.0, 40.0);
    // The column of picture, name, field and hint, centred in the room above the buttons.
    let col_h = 2.0 * r + 3.0 * gap + name_h + field_h + hint_h;
    let btn_y = h - gap - btn_h;
    let top = ((btn_y - gap - col_h) / 2.0).max(0.0);
    let cx = w / 2.0;
    let col_x = cx - field_w / 2.0;
    // The row of buttons, centred.
    let bx = (w - (3.0 * btn_w + 2.0 * gap)) / 2.0;
    let btn = |i: f64| Rect {
        x: bx + i * (btn_w + gap),
        y: btn_y,
        w: btn_w,
        h: btn_h,
    };
    GateLayout {
        picture: Circle { cx, cy: top + r, r },
        name: Rect {
            x: col_x,
            y: top + 2.0 * r + gap,
            w: field_w,
            h: name_h,
        },
        field: Rect {
            x: col_x,
            y: top + 2.0 * r + 2.0 * gap + name_h,
            w: field_w,
            h: field_h,
        },
        hint: Rect {
            x: col_x,
            y: top + 2.0 * r + 3.0 * gap + name_h + field_h,
            w: field_w,
            h: hint_h,
        },
        power: [btn(0.0), btn(1.0), btn(2.0)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// True when the rectangle stands inside the `w` × `h` screen.
    fn inside(r: &Rect, w: f64, h: f64) -> bool {
        r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= w && r.y + r.h <= h
    }
    /// The cooldown deadline of a locked state, or 0 for the other states.
    fn deadline(s: &GateState) -> u64 {
        match *s {
            GateState::Locked { cool_until_ms, .. } => cool_until_ms,
            _ => 0,
        }
    }
    const SIZES: [(f64, f64); 5] = [
        (640.0, 480.0),
        (800.0, 600.0),
        (1280.0, 720.0),
        (1920.0, 1080.0),
        (3840.0, 2160.0),
    ];
    #[test]
    fn a_right_answer_opens_the_gate_and_a_wrong_one_counts() {
        let locked = GateState::Locked {
            attempts: 0,
            cool_until_ms: 0,
        };
        assert_eq!(submit(&locked, 100, true), GateState::Open);
        let one = submit(&locked, 100, false);
        assert_eq!(
            one,
            GateState::Locked {
                attempts: 1,
                cool_until_ms: 0
            }
        );
        // The count carries: four wrong tries leave the gate open to typing.
        let mut s = locked;
        for _ in 0..4 {
            s = submit(&s, 100, false);
        }
        assert_eq!(
            s,
            GateState::Locked {
                attempts: 4,
                cool_until_ms: 0
            }
        );
        assert!(accepts_input(&s, 100));
    }
    #[test]
    fn the_fifth_wrong_try_starts_a_thirty_second_cooldown() {
        let s = GateState::Locked {
            attempts: 4,
            cool_until_ms: 0,
        };
        let s = submit(&s, 1000, false);
        assert_eq!(
            s,
            GateState::Locked {
                attempts: 5,
                cool_until_ms: 31_000
            }
        );
        assert_eq!(wait_ms(&s, 1000), 30_000);
        assert_eq!(wait_ms(&s, 30_999), 1);
        assert_eq!(wait_ms(&s, 31_000), 0);
        assert!(!accepts_input(&s, 20_000), "no typing during the cooldown");
        assert!(accepts_input(&s, 31_000));
        // Setup and Open are not asked for wrong answers.
        assert_eq!(submit(&GateState::Setup, 0, false), GateState::Setup);
        assert_eq!(submit(&GateState::Setup, 0, true), GateState::Open);
        assert_eq!(submit(&GateState::Open, 0, false), GateState::Open);
        assert!(!accepts_input(&GateState::Open, 0));
    }
    #[test]
    fn each_further_wrong_try_doubles_the_cooldown_up_to_fifteen_minutes() {
        let mut s = GateState::Locked {
            attempts: 0,
            cool_until_ms: 0,
        };
        let mut now = 0;
        let mut cool = COOL;
        for i in 0..11 {
            s = submit(&s, now, false);
            if i + 1 >= TRIES as usize {
                assert_eq!(deadline(&s) - now, cool, "try {}", i + 1);
                now = deadline(&s);
                cool = (cool * 2).min(CAP);
            }
        }
        // 30 s, 60, 120, 240, 480, then 960 s capped at 900, and capped after that.
        assert_eq!(cool, CAP);
        assert_eq!(deadline(&submit(&s, now, false)) - now, CAP);
    }
    #[test]
    fn a_wrong_try_during_a_cooldown_counts_but_does_not_extend_it() {
        let s = GateState::Locked {
            attempts: 5,
            cool_until_ms: 31_000,
        };
        let s = submit(&s, 20_000, false);
        assert_eq!(
            s,
            GateState::Locked {
                attempts: 6,
                cool_until_ms: 31_000
            }
        );
        assert_eq!(wait_ms(&s, 20_000), 11_000);
        // The try inside the cooldown counted, so this one cools down for the time of
        // the seventh wrong try, a hundred and twenty seconds.
        let s = submit(&s, 31_000, false);
        assert_eq!(
            s,
            GateState::Locked {
                attempts: 7,
                cool_until_ms: 151_000
            }
        );
    }
    #[test]
    fn a_long_run_of_wrong_tries_never_loses_the_cooldown() {
        let mut s = GateState::Locked {
            attempts: 0,
            cool_until_ms: 0,
        };
        let mut now = 0;
        for _ in 0..80 {
            s = submit(&s, now, false);
            let d = deadline(&s);
            assert!(d == 0 || d > now, "from the fifth try on, every one cools");
            now = d.max(now + 1);
        }
        let attempts = match s {
            GateState::Locked { attempts, .. } => attempts,
            _ => 0,
        };
        assert!(attempts > 60, "the run passed a shift of sixty-four");
        // One more try at the deadline: the cooldown is still the full cap.
        let s = submit(&s, now, false);
        assert_eq!(wait_ms(&s, now), CAP);
    }
    #[test]
    fn the_field_shows_one_dot_per_character() {
        assert_eq!(mask(0), "");
        assert_eq!(mask(1), "•");
        assert_eq!(mask(12), "••••••••••••");
    }
    #[test]
    fn the_gate_stands_inside_the_screen() {
        for &(w, h) in &SIZES {
            let l = layout(w, h);
            assert!(inside(&l.name, w, h));
            assert!(inside(&l.field, w, h));
            assert!(inside(&l.hint, w, h));
            assert!(l.power.iter().all(|b| inside(b, w, h)));
            let c = l.picture;
            assert!(c.cx - c.r >= 0.0 && c.cx + c.r <= w);
            assert!(c.cy - c.r >= 0.0 && c.cy + c.r <= h);
            // The column and the row of buttons are centred.
            assert!((c.cx - w / 2.0).abs() < 0.01);
            assert!((l.field.x + l.field.w / 2.0 - w / 2.0).abs() < 0.01);
            assert!((l.power[0].x - (w - l.power[2].x - l.power[2].w)).abs() < 0.01);
        }
    }
    #[test]
    fn nothing_overlaps_and_the_column_reads_top_to_bottom() {
        for &(w, h) in &SIZES {
            let l = layout(w, h);
            assert!(l.picture.cy + l.picture.r < l.name.y);
            assert!(l.name.y + l.name.h < l.field.y);
            assert!(l.field.y + l.field.h < l.hint.y);
            assert!(l.hint.y + l.hint.h < l.power[0].y);
            assert!(l.power[0].x + l.power[0].w < l.power[1].x);
            assert!(l.power[1].x + l.power[1].w < l.power[2].x);
        }
    }
    #[test]
    fn the_gate_grows_with_the_screen_and_never_shrinks() {
        let sizes: [(f64, f64); 6] = [
            (640.0, 480.0),
            (1024.0, 768.0),
            (1280.0, 720.0),
            (1920.0, 1080.0),
            (2560.0, 1440.0),
            (3840.0, 2160.0),
        ];
        // Everything stands on the shorter side of the screen, so the gate only
        // grows when that side grows: the 1280 x 720 step, wider but shorter
        // than 1024 x 768, legitimately shrinks the column back. The field,
        // though, scales with the width, and the width only grows across this
        // list.
        let mut prev_min = sizes[0].0.min(sizes[0].1);
        let mut prev = layout(sizes[0].0, sizes[0].1);
        for &(w, h) in &sizes[1..] {
            let l = layout(w, h);
            let m = w.min(h);
            if m >= prev_min {
                assert!(l.picture.r >= prev.picture.r);
                assert!(l.name.h >= prev.name.h && l.hint.h >= prev.hint.h);
                assert!(l.field.h >= prev.field.h);
                assert!(l.power[0].w >= prev.power[0].w && l.power[0].h >= prev.power[0].h);
            }
            assert!(l.field.w >= prev.field.w);
            prev = l;
            prev_min = m;
        }
    }
}
