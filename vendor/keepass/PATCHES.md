# QuietKey bounded-import patch set

Upstream: keepass 0.15.2, https://crates.io/crates/keepass/0.15.2
Official archive: https://crates.io/api/v1/crates/keepass/0.15.2/download
Archive SHA-256: 83630a8882d1f2a8c03ee00911b67904c1b878daf1d51efe3fed133d20fc9b87
Upstream source and MIT LICENSE are retained. Changes are confined to bounded import validation, source-order protected-value normalization, and sensitive temporary-buffer cleanup. Production does not enable save_kdbx4; synthetic tests may enable it.

Database::parse is only called after QuietKey's bounded outer-header/KDF preflight. This vendored library is not a replacement for that preflight. Database::open and utility APIs remain upstream APIs and are not production import entry points.

The rust-argon2 implementation and algorithm are retained. Its returned hash_raw Vec is wiped via Zeroizing; rust-argon2's internal work memory is not guaranteed to be zeroized by this patch. Process-memory erasure cannot be guaranteed for the entire parser or cryptographic stack. This limitation must not be represented as complete zeroization.

## Import changes

- Decompressed/no-compression payload cap: 32 MiB. Gzip must have exactly one complete member with no trailing bytes. Caps return `std::io::ErrorKind::OutOfMemory`.
- KDBX4 requires a verified terminal HMAC block with no trailing bytes. Inner TLVs check numeric length, singleton duplicates, key <= 128 bytes, known attachment flags, <= 10,000 attachments, and <= 32 MiB aggregate attachment bytes.
- KDBX3 checks sequential block IDs, SHA-256 hashes, exact zero-hash terminal block, and no trailing decrypted blocks. Its encrypted Meta/HeaderHash must equal SHA-256 of the entire outer header before parsing protected values.
- XML is validated before serde: UTF-8/XML 1.0 only; single KeePassFile; no DTD, PI, namespaces, invalid XML control characters or undeclared entities; depth <= 64; events <= 500,000; scalar <= 128 KiB; start tag <= 256 KiB; names <= 256 bytes; <= 32 attributes; <= 2,000 groups; <= 20,000 total live/history Entry nodes; <= 10,000 separators per Tags scalar.
- A bounded source-order pass consumes upstream Cipher bytes for Entry/String/Value and Meta/Binaries/Binary; all other Protected=True locations fail. Internal normalization attributes are rejected on input. String keys/values use an internal base64 envelope so serde cannot trim whitespace. Normalized XML cap: 96 MiB. Historical UUID must equal live UUID; nested History and duplicate String keys fail. Duplicate attachment IDs fail.
- XML attachments are decoded/decompressed before serde with <= 32 MiB aggregate and <= 10,000 items including inner-header attachments. Intermediate decrypted, normalized, gzip, binary and encoded-password buffers are Zeroizing. Plaintext Password model values use Value::protected. AES/Twofish owned keys and failed-padding buffers are wiped. This is best-effort cleanup, not a complete-memory-erasure guarantee.
- Binary timestamps require exactly eight decoded bytes, nonnegative seconds, and checked chrono duration/date arithmetic.
- Fixed upstream Twofish CBC decryption to truncate PKCS#7 padding before strict XML/trailing-data validation.

## Packaging and tests

Unused legacy rustfmt 0.10 dev dependency removed from normalized Cargo.toml. Cargo.toml.orig remains unchanged. The upstream test that referred to an unpublished test vault now creates an entirely synthetic in-memory vault under save_kdbx4. All additional tests use synthetic data only. Production import does not enable save_kdbx4.

## Independent Argon2 vectors

Fixed values in `import_argon2_matches_openssl_fixed_vectors` were generated locally by the installed official OpenSSL 3.5.7 (9 Jun 2026), default provider. Parameters: synthetic pass = 32 bytes 0x07, salt = 32 bytes 0x09, 32-byte output, 3 iterations, 64 KiB memory, 2 lanes, 1 OpenSSL worker; Argon2d and Argon2id, versions 16 and 19. The wrapper uses its ordinary parallel configuration; outputs must match independently generated fixed hashes.

Reproduce each vector with:

```
openssl kdf -keylen 32 -kdfopt hexpass:0707070707070707070707070707070707070707070707070707070707070707 -kdfopt hexsalt:0909090909090909090909090909090909090909090909090909090909090909 -kdfopt iter:3 -kdfopt memcost:64 -kdfopt lanes:2 -kdfopt threads:1 -kdfopt version:16 ARGON2D
```

Repeat with version 19 and algorithm ARGON2ID. Fixed outputs:

- ARGON2D v16: `0141289cd258917e3afcfbba6d3f5df9929edc8a2a827a943cdd016d03d6d84f`
- ARGON2D v19: `cdb24c765b9f5f953793884b37acc76bd5fbd70ceb482279dac41b15f4c38436`
- ARGON2ID v16: `2cae2806d3e1272aa5d1cbd0d139810d2d19d4cd6b5c868ceaedd41c63942540`
- ARGON2ID v19: `d607a40d9d0bed4a4abd86b3ff45ed8ea2b5d06287117870d24dd668262cdcb1`

Verification (fresh workspace, 2026-10-16): 78 tests with save_kdbx4 and 64 with no default features pass. Clippy --lib --no-default-features succeeds with inherited upstream warnings (multiple dependency versions, derivable Default, new_without_default); -D warnings does not pass on that upstream warning baseline.


## Adversarial XML audit follow-up

The independent core-import audit identified XML lexical acceptance gaps. Matching vendor fixes reject literal `]]>` in character data, raw `<` inside attribute values, declaration references/duplicate/unknown/out-of-order pseudo-attributes, declarations after any prior event, outside-root CDATA/entity references, and non-XML whitespace outside the root. A single initial UTF-8 BOM remains accepted; repeated or misplaced BOMs are rejected, and legal before/after-root comments remain accepted. Normalization now distinguishes empty elements directly from Event::Empty instead of inferring them from byte offsets, which were shifted by BOM stripping. Dedicated boundary tests cover these cases, including BOM plus empty elements and escaped `]]&#62;` that must remain legal.
