# QuietKey cryptography and password generation

This document describes recovered implementation 0.2.0. It does not claim that historical source or test results were preserved, and it is not a security audit.

## Authenticated file format

The binary envelope is `header || ciphertext || tag`. The entire 76-byte header is the AEAD associated data. All integers are unsigned little-endian. Version 1 has no optional, ignored, or unordered fields.

| Offset | Bytes | Value |
| --- | ---: | --- |
| 0 | 8 | ASCII `QUIETKEY` |
| 8 | 2 | File format version `1` |
| 10 | 1 | KDF identifier `1` = Argon2id |
| 11 | 1 | Cipher identifier `1` = XChaCha20-Poly1305 |
| 12 | 4 | Argon2 version `0x13` |
| 16 | 4 | Argon2 memory in KiB |
| 20 | 4 | Argon2 iterations |
| 24 | 4 | Argon2 parallelism |
| 28 | 2 | Salt length, exactly 16 |
| 30 | 2 | Nonce length, exactly 24 |
| 32 | 4 | Ciphertext plus authentication-tag length |
| 36 | 16 | Random salt |
| 52 | 24 | Random nonce |
| 76 | variable | Ciphertext followed by 16-byte tag |

New keys use Argon2id v1.3, 65,536 KiB, three iterations, four lanes, and a 32-byte output. Each creation/rekey generates a fresh 16-byte OS-random salt. Every encryption, including saves with a retained key, generates a fresh 24-byte OS-random nonce. Randomness failure returns an error; there is no deterministic fallback.

The main password is passed as its exact UTF-8 bytes. It is not trimmed or normalized. No plaintext main password or separate password-verifier hash is stored. The caller is responsible for new-password policy and for protecting the input's lifetime. Authentication failure has one fixed message for wrong passwords and damaged/tampered ciphertext.

Before deriving a key, decoding rejects unknown magic/version/KDF/cipher/Argon2 version, incorrect fixed lengths, truncation, trailing bytes, ciphertext/tag length mismatch, files larger than 32 MiB, and KDF costs outside these bounds:

- memory: 19,456–262,144 KiB
- iterations: 2–10
- parallelism: 1–8
- memory × iterations: at most 786,432 KiB-passes

These limits bound the accepted input's resource request. They are not a guarantee that the process cannot run out of memory, especially with concurrent operations. A successful `parse_header` only establishes acceptable framing; it does not establish authenticity. Only successful `decrypt` authenticates the full header and ciphertext, then parses and validates the vault data.

## Plaintext and allocation handling

The implementation uses RustCrypto `argon2` 0.5 with `hash_password_into_with_memory` and its zeroize feature. Argon2's working blocks are reserved fallibly in caller-owned `Zeroizing<Vec<Block>>`, then initialized without further growth. Derived keys are `Zeroizing<[u8; 32]>`.

`serde_json::to_writer` writes plaintext into a bounded sink. Before each append or growth, it checks the resulting length against 32 MiB minus the 76-byte envelope and 16-byte tag. This preserves serde's exact UTF-8 and JSON escaping. When growth is needed, it fallibly reserves a new zeroizing allocation, copies the current bytes, and drops/wipes the old allocation. It never reallocates a buffer already holding plaintext. AEAD operates in place with a detached tag; the output allocation contains only the public header and ciphertext. Decryption uses a fallibly reserved zeroizing scratch buffer and authenticates before deserialization.

Size-cap errors use `VAULT_TOO_LARGE` and the fixed message `The encrypted vault exceeds the 32 MiB size limit.` Allocation failures detected at these explicit reservations use `ALLOCATION_FAILED` and `Not enough memory to process the vault.` Errors do not include secret input or serializer diagnostics.

This is best-effort memory hygiene, not complete erasure or complete OOM safety. Model strings, serde/library internals, allocator behavior, compiler temporaries, OS swap or crash dumps, clipboard history, and frontend/IPC copies need separate consideration. Rust zeroization does not protect against a compromised process or operating system. Individual small allocations and operating-system overcommit can still fail outside the explicitly fallible paths. Filesystem durability, process locking, recovery, and session invalidation are separate layers.

## Password generation and strength advice

The generator uses OS randomness directly. It accepts lengths 8–128 and requires at least one enabled class: uppercase ASCII, lowercase ASCII, digits, or symbols. Character indexes use rejection sampling: values in the incomplete modulo tail are discarded. It generates an entire candidate uniformly from the enabled alphabet and rejects a candidate missing any selected class. Therefore the accepted output is uniform over permitted strings satisfying class coverage; no shuffle or forced-character placement is involved.

The optional ambiguous-character exclusion removes these exact characters: uppercase I and O; lowercase l and o; digits 1 and 0; pipe, grave accent, single/double quote, backslash, braces, brackets, and parentheses. Passwords remain ASCII. A 1,024-attempt bound returns an explicit failure instead of weakening coverage. Secret candidate bytes, random-pool bytes, and the returned string are zeroizing. No random seed is persisted.

Strength advice is a conservative local heuristic, not a breach lookup, dictionary-complete estimator, or crack-time guarantee. It considers Unicode character count, a small common-term list, repetition, and simple ascending/descending ASCII sequences. It does not require punctuation for a long passphrase. The returned report contains a score, label, and generic advice, never the supplied password. A weak-password flag cannot establish whether a password has ever been compromised.

## Verification

Unit tests cover deterministic framing, default KDF parameters, malformed/unknown headers, work-factor boundaries, independent encryption interoperability, fresh nonces, wrong-password and tamper rejection, exact Unicode/escape serialization, exact-at-limit and over-limit writes, fresh-allocation growth, and distinct injected allocation-failure vs size-cap errors. Password tests cover all 15 enabled-class combinations at lengths 8, 24, and 128 with ambiguous exclusion both on and off; invalid inputs; modulo-tail rejection; and Unicode-safe strength checks.

`crates/vault-core/tests/fixtures/crypto-libsodium.json` is a deliberately fictional vector generated independently using system libsodium 1.0.18. Its Unicode main password, public salt/nonce, derived test key, serialized plaintext, and encrypted file are intentionally public test data. `regenerate_crypto_vector.py` regenerates it using libsodium's Argon2id13 (one lane) and XChaCha20-Poly1305-IETF APIs. Rust tests derive the same key, decrypt the vector, reproduce the exact JSON bytes, and reproduce the exact ciphertext and tag using the recorded nonce. Production encryption never accepts a caller-supplied nonce. The vector uses accepted low-end KDF parameters to keep tests bounded; a separate test checks production defaults without reducing them.

Sources: [RustCrypto Argon2 0.5.3](https://docs.rs/argon2/0.5.3/argon2/), [RustCrypto XChaCha20-Poly1305 0.10.1](https://docs.rs/chacha20poly1305/0.10.1/chacha20poly1305/), [Argon2 RFC 9106](https://www.rfc-editor.org/rfc/rfc9106.html), [XChaCha draft](https://datatracker.ietf.org/doc/html/draft-irtf-cfrg-xchacha-03). The XChaCha document is a draft, not a published RFC.
