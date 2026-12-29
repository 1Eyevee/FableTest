//! Everything Glass Desktop decides without asking Windows, so it can be tested anywhere.
pub mod config;
pub mod dock;
pub mod guard;
pub mod taskbar;
pub mod time;

/// Shown on the menu bar, the sign-in screen and the installer.
pub const APP: &str = "Glass Desktop";
