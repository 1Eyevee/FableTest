//! Settings: one TOML file. Anything missing or unreadable falls back to its default.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// The name of your system, shown in the logo menu.
    pub name: String,
    pub dock: Dock,
    /// `false` paints plain tinted panels; for PCs without a graphics card.
    pub live_glass: bool,
    /// The desktop wallpaper: a painted name (`aurora`, `dusk`, `paper`) or the path of a picture.
    pub wallpaper: String,
    /// The sign-in gate.
    pub signin: Signin,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dock {
    /// Full paths of the programs kept in the dock, in order.
    pub pins: Vec<String>,
    /// Icon size at rest, in units of 1/96 inch.
    pub icon: f32,
    pub magnify: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Signin {
    /// Whether the gate stands at boot and on Lock.
    pub enabled: bool,
    /// The account picture: a path, or empty for a painted circle with the initial.
    pub picture: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            name: crate::APP.into(),
            dock: Dock::default(),
            live_glass: true,
            wallpaper: "aurora".into(),
            signin: Signin::default(),
        }
    }
}
impl Default for Dock {
    fn default() -> Self {
        Self {
            pins: vec![r"C:\Windows\explorer.exe".into()],
            icon: 48.0,
            magnify: true,
        }
    }
}
impl Default for Signin {
    fn default() -> Self {
        Self {
            enabled: true,
            picture: "".into(),
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Config {
        let mut c: Config = toml::from_str(text).unwrap_or_default();
        c.dock.icon = if c.dock.icon.is_finite() {
            c.dock.icon.clamp(24.0, 96.0)
        } else {
            48.0
        };
        c
    }
    pub fn to_text(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bad_files_fall_back_and_good_ones_round_trip() {
        assert_eq!(Config::parse("not toml ["), Config::default());
        assert_eq!(Config::parse("[dock]\nicon = 9000.0").dock.icon, 96.0);
        let mut c = Config::default();
        c.dock.pins.push(r"C:\Apps\notes.exe".into());
        assert_eq!(Config::parse(&c.to_text()), c);
    }
    #[test]
    fn the_signin_section_defaults_and_round_trips() {
        let s = Config::default().signin;
        assert!(s.enabled && s.picture.is_empty());
        let c = Config::parse("[signin]\nenabled = false\npicture = \"a.png\"");
        assert!(!c.signin.enabled);
        assert_eq!(c.signin.picture, "a.png");
        let mut c = Config::default();
        c.signin.picture = "a.png".into();
        assert_eq!(Config::parse(&c.to_text()), c);
    }
}
