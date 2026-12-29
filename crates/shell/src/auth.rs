//! The Glass password. The owner's Microsoft account password cannot be checked
//! by Windows, so the gate checks a password the owner sets here, stored as a
//! salted PBKDF2-SHA256 hash in `%LOCALAPPDATA%\GlassDesktop\gate.cred`. The
//! password itself is never stored and never logged.

use std::path::{Path, PathBuf};
use std::time::SystemTime;
use windows::core::Result;
use windows::core::PWSTR;
use windows::Win32::Security::Authentication::Identity::{GetUserNameExW, NameDisplay};
use windows::Win32::Security::Cryptography::{
    BCryptCloseAlgorithmProvider, BCryptDeriveKeyPBKDF2, BCryptGenRandom,
    BCryptOpenAlgorithmProvider, BCRYPT_ALG_HANDLE, BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS,
    BCRYPT_SHA256_ALGORITHM, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
};

/// PBKDF2 rounds for the hash. The count is stored in the file, so a file made
/// with another count is still checked with its own.
const ITERATIONS: u32 = 100_000;
/// Salt and hash lengths, both fixed by SHA256.
const SALT_LEN: usize = 16;
const HASH_LEN: usize = 32;
/// The first bytes of the file, so a foreign file is never read as a credential.
const MAGIC: [u8; 4] = *b"GLS1";

/// What the gate shows about the account: a name and, if Windows has one, a picture.
pub struct AccountInfo {
    /// The name to show on the gate.
    pub display_name: String,
    /// The newest account picture, if there is one.
    pub picture: Option<PathBuf>,
}

/// Is a Glass password set?
pub fn has_credential() -> bool {
    std::fs::read(file())
        .ok()
        .is_some_and(|b| unpack(&b).is_some())
}

/// Store the password: a fresh salt, the hash, and the rounds, in the file.
pub fn set_credential(password: &str) -> Result<()> {
    let salt = random(SALT_LEN)?;
    let mut hash = [0u8; HASH_LEN];
    derive(password, &salt, ITERATIONS, &mut hash)?;
    std::fs::write(file(), pack(&salt, ITERATIONS, &hash))?;
    Ok(())
}

/// Check the password against the stored hash. No file, or a file that is not
/// ours, is no credential: false.
pub fn verify(password: &str) -> Result<bool> {
    let stored = std::fs::read(file()).ok().and_then(|b| unpack(&b));
    let Some((salt, iterations, expected)) = stored else {
        return Ok(false);
    };
    let mut hash = [0u8; HASH_LEN];
    derive(password, &salt, iterations, &mut hash)?;
    Ok(same_bytes(&hash, &expected))
}

/// The name and picture of the account running us, for the gate to show.
pub fn account() -> AccountInfo {
    AccountInfo {
        display_name: display_name(),
        picture: picture(),
    }
}

/// Where the credential file stands, beside the program's other files.
fn file() -> PathBuf {
    crate::app::dir().join("gate.cred")
}

/// The bytes of the credential file: magic, salt, rounds, derived hash.
fn pack(salt: &[u8], iterations: u32, hash: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(4 + SALT_LEN + 4 + HASH_LEN);
    v.extend_from_slice(&MAGIC);
    v.extend_from_slice(salt);
    v.extend_from_slice(&iterations.to_le_bytes());
    v.extend_from_slice(hash);
    v
}

/// Split the file's bytes into salt, rounds and hash, or None if it is not
/// ours or not the whole size.
fn unpack(bytes: &[u8]) -> Option<([u8; SALT_LEN], u32, [u8; HASH_LEN])> {
    if bytes.len() != 4 + SALT_LEN + 4 + HASH_LEN || !bytes.starts_with(&MAGIC) {
        return None;
    }
    Some((
        bytes[4..4 + SALT_LEN].try_into().ok()?,
        u32::from_le_bytes(bytes[4 + SALT_LEN..4 + SALT_LEN + 4].try_into().ok()?),
        bytes[4 + SALT_LEN + 4..].try_into().ok()?,
    ))
}

/// True when the two hashes are equal, without giving away the first byte
/// where they differ.
fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b) {
        diff |= x ^ y;
    }
    diff == 0
}

/// `count` random bytes from the system's preferred random number generator.
fn random(count: usize) -> Result<Vec<u8>> {
    let mut v = vec![0u8; count];
    let status = unsafe { BCryptGenRandom(None, &mut v, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    status.ok()?;
    Ok(v)
}

/// Derive `out` bytes from the password, the salt and the rounds, through
/// Windows' own cryptography (CNG). The algorithm handle is closed on every path.
fn derive(password: &str, salt: &[u8], iterations: u32, out: &mut [u8]) -> Result<()> {
    let mut alg = BCRYPT_ALG_HANDLE::default();
    let status = unsafe {
        BCryptOpenAlgorithmProvider(
            &mut alg,
            BCRYPT_SHA256_ALGORITHM,
            None,
            BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
        )
    };
    if !status.is_ok() {
        return Err(status.into());
    }
    let pw = password.as_bytes();
    let rounds = u64::from(iterations);
    let derived = unsafe { BCryptDeriveKeyPBKDF2(alg, Some(pw), Some(salt), rounds, out, 0) };
    let _ = unsafe { BCryptCloseAlgorithmProvider(alg, 0) };
    derived.ok()
}

/// The account's display name; the user name from the environment if Windows
/// has none to give.
fn display_name() -> String {
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    let ptr = PWSTR::from_raw(buf.as_mut_ptr());
    let got = unsafe { GetUserNameExW(NameDisplay, Some(ptr), &mut len) };
    if got {
        let name = String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())]);
        let name = name.trim_matches('\0').trim();
        if !name.is_empty() {
            return name.to_string();
        }
    }
    std::env::var("USERNAME").unwrap_or_default()
}

/// The newest picture in the folders Windows keeps account pictures in.
fn picture() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA").unwrap_or_default();
    let programdata = std::env::var_os("PROGRAMDATA").unwrap_or_default();
    let mut found = vec![];
    // The user's own cached pictures, and the account pictures Windows ships,
    // which live under ProgramData rather than the roaming folder. A folder
    // that is not there simply gives nothing.
    for root in [&appdata, &programdata] {
        let base = PathBuf::from(root);
        found.append(&mut pictures(
            &base
                .join("Microsoft")
                .join("Windows")
                .join("AccountPictures"),
        ));
        found.append(&mut pictures(
            &base.join("Microsoft").join("User Account Pictures"),
        ));
    }
    newest(&found)
}

/// The picture files of a folder, with their modified times.
fn pictures(dir: &Path) -> Vec<(PathBuf, SystemTime)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    entries
        .flatten()
        .filter(|e| is_picture(&e.path()))
        .filter_map(|e| {
            let when = e.metadata().and_then(|m| m.modified()).ok()?;
            Some((e.path(), when))
        })
        .collect()
}

/// Is this a picture file we can show?
fn is_picture(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png"))
}

/// The newest of the candidates by modified time.
fn newest(candidates: &[(PathBuf, SystemTime)]) -> Option<PathBuf> {
    candidates
        .iter()
        .max_by_key(|(_, when)| *when)
        .map(|(path, _)| path.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn salt() -> [u8; SALT_LEN] {
        [7u8; SALT_LEN]
    }
    fn hash() -> [u8; HASH_LEN] {
        [9u8; HASH_LEN]
    }

    #[test]
    fn the_file_round_trips() {
        let bytes = pack(&salt(), 100_000, &hash());
        assert_eq!(bytes.len(), 4 + SALT_LEN + 4 + HASH_LEN);
        assert_eq!(&bytes[..4], &MAGIC);
        let (s, n, h) = unpack(&bytes).expect("ours comes back");
        assert_eq!(s, salt());
        assert_eq!(n, 100_000);
        assert_eq!(h, hash());
    }

    #[test]
    fn a_foreign_file_is_not_a_credential() {
        assert!(unpack(b"").is_none());
        assert!(
            unpack(&pack(&salt(), 1, &hash())[..8]).is_none(),
            "too short"
        );
        let mut wrong = pack(&salt(), 1, &hash());
        wrong[0] = b'X';
        assert!(unpack(&wrong).is_none(), "not our magic");
        let short = pack(&[0u8; SALT_LEN - 1], 1, &hash());
        assert!(unpack(&short).is_none(), "a short salt is not ours");
    }

    #[test]
    fn the_compare_sees_no_difference() {
        let a = hash();
        assert!(same_bytes(&a, &a), "the same hash matches");
        let mut b = hash();
        b[0] ^= 1;
        assert!(!same_bytes(&a, &b), "one bit differs");
        assert!(
            !same_bytes(&a, &a[..HASH_LEN - 1]),
            "another length differs"
        );
    }

    #[test]
    fn the_newest_picture_wins() {
        let old = SystemTime::UNIX_EPOCH;
        let now = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(60);
        let found = vec![
            (PathBuf::from("a.png"), old),
            (PathBuf::from("b.jpg"), now),
            (PathBuf::from("c.jpeg"), old),
        ];
        assert_eq!(newest(&found).as_deref(), Some(Path::new("b.jpg")));
        assert_eq!(newest(&[]), None, "nothing to pick");
    }

    #[test]
    fn only_picture_files_count() {
        assert!(is_picture(Path::new("a.jpg")));
        assert!(is_picture(Path::new("a.JPEG")));
        assert!(is_picture(Path::new("a.png")));
        assert!(!is_picture(Path::new("a.bmp")));
        assert!(!is_picture(Path::new("a.txt")));
        assert!(!is_picture(Path::new("picture")));
    }
}
