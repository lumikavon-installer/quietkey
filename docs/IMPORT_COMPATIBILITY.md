# Import compatibility and security boundaries

This is the reconstructed QuietKey 0.2 source. Results below are fresh runs on
2026-10-16; no results from the lost earlier workspace are reused.

## Supported import contract

- **QuietKey encrypted collection (.qkx):** a `QKEXPORT` magic and format version 1 followed by the existing authenticated encrypted vault envelope. Export uses an independent password of at least 12 characters with fresh salt and nonce. All entries, favorites, timestamps and exact group names (including empty groups) are supported within the 32 MiB encrypted file limit. Import previews and merges entries without replacing current vault settings; entry IDs are newly assigned. Overwrite of an existing duplicate keeps its existing identity, creation time and favorite state, as in the other import formats. New files only; existing paths and the active data-directory tree cannot be overwritten. Wrong passwords, tampering and unsupported files are rejected. This format is specific to QuietKey; KeePass 2 files use the separate KDBX/XML/CSV options below.

The importer parses borrowed bytes into `ParsedImport`; it never writes a vault.
The engine owns validation, duplicate preview, revision/session-bound preview
capabilities, expiry of capabilities, and atomic commit. CSV column indexes are
zero-based `Option<usize>` values. `expires_at` is optional Unix epoch milliseconds.
The native preview exposes titles and usernames, not passwords. Imported password
strings use `Zeroizing<String>`; the parsed structure is not serializable.

- **CSV:** UTF-8 (optional UTF-8 BOM), comma-separated, header row, RFC-style quoted
  fields, escaped double quotes and embedded line breaks. Automatic suggestions
  recognize KeePass 1.x `Account/Login Name/Password/Web Site/Comments`, KeePassXC
  `Group/Title/Username/Password/URL/Notes`, common Bitwarden login aliases, and
  selected Chinese field names. Missing/unknown title aliases require explicit
  mapping; column zero is never assumed to be safe display data. Headers must be
  nonempty and unique after case/separator normalization. Every known password
  alias column remains forbidden as a visible field even if another column is
  mapped as the password. Explicit unknown columns can be mapped as passwords.
  Group paths use `/`; expiry accepts RFC3339, `YYYY-MM-DD`, blank, or `never`.
  Unmapped nonempty columns trigger a warning. Unknown source timestamp columns,
  TOTP and custom fields are not silently represented as migrated data.
- **Plain KeePass XML:** UTF-8 XML 1.0 with `KeePassFile/Root/Group`. Groups are
  traversed by explicit depth state, preserving components (including literal
  slashes within group names). Only a group's direct live `Entry` records are
  imported. `History/Entry` is not a live entry. The `ProtectInMemory="True"`
  marker can accompany plaintext; `Protected="True"` denotes inner-stream
  ciphertext and is refused anywhere in plaintext XML, including history. It is
  never base64-decoded and presented as a password. DTDs, PIs, namespaces,
  undeclared entities, XML 1.1 and other encodings are refused. Standard/numeric
  entities and CDATA work, with XML 1.0 line-ending normalization. Duplicate
  string keys and ambiguous group/entry structure fail closed.
- **KDBX:** 3.1, 4.0 and 4.1 only; password authentication; AES-256-CBC or ChaCha20
  outer cipher; gzip or uncompressed payload; AES KDF, Argon2d or Argon2id v16/v19;
  Plain, Salsa20 or ChaCha20 inner stream. These are a bounded subset, not a claim
  to support every KeePass file or plugin. Production uses the vendored exact
  keepass 0.15.2 path dependency, not an unpatched registry replacement. 3.1 files
  must contain the encrypted Meta/HeaderHash binding to the outer header; legacy
  files without it are refused. Newer minor versions, Twofish outer encryption,
  unknown KDF options/algorithms, key files, OS-account and hardware/challenge
  authentication are unsupported. The file header does not reliably identify
  which additional key factors were used. Therefore failed key authentication
  says “password/key is incorrect or authentication failed,” and mentions the
  unsupported factors, rather than claiming to detect a key file.

For CSV and KeePass imports, migrated fields are title, username, password, URL,
notes, group path and expiry.
Attachments, historical entries, custom fields, TOTP, auto-type, tags, source
creation/modification times and other metadata are not migrated. Warnings flag
recognized skipped content. Keep the original vault. Imported strings are data:
no URL is automatically opened and no placeholder, script or auto-type is run.
The engine may impose stricter group-label and final-vault limits.

Duplicates use a length-prefixed tuple of trimmed/lowercased title and username
plus normalized URL. URL scheme and authority are lowercased; root `/` and empty
path are equivalent. Path/query/fragment case and URL user-info case are retained.
Source group is not part of the duplicate key. KDBX siblings are read in stable
UUID order because the upstream model stores them in sets. This does not preserve
KeePass UI ordering; CSV/XML retain their source live-entry order.

## Resource policy before expensive work

| Boundary | Limit |
|---|---:|
| CSV/XML/KDBX input file | 16 MiB |
| QuietKey .qkx encrypted file | 32 MiB |
| Decompressed KDBX payload | 32 MiB |
| Normalized internal XML | 96 MiB |
| Live imported entries | 10,000 |
| Group nodes / unique paths | 2,000 |
| Group path depth | 32 |
| XML depth / event count | 64 / 500,000 |
| All XML entry nodes, including history | 20,000 |
| XML scalar / tag / name | 128 KiB / 256 KiB / 256 bytes |
| Attributes per element | 32 |
| CSV columns / decoded field | 128 / 128 KiB |
| CSV raw quoted field | 256 KiB + 2 bytes |
| Title, username, group component | 512 bytes each |
| Password, URL | 4,096 bytes each |
| Notes | 65,536 bytes |
| KDBX outer header / fields | 64 KiB / 64 |
| Variant dictionary entries / key | 128 / 256 bytes |
| AES KDF rounds | 10,000,000 |
| Argon memory / iterations / lanes | 256 MiB / 100 / 16 |
| Argon memory × iterations | 1 GiB-passes |
| Attachments | 10,000 and 32 MiB aggregate decoded bytes |

KDBX outer TLVs and variant dictionaries are checked before `Database::parse` can
perform KDF work. Numeric widths, duplicates, required fields, flags and supported
versions are checked. Argon memory is specified in **bytes**, converted to KiB
with checked conversions before the library's u32 parameters; iteration conversion
and multiplication are checked. At least 8 KiB per lane and nonzero iterations /
lanes are required. The 1 MiB / 50 iteration upstream default remains acceptable.
These are explicit product resource limits, not claims that larger files are
invalid KeePass. Exceeding them has a distinct resource-policy error.

Input `take()` alone would not bound compressed expansion. Vendored decompression
is bounded, requires one complete gzip member, and refuses trailing bytes. The
vendor checks KDBX3 block indexes/hash/terminal and encrypted header binding,
KDBX4 authenticated terminal blocks and inner header, XML limits before serde,
source-order inner-stream consumption, and attachment aggregate expansion.
See [the auditable patch ledger](../vendor/keepass/PATCHES.md) and retained MIT
[license](../vendor/keepass/LICENSE).

Errors returned to the application contain static descriptions, not parser
snippets, source field values or the entered password. Authentication, malformed
or unsupported format, mapping errors, and resource-policy rejection have distinct
codes. Some corruption is cryptographically indistinguishable from a wrong key.

## Memory cleanup limits

QuietKey zeroizes its owned imported password buffers. The bounded vendor patch
zeroizes decrypted/normalized XML and several owned intermediate buffers, keeps
plaintext password model values in protected/wiping containers, and immediately
wraps rust-argon2's returned `hash_raw` vector in `Zeroizing`. The cryptographic
algorithm is unchanged. rust-argon2 3.0's private work-memory blocks have no public
borrowed-buffer API and are **not guaranteed to be zeroized** by that library or
this patch. CSV library record/read buffers and some parser/cryptographic
allocations also remain third-party allocations without a complete wiping
contract. Original source bytes are borrowed; their owner must clear its buffer.
Copies in the allocator, UI, OS swap, crash dumps or other process components
cannot be promised erased. This is best-effort reduction of residual secrets,
not a whole-process zeroization guarantee. See the upstream
[rust-argon2 limitations](https://docs.rs/rust-argon2/3.0.0/argon2/#limitations).

## Fresh test matrix and reproduction

`source scripts/env.sh` then:

```
CARGO_BUILD_JOBS=1 cargo test -p quietkey-core import::tests --lib
CARGO_BUILD_JOBS=1 cargo test --manifest-path vendor/keepass/Cargo.toml --features save_kdbx4
```

`crates/vault-core/src/import/tests.rs` currently covers 30 test cases, including:
strict aliases/mappings, every known password alias excluded from visible fields,
malformed quoting/header/mapping/UTF-8, CSV row/column/field/path limits, nested XML,
history exclusion, plaintext vs ciphertext markers, entities/CDATA/whitespace,
DTD/PI/namespace/version rejection, ambiguous fields/structure, expiry, XML limits,
KDF byte/KiB/overflow/product boundaries, old/new version rejection, header lengths,
truncations, deterministic malformed-byte and structured mutation corpora, and sanitized errors.

The public upstream password fixtures below are newly downloaded and read successfully
with their public demonstration password. Wrong-password checks also pass for
the 3.1, 4.0 Argon2id/AES and 4.1 AES fixtures. Key-file and Twofish fixtures
provide explicit negative coverage. The Argon2d/AES fixture has two live source
records, one with no title; that row is reported and excluded, leaving one valid
entry. A fresh
in-memory synthetic matrix contains **60 KDBX 4.1 combinations**: AES KDF plus
Argon2d/id × versions16/19, two outer ciphers, two compression modes, three inner
streams. It verifies exact password whitespace, notes, group components and expiry.
Generated save/read round trips are regression checks, not independent
interoperability proof. The independent files below provide separate reader
coverage. Fixed independent OpenSSL Argon2 vectors and vendor adversarial tests
are documented in the vendor ledger. Test logs are in `evidence/`.

## Fixture provenance

Only public fictional demonstration vaults are included; no real vaults,
credentials or user exports are used. The public password-fixture password is `demopass`. The key-file-only fixture is
included solely for a negative test; no key file is included or supported.
Source tag: [official keepass-rs v0.15.2 resources](https://github.com/sseemayer/keepass-rs/tree/v0.15.2/tests/resources).
The source repository's MIT license is copied beside the fixtures.

| File | Format | SHA-256 |
|---|---|---|
| test_db_with_password.kdbx | 3.1 | 0909889e838988f57bea9ed33ecf244c1fb40c6efb2ba2224592659c749b884a |
| test_db_kdbx4_with_password_argon2id.kdbx | 4.0 | 1b40d7ac45bcba6051cd7380b2eace7de5e55be400b84e76123f6d36bc69fdb8 |
| test_db_kdbx41_with_password_aes.kdbx | 4.1 | 301dfe1a520a74886f3f25dfdb2645b756c30f1c005f98227aa65a49352c638d |
| test_db_kdbx4_with_password_aes.kdbx | 4.1 AES KDF | 9e54a163185cc03e27fe1a5003d3c638195cf962dba0b67e0f0e28af3296833e |
| test_db_kdbx4_with_password_argon2.kdbx | 4.0 Argon2d | 4c8c11173f1f5894d6ba606e2f58da07b50a66d79486bac2daa1f23b7e3ca3cf |
| test_db_kdbx4_with_password_argon2_chacha20.kdbx | 4.0 Argon2d / ChaCha20 | ba445a2db3d363358f7d3cf336d2a2e446c7a4140d4515398a44245caee6a94f |
| test_db_kdbx4_with_password_argon2id_chacha20.kdbx | 4.0 Argon2id / ChaCha20 | a45a2833ead92db643de2bb87fffe108ddcc6bb59bf13dd7e18963cae7004673 |
| test_db_kdbx4_with_keyfile.kdbx | 4.0 negative key-file test | 1f78fa12b0c83d912248707a20fe3eca6eb9f3f104905c175973b73e8537166a |
| test_db_kdbx4_with_password_argon2_twofish.kdbx | 4.0 negative Twofish test | 53ee2dabe7053413cffb83ac4fbacdc016a27f355a0a31e5b3a910a6c20591c8 |

Primary format references:
[KDBX specification](https://keepass.info/help/kb/kdbx.html),
[official XML schema](https://keepass.info/help/download/KDBX_XML.xsd),
[KeePass import/export guidance](https://keepass.info/help/base/importexport.html).
