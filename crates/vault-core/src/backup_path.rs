//! Restricted Windows backup policy. This is not Windows filename equality or
//! path normalization. Identity checks and final no-clobber publication remain
//! separate. Non-Windows model tests do not establish Windows acceptance.
use crate::error::{Result, VaultError};
fn invalid() -> VaultError {
    VaultError::new(
        "INVALID_PATH",
        "备份路径不受支持。请选择本地磁盘上的普通文件夹和新的文件名。",
    )
}
#[cfg(windows)]
pub(super) fn validate(path: &std::path::Path) -> Result<()> {
    validate_string(path.to_str().ok_or_else(invalid)?)
}
fn validate_string(path: &str) -> Result<()> {
    let bytes = path.as_bytes();
    if bytes.len() < 4
        || !bytes[0].is_ascii_alphabetic()
        || bytes[1] != b':'
        || !matches!(bytes[2], b'\\' | b'/')
        || path.encode_utf16().count() > 32766
    {
        return Err(invalid());
    }
    for component in path[3..].split(['\\', '/']) {
        if component.is_empty()
            || matches!(component, "." | "..")
            || component.ends_with(['.', ' '])
            || component.encode_utf16().count() > 255
            || component
                .chars()
                .any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
            || reserved(component)
        {
            return Err(invalid());
        }
    }
    Ok(())
}
fn reserved(component: &str) -> bool {
    let stem = component
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ');
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", "CLOCK$"]
        .iter()
        .any(|x| stem.eq_ignore_ascii_case(x))
    {
        return true;
    }
    let Some(prefix) = stem.get(..3) else {
        return false;
    };
    if !prefix.eq_ignore_ascii_case("COM") && !prefix.eq_ignore_ascii_case("LPT") {
        return false;
    }
    let mut suffix = stem[3..].chars();
    matches!(suffix.next(), Some('0'..='9' | '¹' | '²' | '³')) && suffix.next().is_none()
}
#[cfg(windows)]
pub(super) fn validate_local_volume(parent: &std::path::Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{
        Storage::FileSystem::{GetDriveTypeW, GetVolumePathNameW},
        System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE},
    };
    let mut input: Vec<u16> = parent.as_os_str().encode_wide().collect();
    if input.contains(&0) {
        return Err(invalid());
    }
    input.push(0);
    let mut output = vec![0u16; 32768];
    // SAFETY: NUL-terminated input and writable output of exactly stated size
    // remain alive throughout this call; no namespace rewriting is performed.
    if unsafe { GetVolumePathNameW(input.as_ptr(), output.as_mut_ptr(), output.len() as u32) } == 0
    {
        return Err(invalid());
    }
    // SAFETY: successful GetVolumePathNameW returns a NUL-terminated volume path.
    match unsafe { GetDriveTypeW(output.as_ptr()) } {
        DRIVE_FIXED | DRIVE_REMOVABLE => Ok(()),
        _ => Err(invalid()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepted_drive_qualified_unicode_paths() {
        for path in [r"C:\Backup\中文-🔐.qkv", "D:/Backups/vault-2026.qkv"] {
            assert!(validate_string(path).is_ok(), "{path}");
        }
    }
    #[test]
    fn reject_ambiguous_remote_device_stream_and_reserved_paths() {
        for path in [
            r"\\server\share\vault.qkv",
            r"\\?\C:\vault.qkv",
            r"\\.\C:\vault.qkv",
            r"C:relative.qkv",
            r"C:\folder\vault.qkv:stream",
            r"C:\folder\..\vault.qkv",
            r"C:\folder\CON.txt",
            r"C:\folder\com¹",
            r"C:\folder\trailing. ",
            r"C:\folder\",
            r"C:\\file.qkv",
            r"C:\folder\a?b",
        ] {
            assert!(validate_string(path).is_err(), "{path}");
        }
    }
}
