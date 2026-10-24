//! Bounded, non-transactional source import. The engine binds previews to a
//! session/revision and commits a complete candidate separately. Source bytes
//! are borrowed; the caller owns and should wipe plaintext source buffers.
mod csv;
mod kdbx;
pub mod quietkey;
mod xml;

use chrono::{DateTime, NaiveDate};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fmt};
use thiserror::Error;
use zeroize::Zeroizing;

pub const MAX_IMPORT_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_XML_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 10_000;
pub const MAX_GROUPS: usize = 2_000;
pub const MAX_GROUP_DEPTH: usize = 32;
pub const MAX_XML_DEPTH: usize = 64;
pub const MAX_FIELD_BYTES: usize = 128 * 1024;
pub const MAX_COLUMNS: usize = 128;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ImportFormat {
    Csv,
    Xml,
    Kdbx,
    Quietkey,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CsvMapping {
    pub title: Option<usize>,
    pub username: Option<usize>,
    pub password: Option<usize>,
    pub url: Option<usize>,
    pub notes: Option<usize>,
    pub group: Option<usize>,
    pub expires_at: Option<usize>,
}

pub struct ImportEntry {
    pub metadata: Option<NativeMetadata>,
    pub row: usize,
    pub title: String,
    pub username: String,
    pub password: Zeroizing<String>,
    pub url: String,
    pub notes: String,
    pub group_path: Vec<String>,
    pub expires_at: Option<i64>,
}
pub struct NativeMetadata {
    pub favorite: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub password_changed_at: i64,
}
impl fmt::Debug for ImportEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImportEntry")
            .field("row", &self.row)
            .field("title", &self.title)
            .field("username", &self.username)
            .field("password", &"[redacted]")
            .field("notes", &"[redacted]")
            .field("url", &self.url)
            .field("group_path", &self.group_path)
            .field("expires_at", &self.expires_at)
            .finish()
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ImportIssue {
    pub row: usize,
    pub message: String,
}
#[derive(Debug, Default)]
pub struct ParsedImport {
    pub native_format: bool,
    pub entries: Vec<ImportEntry>,
    pub groups: Vec<Vec<String>>,
    pub issues: Vec<ImportIssue>,
    /// Live source records, including invalid rows, excluding historical entries.
    pub total: usize,
    pub headers: Vec<String>,
    pub suggested_mapping: Option<CsvMapping>,
}
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ImportError {
    #[error("The selected file is empty.")]
    Empty,
    #[error("The import exceeds supported size or record limits.")]
    ResourceLimit,
    #[error("The CSV is malformed or is not UTF-8.")]
    MalformedCsv,
    #[error("CSV column names must be nonempty, bounded and unique.")]
    InvalidCsvHeaders,
    #[error("Invalid mapping. Password columns cannot map to visible fields.")]
    InvalidMapping,
    #[error("The XML is malformed or uses an unsupported encoding.")]
    MalformedXml,
    #[error(
        "Only KeePass XML 1.0 is supported. DTDs, external entities and namespaces are refused."
    )]
    UnsupportedXml,
    #[error("This XML contains protected ciphertext. Import the original KDBX or a plaintext KeePass XML export.")]
    ProtectedXml,
    #[error("The KDBX is malformed, truncated or failed integrity verification.")]
    MalformedKdbx,
    #[error("Only supported KDBX 3.1, 4.0 and 4.1 files are accepted.")]
    UnsupportedKdbx,
    #[error("This KDBX uses unsupported key derivation parameters.")]
    UnsupportedKdf,
    #[error("The KDBX key derivation settings exceed safe import limits. Reduce settings in a source-vault copy using KeePass.")]
    KdfResourceLimit,
    #[error("The password/key is incorrect or KDBX authentication failed. Key-file and hardware/challenge-response authentication are unsupported.")]
    AuthenticationFailed,
    #[error("Enter the KDBX master password. Key-file and hardware/challenge-response authentication are unsupported.")]
    PasswordRequired,
    #[error("Invalid or unsupported QuietKey export file.")]
    InvalidQuietkey,
}
impl ImportError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Empty => "IMPORT_EMPTY",
            Self::ResourceLimit => "IMPORT_LIMIT",
            Self::MalformedCsv => "IMPORT_CSV",
            Self::InvalidCsvHeaders => "IMPORT_HEADERS",
            Self::InvalidMapping => "IMPORT_MAPPING",
            Self::MalformedXml => "IMPORT_XML",
            Self::UnsupportedXml => "IMPORT_XML_UNSUPPORTED",
            Self::ProtectedXml => "IMPORT_XML_PROTECTED",
            Self::MalformedKdbx => "IMPORT_KDBX",
            Self::UnsupportedKdbx => "IMPORT_KDBX_UNSUPPORTED",
            Self::UnsupportedKdf => "IMPORT_KDF_UNSUPPORTED",
            Self::KdfResourceLimit => "IMPORT_KDF_LIMIT",
            Self::AuthenticationFailed => "IMPORT_AUTH",
            Self::PasswordRequired => "IMPORT_PASSWORD_REQUIRED",
            Self::InvalidQuietkey => "IMPORT_QUIETKEY",
        }
    }
}
pub fn parse_import(
    bytes: &[u8],
    format: ImportFormat,
    password: Option<&str>,
    mapping: Option<&CsvMapping>,
) -> Result<ParsedImport, ImportError> {
    if format == ImportFormat::Quietkey {
        return quietkey::parse(bytes, password);
    }
    if bytes.is_empty() {
        return Err(ImportError::Empty);
    }
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(ImportError::ResourceLimit);
    }
    match format {
        ImportFormat::Csv => csv::parse(bytes, mapping),
        ImportFormat::Xml => xml::parse(bytes),
        ImportFormat::Kdbx => kdbx::parse(bytes, password),
        ImportFormat::Quietkey => unreachable!(),
    }
}

pub fn normalized_duplicate_key(title: &str, username: &str, url: &str) -> String {
    let title = title.trim().to_lowercase();
    let username = username.trim().to_lowercase();
    let url = normalize_url(url.trim());
    format!(
        "{}:{}|{}:{}|{}:{}",
        title.len(),
        title,
        username.len(),
        username,
        url.len(),
        url
    )
}
fn normalize_url(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_owned();
    };
    let split = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(split);
    let authority = if let Some((userinfo, host)) = authority.rsplit_once('@') {
        format!("{userinfo}@{}", host.to_lowercase())
    } else {
        authority.to_lowercase()
    };
    format!(
        "{}://{}{}",
        scheme.to_lowercase(),
        authority,
        if tail == "/" { "" } else { tail }
    )
}
fn expiry(value: &str) -> Result<Option<i64>, ()> {
    let value = value.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("never") {
        return Ok(None);
    }
    if let Ok(date) = DateTime::parse_from_rfc3339(value) {
        return Ok(Some(date.timestamp_millis()));
    }
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        return Ok(Some(
            date.and_hms_opt(0, 0, 0)
                .ok_or(())?
                .and_utc()
                .timestamp_millis(),
        ));
    }
    Err(())
}
fn issue(output: &mut ParsedImport, row: usize, message: &'static str) {
    output.issues.push(ImportIssue {
        row,
        message: message.into(),
    });
}
fn remember_group(groups: &mut BTreeSet<Vec<String>>, path: &[String]) -> Result<(), ImportError> {
    if path.len() > MAX_GROUP_DEPTH || path.iter().any(|s| s.len() > 512 || s.contains('\0')) {
        return Err(ImportError::ResourceLimit);
    }
    for depth in 1..=path.len() {
        groups.insert(path[..depth].to_vec());
    }
    if groups.len() > MAX_GROUPS {
        return Err(ImportError::ResourceLimit);
    }
    Ok(())
}
fn add_entry(
    output: &mut ParsedImport,
    groups: &mut BTreeSet<Vec<String>>,
    entry: ImportEntry,
) -> Result<(), ImportError> {
    if entry.title.trim().is_empty() {
        issue(output, entry.row, "The entry has no title.");
    } else if entry.title.len() > 512
        || entry.username.len() > 512
        || entry.password.len() > 4096
        || entry.url.len() > 4096
        || entry.notes.len() > 65536
        || entry
            .group_path
            .iter()
            .any(|p| p.len() > 512 || p.contains('\0'))
        || [
            &entry.title,
            &entry.username,
            &entry.password,
            &entry.url,
            &entry.notes,
        ]
        .iter()
        .any(|s| s.contains('\0'))
    {
        issue(
            output,
            entry.row,
            "A field is too large or contains a null character.",
        );
    } else {
        remember_group(groups, &entry.group_path)?;
        output.entries.push(entry);
    }
    Ok(())
}
fn feature_warning(output: &mut ParsedImport) {
    issue(output, 0, "Attachments, history, custom fields, TOTP, auto-type settings and other source metadata are not migrated. Keep the original vault.");
}

#[cfg(test)]
mod tests;
