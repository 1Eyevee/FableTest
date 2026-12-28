//! Search: what the glass field finds — a sum, the apps, the files, the settings, and the web.
use crate::apps;
use glass_core::search::rank;
use std::path::Path;

/// One line the search can offer.
pub struct Hit {
    /// What is shown: the sum's answer, an app's name, a file's name.
    pub title: String,
    /// The smaller line under it: where a file is, or what kind of thing this is.
    pub note: String,
    /// What activating it does.
    pub act: Act,
}

/// What activating a line does: open a path, copy the answer of a sum, or search the web.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Open(String),
    Copy(String),
    Web(String),
}

/// The settings worth finding, by the words that look for them: words, label, and the place
/// Settings opens. An address that does not exist only opens Settings itself.
const SETTINGS: &[(&str, &str, &str)] = &[
    (
        "wi-fi wifi network internet",
        "Wi-Fi",
        "ms-settings:network-wifi",
    ),
    ("bluetooth", "Bluetooth", "ms-settings:bluetooth"),
    ("sound volume audio", "Sound", "ms-settings:sound"),
    (
        "brightness display screen monitor",
        "Display",
        "ms-settings:display",
    ),
    (
        "notifications",
        "Notifications",
        "ms-settings:notifications",
    ),
    (
        "apps installed uninstall",
        "Apps",
        "ms-settings:apps-features",
    ),
    (
        "windows update",
        "Windows Update",
        "ms-settings:windowsupdate",
    ),
    ("about pc rename device", "About", "ms-settings:about"),
    (
        "wallpaper background personalise personalize",
        "Personalisation",
        "ms-settings:personalization-background",
    ),
    (
        "power battery sleep",
        "Power & battery",
        "ms-settings:power-battery",
    ),
];

/// Everything the search has for `query`, best first. An empty query finds nothing.
pub fn collect(query: &str) -> Vec<Hit> {
    let q = query.trim();
    if q.is_empty() {
        return vec![];
    }
    let mut out = vec![];
    // A sum, if that is what was typed.
    if let Some(v) = glass_core::search::sum(q) {
        out.push(Hit {
            title: v.to_string(),
            note: "Sum".into(),
            act: Act::Copy(v.to_string()),
        });
    }
    // The apps of the Start menu, each name once, the best matches first.
    let apps = apps::start_menu();
    let names: Vec<String> = apps.iter().map(|a| apps::shown(a)).collect();
    let mut seen = std::collections::HashSet::new();
    for i in glass_core::launcher::filter(&names, q)
        .into_iter()
        .filter(|i| seen.insert(names[*i].to_lowercase()))
        .take(6)
    {
        out.push(Hit {
            title: names[i].clone(),
            note: "Application".into(),
            act: Act::Open(apps[i].clone()),
        });
    }
    // The files of the places people keep things, once there are two letters to go on.
    if q.chars().count() >= 2 {
        let mut n = 0;
        for (name, path, where_) in files(q) {
            out.push(Hit {
                title: name,
                note: where_,
                act: Act::Open(path),
            });
            n += 1;
            if n == 6 {
                break;
            }
        }
    }
    // The settings.
    for (words, label, place) in SETTINGS {
        if words.split(' ').any(|w| rank(w, q).is_some_and(|r| r <= 2))
            || rank(label, q).is_some_and(|r| r <= 2)
        {
            out.push(Hit {
                title: (*label).into(),
                note: "Settings".into(),
                act: Act::Open((*place).into()),
            });
        }
    }
    // And the web, last.
    out.push(Hit {
        title: format!("Search the web for “{q}”"),
        note: "Web".into(),
        act: Act::Web(q.into()),
    });
    out
}

/// The files whose names match `q`, in the places people keep things: this user's Desktop,
/// Documents, Downloads, Pictures, Music and Videos, a few folders deep. Best matches first,
/// and never more than a few thousand files looked at.
fn files(q: &str) -> Vec<(String, String, String)> {
    let Some(home) = std::env::var_os("USERPROFILE") else {
        return vec![];
    };
    let mut found = vec![];
    let mut looked = 0usize;
    for sub in [
        "Desktop",
        "Documents",
        "Downloads",
        "Pictures",
        "Music",
        "Videos",
    ] {
        scan(&Path::new(&home).join(sub), q, &mut found, &mut looked, 3);
    }
    // The best matches first, and within them by name.
    found.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    found
        .into_iter()
        .map(|(_, name, path)| {
            let where_ = Path::new(&path)
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            (name, path, where_)
        })
        .collect()
}

fn scan(dir: &Path, q: &str, found: &mut Vec<(u8, String, String)>, looked: &mut usize, depth: u8) {
    if depth == 0 || *looked > 4000 || found.len() >= 60 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            scan(&p, q, found, looked, depth - 1);
        } else {
            *looked += 1;
            let name = p
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            if let Some(r) = rank(&name, q) {
                found.push((r, name, p.to_string_lossy().into_owned()));
                if found.len() >= 60 {
                    return;
                }
            }
        }
    }
}
