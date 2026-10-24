//! Versioned, bounded authenticated encryption for the local vault.
//!
//! Only `decrypt` authenticates a header. `parse_header` is an inexpensive,
//! unauthenticated framing check. No password verifier or password is persisted.

use crate::error::{Result, VaultError};
use crate::model::VaultData;
use argon2::{Algorithm, Argon2, Block, Params, Version};
use chacha20poly1305::{
    aead::{AeadInPlace, KeyInit},
    Tag, XChaCha20Poly1305, XNonce,
};
use serde::Serialize;
use std::io::{self, Write};
use zeroize::Zeroizing;

pub type VaultKey = Zeroizing<[u8; 32]>;
pub const MAX_ENCRYPTED_FILE_BYTES: usize = 32 * 1024 * 1024;
pub const HEADER_BYTES: usize = 76;
pub const TAG_BYTES: usize = 16;
pub const MAX_PLAINTEXT_BYTES: usize = MAX_ENCRYPTED_FILE_BYTES - HEADER_BYTES - TAG_BYTES;
const MAGIC: &[u8; 8] = b"QUIETKEY";
const FORMAT_VERSION: u16 = 1;
const ARGON2ID: u8 = 1;
const XCHACHA20_POLY1305: u8 = 1;
const ARGON2_VERSION: u32 = 0x13;
const ALLOCATION_MESSAGE: &str = "Not enough memory to process the vault.";
const SIZE_MESSAGE: &str = "The encrypted vault exceeds the 32 MiB size limit.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CryptoHeader {
    memory_kib: u32,
    iterations: u32,
    parallelism: u32,
    salt: [u8; 16],
}

impl CryptoHeader {
    pub fn memory_kib(&self) -> u32 {
        self.memory_kib
    }
    pub fn iterations(&self) -> u32 {
        self.iterations
    }
    pub fn parallelism(&self) -> u32 {
        self.parallelism
    }

    fn params(&self) -> Result<Params> {
        if !(19_456..=262_144).contains(&self.memory_kib)
            || !(2..=10).contains(&self.iterations)
            || !(1..=8).contains(&self.parallelism)
            || u64::from(self.memory_kib) * u64::from(self.iterations) > 786_432
        {
            return Err(VaultError::new(
                "KDF_LIMIT",
                "The vault's key derivation settings are outside the supported safety limits.",
            ));
        }
        Params::new(self.memory_kib, self.iterations, self.parallelism, Some(32)).map_err(|_| {
            VaultError::new(
                "KDF_LIMIT",
                "The vault's key derivation settings are invalid.",
            )
        })
    }

    fn encode(&self, nonce: &[u8; 24], ciphertext_len: usize) -> Result<[u8; HEADER_BYTES]> {
        self.params()?;
        if !(TAG_BYTES..=MAX_ENCRYPTED_FILE_BYTES - HEADER_BYTES).contains(&ciphertext_len) {
            return Err(size_error());
        }
        let mut bytes = [0; HEADER_BYTES];
        bytes[..8].copy_from_slice(MAGIC);
        bytes[8..10].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
        bytes[10] = ARGON2ID;
        bytes[11] = XCHACHA20_POLY1305;
        bytes[12..16].copy_from_slice(&ARGON2_VERSION.to_le_bytes());
        bytes[16..20].copy_from_slice(&self.memory_kib.to_le_bytes());
        bytes[20..24].copy_from_slice(&self.iterations.to_le_bytes());
        bytes[24..28].copy_from_slice(&self.parallelism.to_le_bytes());
        bytes[28..30].copy_from_slice(&16u16.to_le_bytes());
        bytes[30..32].copy_from_slice(&24u16.to_le_bytes());
        bytes[32..36].copy_from_slice(&(ciphertext_len as u32).to_le_bytes());
        bytes[36..52].copy_from_slice(&self.salt);
        bytes[52..76].copy_from_slice(nonce);
        Ok(bytes)
    }
}

/// Create fresh salt and derive a key. Password policy belongs to the caller.
/// Password bytes are used exactly, without trimming or Unicode normalization.
pub fn create_key(password: &str) -> Result<(CryptoHeader, VaultKey)> {
    let mut header = CryptoHeader {
        memory_kib: 65_536,
        iterations: 3,
        parallelism: 4,
        salt: [0; 16],
    };
    random_bytes(&mut header.salt)?;
    let key = derive_key(password, &header)?;
    Ok((header, key))
}

fn derive_key(password: &str, header: &CryptoHeader) -> Result<VaultKey> {
    let params = header.params()?;
    let block_count = params.block_count();
    // Reserve while empty: no plaintext-containing allocation can be reallocated.
    // The allocation remains caller-owned and zeroizing on both success and error.
    let mut memory = Zeroizing::new(Vec::<Block>::new());
    memory
        .try_reserve_exact(block_count)
        .map_err(|_| allocation_error())?;
    memory.resize(block_count, Block::new());
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into_with_memory(password.as_bytes(), &header.salt, &mut *key, &mut *memory)
        .map_err(|_| {
            VaultError::new(
                "KEY_DERIVATION_FAILED",
                "The vault key could not be derived.",
            )
        })?;
    Ok(key)
}

/// Reject unsupported formats, malformed lengths and excessive KDF costs before KDF.
/// This function does not authenticate the file; success is not proof of integrity.
pub fn parse_header(bytes: &[u8]) -> Result<CryptoHeader> {
    if bytes.len() > MAX_ENCRYPTED_FILE_BYTES {
        return Err(size_error());
    }
    if bytes.len() < HEADER_BYTES + TAG_BYTES {
        return Err(format_error());
    }
    if &bytes[..8] != MAGIC {
        return Err(format_error());
    }
    if read_u16(bytes, 8) != FORMAT_VERSION
        || bytes[10] != ARGON2ID
        || bytes[11] != XCHACHA20_POLY1305
        || read_u32(bytes, 12) != ARGON2_VERSION
    {
        return Err(VaultError::new(
            "FORMAT_UNSUPPORTED",
            "This vault uses an unsupported format or cryptographic algorithm.",
        ));
    }
    if read_u16(bytes, 28) != 16 || read_u16(bytes, 30) != 24 {
        return Err(format_error());
    }
    let ciphertext_len = read_u32(bytes, 32) as usize;
    if ciphertext_len < TAG_BYTES || ciphertext_len != bytes.len() - HEADER_BYTES {
        return Err(format_error());
    }
    let mut salt = [0; 16];
    salt.copy_from_slice(&bytes[36..52]);
    let header = CryptoHeader {
        memory_kib: read_u32(bytes, 16),
        iterations: read_u32(bytes, 20),
        parallelism: read_u32(bytes, 24),
        salt,
    };
    header.params()?;
    Ok(header)
}

/// Encrypt a complete JSON payload using a fresh OS-random 192-bit nonce.
pub fn encrypt(data: &VaultData, header: &CryptoHeader, key: &[u8; 32]) -> Result<Vec<u8>> {
    data.validate()?;
    encrypt_serializable(data, header, key)
}

fn encrypt_serializable<T: Serialize + ?Sized>(
    data: &T,
    header: &CryptoHeader,
    key: &[u8; 32],
) -> Result<Vec<u8>> {
    header.params()?;
    let mut plaintext = serialize_bounded(data, MAX_PLAINTEXT_BYTES)?;
    let mut nonce = [0; 24];
    random_bytes(&mut nonce)?;
    seal_bytes(&mut plaintext, header, key, &nonce)
}

fn seal_bytes(
    plaintext: &mut [u8],
    header: &CryptoHeader,
    key: &[u8; 32],
    nonce: &[u8; 24],
) -> Result<Vec<u8>> {
    let ciphertext_len = plaintext
        .len()
        .checked_add(TAG_BYTES)
        .ok_or_else(size_error)?;
    let aad = header.encode(nonce, ciphertext_len)?;
    let mut out = Vec::new();
    out.try_reserve_exact(HEADER_BYTES + ciphertext_len)
        .map_err(|_| allocation_error())?;
    let cipher = XChaCha20Poly1305::new(key.into());
    let tag = cipher
        .encrypt_in_place_detached(XNonce::from_slice(nonce), &aad, plaintext)
        .map_err(|_| VaultError::new("ENCRYPTION_FAILED", "The vault could not be encrypted."))?;
    out.extend_from_slice(&aad);
    out.extend_from_slice(plaintext);
    out.extend_from_slice(&tag);
    Ok(out)
}

/// Authenticate the complete header and ciphertext before JSON deserialization.
pub fn decrypt(bytes: &[u8], password: &str) -> Result<(VaultData, CryptoHeader, VaultKey)> {
    let header = parse_header(bytes)?;
    let key = derive_key(password, &header)?;
    let plaintext = open_bytes(bytes, &key)?;
    let data: VaultData = serde_json::from_slice(&plaintext)
        .map_err(|_| VaultError::new("INVALID_VAULT", "The decrypted vault data is invalid."))?;
    data.validate()?;
    Ok((data, header, key))
}

fn open_bytes(bytes: &[u8], key: &[u8; 32]) -> Result<Zeroizing<Vec<u8>>> {
    // Also keep this internal helper safe if called separately by future code.
    parse_header(bytes)?;
    let tag_offset = bytes.len() - TAG_BYTES;
    let ciphertext = &bytes[HEADER_BYTES..tag_offset];
    let mut plaintext = Zeroizing::new(Vec::new());
    plaintext
        .try_reserve_exact(ciphertext.len())
        .map_err(|_| allocation_error())?;
    plaintext.extend_from_slice(ciphertext);
    let cipher = XChaCha20Poly1305::new(key.into());
    cipher
        .decrypt_in_place_detached(
            XNonce::from_slice(&bytes[52..76]),
            &bytes[..HEADER_BYTES],
            &mut plaintext,
            Tag::from_slice(&bytes[tag_offset..]),
        )
        .map_err(|_| {
            VaultError::new(
                "AUTH_FAILED",
                "The password is incorrect or the vault is damaged.",
            )
        })?;
    Ok(plaintext)
}

fn random_bytes(out: &mut [u8]) -> Result<()> {
    getrandom::getrandom(out)
        .map_err(|_| VaultError::new("RANDOM_FAILED", "Secure system randomness is unavailable."))
}
fn read_u16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}
fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}
fn allocation_error() -> VaultError {
    VaultError::new("ALLOCATION_FAILED", ALLOCATION_MESSAGE)
}
fn size_error() -> VaultError {
    VaultError::new("VAULT_TOO_LARGE", SIZE_MESSAGE)
}
fn format_error() -> VaultError {
    VaultError::new(
        "INVALID_VAULT",
        "The encrypted vault file is malformed or truncated.",
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SinkFailure {
    Size,
    Allocation,
}

/// A plaintext sink which never reallocates a secret-containing allocation.
/// serde writes are checked before append and before capacity allocation. Growth
/// copies into a separately allocated Zeroizing buffer and wipes the old buffer.
struct SecretWriter {
    bytes: Zeroizing<Vec<u8>>,
    limit: usize,
    failure: Option<SinkFailure>,
    #[cfg(test)]
    fail_allocation: bool,
}
impl SecretWriter {
    fn new(limit: usize) -> Self {
        Self {
            bytes: Zeroizing::new(Vec::new()),
            limit,
            failure: None,
            #[cfg(test)]
            fail_allocation: false,
        }
    }
    fn reject(&mut self, failure: SinkFailure) -> io::Error {
        self.failure = Some(failure);
        io::Error::from(match failure {
            SinkFailure::Size => io::ErrorKind::InvalidData,
            SinkFailure::Allocation => io::ErrorKind::OutOfMemory,
        })
    }
}
impl Write for SecretWriter {
    fn write(&mut self, input: &[u8]) -> io::Result<usize> {
        if let Some(failure) = self.failure {
            return Err(self.reject(failure));
        }
        let needed = self
            .bytes
            .len()
            .checked_add(input.len())
            .filter(|n| *n <= self.limit)
            .ok_or_else(|| self.reject(SinkFailure::Size))?;
        if needed > self.bytes.capacity() {
            let capacity = needed
                .max(self.bytes.capacity().saturating_mul(2))
                .max(1024)
                .min(self.limit);
            let mut replacement = Zeroizing::new(Vec::new());
            #[cfg(test)]
            if self.fail_allocation {
                return Err(self.reject(SinkFailure::Allocation));
            }
            replacement
                .try_reserve_exact(capacity)
                .map_err(|_| self.reject(SinkFailure::Allocation))?;
            replacement.extend_from_slice(&self.bytes);
            self.bytes = replacement; // Drop zeroizes the previous allocation.
        }
        self.bytes.extend_from_slice(input); // Capacity is already sufficient.
        Ok(input.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn serialize_bounded<T: Serialize + ?Sized>(value: &T, limit: usize) -> Result<Zeroizing<Vec<u8>>> {
    serialize_into(value, SecretWriter::new(limit))
}
fn serialize_into<T: Serialize + ?Sized>(
    value: &T,
    mut writer: SecretWriter,
) -> Result<Zeroizing<Vec<u8>>> {
    if serde_json::to_writer(&mut writer, value).is_err() {
        return Err(match writer.failure {
            Some(SinkFailure::Size) => size_error(),
            Some(SinkFailure::Allocation) => allocation_error(),
            None => VaultError::new(
                "SERIALIZATION_FAILED",
                "The vault data could not be serialized.",
            ),
        });
    }
    Ok(writer.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn test_header() -> CryptoHeader {
        CryptoHeader {
            memory_kib: 19_456,
            iterations: 2,
            parallelism: 1,
            salt: [7; 16],
        }
    }
    fn framed_empty() -> Vec<u8> {
        let mut out = test_header().encode(&[9; 24], TAG_BYTES).unwrap().to_vec();
        out.extend_from_slice(&[0; TAG_BYTES]);
        out
    }
    fn from_hex(value: &str) -> Vec<u8> {
        assert_eq!(value.len() % 2, 0);
        value
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| {
                let digit = |n: u8| -> u8 {
                    match n {
                        b'0'..=b'9' => n - b'0',
                        b'a'..=b'f' => n - b'a' + 10,
                        _ => panic!("fixture hex"),
                    }
                };
                (digit(p[0]) << 4) | digit(p[1])
            })
            .collect()
    }
    #[test]
    fn deterministic_header_layout_and_defaults() {
        let header = test_header();
        let bytes = header.encode(&[9; 24], 16).unwrap();
        assert_eq!(&bytes[..8], b"QUIETKEY");
        assert_eq!(&bytes[8..16], &[1, 0, 1, 1, 19, 0, 0, 0]);
        assert_eq!(&bytes[28..36], &[16, 0, 24, 0, 16, 0, 0, 0]);
        assert_eq!(parse_header(&framed_empty()).unwrap(), header);
        let (created, _) = create_key("fictional test master 🗝️").unwrap();
        assert_eq!(
            (created.memory_kib, created.iterations, created.parallelism),
            (65_536, 3, 4)
        );
        assert_ne!(created.salt, [0; 16]);
    }
    #[test]
    fn malformed_headers_rejected_without_kdf() {
        let original = framed_empty();
        for length in [0, 8, 75, 76, 91] {
            assert_eq!(
                parse_header(&original[..length]).unwrap_err().code,
                "INVALID_VAULT"
            );
        }
        for offset in [8, 10, 11, 12] {
            let mut bytes = original.clone();
            bytes[offset] = 99;
            assert_eq!(
                decrypt(&bytes, "unused").unwrap_err().code,
                "FORMAT_UNSUPPORTED"
            );
        }
        for offset in [28, 30, 32] {
            let mut bytes = original.clone();
            bytes[offset] ^= 1;
            assert_eq!(decrypt(&bytes, "unused").unwrap_err().code, "INVALID_VAULT");
        }
        let mut trailing = original.clone();
        trailing.push(0);
        assert_eq!(parse_header(&trailing).unwrap_err().code, "INVALID_VAULT");
        for (offset, value) in [
            (16, 19_455u32),
            (16, 262_145),
            (20, 1),
            (20, 11),
            (24, 0),
            (24, 9),
        ] {
            let mut bytes = original.clone();
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            assert_eq!(decrypt(&bytes, "unused").unwrap_err().code, "KDF_LIMIT");
        }
    }
    #[test]
    fn parameter_bounds_include_work_product() {
        for (m, t, p, valid) in [
            (19_456, 2, 1, true),
            (262_144, 3, 8, true),
            (262_144, 4, 1, false),
            (78_643, 10, 8, true),
            (78_644, 10, 8, false),
        ] {
            let header = CryptoHeader {
                memory_kib: m,
                iterations: t,
                parallelism: p,
                salt: [0; 16],
            };
            assert_eq!(header.params().is_ok(), valid);
        }
        assert_eq!(
            test_header()
                .encode(&[0; 24], MAX_ENCRYPTED_FILE_BYTES - HEADER_BYTES)
                .unwrap()
                .len(),
            HEADER_BYTES
        );
        assert_eq!(
            test_header()
                .encode(&[0; 24], MAX_ENCRYPTED_FILE_BYTES - HEADER_BYTES + 1)
                .unwrap_err()
                .code,
            "VAULT_TOO_LARGE"
        );
    }
    #[test]
    fn serde_exact_unicode_escaping_and_small_size_boundaries() {
        let examples = [
            json!(""),
            json!("中文🗝️e\u{301}"),
            json!("\0\n\r\t\"\\\u{001f}"),
            json!({"a": [1, true, null], "b": "🦀"}),
        ];
        for value in examples {
            let expected = serde_json::to_vec(&value).unwrap();
            assert_eq!(
                &*serialize_bounded(&value, expected.len()).unwrap(),
                &expected
            );
            assert_eq!(
                serialize_bounded(&value, expected.len() - 1)
                    .unwrap_err()
                    .code,
                "VAULT_TOO_LARGE"
            );
        }
        let large = "fictional\n\"中文".repeat(500);
        assert_eq!(
            &*serialize_bounded(&large, 30_000).unwrap(),
            &serde_json::to_vec(&large).unwrap()
        );
    }
    #[test]
    fn sink_checks_limit_before_allocating_or_appending() {
        let mut writer = SecretWriter::new(3);
        writer.write_all(b"abc").unwrap();
        let original_pointer = writer.bytes.as_ptr();
        let original_capacity = writer.bytes.capacity();
        writer.fail_allocation = true;
        assert!(writer.write_all(b"d").is_err());
        assert_eq!(writer.failure, Some(SinkFailure::Size));
        assert_eq!(&*writer.bytes, b"abc");
        assert_eq!(writer.bytes.capacity(), original_capacity);
        assert_eq!(writer.bytes.as_ptr(), original_pointer);
    }
    #[test]
    fn allocation_failure_has_distinct_fixed_error() {
        let mut writer = SecretWriter::new(100);
        writer.fail_allocation = true;
        let err = serialize_into("fictional secret not included in error", writer).unwrap_err();
        assert_eq!(err.code, "ALLOCATION_FAILED");
        assert_eq!(err.message, ALLOCATION_MESSAGE);
        let size = serialize_bounded("fictional", 0).unwrap_err();
        assert_eq!(size.code, "VAULT_TOO_LARGE");
        assert_eq!(size.message, SIZE_MESSAGE);
    }
    #[test]
    fn growth_uses_fresh_allocation_and_preserves_bytes() {
        let mut writer = SecretWriter::new(4096);
        writer.write_all(b"fictional").unwrap();
        let old = writer.bytes.as_ptr();
        writer.write_all(&[b'x'; 1500]).unwrap();
        assert_ne!(old, writer.bytes.as_ptr()); // Previous buffer is live while new one allocates.
        assert_eq!(&writer.bytes[..9], b"fictional");
        assert_eq!(writer.bytes.len(), 1509);
    }
    #[test]
    fn independent_libsodium_argon2id_and_aead_interoperability() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/crypto-libsodium.json")).unwrap();
        let file = from_hex(fixture["fileHex"].as_str().unwrap());
        let plain = from_hex(fixture["plaintextHex"].as_str().unwrap());
        let expected_key = from_hex(fixture["keyHex"].as_str().unwrap());
        let password = fixture["password"].as_str().unwrap();
        let (data, header, key) = decrypt(&file, password).unwrap();
        assert_eq!(key.as_slice(), expected_key.as_slice());
        assert_eq!(
            &*serialize_bounded(&data, MAX_PLAINTEXT_BYTES).unwrap(),
            &plain
        );
        let mut to_seal = Zeroizing::new(plain);
        let nonce: [u8; 24] = file[52..76].try_into().unwrap();
        assert_eq!(
            seal_bytes(&mut to_seal, &header, &key, &nonce).unwrap(),
            file
        );
    }
    #[test]
    fn fresh_nonces_authenticated_metadata_ciphertext_and_passwords() {
        let header = test_header();
        let password = "fictional exact UTF8 密码 🗝️ ";
        let key = derive_key(password, &header).unwrap();
        let data = VaultData::new("Fictional vault".to_owned());
        let a = encrypt(&data, &header, &key).unwrap();
        let b = encrypt(&data, &header, &key).unwrap();
        assert_ne!(&a[52..76], &b[52..76]);
        assert_ne!(a, b);
        assert_eq!(decrypt(&a, password).unwrap().0.name, data.name);
        assert_eq!(
            decrypt(&a, password.trim()).unwrap_err().code,
            "AUTH_FAILED"
        );
        for offset in [36, 52, HEADER_BYTES, a.len() - 1] {
            let mut tampered = a.clone();
            tampered[offset] ^= 1;
            assert_eq!(open_bytes(&tampered, &key).unwrap_err().code, "AUTH_FAILED");
        }
        let mut metadata = a;
        metadata[20..24].copy_from_slice(&3u32.to_le_bytes());
        assert_eq!(open_bytes(&metadata, &key).unwrap_err().code, "AUTH_FAILED");
    }
}
