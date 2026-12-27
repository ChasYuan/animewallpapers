"""统一AppImage的目录权限、完整性与发行覆盖边界；不启动GUI或访问账号。"""
import hashlib
import copy
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

from package_appimage import build, readable_directories, verify_checksums


class AppImageReleaseTests(unittest.TestCase):
    def test_payload_requires_exact_file_set_and_original_bytes(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / 'program').write_bytes(b'fixed')
            sha = hashlib.sha256(b'fixed').hexdigest()
            (root / 'SHA256SUMS').write_text(sha + '  program\n')
            self.assertEqual(verify_checksums(root), 1)
            (root / 'extra').write_text('unexpected')
            with self.assertRaisesRegex(ValueError, 'file_set_changed'):
                verify_checksums(root)
            (root / 'extra').unlink()
            (root / 'program').write_text('changed')
            with self.assertRaisesRegex(ValueError, 'content_changed'):
                verify_checksums(root)

    def test_checksum_paths_cannot_escape_or_follow_links(self):
        with tempfile.TemporaryDirectory() as temporary:
            outer = Path(temporary)
            root = outer / 'bundle'
            root.mkdir()
            (outer / 'external').write_bytes(b'outside')
            sha = hashlib.sha256(b'outside').hexdigest()
            (root / 'linked').symlink_to(outer / 'external')
            (root / 'parent').symlink_to(outer, target_is_directory=True)
            for name in ['../external', str(outer / 'external'), 'linked', 'parent/external']:
                (root / 'SHA256SUMS').write_text(sha + '  ' + name + '\n')
                with self.assertRaises(ValueError):
                    verify_checksums(root)

    @unittest.skipIf(sys.platform == 'win32', 'POSIX 权限位测试仅在 Linux 运行')
    def test_packaged_directories_are_readable_without_changing_external_links(self):
        with tempfile.TemporaryDirectory() as temporary:
            outer = Path(temporary)
            appdir = outer / 'AppDir'
            runtime = appdir / 'payload/runtime'
            runtime.mkdir(parents=True, mode=0o700)
            external = outer / 'external'
            external.mkdir(mode=0o700)
            (appdir / 'link').symlink_to(external, target_is_directory=True)
            readable_directories(appdir)
            self.assertEqual(runtime.stat().st_mode & 0o777, 0o755)
            self.assertEqual(appdir.stat().st_mode & 0o777, 0o755)
            self.assertEqual(external.stat().st_mode & 0o777, 0o700)

    def test_existing_release_is_preserved_before_any_tool_or_network_use(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / 'keep').write_text('existing release')
            for version in ['1.0.4', '1.0.5']:
                with patch('package_appimage.release_info', return_value={'version':version}), patch('package_appimage.prepare') as prepare:
                    with self.assertRaisesRegex(ValueError, 'new_release_directory'):
                        build(root, Path('/unused'))
                    prepare.assert_not_called()
            self.assertEqual((root / 'keep').read_text(), 'existing release')


if __name__ == '__main__':
    unittest.main()
