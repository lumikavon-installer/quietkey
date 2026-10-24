"""New stdlib license-helper regressions; no downloads or native processes."""
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch

spec=importlib.util.spec_from_file_location('inventory',Path(__file__).with_name('license-inventory.py'))
MOD=importlib.util.module_from_spec(spec);spec.loader.exec_module(MOD)


class LicenseInventoryTests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name)

    def archive(self, extra=(), identity='fictional', version='1.0.0'):
        data=io.BytesIO()
        with tarfile.open(fileobj=data,mode='w:gz') as archive:
            for name,content in [('fictional-1.0.0/Cargo.toml',f'[package]\nname="{identity}"\nversion="{version}"\nlicense="MIT"\n'.encode()),('fictional-1.0.0/LICENSE',b'fictional test notice'),*extra]:
                info=tarfile.TarInfo(name);info.size=len(content);archive.addfile(info,io.BytesIO(content))
        path=self.root/'fictional.crate';path.write_bytes(data.getvalue())
        return path,hashlib.sha256(data.getvalue()).hexdigest()

    def test_registry_uses_explicit_then_cargo_home_then_standard_home(self):
        with patch.dict(os.environ,{'CARGO_HOME':str(self.root/'custom')}):
            self.assertEqual(MOD.registry_path(),(self.root/'custom/registry').resolve())
            self.assertEqual(MOD.registry_path(self.root/'explicit'),(self.root/'explicit').resolve())
        with patch.dict(os.environ,{},clear=True),patch.object(Path,'home',return_value=self.root):
            self.assertEqual(MOD.registry_path(),(self.root/'.cargo/registry').resolve())

    def test_checksum_and_package_identity_are_both_verified(self):
        path,digest=self.archive();meta,notices=MOD.archive_notices(path,'fictional','1.0.0',digest)
        self.assertEqual(meta['license'],'MIT');self.assertEqual(notices[0]['text'],'fictional test notice')
        with self.assertRaisesRegex(ValueError,'checksum'): MOD.archive_notices(path,'fictional','1.0.0','0'*64)
        path,digest=self.archive(identity='different')
        with self.assertRaisesRegex(ValueError,'identity'): MOD.archive_notices(path,'fictional','1.0.0',digest)

    def test_traversal_and_duplicate_members_rejected(self):
        for extra in [[('../outside',b'x')],[('fictional-1.0.0/LICENSE',b'other')]]:
            path,digest=self.archive(extra)
            with self.subTest(extra=extra),self.assertRaises(ValueError): MOD.archive_notices(path,'fictional','1.0.0',digest)

    def test_archive_symlink_notice_rejected_without_host_symlink_privilege(self):
        path,digest=self.archive()
        with tarfile.open(path,'r:gz') as source: items=[(i,source.extractfile(i).read()) for i in source]
        with tarfile.open(path,'w:gz') as target:
            for info,data in items: target.addfile(info,io.BytesIO(data))
            link=tarfile.TarInfo('fictional-1.0.0/NOTICE');link.type=tarfile.SYMTYPE;link.linkname='../outside';target.addfile(link)
        with self.assertRaisesRegex(ValueError,'Linked'): MOD.archive_notices(path,'fictional','1.0.0',MOD.sha(path.read_bytes()))

    def test_bounded_notice_and_archive_inputs(self):
        path,digest=self.archive()
        with patch.object(MOD,'MAX_ARCHIVE',4),self.assertRaises(ValueError): MOD.archive_notices(path,'fictional','1.0.0',digest)
        with patch.object(MOD,'MAX_TEXT',4),self.assertRaises(ValueError): MOD.archive_notices(path,'fictional','1.0.0',digest)

    def test_nested_standalone_notice_retained(self):
        path,digest=self.archive([('fictional-1.0.0/third-party/NOTICE.txt',b'another author')])
        _,notices=MOD.archive_notices(path,'fictional','1.0.0',digest)
        self.assertEqual(len(notices),2)
        self.assertIn('third-party/NOTICE.txt',[n['path'] for n in notices])

    def test_npm_notice_collection_keeps_hash_and_copyright_bytes(self):
        package=self.root/'package';package.mkdir();(package/'LICENSE').write_bytes(b'Copyright fictional author\n')
        (package/'LICENSES').mkdir();(package/'LICENSES/part.txt').write_bytes(b'fictional component\n')
        notices=MOD.node_notices(package)
        self.assertEqual(len(notices),2)
        self.assertEqual(notices[0]['sha256'],MOD.sha(b'Copyright fictional author\n'))

    def test_glib_local_license_missing_cache_remains_explicit(self):
        vendor=self.root/'vendor/glib';vendor.mkdir(parents=True)
        (vendor/'LICENSE').write_bytes(b'fictional MIT notice')
        (vendor/'PATCHES.md').write_bytes(b'fictional patch explanation')
        record=MOD.collect_glib_notice(self.root,self.root/'registry')
        self.assertIn('archive absent',record['status'])
        self.assertEqual(record['notices'][0]['sha256'],MOD.sha(b'fictional MIT notice'))

    def test_glib_local_license_requires_upstream_byte_match(self):
        vendor=self.root/'vendor/glib';vendor.mkdir(parents=True)
        (vendor/'LICENSE').write_bytes(b'fictional MIT notice')
        (vendor/'PATCHES.md').write_bytes(b'fictional patch explanation')
        cache=self.root/'registry/cache/test';cache.mkdir(parents=True)
        (cache/'glib-0.18.5.crate').write_bytes(b'fixture archive placeholder')
        with patch.object(MOD,'archive_notices',return_value=({},[{'path':'LICENSE','sha256':MOD.sha(b'fictional MIT notice')}])) as checked:
            self.assertIn('checksum-verified',MOD.collect_glib_notice(self.root,self.root/'registry')['status'])
            self.assertEqual(checked.call_args.args[1:],('glib','0.18.5',MOD.GLIB_ARCHIVE_SHA256))
        with patch.object(MOD,'archive_notices',return_value=({},[{'path':'LICENSE','sha256':'0'*64}])),self.assertRaises(ValueError):
            MOD.collect_glib_notice(self.root,self.root/'registry')

    def test_output_retains_gap_and_does_not_claim_legal_clearance(self):
        inventory={'packages':[{'ecosystem':'cargo','name':'fictional','version':'1','source':'registry','license_expression':'MIT','status':'no standalone notice found','notices':[]}]}
        text=MOD.render_notices(inventory)
        self.assertIn('no standalone notice found',text)
        self.assertIn('no lost source archive verification is inherited',text)

    def test_nonregular_notice_rejected(self):
        with self.assertRaises(ValueError): MOD.bounded_file(self.root)


if __name__=='__main__': unittest.main(verbosity=2)
