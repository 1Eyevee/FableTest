//! Start with Windows, and Windows' own auto sign-in.
//!
//! Two mechanisms answer two separate questions. The Run key under HKCU
//! says what starts glass at logon: one value, per user, no elevation,
//! whether auto sign-in is on or not. The Winlogon keys under HKLM say
//! whether Windows asks for a password first: machine-wide, written only
//! when elevated, and only from the owner's own typing. The auto sign-in
//! password is typed at a console with the echo off; it is never an
//! argument, never in a file, and never logged or read back.
//!
//! The registry shapes are the ones Microsoft documents for auto logon
//! (KB 324737) and the ones the `windows` crate 0.62.2 exposes; §11 of
//! the stage 5 plan cites them against the crate source.

use std::path::Path;
use windows::core::{w, Error, Result, HRESULT, HSTRING};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_ALL_ACCESS, KEY_READ, REG_OPTION_NON_VOLATILE,
    REG_SAM_FLAGS, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::UI::Shell::IsUserAnAdmin;

/// The Run key's one value, named after the product.
pub const RUN_VALUE: &str = "GlassWindow";
/// The Run key, under the current user's hive: no elevation, ever.
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
/// The Winlogon key, under the machine hive: writing it needs elevation.
const WINLOGON_KEY: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon";
/// The four Winlogon values, exactly as KB 324737 documents them.
const AUTO_ADMIN_LOGON: &str = "AutoAdminLogon";
const DEFAULT_USER_NAME: &str = "DefaultUserName";
const DEFAULT_PASSWORD: &str = "DefaultPassword";
const DEFAULT_DOMAIN_NAME: &str = "DefaultDomainName";

/// The action a `--autostart` or `--autologon` flag names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    On,
    Off,
    Status,
    Set,
}

/// Parse the word after the flag; nothing else is an action.
pub fn parse_action(word: &str) -> Option<Action> {
    match word {
        "on" => Some(Action::On),
        "off" => Some(Action::Off),
        "status" => Some(Action::Status),
        "set" => Some(Action::Set),
        _ => None,
    }
}

/// The command string for the Run value: the path of the exe, quoted when
/// it has a space in it, as the Run key wants.
pub fn run_command(exe: &Path) -> String {
    let path = exe.to_string_lossy();
    if path.contains(' ') {
        format!("\"{path}\"")
    } else {
        path.into_owned()
    }
}

/// What the Winlogon keys say about auto sign-in. The password is never
/// part of it: status never reads, carries, or prints it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutoLogonStatus {
    /// Whether `AutoAdminLogon` is on, the value being "1".
    pub enabled: bool,
    /// The account name Windows would sign in, if one is stored.
    pub user: Option<String>,
    /// The domain, if one is stored; empty on a non-domain machine.
    pub domain: Option<String>,
}

/// The line the CLI prints for `--autologon status`.
pub fn autologon_summary(status: &AutoLogonStatus) -> String {
    if !status.enabled {
        return "auto sign-in is off.".to_string();
    }
    match status.user.as_deref().filter(|u| !u.is_empty()) {
        Some(user) => format!("auto sign-in is on for {user}."),
        None => "auto sign-in is on.".to_string(),
    }
}

/// Is glass registered to start with Windows? The Run value is the
/// switch; where it points does not matter to the toggle — turning it on
/// rewrites the path.
pub fn autostart_enabled() -> bool {
    has_value(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE)
}

/// Register or unregister glass to start with Windows: write, or remove,
/// the Run value pointing at this program's own exe. HKCU only, so no
/// elevation, ever.
pub fn set_autostart(enable: bool) -> Result<()> {
    let exe = std::env::current_exe()
        .map_err(|e| Error::new(HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0), e.to_string()))?;
    if enable {
        set_string(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE, &run_command(&exe))
    } else {
        delete_string(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE)
    }
}

/// Is this process elevated? `IsUserAnAdmin` from shell32; the stage 5
/// plan names it as the primary check, with `GetTokenInformation` as the
/// backup that is not needed today.
pub fn is_elevated() -> bool {
    unsafe { IsUserAnAdmin() }.as_bool()
}

/// What auto sign-in is set to, read from the Winlogon keys. Reading
/// needs no elevation; the password is never read, carried, or printed.
pub fn autologon_status() -> AutoLogonStatus {
    AutoLogonStatus {
        enabled: get_string(HKEY_LOCAL_MACHINE, WINLOGON_KEY, AUTO_ADMIN_LOGON)
            .is_some_and(|v| v == "1"),
        user: get_string(HKEY_LOCAL_MACHINE, WINLOGON_KEY, DEFAULT_USER_NAME),
        domain: get_string(HKEY_LOCAL_MACHINE, WINLOGON_KEY, DEFAULT_DOMAIN_NAME),
    }
}

/// Is auto sign-in configured at all? Any of the four Winlogon values,
/// the password counted by its size alone and never read. This is what
/// the gentle `--autologon off` checks before it tries anything.
pub fn autologon_configured() -> bool {
    has_value(HKEY_LOCAL_MACHINE, WINLOGON_KEY, AUTO_ADMIN_LOGON)
        || has_value(HKEY_LOCAL_MACHINE, WINLOGON_KEY, DEFAULT_USER_NAME)
        || has_value(HKEY_LOCAL_MACHINE, WINLOGON_KEY, DEFAULT_PASSWORD)
        || has_value(HKEY_LOCAL_MACHINE, WINLOGON_KEY, DEFAULT_DOMAIN_NAME)
}

/// Turn auto sign-in on: write the four Winlogon values — user, password
/// and domain first, the switch last, so a failure half-way leaves auto
/// sign-in off. (Windows flips `AutoAdminLogon` back to 0 when
/// `DefaultPassword` is missing, KB 324737, which is why the password
/// and the switch are written together.) Needs elevation; the caller
/// checks, and the check is repeated here so the function cannot be
/// called by accident. The password is written and never returned. The
/// domain is written empty: this is for a non-domain machine, and the
/// value is only meaningful for a domain join.
pub fn autologon_set(user: &str, password: &str) -> Result<()> {
    if !is_elevated() {
        return Err(not_elevated());
    }
    set_string(HKEY_LOCAL_MACHINE, WINLOGON_KEY, DEFAULT_USER_NAME, user)?;
    set_string(HKEY_LOCAL_MACHINE, WINLOGON_KEY, DEFAULT_PASSWORD, password)?;
    set_string(HKEY_LOCAL_MACHINE, WINLOGON_KEY, DEFAULT_DOMAIN_NAME, "")?;
    set_string(HKEY_LOCAL_MACHINE, WINLOGON_KEY, AUTO_ADMIN_LOGON, "1")
}

/// Turn auto sign-in off: delete the four Winlogon values, each if it is
/// there. Needs elevation; the caller checks, and the check is repeated
/// here so the function cannot be called by accident.
pub fn autologon_clear() -> Result<()> {
    if !is_elevated() {
        return Err(not_elevated());
    }
    delete_string(HKEY_LOCAL_MACHINE, WINLOGON_KEY, AUTO_ADMIN_LOGON)?;
    delete_string(HKEY_LOCAL_MACHINE, WINLOGON_KEY, DEFAULT_USER_NAME)?;
    delete_string(HKEY_LOCAL_MACHINE, WINLOGON_KEY, DEFAULT_PASSWORD)?;
    delete_string(HKEY_LOCAL_MACHINE, WINLOGON_KEY, DEFAULT_DOMAIN_NAME)
}

/// The error the elevated-only functions give when they are not.
fn not_elevated() -> Error {
    Error::new(
        HRESULT::from_win32(ERROR_ACCESS_DENIED.0),
        "this needs an elevated prompt",
    )
}

/// The bytes of a `REG_SZ` value: UTF-16LE, with the trailing null the
/// registry wants.
fn wide_bytes(value: &str) -> Vec<u8> {
    value
        .encode_utf16()
        .chain(std::iter::once(0u16))
        .flat_map(|u| u.to_le_bytes())
        .collect()
}

/// Open a key, or create it when it is not there, and hand it back.
fn open_or_create(hkey: HKEY, subkey: &str, access: REG_SAM_FLAGS) -> Result<HKEY> {
    let sub = HSTRING::from(subkey);
    let mut out = HKEY(std::ptr::null_mut());
    let status = unsafe {
        RegCreateKeyExW(
            hkey,
            &sub,
            None,
            w!(""),
            REG_OPTION_NON_VOLATILE,
            access,
            None,
            &mut out,
            None,
        )
    };
    status.ok()?;
    Ok(out)
}

/// Open a key that should be there, and hand it back.
fn open(hkey: HKEY, subkey: &str, access: REG_SAM_FLAGS) -> Result<HKEY> {
    let sub = HSTRING::from(subkey);
    let mut out = HKEY(std::ptr::null_mut());
    let status = unsafe { RegOpenKeyExW(hkey, &sub, None, access, &mut out) };
    status.ok()?;
    Ok(out)
}

/// Write one `REG_SZ` value, creating the key if it is not there.
fn set_string(hkey: HKEY, subkey: &str, name: &str, value: &str) -> Result<()> {
    let key = open_or_create(hkey, subkey, KEY_ALL_ACCESS)?;
    let name = HSTRING::from(name);
    let data = wide_bytes(value);
    let status = unsafe { RegSetValueExW(key, &name, None, REG_SZ, Some(data.as_slice())) };
    let _ = unsafe { RegCloseKey(key) };
    status.ok()
}

/// Read one `REG_SZ` value; None when the key or the value is not there,
/// or when it is not a string.
fn get_string(hkey: HKEY, subkey: &str, name: &str) -> Option<String> {
    let key = open(hkey, subkey, KEY_READ).ok()?;
    let name = HSTRING::from(name);
    let mut vtype = REG_VALUE_TYPE(0);
    let mut size = 0u32;
    let status =
        unsafe { RegQueryValueExW(key, &name, None, Some(&mut vtype), None, Some(&mut size)) };
    if !status.is_ok() || vtype != REG_SZ {
        let _ = unsafe { RegCloseKey(key) };
        return None;
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    let status = unsafe {
        RegQueryValueExW(
            key,
            &name,
            None,
            None,
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut size),
        )
    };
    let _ = unsafe { RegCloseKey(key) };
    if !status.is_ok() {
        return None;
    }
    // UTF-16 units with the trailing null Windows writes: cut it and decode.
    let end = buf.iter().position(|&u| u == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}

/// Delete one value; a key or a value that is not there is not an error.
fn delete_string(hkey: HKEY, subkey: &str, name: &str) -> Result<()> {
    let Ok(key) = open(hkey, subkey, KEY_ALL_ACCESS) else {
        return Ok(());
    };
    let name = HSTRING::from(name);
    let status = unsafe { RegDeleteValueW(key, &name) };
    let _ = unsafe { RegCloseKey(key) };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    status.ok()
}

/// Is a value there at all? Reads the type and the size, never the data.
fn has_value(hkey: HKEY, subkey: &str, name: &str) -> bool {
    let Ok(key) = open(hkey, subkey, KEY_READ) else {
        return false;
    };
    let name = HSTRING::from(name);
    let mut size = 0u32;
    let status = unsafe { RegQueryValueExW(key, &name, None, None, None, Some(&mut size)) };
    let _ = unsafe { RegCloseKey(key) };
    status.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_actions_parse() {
        assert_eq!(parse_action("on"), Some(Action::On));
        assert_eq!(parse_action("off"), Some(Action::Off));
        assert_eq!(parse_action("status"), Some(Action::Status));
        assert_eq!(parse_action("set"), Some(Action::Set));
        assert_eq!(parse_action(""), None);
        assert_eq!(parse_action("ON"), None, "the flags are lower case");
        assert_eq!(parse_action("toggle"), None);
    }

    #[test]
    fn the_run_command_quotes_a_path_with_spaces() {
        let plain = Path::new(r"C:\Users\me\AppData\Local\Programs\GlassWindow\glass.exe");
        assert_eq!(run_command(plain), plain.to_string_lossy().into_owned());
        let spaced = Path::new(r"C:\Users\John Doe\glass.exe");
        assert_eq!(run_command(spaced), r#""C:\Users\John Doe\glass.exe""#);
    }

    #[test]
    fn the_wide_bytes_carry_a_trailing_null() {
        assert_eq!(wide_bytes(""), vec![0, 0]);
        assert_eq!(wide_bytes("ab"), vec![b'a', 0, b'b', 0, 0, 0]);
    }

    #[test]
    fn the_summary_says_what_is_set() {
        let off = AutoLogonStatus::default();
        assert_eq!(autologon_summary(&off), "auto sign-in is off.");
        let on = AutoLogonStatus {
            enabled: true,
            user: Some("ci-user".to_string()),
            domain: None,
        };
        assert_eq!(autologon_summary(&on), "auto sign-in is on for ci-user.");
        let bare = AutoLogonStatus {
            enabled: true,
            ..Default::default()
        };
        assert_eq!(autologon_summary(&bare), "auto sign-in is on.");
    }
}
