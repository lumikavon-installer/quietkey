use super::*;
use keepass::{Database, DatabaseKey};
use std::collections::{BTreeMap, HashSet};

const HEADER_LIMIT: usize = 64 * 1024;
const AES_ROUNDS: u64 = 10_000_000;
const ARGON_MEMORY: u64 = 256 * 1024 * 1024;
const ARGON_ITERATIONS: u64 = 100;
const ARGON_LANES: u32 = 16;
const ARGON_WORK_KIB: u64 = 1024 * 1024;
const AES_CIPHER: [u8; 16] = [
    0x31, 0xc1, 0xf2, 0xe6, 0xbf, 0x71, 0x43, 0x50, 0xbe, 0x58, 0x05, 0x21, 0x6a, 0xfc, 0x5a, 0xff,
];
const CHACHA_CIPHER: [u8; 16] = [
    0xd6, 0x03, 0x8a, 0x2b, 0x8b, 0x6f, 0x4c, 0xb5, 0xa5, 0x24, 0x33, 0x9a, 0x31, 0xdb, 0xb5, 0x9a,
];
const AES_KDF3: [u8; 16] = [
    0xc9, 0xd9, 0xf3, 0x9a, 0x62, 0x8a, 0x44, 0x60, 0xbf, 0x74, 0x0d, 0x08, 0xc1, 0x8a, 0x4f, 0xea,
];
const AES_KDF4: [u8; 16] = [
    0x7c, 0x02, 0xbb, 0x82, 0x79, 0xa7, 0x4a, 0xc0, 0x92, 0x7d, 0x11, 0x4a, 0x00, 0x64, 0x82, 0x38,
];
const ARGON_D: [u8; 16] = [
    0xef, 0x63, 0x6d, 0xdf, 0x8c, 0x29, 0x44, 0x4b, 0x91, 0xf7, 0xa9, 0xa4, 0x03, 0xe3, 0x0a, 0x0c,
];
const ARGON_ID: [u8; 16] = [
    0x9e, 0x29, 0x8b, 0x19, 0x56, 0xdb, 0x47, 0x73, 0xb2, 0x3d, 0xfc, 0x3e, 0xc6, 0xf0, 0xa1, 0xe6,
];

pub(super) fn parse(bytes: &[u8], password: Option<&str>) -> Result<ParsedImport, ImportError> {
    preflight(bytes)?;
    let password = password.ok_or(ImportError::PasswordRequired)?;
    if password.len() > MAX_FIELD_BYTES {
        return Err(ImportError::ResourceLimit);
    }
    // Must remain a bounded vendored path dependency. Registry keepass does not
    // provide the decompression, XML, and inner-header bounds required here.
    let db =
        Database::parse(bytes, DatabaseKey::new().with_password(password)).map_err(map_error)?;
    if db.num_entries() > MAX_ENTRIES || db.num_groups() > MAX_GROUPS {
        return Err(ImportError::ResourceLimit);
    }
    let mut output = ParsedImport::default();
    let mut groups = BTreeSet::new();
    let mut pending = vec![(db.root().id(), Vec::<String>::new())];
    let mut visited = HashSet::new();
    let mut skipped = db.num_attachments() > 0 || !db.meta.custom_data.is_empty();
    while let Some((id, mut path)) = pending.pop() {
        if !visited.insert(id) {
            return Err(ImportError::MalformedKdbx);
        }
        let group = db.group(id).ok_or(ImportError::MalformedKdbx)?;
        if !group.name.is_empty() {
            path.push(group.name.clone());
        }
        remember_group(&mut groups, &path)?;
        skipped |= !group.tags.is_empty()
            || !group.custom_data.is_empty()
            || group.notes.as_ref().is_some_and(|s| !s.is_empty());
        // Upstream stores children in sets; UUID sorting makes repeated previews stable.
        let mut entries: Vec<_> = group.entries().collect();
        entries.sort_by_key(|entry| entry.id().uuid());
        for entry in entries {
            output.total += 1;
            if output.total > MAX_ENTRIES {
                return Err(ImportError::ResourceLimit);
            }
            skipped |= !entry.custom_data.is_empty()
                || entry.override_url.is_some()
                || entry.autotype.is_some()
                || !entry.tags.is_empty()
                || entry
                    .history
                    .as_ref()
                    .is_some_and(|h| !h.get_entries().is_empty())
                || entry.fields.keys().any(|key| {
                    !matches!(
                        key.as_str(),
                        "Title" | "UserName" | "Password" | "URL" | "Notes"
                    )
                });
            let row = output.total;
            let expires_at = if entry.times.expires == Some(true) {
                match entry.times.expiry {
                    Some(time) => Some(time.and_utc().timestamp_millis()),
                    None => {
                        issue(
                            &mut output,
                            row,
                            "The entry expires but has no valid expiry timestamp.",
                        );
                        continue;
                    }
                }
            } else {
                None
            };
            add_entry(
                &mut output,
                &mut groups,
                ImportEntry {
                    metadata: None,
                    row,
                    title: entry.get_title().unwrap_or("").trim().into(),
                    username: entry.get_username().unwrap_or("").into(),
                    password: Zeroizing::new(entry.get_password().unwrap_or("").into()),
                    url: entry.get_url().unwrap_or("").trim().into(),
                    notes: entry.get("Notes").unwrap_or("").into(),
                    group_path: path.clone(),
                    expires_at,
                },
            )?;
        }
        let mut children: Vec<_> = group.group_ids().collect();
        children.sort_by_key(|id| id.uuid());
        for child in children.into_iter().rev() {
            pending.push((child, path.clone()));
        }
    }
    if skipped {
        feature_warning(&mut output);
    }
    output.groups = groups.into_iter().collect();
    Ok(output)
}
fn map_error(error: keepass::error::DatabaseOpenError) -> ImportError {
    use keepass::error::{
        DatabaseFormatError as Format, DatabaseOpenError as Open, Kdbx3OpenError as K3,
        Kdbx4InnerHeaderError as Inner, Kdbx4OpenError as K4, ParseXmlError as Xml,
    };
    match error {
        Open::Key(_) | Open::Cryptography(_) => ImportError::AuthenticationFailed,
        Open::Io(error) if error.kind() == std::io::ErrorKind::OutOfMemory => {
            ImportError::ResourceLimit
        }
        Open::Format(Format::Kdbx3(K3::Xml(Xml::ImportResourceLimit)))
        | Open::Format(Format::Kdbx4(K4::Xml(Xml::ImportResourceLimit)))
        | Open::Format(Format::Kdbx4(K4::InnerHeader(Inner::ResourceLimit))) => {
            ImportError::ResourceLimit
        }
        _ => ImportError::MalformedKdbx,
    }
}
// All attacker-controlled lengths and KDF parameters are checked before library
// parsing can allocate KDF memory or spend password-work CPU time.
pub(super) fn preflight(bytes: &[u8]) -> Result<(), ImportError> {
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(ImportError::ResourceLimit);
    }
    if bytes.len() < 12 || bytes[..8] != [0x03, 0xd9, 0xa2, 0x9a, 0x67, 0xfb, 0x4b, 0xb5] {
        return Err(ImportError::UnsupportedKdbx);
    }
    let minor = u16::from_le_bytes([bytes[8], bytes[9]]);
    let major = u16::from_le_bytes([bytes[10], bytes[11]]);
    if !matches!((major, minor), (3, 1) | (4, 0) | (4, 1)) {
        return Err(ImportError::UnsupportedKdbx);
    }
    let mut cursor = Cursor { bytes, pos: 12 };
    let mut fields = BTreeMap::new();
    let mut count = 0;
    loop {
        count += 1;
        if count > 64 || cursor.pos > HEADER_LIMIT {
            return Err(ImportError::ResourceLimit);
        }
        let kind = cursor.u8()?;
        let length = if major == 3 {
            usize::from(cursor.u16()?)
        } else {
            usize::try_from(cursor.u32()?).map_err(|_| ImportError::ResourceLimit)?
        };
        if cursor
            .pos
            .checked_add(length)
            .is_none_or(|end| end > HEADER_LIMIT)
        {
            return Err(ImportError::ResourceLimit);
        }
        let value = cursor.take(length)?;
        if kind == 0 {
            if !value.is_empty() && value != [13, 10, 13, 10] {
                return Err(ImportError::MalformedKdbx);
            }
            break;
        }
        if kind == 1 {
            continue;
        }
        if fields.insert(kind, value).is_some() {
            return Err(ImportError::MalformedKdbx);
        }
        if (major == 3 && !(2..=10).contains(&kind))
            || (major == 4 && !matches!(kind, 2 | 3 | 4 | 7 | 11 | 12))
        {
            return Err(ImportError::UnsupportedKdbx);
        }
    }
    let field = |key| fields.get(&key).copied().ok_or(ImportError::MalformedKdbx);
    let cipher = field(2)?;
    if cipher != AES_CIPHER && cipher != CHACHA_CIPHER {
        return Err(ImportError::UnsupportedKdbx);
    }
    if u32_exact(field(3)?)? > 1 {
        return Err(ImportError::UnsupportedKdbx);
    }
    if field(4)?.len() != 32 || field(7)?.len() != if cipher == AES_CIPHER { 16 } else { 12 } {
        return Err(ImportError::MalformedKdbx);
    }
    if major == 3 {
        if field(5)?.len() != 32 || field(8)?.len() != 32 || field(9)?.len() != 32 {
            return Err(ImportError::MalformedKdbx);
        }
        if u64_exact(field(6)?)? > AES_ROUNDS {
            return Err(ImportError::KdfResourceLimit);
        }
        if !matches!(u32_exact(field(10)?)?, 0 | 2 | 3) {
            return Err(ImportError::UnsupportedKdbx);
        }
        if bytes.len().saturating_sub(cursor.pos) < 32 {
            return Err(ImportError::MalformedKdbx);
        }
    } else {
        preflight_kdf(field(11)?)?;
        if let Some(extra) = fields.get(&12) {
            dictionary(extra)?;
        }
        if bytes.len().saturating_sub(cursor.pos) < 100 {
            return Err(ImportError::MalformedKdbx);
        }
    }
    Ok(())
}
struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}
impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], ImportError> {
        let end = self.pos.checked_add(n).ok_or(ImportError::MalformedKdbx)?;
        let result = self
            .bytes
            .get(self.pos..end)
            .ok_or(ImportError::MalformedKdbx)?;
        self.pos = end;
        Ok(result)
    }
    fn u8(&mut self) -> Result<u8, ImportError> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, ImportError> {
        Ok(u16::from_le_bytes(
            self.take(2)?
                .try_into()
                .map_err(|_| ImportError::MalformedKdbx)?,
        ))
    }
    fn u32(&mut self) -> Result<u32, ImportError> {
        u32_exact(self.take(4)?)
    }
}
fn u32_exact(bytes: &[u8]) -> Result<u32, ImportError> {
    Ok(u32::from_le_bytes(
        bytes.try_into().map_err(|_| ImportError::MalformedKdbx)?,
    ))
}
fn u64_exact(bytes: &[u8]) -> Result<u64, ImportError> {
    Ok(u64::from_le_bytes(
        bytes.try_into().map_err(|_| ImportError::MalformedKdbx)?,
    ))
}
type Dictionary<'a> = BTreeMap<&'a str, (u8, &'a [u8])>;
fn dictionary(bytes: &[u8]) -> Result<Dictionary<'_>, ImportError> {
    let mut cursor = Cursor { bytes, pos: 0 };
    if cursor.u16()? != 0x0100 {
        return Err(ImportError::UnsupportedKdbx);
    }
    let mut fields = BTreeMap::new();
    loop {
        let kind = cursor.u8()?;
        if kind == 0 {
            return if cursor.pos == bytes.len() {
                Ok(fields)
            } else {
                Err(ImportError::MalformedKdbx)
            };
        }
        if fields.len() >= 128 {
            return Err(ImportError::ResourceLimit);
        }
        let key_len = usize::try_from(cursor.u32()?).map_err(|_| ImportError::ResourceLimit)?;
        if key_len == 0 || key_len > 256 {
            return Err(ImportError::MalformedKdbx);
        }
        let key =
            std::str::from_utf8(cursor.take(key_len)?).map_err(|_| ImportError::MalformedKdbx)?;
        let value_len = usize::try_from(cursor.u32()?).map_err(|_| ImportError::ResourceLimit)?;
        if value_len > HEADER_LIMIT {
            return Err(ImportError::ResourceLimit);
        }
        let value = cursor.take(value_len)?;
        let valid = match kind {
            0x04 | 0x0c => value_len == 4,
            0x05 | 0x0d => value_len == 8,
            0x08 => value_len == 1 && matches!(value[0], 0 | 1),
            0x18 => std::str::from_utf8(value).is_ok(),
            0x42 => true,
            _ => return Err(ImportError::UnsupportedKdbx),
        };
        if !valid || fields.insert(key, (kind, value)).is_some() {
            return Err(ImportError::MalformedKdbx);
        }
    }
}
pub(super) fn preflight_kdf(bytes: &[u8]) -> Result<(), ImportError> {
    let fields = dictionary(bytes)?;
    let value = |name: &str, kind: u8| match fields.get(name) {
        Some((actual, value)) if *actual == kind => Ok(*value),
        _ => Err(ImportError::MalformedKdbx),
    };
    let id = value("$UUID", 0x42)?;
    let seed = value("S", 0x42)?;
    if id == AES_KDF3 || id == AES_KDF4 {
        if fields.keys().any(|k| !matches!(*k, "$UUID" | "R" | "S")) {
            return Err(ImportError::UnsupportedKdf);
        }
        if seed.len() != 32 {
            return Err(ImportError::MalformedKdbx);
        }
        if u64_exact(value("R", 0x05)?)? > AES_ROUNDS {
            return Err(ImportError::KdfResourceLimit);
        }
    } else if id == ARGON_D || id == ARGON_ID {
        if fields
            .keys()
            .any(|k| !matches!(*k, "$UUID" | "M" | "I" | "P" | "V" | "S"))
        {
            return Err(ImportError::UnsupportedKdf);
        }
        if !(8..=1024).contains(&seed.len()) {
            return Err(ImportError::MalformedKdbx);
        }
        let memory = u64_exact(value("M", 0x05)?)?;
        let iterations = u64_exact(value("I", 0x05)?)?;
        let lanes = u32_exact(value("P", 0x04)?)?;
        if !matches!(u32_exact(value("V", 0x04)?)?, 0x10 | 0x13) {
            return Err(ImportError::UnsupportedKdf);
        }
        let memory_kib = memory
            .checked_div(1024)
            .ok_or(ImportError::KdfResourceLimit)?;
        u32::try_from(memory_kib).map_err(|_| ImportError::KdfResourceLimit)?;
        u32::try_from(iterations).map_err(|_| ImportError::KdfResourceLimit)?;
        if memory < 8192 || lanes == 0 || iterations == 0 || memory_kib < u64::from(lanes) * 8 {
            return Err(ImportError::MalformedKdbx);
        }
        if memory > ARGON_MEMORY
            || iterations > ARGON_ITERATIONS
            || lanes > ARGON_LANES
            || memory_kib
                .checked_mul(iterations)
                .is_none_or(|work| work > ARGON_WORK_KIB)
        {
            return Err(ImportError::KdfResourceLimit);
        }
    } else {
        return Err(ImportError::UnsupportedKdf);
    }
    Ok(())
}
