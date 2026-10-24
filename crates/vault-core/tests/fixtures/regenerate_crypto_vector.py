#!/usr/bin/env python3
"""Generate a fictional interop vector using system libsodium, not RustCrypto.
No user data is accessed. Requires a normal system libsodium installation.
"""
import ctypes as C
import ctypes.util
import json
from pathlib import Path
import struct

sodium = C.CDLL(ctypes.util.find_library('sodium'))
sodium.sodium_init.restype = C.c_int
assert sodium.sodium_init() >= 0
sodium.sodium_version_string.restype = C.c_char_p
sodium.crypto_pwhash.argtypes = [C.c_void_p, C.c_ulonglong, C.c_void_p, C.c_ulonglong, C.c_void_p, C.c_ulonglong, C.c_size_t, C.c_int]
sodium.crypto_pwhash.restype = C.c_int
sodium.crypto_aead_xchacha20poly1305_ietf_encrypt.argtypes = [C.c_void_p, C.POINTER(C.c_ulonglong), C.c_void_p, C.c_ulonglong, C.c_void_p, C.c_ulonglong, C.c_void_p, C.c_void_p, C.c_void_p]
sodium.crypto_aead_xchacha20poly1305_ietf_encrypt.restype = C.c_int
password = 'fictional fixture 密码 🗝️'
salt = bytes(range(16))
nonce = bytes(range(24))
key = C.create_string_buffer(32)
password_bytes = password.encode('utf-8')
# libsodium Argon2id13 uses a single lane; the file explicitly records p = 1.
assert sodium.crypto_pwhash(key, 32, password_bytes, len(password_bytes), salt, 2, 19456 * 1024, 2) == 0
payload = {
    'schemaVersion': 1, 'revision': 0,
    'name': 'Interop 密钥 🗝️ "quoted" \\ newline\n tab\t',
    'entries': [], 'groups': [],
    'settings': {'autoLockMinutes': 5, 'clipboardSeconds': 20, 'revealSeconds': 15, 'lockOnBlur': True, 'theme': 'system'},
}
plain = json.dumps(payload, ensure_ascii=False, separators=(',', ':')).encode('utf-8')
header = b'QUIETKEY' + struct.pack('<HBBIIIIHHI', 1, 1, 1, 0x13, 19456, 2, 1, 16, 24, len(plain) + 16) + salt + nonce
assert len(header) == 76
ciphertext = C.create_string_buffer(len(plain) + 16)
written = C.c_ulonglong()
assert sodium.crypto_aead_xchacha20poly1305_ietf_encrypt(ciphertext, C.byref(written), plain, len(plain), header, len(header), None, nonce, key) == 0
assert written.value == len(plain) + 16
fixture = {'source': 'libsodium ' + sodium.sodium_version_string().decode(), 'password': password, 'keyHex': key.raw.hex(), 'plaintextHex': plain.hex(), 'fileHex': (header + ciphertext.raw).hex()}
Path(__file__).with_name('crypto-libsodium.json').write_text(json.dumps(fixture, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')
print(f"Generated {len(header) + len(ciphertext.raw)}-byte fictional vector with {fixture['source']}")
