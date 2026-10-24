//! Optional gesture credential: Argon2id encryption plus user-bound Windows DPAPI.
use quietkey_core::{
    crypto,
    error::{Result, VaultError},
    model::{Entry, VaultData},
};
use std::path::Path;
use zeroize::Zeroizing;
fn failure() -> VaultError {
    VaultError::new(
        "GESTURE_AUTH",
        "手势不可用或不正确，请使用主密码 / Use your master password",
    )
}
fn validate(pattern: &str) -> Result<()> {
    let mut seen = [false; 9];
    if !(4..=9).contains(&pattern.len()) {
        return Err(failure());
    }
    for b in pattern.bytes() {
        if !(b'1'..=b'9').contains(&b) || seen[(b - b'1') as usize] {
            return Err(failure());
        }
        seen[(b - b'1') as usize] = true;
    }
    Ok(())
}
pub fn enabled(directory: &Path) -> bool {
    directory.join("gesture.qkg").is_file()
}
pub fn remove(directory: &Path) -> Result<()> {
    match std::fs::remove_file(directory.join("gesture.qkg")) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(failure()),
    }
}
pub fn enroll(directory: &Path, master: &str, pattern: &str) -> Result<()> {
    validate(pattern)?;
    enroll_named(directory, master, pattern, "gesture.qkg")
}
pub(crate) fn enroll_named(directory: &Path, master: &str, secret: &str, name: &str) -> Result<()> {
    let bytes = quietkey_core::persistence::read_encrypted_file(&directory.join("vault.qkv"))?;
    let _verified = crypto::decrypt(&bytes, master)?;
    let mut data = VaultData::new("Local gesture credential".into());
    data.entries.push(Entry {
        id: "credential".into(),
        title: "credential".into(),
        username: String::new(),
        password: master.into(),
        url: String::new(),
        notes: String::new(),
        group_id: None,
        favorite: false,
        expires_at: None,
        created_at: 0,
        updated_at: 0,
        password_changed_at: 0,
    });
    let (header, key) = crypto::create_key(secret)?;
    let sealed = crypto::encrypt(&data, &header, &key)?;
    crate::preferences::write_atomic(directory, name, &protect(&sealed, false)?)
}
pub fn credential(directory: &Path, pattern: &str) -> Result<Zeroizing<String>> {
    validate(pattern)?;
    credential_named(directory, pattern, "gesture.qkg")
}
pub(crate) fn credential_named(
    directory: &Path,
    secret: &str,
    name: &str,
) -> Result<Zeroizing<String>> {
    let bytes = std::fs::read(directory.join(name)).map_err(|_| failure())?;
    if bytes.len() > 65536 {
        return Err(failure());
    }
    let unsealed = protect(&bytes, true)?;
    let (data, _, _) = crypto::decrypt(&unsealed, secret).map_err(|_| failure())?;
    data.entries
        .first()
        .map(|e| Zeroizing::new(e.password.clone()))
        .ok_or_else(failure)
}
#[cfg(not(windows))]
fn protect(bytes: &[u8], _: bool) -> Result<Zeroizing<Vec<u8>>> {
    Ok(Zeroizing::new(bytes.to_vec()))
}
#[cfg(windows)]
fn protect(bytes: &[u8], decrypt: bool) -> Result<Zeroizing<Vec<u8>>> {
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    unsafe {
        let ok = if decrypt {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(failure());
        }
        let result = Zeroizing::new(
            std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec(),
        );
        std::ptr::write_bytes(output.pbData, 0, output.cbData as usize);
        LocalFree(output.pbData as _);
        Ok(result)
    }
}
