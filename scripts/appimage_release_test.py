"""统一AppImage的目录权限、完整性与发行覆盖边界；不启动GUI或访问账号。"""
import hashlib
import copy
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from package_appimage import build, readable_directories, verify_checksums
from prepare_republish import prepare as prepare_republish


class RepublishTests(unittest.TestCase):
    def setUp(self):
        self.request = json.loads(Path('docs/releases/publish-1.0.11.json').read_text())
        self.previous = self.request['expected_previous_commit']
        self.head = 'a' * 40
        self.ref = self.previous
        self.backup = None
        self.archived = None
        self.current = dict(id=1, tag_name='v1.0.11', draft=False,
                            assets=json.loads(Path('docs/validation/appimage-1.0.11-2026-11-10.json').read_text())['assets'])
        self.writes = []

    def api(self, method, path, data=None, missing=False):
        if method != 'GET':
            self.writes.append((method, path, data))
            if path == '/git/refs':
                self.backup = data['sha']
                return {}
            if path == '/releases/1':
                self.archived = {**self.current, **data}
                self.current = None
                return copy.deepcopy(self.archived)
            if path == '/git/refs/tags/v1.0.11':
                self.assertIsNotNone(self.archived)
                self.assertFalse(data['force'])
                self.ref = data['sha']
                return {}
            self.fail(path)
        if path == '':
            return {'private': True}
        if path.startswith('/compare/'):
            return {'status': 'ahead'}
        if path.startswith('/git/ref/'):
            sha = self.ref if path.endswith('/v1.0.11') else self.backup
            return {'object': {'type': 'commit', 'sha': sha}} if sha else None
        return copy.deepcopy(self.current if path.endswith('/v1.0.11') else self.archived)

    def test_original_assets_are_archived_before_nonforced_tag_update(self):
        original = copy.deepcopy(self.current['assets'])
        prepare_republish(self.request, self.head, self.api)
        self.assertEqual(self.archived['assets'], original)
        self.assertEqual(self.backup, self.previous)
        self.assertEqual(self.ref, self.head)
        self.assertEqual(len(self.writes), 3)
        self.writes.clear()
        prepare_republish(self.request, self.head, self.api)
        self.assertEqual(self.writes, [])

    def test_missing_authorization_changed_assets_or_unknown_tag_stop_before_writes(self):
        for fault in ('authorization', 'assets', 'tag'):
            with self.subTest(fault=fault):
                self.setUp()
                if fault == 'authorization': self.request['republish'] = False
                if fault == 'assets': self.current['assets'][0]['digest'] = 'changed'
                if fault == 'tag': self.ref = 'b' * 40
                with self.assertRaises(ValueError): prepare_republish(self.request, self.head, self.api)
                self.assertEqual(self.writes, [])

    def test_published_replacement_is_never_overwritten(self):
        prepare_republish(self.request, self.head, self.api)
        self.writes.clear()
        self.current = dict(draft=False, target_commitish=self.head)
        with self.assertRaisesRegex(ValueError, 'unexpected_current_release'):
            prepare_republish(self.request, self.head, self.api)
        self.assertEqual(self.writes, [])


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
