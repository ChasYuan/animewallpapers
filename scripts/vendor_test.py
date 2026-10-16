"""安全补丁不能因来源改写、额外代码、符号链接或补丁回退而静默失效。"""
import json
from pathlib import Path
import shutil
import tempfile
import unittest

from verify_vendor import verify, verified_package


PROJECT = Path(__file__).resolve().parents[1]


class VendorTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix='animewallpaper-vendor-')
        self.addCleanup(temporary.cleanup)
        self.project = Path(temporary.name)
        self.vendor = self.project / 'src-tauri/vendor'
        shutil.copytree(PROJECT / 'src-tauri/vendor', self.vendor)
        self.root = self.vendor / 'glib'

    def test_exact_patch_and_public_identity_are_bound(self):
        result = verify(self.project)
        self.assertTrue(result['local_fix_verified'])
        package = {'name': 'glib', 'version': '0.18.5', 'source': None,
                   'manifest_path': str(self.root / 'Cargo.toml')}
        self.assertEqual(verified_package(self.project, package), result)
        for change in ({'name': 'private'}, {'version': '0.18.6'},
                       {'manifest_path': str(self.project / 'other/Cargo.toml')},
                       {'source': 'registry+https://github.com/rust-lang/crates.io-index'}):
            with self.assertRaises(ValueError):
                verified_package(self.project, {**package, **change})

    def test_reverting_either_fix_line_is_rejected(self):
        path = self.root / 'src/variant_iter.rs'
        fixed = path.read_bytes()
        for old, new in ((b'let mut p:', b'let p:'), (b'&mut p,', b'&p,')):
            path.write_bytes(fixed.replace(old, new, 1))
            with self.assertRaises(ValueError):
                verify(self.project)

    def test_extra_or_other_changed_code_is_rejected(self):
        path = self.root / 'src/lib.rs'
        path.write_bytes(path.read_bytes() + b'\n// unrelated change\n')
        with self.assertRaisesRegex(ValueError, 'original_files_changed'):
            verify(self.project)
        shutil.copyfile(PROJECT / 'src-tauri/vendor/glib/src/lib.rs', path)
        (self.root / 'extra.rs').write_text('// extra\n')
        with self.assertRaisesRegex(ValueError, 'original_files_changed'):
            verify(self.project)

    def test_license_symlink_and_origin_change_are_rejected(self):
        path = self.root / 'LICENSE'
        path.unlink()
        path.symlink_to(PROJECT / 'src-tauri/vendor/glib/LICENSE')
        with self.assertRaisesRegex(ValueError, 'unsafe_file'):
            verify(self.project)
        path.unlink()
        shutil.copyfile(PROJECT / 'src-tauri/vendor/glib/LICENSE', path)
        provenance_path = self.vendor / 'glib-provenance.json'
        provenance = json.loads(provenance_path.read_text())
        provenance['crate_sha256'] = '0' * 64
        provenance_path.write_text(json.dumps(provenance))
        with self.assertRaisesRegex(ValueError, 'origin_changed'):
            verify(self.project)


if __name__ == '__main__':
    unittest.main()
