//! Local PIN credential; shares the encrypted, Windows user-bound credential envelope.
use quietkey_core::error::{Result, VaultError};
use std::path::Path;
use zeroize::Zeroizing;

pub fn failure() -> VaultError {
    VaultError::new(
        "PIN_AUTH",
        "PIN 不可用或不正确，请使用主密码 / PIN unavailable or incorrect; use master password",
    )
}
pub fn validate(pin: &str) -> Result<()> {
    if !(6..=12).contains(&pin.len()) || !pin.bytes().all(|b| b.is_ascii_digit()) {
        return Err(VaultError::new(
            "VALIDATION",
            "PIN 必须为 6–12 位数字 / PIN must contain 6–12 digits",
        ));
    }
    Ok(())
}
pub fn enabled(directory: &Path) -> bool {
    directory.join("pin.qkp").is_file()
}
pub fn remove(directory: &Path) -> Result<()> {
    match std::fs::remove_file(directory.join("pin.qkp")) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(failure()),
    }
}
pub fn enroll(directory: &Path, master: &str, pin: &str) -> Result<()> {
    validate(pin)?;
    crate::gesture::enroll_named(directory, master, pin, "pin.qkp")
}
pub fn credential(directory: &Path, pin: &str) -> Result<Zeroizing<String>> {
    validate(pin).map_err(|_| failure())?;
    crate::gesture::credential_named(directory, pin, "pin.qkp").map_err(|_| failure())
}
