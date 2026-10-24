# Public fictional import fixtures

These files are public demonstration vaults from the official keepass-rs v0.15.2
repository. The public password-fixture test password is `demopass`. The key-file fixture
is only a negative test and no key file is included. They are not real credentials
or user vaults. `LICENSE.keepass-rs` retains their upstream MIT license.

Downloaded 2026-10-16 from:
- https://raw.githubusercontent.com/sseemayer/keepass-rs/v0.15.2/tests/resources/test_db_with_password.kdbx
- https://raw.githubusercontent.com/sseemayer/keepass-rs/v0.15.2/tests/resources/test_db_kdbx4_with_password_argon2id.kdbx
- https://raw.githubusercontent.com/sseemayer/keepass-rs/v0.15.2/tests/resources/test_db_kdbx41_with_password_aes.kdbx

Hashes, tested format matrix and explicit limitations are in
`docs/IMPORT_COMPATIBILITY.md` at the repository root. Additional matrix vaults are
made in memory from fictional strings during tests and are never user data.

- https://raw.githubusercontent.com/sseemayer/keepass-rs/v0.15.2/tests/resources/test_db_kdbx4_with_keyfile.kdbx
- https://raw.githubusercontent.com/sseemayer/keepass-rs/v0.15.2/tests/resources/test_db_kdbx4_with_password_aes.kdbx
- https://raw.githubusercontent.com/sseemayer/keepass-rs/v0.15.2/tests/resources/test_db_kdbx4_with_password_argon2.kdbx
- https://raw.githubusercontent.com/sseemayer/keepass-rs/v0.15.2/tests/resources/test_db_kdbx4_with_password_argon2_chacha20.kdbx
- https://raw.githubusercontent.com/sseemayer/keepass-rs/v0.15.2/tests/resources/test_db_kdbx4_with_password_argon2_twofish.kdbx
- https://raw.githubusercontent.com/sseemayer/keepass-rs/v0.15.2/tests/resources/test_db_kdbx4_with_password_argon2id_chacha20.kdbx