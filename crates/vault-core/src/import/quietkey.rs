//! Versioned encrypted collection transfer using the authenticated vault envelope.
use super::*;
use crate::{
    crypto,
    error::{Result as VaultResult, VaultError},
    model::VaultData,
};
pub const MAGIC: &[u8] = b"QKEXPORT\x01";
pub fn encode(data: &VaultData, password: &str) -> VaultResult<Vec<u8>> {
    if password.chars().count() < 12 || password.len() > 4096 {
        return Err(VaultError::new(
            "VALIDATION",
            "导出密码至少 12 个字符，且不超过 4096 字节",
        ));
    }
    let (header, key) = crypto::create_key(password)?;
    let mut bytes = MAGIC.to_vec();
    bytes.extend(crypto::encrypt(data, &header, &key)?);
    if bytes.len() > crypto::MAX_ENCRYPTED_FILE_BYTES {
        return Err(VaultError::new(
            "RESOURCE_LIMIT",
            "导出文件超过 32 MiB 限制",
        ));
    }
    Ok(bytes)
}
pub fn parse(bytes: &[u8], password: Option<&str>) -> Result<ParsedImport, ImportError> {
    if bytes.len() > crypto::MAX_ENCRYPTED_FILE_BYTES {
        return Err(ImportError::ResourceLimit);
    }
    let payload = bytes
        .strip_prefix(MAGIC)
        .ok_or(ImportError::InvalidQuietkey)?;
    let password = password
        .filter(|p| !p.is_empty() && p.len() <= 4096)
        .ok_or(ImportError::PasswordRequired)?;
    let (data, _, _) =
        crypto::decrypt(payload, password).map_err(|_| ImportError::InvalidQuietkey)?;
    let mut output = ParsedImport {
        native_format: true,
        total: data.entries.len(),
        ..Default::default()
    };
    output.groups = data.groups.iter().map(|g| vec![g.name.clone()]).collect();
    for (i, e) in data.entries.iter().enumerate() {
        output.entries.push(ImportEntry {
            row: i + 1,
            title: e.title.clone(),
            username: e.username.clone(),
            password: Zeroizing::new(e.password.clone()),
            url: e.url.clone(),
            notes: e.notes.clone(),
            group_path: e
                .group_id
                .as_ref()
                .and_then(|id| data.groups.iter().find(|g| &g.id == id))
                .map(|g| vec![g.name.clone()])
                .unwrap_or_default(),
            expires_at: e.expires_at,
            metadata: Some(NativeMetadata {
                favorite: e.favorite,
                created_at: e.created_at,
                updated_at: e.updated_at,
                password_changed_at: e.password_changed_at,
            }),
        });
    }
    Ok(output)
}
