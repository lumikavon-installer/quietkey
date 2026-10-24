use crate::{
    config::{CompressionConfig, DatabaseConfig, InnerCipherConfig, KdfConfig, OuterCipherConfig},
    crypt::{calculate_sha256, ciphers::Cipher},
    db::{Database, DatabaseFormatError, DatabaseOpenError},
    format::DatabaseVersion,
    key::{DatabaseKey, DatabaseKeyError},
};

use byteorder::{ByteOrder, LittleEndian};
use thiserror::Error;

use std::convert::TryFrom;

#[derive(Debug)]
struct KDBX3Header {
    // https://gist.github.com/msmuenchen/9318327
    outer_cipher: OuterCipherConfig,
    compression: CompressionConfig,
    master_seed: Vec<u8>,

    transform_seed: Vec<u8>,
    kdf_config: KdfConfig,

    outer_iv: Vec<u8>,
    protected_stream_key: Vec<u8>,
    stream_start: Vec<u8>,
    inner_cipher: InnerCipherConfig,
    body_start: usize,
}

fn parse_outer_header(data: &[u8]) -> Result<KDBX3Header, Kdbx3OuterHeaderError> {
    let mut outer_cipher: Option<OuterCipherConfig> = None;
    let mut compression: Option<CompressionConfig> = None;
    let mut master_seed: Option<Vec<u8>> = None;
    let mut transform_seed: Option<Vec<u8>> = None;
    let mut transform_rounds: Option<u64> = None;
    let mut outer_iv: Option<Vec<u8>> = None;
    let mut protected_stream_key: Option<Vec<u8>> = None;
    let mut stream_start: Option<Vec<u8>> = None;
    let mut inner_cipher: Option<InnerCipherConfig> = None;

    // skip over the version header
    let mut pos = DatabaseVersion::get_version_header_size();

    // parse header
    loop {
        // parse header blocks.
        //
        // every block is a triplet of (3 + entry_length) bytes with this structure:
        //
        // (
        //   entry_type: u8,                        // a numeric entry type identifier
        //   entry_length: u16,                     // length of the entry buffer
        //   entry_buffer: [u8; entry_length]       // the entry buffer
        // )

        let entry_type = *data.get(pos).ok_or(Kdbx3OuterHeaderError::UnexpectedEof)?;

        let entry_length = data
            .get((pos + 1)..(pos + 3))
            .ok_or(Kdbx3OuterHeaderError::UnexpectedEof)?;
        let entry_length: usize = LittleEndian::read_u16(entry_length) as usize;

        let entry_buffer = data
            .get((pos + 3)..(pos + 3 + entry_length))
            .ok_or(Kdbx3OuterHeaderError::UnexpectedEof)?;

        pos += 3 + entry_length;

        match entry_type {
            // END - finished parsing header
            0 => {
                break;
            }

            // COMMENT
            1 => {}

            // CIPHERID - a UUID specifying which cipher suite
            //            should be used to encrypt the payload
            2 => {
                outer_cipher = Some(OuterCipherConfig::try_from(entry_buffer)?);
            }

            // COMPRESSIONFLAGS - first byte determines compression of payload
            3 => {
                compression = Some(CompressionConfig::try_from(LittleEndian::read_u32(
                    entry_buffer,
                ))?);
            }

            // MASTERSEED - Master seed for deriving the master key
            4 => master_seed = Some(entry_buffer.to_vec()),

            // TRANSFORMSEED - Seed used in deriving the transformed key
            5 => transform_seed = Some(entry_buffer.to_vec()),

            // TRANSFORMROUNDS - Number of rounds used in derivation of transformed key
            6 => transform_rounds = Some(LittleEndian::read_u64(entry_buffer)),

            // ENCRYPTIONIV - Initialization Vector for decrypting the payload
            7 => outer_iv = Some(entry_buffer.to_vec()),

            // PROTECTEDSTREAMKEY - Key for decrypting the inner protected values
            8 => protected_stream_key = Some(entry_buffer.to_vec()),

            // STREAMSTARTBYTES - First bytes of decrypted payload (to check correct decryption)
            9 => stream_start = Some(entry_buffer.to_vec()),

            // INNERRANDOMSTREAMID - specifies which cipher suite
            //                       to use for decrypting the inner protected values
            10 => {
                inner_cipher = Some(InnerCipherConfig::try_from(LittleEndian::read_u32(
                    entry_buffer,
                ))?);
            }

            _ => {
                return Err(Kdbx3OuterHeaderError::InvalidOuterHeaderEntry(entry_type));
            }
        };
    }

    // at this point, the header needs to be fully defined - unwrap options and return errors if
    // something is missing

    fn get_or_err<T>(v: Option<T>, err: &'static str) -> Result<T, Kdbx3OuterHeaderError> {
        v.ok_or(Kdbx3OuterHeaderError::IncompleteOuterHeader(err))
    }

    let outer_cipher = get_or_err(outer_cipher, "Outer Cipher ID")?;
    let compression = get_or_err(compression, "Compression ID")?;
    let master_seed = get_or_err(master_seed, "Master seed")?;
    let transform_seed = get_or_err(transform_seed, "Transform seed")?;
    let transform_rounds = get_or_err(transform_rounds, "Number of transformation rounds")?;
    let outer_iv = get_or_err(outer_iv, "Outer cipher IV")?;
    let protected_stream_key = get_or_err(protected_stream_key, "Protected stream key")?;
    let stream_start = get_or_err(stream_start, "Stream start bytes")?;
    let inner_cipher = get_or_err(inner_cipher, "Inner cipher ID")?;

    // KDF type is always AES for KDBX3
    let kdf_config = KdfConfig::Aes {
        rounds: transform_rounds,
    };

    Ok(KDBX3Header {
        outer_cipher,
        compression,
        master_seed,
        transform_seed,
        kdf_config,
        outer_iv,
        protected_stream_key,
        stream_start,
        inner_cipher,
        body_start: pos,
    })
}

/// Errors related to parsing the outer header of a KDBX3 database
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Kdbx3OuterHeaderError {
    /// Errors related to parsing the inner cipher configuration
    #[error(transparent)]
    InnerCipher(#[from] crate::config::InnerCipherConfigError),

    /// Errors related to parsing the outer cipher configuration
    #[error(transparent)]
    OuterCipher(#[from] crate::config::OuterCipherConfigError),

    /// Errors related to parsing the compression configuration
    #[error(transparent)]
    Compression(#[from] crate::config::CompressionConfigError),

    /// An outer header entry has an invalid type identifier
    #[error("Encountered invalid outer header entry with type {0}")]
    InvalidOuterHeaderEntry(u8),

    /// The outer header is missing a required entry
    #[error("Outer header is missing {0}")]
    IncompleteOuterHeader(&'static str),

    /// Encountered an unexpected end of file while reading the outer header
    #[error("Unexpected end of file while reading outer header")]
    UnexpectedEof,
}

/// Open, decrypt and parse a KeePass database from a source and a password
pub(crate) fn parse_kdbx3(
    data: &[u8],
    db_key: &DatabaseKey,
) -> Result<Database, DatabaseOpenError> {
    let (config, mut inner_decryptor, xml) = decrypt_kdbx3(data, db_key)?;
    let xml = zeroize::Zeroizing::new(xml);

    // Parse XML data blocks
    let mut db =
        crate::format::xml_db::parse_xml(&xml, &[], &mut *inner_decryptor).map_err(|e| {
            DatabaseOpenError::Format(DatabaseFormatError::Kdbx3(Kdbx3OpenError::Xml(e)))
        })?;

    db.config = config;

    Ok(db)
}

/// Open and decrypt a KeePass KDBX3 database from a source and a password
#[allow(clippy::type_complexity)]
pub(crate) fn decrypt_kdbx3(
    data: &[u8],
    db_key: &DatabaseKey,
) -> Result<(DatabaseConfig, Box<dyn Cipher>, Vec<u8>), DatabaseOpenError> {
    let version = DatabaseVersion::parse(data)?;
    let header = parse_outer_header(data).map_err(|e| {
        DatabaseOpenError::Format(DatabaseFormatError::Kdbx3(Kdbx3OpenError::OuterHeader(e)))
    })?;

    let inner_decryptor = header
        .inner_cipher
        .get_cipher(&header.protected_stream_key)?;

    let config = DatabaseConfig {
        version,
        outer_cipher_config: header.outer_cipher,
        compression_config: header.compression,
        inner_cipher_config: header.inner_cipher,
        kdf_config: header.kdf_config,
        public_custom_data: Default::default(),
    };

    let mut pos = header.body_start;

    // Turn enums into appropriate trait objects
    let compression = config.compression_config.get_compression();

    // Rest of file after header is payload
    let payload_encrypted = data.get(pos..).ok_or(DatabaseOpenError::UnexpectedEof)?;

    // derive master key from composite key, transform_seed, transform_rounds and master_seed
    let key_elements = db_key.get_key_elements()?;
    let key_elements: Vec<&[u8]> = key_elements.iter().map(|v| &v[..]).collect();
    let composite_key = calculate_sha256(&key_elements);

    // transform the key
    let transformed_key = config
        .kdf_config
        .get_kdf_seeded(&header.transform_seed)
        .transform_key(&composite_key)?;

    let master_key = calculate_sha256(&[header.master_seed.as_ref(), &transformed_key]);

    // Decrypt payload
    let payload = zeroize::Zeroizing::new(
        config
            .outer_cipher_config
            .get_cipher(&master_key, header.outer_iv.as_ref())?
            .decrypt(payload_encrypted)?,
    );

    // Check if we decrypted correctly
    let payload_start = payload
        .get(0..header.stream_start.len())
        .ok_or(DatabaseOpenError::UnexpectedEof)?;
    if payload_start != header.stream_start.as_slice() {
        return Err(DatabaseKeyError::IncorrectKey.into());
    }

    let mut buf = zeroize::Zeroizing::new(Vec::new());

    pos = 32;
    let mut block_index = 0;
    loop {
        // Parse blocks in payload.
        //
        // Each block is a tuple of size (40 + block_size) with structure:
        //
        // (
        //   block_id: u32,                                 // a numeric block ID (starts at 0)
        //   block_hash: [u8, 32],                          // SHA256 of block_buffer_compressed
        //   block_size: u32,                               // block_size size in bytes
        //   block_buffer_compressed: [u8, block_size]      // Block data, possibly compressed
        // )

        let block_id = payload
            .get(pos..pos + 4)
            .ok_or(DatabaseOpenError::UnexpectedEof)?;
        if LittleEndian::read_u32(block_id) as usize != block_index {
            return Err(DatabaseFormatError::Kdbx3(Kdbx3OpenError::InvalidBlockStream).into());
        }
        let block_hash = payload
            .get((pos + 4)..(pos + 36))
            .ok_or(DatabaseOpenError::UnexpectedEof)?;

        let block_size = payload
            .get((pos + 36)..(pos + 40))
            .ok_or(DatabaseOpenError::UnexpectedEof)?;
        let block_size = LittleEndian::read_u32(block_size) as usize;

        // A block with size 0 means we have hit EOF
        if block_size == 0 {
            if block_hash != [0u8; 32] || pos + 40 != payload.len() {
                return Err(DatabaseFormatError::Kdbx3(Kdbx3OpenError::InvalidBlockStream).into());
            }
            break;
        }

        let block_buffer_compressed = payload
            .get((pos + 40)..(pos + 40 + block_size))
            .ok_or(DatabaseOpenError::UnexpectedEof)?;

        // Test block hash
        let block_hash_check = calculate_sha256(&[block_buffer_compressed]);
        if block_hash != block_hash_check.as_slice() {
            return Err(DatabaseOpenError::Format(DatabaseFormatError::Kdbx3(
                Kdbx3OpenError::BlockHashMismatch(block_index),
            )));
        }

        // Decompress block_buffer_compressed
        buf.extend_from_slice(block_buffer_compressed);

        pos += 40 + block_size;
        block_index += 1;
    }

    let mut xml = zeroize::Zeroizing::new(compression.decompress(&buf)?);
    // The encrypted HeaderHash authenticates the entire outer header, including
    // the protected-stream key, before any protected field is decrypted.
    let expected = calculate_sha256(&[data
        .get(..header.body_start)
        .ok_or(DatabaseOpenError::UnexpectedEof)?]);
    crate::format::xml_db::bounded::verify_header_hash(&xml, expected.as_slice())
        .map_err(|e| DatabaseFormatError::Kdbx3(Kdbx3OpenError::Xml(e)))?;

    Ok((config, inner_decryptor, std::mem::take(&mut *xml)))
}

/// Errors related to opening a KDBX3 database
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Kdbx3OpenError {
    /// Invalid block indexes, terminal hash, or trailing payload.
    #[error("invalid KDBX3 block stream")]
    InvalidBlockStream,
    /// Errors related to parsing the outer header of the KDBX3 database
    #[error(transparent)]
    OuterHeader(#[from] Kdbx3OuterHeaderError),

    /// A data block has a hash that does not match the expected hash, indicating possible corruption
    #[error("block hash mismatch at block index {0}")]
    BlockHashMismatch(usize),

    /// Errors related to parsing the inner XML database of the KDBX3 file
    #[error(transparent)]
    Xml(#[from] crate::format::xml_db::ParseXmlError),
}

#[cfg(all(test, feature = "save_kdbx4"))]
mod import_tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    fn tlv(t: u8, v: &[u8]) -> Vec<u8> {
        let mut b = vec![t];
        b.extend((v.len() as u16).to_le_bytes());
        b.extend(v);
        b
    }
    // All bytes and passwords below are synthetic; no fixture contains user data.
    fn fixture(mutate_blocks: impl FnOnce(&mut Vec<u8>), hash_mode: u8) -> (Vec<u8>, usize) {
        let mut header = vec![3, 0xd9, 0xa2, 0x9a, 0x67, 0xfb, 0x4b, 0xb5, 1, 0, 3, 0];
        header.extend(tlv(2, &OuterCipherConfig::AES256.dump()));
        header.extend(tlv(3, &0u32.to_le_bytes()));
        header.extend(tlv(4, &[1; 32]));
        header.extend(tlv(5, &[2; 32]));
        header.extend(tlv(6, &2u64.to_le_bytes()));
        header.extend(tlv(7, &[3; 16]));
        let key_pos = header.len() + 3;
        header.extend(tlv(8, &[4; 32]));
        header.extend(tlv(9, &[5; 32]));
        header.extend(tlv(10, &2u32.to_le_bytes()));
        header.extend(tlv(0, b"\r\n\r\n"));
        let hash = STANDARD.encode(calculate_sha256(&[&header]));
        let mut inner = InnerCipherConfig::Salsa20.get_cipher(&[4; 32]).unwrap();
        let protected = STANDARD.encode(inner.encrypt(b"synthetic secret").unwrap());
        let meta = match hash_mode {
            0 => format!("<HeaderHash>{hash}</HeaderHash>"),
            1 => String::new(),
            _ => format!("<HeaderHash>{}</HeaderHash>", STANDARD.encode([9; 32])),
        };
        let xml=format!("<KeePassFile><Meta>{meta}</Meta><Root><Group><UUID>AAAAAAAAAAAAAAAAAAAAAA==</UUID><Name>Synthetic</Name><Entry><UUID>AQAAAAAAAAAAAAAAAAAAAA==</UUID><String><Key>Password</Key><Value Protected=\"True\">{protected}</Value></String></Entry></Group></Root></KeePassFile>");
        let mut blocks = Vec::new();
        blocks.extend(0u32.to_le_bytes());
        blocks.extend(calculate_sha256(&[xml.as_bytes()]));
        blocks.extend((xml.len() as u32).to_le_bytes());
        blocks.extend(xml.as_bytes());
        blocks.extend(1u32.to_le_bytes());
        blocks.extend([0; 32]);
        blocks.extend(0u32.to_le_bytes());
        mutate_blocks(&mut blocks);
        let dbkey = DatabaseKey::new().with_password("synthetic fixture password");
        let elements = dbkey.get_key_elements().unwrap();
        let slices: Vec<&[u8]> = elements.iter().map(|v| v.as_slice()).collect();
        let composite = calculate_sha256(&slices);
        let transformed = KdfConfig::Aes { rounds: 2 }
            .get_kdf_seeded(&[2; 32])
            .transform_key(&composite)
            .unwrap();
        let master = calculate_sha256(&[&[1; 32], &transformed]);
        let mut body = vec![5; 32];
        body.extend(blocks);
        let ciphertext = OuterCipherConfig::AES256
            .get_cipher(&master, &[3; 16])
            .unwrap()
            .encrypt(&body)
            .unwrap();
        header.extend(ciphertext);
        (header, key_pos)
    }
    fn open(bytes: &[u8]) -> Result<Database, DatabaseOpenError> {
        Database::parse(
            bytes,
            DatabaseKey::new().with_password("synthetic fixture password"),
        )
    }
    #[test]
    fn import_kdbx3_rejects_tampered_stream_key_before_password_parse() {
        let (good, key_pos) = fixture(|_| {}, 0);
        let db = open(&good).unwrap();
        assert_eq!(
            db.root().entries().next().unwrap().get_password(),
            Some("synthetic secret")
        );
        let mut bad = good;
        bad[key_pos] ^= 1;
        assert!(matches!(
            open(&bad),
            Err(DatabaseOpenError::Format(DatabaseFormatError::Kdbx3(
                Kdbx3OpenError::Xml(crate::error::ParseXmlError::HeaderHashMismatch)
            )))
        ));
        for mode in [1, 2] {
            assert!(open(&fixture(|_| {}, mode).0).is_err());
        }
    }
    #[test]
    fn import_kdbx3_requires_exact_indexes_hashes_and_terminal() {
        for mode in 0..5 {
            let (bytes, _) = fixture(
                |blocks| match mode {
                    0 => blocks[0] = 1,
                    1 => blocks[4] ^= 1,
                    2 => {
                        blocks.pop();
                    }
                    3 => blocks.push(0),
                    _ => {
                        let p = blocks.len() - 36;
                        blocks[p] = 1;
                    }
                },
                0,
            );
            assert!(open(&bytes).is_err());
        }
    }
}
