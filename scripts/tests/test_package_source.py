"""Fresh reconstructed-source tests; no native app, dependency or real-vault use."""
import contextlib
import gzip
import importlib.util
import io
import json
import os
from pathlib import Path
import stat
import sys
import tempfile
import unittest
from unittest.mock import patch
import zipfile

SPEC = importlib.util.spec_from_file_location("source_packer", Path(__file__).resolve().parents[1] / "package-source.py")
PACK = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PACK)


def symlink_fixture(test, link, target):
    try:
        link.symlink_to(target)
    except OSError as error:
        if sys.platform == "win32" and type(getattr(error, "winerror", None)) is int and error.winerror in {1, 50, 1314}:
            test.skipTest("Windows cannot create this symlink fixture; rejection not runtime-verified")
        raise


class SourcePackageTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name) / "project"
        self.root.mkdir()
        self.patch = patch.object(PACK, "ROOT", self.root)
        self.patch.start()
        self.addCleanup(self.patch.stop)
        for directory in PACK.DIRECTORIES:
            (self.root / directory).mkdir()
        for name in PACK.FILES:
            (self.root / name).write_text('{}' if name.endswith('.json') else 'fictional source\n')
        (self.root / 'package.json').write_text('{"version":"0.2.0-test"}')
        self.output = Path(self.temporary.name) / 'source.zip'

    def build(self, path=None):
        with contextlib.redirect_stdout(io.StringIO()):
            PACK.build(path or self.output)
        return (path or self.output).read_bytes()

    def verify(self, path=None, source=False):
        with contextlib.redirect_stdout(io.StringIO()):
            return PACK.verify(path or self.output, source)

    def put(self, name, data):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        return path

    def archive(self, extra=(), replace=None):
        """Recreate archive so hostile framing is tested before manifest acceptance."""
        with zipfile.ZipFile(self.output) as z:
            entries = [(i, z.read(i)) for i in z.infolist()]
        with zipfile.ZipFile(self.output, 'w') as z:
            for info, data in entries:
                z.writestr(info, replace(info.filename, data) if replace else data)
            for info, data in extra:
                z.writestr(info, data)

    def test_deterministic_archive_and_source_snapshot(self):
        first = self.build()
        self.assertEqual(first, self.build())
        entries = self.verify(source=True)
        self.assertIn('LICENSE', entries)
        self.assertIn(PACK.TRANSFORMS, entries)
        with zipfile.ZipFile(self.output) as z:
            self.assertIsNone(z.testzip())
            self.assertTrue(all(i.date_time == (1980, 1, 1, 0, 0, 0) for i in z.infolist()))

    def test_empty_optional_directory_omission_survives_unpack_and_repack(self):
        (self.root/'fixtures').mkdir()
        for directory in PACK.DIRECTORIES:
            self.put(directory+'/.keep',b'fictional represented source directory')
        original=self.build();entries=self.verify()
        unpacked=Path(self.temporary.name)/'unpacked';unpacked.mkdir()
        for name,data in entries.items():
            path=unpacked/name;path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(data)
        self.assertFalse((unpacked/'fixtures').exists())
        with patch.object(PACK,'ROOT',unpacked):
            self.verify(source=True)
            second=Path(self.temporary.name)/'repacked.zip'
            self.assertEqual(original,self.build(second))

    def test_missing_required_source_fails(self):
        (self.root / 'Cargo.lock').unlink()
        with self.assertRaises(OSError): self.build()

    def test_new_unlisted_root_config_fails(self):
        self.put('unreviewed.config.ts', b'export default {}')
        with self.assertRaisesRegex(ValueError, 'Unlisted'): self.build()

    def test_optional_configs_included(self):
        for name in PACK.OPTIONAL_FILES: self.put(name, b'{}')
        self.build()
        self.assertTrue(set(PACK.OPTIONAL_FILES) <= self.verify().keys())

    def test_all_build_caches_are_excluded_at_any_depth(self):
        for directory in PACK.EXCLUDED:
            self.put('src/' + directory + '/real.qkv', b'fake excluded bytes')
        self.build()
        self.assertFalse(any('real.qkv' in p for p in self.verify()))

    def test_vault_environment_private_key_and_database_rejected(self):
        for name, data in [('vault.qkv', b'fake'), ('vault.qkv.lock', b'fake'), ('.ENV.local', b'fake'), ('any.pem', b'fake'), ('any.db', b'fake'), ('any.zip', b'fake'), ('any.xz', b'fake'), ('credentials.toml', b'fake'), ('.npmrc', b'fake'), ('note.txt', b'-----BEGIN ' + b'PRIVATE KEY-----')]:
            with self.subTest(name=name):
                p=self.put('fixtures/' + name, data)
                with self.assertRaises(ValueError): self.build()
                p.unlink()

    def test_generated_vendor_logs_require_separate_evidence_copy(self):
        for name in PACK.GENERATED_VENDOR_LOGS:
            self.put(name, b'original generated log')
        self.put('vendor/keepass/LICENSE', b'unchanged upstream license')
        self.build(); entries=self.verify()
        self.assertTrue(set(PACK.GENERATED_VENDOR_LOGS).isdisjoint(entries))
        self.assertEqual(entries['vendor/keepass/LICENSE'], b'unchanged upstream license')

    def test_credential_directory_rejected(self):
        self.put('docs/.ssh/note.txt', b'fake')
        with self.assertRaisesRegex(ValueError, 'Credential'): self.build()

    def test_only_hash_pinned_exact_public_database_is_allowed(self):
        name='crates/fictional.kdbx'; data=b'explicit public fixture stand-in'
        self.put(name, data)
        with patch.object(PACK, 'PUBLIC_DATABASES', {name: PACK.digest(data)}):
            self.build()
            self.put(name, b'changed')
            with self.assertRaisesRegex(ValueError, 'checksum'): self.build()
        self.put('fixtures/fictional.kdbx', data)
        with self.assertRaises(ValueError): self.build()

    def test_only_fixed_public_compressed_metadata_is_allowed(self):
        name='evidence/public.xz'; data=b'public metadata stand-in'
        self.put(name,data)
        with patch.object(PACK,'PUBLIC_METADATA',{name:PACK.digest(data)}):
            self.build()
            self.put(name,b'changed')
            with self.assertRaisesRegex(ValueError,'metadata checksum'): self.build()

    def test_source_symlink_rejected(self):
        target=self.put('src/target.txt', b'fictional')
        symlink_fixture(self, self.root/'src/link.txt', target)
        with self.assertRaises(ValueError): self.build()

    def test_directory_symlink_rejected(self):
        symlink_fixture(self, self.root/'src/linked', self.root/'docs')
        with self.assertRaises(ValueError): self.build()

    @unittest.skipUnless(hasattr(os, 'mkfifo'), 'Host cannot construct FIFO fixture')
    def test_fifo_rejected_without_opening(self):
        os.mkfifo(self.root/'src/fifo')
        with self.assertRaises(ValueError): self.build()

    def test_evidence_copy_changes_only_paths_and_preserves_original(self):
        original=(str(self.root) + '/test result=FAIL exit=2\n/tmp/fictional-test\n').encode()
        p=self.put('evidence/run.log', original)
        self.put('src/example.txt', b'/tmp/source-must-stay\n')
        self.build(); entries=self.verify()
        self.assertEqual(p.read_bytes(), original)
        self.assertEqual(entries['evidence/run.log'], b'<PROJECT_ROOT>/test result=FAIL exit=2\n<BUILD_TEMP>/fictional-test\n')
        self.assertEqual(entries['src/example.txt'], b'/tmp/source-must-stay\n')
        r=json.loads(entries[PACK.TRANSFORMS])['files'][0]
        self.assertEqual(r['original_sha256'], PACK.digest(original))
        self.assertEqual(r['original_bytes'], len(original))
        self.assertEqual(r['delivered_sha256'], PACK.digest(entries[r['path']]))

    def test_gzip_paths_both_hash_layers_and_decompression_bound(self):
        raw=(str(self.root)+'/metadata').encode(); original=gzip.compress(raw)
        self.put('evidence/metadata.json.gz', original)
        self.build(); entries=self.verify()
        r=json.loads(entries[PACK.TRANSFORMS])['files'][0]
        self.assertEqual(r['original_decompressed_sha256'], PACK.digest(raw))
        self.assertEqual(gzip.decompress(entries[r['path']]), b'<PROJECT_ROOT>/metadata')
        with patch.object(PACK,'MAX_FILE',32):
            with self.assertRaisesRegex(ValueError, 'Decompressed'): PACK.gunzip(gzip.compress(b'x'*33))

    def test_unreviewed_compressed_input_fails(self):
        self.put('fixtures/archive.gz', gzip.compress(b'fictional'))
        with self.assertRaisesRegex(ValueError, 'compressed'): self.build()

    def test_repack_preserves_transform_history_and_same_zip_bytes(self):
        self.put('evidence/run.log', (str(self.root)+'/failure\n').encode())
        first=self.build(); entries=self.verify()
        for name, data in entries.items(): self.put(name, data)
        self.assertEqual(first, self.build())
        self.put('evidence/run.log', b'changed')
        with self.assertRaisesRegex(ValueError, 'Changed delivered'): self.build()

    def test_duplicate_stale_and_unknown_transform_records_fail(self):
        self.put('evidence/run.log', (str(self.root)+'/failure\n').encode())
        self.build(); entries=self.verify(); transform=json.loads(entries[PACK.TRANSFORMS])
        for name,data in entries.items(): self.put(name,data)
        for mutation in ('duplicate','outside','unknown','bool','bad-hash'):
            value=json.loads(json.dumps(transform))
            if mutation=='duplicate': value['files'].append(value['files'][0])
            elif mutation=='outside': value['files'][0]['path']='src/example.txt'
            elif mutation=='unknown': value['files'][0]['extra']='ignored?'
            elif mutation=='bool': value['files'][0]['original_bytes']=True
            else: value['files'][0]['original_sha256']='not-sha'
            self.put(PACK.TRANSFORMS, PACK.encode_json(value))
            with self.subTest(mutation=mutation), self.assertRaises(ValueError): self.build()

    def test_archive_rejects_traversal_nonportable_and_links(self):
        names=['quietkey/.', 'quietkey/COM¹', 'quietkey/CONOUT$', 'quietkey/../outside', '/absolute', 'quietkey/a\\b', 'quietkey/./x', 'quietkey/a//b', 'quietkey/C:stream', 'quietkey/CON.txt', 'quietkey/a.', 'other/readme', 'quietkey/README.md', 'quietkey/readme.md']
        for name in names:
            self.build(); self.archive([(name,b'fictional')])
            with self.subTest(name=name), self.assertRaises(ValueError): self.verify()
        self.build(); info=zipfile.ZipInfo('quietkey/link'); info.create_system=3; info.external_attr=(stat.S_IFLNK | 0o777)<<16
        self.archive([(info,b'outside')])
        with self.assertRaises(ValueError): self.verify()

    def test_null_byte_central_directory_name_and_member_count_rejected(self):
        self.build(); self.archive([('quietkey/a_b', b'fictional')])
        data=self.output.read_bytes().replace(b'quietkey/a_b', b'quietkey/a\x00b')
        self.output.write_bytes(data)
        with self.assertRaises(ValueError): self.verify()
        self.build()
        with patch.object(PACK,'MAX_MEMBERS',2), self.assertRaises(ValueError): self.verify()

    def test_size_bounds_and_inventory_hashes_enforced(self):
        self.build()
        self.archive(replace=lambda name,data: b'altered' if name=='quietkey/README.md' else data)
        with self.assertRaisesRegex(ValueError,'checksum'): self.verify()
        self.build()
        with patch.object(PACK,'MAX_FILE',8):
            with self.assertRaises(ValueError): self.verify()

    def test_source_tree_changed_after_package_fails(self):
        self.build(); self.put('src/new.ts', b'new source')
        self.verify()
        with self.assertRaisesRegex(ValueError,'differs'): self.verify(source=True)

    def test_output_cannot_overwrite_or_enter_source(self):
        for name in ('src/output.zip','evidence/output.zip'):
            with self.subTest(name=name), self.assertRaises(ValueError): self.build(self.root/name)
        self.assertEqual((self.root/'README.md').read_text(),'fictional source\n')

    def test_duplicate_json_keys_rejected(self):
        with self.assertRaises(ValueError): PACK.decode_json(b'{"x":1,"x":2}')

    def test_symlink_skip_is_narrow_and_other_errors_fail(self):
        fake=unittest.mock.Mock()
        for code in (1,50,1314,5,87,True,None):
            err=OSError('fixture'); err.winerror=code; fake.symlink_to.side_effect=err
            with patch.object(sys,'platform','win32'):
                expected=unittest.SkipTest if type(code) is int and code in {1,50,1314} else OSError
                with self.subTest(code=code), self.assertRaises(expected): symlink_fixture(self,fake,Path('synthetic'))
        err=OSError('fixture'); err.winerror=1314; fake.symlink_to.side_effect=err
        with patch.object(sys,'platform','linux'), self.assertRaises(OSError): symlink_fixture(self,fake,Path('synthetic'))


if __name__ == '__main__':
    unittest.main(verbosity=2)
