//! The dock: which apps are in it, and where each icon sits while the pointer passes over.

/// An open window, as Windows reports it.
#[derive(Clone, Debug, PartialEq)]
pub struct Win {
    pub hwnd: isize,
    /// Full path of the program that owns it.
    pub exe: String,
}

/// One icon in the dock.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub exe: String,
    pub pinned: bool,
    pub windows: Vec<isize>,
}

/// Windows paths ignore case.
pub fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Pinned apps first, in their order, then running apps in the order they were first seen.
pub fn items(pins: &[String], wins: &[Win]) -> Vec<Item> {
    let mut out: Vec<Item> = pins
        .iter()
        .map(|p| Item {
            exe: p.clone(),
            pinned: true,
            windows: vec![],
        })
        .collect();
    for w in wins {
        match out.iter_mut().find(|i| same(&i.exe, &w.exe)) {
            Some(i) => i.windows.push(w.hwnd),
            None => out.push(Item {
                exe: w.exe.clone(),
                pinned: false,
                windows: vec![w.hwnd],
            }),
        }
    }
    out
}

/// How much the icon under the pointer grows.
pub const GROW: f32 = 1.5;
/// How many icons to each side of the pointer grow with it.
const REACH: f32 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    /// Left edge, measured from the middle of the dock.
    pub x: f32,
    pub size: f32,
}

/// Places `n` icons of size `icon` with `gap` between them, centred on 0. `pointer` is where the
/// pointer is on the same axis, if it is over the dock: icons near it grow and push the others apart.
pub fn slots(n: usize, icon: f32, gap: f32, pointer: Option<f32>) -> Vec<Slot> {
    let step = icon + gap;
    let rest = |i: usize| (i as f32 - (n as f32 - 1.0) / 2.0) * step;
    let sizes: Vec<f32> = (0..n)
        .map(|i| match pointer {
            Some(p) => {
                let d = ((rest(i) - p).abs() / (REACH * step)).min(1.0);
                // A cosine bell: full size under the pointer, resting size at the edge of its reach.
                icon * (1.0 + (GROW - 1.0) * 0.5 * (1.0 + (d * std::f32::consts::PI).cos()))
            }
            None => icon,
        })
        .collect();
    let total: f32 = sizes.iter().sum::<f32>() + gap * n.saturating_sub(1) as f32;
    let mut x = -total / 2.0;
    sizes
        .into_iter()
        .map(|size| {
            let s = Slot { x, size };
            x += size + gap;
            s
        })
        .collect()
}

/// Which icon is at `x`, measured from the middle of the dock.
pub fn hit(slots: &[Slot], x: f32) -> Option<usize> {
    slots.iter().position(|s| x >= s.x && x < s.x + s.size)
}

/// The widest the row can get, for sizing the window once.
pub fn widest(n: usize, icon: f32, gap: f32) -> f32 {
    n as f32 * (icon + gap) + (2.0 * REACH) * icon * (GROW - 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn win(hwnd: isize, exe: &str) -> Win {
        Win {
            hwnd,
            exe: exe.into(),
        }
    }
    #[test]
    fn pins_come_first_and_collect_their_windows() {
        let pins = vec![r"C:\a.exe".to_string(), r"C:\b.exe".to_string()];
        let v = items(
            &pins,
            &[
                win(1, r"C:\z.exe"),
                win(2, r"c:\B.EXE"),
                win(3, r"C:\z.exe"),
            ],
        );
        assert_eq!(
            v.iter().map(|i| i.exe.as_str()).collect::<Vec<_>>(),
            [r"C:\a.exe", r"C:\b.exe", r"C:\z.exe"]
        );
        assert_eq!(
            (
                v[0].windows.len(),
                v[1].windows.clone(),
                v[2].windows.clone()
            ),
            (0, vec![2], vec![1, 3])
        );
        assert!(v[1].pinned && !v[2].pinned);
    }
    #[test]
    fn a_resting_row_is_even_and_centred() {
        let s = slots(4, 48.0, 8.0, None);
        assert_eq!(s[0].x, -108.0);
        assert!(s.windows(2).all(|w| w[1].x - w[0].x == 56.0));
        assert_eq!(s[3].x + s[3].size, 108.0);
        assert!(slots(0, 48.0, 8.0, Some(3.0)).is_empty());
    }
    #[test]
    fn icons_grow_under_the_pointer_and_nowhere_else() {
        let s = slots(9, 48.0, 8.0, Some(0.0));
        assert!((s[4].size - 72.0).abs() < 0.01, "{s:?}");
        assert!(s[3].size < s[4].size && s[3].size > s[2].size);
        assert_eq!((s[0].size, s[8].size), (48.0, 48.0));
        // Still centred, never overlapping, and never wider than the window made for it.
        assert!((s[0].x + s[8].x + s[8].size).abs() < 0.01);
        assert!(s
            .windows(2)
            .all(|w| (w[1].x - w[0].x - w[0].size - 8.0).abs() < 0.01));
        for p in [-300.0, -100.0, 0.0, 250.0] {
            let s = slots(9, 48.0, 8.0, Some(p));
            assert!(s[8].x + s[8].size - s[0].x <= widest(9, 48.0, 8.0));
        }
    }
    #[test]
    fn a_click_finds_its_icon() {
        let s = slots(3, 48.0, 8.0, None);
        assert_eq!(
            (
                hit(&s, -80.0),
                hit(&s, 0.0),
                hit(&s, 79.0),
                hit(&s, -27.0),
                hit(&s, 500.0)
            ),
            (Some(0), Some(1), Some(2), None, None)
        );
    }
}
