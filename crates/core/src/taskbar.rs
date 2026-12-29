//! What is written down about the Windows taskbar before it is hidden, so it can always be put back.

/// The taskbar as it was: whether it was set to hide by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Was {
    pub autohide: bool,
}

impl Was {
    pub fn to_text(self) -> String {
        format!("autohide={}\n", self.autohide)
    }
    /// A damaged note still means "put it back", in the way most people have it.
    pub fn parse(text: &str) -> Was {
        Was {
            autohide: text.lines().any(|l| l.trim() == "autohide=true"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_note_round_trips_and_garbage_means_a_visible_taskbar() {
        for autohide in [true, false] {
            assert_eq!(Was::parse(&Was { autohide }.to_text()), Was { autohide });
        }
        assert_eq!(Was::parse("\0\0 nonsense"), Was { autohide: false });
    }
}
