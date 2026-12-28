//! The launcher: where each app icon sits in the full-screen grid, and which apps a query keeps.

/// One place in the grid, in units of the interface, from the top left of the launcher window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub x: f32,
    pub y: f32,
}

/// Places `n` icons of size `icon` in a grid that fits the `w` × `h` window, centred, with `top`
/// units kept free at the top for the search field. `gap` is the space between icons and `label`
/// the height of the name under each one.
pub fn grid(n: usize, w: f32, h: f32, top: f32, icon: f32, gap: f32, label: f32) -> Vec<Cell> {
    if n == 0 {
        return vec![];
    }
    let cw = icon + gap;
    let ch = icon + label + gap;
    // At least one column, however narrow the window is.
    let cols = (((w - 2.0 * gap).max(cw)) / cw).floor().max(1.0) as usize;
    let rows = n.div_ceil(cols) as f32;
    let x0 = ((w - (cols as f32 * cw - gap)).max(0.0)) / 2.0;
    let y0 = top + ((h - top - rows * ch + gap).max(0.0)) / 2.0;
    (0..n)
        .map(|i| Cell {
            x: x0 + (i % cols) as f32 * cw,
            y: y0 + (i / cols) as f32 * ch,
        })
        .collect()
}

/// The places of the apps whose names match `query`, the best matches first. One name per app, in
/// the order the apps are shown. An empty query keeps every app in its original order.
pub fn filter(names: &[String], query: &str) -> Vec<usize> {
    if query.is_empty() {
        return (0..names.len()).collect();
    }
    let mut v: Vec<(u8, String, usize)> = names
        .iter()
        .enumerate()
        .filter_map(|(i, n)| crate::search::rank(n, query).map(|r| (r, n.to_lowercase(), i)))
        .collect();
    v.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    v.into_iter().map(|t| t.2).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn the_grid_is_centred_and_keeps_its_room_at_the_top() {
        // A window two columns wide.
        let g = grid(4, 240.0, 800.0, 90.0, 64.0, 28.0, 16.0);
        // Two columns of two: the first row starts below the search field and is centred.
        assert_eq!(g[0].x, g[1].x - (64.0 + 28.0));
        assert_eq!(
            g[0].y,
            90.0 + (800.0 - 90.0 - (2.0 * (64.0 + 16.0 + 28.0) - 28.0)) / 2.0
        );
        assert_eq!(g[2].y - g[0].y, 64.0 + 16.0 + 28.0);
        assert_eq!(g[2].x, g[0].x);
        assert!(grid(0, 1000.0, 800.0, 90.0, 64.0, 28.0, 16.0).is_empty());
        // A narrow window still shows one column.
        let g = grid(3, 100.0, 800.0, 0.0, 64.0, 28.0, 16.0);
        assert_eq!((g[0].x, g[1].x, g[2].x), (g[0].x, g[0].x, g[0].x));
    }
    #[test]
    fn filtering_keeps_the_best_matches_first() {
        let n = names(&["Notepad", "Notes.txt", "Calculator", "Paint"]);
        assert_eq!(filter(&n, "note"), [0, 1]);
        assert_eq!(filter(&n, "cal"), [2]);
        assert_eq!(filter(&n, "zzz"), Vec::<usize>::new());
        // With nothing typed every app is kept, in its own order.
        assert_eq!(filter(&n, ""), [0, 1, 2, 3]);
    }
}
