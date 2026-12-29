//! The settings window: which fields it shows, in what order, and which edit
//! applies while the program runs and which needs it to run again. Pure, like
//! the rest of the core: the window asks what `changes` says and acts on it.

use crate::config::Config;

/// One field of the config the window shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Field {
    /// The name of the system, shown in the logo menu.
    Name,
    /// The desktop wallpaper: a painted name or the path of a picture.
    Wallpaper,
    /// Whether the glass blurs what is behind it.
    LiveGlass,
    /// Whether the sign-in gate stands at boot and on Lock.
    SigninEnabled,
    /// The account picture for the gate: a path, or empty for a painted circle.
    SigninPicture,
    /// Start with Windows: not a field of the config — its state lives in the
    /// Run key, and the window reads and writes it live, without a restart.
    Autostart,
}

/// What a row's control is: a line of text the owner types, or a switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Toggle,
}

/// One row of the window: its field, its label, and its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub field: Field,
    pub label: &'static str,
    pub kind: Kind,
}

/// The rows in the order the window shows them. The dock's pins, icon size and
/// magnification stay where they are — right-click on the dock manages pins.
pub const ROWS: [Row; 6] = [
    Row {
        field: Field::Name,
        label: "Name",
        kind: Kind::Text,
    },
    Row {
        field: Field::Wallpaper,
        label: "Wallpaper",
        kind: Kind::Text,
    },
    Row {
        field: Field::LiveGlass,
        label: "Live glass",
        kind: Kind::Toggle,
    },
    Row {
        field: Field::SigninEnabled,
        label: "Sign-in",
        kind: Kind::Toggle,
    },
    Row {
        field: Field::SigninPicture,
        label: "Sign-in picture",
        kind: Kind::Text,
    },
    Row {
        field: Field::Autostart,
        label: "Start with Windows",
        kind: Kind::Toggle,
    },
];

/// The painted wallpapers the window names in its hint; anything else in the
/// row is taken as the path of a picture. These are the ones the desktop paints
/// (`desktop::wallpaper`); an unknown name falls back to the first.
pub const WALLPAPERS: [&str; 3] = ["aurora", "dusk", "moss"];

/// Which edits apply while the program runs (`live`) and which need it to run
/// again (`restart`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Fields that change without a restart: the app paints from the config
    /// every frame, and the gate re-reads the config when it is raised.
    pub live: Vec<Field>,
    /// Fields read once, when the windows are built: `live_glass` is read in
    /// `Glass::new`, so changing it means running the program again.
    pub restart: Vec<Field>,
}

impl Changes {
    /// Whether nothing changed at all.
    pub fn is_empty(&self) -> bool {
        self.live.is_empty() && self.restart.is_empty()
    }
    /// Whether any change needs the program to run again.
    pub fn needs_restart(&self) -> bool {
        !self.restart.is_empty()
    }
}

/// What changed between two configs, split by how it applies. Only the fields
/// the window shows are classified; the dock's fields are not rows of it, and
/// `Field::Autostart` is no field of the config at all — its state lives in
/// the Run key, so it is never part of a diff.
pub fn changes(old: &Config, new: &Config) -> Changes {
    let mut c = Changes::default();
    if old.name != new.name {
        c.live.push(Field::Name);
    }
    if old.wallpaper != new.wallpaper {
        c.live.push(Field::Wallpaper);
    }
    if old.live_glass != new.live_glass {
        c.restart.push(Field::LiveGlass);
    }
    if old.signin.enabled != new.signin.enabled {
        c.live.push(Field::SigninEnabled);
    }
    if old.signin.picture != new.signin.picture {
        c.live.push(Field::SigninPicture);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Signin;

    #[test]
    fn an_unchanged_config_changes_nothing() {
        let c = changes(&Config::default(), &Config::default());
        assert!(c.is_empty());
        assert!(!c.needs_restart());
    }

    #[test]
    fn each_live_field_lands_in_the_live_list() {
        let n = Config {
            name: "Other".into(),
            ..Default::default()
        };
        assert_eq!(changes(&Config::default(), &n).live, vec![Field::Name]);
        let w = Config {
            wallpaper: "dusk".into(),
            ..Default::default()
        };
        assert_eq!(changes(&Config::default(), &w).live, vec![Field::Wallpaper]);
        let s = Config {
            signin: Signin {
                enabled: false,
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(
            changes(&Config::default(), &s).live,
            vec![Field::SigninEnabled]
        );
        let p = Config {
            signin: Signin {
                picture: "a.png".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(
            changes(&Config::default(), &p).live,
            vec![Field::SigninPicture]
        );
    }

    #[test]
    fn live_glass_needs_a_restart_and_nothing_else_does() {
        let g = Config {
            live_glass: false,
            ..Default::default()
        };
        let c = changes(&Config::default(), &g);
        assert!(c.live.is_empty());
        assert_eq!(c.restart, vec![Field::LiveGlass]);
        assert!(c.needs_restart());
    }

    #[test]
    fn a_mixed_diff_splits_between_the_two_lists() {
        let n = Config {
            name: "Other".into(),
            live_glass: false,
            signin: Signin {
                picture: "a.png".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let c = changes(&Config::default(), &n);
        assert_eq!(c.live, vec![Field::Name, Field::SigninPicture]);
        assert_eq!(c.restart, vec![Field::LiveGlass]);
        assert!(!c.is_empty());
    }

    #[test]
    fn the_rows_show_every_field_once() {
        let mut shown: Vec<Field> = ROWS.iter().map(|r| r.field).collect();
        shown.sort();
        let mut all = vec![
            Field::Name,
            Field::Wallpaper,
            Field::LiveGlass,
            Field::SigninEnabled,
            Field::SigninPicture,
            Field::Autostart,
        ];
        all.sort();
        assert_eq!(shown, all);
    }
}
