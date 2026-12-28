//! The desktop: the files shown on it, their order, and where each icon sits.

/// One file on the desktop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    /// What is shown under the icon: the name, without a `.lnk` ending.
    pub name: String,
    /// The full path: it opens the file and gives its icon.
    pub path: String,
    /// Whether it is a folder.
    pub dir: bool,
}

/// Folders first, then everything else by name, ignoring case — as the macOS desktop keeps it.
pub fn sorted(mut v: Vec<File>) -> Vec<File> {
    v.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    v
}

/// Places `n` icons in the `w` × `h` area that starts at `left`, `top`: down the first column,
/// then the next, as the Windows desktop does it. `cw` × `ch` is one cell, in units of the
/// interface.
pub fn cells(n: usize, left: f32, top: f32, w: f32, h: f32, cw: f32, ch: f32) -> Vec<(f32, f32)> {
    let rows = (h / ch).floor().max(1.0) as usize;
    (0..n)
        .map(|i| {
            (
                left + (i / rows) as f32 * cw,
                top + (i % rows) as f32 * ch,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn f(name: &str, dir: bool) -> File {
        File {
            name: name.into(),
            path: format!(r"C:\Desktop\{name}"),
            dir,
        }
    }
    #[test]
    fn folders_come_first_and_names_ignore_case() {
        let v = sorted(vec![f("zebra", false), f("Apple", true), f("mango", false)]);
        assert_eq!(
            v.iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>(),
            ["Apple", "mango", "zebra"]
        );
    }
    #[test]
    fn icons_fill_the_first_column_before_the_next() {
        let c = cells(5, 20.0, 40.0, 800.0, 900.0, 90.0, 100.0);
        // Nine rows fit, so five icons stand in one column.
        assert_eq!(c.len(), 5);
        assert!(c.iter().all(|(x, _)| *x == 20.0));
        assert_eq!(c[1], (20.0, 140.0));
        // A column that is full starts the next one.
        let c = cells(5, 0.0, 0.0, 800.0, 250.0, 90.0, 100.0);
        assert_eq!(c[1], (0.0, 100.0));
        assert_eq!(c[2], (90.0, 0.0));
        assert_eq!(c[4], (180.0, 0.0));
    }
}