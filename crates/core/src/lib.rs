//! Everything Glass Window decides without asking Windows, so it can be tested anywhere.
pub mod config;
pub mod desktop;
pub mod dock;
pub mod guard;
pub mod launcher;
pub mod search;
pub mod settings;
pub mod signin;
pub mod taskbar;
pub mod time;

/// Shown on the menu bar, the sign-in screen and the installer.
pub const APP: &str = "Glass Window";
