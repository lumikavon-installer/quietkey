#!/usr/bin/env python3
"""Bounded deterministic source ZIPs, with explicit evidence-copy provenance.

Python 3.11+. This helper never runs dependency code or native applications.
No prior QuietKey build or test result is inherited by a recovered source bundle.
"""
from __future__ import annotations

import argparse
import gzip
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
TOP = "quietkey"
DIRECTORIES = ("src", "src-tauri", "crates", "vendor", "scripts", "docs", "evidence", "e2e")
OPTIONAL_DIRECTORIES = ("fixtures", "qa", ".cargo")
FILES = (".gitignore", "Cargo.toml", "Cargo.lock", "package.json", "package-lock.json", "README.md", "LICENSE", "THIRD_PARTY_NOTICES.txt", "index.html", "tsconfig.json", "vite.config.ts", "playwright.config.ts")
OPTIONAL_FILES = ("CANDIDATE_STATUS.md", ".prettierignore", ".prettierrc.json", "tsconfig.app.json", "tsconfig.node.json", "eslint.config.js", "vitest.native.config.ts", "rust-toolchain.toml")
EXCLUDED = {"target", "node_modules", "dist", "artifacts", ".git", ".agents", ".codex", "__pycache__", ".pytest_cache", "coverage", "test-results", "playwright-report", "toolchain", "sysroot", "testvault", "test-vaults", ".quietkey-recovery-tools"}
GENERATED_VENDOR_LOGS = {"vendor/keepass/TEST_RESULTS.txt", "vendor/keepass/CLIPPY_RESULTS.txt"}
PRIVATE_DIRS = {".aws", ".ssh", ".gnupg", ".azure", ".kube"}
PRIVATE_SUFFIXES = {".key", ".keyx", ".pem", ".p12", ".pfx", ".keystore", ".jks", ".kdb", ".kdbx", ".sqlite", ".sqlite3", ".db", ".zip", ".7z", ".rar", ".tar", ".tgz", ".exe", ".dll", ".so", ".dylib", ".deb", ".msi", ".dmg", ".recovery", ".xz", ".bz2", ".zst", ".lz4", ".lzma", ".z"}
PUBLIC_DATABASES = {
    "test_db_with_password.kdbx": "0909889e838988f57bea9ed33ecf244c1fb40c6efb2ba2224592659c749b884a",
    "test_db_kdbx41_with_password_aes.kdbx": "301dfe1a520a74886f3f25dfdb2645b756c30f1c005f98227aa65a49352c638d",
    "test_db_kdbx4_with_keyfile.kdbx": "1f78fa12b0c83d912248707a20fe3eca6eb9f3f104905c175973b73e8537166a",
    "test_db_kdbx4_with_password_aes.kdbx": "9e54a163185cc03e27fe1a5003d3c638195cf962dba0b67e0f0e28af3296833e",
    "test_db_kdbx4_with_password_argon2.kdbx": "4c8c11173f1f5894d6ba606e2f58da07b50a66d79486bac2daa1f23b7e3ca3cf",
    "test_db_kdbx4_with_password_argon2_chacha20.kdbx": "ba445a2db3d363358f7d3cf336d2a2e446c7a4140d4515398a44245caee6a94f",
    "test_db_kdbx4_with_password_argon2_twofish.kdbx": "53ee2dabe7053413cffb83ac4fbacdc016a27f355a0a31e5b3a910a6c20591c8",
    "test_db_kdbx4_with_password_argon2id.kdbx": "1b40d7ac45bcba6051cd7380b2eace7de5e55be400b84e76123f6d36bc69fdb8",
    "test_db_kdbx4_with_password_argon2id_chacha20.kdbx": "a45a2833ead92db643de2bb87fffe108ddcc6bb59bf13dd7e18963cae7004673",
}
PUBLIC_DATABASES = {"crates/vault-core/tests/imports/fixtures/" + name: value for name, value in PUBLIC_DATABASES.items()}
PUBLIC_METADATA = {
    "evidence/linux-sysroot/trixie-Packages.xz": "7778d3e3f303b7ddb8ce0fe7c8d57473a076c6bf2e8f241f75421d2396352498",
    "evidence/linux-sysroot/trixie-security-Packages.xz": "ac0f8d2466ed06be6eabd23f2177579b9caaccf358d75fd4e4a2e19ad52acf79",
}
MANIFEST = "SOURCE-MANIFEST.json"
TRANSFORMS = "SOURCE-TRANSFORMS.json"
MAX_FILE = 16 * 1024 * 1024
MAX_TOTAL = 64 * 1024 * 1024
MAX_MEMBERS = 10000
PLACEHOLDERS = {"<PROJECT_ROOT>", "<BUILD_WORKSPACE>", "<BUILD_HOME>", "<BUILD_TEMP>"}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def encode_json(value):
    return (json.dumps(value, ensure_ascii=False, indent=2) + "\n").encode()


def decode_json(data):
    def pairs(items):
        value = {}
        for key, item in items:
            if key in value:
                raise ValueError("Duplicate JSON key")
            value[key] = item
        return value
    return json.loads(data, object_pairs_hook=pairs)


def key_valid(name):
    if not isinstance(name, str):
        raise ValueError("Non-string member path")
    path = PurePosixPath(name)
    reserved = re.compile(r"^(?:CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|COM[1-9¹²³]|LPT[1-9¹²³])(?:\.|$)", re.I)
    if (not name or not path.parts or path.is_absolute() or path.as_posix() != name or "\\" in name
            or any(ord(c) < 32 for c in name) or any(p in {".", ".."} or ":" in p or p.endswith((".", " ")) or reserved.match(p) for p in path.parts)):
        raise ValueError("Non-portable or unsafe member path")
    return name


def linked(info):
    return stat.S_ISLNK(info.st_mode) or bool(getattr(info, "st_file_attributes", 0) & 0x400)


def read_regular(path):
    before = path.lstat()
    if linked(before) or not stat.S_ISREG(before.st_mode) or before.st_size > MAX_FILE:
        raise ValueError("Source must be a bounded regular file: " + path.name)
    fd = os.open(path, os.O_RDONLY | getattr(os, "O_BINARY", 0) | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0))
    with os.fdopen(fd, "rb") as stream:
        opened = os.fstat(stream.fileno())
        data = stream.read(MAX_FILE + 1)
        after = os.fstat(stream.fileno())
    final = path.lstat()
    fingerprint = lambda info: (info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns)
    if (not stat.S_ISREG(opened.st_mode) or linked(final) or len(data) != before.st_size
            or any(fingerprint(before) != fingerprint(info) for info in (opened, after, final))):
        raise ValueError("Source changed while reading: " + path.name)
    return data


def gather():
    candidates = [ROOT / name for name in FILES]
    candidates += [ROOT / name for name in OPTIONAL_FILES if (ROOT / name).exists() or (ROOT / name).is_symlink()]
    for name in (*DIRECTORIES, *OPTIONAL_DIRECTORIES):
        directory = ROOT / name
        if name in OPTIONAL_DIRECTORIES and not directory.exists() and not directory.is_symlink():
            continue
        info = directory.lstat()
        if linked(info) or not stat.S_ISDIR(info.st_mode):
            raise ValueError("Source directory missing or linked: " + name)
        for current, directories, files in os.walk(directory, followlinks=False):
            if PRIVATE_DIRS.intersection(p.lower() for p in directories):
                raise ValueError("Credential directory in source tree")
            directories[:] = [p for p in directories if p.lower() not in EXCLUDED]
            for child in directories:
                if linked((Path(current) / child).lstat()):
                    raise ValueError("Linked directory in source tree")
            candidates.extend(Path(current) / p for p in files)
    known = set(FILES) | set(OPTIONAL_FILES) | {MANIFEST, TRANSFORMS}
    for path in ROOT.iterdir():
        if path.is_file() and path.suffix.lower() in {".ts", ".js", ".json", ".toml"} and path.name not in known:
            raise ValueError("Unlisted root configuration needs review: " + path.name)
    result = {}
    folded = set()
    for path in sorted(candidates):
        relative = path.relative_to(ROOT)
        if relative.as_posix() in GENERATED_VENDOR_LOGS or path.suffix in {".pyc", ".pyo"} or path.name.endswith(".tsbuildinfo"):
            continue
        name = key_valid(relative.as_posix())
        if name.casefold() in folded:
            raise ValueError("Duplicate/case-colliding source name")
        folded.add(name.casefold())
        lower = path.name.lower()
        if lower in {"credentials", "credentials.toml", ".npmrc", ".pypirc", ".netrc", "id_rsa", "id_ed25519"} or lower == ".env" or lower.startswith(".env.") or ".qkv" in lower:
            raise ValueError("Vault/environment file in source tree")
        if path.suffix.lower() in PRIVATE_SUFFIXES and name not in PUBLIC_DATABASES and name not in PUBLIC_METADATA:
            raise ValueError("Unreviewed private/database/archive file: " + name)
        if path.suffix.lower() == ".gz" and not (relative.parts[0] in {"evidence", "qa"} and lower.endswith(".json.gz")):
            raise ValueError("Unreviewed compressed file: " + name)
        data = read_regular(path)
        if name in PUBLIC_METADATA and digest(data) != PUBLIC_METADATA[name]:
            raise ValueError("Public metadata checksum changed")
        if name in PUBLIC_DATABASES and digest(data) != PUBLIC_DATABASES[name]:
            raise ValueError("Public fictional fixture checksum changed")
        if re.search(rb"-----BEGIN (?:RSA |EC |OPENSSH |DSA |ENCRYPTED )?PRIVATE KEY-----", data):
            raise ValueError("Private-key material in source tree")
        result[name] = data
        if len(result) > MAX_MEMBERS - 2 or sum(map(len, result.values())) > MAX_TOTAL:
            raise ValueError("Source inventory exceeds bounds")
    return result


def gunzip(data):
    with gzip.GzipFile(fileobj=io.BytesIO(data)) as stream:
        value = stream.read(MAX_FILE + 1)
    if len(value) > MAX_FILE:
        raise ValueError("Decompressed evidence exceeds bounds")
    return value


def redact_evidence(name, data):
    if PurePosixPath(name).parts[0] not in {"evidence", "qa"}:
        return data, None
    compressed = name.endswith(".json.gz")
    raw = gunzip(data) if compressed else data
    try:
        value = raw.decode("utf-8")
    except UnicodeDecodeError:
        return data, None
    original = value
    used = set()
    for source, label in ((ROOT, "<PROJECT_ROOT>"), (ROOT.parent, "<BUILD_WORKSPACE>"), (Path.home(), "<BUILD_HOME>")):
        for prefix in sorted({str(source), str(source).replace("\\", "/"), str(source).replace("\\", "\\\\")}, key=len, reverse=True):
            if len(prefix) > 1 and prefix in value:
                value = value.replace(prefix, label)
                used.add(label)
    for pattern, label in ((r"/workspace/scratch/[A-Za-z0-9_-]+/(?:quietkey-recovered|password-manager)(?=/|\b)", "<PROJECT_ROOT>"), (r"/workspace/scratch/[A-Za-z0-9_-]+(?=/|\b)", "<BUILD_WORKSPACE>"), (r"/home/[A-Za-z0-9_.-]+(?=/|\b)", "<BUILD_HOME>"), (r"/tmp/(?=[A-Za-z0-9_.-])", "<BUILD_TEMP>/")):
        value, count = re.subn(pattern, label, value)
        if count:
            used.add(label.rstrip("/"))
    if value == original:
        return data, None
    delivered_raw = value.encode()
    delivered = gzip.compress(delivered_raw, mtime=0, compresslevel=9) if compressed else delivered_raw
    record = dict(path=name, original_sha256=digest(data), original_bytes=len(data), delivered_sha256=digest(delivered), delivered_bytes=len(delivered), operation="gzip-utf8-path-replacement-gzip" if compressed else "utf8-path-replacement", placeholders=sorted(used))
    if compressed:
        record.update(original_decompressed_sha256=digest(raw), original_decompressed_bytes=len(raw), delivered_decompressed_sha256=digest(delivered_raw), delivered_decompressed_bytes=len(delivered_raw))
    return delivered, record


def validate_transforms(data, entries):
    value = decode_json(data)
    if set(value) != {"schema_version", "scope", "rules", "verification_limit", "files"} or type(value["schema_version"]) is not int or value["schema_version"] != 1 or type(value["files"]) is not list or len(value["files"]) > MAX_MEMBERS:
        raise ValueError("Invalid transformation schema")
    result = {}
    basic = {"path", "original_sha256", "original_bytes", "delivered_sha256", "delivered_bytes", "operation", "placeholders"}
    extra = {"original_decompressed_sha256", "original_decompressed_bytes", "delivered_decompressed_sha256", "delivered_decompressed_bytes"}
    for r in value["files"]:
        name = key_valid(r["path"])
        compressed = r["operation"] == "gzip-utf8-path-replacement-gzip"
        if (set(r) != basic | (extra if compressed else set()) or name in result or name not in entries
                or PurePosixPath(name).parts[0] not in {"evidence", "qa"}
                or r["operation"] not in {"utf8-path-replacement", "gzip-utf8-path-replacement-gzip"}
                or compressed != name.endswith(".json.gz") or type(r["placeholders"]) is not list
                or not r["placeholders"] or len(set(r["placeholders"])) != len(r["placeholders"])
                or not set(r["placeholders"]) <= PLACEHOLDERS):
            raise ValueError("Invalid transformation record")
        for key, item in r.items():
            if key.endswith("sha256") and (not isinstance(item, str) or not re.fullmatch(r"[0-9a-f]{64}", item)):
                raise ValueError("Invalid transformation hash")
            if key.endswith("bytes") and (type(item) is not int or not 0 <= item <= MAX_FILE):
                raise ValueError("Invalid transformation size")
        payload = entries[name]
        if digest(payload) != r["delivered_sha256"] or len(payload) != r["delivered_bytes"]:
            raise ValueError("Changed delivered evidence")
        if compressed:
            raw = gunzip(payload)
            if digest(raw) != r["delivered_decompressed_sha256"] or len(raw) != r["delivered_decompressed_bytes"]:
                raise ValueError("Changed decoded evidence")
        result[name] = r
    return result


def snapshot():
    raw = gather()
    previous = ROOT / TRANSFORMS
    records = validate_transforms(read_regular(previous), raw) if previous.exists() or previous.is_symlink() else {}
    entries = {}
    for name, data in raw.items():
        delivered, record = redact_evidence(name, data)
        if record and name in records:
            raise ValueError("Unreviewed second evidence transformation")
        entries[name] = delivered
        if record:
            records[name] = record
    entries[TRANSFORMS] = encode_json({"schema_version": 1, "scope": "Evidence/qa distribution copies only; originals are never modified.", "rules": "Replace project, workspace, home and temporary pathname prefixes in UTF-8 evidence, including bounded gzip text. This is not secret detection.", "verification_limit": "Original hashes identify absent original bytes, not authenticity or proof tests ran. Historical result/provenance hashes remain original anchors. Delivered hashes cover transformed copies only. No earlier lost archive's acceptance is inherited.", "files": [records[name] for name in sorted(records)]})
    return entries


def verify(path, source_tree=False):
    if path.stat().st_size > MAX_TOTAL:
        raise ValueError("Archive exceeds bounds")
    entries, folded, total = {}, set(), 0
    with zipfile.ZipFile(path) as archive:
        if len(archive.infolist()) > MAX_MEMBERS:
            raise ValueError("Too many archive members")
        for member in archive.infolist():
            if not member.filename.startswith(TOP + "/"):
                raise ValueError("Wrong archive root")
            name = key_valid(member.filename[len(TOP) + 1:])
            if (member.filename != member.orig_filename or member.is_dir() or stat.S_IFMT(member.external_attr >> 16) not in {0, stat.S_IFREG}
                    or member.flag_bits & 1 or name.casefold() in folded or member.file_size > MAX_FILE
                    or total + member.file_size > MAX_TOTAL):
                raise ValueError("Linked, duplicate, encrypted or oversized archive member")
            folded.add(name.casefold())
            with archive.open(member) as stream:
                data = stream.read(MAX_FILE + 1)
            if len(data) != member.file_size:
                raise ValueError("Truncated or oversized member")
            entries[name] = data
            total += len(data)
    manifest = decode_json(entries.pop(MANIFEST))
    if set(manifest) != {"schema_version", "product", "version", "kind", "scope", "files"} or type(manifest["schema_version"]) is not int or manifest["schema_version"] != 1 or manifest["kind"] != "recovered-source-only":
        raise ValueError("Invalid inventory schema")
    expected = {}
    for r in manifest["files"]:
        name = key_valid(r["path"])
        if set(r) != {"path", "bytes", "sha256"} or name in expected or type(r["bytes"]) is not int:
            raise ValueError("Invalid inventory record")
        expected[name] = r
    if set(entries) != set(expected):
        raise ValueError("Source inventory mismatch")
    for name, data in entries.items():
        if expected[name]["bytes"] != len(data) or expected[name]["sha256"] != digest(data):
            raise ValueError("Source checksum mismatch: " + name)
    validate_transforms(entries[TRANSFORMS], entries)
    if source_tree and entries != snapshot():
        raise ValueError("Source tree differs from archive snapshot")
    print(f"Verified {len(entries)} delivered files, {total} unpacked bytes; no extraction performed.")
    return entries


def build(destination):
    if destination.suffix.lower() != ".zip":
        raise ValueError("Source delivery must use .zip")
    resolved = destination.resolve()
    if destination.is_symlink() or any(resolved.is_relative_to(ROOT / name) for name in (*DIRECTORIES, *OPTIONAL_DIRECTORIES)) or resolved in {ROOT / name for name in (*FILES, *OPTIONAL_FILES, MANIFEST, TRANSFORMS)}:
        raise ValueError("Refusing linked or source-overwriting output")
    entries = snapshot()
    entries[MANIFEST] = encode_json({"schema_version": 1, "product": "QuietKey", "version": decode_json(entries["package.json"])["version"], "kind": "recovered-source-only", "scope": "New reconstructed source snapshot; not the lost 5941ebc5 archive or inherited acceptance. Integrity is not runtime, security or license clearance.", "files": [dict(path=name, bytes=len(data), sha256=digest(data)) for name, data in sorted(entries.items())]})
    if sum(map(len, entries.values())) > MAX_TOTAL:
        raise ValueError("Manifest-inclusive source size exceeds bounds")
    destination.parent.mkdir(parents=True, exist_ok=True)
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(dir=destination.parent, prefix=".quietkey-source-", suffix=".zip", delete=False) as stream:
            temporary = Path(stream.name)
        with zipfile.ZipFile(temporary, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
            for name, data in sorted(entries.items()):
                member = zipfile.ZipInfo(TOP + "/" + name, date_time=(1980, 1, 1, 0, 0, 0))
                member.create_system = 3
                member.external_attr = (stat.S_IFREG | 0o644) << 16
                member.compress_type = zipfile.ZIP_DEFLATED
                archive.writestr(member, data, compresslevel=9)
        verify(temporary)
        os.replace(temporary, destination)
    finally:
        if temporary and temporary.exists():
            temporary.unlink()
    print("SHA-256", digest(destination.read_bytes()), destination.name)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--output", type=Path, default=ROOT / "artifacts/quietkey-recovered-source-0.2.0.zip")
    group.add_argument("--verify", type=Path)
    parser.add_argument("--source-tree", action="store_true")
    args = parser.parse_args()
    if args.source_tree and not args.verify:
        parser.error("--source-tree requires --verify")
    try:
        verify(args.verify, args.source_tree) if args.verify else build(args.output)
    except (OSError, ValueError, KeyError, TypeError, zipfile.BadZipFile) as error:
        parser.exit(2, "Source package rejected: " + str(error) + "\n")


if __name__ == "__main__":
    main()
